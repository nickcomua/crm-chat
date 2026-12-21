//! Configuration a Meta web page ships in its HTML. The server embeds
//! modules' initial data as ServerJS "define" entries,
//! `["Name",[],{...data...},123]`, inside `<script type="application/json">`
//! blocks. The page's scripts read their tokens (LSD, the DTSG anti-forgery
//! token, the server revision) from them, and so does this client.
//!
//! Shared with Messenger (its "page's bootstrap values").

use std::collections::BTreeMap;

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use crate::Error;

/// The data of the first define entry called `name` that deserializes as
/// `T`.
pub fn define<T: DeserializeOwned>(html: &str, name: &str) -> Option<T> {
    let needle = format!("[\"{name}\",[],");
    let mut rest = html;
    while let Some(at) = rest.find(&needle) {
        let after = &rest[at + needle.len()..];
        let mut stream = serde_json::Deserializer::from_str(after).into_iter::<T>();
        if let Some(Ok(value)) = stream.next() {
            return Some(value);
        }
        rest = after;
    }
    None
}

#[derive(Debug, Clone, Deserialize)]
pub struct Token {
    pub token: String,
}

/// `SiteData`: the build this page came from.
#[derive(Debug, Clone, Deserialize)]
pub struct SiteData {
    pub server_revision: u64,
    #[serde(default)]
    pub client_revision: u64,
    pub haste_session: String,
    pub hsi: String,
    #[serde(default)]
    pub push_phase: String,
    #[serde(rename = "__spin_r")]
    pub spin_r: u64,
    #[serde(rename = "__spin_b")]
    pub spin_b: String,
    #[serde(rename = "__spin_t")]
    pub spin_t: u64,
    #[serde(default)]
    pub comet_env: Option<u32>,
}

/// `CurrentUserInitialData`: who is logged in. `USER_ID` is "0" when no
/// one is.
#[derive(Debug, Clone, Deserialize)]
pub struct CurrentUser {
    #[serde(rename = "USER_ID")]
    pub user_id: String,
    #[serde(rename = "ACCOUNT_ID", default)]
    pub account_id: String,
    #[serde(rename = "NAME", default)]
    pub name: String,
    #[serde(rename = "SHORT_NAME", default)]
    pub short_name: Option<String>,
    /// Instagram's own user id (`ds_user_id`), when the page is Instagram's.
    #[serde(rename = "NON_FACEBOOK_USER_ID", default)]
    pub non_facebook_user_id: Option<String>,
    #[serde(rename = "IG_USER_EIMU", default)]
    pub ig_user_eimu: Option<String>,
    #[serde(rename = "APP_ID", default)]
    pub app_id: Option<String>,
}

/// `RelayAPIConfigDefaults`: headers the page's GraphQL client adds.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RelayConfig {
    #[serde(default)]
    pub actor_id: String,
    #[serde(default)]
    pub custom_headers: BTreeMap<String, String>,
    #[serde(default)]
    pub graph_uri: String,
}

/// `SprinkleConfig`: the name of the anti-forgery checksum parameter.
#[derive(Debug, Clone, Deserialize)]
pub struct SprinkleConfig {
    pub param_name: String,
    #[serde(default)]
    pub version: u32,
}

/// `WmiMessagingRegion`: where the account's messaging lives.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MessagingRegion {
    #[serde(default)]
    pub region_nullable: Option<String>,
}

/// `WebConnectionClassServerGuess`.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConnectionClass {
    pub connection_class: String,
}

/// What a request from this page carries: the page's tokens and build.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PageConfig {
    pub lsd: String,
    /// The anti-forgery token (`fb_dtsg`); empty when logged out.
    pub dtsg: String,
    pub server_revision: u64,
    pub haste_session: String,
    pub hsi: String,
    pub spin_r: u64,
    pub spin_b: String,
    pub spin_t: u64,
    pub comet_env: Option<u32>,
    /// Headers the page's GraphQL client adds (`X-IG-App-ID`, `X-IG-D`).
    pub relay_headers: BTreeMap<String, String>,
    pub actor_id: String,
    /// The Facebook user (`CurrentUserInitialData.USER_ID`); "0" on
    /// Instagram, whose user is not a Facebook one.
    pub user_id: String,
    /// The account's id outside Facebook (`NON_FACEBOOK_USER_ID`): on
    /// Instagram, the `17841…` id Direct knows the account by.
    pub non_facebook_user_id: Option<String>,
    /// The messaging region the gateway should route to
    /// (`WmiMessagingRegion.regionNullable`, `x-dgw-regionhint`).
    pub messaging_region: Option<String>,
    pub connection_class: String,
    pub jazoest_param: String,
}

impl PageConfig {
    pub fn parse(html: &str) -> Result<Self, Error> {
        let missing = |what: &str| {
            Error::Protocol(format!(
                "the page has no {what}; Meta may have changed its web page"
            ))
        };
        let lsd: Token = define(html, "LSD").ok_or_else(|| missing("LSD token"))?;
        let site: SiteData = define(html, "SiteData").ok_or_else(|| missing("SiteData"))?;
        let dtsg = define::<Token>(html, "DTSGInitialData")
            .or_else(|| define::<Token>(html, "DTSGInitData"))
            .map(|t| t.token)
            .unwrap_or_default();
        let relay: Option<RelayConfig> = define(html, "RelayAPIConfigDefaults");
        let user: Option<CurrentUser> = define(html, "CurrentUserInitialData");
        let connection = define::<ConnectionClass>(html, "WebConnectionClassServerGuess")
            .map(|c| c.connection_class)
            .unwrap_or_else(|| "EXCELLENT".to_owned());
        let sprinkle = define::<SprinkleConfig>(html, "SprinkleConfig")
            .map(|s| s.param_name)
            .unwrap_or_else(|| "jazoest".to_owned());
        Ok(Self {
            lsd: lsd.token,
            dtsg,
            server_revision: site.server_revision,
            haste_session: site.haste_session,
            hsi: site.hsi,
            spin_r: site.spin_r,
            spin_b: site.spin_b,
            spin_t: site.spin_t,
            comet_env: site.comet_env,
            relay_headers: relay
                .as_ref()
                .map(|r| r.custom_headers.clone())
                .unwrap_or_default(),
            actor_id: relay.map(|r| r.actor_id).unwrap_or_default(),
            user_id: user
                .as_ref()
                .map(|u| u.user_id.clone())
                .unwrap_or_else(|| "0".to_owned()),
            non_facebook_user_id: user
                .and_then(|u| u.non_facebook_user_id)
                .filter(|id| !id.is_empty() && id != "0"),
            messaging_region: define::<MessagingRegion>(html, "WmiMessagingRegion")
                .and_then(|r| r.region_nullable),
            connection_class: connection,
            jazoest_param: sprinkle,
        })
    }

    /// A logged-in page has an anti-forgery token and a user: a Facebook
    /// one, or (Instagram) a non-Facebook one.
    pub fn logged_in(&self) -> bool {
        !self.dtsg.is_empty() && (self.user_id != "0" || self.non_facebook_user_id.is_some())
    }
}

/// The anti-forgery checksum Meta's pages send next to `fb_dtsg`
/// (SprinkleConfig version 2): "2" and the sum of the token's characters.
pub fn jazoest(token: &str) -> String {
    let sum: u32 = token.chars().map(|c| c as u32).sum();
    format!("2{sum}")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The define entries of a logged-out instagram.com page (2026-12-15),
    /// cut down to what this module reads.
    const LOGGED_OUT: &str = r#"<script type="application/json" data-sjs>{"require":[["ScheduledServerJS","handle",null,[{"__bbox":{"define":[["DTSGInitialData",[],{},258],["LSD",[],{"token":"AdR71suvmM0cNDaVRLJ_4ZZHxJI"},323],["SiteData",[],{"server_revision":1059127176,"client_revision":1059127176,"push_phase":"C3","pkg_cohort":"HYP:instagram_web_pkg","haste_session":"20802.HYP:instagram_web_pkg.2.1...0","pr":1,"hsi":"7719524384922998430","comet_env":7,"spin":4,"__spin_r":1059127176,"__spin_b":"trunk","__spin_t":1797341831,"vip":"57.145.4.34"},317],["SprinkleConfig",[],{"param_name":"jazoest","version":2,"should_randomize":false},2111],["RelayAPIConfigDefaults",[],{"accessToken":"","actorID":"0","customHeaders":{"X-IG-App-ID":"936619743392459","X-IG-D":"www"},"graphURI":"\/api\/graphql\/"},926],["CurrentUserInitialData",[],{"ACCOUNT_ID":"0","USER_ID":"0","NAME":"","SHORT_NAME":null},270],["DTSGInitData",[],{"token":"","async_get_token":""},3515],["WebConnectionClassServerGuess",[],{"connectionClass":"EXCELLENT"},4705]]}}]]]}</script>"#;

    #[test]
    fn reads_a_logged_out_page() {
        let page = PageConfig::parse(LOGGED_OUT).unwrap();
        assert_eq!(page.lsd, "AdR71suvmM0cNDaVRLJ_4ZZHxJI");
        assert_eq!(page.server_revision, 1_059_127_176);
        assert_eq!(page.hsi, "7719524384922998430");
        assert_eq!(page.spin_b, "trunk");
        assert_eq!(page.relay_headers["X-IG-App-ID"], "936619743392459");
        assert_eq!(page.dtsg, "", "an empty DTSGInitialData is skipped");
        assert!(!page.logged_in());
    }

    /// A logged-in Instagram page: a DTSG token, no Facebook user
    /// (`USER_ID` "0"), and the Instagram account as `NON_FACEBOOK_USER_ID`.
    #[test]
    fn reads_a_logged_in_instagram_page() {
        let html = LOGGED_OUT
            .replace(
                r#"["DTSGInitialData",[],{},258]"#,
                r#"["DTSGInitialData",[],{"token":"NAf:1:2"},258]"#,
            )
            .replace(
                r#""USER_ID":"0","NAME":"""#,
                r#""USER_ID":"0","NAME":"","NON_FACEBOOK_USER_ID":"17841400000000001""#,
            );
        let page = PageConfig::parse(&html).unwrap();
        assert_eq!(page.dtsg, "NAf:1:2");
        assert_eq!(page.user_id, "0");
        assert_eq!(
            page.non_facebook_user_id.as_deref(),
            Some("17841400000000001")
        );
        assert!(page.logged_in());
    }

    #[test]
    fn skips_entries_of_another_shape() {
        let html = r#"["LSD",[],"nope",1] ["LSD",[],{"token":"t"},2]"#;
        assert_eq!(define::<Token>(html, "LSD").unwrap().token, "t");
    }

    #[test]
    fn computes_jazoest() {
        // "2" + (65 + 66) for "AB".
        assert_eq!(jazoest("AB"), "2131");
    }
}
