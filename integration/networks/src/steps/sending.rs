//! How things are sent (`scenarios/sending.feature`): a picture as a file,
//! covered or for a moment only, a link's card, effects, dice; and what is
//! done with them after: replaced, read, pinned, found, voted for.

use anyhow::{anyhow, bail, ensure, Result};
use crm_chat_core::{
    Block, ForwardHow, LinkCard, MediaKind, Message, NewPoll, SearchQuery, SendOptions, SharedKind,
};
use crm_chat_network::peer::Peer as _;

use super::Args;
use crate::sentence::{ChatRef, Kind, MsgRef, Side};
use crate::world::{unix_now, World, CONNECT};
use crate::{eventually, holds};

/// How A sends the sample photo.
#[derive(Debug, Clone, Copy)]
pub enum How {
    AsFile,
    Covered,
    Seconds,
}

/// What B sees of it.
#[derive(Debug, Clone, Copy)]
pub enum Got {
    File,
    Covered,
    Once,
    Seconds,
}

pub async fn a_sends(w: &mut World, a: Args, how: How) -> Result<()> {
    let chat = w.a_chat(&a.chat(0)?).await?;
    let kind = match how {
        How::AsFile => Kind::Document,
        _ => Kind::Photo,
    };
    let (name, bytes) = w.sample(Kind::Photo, None);
    let mut upload =
        super::a::upload(w.a.as_ref(), &w.aid, kind, name, &bytes, String::new(), 0).await?;
    match how {
        How::AsFile => {}
        How::Covered => upload.spoiler = true,
        How::Seconds => upload.self_destruct = Some(i32::try_from(a.n(1)?)?),
    }
    w.sent_bytes.insert((Side::A, kind), bytes);
    crate::world::within(CONNECT * 5, "sending the photo", async {
        Ok(w.a.send_media(&w.aid, &chat, upload).await?)
    })
    .await?;
    Ok(())
}

/// The newest picture or file B got from A in this scenario.
async fn newest(w: &World) -> Result<Message> {
    w.b_messages(&ChatRef::Direct)
        .await?
        .into_iter()
        .rfind(|m| !m.outgoing && m.date >= w.started && m.media.is_some())
        .ok_or_else(|| anyhow!("B has no picture from A yet"))
}

pub async fn b_sees(w: &mut World, a: Args, got: Got) -> Result<()> {
    eventually!(a.bound(), {
        // B's account may be on linked devices alone, which get no picture.
        if let Got::Once = got {
            let told = w.b_messages(&ChatRef::Direct).await?;
            if told.iter().any(|m| {
                !m.outgoing
                    && m.date >= w.started
                    && m.text == crm_chat_network::vocabulary::VIEW_ONCE_ON_PHONE
            }) {
                return Ok(());
            }
        }
        let found = newest(w).await?;
        let media = found.media.clone().ok_or_else(|| anyhow!("no file"))?;
        let after = media.destruct.as_ref().map(|d| d.after);
        if let Got::File = got {
            // Discord shows any picture as one, however it was sent: that no
            // byte of it changed is what counts there.
            let shown = w.run.network == "discord" && media.kind == MediaKind::Photo;
            ensure!(
                shown || media.kind == MediaKind::Document,
                "it came as {:?}",
                media.kind
            );
            return super::features::b_has_the_bytes(w, Kind::Document, found).await;
        }
        ensure!(
            media.kind == MediaKind::Photo,
            "it came as {:?}",
            media.kind
        );
        match got {
            Got::File => {}
            Got::Covered => ensure!(media.spoiler, "it is not covered"),
            Got::Once => ensure!(
                media.secret && after.unwrap_or(0) == 0,
                "it is no view-once photo: secret {}, {after:?}",
                media.secret
            ),
            Got::Seconds => ensure!(
                media.secret && after == Some(i32::try_from(a.n(0)?)?),
                "its timer is {after:?}"
            ),
        }
        Ok(())
    })
}

/// What A leaves out of a forward, or adds.
#[derive(Debug, Clone, Copy)]
pub enum Forward {
    NoSender,
    NoCaption,
    Comment,
}

/// As the apps do it (`crates/share`): a comment is a message of its own,
/// ahead of what is forwarded.
pub async fn forwards(w: &mut World, a: Args, what: Forward) -> Result<()> {
    let forwards =
        w.a.forwards()
            .ok_or_else(|| anyhow!("the network has no forward"))?;
    let (from, found) = w.find_arrived(&a.msg(0)?).await?;
    let to = w.a_chat(&a.chat(1)?).await?;
    if let Forward::Comment = what {
        let comment = w.tag(a.text(2));
        w.a.send_message(&w.aid, &to, &comment, None, &SendOptions::default())
            .await?;
    }
    let how = ForwardHow {
        hide_sender: !matches!(what, Forward::Comment),
        hide_caption: matches!(what, Forward::NoCaption),
        silent: false,
    };
    forwards
        .forward_how(&w.aid, &from, &[found.id], &to, &how)
        .await?;
    Ok(())
}

/// The forward as B got it: no word of whose it was, and with `photo`
/// (which has no text to find it by) no caption either.
pub async fn b_got_forward(w: &mut World, a: Args, photo: bool) -> Result<()> {
    eventually!(a.bound(), {
        let found = if photo {
            let found = newest(w).await?;
            ensure!(
                found
                    .media
                    .as_ref()
                    .is_some_and(|m| m.kind == MediaKind::Photo && m.caption.is_empty()),
                "it has a caption, or is no photo"
            );
            found
        } else {
            w.b_messages(&ChatRef::Direct)
                .await?
                .into_iter()
                .rfind(|m| !m.outgoing && w.is(&m.text, a.text(0)))
                .ok_or_else(|| anyhow!("B has no {:?} from A", a.text(0)))?
        };
        ensure!(found.forward.is_none(), "it says it was forwarded");
        Ok(())
    })
}

/// What goes with a text.
#[derive(Debug, Clone, Copy)]
pub enum With {
    Card,
    NoCard,
    CardAbove,
    BigCard,
    SmallCard,
    Effect,
}

/// A card made as `choice` says, as the composer shows it first. A size is
/// only a choice where the card would be of the other one by itself.
async fn chosen_card(w: &World, chat: &str, text: &str, choice: LinkCard) -> Result<LinkCard> {
    let cards =
        w.a.link_cards()
            .ok_or_else(|| anyhow!("the network has no linkCard"))?;
    if let Some(large) = choice.large {
        let usual = cards
            .link_card(&w.aid, chat, text, &LinkCard::default())
            .await?;
        let usual = usual.ok_or_else(|| anyhow!("the link has no card"))?;
        ensure!(usual.resizable, "the link's card has one size alone");
        ensure!(usual.large != large, "it is of that size without a choice");
    }
    let card = cards
        .link_card(&w.aid, chat, text, &choice)
        .await?
        .ok_or_else(|| anyhow!("the link has no card"))?;
    ensure!(
        choice.large.is_none_or(|large| card.large == large),
        "the card asked for with {choice:?} is large: {}",
        card.large
    );
    Ok(choice)
}

pub async fn sends_with(w: &mut World, a: Args, with: With) -> Result<()> {
    let chat_ref = a.chat(1)?;
    let chat = w.a_chat(&chat_ref).await?;
    let mut options = SendOptions::default();
    match with {
        // The network's usual one.
        With::Card => {}
        With::NoCard => {
            options.link = Some(LinkCard {
                off: true,
                ..LinkCard::default()
            });
        }
        With::CardAbove => {
            let choice = LinkCard {
                above: true,
                ..LinkCard::default()
            };
            options.link = Some(chosen_card(w, &chat, a.text(0), choice).await?);
        }
        With::BigCard | With::SmallCard => {
            let choice = LinkCard {
                large: Some(matches!(with, With::BigCard)),
                ..LinkCard::default()
            };
            options.link = Some(chosen_card(w, &chat, a.text(0), choice).await?);
        }
        With::Effect => {
            let effects =
                w.a.effects()
                    .ok_or_else(|| anyhow!("the network has no messageEffects"))?
                    .message_effects(&w.aid)
                    .await?;
            let free = effects
                .iter()
                .find(|effect| !effect.premium)
                .ok_or_else(|| anyhow!("no effect is free, of {}", effects.len()))?;
            options.effect = Some(free.id.clone());
        }
    }
    let text = w.tag(a.text(0));
    w.a.send_message(&w.aid, &chat, &text, None, &options)
        .await?;
    w.sent_in.insert(a.text(0).to_owned(), chat_ref);
    Ok(())
}

pub async fn b_receives_with(w: &mut World, a: Args, with: With) -> Result<()> {
    let name = MsgRef::parse(&format!("{:?}", a.text(0)))?;
    let got = |found: Message| {
        let card = found.link_preview;
        match with {
            With::Card => ensure!(
                card.as_ref().is_some_and(|card| !card.title.is_empty()),
                "its card is {card:?}"
            ),
            With::NoCard => ensure!(card.is_none(), "it has a card"),
            With::CardAbove => ensure!(
                card.as_ref().is_some_and(|card| card.above_text),
                "its card is {card:?}"
            ),
            With::BigCard | With::SmallCard => ensure!(
                card.as_ref()
                    .is_some_and(|card| card.large == matches!(with, With::BigCard)),
                "its card is {card:?}"
            ),
            With::Effect => ensure!(
                found.extras.is_some_and(|extras| extras.effect.is_some()),
                "it has no effect"
            ),
        }
        Ok(())
    };
    // A card can come after its message: none must stay none.
    if let With::NoCard = with {
        holds!(a.bound(), { got(w.b_find(&name).await?) })
    } else {
        eventually!(a.bound(), { got(w.b_find(&name).await?) })
    }
}

/// Whether a block of an article, or one inside it, has words.
fn has_words(block: &Block) -> bool {
    match block {
        Block::Heading { text, .. } | Block::Paragraph { text } => !text.is_empty(),
        _ => false,
    }
}

pub async fn reads_page(w: &mut World, a: Args) -> Result<()> {
    let articles =
        w.a.articles()
            .ok_or_else(|| anyhow!("the network has no articles"))?;
    // A card can come after its message.
    let card = eventually!(a.bound(), {
        let (_, found) = w.find_arrived(&a.msg(0)?).await?;
        found
            .link_preview
            .filter(|card| card.article)
            .ok_or_else(|| anyhow!("its card has no page to read"))
    })?;
    let article = articles
        .article(&w.aid, &card.url)
        .await?
        .ok_or_else(|| anyhow!("the network has not that page"))?;
    ensure!(!article.cut, "the page came cut short");
    let words = article.blocks.iter().filter(|block| has_words(block));
    ensure!(
        words.count() > 1,
        "no text in its {} blocks",
        article.blocks.len()
    );
    Ok(())
}

pub async fn reaction_plays(w: &mut World, a: Args) -> Result<()> {
    let animation =
        w.a.effects()
            .ok_or_else(|| anyhow!("the network has no messageEffects"))?
            .reaction_animation(&w.aid, a.text(0))
            .await?
            .ok_or_else(|| anyhow!("the reaction has no animation"))?;
    let file = w.a.file(&w.aid, animation.file_id).await?;
    ensure!(!file.is_empty(), "its file is empty");
    Ok(())
}

/// Another picture than the sample.
pub async fn replaces(w: &mut World, a: Args) -> Result<()> {
    let edits =
        w.a.edits()
            .ok_or_else(|| anyhow!("the network has no edit"))?;
    let (chat, found) = w.find_arrived(&a.msg(0)?).await?;
    let before = newest(w).await?;
    w.found = Some(vec![(chat.clone(), before)]);
    let upload = super::a::upload(
        w.a.as_ref(),
        &w.aid,
        Kind::Photo,
        "other.jpg".into(),
        super::own_photos::PROFILE,
        String::new(),
        0,
    )
    .await?;
    edits
        .replace_media(&w.aid, &chat, &found.id, upload)
        .await?;
    Ok(())
}

/// The same message at B, with a picture of another size.
pub async fn b_sees_replaced(w: &mut World, a: Args) -> Result<()> {
    let before = w
        .found
        .as_ref()
        .and_then(|found| found.first())
        .map(|(_, message)| message.clone())
        .ok_or_else(|| anyhow!("A replaced nothing"))?;
    let size = |m: &Message| m.media.as_ref().map(|m| (m.width, m.height, m.size));
    eventually!(a.bound(), {
        let now = newest(w).await?;
        ensure!(now.id == before.id, "it came as another message");
        ensure!(size(&now) != size(&before), "B has the picture of before");
        Ok(())
    })
}

pub async fn a_sees_reader(w: &mut World, a: Args) -> Result<()> {
    let readers =
        w.a.readers()
            .ok_or_else(|| anyhow!("the network has no readBy"))?;
    let (chat, found) = w.find_arrived(&a.msg(0)?).await?;
    eventually!(a.bound(), {
        let read = readers.read_by(&w.aid, &chat, &found.id).await?;
        ensure!(
            read.refusal.is_empty(),
            "the network says: {}",
            read.refusal
        );
        ensure!(!read.people.is_empty(), "nobody yet");
        // By name: B, and in a group nobody who was not in it.
        let name = w.b_name();
        ensure!(
            name.is_empty() || read.people.iter().any(|one| one.who.name == name),
            "B is not among the {} who read it",
            read.people.len()
        );
        Ok(())
    })
}

pub async fn throws_die(w: &mut World, a: Args) -> Result<()> {
    let chat = w.a_chat(&a.chat(0)?).await?;
    w.a.send_message(&w.aid, &chat, "🎲", None, &SendOptions::default())
        .await?;
    Ok(())
}

pub async fn same_number(w: &mut World, a: Args) -> Result<()> {
    let number = |messages: Vec<Message>, mine: bool| {
        messages
            .into_iter()
            .rfind(|m| m.outgoing == mine && m.date >= w.started && m.sending.is_none())
            .and_then(|m| m.extras)
            .and_then(|extras| extras.dice)
            .map(|dice| dice.value)
            .filter(|value| *value > 0)
            .ok_or_else(|| anyhow!("no number yet"))
    };
    eventually!(a.bound(), {
        let chat = w.a_chat(&ChatRef::Direct).await?;
        let here = number(w.history(&chat).await?, true)?;
        let there = number(w.b_messages(&ChatRef::Direct).await?, false)?;
        ensure!(here == there, "A sees {here}, B {there}");
        Ok(())
    })
}

fn pins(w: &World) -> Result<&dyn crm_chat_network::MessagePins> {
    w.a.message_pins()
        .ok_or_else(|| anyhow!("the network has no pinMessages"))
}

pub async fn unpins_all(w: &mut World, a: Args) -> Result<()> {
    let chat = w.a_chat(&a.chat(0)?).await?;
    pins(w)?.unpin_all(&w.aid, &chat).await?;
    Ok(())
}

pub async fn pins_loudly(w: &mut World, a: Args) -> Result<()> {
    let (chat, found) = w.find_arrived(&a.msg(0)?).await?;
    pins(w)?.pin_with_notice(&w.aid, &chat, &found.id).await?;
    Ok(())
}

pub async fn pinned_are(w: &mut World, a: Args) -> Result<()> {
    let wanted = super::a::options(a.text(1));
    eventually!(a.bound(), {
        let chat = w.a_chat(&a.chat(0)?).await?;
        let page = pins(w)?.pinned_messages(&w.aid, &chat, None).await?;
        let texts: Vec<&str> = page.messages.iter().map(|m| m.text.as_str()).collect();
        ensure!(
            texts.len() == wanted.len()
                && texts
                    .iter()
                    .zip(&wanted)
                    .all(|(text, wanted)| w.is(text, wanted)),
            "pinned: {texts:?}"
        );
        Ok(())
    })
}

fn stars_of(w: &World) -> Result<&dyn crm_chat_network::Stars> {
    w.a.stars()
        .ok_or_else(|| anyhow!("the network has no starMessages"))
}

pub async fn stars(w: &mut World, a: Args, starred: bool) -> Result<()> {
    let (chat, found) = w.find_arrived(&a.msg(0)?).await?;
    stars_of(w)?
        .set_starred(&w.aid, &chat, &found.id, starred)
        .await?;
    // The message itself says so too.
    eventually!(a.bound(), {
        let now = w.find_arrived(&a.msg(0)?).await?.1;
        ensure!(now.extras.is_some_and(|e| e.starred) == starred, "not yet");
        Ok(())
    })
}

pub async fn starred(w: &mut World, a: Args, there: bool) -> Result<()> {
    eventually!(a.bound(), {
        let found = stars_of(w)?.starred(&w.aid).await?;
        ensure!(
            found.iter().any(|one| w.is(&one.message.text, a.text(0))) == there,
            "{} starred messages",
            found.len()
        );
        Ok(())
    })
}

/// Every page of a search, to its end.
async fn find_all(w: &World, mut query: SearchQuery) -> Result<Vec<(String, Message)>> {
    let search =
        w.a.search()
            .ok_or_else(|| anyhow!("the network has no search"))?;
    let mut all = Vec::new();
    for _ in 0..20 {
        let page = search.find_messages(&w.aid, &query).await?;
        ensure!(page.refusal.is_empty(), "refused: {}", page.refusal);
        all.extend(page.messages.into_iter().map(|f| (f.chat_id, f.message)));
        match page.next {
            Some(next) => query.from = Some(next),
            None => return Ok(all),
        }
    }
    bail!("the search has no end")
}

/// Today's first second. Accounts and machines of the tests keep UTC.
fn today() -> i32 {
    unix_now() / 86_400 * 86_400
}

pub async fn looks_for(w: &mut World, a: Args, kind: bool) -> Result<()> {
    let (text, chat) = if kind { (1, 2) } else { (0, 1) };
    let query = SearchQuery {
        chat_id: w.a_chat(&a.chat(chat)?).await?,
        text: a.text(text).to_owned(),
        kind: match (kind, a.text(0)) {
            (false, _) => None,
            (true, "Links") => Some(SharedKind::Links),
            (true, other) => bail!("no kind {other:?}"),
        },
        before: if kind { 0 } else { today() },
        ..SearchQuery::default()
    };
    // A real network finds a message some seconds after it was sent.
    let found = if kind {
        eventually!(crate::world::ARRIVAL, {
            let found = find_all(w, query.clone()).await?;
            ensure!(!found.is_empty(), "nothing yet");
            Ok(found)
        })?
    } else {
        find_all(w, query).await?
    };
    w.found = Some(found);
    Ok(())
}

/// One page and no more: a network counts these searches. One it refuses, for
/// money or for today, is not asked again.
pub async fn looks_for_public(w: &mut World, a: Args) -> Result<()> {
    let query = SearchQuery {
        text: a.text(0).to_owned(),
        public: true,
        ..SearchQuery::default()
    };
    let page =
        w.a.search()
            .ok_or_else(|| anyhow!("the network has no search"))?
            .find_messages(&w.aid, &query)
            .await?;
    ensure!(page.refusal.is_empty(), "refused: {}", page.refusal);
    w.found = Some(
        page.messages
            .into_iter()
            .map(|found| (found.chat_id, found.message))
            .collect(),
    );
    Ok(())
}

pub async fn finds_public(w: &mut World, a: Args) -> Result<()> {
    let found = w
        .found
        .as_ref()
        .ok_or_else(|| anyhow!("A looked for nothing"))?;
    let wanted = a.text(0).to_lowercase();
    let has = |message: &Message| {
        let caption = message.media.as_ref().map(|media| media.caption.as_str());
        [message.text.as_str(), caption.unwrap_or_default()]
            .iter()
            .any(|text| text.to_lowercase().contains(&wanted))
    };
    ensure!(
        found.iter().any(|(_, message)| has(message)),
        "none of the {} posts found has {wanted:?}",
        found.len()
    );
    Ok(())
}

pub async fn finds(w: &mut World, a: Args, nothing: bool) -> Result<()> {
    let found = w
        .found
        .as_ref()
        .ok_or_else(|| anyhow!("A looked for nothing"))?;
    let has = |text: &str| found.iter().any(|(_, m)| w.is(&m.text, text));
    if nothing {
        ensure!(
            !found.iter().any(|(_, m)| m.date >= w.started),
            "it finds a message of today"
        );
    } else {
        ensure!(has(a.text(0)), "it does not find {:?}", a.text(0));
        ensure!(!has(a.text(1)), "it finds {:?} too", a.text(1));
    }
    Ok(())
}

pub async fn goes_to_today(w: &mut World, a: Args) -> Result<()> {
    let chat = w.a_chat(&a.chat(0)?).await?;
    let jump =
        w.a.jump()
            .ok_or_else(|| anyhow!("the network has no jump"))?;
    let id = jump
        .message_at(&w.aid, &chat, today())
        .await?
        .ok_or_else(|| anyhow!("the chat is empty"))?;
    let around = jump.messages_around(&w.aid, &chat, &id).await?;
    let at = around
        .iter()
        .position(|m| m.id == id)
        .ok_or_else(|| anyhow!("the message is not around itself"))?;
    // It, and the one before it.
    w.found = Some(
        around[at.saturating_sub(1)..=at]
            .iter()
            .map(|m| (chat.clone(), m.clone()))
            .collect(),
    );
    Ok(())
}

pub async fn is_at_today(w: &mut World, _: Args) -> Result<()> {
    let found = w.found.as_ref().ok_or_else(|| anyhow!("A went nowhere"))?;
    let (_, first) = found.last().ok_or_else(|| anyhow!("no message"))?;
    ensure!(first.date >= today(), "it is of an earlier day");
    if let [(_, before), _] = found.as_slice() {
        ensure!(before.date < today(), "an earlier one is of today too");
    }
    Ok(())
}

pub async fn b_sends_open_poll(w: &mut World, a: Args) -> Result<()> {
    let chat = a.chat(2)?;
    let poll = NewPoll {
        question: w.tag(a.text(0)),
        options: super::a::options(a.text(1)),
        open: true,
        ..NewPoll::default()
    };
    w.b.send_poll(&w.b_conversation(&chat)?, &poll).await?;
    w.sent_in.insert(a.text(0).to_owned(), chat);
    Ok(())
}

pub async fn creates_poll_with_pictures(w: &mut World, a: Args) -> Result<()> {
    let chat_ref = a.chat(2)?;
    let chat = w.a_chat(&chat_ref).await?;
    let options = super::a::options(a.text(1));
    let (name, bytes) = w.sample(Kind::Photo, None);
    let mut pictures = Vec::new();
    for _ in 0..=options.len() {
        let caption = String::new();
        let network = w.a.as_ref();
        pictures.push(Some(
            super::a::upload(
                network,
                &w.aid,
                Kind::Photo,
                name.clone(),
                &bytes,
                caption,
                0,
            )
            .await?,
        ));
    }
    let poll = NewPoll {
        question: w.tag(a.text(0)),
        photo: pictures.pop().flatten(),
        option_photos: pictures,
        options,
        ..NewPoll::default()
    };
    crate::world::within(CONNECT * 5, "sending the poll", async {
        Ok(polls(w)?
            .send_poll(&w.aid, &chat, &poll, &SendOptions::default())
            .await?)
    })
    .await?;
    w.sent_in.insert(a.text(0).to_owned(), chat_ref);
    Ok(())
}

pub async fn b_sees_poll_pictures(w: &mut World, a: Args) -> Result<()> {
    let is_photo = |media: &Option<crm_chat_core::Media>| {
        media
            .as_ref()
            .is_some_and(|media| media.kind == MediaKind::Photo)
    };
    eventually!(a.bound(), {
        let poll = super::features::b_poll(w, a.text(0)).await?;
        ensure!(is_photo(&poll.media), "the poll has no picture");
        let without = poll.options.iter().filter(|o| !is_photo(&o.media)).count();
        ensure!(without == 0, "{without} options have no picture");
        Ok(())
    })
}

fn polls(w: &World) -> Result<&dyn crm_chat_network::Polls> {
    w.a.polls()
        .ok_or_else(|| anyhow!("the network has no polls"))
}

pub async fn adds_option(w: &mut World, a: Args) -> Result<()> {
    let (chat, message) = super::a::find_poll(w, a.text(1)).await?;
    ensure!(
        message.poll.is_some_and(|poll| poll.can_add),
        "A may not add an option"
    );
    polls(w)?
        .add_poll_option(&w.aid, &chat, &message.id, a.text(0))
        .await?;
    Ok(())
}

pub async fn b_sees_option(w: &mut World, a: Args) -> Result<()> {
    eventually!(a.bound(), {
        let poll = super::features::b_poll(w, a.text(1)).await?;
        ensure!(
            poll.options.iter().any(|o| o.text == a.text(0)),
            "its options: {:?}",
            poll.options.iter().map(|o| &o.text).collect::<Vec<_>>()
        );
        Ok(())
    })
}

pub async fn a_sees_voter(w: &mut World, a: Args) -> Result<()> {
    eventually!(a.bound(), {
        let (chat, message) = super::a::find_poll(w, a.text(1)).await?;
        let option = message
            .poll
            .unwrap_or_default()
            .options
            .into_iter()
            .find(|o| o.text == a.text(0))
            .ok_or_else(|| anyhow!("no option {:?}", a.text(0)))?;
        let page = polls(w)?
            .poll_voters_page(&w.aid, &chat, &message.id, option.id, None)
            .await?;
        ensure!(page.people.len() == 1, "{} voters", page.people.len());
        Ok(())
    })
}
