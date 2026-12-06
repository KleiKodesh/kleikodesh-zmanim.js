//! # kleikodesh-zmanim
//!
//! Offline zmanim: NREL SPA sun positions, horizon refraction ray-traced through a layered model atmosphere,
//! and a compact place list. A Rust port of the TypeScript library in this repository (`src/`), computing the
//! same instants from the same asset files (`assets/`).
//!
//! **WARNING:** developed with AI. All times are approximations only, not a halachic authority. Do not rely
//! on them for halachic decisions; check a reliable luach and consult a rav. Provided as is, no warranty.
//!
//! ```
//! # #[cfg(feature = "bundled")] {
//! use kleikodesh_zmanim::{Assets, CivilDate, ZmanName};
//! // The asset files are embedded (feature `bundled`, on by default); Assets::from_dir / with_loader read them
//! // from elsewhere instead.
//! let assets = Assets::bundled();
//! let times = assets.zmanim_by_id(1, CivilDate::new(2026, 12, 6), &[ZmanName::Sunrise, ZmanName::Sunset]).unwrap();
//! for (name, time) in times {
//!     println!("{name}: {}", time.unwrap_or_else(|| "--".into()));
//! }
//! # }
//! ```

pub mod atmosphere;
#[cfg(feature = "bundled")]
mod bundled {
    include!(concat!(env!("OUT_DIR"), "/bundled.rs"));
}
mod calendar;
pub mod communities;
pub mod geo;
pub mod horizon;
pub mod places;
pub mod refraction;
pub mod shown;
pub mod spa;
mod spa_tables;
pub mod special;
pub mod zmanim;

pub use calendar::{civil_from_days, days_from_civil};
pub use communities::{Community, ZMAN_GROUPS, ZmanGroup};
pub use geo::{GEO_RECORD_SIZE, PlaceGeo, PlaceOption, PlaceTree};
pub use horizon::{AtmosphereTable, Hour};
pub use places::{AssetLoader, Assets, Lang, Place};
pub use shown::{
    CommunityChoice, DEFAULT_COMMUNITY, DEFAULT_SHOWN, is_candle_line, opinion_group, opinion_group_list, preset_lines,
};
pub use special::{SpecialKind, SpecialZmanName, special_zman_instants, special_zmanim};
pub use zmanim::{
    CivilDate, Coordinates, GEOMETRIC_ZENITH, JERUSALEM_LAT, MonthlyTemperatures, NO_TERRAIN, Rounding, TERRAIN_BINS,
    ZmanName, add_days, compute_zmanim, equinox_depression, format_time, horizon_dip, horizon_zenith,
    set_empirical_inversion_correction, sun_event_ms, terrain_altitude, zman_instants,
};

/// One-sentence disclaimer that apps should show beside any zmanim they display: (English, Hebrew).
pub const DISCLAIMER: (&str, &str) =
    ("Times are approximate and may be slightly inaccurate.", "הזמנים משוערים ועשויים להיות לא מדויקים מעט.");

/// Errors of the library.
#[derive(Debug)]
pub enum Error {
    /// A horizon zman was asked for a place without `monthly_temperature_c`.
    MissingTemperatures(ZmanName),
    /// A name that is not a zman.
    UnknownZman(String),
    /// A time zone chrono-tz does not know.
    UnknownTimeZone(String),
    /// No place with this id.
    NoPlace(i64),
    /// An asset file could not be read.
    Asset { file: String, source: std::io::Error },
    /// An asset file is malformed.
    BadAsset(String),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::MissingTemperatures(n) => write!(
                f,
                "kleikodesh-zmanim: '{n}' depends on the place's temperatures; pass a get_place() result, or monthly_temperature_c explicitly"
            ),
            Error::UnknownZman(s) => write!(f, "Unknown zman '{s}'"),
            Error::UnknownTimeZone(s) => write!(f, "Unknown time zone '{s}'"),
            Error::NoPlace(id) => write!(f, "No place with id {id}"),
            Error::Asset { file, source } => write!(f, "kleikodesh-zmanim: cannot load {file} ({source})"),
            Error::BadAsset(s) => write!(f, "kleikodesh-zmanim: malformed asset {s}"),
        }
    }
}

impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Error::Asset { source, .. } => Some(source),
            _ => None,
        }
    }
}
