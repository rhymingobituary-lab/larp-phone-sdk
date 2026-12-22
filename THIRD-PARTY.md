# Third-Party Notices, Credits, and Provenance

This repository (`larp-phone-sdk` / `larp-sandbox-mods`) is authored with zero external Cargo runtime dependencies. All 4 phone showcase mods are independently written in Rust from functional descriptions and audited public ABI research, with clear credit to the original community authors who pioneered each idea.

## 1. VISE — `letilav0` (MIT License)

- Repository: https://github.com/letilav0/VISE (reviewed at commit `5f08670876891d680828b344b8e0f765ee5199f9`)
- Credited for: GTA VI 1.0.2.1 RVA verification tables, `scrThread_interp` entry invariants, 32-byte aligned `Gta6NativeCallCtx` layout, BuckMe bank pipeline research, `XGameSave` provider/interface GUID details, `TxdStore` picture override mechanics, and `UiHomeScreenApp` (`home + 0x28` / `0x40` / `0x50` / `0x90`) research, and locating the mission flag through its setter.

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
- **Homestead** by **svnvs / seven** — https://git.gtahub.st/seven/homestead (inspiration for `Sinkhole Realty` / `larp_homes.dll`)
- **ViceDealerships** — https://gta6-mods.fr/en/vicedealerships-buy-cars-at-dealerships-in-world-story-save/ (inspiration for `Leonida Super Autos` / `larp_walkin_dealers.dll`)
