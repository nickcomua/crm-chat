//! What an account's settings do on its network: devices, the account's own
//! details, privacy and blocked people, storage, password and passkeys,
//! encrypted chats and their keys, proxies, and the look a network keeps
//! with a chat. One trait each, `None` on [`Network`](crate::Network) by default, as the
//! other capabilities are.
//!
//! The page's calls for them are in [`commands`](crate::commands).
//!
//! What can lock or log out an account (ending a session, a new password, a
//! login address) is asked twice by the page before it calls. No test calls
//! it on a real account.

use async_trait::async_trait;
use crm_chat_core::{
    BlockedPage, ChatKey, ChatPreview, ChatTheme, DetailChange, DeviceList, EmailCode, OwnDetails,
    Passkey, PasswordChange, PasswordState, PrivacyKey, PrivacyRule, PrivacySetting, Proxy,
    ProxyKind, ProxyList, StorageClear, StorageUse,
};

use crate::{Error, MaybeSendSync, Result};

/// Where the account is logged in (`devices`). Letting a new one in by its
/// QR code is [`ApproveLogin`](crate::ApproveLogin).
#[cfg_attr(not(target_os = "emscripten"), async_trait)]
#[cfg_attr(target_os = "emscripten", async_trait(?Send))]
pub trait Devices: MaybeSendSync {
    async fn devices(&self, id: &str) -> Result<DeviceList>;

    /// Logs a device out by its [`Device::id`](crm_chat_core::Device::id).
    /// Never this one: that is [`Network::logout`].
    async fn end_device(&self, id: &str, device: &str) -> Result<()>;

    /// Logs out every device but this one. By default unsupported
    /// ([`DeviceList::ends_others`]).
    async fn end_other_devices(&self, id: &str) -> Result<()> {
        let _ = id;
        Err(Error::unsupported("endOtherDevices"))
    }

    /// After how many days unused a device is logged out by itself, one of
    /// [`DeviceList::idle_choices`]. By default unsupported.
    async fn set_idle_days(&self, id: &str, days: u32) -> Result<()> {
        let _ = (id, days);
        Err(Error::unsupported("setIdleDays"))
    }
}

/// The account's own name, username, birthday and colour (`ownDetails`).
/// Its photo is [`OwnPhotos`](crate::OwnPhotos), its bio
/// [`OwnBio`](crate::OwnBio). Its number is only shown.
#[cfg_attr(not(target_os = "emscripten"), async_trait)]
#[cfg_attr(target_os = "emscripten", async_trait(?Send))]
pub trait OwnProfile: MaybeSendSync {
    async fn own_details(&self, id: &str) -> Result<OwnDetails>;

    /// Whether a last name and a birthday can be changed too
    /// (`moreDetails`), not the name alone. By default they cannot.
    fn more_details(&self) -> bool {
        false
    }

    /// Whether the account has a username that can be set, changed and given
    /// up (`ownUsername`). By default it cannot.
    fn own_username(&self) -> bool {
        false
    }

    /// Changes one of [`OwnDetails::can`]; answers them as they are then.
    /// What the network refuses (a username someone has) is an error in
    /// words, and nothing changed.
    async fn change_details(&self, id: &str, change: DetailChange) -> Result<OwnDetails>;
}

/// Who may see and reach the account (`privacy`).
#[cfg_attr(not(target_os = "emscripten"), async_trait)]
#[cfg_attr(target_os = "emscripten", async_trait(?Send))]
pub trait Privacy: MaybeSendSync {
    /// Every setting the network has, in the page's order.
    async fn privacy(&self, id: &str) -> Result<Vec<PrivacySetting>>;

    /// People can be named for some of them (`privacyNames`), whatever the
    /// audience ([`PrivacySetting::names_always`]). By default they can.
    fn names_people(&self) -> bool {
        true
    }

    /// Changes one; answers it as it is then. Parts of a setting this app
    /// cannot show stay as they were ([`PrivacySetting::also`]).
    async fn set_privacy(
        &self,
        id: &str,
        key: PrivacyKey,
        rule: PrivacyRule,
    ) -> Result<PrivacySetting>;
}

/// Those the account blocked (`blockedList`). Blocking someone is
/// [`People::relate`](crate::People::relate).
#[cfg_attr(not(target_os = "emscripten"), async_trait)]
#[cfg_attr(target_os = "emscripten", async_trait(?Send))]
pub trait BlockedList: MaybeSendSync {
    async fn blocked(&self, id: &str, from: Option<&str>) -> Result<BlockedPage>;

    async fn unblock(&self, id: &str, user: &str) -> Result<()>;
}

/// Chats that are spam (`reportSpam`): telling the network of one, and those
/// held as spam, apart from the chat list.
#[cfg_attr(not(target_os = "emscripten"), async_trait)]
#[cfg_attr(target_os = "emscripten", async_trait(?Send))]
pub trait SpamReports: MaybeSendSync {
    /// Reports a chat, which cannot be taken back, and blocks whoever wrote
    /// in it; a group is only reported. It leaves the chat list.
    async fn report_spam(&self, id: &str, chat_id: &str) -> Result<()>;

    /// The chats held as spam, reported or found so by the network, the
    /// latest first.
    async fn spam_chats(&self, id: &str) -> Result<Vec<ChatPreview>>;

    /// Says one is no spam: it goes back to the chat list, and whoever is in
    /// it may write again.
    async fn not_spam(&self, id: &str, chat_id: &str) -> Result<()>;
}

/// What the account keeps on this device, and clearing it (`storage`).
///
/// Clearing takes only what the network gives again. What exists nowhere
/// else (kept deleted messages, saved self-destructing media, songs) is
/// counted in [`StorageUse::only_here`] and never goes.
#[cfg_attr(not(target_os = "emscripten"), async_trait)]
#[cfg_attr(target_os = "emscripten", async_trait(?Send))]
pub trait Storage: MaybeSendSync {
    async fn storage(&self, id: &str) -> Result<StorageUse>;

    /// Clears, and answers what is left.
    async fn clear_storage(&self, id: &str, clear: &StorageClear) -> Result<StorageUse>;
}

/// Chats with keys of their own, apart from the ordinary one with the same
/// person (`secretChats`).
#[cfg_attr(not(target_os = "emscripten"), async_trait)]
#[cfg_attr(target_os = "emscripten", async_trait(?Send))]
pub trait SecretChats: MaybeSendSync {
    /// Starts one with someone; the other side is told, and has to come
    /// online before anything can be sent.
    async fn start_secret_chat(&self, id: &str, user: &str) -> Result<ChatPreview>;

    /// Ends it for both sides. Its messages stay until the chat is deleted.
    async fn end_secret_chat(&self, id: &str, chat_id: &str) -> Result<()>;
}

/// The key of an end-to-end encrypted chat, to compare with the other side
/// (`chatKeys`): Telegram's secret chats, Signal's safety number,
/// WhatsApp's security code.
#[cfg_attr(not(target_os = "emscripten"), async_trait)]
#[cfg_attr(target_os = "emscripten", async_trait(?Send))]
pub trait ChatKeys: MaybeSendSync {
    /// `None` for a chat that is not encrypted end to end.
    async fn chat_key(&self, id: &str, chat_id: &str) -> Result<Option<ChatKey>>;
}

/// Reaching the network through a proxy (`proxy`). For all its accounts,
/// and before a login too.
///
/// A proxy in use is never passed by: while it does not answer, the network
/// is not reached at all, and the accounts say so
/// (`Connection::ConnectingToProxy`).
#[cfg_attr(not(target_os = "emscripten"), async_trait)]
#[cfg_attr(target_os = "emscripten", async_trait(?Send))]
pub trait Proxies: MaybeSendSync {
    fn proxy_kinds(&self) -> &'static [ProxyKind];

    async fn proxies(&self) -> Result<ProxyList>;

    /// Keeps these, and goes through the one in use from now on. When the
    /// network does not take it, an error, and all is as before.
    async fn set_proxies(&self, list: ProxyList) -> Result<ProxyList>;

    /// Tries a proxy without using it; answers how long the way takes, in
    /// milliseconds.
    async fn test_proxy(&self, proxy: &Proxy) -> Result<u32>;

    /// The addresses of a proxy given by its name, where the network's
    /// client takes only an address. The person is asked first: the DNS
    /// server learns the name. By default unsupported.
    async fn look_up_proxy(&self, server: &str) -> Result<Vec<String>> {
        let _ = server;
        Err(Error::unsupported("lookUpProxy"))
    }

    /// The proxy a link of the network's is (`t.me/proxy?…`); `None` for any
    /// other link.
    fn proxy_link(&self, url: &str) -> Option<Proxy> {
        let _ = url;
        None
    }
}

/// The password asked at a new login, its recovery address, and the address
/// login codes go to (`accountPassword`): Telegram's two-step password,
/// WhatsApp's and Signal's PIN.
///
/// Passwords and codes go into no log and no error.
#[cfg_attr(not(target_os = "emscripten"), async_trait)]
#[cfg_attr(target_os = "emscripten", async_trait(?Send))]
pub trait AccountPassword: MaybeSendSync {
    async fn password_state(&self, id: &str) -> Result<PasswordState>;

    /// Sets, changes or removes the password. A wrong current one is an
    /// error, and nothing changed. A recovery address given with it waits
    /// for its code ([`PasswordState::unconfirmed`]).
    async fn set_password(&self, id: &str, change: &PasswordChange) -> Result<PasswordState>;

    /// Gives the password another recovery address. By default unsupported.
    async fn set_recovery_email(
        &self,
        id: &str,
        password: &str,
        email: &str,
    ) -> Result<PasswordState> {
        let _ = (id, password, email);
        Err(Error::unsupported("setRecoveryEmail"))
    }

    /// The code sent to the recovery address, or giving that address up
    /// (`None`). By default unsupported.
    async fn confirm_recovery_email(&self, id: &str, code: Option<&str>) -> Result<PasswordState> {
        let _ = (id, code);
        Err(Error::unsupported("confirmRecoveryEmail"))
    }

    /// The password is forgotten: has a code sent to the recovery address.
    /// By default unsupported.
    async fn forgot_password(&self, id: &str) -> Result<EmailCode> {
        let _ = id;
        Err(Error::unsupported("forgotPassword"))
    }

    /// Sets a new password by that code. By default unsupported.
    async fn recover_password(
        &self,
        id: &str,
        code: &str,
        change: &PasswordChange,
    ) -> Result<PasswordState> {
        let _ = (id, code, change);
        Err(Error::unsupported("recoverPassword"))
    }

    /// Has a code sent to a new address for login codes. Nothing changes
    /// until [`confirm_login_email`](Self::confirm_login_email). By default
    /// unsupported.
    async fn set_login_email(&self, id: &str, email: &str) -> Result<EmailCode> {
        let _ = (id, email);
        Err(Error::unsupported("setLoginEmail"))
    }

    async fn confirm_login_email(&self, id: &str, code: &str) -> Result<PasswordState> {
        let _ = (id, code);
        Err(Error::unsupported("confirmLoginEmail"))
    }
}

/// The passkeys the account can log in with (`passkeys`). Making one needs
/// the network's own site or app, whose name a passkey is tied to; here
/// they are seen and removed.
#[cfg_attr(not(target_os = "emscripten"), async_trait)]
#[cfg_attr(target_os = "emscripten", async_trait(?Send))]
pub trait Passkeys: MaybeSendSync {
    async fn passkeys(&self, id: &str) -> Result<Vec<Passkey>>;

    /// Removes one; answers those left.
    async fn remove_passkey(&self, id: &str, passkey: &str) -> Result<Vec<Passkey>>;
}

/// The look the network keeps with a chat, which the other side sees too
/// (`chatThemes`). The app's own look is no network's.
#[cfg_attr(not(target_os = "emscripten"), async_trait)]
#[cfg_attr(target_os = "emscripten", async_trait(?Send))]
pub trait ChatThemes: MaybeSendSync {
    async fn chat_themes(&self, id: &str) -> Result<Vec<ChatTheme>>;

    /// The chat's, by its id; `None` for the usual look.
    async fn chat_theme(&self, id: &str, chat_id: &str) -> Result<Option<String>>;

    async fn set_chat_theme(&self, id: &str, chat_id: &str, theme: Option<&str>) -> Result<()>;
}
