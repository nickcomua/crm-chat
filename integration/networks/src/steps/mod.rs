//! Every sentence of `scenarios/STEPS.md`, bound once with its network-half
//! meaning. Keywords do not matter: cucumber hands every step (Given, When,
//! Then) to [`dispatch`], which takes off a `within {s} seconds` ending and
//! runs the one binding whose sentence matches. A step no binding matches,
//! or more than one, fails; `tests/coverage.rs` checks that every step of
//! the shared scenarios matches exactly one.

use std::sync::LazyLock;
use std::time::Duration;

use anyhow::{anyhow, bail, Context as _, Result};
use crm_chat_core::{
    Activity, MemberRight, NoticeLevel, PersonAction, Relation, TopicKind, UnseenKind,
};
use futures::future::LocalBoxFuture;
use regex::Regex;

use crate::groups::Own;
use crate::sentence::{compile, within, ChatRef, Kind, MsgRef, Side};
use crate::world::{World, DEFAULT};
use places::Sort;

pub mod a;
pub mod b;
pub mod bio;
pub mod chat_view;
pub mod checks;
pub mod closed;
pub mod communities;
pub mod contacts;
pub mod features;
pub mod found;
pub mod live_files;
pub mod live_looks;
pub mod live_online;
pub mod live_rooms;
pub mod login;
pub mod own_photos;
pub mod own_stories;
pub mod people;
pub mod places;
pub mod push;
pub mod quick;
pub mod rights;
pub mod rooms;
pub mod run_forums;
pub mod sending;
pub mod settings;
pub mod speech;
pub mod stories;

/// What a step's sentence gave its binding.
#[derive(Debug, Clone, Default)]
pub struct Args {
    /// The placeholders, in order.
    pub caps: Vec<String>,
    /// A table under the step, header row first.
    pub table: Option<Vec<Vec<String>>>,
    /// `within {s} seconds`.
    pub within: Option<Duration>,
}

impl Args {
    pub fn text(&self, at: usize) -> &str {
        self.caps.get(at).map(String::as_str).unwrap_or_default()
    }

    pub fn n(&self, at: usize) -> Result<i64> {
        self.text(at)
            .parse()
            .with_context(|| format!("not a number: {:?}", self.text(at)))
    }

    pub fn chat(&self, at: usize) -> Result<ChatRef> {
        ChatRef::parse(self.text(at))
    }

    pub fn msg(&self, at: usize) -> Result<MsgRef> {
        MsgRef::parse(self.text(at))
    }

    pub fn kind(&self, at: usize) -> Result<Kind> {
        Kind::parse(self.text(at))
    }

    /// The check's bound: its own, or 15 s.
    pub fn bound(&self) -> Duration {
        self.within.unwrap_or(DEFAULT)
    }

    /// A `from` / `text` table's rows.
    pub fn rows(&self) -> Result<Vec<(String, String)>> {
        let table = self
            .table
            .as_ref()
            .ok_or_else(|| anyhow!("the step has no table"))?;
        let header = table.first().ok_or_else(|| anyhow!("the table is empty"))?;
        let from = header.iter().position(|h| h == "from");
        let text = header.iter().position(|h| h == "text");
        let (Some(from), Some(text)) = (from, text) else {
            bail!("the table has no from and text columns");
        };
        Ok(table[1..]
            .iter()
            .map(|row| (row[from].clone(), row[text].clone()))
            .collect())
    }
}

/// A binding's work.
pub type Handler = for<'a> fn(&'a mut World, Args) -> LocalBoxFuture<'a, Result<()>>;

pub struct Binding {
    /// As `scenarios/STEPS.md` writes it.
    pub sentence: &'static str,
    pub regex: Regex,
    pub handler: Handler,
    /// An action (A, A elsewhere or B doing something), not a check:
    /// its start and end are noted (a push is counted from the end).
    pub action: bool,
}

impl Binding {
    fn new(sentence: &'static str, handler: Handler) -> Self {
        Self {
            sentence,
            regex: compile(sentence),
            handler,
            action: false,
        }
    }
}

macro_rules! bind {
    ($sentence:expr, $f:path) => {
        Binding::new($sentence, |w, a| Box::pin($f(w, a)))
    };
    ($sentence:expr, $f:path, $($extra:expr),+) => {
        Binding::new($sentence, |w, a| Box::pin($f(w, a, $($extra),+)))
    };
}

/// [`bind!`] for a sentence of `scenarios/live-only/`, which the UI half does
/// not know: `integration/ui/coverage.mjs` finds the shared ones by their
/// macro.
macro_rules! live {
    ($($binding:tt)*) => {
        bind!($($binding)*)
    };
}

/// Every binding.
pub fn bindings() -> &'static [Binding] {
    static ALL: LazyLock<Vec<Binding>> = LazyLock::new(|| {
        let mut all = table();
        // Everything before the first check is an action.
        let checks = all
            .iter()
            .position(|b| b.sentence == "{chat} shows {n} unread")
            .unwrap_or(all.len());
        for binding in &mut all[..checks] {
            binding.action = true;
        }
        all
    });
    &ALL
}

/// The bindings a step matches (its `within` ending taken off).
pub fn matching(step: &str) -> Vec<&'static Binding> {
    let (sentence, _) = within(step);
    bindings()
        .iter()
        .filter(|binding| binding.regex.is_match(sentence) || binding.regex.is_match(step))
        .collect()
}

/// Runs one step.
pub async fn run(world: &mut World, step: &cucumber::gherkin::Step) -> Result<()> {
    let found = matching(&step.value);
    let binding = match found.as_slice() {
        [one] => *one,
        [] => bail!("no binding for the step {:?}", step.value),
        many => bail!(
            "the step {:?} matches {} bindings: {:?}",
            step.value,
            many.len(),
            many.iter().map(|b| b.sentence).collect::<Vec<_>>()
        ),
    };
    // The whole sentence when the binding takes `within` itself.
    let (sentence, bound) = within(&step.value);
    let caps = binding
        .regex
        .captures(sentence)
        .or_else(|| binding.regex.captures(&step.value))
        .ok_or_else(|| anyhow!("the step stopped matching"))?;
    let args = Args {
        caps: caps
            .iter()
            .skip(1)
            .map(|m| m.map(|m| m.as_str().to_owned()).unwrap_or_default())
            .collect(),
        table: step.table.as_ref().map(|table| table.rows.clone()),
        within: bound,
    };
    world.steps += 1;
    if binding.action {
        world.action_at = std::time::Instant::now();
    }
    let result = (binding.handler)(world, args).await;
    if binding.action {
        world.action_done = std::time::Instant::now();
    }
    result
}

/// The one step function cucumber is given: every step comes here.
pub fn dispatch(world: &mut World, context: cucumber::step::Context) -> LocalBoxFuture<'_, ()> {
    Box::pin(async move {
        if let Err(error) = run(world, &context.step).await {
            panic!("{error:#}");
        }
    })
}

fn table() -> Vec<Binding> {
    vec![
        // A: setup and actions.
        bind!("A has a chat with B", a::has_chat_with_b),
        bind!("A and B are in the group {text}", a::in_group, false),
        bind!("A and B are in the forum {text}", a::in_group, true),
        bind!("B is a stranger to A", a::stranger),
        // Stories, profile photos and posts (stories.rs).
        bind!("B has a story", stories::b_has_story),
        bind!("B has posts", stories::b_has_posts),
        bind!("B has a profile photo", stories::b_has_photo),
        bind!("A watches B's stories", stories::watches),
        bind!("A replies {text} to B's story", stories::replies),
        bind!("A reacts to B's story", stories::reacts),
        bind!("A takes the reaction to B's story back", stories::takes_back),
        bind!(
            "A opens the profile photos of {chat}",
            stories::opens_photos
        ),
        bind!("A opens B's posts", stories::opens_posts),
        bind!("A sends B's newest post to {chat}", stories::sends_post),
        // A's own stories (own_stories.rs).
        bind!("A puts up the story {text} for B", own_stories::puts_up),
        bind!(
            "A puts up a photo with {text} as a story for B",
            own_stories::puts_up_photo
        ),
        bind!("A takes A's story {text} down", own_stories::takes_down),
        // A's own photos and a group's (own_photos.rs).
        bind!("A adds a profile photo", own_photos::adds_own),
        bind!("A deletes A's new profile photo", own_photos::deletes_own),
        bind!("A adds a photo to {chat}", own_photos::adds_to_chat),
        bind!(
            "A deletes the new photo of {chat}",
            own_photos::deletes_from_chat
        ),
        // The account's settings (settings.rs).
        bind!("A adds {text} to A's name", settings::adds_name),
        bind!("A's old name is put back", settings::details_back),
        bind!("A changes A's birthday to 29 February", settings::birthday),
        bind!("A's old birthday is put back", settings::details_back),
        bind!("A lets nobody see A's bio", settings::nobody_sees_bio),
        bind!("A always lets B see A's bio", settings::b_always_sees_bio),
        bind!("A's old privacy is put back", settings::privacy_back),
        bind!(
            "A sets auto-delete in new chats to 1 day",
            settings::new_chats_delete
        ),
        bind!(
            "A's old timer for new chats is put back",
            settings::new_chats_back
        ),
        bind!("A unblocks B from the list", settings::unblocks_from_list),
        bind!("A clears the files of the chat with B", settings::clears_chat),
        bind!("A clears all files", settings::clears_all),
        // Bios and descriptions (bio.rs).
        bind!("B's bio is {text}", bio::b_has),
        bind!("B's old bio is put back", bio::b_puts_back),
        bind!("A changes A's bio to {text}", bio::a_changes),
        bind!("A removes A's bio", bio::a_removes),
        bind!("A's old bio is put back", bio::a_puts_back),
        bind!("A tries a bio one character too long", bio::a_tries_too_long),
        bind!("the description of {chat} is {text}", bio::described),
        bind!(
            "the old description of {chat} is put back",
            bio::description_put_back
        ),
        bind!("A is not in the channel {text}", a::not_in_channel),
        bind!("A is in the channel {text}", a::in_channel),
        bind!("A is logged out", login::logged_out),
        bind!("A's account has a password", login::has_password),
        bind!(
            "A's account logs in by e-mail, with no address yet",
            login::wants_email
        ),
        bind!("A is online", a::online),
        bind!("A goes offline", a::offline),
        bind!("A comes online", a::comes_online),
        bind!("A restarts the app", a::restarts),
        bind!(
            "A restarts the app while {msg} is uploading",
            a::restarts_while_uploading
        ),
        bind!("A loses its network", a::loses_network),
        bind!("A's network comes back", a::network_back),
        bind!("A's network changes", a::network_changes),
        bind!("{n} seconds pass", a::seconds_pass),
        bind!("A has {chat} open", a::has_open),
        bind!("A reads {chat}", a::reads),
        bind!(
            "A reads {chat} before its history loads",
            a::reads_before_history
        ),
        bind!("A sends {text} to {chat}", a::sends, a::Send::Plain),
        bind!(
            "A sends {n} numbered messages {text} to {chat}",
            a::sends_numbered
        ),
        bind!(
            "A sends {text} to {chat} without sound",
            a::sends,
            a::Send::Silent
        ),
        bind!(
            "A sends {text} to {chat} when B comes online",
            a::sends,
            a::Send::WhenOnline
        ),
        bind!(
            "A sends a {kind} to {chat}",
            a::sends_media,
            a::Size::Sample
        ),
        bind!(
            "A sends a {kind} of {n} MB to {chat}",
            a::sends_media,
            a::Size::Megabytes
        ),
        bind!(
            "A sends a voice message of {n} seconds to {chat}",
            a::sends_media,
            a::Size::Seconds
        ),
        bind!(
            "A sends a photo as a file to {chat}",
            sending::a_sends,
            sending::How::AsFile
        ),
        bind!(
            "A sends a covered photo to {chat}",
            sending::a_sends,
            sending::How::Covered
        ),
        bind!(
            "A sends a photo to {chat} that goes {n} seconds after opening",
            sending::a_sends,
            sending::How::Seconds
        ),
        bind!(
            "A sends a sticker from the pack {text} to {chat}",
            a::sends_sticker
        ),
        bind!(
            "A sends the first sticker of A's own packs to {chat}",
            a::sends_own_sticker
        ),
        bind!("A replies to {msg} with {text}", a::replies),
        bind!("A edits {msg} to {text}", a::edits),
        bind!("A deletes {msg} for everyone", a::deletes),
        bind!(
            "A forgets the deleted messages of {chat}",
            a::forgets_deleted
        ),
        bind!("A reacts {emoji} to {msg}", a::reacts, true),
        bind!(
            "A takes back the reaction {emoji} on {msg}",
            a::reacts,
            false
        ),
        bind!("A forwards {msg} to {chat}", a::forwards),
        bind!(
            "A forwards {msg} to {chat} without its sender",
            sending::forwards,
            sending::Forward::NoSender
        ),
        bind!(
            "A forwards {msg} to {chat} without its caption",
            sending::forwards,
            sending::Forward::NoCaption
        ),
        bind!(
            "A forwards {msg} to {chat} with the comment {text}",
            sending::forwards,
            sending::Forward::Comment
        ),
        bind!(
            "A sends {text} to {chat} without a link card",
            sending::sends_with,
            sending::With::NoCard
        ),
        bind!(
            "A sends {text} to {chat} with the link card above",
            sending::sends_with,
            sending::With::CardAbove
        ),
        bind!(
            "A sends {text} to {chat} with a big link card",
            sending::sends_with,
            sending::With::BigCard
        ),
        bind!(
            "A sends {text} to {chat} with a small link card",
            sending::sends_with,
            sending::With::SmallCard
        ),
        bind!(
            "A looks for public posts with {text}",
            sending::looks_for_public
        ),
        bind!(
            "A creates a poll {text} with a picture, and one for each of the options {text}, in {chat}",
            sending::creates_poll_with_pictures
        ),
        bind!(
            "A sends {text} to {chat} with an effect",
            sending::sends_with,
            sending::With::Effect
        ),
        bind!("A throws a die in {chat}", sending::throws_die),
        bind!(
            "A puts another picture in place of {msg}",
            sending::replaces
        ),
        bind!("A unpins all messages in {chat}", sending::unpins_all),
        bind!("A pins {msg} and tells everyone", sending::pins_loudly),
        bind!(
            "A looks for {text} with {text} in {chat}",
            sending::looks_for,
            true
        ),
        bind!(
            "A looks for {text} of before today in {chat}",
            sending::looks_for,
            false
        ),
        bind!(
            "A goes to today in the calendar of {chat}",
            sending::goes_to_today
        ),
        bind!(
            "A adds the option {text} to the poll {text}",
            sending::adds_option
        ),
        bind!(
            "B sends a poll {text} with the options {text} that others may add to in {chat}",
            sending::b_sends_open_poll
        ),
        bind!("A pins {msg}", a::pins_message, true),
        bind!("A unpins {msg}", a::pins_message, false),
        bind!("A pins {chat}", a::pins_chat, true),
        bind!("A unpins {chat}", a::pins_chat, false),
        bind!("A archives {chat}", a::archives, true),
        bind!("A unarchives {chat}", a::archives, false),
        bind!("A marks {chat} unread", a::marks_unread),
        bind!("A mutes {chat}", a::mutes, true),
        bind!("A unmutes {chat}", a::mutes, false),
        live!("A mutes {chat} for {n} seconds", found::mutes_for_seconds),
        bind!("A sets the draft {text} in {chat}", a::sets_draft),
        bind!("A starts typing in {chat}", a::typing, Activity::Typing),
        bind!("A stops typing in {chat}", a::typing, Activity::Cancel),
        bind!(
            "A starts recording a voice message in {chat}",
            a::typing,
            Activity::RecordingVoice
        ),
        bind!("A plays {msg}", a::plays),
        bind!("A opens {msg}", a::opens),
        bind!("A translates {msg} into English", a::translates),
        bind!("A searches {chat} for {text}", a::searches_chat, false),
        bind!("A searches all chats for {text}", a::searches_all),
        bind!(
            "A searches {chat} for messages from B",
            a::searches_from_b,
            false
        ),
        bind!(
            "A searches {chat} for {text} from B",
            a::searches_from_b,
            true
        ),
        bind!(
            "A searches the chat list for B's name",
            a::searches_chat_list
        ),
        bind!("A pages {chat} back {n} pages", a::pages_back),
        bind!(
            "A pages {chat} back to its first message",
            a::pages_to_first
        ),
        bind!("A votes {text} in the poll {text}", a::votes, 1),
        bind!("A votes {text} and {text} in the poll {text}", a::votes, 2),
        bind!("A takes back its vote in the poll {text}", a::votes, 0),
        bind!(
            "A creates a multiple-answer poll {text} with the options {text} in {chat}",
            a::creates_poll,
            false
        ),
        bind!(
            "A creates a quiz {text} with the options {text}, the right one {text}, in {chat}",
            a::creates_poll,
            true
        ),
        bind!("A closes the poll {text}", a::closes_poll),
        bind!("A sends the location {text} to {chat}", places::a_sends, false),
        bind!(
            "A sends the place {text} at {text} to {chat}",
            places::a_sends,
            true
        ),
        bind!(
            "A shares its live location {text} in {chat} for {n} minutes",
            places::a_shares
        ),
        bind!("A's live location moves to {text}", places::a_moves),
        bind!("A stops sharing its live location", places::a_stops),
        bind!(
            "A sends the contact {text} with the number {text} to {chat}",
            places::a_sends_contact
        ),
        bind!(
            "A has the contacts {text} with B's number and {text} with the number {text}",
            contacts::a_has_contacts
        ),
        bind!(
            "A lets the network look for its contacts",
            contacts::a_lets_network_look
        ),
        bind!(
            "A schedules {text} in {chat} for {n} minutes from now",
            a::schedules
        ),
        bind!(
            "A moves the scheduled {text} one day later",
            a::scheduled,
            a::Scheduled::DayLater
        ),
        bind!(
            "A sends the scheduled {text} now",
            a::scheduled,
            a::Scheduled::Now
        ),
        bind!(
            "A deletes the scheduled {text}",
            a::scheduled,
            a::Scheduled::Delete
        ),
        bind!("A adds the sticker pack {text}", a::sticker_pack, true),
        bind!("A removes the sticker pack {text}", a::sticker_pack, false),
        bind!("A turns ghost mode on", a::ghost, true),
        bind!("A turns ghost mode off", a::ghost, false),
        bind!("A always uses ghost mode with B", a::ghost_with_b, true),
        bind!("A never uses ghost mode with B", a::ghost_with_b, false),
        bind!("A turns ghost mode on in {chat}", a::ghost_here, true),
        bind!("A turns ghost mode off in {chat}", a::ghost_here, false),
        bind!("A turns the background download on", a::background, true),
        bind!("A turns the background download off", a::background, false),
        bind!(
            "A sets auto-delete in {chat} to 1 day",
            a::auto_delete,
            86_400
        ),
        bind!("A turns auto-delete off in {chat}", a::auto_delete, 0),
        bind!(
            "A opens the link to the channel {text}",
            a::opens_link,
            a::Link::Public
        ),
        bind!(
            "A opens the link to the newest post of the channel {text}",
            a::opens_link,
            a::Link::Post
        ),
        bind!(
            "A opens the invite link to the channel {text}",
            a::opens_link,
            a::Link::Invite
        ),
        bind!(
            "A opens a broken invite link",
            a::opens_link,
            a::Link::Broken
        ),
        bind!("A joins the channel {text}", a::joins, true),
        bind!("A leaves the channel {text}", a::joins, false),
        bind!("A comments {text} on {msg}", a::comments),
        bind!("A accepts the request from B", people::answers_request, true),
        bind!("A declines the request from B", people::answers_request, false),
        // People, Delete chat and made groups (steps/people.rs).
        bind!("A looks for B on the network", people::looks_for_b),
        bind!(
            "A looks for B's number on the network",
            people::looks_for_number
        ),
        bind!(
            "A writes {text} to B from the people found",
            people::writes_from_found
        ),
        bind!("A asks B to be friends", people::relates, PersonAction::Add),
        bind!(
            "A takes back the request to B",
            people::relates,
            PersonAction::Cancel
        ),
        bind!("A accepts B's request", people::relates, PersonAction::Accept),
        bind!("A declines B's request", people::relates, PersonAction::Decline),
        bind!(
            "A removes B from friends",
            people::relates,
            PersonAction::Remove
        ),
        bind!("A blocks B", people::relates, PersonAction::Block),
        bind!("A unblocks B", people::relates, PersonAction::Unblock),
        bind!("B asks A to be friends", people::b_relates, PersonAction::Add),
        bind!("B accepts A's request", people::b_relates, PersonAction::Accept),
        bind!(
            "B sets the chat with A to delete new messages after 1 day",
            b::sets_timer,
            86_400
        ),
        bind!(
            "B sets the chat with A to keep new messages",
            b::sets_timer,
            0
        ),
        bind!("A deletes {chat}", people::deletes_chat, false),
        bind!("A deletes {chat} for both sides", people::deletes_chat, true),
        bind!("A makes a group {text} with B", people::makes_group),
        bind!("A leaves the group {text}", people::leaves_group),
        bind!("B leaves the group {text}", people::b_leaves_group),
        bind!("A logs out", a::logs_out),
        // A: login.
        bind!(
            "A begins logging in by QR code",
            login::begin,
            login::How::Qr
        ),
        bind!(
            "A begins logging in with its phone number",
            login::begin,
            login::How::Phone
        ),
        bind!(
            "A begins logging in through the network's web page",
            login::begin,
            login::How::Window
        ),
        bind!(
            "A begins logging in with a code for its phone",
            login::begin,
            login::How::PairCode
        ),
        bind!(
            "A is shown a code to type on its phone",
            login::shown_pair_code
        ),
        bind!("A is shown a QR code", login::shown_qr, false),
        bind!("A is shown a different QR code", login::shown_qr, true),
        bind!("A elsewhere approves the QR code", login::approves),
        bind!(
            "A is asked for a code",
            login::asked,
            login::Ask::Code,
            false
        ),
        bind!(
            "A is asked for a code again, told it was wrong",
            login::asked,
            login::Ask::Code,
            true
        ),
        bind!(
            "A is asked for its e-mail address",
            login::asked,
            login::Ask::Email,
            false
        ),
        bind!(
            "A is asked for its e-mail address again, told it was wrong",
            login::asked,
            login::Ask::Email,
            true
        ),
        bind!(
            "A enters a wrong e-mail address",
            login::enters,
            login::Ask::Email,
            false
        ),
        bind!(
            "A enters its e-mail address",
            login::enters,
            login::Ask::Email,
            true
        ),
        bind!(
            "A is asked for the code sent to its e-mail address",
            login::asked,
            login::Ask::EmailCode,
            false
        ),
        bind!(
            "A is asked for the code sent to its e-mail address again, told it was wrong",
            login::asked,
            login::Ask::EmailCode,
            true
        ),
        bind!(
            "A enters the code sent to its e-mail address",
            login::enters,
            login::Ask::EmailCode,
            true
        ),
        bind!(
            "A enters a wrong code from its e-mail",
            login::enters,
            login::Ask::EmailCode,
            false
        ),
        bind!(
            "A is asked for its password",
            login::asked,
            login::Ask::Password,
            false
        ),
        bind!(
            "A is asked for its password again, told it was wrong",
            login::asked,
            login::Ask::Password,
            true
        ),
        bind!(
            "A enters a wrong code",
            login::enters,
            login::Ask::Code,
            false
        ),
        bind!(
            "A enters the code it was sent",
            login::enters,
            login::Ask::Code,
            true
        ),
        bind!(
            "A enters a wrong password",
            login::enters,
            login::Ask::Password,
            false
        ),
        bind!(
            "A enters its password",
            login::enters,
            login::Ask::Password,
            true
        ),
        bind!(
            "A is asked to open the network's login page",
            login::asked_window
        ),
        bind!("the login page hands back A's session", login::hands_back),
        bind!("A is logged in", login::logged_in),
        bind!("A elsewhere ends A's session here", login::ends_session),
        // A elsewhere.
        bind!("A elsewhere reads {chat}", b::elsewhere_reads),
        bind!("A elsewhere sends {text} to {chat}", b::elsewhere_sends),
        bind!("A elsewhere edits {msg} to {text}", b::elsewhere_edits),
        bind!(
            "A elsewhere deletes {msg} for everyone",
            b::elsewhere_deletes
        ),
        bind!("A elsewhere reacts {emoji} to {msg}", b::elsewhere_reacts),
        bind!(
            "A elsewhere pins {chat}",
            b::elsewhere_marks,
            b::Mark::Pin(true)
        ),
        bind!(
            "A elsewhere unpins {chat}",
            b::elsewhere_marks,
            b::Mark::Pin(false)
        ),
        bind!(
            "A elsewhere archives {chat}",
            b::elsewhere_marks,
            b::Mark::Archive(true)
        ),
        bind!(
            "A elsewhere unarchives {chat}",
            b::elsewhere_marks,
            b::Mark::Archive(false)
        ),
        bind!(
            "A elsewhere mutes {chat}",
            b::elsewhere_marks,
            b::Mark::Mute(true)
        ),
        bind!(
            "A elsewhere unmutes {chat}",
            b::elsewhere_marks,
            b::Mark::Mute(false)
        ),
        bind!(
            "A elsewhere sets the draft {text} in {chat}",
            b::elsewhere_draft
        ),
        bind!(
            "A goes through the unseen mentions of {chat}, {text} the last",
            chat_view::goes_through,
            UnseenKind::Mention
        ),
        bind!(
            "A goes through the unseen reactions of {chat}, {text} the last",
            chat_view::goes_through,
            UnseenKind::Reaction
        ),
        bind!("A's double tap reaction is {emoji}", chat_view::set_quick),
        bind!("A double taps {msg}", chat_view::double_taps),
        bind!(
            "A plays {msg} from its middle, with the bytes B sent",
            chat_view::plays_middle
        ),
        bind!("A saves the GIF from B", chat_view::saves_gif),
        bind!(
            "A sends the newest saved GIF to {chat}",
            chat_view::sends_saved_gif
        ),
        bind!(
            "A searches GIFs for {text} and sends the first to {chat}",
            chat_view::sends_found_gif
        ),
        bind!(
            "A answers only {text} of {msg} with {text}",
            chat_view::answers_part
        ),
        bind!(
            "A answers {text} in {chat} with {text}",
            chat_view::answers_elsewhere
        ),
        bind!("A starts naming B in {chat}", chat_view::starts_naming),
        bind!(
            "A writes {text} to {chat}, with {text} made bold",
            chat_view::sends_bold
        ),
        // B: actions (Peer).
        bind!("B sends {text}", b::sends, false),
        bind!("B sends {text} in {chat}", b::sends, true),
        bind!(
            "B sends {n} numbered messages {text}",
            b::sends_numbered,
            false
        ),
        bind!(
            "B sends {n} numbered messages {text} in {chat}",
            b::sends_numbered,
            true
        ),
        bind!("B sends a {kind}", b::sends_media, b::Media::Sample),
        bind!(
            "B sends a {kind} of {n} MB",
            b::sends_media,
            b::Media::Megabytes
        ),
        bind!(
            "B sends a voice message of {n} seconds",
            b::sends_media,
            b::Media::Seconds
        ),
        bind!(
            "B sends a {kind} with the caption {text}",
            b::sends_media,
            b::Media::Caption
        ),
        bind!(
            "B sends a {kind} and a {kind} with the caption {text}",
            b::sends_two_files
        ),
        bind!("B sends an album of {n} photos", b::sends_album),
        bind!("B sends a sticker from the pack {text}", b::sends_sticker),
        bind!(
            "B sends a poll {text} with the options {text} in {chat}",
            b::sends_poll,
            2
        ),
        bind!(
            "B sends a quiz {text} with the options {text}, the right one {text}, in {chat}",
            b::sends_poll,
            3
        ),
        bind!(
            "B sends a quiz {text} with the options {text}, the right one {text}, explained {text}, in {chat}",
            b::sends_poll,
            4
        ),
        bind!("B sends the location {text}", places::b_sends, false),
        bind!("B sends the place {text} at {text}", places::b_sends, true),
        bind!(
            "B shares its live location {text} for {n} minutes",
            places::b_shares
        ),
        bind!("B's live location moves to {text}", places::b_moves),
        bind!("B stops sharing its live location", places::b_stops),
        bind!(
            "B sends the contact {text} with the number {text}",
            places::b_sends_contact
        ),
        bind!("B posts {text} in the channel {text}", b::posts),
        bind!(
            "B posts a {kind} in the channel {text}",
            b::sends_media,
            b::Media::Post
        ),
        bind!("B has {text} in its own notes", b::has_in_notes),
        bind!("B forwards {msg} to the chat with A", b::forwards),
        bind!("B replies to {msg} with {text}", b::replies),
        bind!("B edits {msg} to {text}", b::edits),
        bind!("B deletes {msg}", b::deletes),
        bind!("B reacts {emoji} to {msg}", b::reacts, true),
        bind!(
            "B takes back the reaction {emoji} on {msg}",
            b::reacts,
            false
        ),
        bind!("B pins {msg}", b::pins),
        bind!("B votes {text} in the poll {text}", b::votes),
        bind!("B reads the chat with A", b::reads),
        bind!("B reads the group {text}", b::reads_group),
        bind!("B plays {msg}", b::plays),
        bind!("B starts typing", b::typing, Activity::Typing, false),
        bind!(
            "B starts typing in {chat}",
            b::typing,
            Activity::Typing,
            true
        ),
        bind!("B stops typing", b::typing, Activity::Cancel, false),
        bind!(
            "B starts recording a voice message",
            b::typing,
            Activity::RecordingVoice,
            false
        ),
        bind!("B goes offline", b::presence, false),
        bind!("B comes online", b::presence, true),
        bind!("B mentions A in the group {text} with {text}", b::mentions),
        // Checks: the chat list, unread, history.
        bind!("{chat} shows {n} unread", checks::shows_unread),
        bind!("{chat} is {state}", checks::is_state, false),
        bind!("A elsewhere sees {chat} {state}", checks::is_state, true),
        live!("A's open app shows {chat} {state}", checks::open_app_shows),
        bind!("{chat} is first in the chat list", checks::is_first),
        bind!("{chat} has a photo in the chat list", checks::row_has_photo),
        bind!("{chat} is in the chat list", checks::in_list, true),
        bind!("{chat} is not in the chat list", checks::in_list, false),
        bind!("A's chat list lists {chat}", checks::lists, false),
        bind!(
            "A's chat list lists {chat} before A is connected",
            checks::lists,
            true
        ),
        bind!("the preview of {chat} reads {text}", checks::preview_reads),
        bind!(
            "the preview of {chat} is its newest message",
            checks::preview_is_newest
        ),
        bind!("the preview of {chat} is marked read", checks::preview_read),
        bind!("the preview of {chat} names A", checks::preview_by_a),
        bind!("the preview of {chat} names B", checks::preview_by_b),
        bind!(
            "{chat} has the draft {text}",
            checks::draft,
            checks::Draft::Here
        ),
        bind!("{chat} has no draft", checks::draft, checks::Draft::None),
        bind!(
            "A elsewhere sees the draft {text} in {chat}",
            checks::draft,
            checks::Draft::Elsewhere
        ),
        bind!(
            "{chat} is among A's message requests",
            checks::among_requests,
            true
        ),
        bind!(
            "{chat} is not among A's message requests",
            checks::among_requests,
            false
        ),
        bind!("the search lists {chat}", checks::search_lists),
        bind!(
            "the last {n} messages of {chat} are, oldest first:",
            checks::last_messages
        ),
        bind!(
            "the chat with B has at least {n} pages of history",
            checks::at_least_pages
        ),
        bind!(
            "each older page of {chat} ends just before the page after it",
            checks::pages_join
        ),
        bind!(
            "A has the same last {n} pages of {chat} as B",
            checks::same_pages
        ),
        bind!(
            "A has the same first message of {chat} as B",
            checks::same_first
        ),
        bind!("A sees the newest messages of {chat}", checks::sees_newest),
        bind!(
            "the background download counts more downloaded chats",
            checks::background_moves
        ),
        bind!(
            "the background download makes no progress for {s} seconds",
            checks::background_stops
        ),
        bind!(
            "{chat} shows an unread mention",
            checks::unread_mention,
            true
        ),
        bind!(
            "{chat} shows no unread mention",
            checks::unread_mention,
            false
        ),
        bind!(
            "{chat} has no unseen mention",
            chat_view::none_unseen,
            UnseenKind::Mention
        ),
        bind!(
            "{chat} has no unseen reaction",
            chat_view::none_unseen,
            UnseenKind::Reaction
        ),
        bind!("A is offered B's name in {chat}", chat_view::offers_name),
        bind!(
            "B is among those who reacted to {msg}, with {emoji}",
            chat_view::among_reactors
        ),
        // Checks: messages.
        bind!("A sees {text} from B in {chat}", checks::sees, false),
        bind!("A sees {text} from A in {chat}", checks::sees, true),
        bind!("{msg} is from B", checks::is_from_b),
        bind!("{msg} quotes {text}", checks::quotes, false),
        bind!("{msg} quotes only {text}", chat_view::quotes_only),
        bind!("{msg} quotes a deleted message", checks::quotes, true),
        bind!("{msg} now reads {text}, marked edited", checks::now_reads),
        bind!("{msg} keeps its earlier text {text}", checks::keeps_earlier),
        bind!("{msg} is gone from {chat}", checks::gone),
        bind!("A has {text} exactly once in {chat}", checks::a_has_once),
        bind!("{msg} is not in {chat}", checks::gone),
        bind!(
            "{msg} stays in {chat}, marked deleted",
            checks::marked_deleted
        ),
        bind!(
            "{msg} shows the reaction {emoji} from A",
            checks::reaction,
            crate::sentence::Side::A
        ),
        bind!(
            "{msg} shows the reaction {emoji} from B",
            checks::reaction,
            crate::sentence::Side::B
        ),
        bind!("{msg} shows no reactions", checks::no_reactions),
        bind!(
            "{msg} shows it was forwarded from B",
            checks::forwarded_from_b
        ),
        bind!(
            "{msg} shows {text} as bold",
            checks::entity,
            checks::Style::Bold
        ),
        bind!(
            "{msg} shows {text} as a spoiler",
            checks::entity,
            checks::Style::Spoiler
        ),
        bind!(
            "{msg} shows a translation containing {text}",
            checks::translation
        ),
        bind!(
            "{msg} shows a custom emoji from the pack {text}",
            checks::custom_emoji
        ),
        bind!("{msg} counts {n} comment", checks::counts_comments),
        bind!(
            "A's own notes list the chat with B as a source",
            checks::notes_source
        ),
        bind!(
            "the notes saved from the chat with B include {text}",
            checks::notes_include
        ),
        // Checks: marks on A's messages.
        bind!(
            "{msg} is marked sending",
            checks::mark,
            checks::Mark::Sending,
            true
        ),
        bind!(
            "{msg} is marked sent",
            checks::mark,
            checks::Mark::Sent,
            true
        ),
        bind!(
            "{msg} is marked delivered",
            checks::mark,
            checks::Mark::Delivered,
            true
        ),
        bind!(
            "{msg} is not marked delivered",
            checks::mark,
            checks::Mark::Delivered,
            false
        ),
        bind!(
            "{msg} is marked read",
            checks::mark,
            checks::Mark::Read,
            true
        ),
        bind!(
            "{msg} is not marked read",
            checks::mark,
            checks::Mark::Read,
            false
        ),
        bind!(
            "{msg} is marked sent or marked failed",
            checks::mark,
            checks::Mark::SentOrFailed,
            true
        ),
        bind!(
            "{msg} is marked played",
            checks::mark,
            checks::Mark::Played,
            true
        ),
        bind!(
            "{msg} is not marked played",
            checks::mark,
            checks::Mark::Played,
            false
        ),
        // Checks: media.
        bind!(
            "A receives a {kind} from B in {chat}",
            checks::receives,
            checks::Received::Kind
        ),
        bind!(
            "A receives a voice message of {n} seconds from B in {chat}",
            checks::receives,
            checks::Received::Seconds
        ),
        bind!(
            "A receives an album of {n} photos from B in {chat}",
            checks::receives,
            checks::Received::Album
        ),
        bind!(
            "{msg} downloads whole, with the bytes B sent",
            checks::downloads_whole
        ),
        bind!("{msg} has the caption {text}", checks::caption),
        bind!("{msg} belongs to the pack {text}", checks::belongs_to_pack),
        bind!(
            "A sees download progress for {msg}",
            checks::progress,
            false
        ),
        bind!("A sees upload progress for {msg}", checks::progress, true),
        bind!(
            "the shared media of {chat} include {msg}",
            checks::shared,
            crm_chat_core::SharedKind::Media
        ),
        bind!(
            "the shared files of {chat} include {msg}",
            checks::shared,
            crm_chat_core::SharedKind::Files
        ),
        bind!(
            "the shared voice messages of {chat} include {msg}",
            checks::shared,
            crm_chat_core::SharedKind::Voice
        ),
        bind!(
            "the shared links of {chat} include {text}",
            checks::shared_link
        ),
        // Checks: what B sees.
        bind!(
            "B receives {text}",
            features::b_receives,
            features::BGot::Plain
        ),
        bind!(
            "B receives {text} in {chat}",
            features::b_receives,
            features::BGot::InChat
        ),
        bind!("B has {text} exactly once", features::b_has_once),
        bind!(
            "B is among the people with stories",
            stories::among_authors
        ),
        bind!(
            "B is not told that A saw B's stories",
            stories::b_not_told
        ),
        bind!("B's story shows A's reaction", stories::shows_reaction, true),
        bind!(
            "B's story shows no reaction of A's",
            stories::shows_reaction,
            false
        ),
        bind!(
            "B sees A's reaction to B's story",
            stories::b_sees_reaction,
            true
        ),
        bind!(
            "B does not see A's reaction to B's story",
            stories::b_sees_reaction,
            false
        ),
        bind!("B sees A's story {text}", own_stories::b_sees),
        bind!(
            "B does not see A's story {text}",
            own_stories::b_does_not_see
        ),
        bind!("A sees B's profile photos", stories::sees_photos),
        bind!("A sees B's posts", stories::sees_posts),
        bind!(
            "A's devices list this app, and it cannot be ended",
            settings::this_device
        ),
        bind!("B sees A by a name with {text}", settings::seen_name, true),
        bind!("B sees A by a name without {text}", settings::seen_name, false),
        bind!("A's birthday is 29 February", settings::birthday_is),
        bind!("A's blocked people name B", settings::blocked_names_b, true),
        bind!("A's blocked people do not name B", settings::blocked_names_b, false),
        bind!(
            "the chat with B takes no space on A's device",
            settings::chat_takes_nothing
        ),
        bind!(
            "A is told whether A's account has a password",
            settings::told_password
        ),
        bind!("the profile of {chat} says {text}", bio::profile_has),
        bind!("A is told the bio is too long", bio::a_told_too_long),
        bind!("A's bio is still {text}", bio::a_still_has),
        bind!("B sees the bio {text} of A", bio::b_sees),
        bind!("B sees no bio of A", bio::b_sees_none),
        // The network's own speech recogniser (speech.rs).
        bind!(
            "the network says what it still reads for A",
            speech::allowance
        ),
        bind!("A has the network read {msg}", speech::asks),
        bind!("A has the network's text, or its reason", speech::answered),
        bind!("B sees A's new profile photo", own_photos::b_sees_own),
        bind!(
            "B no longer sees A's new profile photo",
            own_photos::b_no_longer_sees_own
        ),
        bind!("B sees the new photo of {chat}", own_photos::b_sees_chat),
        bind!(
            "B no longer sees the new photo of {chat}",
            own_photos::b_no_longer_sees_chat
        ),
        bind!(
            "B receives the link of B's newest post in {chat}",
            stories::b_receives_post
        ),
        bind!(
            "B has no more than one document from A",
            features::b_one_document
        ),
        bind!("B does not have {text}", features::b_has_not),
        bind!(
            "B receives {text} as a reply to {text}",
            features::b_receives,
            features::BGot::Reply
        ),
        bind!(
            "B receives {text} as a comment on {text}",
            features::b_receives,
            features::BGot::Comment
        ),
        bind!(
            "B receives {text} marked forwarded",
            features::b_receives,
            features::BGot::Forwarded
        ),
        bind!(
            "B receives {text} not marked forwarded",
            sending::b_got_forward,
            false
        ),
        bind!(
            "B receives {text} with a link card",
            sending::b_receives_with,
            sending::With::Card
        ),
        bind!(
            "B receives {text} without a link card",
            sending::b_receives_with,
            sending::With::NoCard
        ),
        bind!(
            "B receives {text} with the link card above",
            sending::b_receives_with,
            sending::With::CardAbove
        ),
        bind!(
            "B receives {text} with a big link card",
            sending::b_receives_with,
            sending::With::BigCard
        ),
        bind!(
            "B receives {text} with a small link card",
            sending::b_receives_with,
            sending::With::SmallCard
        ),
        bind!("A reads the page of {msg} in the app", sending::reads_page),
        bind!(
            "the animation of the reaction {emoji} plays for A",
            sending::reaction_plays
        ),
        bind!("A finds a public post with {text}", sending::finds_public),
        bind!(
            "B sees a picture for the poll {text} and for each of its options",
            sending::b_sees_poll_pictures
        ),
        bind!(
            "B receives {text} with an effect",
            sending::b_receives_with,
            sending::With::Effect
        ),
        bind!(
            "B sees another picture in place of A's photo",
            sending::b_sees_replaced
        ),
        bind!("A sees that B read {msg}", sending::a_sees_reader),
        bind!(
            "A and B see the same number on the die",
            sending::same_number
        ),
        bind!(
            "the pinned messages of {chat} are {text}",
            sending::pinned_are
        ),
        bind!("A stars {msg}", sending::stars, true),
        bind!("A takes the star off {msg}", sending::stars, false),
        bind!("A's starred messages have {text}", sending::starred, true),
        bind!("A's starred messages do not have {text}", sending::starred, false),
        bind!("A finds {text} and not {text}", sending::finds, false),
        bind!("A finds nothing", sending::finds, true),
        bind!("A is at the first message of today", sending::is_at_today),
        bind!(
            "B sees the option {text} in the poll {text}",
            sending::b_sees_option
        ),
        bind!(
            "A sees that B voted {text} in the poll {text}",
            sending::a_sees_voter
        ),
        bind!(
            "B receives a photo without a caption",
            sending::b_got_forward,
            true
        ),
        bind!(
            "B receives {text} sent without sound",
            features::b_receives,
            features::BGot::Silent
        ),
        bind!(
            "B receives a {kind}",
            features::b_receives_media,
            features::BMedia::Kind
        ),
        bind!(
            "B receives a {kind} of {n} seconds",
            features::b_receives_media,
            features::BMedia::Seconds
        ),
        bind!(
            "B receives a {kind} from the pack {text}",
            features::b_receives_media,
            features::BMedia::Pack
        ),
        bind!(
            "B receives a {kind} with the bytes A sent",
            features::b_receives_media,
            features::BMedia::Bytes
        ),
        bind!(
            "B receives A's photo as a file, with the bytes A sent",
            sending::b_sees,
            sending::Got::File
        ),
        bind!(
            "B sees A's photo covered",
            sending::b_sees,
            sending::Got::Covered
        ),
        bind!(
            "B sees that A's photo can be seen once",
            sending::b_sees,
            sending::Got::Once
        ),
        bind!(
            "B sees that A's photo goes {n} seconds after opening",
            sending::b_sees,
            sending::Got::Seconds
        ),
        bind!(
            "B receives the poll {text} with the options {text}",
            features::b_receives_poll
        ),
        bind!("B sees A's location at {text}", places::sees, Side::B, Sort::Point),
        bind!("B sees A's place {text} at {text}", places::sees, Side::B, Sort::Named),
        bind!("B sees A's live location at {text}", places::sees, Side::B, Sort::Live),
        bind!("B sees that A's live location ended", places::sees_ended, Side::B),
        bind!(
            "B sees A's contact {text} with the number {text}",
            places::sees_contact,
            Side::B
        ),
        bind!("B sees {msg} edited to {text}", features::b_sees_edited),
        bind!("B no longer has {msg}", features::b_no_longer_has),
        bind!("B sees {text} as bold in {msg}", features::b_sees_bold),
        bind!(
            "B sees the reaction {emoji} from A on {msg}",
            features::b_sees_reaction,
            true
        ),
        bind!(
            "B sees no reaction from A on {msg}",
            features::b_sees_reaction,
            false
        ),
        bind!(
            "B sees {msg} read",
            features::b_sees_mark,
            features::BMark::Read,
            true
        ),
        bind!(
            "B sees {msg} unread",
            features::b_sees_mark,
            features::BMark::Read,
            false
        ),
        bind!(
            "B sees {msg} played",
            features::b_sees_mark,
            features::BMark::Played,
            true
        ),
        bind!(
            "B sees {msg} not played",
            features::b_sees_mark,
            features::BMark::Played,
            false
        ),
        bind!(
            "B sees {msg} opened",
            features::b_sees_mark,
            features::BMark::Opened,
            true
        ),
        bind!(
            "B does not see {msg} opened",
            features::b_sees_mark,
            features::BMark::Opened,
            false
        ),
        bind!(
            "B sees {msg} pinned",
            features::b_sees_mark,
            features::BMark::Pinned,
            true
        ),
        bind!(
            "B sees {msg} not pinned",
            features::b_sees_mark,
            features::BMark::Pinned,
            false
        ),
        bind!(
            "B sees A's vote for {text} in the poll {text}",
            features::b_sees_vote
        ),
        bind!(
            "B sees the poll {text} closed",
            features::b_sees_poll_closed
        ),
        bind!(
            "B sees A typing",
            features::b_sees_activity,
            Some(Activity::Typing),
            true
        ),
        bind!(
            "B sees A recording a voice message",
            features::b_sees_activity,
            Some(Activity::RecordingVoice),
            true
        ),
        bind!(
            "B no longer sees A typing",
            features::b_sees_activity,
            Some(Activity::Typing),
            false
        ),
        bind!(
            "B sees no activity from A",
            features::b_sees_activity,
            None,
            false
        ),
        bind!(
            "B sees A online",
            features::b_sees_presence,
            features::Online::Online
        ),
        bind!(
            "B sees A offline",
            features::b_sees_presence,
            features::Online::Offline
        ),
        bind!(
            "B does not see A online",
            features::b_sees_presence,
            features::Online::NotOnline
        ),
        bind!(
            "B sees the chat with A delete new messages after {n} seconds",
            features::b_sees_auto_delete,
            true
        ),
        bind!(
            "B sees the chat with A keep new messages",
            features::b_sees_auto_delete,
            false
        ),
        bind!(
            "B's copy of {msg} goes after {n} seconds",
            features::b_copy_goes,
            true
        ),
        bind!("B's copy of {msg} stays", features::b_copy_goes, false),
        // Checks: typing, presence, connection.
        bind!(
            "A sees B typing in {chat}",
            checks::sees_activity,
            Some(Activity::Typing)
        ),
        bind!(
            "A sees B recording a voice message in {chat}",
            checks::sees_activity,
            Some(Activity::RecordingVoice)
        ),
        bind!(
            "A no longer sees B typing in {chat}",
            checks::sees_activity,
            None
        ),
        bind!("A sees B online", checks::sees_b_online, true),
        bind!("A sees B offline", checks::sees_b_online, false),
        bind!("A's connection reports {conn}", checks::connection_reports),
        // Push and notifications.
        bind!("A's push address is registered", push::registered),
        bind!("A is given a new push address", push::new_address),
        bind!("A gets a push", push::gets_push, false),
        bind!("A gets a push at the new address", push::gets_push, true),
        bind!("A is woken by a push", push::woken),
        bind!(
            "the push alone shows a notification for {chat}",
            push::push_alone
        ),
        bind!(
            "A has a notification for {chat}",
            push::has_notification,
            true
        ),
        bind!(
            "A has no notification for {chat}",
            push::has_notification,
            false
        ),
        bind!("A has {n} notification", push::count),
        bind!("A has no notifications", push::none),
        bind!("the notification for {chat} is titled {text}", push::titled),
        bind!(
            "the notification for {chat} shows {n} message",
            push::shows_count
        ),
        bind!(
            "the notification for {chat} shows, oldest first:",
            push::shows_table
        ),
        bind!(
            "A replies {text} from the notification for {chat}",
            push::replies
        ),
        bind!(
            "A marks {chat} read from its notification",
            push::marks_read
        ),
        // The closed app that stays connected.
        bind!("A closes the app, which stays connected", closed::closes),
        bind!("A comes back to the app", closed::comes_back),
        bind!("the closed app sleeps for {n} seconds", closed::sleeps),
        bind!("the closed app shows {text} in {chat}", closed::shows),
        bind!(
            "the closed app shows nothing of {chat}",
            closed::shows_nothing
        ),
        // Feature checks.
        bind!(
            "{chat} shows the pinned message {text}",
            features::pinned_message,
            true
        ),
        bind!(
            "{chat} has no pinned message",
            features::pinned_message,
            false
        ),
        bind!("the search finds {n} message", features::search_count),
        bind!("the search finds {text} in {chat}", features::search_finds),
        bind!(
            "the newest message the search finds is {text}",
            features::search_newest
        ),
        bind!("A sees B's location at {text}", places::sees, Side::A, Sort::Point),
        bind!("A sees B's place {text} at {text}", places::sees, Side::A, Sort::Named),
        bind!("A sees B's live location at {text}", places::sees, Side::A, Sort::Live),
        bind!("A sees that B's live location ended", places::sees_ended, Side::A),
        bind!(
            "A sees B's contact {text} with the number {text}",
            places::sees_contact,
            Side::A
        ),
        bind!(
            "the contact {text} is found on the network as B",
            contacts::found_as_b
        ),
        bind!(
            "the contact {text} is not found on the network",
            contacts::not_found
        ),
        bind!("A shares no live location", places::shares_nothing),
        bind!("the poll {text} shows {n} vote", features::poll_votes),
        bind!("the poll {text} shows {text} at {n}%", features::poll_share),
        bind!("the poll {text} has no vote from A", features::poll_no_vote),
        bind!("the poll {text} is closed", features::poll_closed),
        bind!(
            "the quiz {text} marks {text} wrong and {text} right",
            features::quiz_marks
        ),
        bind!(
            "the quiz {text} shows the explanation {text}",
            features::quiz_explanation
        ),
        bind!(
            "A cannot take back its vote in the poll {text}",
            features::cannot_retract
        ),
        bind!(
            "{text} is scheduled in {chat} for {n} to {n} minutes from now",
            features::scheduled_at,
            false
        ),
        bind!(
            "{text} is scheduled in {chat} for when B comes online",
            features::scheduled_at,
            true
        ),
        bind!(
            "{chat} has {n} scheduled message",
            features::scheduled_count
        ),
        bind!(
            "A's sticker packs include {text}",
            features::sticker_packs,
            true
        ),
        bind!(
            "A's sticker packs do not include {text}",
            features::sticker_packs,
            false
        ),
        bind!(
            "{chat} deletes new messages after {n} seconds",
            features::auto_delete,
            true
        ),
        bind!("{chat} keeps new messages", features::auto_delete, false),
        bind!(
            "A sees the channel {text} with its posts, not joined",
            features::sees_channel
        ),
        bind!(
            "A sees the newest post of the channel {text}",
            features::sees_newest_post
        ),
        bind!(
            "A is shown the title {text} and its member count",
            features::invite_title
        ),
        bind!(
            "A is told the invite link is broken or has expired",
            features::invite_broken
        ),
        bind!(
            "A cannot write in the channel {text}",
            features::cannot_write
        ),
        // What A finds again and sets for itself (steps/found.rs).
        bind!(
            "{msg} is among the mentions of A",
            found::is_listed,
            found::List::Mentions
        ),
        bind!(
            "{msg} is not among the mentions of A",
            found::is_not_listed,
            found::List::Mentions
        ),
        bind!(
            "A takes {msg} off the mentions",
            found::drops,
            found::List::Mentions
        ),
        bind!("A keeps the message {msg}", found::keeps),
        bind!(
            "{msg} is among what A kept",
            found::is_listed,
            found::List::Kept
        ),
        bind!(
            "{msg} is not among what A kept",
            found::is_not_listed,
            found::List::Kept
        ),
        bind!("A keeps {msg} no longer", found::drops, found::List::Kept),
        bind!(
            "A wants to hear of {chat} only when mentioned",
            found::sets_level,
            NoticeLevel::Mentions
        ),
        bind!(
            "A wants to hear of everything in {chat}",
            found::sets_level,
            NoticeLevel::All
        ),
        bind!(
            "{chat} tells A only of mentions",
            found::has_level,
            NoticeLevel::Mentions
        ),
        bind!(
            "{chat} tells A of everything",
            found::has_level,
            NoticeLevel::All
        ),
        bind!("A mutes {chat} for an hour", found::mutes_an_hour),
        bind!(
            "A plans the event {text} at {text} in the group {text}",
            found::plans
        ),
        bind!("the group {text} plans {text} at {text}", found::is_planned),
        bind!(
            "B finds {text} among the plans of the group {text}",
            found::b_finds_plan
        ),
        bind!("A keeps the quick reply {text} with {text}", quick::keeps),
        bind!("A has the quick reply {text} with {text}", quick::has_it),
        bind!("A has no quick reply {text}", quick::has_none),
        bind!("A sends the quick reply {text} to {chat}", quick::sends),
        bind!("A deletes the quick reply {text}", quick::deletes),
        bind!(
            "A makes the community {text} of the group {text}",
            communities::makes
        ),
        bind!(
            "the group {text} is in the community {text}",
            communities::is_in
        ),
        bind!(
            "the group {text} is in no community",
            communities::is_alone
        ),
        bind!(
            "A makes the group {text} in the community of the group {text}",
            communities::makes_group
        ),
        bind!(
            "the community of the group {text} has the group {text}",
            communities::has_group
        ),
        bind!(
            "A takes the group {text} out of its community",
            communities::takes_out
        ),
        bind!(
            "A puts the group {text} into the community {text}",
            communities::puts_in
        ),
        bind!(
            "A ends the community of the group {text}",
            communities::ends
        ),
        bind!(
            "B has the community {text} with A in the group {text} and not in the group {text}",
            communities::b_has
        ),
        bind!(
            "A joins the group {text} from the community of the group {text}",
            communities::joins
        ),
        bind!(
            "B ends the community of the group {text}",
            communities::b_ends
        ),
        bind!("A comes to {text} in the group {text}", found::comes, true),
        bind!(
            "A does not come to {text} in the group {text}",
            found::comes,
            false
        ),
        bind!(
            "A is among those who come to {text} in the group {text}",
            found::is_coming,
            true
        ),
        bind!(
            "A is not among those who come to {text} in the group {text}",
            found::is_coming,
            false
        ),
        bind!(
            "A is to be shown as {text} with the words {text}",
            found::sets_status
        ),
        bind!(
            "A's own status is {text} with the words {text}",
            found::has_status
        ),
        bind!("A gives itself the note {text}", found::sets_own_note),
        bind!("A's own note is {text}", found::has_own_note),
        bind!("A notes {text} on B", found::writes_note),
        bind!("A's note on B reads {text}", found::note_reads),
        bind!(
            "A goes by {text} in the group {text}",
            found::takes_name
        ),
        bind!(
            "A's name in the group {text} is {text}",
            found::has_name
        ),
        bind!(
            "A starts the thread {text} in {chat} with {text}",
            found::starts_thread
        ),
        bind!(
            "the forum {text} has the thread {text}",
            found::has_thread
        ),
        bind!(
            "A opens B's invite to the forum {text}",
            found::opens_invite
        ),
        bind!(
            "the invite leads to the forum {text}",
            found::invite_leads
        ),
        // Grey lines (steps/features.rs).
        bind!("{chat} tells that A {text}", features::tells, true),
        bind!("{chat} tells that B {text}", features::tells, false),
        // What may be written where (steps/rights.rs).
        bind!(
            "B makes A an admin of the channel {text} who may post",
            rights::role,
            true
        ),
        bind!(
            "B makes A a plain member of the channel {text}",
            rights::role,
            false
        ),
        bind!(
            "A is a plain member of B's group {text}",
            rights::in_bs_group
        ),
        bind!(
            "B lets only admins write in the group {text}",
            rights::refuses,
            &MemberRight::SENDING
        ),
        bind!(
            "B lets everyone write in the group {text}",
            rights::refuses,
            &[]
        ),
        bind!(
            "B lets nobody send photos in the group {text}",
            rights::refuses,
            &[MemberRight::Photos]
        ),
        bind!(
            "B sets slow mode of {n} seconds in the group {text}",
            rights::slow
        ),
        bind!(
            "A cannot write in the group {text}",
            rights::cannot_write
        ),
        bind!("A cannot send a {kind} to {chat}", rights::cannot_send),
        bind!(
            "A has to wait before the next message in the group {text}",
            rights::waits,
            true
        ),
        bind!(
            "A may write again in the group {text}",
            rights::waits,
            false
        ),
        // Looking after groups, channels and folders (steps/rooms.rs).
        bind!("A has the group {text} of its own with B in it", rooms::own, Own::Group),
        bind!("A has the forum {text} of its own", rooms::own, Own::Forum),
        bind!("A has the channel {text} of its own", rooms::own, Own::Channel),
        bind!("the group {text} has {n} members", rooms::counts),
        bind!("B is a member of the group {text}", rooms::b_is, rooms::As::Member),
        bind!("B is an admin of the group {text}", rooms::b_is, rooms::As::Admin),
        bind!("B is an admin of the group {text} called {text}", rooms::b_is, rooms::As::Called),
        bind!("B is not in the group {text}", rooms::b_is_out),
        bind!("A makes B an admin of the group {text}", rooms::makes_admin, false),
        bind!("A makes B an admin of the group {text} called {text}", rooms::makes_admin, true),
        bind!("A opens the invite link to the group {text}", rooms::opens_link),
        bind!("A makes B a plain member of the group {text}", rooms::makes_plain),
        bind!("A removes B from the group {text}", rooms::removes),
        bind!("B lets nobody add them to the group {text}", rooms::b_is_shy),
        bind!("A cannot add B to the group {text}", rooms::cannot_add),
        bind!("A sends B an invite to the group {text}", rooms::invites_b),
        bind!("B takes the invite to the group {text}", rooms::b_takes_invite),
        bind!("the recent actions in the group {text} name B", rooms::log_names_b),
        bind!("A puts {text} before the name of the group {text}", rooms::renames, true),
        bind!("A takes {text} off the name of the group {text}", rooms::renames, false),
        bind!("B sees {text} before the name of the group {text}", rooms::b_sees_name, true),
        bind!("B sees the group {text} by its old name", rooms::b_sees_name, false),
        bind!("A makes an invite link to the group {text} that asks", rooms::makes_link),
        bind!("B asks to join the group {text} by that link", rooms::b_asks),
        bind!("B is among those who ask to join the group {text}", rooms::b_among_asking),
        bind!("A lets B into the group {text}", rooms::lets_in),
        bind!("A ends that invite link of the group {text}", rooms::ends_link),
        bind!("that invite link of the group {text} has ended", rooms::link_ended),
        bind!("A clears the history of the group {text} for everyone", rooms::clears, true),
        bind!("A clears the history of the group {text}", rooms::clears, false),
        bind!("neither A nor B has {text} in the group {text}", rooms::gone_for_both),
        bind!("A makes the topic {text} in the forum {text}", rooms::makes_topic),
        bind!("A renames the topic {text} in the forum {text} to {text}", rooms::renames_topic),
        bind!("the forum {text} has the topic {text}", rooms::has_topic),
        bind!("A pins the topic {text} in the forum {text}", rooms::keeps_topic, true),
        bind!("A closes the topic {text} in the forum {text}", rooms::keeps_topic, false),
        bind!("the topic {text} in the forum {text} is pinned", rooms::topic_is, true),
        bind!("the topic {text} in the forum {text} is closed", rooms::topic_is, false),
        bind!("A has the forum {text} made in the app", run_forums::made),
        bind!("A makes the topic {text} for messages in the forum {text}", run_forums::makes, TopicKind::Text),
        bind!("A makes the topic {text} for posts in the forum {text}", run_forums::makes, TopicKind::Posts),
        bind!("A deletes the topic {text} in the forum {text}", run_forums::deletes),
        bind!("the forum {text} has no topic {text}", run_forums::has_no),
        bind!("A makes the group of topics {text} in the forum {text}", run_forums::makes_group),
        bind!("A deletes the group of topics {text} of the forum {text}", run_forums::deletes_group),
        bind!("the forum {text} has the group of topics {text}", run_forums::has_group, true),
        bind!("the forum {text} has no group of topics {text}", run_forums::has_group, false),
        bind!("A makes an invite link to the forum {text}", run_forums::invites),
        bind!("B comes into the forum {text} by that link", run_forums::b_comes_in),
        bind!("B is in the forum {text}", run_forums::b_is_in),
        bind!("A ends that invite link of the forum {text}", rooms::ends_link),
        bind!("that invite link of the forum {text} has ended", rooms::link_ended),
        bind!("A makes the folder {text} with {chat} in it", rooms::makes_folder),
        bind!("{chat} is in the folder {text}", rooms::in_folder),
        bind!("A deletes the folder {text}", rooms::deletes_folder),
        bind!("A has no folder {text}", rooms::no_folder),
        bind!("the group {text} is among the groups A shares with B", rooms::shares),
        bind!("the post {text} in the channel {text} says how many saw it", rooms::says_views),
        bind!("A moves {chat} above {chat}", rooms::moves_above),
        bind!("{chat} is above {chat}", rooms::is_above),
        // Only on the network itself (steps/live_rooms.rs).
        live!("A sends a {kind}, a {kind} and a {kind} with the caption {text} to {chat}", live_files::sends),
        live!("B answers {text} in the post {text} of the topic {text} of the forum {text}", run_forums::b_answers),
        live!("A reads {text} in the post {text} of the topic {text} of the forum {text}", run_forums::a_reads),
        live!("the topic {text} of the forum {text} opens at {text}", run_forums::opens_at),
        live!("A lets nobody write in the topic {text} of the forum {text}", run_forums::closes, true),
        live!("A lets everyone write in the topic {text} of the forum {text}", run_forums::closes, false),
        live!("B may write in the topic {text} of the forum {text}", run_forums::b_may_write, true),
        live!("B may not write in the topic {text} of the forum {text}", run_forums::b_may_write, false),
        live!("A lets one message in {n} seconds into the topic {text} of the forum {text}", run_forums::slows),
        live!("B has the forum {text} with the topic {text}", run_forums::b_has_topic),
        live!("A gives {chat} its usual look", live_looks::usual),
        live!("A gives {chat} the network's first theme", live_looks::first_theme),
        live!("{chat} has the network's first theme", live_looks::has_theme, true),
        live!("{chat} has its usual look", live_looks::has_theme, false),
        live!("B reads A's note {text}", live_looks::b_reads_note),
        live!("A and B show when they are online", live_online::both_show),
        live!("A and B show when they are online as before", live_online::as_before),
        live!("A and B have the {kind}, the {kind} and the {kind} of {text}", live_files::both_have, 3),
        live!("A and B have the {kind} and the {kind} of {text}", live_files::both_have, 2),
        live!("A and B have only the {kind} of {text}", live_files::both_have, 1),
        live!("A translates B's words {text} into English", live_looks::translates_plain),
        live!("A has the posts in the channel {text} signed", live_rooms::signs_posts),
        live!("the post {text} in the channel {text} says that A wrote it", live_rooms::a_wrote),
        live!("the folder {text} is before the folder {text}", live_rooms::is_before),
        live!("A puts the folder {text} before the folder {text}", live_rooms::puts_before),
        live!("A's folders are as they were", live_rooms::as_they_were),
        live!("A makes a link to the folder {text}", live_rooms::links_folder),
        live!("B sees the folder {text} with {n} chat behind that link", live_rooms::b_sees_folder),
        live!("B is not in the channel {text}", live_rooms::b_not_in_channel),
        live!("A ends the link to the folder {text}", live_rooms::ends_folder_link),
        live!("that link leads B to no folder", live_rooms::link_leads_nowhere),
        live!("A looks at the public channel {text}", live_rooms::looks_at_channel),
        live!("that channel has the badge {text}", live_rooms::has_badge),
        live!("channels like that channel are named", live_rooms::similar_named),
        live!("A gives the newest post of the channel {text} the reaction {text}", live_rooms::reacts_to_post),
        live!("the newest post of the channel {text} has the reaction {text} for A and B", live_rooms::post_has_reaction),
        live!("A has the group {text} of its own that B was never in", rooms::without_b),
        live!("the group {text} tells A that A {text}", live_rooms::tells, false),
        live!("the group {text} tells A and B that A {text}", live_rooms::tells, true),
        live!("the group {text} says how many are online, B among them", live_rooms::says_online),
        live!("B reads {text} in the profile of the group {text}", live_rooms::b_reads_description),
        live!("A lets B write nothing in the group {text}", live_rooms::silences),
        live!("A bans B from the group {text}", live_rooms::bans),
        live!("A lifts B's ban from the group {text}", live_rooms::lifts_ban),
        live!("A adds B to the group {text}", live_rooms::adds_b),
        live!("the group {text} lists B as restricted", live_rooms::lists_b, false),
        live!("the group {text} lists B as banned", live_rooms::lists_b, true),
        live!("B cannot write in the group {text}", live_rooms::b_cannot_write),
        live!("B can write in the group {text}", live_rooms::b_can_write),
        live!("B cannot come back into the group {text} by its link", live_rooms::b_stays_out),
        live!("A clears the time of {text} from the group {text}", live_rooms::clears_time_of),
        live!("the group {text} has {text} and not {text} for A", live_rooms::part_is_gone),
        live!("B has both {text} and {text} in the group {text}", live_rooms::b_has_both),
        live!("A marks the groups {text} and {text} read", live_rooms::marks_read),
        live!("A mutes the groups {text} and {text}", live_rooms::mutes_groups),
        live!("the groups {text} and {text} have something unread", live_rooms::have_unread, true),
        live!("the groups {text} and {text} have nothing unread", live_rooms::have_unread, false),
        live!("A mutes the topic {text} in the forum {text}", live_rooms::mutes_topic),
        live!("the topic {text} in the forum {text} is muted, and the forum is not", live_rooms::topic_is_muted),
        live!("A gives the topic {text} in the forum {text} an icon", live_rooms::gives_icon),
        live!("the topic {text} in the forum {text} has that icon", live_rooms::has_icon),
        // People and Delete chat (steps/people.rs).
        bind!("B is among the people A found", people::b_found),
        bind!(
            "A has asked B to be friends",
            people::b_is,
            Relation::Asked,
            true
        ),
        bind!(
            "A has not asked B to be friends",
            people::b_is,
            Relation::Asked,
            false
        ),
        bind!("B is A's friend", people::b_is, Relation::Friend, true),
        bind!("B is not A's friend", people::b_is, Relation::Friend, false),
        bind!("B is blocked", people::b_is, Relation::Blocked, true),
        bind!("B is not blocked", people::b_is, Relation::Blocked, false),
        bind!("B is among the people asking A", people::b_asking, true),
        bind!("B is not among the people asking A", people::b_asking, false),
        bind!("{chat} can be deleted for B too", people::can_delete_for_both),
    ]
}

/// Fails a step the network half cannot take yet, saying why.
pub fn gap(what: &str) -> Result<()> {
    bail!("not in the network half yet: {what}")
}
