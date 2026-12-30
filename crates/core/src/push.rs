//! Push notifications on Android (`docs/plans/android.md`,
//! "Notifications"): where an account's pushes go, and what the app shows.
//! Every network's client takes the one and hands back the other.

use serde::{Deserialize, Serialize};

/// Where an account's pushes go (`docs/plans/android-native-push.md`):
///
/// - [`WebPush`](Self::WebPush): a Web Push address from a UnifiedPush
///   distributor (Sunup). Every network with pushes takes one. It is the
///   flat object it always was, so `push.json` files written before this
///   enum still read, and are written back unchanged.
/// - [`Fcm`](Self::Fcm): a Firebase Cloud Messaging registration token,
///   minted on the phone for the sender the network names
///   (`Network::fcm_sender`). Only a network that sends FCM to a
///   third-party app's token takes it; the others refuse it, and the app
///   gives them a Web Push address instead.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum PushAddress {
    /// `{"fcm": {"token": …, "sender": …}}`. First, so that an object with
    /// an `fcm` key is never read as a Web Push address.
    Fcm {
        fcm: FcmToken,
    },
    WebPush(WebPushAddress),
}

impl PushAddress {
    /// The Web Push address, if this is one.
    pub fn web_push(&self) -> Option<&WebPushAddress> {
        match self {
            Self::WebPush(address) => Some(address),
            Self::Fcm { .. } => None,
        }
    }

    /// For a network that takes Web Push only: the Web Push address, or what
    /// to answer for an FCM token. The app then gives `network` a Web Push
    /// address instead.
    pub fn web_push_only(
        address: Option<Self>,
        network: &str,
    ) -> Result<Option<WebPushAddress>, String> {
        match address {
            None => Ok(None),
            Some(Self::WebPush(address)) => Ok(Some(address)),
            Some(Self::Fcm { .. }) => Err(format!(
                "{network} takes a Web Push address, not an FCM token"
            )),
        }
    }

    /// The FCM token, if this is one.
    pub fn fcm(&self) -> Option<&FcmToken> {
        match self {
            Self::Fcm { fcm } => Some(fcm),
            Self::WebPush(_) => None,
        }
    }
}

impl From<WebPushAddress> for PushAddress {
    fn from(address: WebPushAddress) -> Self {
        Self::WebPush(address)
    }
}

impl From<FcmToken> for PushAddress {
    fn from(fcm: FcmToken) -> Self {
        Self::Fcm { fcm }
    }
}

/// An FCM registration token and the sender (the Firebase project number)
/// it was minted for. A token takes pushes from its own sender only, so a
/// network checks that the sender is the one it sends from before it
/// registers the token.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FcmToken {
    pub token: String,
    pub sender: String,
}

/// A Web Push address, as a UnifiedPush distributor (Sunup) gives it: the
/// endpoint the network sends to, and the keys it encrypts with (RFC 8291).
/// Each network's client registers it with its servers and keeps it in the
/// account's folder.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WebPushAddress {
    pub endpoint: String,
    /// The receiving key, P-256, base64url without padding (`p256dh`).
    pub p256dh: String,
    /// The authentication secret, base64url without padding.
    pub auth: String,
}

/// How an account's pushes stand, for its page in Settings. Times are in Unix
/// seconds.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct PushState {
    /// There is an address for them on this device.
    pub address: bool,
    /// When the network took that very address. It does not say that the
    /// network sends anything there.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub given: Option<i64>,
    /// Why the network did not take it, the last time.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub refused: Option<String>,
    /// When a push last came.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last: Option<i64>,
}

/// One chat's notification as it stands now. No notices: take it down.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NoticeGroup {
    pub account: String,
    /// The app's key for the notification within the account: TDLib's
    /// notification group for Telegram, a number made from the chat id for
    /// the others.
    pub group: i32,
    /// The page's chat id.
    pub chat_id: String,
    pub title: String,
    /// A group or channel, not a person: the app shows each sender's name.
    pub is_group: bool,
    /// As [`ChatPreview::one`](crate::ChatPreview::one).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub one: Option<crate::One>,
    pub notices: Vec<Notice>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Notice {
    pub id: i32,
    /// Unix seconds.
    pub date: i32,
    pub sender: String,
    /// The network's id of the sender, where the network says it: the shell
    /// shows the name the person gave them.
    #[serde(skip)]
    pub sender_id: String,
    /// As [`Message::thread`](crate::Message::thread): a topic is read by
    /// itself.
    #[serde(skip)]
    pub thread: Option<String>,
    pub text: String,
    /// `text` is this app's own words in English ("Photo"), as
    /// `Message::label`: the shell says it in the person's language.
    #[serde(skip)]
    pub label: bool,
    /// Sound and vibration are off for it.
    pub silent: bool,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_web_push_address_reads_and_writes_as_before() {
        let old = r#"{"endpoint":"https://push.example/x","p256dh":"BKey","auth":"secret"}"#;
        let address: PushAddress = serde_json::from_str(old).unwrap();
        assert_eq!(
            address.web_push().map(|address| address.endpoint.as_str()),
            Some("https://push.example/x")
        );
        assert_eq!(serde_json::to_string(&address).unwrap(), old);
    }

    #[test]
    fn an_fcm_token_has_a_shape_of_its_own() {
        let address = PushAddress::from(FcmToken {
            token: "t".into(),
            sender: "1".into(),
        });
        let text = serde_json::to_string(&address).unwrap();
        assert_eq!(text, r#"{"fcm":{"token":"t","sender":"1"}}"#);
        let back: PushAddress = serde_json::from_str(&text).unwrap();
        assert_eq!(back, address);
        assert!(back.web_push().is_none());
    }

    #[test]
    fn half_an_address_is_neither() {
        assert!(serde_json::from_str::<PushAddress>(r#"{"endpoint":"x"}"#).is_err());
        assert!(serde_json::from_str::<PushAddress>(r#"{"fcm":{"token":"t"}}"#).is_err());
    }
}
