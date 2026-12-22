use std::ptr::NonNull;

use larp_native::image::{BuildProfile, GameImage};
use larp_native::native::{
    hashes, pack_args, EntityHandle, Gta6NativeCallCtx, NativeError, NativeRegistry, NativeSpec,
    NativeValue, ReturnKind, DEALERSHIP_SLICE_NATIVES,
};
use larp_native::profile;

unsafe extern "C" fn mock_add_int_handler(ctx: *mut Gta6NativeCallCtx) {
    let ctx = unsafe { &mut *ctx };
    assert_eq!(ctx.arg_count, 2);
    assert_eq!((ctx.args as usize) % 32, 0, "args must be 32-byte aligned");
    assert_eq!((ctx.result as usize) % 32, 0, "result must be 32-byte aligned");
    let a = unsafe { *ctx.args.add(0) } as u32 as i32;
    let b = unsafe { *ctx.args.add(1) } as u32 as i32;
    unsafe {
        *ctx.result.add(0) = (a.wrapping_add(b) as u32) as u64;
    }
}

unsafe extern "C" fn mock_vec3_handler(ctx: *mut Gta6NativeCallCtx) {
    let ctx = unsafe { &mut *ctx };
    assert_eq!(ctx.arg_count, 2); // GTA VI 1.0.2.1 packed 16-byte Vec3 = 2 qwords
    let xy = unsafe { *ctx.args.add(0) };
    let z_raw = unsafe { *ctx.args.add(1) };
    let x = f32::from_bits((xy & 0xFFFF_FFFF) as u32);
    let y = f32::from_bits((xy >> 32) as u32);
    let z = f32::from_bits((z_raw & 0xFFFF_FFFF) as u32);
    unsafe {
        *ctx.result.add(0) = ((x + 1.0f32).to_bits() as u64) | (((y + 2.0f32).to_bits() as u64) << 32);
        *ctx.result.add(1) = (z + 3.0f32).to_bits() as u64;
    }
}

unsafe extern "C" fn mock_handle_handler(ctx: *mut Gta6NativeCallCtx) {
    let ctx = unsafe { &mut *ctx };
    assert_eq!(ctx.arg_count, 3); // 16-byte Handle (2) + bool (1)
    let lo = unsafe { *ctx.args.add(0) };
    let hi = unsafe { *ctx.args.add(1) };
    let alive = unsafe { *ctx.args.add(2) };
    unsafe {
        *ctx.result.add(0) = lo ^ alive;
        *ctx.result.add(1) = hi.wrapping_add(1);
    }
}

#[test]
fn packs_args_and_invokes_verified_handlers_only_in_script_context() {
    let mut reg = NativeRegistry::empty();
    let add_spec = NativeSpec {
        hash: 0x1111_2222_3333_4444,
        name: "TEST::ADD",
        rva: 0x1000,
        expected_prologue: &[0x90],
        arg_slots: 2,
        return_kind: ReturnKind::Int,
    };
    let vec_spec = NativeSpec {
        hash: 0x5555_6666_7777_8888,
        name: "TEST::SHIFT_VEC3",
        rva: 0x1100,
        expected_prologue: &[0x90],
        arg_slots: 2,
        return_kind: ReturnKind::Vec3,
    };
    let handle_spec = NativeSpec {
        hash: 0x9999_AAAA_BBBB_CCCC,
        name: "TEST::ECHO_HANDLE",
        rva: 0x1200,
        expected_prologue: &[0x90],
        arg_slots: 3,
        return_kind: ReturnKind::Handle,
    };
    reg.register_handler(add_spec, mock_add_int_handler);
    reg.register_handler(vec_spec, mock_vec3_handler);
    reg.register_handler(handle_spec, mock_handle_handler);

    // Outside script context -> refused
    assert_eq!(
        reg.invoke(false, add_spec.hash, &[NativeValue::Int(10), NativeValue::Int(32)]),
        Err(NativeError::NotInScriptContext)
    );

    // Unknown hash -> refused
    assert_eq!(
        reg.invoke(true, 0xDEAD_BEEF, &[]),
        Err(NativeError::UnknownHash(0xDEAD_BEEF))
    );

    // Wrong arg count -> refused
    assert_eq!(
        reg.invoke(true, add_spec.hash, &[NativeValue::Int(10)]),
        Err(NativeError::WrongArgCount {
            expected: 2,
            actual: 1,
        })
    );

    // Valid call in script context -> returns packed result
    assert_eq!(
        reg.invoke(true, add_spec.hash, &[NativeValue::Int(10), NativeValue::Int(32)]),
        Ok(NativeValue::Int(42))
    );

    // Packed 16-byte Vec3 arg expansion (1 Vec3 = 2 slots) and Vec3 return decoding
    assert_eq!(
        reg.invoke(true, vec_spec.hash, &[NativeValue::Vec3([10.0, 20.0, 30.0])]),
        Ok(NativeValue::Vec3([11.0, 22.0, 33.0]))
    );

    // 16-byte EntityHandle arg expansion (2 slots) + bool (1 slot) -> 16-byte Handle return
    assert_eq!(
        reg.invoke(
            true,
            handle_spec.hash,
            &[
                NativeValue::Handle(EntityHandle([0x1122_3344_5566_7788, 0xCAFE_BABE])),
                NativeValue::Bool(true),
            ]
        ),
        Ok(NativeValue::Handle(EntityHandle([
            0x1122_3344_5566_7789,
            0xCAFE_BABF,
        ])))
    );
}

#[test]
fn pack_args_rejects_overflow_beyond_32_slots() {
    let too_many = vec![NativeValue::Int(1); 33];
    assert_eq!(pack_args(&too_many, 33).err(), Some(NativeError::TooManyArgs(33)));
}

#[test]
fn dealership_slice_catalog_has_unique_hashes_and_binds_against_matching_image() {
    let mut seen = std::collections::HashSet::new();
    for spec in DEALERSHIP_SLICE_NATIVES {
        assert!(seen.insert(spec.hash), "duplicate hash for {}", spec.name);
        assert!(spec.expected_prologue.len() >= 8);
    }
    assert!(seen.contains(&hashes::PLAYER_PED_ID));
    assert!(seen.contains(&hashes::BLIP_ADD_FOR_COORDS));
    assert!(seen.contains(&hashes::GET_CLOSEST_VEHICLE));

    // Build a synthetic PE with one matching native and one mismatched native.
    let mut img = vec![0u8; 0x4000];
    img[0..2].copy_from_slice(b"MZ");
    img[0x3C..0x40].copy_from_slice(&0x80u32.to_le_bytes());
    img[0x80..0x84].copy_from_slice(b"PE\0\0");
    img[0x84..0x86].copy_from_slice(&0x8664u16.to_le_bytes());
    img[0x88..0x8C].copy_from_slice(&profile::EXPECTED_PE_TIMESTAMP.to_le_bytes());
    img[0x94..0x96].copy_from_slice(&0xF0u16.to_le_bytes());
    img[0x96..0x98].copy_from_slice(&0x2022u16.to_le_bytes());
    img[0x98..0x9A].copy_from_slice(&0x020Bu16.to_le_bytes());
    img[0x98 + 56..0x98 + 60].copy_from_slice(&0x4000u32.to_le_bytes());
    img[0x98 + 108..0x98 + 112].copy_from_slice(&16u32.to_le_bytes());

    let custom_spec = NativeSpec {
        hash: hashes::GET_GAME_TIMER,
        name: "MISC::GET_GAME_TIMER",
        rva: 0x2000,
        expected_prologue: &[0x56, 0x48, 0x83, 0xEC, 0x20, 0x83, 0x79, 0x10],
        arg_slots: 0,
        return_kind: ReturnKind::Int,
    };
    img[0x2000..0x2008].copy_from_slice(custom_spec.expected_prologue);

    let prof = BuildProfile {
        expected_module_name: "larp-image-test.dll",
        timestamp: profile::EXPECTED_PE_TIMESTAMP,
        size_of_image: 0x4000,
        required_signature: None,
    };
    let base = NonNull::new(img.as_mut_ptr()).unwrap();
    let game = unsafe { GameImage::from_memory_region(base, img.len(), "larp-image-test.dll", &prof) }.unwrap();

    // Matching prologue binds cleanly
    let bound = NativeRegistry::bind_from_image(&game, &[custom_spec]).expect("should bind");
    assert_eq!(bound.spec(hashes::GET_GAME_TIMER).unwrap().rva, 0x2000);

    // Corrupting one byte fails closed with SignatureMismatch
    img[0x2000] = 0xCC;
    let err = NativeRegistry::bind_from_image(&game, &[custom_spec]).err().unwrap();
    assert_eq!(
        err,
        NativeError::SignatureMismatch {
            hash: hashes::GET_GAME_TIMER,
            rva: 0x2000,
        }
    );
}
