//! The network's contact list, and contacts sent as its own: a vCard file,
//! which goes out as any other file does ([`crm_chat_network::Contacts`]).

use crm_chat_core::{ChatPreview, Contact, MediaKind, Message, SendOptions};
use crm_chat_network::{async_trait, vocabulary, Contacts, Error, Result};

use crate::accounts::{local, Accounts};
use crate::files;
use crate::protocol::{OutFile, Protocol};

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
        let live = self.live(id)?;
        let file = card(contact)?;
        self.send(&live, local(id, chat_id)?, "", None, Some(file))
            .await
    }

    async fn contacts(&self, id: &str) -> Result<Vec<Contact>> {
        self.live(id)?.client.contact_list().await
    }

    async fn contact_chat(&self, id: &str, contact: &Contact) -> Result<Option<ChatPreview>> {
        let live = self.live(id)?;
        let Some(chat) = live.client.contact_chat(contact).await? else {
            return Ok(None);
        };
        let state = live.hub.state();
        match state.store.chat(&chat)? {
            Some(row) => Ok(Some(live.hub.preview(&state, &row)?)),
            None => Err(Error::new("The chat did not open")),
        }
    }
}

fn card(contact: &Contact) -> Result<OutFile> {
    if contact.phones.iter().all(|phone| phone.trim().is_empty()) {
        return Err(Error::new("A contact needs a number"));
    }
    Ok(OutFile {
        kind: MediaKind::Document,
        name: files::safe_name(&format!("{}.vcf", contact.shown())),
        mime: "text/vcard".to_owned(),
        bytes: format!("{}\r\n", contact.vcard(false)).into_bytes(),
        width: 0,
        height: 0,
        duration: 0,
        waveform: Vec::new(),
        thumb: None,
    })
}
