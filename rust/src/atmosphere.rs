//! Ray-traced astronomical refraction through a spherically stratified model atmosphere (port of
//! `src/atmosphere.ts`; see that file for the full method notes and references).
//!
//! - Refraction integral in z with the invariant n r sin z = const: Hohenkerk & Sinclair, NAO Technical
//!   Note 63 (1985), as in the Explanatory Supplement (1992) sec. 3.28; below the horizon after Auer &
//!   Standish, AJ 119 (2000) 2472-2474. Each layer piece by 8-point Gauss-Legendre quadrature.
//! - Dip of the horizon and negative apparent altitudes: Keller & Hall, Computers & Geosciences 26 (2000)
//!   991-1000 and 161 (2022) 105044.
//! - Refractive index of moist air: IAU SOFA iauRefco (after Barrell & Sears 1939).

use std::cell::RefCell;
use std::collections::HashMap;

const DEG: f64 = std::f64::consts::PI / 180.0;
/// Mean Earth radius, m: R1 of GRS 80.
pub const EARTH_RADIUS: f64 = 6_371_008.8;
/// Specific gas constant of dry air, J/(kg K): ISO 2533:1975.
const RD: f64 = 287.05287;
/// Standard acceleration of gravity, m/s^2.
const G0: f64 = 9.80665;
/// Effective wavelength of visual observation, micrometres (modelling choice).
const WAVELENGTH_UM: f64 = 0.574;
/// Water-vapour term of n - 1 (per hPa, times K): SOFA iauRefco.
const VAPOUR: f64 = 11.2684e-6;
/// Top of the model atmosphere, m.
const TOP: f64 = 80_000.0;
/// Temperature gradient below the lowest level, K/m (U.S. Standard Atmosphere 1976 troposphere).
const BELOW_LAPSE: f64 = -0.0065;
/// Depth over which a surface temperature anomaly is tapered off into the free atmosphere, m (modelling choice).
pub const BOUNDARY_LAYER: f64 = 1500.0;
/// Depth of the surface layer below the observer over which the anomaly fades in, m (modelling choice).
pub const SURFACE_LAYER: f64 = 200.0;

fn gamma() -> f64 {
    (287.6155 + (1.62887 + 0.0136 / WAVELENGTH_UM.powf(2.0)) / WAVELENGTH_UM.powf(2.0)) * 273.15e-6 / 1013.25
}

/// One level of a model atmosphere: geometric height m, temperature K, pressure hPa, water-vapour pressure hPa.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Level {
    pub z: f64,
    pub t: f64,
    pub p: f64,
    pub e: f64,
}

// 8-point Gauss-Legendre nodes/weights on [-1, 1] (Abramowitz & Stegun table 25.4).
const GL_X: [f64; 8] = [
    -0.9602898564975363,
    -0.7966664774136267,
    -0.525532409916329,
    -0.1834346424956498,
    0.1834346424956498,
    0.525532409916329,
    0.7966664774136267,
    0.9602898564975363,
];
const GL_W: [f64; 8] = [
    0.1012285362903763,
    0.2223810344533745,
    0.3137066458778873,
    0.362683783378362,
    0.362683783378362,
    0.3137066458778873,
    0.2223810344533745,
    0.1012285362903763,
];

/// Interpolates `levels` at height `z`: T, e linear, ln p linear; continues below the lowest level with BELOW_LAPSE.
pub fn level_at(levels: &[Level], z: f64) -> Level {
    let a0 = levels[0];
    if z <= a0.z {
        let t = a0.t + BELOW_LAPSE * (z - a0.z);
        return Level { z, t, p: a0.p * (t / a0.t).powf(-G0 / (RD * BELOW_LAPSE)), e: a0.e };
    }
    for i in 1..levels.len() {
        let b = levels[i];
        if z <= b.z {
            let a = levels[i - 1];
            let f = (z - a.z) / (b.z - a.z);
            return Level {
                z,
                t: a.t + (b.t - a.t) * f,
                p: (a.p.ln() + (b.p.ln() - a.p.ln()) * f).exp(),
                e: a.e + (b.e - a.e) * f,
            };
        }
    }
    let l = levels[levels.len() - 1];
    Level { z, t: l.t, p: l.p * (-G0 * (z - l.z) / (RD * l.t)).exp(), e: 0.0 }
}

/// The model atmosphere seen by an observer at `height` m: `levels` with a surface temperature anomaly
/// `delta_t` K applied over a surface layer `surface_layer` below the observer (f64::INFINITY: the full
/// anomaly at and below the observer) and tapered to 0 over BOUNDARY_LAYER above.
#[derive(Debug)]
pub struct Atmosphere {
    r: Vec<f64>,
    t: Vec<f64>,
    dt: Vec<f64>,
    p: Vec<f64>,
    e: Vec<f64>,
    de: Vec<f64>,
    k: Vec<f64>,
    gamma: f64,
    pub height: f64,
    pub r0: f64,
    pub n0: f64,
    memo: RefCell<HashMap<u64, f64>>,
}

impl Atmosphere {
    pub fn new(levels: &[Level], height: f64, delta_t: f64, surface_layer: f64) -> Self {
        let bottom = height.min(0.0) - 500.0;
        let mut z: Vec<f64> = vec![bottom, height, height + BOUNDARY_LAYER, TOP];
        if height - surface_layer > bottom {
            z.push(height - surface_layer);
        }
        for l in levels {
            if l.z > bottom && l.z < TOP {
                z.push(l.z);
            }
        }
        z.sort_by(|a, b| a.partial_cmp(b).unwrap());
        z.dedup();
        let n = z.len();
        let w = |h: f64| -> f64 {
            if h <= height - surface_layer {
                0.0
            } else if h <= height {
                1.0 - (height - h) / surface_layer
            } else if h >= height + BOUNDARY_LAYER {
                0.0
            } else {
                1.0 - (h - height) / BOUNDARY_LAYER
            }
        };
        let mut a = Atmosphere {
            r: vec![0.0; n],
            t: vec![0.0; n],
            dt: vec![0.0; n],
            p: vec![0.0; n],
            e: vec![0.0; n],
            de: vec![0.0; n],
            k: vec![0.0; n],
            gamma: gamma(),
            height,
            r0: 0.0,
            n0: 0.0,
            memo: RefCell::new(HashMap::new()),
        };
        for (i, &zi) in z.iter().enumerate() {
            let at = level_at(levels, zi);
            a.r[i] = EARTH_RADIUS + zi;
            a.t[i] = at.t + delta_t * w(zi);
            a.e[i] = at.e.max(0.0);
        }
        for i in 0..n - 1 {
            let dz = z[i + 1] - z[i];
            a.dt[i] = (a.t[i + 1] - a.t[i]) / dz;
            a.de[i] = (a.e[i + 1] - a.e[i]) / dz;
        }
        // Hydrostatic pressure, anchored at the observer.
        let io = z.iter().position(|&v| v == height).expect("height is a boundary");
        a.p[io] = level_at(levels, height).p;
        for i in 0..n - 1 {
            let g = G0 * (EARTH_RADIUS / ((a.r[i] + a.r[i + 1]) / 2.0)).powf(2.0);
            a.k[i] = g / RD;
        }
        for i in io..n - 1 {
            a.p[i + 1] = a.p[i] * a.layer_ratio(i);
        }
        for i in (0..io).rev() {
            a.p[i] = a.p[i + 1] / a.layer_ratio(i);
        }
        a.r0 = EARTH_RADIUS + height;
        a.n0 = 1.0 + a.nm1(a.r0);
        a
    }

    /// p(top of layer i) / p(bottom of layer i).
    fn layer_ratio(&self, i: usize) -> f64 {
        let (a, k, t0, h) = (self.dt[i], self.k[i], self.t[i], self.r[i + 1] - self.r[i]);
        if a.abs() < 1e-9 { (-k * h / t0).exp() } else { ((t0 + a * h) / t0).powf(-k / a) }
    }

    fn layer_pressure(&self, i: usize, r: f64) -> f64 {
        let (a, k, t0, h) = (self.dt[i], self.k[i], self.t[i], r - self.r[i]);
        self.p[i] * if a.abs() < 1e-9 { (-k * h / t0).exp() } else { ((t0 + a * h) / t0).powf(-k / a) }
    }

    fn layer(&self, r: f64) -> usize {
        let rr = &self.r;
        let (mut lo, mut hi) = (0usize, rr.len() - 2);
        if r <= rr[0] {
            return 0;
        }
        if r >= rr[hi] {
            return hi;
        }
        while hi - lo > 1 {
            let m = (lo + hi) >> 1;
            if rr[m] <= r { lo = m } else { hi = m }
        }
        lo
    }

    /// n - 1 at radius `r`.
    pub fn nm1(&self, r: f64) -> f64 {
        if r >= self.r[self.r.len() - 1] {
            return 0.0;
        }
        let i = self.layer(r);
        let h = r - self.r[i];
        let t = self.t[i] + self.dt[i] * h;
        (self.gamma * self.layer_pressure(i, r) - VAPOUR * (self.e[i] + self.de[i] * h)) / t
    }

    /// n - 1 and dn/dr at `r` inside layer `i`.
    fn index(&self, r: f64, i: usize) -> (f64, f64) {
        let h = r - self.r[i];
        let t = self.t[i] + self.dt[i] * h;
        let p = self.layer_pressure(i, r);
        let e = self.e[i] + self.de[i] * h;
        let g = self.k[i];
        let dp = -g * p / t;
        let nm1 = (self.gamma * p - VAPOUR * e) / t;
        let dn = (self.gamma * dp - VAPOUR * self.de[i]) / t - nm1 * self.dt[i] / t;
        (nm1, dn)
    }

    /// Radius in layer `i` where n r = `target` (n r rises with r: no ducting assumed).
    fn radius_for(&self, target: f64, i: usize, guess: f64) -> f64 {
        let mut r = guess;
        let (lo, hi) = (self.r[i], self.r[i + 1]);
        for _ in 0..30 {
            let (nm1, dn) = self.index(r, i);
            let f = (1.0 + nm1) * r - target;
            let d = 1.0 + nm1 + r * dn;
            let mut next = r - f / d;
            if next < lo {
                next = (r + lo) / 2.0
            }
            if next > hi {
                next = (r + hi) / 2.0
            }
            if (next - r).abs() < 1e-6 {
                return next;
            }
            r = next;
        }
        r
    }

    /// Bending (radians) of the ray with invariant `c` = n r sin z between radii `ra` < `rb`.
    fn bend(&self, c: f64, ra: f64, rb: f64) -> f64 {
        if rb <= ra {
            return 0.0;
        }
        let mut total = 0.0;
        let mut i = self.layer(ra);
        let mut r_low = ra;
        let z_of = |r: f64| (c / ((1.0 + self.nm1(r)) * r)).min(1.0).asin();
        let mut z_low = z_of(ra);
        while r_low < rb && i < self.r.len() - 1 {
            let r_high = rb.min(self.r[i + 1]);
            let z_high = z_of(r_high);
            let mid = (z_low + z_high) / 2.0;
            let half = (z_low - z_high) / 2.0;
            if half > 0.0 {
                let mut s = 0.0;
                for q in 0..8 {
                    let z = mid + half * GL_X[q];
                    let target = c / z.sin();
                    let guess = r_low + (r_high - r_low) * (z_low - z) / (z_low - z_high);
                    let r = self.radius_for(target, i, guess);
                    let (nm1, dn) = self.index(r, i);
                    s += GL_W[q] * (-r * dn / (1.0 + nm1 + r * dn));
                }
                total += s * half;
            }
            r_low = r_high;
            z_low = z_high;
            i += 1;
        }
        total
    }

    /// Radius of the tangent point of a ray with invariant `c` (n r = c), below the observer.
    fn tangent(&self, c: f64) -> f64 {
        let (mut lo, mut hi) = (self.r[0], self.r0);
        if (1.0 + self.nm1(lo)) * lo >= c {
            return lo;
        }
        let mut it = 0;
        while it < 60 && hi - lo > 1e-4 {
            let m = (lo + hi) / 2.0;
            if (1.0 + self.nm1(m)) * m < c {
                lo = m
            } else {
                hi = m
            }
            it += 1;
        }
        (lo + hi) / 2.0
    }

    /// Astronomical refraction (arcminutes) for a ray leaving the observer at apparent altitude `apparent` degrees.
    pub fn refraction(&self, apparent: f64) -> f64 {
        let key = apparent.to_bits();
        if let Some(&v) = self.memo.borrow().get(&key) {
            return v;
        }
        let top = self.r[self.r.len() - 1];
        let c = self.n0 * self.r0 * (apparent * DEG).cos();
        let b = if apparent >= 0.0 {
            self.bend(c, self.r0, top)
        } else {
            let rt = self.tangent(c);
            self.bend(c, rt, top) + self.bend(c, rt, self.r0)
        };
        let arcmin = b / DEG * 60.0;
        self.memo.borrow_mut().insert(key, arcmin);
        arcmin
    }

    /// Dip (degrees) of the sea-level horizon seen from the observer, with terrestrial refraction in this
    /// same atmosphere. 0 at or below sea level.
    pub fn dip(&self) -> f64 {
        if self.height <= 0.0 {
            return 0.0;
        }
        let c = (1.0 + self.nm1(EARTH_RADIUS)) * EARTH_RADIUS;
        (c / (self.n0 * self.r0)).min(1.0).acos() / DEG
    }
}

/// U.S. Standard Atmosphere 1976 (NOAA-S/T 76-1562), 0-80 km, dry.
pub fn us_standard_1976() -> Vec<Level> {
    const RE: f64 = 6_356_766.0;
    let base: [(f64, f64); 8] = [
        (0.0, -0.0065),
        (11000.0, 0.0),
        (20000.0, 0.001),
        (32000.0, 0.0028),
        (47000.0, 0.0),
        (51000.0, -0.0028),
        (71000.0, -0.002),
        (84852.0, 0.0),
    ];
    let mut out = Vec::new();
    let (mut t, mut p) = (288.15, 1013.25);
    for i in 0..base.len() - 1 {
        let (h0, a) = base[i];
        let h1 = base[i + 1].0;
        let mut h = h0;
        while h < h1 {
            let z = RE * h / (RE - h);
            if z > TOP + 1000.0 {
                return out;
            }
            out.push(Level { z, t, p, e: 0.0 });
            let step = (h1 - h).min(1000.0);
            let t1 = t + a * step;
            p = if a.abs() < 1e-12 { p * (-G0 * step / (RD * t)).exp() } else { p * (t1 / t).powf(-G0 / (RD * a)) };
            t = t1;
            h += 1000.0;
        }
    }
    out
}
