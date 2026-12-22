use larp_rent_businesses::catalog::{Catalog, PropertyKind};
use larp_rent_businesses::takeover::{
    TakeoverAction, TakeoverEvent, TakeoverManager, TakeoverPhase, DAILY_TAKEOVER_CHANCE,
};

#[test]
fn takeover_enforces_chance_business_only_single_active_and_police_exclusion() {
    let cat = Catalog::default_leonida();
    let house = cat.all().iter().find(|e| e.kind == PropertyKind::House).unwrap().id;
    let biz1 = cat.all().iter().find(|e| e.kind == PropertyKind::Club).unwrap().id;
    let biz2 = cat.all().iter().find(|e| e.kind == PropertyKind::Bar).unwrap().id;

    let mut mgr = TakeoverManager::new();

    // Roll >= 5% never triggers.
    assert!(mgr.roll(1, &cat, &[biz1], DAILY_TAKEOVER_CHANCE, 0).is_none());

    // Houses are never eligible for takeovers.
    assert!(mgr.roll(1, &cat, &[house], 0.01, 0).is_none());

    // Eligible business triggers takeover with 2 property guards; no hideout police exclusion yet.
    let (active, actions) = mgr.roll(1, &cat, &[house, biz1, biz2], 0.02, 0).unwrap();
    assert_eq!(active.property_id, biz1);
    assert_eq!(active.phase, TakeoverPhase::PropertyGuarded { guards_remaining: 2 });
    assert_eq!(actions, vec![TakeoverAction::SpawnPropertyGuards { property_id: biz1, count: 2 }]);
    assert_eq!(mgr.suspended_property(), Some(biz1));
    assert!(mgr.police_exclusion().is_none(), "normal police must apply at property");

    // Second simultaneous takeover is blocked while one is active.
    assert!(mgr.roll(2, &cat, &[biz2], 0.01, 0).is_none());

    // Neutralizing both guards transitions to body loot.
    assert!(mgr.handle_event(TakeoverEvent::GuardNeutralized).is_empty());
    assert_eq!(
        mgr.handle_event(TakeoverEvent::GuardNeutralized),
        vec![TakeoverAction::PromptLootGuardBody { property_id: biz1 }]
    );

    // Looting body marks hideout and enables police exclusion tag for the hideout fight.
    let hideout_actions = mgr.handle_event(TakeoverEvent::GuardBodyLooted);
    assert!(matches!(hideout_actions[0], TakeoverAction::MarkHideoutAndSpawnBoss { .. }));
    assert!(mgr.police_exclusion().is_some(), "hideout boss fight must expose police exclusion");

    // Boss defeated clears hideout and restores rent.
    let end_actions = mgr.handle_event(TakeoverEvent::BossNeutralized);
    assert!(end_actions.contains(&TakeoverAction::RestoreRent { property_id: biz1 }));
    assert!(mgr.active().is_none());
    assert!(mgr.police_exclusion().is_none());
}
