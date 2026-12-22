//! This account's own bio (`ownBio`), and a group's or channel's
//! description.
//!
//! TDLib facts (td_api.tl): `setBio` takes 0 to `bio_length_max` characters
//! without line feeds; the option is 70, or 140 with Premium. The length is
//! checked here, so that a longer one is refused and not cut.
//! `setChatDescription` takes up to 255 characters and wants the right to
//! change the chat's info; TDLib's refusal is passed on.

use crm_chat_core::{BioRule, BioText};
use tdlib_rs::{enums, functions};

use crate::{chat_tdlib_id, public_error, Client};

/// The bio of an account without Premium, where TDLib does not say.
const BIO_LENGTH: u32 = 70;

/// What the option `bio_length_max` allows.
fn rule(option: Option<enums::OptionValue>) -> BioRule {
    let longest = match option {
        Some(enums::OptionValue::Integer(longest)) => u32::try_from(longest.value).ok(),
        _ => None,
    };
    BioRule::line(longest.filter(|most| *most > 0).unwrap_or(BIO_LENGTH))
}

impl Client {
    async fn bio_rule(&self, client_id: i32) -> BioRule {
        rule(
            functions::get_option("bio_length_max".into(), client_id)
                .await
                .ok(),
        )
    }

    /// The account's bio, and how long a new one may be.
    pub async fn own_bio(&self, id: &str) -> Result<BioText, String> {
        let client_id = self.ready_client(id)?;
        let (me, _) = self.me(id).await?;
        let enums::UserFullInfo::UserFullInfo(full) = functions::get_user_full_info(me, client_id)
            .await
            .map_err(public_error)?;
        let bio = full.bio.map(|bio| bio.text).unwrap_or_default();
        Ok(self.bio_rule(client_id).await.with(bio))
    }

    /// Replaces the account's bio; "" removes it.
    pub async fn set_own_bio(&self, id: &str, text: &str) -> Result<BioText, String> {
        let client_id = self.ready_client(id)?;
        let rule = self.bio_rule(client_id).await;
        let text = rule.take(text)?;
        functions::set_bio(text.clone(), client_id)
            .await
            .map_err(public_error)?;
        Ok(rule.with(text))
    }

    /// Gives a group or channel a description; "" removes it.
    pub async fn set_description(&self, id: &str, chat_id: &str, text: &str) -> Result<(), String> {
        let client_id = self.ready_client(id)?;
        let chat = chat_tdlib_id(id, chat_id)?;
        functions::set_chat_description(chat, text.to_owned(), client_id)
            .await
            .map(drop)
            .map_err(public_error)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tdlib_rs::types;

    #[test]
    fn the_limit_is_what_telegram_says_or_70() {
        let says = |value| {
            Some(enums::OptionValue::Integer(types::OptionValueInteger {
                value,
            }))
        };
        assert_eq!(rule(says(140)), BioRule::line(140));
        assert_eq!(rule(says(0)), BioRule::line(70));
        assert_eq!(rule(Some(enums::OptionValue::Empty)), BioRule::line(70));
        assert_eq!(rule(None), BioRule::line(70));
        // No line feeds, and no silent cut.
        assert_eq!(rule(None).take("two\nlines").unwrap(), "two lines");
        assert!(rule(None).take(&"x".repeat(71)).is_err());
    }
}
