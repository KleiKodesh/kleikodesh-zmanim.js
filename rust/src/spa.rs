//! Solar Position Algorithm (SPA).
//!
//! Source (the only one): Ibrahim Reda and Afshin Andreas, "Solar Position Algorithm for Solar
//! Radiation Applications", National Renewable Energy Laboratory, Technical Report
//! NREL/TP-560-34302, revised January 2008. <https://docs.nlr.gov/docs/fy08osti/34302.pdf>
//!
//! Rust port of `src/spa.ts`, which was written from scratch solely from this paper. Comments give
//! the paper's section and equation numbers. See PROVENANCE.md.
//!
//! Deliberate, documented departures from the paper's text (same as the TypeScript original):
//! - Julian Day comes from the UTC epoch (proleptic Gregorian calendar), anchored to the paper's
//!   Table A4.1 value JD 2451545.0 = 2000-01-01 12:00 UT. The Julian-calendar branch is not supported.
//! - A.2.10: day-to-day differences of right ascension are wrapped into [-180, 180).
//! - The A.2 rise/set correction step (A14) may be repeated (`iterations`), and may use topocentric
//!   positions (eqs 33-41); the defaults are exactly the paper's A.2 procedure.

use crate::calendar::days_from_civil;
use crate::spa_tables::*;

const D2R: f64 = std::f64::consts::PI / 180.0;
const R2D: f64 = 180.0 / std::f64::consts::PI;

/// JavaScript-style remainder (sign of the dividend), as `%` on f64 in Rust.
#[inline]
fn limit360(x: f64) -> f64 {
    let f = x % 360.0;
    if f < 0.0 { f + 360.0 } else { f }
}
#[inline]
fn limit1(x: f64) -> f64 {
    let f = x % 1.0;
    if f < 0.0 { f + 1.0 } else { f }
}
#[inline]
fn limit180(x: f64) -> f64 {
    let mut h = x % 360.0;
    if h <= -180.0 {
        h += 360.0
    } else if h >= 180.0 {
        h -= 360.0
    }
    h
}

// ---------------------------------------------------------------- delta T default

/// Observed Delta T = TT - UT1 (s) on 1 January of each year, 2000..2025 (IERS / USNO), then the USNO
/// long-term predictions for 2026..2028. Linear between entries.
const DELTA_T_FIRST_YEAR: f64 = 2000.0;
const DELTA_T_TABLE: [f64; 29] = [
    63.83, 64.09, 64.30, 64.47, 64.57, 64.69, 64.85, 65.15, 65.46, 65.78, // 2000-2009
    66.07, 66.32, 66.60, 66.91, 67.28, 67.64, 68.10, 68.59, 68.97, 69.22, // 2010-2019
    69.36, 69.36, 69.29, 69.20, 69.18, 69.14, // 2020-2025 observed
    69.1, 69.2, 69.3, // 2026-2028 predicted
];
const DELTA_T_LAST_YEAR: f64 = DELTA_T_FIRST_YEAR + (DELTA_T_TABLE.len() - 1) as f64;

/// Long-term Delta T in seconds (eq 2), for a decimal year: Espenak & Meeus, "Five Millennium Canon of
/// Solar Eclipses" (NASA/TP-2006-214141), polynomial expressions; 1986..2150, the long-term parabola outside.
pub fn polynomial_delta_t(decimal_year: f64) -> f64 {
    let y = decimal_year;
    if (1986.0..2005.0).contains(&y) {
        let t = y - 2000.0;
        return 63.86 + 0.3345 * t - 0.060374 * t * t
            + 0.0017275 * t.powf(3.0)
            + 0.000651814 * t.powf(4.0)
            + 0.00002373599 * t.powf(5.0);
    }
    if (2005.0..2050.0).contains(&y) {
        let t = y - 2000.0;
        return 62.92 + 0.32217 * t + 0.005589 * t * t;
    }
    let u = (y - 1820.0) / 100.0;
    if (2050.0..2150.0).contains(&y) {
        return -20.0 + 32.0 * u * u - 0.5628 * (2150.0 - y);
    }
    -20.0 + 32.0 * u * u
}

/// Default deltaT = TT - UT in seconds for a decimal year: the table inside 2000..2028; before it the
/// polynomial; after it the polynomial plus the table's last offset from it, fading out over 100 years.
pub fn default_delta_t(decimal_year: f64) -> f64 {
    let y = decimal_year;
    if y < DELTA_T_FIRST_YEAR {
        return polynomial_delta_t(y);
    }
    if y <= DELTA_T_LAST_YEAR {
        let i = ((y - DELTA_T_FIRST_YEAR).floor() as usize).min(DELTA_T_TABLE.len() - 2);
        let f = y - DELTA_T_FIRST_YEAR - i as f64;
        return DELTA_T_TABLE[i] + (DELTA_T_TABLE[i + 1] - DELTA_T_TABLE[i]) * f;
    }
    let offset = DELTA_T_TABLE[DELTA_T_TABLE.len() - 1] - polynomial_delta_t(DELTA_T_LAST_YEAR);
    polynomial_delta_t(y) + offset * (1.0 - (y - DELTA_T_LAST_YEAR) / 100.0).max(0.0)
}

// ---------------------------------------------------------------- 3.1 Julian day

/// JD of 1970-01-01 00:00 UT, derived from Table A4.1 (JD 2451545.0 at 2000-01-01 12:00).
const JD_UNIX_EPOCH: f64 = 2451545.0 - 10957.5;

/// 3.1.1 Julian Day for a UTC instant (milliseconds since 1970-01-01T00:00Z).
pub fn julian_day_from_utc_ms(ms: f64) -> f64 {
    ms / 86_400_000.0 + JD_UNIX_EPOCH
}

/// 3.1.1 Julian Day for a civil date/time (proleptic Gregorian). `time_zone` in hours is subtracted
/// (local time -> UT). `second` may have a fraction.
pub fn julian_day(year: i32, month: u32, day: u32, hour: f64, minute: f64, second: f64, time_zone: f64) -> f64 {
    let midnight = days_from_civil(year as i64, month as i64, day as i64) as f64 * 86_400_000.0;
    julian_day_from_utc_ms(midnight) + (hour + minute / 60.0 + second / 3600.0 - time_zone) / 24.0
}

// ---------------------------------------------------------------- 3.2 - 3.10 geocentric sun

/// Intermediate values of the geocentric part.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct SpaGeocentric {
    pub jd: f64,
    pub jde: f64,
    pub jc: f64,
    pub jce: f64,
    pub jme: f64,
    /// Earth heliocentric longitude, latitude (degrees), radius vector (AU). 3.2
    pub l: f64,
    pub b: f64,
    pub r: f64,
    /// Geocentric longitude and latitude (degrees). 3.3
    pub theta: f64,
    pub beta: f64,
    /// Nutation in longitude and obliquity (degrees). 3.4
    pub d_psi: f64,
    pub d_eps: f64,
    /// True obliquity (degrees). 3.5
    pub eps: f64,
    /// Apparent sun longitude (degrees). 3.7
    pub lambda: f64,
    /// Apparent sidereal time at Greenwich (degrees). 3.8
    pub nu: f64,
    /// Geocentric right ascension and declination (degrees). 3.9, 3.10
    pub alpha: f64,
    pub delta: f64,
}

/// Eqs 9-10: sum of A*cos(B + C*JME) over one table.
fn periodic_sum(t: &[f64], jme: f64) -> f64 {
    t.as_chunks::<3>().0.iter().map(|r| r[0] * (r[1] + r[2] * jme).cos()).sum()
}

/// Eq 11 (and its B, R forms): (X0 + X1*JME + ...) / 1e8.
fn earth_value(terms: &[&[f64]], jme: f64) -> f64 {
    let mut s = 0.0;
    let mut p = 1.0;
    for t in terms {
        s += periodic_sum(t, jme) * p;
        p *= jme;
    }
    s / 1e8
}

const L_TERMS: [&[f64]; 6] = [L0, L1, L2, L3, L4, L5];
const B_TERMS: [&[f64]; 2] = [B0, B1];
const R_TERMS: [&[f64]; 5] = [R0, R1, R2, R3, R4];

/// 3.1.2 - 3.10: geocentric sun position at Julian Day `jd` (UT) with `delta_t` seconds.
pub fn compute_geocentric(jd: f64, delta_t: f64) -> SpaGeocentric {
    let jde = jd + delta_t / 86400.0; // eq 5
    let jc = (jd - 2451545.0) / 36525.0; // eq 6
    let jce = (jde - 2451545.0) / 36525.0; // eq 7
    let jme = jce / 10.0; // eq 8

    let l = limit360(earth_value(&L_TERMS, jme) * R2D); // eqs 9-12
    let b = earth_value(&B_TERMS, jme) * R2D; // 3.2.7
    let r = earth_value(&R_TERMS, jme); // 3.2.8

    let theta = limit360(l + 180.0); // eq 13
    let beta = -b; // eq 14

    // 3.4 nutation
    let jce2 = jce * jce;
    let jce3 = jce2 * jce;
    let x0 = 297.85036 + 445267.111480 * jce - 0.0019142 * jce2 + jce3 / 189474.0; // eq 15
    let x1 = 357.52772 + 35999.050340 * jce - 0.0001603 * jce2 - jce3 / 300000.0; // eq 16
    let x2 = 134.96298 + 477198.867398 * jce + 0.0086972 * jce2 + jce3 / 56250.0; // eq 17
    let x3 = 93.27191 + 483202.017538 * jce - 0.0036825 * jce2 + jce3 / 327270.0; // eq 18
    let x4 = 125.04452 - 1934.136261 * jce + 0.0020708 * jce2 + jce3 / 450000.0; // eq 19
    let mut sum_psi = 0.0;
    let mut sum_eps = 0.0;
    for (y, c) in NUT_Y.as_chunks::<5>().0.iter().zip(NUT_ABCD.as_chunks::<4>().0) {
        let arg = (x0 * y[0] as f64 + x1 * y[1] as f64 + x2 * y[2] as f64 + x3 * y[3] as f64 + x4 * y[4] as f64) * D2R;
        sum_psi += (c[0] + c[1] * jce) * arg.sin(); // eq 20
        sum_eps += (c[2] + c[3] * jce) * arg.cos(); // eq 21
    }
    let d_psi = sum_psi / 36_000_000.0; // eq 22
    let d_eps = sum_eps / 36_000_000.0; // eq 23

    // 3.5 true obliquity
    let u = jme / 10.0;
    let eps0 = 84381.448
        + u * (-4680.93
            + u * (-1.55
                + u * (1999.25
                    + u * (-51.38 + u * (-249.67 + u * (-39.05 + u * (7.12 + u * (27.87 + u * (5.79 + u * 2.45)))))))));
    let eps = eps0 / 3600.0 + d_eps; // eq 25

    // 3.6 aberration, 3.7 apparent longitude
    let d_tau = -20.4898 / (3600.0 * r); // eq 26
    let lambda = theta + d_psi + d_tau; // eq 27

    // 3.8 apparent sidereal time at Greenwich
    let nu0 = limit360(
        280.46061837 + 360.98564736629 * (jd - 2451545.0) + 0.000387933 * jc * jc - jc * jc * jc / 38_710_000.0,
    ); // eq 28
    let eps_r = eps * D2R;
    let nu = nu0 + d_psi * eps_r.cos(); // eq 29

    // 3.9 right ascension, 3.10 declination
    let lam_r = lambda * D2R;
    let beta_r = beta * D2R;
    let alpha = limit360((lam_r.sin() * eps_r.cos() - beta_r.tan() * eps_r.sin()).atan2(lam_r.cos()) * R2D); // eq 30
    let delta = (beta_r.sin() * eps_r.cos() + beta_r.cos() * eps_r.sin() * lam_r.sin()).asin() * R2D; // eq 31

    SpaGeocentric { jd, jde, jc, jce, jme, l, b, r, theta, beta, d_psi, d_eps, eps, lambda, nu, alpha, delta }
}

// ---------------------------------------------------------------- A.1 equation of time

/// A.1 eq A2: sun mean longitude M (degrees) for a Julian Ephemeris Millennium.
pub fn sun_mean_longitude(j: f64) -> f64 {
    limit360(
        280.4664567 + 360007.6982779 * j + 0.03032028 * j * j + j.powf(3.0) / 49931.0
            - j.powf(4.0) / 15300.0
            - j.powf(5.0) / 2_000_000.0,
    )
}

/// A.1 Equation of time in minutes, from a filled geocentric state.
pub fn equation_of_time(g: &SpaGeocentric) -> f64 {
    let m = sun_mean_longitude(g.jme);
    let mut e = 4.0 * (m - 0.0057183 - g.alpha + g.d_psi * (g.eps * D2R).cos()); // eq A1
    if e > 20.0 {
        e -= 1440.0
    } else if e < -20.0 {
        e += 1440.0
    }
    e
}

// ---------------------------------------------------------------- 3.11 - 3.16 topocentric

/// Sun radius used by the paper (A.2), degrees.
pub const SUN_RADIUS: f64 = 0.26667;
/// Sun elevation h'0 the paper uses for sunrise/sunset (A.2), degrees.
pub const SUNRISE_SUNSET_H0: f64 = -0.8333;

/// Input of [`spa`]. Use `SpaInput::new(jd, lat, lng)` and set the optional fields.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SpaInput {
    /// Julian Day (UT).
    pub jd: f64,
    /// TT - UT in seconds. Default: `default_delta_t` of the date.
    pub delta_t: Option<f64>,
    pub latitude: f64,
    /// Degrees, positive east.
    pub longitude: f64,
    /// Metres. Default 0.
    pub elevation: f64,
    /// Annual average local pressure, mbar. Default 1010.
    pub pressure: f64,
    /// Annual average local temperature, C. Default 10.
    pub temperature: f64,
    /// Surface slope (eq 47), degrees. Default 0.
    pub slope: f64,
    /// Surface azimuth rotation from south, positive west (eq 47), degrees. Default 0.
    pub azimuth_rotation: f64,
    /// Atmospheric refraction at sunrise/sunset, degrees. Default 0.5667.
    pub atmos_refract: f64,
}

impl SpaInput {
    pub fn new(jd: f64, latitude: f64, longitude: f64) -> Self {
        SpaInput {
            jd,
            delta_t: None,
            latitude,
            longitude,
            elevation: 0.0,
            pressure: 1010.0,
            temperature: 10.0,
            slope: 0.0,
            azimuth_rotation: 0.0,
            atmos_refract: 0.5667,
        }
    }
}

/// Full SPA output.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct SpaResult {
    pub geo: SpaGeocentric,
    /// Observer local hour angle (degrees, westward from south). 3.11
    pub h: f64,
    /// Equatorial horizontal parallax (degrees). 3.12.1
    pub xi: f64,
    /// Parallax in right ascension (degrees). 3.12.5
    pub d_alpha: f64,
    /// Topocentric right ascension, declination, local hour angle (degrees).
    pub alpha_prime: f64,
    pub delta_prime: f64,
    pub h_prime: f64,
    /// Topocentric elevation without and with refraction (degrees). 3.14
    pub e0: f64,
    pub e: f64,
    /// Topocentric zenith angle (degrees).
    pub zenith: f64,
    /// Astronomers azimuth (westward from south) and azimuth (eastward from north), degrees. 3.15
    pub azimuth_astro: f64,
    pub azimuth: f64,
    /// Surface incidence angle (degrees). 3.16
    pub incidence: f64,
    /// Equation of time (minutes). A.1
    pub eot: f64,
}

/// Decimal year of a Julian Day (for default_delta_t).
fn year_of_jd(jd: f64) -> f64 {
    2000.0 + (jd - 2451545.0) / 365.25
}

/// Observer terms of eqs 34-36 (x, y).
fn observer_xy(latitude: f64, elevation: f64) -> (f64, f64) {
    let phi = latitude * D2R;
    let u = (0.99664719 * phi.tan()).atan(); // eq 34
    let x = u.cos() + (elevation / 6378140.0) * phi.cos(); // eq 35
    let y = 0.99664719 * u.sin() + (elevation / 6378140.0) * phi.sin(); // eq 36
    (x, y)
}

/// Eq 42: refraction correction (degrees) at true topocentric elevation e0.
fn refraction(e0: f64, pressure: f64, temperature: f64) -> f64 {
    (pressure / 1010.0) * (283.0 / (273.0 + temperature)) * 1.02 / (60.0 * ((e0 + 10.3 / (e0 + 5.11)) * D2R).tan())
}

/// Full SPA (sections 3.1 - 3.16 and A.1) for one instant.
pub fn spa(input: &SpaInput) -> SpaResult {
    let delta_t = input.delta_t.unwrap_or_else(|| default_delta_t(year_of_jd(input.jd)));
    let phi = input.latitude * D2R;
    let g = compute_geocentric(input.jd, delta_t);

    let h = limit360(g.nu + input.longitude - g.alpha); // eq 32
    let xi = 8.794 / (3600.0 * g.r); // eq 33
    let (x, y) = observer_xy(input.latitude, input.elevation);
    let xi_r = xi * D2R;
    let h_r = h * D2R;
    let d_r = g.delta * D2R;
    let den = d_r.cos() - x * xi_r.sin() * h_r.cos();
    let d_alpha_r = (-x * xi_r.sin() * h_r.sin()).atan2(den); // eq 37
    let d_alpha = d_alpha_r * R2D;
    let alpha_prime = g.alpha + d_alpha; // eq 38
    let delta_prime_r = ((d_r.sin() - y * xi_r.sin()) * d_alpha_r.cos()).atan2(den); // eq 39
    let h_prime = h - d_alpha; // eq 40
    let hp_r = h_prime * D2R;

    let e0 = (phi.sin() * delta_prime_r.sin() + phi.cos() * delta_prime_r.cos() * hp_r.cos()).asin() * R2D; // eq 41
    let de =
        if e0 >= -(SUN_RADIUS + input.atmos_refract) { refraction(e0, input.pressure, input.temperature) } else { 0.0 }; // eq 42
    let e = e0 + de; // eq 43
    let zenith = 90.0 - e; // eq 44

    let gamma_astro = limit360(hp_r.sin().atan2(hp_r.cos() * phi.sin() - delta_prime_r.tan() * phi.cos()) * R2D); // eq 45
    let azimuth = limit360(gamma_astro + 180.0); // eq 46
    let z_r = zenith * D2R;
    let slope_r = input.slope * D2R;
    let incidence = (z_r.cos() * slope_r.cos()
        + slope_r.sin() * z_r.sin() * ((gamma_astro - input.azimuth_rotation) * D2R).cos())
    .acos()
        * R2D; // eq 47

    SpaResult {
        geo: g,
        h,
        xi,
        d_alpha,
        alpha_prime,
        delta_prime: delta_prime_r * R2D,
        h_prime,
        e0,
        e,
        zenith,
        azimuth_astro: gamma_astro,
        azimuth,
        incidence,
        eot: equation_of_time(&g),
    }
}

// ---------------------------------------------------------------- A.2 rise, transit, set

/// Per-day precompute for A.2 (one UT date). Build once per date, reuse for any place and angle.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SpaDay {
    /// JD at 0 UT of the date.
    pub jd0: f64,
    pub delta_t: f64,
    /// A.2.1 apparent sidereal time at Greenwich at 0 UT (degrees).
    pub nu: f64,
    /// A.2.2 geocentric alpha, delta at 0 TT of D-1, D0, D+1 (degrees).
    pub alpha_m: f64,
    pub alpha0: f64,
    pub alpha_p: f64,
    pub delta_m: f64,
    pub delta0: f64,
    pub delta_p: f64,
    /// Earth radius vector at 0 TT of D0.
    pub r: f64,
}

/// Build the per-day values of A.2.1 - A.2.2 for a UT civil date.
pub fn spa_day(year: i32, month: u32, day: u32, delta_t: Option<f64>) -> SpaDay {
    let jd0 = julian_day(year, month, day, 0.0, 0.0, 0.0, 0.0);
    let dt = delta_t.unwrap_or_else(|| default_delta_t(year_of_jd(jd0)));
    let nu = compute_geocentric(jd0, dt).nu; // A.2.1 (0 UT)
    let m = compute_geocentric(jd0 - 1.0, 0.0); // A.2.2 (0 TT: JDE = JD)
    let p = compute_geocentric(jd0 + 1.0, 0.0);
    let z = compute_geocentric(jd0, 0.0);
    SpaDay {
        jd0,
        delta_t: dt,
        nu,
        alpha_m: m.alpha,
        alpha0: z.alpha,
        alpha_p: p.alpha,
        delta_m: m.delta,
        delta0: z.delta,
        delta_p: p.delta,
        r: z.r,
    }
}

/// Converts a zenith angle to the sun-centre elevation h'0 of A.2.4.
pub fn zenith_to_h0(zenith: f64, upper_limb: bool) -> f64 {
    90.0 - zenith - if upper_limb { SUN_RADIUS } else { 0.0 }
}

/// Options of [`spa_event`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SpaEventOptions {
    /// Repeat the A.2.8 - A.2.14 correction this many times (paper: 1).
    pub iterations: u32,
    /// Use topocentric alpha', delta', H' (eqs 33-41) in the correction step. Paper: false.
    pub topocentric: bool,
    /// Metres, only with `topocentric`.
    pub elevation: f64,
}

impl Default for SpaEventOptions {
    fn default() -> Self {
        SpaEventOptions { iterations: 1, topocentric: false, elevation: 0.0 }
    }
}

/// Which sun event [`spa_event`] computes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SunEvent {
    Rise = -1,
    Transit = 0,
    Set = 1,
}

/// A.2.10 interpolation of alpha (wrap-safe) or delta at day fraction n.
fn interp(m: f64, z: f64, p: f64, n: f64, wrap: bool) -> f64 {
    let mut a = z - m;
    let mut b = p - z;
    if wrap {
        a = limit180(a);
        b = limit180(b);
    }
    z + n * (a + b + (b - a) * n) / 2.0 // eq A9 / A10
}

/// A.2 sun transit, rise or set as a UT fraction of the day of `d` (can fall slightly outside [0,1)).
/// `h0` is the sun-centre elevation in degrees. NaN when the sun never reaches h0.
pub fn spa_event(d: &SpaDay, latitude: f64, longitude: f64, h0: f64, kind: SunEvent, options: SpaEventOptions) -> f64 {
    let phi = latitude * D2R;
    let k = kind as i32 as f64;
    let m0 = (d.alpha0 - longitude - d.nu) / 360.0; // eq A3
    let mut m = if kind == SunEvent::Transit {
        limit1(m0) // A.2.7
    } else {
        let arg = ((h0 * D2R).sin() - phi.sin() * (d.delta0 * D2R).sin()) / (phi.cos() * (d.delta0 * D2R).cos()); // eq A4
        if !(-1.0..=1.0).contains(&arg) {
            return f64::NAN;
        }
        let hh0 = arg.acos() * R2D;
        limit1(m0 + k * hh0 / 360.0) // eqs A5, A6
    };
    let (mut x, mut y, mut xi_r) = (0.0, 0.0, 0.0);
    if options.topocentric {
        (x, y) = observer_xy(latitude, options.elevation);
        xi_r = 8.794 / (3600.0 * d.r) * D2R; // eq 33
    }
    for _ in 0..options.iterations {
        let nu_i = d.nu + 360.985647 * m; // eq A7
        let n = m + d.delta_t / 86400.0; // eq A8
        let alpha_i = interp(d.alpha_m, d.alpha0, d.alpha_p, n, true); // eq A9
        let mut delta_i = interp(d.delta_m, d.delta0, d.delta_p, n, false); // eq A10
        let mut h_i = limit180(nu_i + longitude - alpha_i); // eq A11
        if options.topocentric {
            let h_r = h_i * D2R;
            let d_r = delta_i * D2R;
            let den = d_r.cos() - x * xi_r.sin() * h_r.cos();
            let d_alpha_r = (-x * xi_r.sin() * h_r.sin()).atan2(den); // eq 37
            delta_i = ((d_r.sin() - y * xi_r.sin()) * d_alpha_r.cos()).atan2(den) * R2D; // eq 39
            h_i -= d_alpha_r * R2D; // eq 40
        }
        if kind == SunEvent::Transit {
            m -= h_i / 360.0; // eq A13
            continue;
        }
        let d_r = delta_i * D2R;
        let hi_r = h_i * D2R;
        let h = (phi.sin() * d_r.sin() + phi.cos() * d_r.cos() * hi_r.cos()).asin() * R2D; // eq A12
        m += (h - h0) / (360.0 * d_r.cos() * phi.cos() * hi_r.sin()); // eq A14
    }
    m
}

/// Transit, sunrise, sunset (paper A.2, h'0 = -0.8333) as UT day fractions.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SunTimes {
    pub transit: f64,
    pub sunrise: f64,
    pub sunset: f64,
}

pub fn spa_sun_times(d: &SpaDay, latitude: f64, longitude: f64) -> SunTimes {
    let o = SpaEventOptions::default();
    SunTimes {
        transit: spa_event(d, latitude, longitude, 0.0, SunEvent::Transit, o),
        sunrise: spa_event(d, latitude, longitude, SUNRISE_SUNSET_H0, SunEvent::Rise, o),
        sunset: spa_event(d, latitude, longitude, SUNRISE_SUNSET_H0, SunEvent::Set, o),
    }
}
