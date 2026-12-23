//! Joining chats, and Telegram's links to them, as Telegram's apps handle
//! them. A public group or channel opened without being in it (from search,
//! a forward's "Forwarded from", or a link) offers Join instead of the
//! composer (`joinChat`). Links to chats open in the app: an invite link
//! (`t.me/+…`, `t.me/joinchat/…`, `tg://join?invite=…`) shows what it leads
//! to first (`checkChatInviteLink`, then `joinChatByInviteLink`); a public
//! username (`t.me/<name>`, `tg://resolve?domain=…`) opens its chat
//! (`searchPublicChat`); a post (`t.me/<name>/<post>`, `t.me/c/<id>/<post>`)
//! opens its chat at the post (`getMessageLinkInfo`). Any other link is not
//! the app's to open.

use tdlib_rs::enums::{self, ChatMemberStatus, ChatType};
use tdlib_rs::{functions, types};

pub use crm_chat_core::{InviteInfo, Joined, LinkTarget, Membership};

use super::chats::is_member;
use super::{chat_tdlib_id, public_error, ChatKind, ChatPreview, Client};
use crate::rights::row;

/// Telegram's words for an invite link that leads nowhere.
pub const BROKEN_INVITE: &str = "This invite link is broken or has expired.";
const EXPIRED_INVITE: &str = "This invite link has expired.";
const MESSAGE_UNAVAILABLE: &str = "The message is not available.";
const DECLINED: &str = "Your request to join was declined.";
const GUARD_BOT: &str = "A bot must approve new members here. Join from Telegram's app.";

/// The hosts of Telegram's links.
pub(crate) const HOSTS: [&str; 3] = ["t.me", "telegram.me", "telegram.dog"];

/// First path parts of `t.me` links that are not a chat's username.
const RESERVED: [&str; 20] = [
    "joinchat",
    "addstickers",
    "addemoji",
    "addtheme",
    "addlist",
    "share",
    "proxy",
    "socks",
    "setlanguage",
    "login",
    "invoice",
    "boost",
    "contact",
    "giftcode",
    "confirmphone",
    "premium_offer",
    "premium_multigift",
    "stars_topup",
    "nft",
    "iv",
];

/// A link to a chat, as the app opens it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ChatLink {
    /// An invite link, as TDLib takes it (`https://t.me/+HASH`).
    Invite(String),
    /// A public chat, by its username.
    Public(String),
    /// A bot, by its username, and the word its link starts it with.
    Bot(String, String),
    /// A message, as a `t.me` link TDLib resolves: a public post
    /// (`t.me/name/123`, in a forum topic `t.me/name/5/123`) or a private
    /// one (`t.me/c/1234/56`).
    Post(String),
}

/// `text` without the prefix `prefix`, ignoring ASCII case.
fn strip_prefix_ci<'a>(text: &'a str, prefix: &str) -> Option<&'a str> {
    text.get(..prefix.len())
        .filter(|head| head.eq_ignore_ascii_case(prefix))
        .map(|_| &text[prefix.len()..])
}

/// A username as Telegram allows it: a letter, then letters, digits and
/// underscores, 4 to 32 characters (collectible names are as short as 4).
fn username(text: &str) -> Option<String> {
    let valid = (4..=32).contains(&text.len())
        && text.starts_with(|character: char| character.is_ascii_alphabetic())
        && text
            .chars()
            .all(|character| character.is_ascii_alphanumeric() || character == '_')
        && !RESERVED.contains(&text.to_ascii_lowercase().as_str());
    valid.then(|| text.to_owned())
}

/// An invite link's hash: base64url characters.
fn invite(hash: &str) -> Option<ChatLink> {
    let valid = !hash.is_empty()
        && hash
            .chars()
            .all(|character| character.is_ascii_alphanumeric() || matches!(character, '_' | '-'))
        // `t.me/+<digits>` is a phone number's link, not an invite.
        && !hash.chars().all(|character| character.is_ascii_digit());
    valid.then(|| ChatLink::Invite(format!("https://t.me/+{hash}")))
}

fn digits(text: &str) -> bool {
    !text.is_empty() && text.chars().all(|character| character.is_ascii_digit())
}

/// The value of `key` in a query (`a=1&b=2`).
fn query_value<'a>(query: &'a str, key: &str) -> Option<&'a str> {
    query.split('&').find_map(|pair| {
        let (name, value) = pair.split_once('=')?;
        (name == key && !value.is_empty()).then_some(value)
    })
}

/// A public chat, or a bot when the link has a word to start it with
/// (Telegram allows up to 64 letters, digits, `_` and `-`).
fn public(name: String, query: &str) -> ChatLink {
    let start = query_value(query, "start").filter(|start| {
        start.len() <= 64
            && start.chars().all(|character| {
                character.is_ascii_alphanumeric() || matches!(character, '_' | '-')
            })
    });
    match start {
        Some(start) => ChatLink::Bot(name, start.to_owned()),
        None => ChatLink::Public(name),
    }
}

/// A `tg:` link (after `tg://` or `tg:`).
fn tg_link(rest: &str) -> Option<ChatLink> {
    let (action, query) = rest.split_once('?').unwrap_or((rest, ""));
    let query = query.split('#').next().unwrap_or_default();
    match action.trim_end_matches('/').to_ascii_lowercase().as_str() {
        "join" => invite(query_value(query, "invite")?),
        "resolve" => {
            let name = username(query_value(query, "domain")?)?;
            Some(
                match query_value(query, "post").filter(|post| digits(post)) {
                    Some(post) => ChatLink::Post(format!("https://t.me/{name}/{post}")),
                    None => public(name, query),
                },
            )
        }
        "privatepost" => {
            let channel = query_value(query, "channel").filter(|id| digits(id))?;
            let post = query_value(query, "post").filter(|post| digits(post))?;
            Some(ChatLink::Post(format!("https://t.me/c/{channel}/{post}")))
        }
        _ => None,
    }
}

/// What a link opens in the app, if it is a link to a chat: an invite, a
/// public chat or a post. None for any other link, which opens outside.
pub fn parse_link(url: &str) -> Option<ChatLink> {
    let url = url.trim();
    if let Some(rest) = strip_prefix_ci(url, "tg://").or_else(|| strip_prefix_ci(url, "tg:")) {
        return tg_link(rest);
    }
    let rest = strip_prefix_ci(url, "https://")
        .or_else(|| strip_prefix_ci(url, "http://"))
        .unwrap_or(url);
    let (host, path) = rest.split_once('/').unwrap_or((rest, ""));
    let host = host.to_ascii_lowercase();
    if !HOSTS.contains(&host.strip_prefix("www.").unwrap_or(&host)) {
        return None;
    }
    let path = path.split('#').next().unwrap_or_default();
    let (path, query) = path.split_once('?').unwrap_or((path, ""));
    let parts: Vec<&str> = path.split('/').filter(|part| !part.is_empty()).collect();
    match parts.as_slice() {
        [first, ..] if first.starts_with('+') => invite(&first[1..]),
        [first, ..] if strip_prefix_ci(first, "%2B").is_some() => invite(&first[3..]),
        [first, hash, ..] if first.eq_ignore_ascii_case("joinchat") => invite(hash),
        [first, channel, post, ..] if *first == "c" && digits(channel) && digits(post) => {
            Some(ChatLink::Post(format!("https://t.me/{}", parts.join("/"))))
        }
        // A channel's web preview.
        [first, name] if *first == "s" => username(name).map(ChatLink::Public),
        [name] => username(name).map(|name| public(name, query)),
        [name, post, rest @ ..] if digits(post) && rest.iter().all(|part| digits(part)) => {
            let name = username(name)?;
            let tail = if query.is_empty() {
                String::new()
            } else {
                format!("?{query}")
            };
            Some(ChatLink::Post(format!(
                "https://t.me/{name}/{}{tail}",
                parts[1..].join("/")
            )))
        }
        _ => None,
    }
}

/// A supergroup's or channel's membership, from its status and settings.
fn supergroup_membership(
    status: &ChatMemberStatus,
    is_channel: bool,
    join_to_send_messages: bool,
    join_by_request: bool,
) -> Membership {
    let member = is_member(status);
    Membership {
        member,
        can_join: !member && !matches!(status, ChatMemberStatus::Banned(_)),
        request: !member && join_by_request,
        join_to_send: is_channel || join_to_send_messages,
    }
}

/// Whether the account is in `chat`, as TDLib knows it. A basic group is
/// joined only by invitation; one the account is not in offers nothing.
async fn membership_of(chat: &types::Chat, client_id: i32) -> Membership {
    match &chat.r#type {
        ChatType::Private(_) | ChatType::Secret(_) => Membership::default(),
        ChatType::BasicGroup(group) => {
            match functions::get_basic_group(group.basic_group_id, client_id).await {
                Ok(enums::BasicGroup::BasicGroup(group)) => Membership {
                    member: is_member(&group.status),
                    ..Membership::default()
                },
                Err(_) => Membership::default(),
            }
        }
        ChatType::Supergroup(supergroup) => {
            match functions::get_supergroup(supergroup.supergroup_id, client_id).await {
                Ok(enums::Supergroup::Supergroup(group)) => supergroup_membership(
                    &group.status,
                    group.is_channel,
                    group.join_to_send_messages,
                    group.join_by_request,
                ),
                Err(_) => Membership::default(),
            }
        }
    }
}

/// What to tell the person when Telegram refuses a link or a join, by its
/// error (TDLib's message).
pub fn join_error(message: &str) -> String {
    match message {
        "INVITE_HASH_EXPIRED" => EXPIRED_INVITE.to_owned(),
        "INVITE_HASH_INVALID" | "INVITE_HASH_EMPTY" => BROKEN_INVITE.to_owned(),
        "CHANNELS_TOO_MUCH" => {
            "You are in too many groups and channels. Leave some to join this one.".to_owned()
        }
        "USERS_TOO_MUCH" => "This group is full.".to_owned(),
        "CHANNEL_PRIVATE" | "CHANNEL_INVALID" | "CHAT_INVALID" => {
            "This chat is private.".to_owned()
        }
        "USER_BANNED_IN_CHANNEL" | "USER_KICKED" => "You were removed from this chat.".to_owned(),
        _ if message.starts_with("FLOOD_WAIT") || message.contains("retry after") => {
            "Too many attempts. Try again later.".to_owned()
        }
        // TDLib's own words for a link it cannot read ("Wrong invite link").
        _ if message.to_ascii_lowercase().contains("invite link") => BROKEN_INVITE.to_owned(),
        _ => public_error(types::Error {
            code: 400,
            message: message.to_owned(),
        }),
    }
}

/// Why a username opened nothing. Only Telegram's own "nobody has it" says
/// so: a wait or a lost connection is not a wrong name.
fn name_error(name: &str, message: &str) -> String {
    match message {
        "USERNAME_NOT_OCCUPIED" | "USERNAME_INVALID" | "Username is invalid" | "Chat not found" => {
            format!("Username @{name} not found.")
        }
        _ => join_error(message),
    }
}

/// An invite's preview for the page.
fn invite_info(link: String, info: types::ChatInviteLinkInfo, member: bool) -> InviteInfo {
    let (photo, mini) = info.photo.map_or((None, None), |photo| {
        (
            Some(photo.small.id),
            photo.minithumbnail.map(|thumb| thumb.data),
        )
    });
    InviteInfo {
        link,
        title: info.title,
        kind: match info.r#type {
            enums::InviteLinkChatType::Channel => ChatKind::Channel,
            enums::InviteLinkChatType::BasicGroup | enums::InviteLinkChatType::Supergroup => {
                ChatKind::Group
            }
        },
        description: info.description,
        members: info.member_count.max(0),
        photo,
        mini,
        request: info.creates_join_request,
        member,
    }
}

impl Client {
    /// Whether the account is in a chat and may join it.
    pub async fn membership(&self, id: &str, chat_id: &str) -> Result<Membership, String> {
        let client_id = self.ready_client(id)?;
        let td_chat_id = chat_tdlib_id(id, chat_id)?;
        let enums::Chat::Chat(chat) = functions::get_chat(td_chat_id, client_id)
            .await
            .map_err(public_error)?;
        Ok(membership_of(&chat, client_id).await)
    }

    /// What a link opens: an invite's preview, a public chat, a post in a
    /// chat, `External` for a link that is not to a chat, or why it cannot
    /// open.
    pub async fn open_link(&self, id: &str, url: &str) -> Result<LinkTarget, String> {
        let Some(link) = parse_link(url) else {
            return Ok(LinkTarget::External);
        };
        let client_id = self.ready_client(id)?;
        let me = self.me_id(client_id).await;
        Ok(match link {
            ChatLink::Invite(link) => {
                match functions::check_chat_invite_link(link.clone(), client_id).await {
                    Ok(enums::ChatInviteLinkInfo::ChatInviteLinkInfo(info)) => {
                        let chat = if info.chat_id == 0 {
                            None
                        } else {
                            match functions::get_chat(info.chat_id, client_id).await {
                                Ok(enums::Chat::Chat(chat)) => Some(chat),
                                Err(_) => None,
                            }
                        };
                        let member = match &chat {
                            Some(chat) => membership_of(chat, client_id).await.member,
                            None => false,
                        };
                        let mut invite = invite_info(link, info, member);
                        // A chat A can see already (a public one) may come
                        // without its count: the supergroup has it.
                        if invite.members == 0 {
                            if let Some(enums::ChatType::Supergroup(supergroup)) =
                                chat.as_ref().map(|chat| &chat.r#type)
                            {
                                if let Ok(enums::Supergroup::Supergroup(found)) =
                                    functions::get_supergroup(supergroup.supergroup_id, client_id)
                                        .await
                                {
                                    invite.members = found.member_count.max(0);
                                }
                                // 0 there is "not known": the full info asks.
                                if invite.members == 0 {
                                    if let Ok(enums::SupergroupFullInfo::SupergroupFullInfo(full)) =
                                        functions::get_supergroup_full_info(
                                            supergroup.supergroup_id,
                                            client_id,
                                        )
                                        .await
                                    {
                                        invite.members = full.member_count.max(0);
                                    }
                                }
                            }
                        }
                        LinkTarget::Invite {
                            invite,
                            chat: chat.map(|chat| row(&self.shared, client_id, id, chat, me)),
                        }
                    }
                    Err(error) => LinkTarget::Notice {
                        reason: join_error(&error.message),
                    },
                }
            }
            ChatLink::Public(name) => {
                match functions::search_public_chat(name.clone(), client_id).await {
                    Ok(enums::Chat::Chat(chat)) => LinkTarget::Chat {
                        membership: membership_of(&chat, client_id).await,
                        chat: row(&self.shared, client_id, id, chat, me),
                    },
                    Err(error) => LinkTarget::Notice {
                        reason: name_error(&name, &error.message),
                    },
                }
            }
            ChatLink::Bot(name, start) => {
                match functions::search_public_chat(name.clone(), client_id).await {
                    Ok(enums::Chat::Chat(chat)) => {
                        let bot = crate::bots::bot_of(&chat, client_id).await.is_some();
                        let membership = membership_of(&chat, client_id).await;
                        let chat = row(&self.shared, client_id, id, chat, me);
                        if bot {
                            LinkTarget::Bot { chat, start }
                        } else {
                            LinkTarget::Chat { chat, membership }
                        }
                    }
                    Err(error) => LinkTarget::Notice {
                        reason: name_error(&name, &error.message),
                    },
                }
            }
            ChatLink::Post(url) => match functions::get_message_link_info(url, client_id).await {
                Ok(enums::MessageLinkInfo::MessageLinkInfo(info)) if info.chat_id != 0 => {
                    match functions::get_chat(info.chat_id, client_id).await {
                        Ok(enums::Chat::Chat(chat)) => {
                            let membership = membership_of(&chat, client_id).await;
                            let chat = row(&self.shared, client_id, id, chat, me);
                            match info.message {
                                Some(message) => LinkTarget::Message {
                                    chat,
                                    membership,
                                    message_id: message.id.to_string(),
                                },
                                // The post is gone: the chat at its newest.
                                None => LinkTarget::Chat { chat, membership },
                            }
                        }
                        Err(_) => LinkTarget::Notice {
                            reason: MESSAGE_UNAVAILABLE.to_owned(),
                        },
                    }
                }
                _ => LinkTarget::Notice {
                    reason: MESSAGE_UNAVAILABLE.to_owned(),
                },
            },
        })
    }

    /// Joins a public group or channel (`joinChat`).
    pub async fn join_chat(&self, id: &str, chat_id: &str) -> Result<Joined, String> {
        let client_id = self.ready_client(id)?;
        let td_chat_id = chat_tdlib_id(id, chat_id)?;
        let result = functions::join_chat(td_chat_id, client_id).await;
        self.joined(id, client_id, result, Some(td_chat_id)).await
    }

    /// Joins the chat an invite link leads to (`joinChatByInviteLink`), or
    /// asks to, when the link only sends a request.
    pub async fn join_by_invite(&self, id: &str, link: &str) -> Result<Joined, String> {
        let Some(ChatLink::Invite(link)) = parse_link(link) else {
            return Err(BROKEN_INVITE.to_owned());
        };
        let client_id = self.ready_client(id)?;
        let result = functions::join_chat_by_invite_link(link, client_id).await;
        self.joined(id, client_id, result, None).await
    }

    async fn joined(
        &self,
        id: &str,
        client_id: i32,
        result: Result<enums::ChatJoinResult, types::Error>,
        chat: Option<i64>,
    ) -> Result<Joined, String> {
        let td_chat_id = match result {
            Ok(enums::ChatJoinResult::Success(success)) => success.chat_id,
            Ok(enums::ChatJoinResult::RequestSent) => return Ok(Joined::Requested),
            Ok(enums::ChatJoinResult::GuardBotApprovalRequired(_)) => {
                return Err(GUARD_BOT.to_owned())
            }
            Ok(enums::ChatJoinResult::Declined) => return Err(DECLINED.to_owned()),
            Err(error) if error.message == "INVITE_REQUEST_SENT" => return Ok(Joined::Requested),
            Err(error) => match chat {
                // Joined already (on another device, say).
                Some(chat) if error.message == "USER_ALREADY_PARTICIPANT" => chat,
                _ => return Err(join_error(&error.message)),
            },
        };
        let me = self.me_id(client_id).await;
        let enums::Chat::Chat(chat) = functions::get_chat(td_chat_id, client_id)
            .await
            .map_err(public_error)?;
        Ok(Joined::Joined {
            chat: Box::new(row(&self.shared, client_id, id, chat, me)),
        })
    }

    /// An invite link to a group or channel the account may invite to: the
    /// chat's primary link, else a new one (`createChatInviteLink`).
    pub async fn invite_link(&self, id: &str, chat_id: &str) -> Result<String, String> {
        let client_id = self.ready_client(id)?;
        let td_chat_id = chat_tdlib_id(id, chat_id)?;
        let enums::Chat::Chat(chat) = functions::get_chat(td_chat_id, client_id)
            .await
            .map_err(public_error)?;
        let primary = match &chat.r#type {
            ChatType::Supergroup(supergroup) => {
                match functions::get_supergroup_full_info(supergroup.supergroup_id, client_id).await
                {
                    Ok(enums::SupergroupFullInfo::SupergroupFullInfo(full)) => full.invite_link,
                    Err(_) => None,
                }
            }
            ChatType::BasicGroup(group) => {
                match functions::get_basic_group_full_info(group.basic_group_id, client_id).await {
                    Ok(enums::BasicGroupFullInfo::BasicGroupFullInfo(full)) => full.invite_link,
                    Err(_) => None,
                }
            }
            ChatType::Private(_) | ChatType::Secret(_) => {
                return Err("a private chat has no invite link".to_owned())
            }
        };
        if let Some(link) = primary.filter(|link| !link.is_revoked) {
            return Ok(link.invite_link);
        }
        let enums::ChatInviteLink::ChatInviteLink(link) =
            functions::create_chat_invite_link(td_chat_id, String::new(), 0, 0, false, client_id)
                .await
                .map_err(public_error)?;
        Ok(link.invite_link)
    }

    /// Makes a channel or supergroup the account owns public under `name`
    /// (`setSupergroupUsername`); answers its link.
    pub async fn set_public_name(
        &self,
        id: &str,
        chat_id: &str,
        name: &str,
    ) -> Result<String, String> {
        let client_id = self.ready_client(id)?;
        let td_chat_id = chat_tdlib_id(id, chat_id)?;
        let enums::Chat::Chat(chat) = functions::get_chat(td_chat_id, client_id)
            .await
            .map_err(public_error)?;
        let ChatType::Supergroup(supergroup) = &chat.r#type else {
            return Err("only a channel or a supergroup can be public".to_owned());
        };
        functions::set_supergroup_username(supergroup.supergroup_id, name.to_owned(), client_id)
            .await
            .map_err(|error| format!("{} ({})", public_error(error.clone()), error.message))?;
        Ok(format!("https://t.me/{name}"))
    }

    /// Creates a private channel (or supergroup) owned by the account.
    pub async fn create_chat(
        &self,
        id: &str,
        title: &str,
        description: &str,
        channel: bool,
    ) -> Result<ChatPreview, String> {
        let client_id = self.ready_client(id)?;
        let me = self.me_id(client_id).await;
        let enums::Chat::Chat(chat) = functions::create_new_supergroup_chat(
            title.to_owned(),
            false,
            channel,
            description.to_owned(),
            None,
            0,
            false,
            client_id,
        )
        .await
        .map_err(public_error)?;
        Ok(row(&self.shared, client_id, id, chat, me))
    }
}

#[cfg(test)]
mod tests {
    use tdlib_rs::enums::ChatMemberStatus;
    use tdlib_rs::types;

    use super::{
        invite_info, join_error, name_error, parse_link, supergroup_membership, ChatLink,
        LinkTarget, Membership, BROKEN_INVITE,
    };
    use crate::ChatKind;

    fn invite(hash: &str) -> Option<ChatLink> {
        Some(ChatLink::Invite(format!("https://t.me/+{hash}")))
    }

    #[test]
    fn invite_links_in_every_form_become_one() {
        for url in [
            "https://t.me/+AbCd_12-xYz",
            "http://t.me/+AbCd_12-xYz",
            "t.me/+AbCd_12-xYz",
            "https://www.t.me/+AbCd_12-xYz/",
            "https://T.ME/%2BAbCd_12-xYz",
            "https://t.me/joinchat/AbCd_12-xYz",
            "https://telegram.me/joinchat/AbCd_12-xYz",
            "https://telegram.dog/+AbCd_12-xYz?utm=1",
            "tg://join?invite=AbCd_12-xYz",
            "tg:join?invite=AbCd_12-xYz",
            "  TG://JOIN?invite=AbCd_12-xYz  ",
        ] {
            assert_eq!(parse_link(url), invite("AbCd_12-xYz"), "{url}");
        }
    }

    #[test]
    fn a_phone_number_link_or_a_bad_hash_is_no_invite() {
        assert_eq!(parse_link("https://t.me/+15551234567"), None);
        assert_eq!(parse_link("https://t.me/+"), None);
        assert_eq!(parse_link("https://t.me/joinchat/"), None);
        assert_eq!(parse_link("https://t.me/+ab%20cd"), None);
        assert_eq!(parse_link("tg://join?invite="), None);
    }

    #[test]
    fn a_username_opens_its_public_chat() {
        let public = |name: &str| Some(ChatLink::Public(name.to_owned()));
        assert_eq!(parse_link("https://t.me/telegram"), public("telegram"));
        assert_eq!(parse_link("t.me/durov/"), public("durov"));
        assert_eq!(
            parse_link("https://t.me/TelegramTips?start=not%20a%20word"),
            public("TelegramTips")
        );
        assert_eq!(parse_link("https://t.me/s/telegram"), public("telegram"));
        assert_eq!(
            parse_link("tg://resolve?domain=telegram"),
            public("telegram")
        );
        assert_eq!(
            parse_link("https://telegram.me/some_bot#top"),
            public("some_bot")
        );
    }

    #[test]
    fn a_link_that_starts_a_bot_keeps_its_word() {
        let bot = Some(ChatLink::Bot("some_bot".into(), "ref_1-a".into()));
        for url in [
            "https://t.me/some_bot?start=ref_1-a",
            "tg://resolve?domain=some_bot&start=ref_1-a",
        ] {
            assert_eq!(parse_link(url), bot, "{url}");
        }
    }

    #[test]
    fn a_post_link_keeps_its_chat_and_message() {
        let post = |url: &str| Some(ChatLink::Post(url.to_owned()));
        assert_eq!(
            parse_link("https://t.me/telegram/123"),
            post("https://t.me/telegram/123")
        );
        assert_eq!(
            parse_link("http://www.telegram.me/durov/42?comment=7"),
            post("https://t.me/durov/42?comment=7")
        );
        assert_eq!(
            parse_link("https://t.me/forum_chat/5/678"),
            post("https://t.me/forum_chat/5/678")
        );
        assert_eq!(
            parse_link("https://t.me/c/1234567/89"),
            post("https://t.me/c/1234567/89")
        );
        assert_eq!(
            parse_link("tg://resolve?domain=telegram&post=9"),
            post("https://t.me/telegram/9")
        );
        assert_eq!(
            parse_link("tg://privatepost?channel=1234567&post=89"),
            post("https://t.me/c/1234567/89")
        );
    }

    #[test]
    fn other_links_open_outside() {
        for url in [
            "https://example.com/+AbCd",
            "https://t.me.example.com/telegram",
            "https://nott.me/telegram",
            "https://t.me/",
            "https://t.me/addstickers/HotCherry",
            "https://t.me/share/url?url=x",
            "https://t.me/proxy?server=x",
            "https://t.me/abc",
            "https://t.me/1telegram",
            "https://t.me/tele-gram",
            "https://t.me/telegram/news",
            "https://t.me/c/abc/1",
            "mailto:someone@t.me",
            "tg://settings",
            "tg://resolve?domain=x",
            "",
        ] {
            assert_eq!(parse_link(url), None, "{url}");
        }
    }

    #[test]
    fn a_public_chat_not_joined_may_be_joined_unless_banned() {
        let open = supergroup_membership(&ChatMemberStatus::Left, true, false, false);
        assert_eq!(
            open,
            Membership {
                member: false,
                can_join: true,
                request: false,
                join_to_send: true
            }
        );
        let banned = supergroup_membership(
            &ChatMemberStatus::Banned(types::ChatMemberStatusBanned {
                banned_until_date: 0,
            }),
            false,
            true,
            false,
        );
        assert!(!banned.member && !banned.can_join);
        let member = supergroup_membership(
            &ChatMemberStatus::Member(Default::default()),
            false,
            true,
            true,
        );
        assert!(member.member && !member.can_join && !member.request);
        // A group whose admins approve who joins.
        let asks = supergroup_membership(&ChatMemberStatus::Left, false, true, true);
        assert!(asks.can_join && asks.request);
        // A discussion group anyone may comment in.
        let comments = supergroup_membership(&ChatMemberStatus::Left, false, false, false);
        assert!(!comments.join_to_send);
        assert_eq!(
            serde_json::to_value(open).expect("json"),
            serde_json::json!({"member": false, "canJoin": true, "request": false, "joinToSend": true})
        );
    }

    #[test]
    fn telegram_errors_read_as_telegram_says_them() {
        assert_eq!(join_error("INVITE_HASH_INVALID"), BROKEN_INVITE);
        assert_eq!(join_error("Wrong invite link"), BROKEN_INVITE);
        assert_eq!(
            join_error("INVITE_HASH_EXPIRED"),
            "This invite link has expired."
        );
        assert_eq!(join_error("USERS_TOO_MUCH"), "This group is full.");
        assert_eq!(
            join_error("Too Many Requests: retry after 30"),
            "Too many attempts. Try again later."
        );
        assert_eq!(join_error("CHAT_WRITE_FORBIDDEN"), "CHAT_WRITE_FORBIDDEN");
        assert_eq!(join_error("something odd"), "REQUEST_FAILED");
    }

    #[test]
    fn a_wait_is_not_a_wrong_username() {
        let none = "Username @someone not found.";
        assert_eq!(name_error("someone", "USERNAME_NOT_OCCUPIED"), none);
        assert_eq!(name_error("someone", "USERNAME_INVALID"), none);
        assert_eq!(
            name_error("someone", "Too Many Requests: retry after 30"),
            "Too many attempts. Try again later."
        );
        assert_eq!(name_error("someone", "Request aborted"), "REQUEST_FAILED");
    }

    #[test]
    fn an_invite_preview_says_what_the_chat_is() {
        let info: types::ChatInviteLinkInfo = serde_json::from_value(serde_json::json!({
            "@type": "chatInviteLinkInfo", "chat_id": 0, "accessible_for": 0,
            "type": {"@type": "inviteLinkChatTypeChannel"}, "title": "News",
            "photo": null, "accent_color_id": 0, "description": "Daily",
            "member_count": 12, "member_user_ids": [], "subscription_info": null,
            "creates_join_request": true, "is_public": false, "verification_status": null
        }))
        .expect("TDLib invite info");
        let preview = invite_info("https://t.me/+abc".into(), info, false);
        assert_eq!(preview.kind, ChatKind::Channel);
        assert_eq!((preview.members, preview.request), (12, true));
        let target = LinkTarget::Invite {
            invite: preview,
            chat: None,
        };
        assert_eq!(
            serde_json::to_value(&target).expect("json"),
            serde_json::json!({"_tag": "Invite", "invite": {"link": "https://t.me/+abc",
                "title": "News", "kind": "Channel", "description": "Daily", "members": 12,
                "request": true, "member": false}})
        );
        assert_eq!(
            serde_json::to_value(LinkTarget::External).expect("json"),
            serde_json::json!({"_tag": "External"})
        );
    }
}
