//! Long posts: a web page Telegram made readable (its Instant View), and a
//! message that is one itself (a rich message), as the shared blocks.
//! Telegram is asked for a page, never its site.

use tdlib_rs::enums::{self, PageBlock, RichText};
use tdlib_rs::{functions, types};

use crm_chat_core::{
    Align, Article, ArticleLink, Block, Cell, Entity, EntityKind, ListItem, Media, RichLine,
};

use crate::{chat_tdlib_id, media, public_error, Client};

/// Blocks inside blocks are read this deep.
const DEEPEST: usize = 12;

/// Text gathered with its formatting, in UTF-16 units.
#[derive(Default)]
struct Line {
    text: String,
    length: i32,
    entities: Vec<Entity>,
}

impl Line {
    fn push(&mut self, text: &str) {
        self.text.push_str(text);
        self.length += i32::try_from(text.encode_utf16().count()).unwrap_or(0);
    }

    /// `inner`, formatted as `kind`.
    fn styled(&mut self, inner: &RichText, kind: EntityKind) {
        let offset = self.length;
        // Outside before inside, as Telegram orders a message's.
        let at = self.entities.len();
        self.add(inner);
        let length = self.length - offset;
        if length > 0 {
            self.entities.insert(
                at,
                Entity {
                    offset,
                    length,
                    kind,
                },
            );
        }
    }

    /// `inner` with every character `with` has a small form of made small.
    fn small(&mut self, inner: &RichText, with: fn(char) -> Option<char>, mark: &str) {
        let line = line(inner);
        let small: Option<String> = line.text.chars().map(with).collect();
        match small {
            Some(small) => self.push(&small),
            None => {
                self.push(mark);
                self.add(inner);
            }
        }
    }

    fn add(&mut self, text: &RichText) {
        match text {
            RichText::Plain(plain) => self.push(&plain.text),
            RichText::Bold(inner) => self.styled(&inner.text, EntityKind::Bold),
            RichText::Italic(inner) => self.styled(&inner.text, EntityKind::Italic),
            RichText::Underline(inner) => self.styled(&inner.text, EntityKind::Underline),
            RichText::Strikethrough(inner) => self.styled(&inner.text, EntityKind::Strike),
            RichText::Spoiler(inner) => self.styled(&inner.text, EntityKind::Spoiler),
            RichText::Fixed(inner) => self.styled(&inner.text, EntityKind::Code),
            RichText::Marked(inner) => self.styled(&inner.text, EntityKind::Bold),
            RichText::Subscript(inner) => self.small(&inner.text, lowered, "_"),
            RichText::Superscript(inner) => self.small(&inner.text, raised, "^"),
            RichText::Url(inner) => self.styled(
                &inner.text,
                EntityKind::TextUrl {
                    url: inner.url.clone(),
                },
            ),
            RichText::EmailAddress(inner) => self.styled(&inner.text, EntityKind::Email),
            RichText::PhoneNumber(inner) => self.styled(&inner.text, EntityKind::Phone),
            RichText::Mention(inner) => self.styled(&inner.text, EntityKind::Mention),
            RichText::Hashtag(inner) => self.styled(&inner.text, EntityKind::Mention),
            RichText::Cashtag(inner) => self.styled(&inner.text, EntityKind::Mention),
            RichText::BotCommand(inner) => self.styled(&inner.text, EntityKind::Mention),
            RichText::MentionName(inner) => self.styled(
                &inner.text,
                EntityKind::MentionName {
                    user_id: inner.user_id.to_string(),
                },
            ),
            RichText::CustomEmoji(emoji) => {
                let offset = self.length;
                self.push(&emoji.alternative_text);
                if self.length > offset {
                    self.entities.push(Entity {
                        offset,
                        length: self.length - offset,
                        kind: EntityKind::CustomEmoji {
                            id: emoji.custom_emoji_id.to_string(),
                        },
                    });
                }
            }
            RichText::MathematicalExpression(math) => {
                let offset = self.length;
                self.push(&math.expression);
                if self.length > offset {
                    self.entities.push(Entity {
                        offset,
                        length: self.length - offset,
                        kind: EntityKind::Code,
                    });
                }
            }
            // Within the page a link goes to its anchor.
            RichText::AnchorLink(inner) => self.styled(
                &inner.text,
                EntityKind::TextUrl {
                    url: format!("#{}", inner.anchor_name),
                },
            ),
            RichText::ReferenceLink(inner) => self.styled(
                &inner.text,
                EntityKind::TextUrl {
                    url: format!("#{}", inner.reference_name),
                },
            ),
            RichText::DateTime(inner) => self.add(&inner.text),
            RichText::BankCardNumber(inner) => self.add(&inner.text),
            RichText::TonAddress(inner) => self.add(&inner.text),
            RichText::Diff(inner) => self.add(&inner.text),
            RichText::Reference(inner) => self.add(&inner.text),
            RichText::Button(inner) => self.add(&inner.button.text),
            RichText::RichTexts(inner) => inner.texts.iter().for_each(|text| self.add(text)),
            RichText::Icon(_) | RichText::Anchor(_) => {}
        }
    }
}

fn lowered(char: char) -> Option<char> {
    Some(match char {
        '0'..='9' => char::from_u32(0x2080 + char as u32 - '0' as u32)?,
        '+' => '₊',
        '-' | '−' => '₋',
        '=' => '₌',
        '(' => '₍',
        ')' => '₎',
        'a' => 'ₐ',
        'e' => 'ₑ',
        'i' => 'ᵢ',
        'n' => 'ₙ',
        'o' => 'ₒ',
        'x' => 'ₓ',
        ' ' => ' ',
        _ => return None,
    })
}

fn raised(char: char) -> Option<char> {
    Some(match char {
        '1' => '¹',
        '2' => '²',
        '3' => '³',
        '0' | '4'..='9' => char::from_u32(0x2070 + char as u32 - '0' as u32)?,
        '+' => '⁺',
        '-' | '−' => '⁻',
        '=' => '⁼',
        '(' => '⁽',
        ')' => '⁾',
        'n' => 'ⁿ',
        'i' => 'ⁱ',
        ' ' => ' ',
        _ => return None,
    })
}

fn line(text: &RichText) -> Line {
    let mut line = Line::default();
    line.add(text);
    line
}

fn rich(text: &RichText) -> RichLine {
    let Line { text, entities, .. } = line(text);
    RichLine { text, entities }
}

fn maybe(text: Option<&RichText>) -> RichLine {
    text.map(rich).unwrap_or_default()
}

/// A caption with who is to be credited on a line of its own.
fn caption(caption: Option<&types::PageBlockCaption>) -> RichLine {
    let Some(caption) = caption else {
        return RichLine::default();
    };
    let mut line = line(&caption.text);
    if let Some(credit) = &caption.credit {
        let credit = rich(credit);
        if !credit.is_empty() {
            if !line.text.is_empty() {
                line.push("\n");
            }
            line.push(&credit.text);
        }
    }
    RichLine {
        text: line.text,
        entities: line.entities,
    }
}

fn picture(photo: &types::Photo) -> Option<Media> {
    media::photo(photo, &media::no_caption())
}

fn covered(media: Media, spoiler: bool) -> Media {
    Media { spoiler, ..media }
}

fn one(media: Option<Media>, under: Option<&types::PageBlockCaption>, url: &str) -> Block {
    match media {
        Some(media) => Block::Media {
            media: vec![media],
            caption: caption(under),
            url: url.to_owned(),
        },
        None => Block::Unknown,
    }
}

/// The pictures of a collage or a slideshow, whatever lies between them.
fn pictures(blocks: &[Block]) -> Vec<Media> {
    blocks
        .iter()
        .flat_map(|block| match block {
            Block::Media { media, .. } => media.clone(),
            _ => Vec::new(),
        })
        .collect()
}

/// `blocks` as the page draws them.
pub(crate) fn blocks_of(blocks: &[PageBlock]) -> Vec<Block> {
    inside(blocks, 0)
}

fn inside(blocks: &[PageBlock], depth: usize) -> Vec<Block> {
    if depth > DEEPEST {
        return vec![Block::Unknown];
    }
    blocks
        .iter()
        .map(|block| one_of(block, depth + 1))
        .collect()
}

fn heading(level: u8, text: &RichText) -> Block {
    Block::Heading {
        level,
        text: rich(text),
    }
}

fn small(text: &RichText) -> Block {
    Block::Small {
        text: rich(text),
        date: 0,
    }
}

#[allow(clippy::too_many_lines)]
fn one_of(block: &PageBlock, depth: usize) -> Block {
    let none = media::no_caption();
    match block {
        PageBlock::Title(block) => heading(1, &block.title),
        PageBlock::Subtitle(block) => heading(2, &block.subtitle),
        PageBlock::Header(block) => heading(2, &block.header),
        PageBlock::Subheader(block) => heading(3, &block.subheader),
        PageBlock::SectionHeading(block) => heading(
            u8::try_from(block.size.clamp(1, 6)).unwrap_or(6),
            &block.text,
        ),
        PageBlock::AuthorDate(block) => Block::Small {
            text: rich(&block.author),
            date: block.publish_date,
        },
        PageBlock::Kicker(block) => small(&block.kicker),
        PageBlock::Footer(block) => small(&block.footer),
        PageBlock::Thinking(block) => small(&block.text),
        PageBlock::Paragraph(block) => Block::Paragraph {
            text: rich(&block.text),
        },
        PageBlock::Preformatted(block) => Block::Code {
            text: rich(&block.text).text,
            language: block.language.clone(),
        },
        PageBlock::MathematicalExpression(block) => Block::Code {
            text: block.expression.clone(),
            language: String::new(),
        },
        PageBlock::Divider => Block::Divider,
        PageBlock::Anchor(block) => Block::Anchor {
            name: block.name.clone(),
        },
        PageBlock::List(block) => Block::List {
            items: block
                .items
                .iter()
                .map(|item| ListItem {
                    label: item.label.clone(),
                    ticked: item.has_checkbox.then_some(item.is_checked),
                    blocks: inside(&item.blocks, depth),
                })
                .collect(),
        },
        PageBlock::BlockQuote(block) => Block::Quote {
            blocks: inside(&block.blocks, depth),
            credit: maybe(block.credit.as_ref()),
            folded: false,
        },
        PageBlock::ExpandableBlockQuote(block) => Block::Quote {
            blocks: inside(&block.blocks, depth),
            credit: maybe(block.credit.as_ref()),
            folded: true,
        },
        PageBlock::PullQuote(block) => Block::Quote {
            blocks: vec![Block::Paragraph {
                text: rich(&block.text),
            }],
            credit: maybe(block.credit.as_ref()),
            folded: false,
        },
        PageBlock::Animation(block) => one(
            block
                .animation
                .as_ref()
                .map(|file| covered(media::animation(file, &none), block.has_spoiler)),
            block.caption.as_ref(),
            "",
        ),
        PageBlock::Audio(block) => one(
            Some(media::audio(&block.audio, &none)),
            block.caption.as_ref(),
            "",
        ),
        PageBlock::Document(block) => one(
            Some(media::document(&block.document, &none)),
            block.caption.as_ref(),
            "",
        ),
        PageBlock::Photo(block) => one(
            block
                .photo
                .as_ref()
                .and_then(picture)
                .map(|file| covered(file, block.has_spoiler)),
            block.caption.as_ref(),
            &block.url,
        ),
        PageBlock::Video(block) => one(
            block
                .video
                .as_ref()
                .map(|file| covered(media::video(file, &none), block.has_spoiler)),
            block.caption.as_ref(),
            "",
        ),
        PageBlock::VoiceNote(block) => one(
            Some(media::voice(&block.voice_note, &none)),
            block.caption.as_ref(),
            "",
        ),
        PageBlock::Cover(block) if depth <= DEEPEST => one_of(&block.cover, depth + 1),
        PageBlock::Cover(_) => Block::Unknown,
        PageBlock::Embedded(block) => Block::Embed {
            url: block.url.clone(),
            title: caption(block.caption.as_ref()).text,
            blocks: block
                .poster_photo
                .as_ref()
                .and_then(picture)
                .map(|poster| Block::Media {
                    media: vec![poster],
                    caption: RichLine::default(),
                    url: block.url.clone(),
                })
                .into_iter()
                .collect(),
        },
        PageBlock::EmbeddedPost(block) => Block::Embed {
            url: block.url.clone(),
            title: block.author.clone(),
            blocks: inside(&block.blocks, depth),
        },
        PageBlock::Collage(block) => Block::Media {
            media: pictures(&inside(&block.blocks, depth)),
            caption: caption(block.caption.as_ref()),
            url: String::new(),
        },
        PageBlock::Slideshow(block) => Block::Media {
            media: pictures(&inside(&block.blocks, depth)),
            caption: caption(block.caption.as_ref()),
            url: String::new(),
        },
        PageBlock::ChatLink(block) => Block::Links {
            title: RichLine::default(),
            items: vec![ArticleLink {
                url: format!("https://t.me/{}", block.username),
                title: block.title.clone(),
                text: format!("@{}", block.username),
            }],
        },
        PageBlock::Table(block) => Block::Table {
            caption: maybe(block.caption.as_ref()),
            rows: block
                .cells
                .iter()
                .map(|row| row.iter().map(cell).collect())
                .collect(),
            bordered: block.is_bordered,
            striped: block.is_striped,
        },
        PageBlock::Details(block) => Block::Details {
            title: rich(&block.header),
            blocks: inside(&block.blocks, depth),
            open: block.is_open,
        },
        PageBlock::RelatedArticles(block) => Block::Links {
            title: rich(&block.header),
            items: block
                .articles
                .iter()
                .map(|article| ArticleLink {
                    url: article.url.clone(),
                    title: if article.title.is_empty() {
                        article.url.clone()
                    } else {
                        article.title.clone()
                    },
                    text: article.description.clone(),
                })
                .collect(),
        },
        PageBlock::Map(block) => Block::Place {
            location: crm_chat_core::Location {
                latitude: crm_chat_core::Degrees(block.location.latitude),
                longitude: crm_chat_core::Degrees(block.location.longitude),
                ..crm_chat_core::Location::default()
            },
            caption: caption(block.caption.as_ref()),
        },
        // Buttons of a page belong to its bot: the message's own are under
        // it (`extras.rs`), these are named.
        PageBlock::ButtonRow(block) => Block::Links {
            title: RichLine::default(),
            items: block
                .buttons
                .iter()
                .filter_map(|button| match &button.r#type {
                    enums::InlineKeyboardButtonType::Url(link) => Some(ArticleLink {
                        url: link.url.clone(),
                        title: rich(&button.text).text,
                        text: String::new(),
                    }),
                    _ => None,
                })
                .collect(),
        },
        PageBlock::Unsupported => Block::Unknown,
    }
}

fn cell(cell: &types::PageBlockTableCell) -> Cell {
    Cell {
        text: maybe(cell.text.as_ref()),
        header: cell.is_header,
        across: cell.colspan.max(1),
        down: cell.rowspan.max(1),
        align: match cell.align {
            enums::PageBlockHorizontalAlignment::Left => Align::Left,
            enums::PageBlockHorizontalAlignment::Center => Align::Center,
            enums::PageBlockHorizontalAlignment::Right => Align::Right,
        },
    }
}

/// A rich message as an article.
pub(crate) fn of_message(message: &types::RichMessage) -> Article {
    Article {
        url: String::new(),
        blocks: blocks_of(&message.blocks),
        rtl: message.is_rtl,
        cut: !message.is_full,
    }
}

/// The first words of an article, for a row of the chat list.
pub(crate) fn first_words(blocks: &[Block]) -> String {
    blocks
        .iter()
        .find_map(|block| match block {
            Block::Heading { text, .. } | Block::Paragraph { text } | Block::Small { text, .. }
                if !text.text.trim().is_empty() =>
            {
                Some(text.text.trim().to_owned())
            }
            _ => None,
        })
        .unwrap_or_default()
}

impl Client {
    /// A web page as Telegram has made it readable; `None` for one it has
    /// not.
    pub async fn article(&self, id: &str, url: &str) -> Result<Option<Article>, String> {
        let client_id = self.ready_client(id)?;
        match functions::get_web_page_instant_view(url.to_owned(), false, client_id).await {
            Ok(enums::WebPageInstantView::WebPageInstantView(page)) => Ok(Some(Article {
                url: url.to_owned(),
                blocks: blocks_of(&page.blocks),
                rtl: page.is_rtl,
                cut: !page.is_full,
            })),
            Err(error) if error.code == 404 => Ok(None),
            Err(error) => Err(public_error(error)),
        }
    }

    /// All of a rich message that came cut short.
    pub async fn whole_message(
        &self,
        id: &str,
        chat_id: &str,
        message: &str,
    ) -> Result<Article, String> {
        let client_id = self.ready_client(id)?;
        let enums::RichMessage::RichMessage(whole) = functions::get_full_rich_message(
            chat_tdlib_id(id, chat_id)?,
            crate::actions::message_id(message)?,
            client_id,
        )
        .await
        .map_err(public_error)?;
        Ok(of_message(&whole))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn block(json: serde_json::Value) -> Block {
        let block: PageBlock = serde_json::from_value(json).expect("a block");
        one_of(&block, 0)
    }

    fn plain(text: &str) -> serde_json::Value {
        serde_json::json!({ "@type": "richTextPlain", "text": text })
    }

    #[test]
    fn formatting_is_counted_in_utf16_units_and_nests() {
        let found = block(serde_json::json!({
            "@type": "pageBlockParagraph",
            "text": { "@type": "richTexts", "texts": [
                plain("😀 "),
                { "@type": "richTextBold", "text": {
                    "@type": "richTextUrl", "text": plain("here"),
                    "url": "https://example.org", "is_cached": false } },
                plain(" H"),
                { "@type": "richTextSubscript", "text": plain("2") },
                plain("O x"),
                { "@type": "richTextSuperscript", "text": plain("q") },
            ] }
        }));
        let Block::Paragraph { text } = found else {
            panic!("no paragraph");
        };
        assert_eq!(text.text, "😀 here H₂O x^q");
        let spans: Vec<_> = text.entities.iter().map(|e| (e.offset, e.length)).collect();
        assert_eq!(spans, [(3, 4), (3, 4)]);
        assert_eq!(text.entities[0].kind, EntityKind::Bold);
    }

    #[test]
    fn lists_tables_and_quotes_keep_their_shape() {
        let list = block(serde_json::json!({
            "@type": "pageBlockList",
            "items": [{
                "@type": "pageBlockListItem", "label": "1.", "has_checkbox": true,
                "is_checked": true, "value": 1, "type": "1",
                "blocks": [{ "@type": "pageBlockParagraph", "text": plain("first") }]
            }]
        }));
        let Block::List { items } = list else {
            panic!("no list");
        };
        assert_eq!(
            (items[0].label.as_str(), items[0].ticked),
            ("1.", Some(true))
        );
        assert_eq!(first_words(&items[0].blocks), "first");
        let table = block(serde_json::json!({
            "@type": "pageBlockTable", "caption": plain("Sizes"),
            "is_bordered": true, "is_striped": false, "is_compact": false,
            "cells": [[{
                "@type": "pageBlockTableCell", "text": plain("A"), "is_header": true,
                "colspan": 2, "rowspan": 0,
                "align": { "@type": "pageBlockHorizontalAlignmentRight" },
                "valign": { "@type": "pageBlockVerticalAlignmentTop" }
            }]]
        }));
        let Block::Table { rows, bordered, .. } = table else {
            panic!("no table");
        };
        assert!(bordered);
        assert_eq!((rows[0][0].across, rows[0][0].down), (2, 1));
        assert_eq!(rows[0][0].align, Align::Right);
        assert_eq!(
            block(serde_json::json!({ "@type": "pageBlockUnsupported" })),
            Block::Unknown
        );
    }
}
