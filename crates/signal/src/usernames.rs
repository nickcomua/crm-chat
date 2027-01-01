//! Finding someone by their Signal username, `name.42`, or by the link to
//! it. Signal says which account has it, and nothing else of them: until
//! they answer, the username is all this account knows.

use crm_chat_core::Person;
use crm_chat_network::{Error, Result};
use presage::libsignal_service::prelude::Uuid;
use presage::libsignal_service::protocol::{Aci, Username};
use presage::store::Thread;
use url::Url;

use crate::client::{say, Worker};
use crate::convert::chat_id;
use crate::groups::{open_socket, refused_lookup};
use crate::own_username;

/// What someone's username is kept under.
pub fn username_key(user: &str) -> String {
    format!("username/{user}")
}

/// What a search asks for by username.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Asked {
    Username(String),
    Link(Url),
}

/// `None`: the search is for a name or a number.
pub fn asked(query: &str) -> Option<Asked> {
    let query = query.trim();
    if let Ok(link) = Url::parse(query) {
        let to_username = link.host_str() == Some("signal.me")
            && link.fragment().is_some_and(|rest| rest.starts_with("eu/"));
        return to_username.then_some(Asked::Link(link));
    }
    let name = query.strip_prefix('@').unwrap_or(query);
    Username::new(name).ok()?;
    Some(Asked::Username(name.to_owned()))
}

impl Worker {
    /// Who has a username; `None` when nobody does. They are kept, without
    /// a chat in the list.
    pub(crate) async fn by_username(&self, asked: Asked) -> Result<Option<Person>> {
        if let Asked::Username(name) = &asked {
            let (own, _) = own_username::username(&self.hub);
            if own.eq_ignore_ascii_case(name) {
                return self.myself().map(Some);
            }
        }
        let name = match asked {
            Asked::Username(name) => name,
            Asked::Link(link) => {
                let mut socket = open_socket().await?;
                let found = Box::pin(socket.look_up_username_link(&link)).await;
                match found.map_err(refused_lookup)? {
                    Some(name) => name.to_string(),
                    None => return Ok(None),
                }
            }
        };
        let mut manager = self.manager().await.map_err(|error| say(&error))?;
        let found = Box::pin(manager.lookup_username(&name)).await;
        let Some(who) = found.map_err(|error| say(&error))? else {
            return Ok(None);
        };
        let who = Uuid::from(who);
        if who == self.me {
            return self.myself().map(Some);
        }
        let thread = Thread::Contact(Aci::from(who).into());
        let id = chat_id(&thread);
        self.hub.keep(&username_key(&id), &name)?;
        if self.hub.find_chat(&id)?.is_none() {
            self.open_chat(&thread)?;
            self.hub.chat(&id, |chat| {
                chat.quiet = true;
                chat.title.clone_from(&name);
            })?;
        }
        let row = self.hub.find_chat(&id)?;
        let row = row.ok_or_else(|| Error::new("The chat did not open"))?;
        Ok(Some(self.person_of(&row)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::phone;
    use crate::store::SignalStore;
    use crm_chat_account_kit::Hub;
    use crm_chat_core::Relation;

    /// None of it asks Signal.
    #[tokio::test]
    async fn whoever_looks_for_themselves_is_told_so() {
        let me = Uuid::from_u128(1);
        let name = format!("crm-signal-myself-{}", std::process::id());
        let dir = std::env::temp_dir().join(name);
        let hub = Hub::for_test("signal", &dir, &me.to_string()).expect("a hub");
        phone::note_username(&hub, "Ada.42", "https://signal.me/#eu/AAAA").expect("kept");
        let worker = Worker::new(&dir, SignalStore::registered(me), hub, me);
        let name = asked("@ada.42").expect("a username");
        let by_name = worker.by_username(name).await.expect("found");
        let number = "+15550100".parse().expect("a number");
        let by_number = worker.by_number(number).await.expect("found");
        for found in [by_name.expect("somebody"), by_number] {
            assert_eq!((&*found.name, &*found.username), ("Note to Self", "Ada.42"));
            assert_eq!((found.relation, found.actions), (Relation::Me, vec![]));
            assert_eq!(found.chat_id, None, "not put in the list by a search");
        }
        // One that is in the list stays there.
        let own = me.to_string();
        worker
            .hub
            .chat(&own, |row| row.quiet = false)
            .expect("shown");
        assert_eq!(worker.myself().expect("me").chat_id, Some(own));
        std::fs::remove_dir_all(&dir).expect("removed");
    }

    #[test]
    fn a_username_is_told_from_a_name_and_a_number() {
        let name = |name: &str| Some(Asked::Username(name.to_owned()));
        assert_eq!(asked(" @ada_example.42 "), name("ada_example.42"));
        assert_eq!(asked("ada.01"), name("ada.01"));
        for other in [
            "Ada",
            "Ada Example",
            "+1 555 0100",
            "15.55",
            "ada.x",
            "a.b.12",
        ] {
            assert_eq!(asked(other), None, "{other}");
        }
        let link = "https://signal.me/#eu/AAAA";
        assert_eq!(
            asked(link),
            Some(Asked::Link(Url::parse(link).expect("a link")))
        );
        assert_eq!(asked("https://signal.me/#p/+15550100"), None);
        assert_eq!(asked("https://example.com/#eu/AAAA"), None);
    }
}
