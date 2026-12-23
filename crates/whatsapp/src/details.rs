//! The account's own name, which people who have not written it down see
//! beside its messages (WhatsApp's "push name"), and its number and
//! username. The name goes to every device of the account; others learn of
//! it with what the account sends next. A username is chosen on the phone.

use crm_chat_core::{DetailChange, DetailKey, OwnDetails};
use whatsapp_rust::PushNameOutcome;

use crate::page::Accounts;
use crate::{ids, wa_error, Error, WhatsApp};

/// WhatsApp's limit, as its apps have it.
const NAME_MAX: usize = 25;

/// The new name, or why WhatsApp would not take it.
fn checked(change: &DetailChange) -> Result<String, Error> {
    let no = |why: String| Err(Error::Unsupported(why));
    let DetailChange::Name { name, last_name } = change else {
        return no("WhatsApp changes only the name here".into());
    };
    // WhatsApp has one name.
    let name = format!("{} {}", name.trim(), last_name.trim());
    let name = name.trim();
    match name.chars().count() {
        0 => no("A name is needed".into()),
        1..=NAME_MAX => Ok(name.to_owned()),
        _ => no(format!("A name has at most {NAME_MAX} characters")),
    }
}

impl WhatsApp {
    async fn own_details(&self) -> Result<OwnDetails, Error> {
        let own = self.inner.own();
        let client = self.ready_client().await?;
        // Few accounts have one; without the answer the rest still shows.
        let username = match client.mex().get_username().await {
            Ok(known) => known.and_then(|known| known.username).unwrap_or_default(),
            Err(error) => {
                log::info!("whatsapp: the own username: {error}");
                String::new()
            }
        };
        Ok(OwnDetails {
            name: own.name,
            username,
            number: own.pn.as_ref().map(ids::phone).unwrap_or_default(),
            can: vec![DetailKey::Name],
            name_limit: u32::try_from(NAME_MAX).ok(),
            note: "A username is chosen in WhatsApp on your phone".into(),
            ..OwnDetails::default()
        })
    }

    async fn set_name(&self, name: &str) -> Result<(), Error> {
        let client = self.ready_client().await?;
        let set = client.profile().set_push_name(name).await;
        if let PushNameOutcome::SyncPending { source } = set.map_err(wa_error)? {
            // WhatsApp has the name; the account's other devices do not yet.
            log::warn!("whatsapp: telling the other devices the name: {source}");
            let again = client.profile().sync_push_name(name).await;
            again.map_err(wa_error)?;
        }
        self.inner.renamed(name)?;
        // The name went out as a sign of being here, which it may not be.
        self.inner.tell_presence(&client).await
    }
}

impl Accounts {
    pub async fn own_details(&self, id: &str) -> Result<OwnDetails, String> {
        let live = self.live(id).await?;
        let details = live.whatsapp.own_details().await;
        details.map_err(|error| error.to_string())
    }

    pub async fn change_details(
        &self,
        id: &str,
        change: &DetailChange,
    ) -> Result<OwnDetails, String> {
        let name = checked(change).map_err(|error| error.to_string())?;
        let live = self.live(id).await?;
        let set = live.whatsapp.set_name(&name).await;
        set.map_err(|error| error.to_string())?;
        self.own_details(id).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_is_one_and_short() {
        let named = |name: &str, last_name: &str| {
            checked(&DetailChange::Name {
                name: name.into(),
                last_name: last_name.into(),
            })
        };
        assert_eq!(named(" Ann ", "").unwrap(), "Ann");
        assert_eq!(named("Ann", " Riverside").unwrap(), "Ann Riverside");
        assert!(named(" ", "").is_err());
        assert!(named(&"a".repeat(NAME_MAX + 1), "").is_err());
        assert!(checked(&DetailChange::Birthday { birthday: None }).is_err());
    }
}
