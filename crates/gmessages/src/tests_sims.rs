//! A phone with two SIM cards: which one a chat goes by, and that a card
//! without RCS sends no SMS unasked.

use crm_chat_core::{Carriage, Closed, Sending};

use crate::fake::{contact, person, sim, with_ann, Fake};
use crate::tests::{network, until, Setup};
use crate::wire::{self, Action};

/// The first with RCS, and the second as told.
fn two(second: Option<bool>) -> Vec<wire::SimCard> {
    vec![
        sim("1", 1, "Blue", "+1 555 0100", Some(true)),
        sim("1b", 2, "Red", "+1 555 0200", second),
    ]
}

async fn row(setup: &Setup, chat: &str) -> crm_chat_core::ChatPreview {
    let rows = setup.network.chat_previews("a").await.unwrap();
    let row = rows.into_iter().find(|row| row.id == format!("a:{chat}"));
    row.expect("the chat")
}

async fn on(setup: &Setup, chat: &str, card: Option<&str>) {
    until("the card", || async {
        let sim = row(setup, chat).await.sim;
        (sim.as_ref().map(|sim| sim.id.as_str()) == card).then_some(())
    })
    .await;
}

async fn with_cards(cards: Vec<wire::SimCard>) -> Setup {
    let fake = Fake::start().await;
    fake.have(with_ann("7"));
    fake.sims(cards);
    Setup::paired(fake).await
}

/// Who each message handed to the phone was from, and by which place.
fn sent(setup: &Setup) -> Vec<(String, i32)> {
    let sent: Vec<wire::SendMessage> = setup.fake.asked(Action::SendMessage);
    let by = |one: wire::SendMessage| (one.payload.unwrap().sender, one.sim.unwrap().number);
    sent.into_iter().map(by).collect()
}

#[tokio::test]
async fn one_card_is_nothing_to_choose() {
    let mut empty = sim("0", 2, "", "", None);
    empty.data.as_mut().unwrap().subscription = -1;
    let one = sim("1", 1, "Blue", "", Some(true));
    let setup = with_cards(vec![one, empty]).await;
    let sims = setup.network.sims().expect("simCards");
    until("the cards", || async {
        let cards = sims.sim_cards("a", "a:7").await.unwrap();
        (cards.len() == 1).then_some(())
    })
    .await;
    assert_eq!(row(&setup, "7").await.sim, None);
}

#[tokio::test]
async fn a_chat_goes_by_the_card_the_person_takes() {
    let setup = with_cards(two(Some(true))).await;
    on(&setup, "7", Some("1")).await;
    let sims = setup.network.sims().unwrap();
    let cards = sims.sim_cards("a", "a:7").await.unwrap();
    let names: Vec<&str> = cards.iter().map(|card| card.name.as_str()).collect();
    assert_eq!(names, ["Blue", "Red"]);
    setup.say("7", "one", None).await;
    sims.set_sim_card("a", "a:7", "1b").await.unwrap();
    let red = row(&setup, "7").await;
    assert_eq!(red.sim.unwrap().number, "+1 555 0200");
    assert_eq!((red.carriage, red.closed), (Some(Carriage::Rcs), None));
    setup.say("7", "two", None).await;
    let by = [("1".to_owned(), 1), ("1b".to_owned(), 2)];
    assert_eq!(sent(&setup), by);
    // What went by the other card is this account's all the same.
    let all = setup.held("7", |all| all.len() == 2).await;
    assert!(all.iter().all(|message| message.outgoing));
    assert!(sims.set_sim_card("a", "a:7", "nobody's").await.is_err());

    // Kept over a restart.
    setup.network.close().await;
    let again = network(&setup.fake, &setup.root);
    again.restore().await.unwrap();
    let kept = again.chat_previews("a").await.unwrap();
    assert_eq!(kept[0].sim.as_ref().unwrap().id, "1b");
}

#[tokio::test]
async fn the_phones_own_change_wins_over_an_older_choice() {
    let setup = with_cards(two(Some(true))).await;
    on(&setup, "7", Some("1")).await;
    let sims = setup.network.sims().unwrap();
    sims.set_sim_card("a", "a:7", "1b").await.unwrap();
    // The same word again changes nothing.
    setup.fake.becomes(with_ann("7"), true);
    setup.say("7", "one", None).await;
    assert_eq!(sent(&setup), [("1b".to_owned(), 2)]);
    // Changed on the phone, there and back.
    let red = wire::Conversation {
        me: "1b".into(),
        ..with_ann("7")
    };
    setup.fake.becomes(red, true);
    setup.say("7", "two", None).await;
    setup.fake.becomes(with_ann("7"), true);
    on(&setup, "7", Some("1")).await;
    // Taken out of the phone.
    sims.set_sim_card("a", "a:7", "1b").await.unwrap();
    setup.fake.sims(two(None)[..1].to_vec());
    on(&setup, "7", None).await;
    setup.say("7", "three", None).await;
    assert_eq!(sent(&setup).last(), Some(&("1".to_owned(), 1)));
}

#[tokio::test]
async fn a_card_without_rcs_sends_no_sms_unasked() {
    // Known to have none, or not known to have it.
    for rcs in [Some(false), None] {
        let setup = with_cards(two(rcs)).await;
        on(&setup, "7", Some("1")).await;
        let sims = setup.network.sims().unwrap();
        sims.set_sim_card("a", "a:7", "1b").await.unwrap();
        let red = row(&setup, "7").await;
        assert_eq!(red.carriage, Some(Carriage::Sms));
        assert_eq!(red.closed, Some(Closed::CarrierOff));
        let refused = setup.say("7", "hi", None).await.sending;
        assert!(matches!(refused, Some(Sending::Failed { .. })));
        assert_eq!(sent(&setup), []);
        assert_eq!(setup.fake.carried(), Vec::<String>::new());
        // Allowed, it goes by that card.
        let texts = setup.network.carrier_text().unwrap();
        texts.set_carrier_texts("a", true).await.unwrap();
        assert_eq!(row(&setup, "7").await.closed, None);
        setup.say("7", "paid for", None).await;
        assert_eq!(sent(&setup), [("1b".to_owned(), 2)]);
        // Back to the first one, by RCS again.
        texts.set_carrier_texts("a", false).await.unwrap();
        sims.set_sim_card("a", "a:7", "1").await.unwrap();
        let blue = row(&setup, "7").await;
        assert_eq!((blue.carriage, blue.closed), (Some(Carriage::Rcs), None));
    }
}

#[tokio::test]
async fn a_new_chat_takes_a_card_before_its_first_message() {
    let fake = Fake::start().await;
    fake.knows(vec![contact("c3", "3", "Bob", "+15550102")]);
    fake.sims(two(Some(true)));
    let setup = Setup::paired(fake).await;
    let people = setup.network.people().expect("people");
    people.person_chat("a", "3").await.unwrap();
    let sims = setup.network.sims().unwrap();
    until("the cards", || async {
        let cards = sims.sim_cards("a", "a:new-0").await.unwrap();
        (cards.len() == 2).then_some(())
    })
    .await;
    sims.set_sim_card("a", "a:new-0", "1b").await.unwrap();
    setup.say("new-0", "hi", None).await;
    assert_eq!(sent(&setup), [("1b".to_owned(), 2)]);
}

#[tokio::test]
async fn an_rcs_group_stays_with_its_number() {
    let fake = Fake::start().await;
    fake.have(wire::Conversation {
        group: true,
        people: vec![
            person("1", "Me", "+15550100", true),
            person("2", "Ann", "+15550101", false),
            person("3", "Bob", "+15550102", false),
        ],
        ..with_ann("8")
    });
    fake.sims(two(Some(true)));
    let setup = Setup::paired(fake).await;
    on(&setup, "8", Some("1")).await;
    let sims = setup.network.sims().unwrap();
    assert_eq!(sims.sim_cards("a", "a:8").await.unwrap().len(), 1);
    assert!(sims.set_sim_card("a", "a:8", "1b").await.is_err());
}

#[tokio::test]
async fn with_rcs_off_on_the_phone_every_chat_says_so_and_nothing_goes() {
    let fake = Fake::start().await;
    fake.have(with_ann("7"));
    fake.have(wire::Conversation {
        kind: 1,
        ..with_ann("8")
    });
    fake.turn_rcs(false);
    let setup = Setup::paired(fake).await;
    let why = |chat: &'static str, wanted: Option<Closed>| {
        let setup = &setup;
        until("the reason", move || async move {
            (row(setup, chat).await.closed == wanted).then_some(())
        })
    };
    // Also where the phone still calls the chat an RCS one.
    for chat in ["7", "8"] {
        why(chat, Some(Closed::RcsOff)).await;
        let Some(Sending::Failed { error, .. }) = setup.say(chat, "hi", None).await.sending else {
            panic!("not refused");
        };
        assert!(error.contains("RCS is off on your phone"), "{error}");
    }
    assert_eq!(sent(&setup), []);
    assert_eq!(setup.fake.carried(), Vec::<String>::new());
    // On again: the RCS chat opens, the other is only not allowed.
    setup.fake.turn_rcs(true);
    why("7", None).await;
    why("8", Some(Closed::CarrierOff)).await;
    setup.say("7", "hi", None).await;
    assert_eq!(setup.fake.carried(), Vec::<String>::new());
}

#[tokio::test]
async fn a_phone_whose_only_card_has_no_rcs_counts_as_off() {
    let setup = with_cards(vec![sim("1", 1, "Blue", "", Some(false))]).await;
    until("the reason", || async {
        (row(&setup, "7").await.closed == Some(Closed::RcsOff)).then_some(())
    })
    .await;
}
