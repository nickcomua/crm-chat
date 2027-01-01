//! "About": this account's own (`ownBio`), other people's, and a group's
//! description.
//!
//! WhatsApp has two abouts. The older one is a line of text (usync
//! `status`, set with the `status` IQ), which every client still shows. The
//! newer "text status" has an emoji and a time it runs out (read with
//! `WAWebMexFetchTextStatusListJobQuery`, set with
//! `WAWebMexUpdateTextStatusJobMutation`). usync knows it too, but
//! whatsapp-rust 0.8 cannot read that answer for a status that never runs
//! out: its time is -1 there.
//! whatsapp-rust 0.8 (MIT) notes that phones ignore a change of the older
//! one and show the newer, so the newer is what is set here, and read first;
//! the older is read where there is no newer one.
//!
//! The network names no limit in an answer; its phone apps stop at 139
//! characters (from memory, not checked with a call).
//!
//! An about or description asked for lately is not asked for again
//! ([`FRESH`]): a profile is often opened twice in a row, and WhatsApp
//! limits such queries. A change WhatsApp tells of drops what is kept.

use std::time::Duration;

use crm_chat_core::{
    BioRule, BioText, GroupMember, MemberPage, MemberRole, SharedCount, SharedKind, SharedPage,
};
use crm_chat_network::Recent;
use whatsapp_rust::prelude::{Client, Jid};
use whatsapp_rust::serde_json::{json, Value};
use whatsapp_rust::{
    GroupDescription, GroupMetadata, MemberAddMode, MexDoc, MexOperation, PreviousDescription,
    TextStatusExpiry,
};

use crate::ids;
use crate::page::{local, Accounts};
use crate::people::person;
use crate::session::Inner;
use crate::{wa_error, ChatKind, Error, WhatsApp};

/// An about: one line of 139 characters.
pub(crate) const ABOUT: BioRule = BioRule::line(139);

/// How long an about or description is good for without asking again.
const FRESH: Duration = Duration::from_secs(60);

/// Messages of a shared media tab handed over at a time.
const SHARED: usize = 40;
/// Messages read from this device's store at a time to fill a tab.
const READ: usize = 200;

/// WhatsApp Web's question for people's text statuses.
const TEXT_STATUSES: MexDoc = MexDoc {
    name: "WAWebMexFetchTextStatusListJobQuery",
    id: "24072923595647473",
};

/// The answers kept of one account.
#[derive(Debug)]
pub(crate) struct Asked {
    abouts: Recent<String>,
    /// A group's description and who is in it.
    groups: Recent<Group>,
    /// What a business says of itself (`shop.rs`).
    pub(crate) shops: Recent<Option<crm_chat_core::Shop>>,
}

/// What WhatsApp said of a group.
#[derive(Debug, Clone, Default)]
pub(crate) struct Group {
    pub(crate) title: String,
    pub(crate) description: String,
    pub(crate) members: Vec<Member>,
    /// Only admins write.
    pub(crate) quiet: bool,
    /// Only admins change its name, picture and description.
    pub(crate) locked: bool,
    /// Only admins add people.
    pub(crate) admins_add: bool,
    /// An admin lets in each one who comes by the link.
    pub(crate) asks: bool,
    /// The community it is in.
    pub(crate) community: Option<Jid>,
}

impl From<GroupMetadata> for Group {
    fn from(found: GroupMetadata) -> Self {
        let member = |one: whatsapp_rust::GroupParticipant| Member {
            role: if one.is_super_admin() {
                MemberRole::Owner
            } else if one.is_admin() {
                MemberRole::Admin
            } else {
                MemberRole::Member
            },
            jid: one.phone_number.unwrap_or_else(|| one.jid.clone()),
            in_group: one.jid,
        };
        Self {
            title: found.subject.unwrap_or_default(),
            description: found.description.unwrap_or_default(),
            members: found.participants.into_iter().map(member).collect(),
            quiet: found.is_announcement,
            locked: found.is_locked,
            admins_add: found.member_add_mode != Some(MemberAddMode::AllMemberAdd),
            asks: found.membership_approval,
            community: found.parent_group_jid,
        }
    }
}

/// Someone in a group: by phone number where WhatsApp gives it, and by the
/// address the group knows them by.
#[derive(Debug, Clone)]
pub(crate) struct Member {
    pub(crate) jid: Jid,
    pub(crate) in_group: Jid,
    pub(crate) role: MemberRole,
}

impl Default for Asked {
    fn default() -> Self {
        Self {
            abouts: Recent::new(FRESH),
            groups: Recent::new(FRESH),
            shops: Recent::new(FRESH),
        }
    }
}

impl Asked {
    /// Someone's about, or something about a group, changed.
    pub(crate) fn forget(&self, jid: &Jid) {
        let key = ids::bare(jid).to_string();
        self.abouts.forget(&key);
        self.groups.forget(&key);
    }
}

/// The about to show: the text status with its emoji before it, or else the
/// older about.
fn shown(emoji: &str, text: &str, about: &str) -> String {
    let newer = format!("{} {}", emoji.trim(), text.trim());
    let newer = newer.trim();
    if newer.is_empty() {
        about.trim().to_owned()
    } else {
        newer.to_owned()
    }
}

/// The emoji and text of the first text status in an answer, both "" for
/// none or one that ran out by `now` (Unix seconds); `None` for an answer of
/// another shape.
fn text_status_in(answer: &Value, now: i64) -> Option<(String, String)> {
    let status = answer["xwa2_text_status_list"].as_array()?.first();
    let status = status.unwrap_or(&Value::Null);
    let number = |value: &Value| {
        let text = value.as_str().and_then(|text| text.parse().ok());
        value.as_i64().or(text)
    };
    let lasts = number(&status["ephemeral_duration_sec"]).filter(|seconds| *seconds > 0);
    if let (Some(set), Some(lasts)) = (number(&status["last_update_time"]), lasts) {
        if set.saturating_add(lasts) <= now {
            return Some(Default::default());
        }
    }
    let emoji = &status["emoji"];
    let emoji = emoji.as_str().or_else(|| emoji["content"].as_str());
    let text = status["text"].as_str();
    Some((
        emoji.unwrap_or_default().to_owned(),
        text.unwrap_or_default().to_owned(),
    ))
}

impl WhatsApp {
    /// Someone's text status, its emoji first; both "" when they have none.
    async fn text_status(&self, jid: &Jid) -> Result<(String, String), Error> {
        let asked = json!({ "input": [{ "jid": ids::bare(jid).to_string() }] });
        let question = MexOperation::<Value>::from_raw_parts(TEXT_STATUSES, &["input"]);
        let client = self.ready_client().await?;
        let answer = client
            .mex()
            .execute(question.raw_request(asked))
            .await
            .map_err(wa_error)?;
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |since| since.as_secs() as i64);
        text_status_in(&answer.data.unwrap_or_default(), now)
            .ok_or_else(|| wa_error("the text status came in an unknown form"))
    }

    /// Asks for someone's newer and older about.
    async fn abouts(
        &self,
        jid: &Jid,
    ) -> Result<(Result<(String, String), Error>, Result<String, Error>), Error> {
        let client = self.ready_client().await?;
        let contacts = client.contacts();
        let (newer, older) = tokio::join!(
            self.text_status(jid),
            contacts.get_user_info(std::slice::from_ref(jid))
        );
        let older = older.map_err(wa_error).map(|info| {
            info.into_values()
                .find_map(|info| info.status)
                .unwrap_or_default()
        });
        Ok((newer, older))
    }

    /// Someone's about as WhatsApp shows it, from the question it answered
    /// when it answered only one. Kept only when it answered both.
    pub(crate) async fn about(&self, jid: &Jid) -> Result<String, Error> {
        let key = ids::bare(jid).to_string();
        if let Some(text) = self.inner.asked_for.abouts.get(&key) {
            return Ok(text);
        }
        match self.abouts(jid).await? {
            (Ok((emoji, text)), Ok(older)) => {
                let text = shown(&emoji, &text, &older);
                self.inner.asked_for.abouts.keep(&key, text.clone());
                Ok(text)
            }
            (Ok((emoji, text)), Err(_)) => Ok(shown(&emoji, &text, "")),
            (Err(_), older) => Ok(shown("", "", &older?)),
        }
    }

    /// This account's own about, or an error when either question went
    /// unanswered: it is what the person edits, so a guess would have them
    /// write over a text they never saw.
    async fn own_about(&self) -> Result<String, Error> {
        let jid = self.own_jid()?;
        let key = jid.to_string();
        if let Some(text) = self.inner.asked_for.abouts.get(&key) {
            return Ok(text);
        }
        let (newer, older) = self.abouts(&jid).await?;
        let (emoji, text) = newer?;
        let text = shown(&emoji, &text, &older?);
        self.inner.asked_for.abouts.keep(&key, text.clone());
        Ok(text)
    }

    pub(crate) fn own_jid(&self) -> Result<Jid, Error> {
        let own = self.inner.own();
        let jid = own.jids().first().map(|jid| ids::bare(jid));
        jid.ok_or(Error::NotLoggedIn)
    }

    /// Sets the account's about for good, or clears it with "".
    async fn set_about(&self, text: &str) -> Result<(), Error> {
        let client = self.ready_client().await?;
        let profile = client.profile();
        if text.is_empty() {
            profile.clear_text_status().await.map_err(wa_error)?;
        } else {
            profile
                .set_text_status(text, None, TextStatusExpiry::Never)
                .await
                .map_err(wa_error)?;
        }
        self.inner.asked_for.forget(&self.own_jid()?);
        Ok(())
    }

    /// A group's description, who is in it, and what its admins keep for
    /// themselves.
    pub(crate) async fn group(&self, group: &Jid) -> Result<Group, Error> {
        let key = ids::bare(group).to_string();
        if let Some(found) = self.inner.asked_for.groups.get(&key) {
            return Ok(found);
        }
        let client = self.ready_client().await?;
        self.inner.group(&client, group).await
    }

    async fn set_group_description(&self, group: &Jid, text: &str) -> Result<(), Error> {
        let text = match text.trim() {
            "" => None,
            text => Some(GroupDescription::new(text).map_err(wa_error)?),
        };
        let client = self.ready_client().await?;
        client
            .groups()
            .set_description(group.clone(), text, PreviousDescription::Resolve)
            .await
            .map_err(wa_error)?;
        self.inner.asked_for.forget(group);
        Ok(())
    }
}

impl Inner {
    async fn group(&self, client: &Client, group: &Jid) -> Result<Group, Error> {
        let key = ids::bare(group).to_string();
        if let Some(found) = self.asked_for.groups.get(&key) {
            return Ok(found);
        }
        let found = client.groups().fetch_metadata(group).await;
        let found = match found {
            Ok(found) => found,
            Err(error) => {
                crate::rooms::unknown(self, group, &error)?;
                return Err(wa_error(error));
            }
        };
        let found = Group::from(found);
        self.know_room(group, &found)?;
        self.asked_for.groups.keep(&key, found.clone());
        Ok(found)
    }

    /// Who is in a group: each by phone number where WhatsApp gives it, and
    /// as the group knows them.
    pub(crate) async fn members(
        &self,
        client: &Client,
        group: &Jid,
    ) -> Result<Vec<(Jid, Jid)>, Error> {
        let found = self.group(client, group).await?;
        Ok(found
            .members
            .into_iter()
            .map(|one| (one.jid, one.in_group))
            .collect())
    }
}

impl Accounts {
    pub async fn own_bio(&self, id: &str) -> Result<BioText, String> {
        let live = self.live(id).await?;
        let about = live.whatsapp.own_about().await;
        Ok(ABOUT.with(about.map_err(|error| error.to_string())?))
    }

    pub async fn set_own_bio(&self, id: &str, text: &str) -> Result<BioText, String> {
        let text = ABOUT.take(text)?;
        let live = self.live(id).await?;
        let set = live.whatsapp.set_about(&text).await;
        set.map_err(|error| error.to_string())?;
        Ok(ABOUT.with(text))
    }

    /// Who or what a chat is: a person's number and about, or a group's
    /// description and size.
    pub async fn chat_profile(
        &self,
        id: &str,
        chat_id: &str,
    ) -> Result<crm_chat_core::ChatProfile, String> {
        let live = self.live(id).await?;
        let jid = ids::parse(local(id, chat_id)?).ok_or("not a WhatsApp chat")?;
        let kind = ids::chat_kind(&jid, &live.whatsapp.inner.own().jids());
        let mut profile = crm_chat_core::ChatProfile::default();
        match kind {
            Some(ChatKind::Dialog) => {
                let someone = live.whatsapp.someone(&jid).map_err(|e| e.to_string())?;
                let client = live.whatsapp.ready_client().await;
                let client = client.map_err(|error| error.to_string())?;
                let (about, shop) = tokio::join!(
                    live.whatsapp.about(&jid),
                    live.whatsapp.shop(&client, &jid, &someone.phone)
                );
                profile.phone = someone.phone;
                profile.bio = about.map_err(|error| error.to_string())?;
                profile.shop = shop;
            }
            Some(ChatKind::Group) => {
                let found = live.whatsapp.group(&jid).await;
                let found = found.map_err(|error| error.to_string())?;
                profile.bio = found.description;
                profile.members = i32::try_from(found.members.len()).unwrap_or(i32::MAX);
            }
            Some(ChatKind::Channel) => {
                let found = live.whatsapp.channel_facts(&jid.to_string()).await;
                let found = found.map_err(|error| error.to_string())?;
                profile.bio = found.description.unwrap_or_default();
                profile.members = i32::try_from(found.subscriber_count).unwrap_or(i32::MAX);
            }
            _ => {}
        }
        Ok(profile)
    }

    /// Who is in a group, its owner and admins first.
    pub async fn group_members(&self, id: &str, chat_id: &str) -> Result<MemberPage, String> {
        let group = ids::parse(local(id, chat_id)?)
            .filter(ids::is_group)
            .ok_or("Only a group has members")?;
        let live = self.live(id).await?;
        let found = live.whatsapp.group(&group).await;
        let found = found.map_err(|error| error.to_string())?;
        let mut members = Vec::new();
        for member in found.members {
            let someone = live.whatsapp.member(&member.jid, &member.in_group);
            let someone = someone.map_err(|error| error.to_string())?;
            members.push(GroupMember {
                person: person(id, &someone),
                role: member.role,
            });
        }
        Ok(MemberPage::whole(members))
    }

    /// Gives a group or a channel a description; WhatsApp says who may.
    pub async fn set_description(&self, id: &str, chat_id: &str, text: &str) -> Result<(), String> {
        let chat = local(id, chat_id)?;
        if crate::channels::is(chat) {
            let live = self.live(id).await?;
            let set = live.whatsapp.change_channel(chat, None, Some(text)).await;
            return set.map_err(|error| error.to_string());
        }
        let group = ids::parse(local(id, chat_id)?)
            .filter(ids::is_group)
            .ok_or("Only a group's description can be changed here")?;
        let live = self.live(id).await?;
        let set = live.whatsapp.set_group_description(&group, text).await;
        set.map_err(|error| error.to_string())
    }

    /// Goes through a chat's messages on this device, newest first, until
    /// `each` says it has enough.
    async fn read_back(
        &self,
        id: &str,
        chat_id: &str,
        from: Option<&str>,
        mut each: impl FnMut(crm_chat_core::Message) -> bool,
    ) -> Result<(), String> {
        let live = self.live(id).await?;
        let chat = local(id, chat_id)?;
        let mut before = from.map(str::to_owned);
        loop {
            let page = live
                .whatsapp
                .history(chat, before.as_deref(), READ)
                .map_err(|error| error.to_string())?;
            for message in &page {
                if !each(live.message(message)?) {
                    return Ok(());
                }
            }
            before = page.last().map(|oldest| oldest.id.clone());
            if page.len() < READ {
                return Ok(());
            }
        }
    }

    /// A tab of shared media, from the messages this device keeps; `from`
    /// is the last message of the page before.
    pub async fn shared_media(
        &self,
        id: &str,
        chat_id: &str,
        kind: SharedKind,
        from: Option<&str>,
    ) -> Result<SharedPage, String> {
        let mut messages = Vec::new();
        self.read_back(id, chat_id, from, |message| {
            if kind.holds(
                message.media.as_ref().map(|media| media.kind),
                &message.text,
            ) {
                messages.push(message);
            }
            messages.len() <= SHARED
        })
        .await?;
        let more = messages.len() > SHARED;
        messages.truncate(SHARED);
        let next = messages.last().map(|last| last.id.clone());
        Ok(SharedPage {
            next: next.filter(|_| more),
            messages,
        })
    }

    pub async fn shared_counts(&self, id: &str, chat_id: &str) -> Result<Vec<SharedCount>, String> {
        let mut counts = SharedKind::ALL.map(|kind| SharedCount { kind, count: 0 });
        self.read_back(id, chat_id, None, |message| {
            let media = message.media.as_ref().map(|media| media.kind);
            for tab in &mut counts {
                tab.count += i32::from(tab.kind.holds(media, &message.text));
            }
            true
        })
        .await?;
        Ok(counts.into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_text_status_is_shown_before_the_older_about() {
        assert_eq!(shown("", "", " Available "), "Available");
        assert_eq!(shown("", "At the lake", "Available"), "At the lake");
        assert_eq!(shown("🌊", "At the lake", "Available"), "🌊 At the lake");
        assert_eq!(shown("🌊", "", ""), "🌊");
        assert_eq!(shown("", "", ""), "");
    }

    /// The answer as WhatsApp gave it on 2026-12-22, the number changed.
    #[test]
    fn a_text_status_is_read_from_its_answer() {
        let answer = |seconds: i64, emoji: Value| {
            json!({ "xwa2_text_status_list": [{
                "emoji": emoji,
                "ephemeral_duration_sec": seconds,
                "jid": "10000000000@s.whatsapp.net",
                "last_update_time": "1000",
                "text": "At the lake",
            }] })
        };
        let lake = |emoji: &str| Some((emoji.to_owned(), "At the lake".to_owned()));
        assert_eq!(text_status_in(&answer(-1, Value::Null), 5000), lake(""));
        let wave = json!({ "content": "🌊" });
        assert_eq!(text_status_in(&answer(-1, wave), 5000), lake("🌊"));
        assert_eq!(text_status_in(&answer(60, Value::Null), 1059), lake(""));
        let none = Some((String::new(), String::new()));
        assert_eq!(text_status_in(&answer(60, Value::Null), 1060), none);
        let nobody = json!({ "xwa2_text_status_list": [] });
        assert_eq!(text_status_in(&nobody, 0), none);
        assert_eq!(text_status_in(&Value::Null, 0), None);
    }

    #[test]
    fn an_about_fits_139_characters() {
        assert!(ABOUT.take(&"ž".repeat(139)).is_ok());
        assert!(ABOUT.take(&"ž".repeat(140)).is_err());
    }

    #[tokio::test]
    async fn too_long_is_refused_before_anything_is_asked() {
        let accounts = Accounts::new(std::env::temp_dir().join("crm-chat-whatsapp-no-bio"));
        let error = accounts
            .set_own_bio("a", &"x".repeat(140))
            .await
            .unwrap_err();
        assert!(error.contains("139"), "{error}");
    }
}
