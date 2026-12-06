//! Parity with the TypeScript library. The reference files hold its output (instants and printed times) for
//! listed places, coordinate grids, special days, search, geo and communities; `tests/fixtures/parity-gen.mjs`
//! writes them. By default `tests/fixtures/reference.json` is checked; set REFERENCE_JSON to a file or to a
//! folder of `*.json` files (the GitHub Actions workflow checks every place and a worldwide grid that way).
//!
//! Rule: every instant within 1 ms (libm last-bit differences between V8 and the platform's libm), and every
//! printed time identical, unless the instants themselves differ and straddle a minute boundary. A printed time
//! may also differ in the hour only, for the same instant, where the two sides' time-zone data releases disagree
//! on a zone's offset (e.g. Morocco's predicted Ramadan clock changes): that is not a calculation difference, so it
//! is counted and listed but fails the test only with PARITY_STRICT_CLOCK=1.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use kleikodesh_zmanim::*;
use serde_json::Value;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn reference_files() -> Vec<PathBuf> {
    let path = std::env::var("REFERENCE_JSON")
        .map(PathBuf::from)
        .unwrap_or_else(|_| root().join("tests/fixtures/reference.json"));
    if path.is_dir() {
        let mut v: Vec<_> = std::fs::read_dir(&path)
            .unwrap()
            .map(|e| e.unwrap().path())
            .filter(|p| p.extension().is_some_and(|e| e == "json"))
            .collect();
        v.sort();
        assert!(!v.is_empty(), "no reference files in {}", path.display());
        v
    } else {
        vec![path]
    }
}

fn load(p: &Path) -> Value {
    serde_json::from_slice(&std::fs::read(p).unwrap()).unwrap()
}

fn assets() -> Assets {
    Assets::from_dir(root().join("../assets"))
}

fn date_of(v: &Value) -> CivilDate {
    CivilDate::new(
        v["year"].as_i64().unwrap() as i32,
        v["month"].as_u64().unwrap() as u32,
        v["day"].as_u64().unwrap() as u32,
    )
}

fn nums(v: &Value) -> Option<Vec<f64>> {
    v.as_array().map(|a| a.iter().map(|x| x.as_f64().unwrap_or(f64::NAN)).collect())
}

#[derive(Default)]
struct Stats {
    values: usize,
    cases: usize,
    max_ms: i64,
    off_by_one_ms: usize,
    clock_only: Vec<String>,
}

/// Same minute, different hour: a zone offset difference, not a calculation one.
fn clock_only(got: Option<&str>, want: Option<&str>) -> bool {
    match (got, want) {
        (Some(g), Some(w)) => g.len() == 5 && w.len() == 5 && g[2..] == w[2..] && g[..2] != w[..2],
        _ => false,
    }
}

/// Compares one case: all 120 zmanim, printed times, and the special-day zmanim.
fn check_case(label: &str, place: &Coordinates, c: &Value, stats: &mut Stats) {
    let date = date_of(&c["date"]);
    let inst = zman_instants(place, date, ZmanName::ALL).unwrap();
    let strings = compute_zmanim(place, date, ZmanName::ALL).unwrap();
    for (name, ms) in &inst {
        let w = &c["instants"][name.as_str()];
        let d = match (ms, w.as_i64()) {
            (None, None) => {
                assert!(w.is_null(), "{label} {date:?} {name}: got null, want {w}");
                0
            }
            (Some(a), Some(b)) => (a - b).abs(),
            _ => panic!("{label} {date:?} {name}: got {ms:?}, want {w}"),
        };
        assert!(d <= 1, "{label} {date:?} {name}: {ms:?} vs {w} ({d} ms)");
        stats.max_ms = stats.max_ms.max(d);
        stats.off_by_one_ms += (d == 1) as usize;
        let want = c["strings"][name.as_str()].as_str();
        let got = strings[name].as_deref();
        if got != want && d == 0 && clock_only(got, want) {
            stats.clock_only.push(format!("{label} {date:?} {name} [{}]: {got:?} vs {want:?}", place.tzid));
        }
        assert!(
            got == want || d == 1 || clock_only(got, want),
            "{label} {date:?} {name}: printed {:?}, want {want:?}",
            strings[name]
        );
        stats.values += 1;
    }
    if let Some(special) = c["special"].as_object() {
        for kind in [SpecialKind::ErevPesach, SpecialKind::FastDay, SpecialKind::KiddushLevana] {
            for (name, s) in special_zmanim(place, date, kind).unwrap() {
                let want = special[name.as_str()].as_str();
                if s.as_deref() != want && clock_only(s.as_deref(), want) {
                    stats.clock_only.push(format!(
                        "{label} {date:?} {} [{}]: {s:?} vs {want:?}",
                        name.as_str(),
                        place.tzid
                    ));
                    continue;
                }
                assert_eq!(s.as_deref(), want, "{label} {date:?} {}", name.as_str());
                stats.values += 1;
            }
        }
    }
    stats.cases += 1;
}

#[test]
fn zmanim_match_typescript() {
    let a = assets();
    let atm = a.get_atmospheres().unwrap();
    let mut stats = Stats::default();
    let mut tzdata = std::collections::BTreeSet::new();
    for file in reference_files() {
        let r = load(&file);
        let f = file.file_name().unwrap().to_string_lossy().to_string();
        if let Some(v) = r["tzdata"].as_str() {
            tzdata.insert(v.to_string());
        }
        for c in r["cases"].as_array().into_iter().flatten() {
            let id = c["id"].as_u64().unwrap() as u32;
            let mut p = a.get_place(id).unwrap();
            p.coordinates.terrain_horizon = a.get_terrain_horizon(id);
            p.coordinates.atmospheres = Some(atm.clone());
            check_case(&format!("{f} place {id}"), &p, c, &mut stats);
        }
        for c in r["bareCases"].as_array().into_iter().flatten() {
            let p = &c["place"];
            let mut coords =
                Coordinates::new(p["lat"].as_f64().unwrap(), p["lng"].as_f64().unwrap(), p["tzid"].as_str().unwrap());
            coords.elevation = p["elevation"].as_f64().unwrap_or(0.0);
            coords.raw_offset_minutes = p["rawOffsetMinutes"].as_i64().map(|v| v as i32);
            coords.monthly_temperature_c = match &p["monthlyTemperatureC"] {
                Value::String(_) => Some(MonthlyTemperatures::Standard),
                Value::Null => None,
                v => Some(MonthlyTemperatures::Values(nums(v).unwrap())),
            };
            coords.monthly_sunrise_temperature_c = nums(&p["monthlySunriseTemperatureC"]);
            coords.monthly_sunset_temperature_c = nums(&p["monthlySunsetTemperatureC"]);
            coords.monthly_min_temperature_c = nums(&p["monthlyMinTemperatureC"]);
            coords.monthly_max_temperature_c = nums(&p["monthlyMaxTemperatureC"]);
            if p["atmospheres"].as_bool() == Some(true) {
                coords.atmospheres = Some(Arc::clone(&atm));
            }
            check_case(&format!("{f} ({}, {})", coords.lat, coords.lng), &coords, c, &mut stats);
        }
    }
    eprintln!(
        "parity: {} cases, {} values; max instant difference {} ms ({} values off by 1 ms); {} clock-only differences (JS tz data {:?})",
        stats.cases,
        stats.values,
        stats.max_ms,
        stats.off_by_one_ms,
        stats.clock_only.len(),
        tzdata
    );
    for line in stats.clock_only.iter().take(50) {
        eprintln!("clock-only (tz data): {line}");
    }
    if std::env::var("PARITY_STRICT_CLOCK").is_ok_and(|v| v == "1") {
        assert!(stats.clock_only.is_empty(), "{} clock-only differences", stats.clock_only.len());
    }
}

#[test]
fn search_geo_and_communities_match_typescript() {
    let a = assets();
    for file in reference_files() {
        let r = load(&file);
        let Some(m) = r.get("misc") else { continue };
        for s in m["search"].as_array().unwrap() {
            let lang = if s["lang"] == "he" { Lang::He } else { Lang::En };
            let want: Vec<(u32, String)> = s["hits"]
                .as_array()
                .unwrap()
                .iter()
                .map(|h| (h["id"].as_u64().unwrap() as u32, h["name"].as_str().unwrap().to_string()))
                .collect();
            let q = s["q"].as_str().unwrap();
            assert_eq!(a.search_places(q, lang, s["limit"].as_u64().unwrap() as usize).unwrap(), want, "search {q:?}");
        }
        for n in m["nearest"].as_array().unwrap() {
            let (lat, lng) = (n["lat"].as_f64().unwrap(), n["lng"].as_f64().unwrap());
            assert_eq!(a.nearest_place_id(lat, lng).unwrap() as u64, n["id"].as_u64().unwrap(), "nearest {lat} {lng}");
        }
        for (lang, key) in [(Lang::En, "en"), (Lang::He, "he")] {
            let want: Vec<(String, String)> = m["communities"][key]
                .as_array()
                .unwrap()
                .iter()
                .map(|c| (c["id"].as_str().unwrap().to_string(), c["name"].as_str().unwrap().to_string()))
                .collect();
            assert_eq!(a.list_communities(lang).unwrap(), want);
        }
        for (id, want) in m["primary"].as_object().unwrap() {
            let community = if id.is_empty() { None } else { Some(id.as_str()) };
            let got = serde_json::to_value(a.primary_zmanim(community, Some(1)).unwrap()).unwrap();
            let want: BTreeMap<String, String> = serde_json::from_value(want.clone()).unwrap();
            let got: BTreeMap<String, String> = serde_json::from_value(got).unwrap();
            assert_eq!(got, want, "primary {id}");
        }
        if let Some(shown) = m.get("shown") {
            for (name, group) in shown["groups"].as_object().unwrap() {
                assert_eq!(opinion_group(name), group.as_str().unwrap(), "opinion group {name}");
            }
            let defaults: Vec<&str> = DEFAULT_SHOWN.iter().map(|n| n.as_str()).collect();
            let want: Vec<&str> = shown["defaults"].as_array().unwrap().iter().map(|v| v.as_str().unwrap()).collect();
            assert_eq!(defaults, want);
            for s in shown["byCommunity"].as_array().unwrap() {
                let choice = match &s["community"] {
                    Value::Null => CommunityChoice::General,
                    Value::String(c) if c == "*" => CommunityChoice::Default,
                    Value::String(c) => CommunityChoice::Id(c),
                    v => panic!("bad community {v}"),
                };
                let id = s["id"].as_u64().unwrap() as u32;
                let got: Vec<&str> =
                    a.default_shown_zmanim(choice, Some(id)).unwrap().iter().map(|n| n.as_str()).collect();
                let want: Vec<&str> = s["lines"].as_array().unwrap().iter().map(|v| v.as_str().unwrap()).collect();
                assert_eq!(got, want, "shown lines for {choice:?} at {id}");
            }
        }
        let geo = a.list_place_geo().unwrap();
        for p in m["places"].as_array().unwrap() {
            let id = p["id"].as_u64().unwrap() as u32;
            assert_eq!(geo.country_of(id), p["country"].as_str().unwrap(), "country {id}");
            assert_eq!(geo.city_of(id) as u64, p["city"].as_u64().unwrap(), "city {id}");
            assert_eq!(a.default_candles_for(id).unwrap().as_str(), p["candles"].as_str().unwrap(), "candles {id}");
            assert_eq!(a.default_community_for(id).unwrap().as_deref(), p["community"].as_str(), "community {id}");
            let place = a.get_place(id).unwrap();
            assert_eq!(place.lat, p["lat"].as_f64().unwrap());
            assert_eq!(place.lng, p["lng"].as_f64().unwrap());
            assert_eq!(place.elevation, p["elevation"].as_f64().unwrap());
            assert_eq!(place.tzid, p["tzid"].as_str().unwrap());
            assert_eq!(place.raw_offset_minutes.map(|v| v as i64), p["raw"].as_i64());
        }
    }
}
