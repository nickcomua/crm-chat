//! RCS groups changed from here, who read what, and chats the phone finds.

use crm_chat_core::{ChatPreview, MemberFilter, Relation, Role};

use crate::fake::{contact, person, text, with_ann, Fake};
use crate::tests::{until, Setup};
use crate::wire::{self, Action};

fn walkers() -> wire::Conversation {
    wire::Conversation {
        name: "Walkers".into(),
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
    fake.have(walkers());
    fake.knows(vec![
        contact("c4", "4", "Cat", "+15550103"),
        contact("c5", "5", "Dan", "+15550104"),
        contact("c6", "6", "Eve", "+15550105"),
    ]);
    Setup::paired(fake).await
}

async fn names(setup: &Setup, chat: &str) -> Vec<String> {
    let members = setup.network.members_of().expect("members");
    let page = members
        .members("a", chat, MemberFilter::All, "", None)
        .await
        .expect("members");
    page.members.into_iter().map(|one| one.user.name).collect()
}

async fn row(setup: &Setup, chat: &str) -> ChatPreview {
    let rows = setup.network.chat_previews("a").await.expect("rows");
    rows.into_iter().find(|row| row.id == chat).expect("a row")
}

#[tokio::test]
async fn a_group_says_who_is_in_it_and_takes_another_name() {
    let setup = setup().await;
    assert_eq!(
        names(&setup, "a:9").await,
        ["Ann Example", "Bob Example", "Me Myself"]
    );
    let lists = setup.network.member_lists().expect("groupMembers");
    let page = lists.group_members("a", "a:9", None).await.unwrap();
    let ann = &page.members[0].person;
    // Ann has a chat of her own.
    assert_eq!(ann.chat_id.as_deref(), Some("a:7"));
    assert_eq!(page.members[2].person.relation, Relation::Me);

    let edits = setup.network.edit_chat().expect("editChat");
    assert!(edits.edit_rule("a", "a:9").await.unwrap().title);
    assert!(edits.set_title("a", "a:9", "  ").await.is_err());
    assert!(edits
        .set_title("a", "a:9", &"long".repeat(26))
        .await
        .is_err());
    edits.set_title("a", "a:9", " Runners ").await.unwrap();
    assert_eq!(row(&setup, "a:9").await.title, "Runners");
    let asked: Vec<wire::UpdateConversation> = setup.fake.asked(Action::UpdateConversation);
    assert_eq!(asked.len(), 1);
    assert_eq!(asked[0].action, 17);
    assert_eq!(asked[0].name.as_ref().unwrap().name, "Runners");
}

#[tokio::test]
async fn people_are_added_and_taken_out() {
    let setup = setup().await;
    let groups = setup.network.group_admin().expect("adding");
    assert!(setup.network.joining().is_none() && setup.network.invites().is_none());
    groups.add_to_group("a", "a:9", "user:4").await.unwrap();
    assert_eq!(
        names(&setup, "a:9").await,
        ["Ann Example", "Bob Example", "Cat", "Me Myself"]
    );
    let again = groups.add_to_group("a", "a:9", "4").await.unwrap_err();
    assert!(again.text().contains("already"), "{again}");

    let moderation = setup.network.moderation().expect("moderation");
    assert!(moderation
        .set_role("a", "a:9", "user:3", Role::Banned { until: 0 })
        .await
        .is_err());
    moderation
        .set_role("a", "a:9", "user:3", Role::Left)
        .await
        .unwrap();
    assert_eq!(
        names(&setup, "a:9").await,
        ["Ann Example", "Cat", "Me Myself"]
    );
    let asked: Vec<wire::RemovePerson> = setup.fake.asked(Action::RemovePerson);
    assert_eq!(asked.len(), 1);
}

#[tokio::test]
async fn nobody_without_rcs_is_added_and_no_encryption_is_lost() {
    let setup = setup().await;
    setup.fake.has_no_rcs("+15550104");
    setup.fake.does_not_encrypt("+15550105");
    let groups = setup.network.group_admin().expect("adding");
    let why = groups.add_to_group("a", "a:9", "5").await.unwrap_err();
    assert!(why.text().contains("no RCS"), "{why}");
    assert!(!row(&setup, "a:9").await.encrypted);
    // The group is encrypted from now on.
    setup.fake.becomes(
        wire::Conversation {
            encrypted: true,
            name: "Quiet walkers".into(),
            ..walkers()
        },
        true,
    );
    until("the change", || async {
        (row(&setup, "a:9").await.title == "Quiet walkers").then_some(())
    })
    .await;
    assert!(row(&setup, "a:9").await.encrypted);
    let why = groups.add_to_group("a", "a:9", "6").await.unwrap_err();
    assert!(why.text().contains("encryption"), "{why}");
    assert!(setup
        .fake
        .asked::<wire::AddPerson>(Action::AddPerson)
        .is_empty());
}

#[tokio::test]
async fn an_mms_group_is_not_changed() {
    let fake = Fake::start().await;
    fake.have(wire::Conversation {
        kind: 1,
        ..walkers()
    });
    let setup = Setup::paired(fake).await;
    let members = setup.network.members_of().expect("members");
    assert_eq!(members.own_role("a", "a:9").await.unwrap(), Role::Member);
    assert_eq!(names(&setup, "a:9").await.len(), 3);
    let edits = setup.network.edit_chat().expect("editChat");
    assert!(!edits.edit_rule("a", "a:9").await.unwrap().title);
    assert!(edits.set_title("a", "a:9", "Runners").await.is_err());
    assert!(setup
        .fake
        .asked::<wire::UpdateConversation>(Action::UpdateConversation)
        .is_empty());
}

#[tokio::test]
async fn it_is_told_who_has_read_a_message() {
    let setup = setup().await;
    let readers = setup.network.readers().expect("readBy");
    let read = |id: &str, chat: &str, words: &str, kind: i64| {
        let mut read = text(id, chat, "1", 5_000, "hello");
        read.kind = kind;
        let status = read.status.as_mut().unwrap();
        status.status = 11;
        words.clone_into(&mut status.words);
        read
    };
    setup.fake.text(read("m1", "9", "Read by Bob", 4));
    setup.fake.text(read("m2", "9", "Read by 2 people", 4));
    setup.fake.text(read("m3", "7", "", 4));
    setup.fake.text(read("m4", "7", "", 1));
    setup.held("9", |all| all.len() == 2).await;
    setup.held("7", |all| all.len() == 2).await;
    until("the reading", || async {
        let read = readers.read_by("a", "a:7", "m3").await.ok()?;
        (!read.people.is_empty()).then_some(())
    })
    .await;
    let some = readers.read_by("a", "a:9", "m1").await.unwrap();
    let who: Vec<&str> = some
        .people
        .iter()
        .map(|one| one.who.name.as_str())
        .collect();
    assert_eq!((who, some.refusal.as_str()), (vec!["Bob Example"], ""));
    let told = readers.read_by("a", "a:9", "m2").await.unwrap();
    assert!(told.people.is_empty());
    assert_eq!(told.refusal, "Your phone says: Read by 2 people");
    let ann = readers.read_by("a", "a:7", "m3").await.unwrap();
    assert_eq!(ann.people[0].who.id, "user:2");
    let sms = readers.read_by("a", "a:7", "m4").await.unwrap();
    assert!(sms.people.is_empty() && sms.refusal.contains("SMS"));
}

#[tokio::test]
async fn the_phone_finds_chats_by_who_is_in_them() {
    let setup = setup().await;
    // One the phone lists nowhere.
    setup.fake.becomes(
        wire::Conversation {
            name: "Old plans".into(),
            people: vec![
                person("1", "Me", "+15550100", true),
                person("8", "Gus", "+15550108", false),
            ],
            ..with_ann("80")
        },
        false,
    );
    let search = setup.network.search().expect("search");
    let found = |query: &'static str| async move {
        let found = search.search_chats("a", query).await.expect("found");
        let ids: Vec<String> = found.into_iter().map(|one| one.row.id).collect();
        ids
    };
    assert_eq!(found("gus").await, ["a:80"]);
    assert_eq!(found("bob").await, ["a:9"]);
    // The phone is away: what is here is found all the same.
    setup.fake.sleep(true);
    assert_eq!(found("walk").await, ["a:9"]);
}

#[tokio::test]
async fn a_message_says_who_reacted() {
    let setup = setup().await;
    let mut message = text("m1", "9", "2", 1000, "Up the hill?");
    message.reactions = vec![wire::Reacted {
        emoji: Some(crate::convert::emoji("👍")),
        people: vec!["2".into(), "3".into()],
    }];
    setup.fake.text(message);
    setup
        .held("9", |all| all.iter().any(|m| !m.reactions.is_empty()))
        .await;
    let who = setup.network.reactors().expect("whoReacted");
    let page = who
        .who_reacted("a", "a:9", "m1", Some("👍"), None)
        .await
        .unwrap();
    let mut names: Vec<&str> = page.people.iter().map(|one| one.name.as_str()).collect();
    names.sort_unstable();
    assert_eq!(names, ["Ann Example", "Bob Example"]);
}

#[tokio::test]
async fn the_phone_says_who_is_written_to_most() {
    let setup = setup().await;
    let top = setup.network.top_people_of().expect("topPeople");
    let people = top.top_people("a").await.unwrap();
    let names: Vec<&str> = people.iter().map(|one| one.name.as_str()).collect();
    // The fake phone's last contacts are its busiest.
    assert_eq!(names, ["Eve", "Dan", "Cat"]);
    assert!(people.iter().all(|one| one.chat_id.is_none()));
}
