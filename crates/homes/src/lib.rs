//! Standalone LarpCity Homes, Garages, Furnishing & Pets mod (`larp_homes.dll`).

pub mod actions;
pub mod catalog;
pub mod editor;
pub mod i18n;
pub mod map;
pub mod ownership;
pub mod parking;
pub mod payment;
pub mod pets;
pub mod phone;

use larp_native::money::MoneyJournal;
use larp_native::ui::ModNamespace;

use crate::actions::HomeAction;
use crate::catalog::furniture::FurnitureCatalog;
use crate::editor::Editor;
use crate::i18n::Language;
use crate::map::HomeMapPins;
use crate::ownership::Ownership;
use crate::parking::Parking;
use crate::pets::{Farm, Pets};

pub struct HomesMod {
    pub furniture_catalog: FurnitureCatalog,
    pub ownership: Ownership,
    pub journal: MoneyJournal,
    pub editor: Editor,
    pub actions: HomeAction,
    pub parking: Parking,
    pub pets: Pets,
    pub farm: Farm,
    pub pins: HomeMapPins,
    pub language: Language,
}

impl HomesMod {
    pub fn new(language: Language) -> Self {
        Self {
            furniture_catalog: FurnitureCatalog::default_catalog(),
            ownership: Ownership::new(),
            journal: MoneyJournal::new(ModNamespace::Homes),
            editor: Editor::new(),
            actions: HomeAction::default(),
            parking: Parking::new(),
            pets: Pets::new(),
            farm: Farm::new(),
            pins: HomeMapPins::default(),
            language,
        }
    }
}

#[cfg(windows)]
mod win_entry {
    use std::sync::{Mutex, OnceLock};

    use super::*;
    use larp_native::bank::LiveBank;
    use larp_native::image::GameImage;
    use larp_native::input::{sample_live_key_mask, InputArbiter, InputTracker, KeyCode};
    use larp_native::log::ModLogger;
    use larp_native::money::{refusal_message, MoneyError};
    use larp_native::native::{hashes, NativeRegistry, NativeValue, DEALERSHIP_SLICE_NATIVES};
    use larp_native::native_phone::SharedNativePhone;
    use larp_native::notify::LiveNotifier;
    use larp_native::phone_ui::glass_renderer::PhoneGlassRenderer;
    use larp_native::phone_ui::PhoneScreenSnapshot;
    use larp_native::story::LiveStory;
    use larp_native::tick::{GameContext, TickRegistration};

    use crate::catalog::garages::GARAGES;
    use crate::catalog::homes::HOMES;
    use crate::catalog::PropertyRef;
    use crate::ownership::OwnershipError;
    use crate::pets::{AnimalKind, PetKind};
    use crate::phone::{HomeUi, HomeView};
    use larp_native::save::{SaveIdentity, SidecarStore};

    struct LiveState {
        mod_state: HomesMod,
        tracker: InputTracker,
        arbiter: InputArbiter,
        glass: PhoneGlassRenderer,
        open: bool,
        view: HomeView,
        selected: usize,
        logged_first_tick: bool,
        blips_placed: bool,
        store: SidecarStore,
    }

    struct LiveRuntime {
        registry: NativeRegistry,
        bank: Option<LiveBank>,
        story: Option<LiveStory>,
        notifier: Option<LiveNotifier>,
        native_phone: Option<&'static SharedNativePhone>,
        logger: ModLogger,
        state: Mutex<LiveState>,
        _tick: TickRegistration,
    }

    unsafe impl Sync for LiveRuntime {}
    unsafe impl Send for LiveRuntime {}

    static LIVE_RUNTIME: OnceLock<LiveRuntime> = OnceLock::new();

    fn next_view(v: HomeView) -> HomeView {
        match v {
            HomeView::Listings => HomeView::Garages,
            HomeView::Garages => HomeView::QuickWarp,
            HomeView::QuickWarp => HomeView::Editor,
            HomeView::Editor => HomeView::Pets,
            HomeView::Pets => HomeView::Listings,
        }
    }

    fn prev_view(v: HomeView) -> HomeView {
        match v {
            HomeView::Listings => HomeView::Pets,
            HomeView::Garages => HomeView::Listings,
            HomeView::QuickWarp => HomeView::Garages,
            HomeView::Editor => HomeView::QuickWarp,
            HomeView::Pets => HomeView::Editor,
        }
    }

    fn payment_error(err: &OwnershipError) -> String {
        refusal_message(match err {
            OwnershipError::Money(money) => Some(money),
            _ => None,
        })
    }

    fn on_live_tick(ctx: GameContext) {
        let Some(rt) = LIVE_RUNTIME.get() else {
            return;
        };
        let Ok(mut st) = rt.state.try_lock() else {
            return;
        };

        let ped_handle = match ctx.call(&rt.registry, hashes::PLAYER_PED_ID, &[]) {
            Ok(NativeValue::Handle(h)) if h.is_valid() => h,
            _ => return,
        };
        let player_pos = match ctx.call(
            &rt.registry,
            hashes::GET_ENTITY_COORDS,
            &[NativeValue::Handle(ped_handle), NativeValue::Bool(true)],
        ) {
            Ok(NativeValue::Vec3(p)) => p,
            _ => return,
        };
        let in_world = player_pos[0].abs() > 0.01 || player_pos[1].abs() > 0.01 || player_pos[2].abs() > 0.01;
        let is_playing = matches!(
            ctx.call(&rt.registry, hashes::IS_PLAYER_PLAYING, &[NativeValue::Int(0)]),
            Ok(NativeValue::Bool(true))
        );
        let is_dead = matches!(
            ctx.call(&rt.registry, hashes::IS_PLAYER_DEAD, &[NativeValue::Int(0)]),
            Ok(NativeValue::Bool(true))
        );
        let now_ms = match ctx.call(&rt.registry, hashes::GET_GAME_TIMER, &[]) {
            Ok(NativeValue::Int(t)) => t,
            _ => 0,
        };

        if !st.logged_first_tick && in_world {
            st.logged_first_tick = true;
            rt.logger.info(&format!(
                "first live world tick #{}: 13 homes, 20 garages, {} furniture items ready (Sinkhole Realty native phone app, pos=({:.1},{:.1},{:.1}))",
                ctx.tick_number(),
                st.mod_state.furniture_catalog.all().len(),
                player_pos[0],
                player_pos[1],
                player_pos[2]
            ));
        }

        if in_world && is_playing && now_ms > 5_000 && ctx.has_script_handler() && !st.blips_placed {
            st.blips_placed = true;
            for h in &HOMES {
                let _ = ctx.call(
                    &rt.registry,
                    hashes::BLIP_ADD_FOR_COORDS,
                    &[
                        NativeValue::Uint(0xFA79_D23F), // BLIP_STYLE_SAFEHOUSE
                        NativeValue::Vec3([h.entry.x, h.entry.y, h.entry.z]),
                    ],
                );
            }
            rt.logger.info(&format!("placed {} home map blips", HOMES.len()));
        }

        if let Some(hub) = ctx.hub() {
            st.arbiter.sync_from_hub(hub);
        }
        let mut input = st.tracker.sample(sample_live_key_mask());
        let up_held = input.edge(KeyCode::Up).down || input.edge(KeyCode::PadUp).down;
        let down_held = input.edge(KeyCode::Down).down || input.edge(KeyCode::PadDown).down;
        if let Some(np) = rt.native_phone {
            np.tick(ctx.tick_number(), up_held, down_held);
        }
        st.arbiter.apply_to(&mut input);

        if (!is_playing || is_dead) && st.open {
            st.open = false;
            st.arbiter.release_focus(ModNamespace::Homes);
        }

        let mut just_launched = false;
        if let Some(np) = rt.native_phone {
            if st.open && !np.is_phone_open() {
                st.open = false;
                st.arbiter.release_focus(ModNamespace::Homes);
                np.set_app_open(ModNamespace::Homes, false);
            } else if np.poll_launch(ModNamespace::Homes) {
                if st.arbiter.acquire_focus(ModNamespace::Homes) {
                    st.open = true;
                    st.glass.begin_splash();
                    np.set_app_open(ModNamespace::Homes, true);
                    just_launched = true;
                } else {
                    np.set_app_open(ModNamespace::Homes, false);
                }
            }
        }

        let post_note = |msg: &str| {
            rt.logger.info(msg);
            if let Some(n) = rt.notifier {
                unsafe { n.post_mobile_card("Sinkhole Realty", msg, 5.0) };
            }
        };

        let frame_out = if st.open {
            if !just_launched {
                let item_len = HomeUi::item_count(st.view).max(1);
                if input.consume_pressed(ModNamespace::Homes, KeyCode::Down)
                    || input.consume_pressed(ModNamespace::Homes, KeyCode::PadDown)
                {
                    st.selected = (st.selected + 1) % item_len;
                } else if input.consume_pressed(ModNamespace::Homes, KeyCode::Up)
                    || input.consume_pressed(ModNamespace::Homes, KeyCode::PadUp)
                {
                    st.selected = st.selected.checked_sub(1).unwrap_or(item_len - 1);
                } else if input.consume_pressed(ModNamespace::Homes, KeyCode::Right)
                    || input.consume_pressed(ModNamespace::Homes, KeyCode::PadRight)
                {
                    st.view = next_view(st.view);
                    st.selected = 0;
                } else if input.consume_pressed(ModNamespace::Homes, KeyCode::Left)
                    || input.consume_pressed(ModNamespace::Homes, KeyCode::PadLeft)
                {
                    st.view = prev_view(st.view);
                    st.selected = 0;
                } else if input.consume_pressed(ModNamespace::Homes, KeyCode::Back)
                    || input.consume_pressed(ModNamespace::Homes, KeyCode::PadCancelB)
                {
                    st.open = false;
                    st.arbiter.release_focus(ModNamespace::Homes);
                } else if input.consume_pressed(ModNamespace::Homes, KeyCode::Enter)
                    || input.consume_pressed(ModNamespace::Homes, KeyCode::Space)
                    || input.consume_pressed(ModNamespace::Homes, KeyCode::PadConfirmA)
                {
                    let save_id = SaveIdentity { slot: 1, generation: 1 };
                    let mission_active = rt.story.is_some_and(|s| s.mission_active());
                    let warp_to = |pos: [f32; 3]| {
                        let _ = ctx.call(
                            &rt.registry,
                            hashes::SET_ENTITY_COORDS,
                            &[
                                NativeValue::Handle(ped_handle),
                                NativeValue::Vec3(pos),
                                NativeValue::Bool(false),
                                NativeValue::Bool(false),
                                NativeValue::Bool(false),
                                NativeValue::Bool(true),
                                NativeValue::Float(0.0),
                            ],
                        );
                    };
                    match st.view {
                        // Buying and warping can both derail a running mission.
                        HomeView::Listings | HomeView::QuickWarp | HomeView::Garages if mission_active => {
                            post_note(&refusal_message(Some(&MoneyError::MissionActive)));
                        }
                        HomeView::Listings | HomeView::QuickWarp => {
                            let home = HOMES[st.selected % HOMES.len()];
                            let pref = PropertyRef::Home(home.id);
                            if st.mod_state.ownership.is_owned(pref) || st.view == HomeView::QuickWarp {
                                warp_to([home.entry.x, home.entry.y, home.entry.z]);
                                post_note(&format!("Warped to {} ({})", home.name, home.district));
                                st.open = false;
                                st.arbiter.release_focus(ModNamespace::Homes);
                            } else {
                                let bank_ref = rt.bank;
                                let bal = bank_ref
                                    .and_then(|b| unsafe { b.read_bank_balance() });
                                let buy_res = {
                                    let ms = &mut st.mod_state;
                                    ms.ownership.buy(
                                        pref,
                                        0,
                                        home.price,
                                        save_id,
                                        &mut ms.journal,
                                        bal.unwrap_or(0),
                                        mission_active,
                                        |amt| bank_ref.and_then(|b| unsafe { b.apply_bank_delta(-(amt as i64)) }),
                                    )
                                };
                                match buy_res {
                                    Ok(paid) => {
                                        let _ = st.mod_state.ownership.save(&st.store, save_id, save_id);
                                        post_note(&format!("Purchased {} for ${paid}", home.name));
                                    }
                                    Err(_) if bal.is_none() => post_note(&refusal_message(None)),
                                    Err(err) => post_note(&payment_error(&err)),
                                }
                            }
                        }
                        HomeView::Garages => {
                            let garage = GARAGES[st.selected % GARAGES.len()];
                            let pref = PropertyRef::Garage(garage.id);
                            if st.mod_state.ownership.is_owned(pref) {
                                warp_to([garage.entry.x, garage.entry.y, garage.entry.z]);
                                post_note(&format!("Warped to {} ({})", garage.name, garage.district));
                                st.open = false;
                                st.arbiter.release_focus(ModNamespace::Homes);
                            } else {
                                let bank_ref = rt.bank;
                                let bal = bank_ref
                                    .and_then(|b| unsafe { b.read_bank_balance() });
                                let buy_res = {
                                    let ms = &mut st.mod_state;
                                    ms.ownership.buy(
                                        pref,
                                        0,
                                        garage.price,
                                        save_id,
                                        &mut ms.journal,
                                        bal.unwrap_or(0),
                                        mission_active,
                                        |amt| bank_ref.and_then(|b| unsafe { b.apply_bank_delta(-(amt as i64)) }),
                                    )
                                };
                                match buy_res {
                                    Ok(paid) => {
                                        let _ = st.mod_state.ownership.save(&st.store, save_id, save_id);
                                        post_note(&format!("Purchased {} for ${paid}", garage.name));
                                    }
                                    Err(_) if bal.is_none() => post_note(&refusal_message(None)),
                                    Err(err) => post_note(&payment_error(&err)),
                                }
                            }
                        }
                        HomeView::Editor => {
                            let all = st.mod_state.furniture_catalog.all();
                            if let Some(item) = all.get(st.selected % all.len().max(1)) {
                                post_note(&format!("Selected decor: {} ({:?})", item.display_name, item.category));
                            }
                        }
                        HomeView::Pets => {
                            let first_home = HOMES[0].id;
                            let first_yard_home = HOMES.iter().find(|h| h.has_yard).map(|h| h.id).unwrap_or(first_home);
                            match st.selected {
                                0 => match st.mod_state.pets.adopt(PetKind::Dog, first_home) {
                                    Ok(()) => post_note("Adopted companion Dog at your home."),
                                    Err(_) => post_note("Already have an active pet — rehome it first."),
                                },
                                1 => match st.mod_state.pets.adopt(PetKind::Cat, first_home) {
                                    Ok(()) => post_note("Adopted companion Cat at your home."),
                                    Err(_) => post_note("Already have an active pet — rehome it first."),
                                },
                                2 => match st.mod_state.pets.rehome() {
                                    Ok(p) => post_note(&format!("Rehomed {:?}.", p.kind)),
                                    Err(_) => post_note("No active pet to rehome."),
                                },
                                3 => {
                                    let _ = st.mod_state.farm.place(AnimalKind::Chicken, first_yard_home);
                                    post_note("Placed Yard Chicken at your yard-eligible home.");
                                }
                                4 => {
                                    let _ = st.mod_state.farm.place(AnimalKind::Pig, first_yard_home);
                                    post_note("Placed Yard Pig at your yard-eligible home.");
                                }
                                5 => {
                                    let _ = st.mod_state.farm.place(AnimalKind::Goat, first_yard_home);
                                    post_note("Placed Yard Goat at your yard-eligible home.");
                                }
                                _ => {
                                    let _ = st.mod_state.farm.place(AnimalKind::Cow, first_yard_home);
                                    post_note("Placed Yard Cow at your yard-eligible home.");
                                }
                            }
                        }
                    }
                }
            }
            if st.open {
                Some(HomeUi::render(
                    st.mod_state.language,
                    st.view,
                    &st.mod_state.ownership,
                    st.selected,
                ))
            } else {
                None
            }
        } else {
            None
        };

        if let Some(np) = rt.native_phone {
            np.set_app_open(ModNamespace::Homes, st.open);
        }

        if let Some(hub) = ctx.hub() {
            st.arbiter.sync_to_hub(hub, ModNamespace::Homes);
        }
        if let Some(np) = rt.native_phone {
            if let Some(panel) = frame_out.as_ref().and_then(|f| f.active_panel.as_ref()) {
                let clock = PhoneScreenSnapshot::read_clock_hhmm(ctx, &rt.registry);
                let bal = rt
                    .bank
                    .and_then(|b| unsafe { b.read_total_money() })
                    .unwrap_or(0);
                let active_tab = match st.view {
                    HomeView::Listings => 0,
                    HomeView::Garages => 1,
                    HomeView::QuickWarp => 2,
                    HomeView::Editor => 3,
                    HomeView::Pets => 4,
                };
                let tabs = vec![
                    "Homes".into(),
                    "Garages".into(),
                    "Warp".into(),
                    "Decor".into(),
                    "Pets".into(),
                ];
                let snap = PhoneScreenSnapshot::from_ui_panel(panel, clock, bal, tabs, active_tab);
                st.glass.publish(np, ModNamespace::Homes, Some(snap));
            } else {
                st.glass.publish(np, ModNamespace::Homes, None);
            }
        }
    }

    pub fn start_dll(image: GameImage) {
        let logger = ModLogger::open(ModNamespace::Homes);
        logger.info(&format!(
            "matched {} base={:#x} size={:#x}",
            image.module_name(),
            image.base().as_ptr() as usize,
            image.size_of_image()
        ));
        let Ok(registry) = NativeRegistry::bind_from_image(&image, DEALERSHIP_SLICE_NATIVES) else {
            logger.warn("native prologue bind failed; remaining inactive");
            return;
        };
        let bank = LiveBank::bind(&image);
        let story = LiveStory::bind(&image);
        let notifier = LiveNotifier::bind(&image);
        let Ok(tick) = TickRegistration::install(&image, on_live_tick) else {
            logger.warn("script_tick install/chain refused; remaining inactive");
            return;
        };
        let native_phone = tick.hub().and_then(|hub| {
            let np = SharedNativePhone::get_or_init(
                hub,
                image.base().as_ptr() as usize,
                image.size_of_image(),
            )?;
            let _ = np.register_app(ModNamespace::Homes);
            Some(np)
        });
        logger.info(&format!(
            "Sinkhole Realty app registered on shared tick hub slot {} (bank_ok={} notify_ok={} native_phone=[{}])",
            tick.slot(),
            bank.is_some(),
            notifier.is_some(),
            native_phone.map(|p| p.status_summary()).unwrap_or_else(|| "none".into())
        ));
        let store_root = std::env::var_os("LOCALAPPDATA")
            .map(std::path::PathBuf::from)
            .unwrap_or_else(std::env::temp_dir)
            .join("larp")
            .join("sandbox-saves");
        let store = SidecarStore::new(store_root);
        let mut mod_state = HomesMod::new(Language::En);
        let save_id = SaveIdentity { slot: 1, generation: 1 };
        if let Ok(loaded) = Ownership::load(&store, save_id) {
            mod_state.ownership = loaded;
        }
        let _ = LIVE_RUNTIME.set(LiveRuntime {
            registry,
            bank,
            story,
            notifier,
            native_phone,
            logger,
            state: Mutex::new(LiveState {
                mod_state,
                tracker: InputTracker::new(),
                arbiter: InputArbiter::new(),
                glass: PhoneGlassRenderer::new(),
                open: false,
                view: HomeView::Listings,
                selected: 0,
                logged_first_tick: false,
                blips_placed: false,
                store,
            }),
            _tick: tick,
        });
    }
}

larp_native::define_dll_entry!(win_entry::start_dll);
