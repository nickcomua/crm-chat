//! What a chat has beyond its texts, against the stand-in for Instagram:
//! lines about it, its people, pins, mentions, forwards, typing and
//! stickers.

use crm_chat_core as core;
use serde_json::json;

use super::against_server::{accounts, logged_in, ready, root, row, until};
use super::{lock, Accounts};
use crate::api::stickers;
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

async fn pinned(accounts: &Accounts) -> Vec<String> {
    let pinned = accounts.pinned_messages("acc", "acc:1000").await.unwrap();
    assert!(pinned.iter().all(|message| message.pinned));
    pinned.into_iter().map(|message| message.text).collect()
}

#[tokio::test(flavor = "multi_thread")]
async fn up_to_three_messages_are_pinned_and_the_oldest_makes_room() {
    let (root, server, accounts) = with_a_group().await;
    for text in ["one", "two", "three", "four"] {
        server.say("1000", text, false);
    }
    let page = accounts.messages("acc", "acc:1000", None).await.unwrap();
    let id = |text: &str| {
        let message = page.iter().find(|message| message.text == text);
        message.unwrap().id.clone()
    };
    server.asked();
    assert!(pinned(&accounts).await.is_empty());
    assert!(
        server.asked().is_empty(),
        "the chat's page brought its pins"
    );

    for text in ["one", "two", "three"] {
        let message = id(text);
        let pin = accounts.set_message_pinned("acc", "acc:1000", &message, true);
        pin.await.unwrap();
    }
    assert_eq!(pinned(&accounts).await, ["three", "two", "one"]);
    accounts
        .set_message_pinned("acc", "acc:1000", &id("four"), true)
        .await
        .unwrap();
    assert_eq!(pinned(&accounts).await, ["four", "three", "two"]);
    let calls = server.calls();
    let replaced: Vec<bool> = calls
        .iter()
        .map(|(_, asked)| asked["should_replace_oldest_pin"] == true)
        .collect();
    assert_eq!(replaced, [false, false, false, true]);

    accounts
        .set_message_pinned("acc", "acc:1000", &id("three"), false)
        .await
        .unwrap();
    assert_eq!(pinned(&accounts).await, ["four", "two"]);

    // By somebody else, live; read again, the thread says the same.
    server.tell(
        "SlideUQPPPinUnpinMessage",
        "1000",
        json!({"pinned_messages": [id("one")], "unpinned_messages": [id("two")]}),
    );
    until("their pin", async || {
        pinned(&accounts).await == ["one", "four"]
    })
    .await;
    let told = accounts.updates("acc", true).await.unwrap();
    assert!(told.iter().any(|event| matches!(event,
        core::LiveEvent::Pinned { message_id, pinned: true, .. } if *message_id == id("one"))));
    let page = accounts.messages("acc", "acc:1000", None).await.unwrap();
    let marked = page.iter().filter(|message| message.pinned);
    let marked: Vec<_> = marked.map(|message| message.text.as_str()).collect();
    assert_eq!(marked, ["two", "four"], "as the stand-in keeps them");
    over(root, accounts).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn someone_is_blocked_and_unblocked() {
    use core::{PersonAction as Do, Relation};
    let (root, server, accounts) = with_a_group().await;
    let blocked = accounts.relate("acc", "5000", Do::Block).await.unwrap();
    assert_eq!(blocked.relation, Relation::Blocked);
    assert_eq!(blocked.actions, [Do::Unblock]);
    let (name, asked) = server.calls().remove(0);
    assert_eq!(name, crate::api::BLOCK.name);
    assert_eq!(
        asked,
        json!({"target_user_id": "5000", "surface": null, "is_auto_block_enabled": false})
    );
    let person = accounts.relate("acc", "5000", Do::Unblock).await.unwrap();
    assert_eq!(person.relation, Relation::None);
    let (name, asked) = server.calls().remove(0);
    assert_eq!(name, crate::api::UNBLOCK.name);
    assert_eq!(asked, json!({"target_user_id": "5000"}));
    over(root, accounts).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_text_and_a_photo_are_sent_on_marked_and_a_sticker_is_not() {
    let (root, server, accounts) = with_a_group().await;
    // Two photos in one message: the website sends no such message on.
    let mut two = chats::photo("70");
    let other = two["content"]["attachments"][0].clone();
    let photos = two["content"]["attachments"].as_array_mut();
    photos.unwrap().push(other);
    server.message("1000", "5000", two);
    server.say("1000", "pass it on", false);
    server.message("1000", "5000", chats::photo("77"));
    server.message(
        "1000",
        "5000",
        json!({"text_body": null, "content": {"__typename": "SlideMessageStoreStickerContent",
            "preview_url": "https://cdn.example/s.webp?sig=1"}}),
    );
    let page = accounts.messages("acc", "acc:1000", None).await.unwrap();
    let ids: Vec<String> = page.iter().rev().map(|m| m.id.clone()).collect();
    let [sticker, photo, text, of_two, ..] = &ids[..] else {
        panic!("four messages");
    };
    for (message, itself) in [
        (sticker, false),
        (photo, true),
        (text, true),
        (of_two, false),
    ] {
        let said = accounts.forwards_itself("acc", "acc:1000", message).await;
        assert_eq!(said, Ok(itself), "{message}");
    }
    server.calls();
    let sent = accounts
        .forward_messages(
            "acc",
            "acc:1000",
            &[text.clone(), photo.clone()],
            "acc:1001",
        )
        .await
        .unwrap();
    assert_eq!(sent.len(), 2);
    assert!(sent.iter().all(|message| message.forward.is_some()));
    assert_eq!(sent[0].text, "pass it on");
    assert!(sent[1].media.is_some(), "with its file");
    let calls = server.calls();
    assert_eq!(calls.len(), 2);
    for (_, asked) in &calls {
        assert_eq!(asked["forwarded_from_thread_id"], "legacy-1000");
        assert_eq!(asked["is_forwarded_from_own_message"], false);
    }
    assert_eq!(calls[1].0, crate::api::chats::FORWARD_MEDIA.name);
    assert_eq!(calls[1].1["attachment_fbid"], "77");
    assert_eq!(calls[1].1["forwarded_from_thread_item_id"], photo.as_str());
    let there = accounts.messages("acc", "acc:1001", None).await.unwrap();
    let marked = there.iter().filter(|message| message.forward.is_some());
    assert_eq!(marked.count(), 2);
    // What is written here is not marked.
    let own = accounts.send_message("acc", "acc:1001", "mine", None).await;
    assert!(own.unwrap().forward.is_none());
    over(root, accounts).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn members_are_named_and_a_message_naming_this_account_is_counted() {
    let (root, server, accounts) = with_a_group().await;
    let suggested = accounts.mentionable("acc", "acc:1000", "da").await.unwrap();
    assert_eq!(suggested.len(), 1);
    assert_eq!(suggested[0].insert, "@dan_test");
    let nobody = accounts.mentionable("acc", "acc:1001", "").await.unwrap();
    assert!(nobody.is_empty(), "not in a chat of two");

    let sent = accounts
        .send_message("acc", "acc:1000", "ask @dan_test, or @nobody", None)
        .await
        .unwrap();
    let named = core::EntityKind::MentionName {
        user_id: "5001".into(),
    };
    assert_eq!(sent.entities.len(), 1);
    assert_eq!(sent.entities[0].kind, named);
    let calls = server.calls();
    assert_eq!(calls.len(), 1, "their id came with the list");
    assert_eq!(
        calls[0].1["mentions"],
        json!([{"offset": 4, "length": 9, "fbid": chats::interop("5001")}])
    );
    assert_eq!(
        calls[0].1["mentioned_user_ids"],
        json!([chats::interop("5001")])
    );
    let page = accounts.messages("acc", "acc:1000", None).await.unwrap();
    assert_eq!(page.last().unwrap().entities[0].kind, named);

    // One naming this account, one that does not, one naming everybody.
    let names = [
        json!([{"offset": 0, "length": 4, "profile_range_type": "PROFILE",
            "user_fbid": chats::interop(ME)}]),
        json!([]),
        json!([{"offset": 0, "length": 9, "profile_range_type": "THREAD", "user_fbid": "1000"}]),
    ];
    for mentions in names {
        let more = json!({"text_body": "@ann @everyone", "mentions": mentions});
        let message = server.message("1000", "5000", more);
        server.tell("SlideUQPPNewMessage", "1000", json!({"message": message}));
    }
    until("all three", async || {
        row(&accounts, "1000").await.unwrap().unread == 3
    })
    .await;
    assert_eq!(row(&accounts, "1000").await.unwrap().mentions, 2);
    server.read("1000");
    until("read", async || {
        row(&accounts, "1000").await.unwrap().unread == 0
    })
    .await;
    assert_eq!(row(&accounts, "1000").await.unwrap().mentions, 0);
    over(root, accounts).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn typing_shows_both_ways_and_ends_with_the_message() {
    let (root, server, accounts) = with_a_group().await;
    until("somebody listens", async || {
        server.types("1000", "5000", true)
    })
    .await;
    let mut told = Vec::new();
    let activity = |events: &[core::LiveEvent], action: core::Activity| {
        events.iter().any(|event| {
            matches!(event, core::LiveEvent::Activity(of) if of.action == action
                && of.chat_id == "acc:1000" && of.sender_id == "5000" && of.name == "Carol")
        })
    };
    until("Carol types", async || {
        told.extend(accounts.updates("acc", true).await.unwrap());
        activity(&told, core::Activity::Typing)
    })
    .await;
    assert!(!activity(&told, core::Activity::Cancel));
    // Her message ends it, though nothing said that she stopped.
    let message = server.message("1000", "5000", json!({"text_body": "here"}));
    server.tell("SlideUQPPNewMessage", "1000", json!({"message": message}));
    until("it ends", async || {
        told.extend(accounts.updates("acc", true).await.unwrap());
        activity(&told, core::Activity::Cancel)
    })
    .await;
    // Her typing that is heard only now is of the message that is here: not
    // shown. Another's is.
    told.clear();
    server.types("1000", "5000", true);
    server.types("1000", "5001", true);
    until("another types", async || {
        told.extend(accounts.updates("acc", true).await.unwrap());
        told.iter().any(|event| {
            matches!(event, core::LiveEvent::Activity(of) if of.sender_id == "5001"
                && of.action == core::Activity::Typing)
        })
    })
    .await;
    assert!(!activity(&told, core::Activity::Typing));
    // This account's own, from another device, is not shown.
    server.types("1000", ME, true);

    // Stopped before anything was told: nothing is.
    accounts
        .chat_action("acc", "acc:1000", false)
        .await
        .unwrap();
    for typing in [true, true, false] {
        let told = accounts.chat_action("acc", "acc:1000", typing);
        told.await.unwrap();
    }
    let mut typed = Vec::new();
    until("all told", async || {
        typed.extend(server.typed());
        typed.len() == 3
    })
    .await;
    let status: Vec<i64> = typed
        .iter()
        .map(|told| told["activity_status"].as_i64().unwrap())
        .collect();
    assert_eq!(status, [1, 1, 0]);
    assert!(typed.iter().all(|told| told["thread_id"] == "legacy-1000"));
    let events = accounts.updates("acc", true).await.unwrap();
    assert!(!events.iter().any(|event| matches!(event,
        core::LiveEvent::Activity(of) if of.sender_id == ME)));
    over(root, accounts).await;
}

/// `1001` is a private chat with `51001`, whom messages know as `71001`.
#[tokio::test(flavor = "multi_thread")]
async fn who_is_active_shows_and_this_account_only_when_it_is() {
    let (root, server, accounts) = with_a_group().await;
    let chat = "acc:1001";
    let known = async || accounts.presence("acc", chat).await.unwrap();
    // Nobody asked: nothing was opened, nor asked about.
    accounts.set_online("acc", false).await.unwrap();
    assert_eq!(server.activity(), Vec::<serde_json::Value>::new());
    assert!(server.calls().is_empty());
    assert_eq!(known().await, core::Presence::Hidden);
    let mut asked = Vec::new();
    until("the person is asked for", async || {
        asked.extend(server.activity());
        asked.len() == 2
    })
    .await;
    // As one looks on unseen: nothing of this account is told.
    assert_eq!(asked[0]["presenceReportingRequest"], json!(null));
    assert_eq!(asked[0]["appFamily"], 3);
    let watched = &asked[1]["payload"]["additionalContacts"]["additionalContacts"];
    assert_eq!(watched, &json!(["71001"]));

    server.is_active(&[("71001", true, 0), ("9", true, 0)], true);
    until("they are active", async || {
        known().await == core::Presence::Online
    })
    .await;
    let events = accounts.updates("acc", true).await.unwrap();
    let told = |events: &[core::LiveEvent], wanted: core::Presence| {
        events.iter().any(|event| {
            matches!(event, core::LiveEvent::Status { chat_id, status }
                if chat_id == chat && *status == wanted)
        })
    };
    assert!(told(&events, core::Presence::Online));
    server.is_active(&[("71001", false, 1_797_000_000)], false);
    let gone = core::Presence::Offline {
        was_online: 1_797_000_000,
    };
    until("they went", async || known().await == gone).await;
    assert_eq!(
        accounts.presence("acc", "acc:1000").await.unwrap(),
        core::Presence::Hidden,
        "a group has none"
    );

    // The person comes to the app: another stream, which says so.
    accounts.set_online("acc", true).await.unwrap();
    let mut said = Vec::new();
    let availability = |said: &[serde_json::Value]| {
        let changes = said.iter().map(|asked| {
            let change = &asked["payload"]["presenceReportingAmendment"];
            change["reportingArguments"]["availability"].as_i64()
        });
        changes.flatten().collect::<Vec<i64>>()
    };
    until("it shows as active", async || {
        said.extend(server.activity());
        availability(&said) == [1]
    })
    .await;
    assert_eq!(said[0]["presenceReportingRequest"]["availability"], 2);
    accounts.set_online("acc", false).await.unwrap();
    until("it shows as gone", async || {
        said.extend(server.activity());
        availability(&said) == [1, 2]
    })
    .await;
    over(root, accounts).await;
}

/// Of people outside one's own list Instagram tells only when asked.
#[tokio::test(flavor = "multi_thread")]
async fn opening_a_chat_asks_for_its_person_again_but_not_at_once() {
    let (root, server, accounts) = with_a_group().await;
    let open = async || accounts.presence("acc", "acc:1001").await.unwrap();
    open().await;
    let mut asked = Vec::new();
    until("the person is asked for", async || {
        asked.extend(server.activity());
        asked.len() == 2
    })
    .await;
    let live = accounts.live("acc").await.unwrap();
    let quiet = std::time::Duration::from_millis(300);
    // Asked for a moment ago, however often the chat is opened.
    for ago in [0, 25] {
        live.asked_ago(std::time::Duration::from_secs(ago));
        open().await;
        open().await;
        tokio::time::sleep(quiet).await;
        assert_eq!(server.activity(), [json!(null); 0]);
    }
    live.asked_ago(std::time::Duration::from_secs(31));
    open().await;
    open().await;
    tokio::time::sleep(quiet).await;
    assert_eq!(server.activity(), [asked[1].clone()], "once");
    over(root, accounts).await;
}

/// A socket that is only dropped leaves the account active on Instagram for
/// minutes.
#[tokio::test(flavor = "multi_thread")]
async fn an_account_that_is_closed_says_first_that_it_goes() {
    let (root, server, accounts) = with_a_group().await;
    accounts.set_online("acc", true).await.unwrap();
    let mut said = Vec::new();
    until("it shows as active", async || {
        said.extend(server.activity());
        said.len() == 2
    })
    .await;
    accounts.close().await;
    let [gone] = server.activity().try_into().unwrap();
    let gone = &gone["payload"]["presenceReportingAmendment"]["reportingArguments"];
    assert_eq!(gone["availability"], 2);
    assert_eq!(gone["foregrounded"], false);

    // One that did not show as active has nothing to say, nor to wait for.
    accounts.restore().await.unwrap();
    ready(&accounts).await;
    accounts.presence("acc", "acc:1001").await.unwrap();
    until("the person is asked for", async || {
        !server.activity().is_empty()
    })
    .await;
    server.activity();
    let since = std::time::Instant::now();
    over(root, accounts).await;
    assert!(since.elapsed() < std::time::Duration::from_secs(1));
    let said = server.activity();
    let reports = |said: &serde_json::Value| said.to_string().contains("presenceReporting");
    assert!(!said.iter().any(reports), "{said:?}");
}

/// The list an earlier version kept has no `interop` ids, and what changes
/// since brings none: nobody was asked for in its chats.
#[tokio::test(flavor = "multi_thread")]
async fn who_is_active_is_told_in_a_list_an_earlier_version_kept() {
    let (root, server, before) = with_a_group().await;
    before.close().await;
    let file = root.join("acc/overview.json");
    let kept = std::fs::read_to_string(&file).unwrap();
    let mut list: serde_json::Value = serde_json::from_str(&kept).unwrap();
    let mut without = 0;
    for chat in list["chats"].as_array_mut().unwrap() {
        for member in chat["members"].as_array_mut().unwrap() {
            without += usize::from(member.as_object_mut().unwrap().remove("interop").is_some());
        }
    }
    assert!(without > 0, "the list had the ids");
    std::fs::write(&file, list.to_string()).unwrap();

    let accounts = accounts(&root, &server);
    accounts.restore().await.unwrap();
    ready(&accounts).await;
    server.activity();
    let live = accounts.live("acc").await.unwrap();
    assert!(
        lock(&live.overview)
            .chats
            .iter()
            .any(|chat| chat.id == "1001" && chat.members[0].interop.is_empty()),
        "the kept list is shown as it was"
    );
    accounts.presence("acc", "acc:1001").await.unwrap();
    let mut asked = Vec::new();
    until("the person is asked for", async || {
        asked.extend(server.activity());
        asked.len() == 2
    })
    .await;
    let watched = &asked[1]["payload"]["additionalContacts"]["additionalContacts"];
    assert_eq!(watched, &json!(["71001"]));
    // What is told finds its chat.
    server.is_active(&[("71001", true, 0)], true);
    until("they are active", async || {
        accounts.presence("acc", "acc:1001").await.unwrap() == core::Presence::Online
    })
    .await;
    over(root, accounts).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn an_account_with_its_activity_off_says_and_sees_nothing() {
    let (root, server, accounts) = with_a_group().await;
    server.turn_activity_off();
    accounts.set_online("acc", true).await.unwrap();
    accounts.presence("acc", "acc:1001").await.unwrap();
    until("it was asked", async || {
        let calls = server.calls();
        calls
            .iter()
            .any(|(name, _)| name == crate::presence::DISABLED.name)
    })
    .await;
    tokio::time::sleep(std::time::Duration::from_millis(200)).await;
    assert!(server.activity().is_empty());
    assert!(!server.is_active(&[("71001", true, 0)], true));
    // And the page can say why, of whomever.
    let live = accounts.live("acc").await.unwrap();
    for chat in &mut lock(&live.overview).chats {
        let members = chat.members.iter_mut();
        members.for_each(|member| member.interop.clear());
    }
    let known = accounts.presence("acc", "acc:1002").await.unwrap();
    assert_eq!(known, core::Presence::Off);
    let known = accounts.presence("acc", "acc:1001").await.unwrap();
    assert_eq!(known, core::Presence::Off);
    let events = accounts.updates("acc", true).await.unwrap();
    assert!(
        events.iter().any(|event| matches!(event,
        core::LiveEvent::Status { chat_id, status: core::Presence::Off } if chat_id == "acc:1001"))
    );
    over(root, accounts).await;
}

/// Whether the account shows when it is online, changed from the settings.
#[tokio::test(flavor = "multi_thread")]
async fn online_status_is_turned_on_and_off_in_the_settings() {
    use core::{Audience, PrivacyKey, PrivacyRule};
    let (root, server, accounts) = with_a_group().await;
    server.turn_activity_off();
    let settings = crm_chat_network::Network::privacy_rules(&accounts).unwrap();
    let to = |audience| PrivacyRule {
        audience,
        always: vec![],
        never: vec![],
    };
    let key = PrivacyKey::ActivityStatus;
    let known = async || accounts.presence("acc", "acc:1001").await.unwrap();
    let [read] = settings.privacy("acc").await.unwrap().try_into().unwrap();
    assert_eq!((read.key, read.audience), (key, Audience::Nobody));
    assert_eq!(known().await, core::Presence::Off);
    accounts.set_online("acc", true).await.unwrap();

    // One that is not taken changes nothing.
    server.refuse_activity_setting();
    let refused = settings.set_privacy("acc", key, to(Audience::Contacts));
    assert!(refused.await.is_err());
    assert_eq!(known().await, core::Presence::Off);
    let [read] = settings.privacy("acc").await.unwrap().try_into().unwrap();
    assert_eq!(read.audience, Audience::Nobody);
    assert!(server.activity().is_empty());
    for (key, rule) in [
        (key, to(Audience::Everyone)),
        (PrivacyKey::LastSeen, to(Audience::Nobody)),
        (
            key,
            PrivacyRule {
                never: vec!["51001".into()],
                ..to(Audience::Contacts)
            },
        ),
    ] {
        assert!(settings.set_privacy("acc", key, rule).await.is_err());
    }

    // On: the stream is opened without anything else being asked for.
    server.calls();
    let set = settings.set_privacy("acc", key, to(Audience::Contacts));
    assert_eq!(set.await.unwrap().audience, Audience::Contacts);
    let calls = server.calls();
    assert_eq!(calls[0].0, crate::presence::SET_DISABLED.name);
    assert_eq!(calls[0].1, json!({"disabled": 0}));
    let mut said = Vec::new();
    until("it shows as active and asks for the person", async || {
        said.extend(server.activity());
        said.len() >= 3
    })
    .await;
    assert_eq!(said[0]["presenceReportingRequest"]["availability"], 2);
    server.is_active(&[("71001", true, 0)], true);
    until("they are active", async || {
        known().await == core::Presence::Online
    })
    .await;
    accounts.updates("acc", true).await.unwrap();

    // Off: what was known of others is not shown any longer.
    let set = settings.set_privacy("acc", key, to(Audience::Nobody));
    assert_eq!(set.await.unwrap().audience, Audience::Nobody);
    assert_eq!(known().await, core::Presence::Off);
    let events = accounts.updates("acc", true).await.unwrap();
    assert!(
        events.iter().any(|event| matches!(event,
        core::LiveEvent::Status { status: core::Presence::Off, chat_id } if chat_id == "acc:1001"))
    );
    until("the stream is closed", async || {
        !server.is_active(&[("71001", true, 0)], true)
    })
    .await;
    over(root, accounts).await;
}

/// Ghost mode goes before the setting, and leaves it alone.
#[tokio::test(flavor = "multi_thread")]
async fn in_ghost_mode_online_status_that_is_on_shows_nothing() {
    use core::{Audience, PrivacyKey, PrivacyRule};
    let (root, server, accounts) = with_a_group().await;
    server.turn_activity_off();
    let network: &dyn crm_chat_network::Network = &accounts;
    network.set_ghost("acc", true).await.unwrap();
    accounts.presence("acc", "acc:1001").await.unwrap();
    let rule = PrivacyRule {
        audience: Audience::Contacts,
        always: vec![],
        never: vec![],
    };
    let settings = network.privacy_rules().unwrap();
    let set = settings.set_privacy("acc", PrivacyKey::ActivityStatus, rule);
    set.await.unwrap();
    let mut said = Vec::new();
    until("the person is asked for", async || {
        said.extend(server.activity());
        said.len() == 2
    })
    .await;
    assert_eq!(said[0]["presenceReportingRequest"], json!(null));
    let changes = server.calls();
    let set = crate::presence::SET_DISABLED.name;
    assert_eq!(changes.iter().filter(|(name, _)| name == set).count(), 1);
    over(root, accounts).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn others_texts_are_read_in_another_language() {
    let (root, server, accounts) = with_a_group().await;
    let mut ids = Vec::new();
    for text in ["Добрий ранок", "hello", "???"] {
        let message = server.message("1000", "5000", json!({"text_body": text}));
        server.tell("SlideUQPPNewMessage", "1000", json!({"message": message}));
        until("it is here", async || {
            let page = accounts.messages("acc", "acc:1000", None).await.unwrap();
            let found = page.iter().find(|message| message.text == text);
            found.map(|found| ids.push(found.id.clone())).is_some()
        })
        .await;
    }
    let own = accounts.messages("acc", "acc:1000", None).await.unwrap();
    for message in &own {
        let actions = accounts.message_actions("acc", "acc:1000", &message.id);
        let offered = actions.await.unwrap().can_translate;
        assert_eq!(offered, !message.outgoing && message.service.is_none());
    }
    server.calls();
    let read = async |at: usize, language: &str| {
        let read = accounts.translate("acc", "acc:1000", &ids[at], language);
        read.await.map(|translation| translation.text)
    };
    assert_eq!(read(0, "pt-br").await.unwrap(), "Добрий ранок in pt_BR");
    assert_eq!(read(1, "en").await.unwrap(), "hello");
    // Not shown as if it were English already.
    assert!(read(2, "en").await.is_err());
    let calls = server.calls();
    assert_eq!(calls.len(), 3);
    assert_eq!(calls[2].1["target_dialect_code"], "en_US");
    assert_eq!(calls[0].1["message_id"], ids[0].as_str());
    over(root, accounts).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_sticker_of_the_panel_is_sent_by_its_id() {
    let (root, server, accounts) = with_a_group().await;
    let packs = accounts.sticker_packs("acc").await.unwrap();
    // Neither avatars nor a heading of nothing, nor one without a picture.
    let [pack] = packs.as_slice() else {
        panic!("{packs:?}")
    };
    assert_eq!((pack.title.as_str(), pack.count), ("Hearts", 2));
    let sticker = pack.stickers[1].clone();
    assert_eq!((sticker.name.as_str(), sticker.width), ("two hearts", 240));
    let answers = Some("mid.1");
    let sent = accounts.send_sticker("acc", "acc:1000", sticker.clone(), answers);
    let sent = sent.await.unwrap();
    let media = sent.media.unwrap();
    assert_eq!(media.kind, core::MediaKind::Sticker);
    assert_eq!(media.file_id, sticker.file_id);
    assert_eq!(sent.reply.unwrap().message_id, "mid.1");
    let calls = server.calls();
    let names: Vec<&str> = calls.iter().map(|(name, _)| name.as_str()).collect();
    // The panel is asked for once.
    assert_eq!(names, [stickers::TRAY.name, stickers::SEND.name]);
    assert_eq!(calls[0].1, json!({"search_query": ""}));
    assert_eq!(calls[1].1["data"]["sticker_id"], "72");
    assert_eq!(calls[1].1["data"]["ig_thread_igid"], "1000");
    assert_eq!(
        calls[1].1["data"]["offline_threading_id"],
        calls[1].1["send_data"]["offline_threading_id"]
    );
    assert_eq!(calls[1].1["send_data"]["thread_id"], "1000");
    assert_eq!(calls[1].1["send_data"]["reply_to_message_id"], "mid.1");
    // As the chat has it.
    let page = accounts.messages("acc", "acc:1000", None).await.unwrap();
    let kept = page.iter().find(|message| message.id == sent.id).unwrap();
    assert_eq!(kept.media.as_ref().unwrap().kind, core::MediaKind::Sticker);

    let gone = core::StickerItem {
        file_id: 9_999,
        ..sticker
    };
    let refused = accounts.send_sticker("acc", "acc:1000", gone, None);
    assert!(refused.await.is_err());
    over(root, accounts).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_gif_is_searched_for_and_sent() {
    let (root, server, accounts) = with_a_group().await;
    let ids = async |words: &str| {
        let page = accounts.search_gifs("acc", words).await.unwrap();
        assert_eq!(page.next, None);
        let gifs = page.gifs.into_iter().map(|gif| gif.id);
        gifs.collect::<Vec<String>>()
    };
    // Those in fashion before anything is typed.
    assert_eq!(ids("").await, ["80"]);
    assert_eq!(ids("nothing").await, [""; 0]);
    assert_eq!(ids(" cat ").await, ["81", "83"]);
    let calls = server.calls();
    assert_eq!(calls[2].1, json!({"search_query": "cat"}));

    let gif = accounts.search_gifs("acc", "cat").await.unwrap().gifs;
    server.calls();
    let gif = gif.into_iter().next_back().unwrap();
    assert_eq!((gif.width, gif.mime.as_str()), (320, "video/mp4"));
    let sent = accounts.send_gif("acc", "acc:1000", &gif, Some("mid.1"));
    let sent = sent.await.unwrap();
    let media = sent.media.unwrap();
    assert_eq!(media.kind, core::MediaKind::Animation);
    assert_eq!(media.file_id, gif.file_id);
    let calls = server.calls();
    let (name, asked) = &calls[0];
    assert_eq!(name, stickers::SEND_GIF.name);
    assert_eq!(asked["data"]["sticker_id"], "83");
    assert_eq!(asked["data"]["reply_to_message_id"], "mid.1");
    assert_eq!(asked["send_data"]["thread_id"], "1000");
    assert_eq!(asked["send_data"]["send_attribution"], "thread_view");
    let page = accounts.messages("acc", "acc:1000", None).await.unwrap();
    let kept = page.iter().find(|message| message.id == sent.id).unwrap();
    assert_eq!(
        kept.media.as_ref().unwrap().kind,
        core::MediaKind::Animation
    );
    over(root, accounts).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn notes_are_read_together_and_ones_own_is_written() {
    let (root, server, accounts) = with_a_group().await;
    let person = {
        let live = accounts.live("acc").await.unwrap();
        let overview = lock(&live.overview);
        let chat = overview.chats.iter().find(|chat| chat.id == "1001");
        chat.unwrap().members[0].id.clone()
    };
    server.note(&person, "By the sea");
    let theirs = async |chat: &str| accounts.note_of("acc", chat).await.unwrap();
    assert_eq!(theirs("acc:1001").await, "By the sea");
    assert_eq!(theirs("acc:1002").await, "");
    assert_eq!(theirs("acc:1000").await, "", "a group has none");
    let own = async || accounts.own_note("acc").await.unwrap();
    assert_eq!(own().await, "");
    let calls = server.calls();
    assert_eq!(calls.len(), 1, "{calls:?}");

    let write = async |text: &str| accounts.set_own_note("acc", text).await;
    write(" Back soon ").await.unwrap();
    let calls = server.calls();
    assert_eq!(
        calls[0].1,
        json!({"input": {
            "additional_params": {"note_create_params": {
                "note_create_info": null, "note_style": 0, "text": "Back soon"}},
            "audience": 0, "inbox_tray_item_type": "note"}})
    );
    assert_eq!(own().await, "Back soon");
    server.calls();
    assert!(write(&"x".repeat(81)).await.is_err());
    assert!(server.calls().is_empty());
    write("").await.unwrap();
    assert_eq!(own().await, "");

    // Whatever Instagram says of it, a note that is gone is gone, and one
    // that is still there is not.
    for says in [
        json!(null),
        json!({"success": null}),
        json!({"success": false}),
    ] {
        write("Back soon").await.unwrap();
        server.note_deletion(true, says.clone());
        write("").await.unwrap();
        assert_eq!(own().await, "", "{says}");
        write("Back soon").await.unwrap();
        server.note_deletion(false, says.clone());
        let kept = write("").await.unwrap_err();
        assert!(kept.contains("Instagram kept the note"), "{kept}");
        assert_eq!(own().await, "Back soon", "{says}");
    }
    over(root, accounts).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_chat_has_a_theme_of_instagrams() {
    let (root, server, accounts) = with_a_group().await;
    let theirs = async || accounts.chat_theme("acc", "acc:1001").await.unwrap();
    // The usual look is no theme, and one answer has all there is to know.
    assert_eq!(theirs().await, None);
    let all = accounts.chat_themes("acc").await.unwrap();
    let names: Vec<_> = all.iter().map(|theme| theme.name.as_str()).collect();
    assert_eq!(names, ["Ocean", "Plain"]);
    assert_eq!(all[0].day.mine, ["#112233", "#445566"]);
    assert_eq!(all[0].day.accent, "#445566");
    assert_eq!(all[0].night.accent, "#aabbcc");
    assert_eq!(all[1].night, all[1].day);
    let calls = server.calls();
    assert_eq!(calls.len(), 1, "{calls:?}");
    assert_eq!(calls[0].1, json!({"threadId": "1001"}));

    let set = async |theme| accounts.set_chat_theme("acc", "acc:1001", theme).await;
    set(Some("501")).await.unwrap();
    assert_eq!(theirs().await.as_deref(), Some("501"));
    let calls = server.calls();
    assert_eq!(calls.len(), 1, "{calls:?}");
    let asked = json!({"ig_thread_igid": "legacy-1001", "theme_id": "501"});
    assert_eq!(calls[0].1, asked);
    // One Instagram does not offer is not asked of it.
    assert!(set(Some("7")).await.is_err());
    assert!(server.calls().is_empty());
    set(None).await.unwrap();
    assert_eq!(theirs().await, None);
    let calls = server.calls();
    let asked = json!({"ig_thread_igid": "legacy-1001", "theme_id": "3259963564026002"});
    assert_eq!((calls.len(), &calls[0].1), (1, &asked));
    // It has its usual look already.
    set(None).await.unwrap();
    assert!(server.calls().is_empty());

    // The other one chose another.
    let theme = json!({"theme_data": {"theme_id": "504"}});
    server.tell("SlideUQPPUpdateThreadTheme", "1001", theme);
    until("their theme", async || {
        theirs().await.as_deref() == Some("504")
    })
    .await;
    // The older usual look is one too.
    let theme = json!({"theme_data": {"theme_id": "196241301102133"}});
    server.tell("SlideUQPPUpdateThreadTheme", "1001", theme);
    until("the usual look again", async || theirs().await.is_none()).await;
    assert!(server.calls().is_empty());
    over(root, accounts).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_groups_name_people_and_admins_are_changed() {
    let (root, server, accounts) = with_a_group().await;
    let all = async || {
        let filter = core::MemberFilter::All;
        let roster = accounts.roster("acc", "acc:1000", filter, "").await;
        let members = roster.unwrap().members.into_iter();
        let members = members.map(|member| {
            let admin = matches!(member.role, core::Role::Admin { .. });
            (member.user.id, admin)
        });
        members.collect::<Vec<_>>()
    };
    let is = |id: &str, admin: bool| (id.to_owned(), admin);
    assert_eq!(
        all().await,
        [is(ME, true), is("5000", false), is("5001", false)]
    );
    let role = accounts.own_role("acc", "acc:1000").await.unwrap();
    assert!(matches!(role, core::Role::Admin { .. }));
    let found = accounts.roster("acc", "acc:1000", core::MemberFilter::All, "caro");
    assert_eq!(found.await.unwrap().total, 1);

    accounts
        .set_title("acc", "acc:1000", " Alps ")
        .await
        .unwrap();
    assert_eq!(row(&accounts, "1000").await.unwrap().title, "Alps");
    assert_eq!(server.group_now("1000").title, "Alps");
    assert!(accounts.set_title("acc", "acc:1000", " ").await.is_err());
    assert!(accounts.set_title("acc", "acc:1001", "No").await.is_err());

    let admin = || core::Role::Admin { rights: Vec::new() };
    let set = |user: &str, role: core::Role| {
        let (accounts, user) = (&accounts, user.to_owned());
        async move { accounts.set_role("acc", "acc:1000", &user, role).await }
    };
    server.calls();
    // By the id messages know her by, too; what she is already asks nothing.
    set(&chats::interop("5000"), admin()).await.unwrap();
    set("5000", admin()).await.unwrap();
    assert_eq!(server.calls().len(), 1);
    assert_eq!(server.group_now("1000").admins, [ME, "5000"]);
    assert_eq!(
        all().await,
        [is(ME, true), is("5000", true), is("5001", false)]
    );
    set("5000", core::Role::Member).await.unwrap();
    set("5001", core::Role::Left).await.unwrap();
    assert!(set("5000", core::Role::Banned { until: 0 }).await.is_err());
    assert!(set("5001", admin()).await.is_err());
    assert_eq!(all().await, [is(ME, true), is("5000", false)]);

    // Someone this account has a chat with comes in; a stranger does not.
    let added = accounts.add_to_group("acc", "acc:1000", "51001").await;
    added.unwrap();
    assert_eq!(server.group_now("1000").people, ["5000", "51001"]);
    assert_eq!(people(&accounts).await.len(), 2);
    let stranger = accounts.add_to_group("acc", "acc:1000", "9999").await;
    assert!(stranger.is_err());

    // Another admin made her one: the group is read again.
    server.admins_are("1000", &[ME, "5000"]);
    server.tell(
        "SlideUQPPGenericMapAdminsKeyMutation",
        "1000",
        json!({"admin_igids": ["5000"]}),
    );
    until("she is an admin", async || {
        all().await.contains(&is("5000", true))
    })
    .await;
    over(root, accounts).await;
}
