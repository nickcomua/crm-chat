//! What the phone says about single messages: why one failed, that it was
//! changed, what it shares.

use crm_chat_core::{Contact, Message, SendOptions, Sending};
use crm_chat_network::Network;

use crate::crypto;
use crate::fake::{contact, text, with_ann, Fake};
use crate::tests::{until, Setup};
use crate::wire::{self, Action};

fn failed(id: &str, kind: i64, status: i32) -> wire::Text {
    let mut message = text(id, "7", "1", 1000, "hello");
    message.kind = kind;
    message.status.as_mut().unwrap().status = status;
    message
}

async fn one(setup: &Setup, id: &str, done: impl Fn(&Message) -> bool) -> Message {
    let all = setup
        .held("7", |all| all.iter().any(|m| m.id == id && done(m)))
        .await;
    all.into_iter().find(|m| m.id == id).unwrap()
}

#[tokio::test]
async fn a_failed_message_says_why_and_goes_again_as_what_it_was() {
    let fake = Fake::start().await;
    fake.have(with_ann("7"));
    let setup = Setup::paired(fake).await;
    setup.fake.text(failed("m1", 4, 24));
    let shown = one(&setup, "m1", |m| m.sending.is_some()).await;
    assert_eq!(
        shown.sending,
        Some(Sending::Failed {
            error: "It did not reach them".into(),
            retry: true
        })
    );
    let again = setup.network.resending().expect("resend");
    again
        .resend("a", "a:7", &["m1".to_owned()])
        .await
        .expect("sent again");
    one(&setup, "m1", |m| m.sending.is_none()).await;
    let asked: Vec<wire::Resend> = setup.fake.asked(Action::Resend);
    assert_eq!((asked[0].message.as_str(), asked[0].as_rcs), ("m1", true));

    // One that was an SMS does not go again while SMS is not allowed.
    setup.fake.text(failed("m2", 1, 8));
    one(&setup, "m2", |m| m.sending.is_some()).await;
    let refused = again.resend("a", "a:7", &["m2".to_owned()]).await;
    assert!(refused.unwrap_err().to_string().contains("Allow SMS"));
    one(&setup, "m2", |m| {
        matches!(m.sending, Some(Sending::Failed { retry: true, .. }))
    })
    .await;
    assert_eq!(setup.fake.asked::<wire::Resend>(Action::Resend).len(), 1);
    assert!(setup.fake.carried().is_empty());

    // Nothing to try again.
    setup.fake.text(failed("m3", 4, 13));
    let shown = one(&setup, "m3", |m| m.sending.is_some()).await;
    assert!(matches!(
        shown.sending,
        Some(Sending::Failed { retry: false, .. })
    ));
}

#[tokio::test]
async fn a_changed_message_stays_in_its_place_and_is_acted_on_by_its_newest_id() {
    let fake = Fake::start().await;
    fake.have(with_ann("7"));
    let setup = Setup::paired(fake).await;
    setup.fake.text(text("m1", "7", "2", 1000, "see you at 5"));
    one(&setup, "m1", |_| true).await;
    let mut changed = text("m2", "7", "2", 1000, "see you at 6");
    changed.edited = Some(wire::Edited {
        edited: true,
        which: Some(wire::OtherId { id: "m1".into() }),
    });
    setup.fake.text(changed);
    let shown = one(&setup, "m1", |m| m.edited).await;
    assert_eq!(shown.text, "see you at 6");
    assert_eq!(setup.messages("7").await.len(), 1);
    setup
        .network
        .react("a", "a:7", "m1", "👍", true)
        .await
        .expect("reacted");
    let asked: Vec<wire::React> = setup.fake.asked(Action::React);
    assert_eq!(asked[0].message, "m2");
}

#[tokio::test]
async fn a_contact_that_comes_is_read_and_shown_as_one() {
    let fake = Fake::start().await;
    fake.have(with_ann("7"));
    let card =
        b"BEGIN:VCARD\r\nVERSION:2.1\r\nFN:Bob Baker\r\nTEL;CELL:+1 555 0103\r\nEND:VCARD\r\n";
    let (sealed, key) = crypto::seal_file(card).unwrap();
    fake.has_file("f1", sealed);
    let setup = Setup::paired(fake).await;
    let mut message = text("m1", "7", "2", 1000, "");
    message.parts = vec![wire::Part {
        file: Some(wire::File {
            format: 24,
            id: "f1".into(),
            name: "Bob.vcf".into(),
            length: 80,
            key: key.to_vec(),
            ..Default::default()
        }),
        ..Default::default()
    }];
    setup.fake.text(message.clone());
    let is_card = |m: &Message| !m.contacts.is_empty();
    let shown = one(&setup, "m1", is_card).await;
    assert_eq!(shown.contacts[0].name, "Bob Baker");
    assert_eq!(shown.contacts[0].phones, ["+1 555 0103"]);
    assert!(shown.media.is_none());
    // It comes again with a reaction: still one.
    message.reactions = vec![wire::Reacted {
        emoji: Some(crate::convert::emoji("👍")),
        people: vec!["2".into()],
    }];
    setup.fake.text(message);
    let shown = one(&setup, "m1", |m| !m.reactions.is_empty()).await;
    assert!(is_card(&shown));
    until("its line", || async {
        let rows = setup.network.chat_previews("a").await.ok()?;
        rows.iter()
            .any(|row| row.text == "👤 Bob Baker")
            .then_some(())
    })
    .await;
}

#[tokio::test]
async fn a_contact_of_the_phones_is_sent_as_one() {
    let fake = Fake::start().await;
    fake.have(with_ann("7"));
    fake.knows(vec![
        contact("c4", "4", "Cat", "+15550103"),
        contact("c4", "14", "Cat", "+15550113"),
        contact("c5", "5", "bob", "+15550104"),
    ]);
    let setup = Setup::paired(fake).await;
    let contacts = setup.network.contacts().expect("contacts");
    let all = contacts.contacts("a").await.unwrap();
    let names: Vec<&str> = all.iter().map(|one| one.name.as_str()).collect();
    assert_eq!(names, ["bob", "Cat"]);
    assert_eq!(all[1].phones.len(), 2);

    let options = SendOptions::default();
    contacts
        .send_contact("a", "a:7", &all[1], &options)
        .await
        .expect("sent");
    let went: Vec<wire::SendMessage> = setup.fake.asked(Action::SendMessage);
    let parts = &went[0].payload.as_ref().unwrap().parts;
    let file = parts[0].file.as_ref().unwrap();
    assert_eq!((file.format, file.name.as_str()), (24, "Cat.vcf"));
    let card = crypto::open_file(&setup.fake.file(&file.id), &file.key).unwrap();
    let card = String::from_utf8(card).unwrap();
    let read = Contact::from_vcard("", &card);
    assert_eq!(
        (read.name, read.phones),
        (all[1].name.clone(), all[1].phones.clone())
    );
    // It is shown as a contact, as one that comes is.
    let held = setup
        .held("7", |all| all.iter().any(|m| !m.contacts.is_empty()))
        .await;
    assert_eq!(held.len(), 1);

    // Nobody can be told of without a number.
    let nobody = Contact {
        name: "Nobody".into(),
        ..Contact::default()
    };
    let sent = contacts.send_contact("a", "a:7", &nobody, &options).await;
    assert!(sent.is_err());
    // Their chat is made by the phone, and nothing is said in it.
    let typed = Contact {
        phones: vec!["+1 555 0104".into()],
        ..Contact::default()
    };
    for one in [&all[0], &typed] {
        let chat = contacts.contact_chat("a", one).await.unwrap();
        assert!(chat.is_some());
    }
    assert_eq!(
        setup
            .fake
            .asked::<wire::SendMessage>(Action::SendMessage)
            .len(),
        1
    );
}

#[tokio::test]
async fn a_link_comes_with_its_card() {
    let fake = Fake::start().await;
    fake.have(with_ann("7"));
    let setup = Setup::paired(fake).await;
    let mut message = text("m1", "7", "2", 1000, "https://example.org/a");
    message.link = Some(wire::Link {
        address: "https://example.org/a".into(),
        title: "An example".into(),
        about: "All about it".into(),
        site: "example.org".into(),
    });
    setup.fake.text(message);
    let card = one(&setup, "m1", |_| true).await.link_preview.unwrap();
    assert_eq!(
        (card.title.as_str(), card.site.as_str()),
        ("An example", "example.org")
    );
}
