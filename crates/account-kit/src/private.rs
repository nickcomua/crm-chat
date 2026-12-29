//! Reading that only this account learns of ([`PrivateReading`]). The rows
//! kept here say what is read, so a network has nothing to do for it but,
//! where it can, to tell the account's other devices.

use crm_chat_network::{async_trait, PrivateReading, Result};

use crate::accounts::{local, Accounts};
use crate::protocol::Protocol;

#[async_trait]
impl<P: Protocol> PrivateReading for Accounts<P> {
    async fn read_privately(&self, id: &str, chat_id: &str, message_ids: &[String]) -> Result<()> {
        let live = self.live(id)?;
        let chat = local(id, chat_id)?;
        let Some(row) = live.hub.find_chat(chat)? else {
            return Ok(());
        };
        let whole = message_ids.is_empty();
        let mut upto = 0;
        for id in message_ids {
            let message = live.hub.find_message(chat, id)?;
            upto = upto.max(message.map_or(0, |message| message.at));
        }
        let mut read = live.hub.state().store.received_after(chat, row.read_in)?;
        if whole {
            // The network may name a newer one than is held.
            upto = read.last().map_or(0, |last| last.at).max(row.date);
        }
        read.retain(|message| message.at <= upto);
        if upto <= row.read_in && row.unread == 0 && !row.marked_unread {
            return Ok(());
        }
        live.hub.chat(chat, |row| {
            row.read_in = row.read_in.max(upto);
            row.read_here = row.read_here.max(upto);
            row.unread = 0;
            row.marked_unread = false;
        })?;
        match read.last().cloned() {
            Some(newest) => live.outbox.read(chat, newest, read, true).await,
            None => Ok(()),
        }
    }

    fn syncs(&self) -> bool {
        self.protocol.features().private_sync
    }
}
