//! Three-page Properties phone app (`Mine`, `Here`, `ForSale`) with two-step buy/sell
//! confirmation and namespaced input ownership.

use larp_native::input::{InputArbiter, InputSnapshot, KeyCode};
use larp_native::ui::{ModNamespace, UiFrame, UiItem, UiPanel};

use crate::catalog::{Catalog, Point, PropertyId};
use crate::ledger::Ledger;

/// Maximum distance (m) to stand at a property to buy it on the `Here` page.
pub const HERE_RADIUS_M: f32 = 25.0;

/// Maximum number of nearest unowned properties listed on `ForSale`.
pub const FOR_SALE_LIMIT: usize = 40;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PhonePage {
    Mine,
    Here,
    ForSale,
}

impl PhonePage {
    pub const fn next(self) -> Self {
        match self {
            Self::Mine => Self::Here,
            Self::Here => Self::ForSale,
            Self::ForSale => Self::Mine,
        }
    }

    pub const fn prev(self) -> Self {
        match self {
            Self::Mine => Self::ForSale,
            Self::Here => Self::Mine,
            Self::ForSale => Self::Here,
        }
    }

    pub const fn title(self) -> &'static str {
        match self {
            Self::Mine => "Properties — Mine",
            Self::Here => "Properties — Here",
            Self::ForSale => "Properties — For Sale (40 Nearest)",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum PhoneAction {
    None,
    BuyConfirmed(PropertyId),
    SellConfirmed(PropertyId),
    SetWaypoint { property_id: PropertyId, target: Point },
    Closed,
}

#[derive(Debug, Clone)]
pub struct PhoneApp {
    pub open: bool,
    pub page: PhonePage,
    pub selected: usize,
    pending_confirm: Option<PropertyId>,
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

        let (items, ids) = self.build_items(catalog, ledger, player_pos, past_due_property);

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

        if confirm {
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
                }
            }
        }

        let footer = if self.pending_confirm.is_some() {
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
                                entry.address,
                                entry.daily_rent,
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
                        let owned_tag = if ledger.is_owned(prop_id) {
                            "Owned"
                        } else {
                            "For Sale"
                        };
                        items.push(UiItem {
                            id: format!("here_{}", prop_id.0),
                            label: format!("{} ({})", entry.name, owned_tag),
                            detail: format!(
                                "{} | ${} | ${}/day (25d payback)",
                                entry.address, entry.price, entry.daily_rent
                            ),
                            enabled: !ledger.is_owned(prop_id),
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
                            detail: format!(
                                "{} | {} | ${} | ${}/day",
                                entry.neighborhood, entry.address, entry.price, entry.daily_rent
                            ),
                            enabled: true,
                        });
                        ids.push(prop_id);
                    }
                }
            }
        }
        (items, ids)
    }
}
