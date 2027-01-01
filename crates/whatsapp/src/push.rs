//! Push notifications, for the Android app (`docs/plans/android.md`,
//! "Notifications").
//!
//! The app gets a Web Push address from a UnifiedPush distributor (Sunup)
//! and hands it here. WhatsApp is told as WhatsApp Web tells it a browser's
//! address: an IQ in `urn:xmpp:whatsapp:push` holding a `config` with the
//! platform `web`, the endpoint and the keys (whatsmeow's `WebPushConfig`).
//! WhatsApp then sends the account's pushes to that address; a push only
//! wakes the app, which connects the account and reads what came.
//!
//! The address is kept in the account's directory (`push.json`), beside the
//! one WhatsApp was last given, so that an account that connects later
//! registers it, and a reconnect does not send it again. Forgetting one
//! only stops this client from registering it: WhatsApp Web has a request
//! that takes an address back (`clear`), which is not sent here.

use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use base64::Engine;
use crm_chat_core::{PushAddress, WebPushAddress};
use serde::{Deserialize, Serialize};
use whatsapp_rust::prelude::Client;
use whatsapp_rust::request::InfoQuery;
use whatsapp_rust::serde_json;
use whatsapp_rust::wacore_binary::{Node, NodeContent};
use whatsapp_rust::NodeBuilder;

use crate::page::Accounts;
use crate::session::Inner;

const ADDRESS_FILE: &str = "push.json";
const NAMESPACE: &str = "urn:xmpp:whatsapp:push";
/// The language and country the address is registered with, as WhatsApp Web
/// sends the browser's: what whatsapp-rust says when it connects.
const LANGUAGE: &str = "en";
const COUNTRY: &str = "US";
/// How long WhatsApp may take to answer the registration.
const REGISTER_TIMEOUT: Duration = Duration::from_secs(20);

/// What `push.json` holds.
#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Saved {
    /// Where the account's pushes are to go.
    address: Option<WebPushAddress>,
    /// The address WhatsApp was last given.
    registered: Option<WebPushAddress>,
}

impl Saved {
    /// The address to give WhatsApp: one it has not been given yet.
    fn to_register(&self) -> Option<&WebPushAddress> {
        self.address
            .as_ref()
            .filter(|address| self.registered.as_ref() != Some(*address))
    }
}

fn load(directory: &Path) -> Saved {
    std::fs::read_to_string(directory.join(ADDRESS_FILE))
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default()
}

fn save(directory: &Path, saved: &Saved) -> Result<(), String> {
    let text =
        serde_json::to_string(saved).map_err(|_| "could not save the push address".to_owned())?;
    crm_chat_network::whole::write(&directory.join(ADDRESS_FILE), text.as_bytes())
        .map_err(|_| "could not save the push address".to_owned())
}

/// A key as the UnifiedPush connector gives it (base64url, no padding) in
/// the standard alphabet with padding, as WhatsApp Web sends it.
fn standard_base64(key: &str) -> Option<String> {
    let bytes = base64::engine::general_purpose::URL_SAFE_NO_PAD
        .decode(key.trim_end_matches('='))
        .ok()?;
    (!bytes.is_empty()).then(|| base64::engine::general_purpose::STANDARD.encode(bytes))
}

/// The `config` node of the registration.
fn config_node(address: &WebPushAddress) -> Result<Node, String> {
    let auth =
        standard_base64(&address.auth).ok_or("the push address's auth key is not base64url")?;
    let p256dh =
        standard_base64(&address.p256dh).ok_or("the push address's p256dh key is not base64url")?;
    let config = NodeBuilder::new("config")
        .attr("platform", "web")
        .attr("endpoint", address.endpoint.as_str())
        .attr("auth", auth)
        .attr("p256dh", p256dh)
        .attr("lg", LANGUAGE)
        .attr("lc", COUNTRY);
    // What to push, one bit each: 1 messages, 2 calls. WhatsApp Web leaves
    // it out unless a switch of its server's is on.
    #[cfg(feature = "testing")]
    if let Ok(preferences) = std::env::var("CRM_CHAT_PUSH_PREFERENCES") {
        return Ok(config.attr("push_preferences", preferences).build());
    }
    Ok(config.build())
}

/// Gives WhatsApp the address.
async fn register(client: &Client, address: &WebPushAddress) -> Result<(), String> {
    let config = config_node(address)?;
    let query = InfoQuery::set_ref(
        NAMESPACE,
        whatsapp_rust::jid_utils::server_jid(),
        Some(NodeContent::Nodes(vec![config])),
    )
    .with_timeout(REGISTER_TIMEOUT);
    client
        .send_iq(query)
        .await
        .map(|_| ())
        .map_err(|error| error.to_string())
}

/// WhatsApp's push settings: the public key its Web Pushes are signed with
/// (`webserverkey`), which WhatsApp Web asks for before it subscribes.
#[cfg(feature = "testing")]
async fn stored(client: &Client) -> Result<Node, String> {
    let query = InfoQuery::get_ref(
        NAMESPACE,
        whatsapp_rust::jid_utils::server_jid(),
        Some(NodeContent::Nodes(vec![
            NodeBuilder::new("settings").build()
        ])),
    )
    .with_timeout(REGISTER_TIMEOUT);
    client
        .send_iq(query)
        .await
        .map(|answer| answer.to_owned_node())
        .map_err(|error| error.to_string())
}

/// A node's shape for a log, with each value only compared to what `sent`
/// has under the same name: addresses and keys stay out of it.
#[cfg(feature = "testing")]
fn against(node: &Node, sent: &Node) -> String {
    const PLAIN: [&str; 4] = ["platform", "type", "version", "code"];
    let mut out = format!("<{}", node.tag);
    for (name, value) in node.attrs.iter() {
        let value = value.as_str();
        let ours = sent.attrs.iter().find(|(known, _)| *known == name);
        let said = match ours {
            Some((_, ours)) if ours.as_str() == value => "as sent".to_owned(),
            _ if PLAIN.contains(&name.as_ref()) => value.into_owned(),
            Some(_) => format!("{} characters, NOT as sent", value.len()),
            None => format!("{} characters", value.len()),
        };
        out.push_str(&format!(" {name}=[{said}]"));
    }
    out.push('>');
    match &node.content {
        Some(NodeContent::Nodes(children)) => {
            for child in children {
                out.push_str(&against(child, sent));
            }
        }
        Some(_) => out.push_str("(content)"),
        None => {}
    }
    out
}

/// One registration at a time, so the connect hook and a new address do not
/// both write `push.json` from what each read before.
static REGISTERING: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

/// Registers the saved address with WhatsApp unless it was already, and
/// keeps that it was.
async fn register_saved(directory: &Path, client: &Client) -> Result<(), String> {
    let _one = REGISTERING.lock().await;
    let mut saved = load(directory);
    let Some(address) = saved.to_register().cloned() else {
        return Ok(());
    };
    register(client, &address).await?;
    saved.registered = Some(address);
    save(directory, &saved)
}

/// A new linked device: WhatsApp has not been given the address for it.
pub(crate) fn forget_registration(directory: &Path) {
    let mut saved = load(directory);
    if saved.registered.take().is_some() {
        let _ = save(directory, &saved);
    }
}

/// For an account that has just connected: its address, if WhatsApp does not
/// have it yet. In the background, as the connection's other requests.
pub(crate) fn on_connected(inner: &Arc<Inner>, client: &Arc<Client>) {
    if load(&inner.dir).to_register().is_none() {
        return;
    }
    let directory = inner.dir.clone();
    let client = client.clone();
    tokio::spawn(async move {
        if let Err(error) = register_saved(&directory, &client).await {
            log::warn!("whatsapp: push registration: {error}");
        }
    });
}

impl Accounts {
    /// Where account `id`'s pushes go; `None` forgets it. Saved in the
    /// account's folder (`push.json`); registered with WhatsApp now if the
    /// account is connected, else when it next connects.
    pub async fn set_push_address(
        &self,
        id: &str,
        address: Option<PushAddress>,
    ) -> Result<(), String> {
        let address = PushAddress::web_push_only(address, "WhatsApp")?;
        let directory = self.account_dir(id)?;
        if !directory.is_dir() {
            return Err("no such account".into());
        }
        {
            let _one = REGISTERING.lock().await;
            let mut saved = load(&directory);
            if address.is_none() {
                return match std::fs::remove_file(directory.join(ADDRESS_FILE)) {
                    Ok(()) => Ok(()),
                    Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
                    Err(_) => Err("could not forget the push address".into()),
                };
            }
            if saved.address == address {
                // Nothing new; a connect registers it if it is not yet.
                if saved.to_register().is_none() {
                    return Ok(());
                }
            } else {
                saved.address = address;
                save(&directory, &saved)?;
            }
        }
        let Some(client) = self.connected_client(id).await else {
            return Ok(());
        };
        // Saved either way: a failure here is tried again at the next connect.
        if let Err(error) = register_saved(&directory, &client).await {
            log::warn!("whatsapp: push registration: {error}");
        }
        Ok(())
    }
}

#[cfg(feature = "testing")]
impl Accounts {
    /// What WhatsApp keeps as connected account `id`'s push address, beside
    /// the one in `push.json`, without showing either.
    pub async fn stored_push_address(&self, id: &str) -> Result<String, String> {
        let client = self
            .connected_client(id)
            .await
            .ok_or("the account is not connected")?;
        let saved = load(&self.account_dir(id)?);
        let sent = match &saved.registered {
            Some(address) => config_node(address)?,
            None => NodeBuilder::new("config").build(),
        };
        Ok(against(&stored(&client).await?, &sent))
    }

    /// The server's switches with `codes`, as WhatsApp answers them for
    /// connected account `id`: the code and its value.
    pub async fn server_switches(
        &self,
        id: &str,
        codes: &[u32],
    ) -> Result<Vec<(u32, String)>, String> {
        let client = self
            .connected_client(id)
            .await
            .ok_or("the account is not connected")?;
        let query = InfoQuery::get_ref(
            "abt",
            whatsapp_rust::jid_utils::server_jid(),
            Some(NodeContent::Nodes(vec![NodeBuilder::new("props")
                .attr("protocol", "1")
                .build()])),
        )
        .with_timeout(REGISTER_TIMEOUT);
        let answer = client
            .send_iq(query)
            .await
            .map_err(|error| error.to_string())?
            .to_owned_node();
        let mut found = Vec::new();
        let props = answer.get_optional_child("props");
        if let Some(NodeContent::Nodes(all)) = props.and_then(|props| props.content.as_ref()) {
            log::info!("whatsapp: the server named {} switches", all.len());
            for prop in all {
                let mut attrs = prop.attrs();
                let code = attrs
                    .optional_string("config_code")
                    .and_then(|code| code.parse().ok());
                let value = attrs.optional_string("config_value");
                if let (Some(code), Some(value)) = (code, value) {
                    if codes.contains(&code) {
                        found.push((code, value.into_owned()));
                    }
                }
            }
        }
        Ok(found)
    }

    /// Tells WhatsApp that connected account `id` is in the background
    /// (`passive`) or not.
    pub async fn set_passive(&self, id: &str, passive: bool) -> Result<(), String> {
        let client = self
            .connected_client(id)
            .await
            .ok_or("the account is not connected")?;
        client
            .set_passive(passive)
            .await
            .map_err(|error| error.to_string())
    }

    /// Gives WhatsApp a `config` node made of `attributes`, and what it
    /// answers, without showing either.
    pub async fn register_push_config(
        &self,
        id: &str,
        attributes: Vec<(&'static str, String)>,
    ) -> Result<String, String> {
        let client = self
            .connected_client(id)
            .await
            .ok_or("the account is not connected")?;
        let mut config = NodeBuilder::new("config");
        for (name, value) in attributes {
            config = config.attr(name, value);
        }
        let config = config.build();
        let query = InfoQuery::set_ref(
            NAMESPACE,
            whatsapp_rust::jid_utils::server_jid(),
            Some(NodeContent::Nodes(vec![config.clone()])),
        )
        .with_timeout(REGISTER_TIMEOUT);
        client
            .send_iq(query)
            .await
            .map(|answer| against(&answer.to_owned_node(), &config))
            .map_err(|error| error.to_string())
    }

    /// The key WhatsApp signs its Web Pushes with, base64url.
    pub async fn push_server_key(&self, id: &str) -> Result<String, String> {
        let client = self
            .connected_client(id)
            .await
            .ok_or("the account is not connected")?;
        let answer = stored(&client).await?;
        answer
            .get_optional_child("settings")
            .and_then(|settings| settings.attrs().optional_string("webserverkey"))
            .map(|key| key.trim_end_matches('=').to_owned())
            .ok_or_else(|| "WhatsApp named no key".to_owned())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(feature = "testing")]
    #[test]
    fn a_stored_address_is_compared_without_being_shown() {
        let sent = config_node(&address("https://push.example/secret")).unwrap();
        let other = config_node(&address("https://push.example/other")).unwrap();
        let answer = NodeBuilder::new("iq")
            .attr("from", "someone")
            .children([other])
            .build();
        let shown = against(&answer, &sent);
        assert!(shown.contains("platform=[as sent]"), "{shown}");
        assert!(
            shown.contains("endpoint=[26 characters, NOT as sent]"),
            "{shown}"
        );
        assert!(shown.contains("auth=[as sent]"), "{shown}");
        assert!(
            !shown.contains("push.example") && !shown.contains("someone"),
            "{shown}"
        );
    }

    /// A P-256 key (65 bytes) and an auth secret (16), base64url without
    /// padding as the connector gives them; both hold `-` and `_`.
    fn address(endpoint: &str) -> WebPushAddress {
        let url = base64::engine::general_purpose::URL_SAFE_NO_PAD;
        let mut key = vec![4, 0xfb, 0xff];
        key.extend(0..62);
        let mut auth = vec![0xfb, 0xff];
        auth.extend(0..14);
        WebPushAddress {
            endpoint: endpoint.into(),
            p256dh: url.encode(key),
            auth: url.encode(auth),
        }
    }

    fn directory(name: &str) -> std::path::PathBuf {
        let directory = std::env::temp_dir().join(format!(
            "crm-chat-whatsapp-push-{name}-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&directory);
        std::fs::create_dir_all(&directory).unwrap();
        directory
    }

    #[test]
    fn keys_go_from_base64url_to_padded_standard_base64() {
        assert_eq!(standard_base64("-_8").as_deref(), Some("+/8="));
        assert_eq!(standard_base64("-_8=").as_deref(), Some("+/8="));
        assert_eq!(standard_base64("AAEC").as_deref(), Some("AAEC"));
        assert_eq!(standard_base64("not base64!"), None);
        assert_eq!(standard_base64(""), None);
    }

    #[test]
    fn the_config_node_is_whatsapp_webs() {
        let address = address("https://updates.push.services.mozilla.com/wpush/v1/abc");
        let node = config_node(&address).unwrap();
        assert_eq!(node.tag, "config");
        assert!(node.content.is_none());
        let mut attrs = node.attrs();
        assert_eq!(attrs.optional_string("platform").as_deref(), Some("web"));
        assert_eq!(
            attrs.optional_string("endpoint").as_deref(),
            Some(address.endpoint.as_str())
        );
        let auth = attrs.optional_string("auth").unwrap().into_owned();
        let p256dh = attrs.optional_string("p256dh").unwrap().into_owned();
        assert!(auth.starts_with("+/8") && auth.ends_with("=="), "{auth}");
        let standard = base64::engine::general_purpose::STANDARD;
        assert_eq!(standard.decode(&auth).unwrap().len(), 16);
        let key = standard.decode(&p256dh).unwrap();
        assert_eq!(key.len(), 65);
        assert_eq!(key[0], 4, "an uncompressed P-256 point");
        assert_eq!(attrs.optional_string("lg").as_deref(), Some("en"));
        assert_eq!(attrs.optional_string("lc").as_deref(), Some("US"));
        assert_eq!(node.attrs.len(), 6);
    }

    #[test]
    fn a_bad_key_is_not_sent() {
        let mut bad = address("https://push.example/1");
        bad.auth = "%%".into();
        assert!(config_node(&bad).is_err());
    }

    #[test]
    fn only_a_new_address_is_registered() {
        let first = address("https://push.example/1");
        let second = address("https://push.example/2");
        let mut saved = Saved::default();
        assert_eq!(saved.to_register(), None, "no address");
        saved.address = Some(first.clone());
        assert_eq!(saved.to_register(), Some(&first), "never registered");
        saved.registered = Some(first.clone());
        assert_eq!(saved.to_register(), None, "a reconnect sends nothing");
        saved.address = Some(second.clone());
        assert_eq!(saved.to_register(), Some(&second), "a new address");
        saved.address = None;
        assert_eq!(saved.to_register(), None, "forgotten");
    }

    #[test]
    fn what_ends_after_the_removal_does_not_bring_the_account_back() {
        let account = directory("removed");
        crate::make_folder(&account.join("files")).unwrap();
        assert!(account.join("files").is_dir());
        std::fs::remove_dir_all(&account).unwrap();
        assert!(crate::make_folder(&account.join("files")).is_err());
        assert!(save(&account, &Saved::default()).is_err());
        assert!(!account.exists());
    }

    #[test]
    fn push_json_is_read_back_as_saved() {
        let directory = directory("saved");
        assert_eq!(load(&directory), Saved::default());
        let saved = Saved {
            address: Some(address("https://push.example/2")),
            registered: Some(address("https://push.example/1")),
        };
        save(&directory, &saved).unwrap();
        assert_eq!(load(&directory), saved);
        // A save that fails leaves the old file whole.
        let taken = directory.join(format!("{ADDRESS_FILE}.{}.tmp", std::process::id()));
        std::fs::create_dir(&taken).unwrap();
        assert!(save(&directory, &Saved::default()).is_err());
        assert_eq!(load(&directory), saved);
        std::fs::remove_dir(&taken).unwrap();
        std::fs::write(directory.join(ADDRESS_FILE), "not json").unwrap();
        assert_eq!(load(&directory), Saved::default(), "a broken file is none");
        std::fs::remove_dir_all(&directory).unwrap();
    }

    #[tokio::test]
    async fn an_address_is_kept_for_an_account_that_is_not_open_and_forgotten() {
        let root = directory("accounts");
        let accounts = Accounts::new(&root);
        let first = address("https://push.example/1");
        assert!(accounts
            .set_push_address("missing", Some(first.clone().into()))
            .await
            .is_err());
        assert!(accounts.set_push_address("../x", None).await.is_err());
        std::fs::create_dir_all(root.join("one")).unwrap();
        accounts
            .set_push_address("one", Some(first.clone().into()))
            .await
            .unwrap();
        let saved = load(&root.join("one"));
        assert_eq!(saved.address, Some(first.clone()));
        assert_eq!(saved.registered, None, "registered when it connects");
        accounts.set_push_address("one", None).await.unwrap();
        assert!(!root.join("one").join(ADDRESS_FILE).exists());
        accounts.set_push_address("one", None).await.unwrap();
        std::fs::remove_dir_all(&root).unwrap();
    }
}
