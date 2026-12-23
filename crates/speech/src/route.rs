//! Which pack a recording is recognised with, and in which languages.
//!
//! A message may be someone else's speech, so what is spoken is heard first,
//! whatever this person speaks. The numbers are those Telegram's apps use.

use crate::catalog::{Catalog, Pack};
use crate::recogniser::Failure;

/// A language a recording may be in, and how sure that is (0 to 1).
#[derive(Debug, Clone, PartialEq)]
pub struct Likely {
    /// None: a language the detector has no name for.
    pub language: Option<String>,
    pub sure: f32,
}

/// From here on the likeliest language is taken as it.
const SURE: f32 = 0.6;

/// Below this a language is not considered at all.
const POSSIBLE: f32 = 0.1;

/// A pack and the languages to try in it, the likeliest first.
#[derive(Debug, Clone, PartialEq)]
pub struct Route {
    pub pack: &'static Pack,
    pub languages: Vec<String>,
}

/// What to do with a recording.
///
/// `picked`: the only languages the person wants; empty with Auto-Detect.
/// `here`: whether a pack is on this device.
pub fn route(
    catalog: &'static Catalog,
    likely: &[Likely],
    picked: &[String],
    here: &dyn Fn(&Pack) -> bool,
) -> Result<Route, Failure> {
    if !picked.is_empty() {
        return among_picked(catalog, likely, picked, here);
    }
    let Some(top) = likely.first() else {
        // Too short to tell: what the device has, if that is one thing.
        return only_pack(catalog, here).ok_or(Failure::NoWords);
    };
    if top.sure >= SURE {
        let language = top.language.as_deref().ok_or(Failure::NoWords)?;
        let pack = pack_with(catalog, language, here).ok_or(Failure::NoWords)?;
        return here_or_needed(pack, language, here, vec![language.to_owned()]);
    }
    // Unsure: the pack on the device that knows most of what it may be.
    let possible: Vec<(&str, f32)> = likely
        .iter()
        .filter(|each| each.sure >= POSSIBLE)
        .filter_map(|each| Some((each.language.as_deref()?, each.sure)))
        .collect();
    let best = catalog
        .packs
        .iter()
        .filter(|pack| here(pack))
        .map(|pack| {
            let known: Vec<_> = possible
                .iter()
                .filter(|(language, _)| pack.has(language))
                .collect();
            let sure: f32 = known.iter().map(|(_, sure)| sure).sum();
            let languages = known.iter().map(|(name, _)| (*name).to_owned()).collect();
            (sure, Route { pack, languages })
        })
        .filter(|(sure, _)| *sure > 0.0)
        .max_by(|(a, _), (b, _)| a.total_cmp(b));
    if let Some((_, route)) = best {
        return Ok(route);
    }
    let (language, pack) = possible
        .iter()
        .find_map(|(language, _)| Some((*language, catalog.pack_for(language)?)))
        .ok_or(Failure::NoWords)?;
    Err(Failure::Needs(pack, language.to_owned()))
}

/// The person said which languages: one of them it is.
fn among_picked(
    catalog: &'static Catalog,
    likely: &[Likely],
    picked: &[String],
    here: &dyn Fn(&Pack) -> bool,
) -> Result<Route, Failure> {
    let heard = likely
        .iter()
        .filter_map(|each| each.language.as_deref())
        .find(|language| picked.iter().any(|picked| picked == language));
    let first = heard.unwrap_or(&picked[0]);
    let pack = pack_with(catalog, first, here).ok_or(Failure::NoWords)?;
    let mut languages = vec![first.to_owned()];
    // Heard as something else: any of the picked ones this pack has.
    if heard.is_none() {
        languages.extend(
            picked[1..]
                .iter()
                .filter(|language| pack.has(language))
                .cloned(),
        );
    }
    here_or_needed(pack, first, here, languages)
}

fn here_or_needed(
    pack: &'static Pack,
    language: &str,
    here: &dyn Fn(&Pack) -> bool,
    languages: Vec<String>,
) -> Result<Route, Failure> {
    if here(pack) {
        Ok(Route { pack, languages })
    } else {
        Err(Failure::Needs(pack, language.to_owned()))
    }
}

/// The pack for a language: one that is here before the one to download.
fn pack_with(
    catalog: &'static Catalog,
    language: &str,
    here: &dyn Fn(&Pack) -> bool,
) -> Option<&'static Pack> {
    let usual = catalog.pack_for(language)?;
    if here(usual) {
        return Some(usual);
    }
    catalog
        .packs
        .iter()
        .find(|pack| pack.has(language) && here(pack))
        .or(Some(usual))
}

fn only_pack(catalog: &'static Catalog, here: &dyn Fn(&Pack) -> bool) -> Option<Route> {
    let mut packs = catalog.packs.iter().filter(|pack| here(pack));
    let pack = packs.next()?;
    packs.next().is_none().then(|| Route {
        pack,
        languages: pack.languages().into_iter().map(str::to_owned).collect(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::files::CATALOG;

    fn heard(all: &[(&str, f32)]) -> Vec<Likely> {
        all.iter()
            .map(|(name, sure)| Likely {
                language: (*name != "other").then(|| (*name).to_owned()),
                sure: *sure,
            })
            .collect()
    }

    fn with(
        here: &[&str],
        picked: &[&str],
        all: &[(&str, f32)],
    ) -> Result<(&'static str, Vec<String>), Failure> {
        let picked: Vec<String> = picked.iter().map(|each| (*each).to_owned()).collect();
        route(&CATALOG, &heard(all), &picked, &|pack| {
            here.contains(&pack.key)
        })
        .map(|route| (route.pack.key, route.languages))
    }

    fn needs(result: Result<(&'static str, Vec<String>), Failure>) -> (&'static str, String) {
        match result {
            Err(Failure::Needs(pack, language)) => (pack.key, language),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn a_sure_language_is_the_one() {
        let sure = with(&["en-ru-uk"], &[], &[("ru", 0.9), ("uk", 0.1)]);
        assert_eq!(sure, Ok(("en-ru-uk", vec!["ru".into()])));
        // English is in several packs: the one on the device will do.
        let english = with(&["en-es-it-pt"], &[], &[("en", 0.8)]);
        assert_eq!(english, Ok(("en-es-it-pt", vec!["en".into()])));
    }

    #[test]
    fn a_sure_language_without_its_pack_names_the_pack() {
        let missing = with(&["en-ru-uk"], &[], &[("de", 0.9)]);
        assert_eq!(needs(missing), ("fr-de", "de".into()));
    }

    #[test]
    fn a_language_nobody_knows_has_no_words() {
        for all in [&[("other", 0.7), ("ru", 0.2)][..], &[("sw", 0.9)]] {
            assert_eq!(with(&["en-ru-uk"], &[], all), Err(Failure::NoWords));
        }
    }

    #[test]
    fn an_unsure_one_is_tried_in_what_it_may_be() {
        let short = [("ru", 0.4), ("uk", 0.3), ("bg", 0.2), ("pl", 0.05)];
        assert_eq!(
            with(&["bg-sr-hr-bs-sl-mk", "en-ru-uk"], &[], &short),
            Ok(("en-ru-uk", vec!["ru".into(), "uk".into()]))
        );
        assert_eq!(needs(with(&["ko"], &[], &short)), ("en-ru-uk", "ru".into()));
    }

    #[test]
    fn too_short_to_tell_goes_to_the_only_pack() {
        assert_eq!(with(&["ko"], &[], &[]), Ok(("ko", vec!["ko".into()])));
        assert_eq!(with(&["ko", "ja"], &[], &[]), Err(Failure::NoWords));
    }

    #[test]
    fn picked_languages_are_the_only_ones() {
        let here = ["en-ru-uk"];
        let as_bulgarian = [("bg", 0.9), ("ru", 0.05)];
        assert_eq!(
            with(&here, &["uk", "ru"], &as_bulgarian),
            Ok(("en-ru-uk", vec!["ru".into()]))
        );
        assert_eq!(
            with(&here, &["uk", "ru"], &[("bg", 0.9)]),
            Ok(("en-ru-uk", vec!["uk".into(), "ru".into()]))
        );
        assert_eq!(needs(with(&here, &["ko"], &as_bulgarian)).0, "ko");
    }
}
