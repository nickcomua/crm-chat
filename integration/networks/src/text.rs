//! Message texts in a run (`scenarios/STEPS.md`, "Texts are unique per
//! run"): every text the run sends carries a short nonce, which is
//! stripped again when texts are compared, so a scenario's text names one
//! message of this run, also on an account with years of history.

use crm_chat_core::EntityKind;
use crm_chat_network::markup::{self, Markup};

/// The nonce of one scenario: the run's and the scenario's number.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Nonce(String);

impl Nonce {
    pub fn new(run: &str, scenario: usize) -> Self {
        Self(format!("{run}{scenario}"))
    }

    /// A fresh run's part: five letters and digits.
    pub fn run() -> String {
        let mut bytes = [0u8; 5];
        let _ = getrandom::fill(&mut bytes);
        bytes
            .iter()
            .map(|b| char::from(b"abcdefghijkmnpqrstuvwxyz23456789"[usize::from(*b) % 32]))
            .collect()
    }

    fn suffix(&self) -> String {
        format!(" ·{}", self.0)
    }

    /// The text as sent: the scenario's text and the nonce.
    pub fn tag(&self, text: &str) -> String {
        format!("{text}{}", self.suffix())
    }

    /// A text as it reads in the scenario: without this nonce, or `None`
    /// when it was not sent in this scenario.
    pub fn strip<'a>(&self, text: &'a str) -> Option<&'a str> {
        text.trim_end().strip_suffix(self.suffix().as_str())
    }

    /// Whether `actual` (a message as the network has it) is the scenario's
    /// `name` (markdown taken off).
    pub fn is(&self, actual: &str, name: &str) -> bool {
        self.strip(actual) == Some(plain(name).as_str())
    }

    /// `actual` as the scenario writes it: stripped when it is this
    /// scenario's, else as it is.
    pub fn shown<'a>(&self, actual: &'a str) -> &'a str {
        self.strip(actual).unwrap_or(actual)
    }
}

/// A text's markers taken off (`**bold**`, `||spoiler||`, `__italic__`,
/// `~~strike~~`): what the network shows once it parsed them.
pub fn plain(text: &str) -> String {
    ["**", "||", "__", "~~"]
        .iter()
        .fold(text.to_owned(), |text, marker| text.replace(marker, ""))
}

/// A scenario's text with its markers (`**bold**`, `__italic__`) as the
/// network's own: `*bold*` on WhatsApp. One the network has no mark for is
/// left out.
pub fn marked(text: &str, markup: Markup) -> String {
    if matches!(markup, Markup::Plain | Markup::Telegram) || plain(text) == text {
        return text.to_owned();
    }
    // Discord's marks are the scenarios', but `__` underlines there.
    let (plain, mut entities) = markup::read(text, Markup::Discord);
    for entity in &mut entities {
        if entity.kind == EntityKind::Underline {
            entity.kind = EntityKind::Italic;
        }
    }
    markup::write(&plain, &entities, markup)
}

/// The part of `text` an entity covers, by UTF-16 offset and length (as
/// Telegram counts).
pub fn utf16_slice(text: &str, offset: i32, length: i32) -> Option<String> {
    let units: Vec<u16> = text.encode_utf16().collect();
    let start = usize::try_from(offset).ok()?;
    let end = start.checked_add(usize::try_from(length).ok()?)?;
    String::from_utf16(units.get(start..end)?).ok()
}

#[cfg(test)]
mod tests {
    use super::{marked, plain, utf16_slice, Markup, Nonce};

    #[test]
    fn markers_are_written_as_the_networks() {
        let text = "**bold** and __italic__";
        assert_eq!(marked(text, Markup::Telegram), text);
        assert_eq!(marked(text, Markup::WhatsApp), "*bold* and _italic_");
        assert_eq!(marked(text, Markup::Discord), "**bold** and *italic*");
        assert_eq!(marked("2 * 3", Markup::WhatsApp), "2 * 3");
    }

    #[test]
    fn a_text_is_tagged_and_stripped() {
        let nonce = Nonce::new("k3f9q", 4);
        let sent = nonce.tag("hello");
        assert_eq!(sent, "hello ·k3f9q4");
        assert_eq!(nonce.strip(&sent), Some("hello"));
        assert!(nonce.is(&sent, "hello"));
        assert!(!nonce.is("hello", "hello"), "another run's message");
        assert!(!nonce.is("hello ·k3f9q5", "hello"), "another scenario's");
        assert_eq!(nonce.shown("hello"), "hello");
    }

    #[test]
    fn markdown_is_named_by_its_plain_text() {
        let nonce = Nonce::new("x", 1);
        assert_eq!(plain("**bold** and ||hidden|| 🎉"), "bold and hidden 🎉");
        let at_b = nonce.tag(&plain("**strong** words"));
        assert!(nonce.is(&at_b, "strong words"));
        assert!(nonce.is(&at_b, "**strong** words"));
    }

    #[test]
    fn entities_count_utf16_units() {
        let text = "👋🏽 bold";
        assert_eq!(utf16_slice(text, 5, 4).as_deref(), Some("bold"));
        assert_eq!(utf16_slice(text, 0, 4).as_deref(), Some("👋🏽"));
        assert_eq!(utf16_slice(text, 7, 9), None);
    }

    #[test]
    fn run_nonces_differ() {
        assert_eq!(Nonce::run().len(), 5);
        assert_ne!(Nonce::run(), Nonce::run());
    }
}
