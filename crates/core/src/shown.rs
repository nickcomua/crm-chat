//! Whether a chat is in the chat list, counts in the unread numbers and may
//! notify: the one rule of the page (`web/src/shownChat.ts` has the same,
//! both tested on `web/src/shownCases.json`) and of the pushes that come with the
//! app closed (`crates/share`'s `shown`).
//!
//! Two kinds of private chat are kept out of the way:
//!
//! - one that holds nothing but the network's own line ("You are now
//!   friends", "Ann joined Telegram"): in no list until somebody writes;
//! - one with somebody this account never answered, whatever they sent: on
//!   the network's "Not answered yet" row, where the person asked for that.
//!
//! Both have to be known from the network or the chat's history ([`Talk`]).
//! A chat nobody knows enough about is shown.
//!
//! In a chat that is shown, the network's own line is no news, and a shared
//! post or story without a word of the sender's own is none either where the
//! person asked for that ([`ShownRules::unread`]).

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::{ChatKind, ChatPreview, Message, Network, Receipt, ServiceEvent};

/// What was said in a private chat, as far as that is known.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Talk {
    /// Not known without reading more than was read.
    #[default]
    Unknown,
    /// Nothing but the network's own lines, from the first to the last.
    Service,
    /// The other side wrote or called, this account never did anything.
    Unanswered,
    /// This account wrote, or reacted to something, or took a call.
    Answered,
}

/// One message, for [`Talk::of`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Said {
    /// The network's own line.
    Service,
    /// Theirs, without a word of their own: a post, a story, a link, a
    /// message sent on ([`Message::is_shared`]).
    Shared,
    Theirs,
    Ours,
    /// It cannot be told whose it is.
    Unclear,
}

impl Said {
    /// A message as the page has it. `line` says whether a service message
    /// is only the network's own line; a call never is.
    pub fn of(message: &Message, line: impl FnOnce(&ServiceEvent) -> bool) -> Self {
        match &message.service {
            // Somebody spoke: both sides did.
            Some(ServiceEvent::Call { missed: false, .. }) => Self::Ours,
            Some(ServiceEvent::Call { .. }) if message.outgoing => Self::Ours,
            Some(ServiceEvent::Call { .. }) => Self::Theirs,
            Some(event) if line(event) => Self::Service,
            _ if message.outgoing => Self::Ours,
            _ if message.reactions.iter().any(|one| one.chosen) => Self::Ours,
            _ if message.is_shared() => Self::Shared,
            _ => Self::Theirs,
        }
    }
}

/// What a chat's messages tell.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Talked {
    pub talk: Talk,
    /// How many of the newest messages, up to the first of another kind, are
    /// the network's lines or shared things without a word.
    #[serde(default)]
    pub wordless: i32,
}

impl From<Talk> for Talked {
    fn from(talk: Talk) -> Self {
        Self { talk, wordless: 0 }
    }
}

impl Talked {
    /// What these messages of a chat tell, newest first; `whole`: they are
    /// all it ever had. One answer proves an answer. That there was none
    /// takes them all.
    pub fn of(newest_first: impl IntoIterator<Item = Said>, whole: bool) -> Self {
        let (mut lines, mut theirs, mut unclear) = (false, false, false);
        let (mut wordless, mut counting) = (0, true);
        for said in newest_first {
            counting &= matches!(said, Said::Service | Said::Shared);
            wordless += i32::from(counting);
            match said {
                Said::Ours => {
                    let talk = Talk::Answered;
                    return Self { talk, wordless };
                }
                Said::Theirs | Said::Shared => theirs = true,
                Said::Service => lines = true,
                Said::Unclear => unclear = true,
            }
        }
        let talk = match (whole && !unclear, theirs, lines) {
            (true, true, _) => Talk::Unanswered,
            (true, false, true) => Talk::Service,
            // An empty chat may be one whose messages have not come yet.
            _ => Talk::Unknown,
        };
        Self { talk, wordless }
    }
}

/// Where a chat goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Place {
    /// In the list, like any other.
    Shown,
    /// In no list; a search and Contacts find it.
    Hidden,
    /// On its network's "Not answered yet" row.
    Aside,
}

/// What the person chose, with what everybody has who chose nothing.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ShownRules {
    /// Chats with nothing but the network's own lines are not shown.
    pub hide_service: bool,
    /// The networks whose strangers go aside, by name, where the person
    /// chose; [`ShownRules::sets_aside`] says the rest.
    pub aside: BTreeMap<String, bool>,
    /// Chats that stay in the list, answered or not: the person said "Show
    /// in chats", or has the other side in their contacts.
    pub shown: Vec<String>,
    /// Shared posts and stories without a word do not notify and are in no
    /// number, in private chats.
    pub quiet_shares: bool,
}

impl Default for ShownRules {
    fn default() -> Self {
        Self {
            hide_service: true,
            aside: BTreeMap::new(),
            shown: Vec::new(),
            quiet_shares: false,
        }
    }
}

impl ShownRules {
    /// Whether somebody never answered goes aside there. By default where
    /// anybody can write to anybody, and does.
    pub fn sets_aside(&self, network: Network) -> bool {
        let usual = matches!(network, Network::Messenger | Network::Instagram);
        self.aside.get(network.as_str()).copied().unwrap_or(usual)
    }

    /// Whether anything said about the chat could change where it goes: if
    /// not, nobody has to find out.
    pub fn asks(&self, network: Network, chat: &ChatPreview) -> bool {
        chat.kind == ChatKind::Dialog
            && !kept_by_hand(chat)
            && !answered_last(chat)
            && ((self.hide_service && chat.service_line)
                || (self.sets_aside(network) && !self.shown.contains(&chat.id)))
    }

    /// Whether how many of the unread messages are without a word has to be
    /// found out: the newest is, and there are others.
    pub fn counts(&self, chat: &ChatPreview) -> bool {
        self.quiet_shares && chat.unread > 1 && self.wordless_last(chat)
    }

    /// The newest message is one that is no news.
    fn wordless_last(&self, chat: &ChatPreview) -> bool {
        chat.kind == ChatKind::Dialog
            && ((self.hide_service && chat.service_line) || (self.quiet_shares && chat.shared))
    }

    /// The chat's unread messages that count, in every number and for a
    /// notification. `wordless`: how many of the newest are without a word,
    /// where that was found out of the chat as it is now, else 0.
    pub fn unread(&self, network: Network, chat: &ChatPreview, talk: Talk, wordless: i32) -> i32 {
        if self.place(network, chat, talk) != Place::Shown {
            return 0;
        }
        if !self.wordless_last(chat) {
            return chat.unread;
        }
        let quiet = if self.quiet_shares {
            wordless.max(1)
        } else {
            1
        };
        (chat.unread - quiet).max(0)
    }

    /// Where the chat goes, with what is known of it.
    pub fn place(&self, network: Network, chat: &ChatPreview, talk: Talk) -> Place {
        if chat.kind != ChatKind::Dialog
            || kept_by_hand(chat)
            // Whatever was known before.
            || answered_last(chat)
        {
            return Place::Shown;
        }
        let aside = self.sets_aside(network) && !self.shown.contains(&chat.id);
        match talk {
            Talk::Service if chat.service_line && self.hide_service => Place::Hidden,
            // Somebody has written since that was found out.
            Talk::Service if !chat.service_line && aside => Place::Aside,
            Talk::Unanswered if aside => Place::Aside,
            _ => Place::Shown,
        }
    }
}

/// The newest message is this account's own. The network's line may count as
/// written by this account ("You are now friends", of whoever accepted).
fn answered_last(chat: &ChatPreview) -> bool {
    chat.receipt != Receipt::None && !chat.service_line
}

/// The person did something with the chat: it stays where they put it.
fn kept_by_hand(chat: &ChatPreview) -> bool {
    chat.pinned || chat.archived || chat.marked_unread || !chat.draft.is_empty()
}

#[cfg(test)]
mod tests {
    use serde::Deserialize;

    use super::*;

    #[test]
    fn one_answer_proves_it_and_none_takes_the_whole_chat() {
        use Said::{Ours, Service, Shared, Theirs, Unclear};
        let of = |said: &[Said], whole| Talked::of(said.iter().copied(), whole).talk;
        assert_eq!(of(&[Service], true), Talk::Service);
        assert_eq!(of(&[Service], false), Talk::Unknown);
        assert_eq!(of(&[Theirs, Service], true), Talk::Unanswered);
        assert_eq!(of(&[Shared, Service], true), Talk::Unanswered);
        assert_eq!(of(&[Theirs, Service], false), Talk::Unknown);
        assert_eq!(of(&[Theirs, Ours, Theirs], false), Talk::Answered);
        assert_eq!(of(&[Unclear, Theirs], true), Talk::Unknown);
        assert_eq!(of(&[], true), Talk::Unknown);
    }

    #[test]
    fn the_newest_without_a_word_are_counted_up_to_the_first_with_one() {
        use Said::{Ours, Service, Shared, Theirs};
        let of = |said: &[Said]| Talked::of(said.iter().copied(), false).wordless;
        assert_eq!(of(&[Shared, Service, Theirs, Shared]), 2);
        assert_eq!(of(&[Shared, Ours, Shared]), 1);
        assert_eq!(of(&[Theirs, Shared]), 0);
    }

    #[test]
    fn a_call_is_no_line_and_a_reaction_is_an_answer() {
        let line = |_: &ServiceEvent| true;
        let of = |service, outgoing| {
            let message = Message {
                service,
                outgoing,
                ..Message::default()
            };
            Said::of(&message, line)
        };
        let call = |missed| {
            Some(ServiceEvent::Call {
                missed,
                video: false,
                seconds: 0,
            })
        };
        assert_eq!(of(call(true), false), Said::Theirs);
        assert_eq!(of(call(true), true), Said::Ours);
        assert_eq!(of(call(false), false), Said::Ours);
        let friends = ServiceEvent::Note {
            text: "You are now friends".into(),
        };
        // Facebook says it of whoever accepted.
        assert_eq!(of(Some(friends.clone()), true), Said::Service);
        assert_eq!(of(Some(friends), false), Said::Service);
        assert_eq!(of(None, false), Said::Theirs);
        let mut liked = Message::default();
        liked.reactions.push(crate::Reaction {
            emoji: "👍".into(),
            count: 1,
            chosen: true,
            custom: None,
        });
        assert_eq!(Said::of(&liked, line), Said::Ours);
    }

    /// The cases the page's twin of the rule is tested on too.
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Case {
        says: String,
        network: Network,
        #[serde(default)]
        rules: ShownRules,
        talk: Talk,
        #[serde(default)]
        wordless: i32,
        #[serde(default)]
        chat: CaseChat,
        place: Place,
        /// How many of the chat's unread messages count.
        unread: i32,
    }

    #[derive(Default, Deserialize)]
    #[serde(rename_all = "camelCase", default)]
    struct CaseChat {
        group: bool,
        service_line: bool,
        shared: bool,
        unread: i32,
        answered_last: bool,
        pinned: bool,
        archived: bool,
        marked_unread: bool,
        draft: String,
    }

    #[test]
    fn the_rule_is_the_pages() {
        let cases: Vec<Case> =
            serde_json::from_str(include_str!("../../../web/src/shownCases.json"))
                .expect("the cases");
        for case in cases {
            let mut chat = crate::json_samples::sample_preview();
            chat.id = "a:1".into();
            chat.kind = if case.chat.group {
                ChatKind::Group
            } else {
                ChatKind::Dialog
            };
            chat.service_line = case.chat.service_line;
            chat.shared = case.chat.shared;
            chat.unread = case.chat.unread;
            chat.receipt = if case.chat.answered_last {
                Receipt::Read
            } else {
                Receipt::None
            };
            chat.pinned = case.chat.pinned;
            chat.archived = case.chat.archived;
            chat.marked_unread = case.chat.marked_unread;
            chat.draft = case.chat.draft;
            let place = case.rules.place(case.network, &chat, case.talk);
            assert_eq!(place, case.place, "{}", case.says);
            let unread = case
                .rules
                .unread(case.network, &chat, case.talk, case.wordless);
            assert_eq!(unread, case.unread, "{}", case.says);
            if place != Place::Shown {
                assert!(case.rules.asks(case.network, &chat), "{}", case.says);
            }
        }
    }
}
