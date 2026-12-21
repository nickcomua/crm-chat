//! What www.facebook.com/messages tells its scripts: the request tokens,
//! the account, the Lightspeed schema version, and the encrypted chats'
//! crypto auth token.

use serde::{Deserialize, Serialize};

use crate::meta::http::{Fetch, Http};
use crate::meta::page;
use crate::Error;

/// The values this client needs from the messages page.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PageConfig {
    pub user_id: String,
    pub name: String,
    /// `fb_dtsg`: the form token of every POST.
    pub dtsg: String,
    pub lsd: String,
    /// Messenger web's application id (`2220391788200892`).
    pub app_id: String,
    /// The Lightspeed schema version requests name.
    pub ls_version: i64,
    /// The gateway region, as `x-dgw-regionhint` (`ATN`).
    pub region_hint: Option<String>,
    /// The page's locale (`en_US`), sent with syncs.
    pub locale: String,
    pub cat: Option<CryptoAuthToken>,
    pub revision: i64,
    pub haste_session: String,
    pub hsi: String,
    pub spin_t: i64,
    /// Messenger's id of this page's session: a device added to the backup
    /// is registered under it.
    pub session_id: Option<String>,
}

/// The encrypted chats' login token, valid for about two weeks.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CryptoAuthToken {
    pub encrypted_serialized_cat: String,
    pub expiration_time_in_seconds: i64,
}

#[derive(Deserialize)]
struct Token {
    token: String,
}

#[derive(Deserialize)]
#[allow(non_snake_case)]
struct CurrentUser {
    USER_ID: String,
    #[serde(default)]
    NAME: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct MessengerWebInitData {
    app_id: serde_json::Number,
    #[serde(default)]
    crypto_auth_token: Option<CryptoAuthToken>,
    /// A string in the pages seen; a number is taken too.
    #[serde(default)]
    session_id: serde_json::Value,
}

#[derive(Deserialize)]
struct SiteData {
    server_revision: i64,
    #[serde(default)]
    haste_session: String,
    #[serde(default)]
    hsi: String,
    #[serde(default)]
    __spin_t: i64,
}

#[derive(Deserialize)]
struct MqttWebConfig {
    #[serde(default)]
    endpoint: String,
}

#[derive(Deserialize)]
#[allow(non_snake_case)]
struct IntlCurrentLocale {
    code: String,
}

impl PageConfig {
    /// Reads the configuration out of the messages page's HTML.
    pub fn parse(html: &str) -> Result<Self, Error> {
        let missing = |what: &str| Error::Protocol(format!("the messages page has no {what}"));
        let user: CurrentUser =
            page::define(html, "CurrentUserInitialData").ok_or_else(|| missing("user"))?;
        if user.USER_ID == "0" {
            return Err(Error::LoggedOut(
                "facebook.com shows the login page".to_owned(),
            ));
        }
        let dtsg: Token =
            page::define(html, "DTSGInitialData").ok_or_else(|| missing("fb_dtsg"))?;
        let lsd: Token = page::define(html, "LSD").ok_or_else(|| missing("LSD token"))?;
        let init: MessengerWebInitData = page::define(html, "MessengerWebInitData")
            .ok_or_else(|| missing("Messenger init data"))?;
        let site: SiteData = page::define(html, "SiteData").ok_or_else(|| missing("site data"))?;
        let region_hint = page::define::<MqttWebConfig>(html, "MqttWebConfig").and_then(|c| {
            let url = url::Url::parse(&c.endpoint).ok()?;
            let region = url.query_pairs().find(|(k, _)| k == "region")?.1;
            Some(region.to_uppercase())
        });
        let locale = page::define::<IntlCurrentLocale>(html, "IntlCurrentLocale")
            .map(|l| l.code)
            .unwrap_or_else(|| "en_US".to_owned());
        Ok(Self {
            user_id: user.USER_ID,
            name: user.NAME,
            dtsg: dtsg.token,
            lsd: lsd.token,
            app_id: init.app_id.to_string(),
            ls_version: ls_version(html).ok_or_else(|| missing("Lightspeed version"))?,
            region_hint,
            locale,
            cat: init.crypto_auth_token,
            revision: site.server_revision,
            haste_session: site.haste_session,
            hsi: site.hsi,
            spin_t: site.__spin_t,
            session_id: match init.session_id {
                serde_json::Value::String(id) if !id.is_empty() => Some(id),
                serde_json::Value::Number(id) => Some(id.to_string()),
                _ => None,
            },
        })
    }

    /// Loads www.facebook.com/messages and reads it.
    pub async fn load(http: &Http) -> Result<Self, Error> {
        let url = http
            .origin()
            .join("/messages/")
            .expect("a fixed path joins");
        let response = http.get(url, Fetch::Document).await?;
        // The address itself may carry ids: say only what Facebook asks for.
        let path = response.url.path();
        let asks = if path.starts_with("/checkpoint") {
            Some("facebook.com asks for a check of the account")
        } else if path.starts_with("/login") {
            Some("facebook.com asks to log in")
        } else {
            None
        };
        if let Some(asks) = asks {
            return Err(Error::LoggedOut(asks.to_owned()));
        }
        if response.status != 200 {
            return Err(Error::Status {
                what: "the messages page",
                status: response.status,
            });
        }
        Self::parse(&response.text())
    }
}

/// The schema version in the page's preloaded Lightspeed requests:
/// `\"version\":29441062292203199` inside a `requestPayload` string.
fn ls_version(html: &str) -> Option<i64> {
    let marker = r#"\"version\":"#;
    html.match_indices(marker).find_map(|(at, _)| {
        let digits: String = html[at + marker.len()..]
            .chars()
            .take_while(char::is_ascii_digit)
            .collect();
        digits.parse().ok().filter(|v| *v > 1_000_000)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_a_messages_page() {
        let html = concat!(
            r#"["DTSGInitialData",[],{"token":"NAf:10:1"},258],["LSD",[],{"token":"ump"},323],"#,
            r#"["SiteData",[],{"server_revision":1059155391,"haste_session":"20802.HYP","hsi":"77","__spin_t":1797357934},1],"#,
            r#"["CurrentUserInitialData",[],{"ACCOUNT_ID":"100","USER_ID":"100","NAME":"A B"},1],"#,
            r#"["MessengerWebInitData",[],{"appId":2220391788200892,"cryptoAuthToken":{"encrypted_serialized_cat":"AXr","expiration_time_in_seconds":1798567534},"sessionId":"512","userId":100},1],"#,
            r#"["MqttWebConfig",[],{"fbid":"100","endpoint":"wss:\/\/edge-chat.facebook.com\/chat?region=atn"},1],"#,
            r#"["IntlCurrentLocale",[],{"code":"uk_UA"},1],"#,
            r#""requestPayload":"{\"database\":95,\"epoch_id\":0,\"version\":29441062292203199}""#
        );
        let config = PageConfig::parse(html).unwrap();
        assert_eq!(config.user_id, "100");
        assert_eq!(config.dtsg, "NAf:10:1");
        assert_eq!(config.app_id, "2220391788200892");
        assert_eq!(config.ls_version, 29441062292203199);
        assert_eq!(config.region_hint.as_deref(), Some("ATN"));
        assert_eq!(config.locale, "uk_UA");
        assert_eq!(config.cat.unwrap().encrypted_serialized_cat, "AXr");
        assert_eq!(config.session_id.as_deref(), Some("512"));
        let number = html.replace(r#""sessionId":"512""#, r#""sessionId":512"#);
        let config = PageConfig::parse(&number).unwrap();
        assert_eq!(config.session_id.as_deref(), Some("512"));
        let none = html.replace(r#""sessionId":"512","#, "");
        assert_eq!(PageConfig::parse(&none).unwrap().session_id, None);
    }

    #[test]
    fn a_logged_out_page_is_logged_out() {
        let html = r#"["CurrentUserInitialData",[],{"USER_ID":"0"},1]"#;
        assert!(matches!(PageConfig::parse(html), Err(Error::LoggedOut(_))));
    }
}
