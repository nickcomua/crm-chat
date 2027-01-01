//! Push notifications on Android (`docs/plans/android.md`, "Notifications"):
//! where an account's pushes go.
//!
//! The app gets a Web Push address from a UnifiedPush distributor (Sunup)
//! and hands it here. Facebook is told as its web page tells it of a
//! browser's service worker: a form POST to `/push/register/service_worker/`
//! (as mautrix-meta's `RegisterPushNotifications` sends it). Meta encrypts
//! its pushes as `aesgcm`. That form covers chats that are not end-to-end
//! encrypted; encrypted chats push only to an address their own connection
//! was given (`E2ee::register_push`, the IQ WhatsApp Web sends), so both
//! are told. A push wakes the app, which connects the account and reads
//! what came.
//!
//! The address is kept in the account's folder (`push.json`) with the one
//! last registered, so that an account that is not connected yet registers
//! it when it connects, and a reconnect does not send it again. Facebook
//! has no request to take an address back: `None` forgets it here only.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use crm_chat_core::{PushAddress, WebPushAddress};
use serde::{Deserialize, Serialize};

use crate::diag::diag;
use crate::meta::graphql::GraphQl;
use crate::meta::http::Http;
use crate::page::{valid_id, Accounts};
use crate::store::write_private;
use crate::{Client, Error, Session};

pub(crate) const FILE: &str = "push.json";
/// The web page's application id for push (mautrix-meta's `app_id`).
const APP_ID: &str = "1443096165982425";
const PATH: &str = "/push/register/service_worker/";
/// What Facebook puts before a JSON answer so that it does not run as a
/// script.
const ANTI_JS: &str = "for (;;);";
/// The `x-asbd-id` the page sends (as `meta::graphql` does).
const ASBD_ID: &str = "359341";
/// Facebook's "log in again" error.
const PLEASE_LOG_IN: i64 = 1357001;

/// One registration, or one change of `push.json`, at a time: a
/// registration that ends after a new address was saved must not write the
/// old one back.
static ONE_AT_A_TIME: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

/// `push.json`: the address, and the one Facebook was last given.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Saved {
    address: WebPushAddress,
    #[serde(default)]
    registered: Option<WebPushAddress>,
    /// Whether the encrypted chats were given it too (registrations
    /// before they were have this unset, and are sent again).
    #[serde(default)]
    encrypted: bool,
}

impl Saved {
    fn load(dir: &Path) -> Option<Self> {
        let bytes = std::fs::read(dir.join(FILE)).ok()?;
        serde_json::from_slice(&bytes).ok()
    }

    fn save(&self, dir: &Path) -> Result<(), Error> {
        let bytes = serde_json::to_vec_pretty(self).expect("an address serializes");
        write_private(&dir.join(FILE), &bytes)
    }

    /// The address, when Facebook has not been given it yet.
    fn to_register(&self) -> Option<&WebPushAddress> {
        Some(&self.address)
            .filter(|address| !self.encrypted || self.registered.as_ref() != Some(*address))
    }
}

impl Accounts {
    /// Where account `id`'s pushes go; `None` forgets it. Saved in the
    /// account's folder (`push.json`); registered with Meta now if the
    /// account is connected, else when it next connects.
    pub async fn set_push_address(
        &self,
        id: &str,
        address: Option<PushAddress>,
    ) -> Result<(), String> {
        let address = PushAddress::web_push_only(address, "Messenger")?;
        valid_id(id)?;
        let dir = self.dir(id);
        if !Session::path(&dir).is_file() {
            return Err("no such account".into());
        }
        {
            let _one = ONE_AT_A_TIME.lock().await;
            let Some(address) = address else {
                return match std::fs::remove_file(dir.join(FILE)) {
                    Ok(()) => Ok(()),
                    Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
                    Err(_) => Err("could not forget the push address".into()),
                };
            };
            let old = Saved::load(&dir);
            Saved {
                address,
                registered: old.as_ref().and_then(|saved| saved.registered.clone()),
                encrypted: old.is_some_and(|saved| saved.encrypted),
            }
            .save(&dir)
            .map_err(|error| {
                diag!("push: could not keep the address: {}", error.reason());
                "could not save the push address".to_owned()
            })?;
        }
        let Some(client) = self.connected_client(id).await else {
            return Ok(());
        };
        register_saved(&dir, &client).await.map_err(|error| {
            format!(
                "Messenger did not take the push address ({}).",
                error.reason()
            )
        })
    }
}

/// A new login: its session has not been given the address.
pub(crate) async fn forget_registration(dir: &Path) {
    let _one = ONE_AT_A_TIME.lock().await;
    if let Some(mut saved) = Saved::load(dir) {
        saved.registered = None;
        saved.encrypted = false;
        let _ = saved.save(dir);
    }
}

/// A connection stands: the saved address goes to Facebook, unless it
/// already has it.
pub(crate) fn on_connect(dir: PathBuf, client: Arc<Client>) {
    if !Saved::load(&dir).is_some_and(|saved| saved.to_register().is_some()) {
        return;
    }
    tokio::spawn(async move {
        let _ = register_saved(&dir, &client).await;
    });
}

/// Gives Facebook the address saved in `dir` if it has not been given it,
/// and keeps that it has. Failures go to the log too.
async fn register_saved(dir: &Path, client: &Client) -> Result<(), Error> {
    let _one = ONE_AT_A_TIME.lock().await;
    let Some(mut saved) = Saved::load(dir) else {
        return Ok(());
    };
    let Some(address) = saved.to_register().cloned() else {
        return Ok(());
    };
    if let Err(error) = client.register_push(&address).await {
        diag!("push: registering the address failed: {}", error.reason());
        return Err(error);
    }
    diag!("push: the address is registered");
    saved.registered = Some(address);
    saved.encrypted = true;
    // A removed account stays removed.
    if !Session::path(dir).is_file() {
        return Ok(());
    }
    saved.save(dir).inspect_err(|error| {
        diag!(
            "push: could not keep that it is registered: {}",
            error.reason()
        );
    })
}

/// Tells Facebook to send this account's pushes to `address`.
pub(crate) async fn register(
    http: &Http,
    graphql: &GraphQl,
    address: &WebPushAddress,
) -> Result<(), Error> {
    let url = http.origin().join(PATH).expect("a fixed path joins");
    let headers = [
        ("x-fb-lsd", graphql.tokens().lsd.clone()),
        ("x-asbd-id", ASBD_ID.to_owned()),
    ];
    let form = form(graphql.request_params(), address);
    let response = http.post_once(url, &headers, form).await?;
    graphql.heard(&response)?;
    if response.status != 200 {
        return Err(Error::Http(format!(
            "push registration answered HTTP {}",
            response.status
        )));
    }
    answer(&response.text())
}

/// The form: the page's usual fields, as mautrix-meta's `NewHTTPQuery` has
/// them (`__aaid` but no `av`), and the address.
fn form(params: Vec<(String, String)>, address: &WebPushAddress) -> Vec<(String, String)> {
    // In mautrix-meta's order (its `PushKeys`).
    #[derive(Serialize)]
    struct Keys {
        p256dh: String,
        auth: String,
    }
    let keys = Keys {
        p256dh: unpadded(&address.p256dh),
        auth: unpadded(&address.auth),
    };
    let mut form: Vec<(String, String)> = params.into_iter().filter(|(k, _)| k != "av").collect();
    form.extend([
        ("app_id".to_owned(), APP_ID.to_owned()),
        ("push_endpoint".to_owned(), address.endpoint.clone()),
        (
            "subscription_keys".to_owned(),
            serde_json::to_string(&keys).expect("keys serialize"),
        ),
    ]);
    form
}

/// A key as base64url without padding, however the distributor wrote it.
fn unpadded(key: &str) -> String {
    key.trim_end_matches('=')
        .replace('+', "-")
        .replace('/', "_")
}

#[derive(Deserialize)]
struct Answer {
    #[serde(default)]
    payload: Option<Payload>,
    #[serde(default)]
    error: i64,
}

#[derive(Deserialize)]
struct Payload {
    #[serde(default)]
    success: bool,
}

/// Whether Facebook took the address: `payload.success`.
fn answer(text: &str) -> Result<(), Error> {
    let text = text.trim_start();
    let json = text.strip_prefix(ANTI_JS).unwrap_or(text);
    let Ok(answer) = serde_json::from_str::<Answer>(json) else {
        return Err(Error::Protocol(
            "push registration answered in an unknown shape".into(),
        ));
    };
    if answer.payload.is_some_and(|payload| payload.success) {
        return Ok(());
    }
    let refused = format!("push registration was refused (error {})", answer.error);
    if answer.error == PLEASE_LOG_IN {
        Err(Error::LoggedOut(refused))
    } else {
        Err(Error::Protocol(refused))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::meta::graphql::PageTokens;
    use crate::{BrowserIdentity, CookieJar, ReceiptPolicy};

    fn address(endpoint: &str) -> WebPushAddress {
        WebPushAddress {
            endpoint: endpoint.into(),
            p256dh: "BPk-key_1".into(),
            auth: "c2VjcmV0".into(),
        }
    }

    fn graphql() -> GraphQl {
        let http = Http::new(
            CookieJar::default(),
            BrowserIdentity::default(),
            url::Url::parse("https://www.facebook.com/").expect("parses"),
        )
        .expect("a client");
        GraphQl::new(
            http,
            PageTokens {
                user_id: "100099".into(),
                dtsg: "dtsg".into(),
                lsd: "lsd".into(),
                revision: 7,
                haste_session: "hs".into(),
                hsi: "hsi".into(),
                spin_t: 9,
            },
        )
    }

    fn account() -> (PathBuf, PathBuf) {
        let root = std::env::temp_dir().join(format!("crm-chat-push-{}", uuid::Uuid::new_v4()));
        let dir = root.join("a");
        let jar = CookieJar::import("c_user=9; xs=x", ".facebook.com").expect("a jar");
        Session::from_cookies(jar, BrowserIdentity::default())
            .and_then(|session| session.save(&dir))
            .expect("a session");
        (root, dir)
    }

    #[test]
    fn the_form_has_the_page_fields_and_the_address() {
        let mut address = address("https://push.example/wpush/v1/abc");
        address.p256dh = "BPk+key/1==".into();
        let form = form(graphql().request_params(), &address);
        let field = |name: &str| {
            form.iter()
                .find(|(key, _)| key == name)
                .map(|(_, value)| value.as_str())
        };
        assert_eq!(field("app_id"), Some("1443096165982425"));
        assert_eq!(
            field("push_endpoint"),
            Some("https://push.example/wpush/v1/abc")
        );
        assert_eq!(
            field("subscription_keys"),
            Some(r#"{"p256dh":"BPk-key_1","auth":"c2VjcmV0"}"#)
        );
        assert_eq!(field("__aaid"), Some("0"));
        assert_eq!(field("__user"), Some("100099"));
        assert_eq!(field("fb_dtsg"), Some("dtsg"));
        assert_eq!(field("lsd"), Some("lsd"));
        assert_eq!(field("__a"), Some("1"));
        assert_eq!(field("av"), None);
    }

    #[test]
    fn the_answer_says_whether_facebook_took_it() {
        assert!(answer(r#"for (;;);{"__ar":1,"payload":{"success":true},"lid":"1"}"#).is_ok());
        assert!(answer(r#"{"payload":{"success":true}}"#).is_ok());
        let refused = answer(r#"for (;;);{"__ar":1,"payload":{"success":false}}"#);
        assert!(matches!(refused, Err(Error::Protocol(_))));
        let reload = answer(r#"for (;;);{"error":1357004,"errorSummary":"Reload","payload":null}"#)
            .expect_err("refused");
        assert_eq!(
            reload.reason(),
            "protocol: push registration was refused (error 1357004)"
        );
        let logged_out = answer(r#"for (;;);{"error":1357001,"errorSummary":"Please log in"}"#);
        assert!(matches!(logged_out, Err(Error::LoggedOut(_))));
        let garbage = answer("<html>secret 100099</html>").expect_err("unknown");
        assert!(!garbage.reason().contains("100099"));
    }

    #[test]
    fn an_address_is_registered_once() {
        let (root, dir) = account();
        assert!(Saved::load(&dir).is_none());
        let mut saved = Saved {
            address: address("https://push.example/1"),
            registered: None,
            encrypted: false,
        };
        saved.save(&dir).expect("saves");
        let loaded = Saved::load(&dir).expect("loads");
        assert_eq!(loaded, saved);
        assert_eq!(loaded.to_register(), Some(&saved.address));
        saved.registered = Some(saved.address.clone());
        // Registered before the encrypted chats were given it: again.
        assert_eq!(saved.to_register(), Some(&saved.address));
        saved.encrypted = true;
        assert_eq!(saved.to_register(), None);
        saved.address = address("https://push.example/2");
        assert_eq!(saved.to_register(), Some(&saved.address));
        std::fs::remove_dir_all(root).expect("cleans up");
    }

    #[tokio::test]
    async fn an_address_is_kept_until_the_account_connects() {
        let (root, dir) = account();
        let accounts = Accounts::new(&root, ReceiptPolicy::None);
        let first = address("https://push.example/1");
        accounts
            .set_push_address("a", Some(first.clone().into()))
            .await
            .expect("kept");
        let saved = Saved::load(&dir).expect("saved");
        assert_eq!(saved.to_register(), Some(&first));
        // What Facebook was given stays known when the address changes.
        Saved {
            address: first.clone(),
            registered: Some(first.clone()),
            encrypted: true,
        }
        .save(&dir)
        .expect("saves");
        let second = address("https://push.example/2");
        accounts
            .set_push_address("a", Some(second.clone().into()))
            .await
            .expect("kept");
        let saved = Saved::load(&dir).expect("saved");
        assert_eq!(saved.registered, Some(first));
        assert_eq!(saved.to_register(), Some(&second));
        accounts.set_push_address("a", None).await.expect("forgot");
        assert!(!dir.join(FILE).exists());
        accounts.set_push_address("a", None).await.expect("forgot");
        assert!(accounts
            .set_push_address("b", Some(second.into()))
            .await
            .is_err());
        assert!(accounts.set_push_address("../a", None).await.is_err());
        std::fs::remove_dir_all(root).expect("cleans up");
    }
}
