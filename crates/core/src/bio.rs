//! An account's own bio (its "about", headline or status line) and what the
//! network takes for one.

use serde::{Deserialize, Serialize};

/// What a network takes as a bio.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BioRule {
    /// The most characters (Unicode code points); none where the network
    /// names no limit.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limit: Option<u32>,
    /// No line breaks: each becomes a space.
    #[serde(default)]
    pub one_line: bool,
}

impl BioRule {
    /// One line of at most `limit` characters.
    pub const fn line(limit: u32) -> Self {
        Self {
            limit: Some(limit),
            one_line: true,
        }
    }

    /// Any lines, of at most `limit` characters in all.
    pub const fn lines(limit: u32) -> Self {
        Self {
            limit: Some(limit),
            one_line: false,
        }
    }

    /// `text` as it goes to the network: without space around it, and on one
    /// line where that is the rule. One that is too long is refused with
    /// both numbers, never cut.
    pub fn take(&self, text: &str) -> Result<String, String> {
        let text = text.trim().replace("\r\n", "\n");
        let text = if self.one_line {
            text.replace(['\n', '\r'], " ")
        } else {
            text
        };
        let long = text.chars().count();
        match self.limit {
            Some(limit) if long > limit as usize => Err(format!(
                "The bio is too long: {long} characters, and {limit} fit"
            )),
            _ => Ok(text),
        }
    }

    /// The bio `text` under this rule.
    pub fn with(self, text: impl Into<String>) -> BioText {
        BioText {
            text: text.into(),
            rule: self,
            stored: false,
        }
    }
}

/// An account's own bio, with the rule for a new one.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BioText {
    /// "" when the account has none.
    pub text: String,
    #[serde(flatten)]
    pub rule: BioRule,
    /// A copy kept on this device, which may be old: the network's own is
    /// asked for apart (`OwnBio::own_bio_now`).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub stored: bool,
}

#[cfg(test)]
mod tests {
    use super::BioRule;

    #[test]
    fn a_bio_is_trimmed_and_refused_when_too_long() {
        let rule = BioRule::line(5);
        assert_eq!(rule.take("  a\nb \n").unwrap(), "a b");
        assert_eq!(rule.take(" ").unwrap(), "");
        // Characters, not bytes.
        assert_eq!(rule.take("žluťá").unwrap(), "žluťá");
        assert_eq!(
            rule.take("sixsix").unwrap_err(),
            "The bio is too long: 6 characters, and 5 fit"
        );
        assert_eq!(BioRule::lines(9).take("a\r\nb").unwrap(), "a\nb");
        assert_eq!(
            BioRule::default().take(&"x".repeat(900)).unwrap().len(),
            900
        );
    }

    #[test]
    fn the_page_reads_one_flat_object() {
        let json = serde_json::to_value(BioRule::line(70).with("Hello")).unwrap();
        assert_eq!(
            json,
            serde_json::json!({ "text": "Hello", "limit": 70, "oneLine": true })
        );
        let json = serde_json::to_value(BioRule::default().with("")).unwrap();
        assert_eq!(json, serde_json::json!({ "text": "", "oneLine": false }));
    }
}
