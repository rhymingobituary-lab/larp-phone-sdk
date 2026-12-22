use std::ptr::NonNull;

use larp_native::bootstrap::{run_bootstrap_loop, BootstrapConfig, BootstrapOutcome};
use larp_native::hook::{encode_abs_jmp_patch, OwnedDetourHeader, OwnedTickHub};
use larp_native::image::{
    are_imports_bound, parse_pe_headers, BuildProfile, GameImage, ProbeError,
};
use larp_native::profile;

/// Builds a minimal synthetic PE32+ x86_64 image buffer with configurable timestamp,
/// SizeOfImage, optional import table layout (normal or LARP backward-from-terminator),
/// and optional bytes written at a given RVA.
fn build_synthetic_pe(
    buf_len: usize,
    timestamp: u32,
    size_of_image: u32,
    machine: u16,
    opt_magic: u16,
) -> Vec<u8> {
    let mut img = vec![0u8; buf_len];
    // DOS header
    img[0..2].copy_from_slice(b"MZ");
    let pe_off: u32 = 0x80;
    img[0x3C..0x40].copy_from_slice(&pe_off.to_le_bytes());

    let p = pe_off as usize;
    img[p..p + 4].copy_from_slice(b"PE\0\0");
    // COFF FileHeader (20 bytes at p+4)
    img[p + 4..p + 6].copy_from_slice(&machine.to_le_bytes());
    img[p + 6..p + 8].copy_from_slice(&1u16.to_le_bytes()); // NumberOfSections
    img[p + 8..p + 12].copy_from_slice(&timestamp.to_le_bytes());
    img[p + 20..p + 22].copy_from_slice(&0xF0u16.to_le_bytes()); // SizeOfOptionalHeader (PE32+ = 240)
    img[p + 22..p + 24].copy_from_slice(&0x2022u16.to_le_bytes()); // Characteristics (DLL | EXECUTABLE_IMAGE | LARGE_ADDRESS_AWARE)

    // OptionalHeader64 at p+24
    let opt = p + 24;
    img[opt..opt + 2].copy_from_slice(&opt_magic.to_le_bytes());
    img[opt + 16..opt + 20].copy_from_slice(&0x1000u32.to_le_bytes()); // AddressOfEntryPoint
    img[opt + 56..opt + 60].copy_from_slice(&size_of_image.to_le_bytes());
    img[opt + 108..opt + 112].copy_from_slice(&16u32.to_le_bytes()); // NumberOfRvaAndSizes
    img
}

/// Populates an import descriptor for `KERNEL32.dll` importing `LoadLibraryExA` and
/// `GetProcAddress`. When `larp_terminator_style` is true, the PE import directory RVA
/// points at the zeroed terminator descriptor immediately AFTER the valid descriptor
/// (matching `larp-loader::prepare`).
fn attach_imports(
    img: &mut [u8],
    bound: bool,
    larp_terminator_style: bool,
) {
    let pe_off = u32::from_le_bytes(img[0x3C..0x40].try_into().unwrap()) as usize;
    let opt = pe_off + 24;
    // DataDirectory[1] (IMAGE_DIRECTORY_ENTRY_IMPORT) is at opt + 112 + 8 = opt + 120
    let desc_rva: u32 = 0x400;
    let term_rva: u32 = desc_rva + 20;
    let dir_rva = if larp_terminator_style { term_rva } else { desc_rva };
    img[opt + 120..opt + 124].copy_from_slice(&dir_rva.to_le_bytes());
    img[opt + 124..opt + 128].copy_from_slice(&40u32.to_le_bytes());

    let dll_name_rva: u32 = 0x500;
    let ilt_rva: u32 = 0x520;
    let iat_rva: u32 = 0x560;
    let name1_rva: u32 = 0x5A0;
    let name2_rva: u32 = 0x5C0;

    // IMAGE_IMPORT_DESCRIPTOR (20 bytes)
    let d = desc_rva as usize;
    img[d..d + 4].copy_from_slice(&ilt_rva.to_le_bytes()); // OriginalFirstThunk
    img[d + 12..d + 16].copy_from_slice(&dll_name_rva.to_le_bytes()); // Name
    img[d + 16..d + 20].copy_from_slice(&iat_rva.to_le_bytes()); // FirstThunk
    // Terminator at term_rva is already 20 zero bytes.

    img[dll_name_rva as usize..dll_name_rva as usize + 13].copy_from_slice(b"KERNEL32.dll\0");
    // IMAGE_IMPORT_BY_NAME: 2-byte hint + NUL-terminated ASCII name
    img[name1_rva as usize + 2..name1_rva as usize + 2 + 15].copy_from_slice(b"LoadLibraryExA\0");
    img[name2_rva as usize + 2..name2_rva as usize + 2 + 15].copy_from_slice(b"GetProcAddress\0");

    // ILT entries (64-bit)
    img[ilt_rva as usize..ilt_rva as usize + 8].copy_from_slice(&(name1_rva as u64).to_le_bytes());
    img[ilt_rva as usize + 8..ilt_rva as usize + 16]
        .copy_from_slice(&(name2_rva as u64).to_le_bytes());

    // IAT entries: unbound holds same RVA as ILT; bound holds fake executable address
    let iat1: u64 = if bound { 0x7FF8_0001_1000 } else { name1_rva as u64 };
    let iat2: u64 = if bound { 0x7FF8_0001_2000 } else { name2_rva as u64 };
    img[iat_rva as usize..iat_rva as usize + 8].copy_from_slice(&iat1.to_le_bytes());
    img[iat_rva as usize + 8..iat_rva as usize + 16].copy_from_slice(&iat2.to_le_bytes());
}

#[test]
fn parses_valid_pe32_plus_headers() {
    let img = build_synthetic_pe(
        0x2000,
        profile::EXPECTED_PE_TIMESTAMP,
        profile::EXPECTED_PE_SIZE_OF_IMAGE,
        0x8664,
        0x020B,
    );
    let info = parse_pe_headers(&img).expect("valid PE32+ header should parse");
    assert_eq!(info.timestamp, profile::EXPECTED_PE_TIMESTAMP);
    assert_eq!(info.size_of_image, profile::EXPECTED_PE_SIZE_OF_IMAGE);
    assert_eq!(info.entry_point_rva, 0x1000);
    assert!(info.is_dll);
}

#[test]
fn rejects_wrong_timestamp_size_and_architecture() {
    let bad_ts = build_synthetic_pe(0x2000, 0xDEAD_BEEF, 0x2000, 0x8664, 0x020B);
    let profile = BuildProfile {
        expected_module_name: "larp-image-test.dll",
        timestamp: profile::EXPECTED_PE_TIMESTAMP,
        size_of_image: 0x2000,
        required_signature: None,
    };
    let mut bad_ts_mut = bad_ts;
    let base = NonNull::new(bad_ts_mut.as_mut_ptr()).unwrap();
    let err = unsafe { GameImage::from_memory_region(base, bad_ts_mut.len(), "larp-image-test.dll", &profile) }
        .unwrap_err();
    assert_eq!(
        err,
        ProbeError::TimestampMismatch {
            expected: profile::EXPECTED_PE_TIMESTAMP,
            actual: 0xDEAD_BEEF,
        }
    );

    let mut bad_size = build_synthetic_pe(0x2000, profile::EXPECTED_PE_TIMESTAMP, 0x3000, 0x8664, 0x020B);
    let base2 = NonNull::new(bad_size.as_mut_ptr()).unwrap();
    let err2 = unsafe { GameImage::from_memory_region(base2, bad_size.len(), "larp-image-test.dll", &profile) }
        .unwrap_err();
    assert_eq!(
        err2,
        ProbeError::SizeOfImageMismatch {
            expected: 0x2000,
            actual: 0x3000,
        }
    );

    let bad_arch = build_synthetic_pe(0x2000, profile::EXPECTED_PE_TIMESTAMP, 0x2000, 0x014C, 0x010B);
    assert_eq!(parse_pe_headers(&bad_arch).unwrap_err(), ProbeError::UnsupportedArchitecture);
}

#[test]
fn verifies_signatures_and_rejects_mismatch_or_out_of_bounds() {
    let mut img = build_synthetic_pe(0x2000, profile::EXPECTED_PE_TIMESTAMP, 0x2000, 0x8664, 0x020B);
    let rva: u32 = 0x1200;
    img[rva as usize..rva as usize + profile::EXPECTED_SCRIPT_TICK_PROLOGUE.len()]
        .copy_from_slice(&profile::EXPECTED_SCRIPT_TICK_PROLOGUE);

    let profile = BuildProfile {
        expected_module_name: "larp-image-test.dll",
        timestamp: profile::EXPECTED_PE_TIMESTAMP,
        size_of_image: 0x2000,
        required_signature: Some((rva, &profile::EXPECTED_SCRIPT_TICK_PROLOGUE)),
    };
    let base = NonNull::new(img.as_mut_ptr()).unwrap();
    let game = unsafe {
        GameImage::from_memory_region(base, img.len(), "larp-image-test.dll", &profile)
    }
    .expect("matching fixture should validate");

    let ptr = game
        .check(rva, &profile::EXPECTED_SCRIPT_TICK_PROLOGUE)
        .expect("matching signature should return NonNull");
    assert_eq!(ptr.as_ptr() as usize, img.as_ptr() as usize + rva as usize);

    // Mismatched byte
    let mut wrong = profile::EXPECTED_SCRIPT_TICK_PROLOGUE;
    wrong[0] = 0x90;
    assert_eq!(game.check(rva, &wrong).unwrap_err(), ProbeError::SignatureMismatch { rva });

    // Out of bounds
    assert_eq!(
        game.check(0x1FF8, &[0x41; 16]).unwrap_err(),
        ProbeError::RvaOutOfBounds {
            rva: 0x1FF8,
            len: 16,
            image_size: 0x2000,
        }
    );
}

#[test]
fn detects_bound_and_unbound_imports_in_standard_and_larp_layouts() {
    let is_exec = |addr: u64| (0x7FF8_0000_0000..0x7FF9_0000_0000).contains(&addr);

    for larp_style in [false, true] {
        let mut unbound = build_synthetic_pe(0x2000, 1, 0x2000, 0x8664, 0x020B);
        attach_imports(&mut unbound, false, larp_style);
        assert!(
            !are_imports_bound(&unbound, &["LoadLibraryExA", "GetProcAddress"], is_exec),
            "unbound imports must return false (larp_style={larp_style})"
        );

        let mut bound = build_synthetic_pe(0x2000, 1, 0x2000, 0x8664, 0x020B);
        attach_imports(&mut bound, true, larp_style);
        assert!(
            are_imports_bound(&bound, &["LoadLibraryExA", "GetProcAddress"], is_exec),
            "bound imports must return true (larp_style={larp_style})"
        );
    }
}

#[test]
fn bootstrap_waits_for_image_and_stays_inactive_on_mismatch() {
    let mut img = build_synthetic_pe(0x2000, profile::EXPECTED_PE_TIMESTAMP, 0x2000, 0x8664, 0x020B);
    let profile = BuildProfile {
        expected_module_name: "larp-image-test.dll",
        timestamp: profile::EXPECTED_PE_TIMESTAMP,
        size_of_image: 0x2000,
        required_signature: None,
    };

    // Case 1: Image appears on 3rd poll (first ModuleNotFound, then ImportsNotBound, then Ok).
    let mut attempts = 0u32;
    let mut started = 0u32;
    let outcome = run_bootstrap_loop(
        BootstrapConfig {
            poll_interval_ms: 10,
            max_wait_ms: 100,
        },
        || {
            attempts += 1;
            match attempts {
                1 => Err(ProbeError::ModuleNotFound),
                2 => Err(ProbeError::ImportsNotBound),
                _ => {
                    let base = NonNull::new(img.as_mut_ptr()).unwrap();
                    unsafe { GameImage::from_memory_region(base, img.len(), "larp-image-test.dll", &profile) }
                }
            }
        },
        |_ms| {},
        |_game| {
            started += 1;
        },
    );
    assert_eq!(outcome, BootstrapOutcome::Started);
    assert_eq!(attempts, 3);
    assert_eq!(started, 1);

    // Case 2: Wrong game build fails closed immediately without invoking start.
    let mut started_mismatch = 0u32;
    let outcome_mismatch = run_bootstrap_loop(
        BootstrapConfig {
            poll_interval_ms: 10,
            max_wait_ms: 100,
        },
        || {
            Err(ProbeError::TimestampMismatch {
                expected: 1,
                actual: 2,
            })
        },
        |_ms| {},
        |_game| {
            started_mismatch += 1;
        },
    );
    assert_eq!(
        outcome_mismatch,
        BootstrapOutcome::InactiveMismatch(ProbeError::TimestampMismatch {
            expected: 1,
            actual: 2,
        })
    );
    assert_eq!(started_mismatch, 0);
}

#[test]
fn accepts_verified_owned_detour_at_required_signature_and_rejects_unknown() {
    let mut img = build_synthetic_pe(0x2000, profile::EXPECTED_PE_TIMESTAMP, 0x2000, 0x8664, 0x020B);
    let rva: u32 = 0x1200;
    let fake_entry: u64 = 0x0000_7FF0_0001_0040;
    let owned_patch =
        encode_abs_jmp_patch(fake_entry, profile::EXPECTED_SCRIPT_TICK_PROLOGUE.len()).unwrap();
    img[rva as usize..rva as usize + owned_patch.len()].copy_from_slice(&owned_patch);

    let mut hub = OwnedTickHub::new(rva);
    let header = OwnedDetourHeader::new(rva, &mut hub as *mut OwnedTickHub);
    let profile = BuildProfile {
        expected_module_name: "larp-image-test.dll",
        timestamp: profile::EXPECTED_PE_TIMESTAMP,
        size_of_image: 0x2000,
        required_signature: Some((rva, &profile::EXPECTED_SCRIPT_TICK_PROLOGUE)),
    };

    // Sibling DLL validates cleanly when the site holds a verified LARPMOD1 detour.
    let base = NonNull::new(img.as_mut_ptr()).unwrap();
    let ok = unsafe {
        GameImage::from_memory_region_with_header_reader(
            base,
            img.len(),
            "larp-image-test.dll",
            &profile,
            |entry, site_rva| (entry == fake_entry && site_rva == rva).then_some(header),
        )
    };
    assert!(ok.is_ok(), "trailing sibling DLL must accept verified owned detour: {ok:?}");

    // Unknown detour (missing/invalid header) still fails closed with SignatureMismatch.
    let err = unsafe {
        GameImage::from_memory_region_with_header_reader(
            base,
            img.len(),
            "larp-image-test.dll",
            &profile,
            |_entry, _site_rva| None,
        )
    }
    .unwrap_err();
    assert_eq!(err, ProbeError::SignatureMismatch { rva });
}
