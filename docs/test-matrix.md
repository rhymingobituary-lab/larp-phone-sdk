# Isolated Acceptance Test Matrix — Five Standalone LarpCity Mods

## Gate 0: Pre-Launch Backup & Isolation (Required Before First Game Run)

1. Confirm GTA VI and LarpCity are closed.
2. Copy `<larp_data_dir>/7952987A/` and packaged `Larp/options.ini` + `Larp/controls.ini` into a timestamped backup directory.
3. Record relative file list and SHA-256 manifest; verify 100% hash match between live and backup.
4. Create an isolated copy of the packaged `Larp` launcher, `LARP_LINUX_DATA`, and Proton prefix; confirm isolated paths in launch logs before loading any DLL.

## Gate 1: Passive & Tick-Chaining Smoke Tests (Isolated Copy Only)

| Scenario | DLLs Loaded | Pass Criteria |
| --- | --- | --- |
| Passive single load | `passive_probe.dll` | Game boots to free roam; PE build/import check succeeds; zero crashes; original save hashes unchanged. |
| Two-DLL tick chain | `larp_walkin_dealers.dll` + `larp_career_garage.dll` | First DLL installs `LARPMOD1`/`LARPHUB1` at `0x03DE2550`; second chains into same hub; `scrThread_interp` executes once per entry. |
| Five-DLL full chain | All 5 DLLs | All 5 register cleanly in shared hub; removing any 1 DLL between launches leaves the remaining 4 active. |

## Gate 2: Live Runtime Wiring & Feature Acceptance (After Gate 1 Passes)

1. Wire live Win32/XInput polling, game text/HUD rendering (`hud_hint`/`interaction_text`/`objective_text`), BuckMe bank pipeline (`cash.cpp` RVAs), `XGameSave` story-save hooks, and 4-site police dispatch detours.
2. Verify each mod individually in isolated copy:
   - `larp_walkin_dealers.dll`: walk-in stand & catalog purchase, BuckMe debit, delivery, Pay 'n' Spray registration, reload, removal.
   - `larp_rent_businesses.dll`: buy/sell across two story slots, 1-day rent payout, gang takeover through hideout boss, DLL removal/re-addition.
   - `larp_career_garage.dll`: all 5 jobs, outfit restore, death continuity, 3 showrooms daily rotation, garage retrieve/sell, coexistence with `larp_walkin_dealers.dll`.
   - `larp_homes.dll`: buy home/garage, place/move/remove furniture without interior re-entry duplication, park/deliver, adopt/rehome pet & farm animal, mission cleanup, coexistence with `larp_rent_businesses.dll`.
   - `larp_police_response.dll`: 360s free-roam gang delay, nearby officer intervention, escape + return within/after 15 game minutes (investigators without revived pursuit), major-crime escalation, mission/death/reload cancellation, Rent hideout exclusion.
3. Re-hash live original `<larp_data_dir>/7952987A/` and `options.ini`/`controls.ini` after every test run to confirm zero unintended changes.
