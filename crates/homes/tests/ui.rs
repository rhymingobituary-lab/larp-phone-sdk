use larp_homes::i18n::{tr, Language, TextKey};
use larp_homes::ownership::Ownership;
use larp_homes::phone::{HomeUi, HomeView};
use larp_native::ui::ModNamespace;

#[test]
fn supports_all_13_languages_with_english_fallback_and_namespaced_ui() {
    assert_eq!(Language::ALL.len(), 13);
    for lang in Language::ALL {
        assert!(!lang.code().is_empty());
        assert!(!tr(lang, TextKey::TitleHomes).is_empty());
        // Keys without explicit per-language override cleanly fall back to English.
        assert!(!tr(lang, TextKey::QuickWarp).is_empty());
    }

    let own = Ownership::new();
    let frame = HomeUi::render(Language::De, HomeView::Listings, &own, 0);
    let panel = frame.active_panel.unwrap();
    assert_eq!(panel.owner, ModNamespace::Homes);
    assert_eq!(panel.items.len(), 13);
    assert_eq!(panel.title, "Haeuser & Garagen");
}

#[test]
fn each_sinkhole_realty_tab_renders_its_own_distinct_catalog() {
    let own = Ownership::new();

    let homes = HomeUi::render(Language::En, HomeView::Listings, &own, 0)
        .active_panel
        .unwrap();
    let garages = HomeUi::render(Language::En, HomeView::Garages, &own, 0)
        .active_panel
        .unwrap();
    let warp = HomeUi::render(Language::En, HomeView::QuickWarp, &own, 0)
        .active_panel
        .unwrap();
    let decor = HomeUi::render(Language::En, HomeView::Editor, &own, 0)
        .active_panel
        .unwrap();
    let pets = HomeUi::render(Language::En, HomeView::Pets, &own, 0)
        .active_panel
        .unwrap();

    assert_eq!(homes.items.len(), 13);
    assert_eq!(garages.items.len(), 20);
    assert_eq!(warp.items.len(), 13);
    assert_eq!(decor.items.len(), 60);
    assert_eq!(pets.items.len(), 7);
    assert_ne!(garages.items[0].label, homes.items[0].label);
    assert_eq!(pets.items[0].label, "Adopt Dog");
    assert!(garages.items[0].detail.contains("bay"));
}
