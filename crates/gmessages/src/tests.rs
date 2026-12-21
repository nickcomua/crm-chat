//! The network against the relay and phone in `fake`, through the contract.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use base64::engine::general_purpose::STANDARD as BASE64;
use base64::Engine;
use crm_chat_account_kit::Accounts;
use crm_chat_core::{Connection, LiveEvent, MediaKind, Message, Receipt, SendOptions, Upload};
use crm_chat_network::Network;

use crate::client::{GoogleMessages, Pace};
use crate::crypto;
use crate::fake::{text, with_ann, Fake};
use crate::wire::{self, Action};

pub(crate) struct Setup {
    pub fake: Fake,
    pub root: PathBuf,
    pub network: Arc<dyn Network>,
}

impl Drop for Setup {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

pub(crate) fn network(fake: &Fake, root: &std::path::Path) -> Arc<dyn Network> {
    let short = Duration::from_millis(20);
    Arc::new(Accounts::new(
        root,
        GoogleMessages {
            hosts: fake.hosts(),
            pace: Pace {
                settle: short,
                acknowledge: short,
                ping: Duration::from_millis(200),
                answer: Duration::from_millis(500),
                phone: Duration::from_millis(500),
                pick: Duration::from_millis(1500),
            },
        },
    ))
}

/// Waits until `check` answers something.
pub(crate) async fn until<T, F: std::future::Future<Output = Option<T>>>(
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

impl Setup {
    pub async fn new(fake: Fake) -> Self {
        let name = format!("gmessages-{}", crm_chat_account_kit::files::random_hex(8));
        let root = std::env::temp_dir().join(name);
        let network = network(&fake, &root);
        Self {
            fake,
            root,
            network,
        }
    }

    /// Paired, with the chats fetched.
    async fn paired(fake: Fake) -> Self {
        let setup = Self::new(fake).await;
        setup.log_in("a").await;
        setup.ready().await;
        setup
    }

    pub async fn ready(&self) {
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

    pub async fn held(&self, chat: &str, done: impl Fn(&[Message]) -> bool) -> Vec<Message> {
        until("the messages", || async {
            Some(self.messages(chat).await).filter(|all| done(all))
        })
        .await
    }

    /// Waits for a trouble line in the live events.
    async fn said(&self, wanted: impl Fn(&str) -> bool) {
        until("the word on it", || async {
            let events = self.network.updates("a", false).await.ok()?;
            events
                .iter()
                .any(|event| matches!(event, LiveEvent::Trouble { text, .. } if wanted(text)))
                .then_some(())
        })
        .await;
    }

    pub async fn say(&self, chat: &str, words: &str, reply: Option<&str>) -> Message {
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

#[tokio::test]
async fn a_scanned_code_pairs_and_the_chats_come() {
    let fake = Fake::start().await;
    fake.have(wire::Conversation {
        latest: "m2".into(),
        at: 2_000_000,
        unread: true,
        ..with_ann("7")
    });
    fake.have(wire::Conversation {
        id: "8".into(),
        name: "Old".into(),
        folder: 2,
        ..with_ann("8")
    });
    fake.had(text("m1", "7", "1", 1000, "hi Ann"));
    fake.had(text("m2", "7", "2", 2000, "hi you"));
    let setup = Setup::paired(fake).await;
    let rows = setup.network.chat_previews("a").await.unwrap();
    let ann = rows.iter().find(|row| row.id == "a:7").expect("Ann's chat");
    assert_eq!(ann.unread, 1);
    let old = rows
        .iter()
        .find(|row| row.id == "a:8")
        .expect("the archived");
    assert!(old.archived && !ann.archived);
    let all = setup.held("7", |all| all.len() == 2).await;
    assert!(all[0].outgoing && !all[1].outgoing);
    assert_eq!(all[1].sender.as_ref().unwrap().name, "Ann");
    // What arrived is acknowledged.
    until("the acknowledgement", || async {
        (setup.fake.held() == 0).then_some(())
    })
    .await;

    // The next start goes on without a code.
    setup.network.close().await;
    let again = network(&setup.fake, &setup.root);
    assert_eq!(again.restore().await.unwrap().len(), 1);
    setup.fake.text(text("m3", "7", "2", 3000, "still there?"));
    until("the new message", || async {
        let all = again.messages("a", "a:7", None).await.ok()?;
        (all.last()?.text == "still there?").then_some(())
    })
    .await;
}

#[tokio::test]
async fn text_goes_out_once_and_its_receipts_come_back() {
    for copy_first in [false, true] {
        let fake = Fake::start().await;
        fake.have(with_ann("7"));
        if copy_first {
            fake.copy_first();
        }
        let setup = Setup::paired(fake).await;
        setup.say("7", "hello", None).await;
        let all = setup
            .held("7", |all| all.iter().all(|m| m.sending.is_none()))
            .await;
        assert_eq!(all.len(), 1, "one message, not its copy too");
        assert_eq!(
            (all[0].id.as_str(), all[0].text.as_str()),
            ("sent-0", "hello")
        );
        let asked: Vec<wire::SendMessage> = setup.fake.asked(Action::SendMessage);
        assert_eq!(asked[0].sim, Some(wire::Sim { kind: 2, number: 1 }));

        for (status, receipt) in [(2, Receipt::Delivered), (11, Receipt::Read)] {
            let mut sent = setup.fake.texts().pop().unwrap();
            sent.status.as_mut().unwrap().status = status;
            setup.fake.text(sent);
            until("the receipt", || async {
                let rows = setup.network.chat_previews("a").await.ok()?;
                (rows.iter().find(|row| row.id == "a:7")?.receipt == receipt).then_some(())
            })
            .await;
        }

        let reply = setup.say("7", "and again", Some("sent-0")).await;
        assert!(reply.reply.is_some());
        let asked: Vec<wire::SendMessage> = setup.fake.asked(Action::SendMessage);
        assert_eq!(asked[1].reply.as_ref().unwrap().message, "sent-0");
    }
}

#[tokio::test]
async fn a_failure_on_the_phone_is_said() {
    let fake = Fake::start().await;
    fake.have(with_ann("7"));
    let setup = Setup::paired(fake).await;
    setup.fake.refuse(true);
    let options = SendOptions::default();
    let sent = setup
        .network
        .send_message("a", "a:7", "no", None, &options)
        .await;
    let text = format!("{sent:?}");
    assert!(text.contains("texting app"), "{text}");
    setup.fake.refuse(false);
    setup.say("7", "later", None).await;
    setup
        .held("7", |all| all.iter().any(|m| m.id == "sent-0"))
        .await;
    let mut failed = setup.fake.texts().pop().unwrap();
    failed.status = Some(wire::Status {
        status: 8,
        error: "No signal".into(),
    });
    setup.fake.text(failed);
    let all = setup
        .held("7", |all| {
            all.iter().any(|m| m.id == "sent-0" && m.sending.is_some())
        })
        .await;
    assert!(format!("{:?}", all.last().unwrap().sending).contains("No signal"));
}

#[tokio::test]
async fn files_go_both_ways_encrypted() {
    let fake = Fake::start().await;
    fake.have(with_ann("7"));
    let setup = Setup::paired(fake).await;
    let picture = b"\xff\xd8\xff a picture".to_vec();
    let (sealed, key) = crypto::seal_file(&picture).unwrap();
    setup.fake.has_file("f1", sealed.clone());
    setup.fake.has_file("f2", sealed);
    let part = |id: &str| wire::Part {
        id: Some(format!("part-{id}")),
        file: Some(wire::File {
            id: id.into(),
            name: format!("{id}.jpg"),
            mime: "image/jpeg".into(),
            key: key.to_vec(),
            length: 16,
            size: Some(wire::Size {
                width: 40,
                height: 30,
            }),
            ..Default::default()
        }),
        ..Default::default()
    };
    // An MMS with two pictures and words: two messages here.
    let mut both = text("m1", "7", "2", 1000, "look");
    both.parts.extend([part("f1"), part("f2")]);
    setup.fake.text(both);
    let all = setup.held("7", |all| all.len() == 2).await;
    assert_eq!(all[0].text, "look");
    for message in &all {
        let media = message.media.as_ref().expect("a picture");
        assert_eq!((media.kind, media.width), (MediaKind::Photo, 40));
        let file = setup.network.file("a", media.file_id).await.unwrap();
        assert_eq!(BASE64.decode(file).unwrap(), picture);
    }

    let part = setup
        .network
        .upload_part("a", None, 0, &BASE64.encode(b"%PDF a paper"))
        .await
        .unwrap();
    let upload = Upload {
        kind: MediaKind::Document,
        part: Some(part),
        name: "paper.pdf".into(),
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
    };
    setup.network.send_media("a", "a:7", upload).await.unwrap();
    let asked: Vec<wire::SendMessage> = setup.fake.asked(Action::SendMessage);
    let parts = &asked[0].payload.as_ref().unwrap().parts;
    let file = parts[0].file.as_ref().unwrap();
    assert_eq!((file.format, file.name.as_str()), (25, "paper.pdf"));
    assert_eq!(parts[1].words.as_ref().unwrap().text, "read this");
    let opened = crypto::open_file(&setup.fake.file(&file.id), &file.key).unwrap();
    assert_eq!(opened, b"%PDF a paper");
}

#[tokio::test]
async fn reactions_reads_typing_and_deletes_reach_the_phone() {
    let fake = Fake::start().await;
    fake.have(wire::Conversation {
        latest: "m1".into(),
        at: 1_000_000,
        unread: true,
        ..with_ann("7")
    });
    fake.had(text("m1", "7", "2", 1000, "hi"));
    let setup = Setup::paired(fake).await;
    setup.held("7", |all| all.len() == 1).await;
    let ids = ["m1".to_owned()];
    setup.network.mark_read("a", "a:7", &ids).await.unwrap();
    until("the read", || async {
        let read: Vec<wire::MarkRead> = setup.fake.asked(Action::MarkRead);
        (read.first()?.message == "m1").then_some(())
    })
    .await;

    setup
        .network
        .react("a", "a:7", "m1", "👍", true)
        .await
        .unwrap();
    setup
        .network
        .react("a", "a:7", "m1", "❤️", true)
        .await
        .unwrap();
    let asked: Vec<wire::React> = setup.fake.asked(Action::React);
    let kinds: Vec<(i32, i32)> = asked
        .iter()
        .map(|ask| (ask.action, ask.emoji.as_ref().unwrap().kind))
        .collect();
    assert_eq!(kinds, [(1, 1), (3, 12)]);

    // Ann's own, beside this account's from the phone.
    let mut reacted = text("m1", "7", "2", 1000, "hi");
    reacted.reactions = vec![wire::Reacted {
        emoji: Some(crate::convert::emoji("😂")),
        people: vec!["1".into(), "2".into()],
    }];
    setup.fake.text(reacted);
    setup
        .held("7", |all| {
            let laughs = all[0].reactions.first();
            laughs.is_some_and(|r| r.emoji == "😂" && r.count == 2 && r.chosen)
        })
        .await;

    let typing = setup.network.typing().expect("typing");
    typing
        .chat_action("a", "a:7", crm_chat_core::Activity::Typing)
        .await
        .unwrap();
    let asked: Vec<wire::Typing> = setup.fake.asked(Action::Typing);
    assert!(asked[0].typing.as_ref().unwrap().typing);

    let deletes = setup.network.deletes().expect("deletes");
    deletes
        .delete_messages("a", "a:7", &ids, false)
        .await
        .unwrap();
    assert!(setup.messages("7").await.is_empty());
    let asked: Vec<wire::DeleteMessage> = setup.fake.asked(Action::DeleteMessage);
    assert_eq!(asked[0].message, "m1");
}

#[tokio::test]
async fn chats_are_muted_and_archived_on_the_phone() {
    let fake = Fake::start().await;
    fake.have(with_ann("7"));
    let setup = Setup::paired(fake).await;
    let mute = setup.network.mute().expect("mute");
    mute.set_muted("a", "a:7", true).await.unwrap();
    let archive = setup.network.archive().expect("archive");
    archive.set_archived("a", "a:7", true).await.unwrap();
    let asked: Vec<wire::UpdateConversation> = setup.fake.asked(Action::UpdateConversation);
    assert_eq!((asked[0].action, asked[0].conversation.as_str()), (5, "7"));
    assert_eq!(asked[1].change.as_ref().unwrap().folder, Some(2));
}

#[tokio::test]
async fn history_pages_back_to_the_first_message() {
    let fake = Fake::start().await;
    fake.have(wire::Conversation {
        latest: "m75".into(),
        at: 75_000_000,
        ..with_ann("7")
    });
    for n in 1..=75 {
        fake.had(text(
            &format!("m{n}"),
            "7",
            "2",
            n * 1000,
            &format!("old {n}"),
        ));
    }
    let setup = Setup::paired(fake).await;
    let mut seen: Vec<String> = Vec::new();
    let mut before = None;
    loop {
        let page = setup
            .network
            .messages("a", "a:7", before.as_deref())
            .await
            .unwrap();
        let Some(first) = page.first() else { break };
        before = Some(first.id.clone());
        seen.splice(0..0, page.into_iter().map(|message| message.text));
    }
    assert_eq!(
        seen,
        (1..=75).map(|n| format!("old {n}")).collect::<Vec<_>>()
    );
}

#[tokio::test]
async fn the_login_is_renewed_with_the_pairings_key() {
    let fake = Fake::start().await;
    fake.have(with_ann("7"));
    fake.short_tokens();
    let setup = Setup::paired(fake).await;
    // One at pairing, one renewed: the last is long.
    assert_eq!(setup.fake.tokens_given(), 2);
    setup.say("7", "with the new token", None).await;
    assert_eq!(setup.fake.tokens_given(), 2);
}

#[tokio::test]
async fn a_poll_that_ends_is_taken_up_again() {
    let fake = Fake::start().await;
    fake.have(with_ann("7"));
    let setup = Setup::paired(fake).await;
    setup.fake.drop_poll();
    setup.fake.text(text("m1", "7", "2", 1000, "meanwhile"));
    setup.held("7", |all| all.len() == 1).await;
}

#[tokio::test]
async fn a_replayed_message_does_not_undo_a_newer_one() {
    let fake = Fake::start().await;
    fake.have(with_ann("7"));
    let setup = Setup::paired(fake).await;
    setup.fake.text(text("m1", "7", "2", 1000, "as it is now"));
    setup.held("7", |all| all.len() == 1).await;
    setup.fake.replay(text("m1", "7", "2", 1000, "as it was"));
    setup.fake.text(text("m2", "7", "2", 2000, "after"));
    let all = setup.held("7", |all| all.len() == 2).await;
    let first = all.iter().find(|message| message.id == "m1").unwrap();
    assert_eq!(first.text, "as it is now");
}

#[tokio::test]
async fn writing_here_takes_over_from_another_browser() {
    let fake = Fake::start().await;
    fake.have(with_ann("7"));
    let setup = Setup::paired(fake).await;
    setup.fake.update(wire::Update {
        alert: Some(wire::Alert { kind: 1 }),
        ..Default::default()
    });
    let before = setup.fake.asked::<wire::Empty>(Action::Updates).len();
    tokio::time::sleep(Duration::from_millis(100)).await;
    setup.say("7", "mine again", None).await;
    assert_eq!(
        setup.fake.asked::<wire::Empty>(Action::Updates).len(),
        before + 1
    );
}

#[tokio::test]
async fn a_message_waits_for_a_sleeping_phone() {
    let fake = Fake::start().await;
    fake.have(with_ann("7"));
    let setup = Setup::paired(fake).await;
    setup.fake.sleep(true);
    let sent = setup.say("7", "when you wake", None).await;
    assert_eq!(sent.sending, Some(crm_chat_core::Sending::Pending));
    setup.said(|text| text.contains("does not answer")).await;
    setup.fake.sleep(false);
    setup.said(str::is_empty).await;
}

#[tokio::test]
async fn who_a_conversation_is_with_is_blocked_and_it_is_deleted_on_the_phone() {
    let fake = Fake::start().await;
    fake.have(with_ann("7"));
    let setup = Setup::paired(fake).await;
    let people = setup.network.people().expect("people");
    let ann = people
        .person_of_chat("a", "a:7")
        .await
        .unwrap()
        .expect("Ann");
    assert_eq!((ann.user.as_str(), ann.name.as_str()), ("2", "Ann"));
    assert_eq!(ann.phones, ["+15550101"]);
    assert_eq!(ann.actions, [crm_chat_core::PersonAction::Block]);
    assert_eq!(people.person_chat("a", "2").await.unwrap().id, "a:7");
    assert!(people.find_people("a", "+1555").await.is_err());

    let ann = people
        .relate("a", "2", crm_chat_core::PersonAction::Block, "")
        .await
        .unwrap();
    assert_eq!(ann.relation, crm_chat_core::Relation::Blocked);
    let ann = people
        .relate("a", "2", crm_chat_core::PersonAction::Unblock, "")
        .await
        .unwrap();
    assert_eq!(ann.relation, crm_chat_core::Relation::None);
    let asked: Vec<wire::UpdateConversation> = setup.fake.asked(Action::UpdateConversation);
    let codes: Vec<i32> = asked.iter().map(|one| one.action).collect();
    assert_eq!(codes, [7, 9]);

    let deletes = setup.network.delete_chats().expect("deleteChat");
    assert!(deletes.delete_chat("a", "a:7", true).await.is_err());
    deletes.delete_chat("a", "a:7", false).await.unwrap();
    let asked: Vec<wire::UpdateConversation> = setup.fake.asked(Action::UpdateConversation);
    assert_eq!(asked[2].change.as_ref().unwrap().folder, Some(3));
}
