//! Messages with buttons: a business's, an event's (`events.rs`) and an
//! invite to a group.
//!
//! WhatsApp has had several kinds of a business's message, each with an
//! answer of its own: plain buttons, templates, lists to choose from, and
//! the newest, whose buttons are named by what they do and say the rest in
//! JSON. An answer is an ordinary message that quotes the one with the
//! button, and its words are the button's.
//!
//! Buttons that pay, share a place or open a form of WhatsApp's own are for
//! the phone: here they say so.

use std::borrow::Cow;

use crm_chat_core::{ButtonAnswer, ButtonDoes, Card, CardKind, MessageButton};
use serde_json::{json, Value};
use whatsapp_rust::proto_helpers::MessageExt;
use whatsapp_rust::waproto::codec;
use whatsapp_rust::waproto::protobuf::MessageField;
use whatsapp_rust::waproto::whatsapp as wa;

use wa::hydrated_template_button::HydratedButton;
use wa::message::interactive_message::InteractiveMessage as Body;
use wa::message::template_message::HydratedFourRowTemplate;
use wa::message::{
    buttons_message, buttons_response_message, interactive_message, interactive_response_message,
    list_response_message, template_message, ButtonsMessage, GroupInviteMessage,
    InteractiveMessage, ListMessage,
};

use crate::page::{local, Accounts};
use crate::store::{Db, MessageRow};
use crate::{events, view, wa_error, ChatKind, Error, WhatsApp};

const ON_PHONE: &str = "This works in WhatsApp on your phone only";

/// The button of an invite.
const JOIN: &str = "join";

/// A business's message, whichever kind of it.
enum Asked<'a> {
    Buttons(&'a ButtonsMessage),
    Template(&'a HydratedFourRowTemplate),
    List(&'a ListMessage),
    Interactive(&'a InteractiveMessage),
}

fn asked(message: &wa::Message) -> Option<Asked<'_>> {
    let base = message.get_base_message();
    if let Some(buttons) = base.buttons_message.as_option() {
        return Some(Asked::Buttons(buttons));
    }
    if let Some(template) = base.template_message.as_option() {
        use template_message::Format;
        return match &template.format {
            Some(Format::HydratedFourRowTemplate(rows)) => Some(Asked::Template(rows)),
            Some(Format::InteractiveMessageTemplate(inner)) => Some(Asked::Interactive(inner)),
            _ => template.hydrated_template.as_option().map(Asked::Template),
        };
    }
    if let Some(list) = base.list_message.as_option() {
        return Some(Asked::List(list));
    }
    base.interactive_message.as_option().map(Asked::Interactive)
}

/// Whether it is a business's message, with words or without.
pub fn is_business(message: &wa::Message) -> bool {
    let base = message.get_base_message();
    asked(base).is_some() || base.template_message.is_set()
}

/// The parts that say something, each on a line.
fn lines<'a>(parts: impl IntoIterator<Item = Option<&'a String>>) -> Option<String> {
    let said: Vec<&str> = parts
        .into_iter()
        .flatten()
        .map(|part| part.trim())
        .filter(|part| !part.is_empty())
        .collect();
    (!said.is_empty()).then(|| said.join("\n"))
}

fn interactive_words(message: &InteractiveMessage) -> Option<String> {
    let header = message.header.as_option();
    let own = lines([
        header.and_then(|header| header.title.as_ref()),
        header.and_then(|header| header.subtitle.as_ref()),
        message.body.as_option().and_then(|body| body.text.as_ref()),
        message
            .footer
            .as_option()
            .and_then(|footer| footer.text.as_ref()),
    ]);
    let cards = match &message.interactive_message {
        Some(Body::CarouselMessage(carousel)) => carousel.cards.as_slice(),
        _ => &[],
    };
    // A card holds no cards: a sender must not choose how deep this goes.
    let cards = cards
        .iter()
        .filter(|card| !matches!(card.interactive_message, Some(Body::CarouselMessage(_))))
        .filter_map(interactive_words);
    let all: Vec<String> = own.into_iter().chain(cards).collect();
    (!all.is_empty()).then(|| all.join("\n\n"))
}

/// The words of a business's message, or of an answer to one.
pub fn words(message: &wa::Message) -> Option<String> {
    let base = message.get_base_message();
    if let Some(answer) = base.buttons_response_message.as_option() {
        let buttons_response_message::Response::SelectedDisplayText(text) =
            answer.response.as_ref()?
        else {
            return None;
        };
        return lines([Some(text)]);
    }
    if let Some(answer) = base.template_button_reply_message.as_option() {
        return lines([answer.selected_display_text.as_ref()]);
    }
    if let Some(answer) = base.list_response_message.as_option() {
        return lines([answer.title.as_ref(), answer.description.as_ref()]);
    }
    if let Some(answer) = base.interactive_response_message.as_option() {
        return lines([answer.body.as_option().and_then(|body| body.text.as_ref())]);
    }
    match asked(base)? {
        Asked::Buttons(message) => lines([
            match &message.header {
                Some(buttons_message::Header::Text(title)) => Some(title),
                _ => None,
            },
            message.content_text.as_ref(),
            message.footer_text.as_ref(),
        ]),
        Asked::Template(message) => {
            use template_message::hydrated_four_row_template::Title;
            lines([
                match &message.title {
                    Some(Title::HydratedTitleText(title)) => Some(title),
                    _ => None,
                },
                message.hydrated_content_text.as_ref(),
                message.hydrated_footer_text.as_ref(),
            ])
        }
        Asked::List(message) => lines([
            message.title.as_ref(),
            message.description.as_ref(),
            message.footer_text.as_ref(),
        ]),
        Asked::Interactive(message) => interactive_words(message),
    }
}

/// The message as its picture, video or file alone, when a business's
/// message has one over its words; else as it is.
pub fn pictured(message: &wa::Message) -> Cow<'_, wa::Message> {
    let mut alone = wa::Message::default();
    match asked(message) {
        Some(Asked::Buttons(message)) => {
            use buttons_message::Header as H;
            match &message.header {
                Some(H::ImageMessage(it)) => alone.image_message = some(it),
                Some(H::VideoMessage(it)) => alone.video_message = some(it),
                Some(H::DocumentMessage(it)) => alone.document_message = some(it),
                _ => return Cow::Owned(alone),
            }
        }
        Some(Asked::Template(message)) => {
            use template_message::hydrated_four_row_template::Title as H;
            match &message.title {
                Some(H::ImageMessage(it)) => alone.image_message = some(it),
                Some(H::VideoMessage(it)) => alone.video_message = some(it),
                Some(H::DocumentMessage(it)) => alone.document_message = some(it),
                _ => return Cow::Owned(alone),
            }
        }
        Some(Asked::Interactive(message)) => {
            use interactive_message::header::Media as H;
            let header = message.header.as_option();
            match header.and_then(|header| header.media.as_ref()) {
                Some(H::ImageMessage(it)) => alone.image_message = some(it),
                Some(H::VideoMessage(it)) => alone.video_message = some(it),
                Some(H::DocumentMessage(it)) => alone.document_message = some(it),
                _ => return Cow::Owned(alone),
            }
        }
        Some(Asked::List(_)) | None => return Cow::Borrowed(message),
    }
    Cow::Owned(alone)
}

fn some<T: Clone + Default>(it: &T) -> MessageField<T> {
    MessageField::some(it.clone())
}

/// What pressing a button sends.
#[derive(Debug, Clone, PartialEq)]
enum Answer {
    Buttons {
        id: String,
        text: String,
    },
    Template {
        id: String,
        text: String,
        index: u32,
    },
    List {
        id: String,
        title: String,
        about: String,
    },
    Flow {
        name: &'static str,
        id: String,
        text: String,
    },
}

/// A button, and what it sends when it is one to answer with.
struct Placed {
    text: String,
    does: ButtonDoes,
    answer: Option<Answer>,
}

impl Placed {
    fn answers(text: &str, answer: Answer) -> Self {
        Self {
            text: text.to_owned(),
            does: ButtonDoes::Answer,
            answer: Some(answer),
        }
    }

    fn does(text: &str, does: ButtonDoes) -> Self {
        Self {
            text: text.to_owned(),
            does,
            answer: None,
        }
    }

    fn on_phone(text: &str) -> Self {
        let reason = ON_PHONE.to_owned();
        Self::does(text, ButtonDoes::Unavailable { reason })
    }

    fn calls(text: &str, number: &str) -> Self {
        let reason = format!("This app makes no calls. The number is {number}");
        Self::does(text, ButtonDoes::Unavailable { reason })
    }
}

/// A button of the newest kind: what it does is its name, the rest JSON.
fn flow_buttons(
    button: &interactive_message::native_flow_message::NativeFlowButton,
) -> Vec<Placed> {
    let params: Value = button
        .button_params_json
        .as_deref()
        .and_then(|json| serde_json::from_str(json).ok())
        .unwrap_or_default();
    let field = |name: &str| params[name].as_str().unwrap_or_default();
    let text = match field("display_text") {
        "" => field("title"),
        text => text,
    };
    let named = |other: &'static str| if text.is_empty() { other } else { text };
    match button.name.as_deref().unwrap_or_default() {
        "quick_reply" => vec![Placed::answers(
            named("Answer"),
            Answer::Flow {
                name: "quick_reply",
                id: field("id").to_owned(),
                text: text.to_owned(),
            },
        )],
        "single_select" => {
            let sections = params["sections"].as_array().into_iter().flatten();
            sections
                .flat_map(|section| section["rows"].as_array().into_iter().flatten())
                .map(|row| {
                    let field = |name: &str| row[name].as_str().unwrap_or_default();
                    Placed::answers(
                        &with_about(field("title"), field("description")),
                        Answer::Flow {
                            name: "menu_options",
                            id: field("id").to_owned(),
                            text: field("title").to_owned(),
                        },
                    )
                })
                .collect()
        }
        "cta_url" => vec![Placed::does(
            named("Open"),
            ButtonDoes::Link {
                url: field("url").to_owned(),
            },
        )],
        "cta_copy" => vec![Placed::does(
            named("Copy"),
            ButtonDoes::Copy {
                text: field("copy_code").to_owned(),
            },
        )],
        "cta_call" => vec![Placed::calls(named("Call"), field("phone_number"))],
        "review_and_pay" | "payment_info" | "review_order" | "payment_method" | "wa_pay" => {
            vec![Placed::does(named("Pay"), ButtonDoes::Pay)]
        }
        _ if text.is_empty() => Vec::new(),
        _ => vec![Placed::on_phone(text)],
    }
}

fn with_about(title: &str, about: &str) -> String {
    if about.trim().is_empty() {
        title.to_owned()
    } else {
        format!("{title} · {about}")
    }
}

fn interactive_buttons(message: &InteractiveMessage) -> Vec<Placed> {
    let flow = |message: &InteractiveMessage| match &message.interactive_message {
        Some(Body::NativeFlowMessage(flow)) => flow.buttons.iter().flat_map(flow_buttons).collect(),
        _ => Vec::new(),
    };
    match &message.interactive_message {
        Some(Body::CarouselMessage(carousel)) => carousel.cards.iter().flat_map(flow).collect(),
        Some(Body::ShopStorefrontMessage(_) | Body::CollectionMessage(_)) => {
            vec![Placed::on_phone("Open the shop")]
        }
        _ => flow(message),
    }
}

/// A business's buttons, in their order: a button's id is its place.
fn placed(message: &wa::Message) -> Vec<Placed> {
    match asked(message) {
        None => Vec::new(),
        Some(Asked::Interactive(message)) => interactive_buttons(message),
        Some(Asked::Buttons(message)) => message
            .buttons
            .iter()
            .flat_map(|button| {
                let text = button.button_text.as_option();
                let text = text.and_then(|text| text.display_text.as_deref());
                if let Some(flow) = button.native_flow_info.as_option() {
                    let mut named =
                        interactive_message::native_flow_message::NativeFlowButton::default();
                    named.name = flow.name.clone();
                    named.button_params_json = flow.params_json.clone();
                    return flow_buttons(&named);
                }
                let text = text.unwrap_or_default();
                vec![Placed::answers(
                    text,
                    Answer::Buttons {
                        id: button.button_id.clone().unwrap_or_default(),
                        text: text.to_owned(),
                    },
                )]
            })
            .collect(),
        Some(Asked::Template(message)) => message
            .hydrated_buttons
            .iter()
            .enumerate()
            .filter_map(|(place, button)| {
                let text = |text: &Option<String>| text.clone().unwrap_or_default();
                Some(match button.hydrated_button.as_ref()? {
                    HydratedButton::QuickReplyButton(reply) => Placed::answers(
                        &text(&reply.display_text),
                        Answer::Template {
                            id: text(&reply.id),
                            text: text(&reply.display_text),
                            index: button
                                .index
                                .unwrap_or_else(|| u32::try_from(place).unwrap_or(0)),
                        },
                    ),
                    HydratedButton::UrlButton(link) => Placed::does(
                        &text(&link.display_text),
                        ButtonDoes::Link {
                            url: text(&link.url),
                        },
                    ),
                    HydratedButton::CallButton(call) => {
                        Placed::calls(&text(&call.display_text), &text(&call.phone_number))
                    }
                    _ => return None,
                })
            })
            .collect(),
        Some(Asked::List(message)) => message
            .sections
            .iter()
            .flat_map(|section| &section.rows)
            .map(|row| {
                let title = row.title.clone().unwrap_or_default();
                let about = row.description.clone().unwrap_or_default();
                Placed::answers(
                    &with_about(&title, &about),
                    Answer::List {
                        id: row.row_id.clone().unwrap_or_default(),
                        title,
                        about,
                    },
                )
            })
            .collect(),
    }
}

impl Answer {
    /// The answer as a message that quotes the one with the button.
    fn message(self, quote: wa::ContextInfo) -> wa::Message {
        let context = MessageField::some(quote);
        let mut message = wa::Message::default();
        match self {
            Self::Buttons { id, text } => {
                use buttons_response_message::{Response, Type};
                let mut answer = wa::message::ButtonsResponseMessage::default();
                answer.selected_button_id = Some(id);
                answer.r#type = Some(Type::DISPLAY_TEXT);
                answer.response = Some(Response::SelectedDisplayText(text));
                answer.context_info = context;
                message.buttons_response_message = MessageField::some(answer);
            }
            Self::Template { id, text, index } => {
                let mut answer = wa::message::TemplateButtonReplyMessage::default();
                answer.selected_id = Some(id);
                answer.selected_display_text = Some(text);
                answer.selected_index = Some(index);
                answer.context_info = context;
                message.template_button_reply_message = MessageField::some(answer);
            }
            Self::List { id, title, about } => {
                use list_response_message::{ListType, SingleSelectReply};
                let mut chosen = SingleSelectReply::default();
                chosen.selected_row_id = Some(id);
                let mut answer = wa::message::ListResponseMessage::default();
                answer.title = Some(title);
                answer.description = Some(about).filter(|about| !about.is_empty());
                answer.list_type = Some(ListType::SINGLE_SELECT);
                answer.single_select_reply = MessageField::some(chosen);
                answer.context_info = context;
                message.list_response_message = MessageField::some(answer);
            }
            Self::Flow { name, id, text } => {
                use interactive_response_message::{
                    Body, InteractiveResponseMessage as Kind, NativeFlowResponseMessage,
                };
                let mut flow = NativeFlowResponseMessage::default();
                flow.name = Some(name.to_owned());
                flow.params_json = Some(json!({ "id": id }).to_string());
                flow.version = Some(3);
                let mut body = Body::default();
                body.text = Some(text);
                let mut answer = wa::message::InteractiveResponseMessage::default();
                answer.body = MessageField::some(body);
                answer.interactive_response_message =
                    Some(Kind::NativeFlowResponseMessage(Box::new(flow)));
                answer.context_info = context;
                message.interactive_response_message = MessageField::some(answer);
            }
        }
        message
    }
}

fn invite(message: &wa::Message) -> Option<&GroupInviteMessage> {
    message.get_base_message().group_invite_message.as_option()
}

fn expired(invite: &GroupInviteMessage, now: i64) -> bool {
    invite
        .invite_expiration
        .is_some_and(|end| end > 0 && end < now)
}

/// An event or an invite in a line, as lists show it.
pub fn line_of(message: &wa::Message) -> Option<String> {
    if let Some(event) = events::of(message) {
        return Some(events::line(event));
    }
    invite(message).map(|invite| match lines([invite.group_name.as_ref()]) {
        Some(name) => format!("Group invite: {name}"),
        None => "Group invite".into(),
    })
}

/// An event or an invite as a card.
pub fn card_of(
    db: &Db<'_>,
    row: &MessageRow,
    message: &wa::Message,
) -> rusqlite::Result<Option<Card>> {
    if let Some(event) = events::of(message) {
        return events::card(db, row, event).map(Some);
    }
    Ok(invite(message).map(|invite| Card {
        kind: CardKind::Invite,
        title: lines([invite.group_name.as_ref()]).unwrap_or_else(|| "A group".into()),
        text: lines([invite.caption.as_ref()]).unwrap_or_default(),
        facts: Vec::new(),
        media: Vec::new(),
        locked: if expired(invite, view::now()) {
            "This invite has expired".into()
        } else {
            String::new()
        },
        opens: None,
    }))
}

/// The buttons under a message. One's own message is not answered, and
/// neither is a channel's post.
pub fn under(
    db: &Db<'_>,
    row: &MessageRow,
    kind: ChatKind,
    message: &wa::Message,
) -> rusqlite::Result<Vec<Vec<MessageButton>>> {
    if row.deleted {
        return Ok(Vec::new());
    }
    if let Some(event) = events::of(message) {
        return if kind == ChatKind::Channel {
            Ok(Vec::new())
        } else {
            events::buttons(db, row, message, event)
        };
    }
    let mute = row.from_me || kind == ChatKind::Channel;
    if let Some(invite) = invite(message) {
        let open = !mute && !expired(invite, view::now()) && invite.invite_code.is_some();
        let join = open.then(|| {
            vec![MessageButton {
                id: JOIN.to_owned(),
                text: "Join group".to_owned(),
                does: ButtonDoes::Answer,
            }]
        });
        return Ok(join.into_iter().collect());
    }
    Ok(placed(message)
        .into_iter()
        .enumerate()
        .filter(|(_, button)| !(mute && button.answer.is_some()))
        .map(|(place, button)| {
            vec![MessageButton {
                id: place.to_string(),
                text: button.text,
                does: button.does,
            }]
        })
        .collect())
}

impl WhatsApp {
    /// Presses a button under a message: answers a business or an event, or
    /// takes an invite.
    pub async fn press_button(
        &self,
        chat_id: &str,
        message_id: &str,
        button: &str,
    ) -> Result<ButtonAnswer, Error> {
        let gone = || Error::Unsupported("This button is not there any more".into());
        let row = self.message_row(chat_id, message_id)?;
        if row.deleted {
            return Err(gone());
        }
        let body = codec::message_decode(&row.body).map_err(wa_error)?;
        if events::of(&body).is_some() {
            self.answer_event(&row, &body, button).await?;
            return Ok(ButtonAnswer::default());
        }
        if row.from_me {
            return Err(gone());
        }
        if let Some(invite) = invite(&body) {
            let text = self.take_invite(&row, invite).await?;
            return Ok(ButtonAnswer {
                text,
                ..ButtonAnswer::default()
            });
        }
        let place: usize = button.parse().map_err(|_| gone())?;
        let answer = placed(&body)
            .into_iter()
            .nth(place)
            .and_then(|button| button.answer)
            .ok_or_else(gone)?;
        let quote = self.quote(chat_id, Some(message_id))?.unwrap_or_default();
        self.send(chat_id, answer.message(quote)).await?;
        // What was answered stands in the chat.
        Ok(ButtonAnswer::default())
    }

    /// Joins the group an invite in a message is for; what came of it, in
    /// words.
    async fn take_invite(
        &self,
        row: &MessageRow,
        invite: &GroupInviteMessage,
    ) -> Result<String, Error> {
        if expired(invite, view::now()) {
            return Err(Error::Unsupported("This invite has expired".into()));
        }
        let broken = || Error::Unsupported("This invite is broken".into());
        let group = invite.group_jid.as_deref().ok_or_else(broken)?;
        let code = invite.invite_code.as_deref().ok_or_else(broken)?;
        // Who invites: the group's admin who sent it.
        let admin = if row.sender.is_empty() {
            &row.chat
        } else {
            &row.sender
        };
        let name = lines([invite.group_name.as_ref()]).unwrap_or_else(|| "the group".into());
        let ends = invite.invite_expiration.unwrap_or(0);
        let joined = self.join_invited(group, code, ends, admin, &name).await?;
        Ok(if joined {
            format!("You joined {name}")
        } else {
            format!("Asked to join {name}: an admin has to let you in")
        })
    }
}

impl Accounts {
    pub async fn press_button(
        &self,
        id: &str,
        chat_id: &str,
        message_id: &str,
        button: &str,
    ) -> Result<ButtonAnswer, String> {
        let live = self.live(id).await?;
        let pressed = live
            .whatsapp
            .press_button(local(id, chat_id)?, message_id, button);
        pressed.await.map_err(|error| error.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::content;
    use crate::store::Store;
    use crate::{timers, Receipt};

    const CHAT: &str = "15552223333@s.whatsapp.net";

    fn row(body: &wa::Message, from_me: bool) -> MessageRow {
        MessageRow {
            chat: CHAT.into(),
            id: "B1".into(),
            sender: String::new(),
            from_me,
            ts: 10,
            receipt: Receipt::None,
            edited_text: None,
            deleted: false,
            server_id: None,
            body: codec::message_to_vec(body),
        }
    }

    fn shown(body: &wa::Message, from_me: bool) -> crate::Message {
        Store::memory()
            .write(|db| {
                db.ensure_chat(CHAT, ChatKind::Dialog)?;
                view::message(db, &row(body, from_me), ChatKind::Dialog)
            })
            .unwrap()
    }

    fn flow(
        name: &str,
        params: Value,
    ) -> interactive_message::native_flow_message::NativeFlowButton {
        let mut button = interactive_message::native_flow_message::NativeFlowButton::default();
        button.name = Some(name.into());
        button.button_params_json = Some(params.to_string());
        button
    }

    fn interactive(
        buttons: Vec<interactive_message::native_flow_message::NativeFlowButton>,
    ) -> InteractiveMessage {
        let mut body = interactive_message::Body::default();
        body.text = Some("How was it?".into());
        let mut flow = interactive_message::NativeFlowMessage::default();
        flow.buttons = buttons;
        let mut message = InteractiveMessage::default();
        message.body = MessageField::some(body);
        message.interactive_message = Some(Body::NativeFlowMessage(Box::new(flow)));
        message
    }

    #[test]
    fn the_newest_buttons_say_what_they_do() {
        let mut body = wa::Message::default();
        body.interactive_message = MessageField::some(interactive(vec![
            flow("quick_reply", json!({ "display_text": "Good", "id": "g1" })),
            flow(
                "cta_url",
                json!({ "display_text": "Site", "url": "https://shop.example" }),
            ),
            flow(
                "cta_copy",
                json!({ "display_text": "Code", "copy_code": "1234" }),
            ),
            flow("review_and_pay", json!({})),
            flow("send_location", json!({ "display_text": "Send place" })),
            flow(
                "single_select",
                json!({ "title": "Menu", "sections": [{ "rows": [
                    { "id": "r1", "title": "Tea", "description": "hot" },
                ]}]}),
            ),
            flow("unknown", json!("not an object")),
        ]));
        let message = shown(&body, false);
        assert_eq!(message.text, "How was it?");
        assert_eq!(message.unsupported, None);
        let buttons: Vec<_> = message.buttons.iter().flatten().collect();
        let texts: Vec<_> = buttons.iter().map(|b| b.text.as_str()).collect();
        assert_eq!(
            texts,
            ["Good", "Site", "Code", "Pay", "Send place", "Tea · hot"]
        );
        assert_eq!(buttons[0].does, ButtonDoes::Answer);
        assert_eq!(
            buttons[2].does,
            ButtonDoes::Copy {
                text: "1234".into()
            }
        );
        assert_eq!(buttons[3].does, ButtonDoes::Pay);
        assert!(matches!(buttons[4].does, ButtonDoes::Unavailable { .. }));

        // One's own are not answered.
        let own = shown(&body, true);
        assert!(own
            .buttons
            .iter()
            .flatten()
            .all(|b| b.does != ButtonDoes::Answer));

        let answer = placed(&body)[5].answer.clone().unwrap();
        let sent = answer.message(wa::ContextInfo::default());
        assert_eq!(content::text_of(&sent), "Tea");
        let sent = sent.interactive_response_message.as_option().unwrap();
        let Some(
            interactive_response_message::InteractiveResponseMessage::NativeFlowResponseMessage(
                flow,
            ),
        ) = &sent.interactive_response_message
        else {
            panic!("no answer");
        };
        assert_eq!(flow.name.as_deref(), Some("menu_options"));
        assert_eq!(flow.params_json.as_deref(), Some(r#"{"id":"r1"}"#));
    }

    #[test]
    fn plain_buttons_templates_and_lists_are_answered_in_kind() {
        let mut text = buttons_message::button::ButtonText::default();
        text.display_text = Some("Yes".into());
        let mut button = buttons_message::Button::default();
        button.button_id = Some("y".into());
        button.button_text = MessageField::some(text);
        let mut asks = ButtonsMessage::default();
        asks.content_text = Some("Come?".into());
        asks.footer_text = Some("The team".into());
        asks.header = Some(buttons_message::Header::ImageMessage(Box::default()));
        asks.buttons = vec![button];
        let mut body = wa::Message::default();
        body.buttons_message = MessageField::some(asks);
        let message = shown(&body, false);
        assert_eq!(message.text, "Come?\nThe team");
        assert_eq!(
            message.media.map(|media| media.kind),
            Some(crate::MediaKind::Photo)
        );

        let mut reply = wa::hydrated_template_button::HydratedQuickReplyButton::default();
        reply.display_text = Some("Stop".into());
        reply.id = Some("s".into());
        let mut quick = wa::HydratedTemplateButton::default();
        quick.index = Some(4);
        quick.hydrated_button = Some(HydratedButton::QuickReplyButton(Box::new(reply)));
        let mut rows = HydratedFourRowTemplate::default();
        rows.hydrated_content_text = Some("News".into());
        rows.hydrated_buttons = vec![quick];
        let mut template = wa::message::TemplateMessage::default();
        template.hydrated_template = MessageField::some(rows);
        let mut templated = wa::Message::default();
        templated.template_message = MessageField::some(template);
        assert_eq!(shown(&templated, false).text, "News");

        let mut choice = wa::message::list_message::Row::default();
        choice.title = Some("Tea".into());
        choice.row_id = Some("t".into());
        let mut section = wa::message::list_message::Section::default();
        section.rows = vec![choice];
        let mut list = ListMessage::default();
        list.description = Some("Choose".into());
        list.sections = vec![section];
        let mut listed = wa::Message::default();
        listed.list_message = MessageField::some(list);
        assert_eq!(shown(&listed, false).text, "Choose");

        for (body, said) in [(&body, "Yes"), (&templated, "Stop"), (&listed, "Tea")] {
            let answer = placed(body)[0].answer.clone().unwrap();
            let sent = answer.message(wa::ContextInfo::default());
            assert_eq!(content::text_of(&sent), said);
            // It goes into a chat with disappearing messages too.
            let sent = timers::put(sent, 86_400).unwrap();
            assert_eq!(sent.get_ephemeral_expiration(), Some(86_400));
        }
        let answer = placed(&templated)[0].answer.clone().unwrap();
        let sent = answer.message(wa::ContextInfo::default());
        let sent = sent.template_button_reply_message.as_option().unwrap();
        assert_eq!(sent.selected_index, Some(4));
    }

    #[test]
    fn an_invite_is_a_card_with_a_button_until_it_expires() {
        let mut asks = GroupInviteMessage::default();
        asks.group_name = Some("Hikers".into());
        asks.group_jid = Some("120363000000000000@g.us".into());
        asks.invite_code = Some("abc".into());
        asks.invite_expiration = Some(view::now() + 1_000);
        asks.caption = Some("Come along".into());
        let mut body = wa::Message::default();
        body.group_invite_message = MessageField::some(asks);
        let message = shown(&body, false);
        assert_eq!(message.text, "Group invite: Hikers");
        assert_eq!(message.buttons[0][0].text, "Join group");
        let card = message.about.unwrap();
        assert_eq!(
            (card.kind, card.text.as_str()),
            (CardKind::Invite, "Come along")
        );
        assert!(shown(&body, true).buttons.is_empty());

        let invite = body.group_invite_message.as_option_mut().unwrap();
        invite.invite_expiration = Some(1);
        let message = shown(&body, false);
        assert!(message.buttons.is_empty());
        assert_eq!(message.about.unwrap().locked, "This invite has expired");
    }
}
