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

use crate::client::GoogleChat;
use crate::fake::{chat, group, said, Fake, ME};
use crate::wire;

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
        GoogleChat {
            hosts: fake.hosts(),
            pause: Duration::from_millis(10),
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

fn window(url: &str, names: &[&str]) -> WindowLogin {
    WindowLogin {
        url: url.to_owned(),
        cookies: names
            .iter()
            .map(|name| WindowCookie {
                name: (*name).to_owned(),
                value: name.to_lowercase(),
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

impl Setup {
    fn new(fake: Fake) -> Self {
        let name = format!("gchat-{}", crm_chat_account_kit::files::random_hex(8));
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
        setup
            .network
            .begin_login("a", LoginMethod::Window)
            .await
            .expect("a window");
        let login = window(&format!("{}/u/0/", setup.fake.address), &["SID", "OSID"]);
        let step = setup.network.finish_window("a", login).await.expect("in");
        let Some(AuthStep::Authorized { account }) = step else {
            panic!("not in: {step:?}");
        };
        assert!(format!("{account:?}").contains("Me Myself"));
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
}

async fn with_ann() -> Fake {
    let fake = Fake::start().await;
    fake.have(chat("dm-1", &[ME, "ann"]));
    fake
}

#[tokio::test]
async fn the_login_is_over_once_google_chat_opens() {
    let setup = Setup::new(with_ann().await);
    setup
        .network
        .begin_login("a", LoginMethod::Window)
        .await
        .unwrap();
    let chat = format!("{}/u/0/", setup.fake.address);
    for early in [
        window("https://accounts.google.com/signin", &["SID"]),
        window(&chat, &["NID"]),
    ] {
        assert_eq!(setup.network.finish_window("a", early).await, Ok(None));
    }
    setup.fake.end_login();
    let early = window(&chat, &["SID"]);
    assert_eq!(setup.network.finish_window("a", early).await, Ok(None));
    let page = setup.network.login_page().unwrap();
    assert!(page.url.starts_with("https://accounts.google.com/"));
}

#[tokio::test]
async fn a_pasted_session_logs_in_and_an_ended_one_does_not() {
    let setup = Setup::new(with_ann().await);
    let paste = async || {
        let keys = Keys(vec!["SID=sid; OSID=osid; other=3".into()]);
        setup
            .network
            .begin_login("a", LoginMethod::Keys { keys })
            .await
    };
    let step = paste().await;
    assert!(matches!(step, Ok(AuthStep::Authorized { .. })), "{step:?}");
    setup.network.logout("a").await.unwrap();
    setup.fake.end_login();
    let refused = paste().await.unwrap_err().to_string();
    assert!(refused.contains("did not accept this session"), "{refused}");
    assert!(setup.network.restore().await.unwrap().is_empty());
}

#[tokio::test]
async fn the_chats_and_threads_come_and_the_login_is_kept() {
    let fake = with_ann().await;
    let mut space = chat("space-2", &[]);
    space.name = "Garden".into();
    space.shape = 5;
    fake.have(space);
    let mut left = chat("space-3", &[]);
    left.reading = None;
    fake.have(left);
    fake.had(said("dm-1", "", "m1", ME, 10, "hi Ann"));
    fake.had(said("dm-1", "", "m2", "ann", 11, "hi you"));
    fake.had(said("space-2", "", "t1", "bob", 20, "What to plant?"));
    fake.had(said("space-2", "t1", "t2", "ann", 21, "Beans"));
    fake.thread("t1");
    let setup = Setup::online(fake).await;
    setup
        .row("dm-1", |row| row.title == "Ann" && row.text == "hi you")
        .await;
    let all = setup.held("dm-1", |all| all.len() == 2).await;
    assert!(all[0].outgoing && !all[1].outgoing);
    let all = setup.held("space-2", |all| all.len() == 2).await;
    assert_eq!(all[0].sender.as_ref().unwrap().name, "Bob");
    let reply = all[1].reply.as_ref().expect("in the thread");
    assert_eq!(
        (reply.message_id.as_str(), reply.text.as_str()),
        ("t1", "What to plant?")
    );
    let rows = setup.network.chat_previews("a").await.unwrap();
    assert!(rows.iter().all(|row| row.id != "a:space-3"));

    // The next start needs no login, and catches up.
    setup.network.close().await;
    setup
        .fake
        .had(said("dm-1", "", "m3", "ann", 30, "still there?"));
    let again = network(&setup.fake, &setup.root);
    assert_eq!(again.restore().await.unwrap().len(), 1);
    until("the missed message", || async {
        let all = again.messages("a", "a:dm-1", None).await.ok()?;
        (all.last()?.text == "still there?").then_some(())
    })
    .await;
}

#[tokio::test]
async fn text_goes_out_once_and_replies_find_their_place() {
    for copy_first in [false, true] {
        let fake = with_ann().await;
        let mut space = chat("space-2", &[]);
        space.shape = 5;
        fake.have(space);
        fake.had(said("dm-1", "", "m1", "ann", 10, "hello?"));
        fake.had(said("space-2", "", "t1", "bob", 20, "What to plant?"));
        let setup = Setup::online(fake).await;
        if copy_first {
            setup.fake.copy_first();
        }
        setup.held("dm-1", |all| all.len() == 1).await;
        setup.held("space-2", |all| all.len() == 1).await;
        let sent = setup.say("dm-1", "yes", Some("m1")).await;
        assert_eq!(sent.id, setup.fake.id_of_last());
        assert_eq!(sent.sending, None);
        let all = setup.messages("dm-1").await;
        assert_eq!(all.len(), 2, "one message, not its copy too");
        let asked: Vec<wire::CreateTopic> = setup.fake.asked("create_topic");
        let target = asked[0].info.clone().unwrap().reply.expect("quotes");
        assert_eq!(
            (target.id.unwrap().id.as_str(), target.at),
            ("m1", 10_000_000)
        );
        assert!(asked[0].history);

        setup.say("space-2", "Beans", Some("t1")).await;
        let asked: Vec<wire::CreateMessage> = setup.fake.asked("create_message");
        assert_eq!(
            asked[0].parent,
            Some(wire::Parent::of(&group("space-2"), "t1"))
        );
    }
}

#[tokio::test]
async fn events_change_what_is_shown() {
    let fake = with_ann().await;
    fake.had(said("dm-1", "", "m1", ME, 10, "hi"));
    let setup = Setup::online(fake).await;
    setup.held("dm-1", |all| all.len() == 1).await;
    let fake = &setup.fake;
    let id = said("dm-1", "", "m2", "ann", 0, "").id;
    fake.post(said("dm-1", "", "m2", "ann", 11, "helo"));
    setup.held("dm-1", |all| all.len() == 2).await;
    assert_eq!(setup.row("dm-1", |_| true).await.unread, 1);

    let mut better = said("dm-1", "", "m2", "ann", 11, "hello");
    better.edited = 12_000_000;
    let mine = said("dm-1", "", "m1", ME, 0, "").id;
    fake.events(vec![
        wire::Body {
            posted: Some(wire::Posted {
                message: Some(better),
            }),
            ..Default::default()
        },
        wire::Body {
            reacted: Some(wire::Reacted {
                id: mine,
                emoji: Some(wire::Emoji {
                    unicode: "👍".into(),
                }),
                who: Some(wire::UserId::person("ann")),
                kind: wire::ADD,
            }),
            ..Default::default()
        },
    ]);
    let all = setup
        .held("dm-1", |all| {
            all[1].text == "hello" && !all[0].reactions.is_empty()
        })
        .await;
    assert!(all[1].edited);

    fake.event(wire::Body {
        receipts: Some(wire::ReceiptsChanged {
            group: Some(group("dm-1")),
            receipts: Some(wire::Receipts {
                list: vec![wire::Receipt {
                    at: 12_000_000,
                    who: Some(wire::User {
                        id: Some(wire::UserId::person("ann")),
                        ..Default::default()
                    }),
                }],
            }),
        }),
        deleted: Some(wire::Deleted { id }),
        ..Default::default()
    });
    setup.row("dm-1", |row| row.receipt == Receipt::Read).await;
    assert_eq!(setup.messages("dm-1").await.len(), 1);

    let _ = setup.network.updates("a", true).await;
    fake.event(wire::Body {
        typing: Some(wire::Typing {
            state: wire::TYPING,
            who: Some(wire::UserId::person("ann")),
            place: Some(wire::Place {
                group: Some(group("dm-1")),
                topic: None,
            }),
        }),
        ..Default::default()
    });
    until("the typing", || async {
        let events = setup.network.updates("a", false).await.ok()?;
        let typing = |event: &LiveEvent| matches!(event, LiveEvent::Activity(who) if who.action == Activity::Typing);
        events.iter().any(typing).then_some(())
    })
    .await;
}

#[tokio::test]
async fn a_new_chat_gets_its_name() {
    let setup = Setup::online(with_ann().await).await;
    setup.fake.have(chat("dm-9", &[ME, "zoe"]));
    setup.fake.post(said("dm-9", "", "z1", "zoe", 50, "hey"));
    let row = setup.row("dm-9", |row| row.title == "Zoe").await;
    assert_eq!(row.text, "hey");
}

#[tokio::test]
async fn files_go_both_ways() {
    let fake = with_ann().await;
    let upload = |token: &str, name: &str, mime: &str| wire::Annotation {
        kind: wire::UPLOAD,
        upload: Some(wire::Upload {
            token: token.into(),
            name: name.into(),
            mime: mime.into(),
            size: Some(vec![8, 40, 16, 30]),
            ..Default::default()
        }),
        ..Default::default()
    };
    fake.has_file("f1", b"a picture");
    fake.has_file("f2", b"a paper");
    let mut both = said("dm-1", "", "m1", "ann", 10, "look");
    both.annotations = vec![
        upload("f1", "a.png", "image/png"),
        upload("f2", "b.pdf", "application/pdf"),
    ];
    fake.had(both);
    let setup = Setup::online(fake).await;
    let all = setup.held("dm-1", |all| all.len() == 2).await;
    assert_eq!(all[0].text, "look");
    let expected = [
        (MediaKind::Photo, &b"a picture"[..]),
        (MediaKind::Document, b"a paper"),
    ];
    for (message, (kind, bytes)) in all.iter().zip(expected) {
        let media = message.media.as_ref().unwrap();
        assert_eq!((media.kind, media.width, media.height), (kind, 40, 30));
        let file = setup.network.file("a", media.file_id).await.unwrap();
        assert_eq!(BASE64.decode(file).unwrap(), bytes);
    }

    let data = BASE64.encode(b"%PDF mine");
    let part = setup.network.upload_part("a", None, 0, &data).await;
    let sent = Upload {
        kind: MediaKind::Document,
        part: Some(part.unwrap()),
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
    let sent = setup.network.send_media("a", "a:dm-1", sent).await.unwrap();
    let made = setup.fake.last();
    let file = made.annotations[0].upload.clone().unwrap();
    assert_eq!(
        (made.text.as_str(), file.name.as_str()),
        ("read this", "mine.pdf")
    );

    // Its text changes; the file stays with it.
    let edits = setup.network.edits().expect("edits");
    edits
        .edit_message("a", "a:dm-1", &sent.id, "read that")
        .await
        .unwrap();
    let asked: Vec<wire::EditMessage> = setup.fake.asked("edit_message");
    assert_eq!(
        asked[0].annotations[0].upload.as_ref().unwrap().token,
        file.token
    );
}

#[tokio::test]
async fn reactions_reads_typing_and_deletes_reach_google() {
    let fake = with_ann().await;
    fake.had(said("dm-1", "", "m1", "ann", 10, "one"));
    fake.had(said("dm-1", "", "m2", ME, 11, "two"));
    let setup = Setup::online(fake).await;
    setup.held("dm-1", |all| all.len() == 2).await;
    let network = &setup.network;
    for (emoji, add) in [("👍", true), ("🎉", true), ("🎉", false)] {
        network
            .react("a", "a:dm-1", "m1", emoji, add)
            .await
            .unwrap();
    }
    let asked: Vec<wire::React> = setup.fake.asked("update_reaction");
    let asked: Vec<_> = asked
        .into_iter()
        .map(|ask| (ask.emoji.unwrap().unicode, ask.kind))
        .collect();
    let expected = [
        ("👍", wire::ADD),
        ("👍", wire::REMOVE),
        ("🎉", wire::ADD),
        ("🎉", wire::REMOVE),
    ];
    assert_eq!(
        asked,
        expected.map(|(emoji, kind)| (emoji.to_owned(), kind))
    );

    setup.fake.post(said("dm-1", "", "m3", "ann", 12, "three"));
    setup.held("dm-1", |all| all.len() == 3).await;
    network
        .mark_read("a", "a:dm-1", &["m3".to_owned()])
        .await
        .unwrap();
    let asked: Vec<wire::MarkRead> = setup.fake.asked("mark_group_readstate");
    assert_eq!(asked[0].read, 12_000_000);

    let typing = network.typing().expect("typing");
    typing
        .chat_action("a", "a:dm-1", Activity::Typing)
        .await
        .unwrap();
    let asked: Vec<wire::SetTyping> = setup.fake.asked("set_typing_state");
    assert_eq!(asked[0].state, wire::TYPING);

    // Only this account's own messages can go, and then for everyone.
    let deletes = network.deletes().expect("deletes");
    let one = |id: &str| [id.to_owned()];
    assert!(deletes
        .delete_messages("a", "a:dm-1", &one("m1"), false)
        .await
        .is_err());
    let actions = network.message_actions("a", "a:dm-1", "m1").await.unwrap();
    assert!(!actions.can_delete_for_self && !actions.can_delete_for_all && !actions.can_edit);
    deletes
        .delete_messages("a", "a:dm-1", &one("m2"), true)
        .await
        .unwrap();
    let asked: Vec<wire::DeleteMessage> = setup.fake.asked("delete_message");
    assert_eq!(asked[0].id.as_ref().unwrap().id, "m2");
}

#[tokio::test]
async fn it_goes_on_after_a_break_and_with_a_new_token() {
    let setup = Setup::online(with_ann().await).await;
    for forget in [false, true] {
        setup.fake.hang_up(forget);
        let id = format!("m{forget}");
        // Posted while no channel is open: the list tells of it, or the next
        // event does.
        setup
            .fake
            .had(said("dm-1", "", &id, "ann", 40 + i64::from(forget), "x"));
        if forget {
            setup
                .held("dm-1", |all| all.iter().any(|m| m.id == id))
                .await;
        }
    }
    setup.fake.stale_token();
    setup.say("dm-1", "through", None).await;
}

#[tokio::test]
async fn ended_at_google_or_here_the_login_is_gone() {
    let setup = Setup::online(with_ann().await).await;
    setup.fake.end_login();
    until("the end", || async {
        (setup.network.connection("a").await.ok()? == Connection::LoggedOut).then_some(())
    })
    .await;

    let setup = Setup::online(with_ann().await).await;
    setup.network.logout("a").await.unwrap();
    assert!(!setup.fake.logged_in());
    assert!(setup.network.restore().await.unwrap().is_empty());
}

#[tokio::test]
async fn people_are_described_and_a_chat_is_marked_unread() {
    let fake = with_ann().await;
    fake.have(chat("space-1", &[]));
    fake.had(said("dm-1", "", "m1", "ann", 12, "hello"));
    let setup = Setup::online(fake).await;
    setup.held("dm-1", |all| all.len() == 1).await;
    let network = &setup.network;

    let people = network.people().expect("people");
    let ann = people.person_of_chat("a", "a:dm-1").await.unwrap();
    let ann = ann.expect("Ann");
    assert_eq!((ann.user.as_str(), ann.name.as_str()), ("ann", "Ann"));
    assert_eq!(ann.emails, ["ann@example.com"]);
    assert_eq!(ann.chat_id.as_deref(), Some("a:dm-1"));
    assert!(ann.actions.is_empty());
    assert_eq!(people.person_chat("a", "ann").await.unwrap().id, "a:dm-1");
    assert!(people.person_chat("a", "zed").await.is_err());
    assert!(people.find_people("a", "ann").await.is_err());

    let photos = network.photos_of().expect("photos");
    let page = photos.profile_photos("a", "ann", None).await.unwrap();
    assert_eq!(page.photos.len(), 1);

    let marks = network.mark_unread().expect("markUnread");
    marks.set_chat_read("a", "a:dm-1", false).await.unwrap();
    let asked: Vec<wire::MarkRead> = setup.fake.asked("mark_group_readstate");
    assert_eq!(asked.last().unwrap().read, 12_000_000 - 1);
    assert!(
        setup
            .row("dm-1", |row| row.marked_unread)
            .await
            .marked_unread
    );
}

#[test]
fn pictures_are_asked_for_large() {
    assert_eq!(
        crate::client::larger("//lh3.example/a/b=s64", 1024),
        "https://lh3.example/a/b=s1024"
    );
    assert_eq!(
        crate::client::larger("https://x.example/p.png", 1024),
        "https://x.example/p.png"
    );
}

/// Ghost mode asks for no read mark and no typing; what the client does by
/// itself (it connects, hears, reads histories and sends) tells neither.
#[tokio::test]
async fn in_ghost_mode_nothing_is_told() {
    let fake = with_ann().await;
    fake.had(said("dm-1", "", "m1", "ann", 10, "one"));
    let setup = Setup::online(fake).await;
    setup.network.set_ghost("a", true).await.expect("ghost");
    setup.fake.post(said("dm-1", "", "m2", "ann", 11, "seen?"));
    setup.held("dm-1", |all| all.len() == 2).await;
    setup.say("dm-1", "a word", None).await;
    tokio::time::sleep(Duration::from_millis(500)).await;
    let read: Vec<wire::MarkRead> = setup.fake.asked("mark_group_readstate");
    let typing: Vec<wire::SetTyping> = setup.fake.asked("set_typing_state");
    assert!(read.is_empty() && typing.is_empty());
}
