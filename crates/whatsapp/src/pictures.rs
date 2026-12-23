//! The pictures of people, groups and channels: one on every row of the chat
//! list.
//!
//! As WhatsApp Web does, a picture is asked for when its row is seen, not
//! for every chat at the start: the page asks for a row's file then. Until
//! WhatsApp was asked, a chat is taken to have a picture; one that has none,
//! or hides it from this account, is remembered as such and asked about again
//! after [`NONE_KEPT`]. A picture on this device is used for [`FOUND_KEPT`]
//! without asking, and while WhatsApp cannot be reached.
//!
//! The questions go one after another, [`BETWEEN`] apart. When WhatsApp says
//! there were too many, none goes until the time it names is over. Pictures
//! that did not come are offered to the page again then, and after the next
//! connection.
//!
//! WhatsApp tells of changes (`<notification type="picture">`): the row gets
//! a new file number then, so the page does not show the one it holds.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use whatsapp_rust::http::{HttpClient, HttpRequest};
use whatsapp_rust::prelude::{Client, Jid};
use whatsapp_rust::request::IqError;
use whatsapp_rust::{
    ContactError, ProfilePictureRequest, ProfilePictureTarget, ProfilePictureType,
};

use crate::live;
use crate::session::{store_error, Inner};
use crate::store::Db;
use crate::{ids, io_error, parse_chat, view, wa_error, ChatKind, Error, WhatsApp};

/// File numbers of pictures are kept under `photo:<chat>`, the picture's size
/// as the "message": `preview` or `image`, and `@<n>` after the n-th change.
pub(crate) const PHOTO: &str = "photo:";
const PREVIEW: &str = "preview";
const FULL: &str = "image";

/// How long a picture on this device is used without asking for a newer one.
const FOUND_KEPT: i64 = 24 * 60 * 60;
/// How long a chat without a picture is not asked about.
const NONE_KEPT: i64 = 7 * 24 * 60 * 60;
/// The least time between two questions.
const BETWEEN: Duration = Duration::from_millis(100);
/// How long no question goes after "too many", when WhatsApp names no time.
const HELD: i64 = 10 * 60;
/// WhatsApp's answer to too many questions.
const TOO_MANY: u16 = 429;
/// Where a channel's picture is: WhatsApp gives only its path.
const PICTURES_HOST: &str = "https://pps.whatsapp.net";

/// The questions about pictures on their way.
#[derive(Default)]
pub(crate) struct Pictures {
    turn: tokio::sync::Mutex<()>,
    /// Until when (Unix seconds) none may go.
    held_until: AtomicI64,
    /// The chats whose picture did not come.
    missed: Mutex<HashSet<String>>,
}

/// A picture as WhatsApp answers it.
struct Found {
    id: String,
    url: String,
}

/// The file number of a chat's picture in a size, as of its last change.
fn numbered(db: &Db<'_>, chat: &str, size: &str, change: i64) -> rusqlite::Result<i64> {
    let size = if change == 0 {
        size.to_owned()
    } else {
        format!("{size}@{change}")
    };
    db.file_id(&format!("{PHOTO}{chat}"), &size)
}

/// The file number of the picture on a chat's row; `None` when it has none.
pub(crate) fn on_row(db: &Db<'_>, chat: &str, now: i64) -> rusqlite::Result<Option<i64>> {
    let change = match db.picture(chat)? {
        Some(known) if known.id.as_deref() == Some("") && now - known.at < NONE_KEPT => {
            return Ok(None)
        }
        Some(known) => known.change,
        None => 0,
    };
    numbered(db, chat, PREVIEW, change).map(Some)
}

/// Where a picture is kept on this device.
fn kept_at(dir: &Path, jid: &Jid, size: &str, id: &str) -> PathBuf {
    let safe =
        |text: &str| -> String { text.chars().filter(|c| c.is_ascii_alphanumeric()).collect() };
    dir.join(format!(
        "picture-{}-{}-{}.jpg",
        safe(&jid.user),
        safe(size),
        safe(id)
    ))
}

fn is_here(path: &Path) -> bool {
    std::fs::metadata(path).is_ok_and(|file| file.len() > 0)
}

/// How long to ask nothing after this error, if it says there were too many.
fn hold_after(error: &ContactError) -> Option<i64> {
    match error {
        ContactError::Iq(IqError::ServerError { code, backoff, .. }) if *code == TOO_MANY => {
            Some(backoff.map_or(HELD, i64::from))
        }
        _ => None,
    }
}

impl Inner {
    fn missed(&self) -> std::sync::MutexGuard<'_, HashSet<String>> {
        self.pictures
            .missed
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    /// Keeps what a chat's picture is now (`None`: it has none), and tells
    /// the page when its row shows another one. `heard`: from a notice, not
    /// from the answer to the page's own question.
    fn picture_is(&self, chat: &str, id: Option<&str>, heard: bool) -> Result<(), Error> {
        let update = self
            .store
            .write(|db| {
                if db.keep_picture(chat, id.unwrap_or_default(), view::now(), heard)? {
                    live::chat_update(db, chat)
                } else {
                    Ok(None)
                }
            })
            .map_err(store_error)?;
        if let Some(update) = update {
            self.emit(update);
        }
        Ok(())
    }

    /// Someone, or a group, has another picture now, or none.
    pub(crate) fn picture_changed(&self, jid: &Jid, id: Option<&str>) -> Result<(), Error> {
        let chat = self
            .store
            .read(|db| view::chat_key(db, jid))
            .map_err(store_error)?;
        self.picture_is(&chat, id, true)
    }

    /// Offers the page the pictures that did not come, under new numbers: it
    /// asks for a file once.
    pub(crate) fn offer_missed_pictures(&self) -> Result<(), Error> {
        let missed: Vec<String> = self.missed().drain().collect();
        if missed.is_empty() {
            return Ok(());
        }
        let updates = self
            .store
            .write(|db| {
                let mut updates = Vec::new();
                for chat in &missed {
                    db.renumber_picture(chat)?;
                    updates.extend(live::chat_update(db, chat)?);
                }
                Ok(updates)
            })
            .map_err(store_error)?;
        for update in updates {
            self.emit(update);
        }
        Ok(())
    }

    /// Asks nothing about pictures for `seconds`, then offers the missed.
    fn hold_pictures(self: &Arc<Self>, seconds: i64) {
        self.pictures
            .held_until
            .store(view::now() + seconds, Ordering::Relaxed);
        let inner = Arc::downgrade(self);
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_secs(seconds.unsigned_abs() + 1)).await;
            if let Some(inner) = inner.upgrade() {
                if let Err(error) = inner.offer_missed_pictures() {
                    log::warn!("whatsapp: pictures: {error}");
                }
            }
        });
    }
}

impl WhatsApp {
    /// Asks WhatsApp for a picture; `None` when there is none or it is hidden
    /// from this account.
    async fn ask_picture(&self, jid: &Jid, full: bool) -> Result<Option<Found>, Error> {
        let client = self.ready_client().await?;
        let _turn = self.inner.pictures.turn.lock().await;
        if view::now() < self.inner.pictures.held_until.load(Ordering::Relaxed) {
            return Err(Error::WhatsApp(
                "WhatsApp gives no more pictures for a while".into(),
            ));
        }
        let found = if ids::chat_kind(jid, &self.inner.own().jids()) == Some(ChatKind::Channel) {
            channel_picture(&client, jid, full).await
        } else {
            let target = if jid.server == whatsapp_rust::Server::Group {
                ProfilePictureTarget::Group(jid)
            } else {
                ProfilePictureTarget::Contact(jid)
            };
            let size = if full {
                ProfilePictureType::Full
            } else {
                ProfilePictureType::Preview
            };
            match client
                .pictures()
                .lookup(ProfilePictureRequest::new(target, size))
                .await
            {
                Ok(answer) => Ok(answer.into_found().map(|found| Found {
                    id: found.id,
                    url: found.url,
                })),
                Err(error) => {
                    if let Some(seconds) = hold_after(&error) {
                        self.inner.hold_pictures(seconds);
                    }
                    Err(wa_error(error))
                }
            }
        };
        tokio::time::sleep(BETWEEN).await;
        found
    }

    fn picture_key(&self, jid: &Jid) -> Result<String, Error> {
        self.inner
            .store
            .read(|db| view::chat_key(db, jid))
            .map_err(store_error)
    }

    /// The file number of someone's small picture, asking WhatsApp whether
    /// there is one.
    pub(crate) async fn small_picture(&self, jid: &Jid) -> Result<Option<i64>, Error> {
        let key = self.picture_key(jid)?;
        let found = self.ask_picture(jid, false).await?;
        self.inner
            .picture_is(&key, found.as_ref().map(|found| found.id.as_str()), false)?;
        self.inner
            .store
            .write(|db| on_row(db, &key, view::now()))
            .map_err(store_error)
    }

    /// The current picture of a person or group, large: its id and file
    /// number; none when they have none or do not show it.
    pub async fn pictures_of(&self, jid: &Jid) -> Result<Vec<(String, i64)>, Error> {
        let key = self.picture_key(jid)?;
        let found = self.ask_picture(jid, true).await?;
        self.inner
            .picture_is(&key, found.as_ref().map(|found| found.id.as_str()), false)?;
        let Some(found) = found else {
            return Ok(Vec::new());
        };
        let file = self
            .inner
            .store
            .write(|db| {
                let change = db.picture(&key)?.map_or(0, |known| known.change);
                numbered(db, &key, FULL, change)
            })
            .map_err(store_error)?;
        Ok(vec![(found.id, file)])
    }

    /// Where a picture (`photo:<key>`, its size) is in `dir`: fetched when it
    /// is not there yet, or may be an old one.
    pub(crate) async fn download_picture(
        &self,
        key: &str,
        size: &str,
        dir: &Path,
    ) -> Result<PathBuf, Error> {
        let jid = parse_chat(key)?;
        let size = size.split('@').next().unwrap_or(size);
        let known = self
            .inner
            .store
            .read(|db| db.picture(key))
            .map_err(store_error)?
            .and_then(|known| Some((known.id.filter(|id| !id.is_empty())?, known.at)));
        let here = known
            .as_ref()
            .map(|(id, _)| kept_at(dir, &jid, size, id))
            .filter(|path| is_here(path));
        if let (Some((_, at)), Some(path)) = (&known, &here) {
            if view::now() - at < FOUND_KEPT {
                return Ok(path.clone());
            }
        }
        match self.fetch_picture(key, &jid, size, dir).await {
            Ok(path) => Ok(path),
            Err(Error::NoMedia) => Err(Error::NoMedia),
            Err(error) => {
                if let Some(path) = here {
                    return Ok(path);
                }
                self.inner.missed().insert(key.to_owned());
                Err(error)
            }
        }
    }

    async fn fetch_picture(
        &self,
        key: &str,
        jid: &Jid,
        size: &str,
        dir: &Path,
    ) -> Result<PathBuf, Error> {
        let found = self.ask_picture(jid, size == FULL).await?;
        self.inner
            .picture_is(key, found.as_ref().map(|found| found.id.as_str()), false)?;
        let found = found.ok_or(Error::NoMedia)?;
        let path = kept_at(dir, jid, size, &found.id);
        if is_here(&path) {
            return Ok(path);
        }
        let http = crate::transport::ChromeHttpClient::new().map_err(wa_error)?;
        let response = http
            .execute(HttpRequest::get(found.url))
            .await
            .map_err(wa_error)?;
        if !(200..300).contains(&response.status_code) || response.body.is_empty() {
            return Err(Error::WhatsApp(format!(
                "the picture did not come ({})",
                response.status_code
            )));
        }
        std::fs::create_dir_all(dir).map_err(|error| io_error(dir, error))?;
        let partial = path.with_extension("part");
        std::fs::write(&partial, &response.body).map_err(|error| io_error(&partial, error))?;
        std::fs::rename(&partial, &path).map_err(|error| io_error(&path, error))?;
        Ok(path)
    }
}

/// A channel's picture: its metadata carries the path, which names it too.
async fn channel_picture(client: &Client, jid: &Jid, full: bool) -> Result<Option<Found>, Error> {
    let channel = client
        .newsletter()
        .get_metadata(jid)
        .await
        .map_err(wa_error)?;
    let (small, large) = (channel.preview_url, channel.picture_url);
    let path = if full {
        large.or(small)
    } else {
        small.or(large)
    };
    Ok(path
        .filter(|path| path.starts_with('/'))
        .map(|path| channel_found(&path)))
}

fn channel_found(path: &str) -> Found {
    Found {
        id: path.split('?').next().unwrap_or(path).to_owned(),
        url: format!("{PICTURES_HOST}{path}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::Store;

    const ANN: &str = "15552223333@s.whatsapp.net";

    fn row(store: &Store, now: i64) -> Option<i64> {
        store.write(|db| on_row(db, ANN, now)).expect("a row")
    }

    fn keep(store: &Store, id: &str, at: i64, heard: bool) -> bool {
        store
            .write(|db| db.keep_picture(ANN, id, at, heard))
            .expect("kept")
    }

    #[test]
    fn a_row_has_a_picture_until_it_is_known_to_have_none() {
        let store = Store::memory();
        let first = row(&store, 1_000);
        assert!(first.is_some(), "nobody was asked yet");
        assert_eq!(row(&store, 1_000), first);
        // The page asked, and there is one: the same number holds.
        assert!(!keep(&store, "11", 1_000, false));
        assert_eq!(row(&store, 1_000), first);
        // They took it away.
        assert!(keep(&store, "", 2_000, true));
        assert_eq!(row(&store, 2_000), None);
        assert!(!keep(&store, "", 2_500, true), "nothing new");
        assert_eq!(row(&store, 2_500 + NONE_KEPT - 1), None);
        // After a while it is worth a question again.
        assert!(row(&store, 2_500 + NONE_KEPT).is_some());
    }

    #[test]
    fn another_picture_is_another_number() {
        let store = Store::memory();
        let first = row(&store, 1_000).expect("a number");
        keep(&store, "11", 1_000, false);
        assert!(keep(&store, "12", 2_000, true));
        let second = row(&store, 2_000).expect("a number");
        assert_ne!(first, second);
        assert_eq!(
            store.read(|db| db.file(second)).expect("read"),
            Some((format!("{PHOTO}{ANN}"), "preview@1".to_owned()))
        );
        // One heard of before anybody asked may already have failed to come.
        let other = Store::memory();
        let before = row(&other, 1_000);
        assert!(keep(&other, "11", 1_000, true));
        assert_ne!(row(&other, 1_000), before);
    }

    #[test]
    fn a_missed_picture_gets_a_new_number() {
        let store = Store::memory();
        let first = row(&store, 1_000);
        store.write(|db| db.renumber_picture(ANN)).expect("done");
        let second = row(&store, 1_000);
        assert!(second.is_some());
        assert_ne!(first, second);
        // One known to have none stays so.
        keep(&store, "", 1_000, false);
        store.write(|db| db.renumber_picture(ANN)).expect("done");
        assert_eq!(row(&store, 1_000), None);
    }

    #[test]
    fn a_channel_picture_is_named_by_its_path() {
        let found = channel_found("/v/t61.1-24/1_n.jpg?ccb=1&oh=x");
        assert_eq!(found.id, "/v/t61.1-24/1_n.jpg");
        assert_eq!(
            found.url,
            "https://pps.whatsapp.net/v/t61.1-24/1_n.jpg?ccb=1&oh=x"
        );
        let jid = ids::parse("120363000000000001@newsletter").expect("a jid");
        assert_eq!(
            kept_at(Path::new("/x"), &jid, PREVIEW, &found.id),
            Path::new("/x/picture-120363000000000001-preview-vt611241njpg.jpg")
        );
    }
}
