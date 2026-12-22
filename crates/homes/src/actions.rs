//! Interactive home actions: wardrobe, lamps, bed/alarm, radio/TV, and doors/curtains.

use crate::editor::PlayerState;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ItemKind {
    Wardrobe,
    Lamp,
    Bed { alarm_hours: u8 },
    Radio,
    Television,
    DoorOrCurtain,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActionEffect {
    IgnoredInRestrictedState,
    OpenedWardrobe,
    ToggledLamp { on: bool },
    SleptUntilAlarm { hours_advanced: u8 },
    ToggledRadio { on: bool },
    ToggledTv { on: bool },
    ToggledOpening { open: bool },
}

#[derive(Debug, Clone, Default)]
pub struct HomeAction {
    pub lamp_on: bool,
    pub radio_on: bool,
    pub tv_on: bool,
    pub opening_open: bool,
}

impl HomeAction {
    pub fn use_item(&mut self, item: ItemKind, state: PlayerState) -> ActionEffect {
        if !state.can_edit() {
            return ActionEffect::IgnoredInRestrictedState;
        }
        match item {
            ItemKind::Wardrobe => ActionEffect::OpenedWardrobe,
            ItemKind::Lamp => {
                self.lamp_on = !self.lamp_on;
                ActionEffect::ToggledLamp { on: self.lamp_on }
            }
            ItemKind::Bed { alarm_hours } => ActionEffect::SleptUntilAlarm {
                hours_advanced: alarm_hours.clamp(1, 24),
            },
            ItemKind::Radio => {
                self.radio_on = !self.radio_on;
                ActionEffect::ToggledRadio { on: self.radio_on }
            }
            ItemKind::Television => {
                self.tv_on = !self.tv_on;
                ActionEffect::ToggledTv { on: self.tv_on }
            }
            ItemKind::DoorOrCurtain => {
                self.opening_open = !self.opening_open;
                ActionEffect::ToggledOpening {
                    open: self.opening_open,
                }
            }
        }
    }
}
