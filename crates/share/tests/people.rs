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
async fn contacts_are_matched_where_switched_on_and_suggest_one_person() {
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
    let suggestions = book["suggestions"].as_array().expect("suggestions");
    assert_eq!(suggestions.len(), 1);
    assert_eq!(suggestions[0]["reason"], "phone");
    assert_eq!(suggestions[0]["name"], "Bee");
    let members = suggestions[0]["members"].clone();
    let chats: Vec<&str> = members
        .as_array()
        .expect("members")
        .iter()
        .map(|m| m["chat"].as_str().unwrap_or_default())
        .collect();
    assert_eq!(chats, ["a:b", "w:b"]);

    // Joined: one person, no suggestion. Split: the suggestion is back.
    let book = hub.call("people_join", json!({ "members": members })).await;
    assert_eq!(book["people"].as_array().expect("people").len(), 1);
    assert_eq!(book["people"][0]["name"], "B");
    assert!(book["suggestions"]
        .as_array()
        .expect("suggestions")
        .is_empty());
    let person = book["people"][0]["id"].clone();
    let book = hub.call("people_split", json!({ "person": person })).await;
    assert!(book["people"].as_array().expect("people").is_empty());
    let key = book["suggestions"][0]["key"].clone();
    let book = hub.call("people_dismiss", json!({ "key": key })).await;
    assert!(book["suggestions"]
        .as_array()
        .expect("suggestions")
        .is_empty());

    // A new contact is matched at once where matching is on.
    let book = hub
        .call("people_import", json!({ "text": vcf(&[("Cee", C_PHONE)]) }))
        .await;
    assert_eq!(found(&book, "telegram"), ["user:b", "user:c"]);

    // Off: what that network said is forgotten. Kept in the file.
    hub.switch("whatsapp", "w", false).await;
    let book = hub.call("people_book", json!({})).await;
    assert!(found(&book, "whatsapp").is_empty());
    assert_eq!(
        book["matching"],
        json!([{ "network": "telegram", "account": "a" }])
    );
    assert_eq!(book["contacts"].as_array().expect("contacts").len(), 3);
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
