//! Passive Windows x64 probe DLL (verifies image identification, bank & XGameSave probes
//! without modifying game memory or installing any hooks).

#[cfg(windows)]
use larp_native::{
    bank::LiveBank, image::GameImage, log::ModLogger, ui::ModNamespace,
    xgamesave_hook::XGameSaveProbe,
};

#[cfg(windows)]
fn on_game_ready(image: GameImage) {
    let log = ModLogger::open(ModNamespace::WalkInDealers);
    log.info(&format!(
        "passive_probe: matched {} base={:#x} size={:#x} ts={:#x}",
        image.module_name(),
        image.base().as_ptr() as usize,
        image.size_of_image(),
        image.timestamp()
    ));
    log.info(&format!(
        "passive_probe: live_bank_verified={}",
        LiveBank::bind(&image).is_some()
    ));
    match XGameSaveProbe::probe(&image) {
        Some(p) => log.info(&format!(
            "passive_probe: xgamesave_ok obj={:#x} vtable={:#x}",
            p.provider_object, p.vtable
        )),
        None => log.warn("passive_probe: xgamesave not yet bound or unavailable"),
    }
}

larp_native::define_dll_entry!(on_game_ready);
