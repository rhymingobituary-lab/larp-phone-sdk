use std::collections::HashSet;

use larp_homes::catalog::furniture::{FurnitureCatalog, FurnitureCategory};
use larp_homes::catalog::garages::{total_spaces, GARAGES};
use larp_homes::catalog::homes::HOMES;

#[test]
fn catalogs_cover_13_homes_20_garages_22_spaces_and_over_400_furniture_models() {
    assert_eq!(HOMES.len(), 13);
    assert_eq!(GARAGES.len(), 20);
    assert_eq!(total_spaces(), 22);

    let home_ids: HashSet<_> = HOMES.iter().map(|h| h.id).collect();
    assert_eq!(home_ids.len(), 13);

    let garage_ids: HashSet<_> = GARAGES.iter().map(|g| g.id).collect();
    assert_eq!(garage_ids.len(), 20);

    let mut all_spaces = HashSet::new();
    for g in &GARAGES {
        for s in g.space_ids() {
            assert!(all_spaces.insert(s), "duplicate parking space {:?}", s);
        }
    }
    assert_eq!(all_spaces.len(), 22);

    let furn = FurnitureCatalog::default_catalog();
    assert!(furn.all().len() >= 400, "expected >=400 furniture models, got {}", furn.all().len());
    let hashes: HashSet<u64> = furn.all().iter().map(|f| f.model_hash).collect();
    assert_eq!(hashes.len(), furn.all().len(), "all furniture hashes must be unique");
    assert!(!furn.category(FurnitureCategory::Seating).is_empty());
    assert!(!furn.category(FurnitureCategory::Outdoor).is_empty());
}
