//! The network against the service in `fake`, through the contract.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use base64::engine::general_purpose::STANDARD as BASE64;
use base64::Engine;
use crm_chat_account_kit::Accounts;
use crm_chat_core::{
    Activity, AuthStep, ChatPreview, Connection, LiveEvent, MediaKind, Message, Receipt,
    SendOptions, Upload,
};
use crm_chat_network::{BrowserIdentity, Keys, LoginMethod, Network, WindowCookie, WindowLogin};
use serde_json::{json, Value};

use crate::client::LinkedIn;
use crate::fake::{chat, person, said, Fake, CSRF, ME};
use crate::urn;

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
        LinkedIn {
            site: fake.site(),
            second: Duration::from_millis(10),
        },
    ))
}

/// Waits until `check` answers something; long, as the kit's waits after
/// lost connections are real and grow.
async fn until<T, F: std::future::Future<Output = Option<T>>>(
    what: &str,
    mut check: impl FnMut() -> F,
) -> T {
    for _ in 0..3000 {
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
    let csrf = format!("\"{CSRF}\"");
    let cookies = [("li_at", "token"), ("JSESSIONID", csrf.as_str())];
    window(&format!("{}/feed/", fake.site()), &cookies)
}

impl Setup {
    fn new(fake: Fake) -> Self {
        let name = format!("linkedin-{}", crm_chat_account_kit::files::random_hex(8));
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
        assert_eq!(account.title, "Name of me");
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
    fake.have(chat("2-ann", &["ann"]));
    fake.have(chat("2-group", &["ann", "bob"]));
    fake.had(said("2-ann", "m10", "ann", 10, "hello"));
    fake
}

#[tokio::test]
async fn a_pasted_session_logs_in() {
    let setup = Setup::new(with_ann().await);
    let paste = async |text: String| {
        let keys = Keys(vec![text]);
        setup
            .network
            .begin_login("a", LoginMethod::Keys { keys })
            .await
    };
    let missing = paste("li_at=token".into()).await.unwrap_err();
    assert!(missing
        .to_string()
        .starts_with("Missing or expired: JSESSIONID."));
    assert!(setup.fake.calls("").is_empty(), "nothing was asked");
    let step = paste(format!("li_at=token; JSESSIONID=\"{CSRF}\"")).await;
    assert!(matches!(step, Ok(AuthStep::Authorized { .. })), "{step:?}");
}

#[tokio::test]
async fn the_window_is_taken_over_once_the_person_is_in() {
    let setup = Setup::new(with_ann().await);
    let site = setup.fake.site();
    let csrf = format!("\"{CSRF}\"");
    let whole = [("li_at", "token"), ("JSESSIONID", csrf.as_str())];
    for early in [
        window(&format!("{site}/login"), &whole),
        window(&format!("{site}/checkpoint/challenge/x"), &whole),
        window("https://accounts.example/feed/", &whole),
        window(&format!("{site}/feed/"), &whole[1..]),
    ] {
        assert_eq!(setup.network.finish_window("a", early).await, Ok(None));
    }
    assert!(
        setup.fake.calls("").is_empty(),
        "nothing was asked meanwhile"
    );
    let other = [("li_at", "other"), ("JSESSIONID", csrf.as_str())];
    let other = window(&format!("{site}/feed/"), &other);
    assert_eq!(setup.network.finish_window("a", other).await, Ok(None));
    let step = setup
        .network
        .finish_window("a", logged_in(&setup.fake))
        .await;
    assert!(
        matches!(step, Ok(Some(AuthStep::Authorized { .. }))),
        "{step:?}"
    );
}

#[tokio::test]
async fn the_chats_come_and_the_login_is_kept() {
    let fake = with_ann().await;
    for number in 0..4 {
        let id = format!("2-more{number}");
        fake.have(chat(&id, &["zoe"]));
        fake.had(said(&id, &format!("z{number}"), "zoe", 5, "hi"));
    }
    let mut junk = chat("2-junk", &["seller"]);
    junk["categories"] = json!(["SPAM"]);
    fake.have(junk);
    let setup = Setup::online(fake).await;
    let ann = setup.row("2-ann", |row| row.title == "Name of ann").await;
    assert_eq!((ann.text.as_str(), ann.unread), ("hello", 1));
    let group = setup.row("2-group", |_| true).await;
    assert_eq!(group.title, "Name of ann, Name of bob");
    setup.row("2-more3", |row| row.text == "hi").await;
    let rows = setup.network.chat_previews("a").await.unwrap();
    assert!(rows.iter().all(|row| row.id != "a:2-junk"));

    let lists = setup.network.member_lists().expect("groupMembers");
    let page = lists.group_members("a", "a:2-group", None).await.unwrap();
    let names: Vec<_> = page.members.iter().map(|one| &one.person.name).collect();
    assert_eq!(names, ["Name of ann", "Name of bob", "Name of me"]);
    let ann = &page.members[0].person;
    assert_eq!(ann.chat_id.as_deref(), Some("a:2-ann"));
    assert_eq!(page.members[2].person.relation, crm_chat_core::Relation::Me);

    // The next start needs no login, and catches up from the last time.
    setup.network.close().await;
    for at in 20..60 {
        setup.fake.had(said(
            "2-ann",
            &format!("m{at}"),
            "ann",
            at,
            &format!("words {at}"),
        ));
    }
    setup.fake.lose("2-group");
    let again = network(&setup.fake, &setup.root);
    assert_eq!(again.restore().await.unwrap().len(), 1);
    until("the missed messages", || async {
        let rows = again.chat_previews("a").await.ok()?;
        let ann = rows.iter().find(|row| row.id == "a:2-ann")?;
        let gone = rows.iter().all(|row| row.id != "a:2-group");
        (gone && ann.unread == 41).then_some(())
    })
    .await;
    assert_eq!(setup.fake.calls(".74c17e85").len(), 1);
    assert_eq!(setup.fake.calls("GET /messaging/").len(), 1, "once a day");
}

#[tokio::test]
async fn history_is_asked_for_in_pages() {
    let fake = with_ann().await;
    for at in 100..150 {
        fake.had(said(
            "2-ann",
            &format!("m{at}"),
            "ann",
            at,
            &format!("words {at}"),
        ));
    }
    let setup = Setup::online(fake).await;
    let mut held = setup.held("2-ann", |all| all.len() >= 20).await;
    while held[0].id != "m10" {
        let older = setup
            .network
            .messages("a", "a:2-ann", Some(&held[0].id))
            .await
            .unwrap();
        assert!(!older.is_empty());
        held.splice(0..0, older);
    }
    assert_eq!(held.len(), 51);
}

#[tokio::test]
async fn text_goes_out_once_and_replies_quote() {
    let setup = Setup::online(with_ann().await).await;
    setup.held("2-ann", |all| all.len() == 1).await;
    let sent = setup.say("2-ann", "good morning", None).await;
    assert_eq!(sent.sending, None);
    let answer = setup.say("2-ann", "to you too", Some("m10")).await;
    let all = setup.held("2-ann", |all| all.len() == 3).await;
    assert_eq!(all[1].id, sent.id);
    assert_eq!(all[2].id, answer.id);
    assert!(all[1].outgoing);
    let calls = setup.fake.calls("action=createMessage");
    assert_eq!(calls[0].body["mailboxUrn"], urn::profile(ME));
    assert_eq!(calls[0].body["trackingId"].as_str().unwrap().len(), 16);
    let quote = &calls[1].body["message"]["renderContentUnions"][0]["repliedMessageContent"];
    assert_eq!(quote["originalMessageUrn"], urn::message(ME, "m10"));
    assert_eq!(quote["originalSenderUrn"], urn::participant("ann"));
    assert_eq!(quote["messageBody"]["text"], "hello");
}

#[tokio::test]
async fn a_request_is_accepted_by_answering_and_a_closed_chat_says_so() {
    let fake = Fake::start().await;
    let mut asked = chat("2-new", &["zoe"]);
    asked["state"] = json!("PENDING");
    fake.have(asked);
    let mut closed = chat("2-ad", &["seller"]);
    closed["disabledFeatures"] = json!([{ "disabledFeature": "REPLY" }]);
    fake.have(closed);
    fake.had(said("2-new", "m1", "zoe", 10, "May I?"));
    fake.had(said("2-ad", "m2", "seller", 10, "Buy"));
    let setup = Setup::online(fake).await;
    setup.say("2-new", "yes", None).await;
    let calls = setup.fake.calls("action=createMessage");
    assert_eq!(calls[0].body["conversationState"], "ACCEPTED");
    let _ = setup
        .network
        .send_message("a", "a:2-ad", "no", None, &SendOptions::default())
        .await;
    assert_eq!(setup.fake.calls("action=createMessage").len(), 1);
}

#[tokio::test]
async fn events_change_what_is_shown() {
    let setup = Setup::online(with_ann().await).await;
    let fake = &setup.fake;
    fake.post(said("2-ann", "m40", "ann", 40, "helo"));
    setup.held("2-ann", |all| all.len() == 2).await;
    setup
        .row("2-ann", |row| row.unread == 2 && row.text == "helo")
        .await;
    until("the delivery", || async {
        let told = fake.calls("DeliveryAcknowledgements");
        (told.first()?.body["messageUrns"][0] == urn::message(ME, "m40")).then_some(())
    })
    .await;

    let mut better = said("2-ann", "m40", "ann", 40, "hello again");
    better["messageBodyRenderFormat"] = json!("EDITED");
    fake.post(better);
    let message = json!({
        "entityUrn": urn::message(ME, "m40"),
        "conversation": { "entityUrn": urn::conversation(ME, "2-ann") },
        "deliveredAt": 40,
    });
    for (who, add, emoji) in [
        ("ann", true, "🎉"),
        ("ann", true, "👀"),
        ("ann", false, "👀"),
    ] {
        fake.event(
            "messageReactionSummariesTopic",
            "RealtimeReactionSummary",
            json!({
                "reactionAdded": add, "actor": person(who), "message": message,
                "reactionSummary": { "emoji": emoji, "count": 1 },
            }),
        );
    }
    let all = setup
        .held("2-ann", |all| {
            all[1].text == "hello again" && all[1].reactions.len() == 1
        })
        .await;
    assert!(all[1].edited);
    assert_eq!(all[1].reactions[0].emoji, "🎉");

    let chat_urn = json!({ "entityUrn": urn::conversation(ME, "2-ann") });
    let typing = json!({ "typingParticipant": person("ann"), "conversation": chat_urn });
    fake.event("typingIndicatorsTopic", "TypingIndicator", typing);
    setup
        .event("typing", |event| match event {
            LiveEvent::Activity(activity) => (activity.action == Activity::Typing).then_some(()),
            _ => None,
        })
        .await;

    // Read on the phone.
    let seen = json!({ "seenAt": 41, "message": message, "seenByParticipant": person(ME) });
    fake.event("messageSeenReceiptsTopic", "SeenReceipt", seen);
    setup.row("2-ann", |row| row.unread == 0).await;

    let mut recalled = said("2-ann", "m40", "ann", 40, "");
    recalled["messageBodyRenderFormat"] = json!("RECALLED");
    fake.post(recalled);
    setup.held("2-ann", |all| all.len() == 1).await;

    // A chat not known yet is fetched with its people.
    fake.have(chat("2-zoe", &["zoe"]));
    fake.post(said("2-zoe", "m50", "zoe", 50, "hi there"));
    setup
        .row("2-zoe", |row| {
            row.title == "Name of zoe" && row.text == "hi there"
        })
        .await;
    fake.event(
        "conversationDeletesTopic",
        "ConversationDelete",
        json!({ "entityUrn": urn::conversation(ME, "2-zoe") }),
    );
    until("the chat gone", || async {
        let rows = setup.network.chat_previews("a").await.ok()?;
        rows.iter().all(|row| row.id != "a:2-zoe").then_some(())
    })
    .await;
}

#[tokio::test]
async fn the_other_side_reads() {
    let setup = Setup::online(with_ann().await).await;
    let sent = setup.say("2-ann", "read me", None).await;
    setup.held("2-ann", |all| all.len() == 2).await;
    let message = json!({
        "entityUrn": urn::message(ME, &sent.id),
        "conversation": { "entityUrn": urn::conversation(ME, "2-ann") },
        "deliveredAt": 5001,
    });
    let seen = json!({ "seenAt": 6000, "message": message, "seenByParticipant": person("ann") });
    setup
        .fake
        .event("messageSeenReceiptsTopic", "SeenReceipt", seen);
    setup.row("2-ann", |row| row.receipt == Receipt::Read).await;
}

#[tokio::test]
async fn files_go_both_ways_and_a_stale_address_is_renewed() {
    let fake = with_ann().await;
    let with_files = |fake: &Fake, start: &str| {
        let mut both = said("2-ann", "m20", "ann", 20, "look");
        both["renderContent"] = json!([
            { "vectorImage": {
                "rootUrl": format!("{}/files/", fake.site()),
                "artifacts": [
                    { "width": 40, "height": 30, "fileIdentifyingUrlPathSegment": "small" },
                    { "width": 400, "height": 300, "fileIdentifyingUrlPathSegment": format!("{start}-a") },
                ],
            }},
            { "file": {
                "name": "b.pdf", "mediaType": "application/pdf", "byteSize": 7,
                "url": format!("{}/files/{start}-b", fake.site()),
            }},
        ]);
        both
    };
    fake.has_file("/files/old-a", b"a picture");
    fake.had(with_files(&fake, "old"));
    let setup = Setup::online(fake).await;
    let all = setup.held("2-ann", |all| all.len() == 3).await;
    assert_eq!(all[1].text, "look");
    let picture = all[1].media.as_ref().unwrap();
    assert_eq!(
        (picture.kind, picture.width, picture.height),
        (MediaKind::Photo, 400, 300)
    );
    let paper = all[2].media.as_ref().unwrap();
    assert_eq!(paper.kind, MediaKind::Document);
    let fetch = |file: i32| {
        let network = &setup.network;
        async move {
            BASE64
                .decode(network.file("a", file).await.unwrap())
                .unwrap()
        }
    };
    assert_eq!(fetch(picture.file_id).await, b"a picture");
    // The kept address of the paper is dead; its message has a new one.
    setup.fake.has_file("/files/new-b", b"a paper");
    setup.fake.had(with_files(&setup.fake, "new"));
    assert_eq!(fetch(paper.file_id).await, b"a paper");

    let part = setup
        .network
        .upload_part("a", None, 0, &BASE64.encode(b"%PDF mine"))
        .await
        .unwrap();
    let sent = Upload {
        kind: MediaKind::Document,
        part: Some(part),
        name: "mine.pdf".into(),
        caption: "read this".into(),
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
    };
    setup
        .network
        .send_media("a", "a:2-ann", sent)
        .await
        .unwrap();
    let body = &setup.fake.calls("action=createMessage")[0].body["message"];
    assert_eq!(body["body"]["text"], "read this");
    let file = &body["renderContentUnions"][0]["file"];
    assert_eq!(
        (&file["name"], &file["byteSize"]),
        (&json!("mine.pdf"), &json!(9))
    );
    let asset = urn::id(file["assetUrn"].as_str().unwrap()).to_owned();
    assert_eq!(
        setup.fake.file(&format!("/upload/{asset}")).unwrap(),
        b"%PDF mine"
    );
}

#[tokio::test]
async fn what_the_person_does_reaches_linkedin() {
    let fake = with_ann().await;
    fake.had(said("2-ann", "m11", ME, 11, "mine"));
    fake.had(said("2-ann", "m12", "ann", 12, "yours"));
    let setup = Setup::online(fake).await;
    setup.held("2-ann", |all| all.len() == 3).await;
    let network = &setup.network;
    network
        .react("a", "a:2-ann", "m12", "👍", true)
        .await
        .unwrap();
    network
        .react("a", "a:2-ann", "m12", "🎉", true)
        .await
        .unwrap();
    let asked: Vec<Value> = setup
        .fake
        .calls("eactWithEmoji")
        .into_iter()
        .map(|c| c.body)
        .collect();
    let emoji: Vec<&str> = asked
        .iter()
        .map(|one| one["emoji"].as_str().unwrap())
        .collect();
    assert_eq!(emoji, ["👍", "👍", "🎉"], "the first one is taken back");
    assert_eq!(asked[0]["messageUrn"], urn::message(ME, "m12"));

    network
        .mark_read("a", "a:2-ann", &["m12".to_owned()])
        .await
        .unwrap();
    until("the read mark", || async {
        let calls = setup.fake.calls("ids=List(");
        let entity = &calls.first()?.body["entities"][urn::conversation(ME, "2-ann")];
        (entity["patch"]["$set"]["read"] == true).then_some(())
    })
    .await;

    let edits = network.edits().expect("edits");
    edits
        .edit_message("a", "a:2-ann", "m11", "better")
        .await
        .unwrap();
    let deletes = network.deletes().expect("deletes");
    deletes
        .delete_messages("a", "a:2-ann", &["m11".to_owned()], true)
        .await
        .unwrap();
    let recalled = setup.fake.calls("action=recall");
    assert_eq!(recalled[0].body["messageUrn"], urn::message(ME, "m11"));
    let patched = setup.fake.calls("DashMessengerMessages/urn");
    assert_eq!(patched[0].body["patch"]["$set"]["body"]["text"], "better");
}

#[tokio::test]
async fn the_connection_comes_back() {
    let setup = Setup::online(with_ann().await).await;
    setup.fake.hang_up();
    until("a new stream", || async {
        (setup.fake.streams() > 1).then_some(())
    })
    .await;
    setup.is(Connection::Ready).await;
    // One refused stream does not end the login: the page still knows it.
    setup.fake.deaf(true);
    until("a look at the page", || async {
        (setup.fake.calls("GET /messaging/").len() > 1).then_some(())
    })
    .await;
    setup.fake.deaf(false);
    until("the next message", || async {
        setup
            .fake
            .post(said("2-ann", "m90", "ann", 90, "still here"));
        let rows = setup.network.chat_previews("a").await.ok()?;
        rows.iter()
            .any(|row| row.text == "still here")
            .then_some(())
    })
    .await;
}

#[tokio::test]
async fn a_check_of_linkedins_stops_the_account() {
    let setup = Setup::online(with_ann().await).await;
    setup.fake.check(Some("/checkpoint/challenge/x"));
    let page = setup
        .event("the page", |event| match event {
            LiveEvent::Trouble { page, .. } => page,
            _ => None,
        })
        .await;
    assert_eq!(
        page,
        format!("{}/checkpoint/challenge/x", setup.fake.site())
    );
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
async fn it_ends_as_linkedin_ends_it() {
    let setup = Setup::online(with_ann().await).await;
    setup.fake.end_login();
    setup.is(Connection::LoggedOut).await;
}

#[tokio::test]
async fn a_check_in_the_way_of_a_message_stops_the_account_too() {
    let setup = Setup::online(with_ann().await).await;
    setup.fake.check_quietly("/checkpoint/challenge/y");
    let sent = setup
        .network
        .send_message("a", "a:2-ann", "hello?", None, &SendOptions::default())
        .await;
    assert!(sent.is_err() || sent.is_ok_and(|message| message.sending.is_some()));
    setup.is(Connection::ActionRequired).await;
}

#[tokio::test]
async fn people_requests_marks_and_deletes() {
    let fake = Fake::start().await;
    let mut ann = chat("2-ann", &["ann"]);
    let member = &mut ann["conversationParticipants"][0]["participantType"]["member"];
    member["headline"] = json!({ "text": "Grows tomatoes" });
    member["profileUrl"] = json!("https://www.linkedin.com/in/ann-example");
    member["distance"] = json!("DISTANCE_1");
    member["profilePicture"] = json!({
        "rootUrl": format!("{}/files/ann-", "https://media.example"),
        "artifacts": [
            { "height": 100, "fileIdentifyingUrlPathSegment": "100.jpg" },
            { "height": 800, "fileIdentifyingUrlPathSegment": "800.jpg" },
        ],
    });
    fake.have(ann);
    let mut asked = chat("2-new", &["zoe"]);
    asked["state"] = json!("PENDING");
    fake.have(asked);
    fake.had(said("2-ann", "m10", "ann", 10, "hello"));
    fake.had(said("2-new", "m1", "zoe", 10, "May I?"));
    let setup = Setup::online(fake).await;
    let network = &setup.network;

    let people = network.people().expect("people");
    let ann = people.person_of_chat("a", "a:2-ann").await.unwrap();
    let ann = ann.expect("Ann");
    assert_eq!(ann.name, "Name of ann");
    assert_eq!(ann.bio, "Grows tomatoes");
    assert_eq!(ann.link, "https://www.linkedin.com/in/ann-example");
    assert_eq!(ann.relation, crm_chat_core::Relation::Friend);
    assert_eq!(ann.chat_id.as_deref(), Some("a:2-ann"));
    let row = people.person_chat("a", "ann").await.unwrap();
    assert_eq!(row.id, "a:2-ann");
    assert!(people.find_people("a", "zoe").await.is_err());
    let photos = network.photos_of().expect("photos");
    let page = photos.profile_photos("a", "ann", None).await.unwrap();
    assert_eq!(page.photos.len(), 1);

    let requests = network.requests().expect("requests");
    let waiting = requests.message_requests("a").await.unwrap();
    assert_eq!(waiting.len(), 1);
    assert_eq!(waiting[0].id, "a:2-new");
    requests.answer_request("a", "a:2-new", true).await.unwrap();
    let accepted = setup.fake.calls(CONVERSATION_PATH);
    let accepted = accepted
        .iter()
        .find(|call| call.body["patch"]["$set"]["state"] == "ACCEPTED");
    assert!(accepted.is_some(), "accepted at LinkedIn");
    assert!(requests.message_requests("a").await.unwrap().is_empty());

    let marks = network.mark_unread().expect("markUnread");
    marks.set_chat_read("a", "a:2-ann", false).await.unwrap();
    let name = urn::conversation(ME, "2-ann");
    let unread = setup.fake.calls("ids=List(");
    let unread = unread
        .iter()
        .find(|call| call.body["entities"][&name]["patch"]["$set"]["read"] == false);
    assert!(unread.is_some(), "marked unread at LinkedIn");

    let deletes = network.delete_chats().expect("deleteChat");
    assert!(deletes.delete_chat("a", "a:2-ann", true).await.is_err());
    deletes.delete_chat("a", "a:2-ann", false).await.unwrap();
    let gone = setup
        .fake
        .calls("DELETE /voyager/api/voyagerMessagingDashMessengerConversations/");
    assert_eq!(gone.len(), 1);
    assert!(setup
        .network
        .chat_previews("a")
        .await
        .unwrap()
        .iter()
        .all(|row| row.id != "a:2-ann"));
}

const CONVERSATION_PATH: &str = "POST /voyager/api/voyagerMessagingDashMessengerConversations/";

/// Ghost mode asks for no read mark and no typing; what the client does by
/// itself (it connects, hears, reads histories and sends) tells neither.
/// The heartbeats, which show the account as active, stop.
#[tokio::test]
async fn in_ghost_mode_nothing_is_told() {
    let setup = Setup::online(with_ann().await).await;
    let beats = || setup.fake.calls("action=sendHeartbeat");
    until("a heartbeat", || async {
        (!beats().is_empty()).then_some(())
    })
    .await;
    setup.network.set_ghost("a", true).await.expect("ghost");
    until("the last heartbeat", || async {
        (beats().last()?.body["isLastHeartbeat"] == true).then_some(())
    })
    .await;
    let quiet = beats().len();
    setup.fake.post(said("2-ann", "m11", "ann", 11, "seen?"));
    setup.held("2-ann", |all| all.len() == 2).await;
    setup.say("2-ann", "a word", None).await;
    // More than a minute of the test's.
    tokio::time::sleep(Duration::from_millis(1_500)).await;
    assert_eq!(beats().len(), quiet, "no heartbeats");
    assert!(setup.fake.calls("ids=List(").is_empty(), "no read mark");
    assert!(setup.fake.calls("action=typing").is_empty());

    // The next start is hidden from its first moment.
    setup.network.close().await;
    let network = network(&setup.fake, &setup.root);
    network.restore().await.expect("restored");
    until("the connection", || async {
        (network.connection("a").await.ok()? == Connection::Ready).then_some(())
    })
    .await;
    tokio::time::sleep(Duration::from_millis(700)).await;
    assert_eq!(beats().len(), quiet, "nor after a restart");
    network.set_ghost("a", false).await.expect("ghost off");
    until("heartbeats again", || async {
        (beats().last()?.body["isFirstHeartbeat"] == true).then_some(())
    })
    .await;
    network.close().await;
}

/// A login made while ghost mode is on: the account is hidden from its first
/// moment, before the page names it to the network.
#[tokio::test]
async fn a_new_account_is_hidden_where_ghost_mode_is_on_everywhere() {
    let setup = Setup::new(with_ann().await);
    let ghosts = setup.network.ghosts().expect("goes by ghost mode");
    ghosts.keep(Arc::new(|_| true));
    let step = setup.network.finish_window("a", logged_in(&setup.fake));
    step.await.expect("logged in");
    setup.is(Connection::Ready).await;
    tokio::time::sleep(Duration::from_millis(700)).await;
    assert!(setup.fake.calls("action=sendHeartbeat").is_empty());
}
