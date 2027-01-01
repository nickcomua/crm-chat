//! [`Accounts`] and people: chats deleted, pinned and marked, requests,
//! groups, profiles, and what [`crm_chat_network::people`] has. The client
//! names chats by its own ids; the account's id is put before them here.

use crm_chat_core::{
    BioText, Chat as PageChat, ChatPreview, ChatProfile, Contact, ContactMatch, MemberPage,
    Message, Person, PersonAction, PhotoPage, PostPage, SharedCount, SharedKind, SharedPage,
    SimCard, Story, StoryAuthor, Upload,
};
use crm_chat_network::{
    async_trait, user_id, CarrierTexts, DeleteChats, Error, GroupAdmin, GroupMembers, MarkUnread,
    MatchContacts, OwnBio, OwnPhotos, People, PhoneBook, PinChats, Posts, ProfilePhotos, Profiles,
    Requests, Result, SimCards, Stories,
};

use crate::accounts::{local, Accounts, Live};
use crate::model;
use crate::protocol::Protocol;

/// Messages of a shared media tab handed over at a time.
const SHARED: usize = 40;

/// The person's chat as the page names it.
fn named(id: &str, mut person: Person) -> Person {
    person.chat_id = person.chat_id.map(|chat| format!("{id}:{chat}"));
    person
}

pub(crate) fn row(live: &Live, chat: &str) -> Result<ChatPreview> {
    let state = live.hub.state();
    let chat = state
        .store
        .chat(chat)?
        .ok_or_else(|| Error::new("The chat did not open"))?;
    live.hub.preview(&state, &chat)
}

fn in_tab(message: &model::Message, kind: SharedKind) -> bool {
    kind.holds(
        message.media.as_ref().map(|media| media.kind),
        &message.text,
    )
}

#[async_trait]
impl<P: Protocol> DeleteChats for Accounts<P> {
    async fn delete_chat(&self, id: &str, chat_id: &str, revoke: bool) -> Result<()> {
        let live = self.live(id)?;
        let chat = local(id, chat_id)?;
        let row = live
            .hub
            .find_chat(chat)?
            .ok_or_else(|| Error::new("The chat is not here any more"))?;
        if revoke && !row.delete_both {
            return Err(Error::new("This chat can only be deleted for you"));
        }
        live.client.delete_chat(chat, revoke).await?;
        live.hub.forget_chat(chat)
    }
}

#[async_trait]
impl<P: Protocol> PinChats for Accounts<P> {
    async fn set_pinned(&self, id: &str, chat_id: &str, pinned: bool, _: bool) -> Result<()> {
        let live = self.live(id)?;
        let chat = local(id, chat_id)?;
        live.client.set_pinned(chat, pinned).await?;
        live.hub.chat(chat, |row| row.pinned = pinned)
    }
}

#[async_trait]
impl<P: Protocol> MarkUnread for Accounts<P> {
    async fn set_chat_read(&self, id: &str, chat_id: &str, read: bool) -> Result<()> {
        let live = self.live(id)?;
        let chat = local(id, chat_id)?;
        if read {
            let newest = live.hub.state().store.last(chat)?;
            if let Some(newest) = newest {
                Accounts::mark_read(self, id, chat_id, &[newest.id]).await?;
            }
        }
        let marked = live
            .hub
            .find_chat(chat)?
            .is_some_and(|row| row.marked_unread);
        if marked == read {
            live.client.set_marked_unread(chat, !read).await?;
        }
        live.hub.chat(chat, |row| {
            row.marked_unread = !read;
            if !read {
                row.read_here = 0;
            }
        })
    }
}

#[async_trait]
impl<P: Protocol> Requests for Accounts<P> {
    async fn message_requests(&self, id: &str) -> Result<Vec<ChatPreview>> {
        let live = self.live(id)?;
        let state = live.hub.state();
        let mut rows = Vec::new();
        for chat in state.store.chats()? {
            if chat.request && !chat.left && !chat.quiet {
                rows.push(live.hub.preview(&state, &chat)?);
            }
        }
        rows.sort_by_key(|row| std::cmp::Reverse(row.date));
        Ok(rows)
    }

    async fn answer_request(&self, id: &str, chat_id: &str, accept: bool) -> Result<()> {
        let live = self.live(id)?;
        let chat = local(id, chat_id)?;
        live.client.answer_request(chat, accept).await?;
        if accept {
            live.hub.chat(chat, |row| row.request = false)
        } else {
            live.hub.forget_chat(chat)
        }
    }
}

#[async_trait]
impl<P: Protocol> GroupAdmin for Accounts<P> {
    async fn own_user_id(&self, id: &str) -> Result<String> {
        Ok(self.live(id)?.hub.me().to_owned())
    }

    async fn create_group(&self, id: &str, title: &str, members: &[String]) -> Result<PageChat> {
        let live = self.live(id)?;
        let chat = live.client.create_group(title, members).await?;
        live.hub.chat(&chat, |row| {
            row.group = true;
            row.left = false;
            if row.title.is_empty() {
                title.clone_into(&mut row.title);
            }
        })?;
        let row = row(&live, &chat)?;
        Ok(PageChat {
            id: row.id,
            title: row.title,
            kind: row.kind,
        })
    }

    async fn leave_group(&self, id: &str, chat_id: &str) -> Result<()> {
        let live = self.live(id)?;
        let chat = local(id, chat_id)?;
        live.client.leave_group(chat).await?;
        live.hub.chat(chat, |row| row.left = true)
    }

    async fn add_to_group(&self, id: &str, chat_id: &str, user: &str) -> Result<()> {
        let live = self.live(id)?;
        let chat = local(id, chat_id)?;
        live.client.add_member(chat, user_id(user)).await
    }

    async fn delete_group(&self, _: &str, _: &str) -> Result<()> {
        Err(Error::unsupported("deleteGroup"))
    }

    fn deletes_groups(&self) -> bool {
        false
    }
}

#[async_trait]
impl<P: Protocol> GroupMembers for Accounts<P> {
    async fn group_members(
        &self,
        id: &str,
        chat_id: &str,
        from: Option<&str>,
    ) -> Result<MemberPage> {
        let live = self.live(id)?;
        let mut page = live.client.group_members(local(id, chat_id)?, from).await?;
        for member in &mut page.members {
            member.person = named(id, std::mem::take(&mut member.person));
        }
        Ok(page)
    }
}

/// What was shared is told from the messages this device holds.
#[async_trait]
impl<P: Protocol> Profiles for Accounts<P> {
    async fn chat_profile(&self, id: &str, chat_id: &str) -> Result<ChatProfile> {
        self.live(id)?.client.profile(local(id, chat_id)?).await
    }

    async fn set_description(&self, id: &str, chat_id: &str, text: &str) -> Result<()> {
        let live = self.live(id)?;
        let chat = local(id, chat_id)?;
        live.client.describe_group(chat, text.trim()).await
    }

    async fn shared_media(
        &self,
        id: &str,
        chat_id: &str,
        kind: SharedKind,
        from: Option<&str>,
        _topic: Option<&str>,
    ) -> Result<SharedPage> {
        let live = self.live(id)?;
        let chat = local(id, chat_id)?;
        let state = live.hub.state();
        let mut found = state.store.newest_first(chat)?;
        found.retain(|message| in_tab(message, kind));
        // `from` is the last message of the page before.
        let start = from.map_or(0, |from| {
            found
                .iter()
                .position(|message| message.id == from)
                .map_or(found.len(), |at| at + 1)
        });
        let page = &found[start..found.len().min(start + SHARED)];
        Ok(SharedPage {
            messages: page
                .iter()
                .map(|message| live.hub.shown(&state, message))
                .collect::<Result<_>>()?,
            next: (start + page.len() < found.len())
                .then(|| page.last().map(|message| message.id.clone()))
                .flatten(),
        })
    }

    async fn shared_counts(
        &self,
        id: &str,
        chat_id: &str,
        _topic: Option<&str>,
    ) -> Result<Vec<SharedCount>> {
        let live = self.live(id)?;
        let all = live.hub.state().store.newest_first(local(id, chat_id)?)?;
        Ok(SharedKind::ALL
            .into_iter()
            .map(|kind| SharedCount {
                kind,
                count: i32::try_from(all.iter().filter(|message| in_tab(message, kind)).count())
                    .unwrap_or(i32::MAX),
            })
            .collect())
    }
}

#[async_trait]
impl<P: Protocol> People for Accounts<P> {
    fn blocks(&self) -> bool {
        self.protocol.blocks()
    }

    async fn find_people(&self, id: &str, query: &str) -> Result<Vec<Person>> {
        let query = query.trim();
        if query.is_empty() {
            return Ok(Vec::new());
        }
        let found = self.live(id)?.client.find_people(query).await?;
        Ok(found.into_iter().map(|one| named(id, one)).collect())
    }

    async fn person(&self, id: &str, user: &str) -> Result<Person> {
        Ok(named(id, self.live(id)?.client.person(user).await?))
    }

    async fn person_of_chat(&self, id: &str, chat_id: &str) -> Result<Option<Person>> {
        let live = self.live(id)?;
        let chat = local(id, chat_id)?;
        if live.hub.find_chat(chat)?.is_none_or(|row| row.group) {
            return Ok(None);
        }
        match live.client.user_of_chat(chat).await? {
            None => Ok(None),
            Some(user) => Ok(Some(named(id, live.client.person(&user).await?))),
        }
    }

    async fn relate(
        &self,
        id: &str,
        user: &str,
        action: PersonAction,
        note: &str,
    ) -> Result<Person> {
        let person = self.live(id)?.client.relate(user, action, note).await?;
        Ok(named(id, person))
    }

    async fn people_asking(&self, id: &str) -> Result<Vec<Person>> {
        let asking = self.live(id)?.client.people_asking().await?;
        Ok(asking.into_iter().map(|one| named(id, one)).collect())
    }

    async fn person_chat(&self, id: &str, user: &str) -> Result<ChatPreview> {
        let live = self.live(id)?;
        let chat = live.client.person_chat(user).await?;
        row(&live, &chat)
    }
}

#[async_trait]
impl<P: Protocol> MatchContacts for Accounts<P> {
    async fn match_contacts(&self, id: &str, contacts: &[Contact]) -> Result<Vec<ContactMatch>> {
        if contacts.is_empty() {
            return Ok(Vec::new());
        }
        let mut found = self.live(id)?.client.match_contacts(contacts).await?;
        for one in &mut found {
            one.person = named(id, std::mem::take(&mut one.person));
        }
        Ok(found)
    }
}

#[async_trait]
impl<P: Protocol> ProfilePhotos for Accounts<P> {
    async fn profile_photos(&self, id: &str, user: &str, from: Option<&str>) -> Result<PhotoPage> {
        self.live(id)?.client.profile_photos(user, from).await
    }

    async fn chat_photos(&self, id: &str, chat_id: &str, from: Option<&str>) -> Result<PhotoPage> {
        let live = self.live(id)?;
        live.client.chat_photos(local(id, chat_id)?, from).await
    }
}

#[async_trait]
impl<P: Protocol> OwnPhotos for Accounts<P> {
    async fn add_own_photo(&self, id: &str, photo: Upload) -> Result<PhotoPage> {
        let live = self.live(id)?;
        let file = self.out_file(&live, photo)?;
        live.client.add_own_photo(file).await
    }

    async fn set_own_photo(&self, id: &str, photo: &str) -> Result<PhotoPage> {
        self.live(id)?.client.set_own_photo(photo).await
    }

    async fn delete_own_photo(&self, id: &str, photo: &str) -> Result<PhotoPage> {
        self.live(id)?.client.delete_own_photo(photo).await
    }

    async fn add_chat_photo(&self, id: &str, chat_id: &str, photo: Upload) -> Result<PhotoPage> {
        let live = self.live(id)?;
        let file = self.out_file(&live, photo)?;
        live.client.add_chat_photo(local(id, chat_id)?, file).await
    }

    async fn delete_chat_photo(&self, id: &str, chat_id: &str, photo: &str) -> Result<PhotoPage> {
        let live = self.live(id)?;
        live.client
            .delete_chat_photo(local(id, chat_id)?, photo)
            .await
    }
}

#[async_trait]
impl<P: Protocol> OwnBio for Accounts<P> {
    async fn own_bio(&self, id: &str) -> Result<BioText> {
        let rule = self.protocol.features().own_bio.unwrap_or_default();
        Ok(rule.with(self.live(id)?.client.own_bio().await?))
    }

    async fn set_own_bio(&self, id: &str, text: &str) -> Result<BioText> {
        let rule = self.protocol.features().own_bio.unwrap_or_default();
        let text = rule.take(text)?;
        self.live(id)?.client.set_own_bio(&text).await?;
        Ok(rule.with(text))
    }
}

#[async_trait]
impl<P: Protocol> Stories for Accounts<P> {
    async fn story_authors(&self, id: &str) -> Result<Vec<StoryAuthor>> {
        let mut authors = self.live(id)?.client.story_authors().await?;
        for author in &mut authors {
            author.person = named(id, std::mem::take(&mut author.person));
        }
        authors.sort_by_key(|author| std::cmp::Reverse(author.newest));
        Ok(authors)
    }

    async fn stories(&self, id: &str, user: &str) -> Result<Vec<Story>> {
        self.live(id)?.client.stories(user).await
    }

    async fn reply_to_story(
        &self,
        id: &str,
        user: &str,
        story: &str,
        text: &str,
    ) -> Result<Message> {
        let live = self.live(id)?;
        let sent = live.client.reply_to_story(user, story, text).await?;
        live.hub.message(sent.clone(), None)?;
        live.hub.showing(&sent)
    }

    async fn react_to_story(&self, id: &str, user: &str, story: &str, emoji: &str) -> Result<()> {
        let live = self.live(id)?;
        live.client.react_to_story(user, story, emoji).await
    }

    fn undoes_reactions(&self) -> bool {
        self.protocol.features().undo_story_reactions
    }
}

#[async_trait]
impl<P: Protocol> Posts for Accounts<P> {
    async fn posts(&self, id: &str, user: &str, from: Option<&str>) -> Result<PostPage> {
        self.live(id)?.client.posts(user, from).await
    }
}

#[async_trait]
impl<P: Protocol> CarrierTexts for Accounts<P> {
    async fn carrier_texts(&self, id: &str) -> Result<bool> {
        self.live(id)?.client.carrier_texts().await
    }

    async fn set_carrier_texts(&self, id: &str, on: bool) -> Result<()> {
        self.live(id)?.client.set_carrier_texts(on).await
    }
}

#[async_trait]
impl<P: Protocol> SimCards for Accounts<P> {
    async fn sim_cards(&self, id: &str, chat_id: &str) -> Result<Vec<SimCard>> {
        self.live(id)?.client.sim_cards(local(id, chat_id)?).await
    }

    async fn set_sim_card(&self, id: &str, chat_id: &str, sim: &str) -> Result<ChatPreview> {
        let live = self.live(id)?;
        let chat = local(id, chat_id)?;
        live.client.set_sim_card(chat, sim).await?;
        row(&live, chat)
    }
}

#[async_trait]
impl<P: Protocol> crm_chat_network::TopPeople for Accounts<P> {
    async fn top_people(&self, id: &str) -> Result<Vec<Person>> {
        let top = self.live(id)?.client.top_people().await?;
        Ok(top.into_iter().map(|one| named(id, one)).collect())
    }
}

#[async_trait]
impl<P: Protocol> PhoneBook for Accounts<P> {
    async fn phone_book(&self, id: &str) -> Result<Vec<ContactMatch>> {
        let mut found = self.live(id)?.client.phone_book().await?;
        for one in &mut found {
            one.person = named(id, std::mem::take(&mut one.person));
        }
        Ok(found)
    }
}
