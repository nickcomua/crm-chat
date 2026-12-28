//! What the rows of the chat list say of chats nobody opened in this run: their
//! newest message, and how many are unread.
//!
//! Discord's chat list names a chat's newest message, not its words, and
//! counts nothing. A few channels' newest may come with their server
//! (`Client::take_said`); else one page of history is read, as opening the
//! chat would, for both at once. From the top of the list, one after another,
//! slowly, a few in a run, and kept, so the next start asks nothing for a chat
//! where nothing was written since. The first refusal ends it. What is left
//! over shows that there is something, and is counted when it is opened.
//!
//! Discord's Gateway has a request for this (opcode 34), but its web client,
//! as which this account is there, was not found to send it.

use super::last_lines::{line_end, newest_topic};
use super::*;

/// The rows whose words are looked up: about what a list shows before it is
/// scrolled. A direct chat further down is still counted.
const FIRST_ROWS: usize = 20;
/// How many histories one run of an account reads unasked, at most.
pub(super) const MAX_LOOKS: usize = 12;
/// The pause before each ([`paced`]).
const LOOK_SPACING: Duration = Duration::from_millis(if cfg!(test) { 50 } else { 1_500 });
/// Discord's codes for a channel whose messages this account may not read.
const CLOSED: [u64; 2] = [50_001, 50_013];

/// Where a chat's newest message is, or a server's channel's.
pub(super) struct Spot {
    chat: String,
    topic: Option<String>,
    /// The newest message Discord names there; 0 for none.
    pub end: u64,
    read: Option<u64>,
    unread: bool,
}

impl Spot {
    pub(super) fn of(chat: &dmodel::ChatPreview, topic: Option<&dmodel::Topic>) -> Self {
        let read = topic.map_or(&chat.last_read_message_id, |topic| {
            &topic.last_read_message_id
        });
        Self {
            chat: chat.id.clone(),
            topic: topic.map(|topic| topic.id.clone()),
            end: line_end(chat, topic.map(|topic| topic.id.as_str())),
            read: read.as_deref().map(|id| number_of(Some(id))),
            unread: topic.map_or(chat.unread, |topic| topic.unread),
        }
    }

    fn key(&self) -> &str {
        self.topic.as_ref().unwrap_or(&self.chat)
    }

    fn target(&self) -> String {
        match &self.topic {
            Some(topic) => format!("{}~t{topic}", self.chat),
            None => self.chat.clone(),
        }
    }
}

impl UnreadCount {
    /// The unread ones on a chat's newest page of history (newest first):
    /// those past the read marker and past this account's own (Discord reads
    /// the chat as it is sent). `last` is the newest message Discord names,
    /// which may be deleted since: the count reaches it all the same.
    pub(super) fn of(
        page: &[dmodel::Message],
        full: bool,
        read: Option<u64>,
        last: u64,
        me: &str,
    ) -> Self {
        let mut counted = Self::read(last);
        // Until the end of them is met; a page that is not full has it.
        let mut more = full;
        for message in page {
            let id = number_of(Some(&message.id));
            counted.newest = counted.newest.max(id);
            if read.is_some_and(|read| id <= read) || message.outgoing {
                more = false;
                break;
            }
            counted.count = counted.count.saturating_add(1);
            counted.mentions = counted.mentions.saturating_add(message.names(me).into());
        }
        counted.more = Some(more);
        counted
    }
}

impl AccountInner {
    /// The unread count of a server: what is counted of its unread channels
    /// that are not muted, and that there may be more where one is not.
    pub(super) fn unread_in_server(&mut self, chat: &dmodel::ChatPreview) -> Unread {
        let mut sum = Unread::NONE;
        let mut any = false;
        for topic in &chat.topics {
            if topic.kind == dmodel::TopicKind::Posts {
                continue;
            }
            // Asked of a read one too: it is counted from there on.
            let known = self.counted(&topic.id, topic.unread, topic.last_message_id.as_deref());
            if topic.unread && !topic.muted {
                let known = known.unwrap_or(Unread {
                    count: topic.mentions,
                    at_least: true,
                });
                any = true;
                sum.count = sum.count.saturating_add(known.count);
                sum.at_least |= known.at_least;
            }
        }
        if !chat.unread {
            return Unread::NONE;
        }
        // Mentions count in a muted channel too.
        let count = sum.count.max(chat.mentions).max(1);
        Unread {
            count,
            at_least: !any || sum.at_least || count > sum.count,
        }
    }

    /// Whether a look at the chat found nothing unread, and nothing came
    /// since.
    pub(super) fn found_nothing(&self, key: &str, end: u64) -> bool {
        self.nothing_new.get(key).is_some_and(|upto| *upto >= end)
    }

    /// Whether the unread messages of a chat are counted up to its end.
    fn is_counted(&self, spot: &Spot) -> bool {
        let known = self.unread.get(spot.key());
        known.is_some_and(|known| known.count > 0 && known.newest >= spot.end)
    }

    /// Counts what is unread on a chat's newest page of history, of `limit`
    /// messages, where that is not known.
    pub(super) fn take_count(&mut self, spot: &Spot, page: &[dmodel::Message], limit: u8) {
        if !spot.unread || self.is_counted(spot) {
            return;
        }
        let full = page.len() >= usize::from(limit);
        let counted = UnreadCount::of(page, full, spot.read, spot.end, &self.me);
        if counted.count == 0 {
            self.nothing_new.insert(spot.key().to_owned(), spot.end);
        }
        self.unread.insert(spot.key().to_owned(), counted);
    }

    /// Takes a chat's or channel's newest page of history (newest first) as
    /// what its row says. `last` is the newest message Discord named.
    pub(super) fn take_newest(
        &mut self,
        key: &str,
        thread: Option<String>,
        page: &[dmodel::Message],
        last: u64,
    ) {
        self.read_upto.insert(key.to_owned(), last);
        let Some(newest) = page.first() else {
            return;
        };
        let known = self.last_messages.get(key);
        let known = known.map_or(0, |known| number_of(Some(base_id(&known.id))));
        if number_of(Some(&newest.id)) > known {
            let parts = convert_message(newest, thread, self);
            self.last_messages.insert(key.to_owned(), parts[0].clone());
        }
    }
}

impl AccountRuntime {
    /// Takes in the newest messages that came with the servers.
    pub(super) async fn take_said(&self) {
        let Ok(client) = self.opened() else {
            return;
        };
        let said = client.take_said().await;
        let mut inner = self.inner.lock().expect("discord account lock");
        for message in said {
            let Some(topic) = message.topic_id.clone() else {
                continue;
            };
            let thread = format!("t{}", inner.topic_num(&topic));
            let last = number_of(Some(&message.id));
            inner.take_newest(&topic, Some(thread), &[message], last);
        }
    }

    /// Sends a chat's row to the page as it is now, and keeps what is known:
    /// the app may be closed before the next look.
    async fn tell_row(&self, chat_id: &str) {
        let Ok(chats) = self.chats().await else {
            return;
        };
        if let Some(chat) = chats.iter().find(|chat| chat.id == chat_id) {
            let preview = {
                let mut inner = self.inner.lock().expect("discord account lock");
                if inner.closed {
                    return;
                }
                convert_preview(&self.id, chat, &mut inner)
            };
            self.push_event(LiveEvent::Preview { preview });
        }
        self.keep_lines(&chats).await;
        self.keep_unread().await;
    }

    /// The first row of the list that needs a look, and how many messages to
    /// read: as many as one page has where they are counted.
    async fn next_look(&self, client: &Client) -> Option<(Spot, u8)> {
        let chats = client.chats().await.ok()?;
        let wanted: Vec<(Spot, u8)> = {
            let inner = self.inner.lock().expect("discord account lock");
            let look = |(at, chat): (usize, &dmodel::ChatPreview)| {
                let topic = newest_topic(chat);
                let server = chat.kind == dmodel::ChatKind::Forum;
                if server && topic.is_none() {
                    return None;
                }
                let spot = Spot::of(chat, topic);
                let count = !server
                    && spot.unread
                    && !inner.is_counted(&spot)
                    && !inner.found_nothing(spot.key(), spot.end);
                let words = at < FIRST_ROWS && inner.last_line(chat).is_none();
                let limit = if count { COUNT_PAGE } else { HISTORY_LIMIT };
                (spot.end > 0 && (count || words)).then_some((spot, limit))
            };
            chats.iter().enumerate().filter_map(look).collect()
        };
        for (spot, limit) in wanted {
            let may = match &spot.topic {
                Some(topic) => client.may_look_back(&spot.chat, topic).await,
                None => true,
            };
            if may {
                return Some((spot, limit));
            }
        }
        None
    }

    /// Looks up what the first rows say, too, not only what is to be counted.
    pub(super) fn look_at_rows(self: &Arc<Self>) {
        self.inner.lock().expect("discord account lock").look_wanted = true;
        self.start_looks();
    }

    /// Looks up, behind the page, what the rows lack, if anything was found to.
    pub(super) fn start_looks(self: &Arc<Self>) {
        // It stays wanted.
        if self.paused() {
            return;
        }
        {
            let mut inner = self.inner.lock().expect("discord account lock");
            if !inner.may_look || !inner.look_wanted || inner.looking || inner.looks_left == 0 {
                return;
            }
            inner.looking = true;
        }
        let weak = Arc::downgrade(self);
        tokio::spawn(async move {
            loop {
                tokio::time::sleep(paced(LOOK_SPACING)).await;
                let Some(rt) = weak.upgrade() else {
                    return;
                };
                if !rt.look().await {
                    return;
                }
            }
        });
    }

    /// Looks at one chat. False when that was the last.
    async fn look(&self) -> bool {
        let stop = || {
            self.inner.lock().expect("discord account lock").looking = false;
            false
        };
        let Ok(client) = self.client() else {
            return stop();
        };
        {
            let mut inner = self.inner.lock().expect("discord account lock");
            if inner.closed || inner.looks_left == 0 {
                inner.looking = false;
                return false;
            }
            inner.look_wanted = false;
        }
        let Some((spot, limit)) = self.next_look(client).await else {
            let mut inner = self.inner.lock().expect("discord account lock");
            inner.looking = inner.look_wanted;
            return inner.looking;
        };
        self.inner.lock().expect("discord account lock").looks_left -= 1;
        let (page, refused) = match client.history(&spot.target(), None, limit).await {
            Ok(page) => (Some(page.messages), false),
            // The channel is gone: nothing is there, and nobody refused.
            Err(crate::Error::Api { status: 404, .. }) => (None, false),
            // Known, and not asked again at the next start.
            Err(crate::Error::Api {
                code: Some(code), ..
            }) if CLOSED.contains(&code) => (None, true),
            // Not reached: tried again when something happens next.
            Err(crate::Error::Http(_) | crate::Error::Unreachable(_)) => {
                self.inner.lock().expect("discord account lock").look_wanted = true;
                return stop();
            }
            Err(_) => {
                self.inner.lock().expect("discord account lock").looks_left = 0;
                return stop();
            }
        };
        {
            let mut inner = self.inner.lock().expect("discord account lock");
            let thread = spot.topic.as_deref();
            let thread = thread.map(|topic| format!("t{}", inner.topic_num(topic)));
            let read = page.as_deref().unwrap_or_default();
            inner.take_newest(spot.key(), thread, read, spot.end);
            if page.is_some() {
                inner.take_count(&spot, read, limit);
            } else {
                // There may be unread ones, which nobody can count.
                inner.nothing_new.insert(spot.key().to_owned(), spot.end);
            }
            if refused {
                inner.looks_left = 0;
            }
        }
        self.tell_row(&spot.chat).await;
        true
    }
}
