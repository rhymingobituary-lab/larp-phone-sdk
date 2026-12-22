# ABI, Source, and Toolchain Audit — GTA VI 1.0.2.1 / LarpCity 1.2.6

**Audit Date:** 21 December 2026

## 1. Local Target Binary Identity (Verified Locally)

- **Executable path:** `<game_dir>/game_scarlett_master.exe`
- **File size:** `120,181,760` bytes
- **SHA-256:** `e95020b2fa4a721db3df59fdecf75621730ac559d8835252f6c3b658d5a08993`
- **PE signature:** `PE\0\0`, Machine `0x8664` (x86_64), Optional magic `0x020B` (PE32+)
- **COFF `TimeDateStamp`:** `0x6AF783D4`
- **OptionalHeader `SizeOfImage`:** `0x0B06D000` (`184,995,840` bytes)
- **EntryPoint RVA:** `0x056A1EC8`
- **Sections (10):** `.text` (`0x00001000`, vsize `0x05F3F966`), `.rdata` (`0x05F41000`), `.data` (`0x067E2000`), `.pdata` (`0x0ABCF000`), `.retplne` (`0x0AF3C000`), `.tls` (`0x0AF3D000`), `.voltbl` (`0x0AF3F000`), `.xbld` (`0x0AF40000`), `.reloc` (`0x0AF41000`), `.xbld` (`0x0B06C000`)

## 2. Pinned Reference Commits and Licenses

| Repository / Source | Pinned Commit | License | Reuse Policy |
| --- | --- | --- | --- |
| LARP | `c889607d8671e13cbdd738d2903ca68fc9281f17` | GPL-3.0 | Read-only loader/HLE inspection only; never edited or linked. |
| `letilav0/VISE` | `5f08670876891d680828b344b8e0f765ee5199f9` | MIT | Audited research reference (1.0.2.1 RVAs, native call ABI, XGameSave/bank patterns). Retain MIT attribution in `THIRD-PARTY.md` for any adapted design/constants. |
| `viper-mods/mod-police-response-time` | `1f15c5119f542a118284f552a8d34e4a28b06e81` | GPL-3.0-or-later | Police dispatch hook research and timing core basis; integrated later in separate GPL police crate only. |
| `viper` | `a4fb9fa03e192ad88b45c4a10bcee191e778f193` | GPL-3.0 | Inspected to confirm `NOENTRY`/link-block runtime incompatibility with standard LARP `LoadLibraryW`. Not used. |
| Offline police timing port | `13108fe5655e2192505c593cac0eaf0c58d518a3` | GPL-3.0-or-later | Existing offline police timing core (10 passing tests). Integrated in final phase only. |
| `homestead` | `7d71a0acf7677cdd2ecd5d1fdb6069401019018e` | Custom (no altered redistribution) | Functional/advertised specification reference only. Zero code, binaries, art, or private records copied. |
| `rent-mod` | `5c530c31ad56672647b49d135b8a3a92b6cc4b68` | Unlicensed (no LICENSE file) | Functional/behavioural reference only. Zero Luau source or images copied. |
| `dispatch-life` | `0b9e6e8f90c83cd3d60cfd952288c9738b2bfddd` | Custom (no redistribution/modification) | Functional/advertised specification reference only. Zero code, `hid.dll`, or assets copied. |
| ViceDealerships | No public source repo identified | Proprietary / binary release | Functional description reference only. Zero binaries, art, or configs copied. |

## 3. LarpCity 1.2.6 Loader and Image Lifecycle

Inspected in `apps/larp/src/main.rs`, `apps/larp/src/mods.rs`, `apps/larp/src/run.rs`, and `crates/larp-loader/src/prepare.rs`:

1. `mods::load_all(host)` executes in `main.rs` **before** `run::run` maps the game image. It scans `<larp-root>\mods`, `<exe-dir>\mods`, and `%LOCALAPPDATA%\larp\mods` (sorted, deduplicated by lowercase filename) and loads every `.dll`/`.asi` via standard `LoadLibraryW`.
2. Therefore `DllMain` **must** only spawn a deferred background worker thread (holding no game state and touching no game memory under the OS loader lock).
3. `larp-loader::prepare` hashes `game_scarlett_master.exe` with **BLAKE3** (`b99f876b74d4a77f03af5f878223b27bd647b5c35a79d5decd9f716504239e93`) and names the prepared image `larp-image-b99f876b74d4a77f.dll` (verified on the isolated LarpCity 1.2.6 dry-run cache on 21 December 2026; PE `TimeDateStamp=0x6AF783D4`, `SizeOfImage=0x0B06D000`, `import_dir_rva=0x06792004` pointing at the zero terminator descriptor, and 19-byte `script_tick` prologue at `0x03DE2550` all verified intact).
4. **Critical import-binding detail** (verified in `larp-loader`, VISE `save_blob.cpp`, and the live prepared `larp-image-b99f876b74d4a77f.dll`): LARP sets the mapped PE's import directory `VirtualAddress` to point at the empty terminator descriptor so Windows does not try to bind Xbox imports; LARP then binds the IAT slots itself in `image.bind_imports(...)`. A worker thread must therefore:
   - Locate `larp-image-b99f876b74d4a77f.dll`,
   - Verify `TimeDateStamp == 0x6AF783D4` and `SizeOfImage == 0x0B06D000`,
   - Wait until the title's `LoadLibraryExA` and `GetProcAddress` IAT slots (scanning backwards from the empty import directory terminator when `first->Name == 0`) differ from `OriginalFirstThunk` and point into committed executable memory, before touching any game hook or runtime interface.

## 4. Binary-Verified 1.0.2.1 RVAs and Byte Signatures

Every entry below was verified directly against `<game_dir>/game_scarlett_master.exe` on 21 December 2026 (`12/12` matched):

| Symbol / Role | RVA | Verified Bytes (hex) | Source Reference | Status |
| --- | --- | --- | --- | --- |
| `scrThread_interp` (`script_tick`) | `0x03DE2550` | `41 57 41 56 41 55 41 54 56 57 55 53 48 81 EC D8 04 00 00` (19 B) | VISE `profiles/1.0.2.1.json` | Verified on local EXE |
| `local_inventory` | `0x02EDE700` | `48 8B 05 31 87 C7 07 48` (8 B) | VISE `core/src/cash.cpp` | Verified on local EXE |
| `item_definition` | `0x03338D40` | `56 48 8B 05 58 E8 87 07` (8 B) | VISE `core/src/cash.cpp` | Verified on local EXE |
| `quantity_sum` | `0x00B1EF00` | `56 57 53 48 81 EC A0` (7 B) | VISE `core/src/cash.cpp` | Verified on local EXE |
| `script_memory_check` | `0x03E89870` | `48 2B 0D` (3 B) | VISE `core/src/cash.cpp` | Verified on local EXE |
| `bank_total` | `0x00B7C910` | `48 83 EC 28 48 8B 05 1D` (8 B) | VISE `core/src/cash.cpp` | Verified on local EXE |
| `bank_new_transaction` | `0x02EC2410` | `48 83 EC 28 89 D0 48 8D 54 24 27 44` (12 B) | VISE `core/src/cash.cpp` | Verified on local EXE |
| `bank_commit` | `0x00DAABA0` | `56 57 53 48 83 EC 20 48 89 D6 49 8B` (12 B) | VISE `core/src/cash.cpp` | Verified on local EXE |
| `CWantedIncident::CanSpawnNow` | `0x006CD7F0` | `56 48 83 EC 20 48 83 B9 A8 2A 00 00 00 48 89 CE` (16 B) | `police-response-time` | Verified on local EXE |
| `CDispatchService::SpawnNewResourcesForIncident` | `0x006CD920` | `41 57 41 56 41 55 41 54 56 57 55 53 48 83 EC 58` (16 B) | `police-response-time` | Verified on local EXE |
| `DT8_SpawnCruiserForExistingOrder` | `0x02F32CB0` | `41 57 41 56 41 55 41 54 56 57 55 53 48 81 EC 38 01 00 00` (19 B) | `police-response-time` | Verified on local EXE |
| `Incident_TriggerDispatch` | `0x0595D420` | `48 8B 81 40 B2 00 00 84 D2 74 26 48 0F BA E0 20` (16 B) | `police-response-time` | Verified on local EXE |
| Frame count getter | `0x03EB1EF0` | `8B 05 4E D0 D0 06 C3` (7 B) | VISE | Verified on local EXE |
| Mission flag setter | `0x03E95DE0` | `38 0D 52 B0 FA 05 74 06 88 0D 4A B0 FA 05 C3` (15 B) | VISE `mission_replay.cpp` | Verified on local EXE |
| Active save name | `0x078B4880` | data, so no bytes to check | VISE | Only logged; not confirmed in-game |

### Script-Context & Native Invocation Invariants (1.0.2.1)

- `scrThread_interp` (`RVA 0x03DE2550`) takes `void* script_thread` in `rcx`.
- Its 19-byte prologue (`push r15..rbx; sub rsp, 0x4d8`) contains zero PC-relative operands and ends cleanly before `vmovdqa [rsp+0x4c0], xmm6`, making it safe to relocate into an executable trampoline.
- Mod ticks must run **before** calling the original interpreter, while `m_vmState == 1`, `m_pCurrentFrame` (`+0x48`) is valid, and title thread TLS is readable.
- Native handlers follow `void (*)(Gta6NativeCallCtx*)` where:
  - `Gta6NativeCallCtx` = `{ args: *mut u64, result: *mut u64, arg_count: i32, reserved: i32 }`.
  - Both `args` (`[u64; 32]`) and `result` (`[u64; 16]`, 128 bytes) **must be 32-byte aligned** because 1.0.2.1 handlers emit AVX2 `vmovaps`/`vmovups` writes of up to 80 bytes into `result`.
- Native hashes and verified 1.0.2.1 handler RVAs are cataloged in VISE's `profiles/natives.1.0.2.1.json` (MIT, derived from `ragetools/vi-natives` + VISE 1.0.2.1 RVA verification). Each native added in Task 4+ must have its RVA verified against the local `game_scarlett_master.exe` before use.

### XGameSave Story-Save Integration (Verified Against LARP HLE)

- Both GTA VI 1.0.2.1 (`vise/core/src/save_blob.cpp`) and LarpCity (`larp-hle/src/modules/xgamesave.rs`) use:
  - Provider GUID: `704c3f58-e629-4cc2-b197-30511b996fe2`
  - Interface GUID (`IID_2026`): `1bfff3af-f14a-40a3-8e35-9ada906593f9`
  - Story save containers prefixed `"SARC"`, primary payload blob `"Save Game Data"`.
  - Acquired via `xgameruntime.dll!QueryApiImpl(&PROVIDER, &IID_2026, &out_obj)` using the title's bound `GetModuleHandleA`/`LoadLibraryExA` + `GetProcAddress`.
- Runtime validation on an isolated LARP copy is still required before enabling paid gameplay tests (Task 5/6 gate).

## 5. Toolchain and Dependency Audit

- **Installed Rust:** `rustc 1.99.0 (b940084d7 2026-09-28)`, `cargo 1.99.0 (5f94df478 2026-08-27)`.
- **Installed targets:** `x86_64-unknown-linux-gnu` only.
- **Bundled LLVM linker:** `rust-lld` is already installed inside the active Rust sysroot (`lib/rustlib/x86_64-unknown-linux-gnu/bin/rust-lld`).
- **Missing Windows cross target:** Neither `x86_64-pc-windows-gnu` nor `x86_64-pc-windows-gnullvm` is installed yet; `mingw-w64` / `lld` / `clang` are not installed via apt.
- **Proposed Windows cross-build option (audited, not yet installed):**
  - Preferred: `rustup target add x86_64-pc-windows-gnullvm` (official Rust Project target, MIT/Apache-2.0, bundles self-contained LLVM-MinGW CRT/import libs and links with the already-installed `rust-lld` — requires no apt/root packages and no third-party Cargo crates).
  - Fallback if needed: `rustup target add x86_64-pc-windows-gnu` with `mingw-w64` (`13.0.0-2ubuntu1`, Ubuntu universe, ZPL-2.1/MIT/GPL-with-runtime-exception).
- **Cargo crate dependencies:** **Zero external crates** (`[dependencies]` empty in `larp-native` and workspace). All Win32 FFI declarations are handwritten `extern "system"` prototypes in `larp-native`.

## 6. Binary-Verified Native Catalog — Walk-In Dealership Slice (Task 4)

Verified directly against `game_scarlett_master.exe` (SHA-256 `e95020b2fa4a721db3df59fdecf75621730ac559d8835252f6c3b658d5a08993`) and cross-checked with `vise/profiles/natives.1.0.2.1.json`:

| Canonical Name | Hash | Verified RVA | Verified 8-Byte Prologue | Arg Slots | Return |
| --- | --- | --- | --- | --- | --- |
| `PLAYER::PLAYER_PED_ID` | `0x6471F11FF69D8A77` | `0x04504480` | `56 57 53 48 83 EC 30 83` | 0 | `Handle` |
| `PLAYER::IS_PLAYER_CONTROL_ON` | `0xBF3072E0CFFAE89E` | `0x04503000` | `56 57 48 83 EC 28 83 79` | 1 | `Bool` |
| `ENTITY::GET_ENTITY_COORDS` | `0x6C660BB25792A0F9` | `0x03C09D00` | `56 57 53 48 83 EC 40 83` | 2 | `Vec3` |
| `ENTITY::GET_ENTITY_HEADING` | `0x91D0AAF83DCF226A` | `0x03C09ED0` | `56 48 83 EC 30 83 79 10` | 1 | `Float` |
| `ENTITY::GET_ENTITY_MODEL` | `0x6DEF2C9A2589560C` | `0x03C0A460` | `56 57 48 83 EC 38 83 79` | 1 | `Hash` |
| `ENTITY::GET_ENTITY_SPEED` | `0x5ACC207E04945AEF` | `0x03C0A900` | `56 57 48 83 EC 38 83 79` | 1 | `Float` |
| `MISC::GET_GAME_TIMER` | `0x582C0998B0981713` | `0x03E85810` | `56 48 83 EC 20 83 79 10` | 0 | `Int` |
| `STREAMING::IS_MODEL_VALID` | `0xF848F103C6D37271` | `0x0445F9B0` | `56 57 48 83 EC 28 83 79` | 1 | `Bool` |
| `STREAMING::IS_MODEL_A_VEHICLE` | `0xD21824F5CAB09D98` | `0x04460540` | `56 57 48 83 EC 28 83 79` | 1 | `Bool` |
| `STREAMING::HAS_MODEL_LOADED` | `0x622A2E49ED7C4747` | `0x044695E0` | `56 57 48 83 EC 28 83 79` | 1 | `Bool` |
| `STREAMING::REQUEST_MODEL` | `0x9DB903CF05D701C5` | `0x04461060` | `56 57 48 83 EC 28 83 79` | 2 | `Void` |
| `STREAMING::SET_MODEL_AS_NO_LONGER_NEEDED` | `0xD742B065B5269106` | `0x04460770` | `56 57 48 83 EC 28 83 79` | 1 | `Void` |
| `VEHICLE::GET_CLOSEST_VEHICLE` | `0xC9BAE7E4AD0BA2FC` | `0x04A824C0` | `56 57 53 48 83 EC 50 83` | 7 | `Handle` |
| `VEHICLE::_CREATE_VEHICLE_FROM_SETUP_ASYNC` | `0xE964952958DEF7B3` | `0x04A80260` | `56 57 48 81 EC 88 00 00` | 4 | `Handle` |
| `MAP::BLIP_ADD_FOR_COORDS` | `0x09692FFDAAB262AC` | `0x044BBFE0` | `56 57 48 83 EC 38 83 79` | 4 | `Handle` |
| `MAP::REMOVE_BLIP` | `0xB8555AB50D3C3625` | `0x044C2080` | `56 57 48 83 EC 28 83 79` | 1 | `Void` |
| `MAP::SET_BLIP_SPRITE` | `0xF812ADA38B08B2CD` | `0x044C29C0` | `56 57 48 83 EC 28 83 79` | 3 | `Void` |
