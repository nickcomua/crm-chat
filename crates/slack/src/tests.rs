//! The network against the service in `fake`, through the contract.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use base64::engine::general_purpose::STANDARD as BASE64;
use base64::Engine;
use crm_chat_account_kit::Accounts;
use crm_chat_core::{
    AuthStep, ChatPreview, Connection, GroupMember, LiveEvent, MediaKind, MemberPage, Message,
    Relation, SendOptions, Upload,
};
use crm_chat_network::{Error, Keys, LoginMethod, Network};
use serde_json::{json, Value};

use crate::client::Slack;
use crate::fake::{channel, direct, said, ts, Fake, Fields, APP, ME, PERSON};

struct Setup {
    fake: Fake,
    root: PathBuf,
    network: Arc<dyn Network>,
}

impl Drop for Setup {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

fn network(fake: &Fake, root: &std::path::Path) -> Arc<dyn Network> {
    Arc::new(Accounts::new(
        root,
        Slack {
            base: fake.base(),
            second: Duration::from_millis(10),
        },
    ))
}

/// Waits until `check` answers something.
async fn until<T, F: std::future::Future<Output = Option<T>>>(
    what: &str,
    mut check: impl FnMut() -> F,
) -> T {
    for _ in 0..1000 {
        if let Some(found) = check().await {
            return found;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    panic!("{what} did not happen");
}

fn keys(keys: &[&str]) -> LoginMethod {
    LoginMethod::Keys {
        keys: Keys(keys.iter().map(|key| (*key).to_owned()).collect()),
    }
}

impl Setup {
    fn new(fake: Fake) -> Self {
        let name = format!("slack-{}", crm_chat_account_kit::files::random_hex(8));
        let root = std::env::temp_dir().join(name);
        let network = network(&fake, &root);
        Self {
            fake,
            root,
            network,
        }
    }

    /// Logged in, with the chats fetched.
    async fn online(fake: Fake) -> Self {
        let setup = Self::new(fake);
        let step = setup.network.begin_login("a", keys(&[PERSON, APP])).await;
        let Ok(AuthStep::Authorized { account }) = step else {
            panic!("not in: {step:?}");
        };
        assert_eq!(account.title, "Name of ME (Garden Club)");
        setup.ready().await;
        setup
    }

    async fn ready(&self) {
        until("the connection", || async {
            (self.network.connection("a").await.ok()? == Connection::Ready).then_some(())
        })
        .await;
    }

    async fn messages(&self, chat: &str) -> Vec<Message> {
        self.network
            .messages("a", &format!("a:{chat}"), None)
            .await
            .expect("messages")
    }

    async fn held(&self, chat: &str, done: impl Fn(&[Message]) -> bool) -> Vec<Message> {
        until("the messages", || async {
            Some(self.messages(chat).await).filter(|all| done(all))
        })
        .await
    }

    async fn row(&self, chat: &str, done: impl Fn(&ChatPreview) -> bool) -> ChatPreview {
        until("the chat", || async {
            let rows = self.network.chat_previews("a").await.ok()?;
            let id = format!("a:{chat}");
            rows.into_iter().find(|row| row.id == id && done(row))
        })
        .await
    }

    async fn say(&self, chat: &str, words: &str, reply: Option<&str>) -> Message {
        self.network
            .send_message(
                "a",
                &format!("a:{chat}"),
                words,
                reply,
                &SendOptions::default(),
            )
            .await
            .expect("sent")
    }

    async fn trouble(&self) -> String {
        until("the trouble", || async {
            let events = self.network.updates("a", false).await.ok()?;
            events.into_iter().find_map(|event| match event {
                LiveEvent::Trouble { text, .. } => Some(text),
                _ => None,
            })
        })
        .await
    }
}

/// A direct chat with Ann, who has said hello, and a channel.
async fn with_ann() -> Fake {
    let fake = Fake::start().await;
    fake.have(direct("D1", "ann"));
    fake.have(channel("C1", "garden"));
    fake.had("D1", said("ann", 10, "hello"));
    fake
}

fn upload(name: &str, part: String, caption: &str) -> Upload {
    Upload {
        kind: MediaKind::Document,
        part: Some(part),
        name: name.into(),
        caption: caption.into(),
        data: String::new(),
        width: 0,
        height: 0,
        duration: 0,
        self_destruct: None,
        waveform: String::new(),
        thumbnail: None,
        title: String::new(),
        performer: String::new(),
        reply_to: None,
        options: SendOptions::default(),
        spoiler: false,
    }
}

#[tokio::test]
async fn the_wrong_keys_are_told_apart() {
    let setup = Setup::new(with_ann().await);
    let network = &setup.network;
    let why = |step: Result<AuthStep, Error>| step.unwrap_err().to_string();
    let said = why(network.begin_login("a", keys(&["xoxb-1", APP])).await);
    assert!(said.contains("bot's token"), "{said}");
    let said = why(network.begin_login("a", keys(&[PERSON, ""])).await);
    assert!(said.contains("App-Level Token is missing"), "{said}");
    let said = why(network.begin_login("a", keys(&["xoxp-other", APP])).await);
    assert!(said.contains("User OAuth Token"), "{said}");
    let said = why(network
        .begin_login("a", keys(&[PERSON, "xapp-other"]))
        .await);
    assert!(said.contains("App-Level Token"), "{said}");
    setup.fake.refuse("apps.connections.open", "missing_scope");
    let said = why(network.begin_login("a", keys(&[PERSON, APP])).await);
    assert!(said.contains("connections:write"), "{said}");
    assert!(network.begin_login("a", LoginMethod::Qr).await.is_err());
    // In any order, with spaces from the clipboard.
    let pasted = [format!(" {APP}\n"), format!("{PERSON} ")];
    let step = network
        .begin_login("a", keys(&pasted.each_ref().map(String::as_str)))
        .await;
    assert!(matches!(step, Ok(AuthStep::Authorized { .. })), "{step:?}");
}

#[tokio::test]
async fn the_chats_and_threads_come_and_the_login_is_kept() {
    let fake = with_ann().await;
    fake.have(json!({ "id": "G1", "is_mpim": true, "name": "mpdm-me--ann--bob-1" }));
    fake.have(direct("D2", "stranger"));
    fake.had("C1", said("bob", 20, "What to plant?"));
    let mut reply = said("ann", 21, "Beans");
    reply["thread_ts"] = json!(ts(20));
    fake.had("C1", reply);
    fake.had("C1", {
        let mut joined = said("zoe", 22, "<@zoe> has joined the channel");
        joined["subtype"] = json!("channel_join");
        joined
    });
    let setup = Setup::online(fake).await;
    let ann = setup.row("D1", |row| row.title == "Name of ann").await;
    assert_eq!((ann.text.as_str(), ann.unread), ("hello", 1));
    let garden = setup.row("C1", |row| row.title == "#garden").await;
    assert!(garden.muted, "channels begin quiet");
    let group = setup.row("G1", |row| row.title == "ann, bob").await;
    assert!(!group.muted);
    let rows = setup.network.chat_previews("a").await.unwrap();
    assert!(
        rows.iter().all(|row| row.id != "a:D2"),
        "nothing said there yet"
    );

    let all = setup.held("C1", |all| all.len() == 2).await;
    assert_eq!(all[0].sender.as_ref().unwrap().name, "Name of bob");
    let answered = all[1].reply.as_ref().expect("in the thread");
    assert_eq!(answered.message_id, ts(20));
    assert_eq!(answered.text, "What to plant?");
    let garden = setup.row("C1", |row| row.text == "Beans").await;
    assert_eq!(garden.by.as_deref(), Some("Name of ann"));
    assert_eq!(ann.by, None, "a chat of two names nobody");

    // The next start needs no login, and catches up; a chat that is gone
    // from Slack's list goes here too.
    setup.network.close().await;
    setup.fake.had("D1", said("ann", 30, "still there?"));
    setup.fake.had("D1", said("ann", 31, "read on the phone"));
    setup.fake.read_elsewhere("D1", 30);
    setup.fake.lose("G1");
    let again = network(&setup.fake, &setup.root);
    assert_eq!(again.restore().await.unwrap().len(), 1);
    until("the missed messages", || async {
        let rows = again.chat_previews("a").await.ok()?;
        let ann = rows.iter().find(|row| row.id == "a:D1")?;
        let gone = rows.iter().all(|row| row.id != "a:G1");
        (gone && ann.text == "read on the phone" && ann.unread == 1).then_some(())
    })
    .await;
    let asked = setup.fake.calls("conversations.history");
    let missed = asked
        .iter()
        .any(|ask| ask["channel"] == "D1" && ask.get("oldest") == Some(&ts(10)));
    assert!(missed, "only what was missed is asked for");
}

#[tokio::test]
async fn a_long_absence_is_fetched_in_pages() {
    let setup = Setup::online(with_ann().await).await;
    setup.network.close().await;
    for at in 100..350 {
        setup.fake.had("D1", said("ann", at, &format!("m{at}")));
    }
    setup.fake.tire("conversations.history");
    let again = network(&setup.fake, &setup.root);
    again.restore().await.unwrap();
    until("all of them", || async {
        let row = again.chat_previews("a").await.ok()?;
        row.iter()
            .any(|row| row.id == "a:D1" && row.unread == 251)
            .then_some(())
    })
    .await;
    let mut held = again.messages("a", "a:D1", None).await.unwrap();
    while held[0].id != ts(10) {
        let older = again
            .messages("a", "a:D1", Some(&held[0].id))
            .await
            .unwrap();
        assert!(!older.is_empty());
        held.splice(0..0, older);
    }
    assert_eq!(held.len(), 251);
}

#[tokio::test]
async fn text_goes_out_once_and_replies_go_in_the_thread() {
    for event_first in [false, true] {
        let setup = Setup::online(with_ann().await).await;
        if event_first {
            setup.fake.event_first();
        }
        let sent = setup.say("D1", "a <b> *c* https://a.example", None).await;
        assert_eq!(sent.sending, None);
        assert_eq!(sent.text, "a <b> *c* https://a.example");
        let reply = setup.say("D1", "and", Some(&ts(10))).await;
        let all = setup.messages("D1").await;
        assert_eq!(all.len(), 3, "one message, not its copy too");
        assert_eq!(all[2].id, reply.id);
        assert_eq!(all[2].reply.as_ref().unwrap().message_id, ts(10));
        // A reply to a reply stays in the same thread.
        setup.say("D1", "then", Some(&reply.id)).await;
        let calls = setup.fake.calls("chat.postMessage");
        assert_eq!(calls[0]["text"], "a &lt;b&gt; *c* https://a.example");
        let blocks: Value = serde_json::from_str(&calls[0]["blocks"]).unwrap();
        assert_eq!(blocks[0]["type"], "rich_text");
        assert!(!calls[0].contains_key("thread_ts"));
        assert_eq!(calls[1]["thread_ts"], ts(10));
        assert_eq!(calls[2]["thread_ts"], ts(10));
    }
}

#[tokio::test]
async fn a_refusal_says_why() {
    let setup = Setup::online(with_ann().await).await;
    setup.fake.refuse("chat.postMessage", "restricted_action");
    let sent = setup
        .network
        .send_message("a", "a:C1", "hi", None, &SendOptions::default())
        .await;
    let said = format!("{sent:?}");
    assert!(said.contains("does not let you write here"), "{said}");
}

#[tokio::test]
async fn events_change_what_is_shown() {
    let setup = Setup::online(with_ann().await).await;
    let fake = &setup.fake;
    fake.post("D1", said("ann", 40, "helo <@bob>"));
    let all = setup.held("D1", |all| all.len() == 2).await;
    assert_eq!(all[1].text, "helo @Name of bob");
    let row = setup.row("D1", |row| row.unread == 2).await;
    assert_eq!(row.text, "helo @Name of bob");

    let mut better = said("ann", 40, "hello");
    better["edited"] = json!({ "user": "ann", "ts": ts(41) });
    fake.event(json!({
        "type": "message", "subtype": "message_changed", "channel": "D1", "message": better,
    }));
    for (kind, who, name) in [
        ("reaction_added", "ann", "tada"),
        ("reaction_added", "bob", "garden-gnome"),
        ("reaction_added", "zoe", "eyes"),
        ("reaction_removed", "zoe", "eyes"),
    ] {
        fake.event(json!({
            "type": kind, "user": who, "reaction": name,
            "item": { "type": "message", "channel": "D1", "ts": ts(40) },
        }));
    }
    let all = setup
        .held("D1", |all| {
            all[1].text == "hello" && all[1].reactions.len() == 2
        })
        .await;
    assert!(all[1].edited);
    let shown: Vec<_> = all[1]
        .reactions
        .iter()
        .map(|one| one.emoji.as_str())
        .collect();
    assert_eq!(shown, ["🎉", ":garden-gnome:"]);

    fake.event(json!({
        "type": "message", "subtype": "message_deleted", "channel": "D1", "deleted_ts": ts(40),
    }));
    setup.held("D1", |all| all.len() == 1).await;

    // A chat not known yet, and a reply whose question is not held.
    fake.have(channel("C9", "news"));
    fake.had("C9", said("bob", 5, "Who comes?"));
    let mut reply = said("ann", 50, "I do");
    reply["thread_ts"] = json!(ts(5));
    fake.post("C9", reply);
    setup.row("C9", |row| row.title == "#news").await;
    let events = until("the reply", || async {
        let all = setup.network.updates("a", false).await.ok()?;
        all.into_iter().find_map(|event| match event {
            LiveEvent::Message { message, .. } if message.text == "I do" => Some(message),
            _ => None,
        })
    })
    .await;
    let quote = events.reply.expect("a quote");
    assert_eq!(quote.text, "Who comes?");

    fake.event(json!({ "type": "channel_rename", "channel": { "id": "C9", "name": "olds" } }));
    setup.row("C9", |row| row.title == "#olds").await;
    fake.event(json!({ "type": "channel_left", "channel": "C9" }));
    until("the chat gone", || async {
        let rows = setup.network.chat_previews("a").await.ok()?;
        rows.iter().all(|row| row.id != "a:C9").then_some(())
    })
    .await;
    // The last one's answer may still be on its way.
    until("every event acknowledged", || async {
        (fake.acknowledged() >= 10).then_some(())
    })
    .await;
    assert_eq!(fake.acknowledged(), 10);
}

#[tokio::test]
async fn files_go_both_ways() {
    for silent in [false, true] {
        let fake = with_ann().await;
        let mut both = said("ann", 20, "look");
        let file = |path: &str, bytes: &[u8], mime: &str| {
            json!({
                "id": path, "name": path, "mimetype": mime, "size": bytes.len(),
                "url_private": fake.has_file(&format!("/files/{path}"), bytes),
            })
        };
        both["files"] = json!([
            file("a.png", b"a picture", "image/png"),
            file("b.pdf", b"a paper", "application/pdf"),
        ]);
        fake.had("D1", both);
        if silent {
            fake.silent_files();
        }
        let setup = Setup::online(fake).await;
        let all = setup.held("D1", |all| all.len() == 3).await;
        assert_eq!(all[1].text, "look");
        let expected = [
            (MediaKind::Photo, &b"a picture"[..]),
            (MediaKind::Document, b"a paper"),
        ];
        for (message, (kind, bytes)) in all[1..].iter().zip(expected) {
            let media = message.media.as_ref().unwrap();
            assert_eq!(media.kind, kind);
            let file = setup.network.file("a", media.file_id).await.unwrap();
            assert_eq!(BASE64.decode(file).unwrap(), bytes);
        }

        let data = BASE64.encode(b"%PDF mine");
        let part = setup
            .network
            .upload_part("a", None, 0, &data)
            .await
            .unwrap();
        let sent = upload("mine.pdf", part, "read this");
        let sent = setup.network.send_media("a", "a:D1", sent).await.unwrap();
        assert_eq!(sent.sending, None);
        let all = setup.held("D1", |all| all.len() == 4).await;
        assert_eq!(all[3].id, sent.id);
        let asked = setup.fake.calls("files.completeUploadExternal");
        let id = serde_json::from_str::<Value>(&asked[0]["files"]).unwrap()[0]["id"].clone();
        let path = format!("/upload/{}", id.as_str().unwrap());
        assert_eq!(setup.fake.file(&path).unwrap(), b"%PDF mine");
        assert!(asked[0]["blocks"].contains("read this"));
    }
}

#[tokio::test]
async fn reactions_reads_edits_and_deletes_reach_slack() {
    let fake = with_ann().await;
    fake.had("D1", said(ME, 11, "mine"));
    fake.had("D1", said("ann", 12, "yours"));
    let setup = Setup::online(fake).await;
    setup.held("D1", |all| all.len() == 3).await;
    let network = &setup.network;
    let one = |at: u64| [ts(at)];
    for (emoji, add) in [("👍", true), ("🎉", true), ("🎉", false)] {
        network
            .react("a", "a:D1", &ts(10), emoji, add)
            .await
            .unwrap();
    }
    let names = |method: &str| -> Vec<String> {
        let calls = setup.fake.calls(method);
        calls.iter().map(|call| call["name"].clone()).collect()
    };
    assert_eq!(names("reactions.add"), ["+1", "tada"]);
    assert_eq!(names("reactions.remove"), ["+1", "tada"]);

    network.mark_read("a", "a:D1", &one(10)).await.unwrap();
    network.mark_read("a", "a:D1", &one(12)).await.unwrap();
    until("the mark", || async {
        (!setup.fake.calls("conversations.mark").is_empty()).then_some(())
    })
    .await;
    let marks = setup.fake.calls("conversations.mark");
    assert_eq!(
        (marks.len(), &marks[0]["ts"]),
        (1, &ts(12)),
        "one mark for both"
    );

    let edits = network.edits().expect("edits");
    edits
        .edit_message("a", "a:D1", &ts(11), "better")
        .await
        .unwrap();
    assert_eq!(setup.fake.calls("chat.update")[0]["text"], "better");
    let deletes = network.deletes().expect("deletes");
    assert!(deletes
        .delete_messages("a", "a:D1", &one(12), true)
        .await
        .is_err());
    deletes
        .delete_messages("a", "a:D1", &one(11), true)
        .await
        .unwrap();
    assert_eq!(setup.fake.calls("chat.delete")[0]["ts"], ts(11));
    assert_eq!(setup.messages("D1").await.len(), 2);
    assert!(network.typing().is_none());
}

#[tokio::test]
async fn slack_may_replace_the_connection_and_it_may_break() {
    let setup = Setup::online(with_ann().await).await;
    let before = setup.fake.calls("users.conversations").len();
    setup
        .fake
        .say(json!({ "type": "disconnect", "reason": "refresh_requested" }));
    until("a new connection", || async {
        (setup.fake.sockets() == 2).then_some(())
    })
    .await;
    setup.fake.post("D1", said("ann", 40, "on the new one"));
    setup.held("D1", |all| all.len() == 2).await;
    let after = setup.fake.calls("users.conversations").len();
    assert_eq!(before, after, "nothing was missed, nothing is fetched");

    setup.fake.hang_up();
    setup.fake.had("D1", said("ann", 41, "in between"));
    setup.held("D1", |all| all.len() == 3).await;
}

#[tokio::test]
async fn sharing_the_app_with_another_device_is_told() {
    let fake = with_ann().await;
    fake.shared_with(1);
    let setup = Setup::online(fake).await;
    assert!(setup
        .trouble()
        .await
        .contains("one Slack app for each device"));
}

#[tokio::test]
async fn it_ends_as_slack_ends_it() {
    let setup = Setup::online(with_ann().await).await;
    setup
        .fake
        .say(json!({ "type": "disconnect", "reason": "link_disabled" }));
    assert!(setup.trouble().await.contains("Socket Mode"));

    let setup = Setup::online(with_ann().await).await;
    setup.fake.end_login();
    until("the end", || async {
        (setup.network.connection("a").await.ok()? == Connection::LoggedOut).then_some(())
    })
    .await;

    // Logging out here forgets the keys and leaves them alone at Slack.
    let setup = Setup::online(with_ann().await).await;
    setup.network.logout("a").await.unwrap();
    assert!(setup.fake.calls("auth.revoke").is_empty());
    assert!(setup.network.restore().await.unwrap().is_empty());
}

/// The page's description of the Slack app asks for what this crate uses.
#[test]
fn the_apps_description_has_what_is_used() {
    let manifest: Value =
        serde_json::from_str(include_str!("../../../web/src/slackManifest.json")).unwrap();
    let has = |list: &Value, name: &str| {
        let all = list.as_array().unwrap();
        assert!(all.iter().any(|one| one == name), "{name}");
    };
    let scopes = &manifest["oauth_config"]["scopes"]["user"];
    for kind in ["channels", "groups", "im", "mpim"] {
        for may in ["read", "history", "write"] {
            has(scopes, &format!("{kind}:{may}"));
        }
        has(
            &manifest["settings"]["event_subscriptions"]["user_events"],
            &format!("message.{kind}"),
        );
    }
    for scope in [
        "chat:write",
        "files:read",
        "files:write",
        "reactions:write",
        "users:read",
        "users.profile:write",
    ] {
        has(scopes, scope);
    }
    assert_eq!(manifest["settings"]["socket_mode_enabled"], true);
    assert!(manifest["oauth_config"]["scopes"]["bot"].is_null());
}

fn member(id: &str, name: &str) -> Value {
    json!({
        "id": id, "name": id, "deleted": false,
        "profile": {
            "real_name": name, "display_name": "", "title": "Gardener",
            "email": format!("{id}@garden.example"), "is_custom_image": true,
            "image_192": format!("http://avatars.example/{id}-192.png"),
            "image_original": format!("http://avatars.example/{id}-big.png"),
        },
    })
}

#[tokio::test]
async fn people_are_found_and_written_to_and_groups_made_and_left() {
    let fake = with_ann().await;
    fake.member(member("ann", "Ann Gardener"));
    fake.member(member("bob", "Bob Builder"));
    let mut gone = member("cid", "Ann Gone");
    gone["deleted"] = json!(true);
    fake.member(gone);
    let setup = Setup::online(fake).await;
    let network = &setup.network;

    let people = network.people().expect("people");
    let found = people.find_people("a", "ann").await.unwrap();
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].name, "Ann Gardener");
    assert_eq!(found[0].chat_id.as_deref(), Some("a:D1"));
    assert_eq!(found[0].emails, ["ann@garden.example"]);
    assert!(found[0].actions.is_empty(), "nobody is befriended in Slack");
    let ann = people.person_of_chat("a", "a:D1").await.unwrap().unwrap();
    assert_eq!((ann.user.as_str(), ann.bio.as_str()), ("ann", "Gardener"));
    assert!(people.person_of_chat("a", "a:C1").await.unwrap().is_none());

    let row = people.person_chat("a", "bob").await.unwrap();
    assert_eq!(
        (row.id.as_str(), row.title.as_str()),
        ("a:D-bob", "Bob Builder")
    );
    assert_eq!(setup.fake.calls("conversations.open")[0]["users"], "bob");

    let photos = network.photos_of().expect("photos");
    let page = photos.profile_photos("a", "bob", None).await.unwrap();
    assert_eq!(page.photos.len(), 1);
    assert!(page.photos[0].media.is_some());

    let groups = network.group_admin().expect("groups");
    let made = groups
        .create_group("a", "Seed Swap 2027!", &["ann".into(), "bob".into()])
        .await
        .unwrap();
    assert_eq!(made.title, "#seed-swap-2027");
    let created = &setup.fake.calls("conversations.create")[0];
    assert_eq!(
        (created["name"].as_str(), created["is_private"].as_str()),
        ("seed-swap-2027", "true")
    );
    assert_eq!(
        setup.fake.calls("conversations.invite")[0]["users"],
        "ann,bob"
    );
    groups.leave_group("a", &made.id).await.unwrap();
    assert_eq!(setup.fake.calls("conversations.leave").len(), 1);
}

#[tokio::test]
async fn titles_and_channel_descriptions_are_shown_and_ones_own_title_changes() {
    let fake = with_ann().await;
    fake.member(member("ME", "Name of ME"));
    let mut garden = channel("C9", "garden");
    garden["purpose"] = json!({ "value": "Seeds &amp; <https://garden.example|soil>" });
    garden["topic"] = json!({ "value": "Tomatoes" });
    garden["num_members"] = json!(3);
    fake.have(garden);
    let setup = Setup::online(fake).await;
    setup.row("C9", |row| row.title == "#garden").await;
    let network = &setup.network;

    let profiles = network.profiles().expect("profile");
    let shown = profiles.chat_profile("a", "a:C9").await.unwrap();
    assert_eq!(shown.members, 3);
    let lines: Vec<&str> = shown.bio.lines().collect();
    assert_eq!(lines.len(), 2, "{lines:?}");
    assert!(lines[0].starts_with("Seeds & soil"), "{lines:?}");
    assert_eq!(lines[1], "Tomatoes");
    // Opened again: asked once.
    let asked = |fake: &Fake| {
        let all = fake.calls("conversations.info");
        let wide = |one: &&Fields| one.contains_key("include_num_members");
        all.iter().filter(wide).count()
    };
    assert_eq!(profiles.chat_profile("a", "a:C9").await.unwrap(), shown);
    assert_eq!(asked(&setup.fake), 1);

    let bio = network.bio().expect("ownBio");
    let own = bio.own_bio("a").await.unwrap();
    assert_eq!((own.text.as_str(), own.rule.limit), ("Gardener", None));
    let set = bio.set_own_bio("a", "Head\ngardener ").await.unwrap();
    assert_eq!(set.text, "Head gardener");
    let sent = &setup.fake.calls("users.profile.set")[0]["profile"];
    let sent: Value = serde_json::from_str(sent).unwrap();
    assert_eq!(sent, json!({ "title": "Head gardener" }));
    assert_eq!(bio.own_bio("a").await.unwrap().text, "Head gardener");

    // A login from before the permission was in the app's description.
    setup.fake.refuse("users.profile.set", "missing_scope");
    let error = bio.set_own_bio("a", "Other").await.unwrap_err();
    assert!(error.to_string().contains("lacks a permission"), "{error}");
    assert_eq!(bio.own_bio("a").await.unwrap().text, "Head gardener");
}

#[tokio::test]
async fn a_channel_lists_who_is_in_it_page_by_page() {
    let fake = with_ann().await;
    let mut garden = channel("C9", "garden");
    garden["people"] = json!(["ann", "ME", "stranger"]);
    fake.have(garden);
    let setup = Setup::online(fake).await;
    setup.row("C9", |row| row.title == "#garden").await;
    let lists = setup.network.member_lists().expect("groupMembers");
    let first = lists.group_members("a", "a:C9", None).await.unwrap();
    let named = |page: &MemberPage| -> Vec<(String, Relation)> {
        let one = |member: &GroupMember| (member.person.name.clone(), member.person.relation);
        page.members.iter().map(one).collect()
    };
    let expected = [
        ("Name of ann", Relation::None),
        ("Name of ME", Relation::Me),
    ];
    assert_eq!(
        named(&first),
        expected.map(|(name, is)| (name.to_owned(), is))
    );
    assert_eq!(first.members[0].person.chat_id.as_deref(), Some("a:D1"));
    let next = first.next.expect("more");
    let last = lists.group_members("a", "a:C9", Some(&next)).await.unwrap();
    // Slack would not say who this is.
    assert_eq!(named(&last), [("Someone".to_owned(), Relation::None)]);
    assert_eq!(last.next, None);
}

#[tokio::test]
async fn a_chat_is_marked_unread_where_slack_keeps_the_mark() {
    let fake = with_ann().await;
    let setup = Setup::online(fake).await;
    setup.held("D1", |all| all.len() == 1).await;
    let marks = setup.network.mark_unread().expect("markUnread");
    marks.set_chat_read("a", "a:D1", false).await.unwrap();
    let asked = setup.fake.calls("conversations.mark");
    assert_eq!(asked.last().unwrap()["ts"], "10.000099");
    assert!(setup.row("D1", |row| row.marked_unread).await.marked_unread);
}

/// Ghost mode asks for no read mark and no typing; what the client does by
/// itself (it connects, hears, reads histories and sends) tells neither.
#[tokio::test]
async fn in_ghost_mode_nothing_is_told() {
    let setup = Setup::online(with_ann().await).await;
    setup.network.set_ghost("a", true).await.expect("ghost");
    setup.fake.post("D1", said("ann", 40, "seen?"));
    setup.held("D1", |all| all.len() == 2).await;
    setup.say("D1", "a word", None).await;
    tokio::time::sleep(Duration::from_millis(500)).await;
    for told in ["conversations.mark", "users.setPresence", "users.setActive"] {
        assert!(setup.fake.calls(told).is_empty(), "{told}");
    }
}

/// Slack is told of what was read some seconds later, all at once: not where
/// ghost mode came on meanwhile.
#[tokio::test]
async fn a_read_mark_that_waits_goes_by_ghost_mode() {
    let setup = Setup::online(with_ann().await).await;
    let on: crm_chat_network::GhostRules = Arc::new(|chat| chat == "a:D1");
    let elsewhere: crm_chat_network::GhostRules = Arc::new(|chat| chat == "a:D9");
    let turned = [(elsewhere.clone(), 1), (on, 1), (elsewhere, 2)];
    for (n, (rules, told)) in (40..).zip(turned) {
        setup.network.ghost_rules("a", Arc::new(|_| false));
        setup.fake.post("D1", said("ann", n, "seen?"));
        let all = setup.held("D1", |all| all.iter().any(|m| m.id == ts(n)));
        let ids: Vec<String> = all.await.iter().map(|one| one.id.clone()).collect();
        let read = setup.network.mark_read("a", "a:D1", &ids);
        read.await.expect("read here");
        setup.network.ghost_rules("a", rules);
        tokio::time::sleep(Duration::from_secs(1)).await;
        assert_eq!(setup.fake.calls("conversations.mark").len(), told);
    }
}
