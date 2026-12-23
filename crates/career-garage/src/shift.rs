//! Pure shift lifecycle state machine covering all 5 jobs, outfit/vehicle restoration,
//! death continuity (no duplicated customer/payout), and destination changes.

use crate::places::with_place;
use crate::jobs::{car_delivery, food, mail, taxi, truck, JobKind, Point};
use crate::venues::nearest_venue;

/// A fare does not wait where the taxi is.
const MIN_RIDE_TO_FARE_M: f32 = 100.0;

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
    /// Taxi: heading to passenger; Food: heading to restaurant; Truck: heading to depot; CarDelivery: heading to customer car.
    ToPickup,
    /// Active leg to destination (for Mail, `stop_index` in `0..4`).
    ToDropoff { stop_index: usize },
    /// All deliveries done: paid once the player gets out of the work vehicle.
    Returning,
    /// Shift ended cleanly; no further payouts permitted.
    Ended,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum JobEvent {
    ArrivedPickup { game_time_secs: u32 },
    CompletedStopOrDropoff { game_time_secs: u32 },
    ChangeDestination,
    /// The player is no longer in the work vehicle.
    LeftWorkVehicle,
    PlayerDied,
    MissionEntered,
}

#[derive(Debug, Clone, PartialEq)]
pub enum JobAction {
    EquipOutfit(&'static str),
    SpawnCompanyVehicle(u64),
    SpawnCustomerVehicle { model_hash: u64, pos: Point },
    SetRoute { target: Point, label: String },
    /// The deliveries are done; tell the player to park and get out.
    ParkAndGetOut,
    /// The one payment of a shift, for all its stops.
    PayShift { job: JobKind, on_time_stops: u32, late_stops: u32 },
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
    on_time_stops: u32,
    late_stops: u32,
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
        turn: u32,
    ) -> Result<(Self, Vec<JobAction>), ShiftError> {
        // From where the player is sent for the vehicle, so that both are the same business.
        let venue = nearest_venue(job, player_pos).pos;
        let dist2 = |p: Point| {
            let dx = p.x - venue.x;
            let dy = p.y - venue.y;
            dx * dx + dy * dy
        };
        let best_idx = match job {
            JobKind::Taxi => taxi::TAXI_ORDERS
                .iter()
                .enumerate()
                .filter(|(_, order)| dist2(order.pickup) >= MIN_RIDE_TO_FARE_M * MIN_RIDE_TO_FARE_M)
                .min_by(|a, b| dist2(a.1.pickup).total_cmp(&dist2(b.1.pickup)))
                .map(|(i, _)| i)
                .unwrap_or(0),
            JobKind::Food => {
                // Each of the restaurant's customers in turn.
                let away = |order: &food::FoodOrder| dist2(order.restaurant_pos);
                let nearest = food::FOOD_ORDERS.iter().map(away).fold(f32::INFINITY, f32::min);
                let its: Vec<usize> = (0..food::FOOD_ORDERS.len())
                    .filter(|&i| away(&food::FOOD_ORDERS[i]) <= nearest + 1.0)
                    .collect();
                its.get(turn as usize % its.len().max(1)).copied().unwrap_or(0)
            }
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

    pub fn start_at_index(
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

        let stage = if job == JobKind::Mail {
            ShiftStage::ToDropoff { stop_index: 0 }
        } else {
            ShiftStage::ToPickup
        };
        let mut shift = Self {
            job,
            saved_appearance,
            stage,
            order_index,
            started_at_secs: game_time_secs,
            deadline_secs: game_time_secs.saturating_add(job.time_limit_secs()),
            active_target: Point::new(0.0, 0.0, 0.0),
            customer_spawned: true,
            on_time_stops: 0,
            late_stops: 0,
        };
        let (target, label) = shift.pickup_for_current_order(&mut actions);
        shift.active_target = target;
        actions.push(JobAction::SetRoute { target, label });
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
                if game_time_secs <= self.deadline_secs {
                    self.on_time_stops += 1;
                } else {
                    self.late_stops += 1;
                }
                let next_stop = stop_index + 1;
                if next_stop >= self.delivery_count() {
                    self.stage = ShiftStage::Returning;
                    // Whoever hands the goods over on foot has already parked.
                    return if self.job.is_hand_delivered() {
                        Vec::new()
                    } else {
                        vec![JobAction::ParkAndGetOut]
                    };
                }
                let round = mail::round_for(self.order_index);
                self.stage = ShiftStage::ToDropoff { stop_index: next_stop };
                self.active_target = round.stops[next_stop];
                vec![JobAction::SetRoute {
                    target: self.active_target,
                    label: self.mail_stop_label(next_stop),
                }]
            }
            JobEvent::LeftWorkVehicle => {
                if self.stage != ShiftStage::Returning {
                    return Vec::new();
                }
                let mut actions = vec![JobAction::PayShift {
                    job: self.job,
                    on_time_stops: self.on_time_stops,
                    late_stops: self.late_stops,
                }];
                actions.extend(self.finish());
                actions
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
                                label: self.mail_stop_label(idx),
                            });
                        } else {
                            let (target, label) = self.dropoff_for_current_order();
                            self.active_target = target;
                            actions.push(JobAction::SetRoute { target, label });
                        }
                    }
                    ShiftStage::Returning | ShiftStage::Ended => {}
                }
                actions
            }
            JobEvent::PlayerDied => {
                // Death keeps the SAME order and destination without duplicating customer or pay.
                vec![JobAction::PreserveActiveOrderAfterDeath {
                    target: self.active_target,
                }]
            }
            JobEvent::MissionEntered => self.finish(),
        }
    }

    pub const fn delivery_count(&self) -> usize {
        if matches!(self.job, JobKind::Mail) {
            mail::STOPS_PER_ROUND
        } else {
            1
        }
    }

    fn mail_stop_label(&self, stop_index: usize) -> String {
        let round = mail::round_for(self.order_index);
        let text = with_place("Deliver mail", "to", round.stops[stop_index]);
        format!("{text} ({}/{})", stop_index + 1, self.delivery_count())
    }

    fn finish(&mut self) -> Vec<JobAction> {
        let plan = self.end();
        vec![
            JobAction::RestoreOutfit(plan.saved_appearance),
            JobAction::CleanupShiftEntities,
        ]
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
                (o.pickup, with_place("Pick up your fare", "at", o.pickup))
            }
            JobKind::Food => {
                let o = food::order_for(self.order_index);
                (o.restaurant_pos, with_place("Pick up the food", "at", o.restaurant_pos))
            }
            JobKind::Mail => {
                let r = mail::round_for(self.order_index);
                (r.stops[0], self.mail_stop_label(0))
            }
            JobKind::Truck => {
                let h = truck::haul_for(self.order_index);
                (h.pickup, with_place("Pick up cargo", "at", h.pickup))
            }
            JobKind::CarDelivery => {
                let o = car_delivery::order_for(self.order_index);
                actions.push(JobAction::SpawnCustomerVehicle {
                    model_hash: o.model_hash,
                    pos: o.pickup,
                });
                (o.pickup, with_place("Pick up the car", "at", o.pickup))
            }
        }
    }

    fn dropoff_for_current_order(&self) -> (Point, String) {
        match self.job {
            JobKind::Taxi => {
                let o = taxi::order_for(self.order_index);
                (o.dropoff, with_place("Drop off your fare", "at", o.dropoff))
            }
            JobKind::Food => {
                let o = food::order_for(self.order_index);
                (o.customer_pos, with_place("Deliver the food", "to", o.customer_pos))
            }
            JobKind::Mail => {
                let r = mail::round_for(self.order_index);
                (r.stops[0], self.mail_stop_label(0))
            }
            JobKind::Truck => {
                let h = truck::haul_for(self.order_index);
                (h.dropoff, with_place("Deliver the cargo", "to", h.dropoff))
            }
            JobKind::CarDelivery => {
                let o = car_delivery::order_for(self.order_index);
                (o.workshop, with_place("Deliver the car", "to", o.workshop))
            }
        }
    }
}
