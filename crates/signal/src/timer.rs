//! Disappearing messages. Signal's own apps erase one when its time is up;
//! here it stays with its files, marked expired (`Hub::expired`): what was
//! sent to the person is theirs (the owner's rule for every network).
//!
//! The time runs from when a message is read, for one's own from when it was
//! sent, as Signal counts it. A file that comes with a timer is fetched when
//! the message comes, without waiting for a tap: the sender may take it off
//! Signal's server, which drops it after some weeks anyway. A new voice message
//! is fetched as well: only its file says how long it is.

use crm_chat_account_kit::model::Message;
use crm_chat_account_kit::Hub;
use crm_chat_core::MediaKind;
use crm_chat_network::Result;
use serde_json::json;

use crate::convert::whole;

/// The timers that run: chat, message, when it ends (milliseconds).
const EXPIRING: &str = "expiring";
/// The files to fetch, each with how often that failed.
const FETCHING: &str = "fetching";
/// A file is given up after this many failures; a tap still asks for it.
const TRIES: u32 = 100;
/// Signal allows this many files in a message.
pub const PARTS: usize = 32;

/// A message's timer in seconds, when it has one.
fn seconds(message: &Message) -> Option<i64> {
    message
        .extra
        .get("timer")
        .and_then(serde_json::Value::as_i64)
}

fn list<T: serde::de::DeserializeOwned>(hub: &Hub, key: &str) -> Vec<T> {
    hub.kept(key)
        .and_then(|kept| serde_json::from_str(&kept).ok())
        .unwrap_or_default()
}

/// The ids of a message and of the rows that hold its other files.
pub fn parts(hub: &Hub, chat: &str, id: &str) -> Result<Vec<String>> {
    let id = whole(id);
    let mut ids = vec![id.to_owned()];
    for part in 2..=PARTS {
        let part = format!("{id}/{part}");
        if hub.find_message(chat, &part)?.is_none() {
            break;
        }
        ids.push(part);
    }
    Ok(ids)
}

/// Starts a message's timer, counted from `from` (milliseconds). One that
/// runs, or ran out, is left as it is.
pub fn start(hub: &Hub, message: &Message, from: i64) -> Result<()> {
    let Some(seconds) = seconds(message).filter(|_| !message.expired) else {
        return Ok(());
    };
    let mut expiring = list::<(String, String, i64)>(hub, EXPIRING);
    if expiring
        .iter()
        .any(|(chat, id, _)| *chat == message.chat && *id == message.id)
    {
        return Ok(());
    }
    let ends = from + seconds * 1000;
    expiring.push((message.chat.clone(), message.id.clone(), ends));
    hub.keep(EXPIRING, &json!(expiring).to_string())?;
    let rows = parts(hub, &message.chat, &message.id)?;
    hub.expires(&message.chat, &rows, ends)
}

/// Marks the messages whose time is up at `now` (milliseconds).
pub fn sweep(hub: &Hub, now: i64) -> Result<()> {
    let (over, left): (Vec<_>, Vec<_>) = list::<(String, String, i64)>(hub, EXPIRING)
        .into_iter()
        .partition(|(_, _, at)| *at <= now);
    if over.is_empty() {
        return Ok(());
    }
    for (chat, id, _) in over {
        hub.expired(&chat, &parts(hub, &chat, &id)?)?;
    }
    hub.keep(EXPIRING, &json!(left).to_string())
}

/// Notes that the file of a message with a timer is to be fetched, or of a
/// voice message that is `new` and does not say its length.
pub fn want_file(hub: &Hub, message: &Message, new: bool) -> Result<()> {
    let Some(media) = &message.media else {
        return Ok(());
    };
    let unmeasured = new && media.kind == MediaKind::Voice && media.duration == 0;
    if seconds(message).is_none() && !unmeasured {
        return Ok(());
    }
    let mut fetching = list::<(i32, u32)>(hub, FETCHING);
    if fetching.iter().any(|(file, _)| *file == media.file) || hub.has_file(media.file)? {
        return Ok(());
    }
    fetching.push((media.file, 0));
    hub.keep(FETCHING, &json!(fetching).to_string())
}

/// The files to fetch now.
pub fn wanted(hub: &Hub) -> Vec<i32> {
    list::<(i32, u32)>(hub, FETCHING)
        .into_iter()
        .map(|(file, _)| file)
        .collect()
}

/// A file was fetched, or could not be: that is tried again a while.
pub fn tried(hub: &Hub, file: i32, here: bool) -> Result<()> {
    let left: Vec<(i32, u32)> = list::<(i32, u32)>(hub, FETCHING)
        .into_iter()
        .map(|(known, tries)| (known, tries + u32::from(known == file)))
        .filter(|(known, tries)| *known != file || (!here && *tries < TRIES))
        .collect();
    hub.keep(FETCHING, &json!(left).to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crm_chat_account_kit::model::Media;

    const CHAT: &str = "ann";

    struct Kept {
        hub: Hub,
        dir: std::path::PathBuf,
    }

    impl Drop for Kept {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.dir);
        }
    }

    fn kept(name: &str) -> Kept {
        let dir = std::env::temp_dir().join(format!(
            "crm-chat-signal-timer-{name}-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        let hub = Hub::for_test("s", &dir, "me").expect("a hub");
        Kept { hub, dir }
    }

    /// A message with a timer of ten seconds and a file.
    fn message(hub: &Hub, id: &str) -> Message {
        let file = hub.file(id, "photo.jpg", &json!({})).expect("a file");
        let message = Message {
            id: id.to_owned(),
            chat: CHAT.to_owned(),
            at: 1000,
            sender: CHAT.to_owned(),
            text: "soon gone".to_owned(),
            media: Some(Media {
                kind: MediaKind::Photo,
                file,
                thumb: None,
                mini: None,
                width: 1,
                height: 1,
                duration: 0,
                name: "photo.jpg".to_owned(),
                mime: "image/jpeg".to_owned(),
                size: 3,
                waveform: Vec::new(),
            }),
            extra: json!({ "timer": 10 }),
            ..Message::default()
        };
        hub.message(message.clone(), None).expect("kept");
        message
    }

    fn file_of(message: &Message) -> i32 {
        message.media.as_ref().expect("media").file
    }

    #[test]
    fn a_message_whose_time_is_up_stays_marked_with_all_its_files() {
        let kept = kept("stays");
        let hub = &kept.hub;
        let first = message(hub, "5-ann");
        let second = message(hub, "5-ann/2");
        let other = message(hub, "6-ann");
        for message in [&first, &second] {
            hub.put_file(file_of(message), b"jpg").expect("written");
        }
        // Read on the phone: that names the message, not its parts.
        start(hub, &first, 1000).expect("started");
        start(hub, &first, 9000).expect("runs already");
        sweep(hub, 10_999).expect("swept");
        let now = |id: &str| hub.find_message(CHAT, id).expect("read").expect("there");
        for id in ["5-ann", "5-ann/2"] {
            let shown = hub.showing(&now(id)).expect("shown");
            assert_eq!(shown.expires, Some(11), "ten seconds from being read");
        }
        assert_eq!(now("6-ann").expires, None, "not read yet");
        assert!(!now("5-ann").expired);
        sweep(hub, 11_000).expect("swept");
        for message in [&first, &second] {
            let after = now(&message.id);
            assert!(after.expired);
            assert_eq!(after.text, "soon gone");
            assert!(hub.has_file(file_of(message)).expect("asked"));
            let shown = hub.showing(&after).expect("shown");
            assert!(shown.expired && shown.deleted);
        }
        assert!(!now(&other.id).expired, "not read yet: no time runs");
        // The same message once more from Signal keeps its mark.
        hub.message(first.clone(), None).expect("again");
        assert!(now("5-ann").expired);
    }

    #[test]
    fn a_file_with_a_timer_is_fetched_and_a_failure_tried_again() {
        let kept = kept("fetch");
        let hub = &kept.hub;
        let first = message(hub, "5-ann");
        let file = file_of(&first);
        want_file(hub, &first, true).expect("noted");
        want_file(hub, &first, true).expect("once");
        assert_eq!(wanted(hub), [file]);
        tried(hub, file, false).expect("failed");
        assert_eq!(wanted(hub), [file]);
        hub.put_file(file, b"jpg").expect("written");
        tried(hub, file, true).expect("here");
        assert!(wanted(hub).is_empty());
        want_file(hub, &first, true).expect("here already");
        assert!(wanted(hub).is_empty());

        let never = message(hub, "6-ann");
        want_file(hub, &never, true).expect("noted");
        for _ in 0..TRIES {
            assert_eq!(wanted(hub), [file_of(&never)]);
            tried(hub, file_of(&never), false).expect("failed");
        }
        assert!(wanted(hub).is_empty(), "given up");

        let plain = Message {
            extra: serde_json::Value::Null,
            ..message(hub, "7-ann")
        };
        want_file(hub, &plain, true).expect("no timer");
        assert!(wanted(hub).is_empty());

        let mut voice = plain;
        voice.media.as_mut().expect("a file").kind = MediaKind::Voice;
        want_file(hub, &voice, false).expect("from history");
        assert!(wanted(hub).is_empty());
        want_file(hub, &voice, true).expect("noted");
        assert_eq!(wanted(hub), [file_of(&voice)]);
    }
}
