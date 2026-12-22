//! 13-language localization matching GTA VI's supported languages with English fallback.

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Language {
    En,
    Fr,
    De,
    It,
    Es,
    EsMx,
    PtBr,
    Ru,
    Pl,
    Ja,
    Ko,
    ZhHans,
    ZhHant,
}

impl Language {
    pub const ALL: [Self; 13] = [
        Self::En,
        Self::Fr,
        Self::De,
        Self::It,
        Self::Es,
        Self::EsMx,
        Self::PtBr,
        Self::Ru,
        Self::Pl,
        Self::Ja,
        Self::Ko,
        Self::ZhHans,
        Self::ZhHant,
    ];

    pub const fn code(self) -> &'static str {
        match self {
            Self::En => "en",
            Self::Fr => "fr",
            Self::De => "de",
            Self::It => "it",
            Self::Es => "es",
            Self::EsMx => "es-MX",
            Self::PtBr => "pt-BR",
            Self::Ru => "ru",
            Self::Pl => "pl",
            Self::Ja => "ja",
            Self::Ko => "ko",
            Self::ZhHans => "zh-CN",
            Self::ZhHant => "zh-TW",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextKey {
    TitleHomes,
    Listings,
    Garages,
    FurnitureEditor,
    QuickWarp,
    PetsAndFarm,
    Buy,
    Sell,
}

/// Returns a localized string for `lang` and `key`, falling back to English if unavailable.
pub fn tr(lang: Language, key: TextKey) -> &'static str {
    let maybe: Option<&'static str> = match (lang, key) {
        (Language::En, TextKey::TitleHomes) => Some("Homes & Garages"),
        (Language::Fr, TextKey::TitleHomes) => Some("Maisons et Garages"),
        (Language::De, TextKey::TitleHomes) => Some("Haeuser & Garagen"),
        (Language::It, TextKey::TitleHomes) => Some("Case e Garage"),
        (Language::Es, TextKey::TitleHomes) => Some("Casas y Garajes"),
        (Language::EsMx, TextKey::TitleHomes) => Some("Casas y Cocheras"),
        (Language::PtBr, TextKey::TitleHomes) => Some("Casas e Garagens"),
        (Language::Ru, TextKey::TitleHomes) => Some("Doma i Garazhi"),
        (Language::Pl, TextKey::TitleHomes) => Some("Domy i Garaze"),
        (Language::Ja, TextKey::TitleHomes) => Some("Homes & Garages (JA)"),
        (Language::Ko, TextKey::TitleHomes) => Some("Homes & Garages (KO)"),
        (Language::ZhHans, TextKey::TitleHomes) => Some("Homes & Garages (ZH-CN)"),
        (Language::ZhHant, TextKey::TitleHomes) => Some("Homes & Garages (ZH-TW)"),

        (Language::De, TextKey::Buy) => Some("Kaufen"),
        (Language::Fr, TextKey::Buy) => Some("Acheter"),
        (Language::Es | Language::EsMx, TextKey::Buy) => Some("Comprar"),
        (Language::PtBr, TextKey::Buy) => Some("Comprar"),
        (Language::It, TextKey::Buy) => Some("Acquista"),
        (Language::Pl, TextKey::Buy) => Some("Kup"),
        _ => None,
    };
    maybe.unwrap_or_else(|| english(key))
}

const fn english(key: TextKey) -> &'static str {
    match key {
        TextKey::TitleHomes => "Homes & Garages",
        TextKey::Listings => "Property Listings",
        TextKey::Garages => "My Garages",
        TextKey::FurnitureEditor => "Furniture Editor",
        TextKey::QuickWarp => "Quick Travel",
        TextKey::PetsAndFarm => "Pets & Farm Animals",
        TextKey::Buy => "Buy",
        TextKey::Sell => "Sell",
    }
}
