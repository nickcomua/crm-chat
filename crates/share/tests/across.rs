//! Messages and stickers from one network to another, on two mocks: one as
//! Telegram, one as the network they go to.

use std::path::PathBuf;
use std::sync::Arc;

use crm_chat_core::{MediaKind, Message, Network as Name};
use crm_chat_mock_network::{MediaSpec, MockNetwork, MockPeer, Place, Setup};
use crm_chat_network::{Error, Network, Result};
use crm_chat_share::{run, Hub};
use serde_json::{json, Value};

struct Two {
    from: MockNetwork,
    to: MockNetwork,
    folder: PathBuf,
}

impl Hub for Two {
    fn network(&self, name: &str) -> Result<Arc<dyn Network>> {
        for network in [&self.from, &self.to] {
            if network.network().as_str() == name {
                return Ok(Arc::new(network.clone()));
            }
        }
        Err(Error::unsupported(name))
    }

    fn stickers(&self) -> Result<PathBuf> {
        Ok(self.folder.join("stickers"))
    }
}

impl Drop for Two {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.folder);
    }
}

async fn two(test: &str, to: Name) -> Two {
    let folder = std::env::temp_dir().join(format!("crm-chat-share-{test}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    let hub = Two {
        from: MockNetwork::new(folder.join("from")),
        to: MockNetwork::beside(folder.join("to"), to, "w"),
        folder,
    };
    for network in [&hub.from, &hub.to] {
        network.restore().await.expect("restored");
    }
    hub
}

impl Two {
    fn b(&self) -> MockPeer {
        self.from.peer_b()
    }

    fn sends(&self, spec: &MediaSpec) {
        self.b().send_spec(&Place::Direct, spec).expect("sent");
    }

    /// Every message the first account has with B, oldest first.
    async fn here(&self) -> Vec<Message> {
        in_order(
            self.from
                .messages("a", "a:b", None)
                .await
                .expect("messages"),
        )
    }

    /// The same, once the network has every one A sent: a message still on
    /// its way is not forwarded (`carry.rs`), and the mock, as Telegram,
    /// takes a moment.
    async fn here_sent(&self) -> Vec<Message> {
        for _ in 0..100 {
            let here = self.here().await;
            if here.iter().all(|message| message.sending.is_none()) {
                return here;
            }
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }
        panic!("a message of A's is on its way for ever");
    }

    /// The same, of the second account.
    async fn there(&self) -> Vec<Message> {
        in_order(self.to.messages("w", "w:b", None).await.expect("messages"))
    }

    async fn forward(&self, messages: &[Message]) -> Value {
        let args = json!({
            "job": self.folder,
            "from": { "network": "telegram", "account": "a", "chat": "a:b" },
            "to": { "network": self.to.network(), "account": "w", "chat": "w:b" },
            "messages": messages,
        });
        run(self, "forward_across", args, 1).await.expect("ran")
    }
}

fn in_order(mut messages: Vec<Message>) -> Vec<Message> {
    messages.sort_by_key(|message| message.id.parse::<u64>().unwrap_or(0));
    messages
}

fn of(kind: MediaKind) -> MediaSpec {
    MediaSpec {
        kind: Some(kind),
        ..MediaSpec::default()
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn text_keeps_the_formatting_the_other_network_has() {
    let hub = two("text", Name::WhatsApp).await;
    hub.b()
        .send_text(&Place::Direct, "a **bold** word", false)
        .expect("sent");
    let answer = hub.forward(&hub.here_sent().await).await;
    assert_eq!(answer["failed"], json!([]));
    // It went as WhatsApp's `*bold*`, which WhatsApp shows as bold.
    let there = hub.there().await;
    assert_eq!(there[0].text, "a bold word");
    let [bold] = &there[0].entities[..] else {
        panic!("not one mark: {:?}", there[0].entities);
    };
    assert_eq!(bold.kind, crm_chat_core::EntityKind::Bold);
    assert_eq!((bold.offset, bold.length), (2, 4));
}

#[tokio::test(flavor = "multi_thread")]
async fn every_kind_of_media_arrives_byte_for_byte() {
    let hub = two("media", Name::WhatsApp).await;
    let kinds = [
        MediaKind::Photo,
        MediaKind::Video,
        MediaKind::Animation,
        MediaKind::Voice,
        MediaKind::VideoNote,
        MediaKind::Audio,
        MediaKind::Document,
    ];
    for kind in kinds {
        hub.sends(&MediaSpec {
            caption: if kind == MediaKind::Photo {
                "look".into()
            } else {
                String::new()
            },
            ..of(kind)
        });
    }
    let here = hub.here().await;
    let answer = hub.forward(&here).await;
    assert_eq!(answer["failed"], json!([]));
    assert_eq!(answer["sent"].as_array().map(Vec::len), Some(kinds.len()));
    let there = hub.there().await;
    for ((one, other), kind) in here.iter().zip(&there).zip(kinds) {
        let (one, other) = (one.media.as_ref().unwrap(), other.media.as_ref().unwrap());
        assert_eq!(other.kind, kind);
        assert_eq!((other.width, other.height), (one.width, one.height));
        assert_eq!(other.caption, one.caption);
        assert_eq!(
            hub.to.file("w", other.file_id).await.unwrap(),
            hub.from.file("a", one.file_id).await.unwrap(),
            "{kind:?}"
        );
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn an_album_stays_together() {
    let hub = two("album", Name::Discord).await;
    hub.b()
        .send_album_specs(
            &Place::Direct,
            &[of(MediaKind::Photo), of(MediaKind::Video)],
        )
        .expect("sent");
    let answer = hub.forward(&hub.here_sent().await).await;
    assert_eq!(answer["failed"], json!([]));
    let there = hub.there().await;
    assert_eq!(there.len(), 2);
    assert!(there[0].album.is_some());
    assert_eq!(there[0].album, there[1].album);
}

#[tokio::test(flavor = "multi_thread")]
async fn an_album_goes_one_by_one_where_the_network_sends_none() {
    let hub = two("album-apart", Name::Messenger).await;
    let kinds = [MediaKind::Photo, MediaKind::Video];
    hub.b()
        .send_album_specs(&Place::Direct, &kinds.map(of))
        .expect("sent");
    let answer = hub.forward(&hub.here_sent().await).await;
    assert_eq!(answer["failed"], json!([]));
    let there = hub.there().await;
    let arrived: Vec<_> = there
        .iter()
        .map(|message| message.media.as_ref().expect("media").kind)
        .collect();
    assert_eq!(arrived, kinds);
    assert!(there.iter().all(|message| message.album.is_none()));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_round_video_is_a_video_where_the_network_has_none() {
    let hub = two("round", Name::Messenger).await;
    hub.sends(&of(MediaKind::VideoNote));
    let answer = hub.forward(&hub.here().await).await;
    assert_eq!(answer["failed"], json!([]));
    let there = hub.there().await;
    let media = there[0].media.as_ref().expect("a video");
    assert_eq!(media.kind, MediaKind::Video);
}

/// B sends a venue and a contact, and A asks a poll.
async fn sends_what_is_no_text(hub: &Two) {
    let place =
        json!({ "latitude": 10.5, "longitude": 20.25, "title": "Cafe", "address": "1 Road" });
    let place = serde_json::from_value(place).expect("a place");
    let contact = json!({ "name": "Zoe", "phones": ["+15550100"], "user": "7" });
    let contact = serde_json::from_value(contact).expect("a contact");
    let poll = json!({
        "question": "Tea?", "options": ["Yes", "No"], "anonymous": true, "multiple": false,
    });
    let poll = serde_json::from_value(poll).expect("a poll");
    hub.b()
        .send_location(&Place::Direct, &place)
        .expect("a place");
    hub.b()
        .send_contact(&Place::Direct, &contact)
        .expect("a contact");
    let polls = hub.from.polls().expect("polls");
    polls
        .send_poll("a", "a:b", &poll, &Default::default())
        .await
        .expect("a poll");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_place_and_a_contact_stay_what_they_are() {
    let hub = two("place", Name::WhatsApp).await;
    sends_what_is_no_text(&hub).await;
    let answer = hub.forward(&hub.here_sent().await).await;
    assert_eq!(answer["failed"], json!([]));
    let there = hub.there().await;
    let place = there[0].location.as_ref().expect("a place");
    assert_eq!((place.latitude.0, place.longitude.0), (10.5, 20.25));
    assert_eq!(
        (place.title.as_str(), place.address.as_str()),
        ("Cafe", "1 Road")
    );
    assert_eq!(there[1].contacts[0].name, "Zoe");
    assert_eq!(there[1].contacts[0].phones, ["+15550100"]);
    // A person's id on one network means nobody on another.
    assert_eq!(there[1].contacts[0].user, "");
    assert!(there[2].poll.is_some());
}

#[tokio::test(flavor = "multi_thread")]
async fn where_there_are_none_they_go_in_words() {
    let hub = two("words", Name::Slack).await;
    sends_what_is_no_text(&hub).await;
    let answer = hub.forward(&hub.here_sent().await).await;
    assert_eq!(answer["failed"], json!([]));
    let there = hub.there().await;
    assert!(there[0].location.is_none());
    assert!(there[0]
        .text
        .starts_with("Cafe\n1 Road\nhttps://www.openstreetmap.org/?mlat=10.5"));
    assert_eq!(there[1].text, "Zoe\n+15550100");
    assert_eq!(there[2].text, "📊 Tea?\n• Yes\n• No");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_poll_is_asked_again() {
    let hub = two("poll", Name::WhatsApp).await;
    let poll = json!({
        "question": "Tea?", "options": ["Yes", "No"], "anonymous": false, "multiple": false,
    });
    let poll = serde_json::from_value(poll).expect("a poll");
    hub.from
        .polls()
        .expect("polls")
        .send_poll("a", "a:b", &poll, &Default::default())
        .await
        .expect("sent");
    let answer = hub.forward(&hub.here_sent().await).await;
    assert_eq!(answer["failed"], json!([]));
    let there = hub.there().await;
    let poll = there[0].poll.as_ref().expect("a poll");
    assert_eq!(poll.question, "Tea?");
    assert_eq!(poll.options.len(), 2);
}

#[tokio::test(flavor = "multi_thread")]
async fn what_is_seen_once_goes_as_any_other() {
    let hub = two("seen-once", Name::WhatsApp).await;
    hub.sends(&MediaSpec {
        self_destruct: Some(5),
        ..of(MediaKind::Photo)
    });
    let here = hub.here().await;
    let answer = hub.forward(&here).await;
    assert_eq!(answer["failed"], json!([]));
    let there = hub.there().await;
    let media = there[0].media.as_ref().expect("a photo");
    // An ordinary photo there, which does not go away.
    assert!(!media.secret && media.destruct.is_none());

    // Within the account as well, where the network's own forward refuses.
    let args = json!({
        "from": { "network": "telegram", "account": "a", "chat": "a:b" },
        "to": { "network": "telegram", "account": "a", "chat": "a:g" },
        "messages": here,
    });
    let answer = run(&hub, "forward_across", args, 1).await.expect("ran");
    assert_eq!(answer["failed"], json!([]));
    assert!(answer["sent"][0].get("forward").is_none());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_protected_chats_messages_go_as_new_ones() {
    let hub = two("protected-copy", Name::WhatsApp).await;
    hub.b()
        .send_text(&Place::Direct, "kept in", false)
        .expect("sent");
    hub.sends(&of(MediaKind::Photo));
    hub.b().protect(&Place::Direct, true).expect("protected");
    let here = hub.here().await;

    // To another network.
    let answer = hub.forward(&here).await;
    assert_eq!(answer["failed"], json!([]));
    let there = hub.there().await;
    assert_eq!(there[0].text, "kept in");
    assert!(there[1].media.is_some());

    // Within the account the network's own forward would refuse: no
    // "Forwarded from" on it.
    let args = json!({
        "from": { "network": "telegram", "account": "a", "chat": "a:b" },
        "to": { "network": "telegram", "account": "a", "chat": "a:g" },
        "messages": here,
    });
    let answer = run(&hub, "forward_across", args, 1).await.expect("ran");
    assert_eq!(answer["failed"], json!([]));
    assert_eq!(answer["sent"][0]["text"], json!("kept in"));
    assert!(answer["sent"][0].get("forward").is_none());
    assert_eq!(answer["sent"].as_array().map(Vec::len), Some(2));
}

#[tokio::test(flavor = "multi_thread")]
async fn within_an_account_it_is_the_networks_own_forward() {
    let hub = two("own", Name::WhatsApp).await;
    hub.b()
        .send_text(&Place::Direct, "again", false)
        .expect("sent");
    let args = json!({
        "from": { "network": "telegram", "account": "a", "chat": "a:b" },
        "to": { "network": "telegram", "account": "a", "chat": "a:g" },
        "messages": hub.here().await,
    });
    let answer = run(&hub, "forward_across", args, 1).await.expect("ran");
    assert_eq!(answer["sent"][0]["forward"]["from"], json!("B"));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_forward_can_hide_its_sender_and_captions_and_bring_a_comment() {
    let hub = two("how", Name::WhatsApp).await;
    hub.sends(&MediaSpec {
        caption: "the words".into(),
        ..of(MediaKind::Photo)
    });
    let messages = hub.here().await;
    let args = |to: Value, how: Value| {
        json!({
            "from": { "network": "telegram", "account": "a", "chat": "a:b" },
            "to": to,
            "messages": messages,
            "how": how,
            "comment": " see this ",
        })
    };
    let own = json!({ "network": "telegram", "account": "a", "chat": "a:g" });
    let other = json!({ "network": "whatsapp", "account": "w", "chat": "w:b" });
    // The network's own forward, and new messages on another network.
    for (to, how, caption) in [
        (&own, json!({ "hideSender": true }), "the words"),
        (&own, json!({ "hideCaption": true }), ""),
        (&other, json!({ "hideCaption": true }), ""),
        (&other, json!({}), "the words"),
    ] {
        let answer = run(&hub, "forward_across", args(to.clone(), how), 1)
            .await
            .expect("ran");
        assert_eq!(answer["failed"], json!([]));
        let sent = answer["sent"].as_array().expect("sent");
        assert_eq!(sent.len(), 2);
        assert_eq!(sent[0]["text"], "see this");
        assert_eq!(sent[1]["media"]["caption"], caption);
        assert_eq!(sent[1].get("forward"), None);
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_run_says_how_far_it_is() {
    let hub = Arc::new(two("stage", Name::WhatsApp).await);
    // Large enough to take the mock a while.
    hub.sends(&MediaSpec {
        size: Some(8 * 1024 * 1024),
        name: Some("large.bin".into()),
        ..of(MediaKind::Document)
    });
    let here = hub.here().await;
    let file = here[0].media.as_ref().unwrap().file_id;
    let at_work = Arc::clone(&hub);
    let work = tokio::spawn(async move { at_work.forward(&here).await });
    let mut seen = Vec::new();
    while !work.is_finished() {
        let stage = run(&*hub, "forward_stage", json!({ "job": hub.folder }), 1)
            .await
            .expect("a stage");
        if !stage.is_null() && !seen.contains(&stage) {
            seen.push(stage);
        }
        tokio::time::sleep(std::time::Duration::from_millis(5)).await;
    }
    assert!(
        seen.contains(&json!({ "done": 0, "of": 1, "step": "fetch", "file": file })),
        "{seen:?}"
    );
    let stage = run(&*hub, "forward_stage", json!({ "job": hub.folder }), 1).await;
    assert_eq!(stage.expect("answered"), Value::Null);
}

/// A sticker received on one network, saved, and sent on another after the
/// message it came in is long gone.
async fn saved_sticker(hub: &Two) -> Value {
    hub.sends(&of(MediaKind::Sticker));
    let here = hub.here().await;
    let media = here[0].media.as_ref().unwrap();
    let sticker = json!({
        "fileId": media.file_id, "emoji": "🌵", "mime": media.mime,
        "width": media.width, "height": media.height, "setId": "",
    });
    let args = json!({
        "from": { "network": "telegram", "account": "a" }, "sticker": sticker,
    });
    let kept = run(hub, "sticker_save", args, 5).await.expect("saved");
    hub.from.reset(&Setup::default());
    kept
}

fn send(hub: &Two, key: &Value) -> Value {
    json!({
        "to": { "network": hub.to.network(), "account": "w", "chat": "w:b" }, "key": key,
    })
}

#[tokio::test(flavor = "multi_thread")]
async fn a_saved_sticker_outlives_its_chat_and_goes_as_the_network_takes_it() {
    let hub = two("sticker", Name::WhatsApp).await;
    let kept = saved_sticker(&hub).await;
    run(&hub, "sticker_send", send(&hub, &kept["key"]), 9)
        .await
        .expect("sent");
    let there = hub.there().await;
    let media = there[0].media.as_ref().unwrap();
    assert_eq!(media.kind, MediaKind::Sticker);
    assert_eq!((media.width, media.height), (512, 512));
    let path = hub.to.file_path("w", media.file_id).await.unwrap();
    let bytes = std::fs::read(path).unwrap();
    assert_eq!((&bytes[..4], &bytes[8..12]), (&b"RIFF"[..], &b"WEBP"[..]));

    let shelf = run(&hub, "sticker_shelf", json!({}), 9).await.unwrap();
    assert_eq!(shelf["saved"][0]["key"], kept["key"]);
    assert_eq!(shelf["recent"][0]["key"], kept["key"]);
    run(&hub, "sticker_remove", json!({ "key": kept["key"] }), 9)
        .await
        .expect("removed");
    let shelf = run(&hub, "sticker_shelf", json!({}), 9).await.unwrap();
    assert_eq!(shelf["saved"], json!([]));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_network_without_stickers_gets_a_picture() {
    let hub = two("picture", Name::Messenger).await;
    let kept = saved_sticker(&hub).await;
    run(&hub, "sticker_send", send(&hub, &kept["key"]), 9)
        .await
        .expect("sent");
    let there = hub.there().await;
    let media = there[0].media.as_ref().unwrap();
    assert_eq!(media.kind, MediaKind::Photo);
    assert_eq!(media.mime, "image/png");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_wrong_command_or_argument_is_an_error() {
    let hub = two("wrong", Name::WhatsApp).await;
    assert!(run(&hub, "sticker_steal", json!({}), 1).await.is_err());
    assert!(run(&hub, "forward_across", json!({}), 1).await.is_err());
    assert!(run(&hub, "sticker_file", json!({ "key": "../../x" }), 1)
        .await
        .is_err());
}
