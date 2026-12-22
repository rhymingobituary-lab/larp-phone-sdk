/*
 * larp_phone.h — GTA VI (1.0.2.1 / LarpCity) Native 3D Smartphone App SDK (ABI v1)
 *
 * Drop `larp_phone_host.dll` into `Larp/mods/` alongside your mod DLL.
 * No import library (.lib) is required: call `larp_phone_try_load()` at runtime.
 *
 * Features:
 * - Injects your app tile (custom 128x128 RGBA8 icon or auto-generated circular badge)
 *   directly into Jason/Lucia's 3D smartphone home grid with automatic multi-page pagination.
 * - Renders directly onto the tilted 3D phone glass inside Noesis `MV_Phone` (`512x1024`),
 *   either via the built-in GTA VI dark-mode list/splash renderer or raw RGBA8 pixels.
 * - Integrated native phone controls: Arrows/D-Pad/Stick, Select (`Space`/`Enter`/`A`),
 *   Back (`Ctrl`/`Backspace`/`Esc`/`B` — returns cleanly to the home grid without putting
 *   the phone away), and Tab switching (`Left`/`Right`/`LB`/`RB`).
 * - Shares one hook hub across all installed mods with zero hook conflicts.
 */

#ifndef LARP_PHONE_H
#define LARP_PHONE_H

#include <stdint.h>
#include <stddef.h>

#ifdef __cplusplus
extern "C" {
#endif

#define LARP_PHONE_ABI_VERSION 1u

/* Edge-triggered input flags returned by `poll_input(handle)`. */
#define LARP_PHONE_INPUT_UP       (1u << 0)
#define LARP_PHONE_INPUT_DOWN     (1u << 1)
#define LARP_PHONE_INPUT_LEFT     (1u << 2)
#define LARP_PHONE_INPUT_RIGHT    (1u << 3)
#define LARP_PHONE_INPUT_SELECT   (1u << 4) /* Space / Enter / Gamepad A */
#define LARP_PHONE_INPUT_BACK     (1u << 5) /* Ctrl / Backspace / Esc / Gamepad B */
#define LARP_PHONE_INPUT_TAB_PREV (1u << 6) /* Q / Gamepad LB */
#define LARP_PHONE_INPUT_TAB_NEXT (1u << 7) /* E / Gamepad RB */

typedef struct LarpPhoneRowC {
    const char* title;    /* Required UTF-8 primary title */
    const char* subtitle; /* Optional UTF-8 secondary line (NULL or "" to omit) */
    const char* badge;    /* Optional UTF-8 right-aligned pill/price (NULL or "" to omit) */
    uint8_t     enabled;  /* 1 = active white text, 0 = dimmed */
} LarpPhoneRowC;

typedef struct LarpPhoneListC {
    const char*         title;            /* App header title */
    uint32_t            accent_top_rgb;   /* Primary brand accent 0xRRGGBB (e.g. 0xF59E0B) */
    uint32_t            accent_bottom_rgb;/* Secondary gradient 0xRRGGBB (e.g. 0xB91C1C) */
    uint64_t            bank_balance;     /* Displayed top-right when `show_bank != 0` */
    uint8_t             show_bank;        /* 1 = show formatted `$16,686`, 0 = hide */
    const char* const*  tabs;             /* Array of `tab_count` UTF-8 tab titles */
    uint32_t            tab_count;        /* Number of tabs (0..8) */
    uint32_t            active_tab;       /* Active tab index */
    const LarpPhoneRowC* rows;            /* Array of `row_count` rows */
    uint32_t            row_count;        /* Number of rows (0..256) */
    uint32_t            selected_index;   /* Highlighted row index */
} LarpPhoneListC;

typedef struct LarpPhoneSplashC {
    const char* word_a;           /* First splash line (white on dark, dark on bright) */
    const char* word_b;           /* Second splash line (accent color; NULL or "" to omit) */
    const char* tagline;          /* Bottom subtitle (NULL or "" to omit) */
    uint32_t    accent_top_rgb;   /* Primary brand accent 0xRRGGBB */
    uint32_t    accent_bottom_rgb;/* Secondary gradient 0xRRGGBB */
    uint8_t     bright_splash;    /* 0 = dark navy + neon frame (rydeme), 1 = bright fill (scooter bros) */
} LarpPhoneSplashC;

typedef struct LarpPhoneApiV1 {
    uint32_t abi_version;   /* == LARP_PHONE_ABI_VERSION (1) */
    uint32_t struct_size;   /* == sizeof(LarpPhoneApiV1) */
    uint32_t canvas_width;  /* 512 */
    uint32_t canvas_height; /* 1024 */
    uint32_t icon_size;     /* 128 (128x128 RGBA8 straight alpha) */
    uint32_t safe_top_px;   /* 264 (top 0..96 status bar, 102..256 reminders card) */

    /* Returns 1 once `larp_phone_host.dll` has attached to GTA VI's script tick & hooks. */
    uint8_t (*is_ready)(void);

    /* Returns 1 while Jason/Lucia's 3D smartphone is pulled up. */
    uint8_t (*is_phone_open)(void);

    /* Returns 1 while any custom app currently owns the 3D phone glass. */
    uint8_t (*is_app_open)(void);

    /*
     * Registers a new app on the 3D smartphone home grid.
     * - `name_utf8`: Display label shown in the native bottom hover pill.
     * - `icon_rgba_128x128`: Optional 128*128*4 RGBA8 pixel buffer, or NULL to auto-generate
     *   a crisp circular badge using `accent_top_rgb` / `accent_bottom_rgb`.
     * - `order`: Sort order relative to other third-party apps (lower appears earlier).
     * Returns a non-zero app handle (6..32), or 0 if not ready / full.
     */
    uint8_t (*register_app)(
        const char*    name_utf8,
        const uint8_t* icon_rgba_128x128,
        uint32_t       accent_top_rgb,
        uint32_t       accent_bottom_rgb,
        uint32_t       order
    );

    /* Consumes a pending launch triggered when the player pressed Select on your tile. */
    uint8_t (*poll_launch)(uint8_t handle);

    /* Marks your app open (1) or closed (0) on the 3D phone glass. */
    void (*set_app_open)(uint8_t handle, uint8_t open);

    /* Polls edge-triggered LARP_PHONE_INPUT_* flags while your app owns the screen. */
    uint32_t (*poll_input)(uint8_t handle);

    /*
     * Uploads a raw RGBA8 framebuffer directly onto the 3D phone glass (`512x1024` recommended).
     * Call only when your pixels change — the host double-buffers and notifies Noesis automatically.
     */
    uint8_t (*upload_screen_rgba)(
        uint8_t        handle,
        const uint8_t* rgba,
        uint32_t       width,
        uint32_t       height
    );

    /* Renders a native GTA VI OLED dark-mode list UI directly onto the 3D phone glass. */
    uint8_t (*render_list_screen)(uint8_t handle, const LarpPhoneListC* desc);

    /* Renders a native GTA VI launch splash screen directly onto the 3D phone glass. */
    uint8_t (*render_splash_screen)(uint8_t handle, const LarpPhoneSplashC* desc);
} LarpPhoneApiV1;

typedef const LarpPhoneApiV1* (*larp_phone_get_api_v1_fn)(void);

#ifdef _WIN32
#include <windows.h>

/*
 * Runtime discovery helper (no .lib required).
 * Returns a validated pointer to `LarpPhoneApiV1` if `larp_phone_host.dll` is loaded and
 * ABI-compatible, or NULL otherwise. Safe to call repeatedly until `api->is_ready() != 0`.
 */
static inline const LarpPhoneApiV1* larp_phone_try_load(void) {
    HMODULE mod = GetModuleHandleW(L"larp_phone_host.dll");
    if (!mod) {
        return NULL;
    }
    larp_phone_get_api_v1_fn fn =
        (larp_phone_get_api_v1_fn)GetProcAddress(mod, "larp_phone_get_api_v1");
    if (!fn) {
        return NULL;
    }
    const LarpPhoneApiV1* api = fn();
    if (!api || api->abi_version != LARP_PHONE_ABI_VERSION ||
        api->struct_size < sizeof(LarpPhoneApiV1)) {
        return NULL;
    }
    return api;
}
#endif /* _WIN32 */

#ifdef __cplusplus
}
#endif

#endif /* LARP_PHONE_H */
