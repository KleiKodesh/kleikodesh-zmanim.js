//! Zmanim of special days (port of `src/special.ts`), computed only when the caller says which kind of day
//! it is (the library has no Hebrew calendar of its own; kiddush levana needs only the molad, below).

use std::collections::BTreeMap;

use crate::Error;
use crate::calendar::DAY_MS;
use crate::zmanim::{CivilDate, Coordinates, Rounding, ZmanName, format_time, zman_instants};

/// The kinds of special day.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SpecialKind {
    ErevPesach,
    FastDay,
    KiddushLevana,
}

/// The zmanim the special days add.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum SpecialZmanName {
    SofAchilatChametzMga,
    SofAchilatChametzMga16,
    SofAchilatChametzGra,
    SofBiurChametzMga,
    SofBiurChametzMga16,
    SofBiurChametzGra,
    FastStart90,
    FastStart72,
    FastStart16,
    KiddushLevanaStart3,
    KiddushLevanaStart7,
    KiddushLevanaEndHalf,
    KiddushLevanaEnd15,
}

impl SpecialKind {
    /// The zmanim this kind of day adds (`SPECIAL_KINDS`).
    pub fn zmanim(self) -> &'static [SpecialZmanName] {
        use SpecialZmanName as S;
        match self {
            SpecialKind::ErevPesach => &[
                S::SofAchilatChametzMga,
                S::SofAchilatChametzMga16,
                S::SofAchilatChametzGra,
                S::SofBiurChametzMga,
                S::SofBiurChametzMga16,
                S::SofBiurChametzGra,
            ],
            SpecialKind::FastDay => &[S::FastStart90, S::FastStart72, S::FastStart16],
            SpecialKind::KiddushLevana => {
                &[S::KiddushLevanaStart3, S::KiddushLevanaStart7, S::KiddushLevanaEndHalf, S::KiddushLevanaEnd15]
            }
        }
    }
}

impl SpecialZmanName {
    pub fn as_str(self) -> &'static str {
        use SpecialZmanName as S;
        match self {
            S::SofAchilatChametzMga => "sofAchilatChametzMga",
            S::SofAchilatChametzMga16 => "sofAchilatChametzMga16",
            S::SofAchilatChametzGra => "sofAchilatChametzGra",
            S::SofBiurChametzMga => "sofBiurChametzMga",
            S::SofBiurChametzMga16 => "sofBiurChametzMga16",
            S::SofBiurChametzGra => "sofBiurChametzGra",
            S::FastStart90 => "fastStart90",
            S::FastStart72 => "fastStart72",
            S::FastStart16 => "fastStart16",
            S::KiddushLevanaStart3 => "kiddushLevanaStart3",
            S::KiddushLevanaStart7 => "kiddushLevanaStart7",
            S::KiddushLevanaEndHalf => "kiddushLevanaEndHalf",
            S::KiddushLevanaEnd15 => "kiddushLevanaEnd15",
        }
    }

    /// Stringent rounding: chametz deadlines and the start of a fast round down; the earliest kiddush levana
    /// rounds up and its latest rounds down (`SPECIAL_ROUNDING`).
    pub fn rounding(self) -> Rounding {
        match self {
            SpecialZmanName::KiddushLevanaStart3 | SpecialZmanName::KiddushLevanaStart7 => Rounding::Up,
            _ => Rounding::Down,
        }
    }
}

const MINUTE_MS: f64 = 60_000.0;
/// One chelek: 1/1080 of an hour (Rambam, Kiddush HaChodesh 6:2).
const CHELEK_MS: f64 = 3_600_000.0 / 1080.0;
/// Mean lunar month 29 d 12 h 793 chalakim (Rambam, Kiddush HaChodesh 6:3).
pub const MOLAD_INTERVAL_MS: f64 = 29.0 * DAY_MS + 12.0 * 3_600_000.0 + 793.0 * CHELEK_MS;
/// Molad of Tishrei of year 1 (BaHaRaD, Rambam 6:8) in Jerusalem mean local time (see special.ts).
const MOLAD_EPOCH_LOCAL_MS: f64 = (-1373427.0 - 719163.0) * DAY_MS - 876.0 * CHELEK_MS;
/// Jerusalem mean local time is UT + 35.2354 deg x 4 min.
const JERUSALEM_MEAN_OFFSET_MS: f64 = 35.2354 * 4.0 * MINUTE_MS;

/// Epoch ms (UTC) of the `n`th molad since BaHaRaD.
pub fn molad_ms(n: i64) -> f64 {
    MOLAD_EPOCH_LOCAL_MS + n as f64 * MOLAD_INTERVAL_MS - JERUSALEM_MEAN_OFFSET_MS
}

/// Index of the last molad at or before `ms` (epoch ms, UTC).
pub fn molad_index_at_or_before(ms: f64) -> i64 {
    let mut n = ((ms - molad_ms(0)) / MOLAD_INTERVAL_MS).floor() as i64;
    while molad_ms(n + 1) <= ms {
        n += 1;
    }
    while molad_ms(n) > ms {
        n -= 1;
    }
    n
}

fn to_ms(v: f64) -> Option<i64> {
    if v.is_nan() { None } else { Some(v.floor() as i64) }
}

/// Instants (epoch ms) of the `kind`'s zmanim on `date`. Kiddush levana: the molad is the last one before
/// the end of `date` (UTC), and its four instants may fall on other days.
pub fn special_zman_instants(
    place: &Coordinates,
    date: CivilDate,
    kind: SpecialKind,
) -> Result<BTreeMap<SpecialZmanName, Option<i64>>, Error> {
    use SpecialZmanName as S;
    let mut out = BTreeMap::new();
    if kind == SpecialKind::KiddushLevana {
        let m = molad_ms(molad_index_at_or_before(date.utc_midnight_ms() + DAY_MS));
        out.insert(S::KiddushLevanaStart3, to_ms(m + 3.0 * DAY_MS));
        out.insert(S::KiddushLevanaStart7, to_ms(m + 7.0 * DAY_MS));
        out.insert(S::KiddushLevanaEndHalf, to_ms(m + MOLAD_INTERVAL_MS / 2.0));
        out.insert(S::KiddushLevanaEnd15, to_ms(m + 15.0 * DAY_MS));
        return Ok(out);
    }
    let need: &[ZmanName] = if kind == SpecialKind::ErevPesach {
        &[ZmanName::Sunrise, ZmanName::Sunset, ZmanName::Alot, ZmanName::TzeitRt16]
    } else {
        &[ZmanName::Sunrise, ZmanName::Alot]
    };
    let z = zman_instants(place, date, need)?;
    let get = |n: ZmanName| z.get(&n).copied().flatten().map_or(f64::NAN, |v| v as f64);
    let (rise, set, alot, tzeit16) =
        (get(ZmanName::Sunrise), get(ZmanName::Sunset), get(ZmanName::Alot), get(ZmanName::TzeitRt16));
    let hour = |start: f64, end: f64, h: f64| start + (end - start) / 12.0 * h;
    if kind == SpecialKind::ErevPesach {
        out.insert(S::SofAchilatChametzMga, to_ms(hour(rise - 72.0 * MINUTE_MS, set + 72.0 * MINUTE_MS, 4.0)));
        out.insert(S::SofAchilatChametzMga16, to_ms(hour(alot, tzeit16, 4.0)));
        out.insert(S::SofAchilatChametzGra, to_ms(hour(rise, set, 4.0)));
        out.insert(S::SofBiurChametzMga, to_ms(hour(rise - 72.0 * MINUTE_MS, set + 72.0 * MINUTE_MS, 5.0)));
        out.insert(S::SofBiurChametzMga16, to_ms(hour(alot, tzeit16, 5.0)));
        out.insert(S::SofBiurChametzGra, to_ms(hour(rise, set, 5.0)));
    } else {
        out.insert(S::FastStart90, to_ms(rise - 90.0 * MINUTE_MS));
        out.insert(S::FastStart72, to_ms(rise - 72.0 * MINUTE_MS));
        out.insert(S::FastStart16, to_ms(alot));
    }
    Ok(out)
}

/// The `kind`'s zmanim printed HH:MM in the place's zone (`None` where none).
pub fn special_zmanim(
    place: &Coordinates,
    date: CivilDate,
    kind: SpecialKind,
) -> Result<BTreeMap<SpecialZmanName, Option<String>>, Error> {
    let mut out = BTreeMap::new();
    for (name, ms) in special_zman_instants(place, date, kind)? {
        let v = match ms {
            None => None,
            Some(ms) => Some(format_time(ms as f64, name.rounding(), &place.tzid)?),
        };
        out.insert(name, v);
    }
    Ok(out)
}
