//! The network against the relay and phone in `fake`, through the contract.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use base64::engine::general_purpose::STANDARD as BASE64;
use base64::Engine;
use crm_chat_account_kit::Accounts;
use crm_chat_core::{Connection, LiveEvent, MediaKind, Message, Receipt, SendOptions, Upload};
use crm_chat_network::Network;

use crate::check::CheckWindow;
use crate::client::{GoogleMessages, Pace};
use crate::crypto;
use crate::fake::{contact, text, with_ann, Fake, NO_NUMBER};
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
    network_with(fake, root, None)
}

pub(crate) fn network_with(
    fake: &Fake,
    root: &std::path::Path,
    window: Option<Arc<dyn CheckWindow>>,
) -> Arc<dyn Network> {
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
            window,
            ..GoogleMessages::default()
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

    /// Of an app with a window for Google's check.
    pub fn with(fake: Fake, window: Arc<dyn CheckWindow>) -> Self {
        let name = format!("gmessages-{}", crm_chat_account_kit::files::random_hex(8));
        let root = std::env::temp_dir().join(name);
        let network = network_with(&fake, &root, Some(window));
        Self {
            fake,
            root,
            network,
        }
    }

    /// Paired, with the chats fetched.
    pub async fn paired(fake: Fake) -> Self {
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

    /// SMS and MMS are allowed.
    pub async fn carrier(self) -> Self {
        let texts = self.network.carrier_text().expect("carrierTexts");
        texts.set_carrier_texts("a", true).await.expect("allowed");
        self
    }

    pub async fn messages(&self, chat: &str) -> Vec<Message> {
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
async fn a_copy_that_comes_with_the_history_is_no_second_message() {
    let fake = Fake::start().await;
    fake.have(with_ann("7"));
    fake.no_copy();
    let setup = Setup::paired(fake).await;
    let upload = document(&setup, "read this").await;
    setup.network.send_media("a", "a:7", upload).await.unwrap();
    let all = setup
        .held("7", |all| {
            !all.is_empty() && all.iter().all(|m| m.sending.is_none())
        })
        .await;
    let ids: Vec<&str> = all.iter().map(|m| m.id.as_str()).collect();
    assert_eq!(ids, ["sent-0", "sent-1"]);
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
    let said = format!("{sent:?}");
    assert!(said.contains("texting app"), "{said}");
    setup.fake.refuse(false);
    setup.say("7", "later", None).await;
    setup
        .held("7", |all| all.iter().any(|m| m.id == "sent-0"))
        .await;
    let mut failed = setup.fake.texts().pop().unwrap();
    failed.status = Some(wire::Status {
        status: 8,
        error: "No signal".into(),
        ..Default::default()
    });
    setup.fake.text(failed);
    let all = setup
        .held("7", |all| {
            all.iter().any(|m| m.id == "sent-0" && m.sending.is_some())
        })
        .await;
    assert!(format!("{:?}", all.last().unwrap().sending).contains("No signal"));
    // It went to nobody, so it can go, whoever it is asked for; one that was
    // sent goes for this account only.
    let deletes = setup.network.deletes().expect("deletes");
    let failed = ["sent-0".to_owned()];
    deletes
        .delete_messages("a", "a:7", &failed, true)
        .await
        .expect("deleted");
    let left = setup.messages("7").await;
    assert!(left.iter().all(|m| m.id != "sent-0"));
    setup.fake.had(text("m1", "7", "2", 3000, "hi"));
    setup.fake.text(text("m1", "7", "2", 3000, "hi"));
    setup
        .held("7", |all| all.iter().any(|m| m.id == "m1"))
        .await;
    let theirs = ["m1".to_owned()];
    let refused = deletes.delete_messages("a", "a:7", &theirs, true).await;
    assert!(refused.unwrap_err().to_string().contains("for everyone"));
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

    let upload = document(&setup, "read this").await;
    setup.network.send_media("a", "a:7", upload).await.unwrap();
    let asked: Vec<wire::SendMessage> = setup.fake.asked(Action::SendMessage);
    // RCS takes no words with a file: they follow as a message.
    let [paper, words] = asked.as_slice() else {
        panic!("{asked:?}")
    };
    let parts = &paper.payload.as_ref().unwrap().parts;
    assert_eq!(parts.len(), 1);
    let file = parts[0].file.as_ref().unwrap();
    assert_eq!((file.format, file.name.as_str()), (25, "paper.pdf"));
    let parts = &words.payload.as_ref().unwrap().parts;
    assert_eq!(parts[0].words.as_ref().unwrap().text, "read this");
    assert_ne!(paper.temporary, words.temporary);
    let sent = |all: &[Message]| {
        let sent: Vec<&Message> = all.iter().filter(|m| m.outgoing).collect();
        sent.iter().all(|m| m.sending.is_none())
            && sent.iter().map(|m| m.text.as_str()).eq(["", "read this"])
    };
    setup.held("7", sent).await;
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
    archive.set_archived("a", "a:7", false).await.unwrap();
    let asked: Vec<wire::UpdateConversation> = setup.fake.asked(Action::UpdateConversation);
    assert_eq!((asked[1].action, asked[2].action), (4, 3));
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
    let setup = Setup::paired(fake).await.carrier().await;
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
    assert_eq!(codes, [7, 2]);
    assert!(asked[0].block.as_ref().unwrap().place == 1 && asked[1].block.is_none());
    for one in &asked {
        let about = one.about.as_ref().unwrap();
        assert_eq!(about.conversation, "7");
        assert_eq!(about.number.as_deref(), Some("+15550101"));
    }

    let deletes = setup.network.delete_chats().expect("deleteChat");
    assert!(deletes.delete_chat("a", "a:7", true).await.is_err());
    deletes.delete_chat("a", "a:7", false).await.unwrap();
    let asked: Vec<wire::UpdateConversation> = setup.fake.asked(Action::UpdateConversation);
    assert_eq!(asked[2].action, 1);
    let about = asked[2].about.as_ref().unwrap();
    assert_eq!(about.number.as_deref(), Some("+15550101"));
    assert!(setup.network.chat_previews("a").await.unwrap().is_empty());
}

#[tokio::test]
async fn words_under_a_file_go_with_it_by_mms() {
    let fake = Fake::start().await;
    fake.have(wire::Conversation {
        kind: 1,
        ..with_ann("7")
    });
    let setup = Setup::paired(fake).await.carrier().await;
    let upload = document(&setup, "see").await;
    setup.network.send_media("a", "a:7", upload).await.unwrap();
    let asked: Vec<wire::SendMessage> = setup.fake.asked(Action::SendMessage);
    assert_eq!(asked.len(), 1);
    let parts = &asked[0].payload.as_ref().unwrap().parts;
    assert_eq!(parts[1].words.as_ref().unwrap().text, "see");
}

#[tokio::test]
async fn a_file_and_its_words_both_wait_for_a_sleeping_phone() {
    let fake = Fake::start().await;
    fake.have(with_ann("7"));
    let setup = Setup::paired(fake).await.carrier().await;
    let upload = document(&setup, "see").await;
    setup.fake.sleep(true);
    setup.network.send_media("a", "a:7", upload).await.unwrap();
    let all = setup.messages("7").await;
    assert_eq!(all.len(), 2);
    let waits = |m: &Message| m.sending == Some(crm_chat_core::Sending::Pending);
    assert!(all.iter().all(waits), "{all:?}");
}

#[tokio::test]
async fn a_chat_is_marked_unread_here_and_on_the_phone() {
    let fake = Fake::start().await;
    let ann = wire::Conversation {
        latest: "m1".into(),
        at: 1_000_000,
        ..with_ann("7")
    };
    fake.have(ann.clone());
    fake.had(text("m1", "7", "2", 1000, "hi"));
    let setup = Setup::paired(fake).await;
    setup.held("7", |all| all.len() == 1).await;
    let marked = || async {
        let rows = setup.network.chat_previews("a").await.unwrap();
        rows[0].marked_unread
    };
    let marks = setup.network.mark_unread().expect("markUnread");
    marks.set_chat_read("a", "a:7", false).await.unwrap();
    assert!(marked().await);
    let asked: Vec<wire::UpdateConversation> = setup.fake.asked(Action::UpdateConversation);
    assert_eq!(asked[0].action, 14);
    assert_eq!(asked[0].about.as_ref().unwrap().conversation, "7");
    marks.set_chat_read("a", "a:7", true).await.unwrap();
    assert!(!marked().await);
    let read: Vec<wire::MarkRead> = setup.fake.asked(Action::MarkRead);
    assert_eq!(read.last().unwrap().message, "m1");

    // Marked on the phone.
    setup.fake.update(wire::Update {
        conversations: Some(wire::ChangedConversations {
            conversations: vec![wire::Conversation {
                unread: true,
                marked: 2_000_000,
                ..ann
            }],
        }),
        ..Default::default()
    });
    until("the mark", || async { marked().await.then_some(()) }).await;
}

/// Three contacts, and a chat with the first.
async fn with_contacts() -> Setup {
    let fake = Fake::start().await;
    let mut ann = with_ann("7");
    ann.people[1].contact = "c2".into();
    fake.have(ann);
    fake.knows(vec![
        contact("c2", "2", "Ann", "+15550101"),
        contact("c3", "3", "Bob Baker", "+15550102"),
        contact("c4", "4", "Cora Ann", "+15550103"),
    ]);
    Setup::paired(fake).await
}

#[tokio::test]
async fn contacts_are_found_by_name_and_number_and_written_to() {
    let setup = with_contacts().await;
    let people = setup.network.people().expect("people");
    let names = |found: Vec<crm_chat_core::Person>| -> Vec<String> {
        found.into_iter().map(|one| one.name).collect()
    };
    // Both pages of contacts; who begins so comes first.
    let found = people.find_people("a", "ann").await.unwrap();
    assert_eq!(found[0].chat_id.as_deref(), Some("a:7"));
    assert_eq!(names(found), ["Ann", "Cora Ann"]);
    assert_eq!(
        setup
            .fake
            .asked::<wire::ListContacts>(Action::ListContacts)
            .len(),
        2
    );
    let found = people.find_people("a", "+1 (555) 01-02").await.unwrap();
    assert_eq!(names(found), ["Bob Baker"]);
    assert!(people.find_people("a", "zed").await.unwrap().is_empty());
    // Held for a while, until the phone says they changed.
    assert_eq!(
        setup
            .fake
            .asked::<wire::ListContacts>(Action::ListContacts)
            .len(),
        2
    );
    setup
        .fake
        .knows(vec![contact("c5", "5", "Dan", "+15550104")]);
    setup.fake.update(wire::Update {
        alert: Some(wire::Alert { kind: 17 }),
        ..Default::default()
    });
    until("the new contact", || async {
        (people.find_people("a", "dan").await.unwrap().len() == 1).then_some(())
    })
    .await;

    // Nothing goes to Dan, and the chat is not listed, until something is said.
    let chat = people.person_chat("a", "5").await.unwrap().id;
    assert_eq!(chat, "a:new-1");
    assert_eq!(people.person_chat("a", "5").await.unwrap().id, chat);
    assert!(setup
        .fake
        .asked::<wire::SendMessage>(Action::SendMessage)
        .is_empty());
    assert_eq!(setup.network.chat_previews("a").await.unwrap().len(), 1);
    setup.say("new-1", "hello", None).await;
    let rows = setup.network.chat_previews("a").await.unwrap();
    assert_eq!(
        (rows[0].id.as_str(), rows[0].title.as_str()),
        (chat.as_str(), "Dan")
    );
}

#[tokio::test]
async fn the_phones_contacts_are_handed_over_and_their_changes_follow() {
    let setup = with_contacts().await;
    let book = setup.network.address_book().expect("phoneBook");
    let mut bob = contact("c3", "3b", "Bob Baker", "+15550103");
    let found = book.phone_book("a").await.unwrap();
    let ann = found.iter().find(|one| one.person.name == "Ann").unwrap();
    assert_eq!(ann.by, "+15550101");
    assert_eq!(ann.person.chat_id.as_deref(), Some("a:7"));
    assert_eq!(ann.person.relation, crm_chat_core::Relation::Friend);
    let told = || async {
        until("the word on it", || async {
            let events = setup.network.updates("a", false).await.ok()?;
            let said = |event: &LiveEvent| matches!(event, LiveEvent::Contacts);
            events.iter().any(said).then_some(())
        })
        .await;
    };
    told().await;

    // Ann is named anew, Bob has a second number, Cora is gone.
    setup.fake.knows(vec![
        contact("c2", "2", "Ann Miller", "+15550101"),
        contact("c3", "3", "Bob Baker", "+15550102"),
        std::mem::take(&mut bob),
    ]);
    let changed = || wire::Update {
        alert: Some(wire::Alert { kind: 17 }),
        ..Default::default()
    };
    setup.fake.update(changed());
    told().await;
    let found = book.phone_book("a").await.unwrap();
    let names: Vec<&str> = found.iter().map(|one| one.person.name.as_str()).collect();
    assert_eq!(names, ["Ann Miller", "Bob Baker", "Bob Baker"]);
    assert_eq!(found[1].person.phones, ["+15550102", "+15550103"]);
    let rows = setup.network.chat_previews("a").await.unwrap();
    assert_eq!(rows[0].title, "Ann Miller");

    // Ann is no contact any more, but still someone with a chat.
    setup
        .fake
        .knows(vec![contact("c3", "3", "Bob Baker", "+15550102")]);
    setup.fake.update(changed());
    told().await;
    let rows = setup.network.chat_previews("a").await.unwrap();
    assert_eq!(rows[0].title, "+15550101");
    let found = book.phone_book("a").await.unwrap();
    assert_eq!(found.len(), 2);
    assert_eq!(found[1].by, "+15550101");
    assert_eq!(found[1].person.relation, crm_chat_core::Relation::None);
}

#[tokio::test]
async fn a_typed_number_is_written_to() {
    let setup = with_contacts().await;
    let people = setup.network.people().expect("people");
    let found = people.find_people("a", "+1 555 0177").await.unwrap();
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].phones, ["+15550177"]);
    // No conversation, nothing to block.
    assert!(found[0].actions.is_empty());
    let chat = people.person_chat("a", &found[0].user).await.unwrap();
    assert_eq!(chat.id, "a:new-1");
    let asked: Vec<wire::Converse> = setup.fake.asked(Action::Converse);
    assert_eq!(asked[0].numbers[0].number, "+15550177");
    assert_eq!((&asked[0].name, asked[0].rcs_group), (&None, None));

    let user = format!("tel:{NO_NUMBER}");
    let why = people.person_chat("a", &user).await.unwrap_err();
    assert!(why.text().contains("Check the number"), "{why}");
}

#[tokio::test]
async fn a_deleted_chat_opens_anew_for_the_same_person() {
    let setup = with_contacts().await;
    let deletes = setup.network.delete_chats().expect("deleteChat");
    deletes.delete_chat("a", "a:7", false).await.unwrap();
    let people = setup.network.people().expect("people");
    assert_eq!(people.person("a", "2").await.unwrap().chat_id, None);
    assert_eq!(people.person_chat("a", "2").await.unwrap().id, "a:7");
    setup.say("7", "again", None).await;
    assert_eq!(setup.network.chat_previews("a").await.unwrap().len(), 1);
}

#[tokio::test]
async fn a_blocked_person_is_not_written_to() {
    let setup = with_contacts().await;
    let people = setup.network.people().expect("people");
    let block = crm_chat_core::PersonAction::Block;
    people.relate("a", "2", block, "").await.unwrap();
    let why = people.person_chat("a", "2").await.unwrap_err();
    assert!(why.text().contains("Unblock"), "{why}");
}

#[tokio::test]
async fn an_rcs_group_is_made_left_and_deleted() {
    let setup = with_contacts().await;
    setup.fake.rcs_groups();
    let groups = setup.network.group_admin().expect("groups");
    let of = |users: &[&str]| -> Vec<String> { users.iter().map(|u| (*u).to_owned()).collect() };
    assert!(groups.create_group("a", "Two", &of(&["2"])).await.is_err());
    for title in ["Walks", "More walks"] {
        let made = groups
            .create_group("a", title, &of(&["2", "3"]))
            .await
            .unwrap();
        assert_eq!(made.title, title);
    }
    // Asked for as an RCS group only once the phone says it would be one.
    let asked: Vec<wire::Converse> = setup.fake.asked(Action::Converse);
    let kinds: Vec<Option<bool>> = asked.iter().map(|one| one.rcs_group).collect();
    assert_eq!(kinds, [None, Some(true), None, Some(true)]);
    let ids = |rows: Vec<crm_chat_core::ChatPreview>| -> Vec<String> {
        let mut ids: Vec<String> = rows.into_iter().map(|row| row.id).collect();
        ids.sort();
        ids
    };
    let rows = setup.network.chat_previews("a").await.unwrap();
    assert_eq!(ids(rows), ["a:7", "a:new-1", "a:new-2"]);

    groups.leave_group("a", "a:new-1").await.unwrap();
    // Deleting it leaves it first.
    let deletes = setup.network.delete_chats().expect("deleteChat");
    deletes.delete_chat("a", "a:new-2", false).await.unwrap();
    let left: Vec<wire::LeaveGroup> = setup.fake.asked(Action::LeaveGroup);
    let left: Vec<&str> = left.iter().map(|one| one.conversation.as_str()).collect();
    assert_eq!(left, ["new-1", "new-2"]);
    let deleted: Vec<wire::UpdateConversation> = setup.fake.asked(Action::UpdateConversation);
    assert_eq!((deleted.len(), deleted[0].action), (1, 1));
    assert_eq!(deleted[0].about.as_ref().unwrap().number, None);
    let rows = setup.network.chat_previews("a").await.unwrap();
    assert_eq!(ids(rows), ["a:7"]);
}

#[tokio::test]
async fn nobody_leaves_an_mms_group() {
    let setup = with_contacts().await;
    let groups = setup.network.group_admin().expect("groups");
    let members = ["3".to_owned(), "4".to_owned()];
    let made = groups.create_group("a", "Trip", &members).await.unwrap();
    let why = groups.leave_group("a", &made.id).await.unwrap_err();
    assert!(why.text().contains("MMS"), "{why}");
    let deletes = setup.network.delete_chats().expect("deleteChat");
    deletes.delete_chat("a", &made.id, false).await.unwrap();
    assert!(setup
        .fake
        .asked::<wire::LeaveGroup>(Action::LeaveGroup)
        .is_empty());
}

#[tokio::test]
async fn contacts_pictures_are_shown_with_their_chats_and_large() {
    let fake = Fake::start().await;
    let mut ann = with_ann("7");
    ann.people[1].contact = "c2".into();
    ann.latest = "m1".into();
    ann.at = 1_000_000;
    fake.have(ann);
    fake.had(text("m1", "7", "2", 1000, "hi"));
    fake.knows(vec![
        contact("c2", "2", "Ann", "+15550101"),
        contact("c3", "3", "Bob", "+15550102"),
    ]);
    let picture = b"\xff\xd8\xff a face";
    fake.has_face("2", picture);
    // Of someone never written to, the phone has only the contact's.
    fake.has_face("c3", picture);
    let setup = Setup::paired(fake).await;
    let photo = until("Ann's picture", || async {
        setup.network.chat_previews("a").await.ok()?[0].photo
    })
    .await;
    let file = setup.network.file("a", photo).await.unwrap();
    assert_eq!(BASE64.decode(file).unwrap(), picture);

    let photos = setup.network.photos_of().expect("photos");
    for (user, by_contact) in [("2", 0), ("3", 1)] {
        let page = photos.profile_photos("a", user, None).await.unwrap();
        assert_eq!((page.photos.len(), page.next), (1, None));
        let asked = setup.fake.asked::<wire::WantedFaces>(Action::ContactFaces);
        assert_eq!(asked.len(), by_contact);
    }
    let people = setup.network.people().expect("people");
    assert!(people.person("a", "2").await.unwrap().photo.is_some());
}

/// A paper to send, with words under it.
pub(crate) async fn document(setup: &Setup, caption: &str) -> Upload {
    let part = setup
        .network
        .upload_part("a", None, 0, &BASE64.encode(b"%PDF a paper"))
        .await
        .unwrap();
    Upload {
        kind: MediaKind::Document,
        part: Some(part),
        name: "paper.pdf".into(),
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
