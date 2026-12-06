//! Each place's country and city (port of `src/geo.ts`; assets/geo.bin + countries.json), for pickers that
//! filter by country, then city, then neighbourhood.
//!
//! Differences from the TypeScript original, which uses the browser's `Intl`: country names are the ISO
//! codes unless you pass a naming function to [`Assets::place_tree_with`], and lists are sorted by a simple
//! accent- and case-insensitive comparison instead of `Intl.Collator`.

use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::Arc;

use crate::Error;
use crate::places::{Assets, Lang, fold};

/// Bytes per place id in geo.bin: uint16 city place id, uint8 country index.
pub const GEO_RECORD_SIZE: usize = 3;

/// Every place's country and city.
#[derive(Debug)]
pub struct PlaceGeo {
    /// ISO 3166 codes, sorted.
    pub countries: Vec<String>,
    /// Number of places (ids are 1..count).
    pub count: u32,
    bin: Vec<u8>,
}

impl PlaceGeo {
    fn valid(&self, id: u32) -> bool {
        id >= 1 && id <= self.count
    }
    /// The place's country (ISO code); empty for an unknown id.
    pub fn country_of(&self, id: u32) -> &str {
        if !self.valid(id) {
            return "";
        }
        self.countries.get(self.bin[id as usize * GEO_RECORD_SIZE + 2] as usize).map_or("", |s| s.as_str())
    }
    /// The place id of the city the place belongs to; the place itself when it is a city; 0 for an unknown id.
    pub fn city_of(&self, id: u32) -> u32 {
        if !self.valid(id) {
            return 0;
        }
        let o = id as usize * GEO_RECORD_SIZE;
        u16::from_le_bytes([self.bin[o], self.bin[o + 1]]) as u32
    }
}

/// A name with what it stands for: a country (ISO code) or a place (id).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlaceOption<K> {
    pub key: K,
    pub name: String,
}

/// Every place grouped country > city > neighbourhood, names in one language.
pub struct PlaceTree {
    geo: Arc<PlaceGeo>,
    names: Arc<Vec<String>>,
    /// Countries that have places, sorted by name.
    pub countries: Vec<PlaceOption<String>>,
    city_ids: HashMap<String, Vec<u32>>,
    member_ids: HashMap<u32, Vec<u32>>,
    sorted_cities: RefCell<HashMap<String, Arc<Vec<PlaceOption<u32>>>>>,
    sorted_places: RefCell<HashMap<u32, Arc<Vec<PlaceOption<u32>>>>>,
}

fn by_name<K>(a: &PlaceOption<K>, b: &PlaceOption<K>) -> std::cmp::Ordering {
    fold(&a.name).cmp(&fold(&b.name)).then_with(|| a.name.cmp(&b.name))
}

/// "Jaffa (Tel Aviv)" lists as "Jaffa" under Tel Aviv.
fn without_parent(name: &str) -> &str {
    let t = name.trim_end();
    if let Some(inner) = t.strip_suffix(')')
        && let Some(open) = inner.rfind('(')
        && !inner[open + 1..].contains(')')
    {
        return t[..open].trim_end();
    }
    name
}

impl PlaceTree {
    fn name(&self, id: u32) -> String {
        self.names.get(id as usize).cloned().unwrap_or_default()
    }
    /// A country's cities, sorted (sorted on first ask only).
    pub fn cities_of(&self, country: &str) -> Arc<Vec<PlaceOption<u32>>> {
        if let Some(l) = self.sorted_cities.borrow().get(country) {
            return l.clone();
        }
        let Some(ids) = self.city_ids.get(country) else { return Arc::new(Vec::new()) };
        let mut list: Vec<_> = ids.iter().map(|&id| PlaceOption { key: id, name: self.name(id) }).collect();
        list.sort_by(by_name);
        let list = Arc::new(list);
        self.sorted_cities.borrow_mut().insert(country.to_string(), list.clone());
        list
    }
    /// The city first, then its neighbourhoods sorted; just the city when it has none.
    pub fn places_of(&self, city: u32) -> Arc<Vec<PlaceOption<u32>>> {
        if let Some(l) = self.sorted_places.borrow().get(&city) {
            return l.clone();
        }
        let mut members: Vec<_> = self
            .member_ids
            .get(&city)
            .map(|v| v.as_slice())
            .unwrap_or(&[])
            .iter()
            .map(|&id| PlaceOption { key: id, name: without_parent(&self.name(id)).to_string() })
            .collect();
        members.sort_by(by_name);
        let mut list = vec![PlaceOption { key: city, name: self.name(city) }];
        list.extend(members);
        let list = Arc::new(list);
        self.sorted_places.borrow_mut().insert(city, list.clone());
        list
    }
    pub fn country_of(&self, id: u32) -> &str {
        self.geo.country_of(id)
    }
    pub fn city_of(&self, id: u32) -> u32 {
        self.geo.city_of(id)
    }
}

impl Assets {
    /// Every place's country and city. Loads geo.bin and countries.json once.
    pub fn list_place_geo(&self) -> Result<Arc<PlaceGeo>, Error> {
        let mut slot = self.geo.lock().unwrap();
        if let Some(g) = slot.as_ref() {
            return Ok(g.clone());
        }
        let bin = self.read("geo.bin")?;
        let countries: Vec<String> = serde_json::from_slice(&self.read("countries.json")?)
            .map_err(|_| Error::BadAsset("countries.json".into()))?;
        let count = (bin.len() / GEO_RECORD_SIZE).saturating_sub(1) as u32;
        let g = Arc::new(PlaceGeo { countries, count, bin });
        *slot = Some(g.clone());
        Ok(g)
    }

    /// The three-step place picker's data in `lang`, countries named by their ISO codes.
    pub fn place_tree(&self, lang: Lang) -> Result<PlaceTree, Error> {
        self.place_tree_with(lang, |code| code.to_string())
    }

    /// [`Assets::place_tree`] with countries named by `country_name(iso_code)`.
    pub fn place_tree_with(&self, lang: Lang, country_name: impl Fn(&str) -> String) -> Result<PlaceTree, Error> {
        let geo = self.list_place_geo()?;
        let names = self.list_places(lang)?;
        let mut city_ids: HashMap<String, Vec<u32>> = HashMap::new();
        let mut member_ids: HashMap<u32, Vec<u32>> = HashMap::new();
        let mut country_order: Vec<String> = Vec::new();
        for id in 1..=geo.count {
            let city = geo.city_of(id);
            if city == id {
                let country = geo.country_of(id).to_string();
                if !city_ids.contains_key(&country) {
                    country_order.push(country.clone());
                }
                city_ids.entry(country).or_default().push(id);
            } else {
                member_ids.entry(city).or_default().push(id);
            }
        }
        let mut countries: Vec<_> =
            country_order.into_iter().map(|code| PlaceOption { name: country_name(&code), key: code }).collect();
        countries.sort_by(by_name);
        Ok(PlaceTree {
            geo,
            names,
            countries,
            city_ids,
            member_ids,
            sorted_cities: RefCell::default(),
            sorted_places: RefCell::default(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::without_parent;
    #[test]
    fn strips_parent() {
        assert_eq!(without_parent("Jaffa (Tel Aviv)"), "Jaffa");
        assert_eq!(without_parent("Jaffa"), "Jaffa");
    }
}
