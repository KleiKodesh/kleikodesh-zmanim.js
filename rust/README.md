# kleikodesh-zmanim (Rust)

A Rust port of the TypeScript library in this repository (`../src`). Same algorithms, same asset files
(`../assets`), same results: the parity test compares every zman for many places and dates against the
TypeScript output, to the millisecond and to the printed minute.

> **Warning:** developed with AI. All times are approximations only, not a halachic authority. Check a
> reliable luach and consult a rav. Provided as is, no warranty.

## Use

```rust
use kleikodesh_zmanim::{Assets, CivilDate, ZmanName};

let assets = Assets::bundled();          // the asset files embedded in the crate
let place = assets.get_place(1)?;        // 1 = Jerusalem
let times = assets.zmanim(&place, CivilDate::new(2026, 12, 6), &[ZmanName::Sunrise, ZmanName::SofShmaGra])?;
for (name, time) in times {
    println!("{name}: {}", time.as_deref().unwrap_or("--"));
}
```

The asset files (place list, names, climate, model atmospheres, terrain horizons: about 1.3 MB) are embedded by
the `bundled` feature, on by default, so nothing needs to ship beside your program. To read them from elsewhere
instead (newer data, a smaller binary), turn the feature off (`default-features = false`) and use
`Assets::from_dir(path)` or `Assets::with_loader(..)`.

Bare coordinates work too (`Coordinates::new(lat, lng, tzid)`, then `compute_zmanim` / `zman_instants`); the
horizon lines need `monthly_temperature_c` (12 values or `MonthlyTemperatures::Standard`).

## Mapping from the TypeScript API

| TypeScript | Rust |
| --- | --- |
| `configure({ loader, baseUrl })` | `Assets::bundled()` (embedded), or `Assets::with_loader(..)` / `Assets::from_dir(..)` (caches live in the `Assets` value) |
| `configure({ empiricalInversionCorrection })` | `set_empirical_inversion_correction(bool)` |
| `zmanim(id \| place, date, which)` (async) | `assets.zmanim_by_id(..)` / `assets.zmanim(&place, ..)` (sync) |
| `getPlace`, `searchPlaces`, `listPlaces`, `nearestPlaceId`, `placeCount` | `Assets` methods of the same names in snake_case |
| `computeZmanim`, `zmanInstants` | `compute_zmanim`, `zman_instants` |
| `'sofShmaGra'` string names | `ZmanName::SofShmaGra` (`as_str()` / `FromStr` give the strings) |
| `Partial<Record<ZmanName, string \| null>>` | `BTreeMap<ZmanName, Option<String>>`, in the order of the day |
| instants as `bigint` epoch ns (ms precision) | `i64` epoch ms |
| `specialZmanim`, `specialZmanInstants` | same, with `SpecialKind` / `SpecialZmanName` enums |
| `listPlaceGeo`, `placeTree` | `assets.list_place_geo()`, `assets.place_tree(lang)` |
| `listCommunities`, `primaryZmanim`, ... | `Assets` methods |
| `DEFAULT_SHOWN`, `presetLines`, `opinionGroup`, `defaultShownZmanim` | `DEFAULT_SHOWN`, `preset_lines`, `opinion_group`, `assets.default_shown_zmanim(CommunityChoice::Default, Some(id))` |
| `spa`, `spaDay`, `spaEvent`, ... | `kleikodesh_zmanim::spa::*` |

Differences: `place_tree` has no `Intl`, so countries are named by their ISO codes unless you pass a naming
function (`place_tree_with`), and names are sorted by an accent- and case-insensitive comparison rather than
`Intl.Collator`. Time zones come from `jiff`: the system's IANA database where there is one (Linux, macOS), else the copy bundled in the binary (Windows). Printed clock times follow whichever tz data release that is, just as the TypeScript library's follow the JavaScript runtime's.

## Tests

```bash
cargo test
```

`tests/fixtures/reference.json` is the TypeScript library's output, made by `tests/fixtures/reference.mjs`
(see the usage line at its top). Regenerate it after changing either implementation.

## Packaging

In the repository the build embeds `../assets`. A packaged crate must carry its own copy, in `rust/assets`
(git-ignored); the build uses that copy when present:

```bash
cp -r ../assets assets && cargo package && rm -r assets
```
