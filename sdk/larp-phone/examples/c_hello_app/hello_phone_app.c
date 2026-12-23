/*
 * hello_phone_app.c — Minimal GTA VI 3D Smartphone App Example (C99)
 *
 * Demonstrates registering a custom app icon on Jason/Lucia's 3D phone, launching a native
 * dark-mode splash + tabbed list directly on the tilted 3D phone glass, handling integrated
 * controls (Up/Down/Left/Right/Space/Ctrl), and closing cleanly back to the home grid.
 *
 * Build with MSVC / MinGW / clang-cl as a Windows x64 DLL and drop alongside
 * `larp_phone_host.dll` in `Larp/mods/`.
 */

#include <windows.h>
#include <stdint.h>
#include "../../include/larp_phone.h"

static DWORD WINAPI app_worker_thread(LPVOID unused) {
    (void)unused;

    /* 1. Wait until `larp_phone_host.dll` finishes attaching to GTA VI. */
    const LarpPhoneApiV1* phone = NULL;
    while (!phone || !phone->is_ready()) {
        phone = larp_phone_try_load();
        Sleep(100);
    }

    /* 2. Register our app tile (NULL icon = auto-generated neon purple circular badge). */
    uint8_t handle = phone->register_app("Vice Notes", NULL, 0xA855F7, 0x6D28D9, 10);
    if (handle == 0) {
        return 0;
    }

    const char* tabs[2] = { "Tasks", "About" };
    const LarpPhoneRowC tasks[3] = {
        { "Check Boatyard",   "Port Gellhorn Pier",   "Active", 1 },
        { "Meet Cal",         "Vice Beach Diner",     "Done",   0 },
        { "Clear Safe House", "Ambrosia Farmhouse",   "$2,500", 1 },
    };
    const LarpPhoneRowC about[1] = {
        { "Vice Notes v1.0",  "Built with larp-phone-sdk", "ABI v1", 1 },
    };

    int open = 0;
    int splash_ticks = 0;
    uint32_t tab = 0;
    uint32_t sel = 0;
    int dirty = 0;

    for (;;) {
        Sleep(16);

        if (open && !phone->is_phone_open()) {
            open = 0;
            phone->set_app_open(handle, 0);
            continue;
        }

        if (!open && phone->poll_launch(handle)) {
            open = 1;
            splash_ticks = 14;
            tab = 0;
            sel = 0;
            dirty = 1;
            phone->set_app_open(handle, 1);

            LarpPhoneSplashC splash = {
                "vice", "notes", "Built for Leonida's 3D Phone",
                0xA855F7, 0x6D28D9, 0
            };
            phone->render_splash_screen(handle, &splash);
            continue;
        }

        if (!open) {
            continue;
        }

        if (splash_ticks > 0) {
            /* Read and throw away, or the press that opened the app would act on the list. */
            phone->poll_input(handle);
            splash_ticks--;
            if (splash_ticks == 0) {
                dirty = 1;
            }
            continue;
        }

        uint32_t in = phone->poll_input(handle);
        uint32_t count = (tab == 0) ? 3u : 1u;

        if (in & LARP_PHONE_INPUT_BACK) {
            open = 0;
            phone->set_app_open(handle, 0);
            continue;
        }
        if (in & LARP_PHONE_INPUT_DOWN) {
            sel = (sel + 1) % count;
            dirty = 1;
        } else if (in & LARP_PHONE_INPUT_UP) {
            sel = (sel == 0) ? (count - 1) : (sel - 1);
            dirty = 1;
        } else if (in & (LARP_PHONE_INPUT_LEFT | LARP_PHONE_INPUT_RIGHT |
                         LARP_PHONE_INPUT_TAB_PREV | LARP_PHONE_INPUT_TAB_NEXT)) {
            tab = 1u - tab;
            sel = 0;
            dirty = 1;
        }

        if (dirty) {
            LarpPhoneListC screen = {
                "Vice Notes",
                0xA855F7,
                0x6D28D9,
                0,
                0,
                tabs,
                2,
                tab,
                (tab == 0) ? tasks : about,
                count,
                sel
            };
            phone->render_list_screen(handle, &screen);
            dirty = 0;
        }
    }
}

BOOL WINAPI DllMain(HINSTANCE inst, DWORD reason, LPVOID reserved) {
    (void)reserved;
    if (reason == DLL_PROCESS_ATTACH) {
        DisableThreadLibraryCalls(inst);
        HANDLE th = CreateThread(NULL, 0, app_worker_thread, NULL, 0, NULL);
        if (th) {
            CloseHandle(th);
        }
    }
    return TRUE;
}
