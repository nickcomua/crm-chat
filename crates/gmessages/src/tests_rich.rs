//! Buttons: an MMS that waits, and what businesses offer.

use crm_chat_core::{ButtonDoes, Extras, Message};
use serde_json::json;

use crate::fake::{text, with_ann, Fake};
use crate::tests::Setup;
use crate::wire::{self, Action};

fn rich(kind: i32, json: &serde_json::Value) -> wire::Part {
    wire::Part {
        rich: Some(wire::Rich {
            json: json.to_string(),
            kind,
        }),
        ..Default::default()
    }
}

async fn one(setup: &Setup, id: &str, done: impl Fn(&Message) -> bool) -> Message {
    let all = setup
        .held("7", |all| all.iter().any(|m| m.id == id && done(m)))
        .await;
    all.into_iter().find(|m| m.id == id).unwrap()
}

fn extras(message: &Message) -> Extras {
    message.extras.as_deref().cloned().unwrap_or_default()
}

#[tokio::test]
async fn an_mms_that_waits_is_downloaded_only_when_asked_for() {
    let fake = Fake::start().await;
    fake.have(with_ann("7"));
    let setup = Setup::paired(fake).await;
    let mut waits = text("m1", "7", "2", 1000, "");
    waits.kind = 3;
    waits.status.as_mut().unwrap().status = 101;
    waits.parts.clear();
    setup.fake.text(waits.clone());
    let shown = one(&setup, "m1", |_| true).await;
    let button = extras(&shown).buttons[0][0].clone();
    assert_eq!(
        (button.text.as_str(), button.does),
        ("Download", ButtonDoes::Answer)
    );
    assert!(setup
        .fake
        .asked::<wire::FetchMessage>(Action::FetchMessage)
        .is_empty());

    let bots = setup.network.bots().expect("bots");
    assert!(bots.press_button("a", "a:7", "m1", "other").await.is_err());
    bots.press_button("a", "a:7", "m1", &button.id)
        .await
        .expect("asked for");
    let whole = one(&setup, "m1", |m| m.extras.is_none()).await;
    assert_eq!(whole.text, "It was downloaded");
    let asked: Vec<wire::FetchMessage> = setup.fake.asked(Action::FetchMessage);
    assert_eq!(asked[0].message, "m1");

    // One the carrier has no more has nothing to press.
    waits.id = "m2".into();
    waits.status.as_mut().unwrap().status = 107;
    setup.fake.text(waits);
    assert!(one(&setup, "m2", |_| true).await.extras.is_none());
}

#[tokio::test]
async fn an_offered_answer_goes_by_rcs_or_not_at_all() {
    let fake = Fake::start().await;
    let mut chat = with_ann("7");
    fake.have(chat.clone());
    let setup = Setup::paired(fake).await;
    let mut offer = text("m1", "7", "2", 1000, "Coming?");
    let reply = json!({ "displayText": "Yes", "postback": { "data": "yes-1" } });
    offer.parts.push(rich(
        3,
        &json!({ "suggestions": [
            { "reply": reply },
            { "action": { "displayText": "Site", "urlAction": { "openUrl": { "url": "https://example.org" } } } },
            { "action": { "displayText": "Bad", "urlAction": { "openUrl": { "url": "file:///etc" } } } },
            { "action": { "displayText": "Call", "dialerAction": { "dialPhoneNumber": { "phoneNumber": "+15550199" } } } },
        ] }),
    ));
    setup.fake.text(offer);
    let shown = one(&setup, "m1", |_| true).await;
    assert_eq!(shown.text, "Coming?");
    let buttons: Vec<_> = extras(&shown).buttons.into_iter().flatten().collect();
    let does: Vec<_> = buttons.iter().map(|b| (b.text.as_str(), &b.does)).collect();
    assert_eq!(does[0], ("Yes", &ButtonDoes::Answer));
    assert_eq!(
        does[1].1,
        &ButtonDoes::Link {
            url: "https://example.org".into()
        }
    );
    assert!(matches!(does[2].1, ButtonDoes::Unavailable { .. }));
    assert_eq!(
        does[3].1,
        &ButtonDoes::Copy {
            text: "+15550199".into()
        }
    );

    let bots = setup.network.bots().expect("bots");
    bots.press_button("a", "a:7", "m1", &buttons[0].id)
        .await
        .expect("answered");
    let sent: Vec<wire::SendMessage> = setup.fake.asked(Action::SendMessage);
    assert_eq!(sent.len(), 1);
    assert!(sent[0].force_rcs);
    let taken = sent[0].payload.as_ref().unwrap().parts[0]
        .rich
        .clone()
        .unwrap();
    assert_eq!(taken.kind, 2);
    let value: serde_json::Value = serde_json::from_str(&taken.json).unwrap();
    assert_eq!(value, json!({ "response": { "reply": reply } }));
    // The phone's copy shows as the words that were taken.
    setup
        .held("7", |all| all.iter().any(|m| m.outgoing && m.text == "Yes"))
        .await;

    // The chat went over to SMS: nothing goes, whether SMS is allowed or not.
    chat.kind = 1;
    setup.fake.have(chat);
    for on in [false, true] {
        let texts = setup.network.carrier_text().expect("carrierTexts");
        texts.set_carrier_texts("a", on).await.unwrap();
        assert!(bots
            .press_button("a", "a:7", "m1", &buttons[0].id)
            .await
            .is_err());
    }
    assert_eq!(
        setup
            .fake
            .asked::<wire::SendMessage>(Action::SendMessage)
            .len(),
        1
    );
    assert!(setup.fake.carried().is_empty());
}

#[tokio::test]
async fn a_business_card_shows_its_words_and_loads_nothing() {
    let fake = Fake::start().await;
    fake.have(with_ann("7"));
    let setup = Setup::paired(fake).await;
    let mut card = text("m1", "7", "2", 1000, "");
    let content = |title: &str, about: &str| {
        json!({
            "title": title,
            "description": about,
            "media": { "mediaUrl": "https://example.org/a.png", "mediaContentType": "image/png", "mediaFileSize": 9 },
        })
    };
    card.parts = vec![rich(
        1,
        &json!({ "message": { "generalPurposeCardCarousel": {
            "layout": { "cardWidth": "SMALL_WIDTH" },
            "content": [content("Shoes", "Red"), content("Hats", "Blue")],
        } } }),
    )];
    setup.fake.text(card);
    let shown = extras(&one(&setup, "m1", |_| true).await)
        .card
        .expect("a card");
    assert_eq!(shown.title, "Shoes");
    assert_eq!(shown.text, "Red\n\nHats\n\nBlue");
    assert!(shown.media.is_empty());
    let rows = setup.network.chat_previews("a").await.unwrap();
    assert_eq!(rows[0].text, "Shoes");
}
