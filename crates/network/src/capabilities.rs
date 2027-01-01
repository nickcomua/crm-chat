//! What only some networks have (decision 2): one trait per feature, handed
//! out by an accessor on [`Network`](crate::Network) (`fn edits(&self) ->
//! Option<&dyn Edits>`) that answers `None` unless the network implements
//! it. A network that has a feature implements its trait and answers
//! `Some(self)`.
//!
//! The methods mirror Telegram's (`crates/telegram`) one for one, with
//! `String` errors become [`Error`](crate::Error): the account id first,
//! the page's ids as strings. Moving a network onto a trait is calling the
//! method it already has. Where Telegram's signature carries a TDLib type
//! (`add_member`'s user id), the trait takes the page's string instead.
//!
//! Each trait's name in the shared vocabulary is in brackets; see
//! [`crate::vocabulary`].

use std::path::PathBuf;

use async_trait::async_trait;
use crm_chat_core::{
    Activity, AuthStep, BackupCheck, BackupMethod, BackupState, Chat, ChatPreview, ChatProfile,
    CommentThread, Contact, CustomEmoji, EmojiPack, ForumTopic, Forward, ForwardHow, ForwardTarget,
    FoundChat, FoundMessage, FoundPage, Joined, LinkTarget, LivePoint, LiveShare, Membership,
    Message, MessageDetails, NewLocation, NewPoll, NewThread, NoticeLevel, OwnStatus, PeoplePage,
    PersonAt, Presence, SavedTopic, Schedule, SearchQuery, SendOptions, Sender, SharedCount,
    SharedKind, SharedPage, SimCard, StatusKind, StickerItem, StickerPack, TopicIcon, TopicInfo,
    TopicPage, Translation, Upload,
};

use crate::{Error, MaybeSendSync, Result};

/// Editing a sent message's text (`edit`).
#[cfg_attr(not(target_os = "emscripten"), async_trait)]
#[cfg_attr(target_os = "emscripten", async_trait(?Send))]
pub trait Edits: MaybeSendSync {
    /// Replaces the text of `message` in `chat_id`; answers the message as
    /// it is now.
    async fn edit_message(
        &self,
        id: &str,
        chat_id: &str,
        message: &str,
        text: &str,
    ) -> Result<Message>;

    /// Puts another picture or file in a sent message, with the words
    /// `upload.caption` under it; answers the message as it is now. A
    /// message says whether it can be done
    /// ([`MessageActions::can_replace`](crm_chat_core::MessageActions)).
    async fn replace_media(
        &self,
        id: &str,
        chat_id: &str,
        message: &str,
        upload: Upload,
    ) -> Result<Message> {
        let _ = (id, chat_id, message, upload);
        Err(Error::unsupported("replaceMedia"))
    }

    /// Whether [`edit_message`](Self::edit_message) also takes a photo, a
    /// video or a file, whose caption it changes (`editCaption`).
    fn captions(&self) -> bool {
        false
    }

    /// Whether [`replace_media`](Self::replace_media) does (`replaceMedia`).
    fn replaces_media(&self) -> bool {
        false
    }
}

/// Deleting messages (`delete`).
#[cfg_attr(not(target_os = "emscripten"), async_trait)]
#[cfg_attr(target_os = "emscripten", async_trait(?Send))]
pub trait Deletes: MaybeSendSync {
    /// Deletes messages; `revoke` deletes them for everyone, not only here.
    async fn delete_messages(
        &self,
        id: &str,
        chat_id: &str,
        message_ids: &[String],
        revoke: bool,
    ) -> Result<()>;

    /// Whether a message of one's own can be deleted for everyone, and not
    /// only for this account (`deleteForAll`).
    fn for_all(&self) -> bool {
        true
    }
}

/// Deleting or leaving a whole chat (`deleteChat`).
#[cfg_attr(not(target_os = "emscripten"), async_trait)]
#[cfg_attr(target_os = "emscripten", async_trait(?Send))]
pub trait DeleteChats: MaybeSendSync {
    /// Deletes the chat's history here (and for the other side with
    /// `revoke`), or leaves a group or channel.
    async fn delete_chat(&self, id: &str, chat_id: &str, revoke: bool) -> Result<()>;

    /// The deleted messages are gone for this account. `false`: the network
    /// only takes the chat off the list, and the next message brings it back
    /// with all of them (Discord closes the DM).
    fn forgets_history(&self) -> bool {
        true
    }
}

/// Forwarding messages, and opening a forward's origin (`forward`).
#[cfg_attr(not(target_os = "emscripten"), async_trait)]
#[cfg_attr(target_os = "emscripten", async_trait(?Send))]
pub trait Forwards: MaybeSendSync {
    async fn forward_messages(
        &self,
        id: &str,
        from_chat_id: &str,
        message_ids: &[String],
        to_chat_id: &str,
    ) -> Result<Vec<Message>>;

    /// Forwards as `how` says. Only what
    /// [`hides_sender`](Self::hides_sender) and
    /// [`hides_caption`](Self::hides_caption) allow can be asked.
    async fn forward_how(
        &self,
        id: &str,
        from_chat_id: &str,
        message_ids: &[String],
        to_chat_id: &str,
        how: &ForwardHow,
    ) -> Result<Vec<Message>> {
        if how.hide_sender || how.hide_caption {
            return Err(Error::unsupported("hideForwardSender"));
        }
        self.forward_messages(id, from_chat_id, message_ids, to_chat_id)
            .await
    }

    /// Whether a forward can leave out whose the message was
    /// (`hideForwardSender`).
    fn hides_sender(&self) -> bool {
        false
    }

    /// Whether it can then leave out the words under a picture too
    /// (`hideForwardCaption`).
    fn hides_caption(&self) -> bool {
        false
    }

    /// Whether the network itself forwards this message. One it refuses (its
    /// chat protects its content, it was sent to be seen once) is still the
    /// person's: the app sends it again as a new message (crates/share).
    async fn forwards_itself(&self, id: &str, chat_id: &str, message_id: &str) -> Result<bool> {
        let _ = (id, chat_id, message_id);
        Ok(true)
    }

    /// Where a forwarded message came from, to open it.
    async fn forward_target(&self, id: &str, forward: &Forward) -> Result<ForwardTarget>;

    /// Whether a forwarded message says whose it was, and not only that it
    /// was forwarded.
    fn names_origin(&self) -> bool {
        true
    }
}

/// Sending again what the network refused (`resend`).
#[cfg_attr(not(target_os = "emscripten"), async_trait)]
#[cfg_attr(target_os = "emscripten", async_trait(?Send))]
pub trait Resend: MaybeSendSync {
    async fn resend(&self, id: &str, chat_id: &str, message_ids: &[String]) -> Result<()>;
}

/// Several photos or videos as one album (`albums`).
#[cfg_attr(not(target_os = "emscripten"), async_trait)]
#[cfg_attr(target_os = "emscripten", async_trait(?Send))]
pub trait Albums: MaybeSendSync {
    async fn send_album(
        &self,
        id: &str,
        chat_id: &str,
        uploads: Vec<Upload>,
    ) -> Result<Vec<Message>>;
}

/// Telling the other side what this account is doing: typing, recording
/// (`typing`). What the others do comes as `LiveEvent::Activity`.
#[cfg_attr(not(target_os = "emscripten"), async_trait)]
#[cfg_attr(target_os = "emscripten", async_trait(?Send))]
pub trait Typing: MaybeSendSync {
    async fn chat_action(&self, id: &str, chat_id: &str, action: Activity) -> Result<()>;
}

/// Online status, the other side's and this account's (`presence`).
#[cfg_attr(not(target_os = "emscripten"), async_trait)]
#[cfg_attr(target_os = "emscripten", async_trait(?Send))]
pub trait OnlineStatus: MaybeSendSync {
    /// Last seen for a private chat's user; `Hidden` for groups.
    async fn presence(&self, id: &str, chat_id: &str) -> Result<Presence>;

    /// Whether the account shows as online, as an app in the foreground
    /// does.
    async fn set_online(&self, id: &str, online: bool) -> Result<()>;

    /// What a private chat's user says they do, in a line; "" for nothing.
    async fn status_text(&self, id: &str, chat_id: &str) -> Result<String> {
        let _ = (id, chat_id);
        Ok(String::new())
    }

    /// What the account can choose to be shown as (`ownStatus`); none where
    /// it only is there or not.
    fn statuses(&self) -> &'static [StatusKind] {
        &[]
    }

    /// The account can say a line of its own for a while, without being
    /// shown as anything else (`ownNote`): [`own_status`](Self::own_status)
    /// with its words only. What others say so is their
    /// [`status_text`](Self::status_text).
    fn notes(&self) -> bool {
        false
    }

    async fn own_status(&self, id: &str) -> Result<OwnStatus> {
        let _ = id;
        Err(Error::unsupported("a status of one's own"))
    }

    async fn set_own_status(&self, id: &str, status: &OwnStatus) -> Result<()> {
        let _ = (id, status);
        Err(Error::unsupported("a status of one's own"))
    }

    /// The network keeps a list of people who never see this account online
    /// ([`hide_online`](Self::hide_online), `hideOnline`). By default its
    /// online status is one for everybody.
    fn hides_online(&self) -> bool {
        false
    }

    /// Puts the person of a private chat on that list, or takes them off
    /// it. Answers whether that changed anything: someone the person had put
    /// there themselves is not the app's to take off again.
    async fn hide_online(&self, id: &str, chat_id: &str, hidden: bool) -> Result<bool> {
        let _ = (id, chat_id, hidden);
        Err(crate::Error::unsupported(crate::vocabulary::HIDE_ONLINE))
    }
}

/// Pinned messages in a chat (`pinMessages`).
#[cfg_attr(not(target_os = "emscripten"), async_trait)]
#[cfg_attr(target_os = "emscripten", async_trait(?Send))]
pub trait MessagePins: MaybeSendSync {
    async fn pinned_message(&self, id: &str, chat_id: &str) -> Result<Option<Message>>;

    async fn set_message_pinned(
        &self,
        id: &str,
        chat_id: &str,
        message: &str,
        pinned: bool,
    ) -> Result<()>;

    /// A chat's pinned messages, newest first, a page at a time. By default
    /// the one [`pinned_message`](Self::pinned_message) knows.
    async fn pinned_messages(
        &self,
        id: &str,
        chat_id: &str,
        from: Option<&str>,
    ) -> Result<SharedPage> {
        let messages = match from {
            Some(_) => Vec::new(),
            None => self
                .pinned_message(id, chat_id)
                .await?
                .into_iter()
                .collect(),
        };
        Ok(SharedPage {
            messages,
            next: None,
        })
    }

    /// Takes every pin off. By default one by one.
    async fn unpin_all(&self, id: &str, chat_id: &str) -> Result<()> {
        // Each page is asked anew: what was on it is no longer pinned.
        for _ in 0..100 {
            let page = self.pinned_messages(id, chat_id, None).await?;
            if page.messages.is_empty() {
                break;
            }
            for message in &page.messages {
                self.set_message_pinned(id, chat_id, &message.id, false)
                    .await?;
            }
        }
        Ok(())
    }

    /// Pins a message and tells the members with a notification, which
    /// [`set_message_pinned`](Self::set_message_pinned) does without. By
    /// default unsupported.
    async fn pin_with_notice(&self, id: &str, chat_id: &str, message: &str) -> Result<()> {
        let _ = (id, chat_id, message);
        Err(Error::unsupported("pinNotice"))
    }

    /// Whether a chat can have several pinned messages, and
    /// [`pinned_messages`](Self::pinned_messages) lists them (`manyPins`).
    fn many_pins(&self) -> bool {
        false
    }

    /// Whether [`pin_with_notice`](Self::pin_with_notice) does (`pinNotice`).
    fn pin_notice(&self) -> bool {
        false
    }
}

/// Pinned chats in the chat list (`pinChats`).
#[cfg_attr(not(target_os = "emscripten"), async_trait)]
#[cfg_attr(target_os = "emscripten", async_trait(?Send))]
pub trait PinChats: MaybeSendSync {
    /// Pins or unpins a chat in the list it is in: the main list, or the
    /// Archive with `archived`.
    async fn set_pinned(&self, id: &str, chat_id: &str, pinned: bool, archived: bool)
        -> Result<()>;

    /// Whether [`order_pinned`](Self::order_pinned) works (`orderPins`). By
    /// default it does not.
    fn orders(&self) -> bool {
        false
    }

    /// Puts the pinned chats of a list in this order, first first: all of
    /// them.
    async fn order_pinned(&self, id: &str, chat_ids: &[String], archived: bool) -> Result<()> {
        let _ = (id, chat_ids, archived);
        Err(Error::unsupported("orderPins"))
    }
}

/// The Archive (`archive`).
#[cfg_attr(not(target_os = "emscripten"), async_trait)]
#[cfg_attr(target_os = "emscripten", async_trait(?Send))]
pub trait Archive: MaybeSendSync {
    async fn set_archived(&self, id: &str, chat_id: &str, archived: bool) -> Result<()>;
}

/// Muting a chat (`mute`). A muted chat shows no notification.
#[cfg_attr(not(target_os = "emscripten"), async_trait)]
#[cfg_attr(target_os = "emscripten", async_trait(?Send))]
pub trait Mute: MaybeSendSync {
    /// For good, or until it is unmuted. A topic of a forum has its own
    /// where [`levels`](Self::levels) are.
    async fn set_muted(&self, id: &str, chat_id: &str, muted: bool) -> Result<()>;

    /// Whether a mute can end by itself (`muteFor`).
    fn for_a_time(&self) -> bool {
        false
    }

    /// Mutes the chat for so many seconds from now.
    async fn mute_for(&self, id: &str, chat_id: &str, seconds: u32) -> Result<()> {
        let _ = (id, chat_id, seconds);
        Err(Error::unsupported("muting for a time"))
    }

    /// What a chat can be set to tell of (`noticeLevels`); none where it is
    /// all or nothing.
    fn levels(&self) -> &'static [NoticeLevel] {
        &[]
    }

    /// What the chat (or a forum's topic) tells of now.
    async fn notice_level(&self, id: &str, chat_id: &str) -> Result<NoticeLevel> {
        let _ = (id, chat_id);
        Err(Error::unsupported("what a chat tells of"))
    }

    async fn set_notice_level(&self, id: &str, chat_id: &str, level: NoticeLevel) -> Result<()> {
        let _ = (id, chat_id, level);
        Err(Error::unsupported("what a chat tells of"))
    }
}

/// Marking a whole chat read or unread (`markUnread`).
#[cfg_attr(not(target_os = "emscripten"), async_trait)]
#[cfg_attr(target_os = "emscripten", async_trait(?Send))]
pub trait MarkUnread: MaybeSendSync {
    /// Marks a whole chat read (`read`), or unread as "Mark as unread"
    /// does.
    async fn set_chat_read(&self, id: &str, chat_id: &str, read: bool) -> Result<()>;
}

/// Messages that delete themselves after a while (`autoDelete`).
#[cfg_attr(not(target_os = "emscripten"), async_trait)]
#[cfg_attr(target_os = "emscripten", async_trait(?Send))]
pub trait AutoDelete: MaybeSendSync {
    /// After how many seconds new messages go; 0 turns it off.
    async fn set_auto_delete(&self, id: &str, chat_id: &str, seconds: i32) -> Result<()>;

    /// The times the person chooses among, in seconds, besides "off": by
    /// default Telegram's day, week and month.
    fn auto_delete_times(&self) -> &'static [i32] {
        &[86_400, 604_800, 2_678_400]
    }

    /// The account has a timer its new chats start with (`newChatTimer`).
    fn new_chats(&self) -> bool {
        false
    }

    /// That timer in seconds; 0 when it is off.
    async fn new_chat_timer(&self, id: &str) -> Result<i32> {
        let _ = id;
        Err(Error::unsupported(crate::vocabulary::NEW_CHAT_TIMER))
    }

    /// Changes it; answers it as it is then.
    async fn set_new_chat_timer(&self, id: &str, seconds: i32) -> Result<i32> {
        let _ = (id, seconds);
        Err(Error::unsupported(crate::vocabulary::NEW_CHAT_TIMER))
    }
}

/// Whether `text` holds `wanted`, whatever the case of either: for search
/// in what this device keeps. SQLite's `LIKE` knows only the case of Latin
/// letters.
pub fn holds(text: &str, wanted: &str) -> bool {
    text.to_lowercase().contains(&wanted.trim().to_lowercase())
}

/// The chats among `rows` whose name holds `query`, the newest first: for
/// [`Search::search_chats`] where this device has every chat.
pub fn chats_named(mut rows: Vec<ChatPreview>, query: &str) -> Vec<FoundChat> {
    if query.trim().is_empty() {
        return Vec::new();
    }
    rows.retain(|row| holds(&row.title, query));
    rows.sort_by_key(|row| std::cmp::Reverse(row.date));
    rows.truncate(100);
    rows.into_iter()
        .map(|row| FoundChat { row, global: false })
        .collect()
}

/// Searching chats and messages (`search`).
#[cfg_attr(not(target_os = "emscripten"), async_trait)]
#[cfg_attr(target_os = "emscripten", async_trait(?Send))]
pub trait Search: MaybeSendSync {
    /// The network itself is asked (`wholeSearch`), so every message of the
    /// account can be found. A client that looks only through the messages
    /// this device has says no, and the page tells the person.
    fn whole(&self) -> bool {
        true
    }

    /// The network is to be asked seldom (`searchOnEnter`): once as the
    /// person presses Enter, never while they type; and a forum's messages
    /// only from inside it, not with every chat's.
    fn on_enter(&self) -> bool {
        false
    }

    async fn search_chats(&self, id: &str, query: &str) -> Result<Vec<FoundChat>>;

    async fn search_messages(&self, id: &str, query: &str) -> Result<Vec<FoundMessage>>;

    async fn search_chat_messages(
        &self,
        id: &str,
        chat_id: &str,
        query: &str,
    ) -> Result<Vec<Message>>;

    /// A chat's messages from one sender (`sender`, a [`Sender::id`]).
    async fn search_chat_from(
        &self,
        id: &str,
        chat_id: &str,
        query: &str,
        sender: Option<&str>,
    ) -> Result<Vec<Message>>;

    /// A group's members whose name matches, for "from" in search.
    async fn chat_members(&self, id: &str, chat_id: &str, query: &str) -> Result<Vec<Sender>>;

    /// Messages by words, kind, sender and date, a page at a time, to the
    /// last one there is.
    async fn find_messages(&self, id: &str, query: &SearchQuery) -> Result<FoundPage> {
        let _ = (id, query);
        Err(Error::unsupported("searchFilters"))
    }

    /// Whether [`find_messages`](Self::find_messages) does
    /// (`searchFilters`).
    fn search_filters(&self) -> bool {
        false
    }

    /// Whether it finds posts of public channels the account is not in
    /// (`publicPosts`). Never spends money: when only a paid search is left,
    /// [`FoundPage::refusal`] says so.
    fn public_posts(&self) -> bool {
        false
    }
}

/// Opening history at a message rather than at the newest (`jump`): a
/// reply's original, a search result, a pinned message.
#[cfg_attr(not(target_os = "emscripten"), async_trait)]
#[cfg_attr(target_os = "emscripten", async_trait(?Send))]
pub trait Jump: MaybeSendSync {
    async fn messages_around(&self, id: &str, chat_id: &str, message: &str)
        -> Result<Vec<Message>>;

    async fn messages_after(&self, id: &str, chat_id: &str, after: &str) -> Result<Vec<Message>>;

    /// The first message of a day, for a calendar: the first at or after
    /// `date` (Unix seconds), else the last before it; `None` in an empty
    /// chat.
    async fn message_at(&self, id: &str, chat_id: &str, date: i32) -> Result<Option<String>> {
        let _ = (id, chat_id, date);
        Err(Error::unsupported("jumpToDate"))
    }

    /// Whether [`message_at`](Self::message_at) does (`jumpToDate`).
    fn by_date(&self) -> bool {
        false
    }
}

/// Polls and quizzes (`polls`).
#[cfg_attr(not(target_os = "emscripten"), async_trait)]
#[cfg_attr(target_os = "emscripten", async_trait(?Send))]
pub trait Polls: MaybeSendSync {
    /// A poll may be a quiz, with one right answer.
    fn quizzes(&self) -> bool {
        true
    }

    /// A quiz can carry a word on its answer, shown once it was answered.
    fn explains(&self) -> bool {
        self.quizzes()
    }

    /// `Poll::total` counts the answers chosen, not the people: someone who
    /// chose two counts twice, and the shares add up to 100% (Discord says
    /// no more than each answer's count).
    fn counts_answers(&self) -> bool {
        false
    }

    /// A poll's author can close it before its time.
    fn closes(&self) -> bool {
        true
    }

    async fn send_poll(
        &self,
        id: &str,
        chat_id: &str,
        poll: &NewPoll,
        options: &SendOptions,
    ) -> Result<Message>;

    async fn vote(&self, id: &str, chat_id: &str, message: &str, option_ids: &[i32]) -> Result<()>;

    /// Who chose an option, by name.
    async fn poll_voters(
        &self,
        id: &str,
        chat_id: &str,
        message: &str,
        option_id: i32,
    ) -> Result<Vec<String>>;

    async fn stop_poll(&self, id: &str, chat_id: &str, message: &str) -> Result<()>;

    /// Who chose an option and when, a page at a time. By default everyone
    /// [`poll_voters`](Self::poll_voters) names.
    async fn poll_voters_page(
        &self,
        id: &str,
        chat_id: &str,
        message: &str,
        option_id: i32,
        from: Option<&str>,
    ) -> Result<PeoplePage> {
        if from.is_some() {
            return Ok(PeoplePage::default());
        }
        let names = self.poll_voters(id, chat_id, message, option_id).await?;
        let person = |name| PersonAt {
            reaction: String::new(),
            who: Sender {
                id: String::new(),
                name,
            },
            at: 0,
        };
        Ok(PeoplePage {
            people: names.into_iter().map(person).collect(),
            next: None,
        })
    }

    /// Adds an option to a poll that takes them
    /// ([`Poll::can_add`](crm_chat_core::Poll::can_add)).
    async fn add_poll_option(
        &self,
        id: &str,
        chat_id: &str,
        message: &str,
        text: &str,
    ) -> Result<()> {
        let _ = (id, chat_id, message, text);
        Err(Error::unsupported("openPolls"))
    }

    /// Whether a poll can take options from those who vote (`openPolls`).
    fn open_polls(&self) -> bool {
        false
    }

    /// Whether a poll and its options can have pictures (`pollPhotos`).
    fn poll_photos(&self) -> bool {
        false
    }
}

/// Sending a location or a venue (`locations`). A network without it still
/// shows the locations it receives, and the page sends one as text with a
/// map link.
#[cfg_attr(not(target_os = "emscripten"), async_trait)]
#[cfg_attr(target_os = "emscripten", async_trait(?Send))]
pub trait Locations: MaybeSendSync {
    async fn send_location(
        &self,
        id: &str,
        chat_id: &str,
        location: &NewLocation,
        options: &SendOptions,
    ) -> Result<Message>;
}

/// Sharing a live location (`liveLocations`). The shell reads the device's
/// position and hands each point over; the network never asks for one.
#[cfg_attr(not(target_os = "emscripten"), async_trait)]
#[cfg_attr(target_os = "emscripten", async_trait(?Send))]
pub trait LiveLocations: MaybeSendSync {
    /// Starts sharing for `seconds`.
    async fn start_live_location(
        &self,
        id: &str,
        chat_id: &str,
        point: &LivePoint,
        seconds: i32,
    ) -> Result<Message>;

    async fn move_live_location(
        &self,
        id: &str,
        chat_id: &str,
        message: &str,
        point: &LivePoint,
    ) -> Result<()>;

    async fn stop_live_location(&self, id: &str, chat_id: &str, message: &str) -> Result<()>;

    /// What this device shares now, also from before a restart.
    async fn live_shares(&self, id: &str) -> Result<Vec<LiveShare>>;
}

/// Contacts: sending one, the network's own list, and the chat with one
/// (`contacts`). A network without it shows those it receives, and the page
/// sends one as text.
#[cfg_attr(not(target_os = "emscripten"), async_trait)]
#[cfg_attr(target_os = "emscripten", async_trait(?Send))]
pub trait Contacts: MaybeSendSync {
    async fn send_contact(
        &self,
        id: &str,
        chat_id: &str,
        contact: &Contact,
        options: &SendOptions,
    ) -> Result<Message>;

    /// The account's contacts on this network, by name.
    async fn contacts(&self, id: &str) -> Result<Vec<Contact>>;

    /// The chat with a contact, by its `user` or its number; `None` when
    /// the person is not on this network. Sends nothing to them.
    async fn contact_chat(&self, id: &str, contact: &Contact) -> Result<Option<ChatPreview>>;
}

/// Scheduled messages (`scheduled`): `SendOptions::schedule` is honoured,
/// and a chat's scheduled messages can be listed and moved.
#[cfg_attr(not(target_os = "emscripten"), async_trait)]
#[cfg_attr(target_os = "emscripten", async_trait(?Send))]
pub trait Scheduling: MaybeSendSync {
    async fn scheduled_messages(&self, id: &str, chat_id: &str) -> Result<Vec<Message>>;

    /// Moves a scheduled message; `None` sends it now.
    async fn reschedule(
        &self,
        id: &str,
        chat_id: &str,
        message: &str,
        schedule: Option<Schedule>,
    ) -> Result<()>;
}

/// Sticker packs and sending stickers (`stickers`).
#[cfg_attr(not(target_os = "emscripten"), async_trait)]
#[cfg_attr(target_os = "emscripten", async_trait(?Send))]
pub trait Stickers: MaybeSendSync {
    async fn sticker_packs(&self, id: &str) -> Result<Vec<StickerPack>>;

    async fn sticker_pack(&self, id: &str, set: &str) -> Result<StickerPack>;

    async fn sticker_pack_named(&self, id: &str, name: &str) -> Result<StickerPack>;

    /// Whether there are packs anyone can find by name, add and remove
    /// (`stickerPacks`), and not only the account's own lists.
    fn public_packs(&self) -> bool {
        true
    }

    async fn recent_stickers(&self, id: &str) -> Result<Vec<StickerItem>>;

    async fn set_sticker_pack_installed(&self, id: &str, set: &str, installed: bool) -> Result<()>;

    /// The account's stickers with this emoji, or whose name or pack's title
    /// has these words. By default every pack is opened and read through.
    async fn search_stickers(&self, id: &str, query: &str) -> Result<Vec<StickerItem>> {
        let words = query.trim().to_lowercase();
        let mut found: Vec<StickerItem> = Vec::new();
        if words.is_empty() {
            return Ok(found);
        }
        for pack in self.sticker_packs(id).await? {
            let titled = pack.title.to_lowercase().contains(&words);
            let stickers = self.sticker_pack(id, &pack.id).await?.stickers;
            found.extend(stickers.into_iter().filter(|sticker| {
                titled
                    || sticker.emoji.contains(&words)
                    || sticker.name.to_lowercase().contains(&words)
            }));
        }
        let mut seen = std::collections::HashSet::new();
        found.retain(|sticker| seen.insert(sticker.file_id));
        Ok(found)
    }

    async fn send_sticker(
        &self,
        id: &str,
        chat_id: &str,
        sticker: StickerItem,
        reply_to: Option<&str>,
    ) -> Result<Message>;

    /// [`send_sticker`](Self::send_sticker) with the options of any other
    /// message (silent, a quote, a reply in another chat). By default they
    /// are left out.
    async fn send_sticker_as(
        &self,
        id: &str,
        chat_id: &str,
        sticker: StickerItem,
        reply_to: Option<&str>,
        options: &SendOptions,
    ) -> Result<Message> {
        let _ = options;
        self.send_sticker(id, chat_id, sticker, reply_to).await
    }
}

/// Custom emoji in text (`customEmoji`).
#[cfg_attr(not(target_os = "emscripten"), async_trait)]
#[cfg_attr(target_os = "emscripten", async_trait(?Send))]
pub trait CustomEmojis: MaybeSendSync {
    /// The custom emoji with these ids (`EntityKind::CustomEmoji`).
    async fn custom_emoji(&self, id: &str, ids: &[String]) -> Result<Vec<CustomEmoji>>;

    /// Whether the emoji to write with come in packs (`emojiPacks`).
    fn has_packs(&self) -> bool {
        false
    }

    /// The custom emoji this account can write in the chat, by where they
    /// are from.
    async fn emoji_packs(&self, id: &str, chat_id: &str) -> Result<Vec<EmojiPack>> {
        let _ = (id, chat_id);
        Err(Error::unsupported("packs of custom emoji"))
    }
}

/// Forums: a group's topics (`forums`).
#[cfg_attr(not(target_os = "emscripten"), async_trait)]
#[cfg_attr(target_os = "emscripten", async_trait(?Send))]
pub trait Forums: MaybeSendSync {
    async fn forum_topics(&self, id: &str, chat_id: &str, next: Option<&str>) -> Result<TopicPage>;

    async fn forum_topic(&self, id: &str, chat_id: &str, topic_id: i32) -> Result<ForumTopic>;

    /// Creates a forum group; answers its chat id.
    async fn create_forum(&self, id: &str, title: &str) -> Result<String>;

    async fn make_forum(&self, id: &str, chat_id: &str) -> Result<()>;

    async fn create_topic(&self, id: &str, chat_id: &str, name: &str) -> Result<TopicInfo>;

    /// A member may start a thread in a topic, from a message or on its own
    /// (`startThreads`).
    fn starts_threads(&self) -> bool {
        false
    }

    /// Starts one in the topic `chat_id`; answers it as the list has it.
    async fn start_thread(
        &self,
        id: &str,
        chat_id: &str,
        thread: &NewThread,
    ) -> Result<ForumTopic> {
        let _ = (id, chat_id, thread);
        Err(Error::unsupported(crate::vocabulary::START_THREADS))
    }

    /// Whether topics can be looked after with the calls below
    /// (`manageTopics`). By default they cannot.
    fn manages(&self) -> bool {
        false
    }

    /// The pictures a topic may have.
    async fn topic_icons(&self, id: &str) -> Result<Vec<TopicIcon>> {
        let _ = id;
        Ok(Vec::new())
    }

    /// Changes a topic's name, and its picture where `icon` is given (""
    /// removes it).
    async fn edit_topic(
        &self,
        id: &str,
        chat_id: &str,
        topic_id: i32,
        name: &str,
        icon: Option<&str>,
    ) -> Result<()> {
        let _ = (id, chat_id, topic_id, name, icon);
        Err(Error::unsupported("manageTopics"))
    }

    /// Only admins write in a closed topic.
    async fn set_topic_closed(
        &self,
        id: &str,
        chat_id: &str,
        topic_id: i32,
        closed: bool,
    ) -> Result<()> {
        let _ = (id, chat_id, topic_id, closed);
        Err(Error::unsupported("manageTopics"))
    }

    async fn set_topic_pinned(
        &self,
        id: &str,
        chat_id: &str,
        topic_id: i32,
        pinned: bool,
    ) -> Result<()> {
        let _ = (id, chat_id, topic_id, pinned);
        Err(Error::unsupported("manageTopics"))
    }

    async fn set_topic_muted(
        &self,
        id: &str,
        chat_id: &str,
        topic_id: i32,
        muted: bool,
    ) -> Result<()> {
        let _ = (id, chat_id, topic_id, muted);
        Err(Error::unsupported("manageTopics"))
    }
}

/// A channel post's comments (`comments`).
#[cfg_attr(not(target_os = "emscripten"), async_trait)]
#[cfg_attr(target_os = "emscripten", async_trait(?Send))]
pub trait Comments: MaybeSendSync {
    async fn comment_thread(&self, id: &str, chat_id: &str, message: &str)
        -> Result<CommentThread>;

    async fn discussion_group(&self, id: &str, chat_id: &str) -> Result<Option<String>>;

    async fn set_discussion_group(&self, id: &str, channel_id: &str, group_id: &str) -> Result<()>;
}

/// Links, invites, joining and making chats (`join`).
#[cfg_attr(not(target_os = "emscripten"), async_trait)]
#[cfg_attr(target_os = "emscripten", async_trait(?Send))]
pub trait Joining: MaybeSendSync {
    /// Whether there are channels anyone may look into by their link and
    /// join (`join`). Without them there are only invites (`invites`).
    fn public_channels(&self) -> bool {
        true
    }

    /// Whether a channel has invite links of its own, which say what they
    /// lead to before anyone joins (`channelInvites`). Without them its one
    /// link opens it.
    fn channel_invites(&self) -> bool {
        self.public_channels()
    }

    /// Whether a channel's owner makes a follower an admin at once, who may
    /// post then (`channelAdmins`).
    fn channel_admins(&self) -> bool {
        self.public_channels()
    }

    /// Whether photos, videos and files can be posted in a channel
    /// (`channelMedia`), not only words.
    fn channel_media(&self) -> bool {
        self.public_channels()
    }

    async fn membership(&self, id: &str, chat_id: &str) -> Result<Membership>;

    /// What a link in a message opens: a chat, a message, an invite.
    async fn open_link(&self, id: &str, url: &str) -> Result<LinkTarget>;

    /// Where the links [`open_link`](Self::open_link) knows lead: hosts
    /// (`t.me`), a host with the start of a path where the rest of it is not
    /// for the app (`discord.com/invite`), and schemes with their colon
    /// (`tg:`). The page opens every other link outside the app.
    fn link_hosts(&self) -> &'static [&'static str];

    async fn join_chat(&self, id: &str, chat_id: &str) -> Result<Joined>;

    async fn join_by_invite(&self, id: &str, link: &str) -> Result<Joined>;

    async fn invite_link(&self, id: &str, chat_id: &str) -> Result<String>;

    async fn create_chat(
        &self,
        id: &str,
        title: &str,
        description: &str,
        channel: bool,
    ) -> Result<ChatPreview>;

    /// Whether [`create_chat`](Self::create_chat) makes channels
    /// (`newChannel`). By default it does not.
    fn makes_channels(&self) -> bool {
        false
    }

    /// Adds a user (the network's user id as a string) to a group.
    async fn add_member(&self, id: &str, chat_id: &str, user_id: &str) -> Result<()>;

    /// Whether one who may not be added can be sent an invite of their own
    /// instead (`inviteMembers`), by [`invite_member`](Self::invite_member).
    fn invites_members(&self) -> bool {
        false
    }

    /// Sends someone [`add_member`](Self::add_member) was refused for an
    /// invite to the group, as a message in their chat. By default
    /// unsupported.
    async fn invite_member(&self, id: &str, chat_id: &str, user_id: &str) -> Result<()> {
        let _ = (id, chat_id, user_id);
        Err(Error::unsupported("inviteMembers"))
    }

    /// Makes a channel or group the account owns public under `name`, so
    /// anyone may open it by its link; answers the link. The network half
    /// makes its test channel public with it. By default unsupported.
    async fn set_public_name(&self, id: &str, chat_id: &str, name: &str) -> Result<String> {
        let _ = (id, chat_id, name);
        Err(Error::unsupported("setPublicName"))
    }
}

/// Making a group with chosen members, leaving it and taking it down
/// (`groupAdmin`). The network half makes the groups the scenarios need
/// with it ("Test group") and removes them after the run.
///
/// Members are named by the network's user id as a string, as
/// [`own_user_id`](Self::own_user_id) answers it for another account.
#[cfg_attr(not(target_os = "emscripten"), async_trait)]
#[cfg_attr(target_os = "emscripten", async_trait(?Send))]
pub trait GroupAdmin: MaybeSendSync {
    /// The account's own user id, as another account names it in
    /// [`create_group`](Self::create_group)'s `members`.
    async fn own_user_id(&self, id: &str) -> Result<String>;

    /// Makes a group titled `title` of the account and `members`, owned by
    /// the account; answers it as it is in the account's chat list (kind
    /// `Group`), which may take a moment to list it. A network that makes
    /// groups of more people only (Instagram: three) answers an error for
    /// fewer, never a dialog.
    async fn create_group(&self, id: &str, title: &str, members: &[String]) -> Result<Chat>;

    /// The account leaves the group: it no longer gets its messages and
    /// the chat goes from its list. The group goes on for the others.
    async fn leave_group(&self, id: &str, chat_id: &str) -> Result<()>;

    /// Takes down a group the account owns, for every member, as far as
    /// the network allows; [`deletes_groups`](Self::deletes_groups) says
    /// whether it can. One that cannot answers
    /// `Error::unsupported("deleteGroup")`, and leaving is all there is.
    async fn delete_group(&self, id: &str, chat_id: &str) -> Result<()>;

    /// Whether [`delete_group`](Self::delete_group) takes a group down. By
    /// default it does.
    fn deletes_groups(&self) -> bool {
        true
    }

    /// Adds someone to a group, where people join groups in no other way:
    /// a network with [`Joining`] has
    /// [`add_member`](Joining::add_member) in place of it.
    async fn add_to_group(&self, id: &str, chat_id: &str, user: &str) -> Result<()> {
        let _ = (id, chat_id, user);
        Err(Error::unsupported("addMember"))
    }
}

/// A chat's profile and its shared media tabs (`profile`).
#[cfg_attr(not(target_os = "emscripten"), async_trait)]
#[cfg_attr(target_os = "emscripten", async_trait(?Send))]
pub trait Profiles: MaybeSendSync {
    async fn chat_profile(&self, id: &str, chat_id: &str) -> Result<ChatProfile>;

    /// The chat's profile is looked at (`on`), or no longer: until then a
    /// network that counts who is online in a group only when asked keeps
    /// counting (`LiveEvent::Headcount`). It marks nothing read. By default
    /// there is nothing to do.
    async fn count_online(&self, id: &str, chat_id: &str, on: bool) -> Result<()> {
        let _ = (id, chat_id, on);
        Ok(())
    }

    async fn shared_media(
        &self,
        id: &str,
        chat_id: &str,
        kind: SharedKind,
        from: Option<&str>,
        topic: Option<&str>,
    ) -> Result<SharedPage>;

    async fn shared_counts(
        &self,
        id: &str,
        chat_id: &str,
        topic: Option<&str>,
    ) -> Result<Vec<SharedCount>>;

    /// Gives the account the public name others mention it by; answers the
    /// mention as written in a message (Telegram: `@name`). The network
    /// half gives a test account one for "B mentions A". By default
    /// unsupported.
    async fn set_username(&self, id: &str, name: &str) -> Result<String> {
        let _ = (id, name);
        Err(Error::unsupported("setUsername"))
    }

    /// Gives a group or channel the account may change a description, or
    /// removes it with "". The network half gives a group one for "A sees
    /// the description of"; the page does not offer it. By default
    /// unsupported.
    async fn set_description(&self, id: &str, chat_id: &str, text: &str) -> Result<()> {
        let _ = (id, chat_id, text);
        Err(Error::unsupported("setDescription"))
    }
}

/// The chat with oneself (`savedMessages`): Telegram's Saved Messages,
/// WhatsApp's "Message yourself".
#[cfg_attr(not(target_os = "emscripten"), async_trait)]
#[cfg_attr(target_os = "emscripten", async_trait(?Send))]
pub trait SavedMessages: MaybeSendSync {
    async fn saved_messages(&self, id: &str) -> Result<Chat>;
}

/// Saved Messages sorted by where they came from (`savedTopics`).
#[cfg_attr(not(target_os = "emscripten"), async_trait)]
#[cfg_attr(target_os = "emscripten", async_trait(?Send))]
pub trait SavedTopics: MaybeSendSync {
    async fn saved_topics(&self, id: &str) -> Result<Vec<SavedTopic>>;

    async fn saved_topic_messages(
        &self,
        id: &str,
        topic: &str,
        from: Option<&str>,
    ) -> Result<SharedPage>;
}

/// Where the shell's link downloader (`crates/linkmedia`) puts one
/// message's files, and how it keeps them with the message. Telegram's
/// `linked::Target` and Instagram's `page::LinkTarget` behind one face.
#[cfg_attr(not(target_os = "emscripten"), async_trait)]
#[cfg_attr(target_os = "emscripten", async_trait(?Send))]
pub trait LinkSlot: MaybeSendSync {
    /// The `index`th file's id (negative, apart from the network's own) and
    /// where it goes.
    fn file(&self, index: usize) -> Result<(i32, PathBuf)>;

    /// A scratch directory for the downloads in progress.
    fn staging(&self) -> PathBuf;

    /// Reports how far the download is, as a `LiveEvent::Progress`.
    fn progress(&self, file_id: i32, done: i64, total: i64, complete: bool);

    /// The message with the media already downloaded from `url`, if any.
    async fn kept(&self, url: &str) -> Result<Option<Message>>;

    /// Keeps the downloaded media with the message; answers the message as
    /// history will show it, with `link_media`.
    async fn keep(&self, media: crm_chat_core::LinkMedia) -> Result<Message>;
}

/// Playing and downloading what a message's link points at (`linkMedia`).
#[cfg_attr(not(target_os = "emscripten"), async_trait)]
#[cfg_attr(target_os = "emscripten", async_trait(?Send))]
pub trait LinkDownloads: MaybeSendSync {
    async fn link_target(
        &self,
        id: &str,
        chat_id: &str,
        message_id: &str,
    ) -> Result<Box<dyn LinkSlot>>;
}

/// Earlier messages from the network's encrypted backup (`backup`,
/// Messenger).
#[cfg_attr(not(target_os = "emscripten"), async_trait)]
#[cfg_attr(target_os = "emscripten", async_trait(?Send))]
pub trait Backup: MaybeSendSync {
    /// Whether this chat's earlier messages can come from the backup. Asks
    /// nobody.
    async fn backup(&self, id: &str, chat_id: &str) -> Result<BackupState>;

    async fn backup_check(&self, id: &str) -> Result<BackupCheck>;

    /// One attempt to open the backup.
    async fn backup_restore(
        &self,
        id: &str,
        method: BackupMethod,
        secret: Option<String>,
    ) -> Result<()>;
}

/// A chat's whole history to this device: "Go to first message", and every
/// chat in the background (`firstMessage`).
#[cfg_attr(not(target_os = "emscripten"), async_trait)]
#[cfg_attr(target_os = "emscripten", async_trait(?Send))]
pub trait Backfill: MaybeSendSync {
    /// Downloads back to the first message and answers its id (`None` for
    /// an empty chat). Progress comes as `LiveEvent::HistoryProgress`.
    async fn first_message(&self, id: &str, chat_id: &str) -> Result<Option<String>>;

    async fn cancel_first_message(&self, id: &str, chat_id: &str) -> Result<()>;

    async fn set_background_download(&self, id: &str, on: bool) -> Result<()>;
}

/// Translating a message (`translate`).
#[cfg_attr(not(target_os = "emscripten"), async_trait)]
#[cfg_attr(target_os = "emscripten", async_trait(?Send))]
pub trait Translate: MaybeSendSync {
    async fn translate(
        &self,
        id: &str,
        chat_id: &str,
        message: &str,
        language: &str,
    ) -> Result<Translation>;
}

/// A message's details: dates, sender, views, file (`details`).
#[cfg_attr(not(target_os = "emscripten"), async_trait)]
#[cfg_attr(target_os = "emscripten", async_trait(?Send))]
pub trait Details: MaybeSendSync {
    async fn message_details(
        &self,
        id: &str,
        chat_id: &str,
        message_id: &str,
    ) -> Result<MessageDetails>;
}

/// Copies this client kept of messages the other side deleted (`kept`).
/// Earlier texts of edited messages come in `Message::earlier`.
#[cfg_attr(not(target_os = "emscripten"), async_trait)]
#[cfg_attr(target_os = "emscripten", async_trait(?Send))]
pub trait DeletedMessages: MaybeSendSync {
    /// Newest first.
    async fn deleted_messages(&self, id: &str, chat_id: &str) -> Result<Vec<Message>>;

    /// Forgets them; answers how many went.
    async fn clear_deleted(&self, id: &str, chat_id: &str) -> Result<usize>;
}

/// Self-destructing media (`secretMedia`).
#[cfg_attr(not(target_os = "emscripten"), async_trait)]
#[cfg_attr(target_os = "emscripten", async_trait(?Send))]
pub trait SecretMedia: MaybeSendSync {
    /// Opens it: the network starts its timer. A copy is kept first.
    async fn open_secret(&self, id: &str, chat_id: &str, message_id: &str) -> Result<Message>;

    /// Keeps this client's copy without opening it.
    async fn keep(&self, id: &str, chat_id: &str, message_id: &str) -> Result<Message>;
}

/// Telling the sender a voice or round video message was played
/// (`listened`).
#[cfg_attr(not(target_os = "emscripten"), async_trait)]
#[cfg_attr(target_os = "emscripten", async_trait(?Send))]
pub trait Listened: MaybeSendSync {
    async fn open_content(&self, id: &str, chat_id: &str, message_id: &str) -> Result<()>;
}

/// Approving, from this logged-in account, a QR login another client shows
/// (`approveLogin`). The network half logs "A elsewhere" in with it.
#[cfg_attr(not(target_os = "emscripten"), async_trait)]
#[cfg_attr(target_os = "emscripten", async_trait(?Send))]
pub trait ApproveLogin: MaybeSendSync {
    async fn confirm_qr(&self, id: &str, link: &str) -> Result<()>;

    /// This session of the account, as the account's other sessions name
    /// it in [`end_session`](Self::end_session). By default unsupported.
    async fn this_session(&self, id: &str) -> Result<String> {
        let _ = id;
        Err(Error::unsupported("thisSession"))
    }

    /// Ends another session of the account (Telegram's Active sessions,
    /// Terminate): that client is logged out. By default unsupported.
    async fn end_session(&self, id: &str, session: &str) -> Result<()> {
        let _ = (id, session);
        Err(Error::unsupported("endSession"))
    }
}

/// Logging an account in once more on this device, approved by the session
/// it has here: no phone number, code or camera (`cloneLogin`). The new
/// session takes the old one's place under the same account id; the old one
/// is not logged out. The network lists a new device, so the page asks the
/// person first.
#[cfg_attr(not(target_os = "emscripten"), async_trait)]
#[cfg_attr(target_os = "emscripten", async_trait(?Send))]
pub trait CloneLogin: MaybeSendSync {
    /// Whether the account's session logged in as another application than
    /// the one this app logs in as now. What the network ties to the
    /// application (native pushes) then needs a new session.
    async fn clone_wanted(&self, id: &str) -> Result<bool>;

    /// Makes the new session and switches to it: `AuthStep::Authorized`, or
    /// `AuthStep::Password` first where the account has one. On an error the
    /// account goes on with the session it had. Files' ids are new after a
    /// switch.
    async fn clone_login(&self, id: &str) -> Result<AuthStep>;

    /// Answers `AuthStep::Password`. A wrong password is an error, and may
    /// be tried again.
    async fn clone_password(&self, id: &str, password: &str) -> Result<AuthStep>;

    /// Gives up a new session that waits for its password.
    async fn clone_cancel(&self, id: &str) -> Result<()>;
}

/// Message requests: a stranger's first messages kept apart from the chat
/// list until the person accepts them (`requests`).
#[cfg_attr(not(target_os = "emscripten"), async_trait)]
#[cfg_attr(target_os = "emscripten", async_trait(?Send))]
pub trait Requests: MaybeSendSync {
    /// The chats waiting among the account's message requests.
    async fn message_requests(&self, id: &str) -> Result<Vec<ChatPreview>>;

    /// Accepts a request, and its chat joins the list, or turns it down:
    /// the chat goes, and its sender is not told. By default accepting is
    /// what answering does, and nothing can be turned down.
    async fn answer_request(&self, id: &str, chat_id: &str, accept: bool) -> Result<()> {
        let _ = (id, chat_id, accept);
        Err(Error::unsupported("answerRequest"))
    }
}

/// Messages that go through the phone's carrier, SMS and MMS, which may
/// charge for them (`carrierTexts`). Off until the person allows it, for
/// each account: until then the network's client sends none by any path,
/// and a chat that needs them is
/// [`Closed::CarrierOff`](crm_chat_core::Closed::CarrierOff).
#[cfg_attr(not(target_os = "emscripten"), async_trait)]
#[cfg_attr(target_os = "emscripten", async_trait(?Send))]
pub trait CarrierTexts: MaybeSendSync {
    /// Whether the person allowed them.
    async fn carrier_texts(&self, id: &str) -> Result<bool>;

    async fn set_carrier_texts(&self, id: &str, on: bool) -> Result<()>;
}

/// The SIM cards of the phone an account is on (`simCards`). A chat goes by
/// one of them; `ChatPreview::sim` says which, where there is a choice.
#[cfg_attr(not(target_os = "emscripten"), async_trait)]
#[cfg_attr(target_os = "emscripten", async_trait(?Send))]
pub trait SimCards: MaybeSendSync {
    /// The ones the chat could go by. Fewer than two: nothing to choose.
    async fn sim_cards(&self, id: &str, chat_id: &str) -> Result<Vec<SimCard>>;

    /// What is written in the chat goes by this one from now on. Answers the
    /// chat's row, for the card may change how the chat goes.
    async fn set_sim_card(&self, id: &str, chat_id: &str, sim: &str) -> Result<ChatPreview>;
}
