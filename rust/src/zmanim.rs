//! The day's zmanim (port of `src/zmanim.ts`). Sun positions come from [`crate::spa`] (NREL SPA, appendix
//! A.2 rise/transit/set); horizon refraction is ray-traced through a layered model atmosphere
//! ([`crate::atmosphere`], [`crate::horizon`]). The zman definitions are the standard halachic ones (temporal
//! hours of a GRA or MGA day, degree depressions); the sources of every angle and opinion are documented in
//! `src/zmanim.ts`, README.md and SOURCES.md.
#![allow(non_snake_case)]

use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap, VecDeque};
use std::fmt;
use std::str::FromStr;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use chrono::{TimeZone, Timelike};
use chrono_tz::Tz;

use crate::Error;
use crate::calendar::{DAY_MS, civil_from_days, days_from_civil};
use crate::horizon::{
    AtmosphereTable, HorizonAir, Hour, in_bet_dagan_region, traced_dip_and_refraction, traced_refraction,
};
use crate::refraction::temperature_on;
use crate::spa::{
    SpaDay, SpaEventOptions, SpaInput, SunEvent, julian_day_from_utc_ms, spa, spa_day, spa_event, zenith_to_h0,
};

/// How a printed minute is rounded.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Rounding {
    Up,
    Down,
    Nearest,
}

macro_rules! zman_names {
    ($($v:ident = $s:literal : $r:ident : $h:literal : $t:literal),* $(,)?) => {
        /// Every zman the library computes, in the order of the day (`Ord` follows that order).
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
        pub enum ZmanName { $($v),* }

        impl ZmanName {
            /// All zmanim in the order of the day (`ZMAN_NAMES` of the TypeScript library).
            pub const ALL: &'static [ZmanName] = &[$(ZmanName::$v),*];

            /// The name used by the TypeScript library and the asset files (e.g. `"sofShmaGra"`).
            pub fn as_str(self) -> &'static str {
                match self { $(ZmanName::$v => $s),* }
            }

            /// How the printed minute is rounded: a zman that starts something rounds up, a deadline down
            /// (the library's own presentation rule).
            pub fn rounding(self) -> Rounding {
                match self { $(ZmanName::$v => Rounding::$r),* }
            }

            /// Depends on refraction at the horizon, and so on the place's monthly temperatures
            /// (`HORIZON_ZMANIM`). A place without `monthly_temperature_c` gets an error for these.
            pub fn is_horizon(self) -> bool {
                match self { $(ZmanName::$v => $h),* }
            }

            /// Needs the place's terrain horizon (`TERRAIN_ZMANIM`); `None` without it.
            pub fn is_terrain(self) -> bool {
                match self { $(ZmanName::$v => $t),* }
            }
        }

        impl FromStr for ZmanName {
            type Err = Error;
            fn from_str(s: &str) -> Result<Self, Error> {
                match s {
                    $($s => Ok(ZmanName::$v),)*
                    _ => Err(Error::UnknownZman(s.to_string())),
                }
            }
        }
    };
}

zman_names! {
    ChatzotNight = "chatzotNight" : Down : false : false,
    Alot90 = "alot90" : Down : false : false,
    Alot90Chatzot = "alot90Chatzot" : Down : false : false,
    Alot90z = "alot90z" : Down : true : false,
    Alot = "alot" : Down : false : false,
    AlotChatzot = "alotChatzot" : Down : false : false,
    Alot72z = "alot72z" : Down : true : false,
    Alot96 = "alot96" : Down : true : false,
    Alot120 = "alot120" : Down : true : false,
    Alot12 = "alot12" : Down : false : false,
    Misheyakir66 = "misheyakir66" : Up : true : false,
    Misheyakir60 = "misheyakir60" : Up : true : false,
    Misheyakir = "misheyakir" : Up : false : false,
    MisheyakirChatzot = "misheyakirChatzot" : Up : false : false,
    Misheyakir11 = "misheyakir11" : Up : false : false,
    MisheyakirLechumra = "misheyakirLechumra" : Up : false : false,
    Misheyakir10p2 = "misheyakir10p2" : Up : false : false,
    Misheyakir7p65 = "misheyakir7p65" : Up : false : false,
    Misheyakir12p85 = "misheyakir12p85" : Up : false : false,
    Misheyakir40 = "misheyakir40" : Up : true : false,
    AlotBaalHatanya = "alotBaalHatanya" : Down : false : false,
    SunriseBaalHatanya = "sunriseBaalHatanya" : Up : false : false,
    SunriseElevated = "sunriseElevated" : Up : true : false,
    Sunrise = "sunrise" : Up : true : false,
    SunriseTerrain = "sunriseTerrain" : Up : true : true,
    SofShmaMga120 = "sofShmaMga120" : Down : true : false,
    SofShmaMga90 = "sofShmaMga90" : Down : true : false,
    SofShmaMga19 = "sofShmaMga19" : Down : false : false,
    SofShmaMga90z = "sofShmaMga90z" : Down : true : false,
    SofShmaMga = "sofShmaMga" : Down : true : false,
    SofShmaMga16 = "sofShmaMga16" : Down : false : false,
    SofShmaMga72z = "sofShmaMga72z" : Down : true : false,
    SofShmaMga72Fixed = "sofShmaMga72Fixed" : Down : true : false,
    SofShmaMga16Fixed = "sofShmaMga16Fixed" : Down : false : false,
    SofShmaHarari40 = "sofShmaHarari40" : Down : true : false,
    SofShmaHarari25 = "sofShmaHarari25" : Down : true : false,
    SofShmaAsym = "sofShmaAsym" : Down : false : false,
    SofShmaBaalHatanya = "sofShmaBaalHatanya" : Down : false : false,
    SofShmaBenIshChai = "sofShmaBenIshChai" : Down : true : false,
    SofShmaGra = "sofShmaGra" : Down : true : false,
    SofShmaGraFixed = "sofShmaGraFixed" : Down : true : false,
    SofTfillaMga120 = "sofTfillaMga120" : Down : true : false,
    SofTfillaMga90 = "sofTfillaMga90" : Down : true : false,
    SofTfillaMga19 = "sofTfillaMga19" : Down : false : false,
    SofTfillaMga90z = "sofTfillaMga90z" : Down : true : false,
    SofTfillaMga = "sofTfillaMga" : Down : true : false,
    SofTfillaMga16 = "sofTfillaMga16" : Down : false : false,
    SofTfillaMga72z = "sofTfillaMga72z" : Down : true : false,
    SofTfillaHarari40 = "sofTfillaHarari40" : Down : true : false,
    SofTfillaHarari25 = "sofTfillaHarari25" : Down : true : false,
    SofTfillaAsym = "sofTfillaAsym" : Down : false : false,
    SofTfillaBaalHatanya = "sofTfillaBaalHatanya" : Down : false : false,
    SofTfillaBenIshChai = "sofTfillaBenIshChai" : Down : true : false,
    SofTfillaGra = "sofTfillaGra" : Down : true : false,
    SofTfillaGraFixed = "sofTfillaGraFixed" : Down : true : false,
    Chatzot = "chatzot" : Down : false : false,
    ChatzotFixedLocal = "chatzotFixedLocal" : Down : false : false,
    MinchaGedola = "minchaGedola" : Up : true : false,
    MinchaGedola30 = "minchaGedola30" : Up : true : false,
    MinchaGedolaFixed = "minchaGedolaFixed" : Up : false : false,
    MinchaGedolaHillel = "minchaGedolaHillel" : Up : false : false,
    MinchaGedolaBaalHatanya = "minchaGedolaBaalHatanya" : Up : false : false,
    MinchaGedolaHarari40 = "minchaGedolaHarari40" : Up : true : false,
    MinchaGedolaHarari25 = "minchaGedolaHarari25" : Up : true : false,
    MinchaKetana = "minchaKetana" : Up : true : false,
    MinchaKetanaFixed = "minchaKetanaFixed" : Up : true : false,
    MinchaKetanaHillel = "minchaKetanaHillel" : Up : false : false,
    MinchaKetanaBaalHatanya = "minchaKetanaBaalHatanya" : Up : false : false,
    MinchaKetanaHarari40 = "minchaKetanaHarari40" : Up : true : false,
    MinchaKetanaHarari25 = "minchaKetanaHarari25" : Up : true : false,
    Plag = "plag" : Up : true : false,
    PlagFixed = "plagFixed" : Up : true : false,
    PlagHillel = "plagHillel" : Up : false : false,
    PlagAlotTzeitGeonim = "plagAlotTzeitGeonim" : Up : false : false,
    PlagBaalHatanya = "plagBaalHatanya" : Up : false : false,
    PlagHarari40 = "plagHarari40" : Up : true : false,
    PlagHarari25 = "plagHarari25" : Up : true : false,
    PlagAsym = "plagAsym" : Up : false : false,
    PlagBenIshChai = "plagBenIshChai" : Up : true : false,
    PlagMga = "plagMga" : Up : true : false,
    PlagMga72z = "plagMga72z" : Up : true : false,
    PlagMga19 = "plagMga19" : Up : false : false,
    PlagMga90z = "plagMga90z" : Up : true : false,
    PlagMga90 = "plagMga90" : Up : true : false,
    PlagMga120 = "plagMga120" : Up : true : false,
    PlagAlot90Tzeit645 = "plagAlot90Tzeit645" : Up : false : false,
    PlagAlot72Tzeit645 = "plagAlot72Tzeit645" : Up : false : false,
    PlagAlot12Tzeit7083 = "plagAlot12Tzeit7083" : Up : false : false,
    Candles40 = "candles40" : Down : true : false,
    Candles30 = "candles30" : Down : true : false,
    Candles22 = "candles22" : Down : true : false,
    Candles20 = "candles20" : Down : true : false,
    Candles18 = "candles18" : Down : true : false,
    SunsetTerrain = "sunsetTerrain" : Down : true : true,
    Sunset = "sunset" : Down : true : false,
    SunsetElevated = "sunsetElevated" : Down : true : false,
    SunsetBaalHatanya = "sunsetBaalHatanya" : Down : false : false,
    TzeitGeonim = "tzeitGeonim" : Up : false : false,
    TzeitBaalHatanya = "tzeitBaalHatanya" : Up : false : false,
    Tzeit13p5 = "tzeit13p5" : Up : true : false,
    Tzeit18 = "tzeit18" : Up : true : false,
    Tzeit18Sun = "tzeit18Sun" : Up : false : false,
    Tzeit20 = "tzeit20" : Up : true : false,
    Tzeit645 = "tzeit645" : Up : false : false,
    Tzeit7083 = "tzeit7083" : Up : false : false,
    Tzeit = "tzeit" : Up : false : false,
    Tzeit24 = "tzeit24" : Up : true : false,
    Tzeit30 = "tzeit30" : Up : true : false,
    Tzeit40 = "tzeit40" : Up : true : false,
    Tzeit45 = "tzeit45" : Up : true : false,
    Tzeit50 = "tzeit50" : Up : true : false,
    Tzeit13p5z = "tzeit13p5z" : Up : true : false,
    BeinHashmashotYereim = "beinHashmashotYereim" : Down : false : false,
    BeinHashmashotRt = "beinHashmashotRt" : Down : true : false,
    TzeitRt72 = "tzeitRt72" : Up : true : false,
    TzeitRt72Zmanis = "tzeitRt72Zmanis" : Up : true : false,
    TzeitRt16 = "tzeitRt16" : Up : false : false,
    TzeitRt90 = "tzeitRt90" : Up : true : false,
    TzeitRt96 = "tzeitRt96" : Up : true : false,
    Tzeit90z = "tzeit90z" : Up : true : false,
}

impl fmt::Display for ZmanName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl serde::Serialize for ZmanName {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(self.as_str())
    }
}

impl<'de> serde::Deserialize<'de> for ZmanName {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let s = String::deserialize(d)?;
        s.parse().map_err(serde::de::Error::custom)
    }
}

/// Azimuth bins of a terrain horizon: one per degree, 30..150 (east) then 210..330 (west).
pub const TERRAIN_BINS: usize = 242;
/// Missing value in a terrain horizon (int16: hundredths of a degree).
pub const NO_TERRAIN: i16 = -32768;

/// Terrain horizon altitude (degrees, apparent) toward `azimuth` (from north, eastward); NaN outside the
/// bins or without data.
pub fn terrain_altitude(profile: &[i16], azimuth: f64) -> f64 {
    let (base, a) = if (30.0..=150.0).contains(&azimuth) {
        (0usize, azimuth - 30.0)
    } else if (210.0..=330.0).contains(&azimuth) {
        (121usize, azimuth - 210.0)
    } else {
        return f64::NAN;
    };
    let i = (a.floor() as usize).min(119);
    let f = a - i as f64;
    let (v0, v1) = (profile[base + i], profile[base + i + 1]);
    if v0 == NO_TERRAIN || v1 == NO_TERRAIN {
        return f64::NAN;
    }
    (v0 as f64 + (v1 as f64 - v0 as f64) * f) / 100.0
}

/// A civil date; month 1-12.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct CivilDate {
    pub year: i32,
    pub month: u32,
    pub day: u32,
}

impl CivilDate {
    pub fn new(year: i32, month: u32, day: u32) -> Self {
        CivilDate { year, month, day }
    }
    /// Epoch ms of 00:00 UTC on this date.
    pub fn utc_midnight_ms(self) -> f64 {
        days_from_civil(self.year as i64, self.month as i64, self.day as i64) as f64 * DAY_MS
    }
}

/// `date` moved by `days` days.
pub fn add_days(d: CivilDate, days: i64) -> CivilDate {
    let (y, m, dd) = civil_from_days(days_from_civil(d.year as i64, d.month as i64, d.day as i64) + days);
    CivilDate { year: y as i32, month: m, day: dd }
}

/// The monthly air temperatures of a place (see [`Coordinates::monthly_temperature_c`]).
#[derive(Debug, Clone, PartialEq)]
pub enum MonthlyTemperatures {
    /// 12 monthly mean air temperatures in C (NaN = unknown).
    Values(Vec<f64>),
    /// Use the standard-atmosphere temperature at the place's elevation, on purpose.
    Standard,
}

/// What the calculation needs of a place.
#[derive(Debug, Clone, Default)]
pub struct Coordinates {
    pub lat: f64,
    pub lng: f64,
    /// IANA time zone, e.g. `"Asia/Jerusalem"`.
    pub tzid: String,
    /// Standard (raw) UTC offset of the zone in minutes; only used for zones across the antimeridian.
    pub raw_offset_minutes: Option<i32>,
    /// Metres; sets the air pressure for refraction and the horizon dip of sunriseElevated/sunsetElevated.
    pub elevation: f64,
    /// Required (else [`Error::MissingTemperatures`]) for horizon zmanim, so bare coordinates never silently
    /// lose the place's climate.
    pub monthly_temperature_c: Option<MonthlyTemperatures>,
    /// 12 monthly mean temperatures AT sunrise in C (NaN = unknown): the sunrise-side horizon lines.
    pub monthly_sunrise_temperature_c: Option<Vec<f64>>,
    /// As above, AT sunset: the sunset-side horizon lines.
    pub monthly_sunset_temperature_c: Option<Vec<f64>>,
    /// 12 monthly means of the daily minimum (sunrise-side fallback).
    pub monthly_min_temperature_c: Option<Vec<f64>>,
    /// 12 monthly means of the daily maximum (sunset-side fallback).
    pub monthly_max_temperature_c: Option<Vec<f64>>,
    /// Terrain horizon for sunriseTerrain/sunsetTerrain: TERRAIN_BINS values, apparent altitude in hundredths
    /// of a degree (NO_TERRAIN = none). Without it those lines are `None`.
    pub terrain_horizon: Option<Arc<[i16]>>,
    /// Model atmospheres for the ray-traced horizon refraction. Missing: the U.S. Standard Atmosphere 1976
    /// moved to the place's climate.
    pub atmospheres: Option<Arc<AtmosphereTable>>,
}

impl Coordinates {
    /// Bare coordinates; set the other fields as needed.
    pub fn new(lat: f64, lng: f64, tzid: impl Into<String>) -> Self {
        Coordinates { lat, lng, tzid: tzid.into(), ..Default::default() }
    }
}

/// The geometric horizon.
pub const GEOMETRIC_ZENITH: f64 = 90.0;
/// Solar semidiameter used for sunrise/sunset, degrees (16').
const SOLAR_RADIUS: f64 = 16.0 / 60.0;
/// Dip of the horizon with standard terrestrial refraction, arcminutes per sqrt(metre) (Bowditch).
const DIP_ARCMIN_PER_SQRT_M: f64 = 1.76;

/// What the refraction tracer needs of `place` on `date` (see zmanim.ts `airOf`).
fn air_of(place: &Coordinates, date: CivilDate, hour: Hour) -> HorizonAir {
    let m = &place.monthly_temperature_c;
    let mut t = match m {
        Some(MonthlyTemperatures::Values(v)) => temperature_on(v, date.month, date.day),
        _ => f64::NAN,
    };
    let standard = matches!(m, Some(MonthlyTemperatures::Standard));
    let sides: [Option<&Vec<f64>>; 2] = if standard {
        [None, None]
    } else {
        match hour {
            Hour::Sunrise => [place.monthly_sunrise_temperature_c.as_ref(), place.monthly_min_temperature_c.as_ref()],
            Hour::Sunset => [place.monthly_sunset_temperature_c.as_ref(), place.monthly_max_temperature_c.as_ref()],
            Hour::Mean => [None, None],
        }
    };
    let mut diurnal = false;
    if !standard && hour != Hour::Mean {
        for side in sides {
            let v = side.map_or(f64::NAN, |s| temperature_on(s, date.month, date.day));
            if !v.is_nan() {
                t = v;
                diurnal = true;
                break;
            }
        }
    }
    HorizonAir {
        table: place.atmospheres.clone(),
        lat: place.lat,
        lng: place.lng,
        height: place.elevation,
        month: date.month,
        day: date.day,
        temperature_c: t,
        diurnal,
        standard_column: false,
    }
}

/// Ray-traced horizon refraction (arcmin) at `apparent` degrees for `place` on `date`.
fn horizon_refraction(place: &Coordinates, date: CivilDate, apparent: f64, hour: Hour, standard_column: bool) -> f64 {
    let mut air = air_of(place, date, hour);
    air.standard_column = standard_column;
    traced_refraction(&air, apparent, hour)
}

/// Low winter inversions: Keller & Hall, Computers & Geosciences 161 (2022) 105044, section 3 (an EMPIRICAL
/// correction: terrain sunrise 15 s earlier after nights longer than 13 h over a horizon of 0.01 deg or
/// less, in the Bet Dagan region). See zmanim.ts for the caveats. On by default.
const INVERSION_NIGHT_MS: f64 = 13.0 * 3_600_000.0;
const INVERSION_MAX_ALTITUDE: f64 = 0.01;
const INVERSION_ADVANCE_MS: f64 = 15_000.0;
static EMPIRICAL_INVERSION_CORRECTION: AtomicBool = AtomicBool::new(true);

/// Turns the empirical winter-inversion lean on terrain sunrise in Israel on or off (default on).
pub fn set_empirical_inversion_correction(on: bool) {
    EMPIRICAL_INVERSION_CORRECTION.store(on, Ordering::Relaxed);
}

/// Reference only: the navigators' dip of the sea horizon seen from `elevation` metres, degrees
/// (D = 1.76' sqrt(h)). None below sea level.
pub fn horizon_dip(elevation: f64) -> f64 {
    if elevation > 0.0 { DIP_ARCMIN_PER_SQRT_M * elevation.sqrt() / 60.0 } else { 0.0 }
}

/// Zenith of the sun's centre at sunrise/sunset for `place` on `date`, refraction ray-traced.
/// `from_height` false: upper limb at apparent altitude 0 from the place's own height; true: upper limb on
/// the sea-level horizon seen from that height (dip and R(-dip) in the same atmosphere).
pub fn horizon_zenith(place: &Coordinates, date: CivilDate, from_height: bool, hour: Hour) -> f64 {
    if from_height && place.elevation > 0.0 {
        let (dip, refraction) = traced_dip_and_refraction(&air_of(place, date, hour), hour);
        return GEOMETRIC_ZENITH + SOLAR_RADIUS + dip + refraction / 60.0;
    }
    GEOMETRIC_ZENITH + SOLAR_RADIUS + horizon_refraction(place, date, 0.0, hour, false) / 60.0
}

/// Jerusalem latitude for the equinox conversions: Har HaBayit, 31.778 N.
pub const JERUSALEM_LAT: f64 = 31.778;
/// Visible sea-level sunrise/sunset: the sun's centre 0.833 deg below the geometric horizon.
const VISIBLE_HORIZON_DEPRESSION: f64 = 34.0 / 60.0 + 16.0 / 60.0;

/// The degree form of "N minutes before visible sunrise / after visible sunset in Jerusalem at the equinox"
/// (see zmanim.ts). 72 -> 16.050, 90 -> 19.798, 13.5 -> 3.701, 18 -> 4.6565, -18 -> -2.992.
pub fn equinox_depression(minutes: f64, lat: f64) -> f64 {
    let r = std::f64::consts::PI / 180.0;
    let h0 = (-(VISIBLE_HORIZON_DEPRESSION * r).sin() / (lat * r).cos()).acos();
    -((lat * r).cos() * (h0 + minutes * 0.25 * r).cos()).asin() / r
}

const MINUTE_MS: f64 = 60_000.0;
/// SPA A.2 correction step repeats (numerical choice).
const ITERATIONS: u32 = 3;

thread_local! {
    static SPA_DAYS: RefCell<VecDeque<(i64, SpaDay)>> = const { RefCell::new(VecDeque::new()) };
}

fn spa_day_at(midnight_ms: f64) -> SpaDay {
    let key = midnight_ms as i64;
    SPA_DAYS.with(|c| {
        if let Some((_, d)) = c.borrow().iter().find(|(k, _)| *k == key) {
            return *d;
        }
        let (y, m, d) = civil_from_days(key.div_euclid(86_400_000));
        let day = spa_day(y as i32, m, d, None);
        let mut c = c.borrow_mut();
        if c.len() >= 16 {
            c.pop_front();
        }
        c.push_back((key, day));
        day
    })
}

/// Epoch ms of a sun event (the sun's centre at `zenith`) on the local mean solar day that starts at
/// `lmt_midnight` (UTC ms of that date) at `lat`/`lng`; NaN where the sun never reaches `zenith`.
pub fn sun_event_ms(lat: f64, lng: f64, lmt_midnight: f64, zenith: f64, kind: SunEvent) -> f64 {
    let offset = lng * 240_000.0; // local mean time - UT
    let mut ut = lmt_midnight;
    let h0 = if kind == SunEvent::Transit { 0.0 } else { zenith_to_h0(zenith, false) };
    let options = SpaEventOptions { iterations: ITERATIONS, ..Default::default() };
    for _ in 0..3 {
        let m = spa_event(&spa_day_at(ut), lat, lng, h0, kind, options);
        if m.is_nan() {
            return f64::NAN;
        }
        let ms = ut + m * DAY_MS;
        let local = ms + offset;
        if local < lmt_midnight {
            ut += DAY_MS
        } else if local >= lmt_midnight + DAY_MS {
            ut -= DAY_MS
        } else {
            return ms;
        }
    }
    f64::NAN
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Key {
    Event(SunEvent, u64),
    Horizon(bool, SunEvent),
    Terrain(SunEvent),
}

/// One civil date at one place; each value is computed on first use only.
struct Day<'a> {
    place: &'a Coordinates,
    date: CivilDate,
    lmt_midnight: f64,
    cache: RefCell<HashMap<Key, f64>>,
}

/// [hours] temporal hours (a twelfth of [start]..[end]) counted from [start].
fn shaah_based(start: f64, end: f64, hours: f64) -> f64 {
    start + (end - start) / 12.0 * hours
}

/// `Math.max`: NaN when either is NaN.
fn jmax(a: f64, b: f64) -> f64 {
    if a.is_nan() || b.is_nan() { f64::NAN } else { a.max(b) }
}

impl<'a> Day<'a> {
    fn new(place: &'a Coordinates, date: CivilDate) -> Self {
        // The requested day is the one whose local solar noon falls on [date] on the place's own clock.
        let mut d = date;
        if let Some(raw) = place.raw_offset_minutes {
            let noon_utc = date.utc_midnight_ms() + 12.0 * 3_600_000.0 - place.lng * 240_000.0;
            let on_zone_clock = noon_utc + raw as f64 * MINUTE_MS;
            let shown_day = (on_zone_clock / DAY_MS).floor() * DAY_MS;
            let day_diff = ((date.utc_midnight_ms() - shown_day) / DAY_MS).round() as i64;
            if day_diff != 0 {
                d = add_days(date, day_diff);
            }
        }
        Day { place, date, lmt_midnight: d.utc_midnight_ms(), cache: RefCell::new(HashMap::new()) }
    }

    fn memo(&self, key: Key, compute: impl FnOnce() -> f64) -> f64 {
        if let Some(&v) = self.cache.borrow().get(&key) {
            return v;
        }
        let v = compute();
        self.cache.borrow_mut().insert(key, v);
        v
    }

    fn event(&self, zenith: f64, kind: SunEvent) -> f64 {
        self.memo(Key::Event(kind, zenith.to_bits()), || {
            sun_event_ms(self.place.lat, self.place.lng, self.lmt_midnight, zenith, kind)
        })
    }

    fn horizon(&self, from_height: bool, kind: SunEvent) -> f64 {
        let hour = if kind == SunEvent::Rise { Hour::Sunrise } else { Hour::Sunset };
        self.memo(Key::Horizon(from_height, kind), || horizon_zenith(self.place, self.date, from_height, hour))
    }

    fn rise(&self, zenith: f64) -> f64 {
        self.event(zenith, SunEvent::Rise)
    }
    fn set(&self, zenith: f64) -> f64 {
        self.event(zenith, SunEvent::Set)
    }
    fn sunrise(&self, from_height: bool) -> f64 {
        self.rise(self.horizon(from_height, SunEvent::Rise))
    }
    fn sunset(&self, from_height: bool) -> f64 {
        self.set(self.horizon(from_height, SunEvent::Set))
    }
    fn chatzot(&self) -> f64 {
        self.event(0.0, SunEvent::Transit)
    }
    /// 12:00 local mean time of this day.
    fn chatzot_fixed(&self) -> f64 {
        self.lmt_midnight + DAY_MS / 2.0 - self.place.lng * 240_000.0
    }

    /// The sun's upper limb at the terrain horizon toward its own azimuth (see zmanim.ts `terrain`).
    fn terrain(&self, kind: SunEvent) -> f64 {
        let Some(profile) = self.place.terrain_horizon.as_deref() else { return f64::NAN };
        self.memo(Key::Terrain(kind), || {
            let rise = kind == SunEvent::Rise;
            let mut t = if rise { self.sunrise(false) } else { self.sunset(false) };
            let mut altitude = f64::NAN;
            let mut i = 0;
            while i < 6 && !t.is_nan() {
                let azimuth = spa(&SpaInput::new(julian_day_from_utc_ms(t), self.place.lat, self.place.lng)).azimuth;
                let a = terrain_altitude(profile, azimuth);
                if a.is_nan() {
                    return f64::NAN;
                }
                let hour = if rise { Hour::Sunrise } else { Hour::Sunset };
                let zenith = GEOMETRIC_ZENITH - a
                    + horizon_refraction(self.place, self.date, a, hour, true) / 60.0
                    + SOLAR_RADIUS;
                let next = self.event(zenith, kind);
                let done = (next - t).abs() < 1000.0;
                t = next;
                altitude = a;
                if done {
                    break;
                }
                i += 1;
            }
            if EMPIRICAL_INVERSION_CORRECTION.load(Ordering::Relaxed)
                && rise
                && !t.is_nan()
                && altitude <= INVERSION_MAX_ALTITUDE
                && in_bet_dagan_region(self.place.lat, self.place.lng)
                && DAY_MS - (self.sunset(false) - self.sunrise(false)) > INVERSION_NIGHT_MS
            {
                t -= INVERSION_ADVANCE_MS;
            }
            t
        })
    }

    /// Day from sea-level sunrise to sea-level sunset (GRA).
    fn gra(&self, hours: f64) -> f64 {
        shaah_based(self.sunrise(false), self.sunset(false), hours)
    }
    /// Day from 72 minutes before sunrise to 72 minutes after sunset (MGA).
    fn mga(&self, hours: f64) -> f64 {
        shaah_based(self.sunrise(false) - 72.0 * MINUTE_MS, self.sunset(false) + 72.0 * MINUTE_MS, hours)
    }
    /// MGA day of `before` fixed minutes before sunrise to as many after sunset.
    fn mga_fixed(&self, before: f64, hours: f64) -> f64 {
        shaah_based(self.sunrise(false) - before * MINUTE_MS, self.sunset(false) + before * MINUTE_MS, hours)
    }
    /// MGA day in seasonal minutes: `part` of the sunrise..sunset day before sunrise and after sunset.
    fn mga_seasonal(&self, part: f64, hours: f64) -> f64 {
        let p = 12.0 * part;
        shaah_based(self.gra(-p), self.gra(12.0 + p), hours)
    }
    /// Magen Avraham's day from alot (degrees below the horizon) to Rav Tucazinsky's tzeit (6.45 deg).
    fn alot_to_tzeit645(&self, alot_deg: f64, hours: f64) -> f64 {
        shaah_based(self.rise(GEOMETRIC_ZENITH + alot_deg), self.set(GEOMETRIC_ZENITH + TZEIT_645), hours)
    }
    /// MGA day by 19.798 deg.
    fn mga19(&self, hours: f64) -> f64 {
        let a = equinox_depression(90.0, JERUSALEM_LAT);
        shaah_based(self.rise(GEOMETRIC_ZENITH + a), self.set(GEOMETRIC_ZENITH + a), hours)
    }
    /// MGA day by degrees: from alot (16.05 deg) to tzeit at 16.05 deg.
    fn mga16(&self, hours: f64) -> f64 {
        let a = equinox_depression(72.0, JERUSALEM_LAT);
        shaah_based(self.rise(GEOMETRIC_ZENITH + a), self.set(GEOMETRIC_ZENITH + a), hours)
    }
}

// Depressions of the sun's centre below the geometric horizon, degrees (sources in zmanim.ts).
const MISHEYAKIR: f64 = 11.5;
const MISHEYAKIR_11: f64 = 11.0;
const MISHEYAKIR_10_2: f64 = 10.2;
const MISHEYAKIR_LECHUMRA: f64 = 10.5;
const TZEIT: f64 = 8.5;
const TZEIT_7083: f64 = 7.083;
const ALOT_12: f64 = 12.0;
const TZEIT_HILLEL: f64 = 3.8;
const MISHEYAKIR_7_65: f64 = 7.65;
const MISHEYAKIR_12_85: f64 = 12.85;
const BAAL_HATANYA_HORIZON: f64 = 1.583;
const ALOT_BAAL_HATANYA: f64 = 16.9;
const TZEIT_BAAL_HATANYA: f64 = 6.0;
const TZEIT_645: f64 = 6.45;

/// The instant (epoch milliseconds, floored) of each requested zman; `None` where the sun never gets there.
pub fn zman_instants(
    place: &Coordinates,
    date: CivilDate,
    which: &[ZmanName],
) -> Result<BTreeMap<ZmanName, Option<i64>>, Error> {
    if place.monthly_temperature_c.is_none()
        && let Some(n) = which.iter().find(|n| n.is_horizon())
    {
        return Err(Error::MissingTemperatures(*n));
    }
    // Equinox-derived depressions (computed, as in zmanim.ts).
    let ALOT = equinox_depression(72.0, JERUSALEM_LAT);
    let ALOT_90 = equinox_depression(90.0, JERUSALEM_LAT);
    let TZEIT_GEONIM = equinox_depression(13.5, JERUSALEM_LAT);
    let BH_YEREIM = -equinox_depression(-18.0, JERUSALEM_LAT);
    let TZEIT_18_SUN = equinox_depression(18.0, JERUSALEM_LAT);

    const G: f64 = GEOMETRIC_ZENITH;
    let today = Day::new(place, date);
    // The midnight that opens this day: halfway between yesterday's and today's chatzot.
    let night = || (Day::new(place, add_days(date, -1)).chatzot() + today.chatzot()) / 2.0;
    // A morning degree line, or chatzot halaila on nights it is never reached.
    let or_night = |v: f64| if v.is_nan() { night() } else { v };
    let baal_hatanya =
        |h: f64| shaah_based(today.rise(G + BAAL_HATANYA_HORIZON), today.set(G + BAAL_HATANYA_HORIZON), h);
    let harari = |after: f64, h: f64| shaah_based(today.gra(-1.2), today.sunset(false) + after * MINUTE_MS, h);
    let hillel_end = || today.set(G + TZEIT_HILLEL);
    let hillel_hour = || (hillel_end() - today.rise(G + ALOT)) / 12.0;
    let geonim_end = || today.set(G + TZEIT_GEONIM);
    let geonim_hour = || (geonim_end() - today.rise(G + ALOT)) / 12.0;
    // [part] of the way from [start] to fixed local chatzot.
    let half_to = |start: f64, part: f64| start + (today.chatzot_fixed() - start) * part;
    let asym = |h: f64| shaah_based(today.rise(G + ALOT), today.set(G + TZEIT_7083), h);

    let mut out = BTreeMap::new();
    for &name in which {
        use ZmanName as Z;
        let ms: f64 = match name {
            Z::ChatzotNight => night(),
            Z::Alot90Chatzot => or_night(today.rise(G + ALOT_90)),
            Z::AlotChatzot => or_night(today.rise(G + ALOT)),
            Z::MisheyakirChatzot => or_night(today.rise(G + MISHEYAKIR)),
            Z::Alot90 => today.rise(G + ALOT_90),
            Z::Alot => today.rise(G + ALOT),
            Z::Misheyakir => today.rise(G + MISHEYAKIR),
            Z::Misheyakir11 => today.rise(G + MISHEYAKIR_11),
            Z::Misheyakir10p2 => today.rise(G + MISHEYAKIR_10_2),
            Z::MisheyakirLechumra => today.rise(G + MISHEYAKIR_LECHUMRA),
            Z::SunriseElevated => today.sunrise(true),
            Z::Sunrise => today.sunrise(false),
            Z::SunriseTerrain => today.terrain(SunEvent::Rise),
            Z::SofShmaGra => today.gra(3.0),
            Z::SofShmaMga => today.mga(3.0),
            Z::SofShmaMga16 => today.mga16(3.0),
            Z::SofTfillaMga16 => today.mga16(4.0),
            Z::SofTfillaGra => today.gra(4.0),
            Z::SofTfillaMga => today.mga(4.0),
            Z::Chatzot => today.chatzot(),
            Z::MinchaGedola => today.gra(6.5),
            // The later of 30 minutes after chatzot and half a temporal hour (GRA) after chatzot.
            Z::MinchaGedola30 => jmax(today.chatzot() + 30.0 * MINUTE_MS, today.gra(6.5)),
            Z::MinchaKetana => today.gra(9.5),
            // Plag 1.25 hours before the end of the day: Birur Zmanim vol 1 pp.320-321; vol 2 pp.257-268.
            Z::Plag => today.gra(10.75),
            Z::PlagMga => today.mga(10.75),
            Z::Sunset => today.sunset(false),
            Z::SunsetTerrain => today.terrain(SunEvent::Set),
            // Height: on Mount Carmel sunrise under 3 min earlier, sunset 2-3 min later - Bein Hashmashot (Tukachinsky) p.105.
            Z::SunsetElevated => today.sunset(true),
            Z::TzeitGeonim => today.set(G + TZEIT_GEONIM),
            Z::Tzeit7083 => today.set(G + TZEIT_7083),
            Z::Tzeit => today.set(G + TZEIT),
            // Candle lighting: a fixed number of minutes before sunset, by community custom (SA OC 261:2, 263).
            Z::Candles40 => today.sunset(false) - 40.0 * MINUTE_MS,
            Z::Candles30 => today.sunset(false) - 30.0 * MINUTE_MS,
            Z::Candles22 => today.sunset(false) - 22.0 * MINUTE_MS,
            Z::Candles20 => today.sunset(false) - 20.0 * MINUTE_MS,
            Z::Candles18 => today.sunset(false) - 18.0 * MINUTE_MS,
            // Rabbeinu Tam: four mil after sunset (Tosafot Shabbat 35a, from Pesachim 94a), 72 min at 18 min a mil; SA OC 261:2.
            // Mil of 18 / 22.5 / 24 min and who holds each: Bein Hashmashot (Tukachinsky) pp.18-19; Birur Zmanim vol 2 pp.33-35.
            Z::TzeitRt72 => today.sunset(false) + 72.0 * MINUTE_MS,
            // Rabbeinu Tam 4 mil of 22.5 / 24 min: Igrot Moshe OC 4:62 (72, strictest 96); Shulchan Aruch HaRav OC 261:5 with
            // OC 459:10 (mil of 24 min the main view) - checked in the text.
            Z::TzeitRt90 => today.sunset(false) + 90.0 * MINUTE_MS,
            Z::TzeitRt96 => today.sunset(false) + 96.0 * MINUTE_MS,
            // The same 72 as seasonal minutes: a tenth of the sunrise..sunset day (12 + 1.2 temporal hours).
            Z::TzeitRt72Zmanis => today.gra(13.2),
            // The same by degrees: the sun 16.05 deg below, its depth 72 minutes after sunset at the Jerusalem equinox.
            Z::TzeitRt16 => today.set(G + ALOT),
            // Other measures of the Magen Avraham's dawn-to-nightfall day: 90 / 120 fixed minutes (5 mil of 18 min; 5 mil of
            // 24 min, Pesachim 93b, Rambam on Mishna Pesachim 3:2), 19.8 deg, and 72 / 90 seasonal minutes (1/10, 1/8 of the GRA day).
            Z::SofShmaMga120 => today.mga_fixed(120.0, 3.0),
            Z::SofTfillaMga120 => today.mga_fixed(120.0, 4.0),
            Z::PlagMga120 => today.mga_fixed(120.0, 10.75),
            Z::SofShmaMga90 => today.mga_fixed(90.0, 3.0),
            Z::SofTfillaMga90 => today.mga_fixed(90.0, 4.0),
            Z::PlagMga90 => today.mga_fixed(90.0, 10.75),
            Z::SofShmaMga19 => today.mga19(3.0),
            Z::SofTfillaMga19 => today.mga19(4.0),
            Z::PlagMga19 => today.mga19(10.75),
            Z::PlagAlot90Tzeit645 => today.alot_to_tzeit645(ALOT_90, 10.75),
            Z::PlagAlot72Tzeit645 => today.alot_to_tzeit645(ALOT, 10.75),
            // Dr. Baruch Cohn (Melamed LeHo'il 1:30): dawn at 12 deg, nightfall at 7 deg 5 min.
            Z::Alot12 => today.rise(G + ALOT_12),
            Z::PlagAlot12Tzeit7083 => shaah_based(today.rise(G + ALOT_12), today.set(G + TZEIT_7083), 10.75),
            Z::BeinHashmashotYereim => today.set(G - BH_YEREIM),
            Z::Tzeit645 => today.set(G + TZEIT_645),
            Z::SofShmaMga90z => today.mga_seasonal(1.0 / 8.0, 3.0),
            Z::SofTfillaMga90z => today.mga_seasonal(1.0 / 8.0, 4.0),
            Z::PlagMga90z => today.mga_seasonal(1.0 / 8.0, 10.75),
            Z::SofShmaMga72z => today.mga_seasonal(1.0 / 10.0, 3.0),
            Z::SofTfillaMga72z => today.mga_seasonal(1.0 / 10.0, 4.0),
            Z::PlagMga72z => today.mga_seasonal(1.0 / 10.0, 10.75),
            // Seasonal-minute dawn and nightfall: a tenth (72) or an eighth (90) of the sunrise..sunset day.
            Z::Alot72z => today.gra(-1.2),
            // Shulchan Aruch HaRav OC 89:1 (dawn 4 mil before netz) with OC 459:10 (a mil of 24 min is the main view):
            // 96 minutes - checked in the text. Some read the Shulchan Aruch HaRav as 5 mil = 120 minutes (HaMichlol,
            // "Alot HaShachar" note 3, citing R. A. L. Kaplan and R. Elashvili for the 96-minute reading).
            Z::Alot96 => today.sunrise(false) - 96.0 * MINUTE_MS,
            Z::Alot120 => today.sunrise(false) - 120.0 * MINUTE_MS,
            Z::Alot90z => today.gra(-1.5),
            Z::Tzeit90z => today.gra(13.5),
            // Nightfall in fixed minutes after sunset (13.5 = 3/4 mil of 18; 18 = 3/4 mil of 24; the rest community customs).
            Z::Tzeit13p5 => today.sunset(false) + 13.5 * MINUTE_MS,
            Z::Tzeit18 => today.sunset(false) + 18.0 * MINUTE_MS,
            Z::Tzeit18Sun => today.set(G + TZEIT_18_SUN),
            // Baghdad custom: a third of an hour after sunset - Ben Ish Chai, Shana Rishona, Vayakhel 4, checked in the text.
            Z::Tzeit20 => today.sunset(false) + 20.0 * MINUTE_MS,
            Z::Tzeit24 => today.sunset(false) + 24.0 * MINUTE_MS,
            Z::Tzeit30 => today.sunset(false) + 30.0 * MINUTE_MS,
            // Chazon Ish: Yom Kippur ends 40 min after sunset, Shabbat 45, a brit 35 - Birur Zmanim vol 2 p.18.
            Z::Tzeit40 => today.sunset(false) + 40.0 * MINUTE_MS,
            Z::Tzeit45 => today.sunset(false) + 45.0 * MINUTE_MS,
            // New York: "not less than 50 minutes" for the end of Shabbat - Igrot Moshe OC 4:62, checked in the text.
            Z::Tzeit50 => today.sunset(false) + 50.0 * MINUTE_MS,
            // Rav Ovadia Yosef: 13.5 seasonal minutes (3/4 mil) after sunset - Kitzur Yalkut Yosef OC, checked in the text.
            Z::Tzeit13p5z => today.gra(12.0 + 13.5 / 60.0),
            // Rabbeinu Tam: twilight starts 3.25 mil after sunset (4 mil less its last 3/4 mil; SA OC 261:2), 58.5 min.
            // The Minchat Kohen's reading of Rabbeinu Tam (nightfall when three stars are seen): Birur Zmanim vol 2 pp.11-14.
            Z::BeinHashmashotRt => today.sunset(false) + 58.5 * MINUTE_MS,
            Z::Misheyakir7p65 => today.rise(G + MISHEYAKIR_7_65),
            Z::Misheyakir12p85 => today.rise(G + MISHEYAKIR_12_85),
            Z::Misheyakir66 => today.sunrise(false) - 66.0 * MINUTE_MS,
            Z::Misheyakir60 => today.sunrise(false) - 60.0 * MINUTE_MS,
            Z::Misheyakir40 => today.sunrise(false) - 40.0 * MINUTE_MS,
            // Baal HaTanya: a day from netz amiti to shkia amiti, the sun's centre 1.583 deg below the true horizon.
            Z::AlotBaalHatanya => today.rise(G + ALOT_BAAL_HATANYA),
            Z::SunriseBaalHatanya => today.rise(G + BAAL_HATANYA_HORIZON),
            Z::SunsetBaalHatanya => today.set(G + BAAL_HATANYA_HORIZON),
            Z::TzeitBaalHatanya => today.set(G + TZEIT_BAAL_HATANYA),
            Z::SofShmaBaalHatanya => baal_hatanya(3.0),
            Z::SofTfillaBaalHatanya => baal_hatanya(4.0),
            Z::MinchaGedolaBaalHatanya => baal_hatanya(6.5),
            Z::MinchaKetanaBaalHatanya => baal_hatanya(9.5),
            Z::PlagBaalHatanya => baal_hatanya(10.75),
            // Chacham Yosef Harari-Raful's method: a day from seasonal-72 dawn to sunset + 40 (outside Israel) / + 25 (Israel).
            Z::SofShmaHarari40 => harari(40.0, 3.0),
            Z::SofShmaHarari25 => harari(25.0, 3.0),
            Z::SofTfillaHarari40 => harari(40.0, 4.0),
            Z::SofTfillaHarari25 => harari(25.0, 4.0),
            Z::MinchaGedolaHarari40 => harari(40.0, 6.5),
            Z::MinchaGedolaHarari25 => harari(25.0, 6.5),
            Z::MinchaKetanaHarari40 => harari(40.0, 9.5),
            Z::MinchaKetanaHarari25 => harari(25.0, 9.5),
            Z::PlagHarari40 => harari(40.0, 10.75),
            Z::PlagHarari25 => harari(25.0, 10.75),
            // Rav Yaakov Moshe Hillel's method: hours of a day from dawn 16.05 deg to nightfall 3.7 / 3.8 deg.
            Z::MinchaGedolaHillel => jmax(
                today.chatzot() + 30.0 * MINUTE_MS,
                today.chatzot() + (today.set(G + TZEIT_GEONIM) - today.rise(G + ALOT)) / 24.0,
            ),
            Z::MinchaKetanaHillel => hillel_end() - hillel_hour() * 2.5,
            Z::PlagHillel => hillel_end() - hillel_hour() * 1.25,
            // Hours from dawn 16.05 deg, the day ending at the Geonim's nightfall 3.7 deg (secondary source, not checked in the text).
            Z::PlagAlotTzeitGeonim => geonim_end() - geonim_hour() * 1.25,
            // Fixed local chatzot (12:00 local mean time; Aruch HaShulchan OC 233:14, Igrot Moshe OC 1:24, 2:20).
            Z::ChatzotFixedLocal => today.chatzot_fixed(),
            Z::SofShmaGraFixed => half_to(today.sunrise(false), 1.0 / 2.0),
            Z::SofTfillaGraFixed => half_to(today.sunrise(false), 2.0 / 3.0),
            Z::SofShmaMga72Fixed => half_to(today.sunrise(false) - 72.0 * MINUTE_MS, 1.0 / 2.0),
            Z::SofShmaMga16Fixed => half_to(today.rise(G + ALOT), 1.0 / 2.0),
            Z::MinchaGedolaFixed => today.chatzot_fixed() + 30.0 * MINUTE_MS,
            Z::MinchaKetanaFixed => today.chatzot_fixed() + (today.sunset(false) - today.chatzot_fixed()) / 6.0 * 3.5,
            Z::PlagFixed => today.chatzot_fixed() + (today.sunset(false) - today.chatzot_fixed()) / 6.0 * 4.75,
            // An asymmetric day: dawn 16.05 deg to nightfall 7.083 deg (Ben Ish Chai and others).
            Z::SofShmaAsym => asym(3.0),
            Z::SofTfillaAsym => asym(4.0),
            // Ben Ish Chai (Shana Rishona, Vayakhel): hours counted from dawn to nightfall, nightfall being a third of an
            // hour after sunset (the Baghdad custom he received) - checked in the text. Dawn: 72 minutes (Pesachim 94a).
            Z::SofShmaBenIshChai => shaah_based(today.rise(G + ALOT), today.sunset(false) + 20.0 * MINUTE_MS, 3.0),
            Z::SofTfillaBenIshChai => shaah_based(today.rise(G + ALOT), today.sunset(false) + 20.0 * MINUTE_MS, 4.0),
            Z::PlagBenIshChai => shaah_based(today.rise(G + ALOT), today.sunset(false) + 20.0 * MINUTE_MS, 10.75),
            Z::PlagAsym => asym(10.75),
        };
        out.insert(name, if ms.is_nan() { None } else { Some(ms.floor() as i64) });
    }
    Ok(out)
}

/// HH:MM (hours 01-24, as the TypeScript library's `Intl` 'h24' clock) in `time_zone`.
fn clock(ms: i64, time_zone: &str) -> Result<String, Error> {
    let tz: Tz = time_zone.parse().map_err(|_| Error::UnknownTimeZone(time_zone.to_string()))?;
    let t = tz.timestamp_millis_opt(ms).single().ok_or_else(|| Error::UnknownTimeZone(time_zone.to_string()))?;
    let hour = if t.hour() == 0 { 24 } else { t.hour() };
    Ok(format!("{:02}:{:02}", hour, t.minute()))
}

/// Epoch milliseconds printed as HH:MM in `time_zone`, rounded to the minute as `rounding` says.
pub fn format_time(epoch_ms: f64, rounding: Rounding, time_zone: &str) -> Result<String, Error> {
    let minutes = epoch_ms / MINUTE_MS;
    let rounded = match rounding {
        Rounding::Up => minutes.ceil(),
        Rounding::Down => minutes.floor(),
        // Math.round: halves round toward +infinity.
        Rounding::Nearest => (minutes + 0.5).floor(),
    };
    clock((rounded * MINUTE_MS) as i64, time_zone)
}

/// The requested zmanim printed HH:MM in the place's zone (`None` where the sun never gets there).
pub fn compute_zmanim(
    place: &Coordinates,
    date: CivilDate,
    which: &[ZmanName],
) -> Result<BTreeMap<ZmanName, Option<String>>, Error> {
    let instants = zman_instants(place, date, which)?;
    let mut out = BTreeMap::new();
    for (name, ms) in instants {
        let v = match ms {
            None => None,
            Some(ms) => Some(format_time(ms as f64, name.rounding(), &place.tzid)?),
        };
        out.insert(name, v);
    }
    Ok(out)
}
