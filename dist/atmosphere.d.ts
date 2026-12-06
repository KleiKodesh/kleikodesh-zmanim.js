/** Mean Earth radius, m: R1 of GRS 80 (IUGG; H. Moritz, "Geodetic Reference System 1980", Journal of Geodesy 74 (2000) 128-133). */
export declare const EARTH_RADIUS = 6371008.8;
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
export declare const BOUNDARY_LAYER = 1500;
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
export declare const SURFACE_LAYER = 200;
/** One level of a model atmosphere: geometric height m, temperature K, pressure hPa, water-vapour pressure hPa. */
export interface Level {
    z: number;
    t: number;
    p: number;
    e: number;
}
/** Interpolates [levels] at height [z]: T, e linear, ln p linear; continues below the lowest level with BELOW_LAPSE. */
export declare function levelAt(levels: readonly Level[], z: number): Level;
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
export declare class Atmosphere {
    readonly height: number;
    /** Layer boundaries as radii from the Earth's centre, and T, slope, p, e, slope at each boundary. */
    private readonly r;
    private readonly t;
    private readonly dt;
    private readonly p;
    private readonly e;
    private readonly de;
    private readonly k;
    readonly r0: number;
    readonly n0: number;
    private readonly memo;
    constructor(levels: readonly Level[], height: number, deltaT?: number, surfaceLayer?: number);
    /** p(top of layer i) / p(bottom of layer i). */
    private layerRatio;
    private layerPressure;
    private layer;
    /** n - 1 at radius [r]. */
    nm1(r: number): number;
    /** n - 1 and dn/dr at [r] inside layer [i]. */
    private index;
    /** Radius in layer [i] where n r = [target] (n r rises with r: no ducting assumed). */
    private radiusFor;
    /**
     * Bending (radians) of the ray with invariant [c] = n r sin z between radii [ra] < [rb], where it is not
     * descending past a tangent point in between: integral over z of -r n' / (n + r n').
     */
    private bend;
    /** Radius of the tangent point of a ray with invariant [c] (n r = c), below the observer. */
    private tangent;
    /** Astronomical refraction (arcminutes) for a ray leaving the observer at apparent altitude [apparent] degrees. */
    refraction(apparent: number): number;
    /**
     * Dip (degrees) of the sea-level horizon seen from the observer, with terrestrial refraction in this same
     * atmosphere: the ray grazing the sea surface, cos(dip) = n(R_E) R_E / (n_0 r_0). 0 at or below sea level.
     */
    dip(): number;
}
/**
 * U.S. Standard Atmosphere 1976 (NOAA/NASA/USAF), NOAA-S/T 76-1562, U.S. Government Printing Office (1976): its base
 * geopotential heights and lapse rates (table 4) and r0 = 6 356 766 m for geopotential to geometric height; 0-80 km, dry.
 */
export declare function usStandard1976(): Level[];
