//! What the chat list's rows say after a start, of chats where something was
//! written while the app was closed.

use crm_chat_core::ChatPreview;
use crm_chat_network::Mute;

use super::*;

const HISTORY: &str = "GET /channels/7/messages?limit=50";

fn club(id: &str, channels: &Value) -> Value {
    json!({ "id": id, "properties": { "id": id, "name": "Club", "icon": null },
        "channels": channels })
}

fn channel(id: &str, name: &str, last: &str) -> Value {
    json!({ "id": id, "type": 0, "name": name, "position": 0, "last_message_id": last })
}

fn read(marks: &[(&str, &str)]) -> Value {
    let marks = marks.iter();
    let entries: Vec<Value> = marks
        .map(|(id, last)| json!({ "id": id, "last_message_id": last, "mention_count": 0 }))
        .collect();
    json!({ "version": 1, "partial": false, "entries": entries })
}

impl Gateway {
    fn answer_to(&self, what: &str, status: &'static str, answer: Value) {
        let mut answers = self.answers.lock().unwrap();
        answers.insert(what.to_owned(), (status, answer, None));
    }

    fn histories(&self) -> usize {
        let requests = self.requests.lock().unwrap();
        let histories = requests.iter();
        histories
            .filter(|asked| asked.what.contains("/messages?"))
            .count()
    }
}

async fn row(accounts: &Accounts, chat: &str) -> ChatPreview {
    let rows = accounts.chat_previews("dc-1").await.expect("previews");
    let mut rows = rows.into_iter();
    rows.find(|row| row.id == chat).expect("a row")
}

/// The row once it has words.
async fn said(accounts: &Accounts, chat: &str) -> ChatPreview {
    for _ in 0..1_000 {
        let row = row(accounts, chat).await;
        if !row.text.is_empty() {
            return row;
        }
        tokio::time::sleep(SOON).await;
    }
    panic!("{chat} says nothing");
}

/// Longer than the pause before a row is looked up.
const LONG: Duration = Duration::from_secs(3);

#[test]
fn a_server_says_what_was_written_while_the_app_was_closed() {
    block_on(async {
        let root = saved_account("row-server").await;
        let (gateway, now) = (Gateway::new().await, Arc::new(AtomicI64::new(1_000)));
        *gateway.ready.lock().unwrap() = json!({
            "guilds": [club("30", &json!([
                channel("7", "general", "903"), channel("31", "quiet", "500")]))],
            "read_state": read(&[("7", "899"), ("31", "500")]),
        });
        let page = ["903", "902", "899"].map(|id| from_ann("7", id));
        gateway.answer_to(HISTORY, "200 OK", json!(page));
        let accounts = gateway.accounts(&root, &now);
        let rt = open(&accounts).await;
        until(&rt, Connection::Ready).await;

        let known = said(&accounts, "dc-1:30").await;
        assert_eq!(
            (known.text.as_str(), known.by.as_deref()),
            ("903", Some("ann"))
        );
        assert_eq!(known.thread_name.as_deref(), Some("general"));
        assert_eq!((known.unread, known.unread_at_least), (2, false));
        // Nothing was told as read by looking.
        assert_eq!(*gateway.told.lock().unwrap(), Vec::<String>::new());
        assert_eq!(gateway.histories(), 1);
        tokio::time::sleep(A_MOMENT).await;
        accounts.close().await;

        // The next start knows it, and asks nothing.
        let accounts = gateway.accounts(&root, &now);
        let rt = open(&accounts).await;
        until(&rt, Connection::Ready).await;
        let kept = row(&accounts, "dc-1:30").await;
        assert_eq!(
            (kept.text.as_str(), kept.by.as_deref()),
            ("903", Some("ann"))
        );
        assert_eq!(kept.thread_name.as_deref(), Some("general"));
        assert_eq!((kept.unread, kept.unread_at_least), (2, false));
        tokio::time::sleep(LONG).await;
        assert_eq!(gateway.histories(), 1);
        accounts.close().await;
        let _ = tokio::fs::remove_dir_all(&root).await;
    });
}

/// A group DM nobody opened, too, and one that is read.
#[test]
fn a_group_says_its_newest_message() {
    block_on(async {
        let root = saved_account("row-group").await;
        let (gateway, now) = (Gateway::new().await, Arc::new(AtomicI64::new(1_000)));
        let ann = json!({ "id": "2", "username": "ann", "discriminator": "0",
            "global_name": null, "avatar": null });
        *gateway.ready.lock().unwrap() = json!({
            "private_channels": [{ "id": "7", "type": 3, "name": "Trip",
                "last_message_id": "903", "recipients": [ann] }],
            "read_state": read(&[("7", "903")]),
        });
        gateway.answer_to(HISTORY, "200 OK", json!([from_ann("7", "903")]));
        let accounts = gateway.accounts(&root, &now);
        let rt = open(&accounts).await;
        until(&rt, Connection::Ready).await;
        let known = said(&accounts, "dc-1:7").await;
        assert_eq!((known.text.as_str(), known.unread), ("903", 0));
        accounts.close().await;
        let _ = tokio::fs::remove_dir_all(&root).await;
    });
}

#[test]
fn rows_are_looked_up_no_more_after_a_refusal() {
    block_on(async {
        let captcha = json!({ "captcha_key": ["captcha-required"],
            "captcha_service": "hcaptcha", "captcha_sitekey": "k" });
        let failed = json!({ "code": 0, "message": "no" });
        for (test, status, answer) in [
            ("row-captcha", "400 Bad Request", captcha),
            ("row-refused", "403 Forbidden", failed),
        ] {
            let root = saved_account(test).await;
            let (gateway, now) = (Gateway::new().await, Arc::new(AtomicI64::new(1_000)));
            *gateway.ready.lock().unwrap() = json!({
                "guilds": [club("30", &json!([channel("7", "general", "903")])),
                    club("40", &json!([channel("41", "general", "800")]))],
            });
            let other = "GET /channels/41/messages?limit=50";
            for what in [HISTORY, other] {
                gateway.answer_to(what, status, answer.clone());
            }
            let accounts = gateway.accounts(&root, &now);
            let rt = open(&accounts).await;
            until(&rt, Connection::Ready).await;
            tokio::time::sleep(LONG + LONG).await;
            assert_eq!(gateway.histories(), 1, "{test}");
            // Nobody counted, and nobody knows the words.
            let row = row(&accounts, "dc-1:40").await;
            assert_eq!((row.unread, row.unread_at_least), (1, true));
            // Only where it is.
            let place = row.thread_name.as_deref();
            assert_eq!((row.text.as_str(), place), ("", Some("general")));
            accounts.close().await;
            let _ = tokio::fs::remove_dir_all(&root).await;
        }
    });
}

/// What comes with the servers is not asked for.
#[test]
fn the_messages_that_come_with_a_server_are_its_line() {
    block_on(async {
        let root = saved_account("row-said").await;
        let (gateway, now) = (Gateway::new().await, Arc::new(AtomicI64::new(1_000)));
        let mut server = club("30", &json!([channel("7", "general", "903")]));
        server["last_messages"] = json!([from_ann("7", "903"), { "of": "no known kind" }]);
        *gateway.ready.lock().unwrap() = json!({ "guilds": [server] });
        gateway.answer_to(HISTORY, "200 OK", json!([]));
        let accounts = gateway.accounts(&root, &now);
        let rt = open(&accounts).await;
        until(&rt, Connection::Ready).await;
        assert_eq!(said(&accounts, "dc-1:30").await.text, "903");
        tokio::time::sleep(LONG).await;
        assert_eq!(gateway.histories(), 0);
        accounts.close().await;
        let _ = tokio::fs::remove_dir_all(&root).await;
    });
}

/// Discord names a server's every channel. One closed to the account is not
/// its newest, and leaves nothing unread that nobody can ever read.
#[test]
fn a_channel_closed_to_the_account_says_nothing_of_its_server() {
    block_on(async {
        let root = saved_account("row-closed").await;
        let (gateway, now) = (Gateway::new().await, Arc::new(AtomicI64::new(1_000)));
        let mut staff = channel("9", "staff", "999");
        let view = (1_u64 << 10).to_string();
        staff["permission_overwrites"] =
            json!([{ "id": "30", "type": 0, "allow": "0", "deny": view }]);
        let mut server = club("30", &json!([channel("7", "general", "903"), staff]));
        let plain = ((1_u64 << 10) | (1 << 16)).to_string();
        server["roles"] = json!([{ "id": "30", "name": "@everyone", "permissions": plain }]);
        *gateway.ready.lock().unwrap() = json!({
            "guilds": [server],
            "merged_members": [[{ "user_id": "1", "roles": [] }]],
            "read_state": read(&[("7", "903")]),
        });
        gateway.answer_to(HISTORY, "200 OK", json!([from_ann("7", "903")]));
        let accounts = gateway.accounts(&root, &now);
        let rt = open(&accounts).await;
        until(&rt, Connection::Ready).await;
        let row = said(&accounts, "dc-1:30").await;
        assert_eq!((row.text.as_str(), row.unread), ("903", 0));
        let page = accounts.forum_topics("dc-1", "dc-1:30", None).await;
        let topics = page.expect("topics").topics.into_iter();
        let names: Vec<_> = topics.map(|topic| topic.info.name).collect();
        assert_eq!(names, ["general"]);
        accounts.close().await;
        let _ = tokio::fs::remove_dir_all(&root).await;
    });
}

fn dm(id: &str, last: &str) -> Value {
    json!({ "id": id, "type": 1, "last_message_id": last,
        "recipients": [{ "id": "2", "username": "ann", "discriminator": "0",
            "global_name": null, "avatar": null }] })
}

/// A list of `count` chats, all unread: a DM, a server, a DM, and so on, the
/// newest first. Returns what a look at each asks for.
fn many_chats(gateway: &Gateway, count: u64) -> Vec<String> {
    let (mut chats, mut servers, mut asked) = (Vec::new(), Vec::new(), Vec::new());
    for at in 0..count {
        let (id, last) = ((100 + at).to_string(), newest_of(at));
        let limit = if at % 2 == 0 {
            chats.push(dm(&id, &last));
            100
        } else {
            let channels = json!([channel(&id, "general", &last)]);
            servers.push(club(&(200 + at).to_string(), &channels));
            50
        };
        let what = format!("GET /channels/{id}/messages?limit={limit}");
        gateway.answer_to(&what, "200 OK", json!([from_ann(&id, &last)]));
        asked.push(what);
    }
    *gateway.ready.lock().unwrap() = json!({ "private_channels": chats, "guilds": servers });
    asked
}

/// An id's date is in its upper bits.
fn newest_of(at: u64) -> String {
    ((1_000 - at) << 40).to_string()
}

/// When the `count`th history was asked for.
async fn looked(gateway: &Gateway, count: usize) -> tokio::time::Instant {
    for _ in 0..2_000 {
        if gateway.histories() >= count {
            return tokio::time::Instant::now();
        }
        tokio::time::sleep(SOON).await;
    }
    panic!("{} looks, not {count}", gateway.histories());
}

/// From the top of the list, servers and direct chats alike, one request for
/// a chat's words and its count: a few at once, some more slowly, and then no
/// more in a run.
#[test]
fn rows_and_counts_are_one_queue() {
    block_on(async {
        let root = saved_account("row-queue").await;
        let (gateway, now) = (Gateway::new().await, Arc::new(AtomicI64::new(1_000)));
        let asked = many_chats(&gateway, 24);
        let accounts = gateway.accounts(&root, &now);
        let rt = open(&accounts).await;
        until(&rt, Connection::Ready).await;
        let mut before = looked(&gateway, 12).await;
        let first = row(&accounts, "dc-1:100").await;
        assert_eq!((first.unread, first.unread_at_least), (1, false));
        assert_eq!(first.text, newest_of(0));
        for count in 13..=18 {
            let at = looked(&gateway, count).await;
            assert!(at - before >= Duration::from_millis(250), "look {count}");
            before = at;
        }
        tokio::time::sleep(LONG).await;
        let heard = || {
            let requests = gateway.requests.lock().unwrap();
            let requests = requests.iter().map(|asked| asked.what.clone());
            requests.collect::<Vec<_>>()
        };
        assert_eq!(heard(), asked[..18]);
        // The others show that there is something, and where.
        let left = row(&accounts, "dc-1:223").await;
        assert_eq!((left.unread, left.unread_at_least), (1, true));
        assert_eq!(left.thread_name.as_deref(), Some("general"));
        accounts.close().await;

        // The next start goes on with what was left.
        let accounts = gateway.accounts(&root, &now);
        let rt = open(&accounts).await;
        until(&rt, Connection::Ready).await;
        looked(&gateway, 24).await;
        tokio::time::sleep(A_MOMENT).await;
        let (mut heard, mut asked) = (heard(), asked);
        heard.sort();
        asked.sort();
        assert_eq!(heard, asked);
        accounts.close().await;
        let _ = tokio::fs::remove_dir_all(&root).await;
    });
}

#[test]
fn the_slow_looks_end_at_the_first_refusal() {
    block_on(async {
        let root = saved_account("row-slow-refused").await;
        let (gateway, now) = (Gateway::new().await, Arc::new(AtomicI64::new(1_000)));
        let asked = many_chats(&gateway, 18);
        let captcha = json!({ "captcha_key": ["captcha-required"],
            "captcha_service": "hcaptcha", "captcha_sitekey": "k" });
        gateway.answer_to(&asked[13], "400 Bad Request", captcha);
        let accounts = gateway.accounts(&root, &now);
        let rt = open(&accounts).await;
        until(&rt, Connection::Ready).await;
        looked(&gateway, 14).await;
        tokio::time::sleep(LONG).await;
        assert_eq!(gateway.histories(), 14);
        accounts.close().await;
        let _ = tokio::fs::remove_dir_all(&root).await;
    });
}

#[test]
fn nothing_is_looked_up_while_the_app_is_in_the_background() {
    block_on(async {
        let root = saved_account("row-hidden").await;
        let (gateway, now) = (Gateway::new().await, Arc::new(AtomicI64::new(1_000)));
        many_chats(&gateway, 14);
        let accounts = gateway.accounts(&root, &now);
        accounts.set_hidden(true);
        let rt = open(&accounts).await;
        until(&rt, Connection::Ready).await;
        tokio::time::sleep(LONG).await;
        assert_eq!(gateway.histories(), 0);
        accounts.set_hidden(false);
        looked(&gateway, 13).await;
        accounts.set_hidden(true);
        tokio::time::sleep(LONG).await;
        assert_eq!(gateway.histories(), 13);
        accounts.set_hidden(false);
        looked(&gateway, 14).await;
        accounts.close().await;
        let _ = tokio::fs::remove_dir_all(&root).await;
    });
}

/// Discord calls a chat unread whose newest message is deleted. It is looked
/// at once, not at every event and every start.
#[test]
fn a_chat_with_nothing_new_in_it_is_looked_at_once() {
    block_on(async {
        let root = saved_account("row-nothing").await;
        let (gateway, now) = (Gateway::new().await, Arc::new(AtomicI64::new(1_000)));
        *gateway.ready.lock().unwrap() = json!({
            "private_channels": [dm("7", "905")],
            "read_state": read(&[("7", "903")]),
        });
        let what = "GET /channels/7/messages?limit=100";
        gateway.answer_to(what, "200 OK", json!([from_ann("7", "903")]));
        for _ in 0..2 {
            let accounts = gateway.accounts(&root, &now);
            let rt = open(&accounts).await;
            until(&rt, Connection::Ready).await;
            for _ in 0..10 {
                tokio::time::sleep(A_MOMENT).await;
                assert_eq!(row(&accounts, "dc-1:7").await.id, "dc-1:7");
            }
            assert_eq!(gateway.histories(), 1);
            accounts.close().await;
        }
        let _ = tokio::fs::remove_dir_all(&root).await;
    });
}

/// Nothing else happens in them: the open page is told all the same.
#[test]
fn a_mute_for_a_time_ends_on_the_open_page() {
    block_on(async {
        let root = saved_account("row-mute").await;
        let (gateway, now) = (Gateway::new().await, Arc::new(AtomicI64::new(1_000)));
        *gateway.ready.lock().unwrap() = json!({
            "private_channels": [dm("7", "903")],
            "guilds": [club("30", &json!([channel("31", "general", "500")])),
                club("40", &json!([channel("41", "general", "500")]))],
            "read_state": read(&[("7", "903"), ("31", "500"), ("41", "500")]),
        });
        let accounts = gateway.accounts(&root, &now);
        let rt = open(&accounts).await;
        until(&rt, Connection::Ready).await;
        let end = time::OffsetDateTime::now_utc() + time::Duration::seconds(3);
        let end = end.format(&time::format_description::well_known::Rfc3339);
        let muted = json!({ "muted": true, "mute_config": { "end_time": end.unwrap() } });
        let of_channel = |id: &str| {
            let mut rule = muted.clone();
            rule["channel_id"] = json!(id);
            json!([rule])
        };
        let mut server = muted.clone();
        server["guild_id"] = json!("30");
        for (at, settings) in [
            server,
            json!({ "guild_id": "40", "channel_overrides": of_channel("41") }),
            json!({ "guild_id": null, "channel_overrides": of_channel("7") }),
        ]
        .into_iter()
        .enumerate()
        {
            let update = json!({ "op": 0, "s": 3 + at, "t": "USER_GUILD_SETTINGS_UPDATE",
                "d": settings });
            gateway.say.send(Some(update)).expect("connected");
        }
        // Only what the page was told: asking for the rows makes them anew.
        let told = |id: &str| {
            let inner = rt.inner.lock().expect("lock");
            let mut events = inner.events.iter().rev();
            events.find_map(|event| match event {
                LiveEvent::Preview { preview } if preview.id == id => Some(preview.muted),
                _ => None,
            })
        };
        let channel_told = || {
            let inner = rt.inner.lock().expect("lock");
            let mut events = inner.events.iter().rev();
            events.find_map(|event| match event {
                LiveEvent::Topic { chat_id, state, .. } if chat_id == "dc-1:40" => {
                    state.as_ref().map(|state| state.muted)
                }
                _ => None,
            })
        };
        for wanted in [true, false] {
            let all = || {
                told("dc-1:30") == Some(wanted)
                    && told("dc-1:7") == Some(wanted)
                    && (wanted || channel_told() == Some(false))
            };
            for _ in 0..1_000 {
                if all() {
                    break;
                }
                tokio::time::sleep(SOON).await;
            }
            assert!(all(), "muted: {wanted}");
        }
        accounts.close().await;
        let _ = tokio::fs::remove_dir_all(&root).await;
    });
}

/// What the page was told of a server's rows since it last asked, once
/// `wanted` is among it: the server's, and its channels' by number.
async fn told_of_rows(accounts: &Accounts, wanted: &str) -> Vec<String> {
    let mut told = Vec::new();
    for _ in 0..1_000 {
        for event in accounts.updates("dc-1", true).await.expect("updates") {
            match event {
                LiveEvent::Preview { preview } if preview.id == "dc-1:30" => {
                    let place = preview.thread_name.unwrap_or_default();
                    told.push(format!("server {place} muted {}", preview.muted));
                }
                LiveEvent::Topic {
                    topic_id,
                    state: Some(state),
                    ..
                } => told.push(format!(
                    "{topic_id} muted {} read {} unread {} mentions {}",
                    state.muted,
                    state.read_inbox,
                    state.unread.unwrap_or(-1),
                    state.mentions
                )),
                _ => {}
            }
        }
        if told.iter().any(|told| told == wanted) {
            return told;
        }
        tokio::time::sleep(SOON).await;
    }
    panic!("not told: {wanted}, but {told:?}");
}

/// An open list of a server's channels follows what is muted, read and
/// marked unread on another device, and muted here.
#[test]
fn a_channel_changed_on_another_device_changes_its_own_row() {
    block_on(async {
        let root = saved_account("row-elsewhere").await;
        let (gateway, now) = (Gateway::new().await, Arc::new(AtomicI64::new(1_000)));
        *gateway.ready.lock().unwrap() = json!({
            "guilds": [club("30", &json!([channel("31", "general", "903"),
                channel("32", "games", "500"), channel("33", "music", "500")]))],
            "read_state": read(&[("31", "903"), ("32", "500"), ("33", "500")]),
        });
        gateway.answer_to(
            "GET /channels/31/messages?limit=50",
            "200 OK",
            json!([from_ann("31", "903")]),
        );
        let accounts = gateway.accounts(&root, &now);
        let rt = open(&accounts).await;
        until(&rt, Connection::Ready).await;
        assert_eq!(said(&accounts, "dc-1:30").await.text, "903");
        let page = accounts.forum_topics("dc-1", "dc-1:30", None).await;
        let topics = page.expect("topics").topics.into_iter();
        let numbers: HashMap<String, i32> = topics
            .map(|topic| (topic.info.name, topic.info.id))
            .collect();
        let row = |name: &str, muted: bool| {
            format!(
                "{} muted {muted} read 500 unread 0 mentions 0",
                numbers[name]
            )
        };
        let general = |muted: bool, read: &str, unread: i32, mentions: i32| {
            let number = numbers["general"];
            format!("{number} muted {muted} read {read} unread {unread} mentions {mentions}")
        };
        let hear = |what: &str, data: Value| {
            let event = json!({ "op": 0, "s": 3, "t": what, "d": data });
            gateway.say.send(Some(event)).expect("connected");
        };
        let settings = |server: bool, games: bool| {
            hear(
                "USER_GUILD_SETTINGS_UPDATE",
                json!({ "guild_id": "30", "muted": server, "channel_overrides": [
                    { "channel_id": "32", "muted": games },
                    { "channel_id": "33", "muted": false }] }),
            );
        };
        accounts.updates("dc-1", true).await.expect("updates");

        // One channel: its row and no other's.
        for muted in [true, false] {
            settings(false, muted);
            let told = told_of_rows(&accounts, &row("games", muted)).await;
            let server = "server general muted false".to_owned();
            assert_eq!(told, [server, row("games", muted)]);
        }
        // The server: all but the one that is muted already.
        settings(false, true);
        told_of_rows(&accounts, &row("games", true)).await;
        for muted in [true, false] {
            settings(muted, true);
            let mut told = told_of_rows(&accounts, &row("music", muted)).await;
            let mut wanted = [
                format!("server general muted {muted}"),
                general(muted, "903", 0, 0),
                row("music", muted),
            ];
            told.sort();
            wanted.sort();
            assert_eq!(told, wanted);
        }

        // Marked unread from a message on, and read again.
        hear(
            "MESSAGE_ACK",
            json!({ "channel_id": "31", "message_id": "902", "manual": true,
                "mention_count": 1, "version": 2 }),
        );
        told_of_rows(&accounts, &general(false, "902", 1, 1)).await;
        hear(
            "MESSAGE_ACK",
            json!({ "channel_id": "31", "message_id": "903", "version": 3 }),
        );
        told_of_rows(&accounts, &general(false, "903", 0, 0)).await;

        // Muted here: the server's row still names its newest channel.
        gateway.answer_to("PATCH /users/@me/guilds/settings", "200 OK", json!({}));
        let music = format!("dc-1:30~t{}", numbers["music"]);
        accounts
            .set_muted("dc-1", &music, true)
            .await
            .expect("mutes");
        let told = told_of_rows(&accounts, &row("music", true)).await;
        let server = "server general muted false".to_owned();
        assert_eq!(told, [server, row("music", true)]);
        accounts.close().await;
        let _ = tokio::fs::remove_dir_all(&root).await;
    });
}
