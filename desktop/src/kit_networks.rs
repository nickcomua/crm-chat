//! The networks on the shared account kit (`crates/account-kit`): the
//! dispatcher (`dispatch.rs`) answers all their commands and closes them
//! with the app. Each account lives in `<app data>/<network>/<account id>/`.
//!
//! They were built without an account to try them on; the page calls them
//! experimental (`web/src/networks.ts`, docs/plans/new-networks.md).

use crate::dispatch::Make;

/// Google Messages' directory in the app's data.
pub(crate) const GOOGLE_MESSAGES: &str = "googlemessages";

pub(crate) fn registrations() -> Vec<Make> {
    vec![
        // Signal's library is AGPL-3.0: only in a build that asks for it.
        #[cfg(feature = "agpl-signal")]
        |data| std::sync::Arc::new(crm_chat_signal::accounts(data.join("signal"))),
        |data| {
            std::sync::Arc::new(crm_chat_gmessages::accounts_with(
                data.join(GOOGLE_MESSAGES),
                std::sync::Arc::new(crate::google_check::Windows),
            ))
        },
        |data| std::sync::Arc::new(crm_chat_gchat::accounts(data.join("googlechat"))),
        |data| std::sync::Arc::new(crm_chat_slack::accounts(data.join("slack"))),
        |data| std::sync::Arc::new(crm_chat_linkedin::accounts(data.join("linkedin"))),
        |data| std::sync::Arc::new(crm_chat_x::accounts(data.join("x"))),
    ]
}
