//! What the person chose, kept in `speech.json` beside the models.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

/// Who turns a voice message into text.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Source {
    #[default]
    Device,
    /// The network's own servers, for the networks that have a recogniser.
    Network,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    pub source: Source,
    /// Hear which language it is.
    pub auto_detect: bool,
    /// Without `auto_detect`: the languages it may be, in the order they
    /// were picked.
    pub languages: Vec<String>,
    /// The way a language with several is written.
    pub variants: BTreeMap<String, String>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            source: Source::Device,
            auto_detect: true,
            languages: Vec::new(),
            variants: BTreeMap::new(),
        }
    }
}

impl Settings {
    /// A tap on a downloaded language: with Auto-Detect on, it becomes the
    /// only one; otherwise it comes or goes, and with none left Auto-Detect
    /// is on again.
    pub fn pick(&mut self, language: &str) {
        if self.auto_detect {
            self.auto_detect = false;
            self.languages = vec![language.to_owned()];
        } else if self.languages.iter().any(|each| each == language) {
            self.languages.retain(|each| each != language);
        } else {
            self.languages.push(language.to_owned());
        }
        self.tidy();
    }

    pub fn detect(&mut self) {
        self.auto_detect = true;
        self.languages.clear();
    }

    /// There is never no language at all.
    pub fn tidy(&mut self) {
        if self.languages.is_empty() {
            self.auto_detect = true;
        }
    }

    /// The languages to keep to; none with Auto-Detect.
    pub fn picked(&self) -> &[String] {
        if self.auto_detect {
            &[]
        } else {
            &self.languages
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picking_goes_as_in_telegram() {
        let mut settings = Settings::default();
        settings.pick("ru");
        assert!(!settings.auto_detect);
        assert_eq!(settings.picked(), ["ru"]);
        settings.pick("en");
        assert_eq!(settings.picked(), ["ru", "en"]);
        settings.pick("ru");
        settings.pick("en");
        assert!(settings.auto_detect, "none left");
        assert!(settings.picked().is_empty());
    }

    #[test]
    fn a_file_of_an_older_build_is_read() {
        let old: Settings = serde_json::from_str(r#"{"autoDetect":false}"#).expect("read");
        assert_eq!(old.source, Source::Device);
    }
}
