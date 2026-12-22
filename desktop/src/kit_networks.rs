//! The networks on the shared account kit (`crates/account-kit`): the
//! dispatcher (`dispatch.rs`) answers all their commands and closes them
//! with the app. Each account lives in `<app data>/<network>/<account id>/`.
//!
//! They were built without an account to try them on; the page calls them
//! experimental (`web/src/networks.ts`, docs/plans/new-networks.md).

use crm_chat_core::Network;

use crate::dispatch::{Make, Registry};

/// Every network here, also those this build leaves out.
const KIT: [Network; 6] = [
    Network::Signal,
    Network::GoogleMessages,
    Network::GoogleChat,
    Network::Slack,
    Network::LinkedIn,
    Network::X,
];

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

/// Where a file of an open account of these networks is, downloading it
/// first: `tdfile:` (`lib.rs`) serves files past the page's base64 limit from
/// there. `None` for any other account.
pub(crate) async fn file_path_if_owned(
    registry: &Registry,
    account: &str,
    file_id: i32,
) -> Option<Result<String, String>> {
    for name in KIT {
        let Some(network) = registry.get(name.as_str()) else {
            continue;
        };
        if network.connection(account).await.is_ok() {
            let path = network.file_path(account, file_id).await;
            return Some(path.map_err(|error| error.to_string()));
        }
    }
    None
}
