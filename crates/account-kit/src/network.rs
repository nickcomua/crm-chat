//! [`Accounts`] as a [`Network`]: every call handed on, and what a network
//! has read off its [`Features`](crate::Features).

use crm_chat_core::{
    Account, Activity, AuthStep, ChatPreview, Connection, FoundChat, FoundMessage, LiveEvent,
    MediaKind, Message, MessageActions, PushAddress, SendOptions, Sender, Upload,
};
use crm_chat_network::{
    async_trait, Archive, CarrierTexts, DeleteChats, Deletes, Edits, Error, GroupAdmin,
    GroupMembers, Jump, LoginInput, LoginKind, LoginMethod, LoginPage, MarkUnread, MatchContacts,
    Mute, Network, OwnBio, OwnPhotos, People, PhoneBook, PinChats, Posts, ProfilePhotos, Profiles,
    Requests, Resend, Result, Search, SimCards, Stories, Typing, WindowLogin,
};

use crate::accounts::{local, valid_id, Accounts};
use crate::protocol::{DeleteScope, Protocol};

const FOUND: usize = 50;
/// How long the network may look for chats before a search answers without it.
const ASKED: std::time::Duration = std::time::Duration::from_secs(4);

/// The reactions offered first; the networks here take any emoji.
const REACTIONS: [&str; 7] = ["👍", "❤️", "😂", "😮", "😢", "🙏", "🔥"];

#[async_trait]
impl<P: Protocol> Network for Accounts<P> {
    fn network(&self) -> crm_chat_core::Network {
        self.protocol.network()
    }

    async fn restore(&self) -> Result<Vec<Account>> {
        Accounts::restore(self).await
    }

    async fn close(&self) {
        Accounts::close(self).await;
    }

    async fn logout(&self, id: &str) -> Result<()> {
        Accounts::logout(self, id).await
    }

    async fn load_account(&self, id: &str) -> Result<Account> {
        Accounts::load_account(self, id).await
    }

    fn login_kinds(&self) -> &'static [LoginKind] {
        self.protocol.features().login
    }

    async fn begin_login(&self, id: &str, method: LoginMethod) -> Result<AuthStep> {
        Accounts::begin_login(self, id, method).await
    }

    fn logs_in_again(&self, id: &str, account: &str) {
        Accounts::logs_in_again(self, id, account);
    }

    async fn submit(&self, _id: &str, _input: LoginInput) -> Result<AuthStep> {
        Err(Error::new("This login asks for no code here"))
    }

    async fn poll(&self, id: &str) -> Result<AuthStep> {
        Accounts::poll(self, id).await
    }

    fn login_page(&self) -> Option<LoginPage> {
        self.protocol.login_page()
    }

    async fn finish_window(&self, id: &str, login: WindowLogin) -> Result<Option<AuthStep>> {
        Accounts::finish_window(self, id, login).await
    }

    async fn connection(&self, id: &str) -> Result<Connection> {
        Accounts::connection(self, id).await
    }

    async fn network_changed(&self, id: &str) -> Result<()> {
        Accounts::network_changed(self, id).await
    }

    async fn try_again(&self, id: &str) -> Result<()> {
        Accounts::try_again(self, id).await
    }

    async fn stay_hidden(&self, id: &str, hidden: bool) -> Result<()> {
        self.live(id)?.hub.hide(hidden)
    }

    async fn chat_previews(&self, id: &str) -> Result<Vec<ChatPreview>> {
        Accounts::chat_previews(self, id).await
    }

    async fn messages(
        &self,
        id: &str,
        chat_id: &str,
        before: Option<&str>,
    ) -> Result<Vec<Message>> {
        Accounts::messages(self, id, chat_id, before).await
    }

    async fn updates(&self, id: &str, first: bool) -> Result<Vec<LiveEvent>> {
        Accounts::updates(self, id, first).await
    }

    /// Neither silent nor scheduled sends: a schedule is refused rather than
    /// sent at once.
    async fn send_message(
        &self,
        id: &str,
        chat_id: &str,
        text: &str,
        reply_to: Option<&str>,
        options: &SendOptions,
    ) -> Result<Message> {
        if options.schedule.is_some() {
            return Err(Error::unsupported(crm_chat_network::vocabulary::SCHEDULED));
        }
        Accounts::send_message(self, id, chat_id, text, reply_to).await
    }

    async fn mark_read(&self, id: &str, chat_id: &str, message_ids: &[String]) -> Result<()> {
        Accounts::mark_read(self, id, chat_id, message_ids).await
    }

    async fn react(
        &self,
        id: &str,
        chat_id: &str,
        message_id: &str,
        emoji: &str,
        add: bool,
    ) -> Result<()> {
        Accounts::react(self, id, chat_id, message_id, emoji, add).await
    }

    /// Kept on this device only.
    async fn set_draft(&self, id: &str, chat_id: &str, text: &str) -> Result<()> {
        Accounts::set_draft(self, id, chat_id, text).await
    }

    async fn message_actions(
        &self,
        id: &str,
        chat_id: &str,
        message_id: &str,
    ) -> Result<MessageActions> {
        let live = self.live(id)?;
        let message = live
            .hub
            .find_message(local(id, chat_id)?, message_id)?
            .ok_or_else(|| Error::new("The message is not there any more"))?;
        let features = self.protocol.features();
        // An expired one is with nobody else any more.
        let sent = message.sending.is_none() && !message.expired;
        let own_only = features.delete == Some(DeleteScope::Own);
        Ok(MessageActions {
            can_edit: features.edit && sent && message.outgoing,
            can_delete_for_all: features.delete.is_some_and(DeleteScope::for_all)
                && sent
                && message.outgoing,
            can_delete_for_self: features.delete.is_some() && !(own_only && sent),
            can_reply: sent,
            can_translate: false,
            can_pin: false,
            goes_with: Vec::new(),
            reactions: if sent {
                REACTIONS.map(str::to_owned).to_vec()
            } else {
                Vec::new()
            },
            can_replace: false,
            can_see_readers: features.readers
                && sent
                && message.outgoing
                && message.service.is_none(),
        })
    }

    async fn file(&self, id: &str, file_id: i32) -> Result<String> {
        Accounts::file(self, id, file_id).await
    }

    async fn file_path(&self, id: &str, file_id: i32) -> Result<String> {
        Accounts::file_path(self, id, file_id).await
    }

    async fn upload_part(
        &self,
        id: &str,
        part: Option<&str>,
        offset: u64,
        data: &str,
    ) -> Result<String> {
        Accounts::upload_part(self, id, part, offset, data).await
    }

    async fn upload_abort(&self, id: &str, part: &str) -> Result<()> {
        Accounts::upload_abort(self, id, part).await
    }

    async fn send_media(&self, id: &str, chat_id: &str, upload: Upload) -> Result<Message> {
        if upload.options.schedule.is_some() {
            return Err(Error::unsupported(crm_chat_network::vocabulary::SCHEDULED));
        }
        Accounts::send_media(self, id, chat_id, upload).await
    }

    fn sendable(&self) -> &'static [MediaKind] {
        self.protocol.features().sendable
    }

    /// None of these networks pushes to this app yet: nothing is kept.
    async fn set_push_address(&self, id: &str, _address: Option<PushAddress>) -> Result<()> {
        valid_id(id)
    }

    fn read_receipts(&self) -> bool {
        self.protocol.features().read_receipts
    }

    fn delivery_receipts(&self) -> bool {
        self.protocol.features().delivery_receipts
    }

    fn any_reaction(&self) -> bool {
        self.protocol.features().any_reaction
    }

    fn groups(&self) -> bool {
        true
    }

    fn upload_limit(&self) -> Option<u64> {
        self.protocol.features().upload_limit
    }

    #[cfg(any(test, feature = "testing"))]
    async fn drop_connections(&self, id: &str) -> Result<()> {
        Accounts::network_changed(self, id).await
    }

    fn edits(&self) -> Option<&dyn Edits> {
        self.protocol.features().edit.then_some(self as _)
    }

    fn deletes(&self) -> Option<&dyn Deletes> {
        self.protocol.features().delete.map(|_| self as _)
    }

    fn typing(&self) -> Option<&dyn Typing> {
        self.protocol.features().typing.then_some(self as _)
    }

    fn mute(&self) -> Option<&dyn Mute> {
        self.protocol.features().mute.then_some(self as _)
    }

    fn archive(&self) -> Option<&dyn Archive> {
        self.protocol.features().archive.then_some(self as _)
    }

    fn resending(&self) -> Option<&dyn Resend> {
        Some(self)
    }

    fn profiles(&self) -> Option<&dyn Profiles> {
        Some(self)
    }

    fn pin_chats(&self) -> Option<&dyn PinChats> {
        self.protocol.features().pin.then_some(self as _)
    }

    fn mark_unread(&self) -> Option<&dyn MarkUnread> {
        self.protocol.features().mark_unread.then_some(self as _)
    }

    fn delete_chats(&self) -> Option<&dyn DeleteChats> {
        self.protocol.features().delete_chat.then_some(self as _)
    }

    fn requests(&self) -> Option<&dyn Requests> {
        self.protocol.features().requests.then_some(self as _)
    }

    fn group_admin(&self) -> Option<&dyn GroupAdmin> {
        self.protocol.features().groups.then_some(self as _)
    }

    fn people(&self) -> Option<&dyn People> {
        self.protocol.features().people.then_some(self as _)
    }

    fn match_contact(&self) -> Option<&dyn MatchContacts> {
        self.protocol.features().match_contacts.then_some(self as _)
    }

    fn photos_of(&self) -> Option<&dyn ProfilePhotos> {
        self.protocol.features().photos.then_some(self as _)
    }

    fn own_photos(&self) -> Option<&dyn OwnPhotos> {
        self.protocol.features().own_photos.then_some(self as _)
    }

    fn member_lists(&self) -> Option<&dyn GroupMembers> {
        self.protocol.features().group_members.then_some(self as _)
    }

    fn bio(&self) -> Option<&dyn OwnBio> {
        self.protocol.features().own_bio.map(|_| self as _)
    }

    fn carrier_text(&self) -> Option<&dyn CarrierTexts> {
        self.protocol.features().carrier_texts.then_some(self as _)
    }

    fn address_book(&self) -> Option<&dyn PhoneBook> {
        self.protocol.features().phone_book.then_some(self as _)
    }

    fn contacts(&self) -> Option<&dyn crm_chat_network::Contacts> {
        self.protocol.features().contacts.then_some(self as _)
    }

    fn top_people_of(&self) -> Option<&dyn crm_chat_network::TopPeople> {
        self.protocol.features().top_people.then_some(self as _)
    }

    fn members_of(&self) -> Option<&dyn crm_chat_network::Members> {
        self.protocol.features().group_changes.then_some(self as _)
    }

    fn edit_chat(&self) -> Option<&dyn crm_chat_network::EditChat> {
        self.protocol.features().group_changes.then_some(self as _)
    }

    fn moderation(&self) -> Option<&dyn crm_chat_network::Moderation> {
        self.protocol.features().group_changes.then_some(self as _)
    }

    fn joining(&self) -> Option<&dyn crm_chat_network::Joining> {
        self.protocol.features().group_changes.then_some(self as _)
    }

    fn readers(&self) -> Option<&dyn crm_chat_network::Readers> {
        self.protocol.features().readers.then_some(self as _)
    }

    fn bots(&self) -> Option<&dyn crm_chat_network::Bots> {
        self.protocol.features().buttons.then_some(self as _)
    }

    fn blocked_list(&self) -> Option<&dyn crm_chat_network::BlockedList> {
        self.protocol.features().blocked_list.then_some(self as _)
    }

    fn spam_reports(&self) -> Option<&dyn crm_chat_network::SpamReports> {
        self.protocol.features().report_spam.then_some(self as _)
    }

    fn sims(&self) -> Option<&dyn SimCards> {
        self.protocol.features().sim_cards.then_some(self as _)
    }

    fn story_feed(&self) -> Option<&dyn Stories> {
        self.protocol.features().stories.then_some(self as _)
    }

    fn posts_of(&self) -> Option<&dyn Posts> {
        self.protocol.features().posts.then_some(self as _)
    }

    fn search(&self) -> Option<&dyn Search> {
        Some(self)
    }

    fn jump(&self) -> Option<&dyn Jump> {
        Some(self)
    }
}

#[async_trait]
impl<P: Protocol> Edits for Accounts<P> {
    async fn edit_message(
        &self,
        id: &str,
        chat_id: &str,
        message: &str,
        text: &str,
    ) -> Result<Message> {
        Accounts::edit_message(self, id, chat_id, message, text).await
    }
}

#[async_trait]
impl<P: Protocol> Deletes for Accounts<P> {
    async fn delete_messages(
        &self,
        id: &str,
        chat_id: &str,
        message_ids: &[String],
        revoke: bool,
    ) -> Result<()> {
        Accounts::delete_messages(self, id, chat_id, message_ids, revoke).await
    }

    fn for_all(&self) -> bool {
        self.protocol
            .features()
            .delete
            .is_some_and(DeleteScope::for_all)
    }
}

#[async_trait]
impl<P: Protocol> Typing for Accounts<P> {
    async fn chat_action(&self, id: &str, chat_id: &str, action: Activity) -> Result<()> {
        let live = self.live(id)?;
        live.client.typing(local(id, chat_id)?, action).await
    }
}

#[async_trait]
impl<P: Protocol> Mute for Accounts<P> {
    async fn set_muted(&self, id: &str, chat_id: &str, muted: bool) -> Result<()> {
        let live = self.live(id)?;
        let chat = local(id, chat_id)?;
        live.client.set_muted(chat, muted).await?;
        live.hub.chat(chat, |row| row.muted = muted)
    }
}

#[async_trait]
impl<P: Protocol> Archive for Accounts<P> {
    async fn set_archived(&self, id: &str, chat_id: &str, archived: bool) -> Result<()> {
        let live = self.live(id)?;
        let chat = local(id, chat_id)?;
        live.client.set_archived(chat, archived).await?;
        live.hub.chat(chat, |row| row.archived = archived)
    }
}

#[async_trait]
impl<P: Protocol> Resend for Accounts<P> {
    async fn resend(&self, id: &str, chat_id: &str, message_ids: &[String]) -> Result<()> {
        Accounts::resend(self, id, chat_id, message_ids).await
    }
}

/// Opening history at a message, from what this device holds.
#[async_trait]
impl<P: Protocol> Jump for Accounts<P> {
    async fn messages_around(
        &self,
        id: &str,
        chat_id: &str,
        message: &str,
    ) -> Result<Vec<Message>> {
        Accounts::messages_around(self, id, chat_id, message).await
    }

    async fn messages_after(&self, id: &str, chat_id: &str, after: &str) -> Result<Vec<Message>> {
        Accounts::messages_after(self, id, chat_id, after).await
    }
}

/// Search in what this device holds; none of these networks is asked.
#[async_trait]
impl<P: Protocol> Search for Accounts<P> {
    fn whole(&self) -> bool {
        false
    }

    async fn search_chats(&self, id: &str, query: &str) -> Result<Vec<FoundChat>> {
        let query = query.trim().to_lowercase();
        if query.is_empty() {
            return Ok(Vec::new());
        }
        let mut rows = self.rows(id, true)?;
        rows.retain(|row| row.title.to_lowercase().contains(&query));
        // One the network finds by who is in it, or one not fetched yet. It
        // may be slow or away: what is here is shown without it.
        let live = self.live(id)?;
        let asked = tokio::time::timeout(ASKED, live.client.find_chats(&query)).await;
        if let Ok(Ok(found)) = asked {
            let state = live.hub.state();
            for chat in found {
                let row = state.store.chat(&chat)?.filter(|row| row.listed());
                let Some(row) = row else { continue };
                let row = live.hub.preview(&state, &row)?;
                if !rows.iter().any(|known| known.id == row.id) {
                    rows.push(row);
                }
            }
        }
        rows.truncate(FOUND);
        Ok(rows
            .into_iter()
            .map(|row| FoundChat { row, global: false })
            .collect())
    }

    async fn search_messages(&self, id: &str, query: &str) -> Result<Vec<FoundMessage>> {
        if query.trim().is_empty() {
            return Ok(Vec::new());
        }
        let live = self.live(id)?;
        let state = live.hub.state();
        state
            .store
            .search(query.trim(), None, None, FOUND)?
            .iter()
            .map(|message| {
                Ok(FoundMessage {
                    chat_id: format!("{id}:{}", message.chat),
                    message: live.hub.shown(&state, message)?,
                })
            })
            .collect()
    }

    async fn search_chat_messages(
        &self,
        id: &str,
        chat_id: &str,
        query: &str,
    ) -> Result<Vec<Message>> {
        self.search_chat_from(id, chat_id, query, None).await
    }

    async fn search_chat_from(
        &self,
        id: &str,
        chat_id: &str,
        query: &str,
        sender: Option<&str>,
    ) -> Result<Vec<Message>> {
        let live = self.live(id)?;
        let chat = local(id, chat_id)?;
        let sender = sender.map(|sender| sender.strip_prefix("user:").unwrap_or(sender));
        let state = live.hub.state();
        state
            .store
            .search(query.trim(), Some(chat), sender, FOUND)?
            .iter()
            .map(|message| live.hub.shown(&state, message))
            .collect()
    }

    async fn chat_members(&self, id: &str, chat_id: &str, query: &str) -> Result<Vec<Sender>> {
        let live = self.live(id)?;
        let chat = local(id, chat_id)?;
        let query = query.trim().to_lowercase();
        let state = live.hub.state();
        let mut members = Vec::new();
        for person in state.store.senders(chat)? {
            let name = state.store.name(&person)?.unwrap_or_default();
            if !name.is_empty() && name.to_lowercase().contains(&query) {
                members.push(Sender {
                    id: format!("user:{person}"),
                    name,
                });
            }
        }
        Ok(members)
    }
}
