//! What comes with some messages on the mock (`crm_chat_network::extras`),
//! and the choices made on sending: a bot's buttons, who read a message,
//! the link's card, checklists, effects, dice, articles, forwards without a
//! name, every pinned message, searches by kind and date.
//!
//! Peer operations (`/b/…`, as the other ones):
//!
//! | op | body | answers |
//! |---|---|---|
//! | `send_extras` | `{chat, text?, extras, media?: [kind], answers?: {button: answer}, whole?: article}` | `{id}`: a message with these extras; the samples of `media` go in its card, or as one gallery at the end of its article |
//! | `set_extras` | `{chat, text, extras}` | `{}`: the message's extras are now these |
//! | `keyboard` | `{chat, keyboard}` (or null: gone) | `{}`: the chat's keyboard, its message the newest one |
//! | `be_bot` | `{menu, username?}` | `{}`: B is a bot from now on, in its direct chat |
//! | `mark_task` | `{chat, text, task, done}` | `{}`: `text` is the list's title |
//! | `extras` | `{chat}` | each message: `{id, text, extras, pressed, linkCard, pinNotice, media}` |
//!
//! A link to `https://cards.example/…` has a card, one to
//! `https://cards.example/article/…` an article too. So has one to
//! `https://telegram.org/…`, a page real networks know; its `blog/…` has an
//! article and a picture, shown big unless it is chosen small. A page of
//! `https://www.rust-lang.org/…` has a picture too, small unless it is chosen big. No other link has a card.
//! `/world/refuse` with `button`, `task`, `media` or `search` has the network
//! say no to the next one.

use async_trait::async_trait;
use crm_chat_core::{
    Article, BigEmoji, Block, BotMenu, ButtonAnswer, ButtonDoes, ChatKeyboard, ChatKind, Checklist,
    ChecklistTask, CommandOption, Dice, Extras, FoundMessage, FoundPage, LinkCard, LinkPreview,
    LiveEvent, Media, MediaKind, Message, MessageEffect, PeoplePage, PersonAt, ReadBy, RichLine,
    SearchQuery, SendOptions, Sender, SharedPage, Upload,
};
use crm_chat_network::{
    Articles, Bots, Checklists, Effects, Error, LinkCards, Readers, Result, Stars,
};
use serde_json::{json, Value};

use crate::control::{arg_or, place};
use crate::samples;
use crate::world::{mid, name_of, ChatData, Content, Msg, State, Who, A};
use crate::{manners, MockNetwork, MockPeer};

/// What a lone emoji is thrown as, and its highest number.
const DICE: &[(&str, i32)] = &[
    ("🎲", 6),
    ("🎯", 6),
    ("🏀", 5),
    ("⚽", 5),
    ("🎳", 6),
    ("🎰", 64),
];
/// Their emoji.
pub const DICE_EMOJI: &[&str] = &["🎲", "🎯", "🏀", "⚽", "🎳", "🎰"];
/// The effects, by id: the last is for accounts that pay.
const EFFECTS: &[(&str, &str, bool)] = &[
    ("101", "🔥", false),
    ("102", "🎉", false),
    ("103", "🦄", true),
];
/// A poll takes this many options.
const POLL_OPTIONS: usize = 12;

fn bad(text: impl Into<String>) -> Error {
    Error::new(text)
}

fn sender(user: &str) -> Sender {
    Sender {
        id: format!("user:{user}"),
        name: name_of(user).into(),
    }
}

/// Where a page starts: how many came before it.
fn page_start(from: Option<&str>) -> Result<usize> {
    from.map_or(Ok(0), str::parse)
        .map_err(|_| bad("Not a page of this list"))
}

fn line(text: &str) -> RichLine {
    RichLine {
        text: text.to_owned(),
        entities: Vec::new(),
    }
}

/// The first link in a text.
fn first_link(text: &str) -> Option<&str> {
    text.split_whitespace()
        .find(|word| word.starts_with("https://") || word.starts_with("http://"))
}

/// The card of `text`'s link, or of the one `choice` names.
fn card_of(text: &str, choice: Option<&LinkCard>) -> Option<LinkPreview> {
    let choice = choice.cloned().unwrap_or_default();
    if choice.off {
        return None;
    }
    let url = if choice.url.is_empty() {
        first_link(text)?
    } else {
        choice.url.as_str()
    };
    // The second is a page a real network has a card of too.
    let path = url
        .strip_prefix("https://cards.example/")
        .or_else(|| url.strip_prefix("https://telegram.org/"))
        .or_else(|| url.strip_prefix(CODE))?;
    Some(LinkPreview {
        url: url.to_owned(),
        display_url: url.trim_start_matches("https://").to_owned(),
        site: "Cards".into(),
        title: format!("Card {path}"),
        description: "A page made up for the tests".into(),
        large: choice.large.unwrap_or_else(|| is_blog(url)),
        above_text: choice.above,
        article: path.starts_with("article/") || is_blog(url),
        ..LinkPreview::default()
    })
}

const CODE: &str = "https://www.rust-lang.org/";

fn is_blog(url: &str) -> bool {
    url.starts_with("https://telegram.org/blog/")
}

/// The article behind a link with one.
fn article_of(url: &str) -> Option<Article> {
    let card = card_of(url, None).filter(|card| card.article)?;
    Some(Article {
        url: card.url,
        blocks: vec![
            Block::Heading {
                level: 1,
                text: line(&card.title),
            },
            Block::Paragraph {
                text: line("The first paragraph of the article"),
            },
            Block::List {
                items: ["One thing", "Another thing"]
                    .into_iter()
                    .map(|text| crm_chat_core::ListItem {
                        label: "•".into(),
                        ticked: None,
                        blocks: vec![Block::Paragraph { text: line(text) }],
                    })
                    .collect(),
            },
            Block::Small {
                text: line("The end of the article"),
                date: 0,
            },
        ],
        rtl: false,
        cut: false,
    })
}

impl State {
    fn picture(&self) -> Option<BigEmoji> {
        (self.world.emoji_animation != 0).then(|| BigEmoji {
            file_id: self.world.emoji_animation,
            mime: "application/x-tgsticker".into(),
            width: 512,
            height: 512,
        })
    }

    /// [`card_of`], with the picture its page has.
    pub(crate) fn card(&mut self, text: &str, choice: Option<&LinkCard>) -> Option<LinkPreview> {
        let mut card = card_of(text, choice)?;
        if is_blog(&card.url) || card.url.starts_with(CODE) {
            card.media = vec![sample(self, MediaKind::Photo)];
            card.resizable = true;
        }
        Some(card)
    }

    /// What a new text of A's carries besides itself.
    pub(crate) fn dress_content(&mut self, content: &mut Content, options: &SendOptions) {
        content.link_preview = self.card(&content.text, options.link.as_ref());
        content.link_card = options.link.clone();
        content.extras.effect = options.effect.clone();
        let sides = DICE.iter().find(|(emoji, _)| content.text.trim() == *emoji);
        if let Some((emoji, sides)) = sides {
            self.world.seq += 1;
            content.extras.dice = Some(Dice {
                emoji: (*emoji).to_owned(),
                value: (self.world.seq % *sides as u64) as i32 + 1,
                rolling: Vec::new(),
                stops: self.picture().into_iter().collect(),
            });
        }
    }

    /// A message's extras as `who` sees them.
    pub(crate) fn extras_of(&self, chat: &ChatData, m: &Msg, who: Who) -> Option<Box<Extras>> {
        let mut extras = m.extras.clone();
        if let Some(list) = extras.checklist.as_mut() {
            list.can_mark |= m.from == who.user;
            list.can_add |= m.from == who.user;
        }
        if m.deleted || !chat.members.iter().any(|user| user == who.user) {
            extras.buttons.clear();
        }
        extras.starred = m.starred && !m.deleted && who.user == A;
        extras.found()
    }

    /// Tells all of A's sessions, the one that did it too, as Telegram does.
    fn tell_extras(&mut self, key: &str, id: u64) {
        self.tell_a(|state, account| {
            let chat = state.world.chats.get(key)?;
            let who = Who::device(account);
            Some(LiveEvent::Extras {
                chat_id: Self::chat_id(who, key, None),
                message_id: id.to_string(),
                extras: state.extras_of(chat, chat.msg(id)?, who),
            })
        });
    }

    fn mark_task(&mut self, who: Who, key: &str, id: u64, task: i32, done: bool) -> Result<()> {
        let mine = self.chat(key)?.msg(id).is_some_and(|m| m.from == who.user);
        let list = checklist(self.chat_mut(key)?.msg_mut(id)?)?;
        if !mine && !list.can_mark {
            return Err(bad("Only the list's author ticks its tasks"));
        }
        let found = list.tasks.iter_mut().find(|t| t.id == task);
        let found = found.ok_or_else(|| bad("No such task"))?;
        found.done = done;
        found.by = done.then(|| sender(who.user));
        self.tell_extras(key, id);
        Ok(())
    }

    /// Who has read message `id`, and when.
    fn readers(&self, key: &str, id: u64) -> Result<Vec<PersonAt>> {
        let chat = self.chat(key)?;
        let m = chat.msg(id).ok_or_else(|| bad("No such message"))?;
        Ok(chat
            .others(&m.from)
            .filter_map(|user| {
                let reads = &chat.users.get(user)?.reads;
                let at = reads.iter().find(|(upto, _)| *upto >= id)?.1;
                Some(PersonAt {
                    reaction: String::new(),
                    who: sender(user),
                    at,
                })
            })
            .collect())
    }

    fn found(&self, who: Who, query: &SearchQuery) -> Result<FoundPage> {
        let words = query.text.to_lowercase();
        let one = match query.chat_id.as_str() {
            "" => None,
            id => Some(self.parse_chat(who.account.unwrap_or_default(), id)?),
        };
        let mut found: Vec<(i32, u64, FoundMessage)> = Vec::new();
        let mut chats = Vec::new();
        for chat in self.world.chats.values() {
            let member = chat.members.iter().any(|user| user == who.user);
            let looked = match &one {
                Some((key, _)) => chat.key == *key,
                None if query.public => chat.kind == ChatKind::Channel && !chat.username.is_empty(),
                None => self.listed(chat, who.user),
            };
            if !looked {
                continue;
            }
            let before = found.len();
            for m in &chat.messages {
                let thread = one.as_ref().map(|(_, thread)| thread.as_deref());
                let seen = if query.public && !member {
                    !m.deleted && m.thread.is_none()
                } else {
                    self.visible(chat, m, who, thread.flatten().or(m.thread.as_deref()))
                        && (one.is_none()
                            || thread.flatten().is_none()
                            || thread.flatten() == m.thread.as_deref())
                };
                let from = format!("user:{}", m.from);
                if seen
                    && !m.deleted
                    && m.scheduled.is_none()
                    && m.text.to_lowercase().contains(&words)
                    && query.sender.as_ref().is_none_or(|s| *s == from)
                    && query
                        .kind
                        .is_none_or(|kind| kind.holds(m.media.as_ref().map(|x| x.kind), &m.text))
                    && (query.after == 0 || m.date >= query.after)
                    && (query.before == 0 || m.date <= query.before)
                {
                    let message = FoundMessage {
                        chat_id: Self::chat_id(who, &chat.key, None),
                        message: self.view_message(chat, m, who),
                    };
                    found.push((m.date, m.id, message));
                }
            }
            if found.len() > before && !self.listed(chat, who.user) {
                chats.push(self.preview(chat, who));
            }
        }
        found.sort_by_key(|(date, id, _)| std::cmp::Reverse((*date, *id)));
        let start = page_start(query.from.as_deref())?;
        let page = self.world.settings.page;
        let next = (found.len() > start + page).then(|| (start + page).to_string());
        Ok(FoundPage {
            messages: found
                .into_iter()
                .skip(start)
                .take(page)
                .map(|(_, _, message)| message)
                .collect(),
            chats,
            next,
            refusal: String::new(),
        })
    }
}

fn checklist(m: &mut Msg) -> Result<&mut Checklist> {
    let list = m.extras.checklist.as_mut();
    list.ok_or_else(|| bad("The message is no checklist"))
}

/// The parts of the older traits the options need; their methods in
/// `network.rs` hand on to these.
impl MockNetwork {
    pub(crate) fn replaced(
        &self,
        id: &str,
        chat_id: &str,
        message: &str,
        upload: &Upload,
    ) -> Result<Message> {
        let (key, _) = self.chat(id, chat_id)?;
        let message = mid(message)?;
        self.write(|state| {
            state.refuse("media")?;
            let content = Self::upload_content(state, upload)?;
            let who = Who::device(id);
            {
                let m = state.chat_mut(&key)?.msg_mut(message)?;
                if m.from != A {
                    return Err(bad("Only your own messages can be edited"));
                }
                if m.media.is_none() {
                    return Err(bad("The message has no file"));
                }
                m.text = content.text;
                m.entities = content.entities;
                m.media = content.media;
                m.edited = true;
            }
            state.message_changed(who, &key, message);
            Self::message_in(state, id, &key, message)
        })
    }

    pub(crate) fn pins(&self, id: &str, chat_id: &str, from: Option<&str>) -> Result<SharedPage> {
        let (key, _) = self.chat(id, chat_id)?;
        let before = from.map(mid).transpose()?;
        self.read(|state| {
            let mut messages = state.visible_messages(&key, None, Who::device(id))?;
            messages.retain(|m| m.pinned && !m.deleted);
            messages.retain(|m| before.is_none_or(|at| mid(&m.id).is_ok_and(|id| id < at)));
            messages.reverse();
            let page = state.world.settings.page;
            let more = messages.len() > page;
            messages.truncate(page);
            Ok(SharedPage {
                next: messages.last().filter(|_| more).map(|m| m.id.clone()),
                messages,
            })
        })
    }

    pub(crate) fn pin_loudly(&self, id: &str, chat_id: &str, message: &str) -> Result<()> {
        let (key, _) = self.chat(id, chat_id)?;
        let message = mid(message)?;
        self.write(|state| {
            state.refuse("pin")?;
            state.pin_message(Who::device(id), &key, message, true)?;
            state.chat_mut(&key)?.msg_mut(message)?.pin_notice = true;
            Ok(())
        })
    }

    pub(crate) fn finds(&self, id: &str, query: &SearchQuery) -> Result<FoundPage> {
        self.write(|state| {
            Self::signed_in(state, id)?;
            // Said in the page, as Telegram's used-up searches are.
            if let Err(refusal) = state.refuse("search") {
                return Ok(FoundPage {
                    refusal: refusal.to_string(),
                    ..FoundPage::default()
                });
            }
            state.found(Who::device(id), query)
        })
    }

    /// The first message at or after `date`, else the last one.
    pub(crate) fn at_date(&self, id: &str, chat_id: &str, date: i32) -> Result<Option<String>> {
        let (key, thread) = self.chat(id, chat_id)?;
        self.read(|state| {
            let all = state.visible_messages(&key, thread.as_deref(), Who::device(id))?;
            let at = all.iter().find(|m| m.date >= date).or(all.last());
            Ok(at.map(|m| m.id.clone()))
        })
    }

    pub(crate) fn voters(
        &self,
        id: &str,
        chat_id: &str,
        message: &str,
        option: i32,
        from: Option<&str>,
    ) -> Result<PeoplePage> {
        let (key, _) = self.chat(id, chat_id)?;
        let message = mid(message)?;
        let start = page_start(from)?;
        self.read(|state| {
            let chat = state.chat(&key)?;
            let poll = chat.msg(message).and_then(|m| m.poll.as_ref());
            let poll = poll.ok_or_else(|| bad("No such poll"))?;
            if poll.anonymous {
                return Err(bad("The poll is anonymous"));
            }
            let all: Vec<PersonAt> = poll
                .votes
                .iter()
                .filter(|(_, chosen)| chosen.contains(&option))
                .map(|(user, _)| PersonAt {
                    reaction: String::new(),
                    who: sender(user),
                    at: poll.voted_at.get(user).copied().unwrap_or_default(),
                })
                .collect();
            let page = state.world.settings.page;
            Ok(PeoplePage {
                next: (all.len() > start + page).then(|| (start + page).to_string()),
                people: all.into_iter().skip(start).take(page).collect(),
            })
        })
    }

    pub(crate) fn add_option(
        &self,
        id: &str,
        chat_id: &str,
        message: &str,
        text: &str,
    ) -> Result<()> {
        let (key, _) = self.chat(id, chat_id)?;
        let message = mid(message)?;
        self.write(|state| add_option(state, A, &key, message, text))
    }

    /// Whether A may put another file in message `m`.
    pub(crate) fn replaceable(m: &Msg) -> bool {
        m.from == A
            && !m.pending
            && m.media.as_ref().is_some_and(|media| {
                !media.secret
                    && !matches!(
                        media.kind,
                        MediaKind::Sticker | MediaKind::Voice | MediaKind::VideoNote
                    )
            })
    }
}

fn add_option(state: &mut State, user: &str, key: &str, message: u64, text: &str) -> Result<()> {
    let text = text.trim();
    let m = state.chat_mut(key)?.msg_mut(message)?;
    let poll = m.poll.as_mut().ok_or_else(|| bad("Not a poll"))?;
    if !poll.open || poll.closed || poll.options.len() >= POLL_OPTIONS {
        return Err(bad("The poll takes no more options"));
    }
    if text.is_empty() || poll.options.iter().any(|option| option == text) {
        return Err(bad("The poll has this option already"));
    }
    poll.added
        .insert(poll.options.len() as i32, user.to_owned());
    poll.options.push(text.to_owned());
    crate::network::poll_changed(state, key, message);
    Ok(())
}

/// Whether A may add an option.
pub(crate) fn takes_options(poll: &crate::world::PollData, closed: bool) -> bool {
    poll.open && !closed && poll.options.len() < POLL_OPTIONS
}

#[async_trait]
impl Bots for MockNetwork {
    async fn press_button(
        &self,
        id: &str,
        chat_id: &str,
        message: &str,
        button: &str,
    ) -> Result<ButtonAnswer> {
        let (key, _) = self.chat(id, chat_id)?;
        let message = mid(message)?;
        self.write(|state| {
            state.refuse("button")?;
            let m = state.chat_mut(&key)?.msg_mut(message)?;
            let pressed = m.extras.buttons.iter().flatten().find(|b| b.id == button);
            match pressed.map(|b| &b.does) {
                Some(ButtonDoes::Answer) => {}
                Some(_) => return Err(bad("The bot is not told of this button")),
                None => return Err(bad("The button is gone")),
            }
            m.pressed.push(button.to_owned());
            Ok(m.answers.get(button).cloned().unwrap_or_default())
        })
    }

    async fn bot_menu(&self, id: &str, chat_id: &str) -> Result<BotMenu> {
        let (key, _) = self.chat(id, chat_id)?;
        self.read(|state| Ok(state.chat(&key)?.bot.clone().unwrap_or_default()))
    }

    async fn chat_keyboard(&self, id: &str, chat_id: &str) -> Result<Option<ChatKeyboard>> {
        let (key, _) = self.chat(id, chat_id)?;
        self.read(|state| Ok(state.keyboard_of(state.chat(&key)?)))
    }

    async fn start_bot(&self, id: &str, chat_id: &str, start: &str) -> Result<Message> {
        let (key, thread) = self.chat(id, chat_id)?;
        self.send(|state| {
            let chat = state.chat_mut(&key)?;
            let menu = chat.bot.as_mut().ok_or_else(|| bad("Not a bot"))?;
            menu.start = false;
            chat.started = Some(start.to_owned());
            let sent = state.post(Who::device(id), &key, thread, Content::text("/start"))?;
            Self::message_in(state, id, &key, sent)
        })
        .await
    }

    fn starts(&self) -> bool {
        self.has(crm_chat_network::vocabulary::START_BOTS)
    }

    fn runs_commands(&self) -> bool {
        self.has(crm_chat_network::vocabulary::RUN_COMMANDS)
    }

    /// The bot says what it was asked to do.
    async fn run_command(&self, id: &str, chat_id: &str, text: &str) -> Result<ButtonAnswer> {
        let (key, thread) = self.chat(id, chat_id)?;
        self.write(|state| {
            state.refuse("button")?;
            let menu = state.chat(&key)?.bot.clone().unwrap_or_default();
            let fits = |name: &str| {
                let rest = text.strip_prefix(name);
                rest.is_some_and(|rest| rest.is_empty() || rest.starts_with(' '))
            };
            let command = menu.commands.iter().find(|one| fits(&one.command));
            let command = command.ok_or_else(|| bad("No bot here has this command"))?;
            let missing = |option: &&CommandOption| {
                option.required && !text.contains(&format!(" {}:", option.name))
            };
            if let Some(option) = command.options.iter().find(missing) {
                let needs = format!("{} also needs {}", command.command, option.name);
                return Err(bad(needs));
            }
            let bot = Who {
                user: crate::world::B,
                account: None,
            };
            state.post(bot, &key, thread, Content::text(&format!("Done: {text}")))?;
            Ok(ButtonAnswer::default())
        })
    }
}

impl State {
    fn keyboard_of(&self, chat: &ChatData) -> Option<ChatKeyboard> {
        chat.keyboard.clone().map(|mut keyboard| {
            if let Ok(id) = keyboard.message_id.parse() {
                keyboard.message_id = manners::shown_id(self.pose, id);
            }
            keyboard
        })
    }
}

#[async_trait]
impl Readers for MockNetwork {
    async fn read_by(&self, id: &str, chat_id: &str, message: &str) -> Result<ReadBy> {
        let (key, _) = self.chat(id, chat_id)?;
        let message = mid(message)?;
        self.read(|state| {
            Ok(ReadBy {
                people: state.readers(&key, message)?,
                refusal: String::new(),
            })
        })
    }
}

#[async_trait]
impl Stars for MockNetwork {
    async fn set_starred(
        &self,
        id: &str,
        chat_id: &str,
        message: &str,
        starred: bool,
    ) -> Result<()> {
        let (key, _) = self.chat(id, chat_id)?;
        let message = mid(message)?;
        self.write(|state| {
            state.chat_mut(&key)?.msg_mut(message)?.starred = starred;
            state.tell_extras(&key, message);
            Ok(())
        })
    }

    async fn starred(&self, id: &str) -> Result<Vec<FoundMessage>> {
        self.read(|state| {
            Self::signed_in(state, id)?;
            let who = Who::device(id);
            let mut found: Vec<FoundMessage> = Vec::new();
            for chat in state.world.chats.values().filter(|c| state.listed(c, A)) {
                let starred = chat.messages.iter().filter(|m| m.starred && !m.deleted);
                found.extend(starred.map(|m| FoundMessage {
                    chat_id: State::chat_id(who, &chat.key, None),
                    message: state.view_message(chat, m, who),
                }));
            }
            found.sort_by_key(|x| std::cmp::Reverse(x.message.date));
            Ok(found)
        })
    }
}

#[async_trait]
impl LinkCards for MockNetwork {
    async fn link_card(
        &self,
        id: &str,
        chat_id: &str,
        text: &str,
        choice: &LinkCard,
    ) -> Result<Option<LinkPreview>> {
        self.chat(id, chat_id)?;
        self.write(|state| Ok(state.card(text, Some(choice))))
    }

    fn layouts(&self) -> bool {
        self.has(crm_chat_network::vocabulary::LINK_CARD_LAYOUT)
    }
}

#[async_trait]
impl Checklists for MockNetwork {
    async fn mark_task(
        &self,
        id: &str,
        chat_id: &str,
        message: &str,
        task: i32,
        done: bool,
    ) -> Result<()> {
        let (key, _) = self.chat(id, chat_id)?;
        let message = mid(message)?;
        self.write(|state| {
            state.refuse("task")?;
            state.mark_task(Who::device(id), &key, message, task, done)
        })
    }

    async fn add_task(&self, id: &str, chat_id: &str, message: &str, text: &str) -> Result<()> {
        let (key, _) = self.chat(id, chat_id)?;
        let message = mid(message)?;
        self.write(|state| {
            state.refuse("task")?;
            let m = state.chat_mut(&key)?.msg_mut(message)?;
            let mine = m.from == A;
            let list = checklist(m)?;
            if !mine && !list.can_add {
                return Err(bad("Only the list's author adds to it"));
            }
            let last = list.tasks.iter().map(|task| task.id).max().unwrap_or(0);
            list.tasks.push(ChecklistTask {
                id: last + 1,
                text: text.trim().to_owned(),
                done: false,
                by: None,
            });
            state.tell_extras(&key, message);
            Ok(())
        })
    }
}

#[async_trait]
impl Effects for MockNetwork {
    async fn message_effects(&self, id: &str) -> Result<Vec<MessageEffect>> {
        self.read(|state| {
            Self::signed_in(state, id)?;
            Ok(EFFECTS
                .iter()
                .map(|(id, emoji, premium)| MessageEffect {
                    id: (*id).to_owned(),
                    emoji: (*emoji).to_owned(),
                    premium: *premium,
                    animation: state.picture(),
                })
                .collect())
        })
    }

    async fn message_effect(&self, id: &str, effect: &str) -> Result<MessageEffect> {
        let all = self.message_effects(id).await?;
        let found = all.into_iter().find(|one| one.id == effect);
        found.ok_or_else(|| bad("No such effect"))
    }

    async fn reaction_animation(&self, id: &str, emoji: &str) -> Result<Option<BigEmoji>> {
        self.read(|state| {
            Self::signed_in(state, id)?;
            let moves = samples::ANIMATED_EMOJI.contains(&emoji);
            Ok(moves.then(|| state.picture()).flatten())
        })
    }
}

#[async_trait]
impl Articles for MockNetwork {
    async fn article(&self, id: &str, url: &str) -> Result<Option<Article>> {
        self.read(|state| Self::signed_in(state, id))?;
        Ok(article_of(url))
    }

    async fn whole_message(&self, id: &str, chat_id: &str, message: &str) -> Result<Article> {
        let (key, _) = self.chat(id, chat_id)?;
        let message = mid(message)?;
        self.read(|state| {
            let m = state.chat(&key)?.msg(message);
            let m = m.ok_or_else(|| bad("No such message"))?;
            let whole = m.whole.clone().or_else(|| m.extras.article.clone());
            whole.ok_or_else(|| bad("The message is no article"))
        })
    }
}

/// The peer side's operations (see the module's table); `None` for any
/// other.
pub(crate) fn peer_op(peer: &MockPeer, op: &str, body: &Value) -> Option<Result<Value>> {
    Some(match op {
        "send_extras" => send_extras(peer, body),
        "set_extras" => set_extras(peer, body),
        "keyboard" => set_keyboard(peer, body),
        "be_bot" => be_bot(peer, body),
        "mark_task" => mark_task(peer, body),
        "extras" => extras(peer, body),
        _ => return None,
    })
}

fn sample(state: &mut State, kind: MediaKind) -> Media {
    let sample = samples::sample(kind);
    let file = state.store_bytes(&sample.name, &sample.mime, &sample.bytes);
    let mut media = state.media_for(kind, file);
    media.width = sample.width;
    media.height = sample.height;
    media
}

fn send_extras(peer: &MockPeer, body: &Value) -> Result<Value> {
    let at = place(body, "chat")?;
    let text: String = arg_or(body, "text", String::new())?;
    let mut extras: Extras = arg_or(body, "extras", Extras::default())?;
    let kinds: Vec<MediaKind> = arg_or(body, "media", Vec::new())?;
    let answers = arg_or(body, "answers", Default::default())?;
    let whole: Option<Article> = arg_or(body, "whole", None)?;
    peer.network.write(|state| {
        let (key, thread) = peer.resolve(state, &at)?;
        let media: Vec<Media> = kinds.iter().map(|kind| sample(state, *kind)).collect();
        if let Some(card) = extras.card.as_mut() {
            card.media.extend(media);
        } else if let Some(article) = extras.article.as_mut().filter(|_| !media.is_empty()) {
            article.blocks.push(Block::Media {
                media,
                caption: RichLine::default(),
                url: String::new(),
            });
        }
        let mut content = Content::text(&text);
        content.extras = extras.clone();
        content.answers = answers;
        content.whole = whole;
        let id = state.post(peer.who(), &key, thread, content)?;
        Ok(json!({ "id": id.to_string() }))
    })
}

/// The newest message with this text, or whose checklist has this title.
fn named(state: &State, peer: &MockPeer, key: &str, text: &str) -> Result<u64> {
    let found = state.find(key, peer.who(), |m| {
        m.text == text || m.extras.checklist.as_ref().is_some_and(|l| l.title == text)
    });
    found.ok_or_else(|| bad(format!("No message {text:?}")))
}

fn set_extras(peer: &MockPeer, body: &Value) -> Result<Value> {
    let at = place(body, "chat")?;
    let text: String = arg_or(body, "text", String::new())?;
    let extras: Extras = arg_or(body, "extras", Extras::default())?;
    peer.network.write(|state| {
        let (key, _) = peer.resolve(state, &at)?;
        let id = named(state, peer, &key, &text)?;
        state.chat_mut(&key)?.msg_mut(id)?.extras = extras;
        state.tell_extras(&key, id);
        Ok(json!({}))
    })
}

fn set_keyboard(peer: &MockPeer, body: &Value) -> Result<Value> {
    let at = place(body, "chat")?;
    let keyboard: Option<ChatKeyboard> = arg_or(body, "keyboard", None)?;
    peer.network.write(|state| {
        let (key, _) = peer.resolve(state, &at)?;
        let last = state.find(&key, peer.who(), |m| m.from == peer.user());
        state.chat_mut(&key)?.keyboard = keyboard.map(|mut keyboard| {
            keyboard.message_id = last.map_or_else(String::new, |id| id.to_string());
            keyboard
        });
        state.tell_a(|state, account| {
            let chat = state.world.chats.get(&key)?;
            Some(LiveEvent::Keyboard {
                chat_id: State::chat_id(Who::device(account), &key, None),
                keyboard: state.keyboard_of(chat),
            })
        });
        Ok(json!({}))
    })
}

fn be_bot(peer: &MockPeer, body: &Value) -> Result<Value> {
    let menu: BotMenu = arg_or(body, "menu", BotMenu::default())?;
    let username: String = arg_or(body, "username", "test_bot".to_owned())?;
    let at = place(body, "chat")?;
    peer.network.write(|state| {
        let (key, _) = peer.resolve(state, &at)?;
        let chat = state.chat_mut(&key)?;
        chat.bot = Some(menu);
        chat.username = username;
        state.refresh(&key);
        Ok(json!({}))
    })
}

fn mark_task(peer: &MockPeer, body: &Value) -> Result<Value> {
    let at = place(body, "chat")?;
    let text: String = arg_or(body, "text", String::new())?;
    let task: i32 = arg_or(body, "task", 1)?;
    let done: bool = arg_or(body, "done", true)?;
    peer.network.write(|state| {
        let (key, _) = peer.resolve(state, &at)?;
        let id = named(state, peer, &key, &text)?;
        state.mark_task(peer.who(), &key, id, task, done)?;
        Ok(json!({}))
    })
}

fn extras(peer: &MockPeer, body: &Value) -> Result<Value> {
    let at = place(body, "chat")?;
    peer.network.read(|state| {
        let (key, thread) = peer.resolve(state, &at)?;
        let chat = state.chat(&key)?;
        let messages: Vec<Value> = chat
            .messages
            .iter()
            .filter(|m| state.visible(chat, m, peer.who(), thread.as_deref()))
            .map(|m| {
                json!({
                    "id": m.id.to_string(),
                    "text": m.text,
                    "extras": m.extras,
                    "pressed": m.pressed,
                    "linkCard": m.link_card,
                    "linkPreview": m.link_preview,
                    "pinNotice": m.pin_notice,
                    "media": m.media,
                    "poll": m.poll,
                })
            })
            .collect();
        Ok(json!({ "started": chat.started, "messages": messages }))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crm_chat_core::{ForwardHow, LinkTarget, NewPoll, SharedKind};
    use crm_chat_network::{Edits, Forwards, Joining, Jump, MessagePins, Network, Polls, Search};

    struct World(MockNetwork, std::path::PathBuf);

    impl Drop for World {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.1);
        }
    }

    async fn online(name: &str) -> World {
        let root = std::env::temp_dir().join(format!(
            "crm-chat-mock-extras-{name}-{}",
            std::process::id()
        ));
        let network = MockNetwork::new(root.clone());
        network.restore().await.expect("restored");
        World(network, root)
    }

    impl World {
        fn b(&self, op: &str, body: Value) -> Value {
            let answer = peer_op(&self.0.peer_b(), op, &body).expect("an op");
            answer.unwrap_or_else(|error| panic!("{op}: {error}"))
        }

        async fn say(&self, text: &str) -> Message {
            self.say_with(text, SendOptions::default()).await
        }

        async fn say_with(&self, text: &str, options: SendOptions) -> Message {
            let sent = self.0.send_message(A, "a:b", text, None, &options).await;
            self.settled(sent.expect("sent")).await
        }

        /// A sent message once the network has it, under its lasting id.
        async fn settled(&self, sent: Message) -> Message {
            for _ in 0..600 {
                let now = self.last().await;
                if now.sending.is_none() {
                    return now;
                }
                tokio::time::sleep(std::time::Duration::from_millis(20)).await;
            }
            panic!("{} was never sent", sent.id)
        }

        async fn last(&self) -> Message {
            let mut page = self.0.messages(A, "a:b", None).await.expect("messages");
            page.pop().expect("one")
        }

        async fn events(&self) -> Vec<LiveEvent> {
            self.0.updates(A, false).await.expect("events")
        }
    }

    fn photo(name: &str, caption: &str) -> Upload {
        serde_json::from_value(json!({
            "kind": "photo", "name": name, "data": "aGk=", "caption": caption, "spoiler": true,
        }))
        .expect("an upload")
    }

    #[tokio::test]
    async fn a_bots_buttons_are_pressed_and_answered() {
        let world = online("buttons").await;
        world.b(
            "send_extras",
            json!({"text": "Choose", "extras": {"buttons": [[
                {"id": "1", "text": "Yes", "does": {"_tag": "Answer"}},
                {"id": "2", "text": "Pay", "does": {"_tag": "Pay"}},
            ]]}, "answers": {"1": {"text": "Noted", "alert": true}}}),
        );
        let message = world.last().await;
        let extras = message.extras.expect("extras");
        assert_eq!(extras.buttons[0].len(), 2);
        let bots = world.0.bots().expect("bots");
        let said = bots.press_button(A, "a:b", &message.id, "1").await;
        assert_eq!(said.expect("said").text, "Noted");
        assert!(bots.press_button(A, "a:b", &message.id, "2").await.is_err());
        let seen = world.b("extras", json!({}));
        let messages = seen["messages"].as_array().expect("messages");
        let last = messages.last().expect("one");
        assert_eq!(last["pressed"], json!(["1"]));
        // The bot takes its buttons away.
        world.b("set_extras", json!({"text": "Choose", "extras": {}}));
        assert!(world.last().await.extras.is_none());
        let told = world.events().await.into_iter().any(
            |event| matches!(event, LiveEvent::Extras { extras: None, message_id, .. } if message_id == message.id),
        );
        assert!(told);
    }

    #[tokio::test]
    async fn a_command_is_run_with_what_it_needs() {
        let world = online("command").await;
        let who = json!({"name": "user", "about": "Who", "required": true});
        world.b(
            "be_bot",
            json!({"menu": {"commands": [{"command": "/ban", "about": "Out", "options": [who]}]}}),
        );
        let bots = world.0.bots().expect("bots");
        let wrong = bots.run_command(A, "a:b", "/ban").await;
        assert!(wrong.expect_err("more").to_string().contains("user"));
        assert!(bots.run_command(A, "a:b", "/bank").await.is_err());
        let done = bots.run_command(A, "a:b", "/ban user:Ann").await;
        done.expect("done");
        assert_eq!(world.last().await.text, "Done: /ban user:Ann");
    }

    #[tokio::test]
    async fn a_bot_is_started_by_its_link_and_shows_a_keyboard() {
        let world = online("bot").await;
        let direct = async || {
            let rows = world.0.chat_previews(A).await.expect("rows");
            rows.into_iter().find(|row| row.id == "a:b").expect("a row")
        };
        assert!(!direct().await.bot);
        world.b(
            "be_bot",
            json!({"menu": {"start": true, "about": "I help",
                "commands": [{"command": "/help", "about": "What I do"}]}}),
        );
        // Its row says so, and it is nobody's contact.
        assert!(direct().await.bot);
        let contacts = world.0.contacts().expect("contacts").contacts(A).await;
        let names: Vec<String> = contacts
            .expect("listed")
            .into_iter()
            .map(|c| c.name)
            .collect();
        assert_eq!(names, ["C"]);
        let target = world.0.open_link(A, "https://t.me/test_bot?start=abc");
        let LinkTarget::Bot { chat, start } = target.await.expect("a target") else {
            panic!("not a bot");
        };
        assert_eq!((chat.id.as_str(), start.as_str()), ("a:b", "abc"));
        let bots = world.0.bots().expect("bots");
        assert!(bots.bot_menu(A, "a:b").await.expect("a menu").start);
        let sent = bots.start_bot(A, "a:b", "abc").await.expect("started");
        assert_eq!(sent.text, "/start");
        assert!(!bots.bot_menu(A, "a:b").await.expect("a menu").start);
        assert_eq!(world.b("extras", json!({}))["started"], "abc");
        world.b("send_extras", json!({"text": "Hello"}));
        world.b(
            "keyboard",
            json!({"keyboard": {"rows": [[{"text": "Tea", "does": {"_tag": "Send"}}]]}}),
        );
        let keyboard = bots.chat_keyboard(A, "a:b").await.expect("asked");
        assert_eq!(
            keyboard.expect("a keyboard").message_id,
            world.last().await.id
        );
        world.b("keyboard", json!({"keyboard": null}));
        let gone = bots.chat_keyboard(A, "a:b").await.expect("asked");
        assert!(gone.is_none());
    }

    #[tokio::test]
    async fn who_read_it_and_when() {
        let world = online("readers").await;
        let first = world.say("One").await;
        let readers = world.0.readers().expect("readBy");
        let none = readers.read_by(A, "a:b", &first.id).await.expect("asked");
        assert!(none.people.is_empty() && none.refusal.is_empty());
        let write = |change: &dyn Fn(&mut State) -> Result<()>| world.0.write(|s| change(s));
        write(&|state| state.read_all(Who::user("b"), "b")).expect("read");
        let second = world.say("Two").await;
        let read = readers.read_by(A, "a:b", &first.id).await.expect("asked");
        assert_eq!(read.people[0].who.name, "B");
        assert!(read.people[0].at > 0);
        let none = readers.read_by(A, "a:b", &second.id).await.expect("asked");
        assert!(none.people.is_empty());
    }

    #[tokio::test]
    async fn a_star_is_as_own_and_in_the_list_until_it_is_taken_off() {
        let world = online("stars").await;
        world.say("Plain").await;
        let one = world.say("Star me").await;
        let stars: &dyn Stars = &world.0;
        world.events().await;
        stars
            .set_starred(A, "a:b", &one.id, true)
            .await
            .expect("starred");
        assert!(world.events().await.iter().any(|event| matches!(
            event,
            LiveEvent::Extras { extras: Some(extras), .. } if extras.starred
        )));
        let found = stars.starred(A).await.expect("the list");
        assert_eq!(found.len(), 1);
        assert_eq!(
            (found[0].chat_id.as_str(), &found[0].message.id),
            ("a:b", &one.id)
        );
        stars
            .set_starred(A, "a:b", &one.id, false)
            .await
            .expect("off");
        assert!(stars.starred(A).await.expect("the list").is_empty());
        assert!(world.last().await.extras.is_none());
    }

    #[tokio::test]
    async fn a_links_card_is_chosen_before_it_is_sent() {
        let world = online("card").await;
        let text = "See https://cards.example/one";
        let cards = world.0.link_cards().expect("linkCard");
        let usual = LinkCard::default();
        let card = cards.link_card(A, "a:b", text, &usual).await.expect("ok");
        assert_eq!(card.expect("a card").title, "Card one");
        let none = cards.link_card(A, "a:b", "No link", &usual).await;
        assert!(none.expect("ok").is_none());
        let with = |link| SendOptions {
            link: Some(link),
            ..SendOptions::default()
        };
        let off = LinkCard {
            off: true,
            ..LinkCard::default()
        };
        assert!(world.say_with(text, with(off)).await.link_preview.is_none());
        let big = LinkCard {
            large: Some(true),
            above: true,
            ..LinkCard::default()
        };
        let sent = world.say_with(text, with(big)).await.link_preview;
        let sent = sent.expect("a card");
        assert!(sent.large && sent.above_text);
        // B's link has its card too.
        world.b("send_extras", json!({"text": text}));
        let theirs = world.last().await.link_preview;
        assert_eq!(theirs.expect("a card").title, "Card one");
        // A page with a picture, which a card can show big.
        let blog = "https://telegram.org/blog/folders";
        let card = cards.link_card(A, "a:b", blog, &usual).await.expect("ok");
        let card = card.expect("a card");
        assert!(card.article && card.resizable && card.media.len() == 1);
    }

    #[tokio::test]
    async fn tasks_are_ticked_where_the_author_lets_others() {
        let world = online("tasks").await;
        let list = |title: &str, open: bool| {
            json!({"extras": {"checklist": {"title": title, "canMark": open, "canAdd": open,
                "tasks": [{"id": 1, "text": "Milk", "done": false}]}}})
        };
        world.b("send_extras", list("Mine alone", false));
        let closed = world.last().await;
        let lists = world.0.checklists().expect("checklists");
        let no = lists.mark_task(A, "a:b", &closed.id, 1, true).await;
        assert!(no.is_err());
        world.b("send_extras", list("Ours", true));
        let open = world.last().await;
        lists
            .mark_task(A, "a:b", &open.id, 1, true)
            .await
            .expect("ticked");
        lists
            .add_task(A, "a:b", &open.id, " Bread ")
            .await
            .expect("added");
        let now = world.last().await.extras.expect("extras").checklist;
        let tasks = now.expect("a list").tasks;
        assert_eq!(tasks[0].by.as_ref().expect("who").name, "A");
        assert_eq!((tasks[1].id, tasks[1].text.as_str()), (2, "Bread"));
    }

    #[tokio::test]
    async fn dice_effects_and_articles() {
        let world = online("dice").await;
        let dice = world.say("🎯").await.extras.expect("extras").dice;
        let dice = dice.expect("thrown");
        assert!((1..=6).contains(&dice.value));
        let options = SendOptions {
            effect: Some("102".into()),
            ..SendOptions::default()
        };
        let sent = world.say_with("Hurray", options).await.extras;
        assert_eq!(sent.expect("extras").effect.as_deref(), Some("102"));
        let effects = world.0.effects().expect("messageEffects");
        let party = effects.message_effect(A, "102").await.expect("known");
        assert!(party.emoji == "🎉" && party.animation.is_some());
        let articles = world.0.articles().expect("articles");
        let read = articles.article(A, "https://cards.example/article/x").await;
        assert_eq!(read.expect("ok").expect("an article").blocks.len(), 4);
        let none = articles.article(A, "https://cards.example/x").await;
        assert!(none.expect("ok").is_none());
        world.b(
            "send_extras",
            json!({"extras": {"article": {"cut": true, "blocks": []}},
                "whole": {"blocks": [{"_tag": "Divider"}]}}),
        );
        let cut = world.last().await;
        let whole = articles.whole_message(A, "a:b", &cut.id).await;
        assert_eq!(whole.expect("whole").blocks, [Block::Divider]);
    }

    #[tokio::test]
    async fn forwards_hide_who_and_what_they_said() {
        let world = online("forward").await;
        let sent = world.0.send_media(A, "a:b", photo("a.jpg", "Words")).await;
        let sent = world.settled(sent.expect("sent")).await;
        assert!(sent.media.as_ref().is_some_and(|media| media.spoiler));
        let ids = [sent.id.clone()];
        let how = |hide_sender, hide_caption| ForwardHow {
            hide_sender,
            hide_caption,
            silent: false,
        };
        let (plain_how, hidden_how, only_how) =
            (how(false, false), how(true, true), how(false, true));
        let plain = world.0.forward_how(A, "a:b", &ids, "a:b", &plain_how);
        assert!(plain.await.expect("sent")[0].forward.is_some());
        let hidden = world.0.forward_how(A, "a:b", &ids, "a:b", &hidden_how);
        let hidden = hidden.await.expect("sent");
        assert!(hidden[0].forward.is_none() && hidden[0].text.is_empty());
        let file = hidden[0].media.as_ref().expect("a photo");
        assert_eq!(file.caption, "");
        let only = world.0.forward_how(A, "a:b", &ids, "a:b", &only_how);
        assert!(only.await.is_err());
        // Another picture in the first one's place.
        let put = world
            .0
            .replace_media(A, "a:b", &sent.id, photo("b.jpg", "New"));
        let put = put.await.expect("replaced");
        assert!(put.edited && put.text == "New");
        assert_eq!(put.media.expect("a photo").name, "b.jpg");
    }

    #[tokio::test]
    async fn every_pin_is_listed_and_taken_off() {
        let world = online("pins").await;
        let mut ids = Vec::new();
        for text in ["One", "Two", "Three"] {
            ids.push(world.say(text).await.id);
        }
        world
            .0
            .set_message_pinned(A, "a:b", &ids[0], true)
            .await
            .expect("pinned");
        world
            .0
            .pin_with_notice(A, "a:b", &ids[2])
            .await
            .expect("pinned");
        let pins = world.0.pinned_messages(A, "a:b", None).await.expect("pins");
        let texts: Vec<_> = pins.messages.iter().map(|m| m.text.as_str()).collect();
        assert_eq!(texts, ["Three", "One"]);
        world.0.unpin_all(A, "a:b").await.expect("unpinned");
        let pins = world.0.pinned_messages(A, "a:b", None).await.expect("pins");
        assert!(pins.messages.is_empty());
    }

    #[tokio::test]
    async fn searches_have_kinds_dates_and_no_end() {
        let world = online("search").await;
        for at in 0..70 {
            world.say(&format!("word {at}")).await;
        }
        let photo = world.0.send_media(A, "a:b", photo("a.jpg", "word")).await;
        let photo = world.settled(photo.expect("sent")).await;
        let mut query = SearchQuery {
            chat_id: "a:b".into(),
            text: "word".into(),
            ..SearchQuery::default()
        };
        let mut all = 0;
        loop {
            let page = world.0.find_messages(A, &query).await.expect("found");
            all += page.messages.len();
            query.from = page.next;
            if query.from.is_none() {
                break;
            }
        }
        assert_eq!(all, 71);
        query.kind = Some(SharedKind::Media);
        let page = world.0.find_messages(A, &query).await.expect("found");
        assert_eq!(page.messages.len(), 1);
        assert_eq!(page.messages[0].message.id, photo.id);
        query.before = photo.date - 1000;
        let page = world.0.find_messages(A, &query).await.expect("found");
        assert!(page.messages.is_empty());
        let at = world.0.message_at(A, "a:b", photo.date + 5).await;
        assert_eq!(at.expect("asked"), Some(photo.id));
    }

    #[tokio::test]
    async fn an_open_poll_takes_options() {
        let world = online("polls").await;
        let poll: NewPoll = serde_json::from_value(json!({
            "question": "Tea?", "options": ["Yes", "No"], "anonymous": false,
            "multiple": false, "quiz": false, "open": true, "about": "At five",
            "photo": {"kind": "photo", "name": "q.jpg", "data": "aGk="},
            "optionPhotos": [null, {"kind": "photo", "name": "n.jpg", "data": "aGk="}],
        }))
        .expect("a poll");
        let options = SendOptions::default();
        let sent = world.0.send_poll(A, "a:b", &poll, &options);
        let sent = world.settled(sent.await.expect("sent")).await;
        let shown = sent.poll.expect("a poll");
        assert!(shown.can_add && shown.media.is_some() && shown.about == "At five");
        assert!(shown.options[0].media.is_none() && shown.options[1].media.is_some());
        world
            .0
            .add_poll_option(A, "a:b", &sent.id, "Maybe")
            .await
            .expect("added");
        world.0.vote(A, "a:b", &sent.id, &[2]).await.expect("voted");
        let voters = world.0.poll_voters_page(A, "a:b", &sent.id, 2, None).await;
        let voters = voters.expect("voters");
        assert!(voters.people[0].who.name == "A" && voters.people[0].at > 0);
        let now = world.last().await.poll.expect("a poll");
        assert_eq!(now.options[2].by.as_ref().expect("who").name, "A");
    }
}
