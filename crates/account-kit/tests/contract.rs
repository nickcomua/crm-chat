//! The network contract, through the trait and the scenarios' `Peer`, on the
//! in-memory network: what every network built on this crate gets.
#![cfg(feature = "testing")]

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use crm_chat_account_kit::fake::{Server, ACTION_PAGE, INVITE};
use crm_chat_core::{
    Activity, AuthStep, ChatPreview, Connection, Contact, EntityKind, FolderRules, LinkRules,
    LiveEvent, MediaKind, MemberFilter, Message, NewPoll, Receipt, SendOptions, Sending,
    SharedKind, Talk, Upload,
};
use crm_chat_network::peer::{AccountPeer, Conversation, Peer, PeerMedia};
use crm_chat_network::{
    vocabulary, BrowserIdentity, GhostRules, LoginMethod, Network, WindowLogin,
};

struct Pair {
    server: Server,
    root: PathBuf,
    a: Arc<dyn Network>,
    b: AccountPeer,
}

const DIRECT: Conversation = Conversation::Direct;

fn root() -> PathBuf {
    std::env::temp_dir().join(format!(
        "crm-chat-account-kit-{}-{}",
        std::process::id(),
        crm_chat_account_kit::files::random_hex(8)
    ))
}

async fn ready(network: &dyn Network, id: &str) {
    for _ in 0..500 {
        if network.connection(id).await.expect("open") == Connection::Ready {
            return;
        }
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    panic!("{id} did not connect");
}

async fn pair() -> Pair {
    let (server, root) = (Server::default(), root());
    Server::save(&root.join("one"), "a");
    Server::save(&root.join("two"), "b");
    let a: Arc<dyn Network> = Arc::new(server.accounts(&root.join("one")));
    let b: Arc<dyn Network> = Arc::new(server.accounts(&root.join("two")));
    for (network, id) in [(&a, "a"), (&b, "b")] {
        assert_eq!(network.restore().await.expect("restored").len(), 1);
        ready(network.as_ref(), id).await;
    }
    let b = AccountPeer::new("B", b, "b")
        .with_direct("b:a")
        .with_mention("@A");
    Pair { server, root, a, b }
}

impl Drop for Pair {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

impl Pair {
    async fn send(&self, text: &str) -> Message {
        self.a
            .send_message("a", "a:b", text, None, &SendOptions::default())
            .await
            .expect("sent")
    }

    /// A's messages with B once `done` holds.
    async fn until(&self, done: impl Fn(&[Message]) -> bool) -> Vec<Message> {
        for _ in 0..400 {
            let messages = self.a.messages("a", "a:b", None).await.expect("history");
            if done(&messages) {
                return messages;
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        panic!("it did not come");
    }

    async fn receipt(&self, wanted: Receipt) {
        for _ in 0..400 {
            let rows = self.a.chat_previews("a").await.expect("list");
            if rows.iter().any(|r| r.id == "a:b" && r.receipt == wanted) {
                return;
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        panic!("no {wanted:?} receipt");
    }

    async fn b_until(&self, done: impl Fn(&[Message]) -> bool) -> Vec<Message> {
        for _ in 0..400 {
            let messages = self.b.received(&DIRECT).await.expect("history");
            if done(&messages) {
                return messages;
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        panic!("it did not reach B");
    }
}

#[tokio::test]
async fn text_goes_both_ways_with_replies_and_receipts() {
    let pair = pair().await;
    let sent = pair.send("hello").await;
    assert!(sent.outgoing && sent.sending.is_none());
    pair.b_until(|all| all.iter().any(|m| m.text == "hello"))
        .await;
    pair.receipt(Receipt::Delivered).await;
    pair.b.read(&DIRECT).await.expect("read");
    pair.receipt(Receipt::Read).await;

    pair.b.reply(&DIRECT, "hello", "hi").await.expect("replied");
    let all = pair.until(|all| all.len() == 2).await;
    let reply = all[1].reply.as_ref().expect("a reply");
    assert_eq!(
        (reply.message_id.as_str(), reply.text.as_str()),
        (sent.id.as_str(), "hello")
    );
    assert_eq!(reply.sender, "You");
    let row = &pair.a.chat_previews("a").await.unwrap()[0];
    assert_eq!((row.unread, row.text.as_str()), (1, "hi"));
    pair.a
        .mark_read("a", "a:b", &[all[1].id.clone()])
        .await
        .expect("read");
    assert_eq!(pair.a.chat_previews("a").await.unwrap()[0].unread, 0);
}

#[tokio::test]
async fn edits_deletes_and_reactions_reach_the_other_side() {
    let pair = pair().await;
    pair.b.send(&DIRECT, "first").await.expect("sent");
    pair.b.send(&DIRECT, "second").await.expect("sent");
    pair.until(|all| all.len() == 2).await;
    pair.b
        .edit(&DIRECT, "first", "fixed")
        .await
        .expect("edited");
    let all = pair.until(|all| all[0].text == "fixed").await;
    assert!(all[0].edited);
    pair.a
        .react("a", "a:b", &all[0].id, "👍", true)
        .await
        .expect("reacted");
    let seen = pair
        .b_until(|all| all.iter().any(|m| !m.reactions.is_empty()))
        .await;
    let reaction = &seen[0].reactions[0];
    assert_eq!(
        (reaction.emoji.as_str(), reaction.count, reaction.chosen),
        ("👍", 1, false)
    );
    pair.b
        .delete(&DIRECT, "second", true)
        .await
        .expect("deleted");
    pair.until(|all| all.len() == 1).await;
    // Only one's own can go for everyone.
    let refused = pair
        .a
        .deletes()
        .expect("deletes")
        .delete_messages("a", "a:b", &[all[0].id.clone()], true)
        .await;
    assert!(refused.is_err());
}

#[tokio::test]
async fn formatting_goes_as_typed_and_stays_through_an_edit() {
    let pair = pair().await;
    let kinds = |message: &Message| {
        let kinds = message.entities.iter().map(|entity| entity.kind.clone());
        kinds.collect::<Vec<_>>()
    };
    let sent = pair.send("**bold** first").await;
    assert_eq!(
        (sent.text.as_str(), kinds(&sent)),
        ("bold first", vec![EntityKind::Bold])
    );
    let seen = pair.b_until(|all| all.len() == 1).await;
    assert_eq!(
        (&seen[0].text, &seen[0].entities),
        (&sent.text, &sent.entities)
    );
    let edits = pair.a.edits().expect("edits");
    let edited = edits
        .edit_message("a", "a:b", &sent.id, "**bold** ||second||")
        .await;
    let both = vec![EntityKind::Bold, EntityKind::Spoiler];
    assert_eq!(kinds(&edited.expect("edited")), both);
    let seen = pair.b_until(|all| all[0].text == "bold second").await;
    assert_eq!(kinds(&seen[0]), both);
}

#[tokio::test]
async fn a_mention_is_counted_until_the_group_is_read() {
    let pair = pair().await;
    let group = &pair.b;
    let g = Conversation::Group("Test group".into());
    group.send(&g, "@AB is nobody").await.expect("sent");
    group.send_mentioning_a(&g, "look").await.expect("sent");
    row_until(&pair, "a:g", |row| (row.unread, row.mentions) == (2, 1)).await;
    let all = pair.a.messages("a", "a:g", None).await.expect("history");
    let who = EntityKind::MentionName {
        user_id: "a".into(),
    };
    assert_eq!(
        (all[1].text.as_str(), &all[1].entities[0].kind),
        ("@A look", &who)
    );
    let ids: Vec<_> = all.into_iter().map(|message| message.id).collect();
    pair.a.mark_read("a", "a:g", &ids).await.expect("read");
    row_until(&pair, "a:g", |row| (row.unread, row.mentions) == (0, 0)).await;
}

#[tokio::test]
async fn an_album_is_one_message_of_several_rows() {
    let pair = pair().await;
    let upload = |name: &str, caption: &str| -> Upload {
        let upload = serde_json::json!({ "kind": "photo", "name": name, "data": "AQID", "caption": caption });
        serde_json::from_value(upload).expect("an upload")
    };
    let album = || {
        vec![
            upload("1.jpg", ""),
            upload("2.jpg", "**both**"),
            upload("3.jpg", ""),
        ]
    };
    let albums = pair.a.albums().expect("albums");
    let together = |rows: &[Message]| {
        let id = Some(rows[0].id.clone());
        assert!(
            rows.len() == 3 && rows.iter().all(|row| row.album == id),
            "{rows:?}"
        );
        let texts: Vec<_> = rows.iter().map(|row| row.text.clone()).collect();
        assert_eq!(texts, ["both", "", ""]);
    };
    together(&albums.send_album("a", "a:b", album()).await.expect("sent"));
    let seen = pair.b_until(|all| all.len() == 3).await;
    together(&seen);
    // Nor can one of its files be deleted alone, and that is said before.
    let second = seen[1].id.clone();
    let network = pair.b.network();
    let can = network.message_actions("b", "b:a", &second).await;
    let others = [seen[0].id.clone(), seen[2].id.clone()];
    assert_eq!(can.expect("actions").goes_with, others);
    let rows = pair.b.network().chat_previews("b").await.expect("rows");
    let row = rows.iter().find(|row| row.id == "b:a").expect("the chat");
    assert_eq!(row.unread, 1);
    // It fails whole, and goes again whole.
    pair.server.refuse(true);
    let failed = albums.send_album("a", "a:b", album()).await.expect("kept");
    assert!(failed
        .iter()
        .all(|row| matches!(row.sending, Some(Sending::Failed { .. }))));
    pair.server.refuse(false);
    let resend = pair.a.resending().expect("resends");
    resend
        .resend("a", "a:b", &[failed[1].id.clone()])
        .await
        .expect("again");
    pair.b_until(|all| all.len() == 6).await;
    let all = pair.until(|all| all.len() == 6).await;
    assert!(all.iter().all(|row| row.sending.is_none()));
    together(&all[3..]);
    let many = (0..5).map(|_| upload("1.jpg", "")).collect();
    assert!(albums.send_album("a", "a:b", many).await.is_err());
}

#[tokio::test]
async fn the_last_pin_that_is_still_there_is_shown() {
    let pair = pair().await;
    let first = pair.send("first").await;
    let second = pair.send("second").await;
    pair.b_until(|all| all.len() == 2).await;
    let pins = pair.a.message_pins().expect("pins");
    let shown = || async {
        let pin = pins.pinned_message("a", "a:b").await.expect("asked");
        pin.map(|message| (message.text, message.pinned))
    };
    assert_eq!(shown().await, None);
    for message in [&first, &second] {
        let done = pins.set_message_pinned("a", "a:b", &message.id, true).await;
        done.expect("pinned");
    }
    assert_eq!(shown().await, Some(("second".into(), true)));
    pair.b_until(|all| all.iter().all(|message| message.pinned))
        .await;
    let deletes = pair.a.deletes().expect("deletes");
    let gone = deletes
        .delete_messages("a", "a:b", &[second.id], true)
        .await;
    gone.expect("deleted");
    assert_eq!(shown().await, Some(("first".into(), true)));
    let off = pins.set_message_pinned("a", "a:b", &first.id, false).await;
    off.expect("taken off");
    assert_eq!(shown().await, None);
    pair.b_until(|all| all.iter().all(|message| !message.pinned))
        .await;
}

#[tokio::test]
async fn a_chats_timer_shows_on_both_sides() {
    let pair = pair().await;
    let timer = pair.a.auto_delete().expect("a timer");
    for after in [86_400, 0] {
        timer.set_auto_delete("a", "a:b", after).await.expect("set");
        for (network, id, chat) in [
            (pair.a.as_ref(), "a", "a:b"),
            (pair.b.network(), "b", "b:a"),
        ] {
            let mut tries = 0;
            loop {
                let rows = network.chat_previews(id).await.expect("rows");
                if rows
                    .iter()
                    .any(|row| row.id == chat && row.auto_delete == after)
                {
                    break;
                }
                tries += 1;
                assert!(tries < 400, "{chat} did not get {after}");
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
        }
    }
}

#[tokio::test]
async fn a_contact_is_sent_and_sent_on() {
    let pair = pair().await;
    let contacts = pair.a.contacts().expect("contacts");
    let known = contacts.contacts("a").await.expect("asked");
    assert_eq!([&*known[0].name, &*known[1].name], ["B", "Z"]);
    let row = contacts.contact_chat("a", &known[0]).await.expect("asked");
    assert_eq!(row.expect("a chat").id, "a:b");
    let options = SendOptions::default();
    assert!(contacts
        .send_contact("a", "a:b", &known[0], &options)
        .await
        .is_err());
    let ada = Contact {
        name: "Ada".into(),
        phones: vec!["+15550100".into()],
        user: "secret".into(),
    };
    let sent = contacts
        .send_contact("a", "a:b", &ada, &options)
        .await
        .expect("sent");
    assert_eq!(
        (sent.text.as_str(), sent.contacts[0].user.as_str()),
        ("👤 Ada", "")
    );
    pair.b_until(|all| all.len() == 1 && all[0].contacts == sent.contacts)
        .await;
    let forwards = pair.a.forwards().expect("forwards");
    let again = forwards
        .forward_messages("a", "a:b", &[sent.id], "a:g")
        .await;
    assert_eq!(again.expect("sent on")[0].contacts, sent.contacts);
}

#[tokio::test]
async fn a_group_is_come_into_by_its_link_and_kept_quiet_by_its_admin() {
    use crm_chat_core::{Closed, Joined, LinkTarget, MemberRight, Role};
    let pair = pair().await;
    let joining = pair.a.joining().expect("links");
    let link = joining.invite_link("a", "a:g").await.expect("a link");
    let open = |url: String| async move { joining.open_link("a", &url).await.expect("opened") };
    let LinkTarget::Invite { invite, chat } = open(link).await else {
        panic!("an invite");
    };
    assert_eq!(
        (invite.member, chat.expect("its chat").id),
        (true, "a:g".into())
    );
    let elsewhere = open("https://example.com".into()).await;
    assert_eq!(elsewhere, LinkTarget::External);
    let joined = joining
        .join_by_invite("a", &format!("{INVITE}new"))
        .await
        .expect("joined");
    let Joined::Joined { chat } = joined else {
        panic!("in at once");
    };
    assert_eq!((&*chat.id, &*chat.title), ("a:new", "new"));
    let asked = joining.join_by_invite("a", &format!("{INVITE}ask")).await;
    assert_eq!(asked, Ok(Joined::Requested));
    assert!(joining.create_chat("a", "News", "", true).await.is_err());

    let moderation = pair.a.moderation().expect("admins");
    let own = moderation.set_role("a", "a:g", "user:a", Role::Left).await;
    assert!(own.is_err());
    let quiet = moderation.set_refused("a", "a:g", &MemberRight::SENDING);
    quiet.await.expect("quiet");
    let told = moderation.group_rules("a", "a:g").await.expect("asked");
    assert_eq!(told.refused, MemberRight::SENDING);
    let one = pair.root.join("three");
    Server::save(&one, "b");
    let other = pair.server.accounts(&one);
    use crm_chat_network::Network as _;
    other.restore().await.expect("restored");
    ready(&other, "b").await;
    let rules = other.write_rules().expect("rules");
    let rule = rules.write_rule("b", "b:g").await.expect("asked");
    assert_eq!(rule.closed, Some(Closed::AdminsOnly));
    let rules = pair.a.write_rules().expect("rules");
    let rule = rules.write_rule("a", "a:g").await.expect("asked");
    assert_eq!(rule.closed, None);
}

#[tokio::test]
async fn who_can_be_named_and_who_reacted_are_told() {
    let pair = pair().await;
    let names = pair.a.name_people().expect("names");
    let found = names.mentionable("a", "a:g", "b").await.expect("asked");
    assert_eq!((&*found[0].user, &*found[0].insert), ("user:b", "@B"));
    let none = names.mentionable("a", "a:g", "x").await.expect("asked");
    assert!(none.is_empty());
    let direct = names.mentionable("a", "a:b", "").await.expect("asked");
    assert!(direct.is_empty());

    let sent = pair.send("hello").await;
    let react = pair.a.react("a", "a:b", &sent.id, "👍", true).await;
    react.expect("reacted");
    let who = pair.a.reactors().expect("reactors");
    let of = |emoji| who.who_reacted("a", "a:b", &sent.id, emoji, None);
    let page = of(None).await.expect("asked");
    assert_eq!((page.total, &*page.people[0].id), (1, "user:a"));
    assert_eq!(of(Some("🎉")).await.expect("asked").total, 0);
}

#[tokio::test]
async fn a_group_is_looked_after() {
    use crm_chat_core::Role;
    let pair = pair().await;
    let people = pair.a.members_of().expect("members");
    let names = |filter, query: &'static str| async move {
        let roster = people.members("a", "a:g", filter, query, None).await;
        let roster = roster.expect("asked").members;
        roster
            .into_iter()
            .map(|one| one.user.id)
            .collect::<Vec<_>>()
    };
    assert_eq!(names(MemberFilter::All, "").await, ["user:a", "user:b"]);
    assert_eq!(names(MemberFilter::Admins, "").await, ["user:a"]);
    assert_eq!(names(MemberFilter::Banned, "").await, ["user:z"]);
    assert!(names(MemberFilter::All, "nobody").await.is_empty());
    let own = people.own_role("a", "a:g").await.expect("asked");
    assert!(matches!(own, Role::Admin { .. }));

    let edit = pair.a.edit_chat().expect("edits");
    assert!(edit.edit_rule("a", "a:g").await.expect("asked").title);
    assert!(!edit.edit_rule("a", "a:b").await.expect("asked").title);
    assert!(edit.set_title("a", "a:g", " ").await.is_err());
    edit.set_title("a", "a:g", "Renamed").await.expect("named");
    let rows = pair.a.chat_previews("a").await.expect("list");
    assert!(rows.iter().any(|row| row.title == "Renamed"));

    let links = pair.a.invites().expect("links");
    let all = || async { links.invite_links("a", "a:g").await.expect("asked") };
    assert!(all().await.is_empty());
    let rules = |asks, limit| LinkRules {
        asks,
        limit,
        ..LinkRules::default()
    };
    assert!(links.make_link("a", "a:g", &rules(true, 5)).await.is_err());
    let made = links.make_link("a", "a:g", &rules(true, 0)).await;
    let made = made.expect("made");
    assert!(made.asks);
    links.end_link("a", "a:g", &made.link).await.expect("ended");
    assert_ne!(all().await[0].link, made.link);
    pair.server.knock("z");
    let asks = links.join_asks("a", "a:g").await.expect("asked");
    assert_eq!(asks[0].user.id, "user:z");
    let answer = links.answer_ask("a", "a:g", "user:z", true).await;
    answer.expect("let in");
    assert!(links.join_asks("a", "a:g").await.expect("asked").is_empty());
}

#[tokio::test]
async fn a_folder_holds_its_chats_until_it_is_deleted() {
    let pair = pair().await;
    pair.send("hello").await;
    let folders = pair.a.edit_folders().expect("folders");
    let rules = |title: &str| FolderRules {
        title: title.into(),
        chats: vec!["a:b".into()],
        ..FolderRules::default()
    };
    assert!(folders.save_folder("a", None, &rules(" ")).await.is_err());
    let work = folders.save_folder("a", None, &rules("Work")).await;
    let work = work.expect("made");
    let home = folders.save_folder("a", None, &rules("Home")).await;
    let home = home.expect("made");
    let of_b = || async {
        let rows = pair.a.chat_previews("a").await.expect("list");
        let row = rows.into_iter().find(|row| row.id == "a:b");
        row.expect("the chat").folders
    };
    assert_eq!(of_b().await, [work, home]);
    let ordered = folders.order_folders("a", &[home, work]).await;
    ordered.expect("ordered");
    assert_eq!(of_b().await, [home, work]);
    let told = folders.folder_rules("a", home).await;
    assert_eq!(told.expect("asked"), rules("Home"));
    // A page that opens now gets them first.
    let first = pair.a.updates("a", true).await.expect("events");
    let titles = first.iter().find_map(|event| match event {
        LiveEvent::Folders { folders } => Some(
            folders
                .iter()
                .map(|one| one.title.clone())
                .collect::<Vec<_>>(),
        ),
        _ => None,
    });
    assert_eq!(titles.expect("the folders"), ["Home", "Work"]);
    folders.delete_folder("a", home).await.expect("deleted");
    assert_eq!(of_b().await, [work]);
    assert!(folders.folder_rules("a", home).await.is_err());
}

#[tokio::test]
async fn a_note_on_a_person_and_the_groups_both_are_in() {
    let pair = pair().await;
    let related = pair.a.related().expect("related");
    let notes = pair.a.person_notes().expect("notes");
    let note = async || notes.person_note("a", "b").await.expect("asked");
    assert_eq!(note().await, "");
    let set = notes.set_person_note("a", "b", " tall ");
    set.await.expect("noted");
    assert_eq!(note().await, "tall");
    let set = notes.set_person_note("a", "b", "");
    set.await.expect("noted");
    assert_eq!(note().await, "");
    let common = related
        .common_groups("a", "a:b", None)
        .await
        .expect("asked");
    assert_eq!((common.total, &*common.chats[0].id), (1, "a:g"));
}

#[tokio::test]
async fn a_pack_is_added_and_its_sticker_sent() {
    let pair = pair().await;
    let stickers = pair.a.stickers().expect("stickers");
    pair.b
        .send_sticker(&DIRECT, "Test pack")
        .await
        .expect("sent");
    let came = |all: &[Message]| {
        let media = all.first().and_then(|message| message.media.as_ref());
        media.is_some_and(|media| media.kind == MediaKind::Sticker)
    };
    pair.until(came).await;
    assert!(stickers.sticker_packs("a").await.expect("asked").is_empty());
    let pack = stickers
        .sticker_pack_named("a", "Test pack")
        .await
        .expect("found");
    let install = |on| stickers.set_sticker_pack_installed("a", &pack.id, on);
    install(true).await.expect("added");
    let packs = stickers.sticker_packs("a").await.expect("asked");
    assert_eq!((packs.len(), packs[0].stickers.len()), (1, 0));

    let sticker = pack.stickers[0].clone();
    let sent = stickers
        .send_sticker("a", "a:b", sticker.clone(), None)
        .await
        .expect("sent");
    assert_eq!(sent.text, "");
    assert_eq!(sent.media.expect("a sticker").set_id, Some(pack.id.clone()));
    let recent = stickers.recent_stickers("a").await.expect("asked");
    assert_eq!(recent, vec![sticker.clone()]);
    // Sent on, it is still a sticker of the pack.
    let forwards = pair.a.forwards().expect("forwards");
    let again = forwards
        .forward_messages("a", "a:b", &[sent.id], "a:g")
        .await
        .expect("sent on");
    let again = again[0].media.as_ref().expect("a sticker");
    assert_eq!(again.set_id, Some(pack.id.clone()));

    install(false).await.expect("removed");
    assert!(stickers.sticker_packs("a").await.expect("asked").is_empty());
    let made_up = crm_chat_core::StickerItem {
        file_id: 9999,
        ..sticker
    };
    assert!(stickers
        .send_sticker("a", "a:b", made_up, None)
        .await
        .is_err());
}

#[tokio::test]
async fn a_poll_is_voted_in_by_both_and_closed() {
    let pair = pair().await;
    let polls = pair.a.polls().expect("polls");
    let new = NewPoll {
        question: "Colour?".into(),
        options: vec!["Red".into(), "Blue".into()],
        ..NewPoll::default()
    };
    let options = SendOptions::default();
    let sent = polls
        .send_poll("a", "a:b", &new, &options)
        .await
        .expect("sent");
    assert_eq!(sent.text, "Colour?");
    assert!(polls.vote("a", "a:b", &sent.id, &[0, 1]).await.is_err());
    assert!(polls.vote("a", "a:b", &sent.id, &[2]).await.is_err());
    polls.vote("a", "a:b", &sent.id, &[1]).await.expect("voted");
    let blue = |message: &Message, votes| {
        let poll = message.poll.as_ref();
        poll.is_some_and(|poll| poll.total == votes && poll.options[1].percent == 100)
    };
    pair.b_until(|all| all.len() == 1 && blue(&all[0], 1)).await;
    pair.b
        .vote(&DIRECT, "Colour?", "Blue")
        .await
        .expect("voted");
    pair.until(|all| blue(&all[0], 2)).await;
    let voters = polls
        .poll_voters("a", "a:b", &sent.id, 1)
        .await
        .expect("asked");
    assert_eq!((voters.len(), voters[0].as_str()), (2, "You"));
    // Taken back, and closed.
    polls
        .vote("a", "a:b", &sent.id, &[])
        .await
        .expect("taken back");
    polls.stop_poll("a", "a:b", &sent.id).await.expect("closed");
    let closed = |message: &Message| message.poll.as_ref().is_some_and(|poll| poll.closed);
    pair.b_until(|all| closed(&all[0]) && blue(&all[0], 1))
        .await;
    assert!(polls.vote("a", "a:b", &sent.id, &[0]).await.is_err());
    let may = pair
        .a
        .message_actions("a", "a:b", &sent.id)
        .await
        .expect("asked");
    assert!(!may.can_edit && may.can_delete_for_all);
    let forwards = pair.a.forwards().expect("forwards");
    assert!(!forwards
        .forwards_itself("a", "a:b", &sent.id)
        .await
        .expect("asked"));
}

#[tokio::test]
async fn an_admin_deletes_what_others_wrote() {
    let pair = pair().await;
    let g = Conversation::Group("Test group".into());
    pair.b.send(&g, "out").await.expect("sent");
    let one = || async { pair.a.messages("a", "a:g", None).await.expect("history") };
    let mut all = one().await;
    for _ in 0..400 {
        if !all.is_empty() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(5)).await;
        all = one().await;
    }
    let may = pair
        .a
        .message_actions("a", "a:g", &all[0].id)
        .await
        .expect("asked");
    assert!(may.can_delete_for_all && !may.can_edit);
    let deletes = pair.a.deletes().expect("deletes");
    let gone = deletes
        .delete_messages("a", "a:g", &[all[0].id.clone()], true)
        .await;
    gone.expect("deleted");
    for _ in 0..400 {
        if pair.b.view(&g).await.expect("history").messages.is_empty() {
            return;
        }
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    panic!("B still has it");
}

#[tokio::test]
async fn a_forwarded_message_keeps_its_text_and_says_so() {
    let pair = pair().await;
    pair.b
        .send(&DIRECT, "**keep** `**this**`")
        .await
        .expect("sent");
    let all = pair.until(|all| all.len() == 1).await;
    let forwards = pair.a.forwards().expect("forwards");
    assert!(forwards
        .forwards_itself("a", "a:b", &all[0].id)
        .await
        .expect("asked"));
    let ids = [all[0].id.clone()];
    let sent = forwards
        .forward_messages("a", "a:b", &ids, "a:g")
        .await
        .expect("sent");
    assert_eq!(
        (&sent[0].text, &sent[0].entities),
        (&all[0].text, &all[0].entities)
    );
    assert!(sent[0].outgoing && sent[0].forward.is_some());
    let g = Conversation::Group("Test group".into());
    for _ in 0..400 {
        let seen = pair.b.received(&g).await.expect("history");
        if let [message] = &seen[..] {
            assert_eq!(
                (message.text.as_str(), message.forward.is_some()),
                ("keep **this**", true)
            );
            return;
        }
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    panic!("it did not reach B");
}

#[tokio::test]
async fn files_arrive_whole_inline_and_in_parts() {
    let pair = pair().await;
    for size in [10, 500_000] {
        let bytes: Vec<u8> = (0..size).map(|n| (n % 251) as u8).collect();
        pair.b
            .send_media(
                &DIRECT,
                PeerMedia {
                    kind: MediaKind::Document,
                    name: format!("{size}.pdf"),
                    bytes: bytes.clone(),
                    caption: "look".into(),
                    duration: 0,
                },
            )
            .await
            .expect("sent");
        let all = pair
            .until(|all| {
                all.last()
                    .is_some_and(|m| m.media.as_ref().is_some_and(|f| f.size == size))
            })
            .await;
        let file = all.last().unwrap().media.clone().unwrap();
        assert_eq!(
            (file.mime.as_str(), file.caption.as_str()),
            ("application/pdf", "look")
        );
        let path = pair.a.file_path("a", file.file_id).await.expect("fetched");
        assert_eq!(std::fs::read(path).unwrap(), bytes);
    }
    // In parts, in order, then sent.
    let part = pair.a.upload_part("a", None, 0, "aGVs").await.unwrap();
    pair.a
        .upload_part("a", Some(&part), 3, "bG8=")
        .await
        .unwrap();
    assert!(pair
        .a
        .upload_part("a", Some("../../x"), 0, "")
        .await
        .is_err());
    let upload = serde_json::from_value(
        serde_json::json!({"kind": "document", "name": "n.txt", "part": part}),
    )
    .unwrap();
    let sent = pair.a.send_media("a", "a:b", upload).await.expect("sent");
    let file = pair.a.file("a", sent.media.unwrap().file_id).await.unwrap();
    assert_eq!(file, "aGVsbG8=");
}

#[tokio::test]
async fn a_refused_message_stays_and_can_be_sent_again() {
    let pair = pair().await;
    pair.server.refuse(true);
    let failed = pair.send("again").await;
    assert!(matches!(
        failed.sending,
        Some(Sending::Failed { retry: true, .. })
    ));
    let resend = pair.a.resending().expect("resends");
    pair.server.refuse(false);
    resend
        .resend("a", "a:b", std::slice::from_ref(&failed.id))
        .await
        .expect("sent again");
    let all = pair.until(|all| all.len() == 1).await;
    assert!(all[0].sending.is_none() && all[0].id != failed.id);
    let events = pair.a.updates("a", true).await.unwrap();
    assert!(events.iter().any(|event| matches!(
        event, LiveEvent::Sent { old_id, .. } if *old_id == failed.id)));
}

#[tokio::test]
async fn what_came_while_away_is_caught_up_once() {
    let pair = pair().await;
    pair.a.updates("a", true).await.unwrap();
    pair.a.close().await;
    assert!(pair.a.updates("a", false).await.is_err());
    pair.b.send(&DIRECT, "while away").await.expect("sent");
    pair.a.restore().await.expect("restored");
    ready(pair.a.as_ref(), "a").await;
    pair.until(|all| all.iter().any(|m| m.text == "while away"))
        .await;
    pair.server.drop_connection("a");
    let waited = pair.a.updates("a", false).await.unwrap();
    assert!(!waited.is_empty());
    pair.b.send(&DIRECT, "after the drop").await.expect("sent");
    let all = pair.until(|all| all.len() == 2).await;
    assert_eq!(all[1].text, "after the drop");
}

async fn connection(pair: &Pair, wanted: Connection) {
    for _ in 0..1000 {
        if pair.a.connection("a").await.expect("open") == wanted {
            return;
        }
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    panic!("the connection is not {wanted:?}");
}

#[tokio::test]
async fn what_is_written_without_a_network_goes_out_once_in_order() {
    let pair = pair().await;
    pair.a.lose_network("a", true).await.expect("lost");
    connection(&pair, Connection::WaitingForNetwork).await;
    for text in ["one", "never", "two", "three"] {
        let sent = pair.send(text).await;
        assert_eq!(sent.sending, Some(Sending::Pending), "{text}");
        if text == "never" {
            let gone = pair.a.deletes().expect("deletes");
            gone.delete_messages("a", "a:b", &[sent.id], false)
                .await
                .expect("deleted");
        }
    }
    pair.b.send(&DIRECT, "meanwhile").await.expect("sent");
    let all = pair.a.messages("a", "a:b", None).await.unwrap();
    assert!(all.iter().all(|m| m.text != "meanwhile"));
    pair.a.lose_network("a", false).await.expect("back");
    connection(&pair, Connection::Ready).await;
    pair.send("after").await;
    pair.until(|all| all.len() == 5 && all.iter().all(|m| m.sending.is_none()))
        .await;
    let got = |all: &[Message]| -> Vec<String> {
        let came = all.iter().filter(|m| !m.outgoing);
        came.map(|m| m.text.clone()).collect()
    };
    let came = pair.b_until(|all| got(all).len() >= 4).await;
    assert_eq!(got(&came), ["one", "two", "three", "after"]);
}

#[tokio::test]
async fn what_is_read_without_a_network_is_told_once_there_is_one() {
    let pair = pair().await;
    pair.b.send(&DIRECT, "read me").await.expect("sent");
    let all = pair.until(|all| all.len() == 1).await;
    pair.a.lose_network("a", true).await.expect("lost");
    connection(&pair, Connection::WaitingForNetwork).await;
    let ids = [all[0].id.clone()];
    pair.a.mark_read("a", "a:b", &ids).await.expect("read");
    let row = &pair.a.chat_previews("a").await.unwrap()[0];
    assert_eq!(row.unread, 0);
    let told = || async {
        let rows = pair.b.network().chat_previews("b").await.expect("list");
        rows.iter()
            .any(|row| row.id == "b:a" && row.receipt == Receipt::Read)
    };
    assert!(!told().await);
    pair.a.lose_network("a", false).await.expect("back");
    for _ in 0..1000 {
        if told().await {
            return;
        }
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    panic!("B was not told");
}

#[tokio::test]
async fn what_was_read_is_not_told_once_ghost_mode_is_on() {
    let pair = pair().await;
    pair.b.send(&DIRECT, "read me").await.expect("sent");
    let all = pair.until(|all| all.len() == 1).await;
    pair.a.lose_network("a", true).await.expect("lost");
    connection(&pair, Connection::WaitingForNetwork).await;
    let ids = [all[0].id.clone()];
    pair.a.mark_read("a", "a:b", &ids).await.expect("read");
    // With this person only.
    let rules: GhostRules = Arc::new(|chat| chat == "a:b");
    pair.a.ghost_rules("a", rules);
    pair.a.lose_network("a", false).await.expect("back");
    connection(&pair, Connection::Ready).await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(pair.server.read_marks(), 0);
}

/// In ghost mode a chat is read for its owner, by this device, and nobody else
/// is told: not later either.
#[tokio::test]
async fn what_is_read_privately_is_read_here_and_told_to_nobody() {
    let pair = pair().await;
    for text in ["one", "two"] {
        pair.b.send(&DIRECT, text).await.expect("sent");
    }
    let all = pair.until(|all| all.len() == 2).await;
    let rules: GhostRules = Arc::new(|_| true);
    pair.a.ghost_rules("a", rules);
    let quiet = pair.a.private_reading().expect("privateReading");
    row_until(&pair, "a:b", |row| row.unread == 2).await;
    // Up to a message, then all of it, a mark made by hand too.
    let first = [all[0].id.clone()];
    quiet
        .read_privately("a", "a:b", &first)
        .await
        .expect("read");
    row_until(&pair, "a:b", |row| row.unread < 2).await;
    quiet.read_privately("a", "a:b", &[]).await.expect("read");
    row_until(&pair, "a:b", |row| row.unread == 0).await;
    let marks = pair.a.mark_unread().expect("marks");
    marks
        .set_chat_read("a", "a:b", false)
        .await
        .expect("marked");
    row_until(&pair, "a:b", |row| row.marked_unread).await;
    quiet.read_privately("a", "a:b", &[]).await.expect("read");
    row_until(&pair, "a:b", |row| !row.marked_unread).await;
    pair.b.send(&DIRECT, "three").await.expect("sent");
    row_until(&pair, "a:b", |row| row.unread == 1).await;
    pair.a.ghost_rules("a", Arc::new(|_| false));
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(pair.server.read_marks(), 0);
}

#[tokio::test]
async fn a_login_ended_elsewhere_is_said_and_keeps_its_chats() {
    let pair = pair().await;
    pair.send("kept").await;
    pair.server.log_out("a");
    for _ in 0..200 {
        if pair.a.connection("a").await.unwrap() == Connection::LoggedOut {
            break;
        }
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    assert_eq!(pair.a.connection("a").await.unwrap(), Connection::LoggedOut);
    assert_eq!(pair.a.messages("a", "a:b", None).await.unwrap().len(), 1);
    pair.a.logout("a").await.expect("forgotten");
    assert!(pair.a.restore().await.unwrap().is_empty());
}

#[tokio::test]
async fn an_answer_is_proven_and_silence_only_by_the_whole_chat() {
    let pair = pair().await;
    pair.b.send_text(&DIRECT, "hello").await.expect("sent");
    pair.until(|messages| messages.len() == 1).await;
    let talk = || async { pair.a.talk("a", "a:b").await.unwrap().talk };
    assert_eq!(talk().await, Talk::Unanswered);
    pair.send("hi").await;
    assert_eq!(talk().await, Talk::Answered);
    // Longer than is read for it: nobody knows.
    pair.server.old_messages(400);
    let long = pair.a.talk("a", "a:g").await.unwrap();
    assert_eq!(long.talk, Talk::Unknown);
}

#[tokio::test]
async fn history_pages_back_to_the_first_message() {
    let pair = pair().await;
    pair.server.old_messages(75);
    let mut seen = Vec::new();
    let mut before: Option<String> = None;
    loop {
        let page = pair
            .a
            .messages("a", "a:g", before.as_deref())
            .await
            .unwrap();
        let Some(first) = page.first() else { break };
        before = Some(first.id.clone());
        assert!(page[0].sender.as_ref().is_some_and(|s| s.name == "B"));
        seen.splice(0..0, page.into_iter().map(|m| m.text));
        assert!(seen.len() <= 75);
    }
    assert_eq!(
        seen,
        (1..=75).map(|n| format!("old {n}")).collect::<Vec<_>>()
    );
    // Old messages are not news.
    assert!(!pair
        .a
        .updates("a", true)
        .await
        .unwrap()
        .iter()
        .any(|event| matches!(event, LiveEvent::Message { .. })));
}

#[tokio::test]
async fn typing_shows_who() {
    let pair = pair().await;
    pair.a.updates("a", true).await.unwrap();
    let group = Conversation::Group("Test group".into());
    pair.b
        .typing(&group, Activity::Typing)
        .await
        .expect("typed");
    let events = pair.a.updates("a", false).await.unwrap();
    assert!(events.iter().any(|event| matches!(event,
        LiveEvent::Activity(activity) if activity.chat_id == "a:g" && activity.name == "B")));
}

#[tokio::test]
async fn search_and_jump_use_what_is_here() {
    let pair = pair().await;
    for n in 0..60 {
        pair.send(&format!("needle {n}")).await;
    }
    let search = pair.a.search().expect("searches");
    let found = search.search_messages("a", "needle 7").await.unwrap();
    assert_eq!(found.len(), 1);
    let around = pair
        .a
        .jump()
        .expect("jumps")
        .messages_around("a", "a:b", &found[0].message.id)
        .await
        .unwrap();
    assert!(around.iter().any(|m| m.text == "needle 0"));
    assert!(around.iter().any(|m| m.text == "needle 20"));
    assert_eq!(search.search_chats("a", "test gr").await.unwrap().len(), 1);
}

#[tokio::test]
async fn a_qr_login_ends_in_an_account() {
    let (server, root) = (Server::default(), root());
    let network: Arc<dyn Network> = Arc::new(server.accounts(&root));
    let step = network.begin_login("new", LoginMethod::Qr).await.unwrap();
    assert!(matches!(step, AuthStep::Qr { ref link, .. } if link == "fake:scan-me"));
    assert!(network.restore().await.unwrap().is_empty(), "not in yet");
    server.approve();
    let mut account = None;
    for _ in 0..200 {
        if let AuthStep::Authorized { account: done } = network.poll("new").await.unwrap() {
            account = Some(done);
            break;
        }
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    assert_eq!(account.expect("logged in").title, "New");
    assert!(network.begin_login("new", LoginMethod::Qr).await.is_err());
    // A login given up leaves nothing.
    network.logout("new").await.unwrap();
    assert!(network.poll("new").await.is_err());
    network.close().await;
    let _ = std::fs::remove_dir_all(root);
}

/// The page polls on after a failure: the reason must not give way to
/// another error.
#[tokio::test]
async fn a_failed_login_keeps_its_reason_until_it_begins_anew() {
    let (server, root) = (Server::default(), root());
    let network: Arc<dyn Network> = Arc::new(server.accounts(&root));
    network.begin_login("new", LoginMethod::Qr).await.unwrap();
    server.refuse(true);
    let mut failed = None;
    for _ in 0..200 {
        if let Err(why) = network.poll("new").await {
            failed = Some(why.to_string());
            break;
        }
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    assert_eq!(failed.as_deref(), Some("Too many devices"));
    let again = network.poll("new").await.unwrap_err();
    assert_eq!(again.to_string(), "Too many devices");
    server.refuse(false);
    let step = network.begin_login("new", LoginMethod::Qr).await.unwrap();
    assert!(matches!(step, AuthStep::Qr { .. }));
    assert!(network.poll("new").await.is_ok());
    network.close().await;
    let _ = std::fs::remove_dir_all(root);
}

/// The login window, at `url`.
fn window(url: &str) -> WindowLogin {
    WindowLogin {
        url: url.into(),
        cookies: Vec::new(),
        identity: BrowserIdentity {
            user_agent: "test".into(),
            client_hints: Vec::new(),
            accept_language: "en".into(),
            time_zone: String::new(),
        },
        stored: Default::default(),
        late: false,
    }
}

/// Polls `id` until `done` says so of its step.
async fn step_until(network: &dyn Network, id: &str, done: impl Fn(&Step) -> bool) -> Step {
    for _ in 0..200 {
        let step = network.poll(id).await;
        if done(&step) {
            return step;
        }
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    panic!("{id} never got there");
}

type Step = crm_chat_network::Result<AuthStep>;

#[tokio::test]
async fn a_window_login_goes_on_with_an_emoji_on_the_phone() {
    let (server, root) = (Server::default(), root());
    let network: Arc<dyn Network> = Arc::new(server.accounts(&root));
    server.with_window();
    let shown = |step: &Step| matches!(step, Ok(AuthStep::Emoji { emoji, .. }) if emoji == "🦊");
    let begin = || async {
        let step = network.begin_login("w", LoginMethod::Window).await;
        assert!(matches!(step, Ok(AuthStep::Window { .. })));
        let still = network.finish_window("w", window(ACTION_PAGE)).await;
        assert_eq!(still.unwrap(), None);
        let through = network.finish_window("w", window("https://in")).await;
        assert!(matches!(through, Ok(Some(AuthStep::Emoji { .. }))));
        step_until(&*network, "w", shown).await.unwrap();
        // A second look at the window starts nothing over.
        let again = network.finish_window("w", window("https://in")).await;
        assert!(shown(&again.map(|step| step.expect("under way"))));
    };
    begin().await;
    server.tap(false);
    step_until(&*network, "w", Result::is_err)
        .await
        .unwrap_err();
    // Said for as long as the page asks, and nothing is left of the login.
    let error = network.poll("w").await.unwrap_err();
    assert_eq!(error.to_string(), "Another emoji was tapped");
    assert!(!root.join("w").exists());
    // Given up: nothing is left either.
    begin().await;
    network.logout("w").await.unwrap();
    assert!(!root.join("w").exists());
    begin().await;
    server.tap(true);
    let step = step_until(&*network, "w", |step| {
        matches!(step, Ok(AuthStep::Authorized { .. }))
    });
    step.await.unwrap();
    network.close().await;
    let _ = std::fs::remove_dir_all(root);
}

/// Logs `id` in on `network`; the account that came of it.
async fn log_in(network: &dyn Network, id: &str) -> crm_chat_core::Account {
    let mut step = network.begin_login(id, LoginMethod::Qr).await.unwrap();
    for _ in 0..200 {
        if let AuthStep::Authorized { account } = step {
            return account;
        }
        tokio::time::sleep(Duration::from_millis(5)).await;
        step = network.poll(id).await.unwrap();
    }
    panic!("{id} did not log in");
}

#[tokio::test]
async fn a_login_of_the_same_user_renews_the_account() {
    let (server, root) = (Server::default(), root());
    let network: Arc<dyn Network> = Arc::new(server.accounts(&root));
    server.approve();
    let first = log_in(&*network, "first").await;
    assert_eq!((first.id.as_str(), first.user.as_str()), ("first", "new"));
    std::fs::create_dir_all(root.join("first/files")).unwrap();
    std::fs::write(root.join("first/files/kept"), "kept").unwrap();
    let again = log_in(&*network, "again").await;
    assert_eq!((again.id.as_str(), again.user.as_str()), ("first", "new"));
    ready(&*network, "first").await;
    // The page asks for the login it began.
    assert!(matches!(
        network.poll("again").await.unwrap(),
        AuthStep::Authorized { account } if account.id == "first"
    ));
    assert!(root.join("first/files/kept").exists());
    assert!(!root.join("again").exists());
    network.close().await;
    let restarted: Arc<dyn Network> = Arc::new(server.accounts(&root));
    let accounts = restarted.restore().await.unwrap();
    assert_eq!(accounts.len(), 1);
    restarted.close().await;
    let _ = std::fs::remove_dir_all(root);
}

#[tokio::test]
async fn capabilities_follow_the_features() {
    let pair = pair().await;
    let has = pair.a.capabilities();
    for name in [
        vocabulary::EDIT,
        vocabulary::DELETE,
        vocabulary::TYPING,
        vocabulary::MUTE,
        vocabulary::SEARCH,
        vocabulary::JUMP,
        vocabulary::RESEND,
        vocabulary::POLLS,
    ] {
        assert!(has.has(name), "{name}");
    }
    assert!(!has.has(vocabulary::SCHEDULED));
}

/// The network wants the person on its own site first: the account holds
/// still, over a restart too, until the person says it is done.
#[tokio::test]
async fn an_account_holds_still_while_the_network_wants_the_person() {
    let pair = pair().await;
    pair.server.ask_person("a", true);
    let paused = |network: Arc<dyn Network>| async move {
        for _ in 0..500 {
            if network.connection("a").await.ok() == Some(Connection::ActionRequired) {
                return;
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        panic!("not paused");
    };
    paused(pair.a.clone()).await;
    let events = pair.a.updates("a", true).await.unwrap();
    assert!(events.iter().any(|event| matches!(
        event, LiveEvent::Trouble { page: Some(page), .. } if page == ACTION_PAGE)));
    let runs = pair.server.runs();
    let failed = pair.send("meanwhile").await;
    assert!(matches!(&failed.sending,
        Some(Sending::Failed { error, retry: true }) if error.contains("paused")));
    // A changed network is no reason to look.
    pair.a.network_changed("a").await.unwrap();
    tokio::time::sleep(Duration::from_millis(50)).await;
    assert_eq!(pair.server.runs(), runs);
    // Nor is a restart of the app.
    pair.a.close().await;
    let again: Arc<dyn Network> = Arc::new(pair.server.accounts(&pair.root.join("one")));
    again.restore().await.unwrap();
    paused(again.clone()).await;
    assert_eq!(pair.server.runs(), runs);
    // Said too early: it looks once, and holds still again.
    again.try_again("a").await.unwrap();
    while pair.server.runs() == runs {
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    paused(again.clone()).await;
    pair.server.ask_person("a", false);
    again.try_again("a").await.unwrap();
    ready(&*again, "a").await;
    let events = again.updates("a", true).await.unwrap();
    assert!(matches!(
        events.iter().rev().find(|event| matches!(event, LiveEvent::Trouble { .. })),
        Some(LiveEvent::Trouble { text, page: None }) if text.is_empty()));
    again.close().await;
}

/// The person says it is done in the moment the answer to a look comes, and
/// that answer is from before: the app looks once more, and only once.
#[tokio::test]
async fn who_is_done_as_a_look_ends_is_not_left_waiting() {
    let pair = pair().await;
    pair.server.ask_person("a", true);
    let is = |wanted: Connection| {
        let network = pair.a.clone();
        async move {
            for _ in 0..500 {
                if network.connection("a").await.ok() == Some(wanted) {
                    return;
                }
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
            panic!("not {wanted:?}");
        }
    };
    is(Connection::ActionRequired).await;
    let mut run = pair.server.runs();
    pair.server.answer_up_to(run);
    pair.a.try_again("a").await.unwrap();
    // Which of the two the account hears first is a matter of luck.
    for round in 0..40 {
        run += 1;
        for _ in 0..200 {
            if pair.server.runs() >= run {
                break;
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        assert_eq!(pair.server.runs(), run, "looks, round {round}");
        pair.server.answer_up_to(run);
        for _ in 0..3 {
            pair.a.try_again("a").await.unwrap();
        }
    }
    // The last one is answered, and nobody asks again.
    run += 1;
    pair.server.answer_up_to(run);
    is(Connection::ActionRequired).await;
    tokio::time::sleep(Duration::from_millis(100)).await;
    is(Connection::ActionRequired).await;
    assert_eq!(pair.server.runs(), run);
    pair.a.close().await;
}

/// The live rows of a chat, until one is as `wanted`.
async fn row_until(pair: &Pair, chat: &str, wanted: impl Fn(&ChatPreview) -> bool) {
    let changed = async {
        loop {
            for event in pair.a.updates("a", false).await.expect("events") {
                if matches!(&event, LiveEvent::Preview { preview } if preview.id == chat && wanted(preview))
                {
                    return;
                }
            }
        }
    };
    // Nothing said is a long wait in `updates`: not one for each try.
    let in_time = tokio::time::timeout(Duration::from_secs(60), changed).await;
    assert!(in_time.is_ok(), "the row of {chat} did not change");
}

async fn listed(pair: &Pair, chat: &str) -> bool {
    let rows = pair.a.chat_previews("a").await.expect("rows");
    rows.iter().any(|row| row.id == chat)
}

#[tokio::test]
async fn a_deleted_chat_goes_until_something_new_is_said() {
    let pair = pair().await;
    pair.b.send(&DIRECT, "old").await.expect("sent");
    pair.until(|all| all.len() == 1).await;
    let delete = pair.a.delete_chats().expect("deletes");
    assert!(delete.delete_chat("a", "a:b", true).await.is_err());
    assert!(listed(&pair, "a:b").await, "not for both here: untouched");
    delete.delete_chat("a", "a:b", false).await.expect("gone");
    row_until(&pair, "a:b", |row| row.order == "0").await;
    assert!(!listed(&pair, "a:b").await);
    pair.b.send(&DIRECT, "new").await.expect("sent");
    let all = pair.until(|all| !all.is_empty()).await;
    assert_eq!(
        all.iter().map(|m| m.text.as_str()).collect::<Vec<_>>(),
        ["new"]
    );
    assert!(listed(&pair, "a:b").await);
}

#[tokio::test]
async fn a_chat_is_pinned_and_marked_unread() {
    let pair = pair().await;
    pair.b.send(&DIRECT, "hi").await.expect("sent");
    pair.until(|all| all.len() == 1).await;
    let pin = pair.a.pin_chats().expect("pins");
    pin.set_pinned("a", "a:b", true, false)
        .await
        .expect("pinned");
    row_until(&pair, "a:b", |row| row.pinned).await;
    let mark = pair.a.mark_unread().expect("marks");
    mark.set_chat_read("a", "a:b", true).await.expect("read");
    mark.set_chat_read("a", "a:b", false).await.expect("marked");
    row_until(&pair, "a:b", |row| row.marked_unread && row.unread == 0).await;
}

#[tokio::test]
async fn people_are_found_and_written_to() {
    let pair = pair().await;
    let people = pair.a.people().expect("people");
    assert!(people
        .find_people("a", "  ")
        .await
        .expect("none")
        .is_empty());
    let found = people.find_people("a", "zoe").await.expect("found");
    assert_eq!(found[0].chat_id.as_deref(), Some("a:zoe"));
    let row = people.person_chat("a", "zoe").await.expect("a chat");
    assert_eq!((row.id.as_str(), row.title.as_str()), ("a:zoe", "ZOE"));
    let person = people.person_of_chat("a", "a:zoe").await.expect("asked");
    assert_eq!(person.expect("someone").user, "zoe");
}

#[tokio::test]
async fn a_group_is_made_and_left() {
    let pair = pair().await;
    let groups = pair.a.group_admin().expect("groups");
    assert_eq!(groups.own_user_id("a").await.expect("me"), "a");
    let made = groups.create_group("a", "trip", &["b".into()]).await;
    let chat = made.expect("made");
    assert_eq!(chat.title, "trip");
    assert!(listed(&pair, &chat.id).await);
    groups.leave_group("a", &chat.id).await.expect("left");
    assert!(!listed(&pair, &chat.id).await);
}

#[tokio::test]
async fn stories_are_shown_without_becoming_chats() {
    let pair = pair().await;
    let stories = pair.a.story_feed().expect("stories");
    let authors = stories.story_authors("a").await.expect("authors");
    let order: Vec<&str> = authors.iter().map(|a| a.person.user.as_str()).collect();
    assert_eq!(order, ["c", "b"], "the newest first");
    let story = &stories.stories("a", "c").await.expect("stories")[0];
    assert_eq!(story.message.text, "a day out");
    assert!(!listed(&pair, "a:c").await);
}

#[tokio::test]
async fn a_profile_has_what_was_shared() {
    let pair = pair().await;
    for text in [
        "see https://example.org/1",
        "no link",
        "https://example.org/2",
    ] {
        pair.b.send(&DIRECT, text).await.expect("sent");
    }
    pair.until(|all| all.len() == 3).await;
    let profile = pair.a.profiles().expect("profiles");
    let links = profile
        .shared_media("a", "a:b", SharedKind::Links, None, None)
        .await;
    let links = links.expect("links").messages;
    assert_eq!(links.len(), 2);
    assert_eq!(links[0].text, "https://example.org/2", "the newest first");
    let counts = profile
        .shared_counts("a", "a:b", None)
        .await
        .expect("counts");
    assert!(counts
        .iter()
        .any(|c| c.kind == SharedKind::Links && c.count == 2));
}

#[tokio::test]
async fn a_message_whose_timer_ran_out_stays_marked_expired() {
    let pair = pair().await;
    pair.b.send(&DIRECT, "soon gone").await.expect("sent");
    pair.b.send(&DIRECT, "stays").await.expect("sent");
    let id = pair.until(|all| all.len() == 2).await[0].id.clone();
    let _ = pair.a.updates("a", true).await.expect("updates");
    pair.server.expire("a", "b", &id);
    let all = pair.until(|all| all[0].expired).await;
    assert_eq!(all[0].text, "soon gone");
    assert!(all[0].deleted && !all[1].expired && !all[1].deleted);
    let told = pair.a.updates("a", false).await.expect("updates");
    assert!(
        told.iter().any(|event| matches!(
            event,
            LiveEvent::Deleted { message_ids, kept, expired, .. }
                if *message_ids == [id.clone()] && kept == message_ids && expired == message_ids
        )),
        "{told:?}"
    );
    // Nobody else has it any more: it is only for this device to delete.
    let deletes = pair.a.deletes().expect("deletes");
    deletes
        .delete_messages("a", "a:b", &[id], true)
        .await
        .expect("deleted here");
    assert_eq!(pair.until(|all| all.len() == 1).await[0].text, "stays");
}
