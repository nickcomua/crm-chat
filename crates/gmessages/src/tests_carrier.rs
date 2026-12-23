//! SMS and MMS cost money: with them not allowed, which is how every account
//! begins, no path sends one. The phone in `fake` counts what it would have
//! paid for, and falls back to SMS as a real one does.

use crm_chat_core::{
    Carriage, Closed, Connection, Contact, MediaKind, NewLocation, SendOptions, Sending,
};
use crm_chat_network::Network;

use crate::fake::{contact, person, text, with_ann, Fake};
use crate::tests::{document, network, until, Setup};
use crate::wire::{self, Action};

fn by_sms(id: &str) -> wire::Conversation {
    wire::Conversation {
        kind: 1,
        ..with_ann(id)
    }
}

async fn allow(setup: &Setup, on: bool) {
    let texts = setup.network.carrier_text().expect("carrierTexts");
    texts.set_carrier_texts("a", on).await.unwrap();
    assert_eq!(texts.carrier_texts("a").await.unwrap(), on);
}

async fn row(network: &dyn Network, chat: &str) -> crm_chat_core::ChatPreview {
    let rows = network.chat_previews("a").await.unwrap();
    let row = rows.into_iter().find(|row| row.id == format!("a:{chat}"));
    row.expect("the chat")
}

/// Nothing was handed to the phone, and nothing waits for it.
fn nothing_went(setup: &Setup) {
    assert_eq!(setup.fake.carried(), Vec::<String>::new());
    let sent: Vec<wire::SendMessage> = setup.fake.asked(Action::SendMessage);
    assert!(sent.is_empty(), "{sent:?}");
    let reacted: Vec<wire::React> = setup.fake.asked(Action::React);
    assert!(reacted.is_empty(), "{reacted:?}");
}

fn refused(sending: Option<&Sending>) {
    let Some(Sending::Failed { error, retry }) = sending else {
        panic!("not refused: {sending:?}");
    };
    assert!(error.contains("SMS"), "{error}");
    assert!(retry);
}

/// Every way to send something in the chat; each one is refused.
async fn try_everything(setup: &Setup, chat: &str) {
    let network = &setup.network;
    let to = format!("a:{chat}");
    // Written, as an answer, and what a forward and a share are here.
    for reply in [None, Some("m1")] {
        refused(setup.say(chat, "hi", reply).await.sending.as_ref());
    }
    // A file, with words and without; a voice message; a picture.
    for (kind, words) in [
        (MediaKind::Document, "see"),
        (MediaKind::Document, ""),
        (MediaKind::Voice, ""),
        (MediaKind::Photo, "look"),
    ] {
        let mut upload = document(setup, words).await;
        upload.kind = kind;
        let sent = network.send_media("a", &to, upload).await.unwrap();
        refused(sent.sending.as_ref());
    }
    let options = SendOptions::default();
    let bob = Contact {
        name: "Bob".into(),
        phones: vec!["+15550102".into()],
        ..Contact::default()
    };
    let contacts = network.contacts().expect("contacts");
    let sent = contacts.send_contact("a", &to, &bob, &options).await;
    refused(sent.unwrap().sending.as_ref());
    // A place goes as text on a network without them.
    for text in [
        NewLocation {
            latitude: crm_chat_core::Degrees(1.0),
            longitude: crm_chat_core::Degrees(2.0),
            ..NewLocation::default()
        }
        .as_text(),
        bob.as_text(),
    ] {
        let sent = network.send_message("a", &to, &text, None, &options).await;
        refused(sent.unwrap().sending.as_ref());
    }
    // A reaction reaches the others as a text.
    let why = network.react("a", &to, "m1", "👍", true).await.unwrap_err();
    assert!(why.text().contains("SMS"), "{why}");
    let gone = network.react("a", &to, "m1", "👍", false).await;
    assert!(gone.is_err());
    // The failed ones, tried again.
    let failed: Vec<String> = setup
        .held(chat, |_| true)
        .await
        .into_iter()
        .filter(|message| message.sending.is_some())
        .map(|message| message.id)
        .collect();
    assert!(failed.len() >= 8);
    let resend = network.resending().expect("resend");
    resend.resend("a", &to, &failed).await.unwrap();
    let all = setup.held(chat, |_| true).await;
    for message in all.iter().filter(|message| message.outgoing) {
        refused(message.sending.as_ref());
    }
    // Neither later nor now.
    let later = SendOptions {
        schedule: Some(crm_chat_core::Schedule::WhenOnline),
        ..SendOptions::default()
    };
    assert!(network
        .send_message("a", &to, "later", None, &later)
        .await
        .is_err());
}

#[tokio::test]
async fn nothing_goes_by_sms_until_it_is_allowed() {
    let fake = Fake::start().await;
    fake.have(by_sms("7"));
    let mut said = text("m1", "7", "2", 1000, "hi");
    said.kind = 1;
    fake.had(said);
    let setup = Setup::paired(fake).await;
    setup.held("7", |all| all.len() == 1).await;
    let texts = setup.network.carrier_text().expect("carrierTexts");
    assert!(!texts.carrier_texts("a").await.unwrap());
    let ann = row(&*setup.network, "7").await;
    assert_eq!(ann.carriage, Some(Carriage::Sms));
    assert_eq!(ann.closed, Some(Closed::CarrierOff));
    try_everything(&setup, "7").await;
    nothing_went(&setup);

    // Nor after a restart, neither by itself nor asked for again.
    setup.network.close().await;
    let again = network(&setup.fake, &setup.root);
    again.restore().await.unwrap();
    until("the connection", || async {
        (again.connection("a").await.ok()? == crm_chat_core::Connection::Ready).then_some(())
    })
    .await;
    assert_eq!(row(&*again, "7").await.closed, Some(Closed::CarrierOff));
    let failed: Vec<String> = again
        .messages("a", "a:7", None)
        .await
        .unwrap()
        .into_iter()
        .filter(|message| message.sending.is_some())
        .map(|message| message.id)
        .collect();
    let resend = again.resending().unwrap();
    resend.resend("a", "a:7", &failed[..1]).await.unwrap();
    nothing_went(&setup);
}

#[tokio::test]
async fn once_allowed_it_goes_and_the_word_is_kept() {
    let fake = Fake::start().await;
    fake.have(by_sms("7"));
    let setup = Setup::paired(fake).await;
    allow(&setup, true).await;
    assert_eq!(row(&*setup.network, "7").await.closed, None);
    setup.say("7", "hello", None).await;
    assert_eq!(setup.fake.carried(), ["hello"]);
    let all = setup
        .held("7", |all| all.iter().all(|m| m.sending.is_none()))
        .await;
    assert_eq!(all[0].carriage, Some(Carriage::Sms));
    let asked: Vec<wire::SendMessage> = setup.fake.asked(Action::SendMessage);
    assert!(!asked[0].force_rcs);
    setup.network.close().await;
    let again = network(&setup.fake, &setup.root);
    again.restore().await.unwrap();
    let texts = again.carrier_text().unwrap();
    assert!(texts.carrier_texts("a").await.unwrap());
    // And taken back.
    texts.set_carrier_texts("a", false).await.unwrap();
    assert_eq!(row(&*again, "7").await.closed, Some(Closed::CarrierOff));
}

#[tokio::test]
async fn an_rcs_chat_never_falls_back_to_sms() {
    let fake = Fake::start().await;
    fake.have(with_ann("7"));
    let setup = Setup::paired(fake).await;
    assert_eq!(row(&*setup.network, "7").await.closed, None);
    setup.say("7", "by the internet", None).await;
    let upload = document(&setup, "see").await;
    setup.network.send_media("a", "a:7", upload).await.unwrap();
    let asked: Vec<wire::SendMessage> = setup.fake.asked(Action::SendMessage);
    assert_eq!(asked.len(), 3);
    assert!(asked.iter().all(|one| one.force_rcs));
    // The phone has no RCS at this moment: it fails, and costs nothing.
    setup.fake.no_rcs();
    setup.say("7", "and now", None).await;
    let all = setup
        .held("7", |all| {
            let last = all.last().and_then(|last| last.sending.as_ref());
            matches!(last, Some(Sending::Failed { .. }))
        })
        .await;
    assert_eq!(all.last().unwrap().text, "and now");
    assert_eq!(setup.fake.carried(), Vec::<String>::new());
    // Allowed, the phone does as it does by itself.
    allow(&setup, true).await;
    setup.say("7", "whatever it costs", None).await;
    assert_eq!(setup.fake.carried(), ["whatever it costs"]);
}

#[tokio::test]
async fn a_chat_that_turned_to_sms_unsaid_is_found_out_before_sending() {
    // Its kind changed, or the phone sends as SMS there all the same.
    let forced = wire::Conversation {
        send_mode: 1,
        ..with_ann("7")
    };
    for (turned, says) in [(by_sms("7"), false), (forced, false), (by_sms("7"), true)] {
        let fake = Fake::start().await;
        fake.have(with_ann("7"));
        fake.had(text("m1", "7", "2", 1000, "hi"));
        let setup = Setup::paired(fake).await;
        setup.held("7", |all| all.len() == 1).await;
        setup.fake.becomes(turned, says);
        try_everything(&setup, "7").await;
        nothing_went(&setup);
        let ann = row(&*setup.network, "7").await;
        assert_eq!(ann.closed, Some(Closed::CarrierOff));
        // And back.
        setup.fake.becomes(with_ann("7"), true);
        until("the way back", || async {
            let ann = row(&*setup.network, "7").await;
            (ann.carriage == Some(Carriage::Rcs) && ann.closed.is_none()).then_some(())
        })
        .await;
    }
}

/// No network until `back`.
async fn away(setup: &Setup) {
    setup.network.lose_network("a", true).await.unwrap();
    until("the lost network", || async {
        let now = setup.network.connection("a").await.unwrap();
        (now == Connection::WaitingForNetwork).then_some(())
    })
    .await;
}

async fn back(setup: &Setup) {
    setup.network.lose_network("a", false).await.unwrap();
    setup.ready().await;
}

#[tokio::test]
async fn what_waited_for_a_connection_is_not_sent_as_sms_after_all() {
    // The chat turned while there was no network, said by the phone or not.
    for says in [false, true] {
        let fake = Fake::start().await;
        fake.have(with_ann("7"));
        fake.had(text("m1", "7", "2", 1000, "hi"));
        let setup = Setup::paired(fake).await;
        setup.held("7", |all| all.len() == 1).await;
        away(&setup).await;
        for words in ["one", "two"] {
            let held = setup.say("7", words, None).await;
            assert_eq!(held.sending, Some(Sending::Pending));
        }
        setup.fake.becomes(by_sms("7"), says);
        back(&setup).await;
        let all = setup
            .held("7", |all| {
                all.iter().all(|one| one.sending != Some(Sending::Pending))
            })
            .await;
        let own: Vec<_> = all.iter().filter(|one| one.outgoing).collect();
        assert_eq!(own.len(), 2);
        for message in own {
            refused(message.sending.as_ref());
        }
        nothing_went(&setup);
    }
    // SMS was allowed when it was written, and is not any more.
    let fake = Fake::start().await;
    fake.have(by_sms("7"));
    let setup = Setup::paired(fake).await;
    allow(&setup, true).await;
    away(&setup).await;
    let held = setup.say("7", "one", None).await;
    assert_eq!(held.sending, Some(Sending::Pending));
    allow(&setup, false).await;
    back(&setup).await;
    let all = setup
        .held("7", |all| {
            all.iter().all(|one| one.sending != Some(Sending::Pending))
        })
        .await;
    refused(all.last().unwrap().sending.as_ref());
    nothing_went(&setup);
}

#[tokio::test]
async fn a_reaction_to_an_sms_in_an_rcs_chat_is_a_text_too() {
    let fake = Fake::start().await;
    fake.have(with_ann("7"));
    let mut said = text("m1", "7", "2", 1000, "hi");
    said.kind = 1;
    fake.had(said);
    fake.had(text("m2", "7", "2", 2000, "and by RCS"));
    let setup = Setup::paired(fake).await;
    setup.held("7", |all| all.len() == 2).await;
    let react = |id: &'static str| setup.network.react("a", "a:7", id, "👍", true);
    assert!(react("m1").await.is_err());
    nothing_went(&setup);
    react("m2").await.unwrap();
    assert_eq!(setup.fake.carried(), Vec::<String>::new());
}

#[tokio::test]
async fn nothing_is_left_for_a_phone_that_does_not_answer() {
    let fake = Fake::start().await;
    fake.have(with_ann("7"));
    let setup = Setup::paired(fake).await;
    let upload = document(&setup, "see").await;
    setup.fake.sleep(true);
    refused(setup.say("7", "hello?", None).await.sending.as_ref());
    let sent = setup.network.send_media("a", "a:7", upload).await.unwrap();
    refused(sent.sending.as_ref());
    setup.fake.sleep(false);
    nothing_went(&setup);
}

#[tokio::test]
async fn a_new_chat_and_a_new_group_by_sms_are_closed_from_the_start() {
    let fake = Fake::start().await;
    fake.knows(vec![
        contact("c3", "3", "Bob", "+15550102"),
        contact("c4", "4", "Cora", "+15550103"),
    ]);
    fake.no_rcs();
    let setup = Setup::paired(fake).await;
    let people = setup.network.people().expect("people");
    let bob = people.person_chat("a", "3").await.unwrap();
    assert_eq!(bob.closed, Some(Closed::CarrierOff));
    refused(setup.say("new-0", "hi", None).await.sending.as_ref());
    let groups = setup.network.group_admin().expect("groups");
    let members = ["3".to_owned(), "4".to_owned()];
    groups.create_group("a", "Trip", &members).await.unwrap();
    let made = row(&*setup.network, "new-1").await;
    assert_eq!(made.carriage, Some(Carriage::Mms));
    assert_eq!(made.closed, Some(Closed::CarrierOff));
    refused(setup.say("new-1", "hi all", None).await.sending.as_ref());
    nothing_went(&setup);
}

#[tokio::test]
async fn a_sender_that_takes_no_answers_is_never_written_to() {
    let fake = Fake::start().await;
    fake.have(wire::Conversation {
        read_only: true,
        kind: 1,
        ..with_ann("7")
    });
    let mut named = person("2", "MyBank", "MyBank", false);
    named.id.as_mut().unwrap().kind = 14;
    fake.have(wire::Conversation {
        id: "8".into(),
        kind: 1,
        people: vec![person("1", "Me", "+15550100", true), named],
        ..with_ann("8")
    });
    let setup = Setup::paired(fake).await;
    for allowed in [false, true] {
        allow(&setup, allowed).await;
        for chat in ["7", "8"] {
            let shown = row(&*setup.network, chat).await;
            assert_eq!(shown.closed, Some(Closed::NoReplies), "{chat}");
            let sent = setup.say(chat, "stop", None).await;
            let why = format!("{:?}", sent.sending);
            assert!(why.contains("takes no answers"), "{why}");
        }
    }
    nothing_went(&setup);
}
