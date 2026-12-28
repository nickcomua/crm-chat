//! What the rows of the chat list say of chats nobody opened in this run.
//!
//! Discord's chat list names a chat's newest message, not its words. A few
//! channels' come with their server (`Client::take_said`); for the first
//! rows without a line one page of history is read, as opening the chat
//! would: one after another, slowly, a few in a run, and kept, so the next
//! start asks nothing for a chat where nothing was written since. The first
//! refusal ends it.
//!
//! Discord's Gateway has a request for this (opcode 34), but its web client,
//! as which this account is there, was not found to send it.

use super::last_lines::{line_end, newest_topic};
use super::*;

/// The rows looked at: about what a list shows before it is scrolled.
const FIRST_ROWS: usize = 20;
/// How many of them one run of an account looks up at most.
pub(super) const MAX_LINES: usize = 8;
/// The pause before each ([`paced`]).
const LINE_SPACING: Duration = Duration::from_millis(1_500);
/// Discord's codes for a channel whose messages this account may not read.
const CLOSED: [u64; 2] = [50_001, 50_013];

/// A row without a line: its chat, and where its newest message is.
struct Missing {
    chat: String,
    topic: Option<String>,
    /// The newest message Discord names there.
    end: u64,
    read: Option<u64>,
    unread: bool,
}

impl Missing {
    fn key(&self) -> &str {
        self.topic.as_ref().unwrap_or(&self.chat)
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

    /// Sends a chat's row to the page as it is now.
    pub(super) async fn tell_row(&self, chat_id: &str) {
        let Ok(chats) = self.chats().await else {
            return;
        };
        let Some(chat) = chats.iter().find(|chat| chat.id == chat_id) else {
            return;
        };
        let preview = {
            let mut inner = self.inner.lock().expect("discord account lock");
            if inner.closed {
                return;
            }
            convert_preview(&self.id, chat, &mut inner)
        };
        self.push_event(LiveEvent::Preview { preview });
    }

    /// The first rows whose line nobody knows.
    async fn missing_lines(&self, client: &Client) -> Vec<Missing> {
        let chats = client.chats().await.unwrap_or_default();
        let missing: Vec<Missing> = {
            let inner = self.inner.lock().expect("discord account lock");
            chats
                .iter()
                .take(FIRST_ROWS)
                .filter(|chat| inner.last_line(chat).is_none())
                .filter_map(|chat| {
                    let topic = newest_topic(chat);
                    let end = line_end(chat, topic.map(|topic| topic.id.as_str()));
                    let read = topic.map_or(&chat.last_read_message_id, |topic| {
                        &topic.last_read_message_id
                    });
                    let some = end > 0 && (topic.is_some() || chat.topics.is_empty());
                    some.then(|| Missing {
                        chat: chat.id.clone(),
                        topic: topic.map(|topic| topic.id.clone()),
                        end,
                        read: read.as_deref().map(|id| number_of(Some(id))),
                        unread: topic.map_or(chat.unread, |topic| topic.unread),
                    })
                })
                .collect()
        };
        let mut readable = Vec::new();
        for row in missing {
            let may = match &row.topic {
                Some(topic) => client.may_look_back(&row.chat, topic).await,
                None => true,
            };
            if may {
                readable.push(row);
            }
        }
        readable
    }

    /// Looks up what the first rows of the list say, where nobody knows it.
    pub(super) async fn find_lines(&self) {
        // The counts read the same histories: one thing at a time.
        for _ in 0..120 {
            let counting = {
                let inner = self.inner.lock().expect("discord account lock");
                !inner.counting.is_empty() && !inner.closed
            };
            if !counting {
                break;
            }
            tokio::time::sleep(Duration::from_millis(500)).await;
        }
        let Ok(client) = self.client().map(Arc::clone) else {
            return;
        };
        let mut found = false;
        for row in self.missing_lines(&client).await {
            tokio::time::sleep(paced(LINE_SPACING)).await;
            {
                let mut inner = self.inner.lock().expect("discord account lock");
                // Opened, or written in, meanwhile.
                if inner.last_messages.contains_key(row.key()) {
                    continue;
                }
                if inner.closed || inner.lines_left == 0 {
                    break;
                }
                inner.lines_left -= 1;
            }
            if self.client().is_err() {
                break;
            }
            let target = match &row.topic {
                Some(topic) => format!("{}~t{topic}", row.chat),
                None => row.chat.clone(),
            };
            let (page, refused) = match client.history(&target, None, HISTORY_LIMIT).await {
                Ok(page) => (page.messages, false),
                Err(crate::Error::Api {
                    code: Some(code), ..
                }) if CLOSED.contains(&code) => (Vec::new(), true),
                Err(_) => {
                    self.inner.lock().expect("discord account lock").lines_left = 0;
                    break;
                }
            };
            {
                let mut inner = self.inner.lock().expect("discord account lock");
                let thread = row.topic.as_deref();
                let thread = thread.map(|topic| format!("t{}", inner.topic_num(topic)));
                inner.take_newest(row.key(), thread, &page, row.end);
                let known = inner.unread.get(row.key());
                if row.unread && !page.is_empty() && known.is_none_or(|known| known.count == 0) {
                    let full = page.len() >= usize::from(HISTORY_LIMIT);
                    let counted = UnreadCount::of(&page, full, row.read, row.end, &inner.me);
                    inner.unread.insert(row.key().to_owned(), counted);
                }
                if refused {
                    inner.lines_left = 0;
                }
            }
            found = true;
            self.tell_row(&row.chat).await;
        }
        if found {
            if let Ok(chats) = self.chats().await {
                self.keep_lines(&chats).await;
            }
            self.keep_unread().await;
        }
    }
}
