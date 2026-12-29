use super::persons::{connect_alike, from_old, join, settle, split};
use super::*;

fn chat(network: &str, account: &str, id: &str, name: &str) -> Member {
    Member {
        network: network.to_owned(),
        account: account.to_owned(),
        chat: format!("{account}:{id}"),
        name: name.to_owned(),
        ..Member::default()
    }
}

fn with_phone(member: Member, phone: &str) -> Member {
    Member {
        phones: vec![phone.to_owned()],
        ..member
    }
}

fn card(name: &str, phones: &[&str]) -> Card {
    Card {
        name: name.to_owned(),
        phones: phones.iter().map(|p| (*p).to_owned()).collect(),
        emails: Vec::new(),
    }
}

fn on_phone(key: &str, name: &str, phones: &[&str]) -> Kept {
    Kept {
        card: card(name, phones),
        source: Source::Phone,
        key: key.to_owned(),
        ..Kept::default()
    }
}

fn whom(member: &Member) -> Whom {
    Whom {
        member: Some(member.clone()),
        ..Whom::default()
    }
}

fn whom_card(id: &str) -> Whom {
    Whom {
        card: id.to_owned(),
        ..Whom::default()
    }
}

/// What a command does after its change.
fn after(stored: &mut Stored, chats: &[Member]) {
    settle(stored, chats);
    connect_alike(stored, chats);
    settle(stored, chats);
}

fn suggested(stored: &Stored, chats: &[Member]) -> Vec<Suggestion> {
    suggest::suggestions(&mut Everyone::of(stored, chats))
}

#[test]
fn any_two_are_connected_by_hand_and_taken_apart() {
    let mut stored = Stored::default();
    let id = add_card(&mut stored, card("Jane from work", &["+1 555 0101"]));
    let discord = chat("discord", "d", "77", "jd");
    let telegram = chat("telegram", "t", "11", "Jane");
    let chats = [discord.clone(), telegram.clone()];
    after(&mut stored, &chats);
    assert!(stored.people.is_empty(), "nobody is alike");

    let first = join(&mut stored, &[whom_card(&id), whom(&discord)]).expect("a person");
    after(&mut stored, &chats);
    assert_eq!(stored.people[0].name, "Jane from work");
    // A third, by its chat; asked from its side.
    join(&mut stored, &[whom(&telegram), whom(&discord)]);
    after(&mut stored, &chats);
    assert_eq!(stored.people.len(), 1);
    assert_eq!(stored.people[0].members.len(), 2);
    assert_eq!(stored.people[0].cards, [id]);

    let person = stored.people[0].id.clone();
    split(&mut stored, &person, Some(&End::of(&discord)));
    after(&mut stored, &chats);
    assert_eq!(stored.people[0].members, [telegram]);
    split(&mut stored, &person, None);
    after(&mut stored, &chats);
    assert!(stored.people.is_empty(), "one alone is nobody kept");
    assert_ne!(first, "");
}

#[test]
fn the_same_number_or_address_connects_by_itself_and_stays_apart_once_undone() {
    let mut stored = Stored::default();
    add_card(&mut stored, card("Jane", &["07700 900123"]));
    let whatsapp = chat("whatsapp", "w", "447700900123@s.whatsapp.net", "J");
    let telegram = with_phone(chat("telegram", "t", "11", "Janey"), "+44 7700 900123");
    let mut gchat = chat("gchat", "g", "9", "J. D.");
    gchat.emails = vec!["Jane@Example.com".to_owned()];
    let chats = [whatsapp.clone(), telegram, gchat];
    after(&mut stored, &chats);
    assert_eq!(stored.people.len(), 1);
    let person = stored.people[0].clone();
    assert_eq!((person.cards.len(), person.members.len()), (1, 2));
    assert_eq!(person.name, "Jane");
    assert_eq!(person.members[0].by, Some(Reason::Phone));

    // An address given to her here finds the third.
    let changes = Change {
        name: None,
        note: None,
        photo: None,
        phones: Vec::new(),
        emails: vec![ValueChange {
            from: String::new(),
            to: "jane@example.com ".to_owned(),
        }],
    };
    change(&mut stored, 0, &changes);
    after(&mut stored, &chats);
    assert_eq!(stored.people[0].members.len(), 3);

    split(&mut stored, &person.id, Some(&End::of(&whatsapp)));
    after(&mut stored, &chats);
    assert_eq!(stored.people.len(), 1);
    assert_eq!(stored.people[0].members.len(), 2);
    assert!(suggested(&stored, &chats).is_empty());
    // By hand it is connected again, and is not apart any more.
    join(&mut stored, &[whom_card("c1"), whom(&whatsapp)]);
    after(&mut stored, &chats);
    assert_eq!(stored.people[0].members.len(), 3);
    assert!(stored.apart.is_empty());
}

#[test]
fn a_number_one_address_book_has_on_two_people_is_only_a_suggestion() {
    let mut stored = Stored::default();
    let home = "+1 555 010 0100";
    let book = vec![on_phone("1", "Mom", &[home]), on_phone("2", "Dad", &[home])];
    replace_cards(&mut stored, Source::Phone, "", book);
    let chats = [with_phone(chat("telegram", "t", "11", "Home"), home)];
    after(&mut stored, &chats);
    assert!(stored.people.is_empty());
    let found = suggested(&stored, &chats);
    assert_eq!(found.len(), 2);
    assert!(found.iter().all(|s| s.reason == Reason::Phone));
    // Once the person says who it is, the other is not asked about.
    let mom = [whom_card("c1"), whom(&chats[0])];
    join(&mut stored, &mom);
    persons::not_the_same(&mut stored, &[whom_card("c1"), whom_card("c2")]);
    after(&mut stored, &chats);
    assert_eq!(stored.people.len(), 1);
    assert!(suggested(&stored, &chats).is_empty());
}

#[test]
fn a_user_seen_from_two_accounts_is_one_person_but_not_by_a_phones_own_ids() {
    let mut stored = Stored::default();
    let chats = [
        chat("telegram", "t1", "11", "Jane"),
        chat("telegram", "t2", "11", "Jane"),
        chat("googlemessages", "g1", "5", "Ann"),
        chat("googlemessages", "g2", "5", "Bob"),
    ];
    after(&mut stored, &chats);
    assert_eq!(stored.people.len(), 1);
    assert_eq!(stored.people[0].members.len(), 2);
    assert_eq!(stored.people[0].members[0].by, None);
    // One account may say `user:11` where the chat says `11`.
    let known = Member {
        chat: String::new(),
        user: "user:11".to_owned(),
        ..chats[0].clone()
    };
    assert!(known.same(&chats[0]));
}

#[test]
fn names_and_usernames_alike_are_suggested_and_turned_down_for_good() {
    let mut stored = Stored::default();
    add_card(&mut stored, card("Олена Коваль", &["+380 44 123 4567"]));
    let mut ann = chat("instagram", "i", "3", "Ann");
    ann.username = "ann.leeson".to_owned();
    let mut lee = chat("x", "x", "4", "A");
    lee.username = "annleeson90".to_owned();
    let chats = [
        chat("telegram", "t", "11", "Olena Koval"),
        chat("discord", "d", "1", "Sam"),
        chat("telegram", "t", "2", "Sam"),
        ann,
        lee,
    ];
    after(&mut stored, &chats);
    assert!(stored.people.is_empty(), "a name connects nobody by itself");
    let found = suggested(&stored, &chats);
    let reasons: Vec<Reason> = found.iter().map(|s| s.reason).collect();
    assert_eq!(reasons, [Reason::Name, Reason::Username]);
    assert_eq!((found[0].cards.len(), found[0].members.len()), (1, 1));

    persons::not_the_same(&mut stored, &[whom_card("c1"), whom(&chats[0])]);
    after(&mut stored, &chats);
    assert_eq!(suggested(&stored, &chats).len(), 1);
    // Connected to another, it is still not her.
    join(&mut stored, &[whom(&chats[0]), whom(&chats[1])]);
    after(&mut stored, &chats);
    assert_eq!(suggested(&stored, &chats).len(), 1);
}

#[test]
fn a_contact_renamed_or_gone_on_the_phone_stays_whose_it_is() {
    let mut stored = Stored::default();
    let discord = chat("discord", "d", "77", "jd");
    let chats = [discord.clone()];
    let number = "+1 555 0101";
    let read = |key: &str, contact: i64, name: &str| Kept {
        contact: Some(contact),
        ..on_phone(key, name, &[number])
    };
    assert!(replace_cards(
        &mut stored,
        Source::Phone,
        "",
        vec![read("k1", 7, "Jane"), read("k2", 8, "Bo")]
    ));
    join(&mut stored, &[whom_card("c1"), whom(&discord)]);
    // The name given here was written to the phone.
    stored.people[0].own_name = "Jane".to_owned();
    after(&mut stored, &chats);

    // Renamed there: another key, the same number of the contact.
    replace_cards(
        &mut stored,
        Source::Phone,
        "",
        vec![read("k9", 7, "Jane Married")],
    );
    after(&mut stored, &chats);
    assert_eq!(stored.people[0].name, "Jane Married");
    assert_eq!(stored.people[0].cards, ["c1"]);
    assert_eq!(stored.contacts.len(), 1, "Bo was connected to nobody");

    // Not shown for once (Contact Scopes), and back.
    assert!(replace_cards(&mut stored, Source::Phone, "", Vec::new()));
    after(&mut stored, &chats);
    assert!(stored.contacts[0].gone);
    assert_eq!(stored.people.len(), 1);
    replace_cards(
        &mut stored,
        Source::Phone,
        "",
        vec![read("k9", 7, "Jane Married")],
    );
    after(&mut stored, &chats);
    assert_eq!(stored.people[0].cards, ["c1"]);
    assert!(!stored.contacts[0].gone);
}

#[test]
fn a_contacts_number_is_changed_or_taken_off_here_and_the_contact_stays() {
    let mut stored = Stored::default();
    let one = "+1 555 0101";
    let id = add_card(&mut stored, card("Jane", &[one, "+1 555 0102"]));
    let at = persons::person_at(&mut stored, &whom_card(&id)).expect("made");
    let phones = |list: &[(&str, &str)]| Change {
        name: None,
        note: None,
        photo: None,
        emails: Vec::new(),
        phones: list
            .iter()
            .map(|(from, to)| ValueChange {
                from: (*from).to_owned(),
                to: (*to).to_owned(),
            })
            .collect(),
    };
    change(&mut stored, at, &phones(&[(one, "+1 555 0103")]));
    settle(&mut stored, &[]);
    assert_eq!(stored.people[0].phones, ["+1 555 0103"]);
    assert_eq!(stored.people[0].hidden, [one]);
    assert_eq!(stored.contacts[0].card.phones.len(), 2);
    // The old number says nothing of her now.
    let chats = [with_phone(chat("telegram", "t", "1", "J"), one)];
    after(&mut stored, &chats);
    assert!(stored.people[0].members.is_empty());
    // Changed back.
    change(&mut stored, 0, &phones(&[("+1 555 0103", one)]));
    after(&mut stored, &chats);
    assert!(stored.people[0].phones.is_empty() && stored.people[0].hidden.is_empty());
    assert_eq!(stored.people[0].members.len(), 1);
}

#[test]
fn the_last_change_of_who_is_who_is_taken_back() {
    let mut stored = Stored::default();
    let (a, b, c) = (
        chat("discord", "d", "1", "A"),
        chat("telegram", "t", "2", "B"),
        chat("signal", "s", "3", "C"),
    );
    let chats = [a.clone(), b.clone(), c.clone()];
    join(&mut stored, &[whom(&a), whom(&b)]);
    stored.people[0].note = "met in Lviv".to_owned();
    after(&mut stored, &chats);
    let before = stored.clone();
    join(&mut stored, &[whom(&c), whom(&a)]);
    after(&mut stored, &chats);
    assert_eq!(stored.people.len(), 1);
    assert_eq!(stored.people[0].note, "met in Lviv");
    Undo::between(&before, &stored).apply(&mut stored);
    after(&mut stored, &chats);
    assert_eq!(stored.people, before.people);
}

/// As a build of November 2026 wrote it.
const OLD: &str = r#"{
  "contacts": [
    {"name": "Bee", "phones": ["+1 555 0102"], "source": "file"},
    {"name": "Cee", "phones": ["+1 555 0103"], "source": "phone"},
    {"name": "Gee", "phones": ["+1 555 0104"], "source": "account", "account": "g"}
  ],
  "matching": [{"network": "telegram", "account": "t"}],
  "books": [{"network": "googlemessages", "account": "g"}],
  "matches": [],
  "people": [{"id": "p3", "name": "Jane", "members": [
    {"network": "telegram", "account": "t", "chat": "t:11", "name": "Jane"},
    {"network": "whatsapp", "account": "w", "chat": "w:22", "user": "22", "name": "Jane D"}
  ]}],
  "dismissed": ["discord/d/c:d:5|telegram/t/c:t:12"],
  "next": 3
}"#;

#[test]
fn the_old_file_is_carried_over_whole() {
    let mut stored: Stored = serde_json::from_str(OLD).expect("read");
    from_old(&mut stored);
    let mut five = chat("discord", "d", "5", "Bo Ray");
    five.user = "5005".to_owned();
    let chats = [
        chat("telegram", "t", "11", "Jane Married"),
        chat("telegram", "t", "12", "Bo Ray"),
        five,
    ];
    after(&mut stored, &chats);
    assert_eq!(stored.people.len(), 1);
    let jane = &stored.people[0];
    assert_eq!((jane.id.as_str(), jane.members.len()), ("p3", 2));
    // The name was an account's, so it is what the account is called now.
    assert_eq!(jane.name, "Jane Married");
    assert!(jane.own_name.is_empty());
    assert_eq!(stored.contacts.len(), 3);
    assert_eq!((stored.matching.len(), stored.books.len()), (1, 1));
    assert!(suggested(&stored, &chats).is_empty(), "it was turned down");
    // The phone's contacts keep their place without a key in the old file.
    let old = stored.contacts[1].id.clone();
    let book = vec![on_phone("k", "Cee", &["+1 555 0103"])];
    assert!(!replace_cards(&mut stored, Source::Phone, "", book));
    let kept = stored.contacts.iter().find(|k| k.source == Source::Phone);
    assert_eq!(kept.map(|k| (&k.id, k.key.as_str())), Some((&old, "k")));
}

#[test]
fn a_file_of_contacts_joins_with_those_of_another_device() {
    let mut there = Stored::default();
    let jane = add_card(&mut there, card("Jane", &["+1 555 0101"]));
    add_card(&mut there, card("Alone", &["+1 555 0109"]));
    let discord = chat("discord", "d", "77", "jd");
    let id = join(&mut there, &[whom_card(&jane), whom(&discord)]).expect("joined");
    there.people[0].note = "likes tea".to_owned();
    there.people[0].own_name = "Jane D".to_owned();
    settle(&mut there, std::slice::from_ref(&discord));
    assert_eq!(there.people[0].id, id);
    let text = moving::write(&there).expect("written");

    let mut here = Stored::default();
    let book = vec![on_phone("k", "J. from the phone", &["+1 555 0101"])];
    replace_cards(&mut here, Source::Phone, "", book);
    // The same Discord account goes by another id here.
    let mut chats = [chat("discord", "d-other", "77", "jd")];
    after(&mut here, &chats);
    let read = |text: &str| moving::read(text).expect("such a file");
    let added = moving::take_in(&mut here, read(&text).expect("read"));
    after(&mut here, &chats);
    assert_eq!(added, 2);
    assert_eq!(here.people.len(), 1);
    let person = here.people[0].clone();
    assert_eq!(person.name, "Jane D");
    assert_eq!(person.note, "likes tea");
    assert_eq!(person.cards.len(), 2);
    assert!(person.members.iter().any(|m| m.account == "d-other"));
    // Once more: nothing new, nothing twice.
    assert_eq!(moving::take_in(&mut here, read(&text).expect("read")), 0);
    after(&mut here, &chats);
    assert_eq!(here.people[0], person);

    chats[0].name = "other".to_owned();
    assert!(moving::read("BEGIN:VCARD").is_none());
    assert!(read("{\"format\": \"other\"}").is_err());
    assert!(read("{\"people\": ").is_err());
}

/// Thousands of contacts and chats are worked out for each command: pairs
/// are never compared one by one.
#[test]
fn thousands_of_contacts_are_matched_quickly() {
    let mut stored = Stored::default();
    let number = |i: usize| format!("+1 555 {:07}", 1_000_000 + i);
    let book = (0..5_000)
        .map(|i| on_phone(&format!("k{i}"), &format!("Person {i}"), &[&number(i)]))
        .collect();
    replace_cards(&mut stored, Source::Phone, "", book);
    let chats: Vec<Member> = (0..5_000)
        .map(|i| with_phone(chat("telegram", "t", &i.to_string(), "Someone"), &number(i)))
        .collect();
    let started = std::time::Instant::now();
    after(&mut stored, &chats);
    after(&mut stored, &chats);
    assert_eq!(stored.people.len(), 5_000);
    assert!(suggested(&stored, &chats).is_empty());
    let took = started.elapsed();
    assert!(took.as_secs() < 5, "it took {took:?}");
}

#[test]
fn a_contact_of_nobody_is_deleted_too_but_the_phones_only_with_the_phone() {
    let mut stored = Stored::default();
    let file = add_card(&mut stored, card("Ann", &["+1 555 0101"]));
    stored.contacts.push(Kept {
        id: "phone".to_owned(),
        ..on_phone("k", "Bob", &["+1 555 0102"])
    });
    delete(&mut stored, &whom_card(&file), false);
    delete(&mut stored, &whom_card("phone"), false);
    let left: Vec<_> = stored.contacts.iter().map(|kept| &kept.card.name).collect();
    assert_eq!(left, ["Bob"]);
    delete(&mut stored, &whom_card("phone"), true);
    assert!(stored.contacts.is_empty());
}

#[test]
fn a_contact_renamed_on_an_accounts_phone_is_the_same_one() {
    let mut stored = Stored::default();
    let of_book = |name: &str, phone: &str| Kept {
        source: Source::Account,
        card: card(name, &[phone]),
        ..Kept::default()
    };
    let take = |stored: &mut Stored, name: &str, others: &[(&str, &str)]| {
        let mut new = vec![of_book(name, "+1 555 0170")];
        new.extend(others.iter().map(|(name, phone)| of_book(name, phone)));
        replace_cards(stored, Source::Account, "gm", new);
    };
    let ann = with_phone(chat("telegram", "t", "7", "ann_x"), "+1 555 0170");
    let chats = [ann];
    take(&mut stored, "Ann Example", &[("Zed", "+1 555 0171")]);
    after(&mut stored, &chats);
    assert_eq!(stored.people[0].name, "Ann Example");
    take(&mut stored, "Ann Married", &[("Zed", "+1 555 0171")]);
    after(&mut stored, &chats);
    assert_eq!(stored.people.len(), 1);
    assert_eq!(stored.people[0].name, "Ann Married");
    assert_eq!(stored.contacts.len(), 2, "nothing is left of the old name");

    // A number two of them have now says nothing of which one it was: the
    // old one goes, and does not keep its name in the list.
    take(&mut stored, "Ann", &[("Bob", "+1 555 0170")]);
    after(&mut stored, &chats);
    let names: Vec<_> = stored.contacts.iter().filter(|k| !k.gone).collect();
    assert_eq!(names.len(), 2);
}
