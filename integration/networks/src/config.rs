//! The network half's test configuration: which saved accounts play A, B,
//! "A elsewhere" and the stranger, which chats are "the chat with B", and
//! what the scenarios' aliases name.
//!
//! # Layout
//!
//! Everything lives under one root, `~/.local/share/crm-chat-dev` (or
//! `$CRM_CHAT_TEST_ACCOUNTS`), one directory per network, next to the other
//! test secrets. Keep it private: the directories hold live sessions.
//!
//! ```text
//! ~/.local/share/crm-chat-dev/
//!   samples/                 sample files B and A send (optional, see below)
//!   <network>/               telegram, whatsapp, messenger, instagram, …
//!     network-half.json      this file's configuration (below)
//!     a/                     test account A's saved session: the data
//!                            directory the network's crate is built on
//!     b/                     test account B
//!     a2/                    a second session of A ("A elsewhere"), optional
//!     c/                     a third account that never wrote to A, optional
//!     login/                 made and wiped by the run for login scenarios
//! ```
//!
//! `network-half.json` (every key but `direct` may be left out):
//!
//! ```json
//! {
//!   "accounts": { "a": "a", "b": "b", "elsewhere": "a2", "third": "c" },
//!   "account_ids": { "a": "…", "b": "…" },
//!   "direct": {
//!     "plain": { "a": "<A's chat with B>", "b": "<B's chat with A>",
//!                "elsewhere": "<the same chat on A's second session>" },
//!     "encrypted": { "a": "…", "b": "…" }
//!   },
//!   "dialog_kinds": ["plain", "encrypted"],
//!   "names": { "b": "B as A's account shows B", "third": "…",
//!              "a": "A as the third account finds A (people scenarios)" },
//!   "mention": "@a_test",
//!   "aliases": { "Test group": "<the real group's title>",
//!                "Test channel": "…", "Test forum": "…", "Test topic": "…",
//!                "Test pack": "<a sticker pack's name; on WhatsApp its id>",
//!                ":test-custom-emoji:": "<text with a custom emoji>" },
//!   "links": { "Test channel": { "public": "https://t.me/…",
//!                                "post": "https://t.me/…/123",
//!                                "invite": "https://t.me/+…" },
//!              "broken_invite": "https://t.me/+AAAAAAAAAAAAAAAA" },
//!   "login": { "phone": "+31…", "password": "…", "code_chat": "Telegram",
//!              "window": "window-login.json", "password_phone": "+31…" },
//!   "allow_logout": false,
//!   "phones": { "b": "+31…" },
//!   "cannot": { "forums": "the accounts share no server with a forum" }
//! }
//! ```
//!
//! - `accounts` names the directories; `elsewhere` gives the run
//!   `secondSession`, `third` gives it `thirdAccount`. A directory is
//!   either the network crate's root (its accounts in subdirectories) or
//!   one account's own, as the crates' CLI examples save them (TikTok's
//!   `test-a`, `test-b`: `"accounts": {"a": "test-a", "b": "test-b"}`, the
//!   account ids then being the directory names); see
//!   `registry::accounts_root`.
//! - `account_ids`: the account id inside each directory; by default the
//!   first account `restore()` lists.
//! - `direct`: per dialog kind the run covers, the private chat between A and
//!   B on each side. `dialog_kinds` narrows the kinds the network has.
//! - WhatsApp: `a/`, `b/` may each be one linked device (`session.db` in
//!   it, as `crates/whatsapp/examples/cli.rs` links them); the runner reaches
//!   it as account `a` (`b`) of a root of its own (`registry.rs`). The
//!   `direct` chats are `a:<B's number>@s.whatsapp.net` and
//!   `b:<A's number>@s.whatsapp.net`.
//! - `aliases`: a group alias left out ("Test group"), when A has no group
//!   of that title either, is made by the run with A and B where the
//!   network has `groupAdmin`, and taken down when the network's runs end
//!   (`crate::groups`).
//! - Messenger: `a/`, `b/`, `a2/` are single accounts as
//!   `crates/messenger/examples/cli.rs` saves them (`session.json`); the
//!   `direct` chats are `a:e:<B's user id>` (encrypted) or `a:m:<…>`
//!   (plain), as its `chats` command lists them.
//! - Telegram: `a/`, `b/`, `a2/`, `c/` are TDLib databases (`td.binlog` in
//!   each), the account ids their names. Make them with
//!   `CRM_CHAT_TDLIB_DIR=<this directory> nix run .#login-test-account --
//!   a` (a phone number and Telegram's code) and, for "A elsewhere",
//!   `… -- elsewhere a a2` (approved from A: no code). The run needs
//!   `TG_ID` and `TG_HASH` (secretspec). The `direct` chats are
//!   `a:<B's user id>` and `b:<A's user id>` (a private chat's id is the
//!   user's).
//! - `phones.b`: B's phone number, for the contacts a network is asked
//!   about (`matchContacts`) and for finding B by it; by default the one B's
//!   own account shows.
//! - `cannot`: capabilities the network has and these accounts cannot show,
//!   each with the reason. Scenarios that need one are skipped, and the run
//!   prints the reason.
//! - `allow_logout`: the login scenarios log A out ("A logs out") and end
//!   sessions; only set it for a session that may be lost.
//! - `login.password_phone`: the number of an account with a two-step
//!   password (`password`), for "A's account has a password"; else `phone`.
//! - `login.email`: `{ "phone": "+31…", "address": "…", "code_file":
//!   "email-code.txt" }`, an account whose login asks for an e-mail address
//!   (`loginEmail`). Whoever reads the mailbox writes the code to the file
//!   while the run waits.
//! - `login.window`: a JSON `WindowLogin` (cookies of a logged-in browser)
//!   for "the login page hands back A's session".
//!
//! Samples (`samples/`): `photo.jpg`, `video.mp4`, `voice.ogg`,
//! `round.mp4`, `document.pdf`, `music.mp3`, `gif.mp4`, `sticker.webp`, and
//! `voice-<n>s.ogg` for a voice message of n seconds. A kind without a file
//! is sent as generated bytes (`samples/cover.jpg` of this crate for photos), which a strict network
//! may refuse.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use anyhow::{Context as _, Result};
use crm_chat_network::{vocabulary, DialogKind};
use serde::Deserialize;

/// The file in a network's directory.
pub const FILE: &str = "network-half.json";

/// The default root of the test accounts.
pub fn default_root() -> PathBuf {
    if let Some(root) = std::env::var_os("CRM_CHAT_TEST_ACCOUNTS") {
        return PathBuf::from(root);
    }
    let home = std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_default();
    home.join(".local/share/crm-chat-dev")
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Config {
    pub accounts: Accounts,
    pub account_ids: BTreeMap<String, String>,
    pub direct: BTreeMap<String, Direct>,
    pub dialog_kinds: Option<Vec<String>>,
    pub names: BTreeMap<String, String>,
    pub mention: String,
    pub aliases: BTreeMap<String, String>,
    pub links: BTreeMap<String, serde_json::Value>,
    pub login: Login,
    pub allow_logout: bool,
    /// The accounts' phone numbers by role (`b`), for "B's number"
    /// (`scenarios/match-contacts.feature`).
    pub phones: BTreeMap<String, String>,
    /// What the network can and these accounts cannot show, with the reason.
    pub cannot: BTreeMap<String, String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Accounts {
    pub a: String,
    pub b: String,
    pub elsewhere: Option<String>,
    pub third: Option<String>,
}

impl Default for Accounts {
    fn default() -> Self {
        Self {
            a: "a".into(),
            b: "b".into(),
            elsewhere: None,
            third: None,
        }
    }
}

/// The private chat of one dialog kind, on each side.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Direct {
    pub a: String,
    pub b: String,
    pub elsewhere: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Login {
    pub phone: Option<String>,
    pub password: Option<String>,
    pub password_phone: Option<String>,
    pub code_chat: Option<String>,
    pub window: Option<String>,
    pub email: Option<EmailLogin>,
}

/// An account whose login asks for an e-mail address, then sends its code
/// there.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EmailLogin {
    pub phone: String,
    pub address: String,
    /// The file (in the network's directory) the code is written to as it
    /// arrives.
    pub code_file: String,
}

/// A channel's links.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct ChannelLinks {
    pub public: Option<String>,
    pub post: Option<String>,
    pub invite: Option<String>,
}

impl Config {
    /// The configuration in `dir` (a network's directory).
    pub fn load(dir: &Path) -> Result<Self> {
        let path = dir.join(FILE);
        let text = std::fs::read_to_string(&path)
            .with_context(|| format!("reading {}", path.display()))?;
        Self::parse(&text).with_context(|| format!("in {}", path.display()))
    }

    pub fn parse(text: &str) -> Result<Self> {
        let config: Self = serde_json::from_str(text)?;
        for name in config.cannot.keys() {
            anyhow::ensure!(
                vocabulary::ALL.contains(&name.as_str())
                    || vocabulary::TEST_ONLY.contains(&name.as_str()),
                "cannot.{name} is not in the vocabulary"
            );
        }
        for (name, direct) in &config.direct {
            kind_of(name)?;
            anyhow::ensure!(
                !direct.a.is_empty() && !direct.b.is_empty(),
                "direct.{name} needs both a and b"
            );
        }
        Ok(config)
    }

    /// The kinds the run covers: those the network has, narrowed by
    /// `dialog_kinds`, each with a `direct` entry.
    pub fn kinds(&self, has: &[DialogKind]) -> Result<Vec<DialogKind>> {
        let wanted = match &self.dialog_kinds {
            Some(names) => names
                .iter()
                .map(|n| kind_of(n))
                .collect::<Result<Vec<_>>>()?,
            None => has.to_vec(),
        };
        let mut out = Vec::new();
        for kind in wanted {
            anyhow::ensure!(
                has.contains(&kind),
                "the network has no {} chats",
                name_of(kind)
            );
            anyhow::ensure!(
                self.direct.contains_key(name_of(kind)),
                "no direct.{} chat is configured",
                name_of(kind)
            );
            out.push(kind);
        }
        Ok(out)
    }

    pub fn direct(&self, kind: DialogKind) -> Option<&Direct> {
        self.direct.get(name_of(kind))
    }

    /// What an alias (`"Test group"`) names on this network: itself unless
    /// configured.
    pub fn alias(&self, name: &str) -> String {
        self.aliases
            .get(name)
            .cloned()
            .unwrap_or_else(|| name.to_owned())
    }

    /// A channel's links, by its alias.
    pub fn channel_links(&self, alias: &str) -> ChannelLinks {
        self.links
            .get(alias)
            .and_then(|value| serde_json::from_value(value.clone()).ok())
            .unwrap_or_default()
    }

    /// The link that leads nowhere: the configured one, or one of a network
    /// whose links lead to `hosts`.
    pub fn broken_invite(&self, hosts: &[&str]) -> String {
        let made = if hosts.contains(&"chat.whatsapp.com") {
            "https://chat.whatsapp.com/AAAAAAAAAAAAAAAAAAAAAA"
        } else if hosts.contains(&"discord.gg") {
            "https://discord.gg/AAAAAAAAAAAAAAAA"
        } else {
            "https://t.me/+AAAAAAAAAAAAAAAAAAAAAA"
        };
        self.links
            .get("broken_invite")
            .and_then(|value| value.as_str())
            .unwrap_or(made)
            .to_owned()
    }
}

/// `plain` / `encrypted`.
pub fn kind_of(name: &str) -> Result<DialogKind> {
    match name {
        "plain" => Ok(DialogKind::Plain),
        "encrypted" => Ok(DialogKind::Encrypted),
        other => anyhow::bail!("no dialog kind {other:?} (plain or encrypted)"),
    }
}

pub fn name_of(kind: DialogKind) -> &'static str {
    match kind {
        DialogKind::Plain => "plain",
        DialogKind::Encrypted => "encrypted",
    }
}

#[cfg(test)]
mod tests {
    use super::{Config, DialogKind};

    #[test]
    fn a_small_configuration_reads() {
        let config = Config::parse(
            r#"{"direct": {"plain": {"a": "a:1", "b": "b:1"}},
                "accounts": {"elsewhere": "a2"},
                "aliases": {"Test group": "QA group"},
                "links": {"Test channel": {"public": "https://t.me/x"}}}"#,
        )
        .expect("reads");
        assert_eq!(config.accounts.a, "a");
        assert_eq!(config.accounts.elsewhere.as_deref(), Some("a2"));
        assert_eq!(config.alias("Test group"), "QA group");
        assert_eq!(config.alias("Test pack"), "Test pack");
        assert_eq!(
            config.channel_links("Test channel").public.as_deref(),
            Some("https://t.me/x")
        );
        assert_eq!(
            config.kinds(&[DialogKind::Plain]).expect("kinds"),
            [DialogKind::Plain]
        );
        assert!(config
            .kinds(&[DialogKind::Plain, DialogKind::Encrypted])
            .is_err());
    }

    #[test]
    fn mistakes_are_refused() {
        assert!(Config::parse(r#"{"direct": {"secret": {"a": "x", "b": "y"}}}"#).is_err());
        assert!(Config::parse(r#"{"direct": {"plain": {"a": "x"}}}"#).is_err());
        assert!(Config::parse(r#"{"acounts": {}}"#).is_err());
        assert!(Config::parse(r#"{"cannot": {"flying": "no wings"}}"#).is_err());
        assert!(Config::parse(r#"{"cannot": {"forums": "no forum"}}"#).is_ok());
        let narrowed = Config::parse(
            r#"{"direct": {"plain": {"a": "x", "b": "y"}}, "dialog_kinds": ["encrypted"]}"#,
        )
        .expect("reads");
        assert!(narrowed.kinds(&[DialogKind::Plain]).is_err());
    }
}
