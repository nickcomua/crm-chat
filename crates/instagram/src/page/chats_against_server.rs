//! What a chat has beyond its texts, against the stand-in for Instagram:
//! lines about it, its people, pins, mentions, forwards, typing and
//! stickers.

use crm_chat_core as core;
use serde_json::json;

use super::against_server::{accounts, logged_in, ready, root, row, until};
use super::{lock, Accounts};
use crate::fake::{chats, Instagram, ME};

/// An account with three chats, `1000` a group of Carol (`5000`), Dan
/// (`5001`) and this account.
async fn with_a_group() -> (std::path::PathBuf, Instagram, Accounts) {
    let (root, server) = (root(), Instagram::with_chats(3).await);
    server.group("1000", "Trip", &["5000", "5001"]);
    logged_in(&root);
    let accounts = accounts(&root, &server);
    accounts.restore().await.unwrap();
    ready(&accounts).await;
    accounts.updates("acc", true).await.unwrap();
    server.asked();
    server.calls();
    (root, server, accounts)
}

async fn over(root: std::path::PathBuf, accounts: Accounts) {
    accounts.close().await;
    std::fs::remove_dir_all(root).unwrap();
}

async fn people(accounts: &Accounts) -> Vec<String> {
    let live = accounts.live("acc").await.unwrap();
    let overview = lock(&live.overview);
    let chat = overview.chats.iter().find(|chat| chat.id == "1000");
    let members = &chat.unwrap().members;
    members.iter().map(|member| member.name.clone()).collect()
}

#[tokio::test(flavor = "multi_thread")]
async fn a_groups_changes_show_at_once_with_their_lines() {
    let (root, server, accounts) = with_a_group().await;
    assert_eq!(row(&accounts, "1000").await.unwrap().title, "Trip");
    assert_eq!(row(&accounts, "1000").await.unwrap().photo, None);

    let line = server.line("1000", "5000", "Carol named the group Alps.");
    server.tell(
        "SlideUQPPThreadName",
        "1000",
        json!({"thread_name": "Alps", "message": line}),
    );
    until("the name", async || {
        row(&accounts, "1000").await.unwrap().title == "Alps"
    })
    .await;
    let mut told = Vec::new();
    until("the line", async || {
        told.extend(accounts.updates("acc", true).await.unwrap());
        told.iter().any(|event| {
            matches!(event, core::LiveEvent::Message { message, .. }
                if message.text == "Carol named the group Alps." && message.service.is_some())
        })
    })
    .await;
    assert_eq!(row(&accounts, "1000").await.unwrap().by, None);

    let line = server.line("1000", "5000", "Carol changed the group photo.");
    server.tell(
        "SlideUQPPThreadImage",
        "1000",
        json!({"thread_image": {"uri": "https://cdn.example/g.jpg?sig=1"}, "message": line}),
    );
    until("the picture", async || {
        row(&accounts, "1000").await.unwrap().photo.is_some()
    })
    .await;
    let photos = accounts.chat_photos("acc", "acc:1000", None).await.unwrap();
    assert_eq!(photos.photos.len(), 1);

    let line = server.line("1000", "5000", "Carol added someone.");
    server.tell(
        "SlideUQPPParticipantsAddedToGroupThread",
        "1000",
        json!({"message": line, "thread": {"as_ig_direct_thread": {
            "users": [chats::user("5000"), chats::user("5001"), chats::user("5002")]}}}),
    );
    until("the new one", async || people(&accounts).await.len() == 3).await;
    server.tell(
        "SlideUQPPParticipantLeftGroupThread",
        "1000",
        json!({"left_participant_fbid": chats::interop("5001"), "message": null}),
    );
    until("who left", async || people(&accounts).await.len() == 2).await;
    assert!(!people(&accounts).await.contains(&"Dan".to_owned()));

    // The name taken away: it is called by its people.
    server.tell("SlideUQPPThreadName", "1000", json!({"thread_name": ""}));
    until("the names", async || {
        row(&accounts, "1000").await.unwrap().title == "Carol, someone"
    })
    .await;

    // This account's own settings, on another device.
    server.tell(
        "SlideUQPPChangeMuteSettings",
        "1000",
        json!({"is_muted_now": true}),
    );
    server.tell("SlideUQPPPinnedThread", "1000", json!({"is_pinned": true}));
    until("both", async || {
        let row = row(&accounts, "1000").await.unwrap();
        row.muted && row.pinned
    })
    .await;
    assert!(server.asked().is_empty(), "told live, not read again");
    over(root, accounts).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_line_among_the_messages_is_no_message_of_ones_own() {
    let (root, server, accounts) = with_a_group().await;
    server.line("1000", ME, "You added Dan.");
    let page = accounts.messages("acc", "acc:1000", None).await.unwrap();
    let line = page.last().unwrap();
    assert_eq!(line.text, "You added Dan.");
    assert!(line.service.is_some());
    let can = accounts
        .message_actions("acc", "acc:1000", &line.id)
        .await
        .unwrap();
    assert!(!can.can_delete_for_all && !can.can_edit);
    over(root, accounts).await;
}
