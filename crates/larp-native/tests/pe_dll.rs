use larp_native::image::{audit_pe_dll, PeAuditError};

fn build_synthetic_dll(imported_dlls: &[&str], entry_rva: u32, is_dll: bool) -> Vec<u8> {
    let mut img = vec![0u8; 0x3000];
    img[0..2].copy_from_slice(b"MZ");
    let pe_off: u32 = 0x80;
    img[0x3C..0x40].copy_from_slice(&pe_off.to_le_bytes());

    let p = pe_off as usize;
    img[p..p + 4].copy_from_slice(b"PE\0\0");
    img[p + 4..p + 6].copy_from_slice(&0x8664u16.to_le_bytes());
    img[p + 6..p + 8].copy_from_slice(&1u16.to_le_bytes()); // 1 section
    img[p + 20..p + 22].copy_from_slice(&0xF0u16.to_le_bytes());
    let chars: u16 = if is_dll { 0x2022 } else { 0x0022 };
    img[p + 22..p + 24].copy_from_slice(&chars.to_le_bytes());

    let opt = p + 24;
    img[opt..opt + 2].copy_from_slice(&0x020Bu16.to_le_bytes());
    img[opt + 16..opt + 20].copy_from_slice(&entry_rva.to_le_bytes());
    img[opt + 56..opt + 60].copy_from_slice(&0x3000u32.to_le_bytes());
    img[opt + 108..opt + 112].copy_from_slice(&16u32.to_le_bytes());

    // Section table at opt + 0xF0 = 0x188: single section mapping RVA 0x0000..0x3000 -> raw 0x0000..0x3000
    let sec = opt + 0xF0;
    img[sec..sec + 8].copy_from_slice(b".rdata\0\0");
    img[sec + 8..sec + 12].copy_from_slice(&0x2000u32.to_le_bytes()); // VirtualSize
    img[sec + 12..sec + 16].copy_from_slice(&0x1000u32.to_le_bytes()); // VirtualAddress
    img[sec + 16..sec + 20].copy_from_slice(&0x2000u32.to_le_bytes()); // SizeOfRawData
    img[sec + 20..sec + 24].copy_from_slice(&0x1000u32.to_le_bytes()); // PointerToRawData

    if !imported_dlls.is_empty() {
        let dir_rva: u32 = 0x1000;
        img[opt + 120..opt + 124].copy_from_slice(&dir_rva.to_le_bytes());
        img[opt + 124..opt + 128]
            .copy_from_slice(&(((imported_dlls.len() + 1) * 20) as u32).to_le_bytes());

        let mut str_rva: u32 = 0x1400;
        for (idx, dll) in imported_dlls.iter().enumerate() {
            let d = (dir_rva as usize) + idx * 20;
            img[d + 12..d + 16].copy_from_slice(&str_rva.to_le_bytes());
            let bytes = dll.as_bytes();
            img[str_rva as usize..str_rva as usize + bytes.len()].copy_from_slice(bytes);
            img[str_rva as usize + bytes.len()] = 0;
            str_rva += (bytes.len() as u32) + 1;
        }
    }

    img
}

#[test]
fn passive_dll_audit_accepts_system_only_imports() {
    let dll = build_synthetic_dll(&["KERNEL32.dll", "ntdll.dll"], 0x1000, true);
    let report = audit_pe_dll(&dll).expect("system-only passive DLL should pass audit");
    assert_eq!(report.entry_point_rva, 0x1000);
    assert_eq!(report.imported_dlls, vec!["KERNEL32.dll", "ntdll.dll"]);
}

#[test]
fn passive_dll_audit_rejects_vise_or_viper_or_missing_entry() {
    let with_vise = build_synthetic_dll(&["KERNEL32.dll", "vise_core.dll"], 0x1000, true);
    assert_eq!(
        audit_pe_dll(&with_vise).unwrap_err(),
        PeAuditError::ForbiddenImport("vise_core.dll".to_string())
    );

    let no_entry = build_synthetic_dll(&["KERNEL32.dll"], 0, true);
    assert_eq!(audit_pe_dll(&no_entry).unwrap_err(), PeAuditError::MissingEntryPoint);

    let not_dll = build_synthetic_dll(&["KERNEL32.dll"], 0x1000, false);
    assert_eq!(audit_pe_dll(&not_dll).unwrap_err(), PeAuditError::NotADll);
}

#[test]
fn compiled_feature_dlls_all_pass_pe_audit_when_present() {
    let manifest_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let release_dir = manifest_dir.join("../../target/x86_64-pc-windows-msvc/release");
    let dlls = [
        "examples/passive_probe.dll",
        "larp_walkin_dealers.dll",
        "larp_rent_businesses.dll",
        "larp_career_garage.dll",
        "larp_homes.dll",
        "larp_police_response.dll",
    ];
    for rel in dlls {
        let dll_path = release_dir.join(rel);
        if !dll_path.exists() {
            continue;
        }
        let bytes = std::fs::read(&dll_path).unwrap_or_else(|e| panic!("read {rel}: {e}"));
        let report = audit_pe_dll(&bytes).unwrap_or_else(|e| panic!("audit {rel}: {e:?}"));
        assert!(report.entry_point_rva != 0, "{rel} missing entry point");
        assert!(!report.imported_dlls.is_empty(), "{rel} missing imports");
        println!(
            "{rel}: entry_rva={:#x} imports={:?}",
            report.entry_point_rva, report.imported_dlls
        );
    }
}
