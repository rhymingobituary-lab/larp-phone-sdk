# Third-Party Notices, Credits, and Provenance

This repository (`larp-phone-sdk` / `larp-sandbox-mods`) is authored with zero external Cargo runtime dependencies. All 4 phone showcase mods are independently written in Rust from functional descriptions and audited public ABI research, with clear credit to the original community authors who pioneered each idea.

## 1. VISE — `letilav0` (MIT License)

- Repository: https://github.com/letilav0/VISE (reviewed at commit `5f08670876891d680828b344b8e0f765ee5199f9`)
- Credited for: object creation (script task type lookup and task pinning), number plates (the functions behind them), factory vehicle versions, GTA VI 1.0.2.1 RVA verification tables, `scrThread_interp` entry invariants, 32-byte aligned `Gta6NativeCallCtx` layout, BuckMe bank pipeline research, `XGameSave` provider/interface GUID details, `TxdStore` picture override mechanics, and `UiHomeScreenApp` (`home + 0x28` / `0x40` / `0x50` / `0x90`) research, and locating the mission flag through its setter.

```text
MIT License

Copyright (c) 2026 letilav0

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
```

Notes inside VISE (`core/src/cash.cpp`) also credit:
- **ACDevkit/Kerosene** (`src/wallet.cpp`, MIT) — 1.0.2.1 BuckMe bank transaction pipeline research
- **ragetools/vi-natives**, **reditec/SparkIV**, and **reditec/openrage** — native hash names & script metadata

## 2. Police Response Time — `viper-mods` / Prince Sora (GPL-3.0-or-later)

- Repository: https://github.com/viper-mods/mod-police-response-time (reviewed at commit `1f15c5119f542a118284f552a8d34e4a28b06e81`)
- Credited for: Original police response delay mod concept (requested by Prince Sora) and the 4 verified dispatch hook sites (`CanSpawnNow`, `SpawnNewResourcesForIncident`, `DT8_SpawnCruiserForExistingOrder`, `Incident_TriggerDispatch`), and the list of gang member ped models.
- Licensing: `crates/police-response` (`larp_police_response.dll`) is kept as a strictly separate standalone crate and distributed under **GPL-3.0-or-later** (`crates/police-response/LICENSE`).

## 3. Original Community Mod Developers (Cleanroom Feature Inspirations)

The four showcase 3D smartphone apps were independently authored in Rust from public feature descriptions to demonstrate native in-phone rendering on LarpCity without requiring VISE or VIper. None of the original authors' source code, compiled binaries, artwork, icons, installers, or private file formats are copied or redistributed here. Please support and check out their original mods:

- **Dispatch Life** by **HUKZSH** — https://github.com/HUKZSH/Dispatch-Life (inspiration for `WageSlave` / `larp_career_garage.dll`)
- **Rent Mod** by **extralifemike** — https://github.com/extralifemike/gta6-rent-mod (inspiration for `BuckMe Foreclosures` / `larp_rent_businesses.dll`)
- **Homestead** by **svnvs / seven** — https://git.gtahub.st/seven/homestead (`larp_homes.dll` opens its menu using the default keyboard shortcut; install Homestead separately).
- **ViceDealerships** — https://gta6-mods.fr/en/vicedealerships-buy-cars-at-dealerships-in-world-story-save/ (inspiration for `Leonida Super Autos` / `larp_walkin_dealers.dll`)

### Rent Mod catalog

To build the business DLL with listings for local use, set `LARP_RENT_CATALOG_SOURCE` to the absolute path to `scripts/rent_mod.luau` from extralifemike's [Rent Mod v1.0](https://github.com/extralifemike/gta6-rent-mod/tree/v1.0). The build reads only the `SHOPS` table. Keep the table's order because saved ownership uses its row IDs. Builds without the input leave the business DLL inactive.

The imported table supplies map pins and purchase prices. BuckMe Foreclosures pays one tenth of the catalog's daily rent, rounded down to whole dollars. The phone app, purchases and rent still run in Rust. No Rent Mod data is tracked in this tree. Confirm permission before distributing a DLL that embeds its catalog.

### Names and lists of game data

- The names and coordinates of places (`career-garage/src/places.rs`, `venues.rs`, `jobs/`) and the names of vehicles come from VISE's catalogues (MIT, see section 1), which credit [gta6-runtime-hashes](https://github.com/shyncf-source/gta6-runtime-hashes) for the places.
- The Lüser wordmark (`larp-native/assets/luser_wordmark_256.bin`) is drawn with the [Ubuntu font](https://design.ubuntu.com/font) (Ubuntu Font Licence 1.0). The font itself is not included.

- The names and purpose of the natives that list a vehicle's parts (`larp-native/src/parts.rs`), hitch a trailer (`trailer.rs`), put a set of props on a vehicle (`prop_set.rs`) and hold what the police know (`police.rs`), and the names of the trailer models and of their loads, come from [OpenRage's native database][openrage-natives] (MIT, Copyright (c) 2026 OpenRage contributors).

## Gang operation map positions

The game-operation centers in `crates/larp-native/src/illegal_operations.rs` are adapted from
[Open GTA 6 Map by fbritoferreira and contributors][open-map], licensed under
[CC BY 4.0][cc-by]. The data is pinned to [commit 3ebf856][open-map-data]. Only the gang-operation
IDs, pin names, and positions were used. Map units were converted to game XY using the
[documented transform][open-map-coordinates]. This is the source's complete 41-pin category,
including the Ultimate Edition operation and an additional community-reported weed farm.

The SDK uses a 75 metre circle around each pin plus the game's 3 metre placement allowance.
The radii are conservatively chosen for spawn placement. OpenRAGE's
[script names][openrage-programs] and [compound strings][openrage-compounds] corroborate
the compound naming. The centers were also checked against the 20 hideout-related live map pins
in [the Xbox 1.0.2.1 runtime dataset][runtime-pins], without bundling that dataset.

[open-map]: https://github.com/fbritoferreira/gta6
[cc-by]: https://creativecommons.org/licenses/by/4.0/
[open-map-data]: https://github.com/fbritoferreira/gta6/blob/3ebf85612c8887a8ab49fc2c5c7642299b2d8ef1/public/data/locations.json
[open-map-coordinates]: https://github.com/fbritoferreira/gta6/blob/3ebf85612c8887a8ab49fc2c5c7642299b2d8ef1/docs/mobile.md
[openrage-natives]: https://github.com/ragetools/openrage/blob/5f5c0d5dd4e38c6938434a289377b9694ededafc/assets/gta6_script_names/natives-gta6-merged.json
[openrage-programs]: https://github.com/ragetools/openrage/blob/5f5c0d5dd4e38c6938434a289377b9694ededafc/assets/gta6_script_names/names-programs.tsv
[openrage-compounds]: https://github.com/ragetools/openrage/blob/5f5c0d5dd4e38c6938434a289377b9694ededafc/assets/gta6_script_names/names-text.tsv
[runtime-pins]: https://github.com/shyncf-source/gta6-runtime-hashes/blob/8ac2664ca929a279d8a14033e80985c1af9c1077/data/map_pins.tsv
