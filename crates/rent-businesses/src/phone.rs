//! BuckMe Foreclosures phone app with buy/sell confirmation and raid settings.

use larp_native::input::{InputArbiter, InputSnapshot, KeyCode};
use larp_native::ui::{ModNamespace, UiFrame, UiItem, UiPanel};

use crate::catalog::{Catalog, Point, PropertyEntry, PropertyId};
use crate::ledger::Ledger;
use crate::settings::AppSettings;

/// Maximum distance (m) to stand at a property to buy it on the `Here` page.
pub const HERE_RADIUS_M: f32 = 25.0;

/// Maximum number of nearest unowned properties listed on `ForSale`.
pub const FOR_SALE_LIMIT: usize = 40;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(usize)]
pub enum PhonePage {
    Mine,
    Here,
    ForSale,
    Settings,
}

impl PhonePage {
    pub const ALL: [Self; 4] = [Self::Mine, Self::Here, Self::ForSale, Self::Settings];

    pub const fn index(self) -> usize {
        self as usize
    }

    pub const fn next(self) -> Self {
        Self::ALL[(self.index() + 1) % Self::ALL.len()]
    }

    pub const fn prev(self) -> Self {
        Self::ALL[(self.index() + Self::ALL.len() - 1) % Self::ALL.len()]
    }

    pub const fn caption(self) -> &'static str {
        match self {
            Self::Mine => "Mine",
            Self::Here => "Nearby",
            Self::ForSale => "For Sale",
            Self::Settings => "Settings",
        }
    }

    pub const fn title(self) -> &'static str {
        match self {
            Self::Mine => "Properties — Mine",
            Self::Here => "Properties — For Sale Nearby",
            Self::ForSale => "Properties — For Sale (40 Nearest)",
            Self::Settings => "Settings",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum PhoneAction {
    None,
    BuyConfirmed(PropertyId),
    SellConfirmed(PropertyId),
    SetWaypoint { property_id: PropertyId, target: Point },
    SettingsChanged { previous: AppSettings },
    Closed,
}

#[derive(Debug, Clone)]
pub struct PhoneApp {
    pub open: bool,
    pub page: PhonePage,
    pub selected: usize,
    pending_confirm: Option<PropertyId>,
    pub settings: AppSettings,
}

impl Default for PhoneApp {
    fn default() -> Self {
        Self::new()
    }
}

impl PhoneApp {
    pub const fn new() -> Self {
        Self {
            open: false,
            page: PhonePage::Mine,
            selected: 0,
            pending_confirm: None,
            settings: AppSettings::DEFAULT,
        }
    }

    pub fn open(&mut self, arbiter: &mut InputArbiter) -> bool {
        if arbiter.acquire_focus(ModNamespace::RentBusinesses) {
            self.open = true;
            self.pending_confirm = None;
            true
        } else {
            false
        }
    }

    /// Opens the nearby listings with the venue from the arrival notice already selected.
    pub fn open_nearby(
        &mut self,
        arbiter: &mut InputArbiter,
        catalog: &Catalog,
        ledger: &Ledger,
        player_pos: Point,
        id: PropertyId,
    ) -> bool {
        if ledger.is_owned(id) {
            return false;
        }
        let Some(selected) = catalog.near(player_pos, HERE_RADIUS_M)
            .into_iter().position(|nearby| nearby == id)
        else {
            return false;
        };
        if !self.open(arbiter) {
            return false;
        }
        self.page = PhonePage::Here;
        self.selected = selected;
        true
    }

    pub fn close(&mut self, arbiter: &mut InputArbiter) {
        self.open = false;
        self.pending_confirm = None;
        arbiter.release_focus(ModNamespace::RentBusinesses);
    }

    /// Processes input and renders the current phone page as a namespaced [`UiFrame`].
    pub fn tick(
        &mut self,
        input: &mut InputSnapshot,
        arbiter: &mut InputArbiter,
        catalog: &Catalog,
        ledger: &Ledger,
        player_pos: Point,
        past_due_property: Option<PropertyId>,
    ) -> (UiFrame, PhoneAction) {
        arbiter.apply_to(input);
        if !self.open {
            return (UiFrame::empty(), PhoneAction::None);
        }

        if input.consume_pressed(ModNamespace::RentBusinesses, KeyCode::Back)
            || input.consume_pressed(ModNamespace::RentBusinesses, KeyCode::PadCancelB)
        {
            if self.pending_confirm.is_some() {
                self.pending_confirm = None;
            } else {
                self.close(arbiter);
                return (UiFrame::empty(), PhoneAction::Closed);
            }
        }

        if input.consume_pressed(ModNamespace::RentBusinesses, KeyCode::Right)
            || input.consume_pressed(ModNamespace::RentBusinesses, KeyCode::PadRight)
        {
            self.page = self.page.next();
            self.selected = 0;
            self.pending_confirm = None;
        } else if input.consume_pressed(ModNamespace::RentBusinesses, KeyCode::Left)
            || input.consume_pressed(ModNamespace::RentBusinesses, KeyCode::PadLeft)
        {
            self.page = self.page.prev();
            self.selected = 0;
            self.pending_confirm = None;
        }

        let (mut items, ids) = self.build_items(catalog, ledger, player_pos, past_due_property);

        if !items.is_empty() {
            if input.consume_pressed(ModNamespace::RentBusinesses, KeyCode::Down)
                || input.consume_pressed(ModNamespace::RentBusinesses, KeyCode::PadDown)
            {
                self.selected = (self.selected + 1) % items.len();
                self.pending_confirm = None;
            } else if input.consume_pressed(ModNamespace::RentBusinesses, KeyCode::Up)
                || input.consume_pressed(ModNamespace::RentBusinesses, KeyCode::PadUp)
            {
                self.selected = self.selected.checked_sub(1).unwrap_or(items.len() - 1);
                self.pending_confirm = None;
            }
        } else {
            self.selected = 0;
        }

        let mut action = PhoneAction::None;
        let confirm = input.consume_pressed(ModNamespace::RentBusinesses, KeyCode::Enter)
            || input.consume_pressed(ModNamespace::RentBusinesses, KeyCode::Space)
            || input.consume_pressed(ModNamespace::RentBusinesses, KeyCode::PadConfirmA);

        if confirm && self.page == PhonePage::Settings {
            let previous = self.settings;
            match self.selected {
                0 => self.settings.raids.timer = self.settings.raids.timer.next(),
                1 => self.settings.raids.difficulty = self.settings.raids.difficulty.next(),
                2 => self.settings.rent_modifier = self.settings.rent_modifier.next(),
                _ => {}
            }
            if self.settings != previous {
                action = PhoneAction::SettingsChanged { previous };
                items = self.settings_items();
            }
        } else if confirm {
            if let Some(&prop_id) = ids.get(self.selected) {
                match self.page {
                    PhonePage::Here => {
                        if !ledger.is_owned(prop_id) {
                            if self.pending_confirm == Some(prop_id) {
                                self.pending_confirm = None;
                                action = PhoneAction::BuyConfirmed(prop_id);
                            } else {
                                self.pending_confirm = Some(prop_id);
                            }
                        }
                    }
                    PhonePage::Mine => {
                        if self.pending_confirm == Some(prop_id) {
                            self.pending_confirm = None;
                            action = PhoneAction::SellConfirmed(prop_id);
                        } else {
                            self.pending_confirm = Some(prop_id);
                        }
                    }
                    PhonePage::ForSale => {
                        if let Some(entry) = catalog.get(prop_id) {
                            action = PhoneAction::SetWaypoint {
                                property_id: prop_id,
                                target: entry.position,
                            };
                        }
                    }
                    PhonePage::Settings => {}
                }
            }
        }

        if let (PhonePage::Here, Some(pending), Some(&selected)) =
            (self.page, self.pending_confirm, ids.get(self.selected))
        {
            if pending == selected {
                let item = &mut items[self.selected];
                item.detail = item.detail.replace(" | Buy", " | Confirm");
            }
        }

        let footer = if self.page == PhonePage::Settings {
            "Select to change the highlighted setting".to_string()
        } else if self.pending_confirm.is_some() {
            "Press Enter / A again to confirm | Back to cancel".to_string()
        } else {
            "Left/Right: Page | Up/Down: Select | Enter: Action | Back: Close".to_string()
        };

        let mut frame = UiFrame::empty();
        let _ = frame.set_panel(UiPanel {
            owner: ModNamespace::RentBusinesses,
            title: self.page.title().to_string(),
            subtitle: format!("Owned: {}", ledger.owned_list().len()),
            selected_index: self.selected,
            items,
            footer_hint: footer,
        });
        (frame, action)
    }

    fn sale_quote(&self, listing: &PropertyEntry) -> String {
        let daily = self.settings.rent_modifier.apply(listing.daily_rent);
        if daily == 0 {
            return format!("${} · $0/day", listing.price);
        }
        let payback = listing.price.div_ceil(daily);
        format!("${} · ${daily}/day · {payback}d payback", listing.price)
    }

    fn settings_items(&self) -> Vec<UiItem> {
        let timer_label = self.settings.raids.timer.minutes()
            .map_or_else(|| "Off".to_string(), |minutes| format!("{minutes} min"));
        let difficulty = self.settings.raids.difficulty;
        vec![
            UiItem {
                id: "raid_timer".into(),
                label: "Raid timer".into(),
                detail: format!("Time to defend | {timer_label}"),
                enabled: true,
            },
            UiItem {
                id: "raid_difficulty".into(),
                label: "Difficulty".into(),
                detail: format!("{} raiders | {}", difficulty.raiders(), difficulty.label()),
                enabled: true,
            },
            UiItem {
                id: "rent_modifier".into(),
                label: "Rent Modifier".into(),
                detail: format!("Daily rent | {}", self.settings.rent_modifier.label()),
                enabled: true,
            },
        ]
    }

    fn build_items(
        &self,
        catalog: &Catalog,
        ledger: &Ledger,
        player_pos: Point,
        past_due_property: Option<PropertyId>,
    ) -> (Vec<UiItem>, Vec<PropertyId>) {
        let mut items = Vec::new();
        let mut ids = Vec::new();
        match self.page {
            PhonePage::Mine => {
                for owned in ledger.owned_list() {
                    if let Some(entry) = catalog.get(owned.id) {
                        let status = if past_due_property == Some(owned.id) {
                            "PAST DUE"
                        } else {
                            "Paying"
                        };
                        items.push(UiItem {
                            id: format!("prop_{}", owned.id.0),
                            label: format!("{} [{}]", entry.name, status),
                            detail: format!(
                                "{} | Rent ${}/day | Collected ${} | Sell ${}",
                                entry.location_label(),
                                self.settings.rent_modifier.apply(entry.daily_rent),
                                owned.total_rent_collected,
                                owned.purchase_price / 2
                            ),
                            enabled: true,
                        });
                        ids.push(owned.id);
                    }
                }
            }
            PhonePage::Here => {
                for prop_id in catalog.near(player_pos, HERE_RADIUS_M) {
                    if let Some(entry) = catalog.get(prop_id) {
                        let owned = ledger.is_owned(prop_id);
                        let action = if owned { "Owned" } else { "Buy" };
                        items.push(UiItem {
                            id: format!("here_{}", prop_id.0),
                            label: entry.name.clone(),
                            detail: format!("{} | {action}", self.sale_quote(entry)),
                            enabled: !owned,
                        });
                        ids.push(prop_id);
                    }
                }
            }
            PhonePage::ForSale => {
                let owned = ledger.owned_ids();
                for (prop_id, dist) in catalog.nearest_for_sale(player_pos, &owned, FOR_SALE_LIMIT) {
                    if let Some(entry) = catalog.get(prop_id) {
                        items.push(UiItem {
                            id: format!("sale_{}", prop_id.0),
                            label: format!("{} ({:.0} m)", entry.name, dist),
                            detail: format!("{} | Route", self.sale_quote(entry)),
                            enabled: true,
                        });
                        ids.push(prop_id);
                    }
                }
            }
            PhonePage::Settings => items = self.settings_items(),
        }
        (items, ids)
    }
}
