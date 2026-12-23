//! What Instagram keeps of the account's settings that this app can change:
//! whether it shows when it is online. The website's settings for messages
//! are pages of their own, not built here.

use crm_chat_core::{Audience, PrivacyKey, PrivacyRule, PrivacySetting};
use crm_chat_network::{Error, Privacy, Result};

use crate::page::Accounts;

/// The website's own words say so of who sees it, and of what else is off.
const WHO: &str = "People you follow and anyone you message see when you are \
                   online or last were. Turned off, you do not see it of \
                   others either.";

fn setting(on: bool) -> PrivacySetting {
    PrivacySetting {
        key: PrivacyKey::ActivityStatus,
        audience: if on {
            Audience::Contacts
        } else {
            Audience::Nobody
        },
        choices: vec![Audience::Contacts, Audience::Nobody],
        always: Vec::new(),
        never: Vec::new(),
        names_always: false,
        names_never: false,
        also: String::new(),
        note: WHO.into(),
    }
}

#[cfg_attr(not(target_os = "emscripten"), crm_chat_network::async_trait)]
#[cfg_attr(target_os = "emscripten", crm_chat_network::async_trait(?Send))]
impl Privacy for Accounts {
    fn names_people(&self) -> bool {
        false
    }

    async fn privacy(&self, id: &str) -> Result<Vec<PrivacySetting>> {
        Ok(vec![setting(self.activity_shown(id).await?)])
    }

    async fn set_privacy(
        &self,
        id: &str,
        key: PrivacyKey,
        rule: PrivacyRule,
    ) -> Result<PrivacySetting> {
        let on = match (key, rule.audience) {
            (PrivacyKey::ActivityStatus, Audience::Contacts) => true,
            (PrivacyKey::ActivityStatus, Audience::Nobody) => false,
            _ => return Err(Error::new("Instagram has no such setting here")),
        };
        if !rule.always.is_empty() || !rule.never.is_empty() {
            return Err(Error::new("Instagram names nobody for this"));
        }
        self.show_activity(id, on).await?;
        Ok(setting(on))
    }
}
