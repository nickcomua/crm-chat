//! Android notifications: what `TelegramPush.kt` calls from Kotlin
//! (`docs/plans/android.md`, "Notifications").
//!
//! A push can come while the app is closed: Android then starts the app's
//! process for the push service alone, with no window and no Tauri app. So
//! these calls reach the Telegram client directly, the same one the Tauri
//! commands use once the window opens (`crate::telegram_at`). Each call
//! blocks the Kotlin thread it came on, never the main one.

#[cfg(target_os = "android")]
mod android {
    use std::path::PathBuf;

    use crm_chat_share::ghost::Rules;

    use jni::objects::{JClass, JString};
    use jni::sys::{jboolean, jint, jlong, jstring};
    use jni::JNIEnv;
    use serde_json::json;

    fn text(env: &mut JNIEnv, value: &JString) -> String {
        env.get_string(value).map(String::from).unwrap_or_default()
    }

    fn answer(env: &mut JNIEnv, value: String) -> jstring {
        env.new_string(value)
            .map(|value| value.into_raw())
            .unwrap_or(std::ptr::null_mut())
    }

    fn root(data_dir: &str) -> PathBuf {
        PathBuf::from(data_dir).join("tdlib")
    }

    /// Where ghost mode is on, as the page last said.
    fn ghost(data_dir: &str) -> Rules {
        Rules::read(&PathBuf::from(data_dir).join(crm_chat_share::ghost::FILE))
    }

    /// `{"error": …}` or `{"groups": [NoticeGroup…]}`, as JSON.
    fn groups(outcome: Result<Vec<crm_chat_telegram::NoticeGroup>, String>) -> String {
        match outcome {
            Ok(groups) => json!({ "groups": groups }).to_string(),
            Err(error) => json!({ "error": error }).to_string(),
        }
    }

    /// "" when it worked, else the error.
    fn done(outcome: Result<(), String>) -> String {
        outcome.err().unwrap_or_default()
    }

    /// A decrypted push for `account`: the chats whose notifications
    /// changed.
    #[no_mangle]
    pub extern "system" fn Java_app_crmchat_android_TelegramPush_process<'local>(
        mut env: JNIEnv<'local>,
        _class: JClass<'local>,
        data_dir: JString<'local>,
        account: JString<'local>,
        payload: JString<'local>,
    ) -> jstring {
        let data_dir = text(&mut env, &data_dir);
        let account = text(&mut env, &account);
        let payload = text(&mut env, &payload);
        let outcome = crate::telegram_at(root(&data_dir)).and_then(|client| {
            tauri::async_runtime::block_on(client.process_push(&account, &payload))
        });
        let out = groups(outcome);
        answer(&mut env, out)
    }

    /// The chats whose notifications changed since the last call, across
    /// accounts; none when Telegram is not open in this process.
    #[no_mangle]
    pub extern "system" fn Java_app_crmchat_android_TelegramPush_notices<'local>(
        mut env: JNIEnv<'local>,
        _class: JClass<'local>,
    ) -> jstring {
        let outcome = match crate::telegram_open() {
            Some(client) => tauri::async_runtime::block_on(client.notices()),
            None => Vec::new(),
        };
        let out = groups(Ok(outcome));
        answer(&mut env, out)
    }

    /// Where `account`'s pushes go now; an empty endpoint forgets it.
    #[no_mangle]
    pub extern "system" fn Java_app_crmchat_android_TelegramPush_address<'local>(
        mut env: JNIEnv<'local>,
        _class: JClass<'local>,
        data_dir: JString<'local>,
        account: JString<'local>,
        endpoint: JString<'local>,
        p256dh: JString<'local>,
        auth: JString<'local>,
    ) -> jstring {
        let data_dir = text(&mut env, &data_dir);
        let account = text(&mut env, &account);
        let endpoint = text(&mut env, &endpoint);
        let address = (!endpoint.is_empty()).then(|| {
            crm_chat_core::PushAddress::from(crm_chat_core::WebPushAddress {
                endpoint,
                p256dh: text(&mut env, &p256dh),
                auth: text(&mut env, &auth),
            })
        });
        let outcome = crate::telegram_at(root(&data_dir)).and_then(|client| {
            tauri::async_runtime::block_on(client.set_push_address(&account, address))
        });
        let out = done(outcome);
        answer(&mut env, out)
    }

    /// The FCM sender Telegram sends the accounts' pushes from, "" when it
    /// sends none to this application (`docs/plans/android-native-push.md`).
    #[no_mangle]
    pub extern "system" fn Java_app_crmchat_android_TelegramPush_fcmSender<'local>(
        mut env: JNIEnv<'local>,
        _class: JClass<'local>,
        data_dir: JString<'local>,
    ) -> jstring {
        let data_dir = text(&mut env, &data_dir);
        let sender = crate::telegram_at(root(&data_dir))
            .ok()
            .and_then(|client| client.fcm_sender())
            .unwrap_or_default()
            .to_owned();
        answer(&mut env, sender)
    }

    /// `account`'s pushes go to an FCM token minted for `sender`; an empty
    /// token forgets it. "" or the error: on an error the app gives the
    /// account a Web Push address instead.
    #[no_mangle]
    pub extern "system" fn Java_app_crmchat_android_TelegramPush_fcmToken<'local>(
        mut env: JNIEnv<'local>,
        _class: JClass<'local>,
        data_dir: JString<'local>,
        account: JString<'local>,
        token: JString<'local>,
        sender: JString<'local>,
    ) -> jstring {
        let data_dir = text(&mut env, &data_dir);
        let account = text(&mut env, &account);
        let token = text(&mut env, &token);
        let address = (!token.is_empty()).then(|| {
            crm_chat_core::PushAddress::from(crm_chat_core::FcmToken {
                token,
                sender: text(&mut env, &sender),
            })
        });
        let outcome = crate::telegram_at(root(&data_dir)).and_then(|client| {
            tauri::async_runtime::block_on(client.set_push_address(&account, address))
        });
        let out = done(outcome);
        answer(&mut env, out)
    }

    /// An FCM push from Telegram (its data, as a JSON object): the account
    /// it is for, found by its receiver id, handles it as `process` does.
    /// `{"account": …, "groups": […]}` or `{"error": …}`.
    #[no_mangle]
    pub extern "system" fn Java_app_crmchat_android_TelegramPush_fcmPush<'local>(
        mut env: JNIEnv<'local>,
        _class: JClass<'local>,
        data_dir: JString<'local>,
        payload: JString<'local>,
    ) -> jstring {
        let data_dir = text(&mut env, &data_dir);
        let payload = text(&mut env, &payload);
        let outcome = crate::telegram_at(root(&data_dir)).and_then(|client| {
            tauri::async_runtime::block_on(async {
                let account = client.account_of_push(&payload).await?;
                let groups = client.process_push(&account, &payload).await?;
                Ok::<_, String>((account, groups))
            })
        });
        let out = match outcome {
            Ok((account, groups)) => json!({ "account": account, "groups": groups }).to_string(),
            Err(error) => json!({ "error": error }).to_string(),
        };
        answer(&mut env, out)
    }

    /// Reply from the notification of `group`.
    #[no_mangle]
    pub extern "system" fn Java_app_crmchat_android_TelegramPush_reply<'local>(
        mut env: JNIEnv<'local>,
        _class: JClass<'local>,
        data_dir: JString<'local>,
        account: JString<'local>,
        group: jint,
        message: JString<'local>,
    ) -> jstring {
        let data_dir = text(&mut env, &data_dir);
        let account = text(&mut env, &account);
        let message = text(&mut env, &message);
        let outcome = crate::telegram_at(root(&data_dir)).and_then(|client| {
            let ghost = ghost(&data_dir);
            tauri::async_runtime::block_on(client.reply_from_notice(
                &account,
                group,
                &message,
                &|chat| ghost.hold(chat),
            ))
        });
        let out = done(outcome);
        answer(&mut env, out)
    }

    /// Mark read from the notification of `group`.
    #[no_mangle]
    pub extern "system" fn Java_app_crmchat_android_TelegramPush_read<'local>(
        mut env: JNIEnv<'local>,
        _class: JClass<'local>,
        data_dir: JString<'local>,
        account: JString<'local>,
        group: jint,
    ) -> jstring {
        let data_dir = text(&mut env, &data_dir);
        let account = text(&mut env, &account);
        let outcome = crate::telegram_at(root(&data_dir)).and_then(|client| {
            let ghost = ghost(&data_dir);
            tauri::async_runtime::block_on(
                client.read_notice(&account, group, &|chat| ghost.hold(chat)),
            )
        });
        let out = done(outcome);
        answer(&mut env, out)
    }

    /// The reminders to show now, each given once, and when the next one
    /// is (`Reminders.kt`).
    #[no_mangle]
    pub extern "system" fn Java_app_crmchat_android_TelegramPush_dueReminders<'local>(
        mut env: JNIEnv<'local>,
        _class: JClass<'local>,
        data_dir: JString<'local>,
    ) -> jstring {
        let data_dir = text(&mut env, &data_dir);
        let out = crate::later::due_json(std::path::Path::new(&data_dir));
        answer(&mut env, out)
    }

    /// The app came on screen, or left it. The page is told too, but a page
    /// that is loading, frozen or dead does not hear it, and an account left
    /// online keeps the person's phone from notifying.
    #[no_mangle]
    pub extern "system" fn Java_app_crmchat_android_TelegramPush_shown<'local>(
        _env: JNIEnv<'local>,
        _class: JClass<'local>,
        shown: jboolean,
    ) {
        crate::whatsapp::set_hidden(shown == 0);
        crate::messenger::set_hidden(shown == 0);
    }

    // The other networks: a push wakes the account, which catches up and is
    // asked what is unread. Before that, a push that carries its message is
    // shown as it says (`networkPushed`). A network on the trait
    // (`crate::dispatch`) goes through it and the one notifier
    // (`crate::notifier`); WhatsApp, until it is, through `with_accounts!`
    // and `crate::notices` (whose Messenger arm the trait now goes before).

    /// The longest a woken account gets to catch up before it is asked.
    const CATCH_UP: std::time::Duration = crate::notifier::CATCH_UP;

    /// `network` if it is on the trait: its pushes go through
    /// `crate::notifier`.
    fn on_trait(
        data_dir: &str,
        network: &str,
    ) -> Option<std::sync::Arc<dyn crm_chat_network::Network>> {
        crate::dispatch::registry_at(std::path::Path::new(data_dir))
            .get(network)
            .cloned()
    }

    /// The trait's error as the text Kotlin shows.
    fn text_of<T>(outcome: crm_chat_network::Result<T>) -> Result<T, String> {
        outcome.map_err(String::from)
    }

    /// How long after `Ready` the account is still given: WhatsApp says
    /// `Ready` on connecting and then hands over what came while away;
    /// Meta's networks say it once the chat list is read, and a message
    /// sent as the push came may still be on its way.
    fn grace(network: &str) -> std::time::Duration {
        std::time::Duration::from_millis(if network == "whatsapp" { 2_500 } else { 800 })
    }

    /// Runs `$body` with `$accounts` bound to `$network`'s accounts under
    /// `$data_dir`, opening them if this process has not.
    macro_rules! with_accounts {
        ($network:expr, $data_dir:expr, $accounts:ident => $body:expr) => {{
            let data = PathBuf::from($data_dir);
            match $network {
                "whatsapp" => {
                    let $accounts = crate::whatsapp::accounts_at(data.join("whatsapp"));
                    tauri::async_runtime::block_on(async { $body })
                }
                "messenger" => {
                    let $accounts = crate::messenger::accounts_at(data.join("messenger"));
                    tauri::async_runtime::block_on(async { $body })
                }
                _ => Err("no notifications for this network".to_owned()),
            }
        }};
    }

    /// A push for `account` of `network`: `{"groups": [...]}` with every
    /// chat that should show a notification now, or `{"error": ...}`.
    #[no_mangle]
    pub extern "system" fn Java_app_crmchat_android_TelegramPush_wake<'local>(
        mut env: JNIEnv<'local>,
        _class: JClass<'local>,
        data_dir: JString<'local>,
        network: JString<'local>,
        account: JString<'local>,
    ) -> jstring {
        let data_dir = text(&mut env, &data_dir);
        let network = text(&mut env, &network);
        let account = text(&mut env, &account);
        if let Some(on) = on_trait(&data_dir, &network) {
            let outcome = tauri::async_runtime::block_on(crate::notifier::woke(
                on.as_ref(),
                &account,
                CATCH_UP,
            ));
            let out = groups(text_of(outcome));
            return answer(&mut env, out);
        }
        let outcome = with_accounts!(network.as_str(), &data_dir, accounts => {
            // Opens the network's saved accounts, or finds them open.
            accounts.restore().await?;
            crate::notices::caught_up(CATCH_UP, grace(&network), || accounts.connection(&account)).await;
            let previews = accounts.chat_previews(&account).await?;
            let mut groups = Vec::new();
            for chat in crate::notices::unread(&previews) {
                let messages = accounts
                    .messages(&account, &chat.id, None)
                    .await
                    .unwrap_or_default();
                groups.push(crate::notices::group(&account, chat, &messages));
            }
            Ok::<_, String>(groups)
        });
        let out = groups(outcome);
        answer(&mut env, out)
    }

    /// Waits up to `wait_seconds` for something to happen in an account of
    /// `network` since `seen`, an earlier answer, and says what to pass
    /// next (`StayConnected.kt`, for a network that sends no pushes).
    #[no_mangle]
    pub extern "system" fn Java_app_crmchat_android_TelegramPush_news<'local>(
        mut env: JNIEnv<'local>,
        _class: JClass<'local>,
        data_dir: JString<'local>,
        network: JString<'local>,
        seen: jlong,
        wait_seconds: jint,
    ) -> jlong {
        let data_dir = text(&mut env, &data_dir);
        let network = text(&mut env, &network);
        let wait = std::time::Duration::from_secs(u64::try_from(wait_seconds).unwrap_or(0));
        let since = u64::try_from(seen).unwrap_or(0);
        let now = on_trait(&data_dir, &network)
            .and_then(|network| tauri::async_runtime::block_on(network.news(since, wait)));
        match now {
            Some(now) => jlong::try_from(now).unwrap_or(jlong::MAX),
            None => {
                // Nothing to hear of: not a loop without a pause.
                std::thread::sleep(wait);
                seen
            }
        }
    }

    /// `account`'s unread chats: `{"groups": [...], "newest": n, "unread":
    /// [...]}` (`crate::notifier::unread_since`), or `{"error": ...}`.
    /// `catch_up` opens the accounts first and waits as `wake` does.
    #[no_mangle]
    #[allow(clippy::too_many_arguments)]
    pub extern "system" fn Java_app_crmchat_android_TelegramPush_unread<'local>(
        mut env: JNIEnv<'local>,
        _class: JClass<'local>,
        data_dir: JString<'local>,
        network: JString<'local>,
        account: JString<'local>,
        since: jlong,
        catch_up: jboolean,
    ) -> jstring {
        let data_dir = text(&mut env, &data_dir);
        let network = text(&mut env, &network);
        let account = text(&mut env, &account);
        let outcome = match on_trait(&data_dir, &network) {
            Some(network) => text_of(tauri::async_runtime::block_on(
                crate::notifier::unread_since(
                    network.as_ref(),
                    &account,
                    since,
                    (catch_up != 0).then_some(CATCH_UP),
                ),
            )),
            None => Err(format!("{network} is not a network of this app")),
        };
        let out = match outcome {
            Ok(unread) => json!(unread).to_string(),
            Err(error) => json!({ "error": error }).to_string(),
        };
        answer(&mut env, out)
    }

    /// The phone moved to another network: `account` dials again at once,
    /// not when the old connection is found dead.
    #[no_mangle]
    pub extern "system" fn Java_app_crmchat_android_TelegramPush_networkBack<'local>(
        mut env: JNIEnv<'local>,
        _class: JClass<'local>,
        data_dir: JString<'local>,
        network: JString<'local>,
        account: JString<'local>,
    ) {
        let data_dir = text(&mut env, &data_dir);
        let network = text(&mut env, &network);
        let account = text(&mut env, &account);
        if let Some(network) = on_trait(&data_dir, &network) {
            // An account that is not open connects over the new network.
            let _ = tauri::async_runtime::block_on(network.network_changed(&account));
        }
    }

    /// A push's message as a notification, read from the push itself and
    /// the account's kept chat list, without connecting:
    /// `{"groups": [one]}`, or `{"groups": []}` when the push says nothing
    /// shown so (not a message, a chat not known yet, a network whose
    /// pushes are not read). The app then wakes the account all the same.
    #[no_mangle]
    pub extern "system" fn Java_app_crmchat_android_TelegramPush_networkPushed<'local>(
        mut env: JNIEnv<'local>,
        _class: JClass<'local>,
        data_dir: JString<'local>,
        network: JString<'local>,
        account: JString<'local>,
        payload: JString<'local>,
    ) -> jstring {
        let data_dir = text(&mut env, &data_dir);
        let network = text(&mut env, &network);
        let account = text(&mut env, &account);
        let payload = text(&mut env, &payload);
        if let Some(on) = on_trait(&data_dir, &network) {
            let outcome = tauri::async_runtime::block_on(crate::notifier::pushed(
                on.as_ref(),
                &account,
                &payload,
            ));
            let out = groups(text_of(outcome));
            return answer(&mut env, out);
        }
        // No network off the trait reads its pushes.
        let out = groups(Ok(Vec::new()));
        answer(&mut env, out)
    }

    /// Where `account` of `network` gets its pushes; an empty endpoint
    /// forgets it.
    #[no_mangle]
    pub extern "system" fn Java_app_crmchat_android_TelegramPush_networkAddress<'local>(
        mut env: JNIEnv<'local>,
        _class: JClass<'local>,
        data_dir: JString<'local>,
        network: JString<'local>,
        account: JString<'local>,
        endpoint: JString<'local>,
        p256dh: JString<'local>,
        auth: JString<'local>,
    ) -> jstring {
        let data_dir = text(&mut env, &data_dir);
        let network = text(&mut env, &network);
        let account = text(&mut env, &account);
        let endpoint = text(&mut env, &endpoint);
        let address = (!endpoint.is_empty()).then(|| {
            crm_chat_core::PushAddress::from(crm_chat_core::WebPushAddress {
                endpoint,
                p256dh: text(&mut env, &p256dh),
                auth: text(&mut env, &auth),
            })
        });
        if let Some(on) = on_trait(&data_dir, &network) {
            let outcome = tauri::async_runtime::block_on(crate::notifier::address(
                on.as_ref(),
                &account,
                address,
            ));
            let out = done(text_of(outcome));
            return answer(&mut env, out);
        }
        let outcome = with_accounts!(network.as_str(), &data_dir, accounts => {
            accounts.set_push_address(&account, address).await
        });
        let out = done(outcome);
        answer(&mut env, out)
    }

    /// Reply from a chat's notification: sends `message`, then marks the
    /// chat read.
    #[no_mangle]
    pub extern "system" fn Java_app_crmchat_android_TelegramPush_networkReply<'local>(
        mut env: JNIEnv<'local>,
        _class: JClass<'local>,
        data_dir: JString<'local>,
        network: JString<'local>,
        account: JString<'local>,
        chat_id: JString<'local>,
        message: JString<'local>,
    ) -> jstring {
        let data_dir = text(&mut env, &data_dir);
        let network = text(&mut env, &network);
        let account = text(&mut env, &account);
        let chat_id = text(&mut env, &chat_id);
        let message = text(&mut env, &message);
        let ghost = ghost(&data_dir);
        if let Some(on) = on_trait(&data_dir, &network) {
            let outcome = tauri::async_runtime::block_on(crate::notifier::replied(
                on.as_ref(),
                &account,
                &chat_id,
                &message,
                &ghost,
            ));
            let out = done(text_of(outcome));
            return answer(&mut env, out);
        }
        let outcome = with_accounts!(network.as_str(), &data_dir, accounts => {
            accounts.restore().await?;
            accounts.send_message(&account, &chat_id, &message, None).await?;
            if ghost.hold(&chat_id) {
                return Ok(());
            }
            let messages = accounts.messages(&account, &chat_id, None).await?;
            let ids = incoming(&messages);
            accounts.mark_read(&account, &chat_id, &ids).await
        });
        let out = done(outcome);
        answer(&mut env, out)
    }

    /// Mark read from a chat's notification.
    #[no_mangle]
    pub extern "system" fn Java_app_crmchat_android_TelegramPush_networkRead<'local>(
        mut env: JNIEnv<'local>,
        _class: JClass<'local>,
        data_dir: JString<'local>,
        network: JString<'local>,
        account: JString<'local>,
        chat_id: JString<'local>,
    ) -> jstring {
        let data_dir = text(&mut env, &data_dir);
        let network = text(&mut env, &network);
        let account = text(&mut env, &account);
        let chat_id = text(&mut env, &chat_id);
        let ghost = ghost(&data_dir);
        if let Some(on) = on_trait(&data_dir, &network) {
            let outcome = tauri::async_runtime::block_on(crate::notifier::read(
                on.as_ref(),
                &account,
                &chat_id,
                &ghost,
            ));
            let out = done(text_of(outcome));
            return answer(&mut env, out);
        }
        let outcome = with_accounts!(network.as_str(), &data_dir, accounts => {
            if ghost.hold(&chat_id) {
                return Ok(());
            }
            accounts.restore().await?;
            let messages = accounts.messages(&account, &chat_id, None).await?;
            let ids = incoming(&messages);
            accounts.mark_read(&account, &chat_id, &ids).await
        });
        let out = done(outcome);
        answer(&mut env, out)
    }

    /// The ids of the newest messages from others, which marking read takes.
    fn incoming(messages: &[crm_chat_core::Message]) -> Vec<String> {
        messages
            .iter()
            .rev()
            .filter(|message| !message.outgoing)
            .take(20)
            .map(|message| message.id.clone())
            .collect()
    }
}
