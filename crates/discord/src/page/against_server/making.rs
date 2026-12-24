//! Making a server and running it: what is asked of Discord, and what the
//! account has afterwards.

use crm_chat_core::{ForumRule, LinkRules, NewTopic, TopicGroup, TopicKind};
use crm_chat_network::{EditChat, Forums, GroupAdmin, InviteLinks, RunForums};

use super::*;

const PICTURE: &str = "iVBORw0KGgo=";

fn event(name: &str, data: Value) -> Option<Value> {
    Some(json!({ "op": 0, "s": 3, "t": name, "d": data }))
}

fn channel(id: &str, kind: u8, name: &str, category: Option<&str>) -> Value {
    json!({ "id": id, "type": kind, "name": name, "position": 0, "guild_id": "30",
        "parent_id": category, "last_message_id": null, "permission_overwrites": [] })
}

fn server(id: &str, name: &str, owner: &str) -> Value {
    json!({ "id": id,
        "properties": { "id": id, "name": name, "icon": null, "owner_id": owner },
        "roles": [{ "id": id, "name": "@everyone", "permissions": "1025" }],
        "channels": [
            { "id": format!("{id}9"), "type": 4, "name": "Rooms", "position": 1 },
            { "id": format!("{id}8"), "type": 4, "name": "First", "position": 0 },
            { "id": format!("{id}1"), "type": 0, "name": "general", "position": 0,
                "parent_id": format!("{id}9"), "last_message_id": null },
            { "id": format!("{id}2"), "type": 2, "name": "Lounge", "position": 1,
                "last_message_id": null },
        ] })
}

impl Gateway {
    fn answers(&self, what: &str, status: &'static str, answer: Value, tell: Option<Value>) {
        let mut answers = self.answers.lock().unwrap();
        answers.insert(what.to_owned(), (status, answer, tell));
    }

    /// The one request since the last call.
    fn one(&self) -> Asked {
        let mut asked = std::mem::take(&mut *self.requests.lock().unwrap());
        assert_eq!(asked.len(), 1, "{asked:?}");
        asked.remove(0)
    }

    async fn with(name: &str, servers: Vec<Value>) -> (Self, Accounts, std::path::PathBuf) {
        let root = saved_account(name).await;
        let (gateway, now) = (Self::new().await, Arc::new(AtomicI64::new(1_000)));
        *gateway.ready.lock().unwrap() = json!({ "guilds": servers });
        let accounts = gateway.accounts(&root, &now);
        let rt = open(&accounts).await;
        until(&rt, Connection::Ready).await;
        (gateway, accounts, root)
    }
}

async fn over(accounts: Accounts, root: &Path) {
    accounts.close().await;
    let _ = tokio::fs::remove_dir_all(root).await;
}

async fn topics(accounts: &Accounts) -> Vec<(String, String, bool, bool)> {
    let page = accounts.forum_topics("dc-1", "dc-1:30", None).await;
    let topics = page.expect("topics").topics.into_iter();
    topics
        .map(|topic| {
            let info = topic.info;
            (info.name, info.group, info.posts, info.voice)
        })
        .collect()
}

fn row(name: &str, group: &str, posts: bool, voice: bool) -> (String, String, bool, bool) {
    (name.to_owned(), group.to_owned(), posts, voice)
}

#[test]
fn a_server_is_made_and_taken_down() {
    block_on(async {
        let (gateway, accounts, root) = Gateway::with("makes-server", Vec::new()).await;
        gateway.answers(
            "POST /guilds",
            "201 Created",
            json!({ "id": "30", "name": "Den" }),
            event("GUILD_CREATE", server("30", "Den", "1")),
        );
        let photo = Upload {
            kind: MediaKind::Photo,
            name: "a.png".to_owned(),
            data: PICTURE.to_owned(),
            ..serde_json::from_value(json!({ "kind": "photo", "name": "a.png" })).unwrap()
        };
        let made = accounts.new_forum("dc-1", " Den ", Some(photo)).await;
        assert_eq!(made.expect("made"), "dc-1:30");
        let asked = gateway.one();
        assert_eq!(asked.place, Value::Null);
        assert_eq!(
            asked.body,
            json!({ "name": "Den", "icon": format!("data:image/png;base64,{PICTURE}"),
                "channels": [], "system_channel_id": null,
                "guild_template_code": "2TffvPucqHkN" })
        );
        assert!(accounts.new_forum("dc-1", "x", None).await.is_err());
        assert_eq!(
            topics(&accounts).await,
            [
                row("Lounge", "", false, true),
                row("general", "Rooms", false, false),
            ]
        );
        let all = ForumRule {
            topics: true,
            links: true,
            delete: true,
        };
        let rule = accounts.forum_rule("dc-1", "dc-1:30").await;
        assert_eq!(rule.expect("a rule"), all);

        assert!(accounts.leave_group("dc-1", "dc-1:30").await.is_err());
        gateway.answers("POST /guilds/30/delete", "200 OK", json!({}), None);
        let gone = GroupAdmin::delete_group(&accounts, "dc-1", "dc-1:30").await;
        gone.expect("deleted");
        assert_eq!(gateway.one().body, Value::Null);
        assert_eq!(accounts.chat_previews("dc-1").await.expect("chats"), []);
        over(accounts, &root).await;
    });
}

#[test]
fn someone_elses_server_is_left_and_never_deleted() {
    block_on(async {
        let servers = vec![server("30", "Club", "2")];
        let (gateway, accounts, root) = Gateway::with("leaves-server", servers).await;
        let rule = accounts.forum_rule("dc-1", "dc-1:30").await;
        assert_eq!(rule.expect("a rule"), ForumRule::default());
        let refused = GroupAdmin::delete_group(&accounts, "dc-1", "dc-1:30").await;
        assert!(refused.is_err());
        let text = NewTopic {
            name: "plans".to_owned(),
            ..NewTopic::default()
        };
        assert!(accounts.new_topic("dc-1", "dc-1:30", &text).await.is_err());
        assert!(accounts.invite_links("dc-1", "dc-1:30").await.is_err());
        let what = "DELETE /users/@me/guilds/30";
        gateway.answers(what, "200 OK", json!({}), None);
        let left = GroupAdmin::leave_group(&accounts, "dc-1", "dc-1:30").await;
        left.expect("left");
        assert_eq!(gateway.one().what, what);
        over(accounts, &root).await;
    });
}

#[test]
fn channels_are_made_renamed_and_deleted() {
    block_on(async {
        let servers = vec![server("30", "Den", "1")];
        let (gateway, accounts, root) = Gateway::with("makes-channels", servers).await;
        let groups = accounts.topic_groups("dc-1", "dc-1:30").await;
        let groups = groups.expect("groups").into_iter();
        let groups: Vec<_> = groups.map(|group| group.name).collect();
        assert_eq!(groups, ["First", "Rooms"]);

        let make = "POST /guilds/30/channels";
        let answer = channel("40", 15, "big-ideas", Some("309"));
        gateway.answers(make, "201 Created", answer, None);
        let ideas = NewTopic {
            name: "Big ideas".to_owned(),
            kind: TopicKind::Posts,
            group: "309".to_owned(),
        };
        let made = accounts.new_topic("dc-1", "dc-1:30", &ideas).await;
        let made = made.expect("made");
        assert_eq!(
            (made.name.as_str(), made.group.as_str()),
            ("big-ideas", "Rooms")
        );
        assert!(made.posts);
        assert_eq!(
            gateway.one().body,
            json!({ "type": 15, "name": "big-ideas", "permission_overwrites": [],
                "parent_id": "309" })
        );

        gateway.answers(make, "201 Created", channel("41", 4, "Old Den", None), None);
        let group = accounts.new_topic_group("dc-1", "dc-1:30", "Old Den").await;
        let named = TopicGroup {
            id: "41".to_owned(),
            name: "Old Den".to_owned(),
        };
        assert_eq!(group.expect("made"), named);
        let asked = gateway.one().body;
        assert_eq!(
            asked,
            json!({ "type": 4, "name": "Old Den", "permission_overwrites": [] })
        );

        gateway.answers(
            "PATCH /channels/40",
            "200 OK",
            channel("40", 15, "plans", Some("309")),
            None,
        );
        let renamed = Forums::edit_topic(&accounts, "dc-1", "dc-1:30", made.id, "Plans", None);
        renamed.await.expect("renamed");
        assert_eq!(gateway.one().body, json!({ "name": "plans" }));

        gateway.answers(
            "PATCH /channels/309",
            "200 OK",
            channel("309", 4, "Great Halls", None),
            None,
        );
        let renamed = accounts.rename_topic_group("dc-1", "dc-1:30", "309", " Great Halls ");
        renamed.await.expect("renamed");
        assert_eq!(gateway.one().body, json!({ "name": "Great Halls" }));
        assert!(topics(&accounts)
            .await
            .contains(&row("general", "Great Halls", false, false)));
        let wrong = accounts.rename_topic_group("dc-1", "dc-1:30", "40", "Halls");
        assert!(wrong.await.is_err());

        // Only a category is deleted as one; its channels stay.
        let wrong = accounts.delete_topic_group("dc-1", "dc-1:30", "40").await;
        assert!(wrong.is_err());
        gateway.answers(
            "DELETE /channels/309",
            "200 OK",
            json!({}),
            event("CHANNEL_DELETE", channel("309", 4, "Rooms", None)),
        );
        let gone = accounts.delete_topic_group("dc-1", "dc-1:30", "309").await;
        gone.expect("deleted");
        gateway.one();
        let mut left = topics(&accounts).await;
        left.sort();
        assert_eq!(
            left,
            [
                row("Lounge", "", false, true),
                row("general", "", false, false),
                row("plans", "", true, false),
            ]
        );

        gateway.answers(
            "DELETE /channels/40",
            "200 OK",
            json!({}),
            event("CHANNEL_DELETE", channel("40", 15, "plans", None)),
        );
        let gone = accounts.delete_topic("dc-1", "dc-1:30", made.id).await;
        gone.expect("deleted");
        assert_eq!(topics(&accounts).await.len(), 2);
        over(accounts, &root).await;
    });
}

#[test]
fn a_server_is_renamed_by_who_runs_it() {
    block_on(async {
        let servers = vec![server("30", "Den", "1"), server("50", "Club", "2")];
        let (gateway, accounts, root) = Gateway::with("renames-server", servers).await;
        let rule = accounts.edit_rule("dc-1", "dc-1:30").await.expect("a rule");
        assert!(rule.title && !rule.description);
        let rule = accounts.edit_rule("dc-1", "dc-1:50").await.expect("a rule");
        assert!(!rule.title);

        let answer = json!({ "id": "30", "name": "New Den", "icon": null, "owner_id": "1" });
        gateway.answers("PATCH /guilds/30", "200 OK", answer, None);
        let renamed = accounts.set_title("dc-1", "dc-1:30", " New Den ").await;
        renamed.expect("renamed");
        assert_eq!(gateway.one().body, json!({ "name": "New Den" }));
        let chats = accounts.chat_previews("dc-1").await.expect("chats");
        assert!(chats.iter().any(|chat| chat.title == "New Den"));

        assert!(accounts.set_title("dc-1", "dc-1:30", "x").await.is_err());
        assert!(accounts.set_title("dc-1", "dc-1:50", "Mine").await.is_err());
        assert!(gateway.requests.lock().unwrap().is_empty());
        over(accounts, &root).await;
    });
}

#[test]
fn invites_are_made_listed_and_ended() {
    block_on(async {
        let servers = vec![server("30", "Den", "1")];
        let (gateway, accounts, root) = Gateway::with("makes-invites", servers).await;
        let invite = |code: &str, age: i64, made: &str| {
            json!({ "code": code, "max_age": age, "max_uses": 5, "uses": 1,
                "created_at": format!("{made}T00:00:00+00:00") })
        };
        // The first text channel takes the invite.
        let make = "POST /channels/301/invites";
        gateway.answers(make, "200 OK", invite("abc", 86_400, "2026-12-23"), None);
        let rules = LinkRules {
            expires: 1_000 + 86_000,
            limit: 5,
            ..LinkRules::default()
        };
        let made = accounts.make_link("dc-1", "dc-1:30", &rules).await;
        let made = made.expect("made");
        assert_eq!(
            (made.link.as_str(), made.limit, made.used),
            ("https://discord.gg/abc", 5, 1)
        );
        let asked = gateway.one();
        assert_eq!(asked.place, json!({ "location": "Guild Header" }));
        assert_eq!(
            asked.body,
            json!({ "max_age": 86_400, "max_uses": 5, "temporary": false, "flags": 0 })
        );
        for wrong in [
            LinkRules {
                limit: 3,
                ..LinkRules::default()
            },
            LinkRules {
                asks: true,
                ..LinkRules::default()
            },
        ] {
            let refused = accounts.make_link("dc-1", "dc-1:30", &wrong).await;
            assert!(refused.is_err());
        }

        gateway.answers(
            "GET /guilds/30/invites",
            "200 OK",
            json!([
                invite("old", 86_400, "2026-12-20"),
                invite("new", 86_400, "2026-12-22"),
                invite("ever", 0, "2026-12-19"),
            ]),
            None,
        );
        let links = accounts.invite_links("dc-1", "dc-1:30").await;
        let links = links.expect("links").into_iter();
        let links: Vec<_> = links.map(|link| link.link).collect();
        assert_eq!(
            links,
            ["ever", "new", "old"].map(|code| format!("https://discord.gg/{code}"))
        );
        gateway.one();

        gateway.answers("DELETE /invites/old", "200 OK", json!({}), None);
        let ended = accounts.end_link("dc-1", "dc-1:30", &links[2]).await;
        ended.expect("ended");
        assert_eq!(gateway.one().what, "DELETE /invites/old");
        over(accounts, &root).await;
    });
}

/// A captcha, a password and a long wait are said, and nothing is asked
/// twice.
#[test]
fn what_discord_puts_in_the_way_is_said() {
    block_on(async {
        let (gateway, accounts, root) = Gateway::with("stopped-server", Vec::new()).await;
        for (status, answer, says) in [
            (
                "400 Bad Request",
                json!({ "captcha_key": ["captcha-required"], "captcha_service": "hcaptcha" }),
                "captcha",
            ),
            (
                "401 Unauthorized",
                json!({ "message": "Two factor is required for this operation", "code": 60003,
                    "mfa": { "ticket": "t", "methods": [{ "type": "password" }] } }),
                "password",
            ),
            (
                "429 Too Many Requests",
                json!({ "message": "You are being rate limited.", "retry_after": 600.0,
                    "global": false }),
                "429",
            ),
        ] {
            gateway.answers("POST /guilds", status, answer, None);
            let made = accounts.new_forum("dc-1", "Den", None).await;
            let error = made.expect_err("stopped").to_string();
            assert!(error.contains(says), "{error}");
            gateway.one();
        }
        over(accounts, &root).await;
    });
}
