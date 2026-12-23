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
    assert!(all
        .iter()
        .all(|m| m.service.is_some() && m.sending.is_none()));
    assert!(matches!(all[1].service, Some(ServiceEvent::Joined)));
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
