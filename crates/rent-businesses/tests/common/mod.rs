use larp_rent_businesses::catalog::{
    Catalog, Point, PriceTier, PropertyEntry, PropertyId, PropertyKind,
};

pub fn test_catalog(size: u32) -> Catalog {
    Catalog::filter_eligible(
        (1..=size)
            .map(|id| PropertyEntry {
                id: PropertyId(id),
                name: format!("Test listing {id}"),
                neighborhood: "Test neighborhood",
                tier: PriceTier::Town,
                kind: match id {
                    1 => PropertyKind::House,
                    2 => PropertyKind::Club,
                    _ => PropertyKind::Bar,
                },
                position: Point::new(id as f32 * 35.0, 10.0, 5.0),
                price: 100_000,
                daily_rent: 4_000,
                address: String::new(),
            })
            .collect(),
    )
}
