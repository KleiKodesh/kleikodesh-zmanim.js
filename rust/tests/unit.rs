//! Ports of the TypeScript library's unit tests (test/*.test.ts) that check published values.

use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use kleikodesh_zmanim::refraction::{horizon_refraction_arcmin, standard_pressure, standard_temperature};
use kleikodesh_zmanim::spa::*;
use kleikodesh_zmanim::special::{MOLAD_INTERVAL_MS, molad_index_at_or_before, molad_ms};
use kleikodesh_zmanim::*;

fn close(a: f64, b: f64, digits: i32) -> bool {
    (a - b).abs() < 10f64.powi(-digits) / 2.0
}

// ---- spa.test.ts: Reda & Andreas, NREL/TP-560-34302, Tables A4.1 and A5.1

#[test]
fn table_a41_julian_days() {
    for (y, m, d, h, jd) in [
        (2000, 1, 1, 12.0, 2451545.0),
        (1999, 1, 1, 0.0, 2451179.5),
        (1987, 1, 27, 0.0, 2446822.5),
        (1987, 6, 19, 12.0, 2446966.0),
        (1988, 1, 27, 0.0, 2447187.5),
        (1988, 6, 19, 12.0, 2447332.0),
        (1900, 1, 1, 0.0, 2415020.5),
        (1600, 1, 1, 0.0, 2305447.5),
        (1600, 12, 31, 0.0, 2305812.5),
    ] {
        assert!(close(julian_day(y, m, d, h, 0.0, 0.0, 0.0), jd, 9), "{y}-{m}-{d}");
    }
}

#[test]
fn table_a51_example() {
    let mut i = SpaInput::new(julian_day(2003, 10, 17, 12.0, 30.0, 30.0, -7.0), 39.742476, -105.1786);
    i.delta_t = Some(67.0);
    i.elevation = 1830.14;
    i.pressure = 820.0;
    i.temperature = 11.0;
    i.slope = 30.0;
    i.azimuth_rotation = -10.0;
    let r = spa(&i);
    let g = r.geo;
    assert!(close(g.jd, 2452930.312847, 6));
    assert!(close(g.l, 24.0182616917, 10));
    assert!(close(g.b, -0.0001011219, 10));
    assert!(close(g.r, 0.9965422974, 10));
    assert!(close(g.theta, 204.0182616917, 10));
    assert!(close(g.beta, 0.0001011219, 10));
    assert!(close(g.d_psi, -0.00399840, 8));
    assert!(close(g.d_eps, 0.00166657, 8));
    assert!(close(g.eps, 23.440465, 6));
    assert!(close(g.lambda, 204.0085519281, 10));
    assert!(close(g.alpha, 202.22741, 5));
    assert!(close(g.delta, -9.31434, 5));
    assert!((r.h - 11.105900).abs() < 5e-6);
    assert!(close(r.alpha_prime, 202.22704, 5));
    assert!(close(r.delta_prime, -9.316179, 6));
    assert!((r.h_prime - 11.10629).abs() < 3e-5);
    assert!(close(r.zenith, 50.11162, 5));
    assert!(close(r.azimuth, 194.34024, 5));
    assert!(close(r.azimuth_astro, 14.34024, 5));
    assert!(close(r.incidence, 25.18700, 5));
    assert!(close(sun_mean_longitude(g.jme), 205.8971722516, 9));
    assert!((r.eot - 14.641503).abs() < 1e-5);

    let day = spa_day(2003, 10, 17, Some(67.0));
    let t = spa_sun_times(&day, 39.742476, -105.1786);
    let sec = |f: f64| f * 86400.0;
    assert!((sec(t.transit) - (18.0 * 3600.0 + 46.0 * 60.0 + 4.97)).abs() < 0.015);
    assert!((sec(t.sunrise) - (13.0 * 3600.0 + 12.0 * 60.0 + 43.46)).abs() < 0.015);
    assert!((sec(t.sunset) - (20.0 * 60.0 + 19.19)).abs() < 0.015);
}

#[test]
fn polar_night_is_nan() {
    assert!(
        spa_event(&spa_day(2025, 12, 21, None), 80.0, 0.0, SUNRISE_SUNSET_H0, SunEvent::Rise, Default::default())
            .is_nan()
    );
}

// ---- deltat.test.ts

#[test]
fn default_delta_t_table_and_polynomial() {
    assert!(close(default_delta_t(2020.0), 69.36, 2));
    assert!(close(default_delta_t(2016.5), (68.10 + 68.59) / 2.0, 2));
    assert!((default_delta_t(2026.9) - 69.2).abs() < 0.3);
    assert_eq!(default_delta_t(1990.0), polynomial_delta_t(1990.0));
    assert!((default_delta_t(2028.0001) - default_delta_t(2028.0)).abs() < 0.01);
    assert_eq!(default_delta_t(2200.0), polynomial_delta_t(2200.0));
}

// ---- equinoxdepression.test.ts

#[test]
fn equinox_depressions() {
    let r = std::f64::consts::PI / 180.0;
    let alt = |h: f64| (JERUSALEM_LAT * r).cos().mul_add((h * r).cos(), 0.0).asin() / r;
    let by_search = |minutes: f64| {
        let (mut lo, mut hi) = (0.0, 180.0);
        for _ in 0..100 {
            let m = (lo + hi) / 2.0;
            if alt(m) > -0.833333333 { lo = m } else { hi = m }
        }
        -alt(lo + minutes / 4.0)
    };
    for (n, want) in [(72.0, 16.0503), (90.0, 19.7978), (13.5, 3.7011), (18.0, 4.6565), (-18.0, -2.9919)] {
        let d = equinox_depression(n, JERUSALEM_LAT);
        assert!(close(d, by_search(n), 9), "{n}");
        assert!(close(d, want, 3), "{n}");
    }
}

// ---- refraction.test.ts

#[test]
fn refraction_model() {
    assert!(close(standard_pressure(0.0), 1013.25, 2));
    assert!(close(standard_pressure(1000.0), 898.7, 0));
    assert!(close(standard_pressure(2240.0), 772.0, 0));
    assert!(close(standard_temperature(1000.0), 8.5, 5));
    let r = horizon_refraction_arcmin(1010.0, 10.0, 0.0);
    assert!(r > 33.5 && r < 35.5);
    assert!(horizon_refraction_arcmin(800.0, 10.0, 0.0) < r);
    assert!(horizon_refraction_arcmin(1010.0, -20.0, 0.0) > r);
}

// ---- special.test.ts

fn jlm() -> Coordinates {
    let mut c = Coordinates::new(31.778, 35.2354, "Asia/Jerusalem");
    c.monthly_temperature_c = Some(MonthlyTemperatures::Standard);
    c
}

#[test]
fn molad_matches_published_values() {
    assert!((MOLAD_INTERVAL_MS - ((29.0 * 24.0 + 12.0) * 1080.0 + 793.0) / 1080.0 * 3_600_000.0).abs() < 1e-3);
    let jmt = 35.2354 * 4.0 * 60_000.0;
    let local = |n: i64| -> String {
        let ms = (molad_ms(n) + jmt).round() as i64;
        jiff::Timestamp::from_millisecond(ms).unwrap().strftime("%Y-%m-%dT%H:%M:%S%.3fZ").to_string()
    };
    let utc = |y: i32, m: u32, d: u32| CivilDate::new(y, m, d).utc_midnight_ms();
    // Tishrei 5786: Monday 22 Sep 2025 12:10 and 7 chalakim; Tishrei 5787: Friday 11 Sep 2026 20:59 and 1 chelek.
    assert_eq!(local(molad_index_at_or_before(utc(2025, 9, 30))), "2025-09-22T12:10:23.333Z");
    assert_eq!(local(molad_index_at_or_before(utc(2026, 9, 20))), "2026-09-11T20:59:03.333Z");
}

#[test]
fn erev_pesach_and_fast_day() {
    let p = jlm();
    let date = CivilDate::new(2026, 4, 1);
    let s = special_zman_instants(&p, date, SpecialKind::ErevPesach).unwrap();
    let z = zman_instants(&p, date, &[ZmanName::SofTfillaGra, ZmanName::SofTfillaMga, ZmanName::Chatzot]).unwrap();
    let g = |n| z[&n].unwrap();
    let sp = |n| s[&n].unwrap();
    assert!((sp(SpecialZmanName::SofAchilatChametzGra) - g(ZmanName::SofTfillaGra)).abs() < 2);
    assert!(sp(SpecialZmanName::SofAchilatChametzMga) - g(ZmanName::SofTfillaMga) < 2);
    assert!(sp(SpecialZmanName::SofBiurChametzMga) < sp(SpecialZmanName::SofBiurChametzGra));
    assert!(sp(SpecialZmanName::SofBiurChametzGra) < g(ZmanName::Chatzot));

    let date = CivilDate::new(2026, 7, 2);
    let s = special_zman_instants(&p, date, SpecialKind::FastDay).unwrap();
    assert_eq!(s[&SpecialZmanName::FastStart16], zman_instants(&p, date, &[ZmanName::Alot]).unwrap()[&ZmanName::Alot]);
    assert_eq!(s[&SpecialZmanName::FastStart72].unwrap() - s[&SpecialZmanName::FastStart90].unwrap(), 18 * 60_000);
}

// ---- errors and lazy loading (loading.test.ts)

#[test]
fn bare_coordinates_need_temperatures_for_horizon_lines() {
    let c = Coordinates::new(31.778, 35.2354, "Asia/Jerusalem");
    assert!(matches!(
        zman_instants(&c, CivilDate::new(2026, 1, 1), &[ZmanName::Sunrise]),
        Err(Error::MissingTemperatures(ZmanName::Sunrise))
    ));
    // Degree lines need no climate.
    assert!(zman_instants(&c, CivilDate::new(2026, 1, 1), &[ZmanName::Alot, ZmanName::Tzeit]).is_ok());
    assert_eq!("sofShmaGra".parse::<ZmanName>().unwrap(), ZmanName::SofShmaGra);
    assert!("nope".parse::<ZmanName>().is_err());
    assert_eq!(ZmanName::ALL.len(), 120);
}

#[test]
fn assets_load_lazily_and_once() {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../assets");
    let reads = Arc::new(Mutex::new(Vec::<String>::new()));
    let log = reads.clone();
    let a = Assets::with_loader(Box::new(move |f| {
        log.lock().unwrap().push(f.to_string());
        std::fs::read(dir.join(f))
    }));
    assert!(reads.lock().unwrap().is_empty());
    let en = a.list_places(Lang::En).unwrap();
    assert_eq!(en[1], "Jerusalem");
    assert_eq!(en.len(), 1939);
    a.list_places(Lang::En).unwrap();
    assert_eq!(*reads.lock().unwrap(), ["names-en.txt"]);
    assert_eq!(a.search_places("jerus", Lang::En, 50).unwrap()[0], (1, "Jerusalem".to_string()));

    reads.lock().unwrap().clear();
    let place = a.get_place(1).unwrap();
    assert_eq!(
        (place.lat, place.lng, place.elevation, place.tzid.as_str()),
        (31.76904, 35.21633, 786.0, "Asia/Jerusalem")
    );
    for id in 1..=1938 {
        a.get_place(id).unwrap();
    }
    a.zmanim_by_id(42, CivilDate::new(2026, 1, 1), &[ZmanName::Sunrise]).unwrap();
    let mut r = reads.lock().unwrap().clone();
    r.sort();
    assert_eq!(r, ["atmosphere.bin", "climate-sunevent.bin", "climate.bin", "places.bin", "tz.json"]);
    assert!(matches!(a.get_place(1939), Err(Error::NoPlace(1939))));
    assert!(matches!(a.get_place(0), Err(Error::NoPlace(0))));
}

#[test]
fn midnight_prints_as_24() {
    // 2026-01-01 22:05 UTC is 00:05 in Jerusalem: the TypeScript library's 'h24' clock prints 24:05.
    let ms = CivilDate::new(2026, 1, 1).utc_midnight_ms() + 22.0 * 3_600_000.0 + 5.0 * 60_000.0;
    assert_eq!(format_time(ms, Rounding::Down, "Asia/Jerusalem").unwrap(), "24:05");
}

#[cfg(feature = "bundled")]
#[test]
fn bundled_assets_are_the_files_on_disk() {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../assets");
    let bundled = Assets::bundled();
    let mut n = 0;
    for e in std::fs::read_dir(&dir).unwrap() {
        let p = e.unwrap().path();
        let name = p.file_name().unwrap().to_str().unwrap();
        assert_eq!(bundled.read(name).unwrap(), std::fs::read(&p).unwrap(), "{name}");
        n += 1;
    }
    assert!(n >= 40, "only {n} asset files");
    assert!(bundled.read("nope.bin").is_err());
    let disk = Assets::from_dir(&dir);
    let date = CivilDate::new(2026, 12, 6);
    for id in [1, 42, 1938] {
        assert_eq!(
            bundled.zmanim_by_id(id, date, ZmanName::ALL).unwrap(),
            disk.zmanim_by_id(id, date, ZmanName::ALL).unwrap()
        );
    }
}
