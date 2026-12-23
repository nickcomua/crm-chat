//! The commands of the newer capabilities, answered once for every shell:
//! the desktop's dispatcher (`desktop/src/dispatch.rs`) and the website's
//! worker (`crates/telegram-web`) both ask here, with the page's camelCase
//! arguments.

use serde::de::DeserializeOwned;
use serde::Serialize;
use serde_json::{Map, Value};

use crate::{vocabulary as v, Error, Network, Result};

/// The commands [`answer`] knows, without a network's prefix. The desktop's
/// `contract.rs` lists them too, as its `build.rs` cannot read this.
pub const COMMANDS: &[&str] = &[
    "write_rule",
    "set_role",
    "set_refused",
    "set_slow_mode",
    "hide_online",
    "transcribe",
    "speech_allowance",
];

/// The page's arguments.
pub struct Args<'a>(pub &'a Map<String, Value>);

impl Args<'_> {
    fn req<T: DeserializeOwned>(&self, key: &str) -> Result<T> {
        match self.0.get(key) {
            None | Some(Value::Null) => Err(Error::new(format!("missing required key {key}"))),
            Some(value) => serde_json::from_value(value.clone())
                .map_err(|error| Error::new(format!("invalid argument {key}: {error}"))),
        }
    }

    fn text(&self, key: &str) -> Result<String> {
        self.req(key)
    }
}

fn json<T: Serialize>(value: T) -> Result<Value> {
    serde_json::to_value(value).map_err(|error| Error::new(error.to_string()))
}

fn has<'a, T: ?Sized>(capability: Option<&'a T>, name: &str) -> Result<&'a T> {
    capability.ok_or_else(|| Error::unsupported(name))
}

/// Calls the trait for `command`; `None` when it is none of [`COMMANDS`].
pub async fn answer(
    n: &dyn Network,
    command: &str,
    args: &Map<String, Value>,
) -> Option<Result<Value>> {
    if COMMANDS.contains(&command) {
        Some(call(n, command, &Args(args)).await)
    } else {
        None
    }
}

async fn call(n: &dyn Network, command: &str, a: &Args<'_>) -> Result<Value> {
    let id = &a.text("id")?;
    let chat = || a.text("chatId");
    match command {
        "write_rule" => json(
            has(n.write_rules(), v::WRITE_RULES)?
                .write_rule(id, &chat()?)
                .await?,
        ),
        "set_role" => json(
            has(n.moderation(), v::MODERATION)?
                .set_role(id, &chat()?, &a.text("user")?, a.req("role")?)
                .await?,
        ),
        "set_refused" => json(
            has(n.moderation(), v::MODERATION)?
                .set_refused(id, &chat()?, &a.req::<Vec<_>>("refused")?)
                .await?,
        ),
        "set_slow_mode" => json(
            has(n.moderation(), v::MODERATION)?
                .set_slow_mode(id, &chat()?, a.req("seconds")?)
                .await?,
        ),
        "hide_online" => json(
            has(n.online_status(), v::HIDE_ONLINE)?
                .hide_online(id, &chat()?, a.req("hidden")?)
                .await?,
        ),
        "transcribe" => json(
            has(n.speech(), v::SPEECH_TO_TEXT)?
                .transcribe(id, &chat()?, &a.text("messageId")?)
                .await?,
        ),
        "speech_allowance" => json(
            has(n.speech(), v::SPEECH_TO_TEXT)?
                .speech_allowance(id)
                .await?,
        ),
        _ => Err(Error::new(format!("no such network command: {command}"))),
    }
}
