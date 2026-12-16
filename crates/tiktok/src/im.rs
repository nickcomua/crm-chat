//! TikTok's direct messages over the web IM protocol: protobuf requests to
//! `im-api`, as tiktok.com/messages sends them. The push socket is in
//! `push`. Protocol notes: `docs/plans/tiktok-dm.md`.

use crate::error::{Error, Result};
use crate::proto as pb;
use crate::session::{Domains, Me};
use crate::web::{Request, Web};
use md5::{Digest, Md5};
use prost::Message as _;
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
const PROTOBUF: &str = "application/x-protobuf";

/// `message_type` of text (and replies, which are text with a reference).
pub const TYPE_TEXT: i32 = 7;
/// `message_type` of a photo (`MsgTypeTemplatePictureCard`).
pub const TYPE_PICTURE: i32 = 1802;
/// `aweType` of a reply in a text message's JSON content.
const AWE_REPLY: i64 = 703;

/// One direct chat.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Conversation {
    pub id: String,
    pub short_id: i64,
    pub kind: i32,
    pub ticket: String,
    pub inbox_type: i32,
    pub participants: Vec<i64>,
    /// Conversation index this account has read up to.
    pub read_index: i64,
}

/// A photo's encrypted file on TikTok's CDN.
#[derive(Debug, Clone, PartialEq, Eq)]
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
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReplyTo {
    pub server_id: i64,
    pub root_id: Option<i64>,
    pub root_index: Option<i64>,
}

/// One message as TikTok stores it.
#[derive(Debug, Clone, PartialEq)]
pub struct Message {
    pub server_id: i64,
    pub conversation_id: String,
    pub conversation_short_id: i64,
    /// Position in the conversation; read marks compare against this.
    pub index: i64,
    pub sender: i64,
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
            .then(|| json.as_ref().and_then(|j| j.get("text")).and_then(|t| t.as_str()).map(str::to_owned))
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
                let name = key.strip_prefix("e:")?;
                Some((name.to_owned(), list.items.iter().filter_map(|i| i.uid).collect()))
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
                    width: image.resolution.as_ref().and_then(|r| r.width).map(i64::from),
                    height: image.resolution.as_ref().and_then(|r| r.height).map(i64::from),
                }
            });
        Message {
            server_id: body.server_message_id.unwrap_or_default(),
            conversation_id: body.conversation_id.clone().unwrap_or_default(),
            conversation_short_id: body.conversation_short_id.unwrap_or_default(),
            index: body.index_in_conversation.unwrap_or_default(),
            sender: body.sender.unwrap_or_default(),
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
        Conversation {
            id: info.conversation_id.clone().unwrap_or_default(),
            short_id: info.conversation_short_id.unwrap_or_default(),
            kind: info.conversation_type.unwrap_or(1),
            ticket: info.ticket.clone().unwrap_or_default(),
            inbox_type: info.inbox_type.unwrap_or_default(),
            participants,
            read_index: info.conversation_setting_info.as_ref().and_then(|s| s.read_index).unwrap_or_default(),
        }
    }

    /// The other person in a one-to-one chat (ids are `0:1:<a>:<b>`).
    pub fn peer(&self, me: i64) -> Option<i64> {
        let ids: Vec<i64> = self.id.split(':').skip(2).filter_map(|p| p.parse().ok()).collect();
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
    sequence: AtomicI64,
}

pub(crate) fn md5_hex(data: &[u8]) -> String {
    Md5::digest(data).iter().map(|b| format!("{b:02x}")).collect()
}

impl Im {
    pub fn new(web: Arc<Web>, me: Me, domains: Domains) -> Self {
        let start = (std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_millis()
            % 100_000) as i64;
        Im { web, me, domains, sequence: AtomicI64::new(start * 10) }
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
        let mut h = BTreeMap::new();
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
    async fn call(&self, cmd: i32, path: &str, body: pb::RequestBody, whale_query: bool) -> Result<pb::ResponseBody> {
        let request = self.envelope(cmd, body);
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
            return Err(Error::Verification(format!("{path}: TikTok asks for an identity check")));
        }
        if response.status == 401 || response.status == 403 {
            return Err(Error::LoggedOut);
        }
        if response.status != 200 {
            return Err(Error::Protocol(format!("{path} answered HTTP {}", response.status)));
        }
        let answer = pb::Response::decode(response.body.as_slice())?;
        let code = answer.status_code.unwrap_or_default();
        if code != 0 {
            let message = answer.error_desc.unwrap_or_default();
            if [1, 100, 200_005].contains(&code) {
                return Err(Error::LoggedOut);
            }
            return Err(Error::Refused { code: i64::from(code), message });
        }
        Ok(answer.body.unwrap_or_default())
    }

    /// The inbox's first page: each chat and its latest messages.
    pub async fn inbox(&self, cursor: i64) -> Result<Inbox> {
        let body = pb::RequestBody {
            messages_per_user_init_v2_body: Some(pb::MessagesPerUserInitV2RequestBody {
                cursor: Some(cursor),
                ..Default::default()
            }),
            ..Default::default()
        };
        let answer = self.call(203, "v2/message/get_by_user_init", body, false).await?;
        let init = answer
            .messages_per_user_init_v2_body
            .ok_or_else(|| Error::Protocol("inbox: no body".into()))?;
        let mut messages: Vec<Message> = init.messages.iter().map(Message::from_body).collect();
        for raw in &init.messages_pb {
            messages.push(Message::from_body(&pb::MessageBody::decode(raw.as_slice())?));
        }
        Ok(Inbox {
            conversations: init.conversations.iter().map(Conversation::from_info).collect(),
            messages,
            next_cursor: init.next_cursor.unwrap_or_default(),
            has_more: init.has_more.unwrap_or_default(),
        })
    }

    /// One chat's history, older than `anchor` (0: from the newest).
    pub async fn history(&self, conversation: &Conversation, anchor: i64, limit: i32) -> Result<History> {
        // MessageDirection.OLDER.
        let direction = 1;
        let body = pb::RequestBody {
            messages_in_conversation_body: Some(pb::MessagesInConversationRequestBody {
                conversation_id: Some(conversation.id.clone()),
                conversation_type: Some(conversation.kind),
                conversation_short_id: Some(conversation.short_id),
                direction: Some(direction),
                anchor_index: Some(if anchor == 0 { i64::MAX } else { anchor }),
                limit: Some(limit),
                ..Default::default()
            }),
            ..Default::default()
        };
        let answer = self.call(301, "v1/message/get_by_conversation", body, false).await?;
        let page = answer
            .messages_in_conversation_body
            .ok_or_else(|| Error::Protocol("history: no body".into()))?;
        let mut messages: Vec<Message> = page.messages.iter().map(Message::from_body).collect();
        for raw in &page.messages_pb {
            messages.push(Message::from_body(&pb::MessageBody::decode(raw.as_slice())?));
        }
        Ok(History { messages, next_cursor: page.next_cursor.unwrap_or_default(), has_more: page.has_more.unwrap_or_default() })
    }
}
