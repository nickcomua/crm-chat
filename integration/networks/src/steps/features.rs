//! What B sees (through `Peer`), and the feature checks on A: pins,
//! search, polls, scheduling, stickers, auto-delete, links.

use anyhow::{anyhow, bail, ensure, Result};
use crm_chat_core::{Activity, LinkTarget, LiveEvent, Message, Presence, Receipt, Schedule};
use crm_chat_network::peer::{Conversation, Peer};

use super::checks::{has_entity, Style};
use super::Args;
use crate::sentence::{ChatRef, Kind, MsgRef, Named, Side};
use crate::world::{unix_now, World, CONNECT};
use crate::{check, eventually, holds};

#[derive(Debug, Clone, Copy)]
pub enum BGot {
    Plain,
    InChat,
    Reply,
    Comment,
    Forwarded,
    Silent,
}

/// The message with the scenario's `text` among B's, from A.
fn from_a<'a>(w: &World, messages: &'a [Message], text: &str) -> Option<&'a Message> {
    messages
        .iter()
        .rev()
        .find(|m| !m.outgoing && w.is(&m.text, text))
}

fn named(text: &str, chat: Option<ChatRef>) -> MsgRef {
    MsgRef {
        what: Named::Text(text.to_owned()),
        chat,
    }
}

pub async fn b_receives(w: &mut World, a: Args, how: BGot) -> Result<()> {
    let text = a.text(0).to_owned();
    let chat = match how {
        BGot::InChat => a.chat(1)?,
        _ => w.chat_of(&named(&text, None)),
    };
    if let BGot::Comment = how {
        return b_comment(w, &a).await;
    }
    eventually!(a.bound(), {
        let messages = w.b_messages(&chat).await?;
        let found =
            from_a(w, &messages, &text).ok_or_else(|| anyhow!("B has no {text:?} in {chat}"))?;
        match how {
            BGot::Reply => {
                let reply = found
                    .reply
                    .as_ref()
                    .ok_or_else(|| anyhow!("it replies to nothing"))?;
                ensure!(
                    w.is(&reply.text, a.text(1)),
                    "it replies to {:?}",
                    reply.text
                );
            }
            BGot::Forwarded => ensure!(found.forward.is_some(), "it is not marked forwarded"),
            BGot::Silent if !found.silent => {
                // A muted chat makes no notification, so no silence to read
                // on Telegram: say which it is.
                let id = w.b_chat(&chat).await?;
                let muted = w
                    .b_other
                    .network
                    .chat_previews(&w.b_other.id)
                    .await?
                    .into_iter()
                    .find(|row| row.id == id)
                    .map(|row| row.muted);
                bail!("it came with sound (B's chat muted: {muted:?})");
            }
            _ => {}
        }
        Ok(())
    })
}

/// "B receives {text} as a comment on {text}": the post's comment thread at
/// B.
async fn b_comment(w: &World, a: &Args) -> Result<()> {
    let post = named(a.text(1), None);
    let chat = w.chat_of(&post);
    let network = w.b_other.network.clone();
    let comments = network
        .comments()
        .ok_or_else(|| anyhow!("the network has no comments"))?;
    eventually!(a.bound(), {
        let chat_id = w.b_chat(&chat).await?;
        let messages = network.messages(&w.b_other.id, &chat_id, None).await?;
        let post_at_b = messages
            .iter()
            .rev()
            .find(|m| w.is(&m.text, a.text(1)))
            .ok_or_else(|| anyhow!("B has no post {:?}", a.text(1)))?;
        let thread = comments
            .comment_thread(&w.b_other.id, &chat_id, &post_at_b.id)
            .await?;
        let replies = network
            .messages(&w.b_other.id, &thread.chat_id, None)
            .await?;
        ensure!(
            from_a(w, &replies, a.text(0)).is_some(),
            "B has no comment {:?}",
            a.text(0)
        );
        Ok(())
    })
}

pub async fn b_has_once(w: &mut World, a: Args) -> Result<()> {
    let text = a.text(0).to_owned();
    let chat = w.chat_of(&named(&text, None));
    holds!(a.bound(), {
        let messages = w.b_messages(&chat).await?;
        let count = messages.iter().filter(|m| w.is(&m.text, &text)).count();
        ensure!(count == 1, "B has {text:?} {count} times");
        Ok(())
    })
}

pub async fn b_one_document(w: &mut World, a: Args) -> Result<()> {
    let since = w.started;
    holds!(a.bound(), {
        let messages = w.b_messages(&ChatRef::Direct).await?;
        let count = messages
            .iter()
            .filter(|m| !m.outgoing && m.date >= since && w.is_kind(m, Kind::Document))
            .count();
        ensure!(count <= 1, "B has {count} documents from A");
        Ok(())
    })
}

pub async fn b_has_not(w: &mut World, a: Args) -> Result<()> {
    let text = a.text(0).to_owned();
    let chat = w.chat_of(&named(&text, None));
    if w.b_offline && w.b_messages(&chat).await.is_err() {
        // A real network's B, offline, has its session closed: nothing
        // reaches it, and what it has shows once it comes back.
        return Ok(());
    }
    holds!(a.bound(), {
        let messages = w.b_messages(&chat).await?;
        ensure!(
            !messages.iter().any(|m| w.is(&m.text, &text)),
            "B has {text:?}"
        );
        Ok(())
    })
}

#[derive(Debug, Clone, Copy)]
pub enum BMedia {
    Kind,
    Seconds,
    Pack,
    Bytes,
}

pub async fn b_receives_media(w: &mut World, a: Args, how: BMedia) -> Result<()> {
    let kind = a.kind(0)?;
    let since = w.started;
    let pack = match how {
        BMedia::Pack => {
            let stickers = w
                .b_other
                .network
                .stickers()
                .ok_or_else(|| anyhow!("the network has no stickers"))?;
            Some(
                stickers
                    .sticker_pack_named(&w.b_other.id, &w.alias(a.text(1)))
                    .await?,
            )
        }
        _ => None,
    };
    // Compared anew until it matches: until A's file arrives, the last one may
    // be the scenario's before (on Instagram a GIF comes as a video).
    eventually!(a.bound(), {
        let messages = w.b_messages(&ChatRef::Direct).await?;
        let fresh: Vec<Message> = messages
            .into_iter()
            .filter(|m| !m.outgoing && m.date >= since && w.is_kind(m, kind))
            .collect();
        let found = match how {
            BMedia::Seconds => {
                let want = a.n(1)? as i32;
                fresh.iter().rev().find(|m| {
                    m.media
                        .as_ref()
                        .is_some_and(|x| (x.duration - want).abs() <= 1)
                })
            }
            BMedia::Pack => {
                let pack = pack.as_ref().expect("looked up");
                fresh.iter().rev().find(|m| {
                    m.media
                        .as_ref()
                        .and_then(|x| x.set_id.as_deref())
                        .is_some_and(|set| set == pack.id)
                })
            }
            _ => fresh.last(),
        };
        let found = found.cloned().ok_or_else(|| {
            anyhow!(
                "B has no fitting {kind:?} from A ({} of the kind)",
                fresh.len()
            )
        })?;
        if let BMedia::Bytes = how {
            b_has_the_bytes(w, kind, found).await?;
        }
        Ok(())
    })
}

/// Whether B's copy of a file is what A sent.
pub(super) async fn b_has_the_bytes(w: &World, kind: Kind, found: Message) -> Result<()> {
    let sent = w
        .sent_bytes
        .get(&(Side::A, kind))
        .ok_or_else(|| anyhow!("A sent no {kind:?} in this scenario"))?;
    let media = found.media.ok_or_else(|| anyhow!("no file"))?;
    if kind == Kind::Music {
        music_as_sent(&w.run.network, &media)?;
    }
    let path = crate::world::within(CONNECT * 5, "B's download", async {
        Ok(w.b_other
            .network
            .file_path(&w.b_other.id, media.file_id)
            .await?)
    })
    .await?;
    let bytes = tokio::fs::read(&path).await?;
    crate::files::same_file(w.b_other.network.as_ref(), media.kind, &bytes, sent)
        .map_err(|error| anyhow!("B's download: {error}"))?;
    Ok(())
}

/// A music message's own fields, where the network has them: Telegram's
/// title, artist, length and cover, WhatsApp's length.
fn music_as_sent(network: &str, media: &crm_chat_core::Media) -> Result<()> {
    let (title, artist, seconds) = super::a::SONG;
    if network == "telegram" {
        let name = format!("{artist} – {title}");
        ensure!(media.name == name, "B's song is called {:?}", media.name);
        ensure!(
            media.thumb_file_id.is_some() || media.mini.is_some(),
            "B's song has no cover"
        );
    }
    if network == "telegram" || network == "whatsapp" {
        ensure!(
            media.duration == seconds,
            "B's song lasts {} s",
            media.duration
        );
    }
    Ok(())
}

pub(super) async fn b_poll(w: &World, question: &str) -> Result<crm_chat_core::Poll> {
    let chat = w.chat_of(&named(question, None));
    let messages = w.b_messages(&chat).await?;
    messages
        .iter()
        .rev()
        .filter_map(|m| m.poll.clone())
        .find(|p| w.is(&p.question, question))
        .ok_or_else(|| anyhow!("B has no poll {question:?}"))
}

pub async fn b_receives_poll(w: &mut World, a: Args) -> Result<()> {
    let options = super::a::options(a.text(1));
    eventually!(a.bound(), {
        let poll = b_poll(w, a.text(0)).await?;
        let have: Vec<&str> = poll.options.iter().map(|o| o.text.as_str()).collect();
        ensure!(have == options, "the poll's options are {have:?}");
        Ok(())
    })
}

pub async fn b_sees_edited(w: &mut World, a: Args) -> Result<()> {
    let message = a.msg(0)?;
    // A network that keeps no earlier texts (Discord) has only the new one:
    // the message is found by it, marked edited.
    let edited = MsgRef {
        what: Named::Text(a.text(1).to_owned()),
        chat: message.chat.clone(),
    };
    eventually!(a.bound(), {
        let found = match w.b_find(&message).await {
            Ok(found) => found,
            Err(error) => match w.b_find(&edited).await {
                Ok(found) if found.edited => found,
                _ => return Err(error),
            },
        };
        ensure!(w.is(&found.text, a.text(1)), "B sees {:?}", found.text);
        Ok(())
    })
}

pub async fn b_no_longer_has(w: &mut World, a: Args) -> Result<()> {
    let message = a.msg(0)?;
    holds!(a.bound(), {
        match w.b_find(&message).await {
            Ok(found) if !found.deleted => bail!("B still has {:?}", found.text),
            _ => Ok(()),
        }
    })
}

pub async fn b_sees_bold(w: &mut World, a: Args) -> Result<()> {
    let message = a.msg(1)?;
    eventually!(a.bound(), {
        let found = w.b_find(&message).await?;
        ensure!(
            has_entity(&found, Style::Bold, a.text(0)),
            "B sees no bold {:?}: {:?}",
            a.text(0),
            found.entities
        );
        Ok(())
    })
}

pub async fn b_sees_reaction(w: &mut World, a: Args, present: bool) -> Result<()> {
    let (emoji, message) = if present {
        (Some(a.text(0).to_owned()), a.msg(1)?)
    } else {
        (None, a.msg(0)?)
    };
    check!(!present, a.bound(), {
        let found = w.b_find(&message).await?;
        // At B, A's reaction is one B did not choose.
        let from_a = found
            .reactions
            .iter()
            .filter(|r| r.count > i32::from(r.chosen))
            .filter(|r| {
                emoji
                    .as_ref()
                    .is_none_or(|e| super::checks::same_emoji(&r.emoji, e))
            })
            .count();
        ensure!((from_a > 0) == present, "B sees {:?}", found.reactions);
        Ok(())
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BMark {
    Read,
    Played,
    Opened,
    Pinned,
}

/// B's side hears the network: only then does a mark it has not got say that
/// none was sent.
async fn b_hears(w: &World) -> Result<()> {
    let b = &w.b_other;
    eventually!(CONNECT, {
        let state = b.network.connection(&b.id).await?;
        ensure!(
            state == crm_chat_core::Connection::Ready,
            "B's connection is {state:?}"
        );
        Ok(())
    })
}

pub async fn b_sees_mark(w: &mut World, a: Args, mark: BMark, positive: bool) -> Result<()> {
    let message = a.msg(0)?;
    if !positive {
        b_hears(w).await?;
    }
    check!(!positive, a.bound(), {
        let mut seen = String::new();
        let holds = match mark {
            BMark::Read => {
                let conversation = w.b_conversation(&w.chat_of(&message))?;
                let view = w.b.view(&conversation).await?;
                let found = w.b_find(&message).await?;
                let newest_own = view.messages.iter().rev().find(|m| m.outgoing);
                let not = |holds: bool| if holds { "" } else { "not " };
                seen = format!(
                    " (B's row is {}about it and says {:?}; it is {}B's newest)",
                    not(super::checks::row_is_about(&view.preview, &found)),
                    view.preview.receipt,
                    not(newest_own.is_some_and(|m| m.id == found.id)),
                );
                (!view.preview.read_outbox.is_empty()
                    && super::checks::read_up_to(&found, &view.preview.read_outbox))
                    || (newest_own.is_some_and(|m| m.id == found.id)
                        && super::checks::row_is_about(&view.preview, &found)
                        && view.preview.receipt == Receipt::Read)
            }
            BMark::Played => w.b_find(&message).await?.media.is_some_and(|m| m.listened),
            BMark::Opened => match w.b_find(&message).await {
                Ok(found) => {
                    found.media.is_some_and(|m| m.listened || m.destroyed) || found.deleted
                }
                // A view-once message goes once opened.
                Err(_) => true,
            },
            BMark::Pinned => {
                let found = w.b_find(&message).await?;
                match w.b_other.network.message_pins() {
                    Some(pins) => {
                        let chat = w.b_chat(&w.chat_of(&message)).await?;
                        pins.pinned_message(&w.b_other.id, &chat)
                            .await?
                            .is_some_and(|m| w.is(&m.text, &found.text) || m.id == found.id)
                            || found.pinned
                    }
                    None => found.pinned,
                }
            }
        };
        ensure!(
            holds == positive,
            "B sees it {}{mark:?}{seen}",
            if holds { "" } else { "not " }
        );
        Ok(())
    })?;
    if positive {
        return Ok(());
    }
    b_hears(w).await
}

pub async fn b_sees_vote(w: &mut World, a: Args) -> Result<()> {
    let option = a.text(0).to_owned();
    eventually!(a.bound(), {
        let poll = b_poll(w, a.text(1)).await?;
        let choice = poll
            .options
            .iter()
            .find(|o| o.text == option)
            .ok_or_else(|| anyhow!("the poll has no option {option:?}"))?;
        ensure!(
            choice.voters > i32::from(choice.chosen),
            "B sees no vote of A's for {option:?}"
        );
        Ok(())
    })
}

pub async fn b_sees_poll_closed(w: &mut World, a: Args) -> Result<()> {
    eventually!(a.bound(), {
        ensure!(b_poll(w, a.text(0)).await?.closed, "B sees the poll open");
        Ok(())
    })
}

pub async fn b_sees_activity(
    w: &mut World,
    a: Args,
    activity: Option<Activity>,
    positive: bool,
) -> Result<()> {
    let since = w.action_at;
    match (activity, positive) {
        (Some(want), true) => eventually!(a.bound(), {
            let view = w.b.view(&Conversation::Direct).await?;
            ensure!(view.activity == Some(want), "B sees {:?}", view.activity);
            Ok(())
        }),
        (Some(gone), false) => holds!(a.bound(), {
            let view = w.b.view(&Conversation::Direct).await?;
            ensure!(view.activity != Some(gone), "B still sees A {gone:?}");
            Ok(())
        }),
        (None, _) => {
            let chat = w.b_chat(&ChatRef::Direct).await?;
            holds!(a.bound(), {
                let any = w
                    .b_events(since)
                    .into_iter()
                    .find(|e| matches!(e, LiveEvent::Activity(x) if x.chat_id == chat));
                ensure!(any.is_none(), "B saw {any:?}");
                Ok(())
            })
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub enum Online {
    Online,
    Offline,
    NotOnline,
}

/// How B's app shows A. Only that is read: a whole [`Peer::view`] asks the
/// network for the chat's messages, and this is looked at twice a second.
pub async fn b_presence(w: &World) -> Result<Option<Presence>> {
    let other = &w.b_other;
    match other.network.online_status() {
        Some(status) => {
            let chat = w.b_chat(&ChatRef::Direct).await?;
            Ok(Some(status.presence(&other.id, &chat).await?))
        }
        None => Ok(w.b.view(&Conversation::Direct).await?.presence),
    }
}

pub async fn b_sees_presence(w: &mut World, a: Args, want: Online) -> Result<()> {
    let negative = matches!(want, Online::NotOnline);
    check!(negative, a.bound(), {
        let seen = b_presence(w).await?;
        let online = seen == Some(Presence::Online);
        match want {
            Online::Online => ensure!(online, "B sees A {seen:?}"),
            Online::Offline => ensure!(seen.is_some() && !online, "B sees A {seen:?}"),
            Online::NotOnline => ensure!(!online, "B sees A online"),
        }
        Ok(())
    })
}

pub async fn b_sees_auto_delete(w: &mut World, a: Args, on: bool) -> Result<()> {
    let want = if on { a.n(0)? as i32 } else { 0 };
    check!(!on, a.bound(), {
        let view = w.b.view(&Conversation::Direct).await?;
        ensure!(
            view.preview.auto_delete == want,
            "B's chat deletes after {} s",
            view.preview.auto_delete
        );
        Ok(())
    })
}

/// How long B may take to read what it got, where the timer waits for that.
const READ_LATE: i32 = 60;

/// When B's copy of a message goes: the timer it was sent with. Signal counts
/// it from when B reads the message.
pub async fn b_copy_goes(w: &mut World, a: Args, on: bool) -> Result<()> {
    let from_reading = w.run.network == "signal";
    let message = a.msg(0)?;
    let late = if from_reading { READ_LATE } else { 0 };
    let want = if on { Some(a.n(1)? as i32) } else { None };
    eventually!(a.bound(), {
        if from_reading {
            // Each time: one without a text may come after the first reading.
            w.b.read(&Conversation::Direct).await?;
        }
        let found = w.b_find(&message).await?;
        let after = found.expires.map(|at| at - found.date);
        let right = match (after, want) {
            (Some(after), Some(want)) => (want..=want + late).contains(&after),
            (after, want) => after == want,
        };
        ensure!(right, "B's copy goes after {after:?} s");
        Ok(())
    })
}

pub async fn pinned_message(w: &mut World, a: Args, present: bool) -> Result<()> {
    let chat = a.chat(0)?;
    let pins =
        w.a.message_pins()
            .ok_or_else(|| anyhow!("the network has no pinMessages"))?;
    check!(!present, a.bound(), {
        let id = w.a_chat(&chat).await?;
        let pinned = pins.pinned_message(&w.aid, &id).await?;
        if present {
            let pinned = pinned.ok_or_else(|| anyhow!("{chat} has no pinned message"))?;
            ensure!(
                w.is(&pinned.text, a.text(1)),
                "{chat} pins {:?}",
                pinned.text
            );
        } else {
            ensure!(pinned.is_none(), "{chat} pins {:?}", pinned.map(|m| m.text));
        }
        Ok(())
    })
}

/// This scenario's search results (others' texts are older runs').
fn found(w: &World) -> Result<Vec<(String, Message)>> {
    Ok(w.found
        .clone()
        .ok_or_else(|| anyhow!("A searched nothing"))?
        .into_iter()
        .filter(|(_, m)| w.nonce.strip(&m.text).is_some())
        .collect())
}

pub async fn search_count(w: &mut World, a: Args) -> Result<()> {
    let n = a.n(0)? as usize;
    let got = found(w)?;
    ensure!(
        got.len() == n,
        "the search finds {} messages of this scenario",
        got.len()
    );
    Ok(())
}

pub async fn search_finds(w: &mut World, a: Args) -> Result<()> {
    let chat = w.a_chat(&a.chat(1)?).await?;
    ensure!(
        found(w)?
            .iter()
            .any(|(c, m)| *c == chat && w.is(&m.text, a.text(0))),
        "the search does not find {:?} in {chat}",
        a.text(0)
    );
    Ok(())
}

pub async fn search_newest(w: &mut World, a: Args) -> Result<()> {
    let got = found(w)?;
    let newest = got
        .iter()
        .max_by_key(|(_, m)| m.date)
        .ok_or_else(|| anyhow!("the search finds nothing"))?;
    let first = got.first().expect("not empty");
    ensure!(
        w.is(&first.1.text, a.text(0)) && w.is(&newest.1.text, a.text(0)),
        "the first found is {:?}",
        first.1.text
    );
    Ok(())
}

async fn poll(w: &World, question: &str) -> Result<crm_chat_core::Poll> {
    let (_, message) = super::a::find_poll(w, question).await?;
    message.poll.ok_or_else(|| anyhow!("not a poll"))
}

/// The scenarios count people. A network that counts the answers of a
/// multiple-answer poll (`Polls::counts_answers`) shows other numbers for the
/// same votes: the most chosen answer's count stands for the people then (in
/// a scenario they all chose it).
fn people_of(w: &World, poll: &crm_chat_core::Poll) -> Option<i32> {
    let counts = w.a.polls().is_some_and(|polls| polls.counts_answers());
    (counts && poll.multiple).then(|| poll.options.iter().map(|o| o.voters).max().unwrap_or(0))
}

pub async fn poll_votes(w: &mut World, a: Args) -> Result<()> {
    let n = a.n(1)? as i32;
    eventually!(a.bound(), {
        let poll = poll(w, a.text(0)).await?;
        let votes = people_of(w, &poll).unwrap_or(poll.total);
        ensure!(votes == n, "the poll shows {votes} votes");
        Ok(())
    })
}

pub async fn poll_share(w: &mut World, a: Args) -> Result<()> {
    let n = a.n(2)? as i32;
    eventually!(a.bound(), {
        let poll = poll(w, a.text(0)).await?;
        let option = poll
            .options
            .iter()
            .find(|o| o.text == a.text(1))
            .ok_or_else(|| anyhow!("no option {:?}", a.text(1)))?;
        let share = match people_of(w, &poll) {
            Some(people) => {
                ensure!(
                    option.percent == option.voters * 100 / poll.total.max(1),
                    "{:?} is at {}% with {} of {} answers",
                    a.text(1),
                    option.percent,
                    option.voters,
                    poll.total
                );
                option.voters * 100 / people.max(1)
            }
            None => option.percent,
        };
        ensure!(share == n, "{:?} is at {share}%", a.text(1));
        Ok(())
    })
}

pub async fn poll_no_vote(w: &mut World, a: Args) -> Result<()> {
    holds!(a.bound(), {
        let poll = poll(w, a.text(0)).await?;
        ensure!(
            !poll.options.iter().any(|o| o.chosen),
            "A has a vote in the poll"
        );
        Ok(())
    })
}

pub async fn poll_closed(w: &mut World, a: Args) -> Result<()> {
    eventually!(a.bound(), {
        ensure!(poll(w, a.text(0)).await?.closed, "the poll is open");
        Ok(())
    })
}

pub async fn quiz_marks(w: &mut World, a: Args) -> Result<()> {
    eventually!(a.bound(), {
        let poll = poll(w, a.text(0)).await?;
        let index = |text: &str| poll.options.iter().position(|o| o.text == text);
        let wrong = index(a.text(1)).ok_or_else(|| anyhow!("no option {:?}", a.text(1)))?;
        let right = index(a.text(2)).ok_or_else(|| anyhow!("no option {:?}", a.text(2)))?;
        ensure!(
            poll.options[wrong].chosen,
            "A's answer {:?} is not marked",
            a.text(1)
        );
        ensure!(
            poll.correct.contains(&(right as i32)) && !poll.correct.contains(&(wrong as i32)),
            "the quiz marks {:?} right",
            poll.correct
        );
        Ok(())
    })
}

pub async fn quiz_explanation(w: &mut World, a: Args) -> Result<()> {
    eventually!(a.bound(), {
        let poll = poll(w, a.text(0)).await?;
        ensure!(
            poll.explanation.contains(a.text(1)),
            "the explanation is {:?}",
            poll.explanation
        );
        Ok(())
    })
}

pub async fn cannot_retract(w: &mut World, a: Args) -> Result<()> {
    let polls =
        w.a.polls()
            .ok_or_else(|| anyhow!("the network has no polls"))?;
    let (chat, message) = super::a::find_poll(w, a.text(0)).await?;
    let refused = polls.vote(&w.aid, &chat, &message.id, &[]).await.is_err();
    let still = poll(w, a.text(0)).await?.options.iter().any(|o| o.chosen);
    ensure!(refused || still, "A took back its vote in a quiz");
    Ok(())
}

pub async fn scheduled_at(w: &mut World, a: Args, when_online: bool) -> Result<()> {
    eventually!(a.bound(), {
        let (_, message) = super::a::find_scheduled(w, a.text(0)).await?;
        match (message.scheduled, when_online) {
            (Some(Schedule::WhenOnline), true) => Ok(()),
            (Some(Schedule::At { date }), false) => {
                let now = unix_now();
                let (from, to) = (a.n(2)? as i32 * 60, a.n(3)? as i32 * 60);
                ensure!(
                    date >= now + from - 60 && date <= now + to + 60,
                    "it is scheduled {} s from now",
                    date - now
                );
                Ok(())
            }
            (other, _) => bail!("it is scheduled {other:?}"),
        }
    })
}

pub async fn scheduled_count(w: &mut World, a: Args) -> Result<()> {
    let n = a.n(1)? as usize;
    let scheduling =
        w.a.scheduling()
            .ok_or_else(|| anyhow!("the network has no scheduling"))?;
    let chat = a.chat(0)?;
    check!(n == 0, a.bound(), {
        let id = w.a_chat(&chat).await?;
        let list = scheduling.scheduled_messages(&w.aid, &id).await?;
        let mine = list
            .iter()
            .filter(|m| w.nonce.strip(&m.text).is_some())
            .count();
        ensure!(
            mine == n,
            "{chat} has {mine} scheduled messages of this scenario"
        );
        Ok(())
    })
}

pub async fn sticker_packs(w: &mut World, a: Args, present: bool) -> Result<()> {
    let stickers =
        w.a.stickers()
            .ok_or_else(|| anyhow!("the network has no stickers"))?;
    let name = w.alias(a.text(0));
    check!(!present, a.bound(), {
        let packs = stickers.sticker_packs(&w.aid).await?;
        let has = packs
            .iter()
            .any(|p| (p.title == name || p.name == name) && p.installed);
        ensure!(
            has == present,
            "A's packs {}include {name:?}",
            if has { "" } else { "do not " }
        );
        Ok(())
    })
}

pub async fn auto_delete(w: &mut World, a: Args, on: bool) -> Result<()> {
    let chat = a.chat(0)?;
    let want = if on { a.n(1)? as i32 } else { 0 };
    check!(!on, a.bound(), {
        let row = w.row(&chat).await?;
        ensure!(
            row.auto_delete == want,
            "{chat} deletes after {} s",
            row.auto_delete
        );
        Ok(())
    })
}

fn link(w: &World) -> Result<&LinkTarget> {
    match &w.link {
        Some(Ok(target)) => Ok(target),
        Some(Err(error)) => bail!("the link did not open: {error}"),
        None => bail!("A opened no link"),
    }
}

pub async fn sees_channel(w: &mut World, a: Args) -> Result<()> {
    let title = w.alias(a.text(0));
    let LinkTarget::Chat { chat, membership } = link(w)?.clone() else {
        bail!("the link opened {:?}, not a channel", link(w)?);
    };
    ensure!(chat.title == title, "the link opened {:?}", chat.title);
    ensure!(!membership.member, "A is already in {title:?}");
    let posts = w.a.messages(&w.aid, &chat.id, None).await?;
    ensure!(!posts.is_empty(), "A sees no posts of {title:?}");
    Ok(())
}

pub async fn sees_newest_post(w: &mut World, a: Args) -> Result<()> {
    let title = w.alias(a.text(0));
    let LinkTarget::Message {
        chat, message_id, ..
    } = link(w)?.clone()
    else {
        bail!("the link opened {:?}, not a post", link(w)?);
    };
    ensure!(chat.title == title, "the link opened {:?}", chat.title);
    let posts = w.a.messages(&w.aid, &chat.id, None).await?;
    let newest = posts.last().ok_or_else(|| anyhow!("no posts"))?;
    ensure!(
        newest.id == message_id,
        "the link names {message_id}, the newest is {}",
        newest.id
    );
    Ok(())
}

pub async fn invite_title(w: &mut World, a: Args) -> Result<()> {
    let title = w.alias(a.text(0));
    let LinkTarget::Invite { invite, .. } = link(w)?.clone() else {
        bail!("the link opened {:?}, not an invite", link(w)?);
    };
    ensure!(invite.title == title, "the invite is to {:?}", invite.title);
    ensure!(invite.members > 0, "the invite shows no member count");
    Ok(())
}

pub async fn invite_broken(w: &mut World, _: Args) -> Result<()> {
    match &w.link {
        Some(Err(_)) | Some(Ok(LinkTarget::Notice { .. })) => Ok(()),
        Some(Ok(other)) => bail!("the broken link opened {other:?}"),
        None => bail!("A opened no link"),
    }
}

pub async fn cannot_write(w: &mut World, a: Args) -> Result<()> {
    let chat = super::a::channel_id(w, a.text(0)).await?;
    if let Some(rules) = w.a.write_rules() {
        return eventually!(a.bound(), {
            let rule = rules.write_rule(&w.aid, &chat).await?;
            ensure!(rule.closed.is_some(), "A may write: {rule:?}");
            Ok(())
        });
    }
    // A network that does not tell: a channel A does not own is read-only,
    // and A is not its owner in the test setup.
    let joining =
        w.a.joining()
            .ok_or_else(|| anyhow!("the network has no join"))?;
    let membership = joining.membership(&w.aid, &chat).await?;
    let kind = match link(w) {
        Ok(LinkTarget::Chat { chat, .. } | LinkTarget::Message { chat, .. }) => Some(chat.kind),
        _ => w.row_of(&chat).await.ok().map(|r| r.kind),
    };
    ensure!(
        kind == Some(crm_chat_core::ChatKind::Channel) || !membership.member,
        "A can write in {:?} ({kind:?}, {membership:?})",
        a.text(0)
    );
    Ok(())
}

/// `{chat} tells that B {text}`: a service line with those words is among
/// the chat's newest messages.
pub async fn tells(w: &mut World, a: Args, own: bool) -> Result<()> {
    let chat = w.a_chat(&a.chat(0)?).await?;
    let actor = if own { "You" } else { w.b_name() };
    let line = format!("{actor} {}", a.text(1));
    eventually!(a.bound(), {
        let history = w.history(&chat).await?;
        let told: Vec<_> = history
            .iter()
            .filter(|message| message.service.is_some())
            .map(|message| message.text.as_str())
            .collect();
        ensure!(
            told.contains(&line.as_str()),
            "no line says {line:?}, only {told:?}"
        );
        Ok(())
    })
}
