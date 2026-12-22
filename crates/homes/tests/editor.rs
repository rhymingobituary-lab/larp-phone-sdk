use larp_homes::actions::{ActionEffect, HomeAction, ItemKind};
use larp_homes::catalog::furniture::{FurnitureCatalog, FurnitureCategory};
use larp_homes::catalog::{HomeId, PropertyCatalog};
use larp_homes::editor::{Editor, EditorError, ObjectId, PlayerState, Transform};

#[test]
fn editor_enforces_bounds_idempotent_respawn_home_actions_and_mission_cleanup() {
    let furn = FurnitureCatalog::default_catalog();
    let indoor_lamp = furn.category(FurnitureCategory::Lighting)[0].model_hash;
    let outdoor_patio = furn.category(FurnitureCategory::Outdoor)[0].model_hash;

    let apt = PropertyCatalog::home(HomeId(1)).unwrap(); // Penthouse: has_yard = false
    let bungalow = PropertyCatalog::home(HomeId(2)).unwrap(); // Bungalow: has_yard = true
    let ok_state = PlayerState { in_mission: false, in_cutscene: false, is_protagonist: true };
    let mission_state = PlayerState { in_mission: true, in_cutscene: false, is_protagonist: true };

    let mut editor = Editor::new();
    editor.open_session(ok_state).unwrap();

    // Outdoor patio item rejected in yardless apartment.
    assert_eq!(
        editor.place(
            &furn,
            apt.id,
            ObjectId(1),
            outdoor_patio,
            Transform { pos: apt.entry, yaw_deg: 0.0, outdoor: true },
            ok_state,
        ),
        Err(EditorError::PlacementDisallowedForZone)
    );

    // Valid indoor placement + duplicate ID rejection.
    editor
        .place(
            &furn,
            bungalow.id,
            ObjectId(10),
            indoor_lamp,
            Transform { pos: bungalow.entry, yaw_deg: 45.0, outdoor: false },
            ok_state,
        )
        .unwrap();
    assert_eq!(
        editor.place(
            &furn,
            bungalow.id,
            ObjectId(10),
            indoor_lamp,
            Transform { pos: bungalow.entry, yaw_deg: 0.0, outdoor: false },
            ok_state,
        ),
        Err(EditorError::DuplicateObjectId(ObjectId(10)))
    );

    // Interior re-entry sync spawns once and NEVER duplicates on repeated calls.
    assert_eq!(editor.sync_interior_props(bungalow.id, |_| Some(501)), 1);
    assert_eq!(editor.sync_interior_props(bungalow.id, |_| Some(502)), 0);

    // Mission entry immediately stops editor and triggers temporary prop cleanup.
    assert!(editor.enforce_player_state(mission_state));
    assert!(!editor.is_session_active());

    // Home actions work in free-roam and bypass in mission/cutscene.
    let mut actions = HomeAction::default();
    assert_eq!(actions.use_item(ItemKind::Wardrobe, ok_state), ActionEffect::OpenedWardrobe);
    assert_eq!(actions.use_item(ItemKind::Lamp, ok_state), ActionEffect::ToggledLamp { on: true });
    assert_eq!(
        actions.use_item(ItemKind::Bed { alarm_hours: 8 }, ok_state),
        ActionEffect::SleptUntilAlarm { hours_advanced: 8 }
    );
    assert_eq!(
        actions.use_item(ItemKind::Radio, mission_state),
        ActionEffect::IgnoredInRestrictedState
    );
}
