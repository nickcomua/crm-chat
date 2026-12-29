//! The person's contacts and joined people through the shells' `across`
//! commands, on two mocks: one as Telegram (account `a`), one as WhatsApp
//! (account `w`). B's number is on both.

use std::path::PathBuf;
use std::sync::Arc;

use crm_chat_core::{Network as Name, Presence};
use crm_chat_mock_network::{MockNetwork, B_PHONE, C_PHONE};
use crm_chat_network::peer::{Conversation, Peer};
use crm_chat_network::{Error, Network, Result};
use crm_chat_share::ghost::Rules;
use crm_chat_share::{run, Hub};
use serde_json::{json, Value};

struct Two {
    telegram: MockNetwork,
    whatsapp: MockNetwork,
    folder: PathBuf,
}

impl Hub for Two {
    fn network(&self, name: &str) -> Result<Arc<dyn Network>> {
        for network in [&self.telegram, &self.whatsapp] {
            if network.network().as_str() == name {
                return Ok(Arc::new(network.clone()));
            }
        }
        Err(Error::unsupported(name))
    }

    fn stickers(&self) -> Result<PathBuf> {
        Ok(self.folder.join("stickers"))
    }
}

impl Drop for Two {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.folder);
    }
}

async fn two(test: &str) -> Two {
    let folder =
        std::env::temp_dir().join(format!("crm-chat-people-{test}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    let hub = Two {
        telegram: MockNetwork::new(folder.join("telegram")),
        whatsapp: MockNetwork::beside(folder.join("whatsapp"), Name::WhatsApp, "w"),
        folder,
    };
    for network in [&hub.telegram, &hub.whatsapp] {
        network.restore().await.expect("restored");
    }
    hub
}

impl Two {
    async fn call(&self, command: &str, args: Value) -> Value {
        run(self, command, args, 1_000).await.expect(command)
    }

    async fn switch(&self, network: &str, account: &str, on: bool) -> Value {
        self.call(
            "people_matching",
            json!({ "network": network, "account": account, "on": on }),
        )
        .await
    }
}

fn vcf(cards: &[(&str, &str)]) -> String {
    cards
        .iter()
        .map(|(name, phone)| {
            format!("BEGIN:VCARD\r\nVERSION:3.0\r\nFN:{name}\r\nTEL:{phone}\r\nEND:VCARD\r\n")
        })
        .collect()
}

fn found(book: &Value, network: &str) -> Vec<String> {
    book["matches"]
        .as_array()
        .expect("matches")
        .iter()
        .filter(|m| m["network"] == network)
        .flat_map(|m| m["found"].as_array().cloned().unwrap_or_default())
        .map(|m| m["person"]["user"].as_str().unwrap_or_default().to_owned())
        .collect()
}

#[tokio::test]
async fn contacts_are_matched_where_switched_on_and_are_one_person() {
    let hub = two("match").await;
    let book = hub
        .call(
            "people_import",
            json!({ "text": vcf(&[("Bee", B_PHONE), ("Nobody", "+1 555 0199")]) }),
        )
        .await;
    assert_eq!(book["added"], 2);
    assert_eq!(book["contacts"].as_array().expect("contacts").len(), 2);
    // Nothing is asked of a network the person did not switch on.
    assert!(book["matches"].as_array().expect("matches").is_empty());

    hub.switch("telegram", "a", true).await;
    let book = hub.switch("whatsapp", "w", true).await;
    assert_eq!(found(&book, "telegram"), ["user:b"]);
    assert_eq!(found(&book, "whatsapp"), ["user:b"]);
    // The same number: one person by itself, by the contact's name.
    let people = book["people"].as_array().expect("people");
    assert_eq!(people.len(), 1);
    assert_eq!(people[0]["name"], "Bee");
    assert_eq!(people[0]["cards"].as_array().expect("cards").len(), 1);
    let members = people[0]["members"].as_array().expect("members");
    let chats: Vec<&str> = members
        .iter()
        .map(|m| m["chat"].as_str().unwrap_or_default())
        .collect();
    assert_eq!(chats, ["a:b", "w:b"]);
    assert_eq!(members[1]["by"], "phone");

    // One off: it stays off. Taken back: one person again.
    let person = people[0]["id"].clone();
    let off = json!({ "person": person, "off": members[1] });
    let book = hub.call("people_split", off).await;
    assert_eq!(
        book["people"][0]["members"].as_array().map(Vec::len),
        Some(1)
    );
    assert_eq!(book["undo"], true);
    let book = hub.call("people_book", json!({})).await;
    assert_eq!(
        book["people"][0]["members"].as_array().map(Vec::len),
        Some(1)
    );
    let book = hub.call("people_undo", json!({})).await;
    assert_eq!(
        book["people"][0]["members"].as_array().map(Vec::len),
        Some(2)
    );
    assert_eq!(book["undo"], false);

    // A new contact is matched at once where matching is on.
    let book = hub
        .call("people_import", json!({ "text": vcf(&[("Cee", C_PHONE)]) }))
        .await;
    assert_eq!(found(&book, "telegram"), ["user:b", "user:c"]);

    // Off: what that network said is forgotten. Kept in the file.
    hub.switch("whatsapp", "w", false).await;
    let book = hub.call("people_book", json!({})).await;
    assert!(found(&book, "whatsapp").is_empty());
    let left = serde_json::to_string(&book["people"]).expect("people");
    assert!(left.contains("a:b") && !left.contains("w:b"));
    assert_eq!(
        book["matching"],
        json!([{ "network": "telegram", "account": "a" }])
    );
    assert_eq!(book["contacts"].as_array().expect("contacts").len(), 3);
}

#[tokio::test]
async fn a_contact_is_made_changed_written_to_the_phone_and_deleted() {
    let hub = two("change").await;
    let chat = json!({ "network": "telegram", "account": "a", "chat": "a:c", "name": "C" });
    let chats = json!([chat]);
    let with = |mut args: Value| {
        args["chats"] = chats.clone();
        args
    };
    let new = json!({
        "name": " Cee Example ",
        "phones": [{ "to": "+1 555 0133" }],
        "whom": [{ "member": chat }],
    });
    let book = hub.call("people_add", with(new)).await;
    let person = &book["people"][0];
    assert_eq!(book["person"], person["id"]);
    assert_eq!(person["name"], "Cee Example");
    assert_eq!(person["members"][0]["chat"], "a:c");

    // The phone has it now, by its own key.
    let who = json!({ "person": person["id"] });
    let card = json!({ "name": "Cee Example", "phones": ["+1 555 0133"], "key": "k1" });
    let saved = json!({ "who": who, "cards": [card] });
    let book = hub.call("people_saved", with(saved)).await;
    assert_eq!(book["contacts"][0]["source"], "phone");
    assert_eq!(book["people"][0]["cards"][0], book["contacts"][0]["id"]);

    let note = json!({ "who": who, "note": "from the choir" });
    let book = hub.call("people_change", with(note)).await;
    assert_eq!(book["people"][0]["note"], "from the choir");
    assert_eq!(book["people"][0]["name"], "Cee Example");

    let file = hub.call("people_export", with(json!({}))).await["file"].clone();
    assert!(file.as_str().expect("text").contains("from the choir"));

    let gone = json!({ "who": who, "phone": true });
    let book = hub.call("people_delete", with(gone)).await;
    assert!(book["people"].as_array().expect("people").is_empty());
    assert!(book["contacts"].as_array().expect("contacts").is_empty());
    let book = hub
        .call("people_import", with(json!({ "text": file })))
        .await;
    assert_eq!(book["added"], 1);
    assert_eq!(book["people"][0]["note"], "from the choir");
}

#[tokio::test]
async fn phone_contacts_are_replaced_and_files_are_forgotten_apart() {
    let hub = two("phone").await;
    hub.call(
        "people_import",
        json!({ "text": vcf(&[("From a file", "+1 555 0150")]) }),
    )
    .await;
    let cards = |names: &[&str]| -> Value {
        names
            .iter()
            .enumerate()
            .map(|(i, name)| json!({ "name": name, "phones": [format!("+1 555 016{i}")] }))
            .collect()
    };
    hub.call("people_phone", json!({ "cards": cards(&["One", "Two"]) }))
        .await;
    let book = hub
        .call("people_phone", json!({ "cards": cards(&["One"]) }))
        .await;
    let names: Vec<&str> = book["contacts"]
        .as_array()
        .expect("contacts")
        .iter()
        .map(|c| c["name"].as_str().unwrap_or_default())
        .collect();
    assert_eq!(names, ["From a file", "One"]);
    let book = hub
        .call("people_forget", json!({ "source": "phone" }))
        .await;
    assert_eq!(book["contacts"].as_array().expect("contacts").len(), 1);
    let book = hub.call("people_forget", json!({})).await;
    assert!(book["contacts"].as_array().expect("contacts").is_empty());
}

#[tokio::test]
async fn an_accounts_phone_hands_over_its_contacts_and_takes_them_along() {
    let folder = std::env::temp_dir().join(format!("crm-chat-people-book-{}", std::process::id()));
    let hub = Two {
        telegram: MockNetwork::new(folder.join("telegram")),
        whatsapp: MockNetwork::beside(folder.join("google"), Name::GoogleMessages, "g"),
        folder,
    };
    for network in [&hub.telegram, &hub.whatsapp] {
        network.restore().await.expect("restored");
    }
    hub.switch("telegram", "a", true).await;
    let phone = |cards: Value| {
        let cards = serde_json::from_value(cards).expect("contacts");
        hub.whatsapp.put_phone_book(cards)
    };
    let book = |on: bool| {
        let place = json!({ "network": "googlemessages", "account": "g", "on": on });
        hub.call("people_account", place)
    };
    let names = |book: &Value| -> Vec<String> {
        let kept = book["contacts"].as_array().expect("contacts").iter();
        kept.map(|c| c["name"].as_str().unwrap_or_default().to_owned())
            .collect()
    };
    phone(json!([
        { "name": "Bee", "phones": [B_PHONE] },
        { "name": "Nobody", "phones": ["+1 555 0199"] },
    ]))
    .expect("put in");
    let first = book(true).await;
    assert_eq!(names(&first), ["Bee", "Nobody"]);
    assert_eq!(first["contacts"][0]["source"], "account");
    assert_eq!(first["contacts"][0]["account"], "g");
    // The other network was asked for them, and it is one person on both.
    assert_eq!(found(&first, "telegram"), ["user:b"]);
    let bee = &first["people"][0];
    assert_eq!(bee["name"], "Bee");
    assert_eq!(bee["members"].as_array().expect("members").len(), 2);

    // Renamed and deleted on the phone.
    phone(json!([{ "name": "Bee Two", "phones": [B_PHONE] }])).expect("changed");
    assert_eq!(names(&book(true).await), ["Bee Two"]);
    // The contacts of a file are no concern of its.
    let file = json!({ "text": vcf(&[("From a file", "+1 555 0150")]) });
    hub.call("people_import", file).await;
    let off = book(false).await;
    assert_eq!(names(&off), ["From a file"]);
    assert!(off["books"].as_array().is_none_or(Vec::is_empty));
    assert!(found(&off, "googlemessages").is_empty());
}

#[tokio::test]
async fn a_file_without_contacts_is_refused_and_a_network_that_cannot_says_so() {
    let hub = two("refused").await;
    let error = run(&hub, "people_import", json!({ "text": "hello" }), 0)
        .await
        .expect_err("no contacts");
    assert_eq!(error.to_string(), "No contacts were found in this file.");
    hub.call("people_import", json!({ "text": vcf(&[("Bee", B_PHONE)]) }))
        .await;
    let book = hub.switch("discord", "d", true).await;
    assert!(!book["matches"][0]["error"]
        .as_str()
        .unwrap_or_default()
        .is_empty());
}

#[tokio::test]
async fn ghost_mode_everywhere_hides_every_account_and_its_rules_are_kept() {
    let hub = two("ghost").await;
    let online = async |network: &MockNetwork| {
        let view = network.peer_b().view(&Conversation::Direct).await;
        view.expect("B's view").presence == Some(Presence::Online)
    };
    let told = |everywhere: bool| {
        json!({
            "everywhere": everywhere,
            "on": ["w:7"],
            "off": ["a:1"],
            "accounts": [
                { "network": "telegram", "account": "a" },
                { "network": "whatsapp", "account": "w" },
                // One this shell does not have is passed over.
                { "network": "discord", "account": "d" },
            ],
        })
    };
    assert!(online(&hub.telegram).await && online(&hub.whatsapp).await);
    hub.call("ghost_rules", told(true)).await;
    assert!(!online(&hub.telegram).await && !online(&hub.whatsapp).await);
    let rules = Rules::read(&hub.ghost().expect("file"));
    assert!(rules.hold("a:2") && !rules.hold("a:1") && rules.hold("w:7"));
    hub.call("ghost_rules", told(false)).await;
    assert!(online(&hub.telegram).await && online(&hub.whatsapp).await);
    let rules = Rules::read(&hub.ghost().expect("file"));
    assert!(!rules.hold("a:2") && rules.hold("w:7"));
}

#[tokio::test(flavor = "multi_thread")]
async fn changes_at_the_same_time_are_all_kept_and_a_failed_one_changes_nothing() {
    let hub = std::sync::Arc::new(two("together").await);
    let mut changes = tokio::task::JoinSet::new();
    for at in 0..12 {
        let hub = std::sync::Arc::clone(&hub);
        changes.spawn(async move {
            let text = vcf(&[(&format!("Person {at}"), &format!("+1 555 01{at:02}"))]);
            hub.call("people_import", json!({ "text": text })).await;
        });
    }
    changes.join_all().await;
    let kept = hub.call("people_book", json!({})).await;
    assert_eq!(kept["contacts"].as_array().expect("contacts").len(), 12);

    let path = hub.people().expect("a file");
    let name = path.file_name().expect("a name").to_str().expect("text");
    let taken = path.with_file_name(format!("{name}.{}.tmp", std::process::id()));
    std::fs::create_dir(&taken).expect("made");
    let one = json!({ "text": vcf(&[("Bee", B_PHONE)]) });
    assert!(run(&*hub, "people_import", one, 0).await.is_err());
    let after = hub.call("people_book", json!({})).await;
    assert_eq!(after["contacts"], kept["contacts"]);
}
