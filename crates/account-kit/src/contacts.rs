//! Contacts: sending one, the network's own list, and the chat with one.

use crm_chat_core::{ChatPreview, Contact, Message, SendOptions};
use crm_chat_network::{async_trait, vocabulary, Contacts, Error, Result};

use crate::accounts::{first, local, Accounts, Draft};
use crate::protocol::Protocol;

#[async_trait]
impl<P: Protocol> Contacts for Accounts<P> {
    async fn send_contact(
        &self,
        id: &str,
        chat_id: &str,
        contact: &Contact,
        options: &SendOptions,
    ) -> Result<Message> {
        if options.schedule.is_some() {
            return Err(Error::unsupported(vocabulary::SCHEDULED));
        }
        if contact.phones.iter().all(|phone| phone.trim().is_empty()) {
            return Err(Error::new("A contact needs a number"));
        }
        let live = self.live(id)?;
        let draft = Draft {
            // Who it is here is nothing for others.
            contacts: vec![Contact {
                user: String::new(),
                ..contact.clone()
            }],
            ..Draft::default()
        };
        let sent = self.send(&live, local(id, chat_id)?, draft).await?;
        first(sent)
    }

    async fn contacts(&self, id: &str) -> Result<Vec<Contact>> {
        let mut contacts = self.live(id)?.client.contacts().await?;
        contacts.sort_by_key(|contact| contact.name.to_lowercase());
        Ok(contacts)
    }

    async fn contact_chat(&self, id: &str, contact: &Contact) -> Result<Option<ChatPreview>> {
        let live = self.live(id)?;
        let Some(chat) = live.client.contact_chat(contact).await? else {
            return Ok(None);
        };
        let state = live.hub.state();
        let Some(row) = state.store.chat(&chat)? else {
            return Ok(None);
        };
        live.hub.preview(&state, &row).map(Some)
    }
}
