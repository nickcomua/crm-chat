//! [`Accounts`] as a [`Network`]: every call handed on, and what a network
//! has read off its [`Features`](crate::Features).

use crm_chat_core::{
    Account, Activity, AuthStep, ChatPreview, Connection, FoundChat, FoundMessage, LiveEvent,
    MediaKind, Mentionable, Message, MessageActions, PushAddress, PushState, Reactor, ReactorPage,
    SendOptions, Sender, SharedPage, StickerSpec, Talked, Upload,
};
use crm_chat_network::{
    async_trait, user_id, Albums, Archive, AutoDelete, BlockedList, CarrierTexts, Contacts,
    DeleteChats, Deletes, Devices, EditChat, EditFolders, Edits, Error, Forwards, GroupAdmin,
    GroupMembers, InviteLinks, Joining, Jump, LoginInput, LoginKind, LoginMethod, LoginPage,
    MarkUnread, Markup, MatchContacts, Members, MessagePins, Moderation, Mute, NamePeople, Network,
    OwnBio, OwnPhotos, OwnProfile, People, PersonNotes, PhoneBook, PinChats, Polls, Posts,
    PrivateReading, ProfilePhotos, Profiles, Related, Requests, Resend, Result, SavedMessages,
    Search, SimCards, Stickers, Stories, Typing, WhoReacted, WindowLogin, WriteRules,
};

use crate::accounts::{local, Accounts};
use crate::protocol::{DeleteScope, Protocol};

const FOUND: usize = 50;
/// How long the network may look for chats before a search answers without it.
const ASKED: std::time::Duration = std::time::Duration::from_secs(4);

/// The reactions offered first; all of them where a network does not say
/// `any_reaction`.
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

    fn logs_in_beside(&self, id: &str, beside: bool) {
        Accounts::logs_in_beside(self, id, beside);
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

    fn ghosts(&self) -> Option<&crm_chat_network::Ghosts> {
        Some(&self.ghosts)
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
        // An expired one is with nobody else any more, and a grey line is no
        // message.
        let sent = message.sending.is_none() && !message.expired && message.service.is_none();
        let words = message.poll.is_none() && message.contacts.is_empty();
        let can_pin = features.pin_messages && sent && live.client.may_pin(&message.chat).await?;
        let own_only = features.delete == Some(DeleteScope::Own);
        let for_all = features.delete.is_some_and(DeleteScope::for_all) && sent;
        // Its other files: one message there, which only goes whole.
        let goes_with = match &message.album {
            Some(album) if sent => {
                let rows = live.hub.state().store.album(&message.chat, album)?;
                let ids = rows.into_iter().map(|row| row.id);
                ids.filter(|id| *id != message.id).collect()
            }
            _ => Vec::new(),
        };
        Ok(MessageActions {
            can_edit: features.edit && sent && message.outgoing && words,
            can_delete_for_all: for_all
                && (message.outgoing || live.client.may_delete_others(&message.chat).await?),
            can_delete_for_self: features.delete.is_some() && !(own_only && sent),
            can_reply: sent,
            can_translate: false,
            can_pin,
            goes_with,
            reactions: if sent {
                REACTIONS.map(str::to_owned).to_vec()
            } else {
                Vec::new()
            },
            can_replace: false,
            only_listed_reactions: false,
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

    async fn set_push_address(&self, id: &str, address: Option<PushAddress>) -> Result<()> {
        Accounts::set_push_address(self, id, address).await
    }

    async fn push_state(&self, id: &str) -> Result<Option<PushState>> {
        Accounts::push_state(self, id)
    }

    fn push_came(&self, id: &str) {
        Accounts::push_came(self, id);
    }

    async fn news(&self, seen: u64, wait: std::time::Duration) -> Option<u64> {
        let _ = tokio::time::timeout(wait, self.news.past(seen)).await;
        Some(self.news.count())
    }

    fn has_news(&self) -> bool {
        true
    }

    fn pushes(&self) -> bool {
        self.protocol.features().push_key.is_some()
    }

    fn push_key(&self) -> Option<&'static str> {
        self.protocol.features().push_key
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

    fn markup(&self) -> Markup {
        self.protocol.features().markup
    }

    fn formatting(&self) -> bool {
        self.markup() != Markup::Plain
    }

    fn mentions(&self) -> bool {
        self.protocol.features().mentions
    }

    fn view_once(&self) -> bool {
        self.protocol.features().view_once
    }

    fn upload_limit(&self) -> Option<u64> {
        self.protocol.features().upload_limit
    }

    #[cfg(any(test, feature = "testing"))]
    async fn drop_connections(&self, id: &str) -> Result<()> {
        Accounts::network_changed(self, id).await
    }

    #[cfg(any(test, feature = "testing"))]
    async fn lose_network(&self, id: &str, lost: bool) -> Result<()> {
        Accounts::lose_network(self, id, lost).await
    }

    fn edits(&self) -> Option<&dyn Edits> {
        self.protocol.features().edit.then_some(self as _)
    }

    fn albums(&self) -> Option<&dyn Albums> {
        (self.protocol.features().album > 0).then_some(self as _)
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

    fn forwards(&self) -> Option<&dyn Forwards> {
        self.protocol.features().forward.then_some(self as _)
    }

    fn saved(&self) -> Option<&dyn SavedMessages> {
        self.protocol.features().saved.then_some(self as _)
    }

    fn message_pins(&self) -> Option<&dyn MessagePins> {
        self.protocol.features().pin_messages.then_some(self as _)
    }

    fn auto_delete(&self) -> Option<&dyn AutoDelete> {
        self.protocol.features().auto_delete.then_some(self as _)
    }

    fn contacts(&self) -> Option<&dyn Contacts> {
        self.protocol.features().contacts.then_some(self as _)
    }

    fn polls(&self) -> Option<&dyn Polls> {
        self.protocol.features().polls.then_some(self as _)
    }

    fn stickers(&self) -> Option<&dyn Stickers> {
        self.protocol.features().stickers.map(|_| self as _)
    }

    fn sticker_spec(&self) -> Option<StickerSpec> {
        self.protocol.features().stickers
    }

    async fn talk(&self, id: &str, chat_id: &str) -> Result<Talked> {
        Accounts::talk(self, id, chat_id).await
    }

    fn proves_talk(&self) -> bool {
        self.protocol.features().whole_history
    }

    fn tells_service(&self) -> bool {
        self.protocol.features().service_lines
    }

    fn pin_chats(&self) -> Option<&dyn PinChats> {
        self.protocol.features().pin.then_some(self as _)
    }

    fn mark_unread(&self) -> Option<&dyn MarkUnread> {
        self.protocol.features().mark_unread.then_some(self as _)
    }

    fn private_reading(&self) -> Option<&dyn PrivateReading> {
        Some(self)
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

    fn joining(&self) -> Option<&dyn Joining> {
        self.protocol.features().invites.then_some(self as _)
    }

    fn moderation(&self) -> Option<&dyn Moderation> {
        let features = self.protocol.features();
        (features.moderation || features.group_removal).then_some(self as _)
    }

    fn write_rules(&self) -> Option<&dyn WriteRules> {
        self.protocol.features().write_rules.then_some(self as _)
    }

    fn edit_folders(&self) -> Option<&dyn EditFolders> {
        self.protocol.features().folders.then_some(self as _)
    }

    fn related(&self) -> Option<&dyn Related> {
        self.protocol.features().related.then_some(self as _)
    }

    fn person_notes(&self) -> Option<&dyn PersonNotes> {
        self.protocol.features().person_notes.then_some(self as _)
    }

    fn members_of(&self) -> Option<&dyn Members> {
        self.protocol.features().group_care.then_some(self as _)
    }

    fn edit_chat(&self) -> Option<&dyn EditChat> {
        self.protocol.features().group_care.then_some(self as _)
    }

    fn invites(&self) -> Option<&dyn InviteLinks> {
        let features = self.protocol.features();
        (features.group_care && features.invites).then_some(self as _)
    }

    fn name_people(&self) -> Option<&dyn NamePeople> {
        self.protocol.features().mentions.then_some(self as _)
    }

    fn reactors(&self) -> Option<&dyn WhoReacted> {
        self.protocol.features().who_reacted.then_some(self as _)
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

    fn device_list(&self) -> Option<&dyn Devices> {
        self.protocol.features().devices.then_some(self as _)
    }

    fn own_profile(&self) -> Option<&dyn OwnProfile> {
        self.protocol.features().own_details.then_some(self as _)
    }

    fn blocked_list(&self) -> Option<&dyn BlockedList> {
        self.protocol.features().blocked_list.then_some(self as _)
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

    fn top_people_of(&self) -> Option<&dyn crm_chat_network::TopPeople> {
        self.protocol.features().top_people.then_some(self as _)
    }

    fn readers(&self) -> Option<&dyn crm_chat_network::Readers> {
        self.protocol.features().readers.then_some(self as _)
    }

    fn bots(&self) -> Option<&dyn crm_chat_network::Bots> {
        self.protocol.features().buttons.then_some(self as _)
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
impl<P: Protocol> Albums for Accounts<P> {
    async fn send_album(
        &self,
        id: &str,
        chat_id: &str,
        uploads: Vec<Upload>,
    ) -> Result<Vec<Message>> {
        if uploads.iter().any(|one| one.options.schedule.is_some()) {
            return Err(Error::unsupported(crm_chat_network::vocabulary::SCHEDULED));
        }
        Accounts::send_album(self, id, chat_id, uploads).await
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
        let chat = local(id, chat_id)?;
        let typing = live.client.typing(chat, action);
        live.hub.telling(chat, typing).await
    }
}

#[async_trait]
impl<P: Protocol> MessagePins for Accounts<P> {
    async fn pinned_message(&self, id: &str, chat_id: &str) -> Result<Option<Message>> {
        let live = self.live(id)?;
        let Some(row) = live.hub.find_chat(local(id, chat_id)?)? else {
            return Ok(None);
        };
        // One that was deleted since is no longer there.
        for pin in row.pins.iter().rev() {
            if let Some(message) = live.hub.find_message(&row.id, pin)? {
                return live.hub.showing(&message).map(Some);
            }
        }
        Ok(None)
    }

    async fn set_message_pinned(
        &self,
        id: &str,
        chat_id: &str,
        message: &str,
        pinned: bool,
    ) -> Result<()> {
        let live = self.live(id)?;
        let message = Self::sent(&live, local(id, chat_id)?, message)?;
        live.client.pin_message(&message, pinned).await
    }

    fn many_pins(&self) -> bool {
        true
    }

    /// All of them at once: there are few.
    async fn pinned_messages(
        &self,
        id: &str,
        chat_id: &str,
        from: Option<&str>,
    ) -> Result<SharedPage> {
        let live = self.live(id)?;
        let row = live.hub.find_chat(local(id, chat_id)?)?;
        let mut messages = Vec::new();
        for pin in row.iter().flat_map(|row| row.pins.iter().rev()) {
            if let Some(message) = live.hub.find_message(local(id, chat_id)?, pin)? {
                messages.push(live.hub.showing(&message)?);
            }
        }
        if from.is_some() {
            messages.clear();
        }
        Ok(SharedPage {
            messages,
            next: None,
        })
    }
}

#[async_trait]
impl<P: Protocol> AutoDelete for Accounts<P> {
    async fn set_auto_delete(&self, id: &str, chat_id: &str, seconds: i32) -> Result<()> {
        let live = self.live(id)?;
        let after = u32::try_from(seconds).unwrap_or(0);
        live.client.set_timer(local(id, chat_id)?, after).await
    }

    fn auto_delete_times(&self) -> &'static [i32] {
        self.protocol.features().timers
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

    fn for_a_time(&self) -> bool {
        self.protocol.features().mute_for
    }

    async fn mute_for(&self, id: &str, chat_id: &str, seconds: u32) -> Result<()> {
        let live = self.live(id)?;
        let chat = local(id, chat_id)?;
        live.client.mute_for(chat, seconds).await?;
        live.hub.chat(chat, |row| row.muted = seconds > 0)
    }
}

#[async_trait]
impl<P: Protocol> NamePeople for Accounts<P> {
    async fn mentionable(&self, id: &str, chat_id: &str, query: &str) -> Result<Vec<Mentionable>> {
        let live = self.live(id)?;
        let chat = local(id, chat_id)?;
        let query = query.trim().to_lowercase();
        let people = live.client.members(chat).await?.unwrap_or_default();
        let begins = |name: &str| {
            let name = name.to_lowercase();
            name.starts_with(&query) || name.split_whitespace().any(|word| word.starts_with(&query))
        };
        let named = people.into_iter().filter(|one| !one.name.trim().is_empty());
        let mut found: Vec<Sender> = named.filter(|one| begins(&one.name)).collect();
        found.sort_by_key(|one| one.name.to_lowercase());
        found.truncate(FOUND);
        let ids: Vec<String> = found
            .iter()
            .map(|one| user_id(&one.id).to_owned())
            .collect();
        let known = live.hub.members(&ids)?.into_iter();
        Ok(found
            .into_iter()
            .zip(known)
            .map(|(one, known)| Mentionable {
                insert: format!("@{}", one.name),
                user: one.id,
                name: one.name,
                username: String::new(),
                photo: known.person.photo,
            })
            .collect())
    }
}

/// From what this device keeps of the message.
#[async_trait]
impl<P: Protocol> WhoReacted for Accounts<P> {
    async fn who_reacted(
        &self,
        id: &str,
        chat_id: &str,
        message_id: &str,
        emoji: Option<&str>,
        _from: Option<&str>,
    ) -> Result<ReactorPage> {
        let live = self.live(id)?;
        let message = live
            .hub
            .find_message(local(id, chat_id)?, message_id)?
            .ok_or_else(|| Error::new("The message is not there any more"))?;
        let given = message.reactions.iter().rev();
        let given: Vec<_> = given
            .filter(|one| emoji.is_none_or(|emoji| emoji == one.emoji))
            .collect();
        let ids: Vec<String> = given.iter().map(|one| one.who.clone()).collect();
        let known = live.hub.members(&ids)?.into_iter().zip(&given);
        let people: Vec<Reactor> = known
            .map(|(known, one)| Reactor {
                id: format!("user:{}", one.who),
                name: known.person.name,
                photo: known.person.photo,
                emoji: one.emoji.clone(),
                custom: None,
                date: 0,
            })
            .collect();
        Ok(ReactorPage {
            total: i32::try_from(people.len()).unwrap_or(i32::MAX),
            people,
            next: None,
        })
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
        let mut members = Self::members(&live, chat).await?;
        members.retain(|person| person.name.to_lowercase().contains(&query));
        Ok(members)
    }
}
