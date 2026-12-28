//! What an account does beside reading and writing: muting and what it is
//! told of, the servers' emoji, whom "@" names, who reacted, GIFs, who is
//! there, and message requests.

use crm_chat_core::{
    ChatPreview, CustomEmoji, EmojiPack, GifItem, GifPage, Mentionable, Message, NoticeLevel,
    OwnStatus, PackEmoji, Presence, Reactor, ReactorPage, SendOptions, StatusKind,
};
use crm_chat_network::{
    CustomEmojis, Error, Gifs, Mute, NamePeople, Network, OnlineStatus, Requests, Result,
    WhoReacted,
};

use super::{
    base_id, convert_preview, strip_account_prefix, AccountInner, AccountRuntime, Accounts, Arc,
};
use crate::gifs::Gif;
use crate::quiet::Muting;
use crate::server::right;
use crate::text::emoji_source;

/// "@" offers this many names at most.
const NAMES: usize = 20;
/// Those who wrote last in a chat, as many as are kept.
const SPOKE: usize = 200;
/// The site's own form stops there.
const STATUS_LENGTH: usize = 128;
/// Who reacted, a page of it.
const REACTORS: usize = 50;

/// A server, a channel of it, or a DM.
struct Place {
    server: Option<String>,
    channel: Option<String>,
}

fn said(error: crate::Error) -> Error {
    Error::new(error.to_string())
}

impl AccountInner {
    /// Keeps that someone wrote in a chat or server.
    pub(super) fn heard_from(&mut self, chat: &str, user: &str) {
        let spoke = self.spoke.entry(chat.to_owned()).or_default();
        spoke.retain(|known| known != user);
        spoke.push_front(user.to_owned());
        spoke.truncate(SPOKE);
    }

    fn emoji_file(&mut self, id: &str) -> (i32, String) {
        let moves = self.names.read().expect("names lock").moving.contains(id);
        let (url, mime) = emoji_source(id, moves);
        let file = self.register_file(&url, &format!("emoji_{id}.webp"));
        (file, mime.to_owned())
    }

    fn emoji_of(&mut self, id: &str, name: &str) -> CustomEmoji {
        let (file_id, mime) = self.emoji_file(id);
        CustomEmoji {
            id: id.to_owned(),
            file_id,
            mime,
            thumb_file_id: None,
            emoji: format!(":{name}:"),
        }
    }

    fn gif_item(&mut self, gif: &Gif) -> GifItem {
        let name = gif.src.split('?').next().unwrap_or_default();
        let name = name.rsplit('/').next().unwrap_or("gif.mp4");
        let side = |side: u32| i32::try_from(side).unwrap_or(0);
        GifItem {
            // The page hands it back to send or keep it.
            id: serde_json::json!([gif.url, gif.src, gif.width, gif.height]).to_string(),
            file_id: self.register_file(&gif.src, name),
            thumb_file_id: None,
            mini: None,
            mime: match crate::model::guess_mime(name) {
                "application/octet-stream" => "video/mp4".to_owned(),
                known => known.to_owned(),
            },
            width: side(gif.width),
            height: side(gif.height),
            duration: 0,
            size: 0,
        }
    }
}

/// The GIF an item of [`AccountInner::gif_item`] is.
fn gif_in(item: &GifItem) -> Result<Gif> {
    let (url, src, width, height) = serde_json::from_str::<(String, String, u32, u32)>(&item.id)
        .map_err(|_| Error::new("This is not a GIF of Discord's"))?;
    if !url.starts_with("https://") {
        return Err(Error::new("This is not a GIF of Discord's"));
    }
    Ok(Gif {
        id: String::new(),
        url,
        src,
        width,
        height,
    })
}

impl AccountRuntime {
    async fn place(&self, chat_id: &str) -> Result<Place> {
        let target = self.resolve_target(chat_id)?;
        if let Some((server, channel)) = target.forum_topic {
            return Ok(Place {
                server: Some(server),
                channel: Some(channel),
            });
        }
        let state = self.client()?.state().read().await;
        let chat = target.raw_chat_id;
        Ok(if state.forums.contains_key(&chat) {
            Place {
                server: Some(chat),
                channel: None,
            }
        } else {
            Place {
                server: None,
                channel: Some(chat),
            }
        })
    }

    /// Whether this account may do what `bits` names (`right`), any of them,
    /// in a server's channel; in a DM or group DM there is nothing to ask.
    pub(super) async fn may(&self, chat_id: &str, bits: u64) -> bool {
        let (Ok(place), Ok(client)) = (self.place(chat_id).await, self.client()) else {
            return false;
        };
        let Some(server) = place.server else {
            return true;
        };
        let state = client.state().read().await;
        let me = state.account.as_ref().map_or("", |own| own.id.as_str());
        state
            .servers
            .get(&server)
            .zip(place.channel)
            .is_some_and(|(server, channel)| server.rights(me, &channel) & bits != 0)
    }

    /// A text as Discord takes it: the people and emoji it names by ids.
    pub(super) fn spelled(&self, text: &str) -> String {
        let inner = self.inner.lock().expect("discord account lock");
        let names = inner.names.read().expect("names lock");
        crate::text::spelled(text, &names)
    }
}

impl Accounts {
    async fn at(&self, id: &str, chat_id: &str) -> Result<(Arc<AccountRuntime>, Place)> {
        let rt = self.active(id).await?;
        let place = rt.place(chat_id).await?;
        Ok((rt, place))
    }

    async fn change_mute(&self, id: &str, chat_id: &str, muting: Muting) -> Result<()> {
        let (rt, place) = self.at(id, chat_id).await?;
        rt.client()?
            .mute(place.server.as_deref(), place.channel.as_deref(), muting)
            .await
            .map_err(said)?;
        let Some(server) = place.server else {
            let target = rt.resolve_target(chat_id)?;
            rt.show_preview(&target.raw_chat_id).await;
            return Ok(());
        };
        // Discord tells of it too, when it is no news here any more.
        let rows = {
            let state = rt.client()?.state().read().await;
            state.muted_rows(&server, place.channel.as_deref())
        };
        rt.handle_gateway_event(rows).await;
        Ok(())
    }

    /// The chats Discord would tell of: not those set to nothing, nor a
    /// server set to mentions that has none.
    pub(crate) async fn told_of(&self, id: &str, chat_id: &str) -> bool {
        let Ok(rt) = self.active(id).await else {
            return false;
        };
        let (Ok(target), Ok(client)) = (rt.resolve_target(chat_id), rt.client()) else {
            return false;
        };
        let state = client.state().read().await;
        state.tells(&target.raw_chat_id)
    }
}

#[crm_chat_network::async_trait]
impl Mute for Accounts {
    /// A server, a channel or thread of it, a DM or a group DM.
    async fn set_muted(&self, id: &str, chat_id: &str, muted: bool) -> Result<()> {
        let muting = if muted { Muting::ForGood } else { Muting::No };
        self.change_mute(id, chat_id, muting).await
    }

    fn for_a_time(&self) -> bool {
        true
    }

    async fn mute_for(&self, id: &str, chat_id: &str, seconds: u32) -> Result<()> {
        self.change_mute(id, chat_id, Muting::For { seconds }).await
    }

    fn levels(&self) -> &'static [NoticeLevel] {
        &NoticeLevel::ALL
    }

    async fn notice_level(&self, id: &str, chat_id: &str) -> Result<NoticeLevel> {
        let (rt, place) = self.at(id, chat_id).await?;
        Ok(rt
            .client()?
            .notice_level(place.server.as_deref(), place.channel.as_deref())
            .await)
    }

    async fn set_notice_level(&self, id: &str, chat_id: &str, level: NoticeLevel) -> Result<()> {
        let (rt, place) = self.at(id, chat_id).await?;
        rt.client()?
            .set_notice_level(place.server.as_deref(), place.channel.as_deref(), level)
            .await
            .map_err(said)
    }
}

#[crm_chat_network::async_trait]
impl CustomEmojis for Accounts {
    async fn custom_emoji(&self, id: &str, ids: &[String]) -> Result<Vec<CustomEmoji>> {
        let rt = self.active(id).await?;
        let mut inner = rt.inner.lock().expect("discord account lock");
        let known = ids
            .iter()
            .filter(|id| crate::snowflake::parse_id(id).is_ok());
        Ok(known.map(|id| inner.emoji_of(id, "emoji")).collect())
    }

    fn has_packs(&self) -> bool {
        true
    }

    /// Without Nitro Discord takes a server's emoji only in that server, and
    /// none that move.
    async fn emoji_packs(&self, id: &str, chat_id: &str) -> Result<Vec<EmojiPack>> {
        let (rt, place) = self.at(id, chat_id).await?;
        let (nitro, mut servers) = {
            let state = rt.client()?.state().read().await;
            let me = state.account.as_ref().map_or("", |own| own.id.as_str());
            let here = |server: &str| place.server.as_deref() == Some(server);
            let abroad = place
                .server
                .as_ref()
                .and_then(|server| state.servers.get(server))
                .zip(place.channel.as_deref())
                .is_none_or(|(server, channel)| {
                    server.rights(me, channel) & right::USE_EXTERNAL_EMOJIS != 0
                });
            let servers: Vec<_> = state
                .servers
                .values()
                .filter(|server| here(&server.id) || (state.nitro && abroad))
                .map(|server| (!here(&server.id), server.title.clone(), server.clone()))
                .collect();
            (state.nitro, servers)
        };
        servers.sort_by(|a, b| (a.0, &a.1).cmp(&(b.0, &b.1)));
        let mut inner = rt.inner.lock().expect("discord account lock");
        let packs = servers.into_iter().map(|(_, title, server)| EmojiPack {
            id: server.id,
            title,
            emoji: server
                .emoji
                .iter()
                .filter(|emoji| nitro || !emoji.animated)
                .map(|emoji| {
                    let moves = if emoji.animated { "a" } else { "" };
                    PackEmoji {
                        emoji: inner.emoji_of(&emoji.id, &emoji.name),
                        name: emoji.name.clone(),
                        insert: format!("<{moves}:{}:{}>", emoji.name, emoji.id),
                    }
                })
                .collect(),
        });
        Ok(packs.filter(|pack| !pack.emoji.is_empty()).collect())
    }
}

#[crm_chat_network::async_trait]
impl NamePeople for Accounts {
    /// Those seen in the chat, who wrote last first: nobody is asked for,
    /// as reading through a server's members is what scrapers do.
    async fn mentionable(&self, id: &str, chat_id: &str, query: &str) -> Result<Vec<Mentionable>> {
        let rt = self.active(id).await?;
        let chat = rt.resolve_target(chat_id)?.raw_chat_id;
        let mut seen: Vec<String> = {
            let inner = rt.inner.lock().expect("discord account lock");
            let spoke = inner.spoke.get(&chat);
            spoke.into_iter().flatten().cloned().collect()
        };
        let people: Vec<_> = {
            let state = rt.client()?.state().read().await;
            if let Some(chat) = state.dialogs_and_groups.get(&chat) {
                for user in &chat.recipient_ids {
                    if !seen.contains(user) {
                        seen.push(user.clone());
                    }
                }
            }
            let me = state.account.as_ref().map(|own| own.id.clone());
            seen.retain(|user| Some(user) != me.as_ref());
            seen.iter()
                .filter_map(|user| state.users.get(user).cloned())
                .collect()
        };
        let query = query.to_lowercase();
        let starts = |name: &str| {
            let name = name.to_lowercase();
            name.split_whitespace().any(|word| word.starts_with(&query)) || name.starts_with(&query)
        };
        let mut inner = rt.inner.lock().expect("discord account lock");
        Ok(people
            .into_iter()
            .filter(|person| starts(&person.name) || starts(&person.username))
            .take(NAMES)
            .map(|person| Mentionable {
                user: format!("user:{}", person.id),
                photo: person
                    .avatar_url
                    .as_deref()
                    .map(|url| inner.register_file(url, &format!("avatar_{}.png", person.id))),
                insert: if person.username.is_empty() {
                    format!("<@{}>", person.id)
                } else {
                    format!("@{}", person.username)
                },
                name: person.name,
                username: person.username,
            })
            .collect())
    }
}

/// Where the next page of who reacted starts: the reaction's place among the
/// message's, and the last person told.
fn place_in(from: Option<&str>) -> (usize, Option<String>) {
    let Some((at, after)) = from.and_then(|from| from.split_once(':')) else {
        return (0, None);
    };
    let after = (!after.is_empty()).then(|| after.to_owned());
    (at.parse().unwrap_or(0), after)
}

#[crm_chat_network::async_trait]
impl WhoReacted for Accounts {
    /// Discord tells it one reaction at a time: a page is of one.
    async fn who_reacted(
        &self,
        id: &str,
        chat_id: &str,
        message_id: &str,
        emoji: Option<&str>,
        from: Option<&str>,
    ) -> Result<ReactorPage> {
        let rt = self.active(id).await?;
        let target = rt.resolve_target(chat_id)?;
        let message_id = base_id(message_id);
        let mut reactions = {
            let inner = rt.inner.lock().expect("discord account lock");
            let known = inner.message_meta.get(message_id);
            known.map_or(Vec::new(), |known| known.reactions.clone())
        };
        if let Some(emoji) = emoji.filter(|emoji| !emoji.is_empty()) {
            reactions.retain(|one| one.emoji == emoji || one.custom.as_deref() == Some(emoji));
        }
        let total = reactions.iter().map(|one| one.count).sum();
        let (at, after) = place_in(from);
        let Some(one) = reactions.get(at) else {
            return Ok(ReactorPage {
                total,
                ..ReactorPage::default()
            });
        };
        let name = match &one.custom {
            // Discord goes by the id; the name only has to be there.
            Some(custom) => format!("e:{custom}"),
            None => one.emoji.clone(),
        };
        let people = rt
            .client()?
            .reactors(
                &target.discord_target,
                message_id,
                &name,
                after.as_deref(),
                REACTORS,
            )
            .await
            .map_err(said)?;
        let next = if people.len() >= REACTORS {
            let last = people.last().map_or("", |person| person.id.as_str());
            Some(format!("{at}:{last}"))
        } else {
            (at + 1 < reactions.len()).then(|| format!("{}:", at + 1))
        };
        let mut inner = rt.inner.lock().expect("discord account lock");
        Ok(ReactorPage {
            total,
            people: people
                .into_iter()
                .map(|person| Reactor {
                    photo: person
                        .avatar_url
                        .as_deref()
                        .map(|url| inner.register_file(url, &format!("avatar_{}.png", person.id))),
                    id: format!("user:{}", person.id),
                    name: person.name,
                    emoji: one.emoji.clone(),
                    custom: one.custom.clone(),
                    date: 0,
                })
                .collect(),
            next,
        })
    }
}

#[crm_chat_network::async_trait]
impl Gifs for Accounts {
    async fn saved_gifs(&self, id: &str) -> Result<Vec<GifItem>> {
        let rt = self.active(id).await?;
        let gifs = rt.client()?.favourite_gifs().await.map_err(said)?;
        let mut inner = rt.inner.lock().expect("discord account lock");
        Ok(gifs.iter().map(|gif| inner.gif_item(gif)).collect())
    }

    async fn save_gif(&self, id: &str, _chat_id: &str, message_id: &str) -> Result<()> {
        let rt = self.active(id).await?;
        let gif = {
            let inner = rt.inner.lock().expect("discord account lock");
            let known = inner.message_meta.get(base_id(message_id));
            known.and_then(|known| known.gif.clone())
        };
        let gif = gif.ok_or_else(|| Error::new("Discord keeps GIFs of its panel only"))?;
        rt.client()?
            .change_favourite(&gif.url, Some(&gif))
            .await
            .map_err(said)
    }

    async fn unsave_gif(&self, id: &str, gif: &GifItem) -> Result<()> {
        let rt = self.active(id).await?;
        rt.client()?
            .change_favourite(&gif_in(gif)?.url, None)
            .await
            .map_err(said)
    }

    /// Discord answers one page.
    async fn search_gifs(&self, id: &str, query: &str, _from: Option<&str>) -> Result<GifPage> {
        let rt = self.active(id).await?;
        let gifs = rt.client()?.find_gifs(query).await.map_err(said)?;
        let mut inner = rt.inner.lock().expect("discord account lock");
        Ok(GifPage {
            gifs: gifs.iter().map(|gif| inner.gif_item(gif)).collect(),
            next: None,
        })
    }

    async fn send_gif(
        &self,
        id: &str,
        chat_id: &str,
        gif: &GifItem,
        reply_to: Option<&str>,
        options: &SendOptions,
    ) -> Result<Message> {
        let url = gif_in(gif)?.url;
        Network::send_message(self, id, chat_id, &url, reply_to, options).await
    }
}

#[crm_chat_network::async_trait]
impl OnlineStatus for Accounts {
    /// Friends and those of a DM, as Discord tells unasked. Someone Discord
    /// only says is away is `Hidden`: when they went is not known.
    async fn presence(&self, id: &str, chat_id: &str) -> Result<Presence> {
        let rt = self.active(id).await?;
        let chat = rt.resolve_target(chat_id)?.raw_chat_id;
        let state = rt.client()?.state().read().await;
        Ok(state.presence_in(&chat))
    }

    /// Discord shows the account by its own status while it is connected,
    /// whether the app is in front or not.
    async fn set_online(&self, _id: &str, _online: bool) -> Result<()> {
        Ok(())
    }

    async fn status_text(&self, id: &str, chat_id: &str) -> Result<String> {
        let rt = self.active(id).await?;
        let chat = rt.resolve_target(chat_id)?.raw_chat_id;
        let state = rt.client()?.state().read().await;
        Ok(state.text_in(&chat))
    }

    fn statuses(&self) -> &'static [StatusKind] {
        &StatusKind::ALL
    }

    async fn own_status(&self, id: &str) -> Result<OwnStatus> {
        let rt = self.active(id).await?;
        rt.client()?.own_status().await.map_err(said)
    }

    async fn set_own_status(&self, id: &str, status: &OwnStatus) -> Result<()> {
        let mut status = status.clone();
        status.text = status.text.trim().to_owned();
        if status.text.chars().count() > STATUS_LENGTH {
            return Err(Error::new(format!(
                "Discord takes a status of at most {STATUS_LENGTH} characters"
            )));
        }
        let rt = self.active(id).await?;
        rt.client()?.set_own_status(&status).await.map_err(said)
    }
}

#[crm_chat_network::async_trait]
impl Requests for Accounts {
    async fn message_requests(&self, id: &str) -> Result<Vec<ChatPreview>> {
        let rt = self.active(id).await?;
        let chats = rt.client()?.message_requests().await;
        let mut inner = rt.inner.lock().expect("discord account lock");
        Ok(chats
            .iter()
            .map(|chat| convert_preview(id, chat, &mut inner))
            .collect())
    }

    async fn answer_request(&self, id: &str, chat_id: &str, accept: bool) -> Result<()> {
        let rt = self.active(id).await?;
        let channel = strip_account_prefix(id, chat_id)?;
        rt.client()?
            .answer_request(channel, accept)
            .await
            .map_err(said)?;
        if accept {
            rt.show_preview(channel).await;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    #[test]
    fn who_wrote_last_is_named_first() {
        let mut inner = AccountInner::new(BTreeMap::new());
        for user in ["1", "2", "1"] {
            inner.heard_from("9", user);
        }
        assert_eq!(inner.spoke["9"], ["1", "2"]);
        for user in 0..SPOKE + 5 {
            inner.heard_from("9", &format!("u{user}"));
        }
        assert_eq!(inner.spoke["9"].len(), SPOKE);
    }

    #[test]
    fn a_gif_comes_back_from_its_item() {
        let mut inner = AccountInner::new(BTreeMap::new());
        let gif = Gif {
            id: String::new(),
            url: "https://gif.example/view/1".into(),
            src: "https://media.example/1.mp4?x=1".into(),
            width: 10,
            height: 20,
        };
        let item = inner.gif_item(&gif);
        assert_eq!((item.mime.as_str(), item.width), ("video/mp4", 10));
        assert_eq!(gif_in(&item).expect("a GIF"), gif);
        let other = GifItem {
            id: "123".into(),
            ..item
        };
        assert!(gif_in(&other).is_err());
    }

    #[test]
    fn pages_of_who_reacted_go_reaction_by_reaction() {
        assert_eq!(place_in(None), (0, None));
        assert_eq!(place_in(Some("2:")), (2, None));
        assert_eq!(place_in(Some("1:77")), (1, Some("77".into())));
    }

    #[test]
    fn a_moving_emoji_is_asked_for_as_one() {
        let mut inner = AccountInner::new(BTreeMap::new());
        inner.names.write().unwrap().moving.insert("5".into());
        let moving = inner.emoji_of("5", "party");
        let still = inner.emoji_of("6", "calm");
        assert!(inner.files[&moving.file_id].url.contains("animated=true"));
        assert!(!inner.files[&still.file_id].url.contains("animated"));
        assert_eq!(moving.emoji, ":party:");
    }
}
