//! Who may see and reach this account, whom it blocked, and the timer new
//! chats start with: settings WhatsApp's servers keep.
//!
//! "My contacts except…" is a list this client cannot read (whatsapp-rust
//! 0.8 only writes it, and needs its hash first), so it says that there are
//! exceptions and leaves them alone until another choice is made.

use crm_chat_core::{Audience, BlockedPage, Named, PrivacyKey, PrivacyRule, PrivacySetting};
use whatsapp_rust::wacore::iq::privacy::{
    PrivacyCategory as Category, PrivacySettingsResponse, PrivacyValue as Value,
};
use whatsapp_rust::wacore::store::commands::DeviceCommand;

use crate::page::Accounts;
use crate::{ids, store_error, view, wa_error, Error, WhatsApp};

/// In the order of WhatsApp's own page.
const SETTINGS: [(PrivacyKey, Category); 8] = [
    (PrivacyKey::LastSeen, Category::Last),
    (PrivacyKey::Online, Category::Online),
    (PrivacyKey::Photo, Category::Profile),
    (PrivacyKey::Bio, Category::Status),
    (PrivacyKey::ReadReceipts, Category::ReadReceipts),
    (PrivacyKey::Groups, Category::GroupAdd),
    (PrivacyKey::Calls, Category::CallAdd),
    (PrivacyKey::Messages, Category::Messages),
];

fn audience(value: &Value) -> Option<Audience> {
    match value {
        Value::All => Some(Audience::Everyone),
        Value::Contacts | Value::ContactBlacklist | Value::Known => Some(Audience::Contacts),
        Value::None => Some(Audience::Nobody),
        _ => None,
    }
}

/// One setting; `None` where WhatsApp did not name it, or in a way this
/// client does not know.
fn setting(
    all: &PrivacySettingsResponse,
    key: PrivacyKey,
    category: &Category,
) -> Option<PrivacySetting> {
    use Audience::{Contacts, Everyone, Nobody};
    let value = all.get_value(category)?;
    let mut setting = PrivacySetting {
        key,
        audience: Everyone,
        choices: Vec::new(),
        always: Vec::new(),
        never: Vec::new(),
        names_always: false,
        names_never: false,
        also: String::new(),
        note: String::new(),
    };
    if key == PrivacyKey::Online {
        // Everyone, or the same people as last seen.
        let last = all.get_value(&Category::Last).and_then(audience);
        let last = last.unwrap_or(Everyone);
        setting.audience = match value {
            Value::All => Everyone,
            Value::MatchLastSeen => last,
            _ => return None,
        };
        if last == Everyone {
            setting.note = "Limit who sees your last seen first: online can then follow it.".into();
        } else {
            setting.choices = vec![Everyone, last];
            setting.note = "Everyone, or the same people as last seen.".into();
        }
        return Some(setting);
    }
    setting.audience = audience(value)?;
    setting.choices = match key {
        PrivacyKey::ReadReceipts => vec![Everyone, Nobody],
        // WhatsApp takes "nobody" for groups without an error and does not
        // keep it (seen live, 2026-12-24).
        PrivacyKey::Calls | PrivacyKey::Messages | PrivacyKey::Groups => {
            vec![Everyone, Contacts]
        }
        _ => vec![Everyone, Contacts, Nobody],
    };
    match key {
        PrivacyKey::ReadReceipts => {
            setting.note = "Without them you do not see others' either. \
                            Groups always have them."
                .into();
        }
        PrivacyKey::Calls => {
            setting.note = "Calls from people you do not know can be silenced.".into();
        }
        _ => {}
    }
    if *value == Value::ContactBlacklist {
        setting.also = "But for some contacts, chosen on your phone. \
                        Another choice here ends that."
            .into();
    }
    Some(setting)
}

/// What WhatsApp is told for an audience.
fn value(key: PrivacyKey, audience: Audience) -> Value {
    match (key, audience) {
        (_, Audience::Everyone) => Value::All,
        (PrivacyKey::Online, _) => Value::MatchLastSeen,
        (PrivacyKey::Calls, Audience::Contacts) => Value::Known,
        (_, Audience::Contacts) => Value::Contacts,
        (_, Audience::Nobody) => Value::None,
    }
}

impl WhatsApp {
    pub async fn privacy(&self) -> Result<Vec<PrivacySetting>, Error> {
        let client = self.ready_client().await?;
        let all = client.fetch_privacy_settings().await.map_err(wa_error)?;
        Ok(SETTINGS
            .iter()
            .filter_map(|(key, category)| setting(&all, *key, category))
            .collect())
    }

    pub async fn set_privacy(
        &self,
        key: PrivacyKey,
        rule: &PrivacyRule,
    ) -> Result<PrivacySetting, Error> {
        let unknown = || Error::Unsupported("WhatsApp has no such setting".into());
        if !rule.always.is_empty() || !rule.never.is_empty() {
            return Err(Error::Unsupported(
                "People are named for this on the phone only".into(),
            ));
        }
        let (_, category) = SETTINGS
            .iter()
            .find(|(known, _)| *known == key)
            .ok_or_else(unknown)?;
        let client = self.ready_client().await?;
        let all = client.fetch_privacy_settings().await.map_err(wa_error)?;
        let now = setting(&all, key, category).ok_or_else(unknown)?;
        // As it is already: said again it would end the exceptions.
        if now.audience == rule.audience {
            return Ok(now);
        }
        if !now.choices.contains(&rule.audience) {
            return Err(Error::Unsupported(
                "WhatsApp does not have that choice".into(),
            ));
        }
        let wanted = value(key, rule.audience);
        client
            .set_privacy_setting(category.clone(), wanted.clone())
            .await
            .map_err(wa_error)?;
        // It may take a choice without an error and not keep it.
        let mut kept = None;
        for wait in [0, 2] {
            tokio::time::sleep(std::time::Duration::from_secs(wait)).await;
            let all = client.fetch_privacy_settings().await.map_err(wa_error)?;
            kept = setting(&all, key, category);
            if kept.as_ref().map(|one| one.audience) == Some(rule.audience) {
                break;
            }
        }
        let set = kept.ok_or_else(unknown)?;
        if set.audience != rule.audience {
            return Err(Error::Unsupported(
                "WhatsApp did not keep that choice".into(),
            ));
        }
        if key == PrivacyKey::ReadReceipts {
            // The library reads this when it connects, and would send
            // receipts until the next time.
            let kept = client.persistence_manager();
            kept.process_command(DeviceCommand::SetReadReceiptsDisabled(
                wanted == Value::None,
            ))
            .await;
            kept.flush().await.map_err(wa_error)?;
        }
        Ok(set)
    }

    /// Those the account blocked, the last one first.
    pub async fn blocked(&self) -> Result<Vec<Named>, Error> {
        let client = self.ready_client().await?;
        let mut listed = client.blocking().get_blocklist().await.map_err(wa_error)?;
        listed.sort_by_key(|entry| std::cmp::Reverse(entry.timestamp));
        self.inner
            .store
            .read(|db| {
                listed
                    .iter()
                    .map(|entry| {
                        let user = view::person_key(db, &ids::bare(&entry.jid).to_string())?;
                        let name = view::person_name(db, &user)?;
                        Ok(Named { user, name })
                    })
                    .collect()
            })
            .map_err(store_error)
    }
}

impl Accounts {
    pub async fn privacy(&self, id: &str) -> Result<Vec<PrivacySetting>, String> {
        let live = self.live(id).await?;
        let all = live.whatsapp.privacy().await;
        all.map_err(|error| error.to_string())
    }

    pub async fn set_privacy(
        &self,
        id: &str,
        key: PrivacyKey,
        rule: PrivacyRule,
    ) -> Result<PrivacySetting, String> {
        let live = self.live(id).await?;
        let set = live.whatsapp.set_privacy(key, &rule).await;
        set.map_err(|error| error.to_string())
    }

    /// WhatsApp answers the whole list at once.
    pub async fn blocked(&self, id: &str) -> Result<BlockedPage, String> {
        let live = self.live(id).await?;
        let blocked = live.whatsapp.blocked().await;
        Ok(BlockedPage {
            blocked: blocked.map_err(|error| error.to_string())?,
            next: None,
        })
    }

    pub async fn unblock(&self, id: &str, user: &str) -> Result<(), String> {
        let live = self.live(id).await?;
        let jid = ids::parse(user).ok_or("This is nobody on WhatsApp")?;
        let done = live.whatsapp.set_blocked(&jid, false).await;
        done.map_err(|error| error.to_string())
    }

    pub async fn new_chat_timer(&self, id: &str) -> Result<i32, String> {
        let live = self.live(id).await?;
        let timer = live.whatsapp.new_chat_timer().await;
        timer.map_err(|error| error.to_string())
    }

    pub async fn set_new_chat_timer(&self, id: &str, seconds: i32) -> Result<i32, String> {
        let live = self.live(id).await?;
        let set = live.whatsapp.set_new_chat_timer(seconds).await;
        set.map_err(|error| error.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use whatsapp_rust::wacore::iq::privacy::PrivacySetting as Told;

    fn told(settings: &[(Category, Value)]) -> PrivacySettingsResponse {
        PrivacySettingsResponse {
            settings: settings
                .iter()
                .map(|(category, value)| Told {
                    category: category.clone(),
                    value: value.clone(),
                })
                .collect(),
        }
    }

    #[test]
    fn exceptions_made_on_the_phone_are_told_and_not_named() {
        let all = told(&[(Category::Profile, Value::ContactBlacklist)]);
        let photo = setting(&all, PrivacyKey::Photo, &Category::Profile).unwrap();
        assert_eq!(photo.audience, Audience::Contacts);
        assert!(!photo.also.is_empty() && !photo.names_never);
        // What WhatsApp does not name is not shown.
        assert!(setting(&all, PrivacyKey::Messages, &Category::Messages).is_none());
    }

    #[test]
    fn online_is_for_everyone_or_follows_last_seen() {
        let online = |last, value| {
            let all = told(&[(Category::Last, last), (Category::Online, value)]);
            let shown = setting(&all, PrivacyKey::Online, &Category::Online).unwrap();
            (shown.audience, shown.choices)
        };
        use Audience::{Contacts, Everyone, Nobody};
        assert_eq!(online(Value::All, Value::MatchLastSeen), (Everyone, vec![]));
        assert_eq!(
            online(Value::None, Value::MatchLastSeen),
            (Nobody, vec![Everyone, Nobody])
        );
        assert_eq!(
            online(Value::Contacts, Value::All),
            (Everyone, vec![Everyone, Contacts])
        );
    }

    #[test]
    fn nobody_is_not_offered_for_groups_as_whatsapp_does_not_keep_it() {
        let all = told(&[(Category::GroupAdd, Value::All)]);
        let groups = setting(&all, PrivacyKey::Groups, &Category::GroupAdd).unwrap();
        assert_eq!(groups.choices, vec![Audience::Everyone, Audience::Contacts]);
    }

    #[test]
    fn whatsapp_takes_every_choice_that_is_offered() {
        for (key, category) in &SETTINGS {
            for first in [Value::All, Value::None, Value::Contacts] {
                let all = told(&[(Category::Last, Value::Contacts), (category.clone(), first)]);
                let Some(shown) = setting(&all, *key, category) else {
                    continue;
                };
                for choice in shown.choices {
                    let value = value(*key, choice);
                    assert!(category.is_valid_value(&value), "{key:?} {value:?}");
                }
            }
        }
    }
}
