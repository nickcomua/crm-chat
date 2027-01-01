//! This account's own bio (`ownBio`), and a group's or channel's
//! description.
//!
//! TDLib facts (td_api.tl): `setBio` takes 0 to `bio_length_max` characters
//! without line feeds; the option is 70, or 140 with Premium. The length is
//! checked here, so that a longer one is refused and not cut.
//! `setChatDescription` takes up to 255 characters and wants the right to
//! change the chat's info; TDLib's refusal is passed on.

use std::time::Duration;

use crm_chat_core::{BioRule, BioText};
use tdlib_rs::{enums, functions};

use crate::{chat_tdlib_id, public_error, rt, Client};

/// The bio of an account without Premium, where TDLib does not say.
const BIO_LENGTH: u32 = 70;

/// How long a change waits for Telegram to answer.
const ANSWERS: Duration = Duration::from_secs(15);

/// How long TDLib may take to store a profile it was sent.
const SETTLES: Duration = Duration::from_millis(500);

/// What the option `bio_length_max` allows.
fn rule(option: Option<enums::OptionValue>) -> BioRule {
    let longest = match option {
        Some(enums::OptionValue::Integer(longest)) => u32::try_from(longest.value).ok(),
        _ => None,
    };
    BioRule::line(longest.filter(|most| *most > 0).unwrap_or(BIO_LENGTH))
}

/// The account's own profile, as TDLib hands it over. Its rules, read in the
/// source of 1.8.71 (`UserManager.cpp`: `load_user_full`, `set_bio`,
/// `on_update_profile_success`) and not confirmed by a trace:
///
/// - It answers with the copy it stored, however old, and fetches a newer
///   one on its own when that copy is over a minute old. It does not say
///   when that one has come, or that it did not.
/// - It sends no change when its copy already says the new text, and calls
///   that a success, though Telegram's own may say something else.
/// - An answer already on its way when a change is made can put the old text
///   back into the copy.
trait Profile {
    /// The bio in TDLib's copy.
    async fn stored(&self) -> Result<String, String>;
    /// A call that always goes to Telegram and back.
    async fn round_trip(&self) -> Result<(), String>;
    async fn set(&self, text: &str) -> Result<(), String>;
}

/// The bio as Telegram has it, as nearly as TDLib lets it be known: its copy
/// again, once a call sent after the fetch of a newer one was answered.
async fn bio_now(profile: &impl Profile) -> Result<String, String> {
    profile.stored().await?;
    rt::timeout(ANSWERS, profile.round_trip())
        .await
        .map_err(|_| "Telegram did not answer in time.")??;
    rt::sleep(SETTLES).await;
    profile.stored().await
}

/// Changes the bio, and answers what it is then. An error when Telegram does
/// not answer, or the bio is still the old one.
async fn change(profile: &impl Profile, text: &str) -> Result<String, String> {
    let before = bio_now(profile).await?;
    profile.set(text).await?;
    let now = bio_now(profile).await?;
    // TDLib also tidies a text (rare kinds of spaces), so one that is not the
    // old one and not quite the new one is the change made.
    if now != text && now == before {
        return Err("Telegram still has the old bio. Try again.".into());
    }
    Ok(now)
}

/// [`Profile`] over a running TDLib client.
struct Own {
    me: i64,
    client_id: i32,
}

impl Profile for Own {
    async fn stored(&self) -> Result<String, String> {
        let enums::UserFullInfo::UserFullInfo(full) =
            functions::get_user_full_info(self.me, self.client_id)
                .await
                .map_err(public_error)?;
        Ok(full.bio.map(|bio| bio.text).unwrap_or_default())
    }

    async fn round_trip(&self) -> Result<(), String> {
        functions::get_account_ttl(self.client_id)
            .await
            .map(drop)
            .map_err(public_error)
    }

    async fn set(&self, text: &str) -> Result<(), String> {
        functions::set_bio(text.to_owned(), self.client_id)
            .await
            .map(drop)
            .map_err(public_error)
    }
}

impl Client {
    async fn bio_rule(&self, client_id: i32) -> BioRule {
        rule(
            functions::get_option("bio_length_max".into(), client_id)
                .await
                .ok(),
        )
    }

    async fn own_profile(&self, id: &str) -> Result<Own, String> {
        let client_id = self.ready_client(id)?;
        let (me, _) = self.me(id).await?;
        Ok(Own { me, client_id })
    }

    /// The account's bio as TDLib stored it, at once and offline too, and how
    /// long a new one may be.
    pub async fn own_bio(&self, id: &str) -> Result<BioText, String> {
        let own = self.own_profile(id).await?;
        let bio = own.stored().await?;
        Ok(BioText {
            stored: true,
            ..self.bio_rule(own.client_id).await.with(bio)
        })
    }

    /// The account's bio as Telegram has it, after a round trip there.
    pub async fn own_bio_now(&self, id: &str) -> Result<BioText, String> {
        let own = self.own_profile(id).await?;
        let bio = bio_now(&own).await?;
        Ok(self.bio_rule(own.client_id).await.with(bio))
    }

    /// Replaces the account's bio; "" removes it.
    pub async fn set_own_bio(&self, id: &str, text: &str) -> Result<BioText, String> {
        let own = self.own_profile(id).await?;
        let rule = self.bio_rule(own.client_id).await;
        let text = rule.take(text)?;
        Ok(rule.with(change(&own, &text).await?))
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
    use std::cell::{Cell, RefCell};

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

    /// TDLib as [`Profile`] describes it.
    #[derive(Default)]
    struct Fake {
        telegrams: RefCell<String>,
        copy: RefCell<String>,
        old: Cell<bool>,
        /// An answer on its way.
        coming: RefCell<Option<String>>,
        /// Telegram takes no change, and the answer to one is lost.
        loses: bool,
        offline: bool,
    }

    impl Fake {
        fn new(telegrams: &str, copy: &str) -> Self {
            Self {
                telegrams: RefCell::new(telegrams.into()),
                copy: RefCell::new(copy.into()),
                old: Cell::new(true),
                ..Self::default()
            }
        }
    }

    impl Profile for Fake {
        async fn stored(&self) -> Result<String, String> {
            let copy = self.copy.borrow().clone();
            if self.old.replace(false) {
                *self.coming.borrow_mut() = Some(self.telegrams.borrow().clone());
            }
            Ok(copy)
        }

        async fn round_trip(&self) -> Result<(), String> {
            if self.offline {
                return Err("offline".into());
            }
            if let Some(came) = self.coming.borrow_mut().take() {
                *self.copy.borrow_mut() = came;
            }
            Ok(())
        }

        async fn set(&self, text: &str) -> Result<(), String> {
            if *self.copy.borrow() == text {
                return Ok(());
            }
            if self.loses {
                *self.coming.borrow_mut() = Some(self.telegrams.borrow().clone());
            } else {
                *self.telegrams.borrow_mut() = text.into();
            }
            *self.copy.borrow_mut() = text.into();
            Ok(())
        }
    }

    #[tokio::test]
    async fn a_change_the_stored_copy_already_has_is_still_sent() {
        // As the test account B was on 2026-12-22.
        let tdlib = Fake::new("Tea, maps", "");
        assert_eq!(tdlib.stored().await.unwrap(), "");
        let tdlib = Fake::new("Tea, maps", "");
        assert_eq!(change(&tdlib, "").await.unwrap(), "");
        assert_eq!(*tdlib.telegrams.borrow(), "");
    }

    #[tokio::test]
    async fn the_bio_now_is_telegrams_and_not_the_stored_one() {
        let tdlib = Fake::new("Tea, maps", "Old");
        assert_eq!(bio_now(&tdlib).await.unwrap(), "Tea, maps");
    }

    #[tokio::test]
    async fn a_change_that_did_not_stay_is_an_error() {
        let tdlib = Fake {
            loses: true,
            ..Fake::new("Old", "Old")
        };
        let error = change(&tdlib, "New").await.unwrap_err();
        assert!(error.contains("still has the old bio"), "{error}");
    }

    #[tokio::test]
    async fn nothing_is_changed_while_telegram_does_not_answer() {
        let tdlib = Fake {
            offline: true,
            ..Fake::new("Old", "Old")
        };
        assert_eq!(change(&tdlib, "New").await.unwrap_err(), "offline");
        assert_eq!(*tdlib.copy.borrow(), "Old");
        // What is stored still shows.
        assert_eq!(tdlib.stored().await.unwrap(), "Old");
    }
}
