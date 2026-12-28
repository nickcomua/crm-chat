//! Telegram's settings behind the contract's traits
//! (`crates/network/src/settings.rs`): each is the client's method of the
//! same name.

use crm_chat_core::{
    BlockedPage, ChatKey, ChatPreview, ChatTheme, DetailChange, DeviceList, EmailCode, OwnDetails,
    Passkey, PasswordChange, PasswordState, PrivacyKey, PrivacyRule, PrivacySetting, Proxy,
    ProxyKind, ProxyList, StorageClear, StorageUse,
};
use crm_chat_network::{
    AccountPassword, BlockedList, ChatKeys, ChatThemes, Devices, OwnProfile, Passkeys, Privacy,
    Proxies, Result, SecretChats, Storage,
};

use super::Telegram;

capability!(Devices {
    fn devices(&self, id: &str) -> DeviceList;
    fn end_device(&self, id: &str, device: &str) -> ();
    fn end_other_devices(&self, id: &str) -> ();
    fn set_idle_days(&self, id: &str, days: u32) -> ();
});

capability!(OwnProfile {
    fn own_details(&self, id: &str) -> OwnDetails;
    fn change_details(&self, id: &str, change: DetailChange) -> OwnDetails;
} says { more_details, own_username });

capability!(Privacy {
    fn privacy(&self, id: &str) -> Vec<PrivacySetting>;
    fn set_privacy(&self, id: &str, key: PrivacyKey, rule: PrivacyRule) -> PrivacySetting;
});

capability!(BlockedList {
    fn blocked(&self, id: &str, from: Option<&str>) -> BlockedPage;
    fn unblock(&self, id: &str, user: &str) -> ();
});

capability!(Storage {
    fn storage(&self, id: &str) -> StorageUse;
    fn clear_storage(&self, id: &str, clear: &StorageClear) -> StorageUse;
});

capability!(SecretChats {
    fn start_secret_chat(&self, id: &str, user: &str) -> ChatPreview;
    fn end_secret_chat(&self, id: &str, chat_id: &str) -> ();
});

capability!(ChatThemes {
    fn chat_themes(&self, id: &str) -> Vec<ChatTheme>;
    fn chat_theme(&self, id: &str, chat_id: &str) -> Option<String>;
    fn set_chat_theme(&self, id: &str, chat_id: &str, theme: Option<&str>) -> ();
});

capability!(ChatKeys {
    fn chat_key(&self, id: &str, chat_id: &str) -> Option<ChatKey>;
});

#[cfg_attr(not(target_os = "emscripten"), crm_chat_network::async_trait)]
#[cfg_attr(target_os = "emscripten", crm_chat_network::async_trait(?Send))]
impl Proxies for Telegram {
    fn proxy_kinds(&self) -> &'static [ProxyKind] {
        crate::proxy::KINDS
    }

    async fn proxies(&self) -> Result<ProxyList> {
        Ok(self.client.proxies().await?)
    }

    async fn set_proxies(&self, list: ProxyList) -> Result<ProxyList> {
        Ok(self.client.set_proxies(list).await?)
    }

    async fn test_proxy(&self, proxy: &Proxy) -> Result<u32> {
        Ok(self.client.test_proxy(proxy).await?)
    }

    async fn look_up_proxy(&self, server: &str) -> Result<Vec<String>> {
        Ok(self.client.look_up_proxy(server).await?)
    }

    fn proxy_link(&self, url: &str) -> Option<Proxy> {
        crate::proxy::proxy_link(url)
    }
}

capability!(AccountPassword {
    fn password_state(&self, id: &str) -> PasswordState;
    fn set_password(&self, id: &str, change: &PasswordChange) -> PasswordState;
    fn set_recovery_email(&self, id: &str, password: &str, email: &str) -> PasswordState;
    fn confirm_recovery_email(&self, id: &str, code: Option<&str>) -> PasswordState;
    fn forgot_password(&self, id: &str) -> EmailCode;
    fn recover_password(&self, id: &str, code: &str, change: &PasswordChange) -> PasswordState;
    fn set_login_email(&self, id: &str, email: &str) -> EmailCode;
    fn confirm_login_email(&self, id: &str, code: &str) -> PasswordState;
});

capability!(Passkeys {
    fn passkeys(&self, id: &str) -> Vec<Passkey>;
    fn remove_passkey(&self, id: &str, passkey: &str) -> Vec<Passkey>;
});
