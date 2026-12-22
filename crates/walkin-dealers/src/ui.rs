//! English and German showroom prompts and catalog panels owned by `WalkInDealers`.

use larp_native::ui::{ModNamespace, UiFrame, UiItem, UiPanel};

use crate::catalog::{DealerLocation, ModelOffer};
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
                "Free delivery anytime - saved to My Cars".to_string(),
                "Up/Down: Browse | Space: Choose Delivery | Back: Close".to_string(),
            ),
            Language::De => (
                dealer.name_de.to_string(),
                "Gratis Lieferung jederzeit - in Meine Autos".to_string(),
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

    pub fn delivery_toast(display_name: &str, dealer_name: &str, lang: Language) -> String {
        Self::delivery_toast_for_mode(display_name, dealer_name, DeliveryMode::ShowroomPickup, lang)
    }

    pub fn delivery_toast_for_mode(
        display_name: &str,
        dealer_name: &str,
        mode: DeliveryMode,
        lang: Language,
    ) -> String {
        match (mode, lang) {
            (DeliveryMode::DeliverLocally, Language::En) => {
                format!("{display_name} delivered nearby & saved to My Cars - tracked on map.")
            }
            (DeliveryMode::DeliverLocally, Language::De) => {
                format!("{display_name} in der Naehe geliefert & in Meine Autos gespeichert.")
            }
            (DeliveryMode::ShowroomPickup, Language::En) => {
                format!("{display_name} ready at {dealer_name} (-$1k) & saved to My Cars.")
            }
            (DeliveryMode::ShowroomPickup, Language::De) => {
                format!("{display_name} bei {dealer_name} (-$1k) bereit & in Meine Autos.")
            }
        }
    }

    pub fn error_toast(err: &BuyError, lang: Language) -> String {
        match (err, lang) {
            (BuyError::InsufficientFunds { required, .. }, Language::En) => {
                format!("Insufficient BuckMe balance (need ${required}).")
            }
            (BuyError::InsufficientFunds { required, .. }, Language::De) => {
                format!("Nicht genug Guthaben auf BuckMe (${required} benoetigt).")
            }
            (BuyError::DeliveryOccupied, Language::En) => {
                "Delivery bay is occupied. Clear the space and retry.".to_string()
            }
            (BuyError::DeliveryOccupied, Language::De) => {
                "Lieferplatz ist belegt. Bitte freimachen und erneut versuchen.".to_string()
            }
            (BuyError::MissionActive, Language::En) => {
                "Dealership purchases are disabled during missions.".to_string()
            }
            (BuyError::MissionActive, Language::De) => {
                "Autokaeufe sind waehrend Missionen deaktiviert.".to_string()
            }
            (_, Language::En) => "Purchase could not be completed safely.".to_string(),
            (_, Language::De) => "Kauf konnte nicht sicher abgeschlossen werden.".to_string(),
        }
    }
}
