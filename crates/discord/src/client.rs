//! High-level asynchronous Discord account client combining QR Remote Auth,
//! persisted sessions, REST API v9, and Gateway v9 live updates.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use crm_chat_network::Recent;
use tokio::sync::{broadcast, RwLock};

use crate::error::{Error, Result};
use crate::gateway::{self, GatewayCommand, GatewayHandle};
use crate::model::{
    account_from_wire, guess_mime, message_from_wire, Account, ChatPreview, ClientStateCache,
    HistoryPage, LiveEvent, Media, Message, QrLoginEvent, Topic, UploadMedia,
};
use crate::proto::gateway::IdentifyPresence;
use crate::qr;
use crate::remote_auth;
use crate::rest::RestClient;
use crate::session::SessionStore;
use crate::snowflake;

/// How long a profile is good for without asking Discord again.
const PROFILE_GOOD_FOR: Duration = Duration::from_secs(60);
const COMMANDS_GOOD_FOR: Duration = Duration::from_secs(10 * 60);
const DEFAULT_READY_TIMEOUT: Duration = Duration::from_secs(30);

/// One logged-in Discord account connected via REST v9 and optionally Gateway v9.
pub struct Client {
    store: SessionStore,
    pub(crate) rest: RestClient,
    state: Arc<RwLock<ClientStateCache>>,
    gateway: Option<GatewayHandle>,
    /// Profiles asked for lately: one is often opened twice in a row.
    profiles: Recent<serde_json::Value>,
    /// The bots' commands of a server or chat (`bots.rs`).
    pub(crate) command_index: Recent<serde_json::Value>,
}

impl Client {
    /// Runs interactive QR Remote Auth v2 login, writes the QR PNG to `qr_png_path`
    /// (if provided), saves the resulting session in `session_dir`, and returns the logged-in
    /// [`Account`].
    pub async fn login_qr<F>(
        session_dir: impl Into<PathBuf>,
        qr_png_path: Option<&Path>,
        mut on_event: F,
    ) -> Result<Account>
    where
        F: FnMut(QrLoginEvent),
    {
        let store = SessionStore::new(session_dir);
        let qr_path = qr_png_path.map(Path::to_path_buf);
        let mut qr_write_error: Option<Error> = None;

        let session = remote_auth::run_qr_login(|event| {
            if let QrLoginEvent::Qr { ref url, .. } = event {
                if let Some(ref path) = qr_path {
                    if let Err(err) = qr::write_qr_png(url, path) {
                        qr_write_error = Some(err);
                    }
                }
            }
            on_event(event);
        })
        .await?;

        if let Some(err) = qr_write_error {
            return Err(err);
        }

        store.save(&session).await?;
        let display_name = session
            .display_name
            .clone()
            .unwrap_or_else(|| session.username.clone());
        Ok(Account {
            avatar_url: crate::model::user_avatar_url(
                &session.user_id,
                session.avatar_hash.as_deref(),
            ),
            id: session.user_id,
            username: session.username,
            display_name,
        })
    }

    /// Opens an existing logged-in account from `session_dir`, connects Gateway v9,
    /// waits for `READY` (populating Dialogs, Groups, Forums, Topics, and read states),
    /// and returns a live [`Client`].
    pub async fn open(session_dir: impl Into<PathBuf>) -> Result<Self> {
        Self::open_at(gateway::DEFAULT_GATEWAY_URL, session_dir).await
    }

    /// [`open`](Self::open) with the Gateway at another address: a test's
    /// own server.
    pub(crate) async fn open_at(gateway: &str, session_dir: impl Into<PathBuf>) -> Result<Self> {
        let store = SessionStore::new(session_dir);
        let mut session = store.load().await?.ok_or_else(|| {
            Error::Unauthorized(format!(
                "no saved Discord session in {} (run login first)",
                store.dir().display()
            ))
        })?;

        #[allow(unused_mut)]
        let mut rest = Self::rest_for(&store, &mut session).await?;
        // A test's own server answers both.
        #[cfg(test)]
        if let Some(host) = gateway.strip_prefix("ws://") {
            rest.api_base = format!("http://{host}/api/v9");
        }

        // The Gateway and REST share one session: a token READY rotates is
        // the one the next request sends.
        let state = Arc::new(RwLock::new(ClientStateCache::default()));
        let gateway = gateway::spawn_gateway_at(
            gateway,
            rest.clone(),
            store.clone(),
            Arc::clone(&state),
            DEFAULT_READY_TIMEOUT,
        )
        .await?;

        Ok(Self {
            store,
            rest,
            state,
            gateway: Some(gateway),
            profiles: Recent::new(PROFILE_GOOD_FOR),
            command_index: Recent::new(COMMANDS_GOOD_FOR),
        })
    }

    /// Opens an existing logged-in account from `session_dir` using REST v9 only
    /// (without connecting the Gateway WebSocket).
    ///
    /// Useful for one-shot commands (`whoami`, `send`, `reply`, `react`, `history`,
    /// `download`, `ack`, `typing`). For the full chat list including Forums (servers)
    /// and Topics or live updates, use [`Client::open`].
    pub async fn open_rest(session_dir: impl Into<PathBuf>) -> Result<Self> {
        let store = SessionStore::new(session_dir);
        let mut session = store.load().await?.ok_or_else(|| {
            Error::Unauthorized(format!(
                "no saved Discord session in {} (run login first)",
                store.dir().display()
            ))
        })?;

        let rest = Self::rest_for(&store, &mut session).await?;

        let wire_user = rest.current_user().await?;
        let account = account_from_wire(&wire_user);
        let state = Arc::new(RwLock::new(ClientStateCache::default()));
        {
            let mut cache = state.write().await;
            cache.account = Some(account);
            cache.know(crate::model::sender_from_wire(&wire_user));
        }
        let _ = rest.keep_session(&store).await;

        Ok(Self {
            store,
            rest,
            state,
            gateway: None,
            profiles: Recent::new(PROFILE_GOOD_FOR),
            command_index: Recent::new(COMMANDS_GOOD_FOR),
        })
    }

    /// The REST client of a saved session, its build number refreshed once a
    /// day and its identity saved as it will be presented.
    async fn rest_for(store: &SessionStore, session: &mut crate::Session) -> Result<RestClient> {
        let rest = RestClient::with_session(session.clone())?.with_store(store.clone());
        if session.needs_build_number_refresh() {
            if let Ok(build) = rest.refresh_client_build_number().await {
                session.client_build_number = build;
                session.build_number_fetched_at = crate::session::now_unix_secs();
            }
        }
        let _ = rest.keep_session(store).await;
        Ok(rest)
    }

    /// What the ids in texts are called, kept up as Discord says more.
    pub(crate) async fn names(&self) -> Arc<std::sync::RwLock<crate::text::Names>> {
        Arc::clone(&self.state.read().await.names)
    }

    /// Returns the logged-in account profile.
    pub async fn account(&self) -> Result<Account> {
        if let Some(account) = self.state.read().await.account.clone() {
            return Ok(account);
        }
        let wire = self.rest.current_user().await?;
        Ok(account_from_wire(&wire))
    }

    /// Returns the chat list (Dialogs, Groups, and Forums with their Topics), newest activity first.
    ///
    /// If opened via [`Client::open_rest`], fetches Dialogs and Groups via REST.
    pub async fn chats(&self) -> Result<Vec<ChatPreview>> {
        if self.gateway.is_none() {
            let channels = self.rest.private_channels().await?;
            self.state.write().await.merge_private_channels(&channels);
        }
        let mut state = self.state.write().await;
        state.quieten();
        Ok(state.all_chats())
    }

    /// The channels' newest messages that came with the servers since the
    /// last call: nothing is asked for them.
    pub(crate) async fn take_said(&self) -> Vec<Message> {
        std::mem::take(&mut self.state.write().await.said)
    }

    /// Whether this account may read what was written in a channel before.
    pub(crate) async fn may_look_back(&self, forum_id: &str, channel: &str) -> bool {
        let me = self.self_user_id().await;
        let state = self.state.read().await;
        let server = state.servers.get(forum_id);
        server.is_none_or(|server| server.may_look_back(&me, channel))
    }

    /// Returns all readable text/announcement/thread Topics inside a Forum (Discord server).
    pub async fn topics(&self, forum_id: &str) -> Vec<Topic> {
        let mut state = self.state.write().await;
        state.quieten();
        state.forum_topics(forum_id)
    }

    /// Sends a lazy subscription (`op: 37` `GUILD_SUBSCRIPTIONS_BULK`) for a Forum and optional Topic.
    ///
    /// Official Discord clients send this when opening a server topic to receive typing
    /// and thread/member events without scraping every server on login.
    pub fn subscribe_topic(&self, forum_id: &str, topic_id: Option<&str>) -> Result<()> {
        let Some(gw) = &self.gateway else {
            return Err(Error::Gateway("client opened in REST-only mode".to_owned()));
        };
        gw.commands
            .send(GatewayCommand::SubscribeForum {
                forum_id: forum_id.to_owned(),
                topic_id: topic_id.map(ToOwned::to_owned),
            })
            .map_err(|_| Error::Gateway("gateway command channel closed".to_owned()))
    }

    /// Tells the Gateway how the account is shown.
    pub(crate) fn tell_presence(&self, presence: IdentifyPresence) -> Result<()> {
        let Some(gw) = &self.gateway else {
            return Ok(());
        };
        gw.commands
            .send(GatewayCommand::Presence(presence))
            .map_err(|_| Error::Gateway("gateway command channel closed".to_owned()))
    }

    /// Fetches one page of message history for a Dialog, Group, or Forum Topic (newest first).
    ///
    /// `target_id` accepts either a plain snowflake id or `<forum_id>~t<topic_id>`.
    pub async fn history(
        &self,
        target_id: &str,
        before: Option<&str>,
        limit: u8,
    ) -> Result<HistoryPage> {
        let (parsed_forum, raw_id) = snowflake::parse_target_id(target_id)?;
        let raw_id_str = raw_id.to_string();
        let (forum_override, last) = {
            let cache = self.state.read().await;
            let forum = parsed_forum
                .map(|f| f.to_string())
                .or_else(|| cache.topic_to_forum.get(&raw_id_str).cloned());
            (forum, cache.last_named(&raw_id_str).map(ToOwned::to_owned))
        };
        let self_id = self.self_user_id().await;

        let wire_messages = self.rest.messages(target_id, before, None, limit).await?;
        let messages: Vec<Message> = wire_messages
            .iter()
            .map(|m| message_from_wire(m, &self_id, forum_override.as_deref()))
            .collect();
        if before.is_none() {
            let page = messages
                .iter()
                .map(|message| (message.id.as_str(), message.outgoing));
            let mut state = self.state.write().await;
            let whole = messages.len() < usize::from(limit);
            state.end_loaded(&raw_id_str, last.as_deref(), page, whole);
        }
        let next_before = messages.last().map(|m| m.id.clone());
        Ok(HistoryPage {
            messages,
            next_before,
        })
    }

    /// The stranger a DM is with ([`crate::strangers`]).
    pub async fn stranger(&self, target_id: &str) -> Option<crate::strangers::Stranger> {
        crate::strangers::stranger(&*self.state.read().await, target_id)
    }

    /// Sends a text message to a Dialog, Group, or Forum Topic.
    pub async fn send_text(&self, target_id: &str, text: &str) -> Result<Message> {
        let forum_id = self.resolve_forum_id(target_id).await?;
        let wire = self
            .rest
            .send_text(
                target_id,
                text,
                None,
                forum_id.as_deref(),
                &snowflake::generate_nonce(),
                false,
            )
            .await?;
        let self_id = self.self_user_id().await;
        Ok(message_from_wire(&wire, &self_id, forum_id.as_deref()))
    }

    /// Sends a text, as a reply when one is named, under a nonce of the
    /// caller's: the same one when it is tried again.
    pub(crate) async fn send_text_as(
        &self,
        nonce: &str,
        target_id: &str,
        text: &str,
        reply_to: Option<&str>,
        silent: bool,
    ) -> Result<Message> {
        let forum_id = self.resolve_forum_id(target_id).await?;
        let wire = self
            .rest
            .send_text(
                target_id,
                text,
                reply_to,
                forum_id.as_deref(),
                nonce,
                silent,
            )
            .await?;
        let self_id = self.self_user_id().await;
        Ok(message_from_wire(&wire, &self_id, forum_id.as_deref()))
    }

    /// Sends a text reply quoting `reply_to_message_id`.
    pub async fn reply_text(
        &self,
        target_id: &str,
        reply_to_message_id: &str,
        text: &str,
    ) -> Result<Message> {
        let forum_id = self.resolve_forum_id(target_id).await?;
        let wire = self
            .rest
            .send_text(
                target_id,
                text,
                Some(reply_to_message_id),
                forum_id.as_deref(),
                &snowflake::generate_nonce(),
                false,
            )
            .await?;
        let self_id = self.self_user_id().await;
        Ok(message_from_wire(&wire, &self_id, forum_id.as_deref()))
    }

    /// Edits one of this account's messages.
    pub async fn edit_message(
        &self,
        target_id: &str,
        message_id: &str,
        new_text: &str,
    ) -> Result<Message> {
        let forum_id = self.resolve_forum_id(target_id).await?;
        let wire = self
            .rest
            .edit_message(target_id, message_id, new_text)
            .await?;
        let self_id = self.self_user_id().await;
        Ok(message_from_wire(&wire, &self_id, forum_id.as_deref()))
    }

    /// Keeps only these files of an own message; answers it as it is then.
    pub(crate) async fn keep_files(
        &self,
        target_id: &str,
        message_id: &str,
        keep: &[String],
    ) -> Result<Message> {
        let forum_id = self.resolve_forum_id(target_id).await?;
        let wire = self
            .rest
            .keep_attachments(target_id, message_id, keep)
            .await?;
        let self_id = self.self_user_id().await;
        Ok(message_from_wire(&wire, &self_id, forum_id.as_deref()))
    }

    /// Makes a group DM named `name` of the account and `members` (user
    /// ids, the account's friends): made empty, then each added, then
    /// named. Answers its row, kept in the chat list at once.
    pub async fn create_group(&self, name: &str, members: &[String]) -> Result<ChatPreview> {
        let made = self.rest.create_group_dm(&[]).await?;
        for member in members {
            if let Err(err) = self.rest.add_recipient(&made.id, member).await {
                // Not left behind half made.
                let _ = self.rest.leave_group_dm(&made.id).await;
                return Err(err);
            }
        }
        let named = self.rest.rename_group_dm(&made.id, name).await?;
        let mut state = self.state.write().await;
        state.merge_private_channels(&[named]);
        state
            .dialogs_and_groups
            .get(&made.id)
            .cloned()
            .ok_or_else(|| Error::Protocol(format!("the new group {} is not a group", made.id)))
    }

    pub async fn rename_group(&self, channel_id: &str, name: &str) -> Result<()> {
        let named = self.rest.rename_group_dm(channel_id, name).await?;
        self.state.write().await.merge_private_channels(&[named]);
        Ok(())
    }

    /// Leaves a group DM; it goes from the chat list.
    pub async fn leave_group(&self, channel_id: &str) -> Result<()> {
        self.rest.leave_group_dm(channel_id).await?;
        self.state
            .write()
            .await
            .dialogs_and_groups
            .remove(channel_id);
        Ok(())
    }

    /// Takes a group DM the account owns down: Discord has no deleting
    /// one, but it ends with its last member, so every other member is
    /// removed and then the account leaves.
    pub async fn delete_group(&self, channel_id: &str) -> Result<()> {
        let self_id = self.self_user_id().await;
        let channel = self.rest.private_channel(channel_id).await?;
        let members: Vec<String> = if channel.recipient_ids.is_empty() {
            channel
                .recipients
                .iter()
                .map(|u| u.id.get().to_string())
                .collect()
        } else {
            channel.recipient_ids.clone()
        };
        for member in members.iter().filter(|m| **m != self_id) {
            self.rest.remove_recipient(channel_id, member).await?;
        }
        self.leave_group(channel_id).await
    }

    /// Deletes a message.
    pub async fn delete_message(&self, target_id: &str, message_id: &str) -> Result<()> {
        self.rest.delete_message(target_id, message_id).await
    }

    /// Adds an emoji reaction (`"🔥"` or `"custom_name:id"`).
    pub async fn react(&self, target_id: &str, message_id: &str, emoji: &str) -> Result<()> {
        self.rest.add_reaction(target_id, message_id, emoji).await
    }

    /// Who gave a message one reaction.
    pub async fn reactors(
        &self,
        target_id: &str,
        message_id: &str,
        emoji: &str,
        after: Option<&str>,
        limit: usize,
    ) -> Result<Vec<crate::model::Sender>> {
        let users = self
            .rest
            .reactors(target_id, message_id, emoji, after, limit)
            .await?;
        let mut state = self.state.write().await;
        Ok(users
            .iter()
            .filter_map(|user| {
                state.learn_user(user);
                state.users.get(user["id"].as_str()?).cloned()
            })
            .collect())
    }

    /// Removes this account's emoji reaction.
    pub async fn unreact(&self, target_id: &str, message_id: &str, emoji: &str) -> Result<()> {
        self.rest
            .remove_reaction(target_id, message_id, emoji)
            .await
    }

    /// Uploads and sends a media attachment (photo, video, document) via Discord's 2-step flow.
    pub async fn send_media(
        &self,
        target_id: &str,
        upload: &UploadMedia,
        caption: Option<&str>,
        reply_to_message_id: Option<&str>,
    ) -> Result<Message> {
        let uploads = std::slice::from_ref(upload);
        self.send_files(target_id, uploads, caption, reply_to_message_id, false)
            .await
    }

    /// Sends several files in one message, as Discord's own app does.
    pub async fn send_files(
        &self,
        target_id: &str,
        uploads: &[UploadMedia],
        caption: Option<&str>,
        reply_to_message_id: Option<&str>,
        silent: bool,
    ) -> Result<Message> {
        let forum_id = self.resolve_forum_id(target_id).await?;
        let wire = self
            .rest
            .send_files(
                target_id,
                uploads,
                caption,
                reply_to_message_id,
                forum_id.as_deref(),
                silent,
            )
            .await?;
        let self_id = self.self_user_id().await;
        Ok(message_from_wire(&wire, &self_id, forum_id.as_deref()))
    }

    /// Reads a local file from disk and sends it as a photo or file attachment.
    pub async fn send_file_path(
        &self,
        target_id: &str,
        path: &Path,
        caption: Option<&str>,
        reply_to_message_id: Option<&str>,
    ) -> Result<Message> {
        let bytes = tokio::fs::read(path)
            .await
            .map_err(|err| Error::Media(format!("read {}: {err}", path.display())))?;
        let filename = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("attachment.bin")
            .to_owned();
        let mime = guess_mime(&filename).to_owned();
        let upload = UploadMedia {
            filename,
            mime,
            bytes,
            description: None,
        };
        self.send_media(target_id, &upload, caption, reply_to_message_id)
            .await
    }

    /// Sends an OGG/Opus voice message (`IS_VOICE_MESSAGE` flag, duration, and waveform).
    ///
    /// If `duration_secs` or `waveform` are `None`, they are derived automatically from the
    /// OGG/Opus bitstream.
    pub async fn send_voice(
        &self,
        target_id: &str,
        ogg_opus_bytes: &[u8],
        duration_secs: Option<f64>,
        waveform: Option<&[u8]>,
        reply_to_message_id: Option<&str>,
    ) -> Result<Message> {
        let forum_id = self.resolve_forum_id(target_id).await?;
        let wire = self
            .rest
            .send_voice_message(
                target_id,
                ogg_opus_bytes,
                duration_secs,
                waveform,
                reply_to_message_id,
                forum_id.as_deref(),
            )
            .await?;
        let self_id = self.self_user_id().await;
        Ok(message_from_wire(&wire, &self_id, forum_id.as_deref()))
    }

    /// Reads an OGG/Opus file from disk and sends it as a Discord voice message.
    pub async fn send_voice_path(
        &self,
        target_id: &str,
        path: &Path,
        reply_to_message_id: Option<&str>,
    ) -> Result<Message> {
        let bytes = tokio::fs::read(path)
            .await
            .map_err(|err| Error::Media(format!("read {}: {err}", path.display())))?;
        self.send_voice(target_id, &bytes, None, None, reply_to_message_id)
            .await
    }

    /// Downloads a received [`Media`] attachment, refreshing expired CDN URLs automatically.
    pub async fn download_media(&self, media: &Media) -> Result<Vec<u8>> {
        self.rest.download_media_url(&media.url).await
    }

    /// Downloads any Discord CDN attachment URL, refreshing expired links automatically.
    pub async fn download_url(&self, url: &str) -> Result<Vec<u8>> {
        self.rest.download_media_url(url).await
    }

    /// Marks messages up to `message_id` as read (`ack`), or to the end of the
    /// chat when only deleted ones come after it, and persists the updated ack
    /// token.
    pub async fn ack(&self, target_id: &str, message_id: &str) -> Result<()> {
        let (_, channel) = snowflake::parse_target_id(target_id)?;
        let upto = self
            .state
            .read()
            .await
            .read_to(&channel.to_string(), message_id);
        let _ = self.rest.ack(target_id, &upto).await?;
        let _ = self.rest.keep_session(&self.store).await;
        self.state
            .write()
            .await
            .on_read(&channel.to_string(), &upto);
        Ok(())
    }

    /// A chat was opened that shows nothing of the others': the deleted
    /// message it is still unread for is marked read.
    pub async fn ack_deleted(&self, target_id: &str) -> Result<()> {
        let (_, channel) = snowflake::parse_target_id(target_id)?;
        let deleted = self.state.read().await.unread_deleted(&channel.to_string());
        match deleted {
            Some(message) => self.ack(target_id, &message).await,
            None => Ok(()),
        }
    }

    /// What of a chat is unread, or of `channel` of a server alone: each
    /// channel and the newest message in it.
    pub async fn unread_ends(&self, chat: &str, channel: Option<&str>) -> Vec<(String, String)> {
        self.state.read().await.unread_ends(chat, channel)
    }

    /// Marks each channel read up to the message named with it, in one
    /// request where there are several.
    pub async fn ack_all(&self, ends: &[(String, String)]) -> Result<()> {
        if let [(channel, message)] = ends {
            let _ = self.rest.ack(channel, message).await?;
            let _ = self.rest.keep_session(&self.store).await;
            self.state.write().await.on_read(channel, message);
            return Ok(());
        }
        for (at, some) in ends.chunks(crate::rest::ACKS_AT_ONCE).enumerate() {
            if at > 0 {
                tokio::time::sleep(std::time::Duration::from_secs(1)).await;
            }
            self.rest.ack_many(some).await?;
            let mut state = self.state.write().await;
            for (channel, message) in some {
                state.on_read(channel, message);
            }
        }
        Ok(())
    }

    /// The newest message this account has read in a Dialog, Group, or
    /// Forum Topic, as Discord's read state says (`None` when it has none).
    pub async fn last_read_message_id(&self, target_id: &str) -> Option<String> {
        self.state
            .read()
            .await
            .read_states
            .get(target_id)
            .and_then(|state| state.last_read_message_id.clone())
    }

    /// The newest message of a Dialog or Group, as far as Discord said.
    pub async fn last_message_id(&self, chat_id: &str) -> Option<String> {
        let state = self.state.read().await;
        state
            .dialogs_and_groups
            .get(chat_id)?
            .last_message_id
            .clone()
    }

    /// The pinned messages of a Dialog, Group, or Forum Topic, newest pinned
    /// first.
    pub async fn pinned_messages(&self, target_id: &str) -> Result<Vec<Message>> {
        let forum_id = self.resolve_forum_id(target_id).await?;
        let wire = self.rest.pins(target_id).await?;
        let self_id = self.self_user_id().await;
        Ok(wire
            .iter()
            .map(|m| message_from_wire(m, &self_id, forum_id.as_deref()))
            .collect())
    }

    /// Pins a message in its Dialog, Group, or Forum Topic, or unpins it.
    pub async fn set_pinned(&self, target_id: &str, message_id: &str, pinned: bool) -> Result<()> {
        self.rest.set_pinned(target_id, message_id, pinned).await
    }

    /// Sends a typing indicator to a Dialog, Group, or Forum Topic.
    pub async fn send_typing(&self, target_id: &str) -> Result<()> {
        self.rest.trigger_typing(target_id).await
    }

    // Chats and people.

    /// "Close DM": it leaves the list, its history stays at Discord, and a
    /// new message brings it back. A group DM is left.
    pub async fn close_chat(&self, channel_id: &str) -> Result<()> {
        self.rest.leave_group_dm(channel_id).await?;
        self.state
            .write()
            .await
            .dialogs_and_groups
            .remove(channel_id);
        Ok(())
    }

    /// "Mark Unread" on the newest message: the read mark goes to the
    /// millisecond before it, as Discord's own client puts it.
    pub async fn mark_unread(&self, channel_id: &str) -> Result<()> {
        let newest = self
            .state
            .read()
            .await
            .dialogs_and_groups
            .get(channel_id)
            .and_then(|chat| chat.last_message_id.clone())
            .ok_or_else(|| Error::Protocol("there is no message to mark unread".to_owned()))?;
        let before = snowflake::parse_id(&newest)?.saturating_sub(1 << 22);
        let before = before.to_string();
        self.rest.ack_by_hand(channel_id, &before).await?;
        let mut state = self.state.write().await;
        let read = state.read_states.entry(channel_id.to_owned()).or_default();
        read.last_read_message_id = Some(before.clone());
        if let Some(chat) = state.dialogs_and_groups.get_mut(channel_id) {
            chat.last_read_message_id = Some(before);
        }
        Ok(())
    }

    /// What the account is to someone: Discord's relationship type, 0 for
    /// none.
    pub async fn relationship(&self, user_id: &str) -> u8 {
        let state = self.state.read().await;
        state.relationships.get(user_id).copied().unwrap_or(0)
    }

    /// Everyone the account has a relationship with, and its type.
    pub async fn relationships(&self) -> Vec<(String, u8)> {
        let state = self.state.read().await;
        let mut all: Vec<(String, u8)> = state
            .relationships
            .iter()
            .map(|(id, kind)| (id.clone(), *kind))
            .collect();
        all.sort();
        all
    }

    /// A user as Discord last named them here.
    pub async fn known_user(&self, user_id: &str) -> Option<crate::model::Sender> {
        self.state.read().await.users.get(user_id).cloned()
    }

    /// The people of the DMs and the account's relationships whose name
    /// has `query` in it.
    pub async fn known_users(&self, query: &str) -> Vec<crate::model::Sender> {
        let words = query.trim().trim_start_matches('@').to_lowercase();
        let state = self.state.read().await;
        let self_id = state
            .account
            .as_ref()
            .map(|a| a.id.clone())
            .unwrap_or_default();
        let mut ids: Vec<&String> = state.relationships.keys().collect();
        for chat in state.dialogs_and_groups.values() {
            if chat.kind == crate::model::ChatKind::Dialog {
                ids.extend(&chat.recipient_ids);
            }
        }
        let mut found: Vec<crate::model::Sender> = Vec::new();
        for id in ids {
            let Some(user) = state.users.get(id) else {
                continue;
            };
            let named = user.name.to_lowercase().contains(&words)
                || user.username.to_lowercase().contains(&words);
            if *id != self_id && named && !found.iter().any(|one| one.id == user.id) {
                found.push(user.clone());
            }
        }
        found.sort_by_key(|user| user.name.to_lowercase());
        found
    }

    /// Someone's profile, as Discord's popout fetches it; their name and
    /// picture are kept.
    pub async fn user_profile(&self, user_id: &str) -> Result<serde_json::Value> {
        if let Some(profile) = self.profiles.get(user_id) {
            return Ok(profile);
        }
        let profile = self.rest.user_profile(user_id).await?;
        self.state.write().await.learn_user(&profile["user"]);
        self.profiles.keep(user_id, profile.clone());
        Ok(profile)
    }

    /// Changes this account's "About Me".
    pub async fn set_bio(&self, bio: &str) -> Result<()> {
        self.rest.set_bio(bio).await?;
        self.profiles.forget(&self.current_user_id().await);
        Ok(())
    }

    /// Makes a JPEG or PNG this account's picture; `None` takes it away.
    pub async fn set_avatar(&self, picture: Option<&[u8]>) -> Result<()> {
        use base64::Engine as _;
        let url = picture.map(|bytes| {
            let mime = if bytes.starts_with(b"\x89PNG") {
                "image/png"
            } else {
                "image/jpeg"
            };
            let data = base64::engine::general_purpose::STANDARD.encode(bytes);
            format!("data:{mime};base64,{data}")
        });
        self.rest.set_avatar(url.as_deref()).await?;
        self.profiles.forget(&self.current_user_id().await);
        Ok(())
    }

    /// Asks to be friends (or accepts their asking), as the profile's
    /// button does. Only on the person's tap.
    pub async fn add_friend(&self, user_id: &str) -> Result<()> {
        self.rest.put_relationship(user_id, None).await?;
        let mut state = self.state.write().await;
        let now = match state.relationships.get(user_id) {
            Some(3) => 1,
            _ => 4,
        };
        state.relationships.insert(user_id.to_owned(), now);
        if now == 1 {
            state.friends.insert(user_id.to_owned());
        }
        Ok(())
    }

    pub async fn block(&self, user_id: &str) -> Result<()> {
        self.rest.put_relationship(user_id, Some(2)).await?;
        let mut state = self.state.write().await;
        state.relationships.insert(user_id.to_owned(), 2);
        state.friends.remove(user_id);
        Ok(())
    }

    /// Unfriends, takes a request back, turns one down, or unblocks.
    pub async fn end_relationship(&self, user_id: &str) -> Result<()> {
        self.rest.delete_relationship(user_id).await?;
        let mut state = self.state.write().await;
        state.relationships.remove(user_id);
        state.friends.remove(user_id);
        Ok(())
    }

    /// The DM with someone there is one with.
    pub async fn dm_with(&self, user_id: &str) -> Option<String> {
        let state = self.state.read().await;
        state
            .dialogs_and_groups
            .values()
            .find(|chat| {
                chat.kind == crate::model::ChatKind::Dialog && chat.recipient_ids == [user_id]
            })
            .map(|chat| chat.id.clone())
    }

    /// The DM with someone, opened as Discord's "Message" button does; it
    /// says nothing to them until something is sent.
    pub async fn open_dm(&self, user_id: &str) -> Result<ChatPreview> {
        let made = self.rest.create_group_dm(&[user_id.to_owned()]).await?;
        let mut state = self.state.write().await;
        state.merge_private_channels(std::slice::from_ref(&made));
        state
            .dialogs_and_groups
            .get(&made.id)
            .cloned()
            .ok_or_else(|| Error::Protocol(format!("the DM {} did not open", made.id)))
    }

    /// Subscribes to the live [`LiveEvent`] broadcast stream from Gateway v9.
    pub fn events(&self) -> Result<broadcast::Receiver<LiveEvent>> {
        let Some(gw) = &self.gateway else {
            return Err(Error::Gateway("client opened in REST-only mode".to_owned()));
        };
        Ok(gw.events.subscribe())
    }

    /// What Discord wants the person to do before the account goes on, as it
    /// says so. Nothing but the Gateway's own frames goes out meanwhile.
    pub fn asks(&self) -> tokio::sync::watch::Receiver<Option<String>> {
        self.rest.asks()
    }

    /// Asks Discord anew whether it still does: [`asks`](Self::asks) changes
    /// when it answers.
    pub fn look(&self) {
        if let Some(gw) = &self.gateway {
            let _ = gw.commands.send(GatewayCommand::Look);
        }
    }

    /// Whether the account stays hidden ([`SessionStore::hidden`]) changed:
    /// Discord is told.
    pub fn presence_changed(&self) {
        if let Some(gw) = &self.gateway {
            let _ = gw.commands.send(GatewayCommand::HiddenChanged);
        }
    }

    /// Returns the directory where this account's session is persisted.
    pub fn session_dir(&self) -> &Path {
        self.store.dir()
    }

    /// Returns the logged-in user's snowflake ID (from cache or session).
    pub async fn current_user_id(&self) -> String {
        self.self_user_id().await
    }

    /// The device's network may be another one: Discord may be asked again
    /// where it refused the one before.
    pub fn network_changed(&self) {
        self.rest.connected_anew();
    }

    /// Drops the Gateway connection without closing it, as a lost network
    /// does; the client connects again (resuming) by itself. For tests.
    pub fn drop_connection(&self) -> Result<()> {
        let Some(gw) = &self.gateway else {
            return Err(Error::Gateway("client opened in REST-only mode".to_owned()));
        };
        gw.commands
            .send(GatewayCommand::DropConnection)
            .map_err(|_| Error::Gateway("gateway command channel closed".to_owned()))
    }

    /// Takes the network away, or gives it back (`Network::lose_network`).
    #[cfg(any(test, feature = "testing"))]
    pub(crate) fn lose_network(&self, lost: bool) -> Result<()> {
        self.rest.lose_network(lost);
        if lost {
            self.drop_connection()?;
        }
        Ok(())
    }

    /// Leaves Discord: the account shows as offline when this is over.
    pub(crate) async fn left(&self) {
        if let Some(gateway) = &self.gateway {
            gateway.left().await;
        }
    }

    /// Cleanly disconnects the Gateway background task.
    pub fn disconnect(mut self) {
        if let Some(gw) = self.gateway.take() {
            gw.shutdown();
        }
    }

    pub(crate) async fn self_user_id(&self) -> String {
        if let Some(acc) = &self.state.read().await.account {
            return acc.id.clone();
        }
        self.rest
            .session_snapshot()
            .await
            .map(|s| s.user_id)
            .unwrap_or_default()
    }

    pub(crate) fn state(&self) -> &RwLock<ClientStateCache> {
        &self.state
    }

    pub(crate) fn rest(&self) -> &RestClient {
        &self.rest
    }

    pub(crate) async fn resolve_forum_id(&self, target_id: &str) -> Result<Option<String>> {
        let (parsed_forum, raw_id) = snowflake::parse_target_id(target_id)?;
        if let Some(fid) = parsed_forum {
            return Ok(Some(fid.to_string()));
        }
        Ok(self
            .state
            .read()
            .await
            .topic_to_forum
            .get(&raw_id.to_string())
            .cloned())
    }
}

/// Runs unauthenticated connectivity checks against Discord, over BoringSSL as Chrome:
/// 1. Discovers current `client_build_number` from `https://discord.com/login` assets.
/// 2. Calls `GET https://discord.com/api/v9/experiments` with official web headers.
/// 3. Runs the anonymous Remote Auth v2 handshake (`hello -> init -> nonce_proof -> pending_remote_init`).
///
/// Touches no user account and stores no credentials.
#[derive(Debug, Clone)]
pub struct ProbeReport {
    pub client_build_number: u64,
    pub experiments_fingerprint: Option<String>,
    pub remote_auth_qr_url: String,
}

pub async fn probe_unauthenticated() -> Result<ProbeReport> {
    let rest = RestClient::unauthenticated()?;
    let client_build_number = rest.refresh_client_build_number().await?;
    let experiments = rest.fetch_experiments().await?;
    let remote_auth_qr_url = remote_auth::probe_remote_auth_handshake().await?;
    Ok(ProbeReport {
        client_build_number,
        experiments_fingerprint: experiments.fingerprint,
        remote_auth_qr_url,
    })
}

/// Completes a session that has a token but no account yet: refreshes the
/// build number as its browser would see it, then asks Discord who the
/// token belongs to (`/users/@me`).
pub(crate) async fn session_with_user(session: crate::Session) -> Result<crate::Session> {
    let rest = RestClient::with_session(session)?;
    let _ = rest.refresh_client_build_number().await;
    let wire_user = rest.current_user().await?;
    let account = account_from_wire(&wire_user);
    let mut session = rest
        .session_snapshot()
        .await
        .ok_or_else(|| Error::Protocol("missing session after user fetch".into()))?;
    session.user_id = account.id.clone();
    session.username = account.username.clone();
    session.display_name = Some(account.display_name.clone());
    session.avatar_hash = wire_user.avatar.map(|h| h.to_string());
    session.build_number_fetched_at = crate::session::now_unix_secs();
    Ok(session)
}
