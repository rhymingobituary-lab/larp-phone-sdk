//! F4 menu with keyboard/controller navigation, settings, and namespaced input ownership.

use larp_native::input::{InputArbiter, InputSnapshot, KeyCode};
use larp_native::ui::{ModNamespace, UiFrame, UiItem, UiPanel};

use crate::jobs::JobKind;
use crate::progress::Progress;

/// The apps on the phone this menu is behind. They share one shift, pay and levels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PhoneApp {
    WageSlave,
    /// Taxi and food, each on a tab of its own.
    Luser,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuSection {
    Rides,
    Eats,
    Jobs,
    Showrooms,
    WaterAndAir,
    MyGarage,
    Settings,
}

#[derive(Debug, Clone, PartialEq)]
pub enum MenuAction {
    None,
    Opened,
    Closed,
    StartJob(JobKind),
    EndShift,
    BuyShowroomCar(usize),
    BuyWaterOrAir(usize),
    RetrieveGarageVehicle(usize),
    ToggleJobPanel(bool),
    /// Whether taxi passengers mind how the player drives.
    ToggleReactions(bool),
    SetMultiplier(f64),
}

#[derive(Debug, Clone)]
pub struct CareerMenu {
    pub open: bool,
    pub section: MenuSection,
    pub selected: usize,
    pub active_job: Option<JobKind>,
    pub app: PhoneApp,
    /// Whether the phone has the Lüser app. Without it, WageSlave has every job.
    pub has_luser: bool,
}

impl Default for CareerMenu {
    fn default() -> Self {
        Self::new()
    }
}

impl CareerMenu {
    pub const fn new() -> Self {
        Self {
            open: false,
            section: MenuSection::Jobs,
            selected: 0,
            active_job: None,
            app: PhoneApp::WageSlave,
            has_luser: false,
        }
    }

    /// Shows or hides the "End Shift" row, keeping the highlight on the same job.
    pub fn set_active_job(&mut self, job: Option<JobKind>) {
        let had_row = self.shown_shift().is_some();
        self.active_job = job;
        match (had_row, self.shown_shift().is_some()) {
            (false, true) => self.selected += 1,
            (true, false) => self.selected = self.selected.saturating_sub(1),
            _ => {}
        }
    }

    /// The jobs on the current tab.
    pub fn jobs(&self) -> &'static [JobKind] {
        match self.section {
            MenuSection::Jobs if self.has_luser => &[JobKind::Mail, JobKind::Truck, JobKind::CarDelivery],
            MenuSection::Jobs => &JobKind::ALL,
            MenuSection::Rides => &[JobKind::Taxi],
            MenuSection::Eats => &[JobKind::Food],
            _ => &[],
        }
    }

    /// The job under way, if it is one of the current tab's.
    fn shown_shift(&self) -> Option<JobKind> {
        self.active_job.filter(|job| self.jobs().contains(job))
    }

    pub const fn sections(&self) -> &'static [MenuSection] {
        match self.app {
            PhoneApp::WageSlave => &[
                MenuSection::Jobs,
                MenuSection::Showrooms,
                MenuSection::WaterAndAir,
                MenuSection::MyGarage,
                MenuSection::Settings,
            ],
            PhoneApp::Luser => &[MenuSection::Rides, MenuSection::Eats, MenuSection::Settings],
        }
    }

    pub fn active_tab(&self) -> usize {
        self.sections().iter().position(|&section| section == self.section).unwrap_or(0)
    }

    /// Goes `by` tabs to the right, round and round.
    fn change_tab(&mut self, by: usize) {
        let sections = self.sections();
        self.section = sections[(self.active_tab() + by) % sections.len()];
        self.selected = 0;
    }

    pub fn open_native(&mut self, arbiter: &mut InputArbiter) -> bool {
        self.open_app(PhoneApp::WageSlave, arbiter)
    }

    pub fn open_app(&mut self, app: PhoneApp, arbiter: &mut InputArbiter) -> bool {
        if arbiter.acquire_focus(ModNamespace::CareerGarage) {
            self.app = app;
            self.section = match (app, self.active_job) {
                (PhoneApp::Luser, Some(JobKind::Food)) => MenuSection::Eats,
                (PhoneApp::Luser, _) => MenuSection::Rides,
                (PhoneApp::WageSlave, _) if self.sections().contains(&self.section) => self.section,
                (PhoneApp::WageSlave, _) => MenuSection::Jobs,
            };
            self.open = true;
            self.selected = 0;
            true
        } else {
            false
        }
    }

    pub fn close_native(&mut self, arbiter: &mut InputArbiter) {
        self.open = false;
        arbiter.release_focus(ModNamespace::CareerGarage);
    }

    pub fn handle(
        &mut self,
        input: &mut InputSnapshot,
        arbiter: &mut InputArbiter,
        progress: &mut Progress,
        mission_active: bool,
    ) -> (UiFrame, MenuAction) {
        arbiter.apply_to(input);

        if mission_active {
            if self.open {
                self.open = false;
                arbiter.release_focus(ModNamespace::CareerGarage);
                return (UiFrame::empty(), MenuAction::Closed);
            }
            return (UiFrame::empty(), MenuAction::None);
        }

        if input.consume_pressed(ModNamespace::CareerGarage, KeyCode::F4) {
            if self.open {
                self.open = false;
                arbiter.release_focus(ModNamespace::CareerGarage);
                return (UiFrame::empty(), MenuAction::Closed);
            } else if self.open_native(arbiter) {
                return (self.render(progress), MenuAction::Opened);
            }
        }

        if !self.open {
            return (UiFrame::empty(), MenuAction::None);
        }

        if input.consume_pressed(ModNamespace::CareerGarage, KeyCode::Back)
            || input.consume_pressed(ModNamespace::CareerGarage, KeyCode::PadCancelB)
        {
            self.open = false;
            arbiter.release_focus(ModNamespace::CareerGarage);
            return (UiFrame::empty(), MenuAction::Closed);
        }

        let end_shift_rows = usize::from(self.shown_shift().is_some());
        let item_count = match self.section {
            MenuSection::Jobs | MenuSection::Rides | MenuSection::Eats => self.jobs().len() + end_shift_rows,
            MenuSection::Showrooms => 8,
            MenuSection::WaterAndAir => crate::showrooms::WATER_AND_AIR_CATALOG.len(),
            MenuSection::MyGarage => 8,
            MenuSection::Settings => 2,
        };
        self.selected = self.selected.min(item_count - 1);

        if input.consume_pressed(ModNamespace::CareerGarage, KeyCode::Down)
            || input.consume_pressed(ModNamespace::CareerGarage, KeyCode::PadDown)
        {
            self.selected = (self.selected + 1) % item_count;
        } else if input.consume_pressed(ModNamespace::CareerGarage, KeyCode::Up)
            || input.consume_pressed(ModNamespace::CareerGarage, KeyCode::PadUp)
        {
            self.selected = self.selected.checked_sub(1).unwrap_or(item_count - 1);
        } else if input.consume_pressed(ModNamespace::CareerGarage, KeyCode::Right)
            || input.consume_pressed(ModNamespace::CareerGarage, KeyCode::PadRight)
        {
            self.change_tab(1);
        } else if input.consume_pressed(ModNamespace::CareerGarage, KeyCode::Left)
            || input.consume_pressed(ModNamespace::CareerGarage, KeyCode::PadLeft)
        {
            self.change_tab(self.sections().len() - 1);
        }

        // Counted again, as the tab may have changed.
        let end_shift_rows = usize::from(self.shown_shift().is_some());
        let mut action = MenuAction::None;
        if input.consume_pressed(ModNamespace::CareerGarage, KeyCode::Enter)
            || input.consume_pressed(ModNamespace::CareerGarage, KeyCode::Space)
            || input.consume_pressed(ModNamespace::CareerGarage, KeyCode::PadConfirmA)
        {
            match self.section {
                MenuSection::Jobs | MenuSection::Rides | MenuSection::Eats => {
                    action = if self.selected < end_shift_rows {
                        MenuAction::EndShift
                    } else {
                        MenuAction::StartJob(self.jobs()[self.selected - end_shift_rows])
                    };
                }
                MenuSection::Showrooms => {
                    action = MenuAction::BuyShowroomCar(self.selected);
                }
                MenuSection::WaterAndAir => {
                    action = MenuAction::BuyWaterOrAir(self.selected);
                }
                MenuSection::MyGarage => {
                    action = MenuAction::RetrieveGarageVehicle(self.selected);
                }
                // Each app has its own, for its own jobs.
                MenuSection::Settings => {
                    action = match (self.app, self.selected) {
                        (PhoneApp::WageSlave, 0) => {
                            progress.show_job_panel = !progress.show_job_panel;
                            MenuAction::ToggleJobPanel(progress.show_job_panel)
                        }
                        (PhoneApp::Luser, 0) => {
                            progress.luser.passengers_react = !progress.luser.passengers_react;
                            MenuAction::ToggleReactions(progress.luser.passengers_react)
                        }
                        (app, _) => {
                            let multiplier = match app {
                                PhoneApp::WageSlave => &mut progress.pay_multiplier,
                                PhoneApp::Luser => &mut progress.luser.pay_multiplier,
                            };
                            let next = if *multiplier >= 10.0 { 0.5 } else { *multiplier + 0.5 };
                            *multiplier = crate::pay::Pay::clamp_multiplier(next);
                            MenuAction::SetMultiplier(*multiplier)
                        }
                    };
                }
            }
        }

        (self.render(progress), action)
    }

    pub fn render(&self, progress: &Progress) -> UiFrame {
        let mut frame = UiFrame::empty();
        let (subtitle, items) = match self.section {
            MenuSection::Jobs | MenuSection::Rides | MenuSection::Eats => {
                let mut list: Vec<UiItem> = self
                    .jobs()
                    .iter()
                    .map(|&j| UiItem {
                        id: format!("job_{}", j as u8),
                        label: match self.section {
                            MenuSection::Rides => "Start driving",
                            MenuSection::Eats => "Start delivering",
                            _ => j.title(),
                        }
                        .into(),
                        detail: format!(
                            "Lv.{} ({} rounds) | Base ${}",
                            progress.level(j),
                            progress.rounds(j),
                            j.listed_pay()
                        ),
                        enabled: true,
                    })
                    .collect();
                if let Some(job) = self.shown_shift() {
                    list.insert(0, UiItem {
                        id: "end_shift".into(),
                        label: "End Shift".into(),
                        detail: job.title().into(),
                        enabled: true,
                    });
                }
                ("Jobs".to_string(), list)
            }
            MenuSection::Showrooms => {
                let stock = crate::showrooms::Showroom::stock(
                    crate::showrooms::ShowroomId::ViceCityCasinoLot,
                    crate::showrooms::RealDate::today(),
                );
                let items = stock
                    .iter()
                    .map(|offer| UiItem {
                        id: offer.model_name.to_string(),
                        label: offer.display_name.to_string(),
                        detail: format!("${} | Enter: Buy & Spawn", offer.price),
                        enabled: true,
                    })
                    .collect();
                ("Showrooms (Daily 8)".to_string(), items)
            }
            MenuSection::WaterAndAir => {
                let items = crate::showrooms::WATER_AND_AIR_CATALOG
                    .iter()
                    .map(|offer| UiItem {
                        id: offer.model_name.to_string(),
                        label: offer.display_name.to_string(),
                        detail: format!("{:?} | ${} | Enter: Buy & Spawn", offer.domain, offer.price),
                        enabled: true,
                    })
                    .collect();
                ("Boats & Aircraft".to_string(), items)
            }
            MenuSection::MyGarage => (
                "My Garage (Enter: Retrieve)".to_string(),
                vec![UiItem {
                    id: "garage_slot".into(),
                    label: "Retrieve Purchased Vehicle".into(),
                    detail: "Press Enter to spawn next owned vehicle".into(),
                    enabled: true,
                }],
            ),
            MenuSection::Settings => {
                let (id, label, is_on, multiplier) = match self.app {
                    PhoneApp::WageSlave => {
                        ("panel_toggle", "Job HUD Panel", progress.show_job_panel, progress.pay_multiplier)
                    }
                    PhoneApp::Luser => {
                        let luser = &progress.luser;
                        ("react_toggle", "Passenger Reactions", luser.passengers_react, luser.pay_multiplier)
                    }
                };
                let items = vec![
                    UiItem {
                        id: id.into(),
                        label: label.into(),
                        detail: if is_on { "On".into() } else { "Off".into() },
                        enabled: true,
                    },
                    UiItem {
                        id: "pay_mult".into(),
                        label: "Pay Multiplier".into(),
                        detail: format!("x{multiplier:.1} (0.5–10.0)"),
                        enabled: true,
                    },
                ];
                ("Settings".to_string(), items)
            }
        };

        let _ = frame.set_panel(UiPanel {
            owner: ModNamespace::CareerGarage,
            title: "Career & Garage (F4)".to_string(),
            subtitle,
            selected_index: self.selected,
            items,
            footer_hint: "F4/Back: Close | Left/Right: Tab | Enter: Select".to_string(),
        });
        frame
    }
}
