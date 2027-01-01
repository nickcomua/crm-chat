//! The Android service's calls for live locations (LiveShareService.kt):
//! it reads the phone's position while the app is in the background, and
//! these move the account's live locations there through its network's
//! client, or stop them.

use crm_chat_core::LivePoint;
use crm_chat_network::{Error, Network, Result};

/// When the last of the account's live locations ends (Unix seconds); 0
/// when it shares none. With a `point`, they are moved there first.
pub(crate) async fn until(
    network: &dyn Network,
    account: &str,
    point: Option<&LivePoint>,
) -> Result<i64> {
    let Some(live) = network.live_locations() else {
        return Ok(0);
    };
    if let Some(point) = point {
        for share in live.live_shares(account).await? {
            // One refused is over (stopped on another device, say) or goes
            // through with the next move.
            let _ = live
                .move_live_location(account, &share.chat_id, &share.message_id, point)
                .await;
        }
    }
    let shares = live.live_shares(account).await?;
    Ok(shares
        .iter()
        .map(|share| i64::from(share.until))
        .max()
        .unwrap_or(0))
}

/// Stops every live location the account shares; the first error is told
/// once all were tried.
pub(crate) async fn stop(network: &dyn Network, account: &str) -> Result<()> {
    let Some(live) = network.live_locations() else {
        return Ok(());
    };
    let mut refused: Option<Error> = None;
    for share in live.live_shares(account).await? {
        if let Err(error) = live
            .stop_live_location(account, &share.chat_id, &share.message_id)
            .await
        {
            refused.get_or_insert(error);
        }
    }
    refused.map_or(Ok(()), Err)
}

#[cfg(test)]
mod tests {
    use crm_chat_core::{Degrees, LivePoint};
    use crm_chat_mock_network::MockNetwork;
    use crm_chat_network::testing::Bare;
    use crm_chat_network::{LiveLocations, Network};

    use super::{stop, until};

    fn at(latitude: f64) -> LivePoint {
        LivePoint {
            latitude: Degrees(latitude),
            longitude: Degrees(20.0),
            ..LivePoint::default()
        }
    }

    #[test]
    fn moves_and_stops_every_live_location() {
        let root = std::env::temp_dir().join(format!("crm-chat-live-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        tauri::async_runtime::block_on(async {
            let mock = MockNetwork::new(root.clone());
            mock.restore().await.expect("restored");
            assert_eq!(until(&mock, "a", None).await.expect("asked"), 0);
            mock.start_live_location("a", "a:b", &at(1.0), 900)
                .await
                .expect("started");
            mock.start_live_location("a", "a:g", &at(1.0), 3600)
                .await
                .expect("started");
            // Listed once the network has them, a moment after.
            let mut shares = Vec::new();
            for _ in 0..100 {
                shares = mock.live_shares("a").await.expect("listed");
                if shares.len() == 2 {
                    break;
                }
                tokio::time::sleep(std::time::Duration::from_millis(20)).await;
            }
            assert_eq!(shares.len(), 2, "both are shared");
            let last = shares.iter().map(|s| i64::from(s.until)).max();
            let ends = until(&mock, "a", Some(&at(2.0))).await.expect("moved");
            assert_eq!(Some(ends), last, "the later one's end");
            for chat in ["a:b", "a:g"] {
                let messages = mock.messages("a", chat, None).await.expect("history");
                let place = messages.last().and_then(|m| m.location.clone());
                assert_eq!(place.expect("a place").latitude, Degrees(2.0));
            }
            stop(&mock, "a").await.expect("stopped");
            assert_eq!(until(&mock, "a", Some(&at(3.0))).await.expect("asked"), 0);
            // A network without live locations shares none.
            let bare = Bare::default();
            assert_eq!(until(&bare, "b", Some(&at(1.0))).await.expect("asked"), 0);
            stop(&bare, "b").await.expect("nothing to stop");
        });
        let _ = std::fs::remove_dir_all(&root);
    }
}

#[cfg(target_os = "android")]
mod android {
    use std::path::Path;
    use std::sync::Arc;

    use crm_chat_core::{Degrees, LivePoint};
    use crm_chat_network::Network;
    use jni::objects::{JClass, JString};
    use jni::sys::{jdouble, jint, jlong, jstring};
    use jni::JNIEnv;

    /// The client could not say: the service keeps the account.
    const UNKNOWN: jlong = -1;

    fn text(env: &mut JNIEnv, value: &JString) -> String {
        env.get_string(value).map(String::from).unwrap_or_default()
    }

    /// The network's client. Telegram's is not in the registry: the shell
    /// has it on its own.
    fn network(data_dir: &str, name: &str) -> Option<Arc<dyn Network>> {
        if name == "telegram" {
            let client = crate::telegram_at(Path::new(data_dir).join("tdlib")).ok()?;
            // Live locations need neither the application's id nor its hash.
            return Some(Arc::new(crm_chat_telegram::Telegram::new(client, 0, "")));
        }
        crate::dispatch::registry_at(Path::new(data_dir))
            .get(name)
            .cloned()
    }

    fn ends(data_dir: &str, name: &str, account: &str, point: Option<&LivePoint>) -> jlong {
        // No such network: nothing of it is shared.
        let Some(network) = network(data_dir, name) else {
            return 0;
        };
        tauri::async_runtime::block_on(super::until(network.as_ref(), account, point))
            .unwrap_or(UNKNOWN)
    }

    #[no_mangle]
    pub extern "system" fn Java_app_crmchat_android_LiveShare_move<'local>(
        mut env: JNIEnv<'local>,
        _class: JClass<'local>,
        data_dir: JString<'local>,
        network: JString<'local>,
        account: JString<'local>,
        latitude: jdouble,
        longitude: jdouble,
        accuracy: jint,
        heading: jint,
    ) -> jlong {
        let point = LivePoint {
            latitude: Degrees(latitude),
            longitude: Degrees(longitude),
            accuracy,
            heading,
        };
        let data_dir = text(&mut env, &data_dir);
        let network = text(&mut env, &network);
        let account = text(&mut env, &account);
        ends(&data_dir, &network, &account, Some(&point))
    }

    #[no_mangle]
    pub extern "system" fn Java_app_crmchat_android_LiveShare_until<'local>(
        mut env: JNIEnv<'local>,
        _class: JClass<'local>,
        data_dir: JString<'local>,
        network: JString<'local>,
        account: JString<'local>,
    ) -> jlong {
        let data_dir = text(&mut env, &data_dir);
        let network = text(&mut env, &network);
        let account = text(&mut env, &account);
        ends(&data_dir, &network, &account, None)
    }

    #[no_mangle]
    pub extern "system" fn Java_app_crmchat_android_LiveShare_stop<'local>(
        mut env: JNIEnv<'local>,
        _class: JClass<'local>,
        data_dir: JString<'local>,
        name: JString<'local>,
        account: JString<'local>,
    ) -> jstring {
        let data_dir = text(&mut env, &data_dir);
        let name = text(&mut env, &name);
        let account = text(&mut env, &account);
        let error = network(&data_dir, &name)
            .and_then(|network| {
                tauri::async_runtime::block_on(super::stop(network.as_ref(), &account)).err()
            })
            .map(String::from)
            .unwrap_or_default();
        env.new_string(error)
            .map_or(std::ptr::null_mut(), |text| text.into_raw())
    }
}
