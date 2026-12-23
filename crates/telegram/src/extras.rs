//! What some Telegram messages carry besides text and media, as the shared
//! [`Extras`]: a bot's buttons, a card (a shared story, a gift, a giveaway, a
//! bill, paid media, a game), a checklist, a die, an effect, a long post.
//!
//! - Cards only show. Nothing here buys or pays: what costs money says that
//!   it is not done here.
//! - TDLib sends a message's content and its buttons as separate updates, so
//!   an edited message's extras are read again whole ([`now`]).

use tdlib_rs::enums::{
    self, CallbackQueryPayload, InlineKeyboardButtonType as Button, KeyboardButtonType as Key,
    MessageContent, PaidMedia, ReplyMarkup,
};
use tdlib_rs::{functions, types};

use crm_chat_core::{
    BigEmoji, ButtonDoes, Card, CardFact, CardKind, CardOpens, ChatKeyboard, Checklist,
    ChecklistTask, Dice, Extras, KeyDoes, KeyboardKey, Media, MediaKind, MessageButton, Sender,
};

use crate::actions::message_id;
use crate::enrich::Names;
use crate::{chat_tdlib_id, media, public_error, sender_ref, Client};

/// The emoji Telegram throws (its `emojies_send_dice`); one of them alone in
/// a message is a throw, as in Telegram's apps.
pub(crate) const DICE: [&str; 6] = ["🎲", "🎯", "🏀", "⚽", "🎳", "🎰"];

/// Effects offered at most.
const EFFECTS: usize = 120;

/// Why a bill, a gift or a paid picture stops here.
const NOT_PAID_HERE: &str = "Paying is not possible in this app";

/// Names of winners a card lists at most.
const WINNERS: usize = 10;

/// A message's extras; `None` for one without any.
pub(crate) fn extras_of(message: &types::Message) -> Option<Box<Extras>> {
    Extras {
        buttons: buttons_of(message.reply_markup.as_ref()),
        card: card_of(&message.content),
        checklist: checklist_of(&message.content),
        dice: dice_of(&message.content),
        effect: (message.effect_id != 0).then(|| message.effect_id.to_string()),
        article: match &message.content {
            MessageContent::MessageRichMessage(rich) => {
                Some(crate::article::of_message(&rich.message))
            }
            _ => None,
        },
        starred: false,
    }
    .found()
}

/// They are the message itself, not something beside its text.
pub(crate) fn are_it(extras: &Extras) -> bool {
    extras.card.is_some()
        || extras.checklist.is_some()
        || extras.dice.is_some()
        || extras.article.is_some()
}

/// The die a text throws: nothing but one of [`DICE`].
pub(crate) fn thrown(text: &str) -> Option<&'static str> {
    let text = text.trim().trim_end_matches('\u{fe0f}');
    DICE.into_iter().find(|emoji| *emoji == text)
}

/// A message's extras as they are now, with the names in them.
pub(crate) async fn now(chat_id: i64, message_id: i64, client_id: i32) -> Option<Box<Extras>> {
    let enums::Message::Message(message) = functions::get_message(chat_id, message_id, client_id)
        .await
        .ok()?;
    let mut extras = extras_of(&message)?;
    name(&mut extras, &mut Names::default(), client_id).await;
    Some(extras)
}

/// What the chat list and a quote say of a message whose content is only in
/// its extras.
pub(crate) fn label(content: &MessageContent) -> String {
    if let MessageContent::MessageRichMessage(rich) = content {
        let words = crate::article::first_words(&crate::article::blocks_of(&rich.message.blocks));
        return if words.is_empty() {
            "Post".into()
        } else {
            words
        };
    }
    if let Some(list) = checklist_of(content) {
        return format!("Checklist: {}", list.title);
    }
    let Some(card) = card_of(content) else {
        return String::new();
    };
    match card.kind {
        CardKind::Story => "Story".into(),
        CardKind::PaidMedia if !card.text.is_empty() => card.text,
        _ => card.title,
    }
}

// Buttons.

fn button_of(button: &types::InlineKeyboardButton) -> MessageButton {
    let not = |reason: &str| ButtonDoes::Unavailable {
        reason: reason.to_owned(),
    };
    let (id, does) = match &button.r#type {
        Button::Callback(callback) => (format!("d:{}", callback.data), ButtonDoes::Answer),
        Button::CallbackGame => ("g".to_owned(), ButtonDoes::Answer),
        Button::Url(link) => (
            String::new(),
            ButtonDoes::Link {
                url: link.url.clone(),
            },
        ),
        // Opened as a page like any other: the site is not told who this is.
        Button::LoginUrl(link) => (
            String::new(),
            ButtonDoes::Link {
                url: link.url.clone(),
            },
        ),
        Button::WebApp(app) => (
            String::new(),
            ButtonDoes::App {
                url: app.url.clone(),
            },
        ),
        Button::CopyText(copy) => (
            String::new(),
            ButtonDoes::Copy {
                text: copy.text.clone(),
            },
        ),
        Button::User(user) => (
            String::new(),
            ButtonDoes::Person {
                user: format!("user:{}", user.user_id),
            },
        ),
        Button::Buy => (String::new(), ButtonDoes::Pay),
        Button::CallbackWithPassword(_) => (
            String::new(),
            not("The bot asks for the account's password. Use a Telegram app for this."),
        ),
        Button::SwitchInline(_) => (
            String::new(),
            not("This writes to the bot from inside another chat, which this app does not do."),
        ),
        Button::Disabled => (String::new(), not("The bot has turned this button off")),
    };
    MessageButton {
        id,
        text: button.text.clone(),
        does,
    }
}

fn buttons_of(markup: Option<&ReplyMarkup>) -> Vec<Vec<MessageButton>> {
    match markup {
        Some(ReplyMarkup::InlineKeyboard(keyboard)) => keyboard
            .rows
            .iter()
            .map(|row| row.iter().map(button_of).collect())
            .collect(),
        _ => Vec::new(),
    }
}

/// What to tell the bot of the button `id` ([`button_of`]) of a message with
/// this content.
pub(crate) fn pressed(id: &str, content: &MessageContent) -> Option<CallbackQueryPayload> {
    if let Some(data) = id.strip_prefix("d:") {
        return Some(CallbackQueryPayload::Data(
            types::CallbackQueryPayloadData {
                data: data.to_owned(),
            },
        ));
    }
    match content {
        MessageContent::MessageGame(game) if id == "g" => Some(CallbackQueryPayload::Game(
            types::CallbackQueryPayloadGame {
                game_short_name: game.game.short_name.clone(),
            },
        )),
        _ => None,
    }
}

fn key_of(key: &types::KeyboardButton) -> KeyboardKey {
    let not = |what: &str| KeyDoes::Unavailable {
        reason: format!("The bot asks for {what}, which this app cannot give it"),
    };
    KeyboardKey {
        text: key.text.clone(),
        does: match &key.r#type {
            Key::Text => KeyDoes::Send,
            Key::RequestPhoneNumber => KeyDoes::SendPhone,
            Key::RequestLocation => KeyDoes::SendLocation,
            Key::WebApp(app) => KeyDoes::App {
                url: app.url.clone(),
            },
            Key::RequestPoll(_) => not("a poll"),
            Key::RequestUsers(_) => not("people"),
            Key::RequestChat(_) => not("a chat"),
            Key::RequestManagedBot(_) => not("a bot"),
        },
    }
}

/// The keyboard a message brought its chat.
pub(crate) fn keyboard_of(message: &types::Message) -> Option<ChatKeyboard> {
    let message_id = message.id.to_string();
    match message.reply_markup.as_ref()? {
        ReplyMarkup::ShowKeyboard(keyboard) => Some(ChatKeyboard {
            message_id,
            rows: keyboard
                .rows
                .iter()
                .map(|row| row.iter().map(key_of).collect())
                .collect(),
            placeholder: keyboard.input_field_placeholder.clone(),
            one_time: keyboard.one_time,
            reply: keyboard.force_reply,
        }),
        ReplyMarkup::ForceReply(reply) => Some(ChatKeyboard {
            message_id,
            rows: Vec::new(),
            placeholder: reply.input_field_placeholder.clone(),
            one_time: true,
            reply: true,
        }),
        _ => None,
    }
}

// Cards.

fn card(kind: CardKind, title: impl Into<String>) -> Card {
    Card {
        kind,
        title: title.into(),
        text: String::new(),
        facts: Vec::new(),
        media: Vec::new(),
        locked: String::new(),
        opens: None,
    }
}

fn count(number: i64, one: &str, many: &str) -> String {
    format!("{number} {}", if number == 1 { one } else { many })
}

fn stars(number: i64) -> String {
    count(number, "Star", "Stars")
}

/// An amount in the smallest unit of its currency, in words.
fn money(currency: &str, amount: i64) -> String {
    let places: usize = match currency {
        "XTR" => return stars(amount),
        "TON" => 9,
        "BIF" | "CLP" | "DJF" | "GNF" | "ISK" | "JPY" | "KMF" | "KRW" | "PYG" | "RWF" | "UGX"
        | "UYI" | "VND" | "VUV" | "XAF" | "XOF" | "XPF" => 0,
        "BHD" | "IQD" | "JOD" | "KWD" | "LYD" | "OMR" | "TND" => 3,
        _ => 2,
    };
    if places == 0 {
        return format!("{amount} {currency}");
    }
    let unit = 10_i64.pow(u32::try_from(places).unwrap_or(2));
    let sign = if amount < 0 { "-" } else { "" };
    let (whole, part) = (amount.abs() / unit, amount.abs() % unit);
    let mut part = format!("{part:0places$}");
    if places > 3 {
        part = part.trim_end_matches('0').to_owned();
    }
    let dot = if part.is_empty() { "" } else { "." };
    format!("{sign}{whole}{dot}{part} {currency}")
}

/// How long a gift of Premium lasts.
fn lasting(months: i32, days: i32) -> String {
    match (months, days) {
        (months, _) if months >= 12 && months % 12 == 0 => {
            count(i64::from(months / 12), "year", "years")
        }
        (months, _) if months > 0 => count(i64::from(months), "month", "months"),
        (_, days) => count(i64::from(days), "day", "days"),
    }
}

fn prize_of(prize: &enums::GiveawayPrize, winners: i32) -> String {
    match prize {
        enums::GiveawayPrize::Premium(premium) => format!(
            "{winners} × Telegram Premium for {}",
            lasting(premium.month_count, 0)
        ),
        enums::GiveawayPrize::Stars(prize) => stars(prize.star_count),
    }
}

/// A fact whose value is a person or a chat: named by [`name`].
fn who(label: &str, sender: Option<&enums::MessageSender>) -> CardFact {
    match sender {
        Some(sender) => CardFact::new(label, sender_ref(sender)),
        None => CardFact::new(label, "Somebody who stays unnamed"),
    }
}

fn pictures(sticker: Option<&types::Sticker>) -> Vec<Media> {
    sticker.map(media::sticker).into_iter().collect()
}

/// Paid media as it came: whole once it is paid for, else only how it looks
/// from afar (`file_id` 0: there is nothing to load).
fn paid(paid: &PaidMedia) -> Option<Media> {
    let none = media::no_caption();
    match paid {
        PaidMedia::Photo(paid) => media::photo(&paid.photo, &none),
        PaidMedia::Video(paid) => Some(media::video(&paid.video, &none)),
        PaidMedia::Preview(preview) => Some(Media {
            kind: if preview.duration > 0 {
                MediaKind::Video
            } else {
                MediaKind::Photo
            },
            file_id: 0,
            thumb_file_id: None,
            mini: preview.minithumbnail.as_ref().map(|mini| mini.data.clone()),
            width: preview.width,
            height: preview.height,
            duration: preview.duration,
            name: String::new(),
            mime: String::new(),
            size: 0,
            caption: String::new(),
            secret: false,
            spoiler: false,
            destruct: None,
            kept: false,
            waveform: Vec::new(),
            destroyed: false,
            set_id: None,
            listened: false,
        }),
        PaidMedia::Unsupported => None,
    }
}

#[allow(clippy::too_many_lines)]
fn card_of(content: &MessageContent) -> Option<Card> {
    use MessageContent as C;
    Some(match content {
        C::MessageStory(story) => Card {
            text: if story.via_mention {
                "Mentions you".into()
            } else {
                String::new()
            },
            opens: Some(CardOpens::Story {
                user: poster(story.story_poster_chat_id),
                story: story.story_id.to_string(),
            }),
            ..card(CardKind::Story, poster(story.story_poster_chat_id))
        },
        C::MessageGift(gift) => {
            let mut facts = vec![who("From", gift.sender_id.as_ref())];
            facts.push(CardFact::new("Costs", stars(gift.gift.star_count)));
            if gift.was_refunded {
                facts.push(CardFact::new("Now", "Refunded"));
            } else if gift.was_converted {
                facts.push(CardFact::new(
                    "Now",
                    format!("Turned into {}", stars(gift.sell_star_count)),
                ));
            } else if gift.was_upgraded {
                facts.push(CardFact::new("Now", "Made into a collectible"));
            }
            Card {
                text: gift.text.text.clone(),
                facts,
                media: vec![media::sticker(&gift.gift.sticker)],
                ..card(CardKind::Gift, "Gift")
            }
        }
        C::MessageUpgradedGift(message) => {
            let gift = &message.gift;
            Card {
                text: message.text.text.clone(),
                facts: vec![
                    who("From", message.sender_id.as_ref()),
                    CardFact::new("Model", &gift.model.name),
                    CardFact::new("Symbol", &gift.symbol.name),
                    CardFact::new("Backdrop", &gift.backdrop.name),
                ],
                media: vec![media::sticker(&gift.model.sticker)],
                opens: Some(CardOpens::Link {
                    url: format!("https://t.me/nft/{}", gift.name),
                }),
                ..card(CardKind::Gift, format!("{} #{}", gift.title, gift.number))
            }
        }
        C::MessageGiftedPremium(gift) => Card {
            text: gift.text.text.clone(),
            facts: vec![CardFact::new(
                "For",
                lasting(gift.month_count, gift.day_count),
            )],
            media: pictures(gift.sticker.as_ref()),
            ..card(CardKind::Gift, "Telegram Premium")
        },
        // The code itself is not shown: whoever reads it can use it.
        C::MessagePremiumGiftCode(gift) => Card {
            text: gift.text.text.clone(),
            facts: vec![
                who("From", gift.creator_id.as_ref()),
                CardFact::new("For", lasting(gift.month_count, gift.day_count)),
            ],
            media: pictures(gift.sticker.as_ref()),
            locked: if gift.is_unclaimed {
                "Not used yet. A Telegram app can use it.".into()
            } else {
                String::new()
            },
            ..card(
                CardKind::Gift,
                if gift.is_from_giveaway {
                    "Telegram Premium won in a giveaway"
                } else {
                    "Telegram Premium"
                },
            )
        },
        C::MessageGiftedStars(gift) => Card {
            media: pictures(gift.sticker.as_ref()),
            ..card(CardKind::Gift, stars(gift.star_count))
        },
        C::MessageGiftedGrams(gift) => Card {
            media: pictures(gift.sticker.as_ref()),
            ..card(CardKind::Gift, money("TON", gift.gram_amount))
        },
        C::MessageGiveawayPrizeStars(prize) => Card {
            text: "Won in a giveaway".into(),
            facts: vec![CardFact::new("From", chat(prize.boosted_chat_id))],
            media: pictures(prize.sticker.as_ref()),
            ..card(CardKind::Gift, stars(prize.star_count))
        },
        C::MessageGiveaway(giveaway) => {
            let rules = &giveaway.parameters;
            let mut facts = vec![
                CardFact::new("Prize", prize_of(&giveaway.prize, giveaway.winner_count)),
                CardFact::new("Winners", giveaway.winner_count.to_string()),
                CardFact::date("Drawn", rules.winners_selection_date),
                CardFact::new("In", chat(rules.boosted_chat_id)),
            ];
            facts.extend(
                rules
                    .additional_chat_ids
                    .iter()
                    .map(|id| CardFact::new("And in", chat(*id))),
            );
            if rules.only_new_members {
                facts.push(CardFact::new("For", "Those who join from now on"));
            }
            if !rules.country_codes.is_empty() {
                facts.push(CardFact::new("Countries", rules.country_codes.join(", ")));
            }
            Card {
                text: rules.prize_description.clone(),
                facts,
                media: pictures(giveaway.sticker.as_ref()),
                ..card(CardKind::Giveaway, "Giveaway")
            }
        }
        C::MessageGiveawayWinners(ended) => {
            let mut facts = vec![
                CardFact::new("Prize", prize_of(&ended.prize, ended.winner_count)),
                CardFact::new("Winners", ended.winner_count.to_string()),
                CardFact::date("Drawn", ended.actual_winners_selection_date),
            ];
            facts.extend(
                ended
                    .winner_user_ids
                    .iter()
                    .take(WINNERS)
                    .map(|id| CardFact::new("Won by", format!("user:{id}"))),
            );
            if ended.unclaimed_prize_count > 0 {
                facts.push(CardFact::new(
                    "Not claimed",
                    ended.unclaimed_prize_count.to_string(),
                ));
            }
            if ended.was_refunded {
                facts.push(CardFact::new("Now", "Refunded"));
            }
            Card {
                text: ended.prize_description.clone(),
                facts,
                opens: message(ended.giveaway_message_id),
                ..card(CardKind::Giveaway, "Winners of the giveaway")
            }
        }
        C::MessageGiveawayCompleted(ended) => Card {
            facts: vec![CardFact::new("Winners", ended.winner_count.to_string())],
            opens: message(ended.giveaway_message_id),
            ..card(CardKind::Giveaway, "The giveaway ended")
        },
        C::MessageInvoice(bill) => {
            let mut facts = vec![CardFact::new(
                "Price",
                money(&bill.currency, bill.total_amount),
            )];
            if bill.is_test {
                facts.push(CardFact::new("Note", "A test: no money is taken"));
            }
            let done = bill.receipt_message_id != 0;
            if done {
                facts.push(CardFact::new("Now", "Paid"));
            }
            let product = &bill.product_info;
            let mut shown: Vec<Media> = product
                .photo
                .as_ref()
                .and_then(|photo| media::photo(photo, &media::no_caption()))
                .into_iter()
                .collect();
            shown.extend(bill.paid_media.as_ref().and_then(paid));
            Card {
                text: product.description.text.clone(),
                facts,
                media: shown,
                locked: if done {
                    String::new()
                } else {
                    NOT_PAID_HERE.into()
                },
                ..card(CardKind::Bill, product.title.clone())
            }
        }
        C::MessagePaidMedia(message) => {
            let kept = message
                .media
                .iter()
                .any(|media| matches!(media, PaidMedia::Preview(_) | PaidMedia::Unsupported));
            Card {
                text: message.caption.text.clone(),
                media: message.media.iter().filter_map(paid).collect(),
                locked: if kept {
                    format!("{} to unlock. {NOT_PAID_HERE}.", stars(message.star_count))
                } else {
                    String::new()
                },
                ..card(CardKind::PaidMedia, "Paid photos or videos")
            }
        }
        C::MessageGame(message) => {
            let game = &message.game;
            let none = media::no_caption();
            Card {
                text: if game.text.text.trim().is_empty() {
                    game.description.clone()
                } else {
                    game.text.text.clone()
                },
                media: match &game.animation {
                    Some(animation) => vec![media::animation(animation, &none)],
                    None => media::photo(&game.photo, &none).into_iter().collect(),
                },
                ..card(CardKind::Game, game.title.clone())
            }
        }
        _ => return None,
    })
}

fn chat(id: i64) -> String {
    format!("chat:{id}")
}

/// A poster of stories as `Stories::stories` names one: a person's private
/// chat has their own id.
fn poster(chat_id: i64) -> String {
    if chat_id > 0 {
        format!("user:{chat_id}")
    } else {
        chat(chat_id)
    }
}

fn message(id: i64) -> Option<CardOpens> {
    (id != 0).then(|| CardOpens::Message {
        message_id: id.to_string(),
    })
}

/// Puts names where [`card_of`] and [`checklist_of`] left `user:<id>` and
/// `chat:<id>`, and a shared story's picture on its card.
pub(crate) async fn name(extras: &mut Extras, names: &mut Names, client_id: i32) {
    if let Some(list) = extras.checklist.as_mut() {
        for by in list.tasks.iter_mut().filter_map(|task| task.by.as_mut()) {
            by.name = names.of(&by.id, client_id).await;
        }
    }
    let Some(card) = extras.card.as_mut() else {
        return;
    };
    for words in card
        .facts
        .iter_mut()
        .map(|fact| &mut fact.value)
        .chain(std::iter::once(&mut card.title))
    {
        if is_reference(words) {
            let name = names.of(words, client_id).await;
            *words = if name.is_empty() {
                "Somebody".to_owned()
            } else {
                name
            };
        }
    }
    let Some(CardOpens::Story { user, story }) = &card.opens else {
        return;
    };
    let ids = user
        .split_once(':')
        .and_then(|(_, id)| id.parse::<i64>().ok())
        .zip(story.parse::<i32>().ok());
    let Some((poster, story)) = ids else {
        return;
    };
    // Reading a story is not seeing it: Telegram is told of that only by
    // `openStory`.
    match functions::get_story(poster, story, false, client_id).await {
        Ok(enums::Story::Story(story)) => {
            let shown = crate::people::story_media(&story);
            if shown.is_none() {
                card.locked = "This story does not show in this app".into();
            }
            card.media = shown.into_iter().collect();
            if card.text.is_empty() {
                card.text = story.caption.text.clone();
            }
        }
        Err(_) => {
            card.locked = "The story is gone, or is not for this account".into();
            card.opens = None;
        }
    }
}

fn is_reference(words: &str) -> bool {
    words
        .strip_prefix("user:")
        .or_else(|| words.strip_prefix("chat:"))
        .is_some_and(|id| id.parse::<i64>().is_ok())
}

// Checklists.

fn checklist_of(content: &MessageContent) -> Option<Checklist> {
    let MessageContent::MessageChecklist(message) = content else {
        return None;
    };
    let list = &message.list;
    Some(Checklist {
        title: list.title.text.clone(),
        tasks: list
            .tasks
            .iter()
            .map(|task| ChecklistTask {
                id: task.id,
                text: task.text.text.clone(),
                done: task.completion_date != 0 || task.completed_by.is_some(),
                by: task.completed_by.as_ref().map(|by| Sender {
                    id: sender_ref(by),
                    name: String::new(),
                }),
            })
            .collect(),
        can_mark: list.can_mark_tasks_as_done,
        can_add: list.can_add_tasks,
    })
}

// Dice.

pub(crate) fn emoji_of(sticker: &types::Sticker) -> BigEmoji {
    BigEmoji {
        file_id: sticker.sticker.id,
        mime: crate::stickers::sticker_mime(&sticker.format).to_owned(),
        width: sticker.width,
        height: sticker.height,
    }
}

fn layers(stickers: Option<&enums::DiceStickers>) -> Vec<BigEmoji> {
    match stickers {
        None => Vec::new(),
        Some(enums::DiceStickers::Regular(one)) => vec![emoji_of(&one.sticker)],
        Some(enums::DiceStickers::SlotMachine(slot)) => [
            &slot.background,
            &slot.left_reel,
            &slot.center_reel,
            &slot.right_reel,
            &slot.lever,
        ]
        .map(emoji_of)
        .into(),
    }
}

fn dice_of(content: &MessageContent) -> Option<Dice> {
    let MessageContent::MessageDice(dice) = content else {
        return None;
    };
    Some(Dice {
        emoji: dice.emoji.clone(),
        value: dice.value,
        rolling: layers(dice.initial_state.as_ref()),
        stops: layers(dice.final_state.as_ref()),
    })
}

// Effects.

fn effect_of(effect: &types::MessageEffect) -> crm_chat_core::MessageEffect {
    let animation = match &effect.r#type {
        enums::MessageEffectType::EmojiReaction(emoji) => Some(emoji_of(&emoji.effect_animation)),
        // The sticker's own animation, big over the chat.
        enums::MessageEffectType::PremiumSticker(sticker) => {
            let sticker = &sticker.sticker;
            let over = match &sticker.full_type {
                enums::StickerFullType::Regular(regular) => regular.premium_animation.as_ref(),
                _ => None,
            };
            Some(match over {
                Some(file) => BigEmoji {
                    file_id: file.id,
                    ..emoji_of(sticker)
                },
                None => emoji_of(sticker),
            })
        }
    };
    crm_chat_core::MessageEffect {
        id: effect.id.to_string(),
        emoji: effect.emoji.clone(),
        premium: effect.is_premium,
        animation,
    }
}

impl Client {
    pub async fn message_effects(
        &self,
        id: &str,
    ) -> Result<Vec<crm_chat_core::MessageEffect>, String> {
        let client_id = self.ready_client(id)?;
        let known = self
            .shared
            .effects
            .lock()
            .expect("effects")
            .get(&client_id)
            .cloned()
            .unwrap_or_default();
        let mut effects = Vec::new();
        for effect in known.into_iter().take(EFFECTS) {
            if let Ok(enums::MessageEffect::MessageEffect(effect)) =
                functions::get_message_effect(effect, client_id).await
            {
                effects.push(effect_of(&effect));
            }
        }
        Ok(effects)
    }

    pub async fn message_effect(
        &self,
        id: &str,
        effect: &str,
    ) -> Result<crm_chat_core::MessageEffect, String> {
        let client_id = self.ready_client(id)?;
        let effect = effect
            .parse::<i64>()
            .map_err(|_| "effect id is not a Telegram id".to_owned())?;
        let enums::MessageEffect::MessageEffect(effect) =
            functions::get_message_effect(effect, client_id)
                .await
                .map_err(public_error)?;
        Ok(effect_of(&effect))
    }

    /// The animation Telegram's apps play when this reaction is given; none
    /// for a custom emoji.
    pub async fn reaction_animation(
        &self,
        id: &str,
        emoji: &str,
    ) -> Result<Option<BigEmoji>, String> {
        let client_id = self.ready_client(id)?;
        Ok(
            match functions::get_emoji_reaction(emoji.to_owned(), client_id).await {
                Ok(enums::EmojiReaction::EmojiReaction(reaction)) => Some(emoji_of(
                    reaction
                        .around_animation
                        .as_ref()
                        .unwrap_or(&reaction.effect_animation),
                )),
                Err(_) => None,
            },
        )
    }

    /// Ticks or unticks a task. Telegram lets only accounts with Premium do
    /// this; the list says so ([`Checklist::can_mark`]).
    pub async fn mark_task(
        &self,
        id: &str,
        chat_id: &str,
        message: &str,
        task: i32,
        done: bool,
    ) -> Result<(), String> {
        let client_id = self.ready_client(id)?;
        let (on, off) = if done {
            (vec![task], Vec::new())
        } else {
            (Vec::new(), vec![task])
        };
        functions::mark_checklist_tasks_as_done(
            chat_tdlib_id(id, chat_id)?,
            message_id(message)?,
            on,
            off,
            client_id,
        )
        .await
        .map_err(public_error)
    }

    pub async fn add_task(
        &self,
        id: &str,
        chat_id: &str,
        message: &str,
        text: &str,
    ) -> Result<(), String> {
        let text = text.trim();
        if text.is_empty() {
            return Err("Enter the task".into());
        }
        let client_id = self.ready_client(id)?;
        let td_chat_id = chat_tdlib_id(id, chat_id)?;
        let td_message_id = message_id(message)?;
        let enums::Message::Message(found) =
            functions::get_message(td_chat_id, td_message_id, client_id)
                .await
                .map_err(public_error)?;
        let list = checklist_of(&found.content).ok_or("This is no checklist")?;
        let next = list.tasks.iter().map(|task| task.id).max().unwrap_or(0) + 1;
        let task = types::InputChecklistTask {
            id: next,
            text: crate::rich::typed(text, client_id).await,
        };
        functions::add_checklist_tasks(td_chat_id, td_message_id, vec![task], client_id)
            .await
            .map_err(public_error)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_emoji_alone_is_a_throw() {
        assert_eq!(thrown("🎲"), Some("🎲"));
        assert_eq!(thrown(" ⚽\u{fe0f} "), Some("⚽"));
        assert_eq!(thrown("🎲🎲"), None);
        assert_eq!(thrown("a 🎲"), None);
    }

    fn content(json: serde_json::Value) -> MessageContent {
        serde_json::from_value(json).expect("content")
    }

    fn formatted(text: &str) -> serde_json::Value {
        serde_json::json!({ "@type": "formattedText", "text": text, "entities": [] })
    }

    #[test]
    fn amounts_are_written_with_their_currency() {
        assert_eq!(money("XTR", 1), "1 Star");
        assert_eq!(money("XTR", 250), "250 Stars");
        assert_eq!(money("EUR", 1205), "12.05 EUR");
        assert_eq!(money("JPY", 500), "500 JPY");
        assert_eq!(money("TON", 1_500_000_000), "1.5 TON");
        assert_eq!(money("TON", 2_000_000_000), "2 TON");
        assert_eq!(lasting(24, 0), "2 years");
        assert_eq!(lasting(3, 90), "3 months");
        assert_eq!(lasting(0, 7), "7 days");
    }

    #[test]
    fn a_bill_shows_its_price_and_says_it_is_not_paid_here() {
        let bill = content(serde_json::json!({
            "@type": "messageInvoice",
            "product_info": { "@type": "productInfo", "title": "Tea",
                "description": formatted("A cup"), "photo": null },
            "currency": "EUR", "total_amount": 350, "start_parameter": "",
            "is_test": false, "need_shipping_address": false,
            "receipt_message_id": 0, "paid_media": null, "paid_media_caption": null
        }));
        let card = card_of(&bill).expect("a card");
        assert_eq!((card.kind, card.title.as_str()), (CardKind::Bill, "Tea"));
        assert_eq!(card.facts, [CardFact::new("Price", "3.50 EUR")]);
        assert_eq!(card.locked, NOT_PAID_HERE);
        assert_eq!(label(&bill), "Tea");
    }

    #[test]
    fn paid_media_shows_from_afar_until_it_is_paid() {
        let paid = content(serde_json::json!({
            "@type": "messagePaidMedia", "star_count": 50,
            "media": [{ "@type": "paidMediaPreview", "width": 90, "height": 60,
                "duration": 0, "minithumbnail": null }],
            "caption": formatted(""), "show_caption_above_media": false
        }));
        let card = card_of(&paid).expect("a card");
        assert!(card.locked.starts_with("50 Stars to unlock"));
        assert_eq!((card.media[0].file_id, card.media[0].width), (0, 90));
    }

    #[test]
    fn a_checklist_says_what_may_be_ticked() {
        let list = content(serde_json::json!({
            "@type": "messageChecklist", "list": { "@type": "checklist",
                "title": formatted("Trip"),
                "tasks": [
                    { "@type": "checklistTask", "id": 1, "text": formatted("Tickets"),
                      "completed_by": { "@type": "messageSenderUser", "user_id": 7 },
                      "completion_date": 1_700_000_000 },
                    { "@type": "checklistTask", "id": 2, "text": formatted("Map"),
                      "completed_by": null, "completion_date": 0 }
                ],
                "others_can_add_tasks": true, "can_add_tasks": true,
                "others_can_mark_tasks_as_done": true, "can_mark_tasks_as_done": false }
        }));
        let found = checklist_of(&list).expect("a checklist");
        assert_eq!(
            found.tasks[0].by.as_ref().map(|by| by.id.as_str()),
            Some("user:7")
        );
        assert!(found.tasks[0].done && !found.tasks[1].done);
        assert!(found.can_add && !found.can_mark);
        assert_eq!(label(&list), "Checklist: Trip");
    }

    #[test]
    fn buttons_say_what_they_do_and_the_bot_gets_its_own_data_back() {
        let markup: ReplyMarkup = serde_json::from_value(serde_json::json!({
            "@type": "replyMarkupInlineKeyboard", "force_reply": false, "rows": [[
                { "@type": "inlineKeyboardButton", "text": "Yes", "icon_custom_emoji_id": "0",
                  "style": { "@type": "buttonStyleDefault" },
                  "type": { "@type": "inlineKeyboardButtonTypeCallback", "data": "eWVz" } },
                { "@type": "inlineKeyboardButton", "text": "Pay", "icon_custom_emoji_id": "0",
                  "style": { "@type": "buttonStyleDefault" },
                  "type": { "@type": "inlineKeyboardButtonTypeBuy" } }
            ]]
        }))
        .expect("markup");
        let rows = buttons_of(Some(&markup));
        assert_eq!(rows[0][0].does, ButtonDoes::Answer);
        assert_eq!(rows[0][1].does, ButtonDoes::Pay);
        let text = MessageContent::MessageUnsupported;
        assert_eq!(
            pressed(&rows[0][0].id, &text),
            Some(CallbackQueryPayload::Data(
                types::CallbackQueryPayloadData {
                    data: "eWVz".into()
                }
            ))
        );
        assert_eq!(pressed(&rows[0][1].id, &text), None);
        assert_eq!(pressed("g", &text), None);
    }

    #[test]
    fn only_ids_are_replaced_by_names() {
        assert!(is_reference("user:7") && is_reference("chat:-100"));
        assert!(!is_reference("user:x") && !is_reference("chat: hello"));
    }
}
