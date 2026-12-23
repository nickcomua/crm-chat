//! Reporting spam, what is held as spam, and whom the phone blocked.

use crm_chat_core::PersonAction;

use crate::fake::{contact, person, with_ann, Fake};
use crate::tests::Setup;
use crate::wire::{self, Action};

fn with_bob() -> wire::Conversation {
    wire::Conversation {
        name: "Bob".into(),
        people: vec![
            person("1", "Me Myself", "+15550100", true),
            person("3", "Bob Example", "+15550102", false),
        ],
        ..with_ann("8")
    }
}

fn prizes() -> wire::Conversation {
    wire::Conversation {
        name: "Prizes".into(),
        group: true,
        people: vec![
            person("1", "Me Myself", "+15550100", true),
            person("2", "Ann Example", "+15550101", false),
            person("3", "Bob Example", "+15550102", false),
        ],
        ..with_ann("9")
    }
}

async fn setup() -> Setup {
    let fake = Fake::start().await;
    fake.have(with_ann("7"));
    fake.have(prizes());
    Setup::paired(fake).await
}

fn changes(setup: &Setup) -> Vec<(i32, String, Option<String>, i32)> {
    let asked: Vec<wire::UpdateConversation> = setup.fake.asked(Action::UpdateConversation);
    let change = |one: wire::UpdateConversation| {
        let number = one.about.and_then(|about| about.number);
        let place = one.block.map_or(0, |block| block.place);
        (one.action, one.conversation, number, place)
    };
    asked.into_iter().map(change).collect()
}

async fn listed(setup: &Setup) -> Vec<String> {
    let rows = setup.network.chat_previews("a").await.expect("rows");
    let mut ids: Vec<String> = rows.into_iter().map(|row| row.id).collect();
    ids.sort();
    ids
}

async fn spam(setup: &Setup) -> Vec<String> {
    let reports = setup.network.spam_reports().expect("reportSpam");
    let rows = reports.spam_chats("a").await.expect("spam");
    let mut ids: Vec<String> = rows.into_iter().map(|row| row.id).collect();
    ids.sort();
    ids
}

#[tokio::test]
async fn a_person_is_reported_and_blocked_and_a_group_only_reported() {
    let setup = setup().await;
    let reports = setup.network.spam_reports().expect("reportSpam");
    assert_eq!(listed(&setup).await, ["a:7", "a:9"]);
    assert!(spam(&setup).await.is_empty());
    reports.report_spam("a", "a:7").await.unwrap();
    reports.report_spam("a", "a:9").await.unwrap();
    let ann = Some("+15550101".to_owned());
    assert_eq!(
        changes(&setup),
        [(8, "7".into(), ann.clone(), 1), (9, "9".into(), None, 1)]
    );
    assert!(listed(&setup).await.is_empty());
    assert_eq!(spam(&setup).await, ["a:7", "a:9"]);
    // Nothing is written to them from here by another way.
    let people = setup.network.people().expect("people");
    assert!(people.person_chat("a", "2").await.is_err());

    reports.not_spam("a", "a:7").await.unwrap();
    assert_eq!(changes(&setup)[2], (2, "7".into(), ann, 0));
    assert_eq!(listed(&setup).await, ["a:7"]);
    assert_eq!(spam(&setup).await, ["a:9"]);
    assert_eq!(people.person_chat("a", "2").await.unwrap().id, "a:7");
}

#[tokio::test]
async fn what_the_phone_found_to_be_spam_is_seen_only_when_asked_for() {
    let fake = Fake::start().await;
    fake.have(wire::Conversation {
        folder: 5,
        ..with_ann("7")
    });
    let setup = Setup::paired(fake).await;
    assert!(listed(&setup).await.is_empty());
    assert_eq!(spam(&setup).await, ["a:7"]);
    assert!(listed(&setup).await.is_empty());
}

#[tokio::test]
async fn the_blocked_are_listed_and_let_go() {
    let fake = Fake::start().await;
    fake.have(with_ann("7"));
    // Blocked on the phone, before this account was here.
    fake.have(wire::Conversation {
        folder: 6,
        ..with_bob()
    });
    fake.has_blocked(contact("c9", "9", "Zed", "+15550109"));
    let setup = Setup::paired(fake).await;
    let list = setup.network.blocked_list().expect("blockedList");
    let names = || async {
        let page = list.blocked("a", None).await.expect("blocked");
        assert!(page.next.is_none());
        page.blocked
    };
    let all = names().await;
    let shown: Vec<&str> = all.iter().map(|one| one.name.as_str()).collect();
    assert_eq!(shown, ["Bob Example", "Zed"]);
    let people = setup.network.people().expect("people");
    people
        .relate("a", "2", PersonAction::Block, "")
        .await
        .unwrap();
    assert_eq!(names().await.len(), 3);

    list.unblock("a", &all[0].user).await.unwrap();
    assert_eq!(names().await.len(), 2);
    assert_eq!(listed(&setup).await, ["a:8"]);
    // The phone lets someone go from their conversation, and has none.
    let error = list.unblock("a", &all[1].user).await.unwrap_err();
    assert!(error.text().contains("on the phone"), "{error:?}");
}
