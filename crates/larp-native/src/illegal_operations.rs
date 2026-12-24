//! Approximate XY centers of the base-game gang operations and the edition bonus.
//! Source: Open GTA 6 Map by fbritoferreira and contributors, CC BY 4.0.
//! See THIRD-PARTY.md for the pinned source, coordinate conversion and scope.

pub(super) const ILLEGAL_OPERATIONS: &[[f32; 2]] = &[
    [-4502.4, -4435.2], // gang-operation-001: Fishing Shacks
    [-3478.4, -4489.6], // gang-operation-002: Sunrise RV Park
    [-3011.2, -4118.4], // gang-operation-003: Manatee Motel
    [-6387.2, 3216.0], // gang-operation-004: Kingpin Bowling
    [-6499.2, 3558.4], // gang-operation-005: June Warehouse
    [-6860.8, 3958.4], // gang-operation-006: La Cascara Motel
    [-6556.8, 4339.2], // gang-operation-007: Brooks Boatworks
    [-6361.6, 4323.2], // gang-operation-008: Robbery Opportunity - Kolts & Associates
    [-2476.8, -3408.0], // gang-operation-009: M7: Nova Auto Junkyard
    [-1356.8, 7113.6], // gang-operation-010: Robbery Opportunity - M7
    [-5356.8, -3136.0], // gang-operation-011: Palmer Fishing Warehouse
    [-1196.8, 3721.6], // gang-operation-012: Farm Fix Meth Lab
    [-2012.8, 3916.8], // gang-operation-013: Robbery Opportunity
    [-3020.8, 3964.8], // gang-operation-014: Irons Building Supply
    [-390.4, 1920.0], // gang-operation-015: Sound4Sound Studio
    [-784.0, 1705.6], // gang-operation-016: San4San: La Perle Trap House
    [-995.2, 1491.2], // gang-operation-017: Robbery Opportunity - San4San
    [-1264.0, 1203.2], // gang-operation-018: JanJak’s Garage
    [-1334.4, 700.8], // gang-operation-019: Robbery Opportunity - San4San
    [-1683.2, -1971.2], // gang-operation-020: PTT Youngin$: Kamar Devon Community Center
    [-1715.2, -2160.0], // gang-operation-021: PTT Youngin$: Southside Trap House
    [-1417.6, 179.2], // gang-operation-022: Robbery Opportunity - The Guardia Brothers
    [-1129.6, 387.2], // gang-operation-023: Casa Guardia
    [-1539.2, 579.2], // gang-operation-024: Robbery Opportunity - The Guardia Brothers
    [-2454.4, -5984.0], // gang-operation-025: Exotic Animals Front
    [-1427.2, -1344.0], // gang-operation-026: Slator Towing Inc
    [124.8, 358.4], // gang-operation-027: Chatfield Storage & Logistics
    [-2342.4, 691.2], // gang-operation-028: Leonida Carrier Warehouse
    [-1062.4, 1260.8], // gang-operation-029: Cigar Import Front
    [-3379.2, 2822.4], // gang-operation-030: Gas Station Meth Front
    [-6336.0, 3283.2], // gang-operation-031: Backroom Weed Front
    [-3891.2, 8595.2], // gang-operation-032: Carter Mining Boathouse
    [-4713.6, 4150.4], // gang-operation-033: Criminals: Walker Farm
    [-2764.8, 4064.0], // gang-operation-034: Final Chapter: Hog Stars Garage
    [496.0, 1212.8], // gang-operation-036: Criminals: Vespucci Mansion
    [1817.6, 601.6], // gang-operation-037: Criminals: Ocean Beach Lab
    [-5340.8, -1168.0], // gang-operation-038: Criminals: Industrial Weed Grow
    [-1705.6, -1817.6], // gang-operation-039: PTT Youngin$: Illegal Goods Store
    [-4947.2, -2547.2], // gang-operation-041: Criminals: Mill Station Radar Base
    [-4576.0, -2937.6], // gang-operation-042: La Polilla Negra: Watson Bay Safehouse
    [-4204.0, 1924.0], // gang-operation-046: Small Weed Farm
];
