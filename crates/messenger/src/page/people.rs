//! People and profile photos for the page: what facebook.com's pages say of
//! someone (`crate::people`) as the page's `Person`, their pictures as this
//! account's files. The friend buttons are pressed on the person's tap
//! only.

use crm_chat_core as core;

use super::{namespaced, Accounts, Live};
use crate::people::{FbPerson, Friendship, Relate};
use crate::{Chat, ChatKind, Media, MediaKind, MediaSource};

/// What this account is to someone, and what it can do about it.
fn relation(me: bool, friendship: Friendship) -> (core::Relation, Vec<core::PersonAction>) {
    use core::PersonAction as Do;
    if me {
        return (core::Relation::Me, Vec::new());
    }
    match friendship {
        Friendship::AreFriends => (core::Relation::Friend, vec![Do::Remove]),
        Friendship::CanRequest => (core::Relation::None, vec![Do::Add]),
        Friendship::OutgoingRequest => (core::Relation::Asked, vec![Do::Cancel]),
        Friendship::IncomingRequest => (core::Relation::Asks, vec![Do::Accept, Do::Decline]),
        Friendship::CannotRequest | Friendship::Unknown => (core::Relation::None, Vec::new()),
    }
}

/// The friend button an action is.
fn button(action: core::PersonAction) -> Result<Relate, String> {
    use core::PersonAction as Do;
    match action {
        Do::Add => Ok(Relate::Add),
        Do::Cancel => Ok(Relate::Cancel),
        Do::Accept => Ok(Relate::Confirm),
        Do::Decline => Ok(Relate::Delete),
        Do::Remove => Ok(Relate::Unfriend),
        Do::Follow | Do::Unfollow | Do::Block | Do::Unblock => {
            Err("Facebook's follows and blocking are not offered here".into())
        }
    }
}

/// The newest dialog with `user`, plain or encrypted.
fn dialog_with<'a>(chats: &'a [Chat], user: &str) -> Option<&'a Chat> {
    chats
        .iter()
        .filter(|chat| chat.kind == ChatKind::Dialog && chat.peer_id.as_deref() == Some(user))
        .max_by_key(|chat| chat.last_activity_ms)
}

impl Live {
    /// A picture's file, by its address without the signature.
    pub(super) fn picture(&self, url: Option<&str>) -> Option<i32> {
        let url = url.filter(|url| !url.is_empty())?;
        let key = url.split('?').next().unwrap_or(url);
        let media = Media {
            kind: MediaKind::Photo,
            source: MediaSource::Url {
                url: url.to_owned(),
            },
            mime: "image/jpeg".to_owned(),
            name: String::new(),
            size: 0,
            width: 0,
            height: 0,
            duration_ms: 0,
            preview_url: None,
        };
        self.file_id(&format!("picture:{key}"), 0, &media).ok()
    }

    /// Someone as the page shows them.
    fn person(&self, found: &FbPerson) -> core::Person {
        let source = self.source();
        let me = source.user_id() == found.id;
        let chat_id =
            dialog_with(&source.chats(), &found.id).map(|chat| namespaced(&self.id, &chat.id));
        let (relation, actions) = relation(me, found.friendship);
        core::Person {
            user: found.id.clone(),
            name: found.name.clone(),
            photo: self.picture(found.picture.as_deref()),
            link: found.url.clone(),
            relation,
            actions,
            chat_id,
            ..core::Person::default()
        }
    }
}

impl Accounts {
    /// The people Facebook's search finds.
    pub async fn find_people(&self, id: &str, query: &str) -> Result<Vec<core::Person>, String> {
        let live = self.live(id).await?;
        if query.trim().is_empty() {
            return Ok(Vec::new());
        }
        let found = live
            .client()?
            .find_people(query.trim())
            .await
            .map_err(|error| error.to_string())?;
        Ok(found.iter().map(|person| live.person(person)).collect())
    }

    /// Someone as their profile shows them now.
    pub async fn person(&self, id: &str, user: &str) -> Result<core::Person, String> {
        let live = self.live(id).await?;
        let found = live
            .client()?
            .person(user)
            .await
            .map_err(|error| error.to_string())?;
        Ok(live.person(&found))
    }

    /// Who a dialog is with.
    pub async fn person_of_chat(
        &self,
        id: &str,
        chat_id: &str,
    ) -> Result<Option<core::Person>, String> {
        let live = self.live(id).await?;
        let chat = super::local(id, chat_id)?;
        let peer = live
            .source()
            .chats()
            .into_iter()
            .find(|known| known.id == chat && known.kind == ChatKind::Dialog)
            .and_then(|known| known.peer_id);
        match peer {
            Some(peer) => self.person(id, &peer).await.map(Some),
            None => Ok(None),
        }
    }

    /// Who is in a group. The mailbox names no admins this app reads.
    pub async fn group_members(&self, id: &str, chat_id: &str) -> Result<core::MemberPage, String> {
        let live = self.live(id).await?;
        let chat = super::local(id, chat_id)?;
        let client = live.client()?;
        let member = |member: crate::mailbox::Member| core::GroupMember {
            person: live.person(&FbPerson {
                name: member.name.unwrap_or_else(|| "Someone".to_owned()),
                url: format!("https://www.facebook.com/{}", member.id),
                id: member.id,
                picture: member.picture,
                friendship: Friendship::Unknown,
            }),
            ..core::GroupMember::default()
        };
        let members: Vec<_> = client.members(&chat).into_iter().map(member).collect();
        if members.is_empty() {
            return Err("Messenger has not said yet who is in this group".into());
        }
        Ok(core::MemberPage::whole(members))
    }

    /// Presses a friend button about someone; answers them as they are
    /// then.
    pub async fn relate(
        &self,
        id: &str,
        user: &str,
        action: core::PersonAction,
    ) -> Result<core::Person, String> {
        let how = button(action)?;
        let live = self.live(id).await?;
        let client = live.client()?;
        client
            .relate(user, how)
            .await
            .map_err(|error| error.to_string())?;
        let now = client
            .person(user)
            .await
            .map_err(|error| error.to_string())?;
        Ok(live.person(&now))
    }

    /// Those who asked this account to be friends, then those it asked.
    pub async fn people_asking(&self, id: &str) -> Result<Vec<core::Person>, String> {
        let live = self.live(id).await?;
        let asking = live
            .client()?
            .people_asking()
            .await
            .map_err(|error| error.to_string())?;
        Ok(asking.iter().map(|person| live.person(person)).collect())
    }

    /// The dialog with someone, when there is one. Messenger makes one with
    /// the first message, and this client sends none by itself.
    pub async fn person_chat(&self, id: &str, user: &str) -> Result<core::ChatPreview, String> {
        let live = self.live(id).await?;
        let chat = dialog_with(&live.source().chats(), user).map(|chat| chat.id.clone());
        let chat = chat.ok_or(
            "There is no chat with them yet: Messenger makes one with the first message, \
             written in Messenger",
        )?;
        let wanted = namespaced(id, &chat);
        live.previews()
            .into_iter()
            .find(|row| row.id == wanted)
            .ok_or_else(|| "the chat is not listed".to_owned())
    }

    /// Someone's profile photo, large: only the current one.
    pub async fn profile_photos(
        &self,
        id: &str,
        user: &str,
        from: Option<&str>,
    ) -> Result<core::PhotoPage, String> {
        let live = self.live(id).await?;
        if from.is_some() {
            return Ok(core::PhotoPage::default());
        }
        let found = live
            .client()?
            .person(user)
            .await
            .map_err(|error| error.to_string())?;
        let Some(file_id) = live.picture(found.picture.as_deref()) else {
            return Ok(core::PhotoPage::default());
        };
        let photo = core::Message {
            id: format!("photo:{}", found.id),
            sender: Some(core::Sender {
                id: found.id.clone(),
                name: found.name.clone(),
            }),
            media: Some(photo_media(file_id)),
            ..core::Message::default()
        };
        Ok(core::PhotoPage {
            photos: vec![photo],
            next: None,
        })
    }
}

fn photo_media(file_id: i32) -> core::Media {
    core::Media {
        kind: core::MediaKind::Photo,
        file_id,
        thumb_file_id: None,
        mini: None,
        width: 0,
        height: 0,
        duration: 0,
        name: String::new(),
        mime: "image/jpeg".to_owned(),
        size: 0,
        caption: String::new(),
        secret: false,
        spoiler: false,
        destruct: None,
        kept: false,
        waveform: Vec::new(),
        destroyed: false,
        set_id: None,
        listened: false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_this_account_is_to_someone() {
        use crm_chat_core::PersonAction as Do;
        use crm_chat_core::Relation as Is;
        assert_eq!(relation(true, Friendship::AreFriends), (Is::Me, vec![]));
        assert_eq!(
            relation(false, Friendship::AreFriends),
            (Is::Friend, vec![Do::Remove])
        );
        assert_eq!(
            relation(false, Friendship::CanRequest),
            (Is::None, vec![Do::Add])
        );
        assert_eq!(
            relation(false, Friendship::OutgoingRequest),
            (Is::Asked, vec![Do::Cancel])
        );
        assert_eq!(
            relation(false, Friendship::IncomingRequest),
            (Is::Asks, vec![Do::Accept, Do::Decline])
        );
        assert_eq!(
            relation(false, Friendship::CannotRequest),
            (Is::None, vec![])
        );
        assert_eq!(button(Do::Accept), Ok(Relate::Confirm));
        assert_eq!(button(Do::Decline), Ok(Relate::Delete));
        assert!(button(Do::Follow).is_err());
    }

    #[test]
    fn a_persons_chat_is_the_newest_dialog_with_them() {
        let chat = |id: crate::ChatId, kind, peer: &str, at| Chat {
            id,
            kind,
            title: String::new(),
            picture_url: None,
            last_activity_ms: at,
            snippet: String::new(),
            unread: 0,
            muted: false,
            peer_id: Some(peer.to_owned()),
            last_outgoing: false,
            last_by: String::new(),
            last_by_id: String::new(),
            archived: false,
            marked_unread: false,
            service_line: false,
            label: false,
            shared: false,
        };
        let chats = [
            chat(crate::ChatId::mailbox(5000), ChatKind::Dialog, "5000", 1),
            chat(
                crate::ChatId::encrypted_dialog("5000"),
                ChatKind::Dialog,
                "5000",
                2,
            ),
            chat(crate::ChatId::mailbox(77), ChatKind::Group, "5000", 3),
        ];
        assert_eq!(
            dialog_with(&chats, "5000").map(|chat| chat.id.clone()),
            Some(crate::ChatId::encrypted_dialog("5000"))
        );
        assert!(dialog_with(&chats, "5001").is_none());
    }
}
