# `larp-phone-sdk` — GTA VI (1.0.2.1) Native 3D Smartphone SDK & Modular Leonida Apps

Build and run apps that live **directly on Jason & Lucia's real 3D smartphone glass** in GTA VI (`1.0.2.1` / LarpCity) — tilted with the 3D phone mesh, lit by the world, paginated across the native phone home grid, and driven by GTA VI's integrated phone controls (`Space` Select, `Ctrl` Back, Arrows / D-Pad / Left Stick / LB / RB).

No floating 2D windows. No VISE or VIper runtime required. Zero external Cargo dependencies.

<p align="center">
  <img src="docs/images/buckme-foreclosures.jpg" alt="BuckMe Foreclosures running natively on Lucia's 3D smartphone" width="49%" />
  <img src="docs/images/sinkhole-realty.jpg" alt="Sinkhole Realty running natively on Lucia's 3D smartphone" width="49%" />
</p>
<p align="center">
  <img src="docs/images/leonida-super-autos.jpg" alt="Leonida Super Autos running natively on Lucia's 3D smartphone" width="49%" />
  <img src="docs/images/phone-grid-page2.jpg" alt="Custom circular app icons paginated onto Page 2 of Lucia's 3D smartphone" width="49%" />
</p>

---

## Downloads (Release `v0.1.0`)

Two separate zips are attached to the [Releases](../../releases) page:

1. **[`leonida-phone-mods-v0.1.0.zip`](../../releases/latest)** — **For players:** 6 independently removable standalone DLLs ready to drop straight into `Larp/mods/` (including the optional `H4x0rsRus` terminal sandbox app).
2. **[`larp-phone-sdk-v0.1.0.zip`](../../releases/latest)** — **For mod authors:** drop-in `larp_phone_host.dll`, single-header C99/C++17 `larp_phone.h` (no `.lib` needed), zero-dependency Rust client crate (`larp-phone-sdk`), working C example, and SDK docs.

---

## For Players: Modular Showcase Mods (`Larp/mods/`)

Every mod is a **completely standalone Windows x64 DLL** — remove any `.dll` with the game closed to disable just that mod. All 6 share a single lock-free `scrThread_interp` tick hub and 3D phone bridge automatically with zero hook conflicts. All in-phone purchases and balance displays operate strictly on **BuckMe Bank** (never touching wallet cash).

| DLL | In-Phone App | Summary | Inspired By |
| --- | --- | --- | --- |
| `larp_career_garage.dll` | **WageSlave** | 5 jobs (Taxi, Pizza, Mail, Truck, Car Delivery), 3 showrooms with daily stock rotation, boats/aircraft, garage | [Dispatch Life](https://github.com/HUKZSH/Dispatch-Life) by **HUKZSH** |
| `larp_rent_businesses.dll` | **BuckMe Foreclosures** | 520 properties across 13 districts, daily BuckMe passive rent, 3-page app (`Mine`/`Here`/`For Sale`), map pins, gang takeovers | [Rent Mod](https://github.com/extralifemike/gta6-rent-mod) by **extralifemike** |
| `larp_homes.dll` | **Sinkhole Realty** | 13 homes, 20 garages (22 bays), QuickWarp, 420-item decor catalog, companion pets & yard farm animals | [Homestead](https://git.gtahub.st/seven/homestead) by **svnvs / seven** |
| `larp_walkin_dealers.dll` | **Leonida Super Autos** | 44 binary-verified vehicles, 6 Leonida showrooms (walk-in stand scan + catalog), BuckMe payment, local vehicle spawning | [ViceDealerships](https://gta6-mods.fr/en/vicedealerships-buy-cars-at-dealerships-in-world-story-save/) |
| `larp_police_response.dll` | *(Automatic)* | Configurable free-roam gang police dispatch delay (default 360s) with 4-site dispatch hooks & 15-min scene investigators | [Police Response Time](https://github.com/viper-mods/mod-police-response-time) by **viper-mods** (GPL-3.0+) |
| `larp_h4x0rsrus.dll` | **H4x0rsRus** *(Optional)* | Black-and-green `>_` terminal sandbox app: **Banks** (*"H4ck the banks!"* `+$10k/$50k/$100k/$1M` to BuckMe Bank only), **HAARP** (*"H4ck the planet!"* weather control), **Police** (*"H4ck the Police!"* clear / Never Wanted) | Original (`rhymingobituary-lab`) |

### Install
1. Close GTA VI and back up your story saves first.
2. Extract whichever `.dll` files you want from `leonida-phone-mods-v0.1.0.zip` into your LarpCity `Larp/mods/` folder.
3. Launch GTA VI normally, pull up the smartphone, and scroll down past **Settings** to access Page 2 icons.

### Controls (Integrated Native Phone Controls)
- **Up / Down** (Arrows, D-Pad, Left Stick): Scroll list rows (or turn smartphone grid pages at top/bottom row)
- **Left / Right** (Arrows, D-Pad, LB / RB): Switch app tabs
- **Space / Enter / Gamepad A**: Select / launch app
- **Ctrl / Backspace / Esc / Gamepad B**: Back to phone home grid (without putting the phone away)

> **v0.1.0 Early Preview Note:** The native 3D phone rendering pipeline, multi-page icon injection, live BuckMe balance/transactions, map blips, vehicle spawning, and `larp-phone-sdk` ABI v1 are live and verified in-game on GTA VI `1.0.2.1`. Deeper gameplay loops inside the 4 showcase apps (such as full live job dispatch missions and physical furniture prop spawning) are early preview and actively evolving.

---

## For Mod Authors: `larp-phone-sdk` (ABI v1)

Drop `larp_phone_host.dll` into `Larp/mods/` alongside your own C, C++, or Rust mod DLL. Up to **32 simultaneous apps** (yours + any other installed mods) automatically share one hook set and paginate across the real 3D smartphone.

### C / C++ Quickstart (Zero `.lib` Needed)

Include [`sdk/larp-phone/include/larp_phone.h`](sdk/larp-phone/include/larp_phone.h) — see [`sdk/larp-phone/examples/c_hello_app/hello_phone_app.c`](sdk/larp-phone/examples/c_hello_app/hello_phone_app.c) for a complete working DLL:

```c
#include "larp_phone.h"

const LarpPhoneApiV1* phone = larp_phone_try_load();
if (phone && phone->is_ready()) {
    // Pass a 128x128 RGBA8 icon buffer, or NULL to auto-generate a branded circular icon
    uint8_t app = phone->register_app("Vice Notes", NULL, 0xA855F7, 0x6D28D9, 10);
}
```

Choose either rendering tier once `phone->poll_launch(app)` returns `1`:
- **Built-in native GTA VI OLED dark-mode UI:** `phone->render_splash_screen(app, &splash)` and `phone->render_list_screen(app, &list)`
- **Custom 512×1024 RGBA8 framebuffer:** `phone->upload_screen_rgba(app, rgba_pixels, 512, 1024)` (draw with ImGui software rasterizer, Skia, Direct2D, GDI, etc.)

Poll integrated controls with `phone->poll_input(app)` and call `phone->set_app_open(app, 0)` on `LARP_PHONE_INPUT_BACK`.

### Rust Quickstart

Add [`sdk/larp-phone/rust/larp-phone-sdk`](sdk/larp-phone/rust/larp-phone-sdk) to `Cargo.toml`:

```rust
use larp_phone_sdk::{PhoneClient, INPUT_BACK};

if let Some(phone) = PhoneClient::try_connect() {
    if phone.is_ready() {
        let app = phone.register_app("Vice Notes", None, 0xA855F7, 0x6D28D9, 10).unwrap();
        // poll_launch -> render_splash / render_list / upload_screen_rgba -> poll_input
    }
}
```

### How It Renders Inside the 3D Phone
GTA VI's script-sprite pass (`0x1450A5C09`) runs *before* Noesis `MV_Phone` clears the phone render target (`_renderTargetId`), so script sprites get wiped out every frame. Instead, `larp-phone-sdk` renders **inside Noesis `MV_Phone`'s own pass** by driving `SCRN_HomeScreen`'s full-bleed `IMG_Wallpaper` (`home + 0x50`) through double-buffered `512×1024` `TxdStore` dictionaries + monotonic synthetic asset keys (`detour_asset_override` → `0x141A2FED0`), while temporarily emptying the home icon list (`home + 0x28`), hiding the hover pill (`home + 0x90`), and holding `_enableInputs = 0` (`home + 0x40`) with deferred texture retirement to avoid GPU render-thread UAFs.

---

## Building from Source

Zero external Cargo crates are required (`cargo test --offline` works completely offline).

```bash
# Run all unit & integration tests (Linux or Windows)
cargo test --workspace

# Build all Windows x64 DLLs (on Windows with MSVC, or on Linux with cargo-xwin — see .cargo/config.toml.example)
cargo build --release --target x86_64-pc-windows-msvc --workspace
```

---

## Credits & Attribution

This project stands on the shoulders of the GTA VI modding community. Huge thanks to the original researchers and mod developers:

- **letilav0** — [**VISE**](https://github.com/letilav0/VISE) (MIT License): GTA VI 1.0.2.1 ABI research, `scrThread_interp` entry invariants, native call ABI, `TxdStore` picture override mechanics, and `UiHomeScreenApp` bindings (`home + 0x28` / `0x40` / `0x50` / `0x90`). Also credits **ACDevkit/Kerosene** (BuckMe bank research), **ragetools/vi-natives**, **reditec/SparkIV**, and **reditec/openrage**.
- **HUKZSH** — [**Dispatch Life**](https://github.com/HUKZSH/Dispatch-Life): Original concept & inspiration for `WageSlave` (`larp_career_garage.dll`). Cleanroom Rust implementation; no code, binaries, or assets copied.
- **extralifemike** — [**Rent Mod**](https://github.com/extralifemike/gta6-rent-mod): Original concept & inspiration for `BuckMe Foreclosures` (`larp_rent_businesses.dll`). Cleanroom Rust implementation; no code or assets copied.
- **svnvs / seven** — [**Homestead**](https://git.gtahub.st/seven/homestead): Original concept & inspiration for `Sinkhole Realty` (`larp_homes.dll`). Cleanroom Rust implementation; no code, binaries, or assets copied.
- **ViceDealerships author** — [**ViceDealerships**](https://gta6-mods.fr/en/vicedealerships-buy-cars-at-dealerships-in-world-story-save/): Original concept & inspiration for `Leonida Super Autos` (`larp_walkin_dealers.dll`). Cleanroom Rust implementation; no binaries or assets copied.
- **viper-mods & Prince Sora** — [**Police Response Time**](https://github.com/viper-mods/mod-police-response-time) (GPL-3.0-or-later): Original VIper mod and 4-site police dispatch hook research behind `larp_police_response.dll`.
- **LarpCity** — Native DLL mod loader for GTA VI.

See [`THIRD-PARTY.md`](THIRD-PARTY.md) for full provenance and license texts.

---

## License & Reuse

- **Freeware / MIT ([`LICENSE`](LICENSE)):** The `larp-phone-sdk`, `larp_phone_host.dll`, `larp-native`, `H4x0rsRus`, and the 4 phone showcase mods (`WageSlave`, `BuckMe Foreclosures`, `Sinkhole Realty`, `Leonida Super Autos`) are free to use, modify, and integrate into your own mods. **If you use or build on this work, please include attribution to `rhymingobituary-lab` and the original community authors credited above.**
- **GPL-3.0-or-later ([`crates/police-response/LICENSE`](crates/police-response/LICENSE)):** `crates/police-response` (`larp_police_response.dll`) is strictly licensed under GPL-3.0-or-later in compliance with `viper-mods/mod-police-response-time`.
- **Legal notice:** Contains zero game files, executables, assets, or keys. Use only with legally owned game files. Not affiliated with Rockstar Games or Take-Two Interactive.
