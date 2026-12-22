//! F4 menu with keyboard/controller navigation, settings, and namespaced input ownership.

use larp_native::input::{InputArbiter, InputSnapshot, KeyCode};
use larp_native::ui::{ModNamespace, UiFrame, UiItem, UiPanel};

use crate::jobs::JobKind;
use crate::progress::Progress;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuSection {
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
    SetMultiplier(f64),
}

#[derive(Debug, Clone)]
pub struct CareerMenu {
    pub open: bool,
    pub section: MenuSection,
    pub selected: usize,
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
        }
    }

    pub fn open_native(&mut self, arbiter: &mut InputArbiter) -> bool {
        if arbiter.acquire_focus(ModNamespace::CareerGarage) {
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
            } else if arbiter.acquire_focus(ModNamespace::CareerGarage) {
                self.open = true;
                self.selected = 0;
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

        let item_count = match self.section {
            MenuSection::Jobs => JobKind::ALL.len() + 1,
            MenuSection::Showrooms => 8,
            MenuSection::WaterAndAir => crate::showrooms::WATER_AND_AIR_CATALOG.len(),
            MenuSection::MyGarage => 8,
            MenuSection::Settings => 2,
        };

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
            self.section = match self.section {
                MenuSection::Jobs => MenuSection::Showrooms,
                MenuSection::Showrooms => MenuSection::WaterAndAir,
                MenuSection::WaterAndAir => MenuSection::MyGarage,
                MenuSection::MyGarage => MenuSection::Settings,
                MenuSection::Settings => MenuSection::Jobs,
            };
            self.selected = 0;
        } else if input.consume_pressed(ModNamespace::CareerGarage, KeyCode::Left)
            || input.consume_pressed(ModNamespace::CareerGarage, KeyCode::PadLeft)
        {
            self.section = match self.section {
                MenuSection::Jobs => MenuSection::Settings,
                MenuSection::Showrooms => MenuSection::Jobs,
                MenuSection::WaterAndAir => MenuSection::Showrooms,
                MenuSection::MyGarage => MenuSection::WaterAndAir,
                MenuSection::Settings => MenuSection::MyGarage,
            };
            self.selected = 0;
        }

        let mut action = MenuAction::None;
        if input.consume_pressed(ModNamespace::CareerGarage, KeyCode::Enter)
            || input.consume_pressed(ModNamespace::CareerGarage, KeyCode::Space)
            || input.consume_pressed(ModNamespace::CareerGarage, KeyCode::PadConfirmA)
        {
            match self.section {
                MenuSection::Jobs => {
                    if let Some(&job) = JobKind::ALL.get(self.selected) {
                        action = MenuAction::StartJob(job);
                    } else {
                        action = MenuAction::EndShift;
                    }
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
                MenuSection::Settings => {
                    if self.selected == 0 {
                        progress.show_job_panel = !progress.show_job_panel;
                        action = MenuAction::ToggleJobPanel(progress.show_job_panel);
                    } else {
                        let next = if progress.pay_multiplier >= 10.0 {
                            0.5
                        } else {
                            (progress.pay_multiplier + 0.5).min(10.0)
                        };
                        progress.set_pay_multiplier(next);
                        action = MenuAction::SetMultiplier(progress.pay_multiplier);
                    }
                }
            }
        }

        (self.render(progress), action)
    }

    pub fn render(&self, progress: &Progress) -> UiFrame {
        let mut frame = UiFrame::empty();
        let (subtitle, items) = match self.section {
            MenuSection::Jobs => {
                let mut list: Vec<UiItem> = JobKind::ALL
                    .iter()
                    .map(|&j| UiItem {
                        id: format!("job_{}", j as u8),
                        label: j.title().to_string(),
                        detail: format!(
                            "Lv.{} ({} rounds) | Base ${}",
                            progress.level(j),
                            progress.rounds(j),
                            j.base_pay()
                        ),
                        enabled: true,
                    })
                    .collect();
                list.push(UiItem {
                    id: "end_shift".into(),
                    label: "End Shift".into(),
                    detail: "Restore saved outfit and stop shift".into(),
                    enabled: true,
                });
                ("Jobs".to_string(), list)
            }
            MenuSection::Showrooms => {
                let stock = crate::showrooms::Showroom::stock(
                    crate::showrooms::ShowroomId::ViceCityCasinoLot,
                    crate::showrooms::RealDate { year: 2026, month: 12, day: 21 },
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
            MenuSection::Settings => (
                "Settings".to_string(),
                vec![
                    UiItem {
                        id: "panel_toggle".into(),
                        label: "Job HUD Panel".into(),
                        detail: if progress.show_job_panel { "On".into() } else { "Off".into() },
                        enabled: true,
                    },
                    UiItem {
                        id: "pay_mult".into(),
                        label: "Pay Multiplier".into(),
                        detail: format!("x{:.1} (0.5–10.0)", progress.pay_multiplier),
                        enabled: true,
                    },
                ],
            ),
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
