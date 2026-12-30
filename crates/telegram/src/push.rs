//! Push notifications, for the Android app (`docs/plans/android.md`,
//! "Notifications").
//!
//! The app gets a Web Push address from a UnifiedPush distributor (Sunup)
//! and hands it here; Telegram is told with `registerDevice`
//! (`deviceTokenWebPush`), as Telegram Web does with a browser's address.
//! Telegram then sends the account's pushes to that address, encrypted to
//! its keys; the distributor wakes the app, which decrypts the push and
//! passes it to [`Client::process_push`]. TDLib turns it into notifications
//! (`updateNotificationGroup`), and honours each chat's mute settings while
//! doing so. The app shows what this module hands back.
//!
//! TDLib keeps no notifications unless asked (`notification_group_count_max`
//! is 0 by default), so only a client with [`Client::enable_push`] has them.

use std::collections::{BTreeSet, HashMap};
use std::path::Path;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use tdlib_rs::enums::{self, MessageSender, NotificationType, PushMessageContent, Update};
use tdlib_rs::{functions, types};

use crate::{public_error, rt, Client, Shared};

// The address is kept in the account's folder, so that a login finishing
// later registers it.
use crm_chat_core::{FcmToken, Notice, NoticeGroup, PushAddress, WebPushAddress};

/// The notification groups TDLib has told a client of.
#[derive(Default)]
pub(crate) struct Groups {
    groups: HashMap<i32, Group>,
    /// Groups that changed since the app last asked.
    changed: BTreeSet<i32>,
    /// Notifications are on and the address registered (`push_ready`).
    ready: bool,
    /// Messages whose notification came without sound, by chat and message
    /// id: TDLib's `message` has no `disable_notification`, only its
    /// notification's `is_silent` tells. Kept after the notification goes.
    silent: BTreeSet<(i64, i64)>,
    /// TDLib has notifications it has not told of yet: it holds them back
    /// for a while when the account is online in another app.
    pending: bool,
}

struct Group {
    chat_id: i64,
    notifications: Vec<types::Notification>,
}

pub(crate) type Notifications = HashMap<i32, Groups>;

/// Notifications to keep per chat; Android's own shows the last few lines.
const GROUP_SIZE: i64 = 10;
/// Chats with notifications at once.
const GROUP_COUNT: i64 = 20;
/// TDLib answers `processPushNotification` once it has sent its updates; the
/// update task may still be applying them.
const SETTLE: Duration = Duration::from_millis(300);
/// How long a push may take: opening the account and handling it.
const PUSH_TIMEOUT: Duration = Duration::from_secs(20);
/// A wake-up waits at most this long for TDLib to connect and catch up
/// (`catch_up`), then this long for its notifications.
const CATCH_UP: Duration = Duration::from_secs(12);
const CAUGHT_UP: Duration = Duration::from_secs(2);

pub(crate) const ADDRESS_FILE: &str = "push.json";

/// Applies a notification update; others are not this module's.
pub(crate) fn record(shared: &Shared, client_id: i32, update: Update) -> Option<Update> {
    let mut all = shared.notifications.lock().expect("notifications");
    match &update {
        Update::HavePendingNotifications(update) => {
            all.entry(client_id).or_default().pending =
                update.have_delayed_notifications || update.have_unreceived_notifications;
        }
        Update::ActiveNotifications(update) => {
            let groups = all.entry(client_id).or_default();
            for group in &update.groups {
                note_silent(groups, &group.notifications);
            }
        }
        Update::NotificationGroup(update) => {
            note_silent(
                all.entry(client_id).or_default(),
                &update.added_notifications,
            );
        }
        Update::Notification(update) => {
            note_silent(
                all.entry(client_id).or_default(),
                std::slice::from_ref(&update.notification),
            );
        }
        _ => {}
    }
    if matches!(
        update,
        Update::ActiveNotifications(_) | Update::NotificationGroup(_) | Update::Notification(_)
    ) {
        shared.news.raise();
    }
    match update {
        Update::ActiveNotifications(update) => {
            let groups = all.entry(client_id).or_default();
            let old = std::mem::take(&mut groups.groups);
            groups.changed.extend(old.keys());
            for group in update.groups {
                groups.changed.insert(group.id);
                groups.groups.insert(
                    group.id,
                    Group {
                        chat_id: group.chat_id,
                        notifications: group.notifications,
                    },
                );
            }
            None
        }
        Update::NotificationGroup(update) => {
            let groups = all.entry(client_id).or_default();
            let group = groups
                .groups
                .entry(update.notification_group_id)
                .or_insert_with(|| Group {
                    chat_id: update.chat_id,
                    notifications: Vec::new(),
                });
            group.chat_id = update.chat_id;
            group
                .notifications
                .retain(|notification| !update.removed_notification_ids.contains(&notification.id));
            for added in update.added_notifications {
                group.notifications.retain(|old| old.id != added.id);
                group.notifications.push(added);
            }
            group
                .notifications
                .sort_by_key(|notification| notification.id);
            if group.notifications.is_empty() {
                groups.groups.remove(&update.notification_group_id);
            }
            groups.changed.insert(update.notification_group_id);
            None
        }
        Update::Notification(update) => {
            let groups = all.entry(client_id).or_default();
            let changed = update.notification;
            if let Some(group) = groups.groups.get_mut(&update.notification_group_id) {
                for notification in &mut group.notifications {
                    if notification.id == changed.id {
                        *notification = changed.clone();
                    }
                }
                groups.changed.insert(update.notification_group_id);
            }
            None
        }
        other => Some(other),
    }
}

/// Notes the messages among `notifications` that came without sound.
fn note_silent(groups: &mut Groups, notifications: &[types::Notification]) {
    for notification in notifications {
        if let (true, NotificationType::NewMessage(new)) =
            (notification.is_silent, &notification.r#type)
        {
            groups.silent.insert((new.message.chat_id, new.message.id));
        }
    }
}

/// Marks the messages of `chat_id` in `page` that came without sound, as
/// their notifications said. Only a client that keeps notifications
/// ([`Client::enable_push`]) knows; for others every message stays unmarked.
pub(crate) fn mark_silent(
    shared: &Shared,
    client_id: i32,
    chat_id: i64,
    page: &mut [crm_chat_core::Message],
) {
    let all = shared.notifications.lock().expect("notifications");
    let Some(groups) = all.get(&client_id) else {
        return;
    };
    for message in page {
        if let Ok(id) = message.id.parse::<i64>() {
            message.silent = groups.silent.contains(&(chat_id, id));
        }
    }
}

/// The address saved for the account in `directory`, if any.
fn saved_address(directory: &Path) -> Option<PushAddress> {
    let text = std::fs::read_to_string(directory.join(ADDRESS_FILE)).ok()?;
    serde_json::from_str(&text).ok()
}

/// The application the accounts log in as, saved beside them so that a push
/// can open an account before the page has run (`telegramApp.ts`; not
/// secret).
#[derive(Serialize, Deserialize, PartialEq)]
struct Application {
    api_id: i32,
    api_hash: String,
}

/// Telegram has no FCM key for the application the session logged in as.
/// Only another session changes that (`clone.rs`).
const REFUSED: &str = "APP_PUSH_APIKEY_MISSING";

const APPLICATION_FILE: &str = "application.json";

pub(crate) fn save_application(root: &Path, api_id: i32, api_hash: &str) {
    let application = Application {
        api_id,
        api_hash: api_hash.to_owned(),
    };
    let path = root.join(APPLICATION_FILE);
    let same = std::fs::read_to_string(&path)
        .ok()
        .and_then(|text| serde_json::from_str::<Application>(&text).ok())
        .is_some_and(|saved| saved == application);
    if !same {
        if let Ok(text) = serde_json::to_string(&application) {
            let _ = crm_chat_network::whole::write(&path, text.as_bytes());
        }
    }
}

fn saved_application(root: &Path) -> Option<(i32, String)> {
    let text = std::fs::read_to_string(root.join(APPLICATION_FILE)).ok()?;
    let application: Application = serde_json::from_str(&text).ok()?;
    Some((application.api_id, application.api_hash))
}

/// The push receiver id Telegram answered `registerDevice` with, kept in
/// the account's folder.
const RECEIVER_FILE: &str = "push_receiver";

/// The account folder under `root` whose saved receiver id is `receiver`.
fn account_with_receiver(root: &Path, receiver: i64) -> Option<String> {
    let wanted = receiver.to_string();
    std::fs::read_dir(root).ok()?.flatten().find_map(|entry| {
        let saved = std::fs::read_to_string(entry.path().join(RECEIVER_FILE)).ok()?;
        let name = entry.file_name().into_string().ok()?;
        (saved.trim() == wanted && crate::valid_account_id(&name).is_ok()).then_some(name)
    })
}

impl Client {
    /// The sender Telegram sends this app's FCM pushes from, by the
    /// application the accounts log in as ([`fcm_sender_for`]).
    pub fn fcm_sender(&self) -> Option<&'static str> {
        fcm_sender_for(saved_application(&self.root).map(|(api_id, _)| api_id))
    }

    /// The account an FCM push is for. Every account on the phone has the
    /// same token, so the push names its account by a receiver id
    /// (`getPushReceiverId`), which Telegram gave each account when it
    /// registered.
    pub async fn account_of_push(&self, payload: &str) -> Result<String, String> {
        let receiver = match functions::get_push_receiver_id_sync(payload.to_owned()) {
            Ok(enums::PushReceiverId::PushReceiverId(receiver)) => receiver.id,
            Err(error) => return Err(public_error(error)),
        };
        let root = self.root.clone();
        rt::blocking(move || account_with_receiver(&root, receiver))
            .await
            .ok_or_else(|| "no account here registered for this push".to_owned())
    }

    /// Has TDLib keep notifications for every account, and register each
    /// account's push address once it is logged in. The Android app's
    /// client alone.
    pub fn enable_push(&self) {
        self.shared
            .push
            .store(true, std::sync::atomic::Ordering::SeqCst);
    }

    pub(crate) fn push_enabled(&self) -> bool {
        self.shared.push.load(std::sync::atomic::Ordering::SeqCst)
    }

    /// For a client that has just logged in: notifications on, and its push
    /// address registered with Telegram.
    pub(crate) async fn push_ready(&self, id: &str, client_id: i32) {
        if !self.push_enabled() {
            return;
        }
        // Once per client: the page reads an account again and again.
        let first = {
            let mut all = self.shared.notifications.lock().expect("notifications");
            let groups = all.entry(client_id).or_default();
            !std::mem::replace(&mut groups.ready, true)
        };
        if !first {
            return;
        }
        for (name, value) in [
            ("notification_group_count_max", GROUP_COUNT),
            ("notification_group_size_max", GROUP_SIZE),
        ] {
            let _ = functions::set_option(
                name.to_owned(),
                Some(enums::OptionValue::Integer(types::OptionValueInteger {
                    value,
                })),
                client_id,
            )
            .await;
        }
        let directory = self.root.join(id);
        if let Some(address) = rt::blocking(move || saved_address(&directory)).await {
            if let Err(error) = self.register_once(id, client_id, address).await {
                crate::diag!("push: registering the address failed ({error})");
            }
        }
    }

    /// Saves where the account's pushes go, or forgets it (`None`), and tells
    /// Telegram at once if the account is logged in; else when it is.
    pub async fn set_push_address(
        &self,
        id: &str,
        address: Option<PushAddress>,
    ) -> Result<(), String> {
        crate::valid_account_id(id)?;
        if let Some(address) = &address {
            // An FCM token Telegram cannot send to is refused here, before
            // it replaces an address that works.
            device_token(address, self.fcm_sender())?;
        }
        if let Some(address @ PushAddress::Fcm { .. }) = &address {
            // Telegram may refuse a token the account's session cannot use
            // (APP_PUSH_APIKEY_MISSING: the session belongs to an
            // application with no FCM key). So the token is registered
            // first, opening the account if it is not, and saved only once
            // taken: a refused one leaves the account's Web Push address,
            // and the app keeps it on UnifiedPush.
            let client_id = self.open_for_push(id).await?;
            self.register_once(id, client_id, address.clone()).await?;
        }
        let directory = self.root.join(id);
        let saved = address.clone();
        let before = rt::blocking(move || {
            if !directory.is_dir() {
                return Err("no such account".to_owned());
            }
            let before = saved_address(&directory);
            let path = directory.join(ADDRESS_FILE);
            match saved {
                Some(address) => serde_json::to_string(&address)
                    .map_err(|_| "could not save the push address".to_owned())
                    .and_then(|text| {
                        crm_chat_network::whole::write(&path, text.as_bytes())
                            .map_err(|_| "could not save the push address".to_owned())
                    })?,
                None => {
                    let _ = std::fs::remove_file(path);
                    let _ = std::fs::remove_file(directory.join(RECEIVER_FILE));
                }
            }
            Ok(before)
        })
        .await?;
        let Ok(client_id) = self.ready_client(id) else {
            return Ok(());
        };
        let address = address.unwrap_or_else(|| forgetting(before.as_ref()));
        self.register_once(id, client_id, address).await
    }

    /// Tells Telegram where the account's pushes go, unless it already took
    /// that address in this process: the session keeps it across restarts
    /// of the client, and Telegram limits `registerDevice` (a flood wait of
    /// many minutes after a handful in a row).
    async fn register_once(
        &self,
        id: &str,
        client_id: i32,
        address: PushAddress,
    ) -> Result<(), String> {
        let registered = |shared: &Shared| {
            shared.registered.lock().expect("registered").get(id) == Some(&address)
        };
        if registered(&self.shared) {
            return Ok(());
        }
        if self.shared.refused.lock().expect("refused").get(id) == Some(&address) {
            return Err(REFUSED.into());
        }
        let sender = self.fcm_sender();
        match register(client_id, &address, sender).await {
            Ok(receiver) => {
                remember_receiver(&self.root.join(id), receiver).await;
                remember_registered(&self.shared, id, address);
                Ok(())
            }
            Err(error) => {
                if error == REFUSED {
                    let mut refused = self.shared.refused.lock().expect("refused");
                    refused.insert(id.to_owned(), address.clone());
                }
                // Telegram named its wait: the address is tried again once
                // it is over, and the caller may wait it out too.
                if let Some(wait) = flood_wait(&error) {
                    let shared = self.shared.clone();
                    let id = id.to_owned();
                    let directory = self.root.join(&id);
                    let _ = crate::backfill::spawn(self, async move {
                        rt::sleep(wait + Duration::from_secs(1)).await;
                        // Unless it was taken meanwhile, or another replaced
                        // it.
                        let taken = shared.registered.lock().expect("registered").get(&id)
                            == Some(&address);
                        let saved = {
                            let directory = directory.clone();
                            rt::blocking(move || saved_address(&directory)).await
                        };
                        let wanted = !taken && saved.as_ref() == Some(&address);
                        if wanted {
                            if let Ok(receiver) = register(client_id, &address, sender).await {
                                remember_receiver(&directory, receiver).await;
                                remember_registered(&shared, &id, address);
                            }
                        }
                    });
                }
                Err(error)
            }
        }
    }

    /// Takes the account's push address back from Telegram, for a session
    /// that will not be used (`clone.rs`). The address stays saved.
    pub(crate) async fn forget_address(&self, id: &str, client_id: i32) {
        let directory = self.root.join(id);
        if let Some(address) = rt::blocking(move || saved_address(&directory)).await {
            let _ = register(client_id, &forgetting(Some(&address)), self.fcm_sender()).await;
        }
    }

    /// Another session of the account registers its push address itself.
    pub(crate) fn forget_registered(&self, id: &str) {
        self.shared
            .registered
            .lock()
            .expect("registered")
            .remove(id);
        self.shared.refused.lock().expect("refused").remove(id);
    }

    /// Opens an account for a push that came while the app was closed: the
    /// application saved beside the accounts, and TDLib's own database.
    pub async fn open_for_push(&self, id: &str) -> Result<i32, String> {
        if let Ok(client_id) = self.ready_client(id) {
            return Ok(client_id);
        }
        let root = self.root.clone();
        let (api_id, api_hash) = rt::blocking(move || saved_application(&root))
            .await
            .ok_or("the app has not opened Telegram yet")?;
        let client_id = self.ensure(id, api_id, &api_hash).await?;
        let phase = self
            .wait_until(client_id, crate::OPEN_TIMEOUT, |_, phase| {
                matches!(
                    phase,
                    crate::Phase::Ready | crate::Phase::WaitPhone | crate::Phase::Failed(_)
                )
            })
            .await
            .unwrap_or(crate::Phase::Failed("timeout".into()));
        if !matches!(phase, crate::Phase::Ready) {
            return Err("account is not logged in".into());
        }
        self.push_ready(id, client_id).await;
        Ok(client_id)
    }

    /// Hands TDLib a decrypted push for the account, then returns the chats
    /// whose notifications changed. An empty payload is a push the app could
    /// not decrypt (a format the UnifiedPush connector does not read): it only
    /// wakes the account, which catches up with Telegram, and TDLib makes the
    /// notifications from what arrives.
    pub async fn process_push(&self, id: &str, payload: &str) -> Result<Vec<NoticeGroup>, String> {
        let work = async {
            let client_id = self.open_for_push(id).await?;
            if payload.is_empty() {
                self.catch_up(client_id).await;
                return Ok::<_, String>(());
            }
            functions::process_push_notification(payload.to_owned(), client_id)
                .await
                .map_err(public_error)?;
            rt::sleep(SETTLE).await;
            Ok(())
        };
        let outcome = rt::timeout(PUSH_TIMEOUT, work)
            .await
            .unwrap_or_else(|_| Err("the push took too long".into()));
        // What changed is shown even when TDLib refused this push.
        let notices = self.notices().await;
        outcome.map(|()| notices)
    }

    /// Waits until TDLib is connected and up to date, then a little longer
    /// for the notifications it makes of what came.
    async fn catch_up(&self, client_id: i32) {
        let deadline = std::time::Instant::now() + CATCH_UP;
        while std::time::Instant::now() < deadline {
            let ready = self
                .shared
                .connection
                .lock()
                .expect("connection")
                .get(&client_id)
                .is_some_and(|state| matches!(state, crate::Connection::Ready));
            if ready {
                break;
            }
            rt::sleep(Duration::from_millis(200)).await;
        }
        rt::sleep(CAUGHT_UP).await;
    }

    /// `Network::news`.
    pub async fn news(&self, seen: u64, wait: Duration) -> u64 {
        let _ = rt::timeout(wait, self.shared.news.past(seen)).await;
        self.shared.news.count()
    }

    /// Whether TDLib still holds notifications back (`Groups::pending`):
    /// they come within half a minute, if the app goes on that long.
    pub fn holds_notices(&self) -> bool {
        let all = self.shared.notifications.lock().expect("notifications");
        all.values().any(|groups| groups.pending)
    }

    /// Every account's chats whose notifications changed since the last call.
    pub async fn notices(&self) -> Vec<NoticeGroup> {
        let changed = {
            let mut all = self.shared.notifications.lock().expect("notifications");
            let mut changed = Vec::new();
            for (client_id, groups) in all.iter_mut() {
                for group_id in std::mem::take(&mut groups.changed) {
                    let group = groups.groups.get(&group_id);
                    changed.push((
                        *client_id,
                        group_id,
                        group.map(|group| group.chat_id),
                        group
                            .map(|group| group.notifications.clone())
                            .unwrap_or_default(),
                    ));
                }
            }
            changed
        };
        let mut out = Vec::new();
        for (client_id, group, chat_id, notifications) in changed {
            let Some(account) = crate::live::account_for(&self.shared, client_id) else {
                continue;
            };
            out.push(notice_group(&account, client_id, group, chat_id, notifications).await);
        }
        out
    }

    /// Reply from a notification: sends `text` to the chat and marks what it
    /// answers read, as the reply shows it was.
    /// The chat stays unread for the other side where `ghost` says so of it;
    /// the answer is then as [`read_notice`](Self::read_notice)'s.
    pub async fn reply_from_notice(
        &self,
        id: &str,
        group: i32,
        text: &str,
        ghost: &(dyn Fn(&str) -> bool + Send + Sync),
    ) -> Result<Option<(String, i64)>, String> {
        let client_id = self.open_for_push(id).await?;
        let Some((chat_id, ..)) = self.group_messages(client_id, group) else {
            return Err("the notification is gone".into());
        };
        let chat = format!("{id}:{chat_id}");
        self.send_message(id, &chat, text, None).await?;
        // The answer goes out either way: TDLib has it.
        Ok(self
            .read_notice(id, group, ghost)
            .await
            .unwrap_or_else(|error| {
                crate::diag!("an answered notification was not marked read: {error}");
                None
            }))
    }

    /// Mark read from a notification: the chat's messages it showed. Where
    /// `ghost` says so of the chat nobody is told: the answer is the chat, read
    /// on this device only, and up to when.
    pub async fn read_notice(
        &self,
        id: &str,
        group: i32,
        ghost: &(dyn Fn(&str) -> bool + Send + Sync),
    ) -> Result<Option<(String, i64)>, String> {
        let client_id = self.open_for_push(id).await?;
        let Some((chat_id, message_ids, newest)) = self.group_messages(client_id, group) else {
            return Ok(None);
        };
        let chat = format!("{id}:{chat_id}");
        let here = ghost(&chat);
        if !message_ids.is_empty() && !here {
            let ids = message_ids.iter().map(i64::to_string).collect::<Vec<_>>();
            self.mark_read(id, &chat, &ids).await?;
        }
        let max = {
            let all = self.shared.notifications.lock().expect("notifications");
            all.get(&client_id)
                .and_then(|groups| groups.groups.get(&group))
                .and_then(|group| group.notifications.iter().map(|n| n.id).max())
        };
        if let Some(max) = max {
            functions::remove_notification_group(group, max, client_id)
                .await
                .map_err(public_error)?;
        }
        Ok((here && newest > 0).then_some((chat, newest)))
    }

    /// Mark read from the notification of `group`, which was `chat`'s when it
    /// was shown: TDLib may know the chat by another group since, or by none.
    pub async fn read_from_notice(
        &self,
        id: &str,
        group: i32,
        chat: &str,
        ghost: &(dyn Fn(&str) -> bool + Send + Sync),
    ) -> Result<Option<(String, i64)>, String> {
        let client_id = self.open_for_push(id).await?;
        let known = self.group_messages(client_id, group);
        if known.is_none() && !chat.is_empty() {
            return self.read_from_chat(id, chat, ghost).await;
        }
        self.read_notice(id, group, ghost).await
    }

    /// As [`read_notice`](Self::read_notice), of the chat `chat`, whose
    /// notification may be another account's: all that TDLib would show of it,
    /// or, when it has nothing to show, the chat's last messages.
    pub async fn read_from_chat(
        &self,
        id: &str,
        chat: &str,
        ghost: &(dyn Fn(&str) -> bool + Send + Sync),
    ) -> Result<Option<(String, i64)>, String> {
        let client_id = self.open_for_push(id).await?;
        let groups: Vec<i32> = {
            let all = self.shared.notifications.lock().expect("notifications");
            let groups = all.get(&client_id).into_iter();
            groups
                .flat_map(|groups| &groups.groups)
                .filter(|(_, group)| format!("{id}:{}", group.chat_id) == chat)
                .map(|(group, _)| *group)
                .collect()
        };
        let mut read = None;
        for group in &groups {
            let one = self.read_notice(id, *group, ghost).await?;
            read = read.max(one);
        }
        if groups.is_empty() {
            let messages = self.messages(id, chat, None).await?;
            if ghost(chat) {
                // Nobody is told; the page has to know it all the same.
                return Ok(newest_of(&messages).map(|at| (chat.to_owned(), at)));
            }
            let ids: Vec<String> = messages
                .iter()
                .filter(|message| !message.outgoing)
                .map(|message| message.id.clone())
                .collect();
            if !ids.is_empty() {
                self.mark_read(id, chat, &ids).await?;
            }
        }
        Ok(read)
    }

    /// Sends `text` to `chat` from a notification that may be another
    /// account's; it is not marked read.
    pub async fn answer_in_chat(&self, id: &str, chat: &str, text: &str) -> Result<(), String> {
        self.open_for_push(id).await?;
        self.send_message(id, chat, text, None).await?;
        Ok(())
    }

    /// The notifications of a topic's messages up to `upto`.
    pub(crate) fn topic_notices(
        &self,
        client_id: i32,
        chat_id: i64,
        topic: i32,
        upto: i64,
    ) -> Vec<(i32, i32)> {
        let all = self.shared.notifications.lock().expect("notifications");
        all.get(&client_id)
            .into_iter()
            .flat_map(|kept| &kept.groups)
            .filter(|(_, group)| group.chat_id == chat_id)
            .flat_map(|(id, group)| group.notifications.iter().map(move |shown| (*id, shown)))
            .filter(|(_, shown)| match &shown.r#type {
                NotificationType::NewMessage(new) => {
                    new.message.id <= upto && crate::forums::topic_of(&new.message) == topic
                }
                _ => false,
            })
            .map(|(group, shown)| (group, shown.id))
            .collect()
    }

    /// A notification group's chat, the messages its notifications show, and
    /// when the newest of them came.
    fn group_messages(&self, client_id: i32, group: i32) -> Option<(i64, Vec<i64>, i64)> {
        let all = self.shared.notifications.lock().expect("notifications");
        let group = all.get(&client_id)?.groups.get(&group)?;
        let ids = group
            .notifications
            .iter()
            .filter_map(|notification| match &notification.r#type {
                NotificationType::NewMessage(new) => Some(new.message.id),
                NotificationType::NewPushMessage(push) => Some(push.message_id),
                _ => None,
            })
            .collect();
        let newest = group.notifications.iter().map(|shown| shown.date).max();
        Some((group.chat_id, ids, newest.map_or(0, i64::from)))
    }
}

/// When the newest of the others' messages was written.
fn newest_of(messages: &[crm_chat_core::Message]) -> Option<i64> {
    let theirs = messages.iter().filter(|message| !message.outgoing);
    theirs.map(|message| i64::from(message.date)).max()
}

/// This app's own Telegram application (my.telegram.org;
/// `web/src/telegramApp.ts`).
pub const OWN_API_ID: i32 = 705_358;

/// The app's own Firebase project (`crm-chat-cb3deb`): the project number
/// Telegram sends that application's pushes from. The project's key is
/// uploaded at my.telegram.org, under the application's push credentials
/// (`docs/plans/android-native-push.md`).
pub const OWN_FCM_SENDER: &str = "770957351588";

/// The sender Telegram sends FCM from to accounts logged in as `api_id`:
/// the build's own (`CRM_CHAT_TELEGRAM_FCM_SENDER`, for a build with
/// another application), else this app's for its own id. `None`: Telegram
/// has no FCM credential for the application that is known here, and the
/// app gives Telegram a Web Push address instead.
pub fn fcm_sender_for(api_id: Option<i32>) -> Option<&'static str> {
    if let Some(sender) =
        option_env!("CRM_CHAT_TELEGRAM_FCM_SENDER").filter(|sender| !sender.is_empty())
    {
        return Some(sender);
    }
    (api_id == Some(OWN_API_ID)).then_some(OWN_FCM_SENDER)
}

/// What `registerDevice` is given for an address. An FCM token goes with
/// `encrypt`: Telegram then encrypts the push with a key TDLib keeps, and
/// `processPushNotification` reads it, so Google's servers carry no text.
/// A token minted for a sender other than `sender` (the one Telegram sends
/// from) is refused; an empty one (forgetting) is not checked.
fn device_token(address: &PushAddress, sender: Option<&str>) -> Result<enums::DeviceToken, String> {
    let fcm = match address {
        PushAddress::WebPush(address) => {
            return Ok(enums::DeviceToken::WebPush(types::DeviceTokenWebPush {
                endpoint: address.endpoint.clone(),
                p256dh_base64url: address.p256dh.clone(),
                auth_base64url: address.auth.clone(),
            }))
        }
        PushAddress::Fcm { fcm } => fcm,
    };
    if !fcm.token.is_empty() {
        let Some(sender) = sender else {
            return Err(
                "Telegram has no FCM sender for this app; give it a Web Push address".into(),
            );
        };
        if sender != fcm.sender {
            return Err(format!(
                "the FCM token is for sender {}, and Telegram sends from {sender}",
                fcm.sender
            ));
        }
    }
    Ok(enums::DeviceToken::FirebaseCloudMessaging(
        types::DeviceTokenFirebaseCloudMessaging {
            token: fcm.token.clone(),
            encrypt: true,
        },
    ))
}

/// The empty address that unregisters what was registered before, of the
/// same kind: Telegram forgets a device by its token's kind.
fn forgetting(before: Option<&PushAddress>) -> PushAddress {
    match before {
        Some(PushAddress::Fcm { fcm }) => PushAddress::from(FcmToken {
            token: String::new(),
            sender: fcm.sender.clone(),
        }),
        _ => PushAddress::from(WebPushAddress {
            endpoint: String::new(),
            p256dh: String::new(),
            auth: String::new(),
        }),
    }
}

/// Which account an FCM push is for: one token serves them all
/// (`account_of_push`), so each account keeps the receiver id Telegram gave.
async fn remember_receiver(directory: &Path, receiver: i64) {
    let directory = directory.to_owned();
    rt::blocking(move || {
        let _ = crm_chat_network::whole::write(
            &directory.join(RECEIVER_FILE),
            receiver.to_string().as_bytes(),
        );
    })
    .await;
}

fn remember_registered(shared: &Shared, id: &str, address: PushAddress) {
    shared
        .registered
        .lock()
        .expect("registered")
        .insert(id.to_owned(), address);
}

/// The wait a `FLOOD_WAIT_N` error names (as `public_error` writes it).
pub fn flood_wait(error: &str) -> Option<Duration> {
    error
        .strip_prefix("FLOOD_WAIT_")
        .and_then(|seconds| seconds.parse::<u64>().ok())
        .map(Duration::from_secs)
}

/// `registerDevice` with the address; an empty one unregisters.
async fn register(
    client_id: i32,
    address: &PushAddress,
    sender: Option<&str>,
) -> Result<i64, String> {
    functions::register_device(device_token(address, sender)?, Vec::new(), client_id)
        .await
        .map(|enums::PushReceiverId::PushReceiverId(receiver)| receiver.id)
        .map_err(public_error)
}

async fn notice_group(
    account: &str,
    client_id: i32,
    group: i32,
    chat_id: Option<i64>,
    notifications: Vec<types::Notification>,
) -> NoticeGroup {
    let chat_id = chat_id.unwrap_or_default();
    let (title, is_group, one) = match functions::get_chat(chat_id, client_id).await {
        Ok(enums::Chat::Chat(chat)) => {
            let is_group = !matches!(
                chat.r#type,
                enums::ChatType::Private(_) | enums::ChatType::Secret(_)
            );
            let one = crate::one_of(&chat.r#type, chat_id);
            (chat.title, is_group, one)
        }
        Err(_) => (String::new(), false, None),
    };
    let mut notices = Vec::new();
    for notification in notifications {
        let sender_id = sender_id(&notification.r#type);
        let thread = match &notification.r#type {
            NotificationType::NewMessage(new) => {
                crate::threads::thread_name(new.message.topic_id.as_ref())
            }
            _ => None,
        };
        let (sender, (text, label)) = notice_text(client_id, notification.r#type).await;
        notices.push(Notice {
            id: notification.id,
            date: notification.date,
            sender,
            sender_id,
            thread,
            text,
            label,
            silent: notification.is_silent,
        });
    }
    NoticeGroup {
        account: account.to_owned(),
        group,
        chat_id: format!("{account}:{chat_id}"),
        title,
        is_group,
        one,
        notices,
    }
}

/// A text, and whether it is this app's own words.
type Said = (String, bool);

/// Who a notification is from and what it says.
async fn notice_text(client_id: i32, kind: NotificationType) -> (String, Said) {
    match kind {
        NotificationType::NewMessage(new) => {
            let sender = sender_name(client_id, &new.message.sender_id).await;
            let mut told = [crate::message_from_td(new.message.clone())];
            if new.show_preview && told[0].service.is_some() {
                crate::enrich::enrich(&mut told, new.message.chat_id, client_id).await;
                let [line] = told;
                return (String::new(), (line.text, true));
            }
            let text = if new.show_preview {
                let label = crate::is_label(&new.message.content);
                (crate::rich::preview_text(new.message.content), label)
            } else {
                Said::default()
            };
            (sender, or_new_message(text))
        }
        NotificationType::NewPushMessage(push) => {
            (push.sender_name, or_new_message(push_text(push.content)))
        }
        NotificationType::NewSecretChat => (String::new(), ("Secret chat".into(), true)),
        NotificationType::NewCall(_) => (String::new(), ("Call".into(), true)),
    }
}

fn or_new_message(said: Said) -> Said {
    if said.0.trim().is_empty() {
        ("New message".into(), true)
    } else {
        said
    }
}

/// The person who sent what a notification tells of, as the page has them.
fn sender_id(kind: &NotificationType) -> String {
    let sender = match kind {
        NotificationType::NewMessage(new) => &new.message.sender_id,
        NotificationType::NewPushMessage(push) => &push.sender_id,
        NotificationType::NewSecretChat | NotificationType::NewCall(_) => return String::new(),
    };
    match sender {
        MessageSender::User(user) => format!("user:{}", user.user_id),
        MessageSender::Chat(_) => String::new(),
    }
}

async fn sender_name(client_id: i32, sender: &MessageSender) -> String {
    match sender {
        MessageSender::User(user) => match functions::get_user(user.user_id, client_id).await {
            Ok(enums::User::User(user)) => format!("{} {}", user.first_name, user.last_name)
                .trim()
                .to_owned(),
            Err(_) => String::new(),
        },
        MessageSender::Chat(chat) => match functions::get_chat(chat.chat_id, client_id).await {
            Ok(enums::Chat::Chat(chat)) => chat.title,
            Err(_) => String::new(),
        },
    }
}

/// A push's text before TDLib has the message itself: the words the chat
/// list uses for each kind.
fn push_text(content: PushMessageContent) -> Said {
    let labelled = |caption: String, label: &str| {
        if caption.trim().is_empty() {
            (label.to_owned(), true)
        } else {
            (caption, false)
        }
    };
    let own = |label: &str| (label.to_owned(), true);
    match content {
        PushMessageContent::Text(text) => (text.text, false),
        PushMessageContent::Photo(photo) => labelled(photo.caption, "Photo"),
        PushMessageContent::Video(video) => labelled(video.caption, "Video"),
        PushMessageContent::Animation(gif) => labelled(gif.caption, "GIF"),
        PushMessageContent::Document(_) => own("File"),
        PushMessageContent::Sticker(sticker) => labelled(sticker.emoji, "Sticker"),
        PushMessageContent::VoiceNote(_) => own("Voice message"),
        PushMessageContent::VideoNote(_) => own("Video message"),
        PushMessageContent::Audio(_) => own("Audio file"),
        PushMessageContent::Contact(_) => own("Contact"),
        PushMessageContent::Location(_) => own("Location"),
        PushMessageContent::Poll(poll) => labelled(poll.question, "Poll"),
        PushMessageContent::MediaAlbum(_) => own("Album"),
        _ => Said::default(),
    }
}

#[cfg(test)]
mod tests {
    use super::{
        account_with_receiver, device_token, fcm_sender_for, forgetting, record, saved_address,
        PushAddress, OWN_API_ID, OWN_FCM_SENDER, RECEIVER_FILE,
    };
    use crate::Shared;
    use crm_chat_core::{FcmToken, WebPushAddress};
    use tdlib_rs::enums::{self, NotificationType, Update};
    use tdlib_rs::types;

    fn push_notification(id: i32) -> types::Notification {
        types::Notification {
            id,
            date: 1,
            is_silent: false,
            r#type: NotificationType::NewPushMessage(types::NotificationTypeNewPushMessage {
                message_id: i64::from(id) << 20,
                sender_id: enums::MessageSender::User(types::MessageSenderUser { user_id: 7 }),
                sender_name: "Ann".into(),
                is_outgoing: false,
                content: enums::PushMessageContent::Text(types::PushMessageContentText {
                    text: "hi".into(),
                    is_pinned: false,
                }),
            }),
        }
    }

    fn group_update(added: Vec<i32>, removed: Vec<i32>) -> Update {
        Update::NotificationGroup(types::UpdateNotificationGroup {
            notification_group_id: 3,
            r#type: enums::NotificationGroupType::Messages,
            chat_id: 42,
            notification_settings_chat_id: 42,
            notification_sound_id: 0,
            total_count: added.len() as i32,
            added_notifications: added.into_iter().map(push_notification).collect(),
            removed_notification_ids: removed,
        })
    }

    #[test]
    fn a_group_gains_and_loses_notifications_and_is_marked_changed() {
        let shared = Shared::new();
        assert!(record(&shared, 1, group_update(vec![1, 2], vec![])).is_none());
        {
            let mut all = shared.notifications.lock().unwrap();
            let groups = all.get_mut(&1).unwrap();
            assert_eq!(groups.groups[&3].notifications.len(), 2);
            assert_eq!(groups.groups[&3].chat_id, 42);
            assert!(groups.changed.contains(&3));
            groups.changed.clear();
        }
        record(&shared, 1, group_update(vec![], vec![1, 2]));
        let all = shared.notifications.lock().unwrap();
        let groups = &all[&1];
        assert!(!groups.groups.contains_key(&3), "an empty group is gone");
        assert!(groups.changed.contains(&3), "and the app is told");
    }

    #[test]
    fn other_updates_pass_through() {
        let shared = Shared::new();
        let update = Update::HavePendingNotifications(types::UpdateHavePendingNotifications {
            have_delayed_notifications: false,
            have_unreceived_notifications: false,
        });
        assert!(record(&shared, 1, update).is_some());
        assert!(!shared.notifications.lock().unwrap()[&1].pending);
        let held = Update::HavePendingNotifications(types::UpdateHavePendingNotifications {
            have_delayed_notifications: true,
            have_unreceived_notifications: false,
        });
        record(&shared, 1, held);
        assert!(shared.notifications.lock().unwrap()[&1].pending);
    }

    #[test]
    fn the_address_is_read_back_as_saved() {
        let directory = std::env::temp_dir().join(format!("crm-chat-push-{}", std::process::id()));
        std::fs::create_dir_all(&directory).unwrap();
        assert_eq!(saved_address(&directory), None);
        let address = PushAddress::from(WebPushAddress {
            endpoint: "https://push.example/wpush/v1/abc".into(),
            p256dh: "BKey".into(),
            auth: "secret".into(),
        });
        std::fs::write(
            directory.join(super::ADDRESS_FILE),
            serde_json::to_string(&address).unwrap(),
        )
        .unwrap();
        assert_eq!(saved_address(&directory), Some(address));
        std::fs::remove_dir_all(&directory).unwrap();
    }

    fn fcm(token: &str, sender: &str) -> PushAddress {
        PushAddress::from(FcmToken {
            token: token.into(),
            sender: sender.into(),
        })
    }

    #[test]
    fn an_fcm_token_goes_encrypted_and_only_for_telegrams_sender() {
        assert!(
            device_token(&fcm("t", "1"), None).is_err(),
            "no sender configured"
        );
        assert!(
            device_token(&fcm("t", "1"), Some("2")).is_err(),
            "another sender"
        );
        assert_eq!(
            device_token(&fcm("t", "2"), Some("2")),
            Ok(enums::DeviceToken::FirebaseCloudMessaging(
                types::DeviceTokenFirebaseCloudMessaging {
                    token: "t".into(),
                    encrypt: true,
                }
            ))
        );
        assert!(
            device_token(&fcm("", "1"), None).is_ok(),
            "forgetting is not checked"
        );
    }

    #[test]
    fn forgetting_unregisters_the_kind_that_was_registered() {
        assert_eq!(forgetting(Some(&fcm("t", "2"))), fcm("", "2"));
        let web = forgetting(None);
        assert_eq!(
            web.web_push().map(|address| address.endpoint.as_str()),
            Some("")
        );
    }

    #[test]
    fn telegram_sends_fcm_for_our_own_application_only() {
        if option_env!("CRM_CHAT_TELEGRAM_FCM_SENDER").is_some_and(|sender| !sender.is_empty()) {
            return;
        }
        assert_eq!(fcm_sender_for(Some(OWN_API_ID)), Some(OWN_FCM_SENDER));
        assert_eq!(fcm_sender_for(Some(4)), None);
        assert_eq!(fcm_sender_for(None), None);
    }

    #[test]
    fn a_push_finds_its_account_by_receiver_id() {
        let root = std::env::temp_dir().join(format!("crm-chat-receiver-{}", std::process::id()));
        for (account, receiver) in [("one", "11"), ("two", "-22")] {
            std::fs::create_dir_all(root.join(account)).unwrap();
            std::fs::write(root.join(account).join(RECEIVER_FILE), receiver).unwrap();
        }
        std::fs::create_dir_all(root.join("three")).unwrap();
        assert_eq!(account_with_receiver(&root, -22).as_deref(), Some("two"));
        assert_eq!(account_with_receiver(&root, 11).as_deref(), Some("one"));
        assert_eq!(account_with_receiver(&root, 33), None);
        std::fs::remove_dir_all(&root).unwrap();
    }
}

#[cfg(test)]
mod flood_tests {
    use std::time::Duration;

    #[test]
    fn a_flood_wait_names_its_seconds() {
        assert_eq!(
            super::flood_wait("FLOOD_WAIT_602"),
            Some(Duration::from_secs(602))
        );
        assert_eq!(super::flood_wait("PEER_FLOOD"), None);
    }
}
