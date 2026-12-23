//! The network against the service in `fake`, through the contract.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use base64::engine::general_purpose::STANDARD as BASE64;
use base64::Engine;
use crm_chat_account_kit::Accounts;
use crm_chat_core::{
    Activity, AuthStep, ChatPreview, Connection, GroupMember, LiveEvent, MediaKind, Message,
    PersonAction, Receipt, Relation, SendOptions, Upload,
};
use crm_chat_network::{BrowserIdentity, Keys, LoginMethod, Network, WindowCookie, WindowLogin};
use serde_json::{json, Value};

use crate::client::X;
use crate::fake::{chat, id, said, time, Fake, ANN, BOB, CHAT, ME};
use crate::xchat;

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
        X {
            sites: fake.sites(),
            second: Duration::from_millis(2),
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

fn window(url: &str, cookies: &[(&str, &str)]) -> WindowLogin {
    WindowLogin {
        url: url.to_owned(),
        cookies: cookies
            .iter()
            .map(|(name, value)| WindowCookie {
                name: (*name).to_owned(),
                value: (*value).to_owned(),
                domain: "127.0.0.1".into(),
                path: "/".into(),
                expires: None,
                secure: false,
                http_only: true,
            })
            .collect(),
        identity: BrowserIdentity {
            user_agent: "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.0 Safari/605.1.15".into(),
            client_hints: Vec::new(),
            accept_language: "en-US".into(),
            time_zone: String::new(),
        },
        stored: BTreeMap::new(),
        late: false,
    }
}

fn logged_in(fake: &Fake) -> WindowLogin {
    let cookies = [("auth_token", "token"), ("ct0", "csrf"), ("twid", "u%3D1")];
    window(&format!("{}/home", fake.site()), &cookies)
}

impl Setup {
    fn new(fake: Fake) -> Self {
        let name = format!("x-{}", crm_chat_account_kit::files::random_hex(8));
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
        let step = setup
            .network
            .finish_window("a", logged_in(&setup.fake))
            .await;
        let Ok(Some(AuthStep::Authorized { account })) = step else {
            panic!("not in: {step:?}");
        };
        assert_eq!(account.title, "Me (@me)");
        setup.is(Connection::Ready).await;
        setup
    }

    async fn is(&self, wanted: Connection) {
        until("the connection", || async {
            (self.network.connection("a").await.ok()? == wanted).then_some(())
        })
        .await;
    }

    async fn held(&self, chat: &str, done: impl Fn(&[Message]) -> bool) -> Vec<Message> {
        until("the messages", || async {
            let all = self.network.messages("a", &format!("a:{chat}"), None).await;
            Some(all.expect("messages")).filter(|all| done(all))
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

    async fn event<T>(&self, what: &str, find: impl Fn(LiveEvent) -> Option<T>) -> T {
        until(what, || async {
            let events = self.network.updates("a", false).await.ok()?;
            events.into_iter().find_map(&find)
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
}

/// Ann, who has said hello, and a group.
async fn with_ann() -> Fake {
    let fake = Fake::start().await;
    fake.have(chat(CHAT, &[ANN]));
    fake.have(chat("900", &[ANN, BOB]));
    fake.had(said(CHAT, 10, ANN, "hello"));
    fake
}

#[tokio::test]
async fn the_window_is_taken_over_once_the_person_is_in() {
    let setup = Setup::new(with_ann().await);
    let site = setup.fake.site();
    let whole = [
        ("auth_token", "token"),
        ("ct0", "csrf"),
        ("twid", "\"u=1\""),
    ];
    for early in [
        window(&format!("{site}/i/flow/login"), &whole),
        window(&format!("{site}/account/access"), &whole),
        window("https://accounts.example/home", &whole),
        window(&format!("{site}/home"), &whole[1..]),
        window(&format!("{site}/home"), &whole[..2]),
    ] {
        assert_eq!(setup.network.finish_window("a", early).await, Ok(None));
    }
    assert!(
        setup.fake.calls("").is_empty(),
        "nothing was asked meanwhile"
    );
    let step = setup
        .network
        .finish_window("a", window(&format!("{site}/home"), &whole))
        .await;
    assert!(
        matches!(step, Ok(Some(AuthStep::Authorized { .. }))),
        "{step:?}"
    );
}

#[tokio::test]
async fn a_pasted_session_is_asked_about_and_kept() {
    let setup = Setup::new(with_ann().await);
    let paste = async |text: &str| {
        let keys = Keys(vec![text.to_owned()]);
        setup
            .network
            .begin_login("a", LoginMethod::Keys { keys })
            .await
    };
    let missing = paste("auth_token=token; twid=\"u=1\"").await.unwrap_err();
    assert!(missing.to_string().starts_with("Missing or expired: ct0."));
    assert!(setup.fake.calls("").is_empty(), "nothing was asked");
    assert!(!setup.root.join("a").exists(), "nothing is kept");
    let step = paste("auth_token=token; ct0=csrf; twid=\"u=1\"; ad=1").await;
    assert!(matches!(step, Ok(AuthStep::Authorized { .. })), "{step:?}");
    let kept = std::fs::read_to_string(setup.root.join("a/session.json")).unwrap();
    assert!(kept.contains("auth_token") && !kept.contains("\"ad\""));
}

#[tokio::test]
async fn an_account_with_x_chat_only_is_told_so() {
    let setup = Setup::new(with_ann().await);
    setup.fake.refuse(403, 141);
    let step = setup
        .network
        .finish_window("a", logged_in(&setup.fake))
        .await;
    let said = step.unwrap_err().to_string();
    assert!(said.contains("X Chat only"), "{said}");
}

#[tokio::test]
async fn the_chats_come_and_the_login_is_kept() {
    let fake = with_ann().await;
    fake.have(chat("1-8", &[BOB]));
    let mut junk = chat("1-9", &["9"]);
    junk["low_quality"] = json!(true);
    fake.have(junk);
    let setup = Setup::online(fake).await;
    let ann = setup.row(CHAT, |row| row.title == "Ann").await;
    assert_eq!((ann.text.as_str(), ann.unread), ("hello", 1));
    setup.row("900", |row| row.title == "Ann, Bob").await;
    setup.row("1-8", |row| row.title == "Bob").await;
    let rows = setup.network.chat_previews("a").await.unwrap();
    assert!(rows.iter().all(|row| row.id != "a:1-9"));
    let lists = setup.network.member_lists().expect("groupMembers");
    let page = lists.group_members("a", "a:900", None).await.unwrap();
    let who = |one: &GroupMember| (one.person.name.clone(), one.person.relation);
    let who: Vec<_> = page.members.iter().map(who).collect();
    assert_eq!(who.len(), 3);
    assert!(who.contains(&("Ann".to_owned(), Relation::None)), "{who:?}");
    assert!(who.iter().any(|(_, relation)| *relation == Relation::Me));

    // The next start needs no login, and goes on from the last time.
    setup.network.close().await;
    setup
        .fake
        .event("message", said(CHAT, 20, ANN, "still there?"));
    setup.fake.tire();
    let again = network(&setup.fake, &setup.root);
    assert_eq!(again.restore().await.unwrap().len(), 1);
    until("the missed message", || async {
        let rows = again.chat_previews("a").await.ok()?;
        let row = rows.iter().find(|row| row.id == format!("a:{CHAT}"))?;
        (row.text == "still there?" && row.unread == 2).then_some(())
    })
    .await;
    // Once at the login, and once after it.
    assert_eq!(setup.fake.calls("inbox_initial_state").len(), 2);
}

#[tokio::test]
async fn history_is_asked_for_in_pages() {
    let fake = Fake::start().await;
    fake.have(chat(CHAT, &[ANN]));
    let setup = Setup::online(fake).await;
    for at in 100..150 {
        setup.fake.had(said(CHAT, at, ANN, &format!("words {at}")));
    }
    let mut held = setup.held(CHAT, |all| all.len() >= 20).await;
    while held[0].id != id(100) {
        let older = setup
            .network
            .messages("a", &format!("a:{CHAT}"), Some(&held[0].id))
            .await
            .unwrap();
        assert!(!older.is_empty());
        held.splice(0..0, older);
    }
    assert_eq!(held.len(), 50);
}

#[tokio::test]
async fn text_goes_out_once_and_requests_are_accepted_by_answering() {
    let fake = with_ann().await;
    let mut asks = chat("1-8", &[BOB]);
    asks["trusted"] = json!(false);
    fake.have(asks);
    let setup = Setup::online(fake).await;
    setup.held(CHAT, |all| all.len() == 1).await;
    let sent = setup.say(CHAT, "good morning", None).await;
    assert_eq!(sent.sending, None);
    setup.say(CHAT, "to you too", Some(&id(10))).await;
    let all = setup.held(CHAT, |all| all.len() == 3).await;
    assert_eq!(all[1].id, sent.id);
    let calls = setup.fake.calls("new2.json");
    assert_eq!(calls[1].body["reply_to_dm_id"], id(10));
    assert_ne!(calls[0].body["request_id"], calls[1].body["request_id"]);
    assert!(setup.fake.calls("/accept").is_empty());
    let requests = setup.network.requests().expect("requests");
    until("the request", || async {
        let waiting = requests.message_requests("a").await.ok()?;
        waiting.iter().any(|row| row.id == "a:1-8").then_some(())
    })
    .await;
    setup.say("1-8", "yes", None).await;
    setup.say("1-8", "gladly", None).await;
    assert_eq!(setup.fake.calls("1-8/accept").len(), 1);
}

#[tokio::test]
async fn the_open_chat_is_heard_and_events_change_what_is_shown() {
    let setup = Setup::online(with_ann().await).await;
    let fake = &setup.fake;
    setup.held(CHAT, |all| all.len() == 1).await;
    until("the stream", || async { fake.listened_to().then_some(()) }).await;
    let topics = &fake.calls("live_pipeline/events")[0].with["topic"];
    assert_eq!(topics, "/dm_update/1-7,/dm_typing/1-7");
    fake.nudge(json!({ "dm_typing": { "conversation_id": CHAT, "user_id": ANN } }));
    setup
        .event("typing", |event| match event {
            LiveEvent::Activity(activity) => (activity.action == Activity::Typing).then_some(()),
            _ => None,
        })
        .await;

    let event = |at: i64, more: Value| {
        let mut event = json!({ "id": id(at), "conversation_id": CHAT });
        event
            .as_object_mut()
            .unwrap()
            .extend(more.as_object().unwrap().clone());
        event
    };
    fake.event("message", said(CHAT, 40, ANN, "helo"));
    fake.nudge(json!({ "dm_update": { "conversation_id": CHAT } }));
    setup.held(CHAT, |all| all.len() == 2).await;
    let words = json!({ "message_data": { "id": id(40), "text": "hello again" } });
    fake.event("message_edit", event(41, words));
    for (kind, at, who, emoji) in [
        ("reaction_create", 42, ANN, "👀"),
        ("reaction_create", 43, ANN, "🎉"),
        ("reaction_create", 44, BOB, "🔥"),
        ("reaction_delete", 45, BOB, "🔥"),
    ] {
        let given = json!({ "message_id": id(40), "sender_id": who, "emoji_reaction": emoji });
        fake.event(kind, event(at, given));
    }
    let all = setup
        .held(CHAT, |all| {
            all[1].text == "hello again" && all[1].reactions.len() == 1
        })
        .await;
    assert!(all[1].edited);
    assert_eq!(all[1].reactions[0].emoji, "🎉");

    fake.event(
        "conversation_read",
        event(46, json!({ "last_read_event_id": id(40) })),
    );
    setup.row(CHAT, |row| row.unread == 0).await;
    let gone = json!({ "messages": [{ "message_id": id(40) }] });
    fake.event("message_delete", event(47, gone));
    setup.held(CHAT, |all| all.len() == 1).await;

    // A chat not known yet is fetched with its people.
    fake.have(chat("1-8", &[BOB]));
    fake.event("message", said("1-8", 50, BOB, "hi there"));
    setup
        .row("1-8", |row| row.title == "Bob" && row.text == "hi there")
        .await;
    let mut gone = event(51, json!({}));
    gone["conversation_id"] = json!("1-8");
    fake.event("remove_conversation", gone);
    until("the chat gone", || async {
        let rows = setup.network.chat_previews("a").await.ok()?;
        rows.iter().all(|row| row.id != "a:1-8").then_some(())
    })
    .await;
}

#[tokio::test]
async fn the_other_side_reads() {
    let fake = Fake::start().await;
    let mut read = chat(CHAT, &[ANN]);
    read["participants"][0]["last_read_event_id"] = json!(id(11));
    fake.have(read);
    fake.had(said(CHAT, 11, ME, "read"));
    let setup = Setup::online(fake).await;
    setup.row(CHAT, |row| row.receipt == Receipt::Read).await;
    setup.fake.event("message", said(CHAT, 12, ME, "not yet"));
    setup
        .row(CHAT, |row| {
            row.text == "not yet" && row.receipt == Receipt::Sent
        })
        .await;
}

#[tokio::test]
async fn pictures_go_both_ways() {
    let fake = with_ann().await;
    let mut picture = said(CHAT, 20, ANN, "look https://t.co/p");
    picture["message_data"]["attachment"] = json!({ "photo": {
        "url": "https://t.co/p", "media_url_https": fake.has_file("/files/p.jpg", b"a picture"),
        "original_info": { "width": 40, "height": 30 },
    }});
    fake.had(picture);
    let setup = Setup::online(fake).await;
    let all = setup.held(CHAT, |all| all.len() == 2).await;
    assert_eq!(all[1].text, "look");
    let media = all[1].media.as_ref().unwrap();
    assert_eq!((media.kind, media.width), (MediaKind::Photo, 40));
    let file = setup.network.file("a", media.file_id).await.unwrap();
    assert_eq!(BASE64.decode(file).unwrap(), b"a picture");

    let data = BASE64.encode(b"mine");
    let part = setup
        .network
        .upload_part("a", None, 0, &data)
        .await
        .unwrap();
    let sent = Upload {
        kind: MediaKind::Photo,
        part: Some(part),
        name: "mine.png".into(),
        caption: "for you".into(),
        data: String::new(),
        width: 4,
        height: 3,
        duration: 0,
        self_destruct: None,
        waveform: String::new(),
        thumbnail: None,
        title: String::new(),
        performer: String::new(),
        reply_to: None,
        options: SendOptions::default(),
        spoiler: false,
    };
    let chat = format!("a:{CHAT}");
    setup.network.send_media("a", &chat, sent).await.unwrap();
    let body = &setup.fake.calls("new2.json")[0].body;
    assert_eq!(
        (&body["media_id"], &body["text"]),
        (&json!("55"), &json!("for you"))
    );
    let begun = &setup.fake.calls("upload.json")[0].with;
    assert_eq!(begun["media_category"], "dm_image");
    assert!(setup.fake.uploaded().windows(4).any(|part| part == b"mine"));
}

#[tokio::test]
async fn what_the_person_does_reaches_x() {
    let setup = Setup::online(with_ann().await).await;
    setup.held(CHAT, |all| all.len() == 1).await;
    let network = &setup.network;
    let chat = format!("a:{CHAT}");
    network
        .react("a", &chat, &id(10), "👍", true)
        .await
        .unwrap();
    let asked = &setup.fake.calls("AddMutation")[0].body["variables"];
    assert_eq!(asked["messageId"], id(10));
    assert_eq!(asked["emojiReactions"], json!(["👍"]));

    network.mark_read("a", &chat, &[id(10)]).await.unwrap();
    until("the read mark", || async {
        let calls = setup.fake.calls("mark_read");
        (calls.first()?.with["last_read_event_id"] == id(10)).then_some(())
    })
    .await;

    let deletes = network.deletes().expect("deletes");
    deletes
        .delete_messages("a", &chat, &[id(10)], false)
        .await
        .unwrap();
    let asked = setup.fake.calls("DMMessageDeleteMutation");
    assert_eq!(asked[0].body["variables"]["messageId"], id(10));
    setup.held(CHAT, <[Message]>::is_empty).await;
}

#[tokio::test]
async fn encrypted_chats_are_listed_and_say_what_they_are() {
    let fake = with_ann().await;
    let person =
        |id: &str, name: &str| json!({ "rest_id": id, "result": { "core": { "name": name } } });
    fake.have_locked(json!({
        "latest_message_events": [xchat::event("m1", "8", time(60), None)],
        "conversation_detail": {
            "conversation_id": "1:8", "participants_results": [person(ME, "Me"), person(BOB, "Bob")],
        },
    }));
    let setup = Setup::online(fake).await;
    let row = setup.row("1-8", |row| row.title == "Bob").await;
    assert_eq!((row.text.as_str(), row.unread), (xchat::LOCKED, 0));
    let sent = setup
        .network
        .send_message("a", "a:1-8", "hi", None, &SendOptions::default())
        .await;
    assert!(sent.is_err() || sent.is_ok_and(|message| message.sending.is_some()));
    assert!(
        setup.fake.calls("new2.json").is_empty(),
        "it could not be read there"
    );
    let all = setup.held("1-8", |all| !all.is_empty()).await;
    assert_eq!(all[0].text, xchat::LOCKED);
}

#[tokio::test]
async fn a_check_of_xs_stops_the_account() {
    let setup = Setup::online(with_ann().await).await;
    setup.fake.check();
    let page = setup
        .event("the page", |event| match event {
            LiveEvent::Trouble { page, .. } => page,
            _ => None,
        })
        .await;
    assert_eq!(page, format!("{}/account/access", setup.fake.site()));
    setup.is(Connection::ActionRequired).await;
    let asked = setup.fake.calls("").len();
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(
        setup.fake.calls("").len(),
        asked,
        "nothing is asked meanwhile"
    );
}

#[tokio::test]
async fn it_ends_as_x_ends_it() {
    let setup = Setup::online(with_ann().await).await;
    setup.fake.refuse(401, 32);
    setup.is(Connection::LoggedOut).await;
}

#[tokio::test]
async fn ones_own_bio_is_changed_and_kept() {
    let setup = Setup::online(with_ann().await).await;
    setup.held(CHAT, |all| all.len() == 1).await;
    let bio = setup.network.bio().expect("ownBio");
    let own = bio.own_bio("a").await.unwrap();
    assert_eq!((own.text.as_str(), own.rule.limit), ("", Some(160)));
    let set = bio.set_own_bio("a", " Grows\ntomatoes ").await.unwrap();
    assert_eq!(set.text, "Grows\ntomatoes");
    let sent = &setup.fake.calls("account/update_profile")[0].with;
    assert_eq!(sent.len(), 1, "nothing else of the profile is sent");
    assert_eq!(sent["description"], "Grows\ntomatoes");
    assert_eq!(bio.own_bio("a").await.unwrap().text, "Grows\ntomatoes");
    // Too long goes nowhere.
    assert!(bio.set_own_bio("a", &"x".repeat(161)).await.is_err());
    assert_eq!(setup.fake.calls("account/update_profile").len(), 1);
    setup.fake.refuse(403, 120);
    assert!(bio.set_own_bio("a", "Other").await.is_err());
    assert_eq!(bio.own_bio("a").await.unwrap().text, "Grows\ntomatoes");
}

#[tokio::test]
async fn people_are_found_followed_and_blocked_and_requests_answered() {
    let fake = with_ann().await;
    let mut asks = chat("1-8", &[BOB]);
    asks["trusted"] = json!(false);
    fake.have(asks);
    let setup = Setup::online(fake).await;
    setup.held(CHAT, |all| all.len() == 1).await;
    let network = &setup.network;
    let people = network.people().expect("people");

    let ann = people
        .person_of_chat("a", &format!("a:{CHAT}"))
        .await
        .unwrap();
    let ann = ann.expect("Ann");
    assert_eq!((ann.user.as_str(), ann.name.as_str()), (ANN, "Ann"));
    assert_eq!(ann.chat_id.as_deref(), Some("a:1-7"));
    assert_eq!(ann.link, "https://x.com/ann");
    assert_eq!(ann.actions, [PersonAction::Follow, PersonAction::Block]);
    assert!(people.person_of_chat("a", "a:900").await.unwrap().is_none());

    let found = people.find_people("a", "bo").await.unwrap();
    assert_eq!(found.len(), 1);
    assert!(found[0].private && found[0].photo.is_some());
    // X's news tells of everyone again, without photos: his stays.
    setup.fake.event("message", said(CHAT, 60, ANN, "news"));
    setup.held(CHAT, |all| all.len() == 2).await;
    let asked = &setup.fake.calls("search/typeahead")[0].with;
    assert_eq!(
        (asked["q"].as_str(), asked["src"].as_str()),
        ("bo", "compose_message")
    );

    // Bob's posts are for those he lets in: following him is asking.
    let bob = people
        .relate("a", BOB, PersonAction::Follow, "")
        .await
        .unwrap();
    assert_eq!(bob.relation, Relation::Asked);
    assert_eq!(
        setup.fake.calls("friendships/create")[0].with["user_id"],
        BOB
    );
    let ann = people
        .relate("a", ANN, PersonAction::Follow, "")
        .await
        .unwrap();
    assert_eq!(ann.relation, Relation::Following);
    let ann = people
        .relate("a", ANN, PersonAction::Block, "")
        .await
        .unwrap();
    assert_eq!(
        (ann.relation, ann.actions.as_slice()),
        (Relation::Blocked, &[PersonAction::Unblock][..])
    );
    assert_eq!(setup.fake.calls("blocks/create").len(), 1);

    let photos = network.photos_of().expect("photos");
    let page = photos.profile_photos("a", BOB, None).await.unwrap();
    assert_eq!(page.photos.len(), 1);

    let row = people.person_chat("a", ANN).await.unwrap();
    assert_eq!(row.id, "a:1-7");

    let mute = network.mute().expect("mute");
    mute.set_muted("a", "a:1-7", true).await.unwrap();
    assert_eq!(setup.fake.calls("1-7/disable_notifications").len(), 1);

    let requests = network.requests().expect("requests");
    until("the request", || async {
        let waiting = requests.message_requests("a").await.ok()?;
        waiting.iter().any(|row| row.id == "a:1-8").then_some(())
    })
    .await;
    requests.answer_request("a", "a:1-8", false).await.unwrap();
    assert_eq!(setup.fake.calls("1-8/delete").len(), 1);
    assert!(requests.message_requests("a").await.unwrap().is_empty());

    let deletes = network.delete_chats().expect("deleteChat");
    assert!(deletes.delete_chat("a", "a:1-7", true).await.is_err());
    deletes.delete_chat("a", "a:1-7", false).await.unwrap();
    assert_eq!(setup.fake.calls("1-7/delete").len(), 1);
}

/// Ghost mode asks for no read mark and no typing; what the client does by
/// itself (it connects, hears, reads histories and sends) tells neither.
#[tokio::test]
async fn in_ghost_mode_nothing_is_told() {
    let setup = Setup::online(with_ann().await).await;
    setup.network.set_ghost("a", true).await.expect("ghost");
    setup.fake.had(said(CHAT, 11, ANN, "seen?"));
    setup.held(CHAT, |all| !all.is_empty()).await;
    setup.say(CHAT, "a word", None).await;
    tokio::time::sleep(Duration::from_millis(500)).await;
    for told in ["mark_read", "TypingNotification", "update_last_seen"] {
        assert!(setup.fake.calls(told).is_empty(), "{told}");
    }
}
