//! TikTok's direct messages over the web IM protocol: protobuf requests to
//! `im-api`, as tiktok.com/messages sends them. The push socket is in
//! `push`. Protocol notes: `docs/plans/tiktok-dm.md`.

use crate::error::{Error, Result};
use crate::guard::Guard;
use crate::proto as pb;
use crate::session::{Domains, Me};
use crate::web::{Request, Web};
use md5::{Digest, Md5};
use prost::Message as _;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::Arc;

/// The IM SDK version tiktok.com runs (`im-web-sdk`, December 2026).
pub const SDK_VERSION: &str = "1.8.5";
const BUILD_NUMBER: &str = "feffaa1:master";
/// `Refer.PC`.
const REFER_PC: i32 = 3;
/// `AuthType.SESSION_AUTH`: the `sessionid` cookie authenticates.
const AUTH_SESSION: i32 = 1;
/// The page that sends the requests.
const REFERER: &str = "https://www.tiktok.com/messages";
/// The command that sends a message.
const SEND: i32 = 100;
const PROTOBUF: &str = "application/x-protobuf";

/// The inbox of direct chats, and that of groups.
pub const INBOX_MAIN: i32 = 0;
pub const INBOX_GROUPS: i32 = 1;
/// `conversation_type` of a group chat.
pub const CONVERSATION_GROUP: i32 = 2;

/// `message_type` of text (and replies, which are text with a reference).
pub const TYPE_TEXT: i32 = 7;
/// `message_type` of a photo (`MsgTypeTemplatePictureCard`).
pub const TYPE_PICTURE: i32 = 1802;
/// The `ext` key of a message's client id.
const CLIENT_ID: &str = "s:client_message_id";
/// `aweType` of a reply in a text message's JSON content.
const AWE_REPLY: i64 = 703;

/// One direct chat.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Conversation {
    pub id: String,
    pub short_id: i64,
    pub kind: i32,
    pub ticket: String,
    pub inbox_type: i32,
    pub participants: Vec<i64>,
    /// Conversation index this account has read up to.
    pub read_index: i64,
    /// A group's name; "" for a direct chat.
    pub name: String,
    /// Messages this account has not read.
    pub unread: i64,
    pub muted: bool,
    /// Pinned to the top of the chat list.
    pub pinned: bool,
}

/// A photo's encrypted file on TikTok's CDN.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Photo {
    pub urls: Vec<String>,
    pub thumbnail_urls: Vec<String>,
    /// Hex AES-256 key; empty when the file is not encrypted.
    pub decrypt_key: String,
    pub thumbnail_key: String,
    pub width: Option<i64>,
    pub height: Option<i64>,
}

/// The message a reply quotes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReplyTo {
    pub server_id: i64,
    pub root_id: Option<i64>,
    pub root_index: Option<i64>,
}

/// One message as TikTok stores it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Message {
    pub server_id: i64,
    pub conversation_id: String,
    pub conversation_short_id: i64,
    /// Position in the conversation; read marks compare against this.
    pub index: i64,
    pub sender: i64,
    /// The sender's `secUid`; replies quote it.
    pub sec_sender: String,
    /// The id the sending client gave the message; reactions name it.
    pub client_id: String,
    pub created: i64,
    pub kind: i32,
    /// Raw `content` (JSON for most types).
    pub content: String,
    /// The text of a text message.
    pub text: Option<String>,
    pub reply_to: Option<ReplyTo>,
    /// Reaction name (`e:` key without the prefix) → user ids.
    pub reactions: BTreeMap<String, Vec<i64>>,
    pub photo: Option<Photo>,
    /// `MessageStatus`: 0 available, 3 recalled, 4 deleted.
    pub status: i32,
}

impl Message {
    pub fn from_body(body: &pb::MessageBody) -> Message {
        let content = body.content.clone().unwrap_or_default();
        let kind = body.message_type.unwrap_or_default();
        let json: Option<serde_json::Value> = serde_json::from_str(&content).ok();
        let text = (kind == TYPE_TEXT)
            .then(|| {
                json.as_ref()
                    .and_then(|j| j.get("text"))
                    .and_then(|t| t.as_str())
                    .map(str::to_owned)
            })
            .flatten();
        let reply_to = body.reference_info.as_ref().map(|r| ReplyTo {
            server_id: r.referenced_message_id,
            root_id: r.root_message_id,
            root_index: r.root_message_conv_index,
        });
        let reactions = body
            .property_list
            .iter()
            .filter_map(|(key, list)| {
                let name = key.strip_prefix(REACTION)?;
                Some((
                    name.to_owned(),
                    list.items.iter().filter_map(|i| i.uid).collect(),
                ))
            })
            .collect();
        let photo = body
            .content_pb
            .as_deref()
            .and_then(|bytes| pb::MessageContent::decode(bytes).ok())
            .and_then(|c| c.picture_card)
            .map(|card| {
                let image = card.image.or(card.image_mint).unwrap_or_default();
                let thumb = card.thumbnail.or(card.thumbnail_mint).unwrap_or_default();
                Photo {
                    urls: image.url_list,
                    thumbnail_urls: thumb.url_list,
                    decrypt_key: image.decrypt_key.unwrap_or_default(),
                    thumbnail_key: thumb.decrypt_key.unwrap_or_default(),
                    width: image
                        .resolution
                        .as_ref()
                        .and_then(|r| r.width)
                        .map(i64::from),
                    height: image
                        .resolution
                        .as_ref()
                        .and_then(|r| r.height)
                        .map(i64::from),
                }
            });
        Message {
            server_id: body.server_message_id.unwrap_or_default(),
            conversation_id: body.conversation_id.clone().unwrap_or_default(),
            conversation_short_id: body.conversation_short_id.unwrap_or_default(),
            index: body.index_in_conversation.unwrap_or_default(),
            sender: body.sender.unwrap_or_default(),
            sec_sender: body.sec_sender.clone().unwrap_or_default(),
            client_id: body.ext.get(CLIENT_ID).cloned().unwrap_or_default(),
            created: body.create_time.unwrap_or_default(),
            kind,
            content,
            text,
            reply_to,
            reactions,
            photo,
            status: body.status.unwrap_or_default(),
        }
    }
}

impl Conversation {
    fn from_info(info: &pb::ConversationInfoV2) -> Conversation {
        let participants = info
            .first_page_participants
            .as_ref()
            .map(|p| p.participants.iter().filter_map(|p| p.user_id).collect())
            .unwrap_or_default();
        let setting = info.conversation_setting_info.as_ref();
        let read_badge = setting
            .and_then(|s| s.read_badge_count_v2)
            .unwrap_or_default();
        Conversation {
            id: info.conversation_id.clone().unwrap_or_default(),
            short_id: info.conversation_short_id.unwrap_or_default(),
            kind: info.conversation_type.unwrap_or(1),
            ticket: info.ticket.clone().unwrap_or_default(),
            inbox_type: info.inbox_type.unwrap_or_default(),
            participants,
            read_index: setting.and_then(|s| s.read_index).unwrap_or_default(),
            name: info
                .conversation_core_info
                .as_ref()
                .and_then(|c| c.name.clone())
                .unwrap_or_default(),
            // As the page counts them.
            unread: i64::from(
                info.badge_count_v2
                    .unwrap_or_default()
                    .saturating_sub(read_badge)
                    .max(0),
            ),
            muted: setting.and_then(|s| s.mute) == Some(1),
            pinned: setting.and_then(|s| s.stick_on_top) == Some(1),
        }
    }

    /// The other person in a one-to-one chat (ids are `0:1:<a>:<b>`).
    pub fn peer(&self, me: i64) -> Option<i64> {
        let ids: Vec<i64> = self
            .id
            .split(':')
            .skip(2)
            .filter_map(|p| p.parse().ok())
            .collect();
        ids.into_iter().find(|id| *id != me)
    }
}

/// The inbox's first page: chats and their latest messages.
#[derive(Debug, Clone, Default)]
pub struct Inbox {
    pub conversations: Vec<Conversation>,
    pub messages: Vec<Message>,
    pub next_cursor: i64,
    pub has_more: bool,
}

/// A page of one chat's history, newest first.
#[derive(Debug, Clone, Default)]
pub struct History {
    pub messages: Vec<Message>,
    pub next_cursor: i64,
    pub has_more: bool,
}

/// The IM client of one account.
pub struct Im {
    web: Arc<Web>,
    me: Me,
    domains: Domains,
    guard: Option<Guard>,
    sequence: AtomicI64,
}

pub(crate) fn md5_hex(data: &[u8]) -> String {
    Md5::digest(data)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

impl Im {
    pub fn new(web: Arc<Web>, me: Me, domains: Domains) -> Self {
        let start = (std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis()
            % 100_000) as i64;
        Im {
            web,
            me,
            domains,
            guard: None,
            sequence: AtomicI64::new(start * 10),
        }
    }

    /// Signs sent messages with the login's key (`Session::guard`), as the page does.
    pub fn with_guard(mut self, guard: Option<Guard>) -> Self {
        self.guard = guard;
        self
    }

    pub fn web(&self) -> &Arc<Web> {
        &self.web
    }

    pub fn me(&self) -> &Me {
        &self.me
    }

    pub fn domains(&self) -> &Domains {
        &self.domains
    }

    pub fn my_id(&self) -> i64 {
        self.me.user_id.parse().unwrap_or_default()
    }

    /// The `Request.headers` the page puts on every request.
    pub(crate) fn request_headers(&self) -> BTreeMap<String, String> {
        let browser = self.web.browser();
        let ms_token = self.web.cookie("msToken").unwrap_or_default();
        // The page starts from its description of the browser, then sets its own.
        let mut h: BTreeMap<String, String> = browser
            .common_query(true)
            .into_iter()
            .map(|(k, v)| (k.to_owned(), v))
            .collect();
        h.remove("from_page");
        h.insert("data_collection_enabled".into(), "true".into());
        h.insert("from_appID".into(), "1988".into());
        h.insert("app_language".into(), browser.language.clone());
        h.insert("locale".into(), browser.language.clone());
        h.insert("app_name".into(), "tiktok_web".into());
        h.insert("channel".into(), "web".into());
        h.insert("user_agent".into(), browser.user_agent.clone());
        h.insert("Web-Sdk-Ms-Token".into(), ms_token);
        h.insert("referer".into(), REFERER.into());
        h
    }

    pub(crate) fn envelope(&self, cmd: i32, body: pb::RequestBody) -> pb::Request {
        pb::Request {
            cmd: Some(cmd),
            sequence_id: Some(self.sequence.fetch_add(1, Ordering::Relaxed)),
            sdk_version: Some(SDK_VERSION.into()),
            token: Some(String::new()),
            refer: Some(REFER_PC),
            inbox_type: Some(0),
            build_number: Some(BUILD_NUMBER.into()),
            body: Some(body),
            device_id: Some(self.web.browser().device_id),
            channel: Some("web".into()),
            device_platform: Some("web".into()),
            device_type: Some(String::new()),
            os_version: Some(String::new()),
            version_code: Some("1.0.0".into()),
            headers: self.request_headers(),
            auth_type: Some(AUTH_SESSION),
            ..Default::default()
        }
    }

    /// Posts one command and returns the answer's body, or TikTok's refusal.
    async fn call(
        &self,
        cmd: i32,
        path: &str,
        body: pb::RequestBody,
        whale_query: bool,
    ) -> Result<pb::ResponseBody> {
        self.call_in(INBOX_MAIN, cmd, path, body, whale_query).await
    }

    /// `call`, for a chat of another inbox.
    async fn call_in(
        &self,
        inbox_type: i32,
        cmd: i32,
        path: &str,
        body: pb::RequestBody,
        whale_query: bool,
    ) -> Result<pb::ResponseBody> {
        let mut request = self.envelope(cmd, body);
        request.inbox_type = Some(inbox_type);
        // The page signs only sends.
        if let (SEND, Some(guard)) = (cmd, &self.guard) {
            request.headers.extend(
                guard
                    .headers(&format!("/{path}"))?
                    .into_iter()
                    .map(|(k, v)| (k.to_owned(), v)),
            );
        }
        let url = format!("{}/{path}", self.domains.im_api.trim_end_matches('/'));
        let query = if whale_query {
            "aid=1988&version_code=1.0.0&app_name=tiktok_web&device_platform=web_pc".to_owned()
        } else {
            String::new()
        };
        let mut http = Request::post(&url, query, request.encode_to_vec(), PROTOBUF);
        http.accept = PROTOBUF;
        http.referer = Some("https://www.tiktok.com/");
        let response = self.web.send(http).await?;
        if response.header("x-tt-verify-idv-decision-conf").is_some() {
            return Err(Error::Verification(format!(
                "{path}: TikTok asks for an identity check"
            )));
        }
        if response.status == 401 || response.status == 403 {
            return Err(Error::LoggedOut);
        }
        if response.status != 200 {
            return Err(Error::Protocol(format!(
                "{path} answered HTTP {}",
                response.status
            )));
        }
        let answer = pb::Response::decode(response.body.as_slice())?;
        let code = answer.status_code.unwrap_or_default();
        if code != 0 {
            let message = answer.error_desc.unwrap_or_default();
            if [1, 100, 200_005].contains(&code) {
                return Err(Error::LoggedOut);
            }
            return Err(Error::Refused {
                code: i64::from(code),
                message,
            });
        }
        Ok(answer.body.unwrap_or_default())
    }

    /// The main inbox's first page: each chat and its latest messages.
    pub async fn inbox(&self, cursor: i64) -> Result<Inbox> {
        self.inbox_of(INBOX_MAIN, cursor).await
    }

    /// A page of one inbox ([`INBOX_MAIN`], [`INBOX_GROUPS`]).
    pub async fn inbox_of(&self, inbox_type: i32, cursor: i64) -> Result<Inbox> {
        let body = pb::RequestBody {
            messages_per_user_init_v2_body: Some(pb::MessagesPerUserInitV2RequestBody {
                cursor: Some(cursor),
                ..Default::default()
            }),
            ..Default::default()
        };
        let answer = self
            .call_in(inbox_type, 203, "v2/message/get_by_user_init", body, false)
            .await?;
        let init = answer
            .messages_per_user_init_v2_body
            .ok_or_else(|| Error::Protocol("inbox: no body".into()))?;
        let mut messages: Vec<Message> = init.messages.iter().map(Message::from_body).collect();
        for raw in &init.messages_pb {
            messages.push(Message::from_body(&pb::MessageBody::decode(
                raw.as_slice(),
            )?));
        }
        Ok(Inbox {
            conversations: init
                .conversations
                .iter()
                .map(Conversation::from_info)
                .collect(),
            messages,
            next_cursor: init.next_cursor.unwrap_or_default(),
            has_more: init.has_more.unwrap_or_default(),
        })
    }

    /// One chat's history, older than `anchor` (0: from the newest).
    pub async fn history(
        &self,
        conversation: &Conversation,
        anchor: i64,
        limit: i32,
    ) -> Result<History> {
        let body = pb::RequestBody {
            messages_in_conversation_body: Some(pb::MessagesInConversationRequestBody {
                conversation_id: Some(conversation.id.clone()),
                conversation_type: Some(conversation.kind),
                conversation_short_id: Some(conversation.short_id),
                // MessageDirection.OLDER.
                direction: Some(1),
                anchor_index: Some(if anchor == 0 { i64::MAX } else { anchor }),
                limit: Some(limit),
                ..Default::default()
            }),
            ..Default::default()
        };
        let answer = self
            .call_in(
                conversation.inbox_type,
                301,
                "v1/message/get_by_conversation",
                body,
                false,
            )
            .await?;
        let page = answer
            .messages_in_conversation_body
            .ok_or_else(|| Error::Protocol("history: no body".into()))?;
        let mut messages: Vec<Message> = page.messages.iter().map(Message::from_body).collect();
        for raw in &page.messages_pb {
            messages.push(Message::from_body(&pb::MessageBody::decode(
                raw.as_slice(),
            )?));
        }
        Ok(History {
            messages,
            next_cursor: page.next_cursor.unwrap_or_default(),
            has_more: page.has_more.unwrap_or_default(),
        })
    }
}

/// Reads one `SendMessageStatus`.
fn send_refusal(status: i32) -> Option<&'static str> {
    match status {
        0 => None,
        1 => Some("this account is not in the chat"),
        2 => Some("TikTok does not allow messages in this chat"),
        3 => Some("TikTok's filter refused the message"),
        4 => Some("TikTok's filter hides the message from the other person"),
        5 => Some("the other person has blocked this account"),
        _ => Some("unknown reason"),
    }
}

/// Every reaction key a message may carry starts with this.
const REACTION: &str = "e:";
/// The double-tap heart, kept apart from the one emoji reaction a person has.
const LOVE: &str = "love";

/// The fixed `mint-token` the page sends when it downloads DM photos.
const MINT_TOKEN: &str = "8a8a1162ec959995aa156772a5ce52b3";

/// A message TikTok accepted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sent {
    pub server_id: i64,
    pub client_id: String,
}

/// A random (version 4) UUID, as the page names its messages.
fn new_client_id() -> String {
    let mut b = [0u8; 16];
    getrandom::fill(&mut b).expect("the system random source failed");
    b[6] = b[6] & 0x0f | 0x40;
    b[8] = b[8] & 0x3f | 0x80;
    let hex: String = b.iter().map(|b| format!("{b:02x}")).collect();
    format!(
        "{}-{}-{}-{}-{}",
        &hex[..8],
        &hex[8..12],
        &hex[12..16],
        &hex[16..20],
        &hex[20..]
    )
}

impl Im {
    /// Sends a text, as a reply when `reply_to` is given.
    pub async fn send_text(
        &self,
        conversation: &Conversation,
        text: &str,
        reply_to: Option<&Message>,
    ) -> Result<Sent> {
        let client_id = new_client_id();
        let awe_type = if reply_to.is_some() { AWE_REPLY } else { 0 };
        let body = pb::SendMessageRequestBody {
            conversation_id: Some(conversation.id.clone()),
            conversation_type: Some(conversation.kind),
            conversation_short_id: Some(conversation.short_id),
            content: Some(serde_json::json!({ "aweType": awe_type, "text": text }).to_string()),
            message_type: Some(TYPE_TEXT),
            ticket: Some(conversation.ticket.clone()),
            client_message_id: Some(client_id.clone()),
            ref_msg_info: reply_to.map(reference),
            ..Default::default()
        };
        let answer = self
            .call(
                SEND,
                "v1/message/send",
                pb::RequestBody {
                    send_message_body: Some(body),
                    ..Default::default()
                },
                true,
            )
            .await?
            .send_message_body
            .ok_or_else(|| Error::Protocol("send: no body".into()))?;
        let status = answer.status.unwrap_or_default();
        if let Some(reason) = send_refusal(status) {
            let detail = answer
                .check_message
                .filter(|m| !m.is_empty())
                .map(|m| format!(": {m}"))
                .unwrap_or_default();
            return Err(Error::Refused {
                code: i64::from(status),
                message: format!("{reason}{detail}"),
            });
        }
        Ok(Sent {
            server_id: answer.server_message_id.unwrap_or_default(),
            client_id,
        })
    }

    /// Sets this account's one emoji reaction on a message, or clears it with
    /// `None`. The double-tap heart (`love`) is separate and stays, unless it
    /// is the one asked for.
    pub async fn react(
        &self,
        conversation: &Conversation,
        message: &Message,
        name: Option<&str>,
    ) -> Result<()> {
        let changes = reaction_changes(&message.reactions, self.my_id(), name);
        if changes.is_empty() {
            return Ok(());
        }
        let me = self.my_id().to_string();
        let contents = changes
            .into_iter()
            .map(|(name, add)| pb::ModifyPropertyContent {
                // OperationType: ADD_PROPERTY_ITEM 0, REMOVE_PROPERTY_ITEM 1.
                operation: Some(i32::from(!add)),
                key: Some(format!("{REACTION}{name}")),
                value: None,
                idempotent_id: Some(me.clone()),
            })
            .collect();
        let body = pb::ModifyMessagePropertyRequestBody {
            property_list: Some(pb::ModifyPropertyBody {
                conversation_id: Some(conversation.id.clone()),
                conversation_type: Some(conversation.kind),
                conversation_short_id: Some(conversation.short_id),
                server_message_id: Some(message.server_id),
                client_message_id: Some(message.client_id.clone()),
                modify_property_content: contents,
            }),
            ticket: Some(conversation.ticket.clone()),
        };
        let body = pb::RequestBody {
            modify_message_property_body: Some(body),
            ..Default::default()
        };
        let answer = self
            .call_in(
                conversation.inbox_type,
                705,
                "v1/message/set_property",
                body,
                false,
            )
            .await?
            .modify_message_property_body
            .ok_or_else(|| Error::Protocol("react: no body".into()))?;
        // 0 done, 1 was so already.
        match answer.status.unwrap_or_default() {
            0 | 1 => Ok(()),
            code => Err(Error::Refused {
                code: i64::from(code),
                message: "the reaction was not stored".into(),
            }),
        }
    }

    /// Tells TikTok (and the other person) the chat is read up to `index`.
    pub async fn mark_read(&self, conversation: &Conversation, index: i64) -> Result<()> {
        let body = pb::MarkConversationReadRequestBody {
            conversation_id: Some(conversation.id.clone()),
            conversation_short_id: Some(conversation.short_id),
            conversation_type: Some(conversation.kind),
            read_message_index: Some(index),
            conv_unread_count: Some(0),
            ..Default::default()
        };
        let body = pb::RequestBody {
            mark_conversation_read_body: Some(body),
            ..Default::default()
        };
        self.call_in(
            conversation.inbox_type,
            2002,
            "v3/conversation/mark_read",
            body,
            false,
        )
        .await
        .map(drop)
    }

    /// Deletes a message for this account only, as the page's Delete does.
    pub async fn delete(&self, conversation: &Conversation, server_id: i64) -> Result<()> {
        let body = pb::DeleteMessageRequestBody {
            conversation_id: Some(conversation.id.clone()),
            conversation_short_id: Some(conversation.short_id),
            conversation_type: Some(conversation.kind),
            message_id: Some(server_id),
        };
        let body = pb::RequestBody {
            delete_message_body: Some(body),
            ..Default::default()
        };
        self.call_in(
            conversation.inbox_type,
            701,
            "v1/message/delete",
            body,
            false,
        )
        .await
        .map(drop)
    }

    /// Makes a group chat named `name` of this account and `members` (user
    /// ids), as the page's "New group" does (`CreateConversationV2`, with
    /// an idempotent id so a retried request makes one group).
    pub async fn create_group(&self, name: &str, members: &[i64]) -> Result<Conversation> {
        let me = self.my_id();
        let mut participants = vec![me];
        participants.extend(members.iter().copied().filter(|m| *m != me));
        let body = pb::CreateConversationV2RequestBody {
            conversation_type: Some(CONVERSATION_GROUP),
            participants,
            persistent: Some(true),
            idempotent_id: Some(new_client_id()),
            name: Some(name.to_owned()),
            ..Default::default()
        };
        let body = pb::RequestBody {
            create_conversation_v2_body: Some(body),
            ..Default::default()
        };
        let answer = self
            .call(609, "v2/conversation/create", body, false)
            .await?;
        let made = answer
            .create_conversation_v2_body
            .ok_or_else(|| Error::Protocol("making a group answered no conversation".into()))?;
        if made.status.unwrap_or_default() != 0 || made.check_code.unwrap_or_default() != 0 {
            return Err(Error::Refused {
                code: made
                    .check_code
                    .unwrap_or_else(|| i64::from(made.status.unwrap_or_default())),
                message: made.check_message.unwrap_or_default(),
            });
        }
        let info = made
            .conversation
            .ok_or_else(|| Error::Protocol("making a group answered no conversation".into()))?;
        Ok(Conversation::from_info(&info))
    }

    /// Leaves a group chat.
    pub async fn leave(&self, conversation: &Conversation) -> Result<()> {
        let body = pb::ConversationLeaveRequestBody {
            conversation_id: Some(conversation.id.clone()),
            conversation_short_id: Some(conversation.short_id),
            conversation_type: Some(conversation.kind),
        };
        let body = pb::RequestBody {
            leave_conversation_body: Some(body),
            ..Default::default()
        };
        self.call_in(
            conversation.inbox_type,
            652,
            "v1/conversation/leave",
            body,
            false,
        )
        .await
        .map(drop)
    }

    /// Dissolves a group chat this account owns: it ends for everyone.
    pub async fn dissolve(&self, conversation: &Conversation) -> Result<()> {
        let body = pb::DissolveConversationRequestBody {
            conversation_id: Some(conversation.id.clone()),
            conversation_short_id: Some(conversation.short_id),
            conversation_type: Some(conversation.kind),
        };
        let body = pb::RequestBody {
            dissolve_conversation_body: Some(body),
            ..Default::default()
        };
        self.call_in(
            conversation.inbox_type,
            614,
            "v1/conversation/dissolve",
            body,
            false,
        )
        .await
        .map(drop)
    }

    /// Up to which index each person in the chat has read it, by user id.
    pub async fn read_positions(&self, conversation: &Conversation) -> Result<BTreeMap<i64, i64>> {
        let body = pb::GetConversationParticipantsReadIndexV3RequestBody {
            conversation_short_id: Some(conversation.short_id),
            conversation_type: Some(conversation.kind),
            conversation_id: Some(conversation.id.clone()),
        };
        let body = pb::RequestBody {
            participants_read_index_body: Some(body),
            ..Default::default()
        };
        let answer = self
            .call_in(
                conversation.inbox_type,
                2000,
                "v3/conversation/get_read_index",
                body,
                false,
            )
            .await?
            .participants_read_index_body
            .ok_or_else(|| Error::Protocol("read positions: no body".into()))?;
        Ok(answer
            .indexes
            .iter()
            .filter_map(|p| Some((p.user_id?, p.index?)))
            .collect())
    }

    /// Downloads a photo (or its thumbnail) and decrypts it.
    pub async fn download(&self, photo: &Photo, thumbnail: bool) -> Result<Vec<u8>> {
        let (urls, key) = if thumbnail {
            (&photo.thumbnail_urls, &photo.thumbnail_key)
        } else {
            (&photo.urls, &photo.decrypt_key)
        };
        let mut last = Error::NotFound("the photo has no address".into());
        for url in urls {
            let headers = vec![
                ("mint-token", MINT_TOKEN.to_owned()),
                ("X-User", md5_hex(self.me.user_id.as_bytes())),
            ];
            match self.web.fetch_bytes(url, headers).await {
                Ok(bytes) if key.is_empty() => return Ok(bytes),
                Ok(bytes) => return decrypt(key, bytes),
                Err(e) => last = e,
            }
        }
        Err(last)
    }
}

/// What a reply says about the message it quotes.
fn reference(message: &Message) -> pb::ReferencedMessageInfo {
    let hint = serde_json::json!({
        "content": message.content,
        "refmsg_content": serde_json::Value::from(message.content.as_str()).to_string(),
        "refmsg_sec_uid": message.sec_sender,
        "refmsg_type": message.kind,
        "refmsg_uid": message.sender.to_string(),
        "refmsg_sub_type": "",
        "refmsg_template_quote": "",
    });
    // A reply to a reply keeps the first message as its root.
    let root = message.reply_to.as_ref();
    pb::ReferencedMessageInfo {
        referenced_message_id: message.server_id,
        hint: hint.to_string(),
        root_message_id: Some(root.and_then(|r| r.root_id).unwrap_or(message.server_id)),
        root_message_conv_index: Some(root.and_then(|r| r.root_index).unwrap_or(message.index)),
    }
}

/// The reactions to add (`true`) and remove so that `wanted` is this
/// account's only emoji reaction.
fn reaction_changes(
    now: &BTreeMap<String, Vec<i64>>,
    me: i64,
    wanted: Option<&str>,
) -> Vec<(String, bool)> {
    let mine = |name: &str| now.get(name).is_some_and(|users| users.contains(&me));
    let mut changes: Vec<(String, bool)> = now
        .keys()
        .filter(|name| mine(name) && Some(name.as_str()) != wanted && name.as_str() != LOVE)
        .map(|name| (name.clone(), false))
        .collect();
    if let Some(name) = wanted.filter(|name| !mine(name)) {
        changes.push((name.to_owned(), true));
    }
    changes
}

/// Opens a DM photo: AES-256-GCM, the first 12 bytes are the nonce and the
/// tag is at the end.
fn decrypt(key: &str, mut file: Vec<u8>) -> Result<Vec<u8>> {
    use ring::aead;
    let bad = |what: &str| Error::Protocol(format!("photo: {what}"));
    let key: Vec<u8> = (0..key.len())
        .step_by(2)
        .map(|i| {
            key.get(i..i + 2)
                .and_then(|pair| u8::from_str_radix(pair, 16).ok())
        })
        .collect::<Option<_>>()
        .ok_or_else(|| bad("the key is not hex"))?;
    let key = aead::UnboundKey::new(&aead::AES_256_GCM, &key)
        .map_err(|_| bad("the key is not 256 bits"))?;
    if file.len() < aead::NONCE_LEN {
        return Err(bad("the file is too short"));
    }
    let mut sealed = file.split_off(aead::NONCE_LEN);
    let nonce = aead::Nonce::try_assume_unique_for_key(&file).map_err(|_| bad("bad nonce"))?;
    let len = aead::LessSafeKey::new(key)
        .open_in_place(nonce, aead::Aad::empty(), &mut sealed)
        .map_err(|_| bad("it does not decrypt with its key"))?
        .len();
    sealed.truncate(len);
    Ok(sealed)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn message(body: pb::MessageBody) -> Message {
        Message::from_body(&body)
    }

    #[test]
    fn reads_text_replies_and_reactions() {
        let items = pb::PropertyItemList {
            items: vec![pb::PropertyItem {
                uid: Some(2),
                ..Default::default()
            }],
        };
        let m = message(pb::MessageBody {
            message_type: Some(TYPE_TEXT),
            content: Some(r#"{"aweType":703,"text":"yes"}"#.into()),
            reference_info: Some(pb::ReferenceInfo {
                referenced_message_id: 5,
                ..Default::default()
            }),
            property_list: [
                ("e:wow".to_owned(), items.clone()),
                ("x:other".to_owned(), items),
            ]
            .into_iter()
            .collect(),
            ext: [("s:client_message_id".to_owned(), "c".to_owned())]
                .into_iter()
                .collect(),
            ..Default::default()
        });
        assert_eq!(m.text.as_deref(), Some("yes"));
        assert_eq!(m.client_id, "c");
        assert_eq!(m.reply_to.map(|r| r.server_id), Some(5));
        assert_eq!(
            m.reactions,
            [("wow".to_owned(), vec![2])].into_iter().collect()
        );
    }

    #[test]
    fn replies_keep_the_first_message_as_root() {
        let mut m = message(pb::MessageBody {
            server_message_id: Some(7),
            index_in_conversation: Some(70),
            ..Default::default()
        });
        let direct = reference(&m);
        assert_eq!(
            (direct.root_message_id, direct.root_message_conv_index),
            (Some(7), Some(70))
        );
        m.reply_to = Some(ReplyTo {
            server_id: 5,
            root_id: Some(5),
            root_index: Some(50),
        });
        let nested = reference(&m);
        assert_eq!(nested.referenced_message_id, 7);
        assert_eq!(
            (nested.root_message_id, nested.root_message_conv_index),
            (Some(5), Some(50))
        );
    }

    #[test]
    fn one_emoji_reaction_per_person() {
        let now: BTreeMap<String, Vec<i64>> = [
            ("wow".to_owned(), vec![1, 2]),
            ("cry".to_owned(), vec![2]),
            (LOVE.to_owned(), vec![1]),
        ]
        .into_iter()
        .collect();
        assert_eq!(
            reaction_changes(&now, 1, Some("cry")),
            [("wow".to_owned(), false), ("cry".to_owned(), true)]
        );
        assert_eq!(reaction_changes(&now, 1, Some("wow")), []);
        assert_eq!(reaction_changes(&now, 1, None), [("wow".to_owned(), false)]);
    }

    #[test]
    fn decrypts_photos() {
        use ring::aead;
        let key = [7u8; 32];
        let hex: String = key.iter().map(|b| format!("{b:02x}")).collect();
        let nonce = [9u8; aead::NONCE_LEN];
        let mut sealed = b"a photo".to_vec();
        aead::LessSafeKey::new(aead::UnboundKey::new(&aead::AES_256_GCM, &key).unwrap())
            .seal_in_place_append_tag(
                aead::Nonce::assume_unique_for_key(nonce),
                aead::Aad::empty(),
                &mut sealed,
            )
            .unwrap();
        let file = [nonce.to_vec(), sealed].concat();
        assert_eq!(decrypt(&hex, file.clone()).unwrap(), b"a photo");
        assert!(decrypt(&"00".repeat(32), file).is_err());
        assert!(decrypt("xyz", vec![0; 40]).is_err());
        assert!(decrypt(&hex, vec![0; 4]).is_err());
    }

    #[test]
    fn client_ids_are_uuids() {
        let id = new_client_id();
        assert_eq!((id.len(), &id[14..15]), (36, "4"));
        assert_ne!(id, new_client_id());
    }
}
