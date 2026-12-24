//! Bots: what is under and in their messages (components), pressing it, and
//! their slash commands. Discord calls both "interactions": they are posted
//! once, and how one ended comes over the Gateway, by its nonce. What the bot
//! answers is a message of its own.

use std::time::Duration;

use crm_chat_core::{BotCommand, BotMenu, ButtonDoes, CommandOption, Extras, MessageButton};
use http::Method;
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use tokio::sync::broadcast::error::RecvError;
use twilight_model::channel::message::component::{ButtonStyle, Component, SelectMenuType};
use twilight_model::channel::message::EmojiReactionType;

use crate::client::Client;
use crate::error::{Error, Result};
use crate::model::{guess_mime, LiveEvent, Media, MediaKind};
use crate::rest::WireMessage;
use crate::snowflake;

/// What a bot's message says until its answer is there.
pub const THINKING: &str = "Thinking…";

/// A bot has 3 s to answer; Discord says so itself when it did not.
const ANSWERS_WITHIN: Duration = Duration::from_secs(10);

const PRESS: u8 = 3;
const COMMAND: u8 = 2;

/// Buttons of a row of choices.
const CHOICES_IN_A_ROW: usize = 2;

/// What a press names besides the button: whose message it is under.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct App {
    pub id: String,
    pub flags: u64,
}

pub fn app_of(wire: &WireMessage) -> Option<App> {
    if wire.components.is_empty() {
        return None;
    }
    let app = wire.application_id.map(|id| id.to_string());
    Some(App {
        id: app.unwrap_or_else(|| wire.author.id.to_string()),
        flags: wire.flags.map_or(0, |flags| flags.bits()),
    })
}

/// What `press` sends, as the button's id: opaque to the page.
#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
struct Press {
    #[serde(rename = "t")]
    kind: u8,
    #[serde(rename = "c")]
    custom_id: String,
    /// The choice of a menu.
    #[serde(rename = "v", default, skip_serializing_if = "Option::is_none")]
    value: Option<String>,
}

impl Press {
    fn id(kind: u8, custom_id: &str, value: Option<&str>) -> String {
        let press = Self {
            kind,
            custom_id: custom_id.to_owned(),
            value: value.map(ToOwned::to_owned),
        };
        serde_json::to_string(&press).unwrap_or_default()
    }

    fn data(&self) -> Value {
        let mut data = json!({ "component_type": self.kind, "custom_id": self.custom_id });
        if let Some(value) = &self.value {
            data["type"] = self.kind.into();
            data["values"] = json!([value]);
        }
        data
    }
}

fn labelled(emoji: Option<&EmojiReactionType>, label: Option<&str>) -> String {
    let emoji = emoji.map(|emoji| match emoji {
        EmojiReactionType::Unicode { name } => name.clone(),
        EmojiReactionType::Custom { name, .. } => {
            format!(":{}:", name.as_deref().unwrap_or("emoji"))
        }
    });
    let parts = [emoji, label.map(ToOwned::to_owned)];
    let parts: Vec<String> = parts.into_iter().flatten().collect();
    parts.join(" ")
}

fn unavailable(reason: &str) -> ButtonDoes {
    ButtonDoes::Unavailable {
        reason: reason.to_owned(),
    }
}

fn button(found: &twilight_model::channel::message::component::Button) -> MessageButton {
    let does = match (&found.style, &found.url, &found.custom_id) {
        _ if found.disabled => unavailable("The bot has turned this button off"),
        (ButtonStyle::Premium, ..) => ButtonDoes::Pay,
        (_, Some(url), _) => ButtonDoes::Link { url: url.clone() },
        (_, None, Some(_)) => ButtonDoes::Answer,
        _ => unavailable("This button does nothing this app knows"),
    };
    let label = labelled(found.emoji.as_ref(), found.label.as_deref());
    MessageButton {
        id: Press::id(2, found.custom_id.as_deref().unwrap_or_default(), None),
        text: match does {
            ButtonDoes::Pay if label.is_empty() => "Buy".to_owned(),
            _ => label,
        },
        does,
    }
}

/// A menu with one thing to choose is a button for each choice; any other is
/// one button, which says why it cannot be used.
fn menu(
    found: &twilight_model::channel::message::component::SelectMenu,
) -> Vec<Vec<MessageButton>> {
    let kind = match found.kind {
        SelectMenuType::Text => 3,
        SelectMenuType::User => 5,
        SelectMenuType::Role => 6,
        SelectMenuType::Mentionable => 7,
        SelectMenuType::Channel => 8,
        _ => 0,
    };
    let options = found.options.as_deref().unwrap_or_default();
    let reason = if found.disabled {
        "The bot has turned this menu off"
    } else if kind != 3 || options.is_empty() {
        "This menu works only in Discord's own app"
    } else if found.min_values.is_some_and(|least| least > 1) {
        "This menu wants several choices at once, which works only in Discord's own app"
    } else {
        let choices: Vec<MessageButton> = options
            .iter()
            .map(|option| MessageButton {
                id: Press::id(kind, &found.custom_id, Some(&option.value)),
                text: labelled(option.emoji.as_ref(), Some(&option.label)),
                does: ButtonDoes::Answer,
            })
            .collect();
        return choices
            .chunks(CHOICES_IN_A_ROW)
            .map(<[MessageButton]>::to_vec)
            .collect();
    };
    let text = found.placeholder.clone();
    vec![vec![MessageButton {
        id: Press::id(kind, &found.custom_id, None),
        text: text.unwrap_or_else(|| "Choose…".to_owned()),
        does: unavailable(reason),
    }]]
}

/// What a bot built its message from: words, files and buttons.
#[derive(Debug, Default)]
pub struct Built {
    pub text: String,
    pub media: Vec<Media>,
    rows: Vec<Vec<MessageButton>>,
}

impl Built {
    pub fn of(components: &[Component]) -> Self {
        let mut built = Self::default();
        for component in components {
            built.add(component);
        }
        built
    }

    fn write(&mut self, text: &str) {
        if !self.text.is_empty() {
            self.text.push('\n');
        }
        self.text.push_str(text);
    }

    fn add(&mut self, component: &Component) {
        match component {
            Component::ActionRow(row) => {
                let mut buttons = Vec::new();
                for one in &row.components {
                    match one {
                        Component::Button(found) => buttons.push(button(found)),
                        other => self.add(other),
                    }
                }
                if !buttons.is_empty() {
                    self.rows.push(buttons);
                }
            }
            Component::Button(found) => self.rows.push(vec![button(found)]),
            Component::SelectMenu(found) => self.rows.extend(menu(found)),
            Component::Container(all) => all.components.iter().for_each(|one| self.add(one)),
            Component::Section(section) => {
                section.components.iter().for_each(|one| self.add(one));
                self.add(&section.accessory);
            }
            Component::TextDisplay(text) => self.write(&text.content),
            Component::MediaGallery(gallery) => {
                for item in &gallery.items {
                    let file = &item.media;
                    let number = |found: Option<Option<u32>>| found.flatten();
                    self.media.extend(picture(
                        &file.url,
                        file.content_type.as_deref(),
                        (number(file.width), number(file.height)),
                        item.spoiler == Some(true),
                    ));
                }
            }
            Component::Thumbnail(small) => {
                let file = &small.media;
                self.media.extend(picture(
                    &file.url,
                    file.content_type.as_deref(),
                    (file.width.flatten(), file.height.flatten()),
                    small.spoiler == Some(true),
                ));
            }
            // A file is among the message's attachments; the others are
            // lines and space, or only in forms.
            _ => {}
        }
    }

    pub fn extras(&self) -> Option<Box<Extras>> {
        Extras {
            buttons: self.rows.clone(),
            ..Extras::default()
        }
        .found()
    }

    pub fn is_empty(&self) -> bool {
        self.text.is_empty() && self.media.is_empty() && self.rows.is_empty()
    }
}

/// An address without what signs it.
fn bare(url: &str) -> &str {
    url.split(['?', '#']).next().unwrap_or(url)
}

/// Whether a file is one of those the message has as attachments.
pub fn is_among(file: &Media, files: &[Media]) -> bool {
    files
        .iter()
        .any(|known| bare(&known.url) == bare(&file.url))
}

fn picture(
    url: &str,
    mime: Option<&str>,
    (width, height): (Option<u32>, Option<u32>),
    spoiler: bool,
) -> Option<Media> {
    // "attachment://…": not filled in by Discord.
    if !url.starts_with("https://") {
        return None;
    }
    let filename = bare(url).rsplit('/').next().unwrap_or("picture").to_owned();
    let mime = mime.unwrap_or_else(|| guess_mime(&filename)).to_owned();
    let kind = match mime.split('/').next() {
        _ if mime == "image/gif" => MediaKind::Animation,
        Some("video") => MediaKind::Video,
        _ => MediaKind::Photo,
    };
    Some(Media {
        id: bare(url).to_owned(),
        kind,
        url: url.to_owned(),
        proxy_url: None,
        filename,
        mime,
        size: 0,
        width,
        height,
        duration_secs: None,
        waveform: Vec::new(),
        spoiler,
    })
}

/// How an interaction ended.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Outcome {
    Done,
    /// Discord's `reason_code`.
    Failed(i64),
    /// The bot wants a form filled in.
    Form(String),
}

/// What a dispatch says of an interaction: its nonce, and how it ended.
pub fn heard(event: &str, data: &Value) -> Option<LiveEvent> {
    let outcome = match event {
        "INTERACTION_SUCCESS" => Outcome::Done,
        "INTERACTION_FAILURE" => Outcome::Failed(data["reason_code"].as_i64().unwrap_or(1)),
        "INTERACTION_MODAL_CREATE" | "INTERACTION_IFRAME_MODAL_CREATE" => {
            Outcome::Form(data["title"].as_str().unwrap_or_default().to_owned())
        }
        _ => return None,
    };
    let nonce = data["nonce"].as_str()?.to_owned();
    Some(LiveEvent::Interaction { nonce, outcome })
}

fn told(outcome: Outcome) -> Result<()> {
    Err(Error::Told(match outcome {
        Outcome::Done => return Ok(()),
        Outcome::Failed(11) => "This is for adults only, which Discord does not let here".into(),
        Outcome::Failed(12 | 13 | 18) => "You may not use this here".into(),
        Outcome::Failed(_) => "The bot did not answer".into(),
        Outcome::Form(title) if title.is_empty() => {
            "The bot asks to fill in a form, which works only in Discord's own app".into()
        }
        Outcome::Form(title) => format!(
            "The bot asks to fill in the form “{title}”, which works only in Discord's own app"
        ),
    }))
}

/// Of a command: its place in a tree of `/config set`, and what it takes.
#[derive(Debug, Clone, PartialEq)]
pub struct Command {
    /// `/config set`.
    pub name: String,
    about: String,
    /// The option of the command, and of the group, it is in; outermost
    /// first: name and type.
    path: Vec<(String, u64)>,
    takes: Vec<Value>,
    /// All of it, as Discord has it.
    whole: Value,
}

const SUBCOMMAND: u64 = 1;
const GROUP: u64 = 2;

fn text_of<'a>(value: &'a Value, name: &str) -> &'a str {
    value[name].as_str().unwrap_or_default()
}

/// The name it is sent by: `name` may be a translation.
fn own_name(value: &Value) -> &str {
    value["name_default"]
        .as_str()
        .unwrap_or_else(|| text_of(value, "name"))
}

fn options(value: &Value) -> &[Value] {
    value["options"].as_array().map_or(&[], Vec::as_slice)
}

/// The slash commands of an index (`application-command-index`), those with
/// subcommands taken apart.
pub fn commands(index: &Value) -> Vec<Command> {
    let all = index["application_commands"].as_array();
    let mut found = Vec::new();
    for whole in all.into_iter().flatten() {
        let slash = whole["type"].as_u64().unwrap_or(1) == 1;
        let allowed = whole["permissions"]["user"].as_bool() != Some(false);
        if slash && allowed && !own_name(whole).is_empty() {
            let name = format!("/{}", own_name(whole));
            take_apart(whole, whole, name, Vec::new(), &mut found);
        }
    }
    found.sort_by(|one, other| one.name.cmp(&other.name));
    found
}

fn take_apart(
    whole: &Value,
    at: &Value,
    name: String,
    path: Vec<(String, u64)>,
    found: &mut Vec<Command>,
) {
    let parts = options(at);
    let kind = |part: &Value| part["type"].as_u64().unwrap_or(0);
    if parts
        .iter()
        .any(|part| matches!(kind(part), SUBCOMMAND | GROUP))
    {
        for part in parts {
            let own = own_name(part).to_owned();
            let mut deeper = path.clone();
            deeper.push((own.clone(), kind(part)));
            take_apart(whole, part, format!("{name} {own}"), deeper, found);
        }
        return;
    }
    found.push(Command {
        name,
        about: text_of(at, "description").to_owned(),
        path,
        takes: parts.to_vec(),
        whole: whole.clone(),
    });
}

impl Command {
    /// As the page lists it.
    pub fn shown(&self) -> BotCommand {
        let option = |option: &Value| CommandOption {
            name: own_name(option).to_owned(),
            about: text_of(option, "description").to_owned(),
            required: option["required"] == true,
            choices: option["choices"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|choice| text_of(choice, "name").to_owned())
                .collect(),
        };
        BotCommand {
            command: self.name.clone(),
            about: self.about.clone(),
            options: self.takes.iter().map(option).collect(),
        }
    }

    /// The data of an interaction for what was written after its name.
    pub fn filled(&self, rest: &str) -> Result<Value> {
        let mut filled = self.values(rest)?;
        for (name, kind) in self.path.iter().rev() {
            filled = vec![json!({ "type": kind, "name": name, "options": filled })];
        }
        let mut data = json!({
            "id": self.whole["id"],
            "version": self.whole["version"],
            "name": own_name(&self.whole),
            "type": 1,
            "options": filled,
            "application_command": self.whole,
            "attachments": [],
        });
        if self.whole["guild_id"].is_string() {
            data["guild_id"] = self.whole["guild_id"].clone();
        }
        Ok(data)
    }

    /// `user:@Ann reason:being loud`, each value up to the next name. Without
    /// a name, all of it is the first.
    fn values(&self, rest: &str) -> Result<Vec<Value>> {
        let rest = rest.trim();
        let mut starts: Vec<(usize, usize, &Value)> = Vec::new();
        for option in &self.takes {
            let named = format!("{}:", own_name(option));
            let at = rest.match_indices(&named).map(|(at, _)| at).find(|at| {
                // A name begins a word.
                rest[..*at]
                    .chars()
                    .next_back()
                    .is_none_or(char::is_whitespace)
            });
            if let Some(at) = at {
                starts.push((at, at + named.len(), option));
            }
        }
        starts.sort_by_key(|(at, ..)| *at);
        let mut given: Vec<(&Value, &str)> = Vec::new();
        match (starts.first(), self.takes.first()) {
            (None, Some(first)) if !rest.is_empty() => given.push((first, rest)),
            (None, None) if !rest.is_empty() => {
                return Err(Error::Told(format!("{} takes nothing more", self.name)));
            }
            (Some((at, ..)), _) if *at > 0 => {
                return Err(Error::Told(format!(
                    "{} does not know “{}”",
                    self.name,
                    rest[..*at].trim()
                )));
            }
            _ => {}
        }
        for (place, (_, from, option)) in starts.iter().enumerate() {
            let to = starts.get(place + 1).map_or(rest.len(), |next| next.0);
            given.push((option, rest[*from..to].trim()));
        }
        let missing: Vec<&str> = self
            .takes
            .iter()
            .filter(|option| option["required"] == true)
            .filter(|option| {
                !given
                    .iter()
                    .any(|(known, text)| known == option && !text.is_empty())
            })
            .map(own_name)
            .collect();
        if !missing.is_empty() {
            return Err(Error::Told(format!(
                "{} also needs {}",
                self.name,
                missing.join(", ")
            )));
        }
        given
            .into_iter()
            .filter(|(_, text)| !text.is_empty())
            .map(|(option, text)| {
                Ok(json!({
                    "type": option["type"],
                    "name": own_name(option),
                    "value": value_of(option, text)?,
                }))
            })
            .collect()
    }
}

/// A written value as the option takes it.
fn value_of(option: &Value, text: &str) -> Result<Value> {
    let name = own_name(option);
    let wrong = |wants: &str| Error::Told(format!("“{name}” wants {wants}"));
    if let Some(choices) = option["choices"].as_array().filter(|all| !all.is_empty()) {
        let called = |choice: &&Value| text_of(choice, "name").eq_ignore_ascii_case(text);
        let chosen = choices.iter().find(called);
        return chosen.map(|choice| choice["value"].clone()).ok_or_else(|| {
            let names: Vec<&str> = choices.iter().map(|one| text_of(one, "name")).collect();
            wrong(&format!("one of these: {}", names.join(", ")))
        });
    }
    // `<@1>`, `<@!1>`, `<@&1>`, `<#1>`.
    let mentioned = |marks: &[&str]| {
        let inside = text.strip_prefix('<')?.strip_suffix('>')?;
        let id = marks.iter().find_map(|mark| inside.strip_prefix(mark))?;
        let id = id.trim_start_matches('!');
        (!id.is_empty() && id.bytes().all(|digit| digit.is_ascii_digit())).then(|| id.into())
    };
    match option["type"].as_u64() {
        Some(3) => Ok(text.into()),
        Some(4) => {
            let number = text.parse::<i64>();
            number.map(Value::from).map_err(|_| wrong("a whole number"))
        }
        Some(5) => match text.to_lowercase().as_str() {
            "true" | "yes" | "on" => Ok(true.into()),
            "false" | "no" | "off" => Ok(false.into()),
            _ => Err(wrong("yes or no")),
        },
        Some(6) => mentioned(&["@"]).ok_or_else(|| wrong("a person, as @name")),
        Some(7) => mentioned(&["#"])
            .ok_or_else(|| wrong("a channel, which works only in Discord's own app")),
        Some(8) => {
            mentioned(&["@&"]).ok_or_else(|| wrong("a role, which works only in Discord's own app"))
        }
        Some(9) => mentioned(&["@&", "@"]).ok_or_else(|| wrong("a person, as @name")),
        Some(10) => {
            let number = text.parse::<f64>().ok().filter(|number| number.is_finite());
            number.map(Value::from).ok_or_else(|| wrong("a number"))
        }
        _ => Err(wrong("a file, which works only in Discord's own app")),
    }
}

/// The command a text begins with, and the rest: the longest one that fits.
pub fn called<'a>(all: &'a [Command], text: &'a str) -> Option<(&'a Command, &'a str)> {
    let fits = all.iter().filter_map(|command| {
        let rest = text.strip_prefix(&command.name)?;
        (rest.is_empty() || rest.starts_with(char::is_whitespace)).then_some((command, rest))
    });
    fits.max_by_key(|(command, _)| command.name.len())
}

/// Where an interaction is: a channel, and its server.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Place {
    pub channel: String,
    pub server: Option<String>,
}

impl Client {
    /// Presses a button, by its [`MessageButton::id`].
    pub async fn press(&self, place: &Place, message: &str, app: &App, button: &str) -> Result<()> {
        let press: Press = serde_json::from_str(button)
            .map_err(|_| Error::Told("The button is gone".to_owned()))?;
        let body = [
            ("application_id", app.id.as_str().into()),
            ("message_id", message.into()),
            ("message_flags", app.flags.into()),
            ("data", press.data()),
        ];
        self.interact(PRESS, place, body).await
    }

    /// The slash commands of a server, or of a chat outside one; asked for
    /// once in a while.
    pub async fn commands(&self, place: &Place) -> Result<Vec<Command>> {
        let (kind, id) = match &place.server {
            Some(server) => ("guilds", server),
            None => ("channels", &place.channel),
        };
        if let Some(index) = self.command_index.get(id) {
            return Ok(commands(&index));
        }
        let number = snowflake::parse_id(id)?;
        let index: Value = self
            .rest()
            .request_json(
                Method::GET,
                &format!("GET /{kind}/{number}/application-command-index"),
                &format!("/{kind}/{number}/application-command-index"),
                Option::<&()>::None,
                true,
            )
            .await?;
        self.command_index.keep(id, index.clone());
        Ok(commands(&index))
    }

    pub async fn run_command(&self, place: &Place, text: &str) -> Result<()> {
        let all = self.commands(place).await?;
        let (command, rest) = called(&all, text)
            .ok_or_else(|| Error::Told("No bot here has this command".to_owned()))?;
        let body = [
            ("application_id", command.whole["application_id"].clone()),
            ("data", command.filled(rest)?),
        ];
        self.interact(COMMAND, place, body).await
    }

    /// Posts an interaction, once, and waits for how it ended.
    async fn interact<const N: usize>(
        &self,
        kind: u8,
        place: &Place,
        more: [(&str, Value); N],
    ) -> Result<()> {
        let session = self.rest().session_snapshot().await;
        let session = session.and_then(|session| session.gateway_session_id);
        let nonce = snowflake::generate_nonce();
        let mut body = Map::from_iter([
            ("type".to_owned(), kind.into()),
            ("channel_id".to_owned(), place.channel.as_str().into()),
            ("session_id".to_owned(), session.into()),
            ("nonce".to_owned(), nonce.as_str().into()),
        ]);
        if let Some(server) = &place.server {
            body.insert("guild_id".to_owned(), server.as_str().into());
        }
        body.extend(more.map(|(name, value)| (name.to_owned(), value)));
        let mut events = self.events()?;
        self.rest()
            .request_empty(
                Method::POST,
                "POST /interactions",
                "/interactions",
                Some(&Value::Object(body)),
                true,
            )
            .await?;
        let ended = async {
            loop {
                match events.recv().await {
                    Ok(LiveEvent::Interaction { nonce: of, outcome }) if of == nonce => {
                        return outcome;
                    }
                    Ok(_) | Err(RecvError::Lagged(_)) => {}
                    Err(RecvError::Closed) => return Outcome::Done,
                }
            }
        };
        // Taken, and nothing said: what the bot does shows in the chat.
        told(
            tokio::time::timeout(ANSWERS_WITHIN, ended)
                .await
                .unwrap_or(Outcome::Done),
        )
    }
}

/// The menu of the page.
pub fn menu_of(all: &[Command]) -> BotMenu {
    BotMenu {
        commands: all.iter().map(Command::shown).collect(),
        ..BotMenu::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn built(json: Value) -> Built {
        let all: Vec<Component> = serde_json::from_value(json).expect("components");
        Built::of(&all)
    }

    fn does(button: &MessageButton) -> &ButtonDoes {
        &button.does
    }

    #[test]
    fn a_bots_buttons() {
        let built = built(json!([{"type": 1, "components": [
            {"type": 2, "style": 1, "label": "Yes", "custom_id": "y:1", "emoji": {"name": "👍"}},
            {"type": 2, "style": 5, "label": "Site", "url": "https://example.org"},
            {"type": 2, "style": 2, "label": "Old", "custom_id": "o", "disabled": true},
            {"type": 2, "style": 6, "sku_id": "7"}
        ]}]));
        let extras = built.extras().expect("buttons");
        let row = &extras.buttons[0];
        assert_eq!(row[0].text, "👍 Yes");
        assert_eq!(does(&row[0]), &ButtonDoes::Answer);
        let press: Press = serde_json::from_str(&row[0].id).expect("a press");
        assert_eq!(
            press.data(),
            json!({"component_type": 2, "custom_id": "y:1"})
        );
        let url = "https://example.org".to_owned();
        assert_eq!(does(&row[1]), &ButtonDoes::Link { url });
        assert!(matches!(does(&row[2]), ButtonDoes::Unavailable { .. }));
        assert_eq!(
            (row[3].text.as_str(), does(&row[3])),
            ("Buy", &ButtonDoes::Pay)
        );
    }

    #[test]
    fn a_menu_is_a_button_for_each_choice() {
        let menu = |more: Value| {
            let mut menu = json!({"type": 3, "custom_id": "m", "placeholder": "Colour", "options": [
                {"label": "Red", "value": "r"}, {"label": "Blue", "value": "b"},
                {"label": "Green", "value": "g"}
            ]});
            for (key, value) in more.as_object().expect("an object") {
                menu[key] = value.clone();
            }
            built(json!([{"type": 1, "components": [menu]}])).rows
        };
        let rows = menu(json!({}));
        assert_eq!(rows.iter().map(Vec::len).collect::<Vec<_>>(), [2, 1]);
        let press: Press = serde_json::from_str(&rows[1][0].id).expect("a press");
        let sent = json!({"component_type": 3, "type": 3, "custom_id": "m", "values": ["g"]});
        assert_eq!(press.data(), sent);
        for more in [
            json!({"min_values": 2, "max_values": 3}),
            json!({"disabled": true}),
        ] {
            let rows = menu(more);
            assert_eq!(rows[0][0].text, "Colour");
            assert!(matches!(does(&rows[0][0]), ButtonDoes::Unavailable { .. }));
        }
    }

    #[test]
    fn a_message_built_of_parts_has_its_words_and_pictures() {
        let built = built(json!([{"type": 17, "components": [
            {"type": 9, "components": [{"type": 10, "content": "# News"}],
             "accessory": {"type": 11, "media": {"url": "https://cdn.example/a.png?ex=1"}}},
            {"type": 14},
            {"type": 10, "content": "All of it"},
            {"type": 12, "items": [{"media": {"url": "attachment://b.png"}}]},
            {"type": 1, "components": [{"type": 2, "style": 1, "label": "More", "custom_id": "m"}]}
        ]}]));
        assert_eq!(built.text, "# News\nAll of it");
        assert_eq!(built.media.len(), 1);
        assert_eq!(built.media[0].filename, "a.png");
        assert_eq!(built.rows[0][0].text, "More");
        assert!(is_among(&built.media[0], &built.media));
    }

    fn index() -> Vec<Command> {
        commands(&json!({"applications": [], "application_commands": [
            {"id": "1", "application_id": "50", "version": "9", "type": 1, "name": "ban",
             "description": "Out", "guild_id": "7", "options": [
                {"type": 6, "name": "user", "description": "Who", "required": true},
                {"type": 3, "name": "reason", "description": "Why"},
                {"type": 4, "name": "days", "description": "How long",
                 "choices": [{"name": "A week", "value": 7}]}]},
            {"id": "2", "application_id": "50", "version": "9", "name": "réglage",
             "name_default": "config", "description": "", "options": [
                {"type": 2, "name": "words", "description": "", "options": [
                    {"type": 1, "name": "add", "description": "One more", "options": [
                        {"type": 3, "name": "word", "description": "", "required": true}]}]}]},
            {"id": "3", "application_id": "50", "version": "9", "type": 2, "name": "Report"},
            {"id": "4", "application_id": "50", "version": "9", "name": "secret",
             "description": "", "permissions": {"user": false}}
        ]}))
    }

    fn filled(text: &str) -> Result<Value> {
        let all = index();
        let (command, rest) = called(&all, text).expect("a command");
        command.filled(rest)
    }

    #[test]
    fn commands_are_listed_with_what_they_take() {
        let menu = menu_of(&index());
        let names: Vec<_> = menu
            .commands
            .iter()
            .map(|one| one.command.as_str())
            .collect();
        assert_eq!(names, ["/ban", "/config words add"]);
        let ban = &menu.commands[0].options;
        assert!(ban[0].required && !ban[1].required);
        assert_eq!(ban[2].choices, ["A week"]);
    }

    #[test]
    fn a_written_command_is_filled_in() {
        let ban = filled("/ban user:<@!30> days:a week reason:too loud").expect("filled");
        assert_eq!(ban["guild_id"], "7");
        assert_eq!(
            ban["options"],
            json!([
                {"type": 6, "name": "user", "value": "30"},
                {"type": 4, "name": "days", "value": 7},
                {"type": 3, "name": "reason", "value": "too loud"}
            ])
        );
        // Alone, the first needs no name; a command in a group is nested.
        assert_eq!(
            filled("/ban <@30>").expect("filled")["options"][0]["value"],
            "30"
        );
        let add = filled("/config words add hello there").expect("filled");
        assert_eq!(add["name"], "config");
        assert_eq!(
            add["options"],
            json!([{"type": 2, "name": "words", "options": [{"type": 1, "name": "add",
                "options": [{"type": 3, "name": "word", "value": "hello there"}]}]}])
        );
    }

    #[test]
    fn what_is_wrong_with_a_command_is_said() {
        let said = |text: &str| filled(text).expect_err("wrong").to_string();
        assert!(said("/ban").contains("needs user"));
        assert!(said("/ban user:Ann").contains("a person"));
        assert!(said("/ban user:<@30> days:9").contains("A week"));
        assert!(said("/ban now user:<@30>").contains("now"));
        assert!(called(&index(), "/bank").is_none());
        assert!(called(&index(), "/secret").is_none());
    }

    #[test]
    fn how_it_ended_is_heard_by_its_nonce() {
        let of = |event: &str, data: Value| match heard(event, &data) {
            Some(LiveEvent::Interaction { nonce, outcome }) => (nonce, told(outcome)),
            other => panic!("{other:?}"),
        };
        let (nonce, ended) = of("INTERACTION_SUCCESS", json!({"id": "1", "nonce": "5"}));
        assert!(nonce == "5" && ended.is_ok());
        let failed = json!({"id": "1", "nonce": "5", "reason_code": 2});
        assert!(of("INTERACTION_FAILURE", failed).1.is_err());
        let form = json!({"nonce": "5", "title": "Report"});
        let form = of("INTERACTION_MODAL_CREATE", form).1.expect_err("a form");
        assert!(form.to_string().contains("Report"));
        assert_eq!(heard("INTERACTION_SUCCESS", &json!({"nonce": null})), None);
        assert_eq!(heard("MESSAGE_CREATE", &json!({"nonce": "5"})), None);
    }
}
