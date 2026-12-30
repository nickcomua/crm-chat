//! Lines the phone tells of a chat.

use crm_chat_core::ServiceEvent;

use crate::fake::{person, text, with_ann, Fake};
use crate::tests::Setup;
use crate::wire;

fn told(id: &str, at: i64, status: i32, words: &str, by: &str, who: &[&str]) -> wire::Text {
    let mut line = text(id, "7", "2", at, words);
    line.status.as_mut().unwrap().status = status;
    if words.is_empty() {
        line.parts.clear();
    }
    if !by.is_empty() {
        line.about = Some(wire::Concerns {
            who: who.iter().map(|id| (*id).to_owned()).collect(),
            by: by.to_owned(),
        });
    }
    line
}

#[tokio::test]
async fn what_happened_in_a_chat_is_a_line_and_not_an_unread_message() {
    let fake = Fake::start().await;
    let mut chat = with_ann("7");
    chat.people.push(person("3", "Bob", "+15550102", false));
    fake.have(chat);
    let mut before = text("m0", "7", "2", 500, "by SMS");
    before.kind = 1;
    fake.had(before);
    let setup = Setup::paired(fake).await;
    let lines = [
        told("n1", 1000, 200, "", "2", &["3"]),
        told("n2", 2000, 200, "", "3", &["3"]),
        told("n3", 3000, 225, "", "1", &["3"]),
        told("n4", 4000, 226, "", "2", &["1"]),
        told("n5", 5000, 215, "Chat with Ann", "", &[]),
        told("n6", 6000, 214, "", "", &[]),
        told("n7", 7000, 216, "This chat is now encrypted", "", &[]),
        // Nothing to tell, and no guess about encryption.
        told("n8", 8000, 236, "", "", &[]),
        told("n9", 9000, 202, "", "", &[]),
    ];
    for line in lines {
        setup.fake.text(line);
    }
    let all = setup
        .held("7", |all| all.iter().any(|m| m.id == "n9"))
        .await;
    let words: Vec<_> = all.iter().map(|m| m.text.as_str()).collect();
    assert_eq!(
        words,
        [
            "by SMS",
            "Ann added Bob",
            "Bob joined",
            "You added Bob",
            "Ann added you",
            "This chat now goes by RCS",
            "This chat now goes by SMS and MMS",
            "This chat is now encrypted",
            "You left",
        ]
    );
    assert!(all[1..]
        .iter()
        .all(|m| m.service.is_some() && m.sending.is_none()));
    assert!(matches!(all[2].service, Some(ServiceEvent::Joined)));
    let rows = setup.network.chat_previews("a").await.unwrap();
    let row = rows.iter().find(|row| row.id == "a:7").unwrap();
    assert_eq!((row.unread, row.text.as_str()), (0, "You left"));

    // Nobody answered: that is worth a look.
    setup.fake.text(told("n10", 10_000, 244, "", "", &[]));
    setup
        .held("7", |all| all.iter().any(|m| m.id == "n10"))
        .await;
    let rows = setup.network.chat_previews("a").await.unwrap();
    let row = rows.iter().find(|row| row.id == "a:7").unwrap();
    assert_eq!((row.unread, row.text.as_str()), (1, "Missed video call"));
}

/// A message that went one way or the other (1: SMS, 4: RCS).
fn went(id: &str, at: i64, kind: i64) -> wire::Text {
    let mut text = text(id, "7", "2", at, id);
    text.kind = kind;
    text
}

/// What the phone writes before every message of a chat by RCS: its own
/// words, and that the chat goes by RCS now.
fn by_rcs(number: i64) -> [wire::Text; 3] {
    let at = number * 10_000;
    [
        told(&format!("a{number}"), at, 207, "RCS chat with Ann", "", &[]),
        told(&format!("b{number}"), at + 1000, 215, "", "", &[]),
        went(&format!("m{number}"), at + 2000, 4),
    ]
}

async fn words(setup: &Setup, last: &str) -> Vec<String> {
    let all = setup
        .held("7", |all| all.iter().any(|m| m.id == last))
        .await;
    all.into_iter().map(|m| m.text).collect()
}

#[tokio::test]
async fn a_chat_by_rcs_says_so_once_whatever_the_phone_repeats() {
    // In the history.
    let fake = Fake::start().await;
    fake.have(with_ann("7"));
    for text in (1..=3).flat_map(by_rcs) {
        fake.had(text);
    }
    let setup = Setup::paired(fake).await;
    let once = ["RCS chat with Ann", "m1", "m2", "m3"];
    assert_eq!(words(&setup, "m3").await, once);

    // As it comes, and once more when the app starts anew.
    for text in by_rcs(4) {
        setup.fake.text(text);
    }
    let once = ["RCS chat with Ann", "m1", "m2", "m3", "m4"];
    assert_eq!(words(&setup, "m4").await, once);
    let again = crate::tests::network(&setup.fake, &setup.root);
    again.restore().await.unwrap();
    let all = again.messages("a", "a:7", None).await.unwrap();
    assert_eq!(all.iter().map(|m| &m.text).collect::<Vec<_>>(), once);
}

#[tokio::test]
async fn a_real_change_of_the_way_is_said_each_time() {
    let fake = Fake::start().await;
    fake.have(with_ann("7"));
    fake.had(went("s0", 1000, 1));
    let setup = Setup::paired(fake).await;
    let mut lines: Vec<_> = (1..=2).flat_map(by_rcs).collect();
    lines.push(told("c", 30_000, 214, "", "", &[]));
    lines.push(told("d", 31_000, 214, "", "", &[]));
    lines.push(went("s1", 32_000, 2));
    lines.extend(by_rcs(5));
    for line in lines {
        setup.fake.text(line);
    }
    assert_eq!(
        words(&setup, "m5").await,
        [
            "s0",
            "RCS chat with Ann",
            "This chat now goes by RCS",
            "m1",
            "m2",
            "This chat now goes by SMS and MMS",
            "s1",
            "RCS chat with Ann",
            "This chat now goes by RCS",
            "m5",
        ]
    );
}
