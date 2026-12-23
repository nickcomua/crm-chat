//! A look both people of a private chat see (`chatThemes`).
//!
//! TDLib facts (td_api.tl): the themes come by themselves soon after the
//! start (`updateEmojiChatThemes`) and are named by an emoji; a chat's is
//! in `chat.theme`; `setChatTheme` changes it for both, and Telegram writes
//! that into the chat. Themes made of a gift are the gift's owner's alone:
//! such a chat reads as having none here, and is not changed by reading.

use crm_chat_core::{ChatTheme, ThemeColours};
use tdlib_rs::{enums, functions, types};

use crate::{chat_tdlib_id, public_error, Client};

fn colour(rgb: i32) -> String {
    format!("#{:06x}", rgb & 0xff_ffff)
}

fn fill(fill: &enums::BackgroundFill) -> Vec<String> {
    match fill {
        enums::BackgroundFill::Solid(fill) => vec![colour(fill.color)],
        enums::BackgroundFill::Gradient(fill) => {
            vec![colour(fill.top_color), colour(fill.bottom_color)]
        }
        enums::BackgroundFill::FreeformGradient(fill) => {
            fill.colors.iter().copied().map(colour).collect()
        }
    }
}

fn colours(settings: &types::ThemeSettings) -> ThemeColours {
    ThemeColours {
        accent: colour(settings.accent_color),
        mine: settings
            .outgoing_message_fill
            .as_ref()
            .map(fill)
            .unwrap_or_default(),
        background: settings
            .background
            .as_ref()
            .map(|background| match &background.r#type {
                enums::BackgroundType::Pattern(pattern) => fill(&pattern.fill),
                enums::BackgroundType::Fill(plain) => fill(&plain.fill),
                // A picture, or the name of another theme.
                _ => Vec::new(),
            })
            .unwrap_or_default(),
    }
}

fn theme(theme: &types::EmojiChatTheme) -> ChatTheme {
    ChatTheme {
        id: theme.name.clone(),
        name: theme.name.clone(),
        day: colours(&theme.light_settings),
        night: colours(&theme.dark_settings),
    }
}

impl Client {
    pub async fn chat_themes(&self, id: &str) -> Result<Vec<ChatTheme>, String> {
        let client_id = self.ready_client(id)?;
        let known = self.shared.chat_themes.lock().expect("chat themes");
        Ok(known
            .get(&client_id)
            .map(|themes| themes.iter().map(theme).collect())
            .unwrap_or_default())
    }

    pub async fn chat_theme(&self, id: &str, chat_id: &str) -> Result<Option<String>, String> {
        let client_id = self.ready_client(id)?;
        let enums::Chat::Chat(chat) = functions::get_chat(chat_tdlib_id(id, chat_id)?, client_id)
            .await
            .map_err(public_error)?;
        Ok(match chat.theme {
            Some(enums::ChatTheme::Emoji(theme)) => Some(theme.name),
            _ => None,
        })
    }

    pub async fn set_chat_theme(
        &self,
        id: &str,
        chat_id: &str,
        theme: Option<&str>,
    ) -> Result<(), String> {
        let client_id = self.ready_client(id)?;
        let theme = theme.map(|name| {
            enums::InputChatTheme::Emoji(types::InputChatThemeEmoji { name: name.into() })
        });
        functions::set_chat_theme(chat_tdlib_id(id, chat_id)?, theme, client_id)
            .await
            .map(drop)
            .map_err(public_error)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colours_are_written_as_the_page_reads_them() {
        assert_eq!(colour(0x00_12ab), "#0012ab");
        // Telegram may set the high byte.
        assert_eq!(colour(-1), "#ffffff");
        let two = enums::BackgroundFill::Gradient(types::BackgroundFillGradient {
            top_color: 1,
            bottom_color: 2,
            rotation_angle: 0,
        });
        assert_eq!(fill(&two), ["#000001", "#000002"]);
    }
}
