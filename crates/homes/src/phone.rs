//! Homes phone & pause UI rendering (listings, garages, editor, quick-warp, pets).

use larp_native::ui::{ModNamespace, UiFrame, UiItem, UiPanel};

use crate::catalog::furniture::FurnitureCatalog;
use crate::catalog::garages::GARAGES;
use crate::catalog::homes::HOMES;
use crate::catalog::PropertyRef;
use crate::i18n::{tr, Language, TextKey};
use crate::ownership::Ownership;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HomeView {
    Listings,
    Garages,
    Editor,
    QuickWarp,
    Pets,
}

pub const PET_MENU_ENTRIES: [(&str, &str, &str); 7] = [
    ("pet_dog", "Adopt Dog", "Companion follows at owned home | Adopt"),
    ("pet_cat", "Adopt Cat", "Companion lounges at owned home | Adopt"),
    ("pet_rehome", "Rehome Active Pet", "Release current dog or cat | Rehome"),
    ("farm_chicken", "Yard Chicken", "Requires home with yard | Place"),
    ("farm_pig", "Yard Pig", "Requires home with yard | Place"),
    ("farm_goat", "Yard Goat", "Requires home with yard | Place"),
    ("farm_cow", "Yard Cow", "Requires home with yard | Place"),
];

pub struct HomeUi;

impl HomeUi {
    pub fn item_count(view: HomeView) -> usize {
        match view {
            HomeView::Listings | HomeView::QuickWarp => HOMES.len(),
            HomeView::Garages => GARAGES.len(),
            HomeView::Editor => FurnitureCatalog::default_catalog().all().len().min(60),
            HomeView::Pets => PET_MENU_ENTRIES.len(),
        }
    }

    pub fn render(lang: Language, view: HomeView, ownership: &Ownership, selected: usize) -> UiFrame {
        let mut frame = UiFrame::empty();
        let subtitle = match view {
            HomeView::Listings => tr(lang, TextKey::Listings),
            HomeView::Garages => tr(lang, TextKey::Garages),
            HomeView::Editor => tr(lang, TextKey::FurnitureEditor),
            HomeView::QuickWarp => tr(lang, TextKey::QuickWarp),
            HomeView::Pets => tr(lang, TextKey::PetsAndFarm),
        };
        let items: Vec<UiItem> = match view {
            HomeView::Listings => HOMES
                .iter()
                .map(|h| {
                    let owned = ownership.is_owned(PropertyRef::Home(h.id));
                    UiItem {
                        id: h.code.to_string(),
                        label: h.name.to_string(),
                        detail: format!(
                            "{} | ${} | {}",
                            h.district,
                            h.price,
                            if owned { "Owned" } else { tr(lang, TextKey::Buy) }
                        ),
                        enabled: true,
                    }
                })
                .collect(),
            HomeView::Garages => GARAGES
                .iter()
                .map(|g| {
                    let owned = ownership.is_owned(PropertyRef::Garage(g.id));
                    UiItem {
                        id: g.code.to_string(),
                        label: g.name.to_string(),
                        detail: format!(
                            "{} ({} bay{}) | ${} | {}",
                            g.district,
                            g.capacity,
                            if g.capacity == 1 { "" } else { "s" },
                            g.price,
                            if owned { "Owned" } else { tr(lang, TextKey::Buy) }
                        ),
                        enabled: true,
                    }
                })
                .collect(),
            HomeView::QuickWarp => HOMES
                .iter()
                .map(|h| {
                    let owned = ownership.is_owned(PropertyRef::Home(h.id));
                    UiItem {
                        id: format!("warp_{}", h.code),
                        label: h.name.to_string(),
                        detail: format!(
                            "{} ({}) | Warp",
                            h.district,
                            if owned { "Owned" } else { "Preview" }
                        ),
                        enabled: true,
                    }
                })
                .collect(),
            HomeView::Editor => FurnitureCatalog::default_catalog()
                .all()
                .iter()
                .take(60)
                .map(|f| UiItem {
                    id: f.model_name.clone(),
                    label: f.display_name.clone(),
                    detail: format!("{:?} | Place", f.category),
                    enabled: true,
                })
                .collect(),
            HomeView::Pets => PET_MENU_ENTRIES
                .iter()
                .map(|(id, label, detail)| UiItem {
                    id: (*id).to_string(),
                    label: (*label).to_string(),
                    detail: (*detail).to_string(),
                    enabled: true,
                })
                .collect(),
        };
        let clamped = selected.min(items.len().saturating_sub(1));
        let _ = frame.set_panel(UiPanel {
            owner: ModNamespace::Homes,
            title: tr(lang, TextKey::TitleHomes).to_string(),
            subtitle: subtitle.to_string(),
            selected_index: clamped,
            items,
            footer_hint: "Enter: Select | Back: Close".to_string(),
        });
        frame
    }
}
