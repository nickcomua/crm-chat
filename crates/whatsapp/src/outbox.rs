//! Messages written while the client was not connected. A send keeps them
//! in the store as [`Receipt::Pending`] (the page draws them as sending),
//! and once the session is up again they go out, oldest first, under the
//! ids they were given: WhatsApp keeps one message per id, so one that went
//! out before a drop cut the ack does not come twice. They outlive the
//! process: the first connection of the next start sends what is left.

use std::sync::Arc;

use whatsapp_rust::prelude::{Client, MessageId};
use whatsapp_rust::waproto::codec;
use whatsapp_rust::{SendOptions, SendRequest};

use crate::model::{Receipt, Update};
use crate::session::{store_error, Ack, Inner};
use crate::store::MessageRow;
use crate::{ids, view, Error, ACK_WAIT, SESSION_WAIT};

/// Sends what waits, in the background.
pub(crate) fn flush_later(inner: &Arc<Inner>) {
    let inner = inner.clone();
    tokio::spawn(async move {
        if let Err(error) = flush(&inner).await {
            log::warn!("whatsapp: waiting messages: {error}");
        }
    });
}

/// Sends what waits while the session is up. One flush at a time; a send
/// that fails leaves the rest for the next connection.
async fn flush(inner: &Arc<Inner>) -> Result<(), Error> {
    let _one = inner.outbox.lock().await;
    let client = inner.client()?;
    if !client.is_logged_in() {
        // Still coming up: the connection's own flush follows.
        let _ = client.wait_for_session_ready(SESSION_WAIT).await;
    }
    loop {
        if !client.is_logged_in() {
            return Ok(());
        }
        // What a restriction covers waits on, until its end.
        let waiting: Vec<_> = inner
            .store
            .read(|db| db.pending())
            .map_err(store_error)?
            .into_iter()
            .filter(|row| inner.may_send(Some(&row.chat)).is_ok())
            .collect();
        if waiting.is_empty() {
            return Ok(());
        }
        for row in waiting {
            send(inner, &client, row).await?;
        }
    }
}

async fn send(inner: &Arc<Inner>, client: &Arc<Client>, row: MessageRow) -> Result<(), Error> {
    let message = codec::message_decode(&row.body).map_err(wa_error)?;
    let jid = ids::parse(&row.chat).ok_or_else(|| Error::NoChat(row.chat.clone()))?;
    let id = MessageId::new(&row.id).map_err(wa_error)?;
    client
        .send(
            SendRequest::new(&jid, message)
                .with_options(SendOptions::default().with_message_id(id)),
        )
        .await
        .map_err(wa_error)?;
    let (receipt, ts) = match inner.acks.wait(&row.id, ACK_WAIT).await {
        // Refused for good: no longer waiting, and not sent either.
        Some(Ack {
            refused: Some(code),
            ..
        }) => {
            log::warn!("whatsapp: a waiting message was refused (error {code})");
            if code == crate::limits::STRANGER_REFUSED {
                let _ = inner.ask_time_lock(client).await;
            }
            (Receipt::None, row.ts)
        }
        Some(Ack { at, .. }) => (Receipt::Sent, at.unwrap_or_else(view::now)),
        // The connection dropped first: it still waits, for the next one.
        None if !client.is_logged_in() => return Ok(()),
        None => (Receipt::Sent, view::now()),
    };
    let updates = inner
        .store
        .write(|db| {
            if !db.went_out(&row.chat, &row.id, receipt, ts)? {
                return Ok(None);
            }
            let Some(mut chat) = db.chat(&row.chat)? else {
                return Ok(None);
            };
            chat.last_ts = chat.last_ts.max(ts);
            db.put_chat(&chat)?;
            let Some(sent) = db.message(&row.chat, &row.id)? else {
                return Ok(None);
            };
            let kind = chat.kind;
            Ok(Some((
                view::message(db, &sent, kind)?,
                view::chat(db, &chat)?,
            )))
        })
        .map_err(store_error)?;
    if let Some((message, chat)) = updates {
        inner.emit(Update::Sent {
            message: Box::new(message),
        });
        inner.emit(Update::Chat { chat });
    }
    Ok(())
}

fn wa_error(error: impl std::fmt::Display) -> Error {
    Error::WhatsApp(error.to_string())
}
