//! Push notifications on Android (`docs/plans/android.md`, "Notifications"):
//! where an account's pushes go.
//!
//! The app gets a Web Push address from a UnifiedPush distributor (Sunup)
//! and hands it here; Instagram is told as its web page tells it of a
//! browser's push subscription. Instagram then sends its pushes to that
//! address. The app decrypts them (the older `aesgcm` format) and shows the
//! message from what the push says and the chat list it keeps
//! ([`Accounts::pushed`](crate::page::Accounts::pushed)), then connects
//! the account to bring the notifications up to date.
//!
//! The address is kept in the account's folder (`push.json`), with the one
//! last registered: a connect registers the address only when it changed
//! since, and an address that comes while the account is offline is
//! registered when it next connects.
//!
//! # The request
//!
//! mautrix-meta names the endpoint (`"web_push": instaWebApiV1Url +
//! "/push/register/"`, `pkg/messagix/endpoints/instagram.go`) but never
//! calls it. Its form is the one instagram.com's own page sends, read from
//! the page's public JavaScript on 2026-12-19 (the logged-out
//! `https://www.instagram.com/`, bundle
//! `https://static.cdninstagram.com/rsrc.php/v4ib7o4/y7/l/en_US/M2aKIkKSD_….js`):
//!
//! ```js
//! __d("PolarisPushAPI", …, function s(t, a, i) {
//!   var s = babelHelpers.extends({device_token: t, device_type: a}, i),
//!       u = o("PolarisInstapi").apiPost("/api/v1/web/push/register/", {body: s}); …
//! })
//! // polarisInitServiceWorker, once `pushManager.subscribe` answers:
//! var m = o("PolarisPushAPI").PUSH_DEVICE.WEB_VAPID;   // "web_vapid"
//! var s = i.endpoint, u; i.toJSON && (u = i.toJSON().keys);
//! var c = {mid: o("PolarisMachineID").getMID()};       // the `mid` cookie
//! typeof u == "object" && (c.subscription_keys = JSON.stringify(u));
//! o("PolarisPushAPI").registerPushClient(s, m, c)
//! ```
//!
//! So: `device_token` the endpoint, `device_type` `web_vapid` (the other
//! web kinds are `web` and `web_encrypted`, `PolarisNotificationClientLogger`'s
//! `PushTokenDeviceType`), `mid` the `mid` cookie, and `subscription_keys`
//! the subscription's keys as JSON, `{"p256dh":…,"auth":…}` (base64url
//! without padding, as a browser's `toJSON` gives them and as the address
//! comes). Messenger's sibling request (mautrix `facebook.go`,
//! `RegisterPushNotifications`) sends the same keys JSON as
//! `subscription_keys`, next to `push_endpoint` and `app_id`.
//!
//! `PolarisInstapi` posts it through `PolarisInstajax` as a form
//! (`qwest` with an object body), to `www.instagram.com` (`IGServerUrls.
//! API_WWW_INSTAGRAM` is the site itself). With the page's switches as
//! they were (justknobs 5605, 1530 and 7598 on), the body gains `fb_dtsg`,
//! the page's token, and `jazoest` made from it (`DTSGUtils.
//! getNumericValue`, "2" and the sum of its characters). The headers are
//! `PolarisInstajaxRequestHeader`'s: `X-CSRFToken` (the `csrftoken`
//! cookie), `X-Instagram-AJAX` (`InstagramWebPushInfo.rollout_hash`, the
//! same number as `SiteData.server_revision`), `X-IG-App-ID`, `X-ASBD-ID`,
//! `X-IG-WWW-Claim` (`0` until Instagram sets one), `X-Web-Session-ID`
//! (`WebSession.getId()`, the form's `__s`) and `X-IG-Max-Touch-Points`.
//!
//! The page subscribes with Instagram's VAPID key (`BrowserPushPubKey.
//! appServerKey`, [`VAPID_KEY`]); Sunup's address is made without one,
//! which Mozilla's push service accepts pushes to all the same.
//!
//! No bundle asks Instagram to forget an address (no `push/unregister`;
//! the page only unregisters its service worker), so `None` forgets the
//! saved address here, and Instagram's pushes to it stop once the
//! distributor drops the endpoint.

use std::future::Future;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use crm_chat_chrome_net::wreq;
use crm_chat_core::{Notice, NoticeGroup, PushAddress, WebPushAddress};
use serde::{Deserialize, Serialize};
use url::Url;

use crate::meta::graphql::required_action;
use crate::meta::http::{Body, Fetch};
use crate::meta::page::{jazoest, PageConfig};
use crate::model::{Chat, ChatKind};
use crate::store::{read_json, write_private};
use crate::{Client, Error, ORIGIN};

pub(crate) const ADDRESS_FILE: &str = "push.json";
const REGISTER_PATH: &str = "/api/v1/web/push/register/";
/// `PushTokenDeviceType.WEB_VAPID`, what the web page registers as.
const DEVICE_TYPE: &str = "web_vapid";
/// Instagram's application server key (`BrowserPushPubKey`), for a
/// distributor that subscribes with one. Not secret: every page ships it.
#[allow(dead_code)]
pub(crate) const VAPID_KEY: &str =
    "BIBn3E_rWTci8Xn6P9Xj3btShT85Wdtne0LtwNUyRQ5XjFNkuTq9j4MPAVLvAFhXrUU1A9UxyxBA7YIOjqDIDHI";

/// One registration at a time, so a connect and a new address do not both
/// register, or save over each other.
static REGISTERING: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

/// `push.json`: where the account's pushes go, and the address Instagram
/// was last told of in this login.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
struct Saved {
    address: Option<WebPushAddress>,
    #[serde(default)]
    registered: Option<WebPushAddress>,
}

impl Saved {
    /// The address to register: one Instagram has not been told of yet.
    fn due(&self) -> Option<&WebPushAddress> {
        self.address
            .as_ref()
            .filter(|address| self.registered.as_ref() != Some(*address))
    }
}

fn load(dir: &Path) -> Result<Saved, Error> {
    Ok(read_json(&dir.join(ADDRESS_FILE))?.unwrap_or_default())
}

fn save(dir: &Path, saved: &Saved) -> Result<(), Error> {
    let path = dir.join(ADDRESS_FILE);
    if saved.address.is_none() && saved.registered.is_none() {
        return match std::fs::remove_file(&path) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(Error::Io(format!("{}: {e}", path.display()))),
        };
    }
    let text = serde_json::to_vec(saved).map_err(|e| Error::Io(e.to_string()))?;
    write_private(&path, &text)
}

/// A new login: its session has not been told of the address.
pub(crate) fn forget_registration(dir: &Path) {
    if let Ok(mut saved) = load(dir) {
        if saved.registered.take().is_some() {
            let _ = save(dir, &saved);
        }
    }
}

/// After a connect: registers the saved address if Instagram has not been
/// told of it, behind the connection.
pub(crate) fn on_connect(dir: PathBuf, client: Arc<Client>) {
    tokio::spawn(async move {
        let _ = sync(
            &dir,
            |address| async move { register(&client, &address).await },
        )
        .await;
    });
}

/// Registers the saved address with `post` when it is due, and keeps it as
/// registered once that worked. Failures go to the log only: no address,
/// key, cookie or token in it.
async fn sync<F, Fut>(dir: &Path, post: F) -> Result<(), Error>
where
    F: FnOnce(WebPushAddress) -> Fut,
    Fut: Future<Output = Result<(), Error>>,
{
    let _one = REGISTERING.lock().await;
    let outcome: Result<(), Error> = async {
        let mut saved = load(dir)?;
        let Some(address) = saved.due().cloned() else {
            return Ok(());
        };
        post(address.clone()).await?;
        saved.registered = Some(address);
        save(dir, &saved)?;
        diag!("push: the address is registered");
        Ok(())
    }
    .await;
    if let Err(error) = &outcome {
        tracing::warn!("instagram: push registration: {error}");
        diag!("push: registering the address failed: {}", error.kind());
    }
    outcome
}

/// The form instagram.com's page posts (module docs), in its order.
fn register_form(
    address: &WebPushAddress,
    mid: Option<&str>,
    page: &PageConfig,
) -> Vec<(String, String)> {
    #[derive(Serialize)]
    struct Keys<'a> {
        p256dh: &'a str,
        auth: &'a str,
    }
    let keys = serde_json::to_string(&Keys {
        p256dh: &address.p256dh,
        auth: &address.auth,
    })
    .expect("two strings serialize");
    let mut form = vec![
        ("device_token".to_owned(), address.endpoint.clone()),
        ("device_type".to_owned(), DEVICE_TYPE.to_owned()),
    ];
    if let Some(mid) = mid.filter(|mid| !mid.is_empty()) {
        form.push(("mid".to_owned(), mid.to_owned()));
    }
    form.push(("subscription_keys".to_owned(), keys));
    if !page.dtsg.is_empty() {
        form.push((page.jazoest_param.clone(), jazoest(&page.dtsg)));
        form.push(("fb_dtsg".to_owned(), page.dtsg.clone()));
    }
    form
}

/// The headers `PolarisInstajax` adds to a POST, in its order: the CSRF
/// token, the build, the app, ASBD, the claim, the web session (`session`,
/// the page load's `__s`) and `navigator.maxTouchPoints`.
fn register_headers(
    csrf: Option<String>,
    page: &PageConfig,
    session: &str,
) -> Vec<(&'static str, String)> {
    let app_id = page
        .relay_headers
        .iter()
        .find(|(name, _)| name.eq_ignore_ascii_case("x-ig-app-id"))
        .map(|(_, value)| value.clone())
        .unwrap_or_default();
    let mut headers = vec![
        ("x-csrftoken", csrf.unwrap_or_default()),
        ("x-instagram-ajax", page.server_revision.to_string()),
        ("x-ig-app-id", app_id),
        ("x-asbd-id", crate::api::ASBD_ID.to_owned()),
        ("x-ig-www-claim", "0".to_owned()),
        ("x-web-session-id", session.to_owned()),
        (
            "x-ig-max-touch-points",
            crate::api::MAX_TOUCH_POINTS.to_owned(),
        ),
        ("x-requested-with", "XMLHttpRequest".to_owned()),
        ("referer", format!("{ORIGIN}/direct/inbox/")),
    ];
    headers.retain(|(_, value)| !value.is_empty());
    headers
}

/// What Instagram's API answered: `{"status":"ok"}`, or why not.
fn parse_reply(status: u16, body: &str) -> Result<(), Error> {
    #[derive(Deserialize)]
    struct Reply {
        #[serde(default)]
        status: String,
        #[serde(default)]
        message: Option<String>,
        #[serde(default)]
        require_login: bool,
    }
    let body = body.trim_start().trim_start_matches("for (;;);");
    let reply: Option<Reply> = serde_json::from_str(body).ok();
    match reply {
        Some(reply) if reply.status == "ok" && (200..300).contains(&status) => Ok(()),
        Some(reply) if reply.require_login => Err(Error::LoggedOut(format!(
            "push registration answered {status}: login required"
        ))),
        Some(reply) => Err(Error::Http(format!(
            "push registration answered {status}: {}",
            reply.message.unwrap_or(reply.status)
        ))),
        None => Err(Error::Protocol(format!(
            "push registration answered {status} without JSON"
        ))),
    }
}

/// Tells Instagram where this account's pushes go.
async fn register(client: &Client, address: &WebPushAddress) -> Result<(), Error> {
    let page = client.page_config()?;
    let http = client.http();
    let form = register_form(address, http.cookie("mid").as_deref(), &page);
    let headers = register_headers(http.cookie("csrftoken"), &page, &client.web_session_id()?);
    let url = Url::parse(ORIGIN)
        .and_then(|origin| origin.join(REGISTER_PATH))
        .expect("the register URL");
    let reply = http
        .send(
            wreq::Method::POST,
            url,
            Fetch::Api,
            &headers,
            Some(Body::Form(form)),
        )
        .await;
    client.save_cookies()?;
    let reply = reply?;
    client.heard(match required_action(&reply.url, &reply.body) {
        Some(page) => Err(Error::Checkpoint(page)),
        None => parse_reply(reply.status, &reply.text()),
    })
}

impl crate::page::Accounts {
    /// Where account `id`'s pushes go; `None` forgets it. Saved in the
    /// account's folder (`push.json`); registered with Instagram now if
    /// the account is connected, else when it next connects.
    pub async fn set_push_address(
        &self,
        id: &str,
        address: Option<PushAddress>,
    ) -> Result<(), String> {
        let address = PushAddress::web_push_only(address, "Instagram")?;
        crate::page::valid_id(id)?;
        let dir = self.dir(id);
        if !crate::Session::path(&dir).is_file() {
            return Err("no such Instagram account".into());
        }
        {
            let _one = REGISTERING.lock().await;
            let mut saved = load(&dir).unwrap_or_default();
            match address {
                Some(address) => saved.address = Some(address),
                // Instagram has no request to forget it (module docs).
                None => saved = Saved::default(),
            }
            save(&dir, &saved).map_err(|_| "could not save the push address".to_owned())?;
        }
        let Some(client) = self.connected_client(id).await else {
            return Ok(());
        };
        sync(
            &dir,
            |address| async move { register(&client, &address).await },
        )
        .await
        .map_err(|error| format!("Instagram did not take the push address ({})", error.kind()))
    }
}

/// What an Instagram push says, as one decrypted on 2026-12-19 showed it
/// (`direct_v2_text`, a text message): `message` is the line Instagram's
/// own notification shows (the text, for a text message), `t` the
/// sender's username, `time` Unix seconds; `params.t_id` the thread's
/// legacy id, `params.s` the sender's user id, `params.u` the account's.
/// Other kinds (likes, follows) are not messages.
#[derive(Debug, Deserialize)]
struct Pushed {
    #[serde(rename = "type", default)]
    kind: String,
    #[serde(default)]
    time: i64,
    #[serde(default)]
    message: String,
    #[serde(default)]
    t: String,
    #[serde(default)]
    params: PushedParams,
}

#[derive(Debug, Default, Deserialize)]
struct PushedParams {
    #[serde(default)]
    t_id: String,
    #[serde(default)]
    s: String,
    #[serde(default)]
    u: String,
}

/// The notification for a push's message, made from the push and the
/// chat list as last kept (`me` is the account's user id): `None` when
/// it is not a message, not this account's, in a chat not known yet, or
/// in a muted one. `group` is left 0 for the shell to key.
fn notice_of(account: &str, me: &str, chats: &[Chat], payload: &str) -> Option<NoticeGroup> {
    let push: Pushed = serde_json::from_str(payload).ok()?;
    if !push.kind.starts_with("direct_v2") || push.message.trim().is_empty() {
        return None;
    }
    if !push.params.u.is_empty() && push.params.u != me {
        return None;
    }
    let chat = chats
        .iter()
        .find(|chat| !chat.legacy_id.is_empty() && chat.legacy_id == push.params.t_id)
        .or_else(|| {
            chats.iter().find(|chat| {
                chat.kind == ChatKind::Dialog
                    && chat.members.iter().any(|member| member.id == push.params.s)
            })
        })?;
    if chat.muted {
        return None;
    }
    let sender = chat
        .members
        .iter()
        .find(|member| member.id == push.params.s)
        .map(|member| {
            if member.name.is_empty() {
                member.username.clone()
            } else {
                member.name.clone()
            }
        })
        .unwrap_or(push.t);
    let date = i32::try_from(push.time).unwrap_or(0);
    Some(NoticeGroup {
        account: account.to_owned(),
        group: 0,
        chat_id: crate::page::namespaced(account, &chat.id),
        title: chat.title.clone(),
        is_group: chat.kind == ChatKind::Group,
        one: crate::page::one_of(chat),
        notices: vec![Notice {
            // As the woken account's notices are numbered (by date), so
            // the catch-up after it does not sound again.
            id: date,
            date,
            sender,
            sender_id: push.params.s.clone(),
            thread: None,
            text: push.message,
            // Instagram's words, or the sender's: the push does not say which.
            label: false,
            silent: false,
        }],
    })
}

impl crate::page::Accounts {
    /// The notification for a push's message (`payload`, decrypted), from
    /// the push and account `id`'s chat list as last kept: no connect.
    pub async fn pushed(&self, id: &str, payload: &str) -> Option<NoticeGroup> {
        let (me, chats) = self.saved_chats(id).await.ok()?;
        notice_of(id, &me, &chats, payload)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    /// A push as Instagram sends one, its values made up.
    const PUSH: &str = r#"{"type":"direct_v2_text","time":1797687946,"message":"hello there","href":null,"t":"ann.user","params":{"c":"direct_v2_text","t_id":"340282366841710300000000000000000000001","s":"2002","u":"1001","mid":"mid.$x","collapse_key":"direct_v2_message"}}"#;

    fn person(id: &str, name: &str) -> crate::model::User {
        crate::model::User {
            id: id.into(),
            username: format!("{name}.user"),
            name: name.into(),
            ..crate::model::User::default()
        }
    }

    fn chat(id: &str, legacy: &str, kind: ChatKind, members: Vec<crate::model::User>) -> Chat {
        Chat {
            id: id.into(),
            kind,
            title: "Title".into(),
            untitled: false,
            picture: None,
            members,
            text: String::new(),
            label: false,
            service_line: false,
            shared: false,
            date: 0,
            unread: false,
            muted: false,
            pinned: false,
            request: false,
            read_outbox: 0,
            read_at_ms: 0,
            last_outgoing: false,
            last_by: String::new(),
            last_by_id: String::new(),
            mentions: 0,
            admins: None,
            legacy_id: legacy.into(),
        }
    }

    #[test]
    fn a_pushed_message_is_its_chats_notification() {
        let chats = [
            chat("900", "", ChatKind::Dialog, vec![person("3003", "Bob")]),
            chat(
                "901",
                "340282366841710300000000000000000000001",
                ChatKind::Group,
                vec![person("2002", "Ann")],
            ),
        ];
        let group = notice_of("a", "1001", &chats, PUSH).expect("a notification");
        assert_eq!(group.chat_id, "a:901");
        assert!(group.is_group);
        assert_eq!(group.notices.len(), 1);
        assert_eq!(group.notices[0].text, "hello there");
        assert_eq!(group.notices[0].sender, "Ann");
        assert_eq!(group.notices[0].id, 1_797_687_946);
    }

    #[test]
    fn without_the_legacy_id_a_dialog_is_found_by_its_member() {
        let chats = [chat(
            "900",
            "",
            ChatKind::Dialog,
            vec![person("2002", "Ann")],
        )];
        let group = notice_of("a", "1001", &chats, PUSH).expect("a notification");
        assert_eq!(group.chat_id, "a:900");
        assert!(!group.is_group);
    }

    #[test]
    fn no_notification_for_an_unknown_or_muted_chat_or_another_account() {
        let unknown = [chat(
            "900",
            "",
            ChatKind::Dialog,
            vec![person("3003", "Bob")],
        )];
        assert!(notice_of("a", "1001", &unknown, PUSH).is_none());
        let mut muted = chat("900", "", ChatKind::Dialog, vec![person("2002", "Ann")]);
        muted.muted = true;
        assert!(notice_of("a", "1001", &[muted.clone()], PUSH).is_none());
        muted.muted = false;
        assert!(notice_of("a", "7", &[muted.clone()], PUSH).is_none());
        let like = PUSH.replace("direct_v2_text", "like");
        assert!(notice_of("a", "1001", &[muted], &like).is_none());
        assert!(notice_of("a", "1001", &[], "not json").is_none());
    }

    fn address(endpoint: &str) -> WebPushAddress {
        WebPushAddress {
            endpoint: endpoint.into(),
            p256dh: "BKey-_x".into(),
            auth: "c2VjcmV0".into(),
        }
    }

    fn page() -> PageConfig {
        PageConfig {
            lsd: "lsd".into(),
            dtsg: "AB".into(),
            server_revision: 1059922460,
            haste_session: String::new(),
            hsi: String::new(),
            spin_r: 0,
            spin_b: String::new(),
            spin_t: 0,
            comet_env: None,
            relay_headers: [("X-IG-App-ID".to_owned(), "936619743392459".to_owned())]
                .into_iter()
                .collect(),
            actor_id: String::new(),
            user_id: "0".into(),
            non_facebook_user_id: None,
            messaging_region: None,
            connection_class: String::new(),
            jazoest_param: "jazoest".into(),
        }
    }

    fn temp_dir(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("crm-chat-ig-push-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn the_form_is_the_web_pages() {
        let form = register_form(
            &address("https://push.example/wpush/v1/abc"),
            Some("mid1"),
            &page(),
        );
        let pairs: Vec<(&str, &str)> = form.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect();
        assert_eq!(
            pairs,
            [
                ("device_token", "https://push.example/wpush/v1/abc"),
                ("device_type", "web_vapid"),
                ("mid", "mid1"),
                (
                    "subscription_keys",
                    r#"{"p256dh":"BKey-_x","auth":"c2VjcmV0"}"#
                ),
                ("jazoest", "2131"),
                ("fb_dtsg", "AB"),
            ]
        );
        let without_mid = register_form(&address("e"), None, &page());
        assert!(without_mid.iter().all(|(k, _)| k != "mid"));
    }

    #[test]
    fn the_headers_are_the_web_pages() {
        let headers = register_headers(Some("tok".into()), &page(), "a1b2c3:d4e5f6:g7h8i9");
        let get = |name: &str| {
            headers
                .iter()
                .find(|(k, _)| *k == name)
                .map(|(_, v)| v.as_str())
        };
        assert_eq!(get("x-csrftoken"), Some("tok"));
        assert_eq!(get("x-instagram-ajax"), Some("1059922460"));
        assert_eq!(get("x-ig-app-id"), Some("936619743392459"));
        assert_eq!(get("x-ig-www-claim"), Some("0"));
        assert_eq!(get("x-web-session-id"), Some("a1b2c3:d4e5f6:g7h8i9"));
        assert_eq!(get("x-ig-max-touch-points"), Some("0"));
        let names: Vec<_> = headers.iter().map(|(name, _)| *name).collect();
        assert_eq!(
            names[..6],
            [
                "x-csrftoken",
                "x-instagram-ajax",
                "x-ig-app-id",
                "x-asbd-id",
                "x-ig-www-claim",
                "x-web-session-id"
            ]
        );
        assert_eq!(
            get("referer"),
            Some("https://www.instagram.com/direct/inbox/")
        );
    }

    #[test]
    fn replies_are_read() {
        assert_eq!(parse_reply(200, r#"{"status":"ok"}"#), Ok(()));
        assert!(matches!(
            parse_reply(400, r#"{"message":"bad device","status":"fail"}"#),
            Err(Error::Http(message)) if message.contains("bad device")
        ));
        assert!(matches!(
            parse_reply(
                401,
                r#"{"message":"","require_login":true,"status":"fail"}"#
            ),
            Err(Error::LoggedOut(_))
        ));
        assert!(matches!(
            parse_reply(200, "<html>"),
            Err(Error::Protocol(_))
        ));
    }

    #[test]
    fn push_json_is_read_back_as_saved() {
        let dir = temp_dir("saved");
        assert_eq!(load(&dir).unwrap(), Saved::default());
        let saved = Saved {
            address: Some(address("a")),
            registered: Some(address("b")),
        };
        save(&dir, &saved).unwrap();
        assert_eq!(load(&dir).unwrap(), saved);
        forget_registration(&dir);
        assert_eq!(load(&dir).unwrap().registered, None);
        assert_eq!(load(&dir).unwrap().address, Some(address("a")));
        save(&dir, &Saved::default()).unwrap();
        assert!(!dir.join(ADDRESS_FILE).exists(), "nothing to keep: no file");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[tokio::test]
    async fn an_address_is_registered_once_and_again_when_it_changes() {
        let dir = temp_dir("sync");
        let posted = Arc::new(AtomicUsize::new(0));
        let post = |fail: bool| {
            let posted = posted.clone();
            move |_: WebPushAddress| async move {
                posted.fetch_add(1, Ordering::SeqCst);
                if fail {
                    Err(Error::Http("offline".into()))
                } else {
                    Ok(())
                }
            }
        };
        // Nothing saved: nothing to tell.
        sync(&dir, post(false)).await.unwrap();
        assert_eq!(posted.load(Ordering::SeqCst), 0);

        save(
            &dir,
            &Saved {
                address: Some(address("a")),
                registered: None,
            },
        )
        .unwrap();
        // A failure leaves it due.
        assert!(sync(&dir, post(true)).await.is_err());
        assert_eq!(load(&dir).unwrap().registered, None);
        sync(&dir, post(false)).await.unwrap();
        assert_eq!(load(&dir).unwrap().registered, Some(address("a")));
        // The next connect has nothing to do.
        sync(&dir, post(false)).await.unwrap();
        assert_eq!(posted.load(Ordering::SeqCst), 2);

        let mut saved = load(&dir).unwrap();
        saved.address = Some(address("b"));
        save(&dir, &saved).unwrap();
        sync(&dir, post(false)).await.unwrap();
        assert_eq!(posted.load(Ordering::SeqCst), 3);
        assert_eq!(load(&dir).unwrap().registered, Some(address("b")));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[tokio::test]
    async fn an_offline_account_keeps_the_address_for_its_next_connect() {
        let root = temp_dir("accounts");
        let dir = root.join("acc");
        let cookies = crate::CookieJar::import(
            r#"{"sessionid":"s","csrftoken":"c","ds_user_id":"1001"}"#,
            ".instagram.com",
        )
        .unwrap();
        crate::Session::from_cookies(cookies, crate::BrowserIdentity::default())
            .and_then(|session| session.save(&dir))
            .unwrap();
        let accounts = crate::page::Accounts::new(&root);
        assert!(accounts
            .set_push_address("nobody", Some(address("a").into()))
            .await
            .is_err());
        assert!(accounts
            .set_push_address("../x", Some(address("a").into()))
            .await
            .is_err());

        accounts
            .set_push_address("acc", Some(address("a").into()))
            .await
            .unwrap();
        let saved = load(&dir).unwrap();
        assert_eq!(saved.address, Some(address("a")));
        assert_eq!(
            saved.due(),
            Some(&address("a")),
            "registered when it connects"
        );

        accounts.set_push_address("acc", None).await.unwrap();
        assert!(!dir.join(ADDRESS_FILE).exists());
        std::fs::remove_dir_all(&root).unwrap();
    }
}
