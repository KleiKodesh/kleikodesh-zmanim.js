//! Community customs (port of `src/communities.ts`; assets/communities.json): which opinion line is primary
//! per zman group, and candle lighting by city and country.

use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

use crate::Error;
use crate::places::{Assets, Lang};
use crate::zmanim::ZmanName;

/// The zman groups a community can choose a primary line for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, serde::Deserialize, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub enum ZmanGroup {
    Alot,
    Misheyakir,
    SofShma,
    SofTfilla,
    MinchaGedola,
    Plag,
    Sunrise,
    Sunset,
    Candles,
    Tzeit,
    TzeitShabbat,
}

/// All zman groups, in order.
pub const ZMAN_GROUPS: [ZmanGroup; 11] = [
    ZmanGroup::Alot,
    ZmanGroup::Misheyakir,
    ZmanGroup::SofShma,
    ZmanGroup::SofTfilla,
    ZmanGroup::MinchaGedola,
    ZmanGroup::Plag,
    ZmanGroup::Sunrise,
    ZmanGroup::Sunset,
    ZmanGroup::Candles,
    ZmanGroup::Tzeit,
    ZmanGroup::TzeitShabbat,
];

/// One community and its documented customs.
#[derive(Debug, Clone, PartialEq, serde::Deserialize)]
pub struct Community {
    pub id: String,
    pub he: String,
    pub en: String,
    /// Only the groups with a documented custom; the others keep the app's default line.
    pub groups: BTreeMap<ZmanGroup, ZmanName>,
}

#[derive(Debug, Clone, Default, serde::Deserialize)]
struct CityCustom {
    candles: Option<ZmanName>,
    community: Option<String>,
}

#[derive(Debug, serde::Deserialize)]
pub(crate) struct CommunityData {
    communities: Vec<Community>,
    cities: HashMap<String, CityCustom>,
    countries: HashMap<String, ZmanName>,
}

impl Assets {
    fn community_data(&self) -> Result<Arc<CommunityData>, Error> {
        let mut slot = self.communities.lock().unwrap();
        if let Some(d) = slot.as_ref() {
            return Ok(d.clone());
        }
        let d: Arc<CommunityData> = Arc::new(
            serde_json::from_slice(&self.read("communities.json")?)
                .map_err(|e| Error::BadAsset(format!("communities.json: {e}")))?,
        );
        *slot = Some(d.clone());
        Ok(d)
    }

    /// Every community: id and its name in `lang`.
    pub fn list_communities(&self, lang: Lang) -> Result<Vec<(String, String)>, Error> {
        Ok(self
            .community_data()?
            .communities
            .iter()
            .map(|c| (c.id.clone(), if lang == Lang::He { c.he.clone() } else { c.en.clone() }))
            .collect())
    }

    /// One community, or `None` for an unknown id.
    pub fn get_community(&self, id: &str) -> Result<Option<Community>, Error> {
        Ok(self.community_data()?.communities.iter().find(|c| c.id == id).cloned())
    }

    fn city_custom(&self, place_id: u32) -> Result<(Arc<CommunityData>, Option<CityCustom>, String), Error> {
        let data = self.community_data()?;
        let geo = self.list_place_geo()?;
        let city = data
            .cities
            .get(&geo.city_of(place_id).to_string())
            .or_else(|| data.cities.get(&place_id.to_string()))
            .cloned();
        let country = geo.country_of(place_id).to_string();
        Ok((data, city, country))
    }

    /// The community a place's city follows by public custom (e.g. Jerusalem), or `None`.
    pub fn default_community_for(&self, place_id: u32) -> Result<Option<String>, Error> {
        Ok(self.city_custom(place_id)?.1.and_then(|c| c.community))
    }

    /// The candle-lighting line customary in the place's city, else its country, else 18 minutes.
    pub fn default_candles_for(&self, place_id: u32) -> Result<ZmanName, Error> {
        let (data, city, country) = self.city_custom(place_id)?;
        Ok(city
            .and_then(|c| c.candles)
            .or_else(|| data.countries.get(&country).copied())
            .or_else(|| data.countries.get("*").copied())
            .unwrap_or(ZmanName::Candles18))
    }

    /// The primary line per group for a community (`None` = none chosen). With a place, candles falls back
    /// to the place's custom when the community has none.
    pub fn primary_zmanim(
        &self,
        community_id: Option<&str>,
        place_id: Option<u32>,
    ) -> Result<BTreeMap<ZmanGroup, ZmanName>, Error> {
        let mut groups = match community_id {
            Some(id) => self.get_community(id)?.map(|c| c.groups).unwrap_or_default(),
            None => BTreeMap::new(),
        };
        if let (Some(p), false) = (place_id, groups.contains_key(&ZmanGroup::Candles)) {
            let candles = self.default_candles_for(p)?;
            groups.insert(ZmanGroup::Candles, candles);
        }
        Ok(groups)
    }
}
