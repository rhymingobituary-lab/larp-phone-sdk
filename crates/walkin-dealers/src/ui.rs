//! English and German showroom prompts and catalog panels owned by `WalkInDealers`.

use larp_native::ui::{ModNamespace, UiFrame, UiItem, UiPanel};

use crate::catalog::{offer_of, DealerLocation, ModelOffer};
use crate::garage::OwnedCar;
use crate::purchase::{BuyError, DeliveryMode};

/// Supported UI languages for walk-in dealerships.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Language {
    En,
    De,
}

/// Renders original English/German UI frames for walk-in stands and dealership catalogs.
pub struct UiState;

impl UiState {
    pub fn my_garage(cars: &[OwnedCar], selected: usize, notice: Option<&str>) -> UiPanel {
        let items = if cars.is_empty() {
            vec![UiItem {
                id: "empty_fleet".into(),
                label: "Nothing here yet".into(),
                detail: "What you buy is kept here, with free delivery".into(),
                enabled: false,
            }]
        } else {
            cars.iter()
                .map(|car| {
                    let class = offer_of(car.model_hash).map_or("Unknown type", |offer| offer.class.label());
                    UiItem {
                        id: format!("owned_{}", car.id),
                        label: car.display_name.clone(),
                        detail: format!("{} | {class}", car.brand),
                        enabled: true,
                    }
                })
                .collect()
        };
        UiPanel {
            owner: ModNamespace::WalkInDealers,
            title: "My Garage".into(),
            subtitle: notice.unwrap_or("Free delivery - when you want, where you want!").into(),
            selected_index: selected.min(items.len() - 1),
            items,
            footer_hint: "Space: Deliver Here (Free) | Ctrl: Back".into(),
        }
    }

    pub fn present_stand_prompt(
        dealer: &DealerLocation,
        offer: &ModelOffer,
        lang: Language,
    ) -> UiFrame {
        let mut frame = UiFrame::empty();
        let text = match lang {
            Language::En => format!(
                "{} — {} (${}, {} mph, {} seats) [Press E / Enter to buy via BuckMe]",
                dealer.name_en, offer.display_name, offer.price, offer.top_speed_mph, offer.seats
            ),
            Language::De => format!(
                "{} — {} (${}, {} mph, {} Sitze) [E / Enter zum Kaufen ueber BuckMe]",
                dealer.name_de, offer.display_name, offer.price, offer.top_speed_mph, offer.seats
            ),
        };
        frame.push_prompt(ModNamespace::WalkInDealers, text);
        frame
    }

    pub fn present_catalog(
        dealer: &DealerLocation,
        offers: &[ModelOffer],
        selected_index: usize,
        lang: Language,
    ) -> UiFrame {
        let mut frame = UiFrame::empty();
        let (title, subtitle, footer) = match lang {
            Language::En => (
                dealer.name_en.to_string(),
                "Free delivery anytime - saved to My Garage".to_string(),
                "Up/Down: Browse | Space: Choose Delivery | Back: Close".to_string(),
            ),
            Language::De => (
                dealer.name_de.to_string(),
                "Gratis Lieferung jederzeit - in Meine Garage".to_string(),
                "Hoch/Runter: Waehlen | Space: Lieferung | Zurueck: Schliessen".to_string(),
            ),
        };

        let items = offers
            .iter()
            .map(|o| UiItem {
                id: o.model_name.to_string(),
                label: o.display_name.to_string(),
                detail: match lang {
                    Language::En => {
                        format!("{} | ${} | {} mph | {} seats", o.brand, o.price, o.top_speed_mph, o.seats)
                    }
                    Language::De => {
                        format!("{} | ${} | {} mph | {} Sitze", o.brand, o.price, o.top_speed_mph, o.seats)
                    }
                },
                enabled: true,
            })
            .collect::<Vec<_>>();

        let clamped = if items.is_empty() {
            0
        } else {
            selected_index.min(items.len() - 1)
        };

        let _ = frame.set_panel(UiPanel {
            owner: ModNamespace::WalkInDealers,
            title,
            subtitle,
            selected_index: clamped,
            items,
            footer_hint: footer,
        });
        frame
    }

    /// The tab with the boats and aircraft.
    pub fn boats_and_aircraft(offers: &[ModelOffer], selected_index: usize) -> UiPanel {
        let row = |offer: &ModelOffer| UiItem {
            id: offer.model_name.to_string(),
            label: offer.display_name.to_string(),
            detail: format!("{:?} | ${}", offer.class, offer.price),
            enabled: true,
        };
        let mut items: Vec<UiItem> = offers.iter().map(row).collect();
        if items.is_empty() {
            items.push(UiItem {
                id: "no_craft".into(),
                label: "Nothing for sale".into(),
                detail: "This game version has none of them".into(),
                enabled: false,
            });
        }
        UiPanel {
            owner: ModNamespace::WalkInDealers,
            title: "Boats & Aircraft".into(),
            subtitle: "Delivered near you: stand by water or open ground".into(),
            selected_index: selected_index.min(offers.len().saturating_sub(1)),
            items,
            footer_hint: "Space: Buy | Ctrl: Back".into(),
        }
    }

    pub fn delivery_toast(display_name: &str, dealer_name: &str, lang: Language) -> String {
        Self::delivery_toast_for_mode(display_name, dealer_name, DeliveryMode::ShowroomPickup, lang)
    }

    pub fn delivery_toast_for_mode(
        _display_name: &str,
        dealer_name: &str,
        mode: DeliveryMode,
        lang: Language,
    ) -> String {
        match (mode, lang) {
            (DeliveryMode::DeliverLocally, Language::En) => {
                "On its way. Saved to My Garage".to_string()
            }
            (DeliveryMode::DeliverLocally, Language::De) => {
                "Unterwegs. In Meine Garage gespeichert".to_string()
            }
            (DeliveryMode::ShowroomPickup, Language::En) => {
                format!("Collect at {dealer_name}. In My Garage")
            }
            (DeliveryMode::ShowroomPickup, Language::De) => {
                format!("Abholen: {dealer_name}. Meine Garage")
            }
        }
    }

    pub fn error_toast(err: &BuyError, lang: Language) -> String {
        match (err, lang) {
            (BuyError::InsufficientFunds { required, .. }, Language::En) => {
                format!("Insufficient BuckMe balance (need ${required}).")
            }
            (BuyError::InsufficientFunds { required, .. }, Language::De) => {
                format!("Zu wenig Geld (${required} noetig).")
            }
            (BuyError::DeliveryOccupied, Language::En) => {
                "Bay occupied. Clear it and retry.".to_string()
            }
            (BuyError::DeliveryOccupied, Language::De) => {
                "Lieferplatz belegt. Bitte freimachen.".to_string()
            }
            (BuyError::MissionActive, Language::En) => {
                "No car buying during missions.".to_string()
            }
            (BuyError::MissionActive, Language::De) => {
                "Kein Autokauf in Missionen.".to_string()
            }
            (_, Language::En) => "Purchase could not be completed safely.".to_string(),
            (_, Language::De) => "Kauf nicht sicher abgeschlossen.".to_string(),
        }
    }
}
