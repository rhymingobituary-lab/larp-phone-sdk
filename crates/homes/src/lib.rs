//! Homestead phone shortcut and legacy property types (`larp_homes.dll`).

pub mod actions;
pub mod catalog;
pub mod editor;
pub mod i18n;
pub mod map;
pub mod ownership;
pub mod parking;
pub mod payment;
pub mod pets;
pub mod phone;

use larp_native::money::MoneyJournal;
use larp_native::ui::ModNamespace;

use crate::actions::HomeAction;
use crate::catalog::furniture::FurnitureCatalog;
use crate::editor::Editor;
use crate::i18n::Language;
use crate::map::HomeMapPins;
use crate::ownership::Ownership;
use crate::parking::Parking;
use crate::pets::{Farm, Pets};

pub struct HomesMod {
    pub furniture_catalog: FurnitureCatalog,
    pub ownership: Ownership,
    pub journal: MoneyJournal,
    pub editor: Editor,
    pub actions: HomeAction,
    pub parking: Parking,
    pub pets: Pets,
    pub farm: Farm,
    pub pins: HomeMapPins,
    pub language: Language,
}

impl HomesMod {
    pub fn new(language: Language) -> Self {
        Self {
            furniture_catalog: FurnitureCatalog::default_catalog(),
            ownership: Ownership::new(),
            journal: MoneyJournal::new(ModNamespace::Homes),
            editor: Editor::new(),
            actions: HomeAction::default(),
            parking: Parking::new(),
            pets: Pets::new(),
            farm: Farm::new(),
            pins: HomeMapPins::default(),
            language,
        }
    }
}

#[cfg(any(windows, test))]
mod launch_flow;
#[cfg(windows)]
mod homestead_shortcut;

larp_native::define_dll_entry!(homestead_shortcut::start_dll);
