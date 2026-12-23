//! A long post as blocks: headings, paragraphs, lists, tables, pictures. A
//! web page a network made readable in the app (Telegram's Instant View), or
//! a message that is one itself.

use serde::{Deserialize, Serialize};

use crate::{Entity, Location, Media};

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Article {
    /// The page it was made from; "" for a message.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub url: String,
    pub blocks: Vec<Block>,
    /// Written from right to left.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub rtl: bool,
    /// There is more of it than came: `Articles::whole_message` has it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub cut: bool,
}

/// A line of text with its formatting, as a message has it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RichLine {
    pub text: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub entities: Vec<Entity>,
}

impl RichLine {
    pub fn is_empty(&self) -> bool {
        self.text.is_empty()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "_tag", rename_all_fields = "camelCase")]
pub enum Block {
    /// `level` 1 for the title, to 6.
    Heading {
        level: u8,
        text: RichLine,
    },
    Paragraph {
        text: RichLine,
    },
    /// Beside the text itself: a kicker, a footer, who wrote it.
    Small {
        text: RichLine,
        /// Unix seconds; 0 for none.
        #[serde(default, skip_serializing_if = "is_zero")]
        date: i32,
    },
    Code {
        text: String,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        language: String,
    },
    Divider,
    List {
        items: Vec<ListItem>,
    },
    Quote {
        blocks: Vec<Block>,
        #[serde(default, skip_serializing_if = "RichLine::is_empty")]
        credit: RichLine,
        /// Long, and shown short until it is opened.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        folded: bool,
    },
    /// Pictures, videos or a file: several are one gallery.
    Media {
        media: Vec<Media>,
        #[serde(default, skip_serializing_if = "RichLine::is_empty")]
        caption: RichLine,
        /// Where a tap on the picture goes; "" to the viewer.
        #[serde(default, skip_serializing_if = "String::is_empty")]
        url: String,
    },
    Table {
        #[serde(default, skip_serializing_if = "RichLine::is_empty")]
        caption: RichLine,
        rows: Vec<Vec<Cell>>,
        bordered: bool,
        striped: bool,
    },
    /// Opens and closes by its title.
    Details {
        title: RichLine,
        blocks: Vec<Block>,
        open: bool,
    },
    /// Something that lives on another site: shown as a link to it.
    Embed {
        url: String,
        title: String,
        blocks: Vec<Block>,
    },
    /// Other articles.
    Links {
        title: RichLine,
        items: Vec<ArticleLink>,
    },
    Place {
        location: Location,
        caption: RichLine,
    },
    /// A place in the article a link inside it (`#name`) goes to.
    Anchor {
        name: String,
    },
    /// A kind of block this app does not know.
    Unknown,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ListItem {
    /// "•", "1.", "b)".
    pub label: String,
    /// A box, ticked or not; absent for an ordinary item.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ticked: Option<bool>,
    pub blocks: Vec<Block>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Cell {
    pub text: RichLine,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub header: bool,
    /// How many columns and rows it covers, 1 at least.
    pub across: i32,
    pub down: i32,
    pub align: Align,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Align {
    #[default]
    Left,
    Center,
    Right,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArticleLink {
    pub url: String,
    pub title: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub text: String,
}

fn is_zero(value: &i32) -> bool {
    *value == 0
}
