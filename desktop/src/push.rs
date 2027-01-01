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

    use crm_chat_network::notices::UnreadSince;
    use crm_chat_share::ghost::Rules;
    use crm_chat_share::own_chats::{self, Member, Told};
    use crm_chat_telegram::NoticeGroup;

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
        speaks(data_dir);
        PathBuf::from(data_dir).join("tdlib")
    }

    /// The language kept for what is said here: a push may have started the
    /// app without its page.
    fn speaks(data_dir: &str) {
        crate::crash::start(std::path::Path::new(data_dir));
        crate::logs::start();
        crate::language::start(std::path::Path::new(data_dir));
        crate::notifier::start(std::path::Path::new(data_dir));
    }

    /// What the notifications say: the app's words in its language, and
    /// people by the contacts' names.
    fn worded(groups: &mut [NoticeGroup]) {
        crate::language::told(groups);
        crate::notifier::named(groups);
    }

    /// What Telegram shows, without the chats that do not notify
    /// (`crate::notifier::sift`).
    async fn sifted(
        client: &std::sync::Arc<crm_chat_telegram::Client>,
        mut groups: Vec<crm_chat_telegram::NoticeGroup>,
    ) -> Vec<crm_chat_telegram::NoticeGroup> {
        let telegram =
            crm_chat_telegram::network::Telegram::new(std::sync::Arc::clone(client), 0, "");
        let accounts: std::collections::BTreeSet<String> =
            groups.iter().map(|group| group.account.clone()).collect();
        for account in accounts {
            crate::notifier::sift(&telegram, &account, &mut groups).await;
        }
        groups
    }

    /// Where ghost mode is on, as the page last said.
    fn ghost(data_dir: &str) -> Rules {
        Rules::now(&PathBuf::from(data_dir).join(crm_chat_share::ghost::FILE))
    }

    fn now() -> i64 {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |time| i64::try_from(time.as_secs()).unwrap_or(0))
    }

    /// `groups` as the app shows them: in its language, and one for each
    /// chat, though several of one's own accounts have it.
    fn told(data_dir: &str, network: &str, mut groups: Vec<NoticeGroup>) -> Vec<Told> {
        worded(&mut groups);
        match serde_json::from_value(json!(network)) {
            Ok(network) => {
                own_chats::gather(std::path::Path::new(data_dir), network, groups, now())
            }
            Err(_) => groups.into_iter().map(own_chats::alone).collect(),
        }
    }

    /// The same with the photos there are.
    fn faced(data_dir: &str, network: &str, groups: &[Told]) -> Vec<serde_json::Value> {
        crate::notifier::faced(std::path::Path::new(data_dir), network, groups)
    }

    /// The network of a name, where it is open in this process: a photo opens
    /// none.
    fn open(
        data_dir: &str,
        network: &str,
    ) -> Option<std::sync::Arc<dyn crm_chat_network::Network>> {
        if network == TELEGRAM {
            let client = crate::telegram_open()?;
            return Some(std::sync::Arc::new(
                crm_chat_telegram::network::Telegram::new(client, 0, ""),
            ));
        }
        on_trait(data_dir, network)
    }

    /// The notifications of `network` whose photos came, or changed, since
    /// they were answered: `{"groups": [Told…]}`.
    #[no_mangle]
    pub extern "system" fn Java_app_crmchat_android_TelegramPush_faces<'local>(
        mut env: JNIEnv<'local>,
        _class: JClass<'local>,
        data_dir: JString<'local>,
        network: JString<'local>,
    ) -> jstring {
        let data_dir = text(&mut env, &data_dir);
        let network = text(&mut env, &network);
        let groups = tauri::async_runtime::block_on(crate::notifier::photos(
            std::path::Path::new(&data_dir),
            &network,
            &|name| open(&data_dir, name),
        ));
        answer(&mut env, json!({ "groups": groups }).to_string())
    }

    /// Keeps the photos of the newest chats of `accounts`
    /// (`[[network, account]]`) for when the app is closed.
    #[no_mangle]
    pub extern "system" fn Java_app_crmchat_android_TelegramPush_facesAhead<'local>(
        mut env: JNIEnv<'local>,
        _class: JClass<'local>,
        data_dir: JString<'local>,
        accounts: JString<'local>,
    ) {
        let data_dir = text(&mut env, &data_dir);
        let accounts = text(&mut env, &accounts);
        // Not understood, it would forget every account's.
        let Ok(accounts) = serde_json::from_str::<Vec<(String, String)>>(&accounts) else {
            return;
        };
        tauri::async_runtime::block_on(crm_chat_share::faces::ahead(
            std::path::Path::new(&data_dir),
            &accounts,
            &|name| open(&data_dir, name),
        ));
    }

    /// `{"error": …}` or `{"groups": [Told…]}`, as JSON.
    fn groups(data_dir: &str, network: &str, outcome: Result<Vec<NoticeGroup>, String>) -> String {
        match outcome {
            Ok(groups) => {
                let groups = told(data_dir, network, groups);
                json!({ "groups": faced(data_dir, network, &groups) }).to_string()
            }
            Err(error) => json!({ "error": error }).to_string(),
        }
    }

    /// What was read on this device only waits for the page. Its notification
    /// goes either way, so a failure is only logged.
    fn keep(data_dir: &str, chat: &str, here: Option<i64>) {
        if let Err(error) = crate::notifier::keep(std::path::Path::new(data_dir), chat, here) {
            eprintln!("{error}");
        }
    }

    /// The same for Telegram's own notifications.
    fn kept(data_dir: &str, outcome: Result<Option<(String, i64)>, String>) -> Result<(), String> {
        if let Some((chat, at)) = outcome? {
            keep(data_dir, &chat, Some(at));
        }
        Ok(())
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
            tauri::async_runtime::block_on(async {
                let groups = client.process_push(&account, &payload).await?;
                Ok(sifted(&client, groups).await)
            })
        });
        let out = groups(&data_dir, TELEGRAM, outcome);
        answer(&mut env, out)
    }

    /// The chats whose notifications changed since the last call, across
    /// accounts; none when Telegram is not open in this process.
    #[no_mangle]
    pub extern "system" fn Java_app_crmchat_android_TelegramPush_notices<'local>(
        mut env: JNIEnv<'local>,
        _class: JClass<'local>,
        data_dir: JString<'local>,
    ) -> jstring {
        let data_dir = text(&mut env, &data_dir);
        let outcome = match crate::telegram_open() {
            Some(client) => tauri::async_runtime::block_on(async {
                let groups = client.notices().await;
                sifted(&client, groups).await
            }),
            None => Vec::new(),
        };
        let out = groups(&data_dir, TELEGRAM, Ok(outcome));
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
                Ok::<_, String>((account, sifted(&client, groups).await))
            })
        });
        let out = match outcome {
            Ok((account, groups)) => {
                let groups = told(&data_dir, TELEGRAM, groups);
                let groups = faced(&data_dir, TELEGRAM, &groups);
                json!({ "account": account, "groups": groups }).to_string()
            }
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
            tauri::async_runtime::block_on(client.reply_from_notice(
                &account,
                group,
                &message,
                &|chat| ghost(&data_dir).hold(chat),
            ))
        });
        let out = done(kept(&data_dir, outcome));
        answer(&mut env, out)
    }

    /// What was read on this device only: `{chat id: up to when}`. The
    /// notifications of it that are up come down (`Notices.takeDownSeen`).
    #[no_mangle]
    pub extern "system" fn Java_app_crmchat_android_TelegramPush_seen<'local>(
        mut env: JNIEnv<'local>,
        _class: JClass<'local>,
        data_dir: JString<'local>,
    ) -> jstring {
        let data_dir = text(&mut env, &data_dir);
        let seen = crm_chat_share::noticed::seen(std::path::Path::new(&data_dir));
        answer(&mut env, json!(seen).to_string())
    }

    /// Mark read from the notification of `group`, shown of `chat`.
    #[no_mangle]
    pub extern "system" fn Java_app_crmchat_android_TelegramPush_read<'local>(
        mut env: JNIEnv<'local>,
        _class: JClass<'local>,
        data_dir: JString<'local>,
        account: JString<'local>,
        group: jint,
        chat: JString<'local>,
    ) -> jstring {
        let data_dir = text(&mut env, &data_dir);
        let account = text(&mut env, &account);
        let chat = text(&mut env, &chat);
        let outcome = crate::telegram_at(root(&data_dir)).and_then(|client| {
            tauri::async_runtime::block_on(client.read_from_notice(
                &account,
                group,
                &chat,
                &|chat| ghost(&data_dir).hold(chat),
            ))
        });
        let out = done(kept(&data_dir, outcome));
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
        crate::discord::set_hidden(shown == 0);
    }

    // The other networks: a push wakes the account, which catches up and is
    // asked what is unread. Before that, a push that carries its message is
    // shown as it says (`networkPushed`). All of them are on the
    // trait (`crate::dispatch`) and go through the one notifier
    // (`crate::notifier`).

    /// The longest a woken account gets to catch up before it is asked.
    const CATCH_UP: std::time::Duration = crate::notifier::CATCH_UP;

    /// `network` if it is on the trait: its pushes go through
    /// `crate::notifier`.
    fn on_trait(
        data_dir: &str,
        network: &str,
    ) -> Option<std::sync::Arc<dyn crm_chat_network::Network>> {
        speaks(data_dir);
        crate::dispatch::registry_at(std::path::Path::new(data_dir))
            .get(network)
            .cloned()
    }

    /// The trait's error as the text Kotlin shows.
    fn text_of<T>(outcome: crm_chat_network::Result<T>) -> Result<T, String> {
        outcome.map_err(String::from)
    }

    /// The answer for a network the app does not have.
    fn unknown(network: &str) -> String {
        format!("{network} is not a network of this app")
    }

    /// A push for `account` of `network`: what came since `since` (Unix
    /// seconds, 0 when nobody knows), as `unread` answers it, or
    /// `{"error": ...}` (`crate::notifier::woke`).
    #[no_mangle]
    pub extern "system" fn Java_app_crmchat_android_TelegramPush_wake<'local>(
        mut env: JNIEnv<'local>,
        _class: JClass<'local>,
        data_dir: JString<'local>,
        network: JString<'local>,
        account: JString<'local>,
        since: jlong,
    ) -> jstring {
        let data_dir = text(&mut env, &data_dir);
        let network = text(&mut env, &network);
        let account = text(&mut env, &account);
        let outcome = match on_trait(&data_dir, &network) {
            Some(network) => text_of(tauri::async_runtime::block_on(crate::notifier::woke(
                network.as_ref(),
                &account,
                since,
                now(),
                CATCH_UP,
            ))),
            None => Err(unknown(&network)),
        };
        let out = since_json(&data_dir, &network, &account, false, outcome);
        answer(&mut env, out)
    }

    /// What `wake` and `unread` answer: `{"groups": [...], "newest": n,
    /// "unread": [...]}`, in the app's language, or `{"error": ...}`.
    /// `on_screen`: the page shows the messages, and only what comes down is
    /// among the groups.
    fn since_json(
        data_dir: &str,
        network: &str,
        account: &str,
        on_screen: bool,
        outcome: Result<UnreadSince, String>,
    ) -> String {
        match outcome {
            Ok(since) => {
                let UnreadSince {
                    groups,
                    newest,
                    unread,
                } = since;
                let data = std::path::Path::new(data_dir);
                let mut groups = if on_screen {
                    Vec::new()
                } else {
                    told(data_dir, network, groups)
                };
                groups.extend(own_chats::read_since(data, account, &unread, now()));
                let groups = faced(data_dir, network, &groups);
                json!({ "groups": groups, "newest": newest, "unread": unread }).to_string()
            }
            Err(error) => json!({ "error": error }).to_string(),
        }
    }

    /// Waits up to `wait_seconds` for something to happen in an account of
    /// any network since `seen`, an earlier answer (`crate::notifier::heard`,
    /// as JSON; "{}" answers at once), and says what to pass next.
    #[no_mangle]
    pub extern "system" fn Java_app_crmchat_android_TelegramPush_heard<'local>(
        mut env: JNIEnv<'local>,
        _class: JClass<'local>,
        data_dir: JString<'local>,
        seen: JString<'local>,
        wait_seconds: jint,
    ) -> jstring {
        let data_dir = text(&mut env, &data_dir);
        let seen = serde_json::from_str(&text(&mut env, &seen)).unwrap_or_default();
        let wait = std::time::Duration::from_secs(u64::try_from(wait_seconds).unwrap_or(0));
        speaks(&data_dir);
        // Telegram is not in the registry: heard once this process has it open.
        let telegram = crate::telegram_open().map(|client| {
            let telegram = crm_chat_telegram::network::Telegram::new(client, 0, "");
            std::sync::Arc::new(telegram) as std::sync::Arc<dyn crm_chat_network::Network>
        });
        let networks = crate::dispatch::registry_at(std::path::Path::new(&data_dir))
            .all()
            .chain(&telegram);
        let now = tauri::async_runtime::block_on(crate::notifier::heard(networks, &seen, wait));
        answer(&mut env, json!(now).to_string())
    }

    /// Whether Telegram's client still holds notifications back, as it does
    /// for half a minute while the account is online in another app: an app
    /// that ends now would lose them.
    #[no_mangle]
    pub extern "system" fn Java_app_crmchat_android_TelegramPush_holds<'local>(
        _env: JNIEnv<'local>,
        _class: JClass<'local>,
    ) -> jboolean {
        crate::telegram_open()
            .is_some_and(|client| client.holds_notices())
            .into()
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
        on_screen: jboolean,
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
            None => Err(unknown(&network)),
        };
        let out = since_json(&data_dir, &network, &account, on_screen != 0, outcome);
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
            let out = groups(&data_dir, &network, text_of(outcome));
            return answer(&mut env, out);
        }
        // No network off the trait reads its pushes.
        let out = groups(&data_dir, &network, Ok(Vec::new()));
        answer(&mut env, out)
    }

    /// The key `network`'s push addresses are made for, "" when they need
    /// none.
    #[no_mangle]
    pub extern "system" fn Java_app_crmchat_android_TelegramPush_pushKey<'local>(
        mut env: JNIEnv<'local>,
        _class: JClass<'local>,
        data_dir: JString<'local>,
        network: JString<'local>,
    ) -> jstring {
        let data_dir = text(&mut env, &data_dir);
        let network = text(&mut env, &network);
        let key = on_trait(&data_dir, &network)
            .and_then(|network| network.push_key())
            .unwrap_or_default()
            .to_owned();
        answer(&mut env, key)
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
        let out = done(Err(unknown(&network)));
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
        if let Some(on) = on_trait(&data_dir, &network) {
            let outcome = tauri::async_runtime::block_on(crate::notifier::replied(
                on.as_ref(),
                &account,
                &chat_id,
                &message,
                &|chat| ghost(&data_dir).hold(chat),
            ));
            let out = done(text_of(outcome).map(|here| keep(&data_dir, &chat_id, here)));
            return answer(&mut env, out);
        }
        let out = done(Err(unknown(&network)));
        answer(&mut env, out)
    }

    /// Telegram's name; it is not in the registry.
    const TELEGRAM: &str = "telegram";

    /// Marks one account's chat read, by ghost mode's rules for that chat.
    async fn read_member(data_dir: &str, network: &str, member: &Member) -> Result<(), String> {
        let Member { account, chat } = member;
        let hold = |chat: &str| ghost(data_dir).hold(chat);
        if network == TELEGRAM {
            let client = crate::telegram_at(root(data_dir))?;
            return kept(data_dir, client.read_from_chat(account, chat, &hold).await);
        }
        let on = on_trait(data_dir, network).ok_or_else(|| unknown(network))?;
        let here = text_of(crate::notifier::read(on.as_ref(), account, chat, &hold).await)?;
        keep(data_dir, chat, here);
        Ok(())
    }

    /// Reads `members`' chats: they are one. An account that is logged out
    /// or offline does not keep the others from it; the first error only when
    /// none was read.
    async fn read_members(data_dir: &str, network: &str, members: &[Member]) -> Result<(), String> {
        let mut failed = None;
        let mut read = false;
        for member in members {
            match read_member(data_dir, network, member).await {
                Ok(()) => read = true,
                Err(error) => {
                    eprintln!("one of the accounts was not marked read: {error}");
                    failed.get_or_insert(error);
                }
            }
        }
        match failed {
            Some(error) if !read => Err(error),
            _ => Ok(()),
        }
    }

    /// Reply from the notification of a chat several own accounts have
    /// (`own_chats`): as the one it is written as; then all have read it.
    #[no_mangle]
    pub extern "system" fn Java_app_crmchat_android_TelegramPush_allReply<'local>(
        mut env: JNIEnv<'local>,
        _class: JClass<'local>,
        data_dir: JString<'local>,
        network: JString<'local>,
        all: JString<'local>,
        message: JString<'local>,
    ) -> jstring {
        let data_dir = text(&mut env, &data_dir);
        let network = text(&mut env, &network);
        let all = text(&mut env, &all);
        let message = text(&mut env, &message);
        let data = std::path::Path::new(&data_dir);
        let members = own_chats::members(data, &all);
        let outcome = tauri::async_runtime::block_on(async {
            let Some((first, others)) = members.split_first() else {
                return Err("the notification is gone".to_owned());
            };
            let Member { account, chat } = first;
            if network == TELEGRAM {
                let client = crate::telegram_at(root(&data_dir))?;
                client.answer_in_chat(account, chat, &message).await?;
                // It is sent: that it could not be marked read is no failure.
                let _ = read_members(&data_dir, &network, &members).await;
                return Ok(());
            }
            let on = on_trait(&data_dir, &network).ok_or_else(|| unknown(&network))?;
            let hold = |chat: &str| ghost(&data_dir).hold(chat);
            let sent = crate::notifier::replied(on.as_ref(), account, chat, &message, &hold).await;
            keep(&data_dir, chat, text_of(sent)?);
            let _ = read_members(&data_dir, &network, others).await;
            Ok(())
        });
        if outcome.is_ok() {
            own_chats::came_down(data, &all);
        }
        let out = done(outcome);
        answer(&mut env, out)
    }

    /// Mark read from the notification of a chat several own accounts have:
    /// in each of them.
    #[no_mangle]
    pub extern "system" fn Java_app_crmchat_android_TelegramPush_allRead<'local>(
        mut env: JNIEnv<'local>,
        _class: JClass<'local>,
        data_dir: JString<'local>,
        network: JString<'local>,
        all: JString<'local>,
    ) -> jstring {
        let data_dir = text(&mut env, &data_dir);
        let network = text(&mut env, &network);
        let all = text(&mut env, &all);
        let data = std::path::Path::new(&data_dir);
        let members = own_chats::members(data, &all);
        let outcome = tauri::async_runtime::block_on(read_members(&data_dir, &network, &members));
        if outcome.is_ok() {
            own_chats::came_down(data, &all);
        }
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
        if let Some(on) = on_trait(&data_dir, &network) {
            let outcome = tauri::async_runtime::block_on(crate::notifier::read(
                on.as_ref(),
                &account,
                &chat_id,
                &|chat| ghost(&data_dir).hold(chat),
            ));
            let out = done(text_of(outcome).map(|here| keep(&data_dir, &chat_id, here)));
            return answer(&mut env, out);
        }
        let out = done(Err(unknown(&network)));
        answer(&mut env, out)
    }
}
