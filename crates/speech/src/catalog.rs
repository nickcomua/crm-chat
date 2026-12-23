//! The packs a recogniser has, and the languages in them.
//!
//! A pack names its languages by codes (`en`, `uz-Cyrl`, `no-Bokmål`). What
//! stands before the first mark is the **language**; codes that share it are
//! its **variants**: the same speech, written another way or in another
//! dialect. People choose languages, and a variant where there are several.

/// A file as it is on its server.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ModelFile {
    /// Its name there; gzipped, so it ends in `.gz`.
    pub name: &'static str,
    pub bytes: u64,
    /// SHA-256 of the gzipped file.
    pub sha256: &'static str,
}

impl ModelFile {
    /// The name it has on this device: unpacked, with the start of its
    /// checksum, so that a newer file never passes for the older one.
    pub fn stored(&self) -> String {
        let name = self.name.trim_end_matches(".gz");
        format!("{}.{name}", &self.sha256[..12])
    }
}

/// One download: a model for a few languages.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Pack {
    pub key: &'static str,
    pub file: ModelFile,
    pub codes: &'static [&'static str],
}

/// The language of a code: `uz` of `uz-Latin-Russian`.
pub fn language_of(code: &str) -> &str {
    code.split(['-', '_']).next().unwrap_or(code)
}

impl Pack {
    /// Its languages, once each.
    pub fn languages(&self) -> Vec<&'static str> {
        let mut found = Vec::new();
        for code in self.codes {
            let language = language_of(code);
            if !found.contains(&language) {
                found.push(language);
            }
        }
        found
    }

    pub fn has(&self, language: &str) -> bool {
        self.codes.iter().any(|code| language_of(code) == language)
    }

    /// The codes of one of its languages; the first is what it uses unless
    /// the person picks another.
    pub fn variants(&self, language: &str) -> Vec<&'static str> {
        self.codes
            .iter()
            .copied()
            .filter(|code| language_of(code) == language)
            .collect()
    }

    /// The code to recognise `language` in: the picked one if it is here.
    pub fn code(&self, language: &str, picked: Option<&str>) -> Option<&'static str> {
        let variants = self.variants(language);
        picked
            .and_then(|picked| variants.iter().find(|code| **code == picked))
            .or_else(|| variants.first())
            .copied()
    }
}

/// Where the files are, and which there are.
#[derive(Debug, Clone, Copy)]
pub struct Catalog {
    pub source: &'static str,
    pub revision: &'static str,
    pub folder: &'static str,
    /// Small files every pack needs beside it.
    pub helpers: &'static [ModelFile],
    pub packs: &'static [Pack],
}

impl Catalog {
    pub fn url(&self, file: &ModelFile) -> String {
        format!(
            "{}/{}/{}/{}",
            self.source, self.revision, self.folder, file.name
        )
    }

    pub fn pack(&self, key: &str) -> Option<&'static Pack> {
        self.packs.iter().find(|pack| pack.key == key)
    }

    /// The pack a language is listed under and downloaded with: the one with
    /// the most ways to write it, the first among equals.
    pub fn pack_for(&self, language: &str) -> Option<&'static Pack> {
        self.packs
            .iter()
            .filter(|pack| pack.has(language))
            .rev()
            .max_by_key(|pack| pack.variants(language).len())
    }

    /// The languages with their packs, each once, in the packs' order.
    pub fn languages(&self) -> Vec<(&'static str, &'static Pack)> {
        self.packs
            .iter()
            .flat_map(|pack| {
                pack.languages()
                    .into_iter()
                    .filter(|language| self.pack_for(language) == Some(pack))
                    .map(move |language| (language, pack))
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::files::CATALOG;

    #[test]
    fn a_language_with_variants_is_one_language() {
        let uzbek = CATALOG.pack_for("uz").expect("uz");
        assert_eq!(uzbek.languages(), ["en", "uz"]);
        assert_eq!(uzbek.code("uz", None), Some("uz-Latn"));
        assert_eq!(uzbek.code("uz", Some("uz-Cyrl")), Some("uz-Cyrl"));
        // One picked for another pack's file is not here: the usual one.
        assert_eq!(uzbek.code("uz", Some("uz-Arab")), Some("uz-Latn"));
        assert_eq!(uzbek.code("ru", None), None);
        let serbian = CATALOG.pack_for("sr").expect("sr");
        assert_eq!(serbian.variants("sr"), ["sr", "sr_latn"]);
    }

    #[test]
    fn every_language_is_listed_once_under_one_pack() {
        let listed = CATALOG.languages();
        let mut names: Vec<_> = listed.iter().map(|(language, _)| *language).collect();
        assert_eq!(names[..3], ["en", "ru", "uk"]);
        assert_eq!(listed[0].1.key, "en-ru-uk");
        let count = names.len();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), count);
        // No pack is without a language of its own but those a better one
        // replaces.
        for pack in CATALOG.packs {
            let own = listed.iter().any(|(_, listed)| *listed == pack);
            assert!(own, "{} is never offered", pack.key);
        }
    }

    #[test]
    fn the_files_are_named_in_full() {
        let files = CATALOG.packs.iter().map(|pack| &pack.file);
        for file in files.chain(CATALOG.helpers) {
            assert_eq!(file.sha256.len(), 64, "{}", file.name);
            assert!(file.name.ends_with(".gz"));
            assert!(file.bytes > 100_000 && file.bytes < 60_000_000);
        }
        let english = CATALOG.pack("en-ru-uk").expect("a pack").file;
        assert_eq!(english.stored(), "5215d4e6c90b.en-ru-uk.tzf");
        assert!(CATALOG
            .url(&english)
            .starts_with("https://huggingface.co/TelegramMessenger/TinyASR/resolve/66eb28e9"));
    }
}
