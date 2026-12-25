//! The default zman lines an app shows, and how a community's primary lines replace them (port of
//! `src/shown.ts`). Presentation defaults only: every line is still computed on request.

use crate::Error;
use crate::communities::ZMAN_GROUPS;
use crate::places::Assets;
use crate::zmanim::ZmanName;

/// The common default lines (Ashkenaz). Keep these names stable: apps rely on them.
pub const DEFAULT_SHOWN: [ZmanName; 15] = {
    use ZmanName as Z;
    [
        Z::ChatzotNight,
        Z::Alot90,
        Z::Alot,
        Z::Misheyakir,
        Z::SunriseTerrain,
        Z::SofShmaMga90,
        Z::SofShmaGra,
        Z::SofTfillaMga90,
        Z::SofTfillaGra,
        Z::Chatzot,
        Z::MinchaGedola30,
        Z::MinchaKetana,
        Z::Plag,
        Z::SunsetElevated,
        Z::Tzeit18Sun,
    ]
};

/// The community a preset follows when none is chosen.
pub const DEFAULT_COMMUNITY: &str = "ashkenaz";

/// Candle-lighting lines belong to Fridays and the eve of Yom Tov only.
pub fn is_candle_line(name: ZmanName) -> bool {
    name.as_str().starts_with("candles")
}

/// The opinion group of a zman line ("alot", "sofShma", ...; "other" for none).
pub fn opinion_group(name: &str) -> &'static str {
    const GROUPS: [(&str, &str); 15] = [
        ("chatzotNight", "chatzotNight"),
        ("alot", "alot"),
        ("misheyakir", "misheyakir"),
        ("sunrise", "sunrise"),
        ("sofShma", "sofShma"),
        ("sofTfilla", "sofTfilla"),
        ("chatzot", "chatzot"),
        ("minchaGedola", "minchaGedola"),
        ("minchaKetana", "minchaKetana"),
        ("plag", "plag"),
        ("candles", "candles"),
        ("sunset", "sunset"),
        ("beinHashmashot", "beinHashmashot"),
        ("tzeitRt", "tzeitRt"),
        ("tzeit", "tzeit"),
    ];
    if name.starts_with("bh") {
        // /^beinHashmashot|^bh/ comes after every earlier prefix; none of those starts with "bh".
        return "beinHashmashot";
    }
    GROUPS.iter().find(|(p, _)| name.starts_with(p)).map_or("other", |(_, g)| g)
}

/// (group, lines) in library order.
pub fn opinion_group_list() -> Vec<(&'static str, Vec<ZmanName>)> {
    let mut out: Vec<(&'static str, Vec<ZmanName>)> = Vec::new();
    for &n in ZmanName::ALL {
        let g = opinion_group(n.as_str());
        match out.iter_mut().find(|(k, _)| *k == g) {
            Some((_, v)) => v.push(n),
            None => out.push((g, vec![n])),
        }
    }
    out
}

/// A preset's lines: the default list, where each of the community's `primary` lines takes the place of that
/// zman's default lines, unless the default already shows it. In library order.
pub fn preset_lines(primary: &[ZmanName]) -> Vec<ZmanName> {
    let mut lines: Vec<ZmanName> = DEFAULT_SHOWN.to_vec();
    for &name in primary {
        if lines.contains(&name) {
            continue;
        }
        let group = opinion_group(name.as_str());
        lines.retain(|l| opinion_group(l.as_str()) != group);
        lines.push(name);
    }
    lines.sort();
    lines
}

/// Which community's lines [`Assets::default_shown_zmanim`] starts from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CommunityChoice<'a> {
    /// [`DEFAULT_COMMUNITY`].
    Default,
    /// No community: the general lines.
    General,
    /// A community id.
    Id(&'a str),
}

impl Assets {
    /// The lines to show by default for a community at a place (candle lighting follows the place's custom when
    /// the community has none).
    pub fn default_shown_zmanim(
        &self,
        community: CommunityChoice<'_>,
        place_id: Option<u32>,
    ) -> Result<Vec<ZmanName>, Error> {
        let id = match community {
            CommunityChoice::Default => Some(DEFAULT_COMMUNITY),
            CommunityChoice::General => None,
            CommunityChoice::Id(id) => Some(id),
        };
        let groups = self.primary_zmanim(id, place_id)?;
        let primary: Vec<ZmanName> = ZMAN_GROUPS.iter().filter_map(|g| groups.get(g).copied()).collect();
        Ok(preset_lines(&primary))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn groups_and_presets() {
        assert_eq!(opinion_group_list().iter().map(|(_, l)| l.len()).sum::<usize>(), ZmanName::ALL.len());
        assert_eq!(opinion_group("tzeitRt72"), "tzeitRt");
        assert_eq!(opinion_group("tzeit18Sun"), "tzeit");
        assert_eq!(opinion_group("chatzotFixedLocal"), "chatzot");
        assert_eq!(opinion_group("beinHashmashotRt"), "beinHashmashot");
        let mut d = DEFAULT_SHOWN.to_vec();
        d.sort();
        assert_eq!(preset_lines(&[]), d);
        let l = preset_lines(&[ZmanName::SofShmaMga, ZmanName::Tzeit7083]);
        assert!(
            l.contains(&ZmanName::SofShmaMga)
                && !l.contains(&ZmanName::SofShmaMga90)
                && !l.contains(&ZmanName::SofShmaGra)
        );
        assert!(l.contains(&ZmanName::Tzeit7083) && !l.contains(&ZmanName::Tzeit18Sun));
        assert_eq!(preset_lines(&[ZmanName::SofShmaGra]), d);
    }
}
