# `larp-phone-sdk` v0.1.0 — GTA VI (1.0.2.1) Native 3D Smartphone App SDK

Build native apps that live **directly inside Jason/Lucia's 3D smartphone** in GTA VI 1.0.2.1 (LarpCity) — tilted with the 3D phone mesh, lit by the world, paginated across the real phone home grid, and driven by GTA VI's native phone controls (`Space` Select, `Ctrl` Back, Arrows / D-Pad / Left Stick / LB / RB).

Zero floating 2D windows, zero VISE dependency, zero link-time `.lib` required, and full multi-mod coexistence.

> **Early:** tried in game once, with the Coffee Club example on Linux. The main [readme](../../README.md#for-mod-authors-larp-phone-sdk-abi-v1) says what has and has not been tried.

## Package Layout

```text
sdk/larp-phone/
├── include/
│   └── larp_phone.h                # Single-header C99/C++17 ABI v1 + runtime loader
├── rust/
│   └── larp-phone-sdk/             # Zero-dependency safe Rust client crate
├── examples/
│   ├── c_hello_app/
│   │   └── hello_phone_app.c       # Screens and buttons in C (not built by us yet)
│   └── coffee_club/                # Rust: screens, cards, money and saving
└── README.md
```

## Quick Start (C / C++)

1. Build `larp_phone_host.dll` (`cargo build --release -p larp-phone-host --target x86_64-pc-windows-msvc`) and copy it into your game's `Larp/mods/` folder alongside your mod `.dll`.
2. Include `include/larp_phone.h` in your mod (no `.lib` needed):

```c
#include "larp_phone.h"

const LarpPhoneApiV1* phone = larp_phone_try_load();
if (phone && phone->is_ready()) {
    // Pass a 128x128 RGBA8 icon buffer, or NULL for an auto-generated circular badge
    uint8_t app = phone->register_app("My App", NULL, 0x14B8A6, 0x0F766E, 10);
}
```

3. Poll `phone->poll_launch(app)` on your tick/worker loop, then draw either:
   - **Native GTA VI OLED Dark UI** (`phone->render_splash_screen` / `phone->render_list_screen`), OR
   - **Custom 512×1024 RGBA8 Framebuffer** (`phone->upload_screen_rgba(app, rgba, 512, 1024)`).
4. Read integrated edge-triggered controls via `phone->poll_input(app)` (`LARP_PHONE_INPUT_UP/DOWN/LEFT/RIGHT/SELECT/BACK/TAB_PREV/TAB_NEXT`), and call `phone->set_app_open(app, 0)` on `LARP_PHONE_INPUT_BACK` to return cleanly to the home grid without putting the phone away.

## Quick Start (Rust)

Add `larp-phone-sdk = { path = "rust/larp-phone-sdk" }` to `Cargo.toml`:

```rust
use larp_phone_sdk::{PhoneClient, PhoneListRow, INPUT_BACK};

if let Some(phone) = PhoneClient::try_connect() {
    if phone.is_ready() {
        let app = phone.register_app("My Rust App", None, 0x06B6D4, 0x1D4ED8, 10).unwrap();
        // Poll launch, render_list / upload_screen_rgba, poll_input...
    }
}
```

## Cards, Money and Saving

| Call | Does |
| --- | --- |
| `post_card` | A phone card titled with your app's name; 2 s apart, 4 may wait |
| `read_bank_balance` | The BuckMe balance, if it can be read |
| `request_charge` / `request_payment` | Asks to move money; returns a request number |
| `poll_money` | `LARP_PHONE_MONEY_*`: pending, done, not enough, blocked, no balance, refused |
| `save_record` / `load_record` | Your app's own records on disk (`a-z 0-9 - _` names, 32 × 64 KiB) |

Rust names them `post_card`, `bank_balance`, `charge`, `pay`, `money_status`, `save_record` and `load_record`.

Drawing calls, cards and money are carried out on the game's own thread by the host, so you may call from any thread. A successful drawing call means the screen was taken, not that it is on the glass yet.

## Canvas & Safe Zone Notes (`512 × 1024`)

- The 3D phone glass renders through Noesis `MV_Phone`'s `IMG_Wallpaper` (`home + 0x50`) pass using double-buffered `TxdStore` dictionaries while temporarily hiding the app icons (`home + 0x28`) and hover pill (`home + 0x90`).
- **Top `0..96 px`:** GTA VI's live clock & weather bar floats here — leave matte dark (`#05070D`) for a native OS look.
- **Top `102..256 px`:** GTA VI's `Reminders` card sits here when notifications exist (`api->safe_top_px == 264`). Place interactive app headers and content at `y >= 264` (the built-in `render_list_screen` handles this automatically).
- **Custom icons:** `128 × 128` straight-alpha RGBA8 (`DXGI_FORMAT_R8G8B8A8_UNORM`).

## Coexistence & Limits

- Up to **32 simultaneous apps** (built-in + third-party) share one hook hub (`OwnedTickHub`) and paginate automatically across Page 1, Page 2, Page 3, etc.
- Coexists cleanly in any DLL load order with `larp_career_garage.dll`, `larp_rent_businesses.dll`, `larp_homes.dll`, `larp_walkin_dealers.dll`, and `larp_police_response.dll`.
