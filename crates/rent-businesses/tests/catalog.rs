use std::collections::HashSet;

use larp_rent_businesses::address::Address;
use larp_rent_businesses::catalog::{Catalog, Point, PriceTier, PropertyEntry, PropertyId, PropertyKind};

#[test]
fn catalog_has_over_500_unique_eligible_properties_and_excludes_banks() {
    let cat = Catalog::default_leonida();
    assert!(cat.len() > 500, "expected >500 properties, got {}", cat.len());

    let mut ids = HashSet::new();
    for entry in cat.all() {
        assert!(ids.insert(entry.id));
        assert!(entry.kind.is_purchasable());
        assert_ne!(entry.kind, PropertyKind::Bank);
        assert!(entry.price > 0);
        assert!(entry.daily_rent > 0);
        assert!(!entry.address.is_empty());
    }

    // Neighborhood tier ordering: Prime > City > Town > Countryside for same business kind.
    let prime_rest = cat
        .all()
        .iter()
        .find(|e| e.tier == PriceTier::Prime && e.kind == PropertyKind::Restaurant)
        .unwrap();
    let country_rest = cat
        .all()
        .iter()
        .find(|e| e.tier == PriceTier::Countryside && e.kind == PropertyKind::Restaurant)
        .unwrap();
    assert!(prime_rest.price > country_rest.price);

    // Explicit bank exclusion filter.
    let filtered = Catalog::filter_eligible(vec![
        PropertyEntry {
            id: PropertyId(999),
            name: "First Leonida Bank".into(),
            neighborhood: "Downtown Vice",
            tier: PriceTier::Prime,
            kind: PropertyKind::Bank,
            position: Point::new(0.0, 0.0, 0.0),
            price: 500_000,
            daily_rent: 20_000,
            address: Address::for_point(Point::new(0.0, 0.0, 0.0)),
        },
        prime_rest.clone(),
    ]);
    assert_eq!(filtered.len(), 1);
    assert!(filtered.get(PropertyId(999)).is_none());

    // Nearest listings are sorted by distance and capped to 40.
    let nearest40 = cat.nearest_for_sale(Point::new(1450.0, -950.0, 11.0), &HashSet::new(), 40);
    assert_eq!(nearest40.len(), 40);
    for w in nearest40.windows(2) {
        assert!(w[0].1 <= w[1].1);
    }
}
