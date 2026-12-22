use larp_native::hook::{
    classify_site, encode_abs_jmp_patch, OwnedDetourHeader, OwnedTickHub, PatchTransaction,
    SiteState, HookError, DETOUR_MAGIC, DETOUR_PROTOCOL_VERSION,
};
use larp_native::profile;

#[test]
fn classifies_stock_prologue_known_owned_detour_and_unknown_detour() {
    let stock = profile::EXPECTED_SCRIPT_TICK_PROLOGUE;

    // 1. Exact stock prologue -> Stock
    assert_eq!(
        classify_site(&stock, &stock, profile::RVA_SCRIPT_TICK, |_| None),
        SiteState::Stock
    );

    // 2. Known owned detour -> Owned(hub_ptr)
    let mut hub = OwnedTickHub::new(profile::RVA_SCRIPT_TICK);
    let hub_ptr: *mut OwnedTickHub = &mut hub;
    let header = OwnedDetourHeader::new(profile::RVA_SCRIPT_TICK, hub_ptr);
    let fake_detour_entry = 0x0000_7FF0_0000_1040u64;
    let owned_patch = encode_abs_jmp_patch(fake_detour_entry, stock.len()).unwrap();

    let state = classify_site(&owned_patch, &stock, profile::RVA_SCRIPT_TICK, |entry| {
        if entry == fake_detour_entry {
            Some(header)
        } else {
            None
        }
    });
    assert_eq!(state, SiteState::Owned(hub_ptr));

    // 3. Unknown E9 relative jump -> UnknownDetour
    let mut e9_patch = stock;
    e9_patch[0] = 0xE9;
    e9_patch[1..5].copy_from_slice(&[0x11, 0x22, 0x33, 0x44]);
    assert_eq!(
        classify_site(&e9_patch, &stock, profile::RVA_SCRIPT_TICK, |_| None),
        SiteState::UnknownDetour
    );

    // 4. FF 25 jump to a target without valid LARPMOD1 header -> UnknownDetour
    let foreign_patch = encode_abs_jmp_patch(0x0000_7FF0_1234_5678, stock.len()).unwrap();
    assert_eq!(
        classify_site(&foreign_patch, &stock, profile::RVA_SCRIPT_TICK, |_| None),
        SiteState::UnknownDetour
    );

    // 5. Header with wrong protocol version or wrong site_rva -> UnknownDetour
    let mut bad_ver = header;
    bad_ver.protocol_version = DETOUR_PROTOCOL_VERSION + 1;
    assert_eq!(
        classify_site(&owned_patch, &stock, profile::RVA_SCRIPT_TICK, |_| Some(bad_ver)),
        SiteState::UnknownDetour
    );

    let mut bad_magic = header;
    bad_magic.magic = *b"OTHERMOD";
    assert_ne!(bad_magic.magic, DETOUR_MAGIC);
    assert_eq!(
        classify_site(&owned_patch, &stock, profile::RVA_SCRIPT_TICK, |_| Some(bad_magic)),
        SiteState::UnknownDetour
    );
}

#[test]
fn partial_patch_failure_rolls_back_all_prior_sites() {
    let mut site_a = [0x11u8; 19];
    let mut site_b = [0x22u8; 19];
    let mut site_c = [0x33u8; 19];

    let patch_a = [0xAAu8; 19];
    let patch_b = [0xBBu8; 19];
    let patch_c = [0xCCu8; 19];

    let mut tx = PatchTransaction::new();
    // Site A and B match expected bytes; Site C has unexpected bytes (simulating another mod's detour).
    let result = tx.apply_all(&mut [
        (&mut site_a[..], &[0x11u8; 19][..], &patch_a[..]),
        (&mut site_b[..], &[0x22u8; 19][..], &patch_b[..]),
        (&mut site_c[..], &[0x99u8; 19][..], &patch_c[..]),
    ]);

    assert_eq!(result, Err(HookError::UnknownDetour));
    // Every previously patched site MUST be rolled back to its exact original bytes.
    assert_eq!(site_a, [0x11u8; 19]);
    assert_eq!(site_b, [0x22u8; 19]);
    assert_eq!(site_c, [0x33u8; 19]);
}
