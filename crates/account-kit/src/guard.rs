//! An account's client while its network wants the person first
//! ([`crate::End::ActionRequired`]): nothing the page asks reaches the
//! network until that is over.

use std::sync::Arc;

use crm_chat_core::{
    Activity, ButtonAnswer, ChatProfile, Contact, ContactMatch, MemberPage, Named, Person,
    PersonAction, PhotoPage, PostPage, ReadBy, Role, SimCard, Story, StoryAuthor,
};
use crm_chat_network::pace::{paused_text, Pacer};
use crm_chat_network::{Error, Result};

use crate::model::Message;
use crate::protocol::{async_trait, Client, End, OutFile, Outgoing, Sent};

pub(crate) struct Guard {
    pub client: Arc<dyn Client>,
    pub pacer: Arc<Pacer>,
    pub network: &'static str,
}

impl Guard {
    fn client(&self) -> Result<&dyn Client> {
        if self.pacer.look(|pace, _| pace.action().is_some()) {
            return Err(Error::new(paused_text(self.network)));
        }
        Ok(&*self.client)
    }
}

/// Every method of [`Client`]: one left out would answer as if the network
/// did not have it.
#[async_trait]
impl Client for Guard {
    async fn run(&self) -> End {
        self.client.run().await
    }

    async fn send(&self, message: Outgoing) -> Result<Sent> {
        self.client()?.send(message).await
    }

    async fn read(&self, chat: &str, newest: &Message, read: &[Message]) -> Result<()> {
        self.client()?.read(chat, newest, read).await
    }

    async fn react(&self, message: &Message, emoji: &str, add: bool) -> Result<()> {
        self.client()?.react(message, emoji, add).await
    }

    async fn edit(&self, message: &Message, text: &str) -> Result<()> {
        self.client()?.edit(message, text).await
    }

    async fn delete(&self, messages: &[Message], everyone: bool) -> Result<()> {
        self.client()?.delete(messages, everyone).await
    }

    async fn typing(&self, chat: &str, activity: Activity) -> Result<()> {
        self.client()?.typing(chat, activity).await
    }

    async fn set_muted(&self, chat: &str, muted: bool) -> Result<()> {
        self.client()?.set_muted(chat, muted).await
    }

    async fn set_archived(&self, chat: &str, archived: bool) -> Result<()> {
        self.client()?.set_archived(chat, archived).await
    }

    async fn set_pinned(&self, chat: &str, pinned: bool) -> Result<()> {
        self.client()?.set_pinned(chat, pinned).await
    }

    async fn set_marked_unread(&self, chat: &str, unread: bool) -> Result<()> {
        self.client()?.set_marked_unread(chat, unread).await
    }

    async fn delete_chat(&self, chat: &str, everyone: bool) -> Result<()> {
        self.client()?.delete_chat(chat, everyone).await
    }

    async fn answer_request(&self, chat: &str, accept: bool) -> Result<()> {
        self.client()?.answer_request(chat, accept).await
    }

    async fn create_group(&self, title: &str, members: &[String]) -> Result<String> {
        self.client()?.create_group(title, members).await
    }

    async fn group_members(&self, chat: &str, from: Option<&str>) -> Result<MemberPage> {
        self.client()?.group_members(chat, from).await
    }

    async fn leave_group(&self, chat: &str) -> Result<()> {
        self.client()?.leave_group(chat).await
    }

    async fn profile(&self, chat: &str) -> Result<ChatProfile> {
        self.client()?.profile(chat).await
    }

    async fn find_people(&self, query: &str) -> Result<Vec<Person>> {
        self.client()?.find_people(query).await
    }

    async fn person(&self, user: &str) -> Result<Person> {
        self.client()?.person(user).await
    }

    async fn user_of_chat(&self, chat: &str) -> Result<Option<String>> {
        self.client()?.user_of_chat(chat).await
    }

    async fn relate(&self, user: &str, action: PersonAction, note: &str) -> Result<Person> {
        self.client()?.relate(user, action, note).await
    }

    async fn people_asking(&self) -> Result<Vec<Person>> {
        self.client()?.people_asking().await
    }

    async fn person_chat(&self, user: &str) -> Result<String> {
        self.client()?.person_chat(user).await
    }

    async fn match_contacts(&self, contacts: &[Contact]) -> Result<Vec<ContactMatch>> {
        self.client()?.match_contacts(contacts).await
    }

    async fn profile_photos(&self, user: &str, from: Option<&str>) -> Result<PhotoPage> {
        self.client()?.profile_photos(user, from).await
    }

    async fn chat_photos(&self, chat: &str, from: Option<&str>) -> Result<PhotoPage> {
        self.client()?.chat_photos(chat, from).await
    }

    async fn add_own_photo(&self, photo: OutFile) -> Result<PhotoPage> {
        self.client()?.add_own_photo(photo).await
    }

    async fn set_own_photo(&self, photo: &str) -> Result<PhotoPage> {
        self.client()?.set_own_photo(photo).await
    }

    async fn delete_own_photo(&self, photo: &str) -> Result<PhotoPage> {
        self.client()?.delete_own_photo(photo).await
    }

    async fn add_chat_photo(&self, chat: &str, photo: OutFile) -> Result<PhotoPage> {
        self.client()?.add_chat_photo(chat, photo).await
    }

    async fn delete_chat_photo(&self, chat: &str, photo: &str) -> Result<PhotoPage> {
        self.client()?.delete_chat_photo(chat, photo).await
    }

    // The person's own setting, kept here: no network is asked.
    async fn carrier_texts(&self) -> Result<bool> {
        self.client.carrier_texts().await
    }

    async fn set_carrier_texts(&self, on: bool) -> Result<()> {
        self.client.set_carrier_texts(on).await
    }

    async fn resend(&self, message: &Message) -> Result<bool> {
        self.client()?.resend(message).await
    }

    async fn press(&self, message: &Message, button: &str) -> Result<ButtonAnswer> {
        self.client()?.press(message, button).await
    }

    async fn phone_book(&self) -> Result<Vec<ContactMatch>> {
        self.client()?.phone_book().await
    }

    async fn sim_cards(&self, chat: &str) -> Result<Vec<SimCard>> {
        self.client.sim_cards(chat).await
    }

    async fn set_sim_card(&self, chat: &str, sim: &str) -> Result<()> {
        self.client.set_sim_card(chat, sim).await
    }

    async fn group_role(&self, chat: &str) -> Result<Role> {
        self.client()?.group_role(chat).await
    }

    async fn rename_group(&self, chat: &str, title: &str) -> Result<()> {
        self.client()?.rename_group(chat, title).await
    }

    async fn add_to_group(&self, chat: &str, user: &str) -> Result<()> {
        self.client()?.add_to_group(chat, user).await
    }

    async fn remove_from_group(&self, chat: &str, user: &str) -> Result<()> {
        self.client()?.remove_from_group(chat, user).await
    }

    async fn read_by(&self, message: &Message) -> Result<ReadBy> {
        self.client()?.read_by(message).await
    }

    async fn find_chats(&self, query: &str) -> Result<Vec<String>> {
        self.client()?.find_chats(query).await
    }

    async fn top_people(&self) -> Result<Vec<Person>> {
        self.client()?.top_people().await
    }

    async fn contact_list(&self) -> Result<Vec<Contact>> {
        self.client()?.contact_list().await
    }

    async fn contact_chat(&self, contact: &Contact) -> Result<Option<String>> {
        self.client()?.contact_chat(contact).await
    }

    async fn blocked(&self) -> Result<Vec<Named>> {
        self.client()?.blocked().await
    }

    async fn report_spam(&self, chat: &str) -> Result<()> {
        self.client()?.report_spam(chat).await
    }

    async fn spam_chats(&self) -> Result<Vec<String>> {
        self.client()?.spam_chats().await
    }

    async fn not_spam(&self, chat: &str) -> Result<()> {
        self.client()?.not_spam(chat).await
    }

    async fn own_bio(&self) -> Result<String> {
        self.client()?.own_bio().await
    }

    async fn set_own_bio(&self, text: &str) -> Result<()> {
        self.client()?.set_own_bio(text).await
    }

    async fn story_authors(&self) -> Result<Vec<StoryAuthor>> {
        self.client()?.story_authors().await
    }

    async fn stories(&self, user: &str) -> Result<Vec<Story>> {
        self.client()?.stories(user).await
    }

    async fn reply_to_story(&self, user: &str, story: &str, text: &str) -> Result<Message> {
        self.client()?.reply_to_story(user, story, text).await
    }

    async fn react_to_story(&self, user: &str, story: &str, emoji: &str) -> Result<()> {
        self.client()?.react_to_story(user, story, emoji).await
    }

    async fn posts(&self, user: &str, from: Option<&str>) -> Result<PostPage> {
        self.client()?.posts(user, from).await
    }

    async fn history(&self, chat: &str, before: Option<&Message>) -> Result<bool> {
        self.client()?.history(chat, before).await
    }

    async fn download(&self, source: &serde_json::Value) -> Result<Vec<u8>> {
        self.client()?.download(source).await
    }

    /// The person's own wish; asked even then.
    async fn logout(&self) -> Result<()> {
        self.client.logout().await
    }

    async fn close(&self) {
        self.client.close().await;
    }
}
