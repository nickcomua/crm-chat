//! Secret chats (`secretChats`) and their keys (`chatKeys`).
//!
//! TDLib facts (td_api.tl): `createNewSecretChat` makes one, pending until
//! the other side's app comes online; `closeSecretChat` ends it for both.
//! A key's hash is 36 bytes in base64: 144 numbers of two bits, lowest bits
//! first, for a picture of 12 by 12, and its first 32 bytes are the text
//! Telegram's apps print under it. One belongs to this device alone, so
//! another of the account's devices does not show it.

use crm_chat_core::{ChatKey, KeyState};
use tdlib_rs::{enums, functions, types};

use crate::places::user_id;
use crate::{chat_row, chat_tdlib_id, media, public_error, ChatPreview, Client};

fn chat_key(chat: &types::SecretChat) -> ChatKey {
    let state = match chat.state {
        enums::SecretChatState::Pending => KeyState::Waiting,
        enums::SecretChatState::Ready => KeyState::Ready,
        enums::SecretChatState::Closed => KeyState::Ended,
    };
    let hash = media::base64_decode(&chat.key_hash).unwrap_or_default();
    // Anything but the 36 bytes is no key to compare.
    let hash = if hash.len() == 36 { hash } else { Vec::new() };
    ChatKey {
        state,
        groups: hash
            .iter()
            .take(32)
            .map(|byte| format!("{byte:02X}"))
            .collect(),
        picture: hash
            .iter()
            .flat_map(|byte| [byte & 3, byte >> 2 & 3, byte >> 4 & 3, byte >> 6])
            .collect(),
        verified: None,
    }
}

impl Client {
    /// Starts a secret chat, a new one each time as in Telegram's apps.
    pub async fn start_secret_chat(&self, id: &str, user: &str) -> Result<ChatPreview, String> {
        let client_id = self.ready_client(id)?;
        let user = user_id(user)
            .or_else(|| user.parse().ok())
            .ok_or("This is nobody on Telegram")?;
        let enums::Chat::Chat(chat) = functions::create_new_secret_chat(user, client_id)
            .await
            .map_err(public_error)?;
        Ok(chat_row(id, chat, self.me_id(client_id).await))
    }

    pub async fn end_secret_chat(&self, id: &str, chat_id: &str) -> Result<(), String> {
        let client_id = self.ready_client(id)?;
        let secret = self
            .secret_of(client_id, id, chat_id)
            .await?
            .ok_or("This is no secret chat")?;
        functions::close_secret_chat(secret, client_id)
            .await
            .map(drop)
            .map_err(public_error)
    }

    pub async fn chat_key(&self, id: &str, chat_id: &str) -> Result<Option<ChatKey>, String> {
        let client_id = self.ready_client(id)?;
        let Some(secret) = self.secret_of(client_id, id, chat_id).await? else {
            return Ok(None);
        };
        let enums::SecretChat::SecretChat(chat) = functions::get_secret_chat(secret, client_id)
            .await
            .map_err(public_error)?;
        Ok(Some(chat_key(&chat)))
    }

    /// The secret chat behind a chat, if it is one.
    async fn secret_of(
        &self,
        client_id: i32,
        id: &str,
        chat_id: &str,
    ) -> Result<Option<i32>, String> {
        let chat_id = chat_tdlib_id(id, chat_id)?;
        let enums::Chat::Chat(chat) = functions::get_chat(chat_id, client_id)
            .await
            .map_err(public_error)?;
        Ok(match chat.r#type {
            enums::ChatType::Secret(secret) => Some(secret.secret_chat_id),
            _ => None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn secret(state: enums::SecretChatState, key_hash: String) -> types::SecretChat {
        types::SecretChat {
            id: 1,
            user_id: 2,
            state,
            is_outbound: true,
            key_hash,
            layer: 144,
        }
    }

    #[test]
    fn a_key_is_read_as_telegrams_apps_show_it() {
        let mut bytes = vec![0u8; 36];
        // Lowest bits first: 0, 1, 2, 3.
        bytes[0] = 0b1110_0100;
        bytes[31] = 0xab;
        bytes[35] = 0xff;
        let hash = media::base64_encode(&bytes);
        let key = chat_key(&secret(enums::SecretChatState::Ready, hash));
        assert_eq!(key.state, KeyState::Ready);
        assert_eq!(key.picture.len(), 144);
        assert_eq!(key.picture[..5], [0, 1, 2, 3, 0]);
        assert_eq!(key.picture[140..], [3, 3, 3, 3]);
        assert_eq!(key.groups.len(), 32);
        assert_eq!(
            (key.groups[0].as_str(), key.groups[31].as_str()),
            ("E4", "AB")
        );
    }

    #[test]
    fn a_chat_not_answered_yet_has_no_key() {
        let key = chat_key(&secret(enums::SecretChatState::Pending, String::new()));
        assert_eq!(key.state, KeyState::Waiting);
        assert!(key.groups.is_empty() && key.picture.is_empty());
    }
}
