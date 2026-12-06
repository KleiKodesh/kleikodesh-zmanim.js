//! Which model atmosphere a place gets, and its ray-traced horizon refraction (port of `src/horizon.ts`;
//! see that file for the full notes).
//!
//! - Israel and its neighbourhood: monthly mean Bet Dagan radiosonde profiles (NOAA IGRA v2, ISM00040179),
//!   00 UTC for sunrise, 12 UTC for sunset, blended between neighbouring months.
//! - Elsewhere: the AFGL standard profiles (Anderson et al. 1986), blended over the year by season.
//! - Without the profile table: the U.S. Standard Atmosphere 1976.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::Rc;
use std::sync::{Arc, OnceLock};

use crate::atmosphere::{Atmosphere, Level, SURFACE_LAYER, level_at, us_standard_1976};

/// Parsed `assets/atmosphere.bin`: AFGL t, ms, mw, ss, sw, then Bet Dagan month 1..12 x {00, 12 UTC}.
pub type AtmosphereTable = Vec<Vec<Level>>;

/// Which side of the day a horizon line belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Hour {
    /// Sunrise side (00 UTC sounding).
    Sunrise,
    /// Sunset side (12 UTC sounding).
    Sunset,
    /// The mean of both.
    Mean,
}

/// Parses `atmosphere.bin`. Returns `None` for a malformed buffer.
pub fn parse_atmospheres(buffer: &[u8]) -> Option<AtmosphereTable> {
    let u16_at = |o: usize| -> Option<u16> { Some(u16::from_le_bytes(buffer.get(o..o + 2)?.try_into().ok()?)) };
    let f32_at = |o: usize| -> Option<f64> { Some(f32::from_le_bytes(buffer.get(o..o + 4)?.try_into().ok()?) as f64) };
    let count = u16_at(0)?;
    let mut out = Vec::with_capacity(count as usize);
    let mut o = 2;
    for _ in 0..count {
        let n = u16_at(o)?;
        o += 2;
        let mut levels = Vec::with_capacity(n as usize);
        for _ in 0..n {
            levels.push(Level { z: f32_at(o)?, t: f32_at(o + 4)?, p: f32_at(o + 8)?, e: f32_at(o + 12)? });
            o += 16;
        }
        out.push(levels);
    }
    Some(out)
}

const AFGL_T: i32 = 0;
const AFGL_MS: i32 = 1;
const AFGL_MW: i32 = 2;
const AFGL_SS: i32 = 3;
const AFGL_SW: i32 = 4;
const BET_DAGAN: i32 = 5;

fn us1976() -> &'static [Level] {
    static US: OnceLock<Vec<Level>> = OnceLock::new();
    US.get_or_init(us_standard_1976)
}

/// Inside the region the Bet Dagan soundings represent (box 29-33.6 N, 34-36.2 E; modelling choice).
pub fn in_bet_dagan_region(lat: f64, lng: f64) -> bool {
    (29.0..=33.6).contains(&lat) && (34.0..=36.2).contains(&lng)
}

/// Weighted profiles (index, weight) for `lat`, `lng` on month/day; index -1 = U.S. Standard Atmosphere 1976.
fn profiles(
    table: Option<&AtmosphereTable>,
    lat: f64,
    lng: f64,
    month: u32,
    day: u32,
    hour: Hour,
    standard_column: bool,
) -> Vec<(i32, f64)> {
    if table.is_none() {
        return vec![(-1, 1.0)];
    }
    if in_bet_dagan_region(lat, lng) {
        if standard_column {
            return vec![(-1, 1.0)];
        }
        let m = month as i32 - 1;
        let d = day as f64;
        let other = if d >= 15.5 { (m + 1) % 12 } else { (m + 11) % 12 };
        let f = ((d - 15.5).abs() / 30.44).min(0.5);
        let hours: &[i32] = match hour {
            Hour::Mean => &[0, 1],
            Hour::Sunrise => &[0],
            Hour::Sunset => &[1],
        };
        let len = hours.len() as f64;
        let mut out = Vec::with_capacity(4);
        for &h in hours {
            out.push((BET_DAGAN + m * 2 + h, (1.0 - f) / len));
            out.push((BET_DAGAN + other * 2 + h, f / len));
        }
        return out;
    }
    let a = lat.abs();
    if a < 23.5 {
        return vec![(AFGL_T, 1.0)];
    }
    const DOY: [u32; 12] = [0, 31, 59, 90, 120, 151, 181, 212, 243, 273, 304, 334];
    let doy = (DOY[(month - 1) as usize] + day) as f64;
    let mut w = (1.0 - (2.0 * std::f64::consts::PI * (doy - 15.0) / 365.25).cos()) / 2.0;
    if lat < 0.0 {
        w = 1.0 - w;
    }
    if a < 52.0 { vec![(AFGL_MS, w), (AFGL_MW, 1.0 - w)] } else { vec![(AFGL_SS, w), (AFGL_SW, 1.0 - w)] }
}

fn levels_of(table: Option<&AtmosphereTable>, i: i32) -> &[Level] {
    match table {
        Some(t) if i >= 0 => &t[i as usize],
        _ => us1976(),
    }
}

/// Temperature (K) the anomaly is measured from (see horizon.ts).
fn reference_t(table: Option<&AtmosphereTable>, i: i32, z: f64, diurnal: bool) -> f64 {
    if let Some(t) = table
        && i >= BET_DAGAN
        && !diurnal
    {
        let base = (BET_DAGAN + ((i - BET_DAGAN) / 2) * 2) as usize;
        return (level_at(&t[base], z).t + level_at(&t[base + 1], z).t) / 2.0;
    }
    level_at(levels_of(table, i), z).t
}

/// Anomaly grid step, K (numerical choice).
const ANOMALY_STEP: f64 = 0.5;
const CACHE_SIZE: usize = 96;

type CacheKey = (bool, i32, u64, u64);
thread_local! {
    static CACHE: RefCell<VecDeque<(CacheKey, Rc<Atmosphere>)>> = const { RefCell::new(VecDeque::new()) };
}

fn atmosphere(table: Option<&AtmosphereTable>, i: i32, height: f64, anomaly: f64) -> Rc<Atmosphere> {
    let key: CacheKey = (table.is_some(), i, height.to_bits(), anomaly.to_bits());
    CACHE.with(|c| {
        if let Some((_, a)) = c.borrow().iter().find(|(k, _)| *k == key) {
            return a.clone();
        }
        let surface = if table.is_some() && i >= BET_DAGAN { SURFACE_LAYER } else { f64::INFINITY };
        let a = Rc::new(Atmosphere::new(levels_of(table, i), height, anomaly, surface));
        let mut c = c.borrow_mut();
        if c.len() >= CACHE_SIZE {
            c.pop_front();
        }
        c.push_back((key, a.clone()));
        a
    })
}

/// What the refraction tracer needs of a place on a day.
#[derive(Debug, Clone)]
pub struct HorizonAir {
    pub table: Option<Arc<AtmosphereTable>>,
    pub lat: f64,
    pub lng: f64,
    /// Observer height above sea level, m.
    pub height: f64,
    pub month: u32,
    pub day: u32,
    /// The place's air temperature (C) for the day; NaN = use the profile as it is.
    pub temperature_c: f64,
    /// true: `temperature_c` belongs to the event's hour; the anomaly is measured from the traced profile itself.
    pub diurnal: bool,
    /// true (terrain lines): in the Bet Dagan region, the U.S. Standard Atmosphere 1976 instead of the soundings.
    pub standard_column: bool,
}

/// Sum over the place's profiles of weight x f(atmosphere), the anomaly interpolated on its grid.
fn traced(air: &HorizonAir, hour: Hour, f: impl Fn(&Atmosphere) -> f64) -> f64 {
    let table = air.table.as_deref();
    let mut total = 0.0;
    for (i, w) in profiles(table, air.lat, air.lng, air.month, air.day, hour, air.standard_column) {
        if w == 0.0 {
            continue;
        }
        let anomaly = if air.temperature_c.is_nan() {
            0.0
        } else {
            air.temperature_c + 273.15 - reference_t(table, i, air.height, air.diurnal)
        };
        let g = anomaly / ANOMALY_STEP;
        let lo = g.floor();
        let frac = g - lo;
        let a = f(&atmosphere(table, i, air.height, lo * ANOMALY_STEP));
        let b = if frac > 1e-9 { f(&atmosphere(table, i, air.height, (lo + 1.0) * ANOMALY_STEP)) } else { a };
        total += w * (a + (b - a) * frac);
    }
    total
}

/// Ray-traced refraction (arcmin) at apparent altitude `apparent` degrees.
pub fn traced_refraction(air: &HorizonAir, apparent: f64, hour: Hour) -> f64 {
    traced(air, hour, |a| a.refraction(apparent))
}

/// Sunrise/sunset from height over the sea-level horizon: dip (degrees) and the refraction (arcmin) of the
/// ray grazing the sea surface, both from the same traced atmosphere.
pub fn traced_dip_and_refraction(air: &HorizonAir, hour: Hour) -> (f64, f64) {
    let dip = traced(air, hour, |a| a.dip());
    let refraction = traced(air, hour, |a| a.refraction(-a.dip()));
    (dip, refraction)
}
