//! The classic closed-form refraction formula (port of `src/refraction.ts`). Kept as a reference; the
//! zmanim use the ray-traced refraction of [`crate::atmosphere`].
//!
//! - Saemundsson, Sky and Telescope 72 (1986) p. 70; scaled by (P / 1010) * (283 / (273 + T)) per
//!   Meeus, Astronomical Algorithms, 2nd ed. (1998), ch. 16.
//! - Pressure from elevation: U.S. Standard Atmosphere 1976 troposphere (NOAA-S/T 76-1562).

const DEG: f64 = std::f64::consts::PI / 180.0;

/// Pressure in hPa at `elevation` metres (US Standard Atmosphere 1976 / ICAO, troposphere).
pub fn standard_pressure(elevation: f64) -> f64 {
    1013.25 * (1.0 - 0.0065 * elevation / 288.15).powf(5.255877)
}

/// Standard-atmosphere temperature in C at `elevation` metres.
pub fn standard_temperature(elevation: f64) -> f64 {
    15.0 - 0.0065 * elevation
}

/// Saemundsson refraction in arcminutes at true altitude `h` degrees, for `pressure` hPa and `temperature` C.
pub fn refraction_arcmin(h: f64, pressure: f64, temperature: f64) -> f64 {
    1.02 / ((h + 10.3 / (h + 5.11)) * DEG).tan() * (pressure / 1010.0) * (283.0 / (273.0 + temperature))
}

/// Refraction (arcminutes) at an apparent altitude `apparent` degrees (0 = the sea-level horizon):
/// solves h + R(h) = apparent for the true altitude h.
pub fn horizon_refraction_arcmin(pressure: f64, temperature: f64, apparent: f64) -> f64 {
    let mut r = 34.0;
    for _ in 0..8 {
        let next = refraction_arcmin(apparent - r / 60.0, pressure, temperature);
        if (next - r).abs() < 1e-4 {
            return next;
        }
        r = next;
    }
    r
}

/// Linear interpolation of 12 monthly means (each at mid-month) to a day of the year; NaN entries skipped.
pub fn temperature_on(monthly: &[f64], month: u32, day: u32) -> f64 {
    let m = (month - 1) as usize;
    let v = monthly[m];
    if v.is_nan() {
        return f64::NAN;
    }
    let mid = 15.5;
    let day = day as f64;
    let other = if day >= mid { (m + 1) % 12 } else { (m + 11) % 12 };
    let o = monthly[other];
    if o.is_nan() {
        return v;
    }
    let f = (day - mid).abs() / 30.44;
    v + (o - v) * f
}
