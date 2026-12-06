//! The place list and the other asset files (port of `src/places.ts`), loaded lazily, each at most once.
//!
//! The TypeScript library keeps its caches in module globals and reconfigures them with `configure()`;
//! here an [`Assets`] value owns the loader and the caches (make a new one to "reconfigure").

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use unicode_normalization::UnicodeNormalization;

use crate::Error;
use crate::horizon::{AtmosphereTable, parse_atmospheres};
use crate::zmanim::{CivilDate, Coordinates, MonthlyTemperatures, NO_TERRAIN, TERRAIN_BINS, ZmanName, compute_zmanim};

/// Place-name language.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Lang {
    He,
    En,
}

impl Lang {
    pub fn as_str(self) -> &'static str {
        match self {
            Lang::He => "he",
            Lang::En => "en",
        }
    }
}

/// Reads one asset file (e.g. `"places.bin"`) and returns its bytes.
pub type AssetLoader = Box<dyn Fn(&str) -> std::io::Result<Vec<u8>> + Send + Sync>;

/// A listed place: its id and everything the calculation needs (see [`Coordinates`]).
#[derive(Debug, Clone)]
pub struct Place {
    pub id: u32,
    pub coordinates: Coordinates,
}

impl std::ops::Deref for Place {
    type Target = Coordinates;
    fn deref(&self) -> &Coordinates {
        &self.coordinates
    }
}

/// Bytes per record in places.bin: lat int32, lng int32 (degrees x 1e5), elevation int16, tz index uint8.
pub const RECORD_SIZE: usize = 11;
const SCALE: f64 = 1e5;
/// Bytes per record in climate.bin: 12 monthly mean temperatures, int8 C; -128 = unknown.
pub const CLIMATE_RECORD_SIZE: usize = 12;
/// Bytes per record in climate-minmax.bin: 12 monthly mean daily minima then 12 maxima, int8 C.
pub const CLIMATE_MINMAX_RECORD_SIZE: usize = 24;
/// Bytes per record in climate-sunevent.bin: 12 monthly means at sunrise then 12 at sunset, int8 half degrees C.
pub const CLIMATE_SUNEVENT_RECORD_SIZE: usize = 24;
/// Places per horizon chunk file (assets/horizon-NN.bin, NN = id / HORIZON_CHUNK).
pub const HORIZON_CHUNK: u32 = 64;
const NO_TEMPERATURE: i8 = -128;
const PLACE_CACHE_SIZE: usize = 16;

#[derive(Debug, serde::Deserialize)]
struct Zones {
    ids: Vec<String>,
    #[serde(rename = "rawOffsetMinutes")]
    raw_offset_minutes: Vec<i32>,
}

/// Lazily loaded, cached asset tables. Cheap to share by reference across threads.
pub struct Assets {
    loader: AssetLoader,
    names: Mutex<HashMap<Lang, Arc<Vec<String>>>>,
    folded: Mutex<HashMap<Lang, Arc<Vec<String>>>>,
    places: Mutex<Option<Arc<Vec<u8>>>>,
    zones: Mutex<Option<Arc<Zones>>>,
    climate: Mutex<Option<Arc<Vec<u8>>>>,
    climate_min_max: Mutex<Option<Option<Arc<Vec<u8>>>>>,
    climate_sun_event: Mutex<Option<Option<Arc<Vec<u8>>>>>,
    horizon: Mutex<HashMap<u32, Option<Arc<Vec<u8>>>>>,
    atmospheres: Mutex<Option<Arc<AtmosphereTable>>>,
    place_cache: Mutex<Vec<Place>>,
    pub(crate) geo: Mutex<Option<Arc<crate::geo::PlaceGeo>>>,
    pub(crate) communities: Mutex<Option<Arc<crate::communities::CommunityData>>>,
}

/// Runs `load` once and caches its value; a failed load is not cached (it is retried next time).
fn cached<T: Clone>(slot: &Mutex<Option<T>>, load: impl FnOnce() -> Result<T, Error>) -> Result<T, Error> {
    let mut s = slot.lock().unwrap();
    if let Some(v) = s.as_ref() {
        return Ok(v.clone());
    }
    let v = load()?;
    *s = Some(v.clone());
    Ok(v)
}

fn i32_at(b: &[u8], o: usize) -> i32 {
    i32::from_le_bytes(b[o..o + 4].try_into().unwrap())
}

impl Assets {
    /// Assets read from a directory (the repository's `assets/`).
    pub fn from_dir(dir: impl Into<PathBuf>) -> Self {
        let dir = dir.into();
        Self::with_loader(Box::new(move |file| std::fs::read(dir.join(file))))
    }

    /// The asset files embedded in the crate (feature `bundled`, on by default): no assets folder needed.
    /// One shared instance, so each file is parsed once per process.
    #[cfg(feature = "bundled")]
    pub fn bundled() -> &'static Assets {
        static BUNDLED: std::sync::OnceLock<Assets> = std::sync::OnceLock::new();
        BUNDLED.get_or_init(|| {
            Self::with_loader(Box::new(|file| {
                crate::bundled::FILES
                    .iter()
                    .find(|(name, _)| *name == file)
                    .map(|(_, bytes)| bytes.to_vec())
                    .ok_or_else(|| {
                        std::io::Error::new(std::io::ErrorKind::NotFound, format!("{file} is not an embedded asset"))
                    })
            }))
        })
    }

    /// Assets read through a loader of your own (network, embedded bytes, ...).
    pub fn with_loader(loader: AssetLoader) -> Self {
        Assets {
            loader,
            names: Mutex::default(),
            folded: Mutex::default(),
            places: Mutex::default(),
            zones: Mutex::default(),
            climate: Mutex::default(),
            climate_min_max: Mutex::default(),
            climate_sun_event: Mutex::default(),
            horizon: Mutex::default(),
            atmospheres: Mutex::default(),
            place_cache: Mutex::default(),
            geo: Mutex::default(),
            communities: Mutex::default(),
        }
    }

    /// Reads one asset file through the loader (uncached).
    pub fn read(&self, file: &str) -> Result<Vec<u8>, Error> {
        (self.loader)(file).map_err(|source| Error::Asset { file: file.to_string(), source })
    }

    fn read_arc(&self, file: &str) -> Result<Arc<Vec<u8>>, Error> {
        self.read(file).map(Arc::new)
    }

    fn text(&self, file: &str) -> Result<String, Error> {
        String::from_utf8(self.read(file)?).map_err(|_| Error::BadAsset(file.to_string()))
    }

    fn table(&self) -> Result<Arc<Vec<u8>>, Error> {
        cached(&self.places, || self.read_arc("places.bin"))
    }

    fn zones(&self) -> Result<Arc<Zones>, Error> {
        cached(&self.zones, || {
            serde_json::from_str(&self.text("tz.json")?).map(Arc::new).map_err(|_| Error::BadAsset("tz.json".into()))
        })
    }

    fn climate_table(&self) -> Result<Arc<Vec<u8>>, Error> {
        cached(&self.climate, || self.read_arc("climate.bin"))
    }

    /// Optional asset: `None` (cached) when it cannot be loaded.
    fn optional(&self, slot: &Mutex<Option<Option<Arc<Vec<u8>>>>>, file: &str) -> Option<Arc<Vec<u8>>> {
        cached(slot, || Ok(self.read_arc(file).ok())).unwrap_or(None)
    }

    /// A place's terrain horizon (TERRAIN_BINS values, hundredths of a degree), or `None` for a place without
    /// one. Loads only that place's chunk.
    pub fn get_terrain_horizon(&self, id: u32) -> Option<Arc<[i16]>> {
        if id < 1 {
            return None;
        }
        let c = id / HORIZON_CHUNK;
        let chunk = {
            let mut h = self.horizon.lock().unwrap();
            h.entry(c).or_insert_with(|| self.read_arc(&format!("horizon-{c:02}.bin")).ok()).clone()
        }?;
        let o = (id % HORIZON_CHUNK) as usize * TERRAIN_BINS * 2;
        if o + TERRAIN_BINS * 2 > chunk.len() {
            return None;
        }
        let row: Vec<i16> =
            chunk[o..o + TERRAIN_BINS * 2].as_chunks::<2>().0.iter().map(|b| i16::from_le_bytes(*b)).collect();
        if row.iter().all(|&v| v == NO_TERRAIN) { None } else { Some(row.into()) }
    }

    /// A place's 12 monthly mean temperatures (C; NaN where unknown).
    pub fn get_monthly_temperatures(&self, id: u32) -> Result<Vec<f64>, Error> {
        let t = self.climate_table()?;
        Ok(record(&t, id as usize * CLIMATE_RECORD_SIZE, CLIMATE_RECORD_SIZE, 1.0)
            .unwrap_or_else(|| vec![f64::NAN; 12]))
    }

    /// A place's 12 monthly means of the daily minimum and maximum temperature (C; NaN where unknown).
    pub fn get_monthly_min_max_temperatures(&self, id: u32) -> (Vec<f64>, Vec<f64>) {
        let t = self.optional(&self.climate_min_max, "climate-minmax.bin");
        split24(t.and_then(|t| record(&t, id as usize * CLIMATE_MINMAX_RECORD_SIZE, CLIMATE_MINMAX_RECORD_SIZE, 1.0)))
    }

    /// A place's 12 monthly mean temperatures at sunrise and at sunset (C, half-degree steps; NaN where unknown).
    pub fn get_monthly_sun_event_temperatures(&self, id: u32) -> (Vec<f64>, Vec<f64>) {
        let t = self.optional(&self.climate_sun_event, "climate-sunevent.bin");
        split24(
            t.and_then(|t| record(&t, id as usize * CLIMATE_SUNEVENT_RECORD_SIZE, CLIMATE_SUNEVENT_RECORD_SIZE, 0.5)),
        )
    }

    /// The model atmospheres for ray-traced horizon refraction (atmosphere.bin), loaded once.
    pub fn get_atmospheres(&self) -> Result<Arc<AtmosphereTable>, Error> {
        cached(&self.atmospheres, || {
            parse_atmospheres(&self.read("atmosphere.bin")?)
                .map(Arc::new)
                .ok_or_else(|| Error::BadAsset("atmosphere.bin".into()))
        })
    }

    /// Every place name in `lang`; the index is the place id (index 0 is empty).
    pub fn list_places(&self, lang: Lang) -> Result<Arc<Vec<String>>, Error> {
        if let Some(l) = self.names.lock().unwrap().get(&lang) {
            return Ok(l.clone());
        }
        let file = format!("names-{}.txt", lang.as_str());
        let t = self.text(&file)?;
        let t = t.strip_suffix('\n').map(|s| s.strip_suffix('\r').unwrap_or(s)).unwrap_or(&t);
        let list: Arc<Vec<String>> =
            Arc::new(t.split('\n').map(|l| l.strip_suffix('\r').unwrap_or(l).to_string()).collect());
        self.names.lock().unwrap().insert(lang, list.clone());
        Ok(list)
    }

    fn folded_names(&self, lang: Lang) -> Result<Arc<Vec<String>>, Error> {
        if let Some(l) = self.folded.lock().unwrap().get(&lang) {
            return Ok(l.clone());
        }
        let list = Arc::new(self.list_places(lang)?.iter().map(|s| fold(s)).collect::<Vec<_>>());
        self.folded.lock().unwrap().insert(lang, list.clone());
        Ok(list)
    }

    /// Places whose `lang` name contains `query` (case, accents and Hebrew points ignored); prefix matches first.
    pub fn search_places(&self, query: &str, lang: Lang, limit: usize) -> Result<Vec<(u32, String)>, Error> {
        let q = fold(query.trim());
        let list = self.list_places(lang)?;
        let keys = self.folded_names(lang)?;
        let mut starts = Vec::new();
        let mut contains = Vec::new();
        for id in 1..list.len() {
            match keys[id].find(&q) {
                Some(0) => starts.push((id as u32, list[id].clone())),
                Some(_) => contains.push((id as u32, list[id].clone())),
                None => {}
            }
        }
        starts.extend(contains);
        starts.truncate(limit);
        Ok(starts)
    }

    /// Number of places (ids are 1..count).
    pub fn place_count(&self) -> Result<u32, Error> {
        Ok((self.table()?.len() / RECORD_SIZE - 1) as u32)
    }

    /// The listed place nearest to a point (squared-degree distance).
    pub fn nearest_place_id(&self, lat: f64, lng: f64) -> Result<u32, Error> {
        let view = self.table()?;
        let count = view.len() / RECORD_SIZE - 1;
        let (mut best, mut best_distance) = (1, f64::INFINITY);
        for id in 1..=count {
            let o = id * RECORD_SIZE;
            let d =
                (i32_at(&view, o) as f64 / SCALE - lat).powi(2) + (i32_at(&view, o + 4) as f64 / SCALE - lng).powi(2);
            if d < best_distance {
                best_distance = d;
                best = id;
            }
        }
        Ok(best as u32)
    }

    /// One place's coordinates, zone and climate.
    pub fn get_place(&self, id: u32) -> Result<Place, Error> {
        if let Some(p) = self.place_cache.lock().unwrap().iter().find(|p| p.id == id) {
            return Ok(p.clone());
        }
        let view = self.table()?;
        let zones = self.zones()?;
        let offset = id as usize * RECORD_SIZE;
        if id < 1 || offset + RECORD_SIZE > view.len() {
            return Err(Error::NoPlace(id as i64));
        }
        let temps = self.get_monthly_temperatures(id)?;
        let (sunrise, sunset) = self.get_monthly_sun_event_temperatures(id);
        // Fallback chain: temperature at sunrise/sunset -> daily minimum/maximum -> mean.
        let min_max = if sunrise.iter().chain(&sunset).any(|v| v.is_nan()) {
            Some(self.get_monthly_min_max_temperatures(id))
        } else {
            None
        };
        let zone = view[offset + 10] as usize;
        let coordinates = Coordinates {
            lat: i32_at(&view, offset) as f64 / SCALE,
            lng: i32_at(&view, offset + 4) as f64 / SCALE,
            elevation: i16::from_le_bytes([view[offset + 8], view[offset + 9]]) as f64,
            tzid: zones.ids.get(zone).cloned().unwrap_or_default(),
            raw_offset_minutes: zones.raw_offset_minutes.get(zone).copied(),
            monthly_temperature_c: Some(MonthlyTemperatures::Values(temps)),
            monthly_sunrise_temperature_c: Some(sunrise),
            monthly_sunset_temperature_c: Some(sunset),
            monthly_min_temperature_c: min_max.as_ref().map(|m| m.0.clone()),
            monthly_max_temperature_c: min_max.map(|m| m.1),
            terrain_horizon: None,
            atmospheres: None,
        };
        let place = Place { id, coordinates };
        let mut c = self.place_cache.lock().unwrap();
        if c.len() >= PLACE_CACHE_SIZE {
            c.remove(0);
        }
        c.push(place.clone());
        Ok(place)
    }

    /// Only the requested zmanim, printed HH:MM in the place's zone with the library's rounding. Loads the
    /// place's terrain horizon only when a terrain line is asked for, and the model atmospheres only when a
    /// horizon line is asked for.
    pub fn zmanim(
        &self,
        place: &Place,
        date: CivilDate,
        which: &[ZmanName],
    ) -> Result<std::collections::BTreeMap<ZmanName, Option<String>>, Error> {
        let mut c = place.coordinates.clone();
        if c.terrain_horizon.is_none() && which.iter().any(|n| n.is_terrain()) {
            c.terrain_horizon = self.get_terrain_horizon(place.id);
        }
        if c.atmospheres.is_none() && which.iter().any(|n| n.is_horizon()) {
            c.atmospheres = Some(self.get_atmospheres()?);
        }
        compute_zmanim(&c, date, which)
    }

    /// [`Assets::zmanim`] for a place id.
    pub fn zmanim_by_id(
        &self,
        id: u32,
        date: CivilDate,
        which: &[ZmanName],
    ) -> Result<std::collections::BTreeMap<ZmanName, Option<String>>, Error> {
        let place = self.get_place(id)?;
        self.zmanim(&place, date, which)
    }
}

/// `len` int8 values at `o` (scaled; -128 = NaN), or `None` past the end of the table.
fn record(t: &[u8], o: usize, len: usize, scale: f64) -> Option<Vec<f64>> {
    if o + len > t.len() {
        return None;
    }
    Some(
        t[o..o + len]
            .iter()
            .map(|&b| b as i8)
            .map(|v| if v == NO_TEMPERATURE { f64::NAN } else { v as f64 * scale })
            .collect(),
    )
}

fn split24(v: Option<Vec<f64>>) -> (Vec<f64>, Vec<f64>) {
    match v {
        Some(mut v) => {
            let b = v.split_off(12);
            (v, b)
        }
        None => (vec![f64::NAN; 12], vec![f64::NAN; 12]),
    }
}

/// Folds a name for search: NFD, combining accents and Hebrew points removed, lower case.
pub(crate) fn fold(s: &str) -> String {
    s.nfd().filter(|c| !matches!(*c as u32, 0x300..=0x36f | 0x591..=0x5c7)).collect::<String>().to_lowercase()
}

impl From<jiff::civil::Date> for CivilDate {
    fn from(d: jiff::civil::Date) -> Self {
        CivilDate { year: d.year() as i32, month: d.month() as u32, day: d.day() as u32 }
    }
}
