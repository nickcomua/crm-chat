//! Photos in notifications (`faces.rs`), on the mocks: what is kept shows with
//! the account closed, what is missing comes later.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use crm_chat_core::{Network as Name, Notice, NoticeGroup, Upload};
use crm_chat_mock_network::MockNetwork;
use crm_chat_network::{GroupAdmin, Network, ProfilePhotos};
use crm_chat_share::faces::{ahead, look, tell, FOLDER};
use crm_chat_share::own_chats::{alone, Told};
use serde_json::{json, Value};

struct Data(PathBuf);

impl Drop for Data {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn data(test: &str) -> Data {
    let folder = std::env::temp_dir().join(format!("crm-chat-faces-{test}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(&folder).expect("a folder");
    Data(folder)
}

fn told(account: &str, chat: &str, is_group: bool, senders: &[&str]) -> Told {
    let notices = senders.iter().zip(1..).map(|(sender, id)| Notice {
        id,
        date: id,
        sender: format!("Name of {sender}"),
        sender_id: (*sender).to_owned(),
        thread: None,
        text: "hello".to_owned(),
        label: false,
        silent: false,
    });
    alone(NoticeGroup {
        account: account.to_owned(),
        group: 1,
        chat_id: chat.to_owned(),
        title: "A chat".to_owned(),
        is_group,
        one: None,
        notices: notices.collect(),
    })
}

fn picture(words: &str) -> Upload {
    use base64::Engine;
    let data = base64::engine::general_purpose::STANDARD.encode(words);
    serde_json::from_value(json!({ "kind": "photo", "name": "p.jpg", "data": data }))
        .expect("an upload")
}

/// What the picture at a path of the JSON is.
fn face(value: &Value) -> Option<String> {
    let path = value["face"].as_str()?;
    Some(std::fs::read_to_string(path).expect("the file is there"))
}

fn one(data: &Path, told: &Told) -> Value {
    tell(data, "telegram", std::slice::from_ref(told)).remove(0)
}

async fn telegram(data: &Data) -> MockNetwork {
    let network = MockNetwork::new(data.0.join("mock"));
    network.restore().await.expect("restored");
    network
}

/// A group of A's with a photo.
async fn group(network: &MockNetwork, words: &str) -> String {
    let with = ["user:b".to_owned()];
    let made = network.create_group("a", "Garden", &with).await;
    let made = made.expect("a group").id;
    let photos = network.own_photos().expect("photos");
    let set = photos.add_chat_photo("a", &made, picture(words)).await;
    set.expect("set");
    made
}

#[tokio::test]
async fn a_photo_comes_after_the_notification_and_is_there_for_the_next() {
    let data = data("later");
    let network = telegram(&data).await;
    let chat = group(&network, "the garden").await;
    let on =
        |name: &str| (name == "telegram").then(|| Arc::new(network.clone()) as Arc<dyn Network>);
    let shown = told("a", &chat, true, &["user:b", ""]);

    let first = one(&data.0, &shown);
    assert_eq!(face(&first), None, "nothing is kept yet, and nobody waits");
    let changed = look(&data.0, "telegram", vec![shown.clone()], &on).await;
    assert_eq!(changed, std::slice::from_ref(&shown));
    assert_eq!(face(&one(&data.0, &shown)).as_deref(), Some("the garden"));

    // With the account closed it is there at once, and nothing changes.
    let closed = |_: &str| None;
    let again = look(&data.0, "telegram", vec![shown.clone()], &closed).await;
    assert_eq!(again, []);
    let next = one(&data.0, &shown);
    assert_eq!(face(&next).as_deref(), Some("the garden"));

    // The writers are told apart, but not by what the network calls them.
    let who = next["notices"][0]["who"].as_str().expect("a writer");
    assert!(!who.contains("user:b"));
    assert_eq!(next["notices"][1].get("who"), None, "nobody was said");
}

#[tokio::test]
async fn a_member_of_a_group_has_the_photo_of_the_chat_with_them() {
    let data = data("member");
    let network = telegram(&data).await;
    let chat = group(&network, "the garden").await;
    let on =
        |name: &str| (name == "telegram").then(|| Arc::new(network.clone()) as Arc<dyn Network>);
    let rows = network.chat_previews("a").await.expect("rows");
    let theirs = rows
        .iter()
        .find(|row| row.id == "a:b")
        .and_then(|row| row.photo);
    let theirs = network.file_path("a", theirs.expect("B has a photo")).await;
    let theirs = std::fs::read(theirs.expect("a file")).expect("read");

    let shown = told("a", &chat, true, &["user:b", "user:nobody"]);
    look(&data.0, "telegram", vec![shown.clone()], &on).await;
    let next = one(&data.0, &shown);
    assert_eq!(
        face(&next).as_deref(),
        Some("the garden"),
        "the group's own"
    );
    let path = next["notices"][0]["face"].as_str().expect("B's");
    assert_eq!(std::fs::read(path).expect("read"), theirs);
    assert_eq!(next["notices"][1].get("face"), None);
}

#[tokio::test]
async fn the_photo_chosen_for_a_contact_stands_for_them_on_every_account() {
    let data = data("chosen");
    let network = telegram(&data).await;
    let other = MockNetwork::beside(data.0.join("other"), Name::WhatsApp, "w");
    other.restore().await.expect("restored");
    // The chat whose photo was chosen is on the other network; a group's
    // stands in for one, as its photo is known here.
    let chosen = other.create_group("w", "Bob", &[]).await.expect("made").id;
    let photos = other.own_photos().expect("photos");
    let set = photos.add_chat_photo("w", &chosen, picture("chosen")).await;
    set.expect("set");
    let people = json!({ "people": [{
        "id": "p1", "name": "Bob", "photo": format!("whatsapp/w/c:{chosen}"),
        "members": [
            { "network": "telegram", "account": "a", "chat": "a:b", "user": "b", "name": "B" },
            { "network": "whatsapp", "account": "w", "chat": chosen, "name": "B" },
        ],
    }]});
    std::fs::write(data.0.join(".people.json"), people.to_string()).expect("written");
    let on = |name: &str| match name {
        "telegram" => Some(Arc::new(network.clone()) as Arc<dyn Network>),
        "whatsapp" => Some(Arc::new(other.clone()) as Arc<dyn Network>),
        _ => None,
    };
    let garden = group(&network, "the garden").await;
    let alone = told("a", "a:b", false, &["user:b"]);
    let among = told("a", &garden, true, &["user:b"]);
    look(&data.0, "telegram", vec![alone.clone(), among.clone()], &on).await;
    assert_eq!(face(&one(&data.0, &alone)).as_deref(), Some("chosen"));
    let among = one(&data.0, &among);
    assert_eq!(face(&among).as_deref(), Some("the garden"));
    assert_eq!(face(&among["notices"][0]).as_deref(), Some("chosen"));
}

#[tokio::test]
async fn photos_are_kept_ahead_and_go_with_their_account() {
    let data = data("ahead");
    let network = telegram(&data).await;
    let chat = group(&network, "the garden").await;
    let on =
        |name: &str| (name == "telegram").then(|| Arc::new(network.clone()) as Arc<dyn Network>);
    let accounts = [("telegram".to_owned(), "a".to_owned())];
    network
        .send_message("a", &chat, "hello", None, &Default::default())
        .await
        .expect("sent");
    ahead(&data.0, &accounts, &on).await;
    let shown = told("a", &chat, true, &["user:b"]);
    assert_eq!(face(&one(&data.0, &shown)).as_deref(), Some("the garden"));
    // No name and no chat's id is in a file's name.
    let folder = data.0.join(FOLDER).join("telegram");
    for account in std::fs::read_dir(&folder).expect("a folder").flatten() {
        assert_ne!(account.file_name(), "a");
    }
    ahead(&data.0, &[], &on).await;
    assert_eq!(face(&one(&data.0, &shown)), None);
}

#[tokio::test]
async fn a_photo_taken_down_is_forgotten() {
    let data = data("gone");
    let network = telegram(&data).await;
    let chat = group(&network, "the garden").await;
    let on =
        |name: &str| (name == "telegram").then(|| Arc::new(network.clone()) as Arc<dyn Network>);
    let shown = told("a", &chat, true, &[""]);
    look(&data.0, "telegram", vec![shown.clone()], &on).await;
    let path = one(&data.0, &shown)["face"].as_str().map(PathBuf::from);
    let photos = network.own_photos().expect("photos");
    let page = network.chat_photos("a", &chat, None).await.expect("photos");
    let taken = photos.delete_chat_photo("a", &chat, &page.photos[0].id);
    taken.await.expect("deleted");
    // Looked at a while ago.
    let old = std::time::SystemTime::now() - std::time::Duration::from_secs(3600);
    let file = std::fs::File::options()
        .append(true)
        .open(path.expect("kept"));
    file.and_then(|file| file.set_modified(old)).expect("older");
    let changed = look(&data.0, "telegram", vec![shown.clone()], &on).await;
    assert_eq!(changed.len(), 1);
    assert_eq!(face(&one(&data.0, &shown)), None);
}
