// Ray-traced astronomical refraction through a spherically stratified model atmosphere, for every horizon event
// (sunrise/sunset at the place's own height, from height over the sea-level horizon, over the terrain horizon).
//
// Method (independent implementation from the published literature):
// - The refraction integral in a spherically stratified atmosphere, integrated over the ray's zenith angle z,
//     R = integral of  -r n'(r) / (n + r n'(r))  dz,     with the invariant  n r sin z = const  (Bouguer),
//   C. Y. Hohenkerk & A. T. Sinclair, "The computation of angular atmospheric refraction at large zenith angles",
//   HM Nautical Almanac Office, NAO Technical Note 63 (1985); as given in P. K. Seidelmann (ed.), Explanatory
//   Supplement to the Astronomical Almanac (1992), section 3.28. Integrating in z (not in height) keeps the
//   integrand finite at the horizon; L. H. Auer & E. M. Standish, "Astronomical refraction: computational method
//   for all zenith angles", Astronomical Journal 119 (2000) 2472-2474, doi:10.1086/301325, extend it below the horizon: a ray with a
//   negative apparent altitude first descends to its tangent point (n r = const with z = 90 deg) and then rises, so
//   R = B(tangent -> top of the atmosphere) + B(tangent -> observer), each branch integrated in z from 90 deg.
//   The integral is split at the model's layer boundaries (where n' jumps) and each piece is done by 8-point
//   Gauss-Legendre quadrature; r(z) on a piece comes from Newton's method on n(r) r = C / sin z.
// - Sunrise/sunset seen from an elevation, the dip of the horizon with terrestrial refraction in the same
//   atmosphere (the ray to the sea-level horizon is tangent to it: cos(dip) = n(R_E) R_E / (n_0 r_0)), and negative
//   apparent altitudes (ray traced down to its tangent point and back up): C. Keller & J. K. Hall, "Using a digital
//   terrain model to calculate visual sunrise and sunset times", Computers & Geosciences 26 (2000) 991-1000; and
//   "Using a ray tracing program to calculate sunrise times over a digital terrain model based visible horizon using
//   a simplified atmospheric model, part II", Computers & Geosciences 161 (2022) 105044,
//   https://doi.org/10.1016/j.cageo.2022.105044 (open access).
// - Refractive index of moist air in the optical band (Hohenkerk & Sinclair; the formula of the IAU SOFA routine
//   iauRefco, IAU SOFA Board, Standards of Fundamental Astronomy, https://www.iausofa.org; after H. Barrell &
//   J. E. Sears, "The refraction and dispersion of air for the visible spectrum", Phil. Trans. R. Soc. Lond. A 238
//   (1939) 1-64, doi:10.1098/rsta.1939.0004). iauRefco writes the dry term as (77.53484e-6 + (4.39108e-7 +
//   3.666e-9 / w^2) / w^2) P; the gamma below is the same numbers (287.6155 * 273.15e-6 / 1013.25 = 77.5348e-6):
//     n - 1 = (gamma P - 11.2684e-6 e) / T,  gamma = (287.6155 + 1.62887 / w^2 + 0.01360 / w^4) 273.15e-6 / 1013.25
//   P total pressure and e water-vapour pressure in hPa, T in K, wavelength w = 0.574 micrometres (visual).
// - Why ray tracing and not a closed formula: near the horizon refraction depends on the whole temperature profile,
//   not only on P and T at the observer. A. T. Young, "Sunset science. IV. Low-altitude refraction", Astronomical
//   Journal 127 (2004) 3622-3637, doi:10.1086/420806; A. T. Young, "Why we can't predict sunset times exactly",
//   https://aty.sdsu.edu/explain/sunset_time.html ("the refraction of the setting Sun depends on all the details of
//   the temperature profile"); B. E. Schaefer & W. Liller, "Refraction near the horizon", PASP 102 (1990) 796-805,
//   doi:10.1086/132705; B. D. Sampson, E. P. Lozowski, A. E. Peterson & D. P. Hube, "Variability in the
//   astronomical refraction of the rising and setting sun", PASP 115 (2003) 1256-1261, doi:10.1086/378214 (timed
//   sunrises/sunsets at Edmonton: mean upper-limb refraction 0.669 deg, sd 0.175 deg; sunrise mean 0.714 deg, sunset
//   0.579 deg; both mean and spread largest in the coldest months).
// - Layers: temperature and vapour pressure linear in height between the model's levels, pressure from the
//   hydrostatic equation (dry-air gas constant, gravity falling as (R_E / r)^2), anchored at the observer. Above the
//   last level (80 km) n = 1.
const DEG = Math.PI / 180;
/** Mean Earth radius, m: R1 of GRS 80 (IUGG; H. Moritz, "Geodetic Reference System 1980", Journal of Geodesy 74 (2000) 128-133). */
export const EARTH_RADIUS = 6371008.8;
/** Specific gas constant of dry air, J/(kg K): ISO 2533:1975 Standard Atmosphere (287.05287). */
const RD = 287.05287;
/** Standard acceleration of gravity, m/s^2 (3rd CGPM, 1901; U.S. Standard Atmosphere 1976). */
const G0 = 9.80665;
/**
 * Effective wavelength of visual observation, micrometres. Modelling choice, no single published value: iauRefco
 * takes the wavelength as an input; 0.574 um lies near the peak of the eye's daylight response (CIE 1924 V(lambda),
 * maximum at 0.555 um), shifted slightly red for the low, reddened sun. The dispersion term (1.62887 / w^2 against
 * 287.6155) makes the result insensitive to this choice at the 0.1' level.
 */
const WAVELENGTH_UM = 0.574;
const GAMMA = (287.6155 + (1.62887 + 0.0136 / WAVELENGTH_UM ** 2) / WAVELENGTH_UM ** 2) * 273.15e-6 / 1013.25;
/** Water-vapour term of n - 1 (per hPa, times K): SOFA iauRefco, after Hohenkerk & Sinclair (1985). */
const VAPOUR = 11.2684e-6;
/**
 * Top of the model atmosphere, m: Hohenkerk & Sinclair (1985) integrate the refraction to 80 km, above which it is
 * negligible. Secondary only: the 80 km figure is as described for their method in the Explanatory Supplement (1992,
 * sec. 3.28); the technical note itself was not reachable for this check.
 */
const TOP = 80000;
/** Temperature gradient used to continue a profile below its lowest level, K/m: troposphere lapse rate, U.S. Standard Atmosphere 1976 (NOAA-S/T 76-1562), 6.5 K/km. */
const BELOW_LAPSE = -0.0065;
/**
 * Depth over which a surface temperature anomaly is tapered off into the free atmosphere, m.
 * Modelling choice, no single published value: a typical daytime boundary-layer depth, above which the local surface
 * signal is small. Supporting literature (ranges, not this number): R. B. Stull, An Introduction to Boundary Layer
 * Meteorology, Kluwer (1988), doi:10.1007/978-94-009-3027-8, ch. 1; D. J. Seidel, C. O. Ao & K. Li, "Estimating
 * climatological planetary boundary layer heights from radiosonde observations", J. Geophys. Res. 115 (2010) D16113,
 * doi:10.1029/2009JD013680; for Israel (Bet Dagan included): L. Uzan, S. Egert & P. Alpert, "Ceilometer evaluation of
 * the eastern Mediterranean summer boundary layer height - first study of two Israeli sites", Atmos. Meas. Tech. 9
 * (2016) 4387-4398, doi:10.5194/amt-9-4387-2016; L. Uzan, S. Egert, P. Khain, Y. Levi, E. Vladislavsky & P. Alpert,
 * "Ceilometers as planetary boundary layer height detectors and a corrective tool for COSMO and IFS models", Atmos.
 * Chem. Phys. 20 (2020) 12177-12192, doi:10.5194/acp-20-12177-2020.
 * Chosen within the published range: Uzan et al. 2020 state that "the average summer PBL height is under 2 km a.s.l."
 * for Israel and that at the shoreline it is lower by ~250 m (full text checked 2026-11-26); 1500 m lies inside that
 * range, which is the justification for the value.
 */
export const BOUNDARY_LAYER = 1500;
/**
 * Modelling choice, no single published value: a typical depth of the surface (nocturnal) inversion layer, tens to a
 * few hundred metres (Stull 1988, ch. 12, the stable boundary layer; T. Niedzwiedz, E. B. Lupikasza, L. Malarzewski &
 * T. Budzik, "Surface-based nocturnal air temperature inversions in southern Poland and their influence on PM10 and
 * PM2.5 concentrations in Upper Silesia", Theor. Appl. Climatol. 146 (2021) 897-919, doi:10.1007/s00704-021-03752-4).
 * Why the air below the observer matters: A. T. Young, https://aty.sdsu.edu/explain/atmos_refr/dip.html ("the dip
 * depends almost entirely on the difference in temperature between the air at eye level" and at the horizon).
 * Chosen within the published range: Niedzwiedz et al. 2021 (abstract, checked 2026-11-26): "Annually, the depth of
 * 81% of inversions ranged between 50 and 300 m"; 200 m lies inside that range, which is the justification for
 * the value.
 *
 * Depth of the surface layer below the observer over which the anomaly fades in, m, for a local low-level profile
 * (one measured over the coastal plain): below it the air is the profile's own, i.e. the air over the plain/sea at
 * the distant horizon and the grazing ray's tangent point.
 */
export const SURFACE_LAYER = 200;
// 8-point Gauss-Legendre nodes/weights on [-1, 1] (M. Abramowitz & I. A. Stegun, Handbook of Mathematical Functions,
// NBS Applied Mathematics Series 55 (1964), table 25.4). The point count is a numerical choice (tests check it).
const GL_X = [-0.9602898564975363, -0.7966664774136267, -0.525532409916329, -0.1834346424956498, 0.1834346424956498, 0.525532409916329, 0.7966664774136267, 0.9602898564975363];
const GL_W = [0.1012285362903763, 0.2223810344533745, 0.3137066458778873, 0.362683783378362, 0.362683783378362, 0.3137066458778873, 0.2223810344533745, 0.1012285362903763];
/** Interpolates [levels] at height [z]: T, e linear, ln p linear; continues below the lowest level with BELOW_LAPSE. */
export function levelAt(levels, z) {
    const a0 = levels[0];
    if (z <= a0.z) {
        const t = a0.t + BELOW_LAPSE * (z - a0.z);
        return { z, t, p: a0.p * Math.pow(t / a0.t, -G0 / (RD * BELOW_LAPSE)), e: a0.e };
    }
    for (let i = 1; i < levels.length; i++) {
        const b = levels[i];
        if (z <= b.z) {
            const a = levels[i - 1];
            const f = (z - a.z) / (b.z - a.z);
            return { z, t: a.t + (b.t - a.t) * f, p: Math.exp(Math.log(a.p) + (Math.log(b.p) - Math.log(a.p)) * f), e: a.e + (b.e - a.e) * f };
        }
    }
    const l = levels[levels.length - 1];
    return { z, t: l.t, p: l.p * Math.exp(-G0 * (z - l.z) / (RD * l.t)), e: 0 };
}
/**
 * The model atmosphere seen by an observer at [height] m: [levels] (a monthly mean profile) with a surface
 * temperature anomaly [deltaT] K (place climate minus profile) as a surface layer over the observer's own terrain:
 * the profile's air below height - [surfaceLayer], rising linearly to the full anomaly at the observer, tapered
 * linearly to 0 over BOUNDARY_LAYER above. Dip and terrestrial refraction follow the difference between the air at
 * eye level and the air at the horizon (A. T. Young, https://aty.sdsu.edu/explain/atmos_refr/dip.html), so the
 * distant low horizon keeps the profile's air instead of the hill's. [surfaceLayer] Infinity (a generic, non-local
 * profile, whose anomaly is a climate correction for the whole column): the full anomaly at and below the observer. pressure re-integrated hydrostatically from the profile's own
 * pressure at the observer.
 */
export class Atmosphere {
    constructor(levels, height, deltaT = 0, surfaceLayer = Infinity) {
        this.height = height;
        this.memo = new Map();
        const bottom = Math.min(height, 0) - 500;
        const zs = new Set([bottom, height, height + BOUNDARY_LAYER, TOP]);
        if (height - surfaceLayer > bottom)
            zs.add(height - surfaceLayer);
        for (const l of levels)
            if (l.z > bottom && l.z < TOP)
                zs.add(l.z);
        const z = [...zs].sort((a, b) => a - b);
        const n = z.length;
        this.r = new Float64Array(n);
        this.t = new Float64Array(n);
        this.dt = new Float64Array(n);
        this.p = new Float64Array(n);
        this.e = new Float64Array(n);
        this.de = new Float64Array(n);
        this.k = new Float64Array(n);
        const w = (h) => (h <= height - surfaceLayer ? 0 : h <= height ? 1 - (height - h) / surfaceLayer
            : h >= height + BOUNDARY_LAYER ? 0 : 1 - (h - height) / BOUNDARY_LAYER);
        const at = z.map((h) => levelAt(levels, h));
        for (let i = 0; i < n; i++) {
            this.r[i] = EARTH_RADIUS + z[i];
            this.t[i] = at[i].t + deltaT * w(z[i]);
            this.e[i] = Math.max(0, at[i].e);
        }
        for (let i = 0; i < n - 1; i++) {
            const dz = z[i + 1] - z[i];
            this.dt[i] = (this.t[i + 1] - this.t[i]) / dz;
            this.de[i] = (this.e[i + 1] - this.e[i]) / dz;
        }
        // Hydrostatic pressure, anchored at the observer (index of [height]).
        const io = z.indexOf(height);
        this.p[io] = levelAt(levels, height).p;
        for (let i = 0; i < n - 1; i++) {
            // k = g / (R a) for the layer, gravity at its middle.
            const g = G0 * (EARTH_RADIUS / ((this.r[i] + this.r[i + 1]) / 2)) ** 2;
            this.k[i] = g / RD;
        }
        for (let i = io; i < n - 1; i++)
            this.p[i + 1] = this.p[i] * this.layerRatio(i);
        for (let i = io - 1; i >= 0; i--)
            this.p[i] = this.p[i + 1] / this.layerRatio(i);
        this.r0 = EARTH_RADIUS + height;
        this.n0 = 1 + this.nm1(this.r0);
    }
    /** p(top of layer i) / p(bottom of layer i). */
    layerRatio(i) {
        const a = this.dt[i], k = this.k[i], t0 = this.t[i], h = this.r[i + 1] - this.r[i];
        return Math.abs(a) < 1e-9 ? Math.exp(-k * h / t0) : Math.pow((t0 + a * h) / t0, -k / a);
    }
    layerPressure(i, r) {
        const a = this.dt[i], k = this.k[i], t0 = this.t[i], h = r - this.r[i];
        return this.p[i] * (Math.abs(a) < 1e-9 ? Math.exp(-k * h / t0) : Math.pow((t0 + a * h) / t0, -k / a));
    }
    layer(r) {
        const rr = this.r;
        let lo = 0, hi = rr.length - 2;
        if (r <= rr[0])
            return 0;
        if (r >= rr[hi])
            return hi;
        while (hi - lo > 1) {
            const m = (lo + hi) >> 1;
            if (rr[m] <= r)
                lo = m;
            else
                hi = m;
        }
        return lo;
    }
    /** n - 1 at radius [r]. */
    nm1(r) {
        if (r >= this.r[this.r.length - 1])
            return 0;
        const i = this.layer(r), h = r - this.r[i];
        const t = this.t[i] + this.dt[i] * h;
        return (GAMMA * this.layerPressure(i, r) - VAPOUR * (this.e[i] + this.de[i] * h)) / t;
    }
    /** n - 1 and dn/dr at [r] inside layer [i]. */
    index(r, i) {
        const h = r - this.r[i];
        const t = this.t[i] + this.dt[i] * h;
        const p = this.layerPressure(i, r);
        const e = this.e[i] + this.de[i] * h;
        const g = this.k[i]; // g / R
        const dp = -g * p / t;
        const nm1 = (GAMMA * p - VAPOUR * e) / t;
        const dn = (GAMMA * dp - VAPOUR * this.de[i]) / t - nm1 * this.dt[i] / t;
        return [nm1, dn];
    }
    /** Radius in layer [i] where n r = [target] (n r rises with r: no ducting assumed). */
    radiusFor(target, i, guess) {
        let r = guess;
        const lo = this.r[i], hi = this.r[i + 1];
        for (let it = 0; it < 30; it++) {
            const [nm1, dn] = this.index(r, i);
            const f = (1 + nm1) * r - target;
            const d = 1 + nm1 + r * dn;
            let next = r - f / d;
            if (next < lo)
                next = (r + lo) / 2;
            if (next > hi)
                next = (r + hi) / 2;
            if (Math.abs(next - r) < 1e-6)
                return next;
            r = next;
        }
        return r;
    }
    /**
     * Bending (radians) of the ray with invariant [c] = n r sin z between radii [ra] < [rb], where it is not
     * descending past a tangent point in between: integral over z of -r n' / (n + r n').
     */
    bend(c, ra, rb) {
        if (rb <= ra)
            return 0;
        let total = 0;
        let i = this.layer(ra);
        let rLow = ra;
        const zOf = (r) => Math.asin(Math.min(1, c / ((1 + this.nm1(r)) * r)));
        let zLow = zOf(ra);
        while (rLow < rb && i < this.r.length - 1) {
            const rHigh = Math.min(rb, this.r[i + 1]);
            const zHigh = zOf(rHigh);
            // z decreases going up; integrate over [zHigh, zLow].
            const mid = (zLow + zHigh) / 2, half = (zLow - zHigh) / 2;
            if (half > 0) {
                let s = 0;
                for (let q = 0; q < 8; q++) {
                    const z = mid + half * GL_X[q];
                    const target = c / Math.sin(z);
                    const guess = rLow + (rHigh - rLow) * (zLow - z) / (zLow - zHigh);
                    const r = this.radiusFor(target, i, guess);
                    const [nm1, dn] = this.index(r, i);
                    s += GL_W[q] * (-r * dn / (1 + nm1 + r * dn));
                }
                total += s * half;
            }
            rLow = rHigh;
            zLow = zHigh;
            i++;
        }
        return total;
    }
    /** Radius of the tangent point of a ray with invariant [c] (n r = c), below the observer. */
    tangent(c) {
        // n r is increasing in r: bisection over the whole model, then Newton in its layer.
        let lo = this.r[0], hi = this.r0;
        if ((1 + this.nm1(lo)) * lo >= c)
            return lo;
        for (let it = 0; it < 60 && hi - lo > 1e-4; it++) {
            const m = (lo + hi) / 2;
            if ((1 + this.nm1(m)) * m < c)
                lo = m;
            else
                hi = m;
        }
        return (lo + hi) / 2;
    }
    /** Astronomical refraction (arcminutes) for a ray leaving the observer at apparent altitude [apparent] degrees. */
    refraction(apparent) {
        const cached = this.memo.get(apparent);
        if (cached !== undefined)
            return cached;
        const top = this.r[this.r.length - 1];
        const c = this.n0 * this.r0 * Math.cos(apparent * DEG);
        let b;
        if (apparent >= 0)
            b = this.bend(c, this.r0, top);
        else {
            const rt = this.tangent(c);
            b = this.bend(c, rt, top) + this.bend(c, rt, this.r0);
        }
        const arcmin = b / DEG * 60;
        this.memo.set(apparent, arcmin);
        return arcmin;
    }
    /**
     * Dip (degrees) of the sea-level horizon seen from the observer, with terrestrial refraction in this same
     * atmosphere: the ray grazing the sea surface, cos(dip) = n(R_E) R_E / (n_0 r_0). 0 at or below sea level.
     */
    dip() {
        if (this.height <= 0)
            return 0;
        const c = (1 + this.nm1(EARTH_RADIUS)) * EARTH_RADIUS;
        return Math.acos(Math.min(1, c / (this.n0 * this.r0))) / DEG;
    }
}
/**
 * U.S. Standard Atmosphere 1976 (NOAA/NASA/USAF), NOAA-S/T 76-1562, U.S. Government Printing Office (1976): its base
 * geopotential heights and lapse rates (table 4) and r0 = 6 356 766 m for geopotential to geometric height; 0-80 km, dry.
 */
export function usStandard1976() {
    const RE = 6356766;
    const base = [[0, -0.0065], [11000, 0], [20000, 0.001], [32000, 0.0028], [47000, 0], [51000, -0.0028], [71000, -0.002], [84852, 0]];
    const out = [];
    let t = 288.15, p = 1013.25;
    for (let i = 0; i < base.length - 1; i++) {
        const [h0, a] = base[i];
        const h1 = base[i + 1][0];
        for (let h = h0; h < h1; h += 1000) {
            const z = RE * h / (RE - h);
            if (z > TOP + 1000)
                return out;
            out.push({ z, t, p, e: 0 });
            const step = Math.min(1000, h1 - h);
            const t1 = t + a * step;
            p = Math.abs(a) < 1e-12 ? p * Math.exp(-G0 * step / (RD * t)) : p * Math.pow(t1 / t, -G0 / (RD * a));
            t = t1;
        }
    }
    return out;
}
