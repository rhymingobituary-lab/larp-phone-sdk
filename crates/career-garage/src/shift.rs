//! Pure shift lifecycle state machine covering all 5 jobs, outfit/vehicle restoration,
//! death continuity (no duplicated customer/payout), and destination changes.

use crate::jobs::{car_delivery, mail, pizza, taxi, truck, JobKind, Point};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SavedCharacterAppearance {
    pub character_id: u32,
    pub outfit_snapshot: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ShiftError {
    AlreadyOnShift(JobKind),
    MissionActive,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShiftStage {
    /// Taxi: heading to passenger; Pizza: heading to restaurant; Truck: heading to depot; CarDelivery: heading to customer car.
    ToPickup,
    /// Active leg to destination (for Mail, `stop_index` in `0..4`).
    ToDropoff { stop_index: usize },
    /// Shift ended cleanly; no further payouts permitted.
    Ended,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum JobEvent {
    ArrivedPickup { game_time_secs: u32 },
    CompletedStopOrDropoff { game_time_secs: u32 },
    ChangeDestination,
    PlayerDied,
    MissionEntered,
}

#[derive(Debug, Clone, PartialEq)]
pub enum JobAction {
    EquipOutfit(&'static str),
    SpawnCompanyVehicle(u64),
    SpawnCustomerVehicle { model_hash: u64, pos: Point },
    SetRoute { target: Point, label: String },
    PayStop { job: JobKind, base_pay: u64, on_time: bool, completes_round: bool },
    PreserveActiveOrderAfterDeath { target: Point },
    RestoreOutfit(SavedCharacterAppearance),
    CleanupShiftEntities,
}

#[derive(Debug, Clone, PartialEq)]
pub struct RestorePlan {
    pub saved_appearance: SavedCharacterAppearance,
    pub cleanup_entities: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Shift {
    pub job: JobKind,
    pub saved_appearance: SavedCharacterAppearance,
    pub stage: ShiftStage,
    pub order_index: usize,
    pub started_at_secs: u32,
    pub deadline_secs: u32,
    pub active_target: Point,
    pub customer_spawned: bool,
}

impl Shift {
    /// Starts a shift for `job`, saving the player's current appearance and producing initial
    /// outfit/vehicle/route actions starting at order index `0`.
    pub fn start(
        job: JobKind,
        saved_appearance: SavedCharacterAppearance,
        game_time_secs: u32,
        mission_active: bool,
    ) -> Result<(Self, Vec<JobAction>), ShiftError> {
        Self::start_at_index(job, saved_appearance, game_time_secs, mission_active, 0)
    }

    /// Starts a shift for `job`, picking the nearest Leonida route/order to `player_pos` so
    /// Port Gellhorn players get local Port Gellhorn fares/deliveries instead of cross-map trips.
    pub fn start_near(
        job: JobKind,
        saved_appearance: SavedCharacterAppearance,
        game_time_secs: u32,
        mission_active: bool,
        player_pos: [f32; 3],
    ) -> Result<(Self, Vec<JobAction>), ShiftError> {
        let dist2 = |p: Point| {
            let dx = p.x - player_pos[0];
            let dy = p.y - player_pos[1];
            dx * dx + dy * dy
        };
        let best_idx = match job {
            JobKind::Taxi => taxi::TAXI_ORDERS
                .iter()
                .enumerate()
                .min_by(|a, b| dist2(a.1.pickup).total_cmp(&dist2(b.1.pickup)))
                .map(|(i, _)| i)
                .unwrap_or(0),
            JobKind::Pizza => pizza::PIZZA_ORDERS
                .iter()
                .enumerate()
                .min_by(|a, b| dist2(a.1.restaurant_pos).total_cmp(&dist2(b.1.restaurant_pos)))
                .map(|(i, _)| i)
                .unwrap_or(0),
            JobKind::Mail => mail::MAIL_ROUNDS
                .iter()
                .enumerate()
                .min_by(|a, b| dist2(a.1.stops[0]).total_cmp(&dist2(b.1.stops[0])))
                .map(|(i, _)| i)
                .unwrap_or(0),
            JobKind::Truck => truck::TRUCK_HAULS
                .iter()
                .enumerate()
                .min_by(|a, b| dist2(a.1.pickup).total_cmp(&dist2(b.1.pickup)))
                .map(|(i, _)| i)
                .unwrap_or(0),
            JobKind::CarDelivery => car_delivery::CAR_DELIVERY_ORDERS
                .iter()
                .enumerate()
                .min_by(|a, b| dist2(a.1.pickup).total_cmp(&dist2(b.1.pickup)))
                .map(|(i, _)| i)
                .unwrap_or(0),
        };
        Self::start_at_index(job, saved_appearance, game_time_secs, mission_active, best_idx)
    }

    fn start_at_index(
        job: JobKind,
        saved_appearance: SavedCharacterAppearance,
        game_time_secs: u32,
        mission_active: bool,
        order_index: usize,
    ) -> Result<(Self, Vec<JobAction>), ShiftError> {
        if mission_active {
            return Err(ShiftError::MissionActive);
        }
        let mut actions = vec![JobAction::EquipOutfit(job.outfit_id())];
        if let Some(veh_hash) = job.company_vehicle_hash() {
            actions.push(JobAction::SpawnCompanyVehicle(veh_hash));
        }

        let (stage, target, label) = match job {
            JobKind::Taxi => {
                let o = taxi::order_for(order_index);
                (ShiftStage::ToPickup, o.pickup, format!("Pick up passenger ({})", o.label))
            }
            JobKind::Pizza => {
                let o = pizza::order_for(order_index);
                (ShiftStage::ToPickup, o.restaurant_pos, format!("Collect pizza at {}", o.restaurant_name))
            }
            JobKind::Mail => {
                let r = mail::round_for(order_index);
                (ShiftStage::ToDropoff { stop_index: 0 }, r.stops[0], format!("{} (Stop 1/4)", r.route_name))
            }
            JobKind::Truck => {
                let h = truck::haul_for(order_index);
                (ShiftStage::ToPickup, h.pickup, format!("Load cargo: {}", h.depot_name))
            }
            JobKind::CarDelivery => {
                let o = car_delivery::order_for(order_index);
                actions.push(JobAction::SpawnCustomerVehicle {
                    model_hash: o.model_hash,
                    pos: o.pickup,
                });
                (ShiftStage::ToPickup, o.pickup, format!("Pick up customer's {}", o.vehicle_name))
            }
        };

        actions.push(JobAction::SetRoute { target, label });

        let shift = Self {
            job,
            saved_appearance,
            stage,
            order_index,
            started_at_secs: game_time_secs,
            deadline_secs: game_time_secs.saturating_add(job.time_limit_secs()),
            active_target: target,
            customer_spawned: true,
        };
        Ok((shift, actions))
    }

    /// Processes a job lifecycle event. Ending a shift stops all future payouts.
    pub fn event(&mut self, ev: JobEvent) -> Vec<JobAction> {
        if self.stage == ShiftStage::Ended {
            return Vec::new();
        }

        match ev {
            JobEvent::ArrivedPickup { game_time_secs } => {
                if self.stage != ShiftStage::ToPickup {
                    return Vec::new();
                }
                let (dropoff, label) = self.dropoff_for_current_order();
                self.stage = ShiftStage::ToDropoff { stop_index: 0 };
                self.active_target = dropoff;
                self.deadline_secs = game_time_secs.saturating_add(self.job.time_limit_secs());
                vec![JobAction::SetRoute { target: dropoff, label }]
            }
            JobEvent::CompletedStopOrDropoff { game_time_secs } => {
                let ShiftStage::ToDropoff { stop_index } = self.stage else {
                    return Vec::new();
                };
                let on_time = game_time_secs <= self.deadline_secs;
                let base_pay = self.job.base_pay();

                if self.job == JobKind::Mail {
                    let next_stop = stop_index + 1;
                    let completes_round = next_stop >= mail::STOPS_PER_ROUND;
                    let mut actions = vec![JobAction::PayStop {
                        job: self.job,
                        base_pay,
                        on_time,
                        completes_round,
                    }];
                    if completes_round {
                        self.order_index += 1;
                        let r = mail::round_for(self.order_index);
                        self.stage = ShiftStage::ToDropoff { stop_index: 0 };
                        self.active_target = r.stops[0];
                        self.deadline_secs =
                            game_time_secs.saturating_add(self.job.time_limit_secs());
                        actions.push(JobAction::SetRoute {
                            target: r.stops[0],
                            label: format!("{} (Stop 1/4)", r.route_name),
                        });
                    } else {
                        let r = mail::round_for(self.order_index);
                        self.stage = ShiftStage::ToDropoff { stop_index: next_stop };
                        self.active_target = r.stops[next_stop];
                        actions.push(JobAction::SetRoute {
                            target: r.stops[next_stop],
                            label: format!("{} (Stop {}/4)", r.route_name, next_stop + 1),
                        });
                    }
                    actions
                } else {
                    let mut actions = vec![JobAction::PayStop {
                        job: self.job,
                        base_pay,
                        on_time,
                        completes_round: true,
                    }];
                    self.order_index += 1;
                    self.started_at_secs = game_time_secs;
                    self.deadline_secs =
                        game_time_secs.saturating_add(self.job.time_limit_secs());
                    let (next_target, label) = self.pickup_for_current_order(&mut actions);
                    self.stage = ShiftStage::ToPickup;
                    self.active_target = next_target;
                    actions.push(JobAction::SetRoute {
                        target: next_target,
                        label,
                    });
                    actions
                }
            }
            JobEvent::ChangeDestination => {
                self.order_index += 1;
                let mut actions = Vec::new();
                match self.stage {
                    ShiftStage::ToPickup => {
                        let (target, label) = self.pickup_for_current_order(&mut actions);
                        self.active_target = target;
                        actions.push(JobAction::SetRoute { target, label });
                    }
                    ShiftStage::ToDropoff { stop_index } => {
                        if self.job == JobKind::Mail {
                            let r = mail::round_for(self.order_index);
                            let idx = stop_index % mail::STOPS_PER_ROUND;
                            self.active_target = r.stops[idx];
                            actions.push(JobAction::SetRoute {
                                target: self.active_target,
                                label: format!("{} (Stop {}/4)", r.route_name, idx + 1),
                            });
                        } else {
                            let (target, label) = self.dropoff_for_current_order();
                            self.active_target = target;
                            actions.push(JobAction::SetRoute { target, label });
                        }
                    }
                    ShiftStage::Ended => {}
                }
                actions
            }
            JobEvent::PlayerDied => {
                // Death keeps the SAME order and destination without duplicating customer or pay.
                vec![JobAction::PreserveActiveOrderAfterDeath {
                    target: self.active_target,
                }]
            }
            JobEvent::MissionEntered => {
                let plan = self.end();
                vec![
                    JobAction::RestoreOutfit(plan.saved_appearance),
                    JobAction::CleanupShiftEntities,
                ]
            }
        }
    }

    /// Ends the shift, stops all future payouts, and returns the exact restoration plan.
    pub fn end(&mut self) -> RestorePlan {
        self.stage = ShiftStage::Ended;
        self.customer_spawned = false;
        RestorePlan {
            saved_appearance: self.saved_appearance.clone(),
            cleanup_entities: true,
        }
    }

    fn pickup_for_current_order(&self, actions: &mut Vec<JobAction>) -> (Point, String) {
        match self.job {
            JobKind::Taxi => {
                let o = taxi::order_for(self.order_index);
                (o.pickup, format!("Pick up passenger ({})", o.label))
            }
            JobKind::Pizza => {
                let o = pizza::order_for(self.order_index);
                (o.restaurant_pos, format!("Collect pizza at {}", o.restaurant_name))
            }
            JobKind::Mail => {
                let r = mail::round_for(self.order_index);
                (r.stops[0], format!("{} (Stop 1/4)", r.route_name))
            }
            JobKind::Truck => {
                let h = truck::haul_for(self.order_index);
                (h.pickup, format!("Load cargo: {}", h.depot_name))
            }
            JobKind::CarDelivery => {
                let o = car_delivery::order_for(self.order_index);
                actions.push(JobAction::SpawnCustomerVehicle {
                    model_hash: o.model_hash,
                    pos: o.pickup,
                });
                (o.pickup, format!("Pick up customer's {}", o.vehicle_name))
            }
        }
    }

    fn dropoff_for_current_order(&self) -> (Point, String) {
        match self.job {
            JobKind::Taxi => {
                let o = taxi::order_for(self.order_index);
                (o.dropoff, format!("Drop off passenger ({})", o.label))
            }
            JobKind::Pizza => {
                let o = pizza::order_for(self.order_index);
                (o.customer_pos, format!("Deliver pizza from {}", o.restaurant_name))
            }
            JobKind::Mail => {
                let r = mail::round_for(self.order_index);
                (r.stops[0], format!("{} (Stop 1/4)", r.route_name))
            }
            JobKind::Truck => {
                let h = truck::haul_for(self.order_index);
                (h.dropoff, format!("Deliver cargo: {}", h.depot_name))
            }
            JobKind::CarDelivery => {
                let o = car_delivery::order_for(self.order_index);
                (o.workshop, format!("Deliver {} to workshop", o.vehicle_name))
            }
        }
    }
}
