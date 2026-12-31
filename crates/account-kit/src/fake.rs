//! An in-memory network for the tests of what this crate does for every
//! network: people named by their directory (`a`, `b`), one chat between
//! each two and one group, over a [`Server`] both share.

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::{Arc, Mutex};

use crm_chat_core::{
    Activity, ChatKind, Contact, EditRule, Entity, FolderRules, GroupRules, InviteInfo, InviteLink,
    MediaKind, MemberFilter, MemberRight, Network, Person, Reach, Role, Sender, StickerItem,
    StickerPack, StickerSpec, Story, StoryAuthor, WriteRule,
};
use crm_chat_network::{Error, LoginKind, LoginMethod, LoginPage, Markup, Result, WindowLogin};
use serde_json::json;
use tokio::sync::{mpsc, watch};

use crate::care::EVERY_RIGHT;
use crate::folders::Folder;
use crate::model::{Media, Message, Reaction, Reply};
use crate::polls::Vote;
use crate::protocol::{
    async_trait, Client, DeleteScope, End, Features, Identity, LoginDesk, Outgoing, Protocol, Sent,
};
use crate::{files, Hub};

const FEATURES: Features = Features {
    login: &[LoginKind::Qr],
    sendable: &[
        MediaKind::Photo,
        MediaKind::Voice,
        MediaKind::Document,
        MediaKind::Sticker,
    ],
    upload_limit: Some(1_000_000),
    markup: Markup::Signal,
    mentions: true,
    album: 4,
    view_once: true,
    contacts: true,
    polls: true,
    stickers: Some(StickerSpec::PICTURE),
    forward: true,
    edit: true,
    delete: Some(DeleteScope::Everyone),
    typing: true,
    mute: true,
    archive: true,
    read_receipts: true,
    delivery_receipts: true,
    pin_messages: true,
    service_lines: true,
    whole_history: true,
    auto_delete: true,
    pin: true,
    mark_unread: true,
    delete_chat: true,
    requests: true,
    groups: true,
    invites: true,
    link_hosts: &["fake.example/join"],
    moderation: true,
    group_care: true,
    who_reacted: true,
    write_rules: true,
    folders: true,
    related: true,
    person_notes: true,
    people: true,
    stories: true,
    ..Features::NONE
};

/// Where the fake network sends the person.
pub const ACTION_PAGE: &str = "https://fake.example/checkpoint";

/// Its invite links, before the chat's name.
pub const INVITE: &str = "https://fake.example/join/";

/// What travels between two clients.
#[derive(Debug, Clone)]
enum Wire {
    Message(Box<Message>, Option<Vec<u8>>),
    Edited(String, String, Vec<Entity>),
    Deleted(Vec<String>),
    Pinned(String, bool),
    Timer(i32),
    Voted(String, Vote),
    Closed(String),
    /// The messages' timers ran out.
    Expired(Vec<String>),
    Reacted(String, Option<String>),
    Read(i64),
    Delivered(i64),
    Typing(Activity),
    /// Something new is in the log.
    News,
    Drop,
    LogOut,
    /// Something to do on the network's site first.
    Ask,
}

#[derive(Default)]
struct World {
    clock: i64,
    /// When the newest message was sent.
    newest: i64,
    /// Everything sent, for a client that was away: who, chat, what.
    log: Vec<(String, String, Wire)>,
    online: BTreeMap<String, mpsc::UnboundedSender<Wire>>,
    seen: BTreeMap<String, usize>,
    files: BTreeMap<String, Vec<u8>>,
    history: Vec<Message>,
    /// The group's link: which one it is, and whether an admin lets each one in.
    link: Option<(usize, bool)>,
    /// Who asks to come into the group.
    knocks: Vec<String>,
    /// Only admins write in the group.
    quiet: bool,
    /// The notes on people: whose, on whom.
    notes: BTreeMap<(String, String), String>,
    /// Who added the network's one sticker pack.
    packs: std::collections::BTreeSet<String>,
    refuse: bool,
    approved: bool,
    /// The phone's answer to the emoji: the right one, or another.
    tapped: Option<bool>,
    /// Whether the network has a login window.
    page: bool,
    asks: bool,
    /// How often a client connected.
    runs: usize,
    /// The connections up to this one are answered, once it is set; the
    /// later ones wait.
    answered: Option<watch::Sender<usize>>,
}

/// The network both sides are on.
#[derive(Clone, Default)]
pub struct Server(Arc<Mutex<World>>);

impl Server {
    fn world(&self) -> std::sync::MutexGuard<'_, World> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Sends, read marks and logins fail while on.
    pub fn refuse(&self, on: bool) {
        self.world().refuse = on;
    }

    /// The phone approves the login being shown.
    pub fn approve(&self) {
        self.world().approved = true;
    }

    /// The network has a login window, which goes on with an emoji.
    pub fn with_window(&self) {
        self.world().page = true;
    }

    /// The person taps an emoji on the phone: the right one, or another.
    pub fn tap(&self, right: bool) {
        self.world().tapped = Some(right);
    }

    /// How many read marks reached the network.
    pub fn read_marks(&self) -> usize {
        let world = self.world();
        let marks = world.log.iter();
        marks
            .filter(|(_, _, wire)| matches!(wire, Wire::Read(_)))
            .count()
    }

    pub fn drop_connection(&self, who: &str) {
        self.tell(who, Wire::Drop);
    }

    /// The person ends this login from their phone.
    pub fn log_out(&self, who: &str) {
        self.tell(who, Wire::LogOut);
    }

    /// The timer of a message in the chat of `who` with `with` ran out.
    pub fn expire(&self, who: &str, with: &str, id: &str) {
        self.publish(
            with,
            &format!("{who}<{with}"),
            Wire::Expired(vec![id.to_owned()]),
        );
    }

    /// The network wants the person first, until `on` is false.
    pub fn ask_person(&self, who: &str, on: bool) {
        self.world().asks = on;
        if on {
            self.tell(who, Wire::Ask);
        }
    }

    pub fn runs(&self) -> usize {
        self.world().runs
    }

    /// From now on a client that connects hears nothing until its
    /// connection, the `run`th, is answered.
    pub fn answer_up_to(&self, run: usize) {
        let mut world = self.world();
        let answered = world.answered.get_or_insert_with(|| watch::Sender::new(0));
        answered.send_replace(run);
    }

    fn tell(&self, who: &str, wire: Wire) {
        if let Some(online) = self.world().online.get(who) {
            let _ = online.send(wire);
        }
    }

    /// Someone asks to come into the group.
    pub fn knock(&self, who: &str) {
        self.world().knocks.push(who.to_owned());
    }

    /// Puts `count` old messages from `b` in the group, a second apart.
    pub fn old_messages(&self, count: i64) {
        self.world().history = (1..=count)
            .map(|at| Message {
                id: format!("old-{at}"),
                chat: "g".into(),
                at: at * 1000,
                sender: "b".into(),
                text: format!("old {at}"),
                ..Message::default()
            })
            .collect();
    }

    fn publish(&self, who: &str, chat: &str, wire: Wire) {
        let mut world = self.world();
        world
            .log
            .push((who.to_owned(), chat.to_owned(), wire.clone()));
        for online in world.online.values() {
            let _ = online.send(Wire::News);
        }
    }

    /// A network of accounts under `root` on this server.
    pub fn accounts(&self, root: &Path) -> crate::Accounts<Fake> {
        crate::Accounts::new(root, Fake(self.clone()))
    }

    /// Saves an account as if it had logged in before.
    pub fn save(root: &Path, id: &str) {
        let identity = Identity {
            title: id.to_uppercase(),
            me: id.to_owned(),
            reach: Reach::default(),
        };
        files::write_json(&root.join(id), crate::ACCOUNT_FILE, &identity).expect("saved");
    }
}

pub struct Fake(Server);

#[async_trait]
impl Protocol for Fake {
    fn network(&self) -> Network {
        Network::Telegram
    }

    fn features(&self) -> &'static Features {
        &FEATURES
    }

    async fn login(&self, _method: LoginMethod, desk: LoginDesk) -> Result<Identity> {
        desk.qr("fake:scan-me");
        loop {
            if self.0.world().refuse {
                return Err(Error::new("Too many devices"));
            }
            if self.0.world().approved {
                return Ok(Identity {
                    title: "New".into(),
                    me: "new".into(),
                    reach: Reach::by_username("new"),
                });
            }
            tokio::time::sleep(std::time::Duration::from_millis(5)).await;
        }
    }

    fn login_page(&self) -> Option<LoginPage> {
        self.0.world().page.then(|| LoginPage {
            url: ACTION_PAGE.into(),
            cookie_sites: Vec::new(),
            storage: Vec::new(),
        })
    }

    async fn finish_window(&self, _dir: &Path, _login: WindowLogin) -> Result<Option<Identity>> {
        Ok(None)
    }

    fn window_is_done(&self, login: &WindowLogin) -> bool {
        login.url != ACTION_PAGE
    }

    async fn after_window(&self, _login: WindowLogin, desk: LoginDesk) -> Result<Identity> {
        files::write_json(desk.dir(), "session.json", &"half")?;
        desk.emoji("🦊");
        loop {
            if let Some(right) = self.0.world().tapped.take() {
                return if right {
                    Ok(Identity {
                        title: "New".into(),
                        me: "new".into(),
                        reach: Reach::by_username("new"),
                    })
                } else {
                    Err(Error::new("Another emoji was tapped"))
                };
            }
            tokio::time::sleep(std::time::Duration::from_millis(5)).await;
        }
    }

    async fn open(&self, _dir: &Path, hub: Hub) -> Result<Arc<dyn Client>> {
        Ok(Arc::new(FakeClient {
            server: self.0.clone(),
            hub,
        }))
    }
}

fn someone(user: &str) -> Person {
    Person {
        user: user.to_owned(),
        name: user.to_uppercase(),
        chat_id: Some(user.to_owned()),
        ..Person::default()
    }
}

struct FakeClient {
    server: Server,
    hub: Hub,
}

impl FakeClient {
    /// The other side's name for a chat: a direct chat is named by the other
    /// person.
    fn theirs(&self, chat: &str) -> String {
        if chat == "g" {
            chat.to_owned()
        } else {
            format!("{chat}<{}", self.hub.me())
        }
    }

    /// Our name for a chat on the wire, when it is ours.
    fn ours(&self, chat: &str) -> Option<String> {
        if chat == "g" {
            return Some(chat.to_owned());
        }
        let (to, from) = chat.split_once('<')?;
        (to == self.hub.me()).then(|| from.to_owned())
    }

    /// Takes what the log has since the last time. Like a real server, this
    /// one counts a message as seen when the client took it, not when it was
    /// put on a connection that may be closing.
    fn catch_up(&self) -> Result<()> {
        loop {
            let next = {
                let mut world = self.server.world();
                let from = world.seen.get(self.hub.me()).copied().unwrap_or(0);
                let next = world.log.get(from).cloned();
                if next.is_some() {
                    world.seen.insert(self.hub.me().to_owned(), from + 1);
                }
                next
            };
            let Some((who, chat, wire)) = next else {
                return Ok(());
            };
            self.apply(&who, &chat, wire)?;
        }
    }

    fn apply(&self, who: &str, chat: &str, wire: Wire) -> Result<()> {
        let hub = &self.hub;
        if who == hub.me() {
            return Ok(());
        }
        let Some(chat) = self.ours(chat) else {
            return Ok(());
        };
        match wire {
            Wire::Message(message, bytes) => {
                let mut message = *message;
                message.chat = chat.clone();
                message.outgoing = false;
                if let (Some(media), Some(_)) = (message.media.as_mut(), bytes) {
                    media.file = hub.file(&message.id, &media.name, &json!(message.id))?;
                }
                let at = message.at;
                hub.message(message, None)?;
                self.server
                    .publish(hub.me(), &self.theirs(&chat), Wire::Delivered(at));
                Ok(())
            }
            Wire::Edited(id, text, entities) => hub.edited(&chat, &id, &text, entities),
            Wire::Pinned(id, pinned) => hub.set_pinned(&chat, &id, pinned),
            Wire::Timer(after) => hub.chat(&chat, |row| row.timer = after),
            Wire::Voted(id, vote) => hub.poll(&chat, &id, |poll| poll.count(vote)),
            Wire::Closed(id) => hub.poll(&chat, &id, |poll| poll.closed = true),
            Wire::Deleted(ids) => hub.deleted(&chat, &ids),
            Wire::Expired(ids) => hub.expired(&chat, &ids),
            Wire::Reacted(id, emoji) => hub.reaction(&chat, &id, who, emoji.as_deref()),
            Wire::Read(at) => hub.chat(&chat, |row| row.read_out = row.read_out.max(at)),
            Wire::Delivered(at) => hub.chat(&chat, |row| row.delivered = row.delivered.max(at)),
            Wire::Typing(action) => {
                hub.typing(&chat, who, action);
                Ok(())
            }
            Wire::News | Wire::Drop | Wire::LogOut | Wire::Ask => Ok(()),
        }
    }
}

#[async_trait]
impl Client for FakeClient {
    async fn run(&self) -> End {
        let hub = &self.hub;
        let (sender, mut receiver) = mpsc::unbounded_channel();
        let (run, asks, answered) = {
            let mut world = self.server.world();
            world.runs += 1;
            let answered = world.answered.as_ref().map(watch::Sender::subscribe);
            (world.runs, world.asks, answered)
        };
        if let Some(mut answered) = answered {
            let _ = answered.wait_for(|up_to| *up_to >= run).await;
        }
        if asks {
            return End::ActionRequired {
                page: ACTION_PAGE.to_owned(),
            };
        }
        self.server
            .world()
            .online
            .insert(hub.me().to_owned(), sender);
        let set_up = hub.batch(|batch| {
            for person in ["a", "b"] {
                batch.person(person, &person.to_uppercase())?;
                if person != hub.me() {
                    batch.chat(person, |chat| chat.title = person.to_uppercase())?;
                }
            }
            batch.chat("g", |chat| {
                chat.title = "Test group".into();
                chat.group = true;
            })
        });
        if let Err(error) = set_up {
            return End::Lost(error.to_string());
        }
        if let Err(error) = self.catch_up() {
            return End::Lost(error.to_string());
        }
        hub.ready();
        while let Some(wire) = receiver.recv().await {
            match wire {
                Wire::Drop => return End::Lost("dropped".into()),
                Wire::LogOut => return End::LoggedOut,
                Wire::Ask => {
                    return End::ActionRequired {
                        page: ACTION_PAGE.to_owned(),
                    }
                }
                _ => {
                    if let Err(error) = self.catch_up() {
                        return End::Lost(error.to_string());
                    }
                }
            }
        }
        End::Lost("the server closed".into())
    }

    async fn send(&self, out: Outgoing) -> Result<Sent> {
        let (id, at) = {
            let mut world = self.server.world();
            if world.refuse {
                return Err(Error::new("refused"));
            }
            world.clock += 1;
            let now = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |d| d.as_millis() as i64);
            // No two of the same moment: what is read is told by the time.
            world.newest = now.max(world.newest + 1);
            (format!("m{}", world.clock), world.newest)
        };
        let media = out.file.as_ref().map(|file| Media {
            kind: file.kind,
            file: 0,
            thumb: None,
            mini: None,
            width: file.width,
            height: file.height,
            duration: file.duration,
            name: file.name.clone(),
            mime: file.mime.clone(),
            size: file.bytes.len() as i64,
            waveform: file.waveform.clone(),
        });
        let more: Vec<_> = out.more.iter().map(|file| file.name.clone()).collect();
        let bytes = out.file.map(|file| file.bytes);
        if let Some(bytes) = &bytes {
            self.server.world().files.insert(id.clone(), bytes.clone());
        }
        let message = Message {
            id: id.clone(),
            at,
            sender: self.hub.me().to_owned(),
            text: out.text,
            entities: out.entities,
            forwarded: out.forwarded,
            contacts: out.contacts,
            poll: out.poll,
            once: out.once,
            media,
            reply: out.reply.map(|to| Reply {
                id: to.id.clone(),
                sender: to.sender.clone(),
                text: to.summary(),
            }),
            album: (!more.is_empty()).then(|| id.clone()),
            ..Message::default()
        };
        self.server.publish(
            self.hub.me(),
            &self.theirs(&out.chat),
            Wire::Message(Box::new(message.clone()), bytes),
        );
        // Only their names travel here.
        for (index, name) in more.into_iter().enumerate() {
            let media = message.media.clone().map(|media| Media { name, ..media });
            let part = message.part(index + 1, media);
            let wire = Wire::Message(Box::new(part), None);
            self.server
                .publish(self.hub.me(), &self.theirs(&out.chat), wire);
        }
        Ok(Sent {
            id,
            at,
            pending: false,
            link: None,
            expires: None,
            extra: serde_json::Value::Null,
        })
    }

    async fn read(&self, chat: &str, newest: &Message, _read: &[Message]) -> Result<()> {
        if self.server.world().refuse {
            return Err(Error::new("refused"));
        }
        self.server
            .publish(self.hub.me(), &self.theirs(chat), Wire::Read(newest.at));
        Ok(())
    }

    async fn react(&self, message: &Message, emoji: &str, add: bool) -> Result<()> {
        self.server.publish(
            self.hub.me(),
            &self.theirs(&message.chat),
            Wire::Reacted(message.id.clone(), add.then(|| emoji.to_owned())),
        );
        Ok(())
    }

    async fn pin_message(&self, message: &Message, pinned: bool) -> Result<()> {
        self.server.publish(
            self.hub.me(),
            &self.theirs(&message.chat),
            Wire::Pinned(message.id.clone(), pinned),
        );
        self.hub.set_pinned(&message.chat, &message.id, pinned)
    }

    async fn vote(&self, message: &Message, vote: &Vote) -> Result<()> {
        self.server.publish(
            self.hub.me(),
            &self.theirs(&message.chat),
            Wire::Voted(message.id.clone(), vote.clone()),
        );
        Ok(())
    }

    async fn close_poll(&self, message: &Message) -> Result<()> {
        self.server.publish(
            self.hub.me(),
            &self.theirs(&message.chat),
            Wire::Closed(message.id.clone()),
        );
        Ok(())
    }

    async fn sticker_packs(&self) -> Result<Vec<StickerPack>> {
        let mut pack = self.sticker_pack("pack").await?;
        pack.stickers.clear();
        Ok(Some(pack)
            .filter(|pack| pack.installed)
            .into_iter()
            .collect())
    }

    async fn sticker_pack(&self, set: &str) -> Result<StickerPack> {
        let source = json!({ "set": set, "sticker": 1 });
        let sticker = StickerItem {
            file_id: self.hub.file("sticker/1", "sticker.webp", &source)?,
            thumb_file_id: None,
            emoji: "🐧".into(),
            name: String::new(),
            mime: "image/webp".into(),
            width: 512,
            height: 512,
            set_id: set.to_owned(),
        };
        Ok(StickerPack {
            id: set.to_owned(),
            title: "Test pack".into(),
            name: "Test pack".into(),
            installed: self.server.world().packs.contains(self.hub.me()),
            archived: false,
            official: false,
            count: 1,
            cover: Some(sticker.clone()),
            stickers: vec![sticker],
        })
    }

    async fn sticker_pack_named(&self, name: &str) -> Result<StickerPack> {
        if name != "Test pack" {
            return Err(Error::new("There is no such pack"));
        }
        self.sticker_pack("pack").await
    }

    async fn set_sticker_pack_installed(&self, _: &str, installed: bool) -> Result<()> {
        let packs = &mut self.server.world().packs;
        if installed {
            packs.insert(self.hub.me().to_owned());
        } else {
            packs.remove(self.hub.me());
        }
        Ok(())
    }

    async fn set_timer(&self, chat: &str, after: u32) -> Result<()> {
        let after = i32::try_from(after).unwrap_or(i32::MAX);
        self.server
            .publish(self.hub.me(), &self.theirs(chat), Wire::Timer(after));
        self.hub.chat(chat, |row| row.timer = after)
    }

    async fn contacts(&self) -> Result<Vec<Contact>> {
        let them = |user: &str| Contact {
            name: user.to_uppercase(),
            phones: Vec::new(),
            user: user.to_owned(),
        };
        Ok(vec![them("z"), them("b")])
    }

    async fn contact_chat(&self, contact: &Contact) -> Result<Option<String>> {
        Ok(Some(contact.user.clone()).filter(|user| !user.is_empty()))
    }

    async fn members(&self, chat: &str) -> Result<Option<Vec<Sender>>> {
        let others = ["a", "b"].into_iter().filter(|who| *who != self.hub.me());
        Ok((chat == "g").then(|| {
            others
                .map(|who| Sender {
                    id: format!("user:{who}"),
                    name: who.to_uppercase(),
                })
                .collect()
        }))
    }

    async fn edit(&self, message: &Message, text: &str, entities: &[Entity]) -> Result<()> {
        self.server.publish(
            self.hub.me(),
            &self.theirs(&message.chat),
            Wire::Edited(message.id.clone(), text.to_owned(), entities.to_vec()),
        );
        Ok(())
    }

    async fn may_delete_others(&self, chat: &str) -> Result<bool> {
        Ok(chat == "g" && self.hub.me() == "a")
    }

    async fn delete(&self, messages: &[Message], everyone: bool) -> Result<()> {
        if let (true, Some(first)) = (everyone, messages.first()) {
            self.server.publish(
                self.hub.me(),
                &self.theirs(&first.chat),
                Wire::Deleted(messages.iter().map(|m| m.id.clone()).collect()),
            );
        }
        Ok(())
    }

    async fn typing(&self, chat: &str, activity: Activity) -> Result<()> {
        self.server
            .publish(self.hub.me(), &self.theirs(chat), Wire::Typing(activity));
        Ok(())
    }

    async fn set_muted(&self, _chat: &str, _muted: bool) -> Result<()> {
        Ok(())
    }

    async fn set_archived(&self, _chat: &str, _archived: bool) -> Result<()> {
        Ok(())
    }

    async fn history(&self, chat: &str, before: Option<&Message>) -> Result<bool> {
        if chat != "g" {
            return Ok(false);
        }
        let until = before.map_or(i64::MAX, |m| m.at);
        let older: Vec<Message> = self
            .server
            .world()
            .history
            .iter()
            .rev()
            .filter(|m| m.at < until)
            .take(30)
            .cloned()
            .collect();
        let more = older.len() == 30;
        self.hub.batch(|batch| {
            older
                .into_iter()
                .try_for_each(|message| batch.message(message, None, false))
        })?;
        Ok(more)
    }

    async fn download(&self, source: &serde_json::Value) -> Result<Vec<u8>> {
        if source.get("set").is_some() {
            return Ok(b"a sticker".to_vec());
        }
        source
            .as_str()
            .and_then(|id| self.server.world().files.get(id).cloned())
            .ok_or_else(|| Error::new("The file is gone"))
    }

    async fn logout(&self) -> Result<()> {
        Ok(())
    }

    async fn set_pinned(&self, _: &str, _: bool) -> Result<()> {
        Ok(())
    }

    async fn set_marked_unread(&self, _: &str, _: bool) -> Result<()> {
        Ok(())
    }

    async fn delete_chat(&self, _: &str, _: bool) -> Result<()> {
        Ok(())
    }

    async fn answer_request(&self, _: &str, _: bool) -> Result<()> {
        Ok(())
    }

    async fn create_group(&self, title: &str, _: &[String]) -> Result<String> {
        Ok(format!("group-{title}"))
    }

    async fn leave_group(&self, _: &str) -> Result<()> {
        Ok(())
    }

    async fn invite_link(&self, chat: &str) -> Result<String> {
        Ok(format!("{INVITE}{chat}"))
    }

    async fn open_invite(&self, url: &str) -> Result<Option<crate::rooms::Invite>> {
        let Some(chat) = url.strip_prefix(INVITE) else {
            return Ok(None);
        };
        let known = self.hub.find_chat(chat)?;
        Ok(Some(crate::rooms::Invite {
            info: InviteInfo {
                link: url.to_owned(),
                title: "Test group".into(),
                kind: ChatKind::Group,
                description: String::new(),
                members: 2,
                photo: None,
                mini: None,
                request: chat == "ask",
                member: known.is_some(),
            },
            chat: known.map(|chat| chat.id),
        }))
    }

    async fn join_by_invite(&self, url: &str) -> Result<Option<String>> {
        let chat = url.strip_prefix(INVITE).unwrap_or_default();
        if chat == "ask" {
            return Ok(None);
        }
        self.hub.chat(chat, |row| row.title = chat.to_owned())?;
        Ok(Some(chat.to_owned()))
    }

    async fn add_member(&self, _: &str, _: &str) -> Result<()> {
        Ok(())
    }

    async fn describe_group(&self, _: &str, _: &str) -> Result<()> {
        Ok(())
    }

    async fn save_folder(&self, key: Option<&str>, rules: &FolderRules) -> Result<String> {
        let mut all = self.hub.folders();
        let key = key.map_or_else(|| files::random_hex(8), str::to_owned);
        let folder = Folder {
            key: key.clone(),
            rules: rules.clone(),
        };
        match all.iter_mut().find(|known| known.key == key) {
            Some(known) => *known = folder,
            None => all.push(folder),
        }
        self.hub.set_folders(all)?;
        Ok(key)
    }

    async fn delete_folder(&self, key: &str) -> Result<()> {
        let mut all = self.hub.folders();
        all.retain(|folder| folder.key != key);
        self.hub.set_folders(all)
    }

    async fn order_folders(&self, keys: &[String]) -> Result<()> {
        let mut all = self.hub.folders();
        all.sort_by_key(|folder| keys.iter().position(|key| *key == folder.key));
        self.hub.set_folders(all)
    }

    async fn common_groups(&self, _: &str) -> Result<Vec<String>> {
        Ok(vec!["g".into()])
    }

    async fn person_note(&self, user: &str) -> Result<String> {
        let whose = (self.hub.me().to_owned(), user.to_owned());
        let note = self.server.world().notes.get(&whose).cloned();
        Ok(note.unwrap_or_default())
    }

    async fn set_person_note(&self, user: &str, text: &str) -> Result<()> {
        let whose = (self.hub.me().to_owned(), user.to_owned());
        self.server.world().notes.insert(whose, text.to_owned());
        // As if another device had written it.
        self.hub.note_changed(user, text);
        Ok(())
    }

    async fn set_role(&self, _: &str, _: &str, _: Role) -> Result<()> {
        Ok(())
    }

    async fn group_rules(&self, _: &str) -> Result<GroupRules> {
        let quiet = self.server.world().quiet;
        Ok(GroupRules {
            refused: if quiet {
                MemberRight::SENDING.to_vec()
            } else {
                Vec::new()
            },
            slow: 0,
            choices: vec![MemberRight::Text],
        })
    }

    async fn set_refused(&self, _: &str, refused: &[MemberRight]) -> Result<()> {
        self.server.world().quiet = refused.contains(&MemberRight::Text);
        Ok(())
    }

    async fn roster(&self, _: &str, filter: MemberFilter) -> Result<Vec<(String, Role)>> {
        if filter == MemberFilter::Banned {
            return Ok(vec![("z".into(), Role::Banned { until: 0 })]);
        }
        let admin = Role::Admin {
            rights: EVERY_RIGHT.to_vec(),
        };
        Ok(vec![("b".into(), Role::Member), ("a".into(), admin)])
    }

    async fn own_role(&self, chat: &str) -> Result<Role> {
        let all = self.roster(chat, MemberFilter::All).await?.into_iter();
        let mut mine = all.filter(|(who, _)| who == self.hub.me());
        Ok(mine.next().map_or(Role::Left, |(_, role)| role))
    }

    async fn edit_rule(&self, _: &str) -> Result<EditRule> {
        Ok(EditRule {
            title: true,
            ..EditRule::default()
        })
    }

    async fn set_title(&self, _: &str, _: &str) -> Result<()> {
        Ok(())
    }

    async fn group_link(&self, _: &str) -> Result<Option<InviteLink>> {
        let world = self.server.world();
        Ok(world.link.map(|(number, asks)| InviteLink {
            link: format!("{INVITE}{number}"),
            asks,
            waiting: world.knocks.len() as i32,
            main: true,
            ..InviteLink::default()
        }))
    }

    async fn rule_link(&self, chat: &str, asks: bool) -> Result<InviteLink> {
        {
            let mut world = self.server.world();
            let number = world.link.map_or(1, |(number, _)| number);
            world.link = Some((number, asks));
        }
        Ok(self.group_link(chat).await?.expect("just made"))
    }

    async fn renew_link(&self, _: &str) -> Result<()> {
        if let Some((number, _)) = &mut self.server.world().link {
            *number += 1;
        }
        Ok(())
    }

    async fn join_asks(&self, _: &str) -> Result<Vec<(String, i64)>> {
        let asks = self.server.world().knocks.clone();
        Ok(asks.into_iter().map(|who| (who, 1)).collect())
    }

    async fn answer_ask(&self, _: &str, user: &str, _accept: bool) -> Result<()> {
        self.server.world().knocks.retain(|who| who != user);
        Ok(())
    }

    async fn write_rule(&self, chat: &str) -> Result<WriteRule> {
        let quiet = chat == "g" && self.server.world().quiet && self.hub.me() != "a";
        Ok(if quiet {
            WriteRule::of(&MemberRight::SENDING, &[])
        } else {
            WriteRule::default()
        })
    }

    async fn find_people(&self, query: &str) -> Result<Vec<Person>> {
        Ok(vec![someone(query)])
    }

    async fn person(&self, user: &str) -> Result<Person> {
        Ok(someone(user))
    }

    async fn user_of_chat(&self, chat: &str) -> Result<Option<String>> {
        Ok(Some(chat.to_owned()))
    }

    async fn person_chat(&self, user: &str) -> Result<String> {
        self.hub.chat(user, |row| row.title = user.to_uppercase())?;
        Ok(user.to_owned())
    }

    async fn story_authors(&self) -> Result<Vec<StoryAuthor>> {
        let author = |user, newest| StoryAuthor {
            person: someone(user),
            count: 1,
            newest,
            until: 0,
            seen: 0,
        };
        Ok(vec![author("b", 10), author("c", 20)])
    }

    async fn stories(&self, user: &str) -> Result<Vec<Story>> {
        let message = Message {
            id: "s1".into(),
            at: 10_000,
            sender: user.to_owned(),
            text: "a day out".into(),
            ..Message::default()
        };
        Ok(vec![Story {
            message: self.hub.showing(&message)?,
            until: 86_410,
            can_reply: true,
            can_react: false,
            reactions: Vec::new(),
            can_delete: false,
            link: String::new(),
        }])
    }
}

/// A reaction as the store keeps it, for tests.
pub fn reaction(who: &str, emoji: &str) -> Reaction {
    Reaction {
        who: who.into(),
        emoji: emoji.into(),
        mine: false,
    }
}
