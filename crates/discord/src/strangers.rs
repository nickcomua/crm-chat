//! The first message to a stranger: someone who is not a friend and with
//! whom the account has no earlier DM. Discord limits accounts that write
//! to strangers, so the person is asked first: the first try is not sent
//! and says why, and sending again is the yes. Asked once per person and
//! kept beside the account (`STRANGERS_FILE`).

use std::collections::BTreeSet;
use std::path::Path;

use crate::model::{ChatKind, ClientStateCache};

const STRANGERS_FILE: &str = "strangers.json";

/// A stranger the account is about to write to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Stranger {
    pub id: String,
    pub name: String,
}

/// Who the DM `channel` is with, when that is a stranger. A channel not
/// known here is not judged.
pub fn stranger(cache: &ClientStateCache, channel: &str) -> Option<Stranger> {
    let chat = cache.dialogs_and_groups.get(channel)?;
    if chat.kind != ChatKind::Dialog || chat.last_message_id.is_some() {
        return None;
    }
    let id = chat.recipient_ids.first()?;
    (!cache.friends.contains(id)).then(|| Stranger {
        id: id.clone(),
        name: chat.title.clone(),
    })
}

/// Whether the message may go to `stranger`: an error to show the first
/// time, `Ok` from then on.
pub async fn ask_once(dir: &Path, stranger: &Stranger) -> Result<(), String> {
    let path = dir.join(STRANGERS_FILE);
    let mut asked: BTreeSet<String> = match tokio::fs::read(&path).await {
        Ok(bytes) => serde_json::from_slice(&bytes).unwrap_or_default(),
        Err(_) => BTreeSet::new(),
    };
    if !asked.insert(stranger.id.clone()) {
        return Ok(());
    }
    let data = serde_json::to_vec(&asked).map_err(|err| format!("encode strangers: {err}"))?;
    let tmp = dir.join(format!("{STRANGERS_FILE}.tmp"));
    tokio::fs::write(&tmp, data)
        .await
        .map_err(|err| format!("write strangers: {err}"))?;
    tokio::fs::rename(&tmp, &path)
        .await
        .map_err(|err| format!("rename strangers: {err}"))?;
    Err(format!(
        "Not sent yet: {} is not your friend on Discord and you have never written to each other. \
         Discord limits accounts that message strangers. Send it again to go ahead.",
        stranger.name
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::proto::gateway::ReadyPayload;

    fn ready() -> ClientStateCache {
        let ready: ReadyPayload = serde_json::from_str(
            r#"{
              "v": 9, "session_id": "s",
              "user": { "id": "10", "username": "me", "discriminator": "0", "avatar": null },
              "users": [
                { "id": "20", "username": "friend", "discriminator": "0", "avatar": null },
                { "id": "30", "username": "asked", "discriminator": "0", "avatar": null },
                { "id": "40", "username": "sam", "discriminator": "0", "avatar": null }
              ],
              "relationships": [
                { "id": "20", "user_id": "20", "type": 1 },
                { "id": "30", "type": 4 }
              ],
              "private_channels": [
                { "id": "100", "type": 1, "last_message_id": null, "recipient_ids": ["20"] },
                { "id": "101", "type": 1, "last_message_id": null, "recipient_ids": ["30"] },
                { "id": "102", "type": 1, "last_message_id": "500000000000000000", "recipient_ids": ["40"] },
                { "id": "103", "type": 3, "last_message_id": null, "recipient_ids": ["40"] }
              ]
            }"#,
        )
        .expect("a READY");
        let mut cache = ClientStateCache::default();
        cache.apply_ready(&ready);
        cache
    }

    #[test]
    fn a_stranger_is_no_friend_and_has_no_earlier_dm() {
        let mut cache = ready();
        let who = |cache: &ClientStateCache, channel| stranger(cache, channel).map(|s| s.id);
        assert_eq!(who(&cache, "100"), None, "a friend");
        assert_eq!(
            who(&cache, "101").as_deref(),
            Some("30"),
            "asked to be friends only"
        );
        assert_eq!(who(&cache, "102"), None, "an earlier DM");
        assert_eq!(who(&cache, "103"), None, "a group DM");
        assert_eq!(who(&cache, "999"), None, "not known here");
        cache.friends.insert("30".into());
        assert_eq!(who(&cache, "101"), None);
    }

    #[tokio::test]
    async fn each_stranger_is_asked_about_once() {
        let dir =
            std::env::temp_dir().join(format!("crm-chat-discord-strangers-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("a directory");
        let person = |id: &str| Stranger {
            id: id.into(),
            name: "Sam".into(),
        };
        let why = ask_once(&dir, &person("1")).await.expect_err("asks");
        assert!(why.contains("Sam"), "{why}");
        assert_eq!(ask_once(&dir, &person("1")).await, Ok(()));
        assert!(ask_once(&dir, &person("2")).await.is_err());
        assert_eq!(ask_once(&dir, &person("1")).await, Ok(()));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
