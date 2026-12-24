//! A chat's look, which everyone in it sees. Of a theme only its colours are
//! shown: most of Instagram's have a picture behind the messages as well.

use std::time::Duration;

use crm_chat_core as core;
use crm_chat_network::Recent;

use super::{local, shown, Accounts, Live};
use crate::api::themes::{Theme, USUAL};
use crate::model::ChatKind;

fn is_usual(theme: &str) -> bool {
    USUAL.contains(&theme)
}

/// How long an answer is good for: Instagram tells of a chat's change by
/// itself, and its list of themes hardly changes.
const GOOD_FOR: Duration = Duration::from_secs(60 * 60);

/// What is known of themes.
pub(super) struct Looks {
    /// Every theme there is, under "". The usual one is among them.
    all: Recent<Vec<Theme>>,
    /// The id of each chat's; `None` where Instagram named none.
    of_chats: Recent<Option<String>>,
    /// Held while they are read: the page asks for all and for the chat's
    /// at the same time, and one answer has both.
    reading: tokio::sync::Mutex<()>,
}

impl Default for Looks {
    fn default() -> Self {
        Self {
            all: Recent::new(GOOD_FOR),
            of_chats: Recent::new(GOOD_FOR),
            reading: tokio::sync::Mutex::default(),
        }
    }
}

/// Instagram's colours as `#rrggbb`: its own have no `#`, or how opaque they
/// are in front, or one digit a part.
fn colour(written: &str) -> Option<String> {
    let digits = written.strip_prefix('#').unwrap_or(written);
    if !digits.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return None;
    }
    let digits = match digits.len() {
        3 => digits.chars().flat_map(|digit| [digit, digit]).collect(),
        6 => digits.to_owned(),
        8 => digits[2..].to_owned(),
        _ => return None,
    };
    Some(format!("#{}", digits.to_lowercase()))
}

/// The last colour is the one Instagram uses where it can use one only.
fn colours(gradient: Option<&Vec<String>>) -> Option<core::ThemeColours> {
    let mine = gradient.into_iter().flatten();
    let mine: Vec<String> = mine.filter_map(|written| colour(written)).collect();
    Some(core::ThemeColours {
        accent: mine.last()?.clone(),
        mine,
        background: Vec::new(),
    })
}

/// A theme for the page; `None` for one without a colour.
fn shown_theme(theme: Theme) -> Option<core::ChatTheme> {
    let day = colours(theme.gradient_colors.as_ref())?;
    let night = theme.alternative_themes.unwrap_or_default();
    let night = night.first();
    let night = night.and_then(|night| colours(night.gradient_colors.as_ref()));
    Some(core::ChatTheme {
        name: theme.name.filter(|name| !name.trim().is_empty())?,
        id: theme.id,
        night: night.unwrap_or_else(|| day.clone()),
        day,
    })
}

impl Live {
    /// A chat's theme changed, by anyone or on another device.
    pub(super) fn themed(&self, chat: &str, theme: Option<String>) {
        self.looks.of_chats.keep(chat, theme);
    }

    async fn read_themes(&self, chat: &str) -> Result<(), String> {
        let (all, theirs) = self.client()?.themes(chat).await.map_err(shown)?;
        self.looks.all.keep("", all);
        self.looks.of_chats.keep(chat, theirs);
        Ok(())
    }

    /// Every theme. They are asked for from within a chat, so `chat` or the
    /// newest private one is it.
    async fn all_themes(&self, chat: Option<&str>) -> Result<Vec<Theme>, String> {
        let _reading = self.looks.reading.lock().await;
        if let Some(all) = self.looks.all.get("") {
            return Ok(all);
        }
        let newest = || {
            let overview = super::lock(&self.overview);
            let chats = overview.chats.iter();
            let private = chats.filter(|chat| chat.kind == ChatKind::Dialog && !chat.request);
            let newest = private.max_by_key(|chat| chat.date);
            newest.map(|chat| chat.id.clone())
        };
        let Some(chat) = chat.map(str::to_owned).or_else(newest) else {
            return Ok(Vec::new());
        };
        self.read_themes(&chat).await?;
        Ok(self.looks.all.get("").unwrap_or_default())
    }
}

impl Accounts {
    /// The themes to choose from. The usual look is the page's own, and not
    /// among them.
    pub async fn chat_themes(&self, id: &str) -> Result<Vec<core::ChatTheme>, String> {
        let live = self.live(id).await?;
        let mut all = live.all_themes(None).await?;
        all.retain(|theme| {
            !theme.id.is_empty() && !is_usual(&theme.id) && theme.is_deprecated != Some(true)
        });
        Ok(all.into_iter().filter_map(shown_theme).collect())
    }

    pub async fn chat_theme(&self, id: &str, chat_id: &str) -> Result<Option<String>, String> {
        let live = self.live(id).await?;
        let chat = local(id, chat_id)?;
        let _reading = live.looks.reading.lock().await;
        if live.looks.of_chats.get(chat).is_none() {
            live.read_themes(chat).await?;
        }
        let theirs = live.looks.of_chats.get(chat).flatten();
        Ok(theirs.filter(|theme| !is_usual(theme)))
    }

    pub async fn set_chat_theme(
        &self,
        id: &str,
        chat_id: &str,
        theme: Option<&str>,
    ) -> Result<(), String> {
        let live = self.live(id).await?;
        let chat = local(id, chat_id)?;
        // What the chat has already is not asked for: the website has no
        // button for it then.
        if self.chat_theme(id, chat_id).await?.as_deref() == theme {
            return Ok(());
        }
        // Only what Instagram offers is ever asked of it.
        let all = live.all_themes(Some(chat)).await?;
        let offered = |wanted: &&str| all.iter().any(|known| known.id == *wanted);
        let wanted = match theme {
            Some(theme) => Some(theme).filter(offered),
            None => USUAL.into_iter().find(offered),
        };
        let Some(wanted) = wanted else {
            diag!("{} themes are offered, not the one wanted", all.len());
            return Err(match theme {
                Some(_) => "Instagram does not offer this theme any more".into(),
                None => "Instagram does not offer its usual look here. Choose a theme".into(),
            });
        };
        let client = live.client()?;
        client.set_theme(chat, wanted).await.map_err(shown)?;
        live.themed(chat, Some(wanted.to_owned()));
        Ok(())
    }
}

#[cfg(test)]
#[test]
fn a_colour_is_read_however_instagram_writes_it() {
    for written in ["#0A84FF", "0a84ff", "FF0A84FF"] {
        assert_eq!(colour(written).as_deref(), Some("#0a84ff"));
    }
    assert_eq!(colour("#0af").as_deref(), Some("#00aaff"));
    for written in ["", "#12345", "url(x)", "ééé"] {
        assert_eq!(colour(written), None);
    }
}
