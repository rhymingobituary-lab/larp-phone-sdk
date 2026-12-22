//! Namespaced UI frame primitives shared at build time by standalone feature mods.
//!
//! Keeps prompts, menus, and status banners strictly namespaced per mod so no third-party
//! overlay runtime (such as VISE ImGui) is required and simultaneous mods cannot overwrite
//! each other's active panel.

/// Stable namespace identifying each of the five standalone mods.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ModNamespace {
    WalkInDealers,
    RentBusinesses,
    CareerGarage,
    Homes,
    PoliceResponse,
}

impl ModNamespace {
    /// Stable filesystem-safe identifier used for config, logs, and sidecar storage.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::WalkInDealers => "walkin_dealers",
            Self::RentBusinesses => "rent_businesses",
            Self::CareerGarage => "career_garage",
            Self::Homes => "homes",
            Self::PoliceResponse => "police_response",
        }
    }
}

/// One selectable item inside an interactive mod panel.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UiItem {
    pub id: String,
    pub label: String,
    pub detail: String,
    pub enabled: bool,
}

/// Interactive panel rendered by the mod that currently holds UI focus.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UiPanel {
    pub owner: ModNamespace,
    pub title: String,
    pub subtitle: String,
    pub selected_index: usize,
    pub items: Vec<UiItem>,
    pub footer_hint: String,
}

/// Non-blocking interaction prompt (for example, standing next to a showroom display car).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UiPrompt {
    pub owner: ModNamespace,
    pub text: String,
}

/// Per-frame UI state emitted during a validated script tick.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct UiFrame {
    pub active_panel: Option<UiPanel>,
    pub prompts: Vec<UiPrompt>,
    pub toast: Option<(ModNamespace, String)>,
}

impl UiFrame {
    pub fn empty() -> Self {
        Self::default()
    }

    /// Sets the active interactive panel if no other mod already owns the frame's panel.
    pub fn set_panel(&mut self, panel: UiPanel) -> bool {
        match &self.active_panel {
            None => {
                self.active_panel = Some(panel);
                true
            }
            Some(existing) if existing.owner == panel.owner => {
                self.active_panel = Some(panel);
                true
            }
            Some(_) => false,
        }
    }

    /// Adds or replaces a passive world prompt for `owner`.
    pub fn push_prompt(&mut self, owner: ModNamespace, text: impl Into<String>) {
        let text = text.into();
        if let Some(existing) = self.prompts.iter_mut().find(|p| p.owner == owner) {
            existing.text = text;
        } else {
            self.prompts.push(UiPrompt { owner, text });
        }
    }

    /// Sets a brief status toast owned by `owner`.
    pub fn set_toast(&mut self, owner: ModNamespace, text: impl Into<String>) {
        self.toast = Some((owner, text.into()));
    }
}
