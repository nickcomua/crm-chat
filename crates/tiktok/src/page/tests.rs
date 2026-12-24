//! The page's commands against a stand-in for TikTok on this machine: the
//! real client, its real requests and answers, and no real person or host.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Mutex as StdMutex;

use prost::Message as _;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::sync::{mpsc, watch};

use super::live::Pace;
use super::state::{page_id, Step};
use super::*;
use crate::im::Message;
use crate::proto as pb;
use crate::push::Event;
use crate::session::{Domains, Me};

const CHAT: &str = "0:1:1:2";
const PAGE_CHAT: &str = "a:0:1:1:2";
const ME: i64 = 1;
const BO: i64 = 2;

/// How the stand-in answers a send.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Answer {
    Take,
    /// Takes it and gives no id.
    TakeUnnamed,
    IdentityCheck,
    SendingBan,
    /// Takes it, and the answer gets lost.
    Lose,
}

struct TikTok {
    address: String,
    messages: StdMutex<Vec<pb::MessageBody>>,
    answer: StdMutex<Answer>,
    /// The commands asked for, by number.
    asked: StdMutex<Vec<i32>>,
    deleted: StdMutex<Vec<i64>>,
    offline: AtomicBool,
    inbox_says_out: AtomicBool,
    page_says_out: AtomicBool,
    photos: AtomicUsize,
    /// While true, a photo's answer stays on its way.
    slow: watch::Sender<bool>,
    socket: StdMutex<Option<mpsc::UnboundedSender<Event>>>,
}

fn body(id: i64, sender: i64, text: &str) -> pb::MessageBody {
    pb::MessageBody {
        conversation_id: Some(CHAT.into()),
        conversation_short_id: Some(9),
        conversation_type: Some(1),
        server_message_id: Some(id),
        index_in_conversation: Some(id),
        message_type: Some(7),
        sender: Some(sender),
        content: Some(serde_json::json!({ "aweType": 0, "text": text }).to_string()),
        create_time: Some(id * 1000),
        ..Default::default()
    }
}

fn photo(id: i64, address: &str) -> pb::MessageBody {
    let image = pb::BaseImage {
        url_list: vec![format!("{address}/photo/{id}?signed=now")],
        ..Default::default()
    };
    let card = pb::PictureCard {
        image: Some(image),
        ..Default::default()
    };
    pb::MessageBody {
        message_type: Some(1802),
        content: None,
        content_pb: Some(
            pb::MessageContent {
                picture_card: Some(card),
                ..Default::default()
            }
            .encode_to_vec(),
        ),
        ..body(id, BO, "")
    }
}

impl TikTok {
    async fn start(messages: Vec<pb::MessageBody>) -> Arc<TikTok> {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let tiktok = Arc::new(TikTok {
            address: format!("http://{}", listener.local_addr().unwrap()),
            messages: StdMutex::new(messages),
            answer: StdMutex::new(Answer::Take),
            asked: StdMutex::default(),
            deleted: StdMutex::default(),
            offline: AtomicBool::new(false),
            inbox_says_out: AtomicBool::new(false),
            page_says_out: AtomicBool::new(false),
            photos: AtomicUsize::new(0),
            slow: watch::Sender::new(false),
            socket: StdMutex::new(None),
        });
        let serving = tiktok.clone();
        tokio::spawn(async move {
            while let Ok((stream, _)) = listener.accept().await {
                let tiktok = serving.clone();
                tokio::spawn(async move { tiktok.serve(stream).await });
            }
        });
        tiktok
    }

    async fn serve(&self, mut stream: tokio::net::TcpStream) -> Option<()> {
        let mut read = Vec::new();
        let head = loop {
            if let Some(at) = read.windows(4).position(|w| w == b"\r\n\r\n") {
                break at + 4;
            }
            if stream.read_buf(&mut read).await.ok()? == 0 {
                return None;
            }
        };
        let text = String::from_utf8_lossy(&read[..head]).to_ascii_lowercase();
        let path = text.split(' ').nth(1)?.to_owned();
        let length = text
            .lines()
            .find_map(|l| l.strip_prefix("content-length: ")?.parse::<usize>().ok())
            .unwrap_or(0);
        while read.len() < head + length {
            if stream.read_buf(&mut read).await.ok()? == 0 {
                return None;
            }
        }
        if self.offline.load(Ordering::Relaxed) {
            return None;
        }
        let (extra, answer) = self.reply(&path, &read[head..head + length])?;
        if path.starts_with("/photo/") {
            let mut slow = self.slow.subscribe();
            slow.wait_for(|slow| !slow).await.ok()?;
        }
        let head = format!(
            "HTTP/1.1 200 OK\r\ncontent-length: {}\r\nconnection: close\r\n{extra}\r\n",
            answer.len()
        );
        stream.write_all(head.as_bytes()).await.ok()?;
        stream.write_all(&answer).await.ok()
    }

    /// The answer's extra header lines and body; `None` drops the line.
    fn reply(&self, path: &str, request: &[u8]) -> Option<(&'static str, Vec<u8>)> {
        if path.starts_with("/tiktok/v1/im/user/profile/") {
            let avatars = serde_json::json!({
                "avatar_small": { "url_list": [format!("{}/avatar/small.jpeg", self.address)] },
                "avatar_larger": { "url_list": [format!("{}/avatar/large.jpeg?signed=now", self.address)] },
            });
            let bo = serde_json::json!({ "user_id": "2", "nick_name": "Bo", "unique_id": "bo", "avatars": avatars });
            let people =
                serde_json::json!({ "status_code": 0, "users": [{ "im_user_profile": bo }] });
            return Some(("", people.to_string().into_bytes()));
        }
        if path.starts_with("/avatar/") {
            return Some((
                "",
                path.split('?')
                    .next()
                    .unwrap_or_default()
                    .as_bytes()
                    .to_vec(),
            ));
        }
        if path.starts_with("/photo/") {
            self.photos.fetch_add(1, Ordering::Relaxed);
            return Some(("", path.as_bytes().to_vec()));
        }
        let request = pb::Request::decode(request).unwrap();
        let cmd = request.cmd.unwrap();
        self.asked.lock().unwrap().push(cmd);
        let asked = request.body.unwrap();
        let mut body = pb::ResponseBody::default();
        let mut status = 0;
        let known = self.messages.lock().unwrap().clone();
        match cmd {
            203 if self.inbox_says_out.load(Ordering::Relaxed) => status = 1,
            203 if request.inbox_type == Some(1) => {
                body.messages_per_user_init_v2_body = Some(Default::default());
            }
            203 => {
                body.messages_per_user_init_v2_body = Some(pb::MessagesPerUserInitV2ResponseBody {
                    messages: known,
                    conversations: vec![pb::ConversationInfoV2 {
                        conversation_id: Some(CHAT.into()),
                        conversation_short_id: Some(9),
                        conversation_type: Some(1),
                        ticket: Some("ticket".into()),
                        badge_count_v2: Some(1),
                        ..Default::default()
                    }],
                    ..Default::default()
                });
            }
            301 => {
                let anchor = asked
                    .messages_in_conversation_body
                    .unwrap()
                    .anchor_index
                    .unwrap();
                let mut page: Vec<_> = known
                    .into_iter()
                    .filter(|m| m.index_in_conversation.unwrap() < anchor)
                    .collect();
                page.sort_by_key(|m| std::cmp::Reverse(m.index_in_conversation));
                let more = page.len() > 2;
                page.truncate(2);
                body.messages_in_conversation_body = Some(pb::MessagesInConversationResponseBody {
                    next_cursor: page.last().and_then(|m| m.index_in_conversation),
                    has_more: Some(more),
                    messages: page,
                    ..Default::default()
                });
            }
            100 => {
                let sent = asked.send_message_body.unwrap();
                let answer = *self.answer.lock().unwrap();
                if answer == Answer::IdentityCheck {
                    return Some(("x-tt-verify-idv-decision-conf: {}\r\n", Vec::new()));
                }
                let mut reply = pb::SendMessageResponseBody::default();
                if answer == Answer::SendingBan {
                    reply.status = Some(3);
                    reply.check_message = Some(
                        r#"{"status_code":7195,"decision_detail":"ban","scene":"sending_ban","tips":"may be in violation"}"#
                            .into(),
                    );
                } else {
                    let mut messages = self.messages.lock().unwrap();
                    let id = messages
                        .iter()
                        .filter_map(|m| m.server_message_id)
                        .max()
                        .unwrap_or(0)
                        + 1;
                    let client_id = sent.client_message_id.unwrap();
                    messages.push(pb::MessageBody {
                        content: sent.content,
                        create_time: Some(state::now_ms()),
                        ext: [("s:client_message_id".to_owned(), client_id)]
                            .into_iter()
                            .collect(),
                        ..self::body(id, ME, "")
                    });
                    match answer {
                        Answer::Lose => return None,
                        Answer::TakeUnnamed => {}
                        _ => reply.server_message_id = Some(id),
                    }
                }
                body.send_message_body = Some(reply);
            }
            701 => self
                .deleted
                .lock()
                .unwrap()
                .push(asked.delete_message_body.unwrap().message_id.unwrap()),
            705 => body.modify_message_property_body = Some(Default::default()),
            2000 => {
                let bo = pb::ParticipantReadIndex {
                    user_id: Some(BO),
                    index: Some(2),
                    ..Default::default()
                };
                body.participants_read_index_body =
                    Some(pb::GetConversationParticipantsReadIndexV3ResponseBody {
                        indexes: vec![bo],
                    });
            }
            2002 => {}
            other => panic!("command {other}"),
        }
        let answer = pb::Response {
            cmd: Some(cmd),
            status_code: Some(status),
            body: Some(body),
            ..Default::default()
        };
        Some(("", answer.encode_to_vec()))
    }

    fn asked(&self, cmd: i32) -> usize {
        self.asked
            .lock()
            .unwrap()
            .iter()
            .filter(|asked| **asked == cmd)
            .count()
    }

    fn says(&self, answer: Answer) {
        *self.answer.lock().unwrap() = answer;
    }

    fn accounts(self: &Arc<Self>, root: &Path) -> Accounts {
        let pace = Pace {
            refresh: Duration::from_millis(40),
            pushed: Duration::from_millis(40),
            retry_first: Duration::from_millis(5),
            retry_last: Duration::from_millis(20),
            between_pages: Duration::from_millis(1),
        };
        let (greeter, listener) = (self.clone(), self.clone());
        Accounts::on(
            root,
            Site {
                people: self.address.clone(),
                greet: Box::new(move |im| {
                    let tiktok = greeter.clone();
                    Box::pin(async move {
                        if tiktok.offline.load(Ordering::Relaxed) {
                            Err(Error::WebSocket("offline".into()))
                        } else if tiktok.page_says_out.load(Ordering::Relaxed) {
                            Err(Error::LoggedOut)
                        } else {
                            Ok((im.me().clone(), im.domains().clone()))
                        }
                    })
                }),
                listen: Box::new(move |_| {
                    let (said, heard) = mpsc::unbounded_channel();
                    *listener.socket.lock().unwrap() = Some(said);
                    Box::pin(async move { Ok(heard) })
                }),
                pace,
            },
        )
    }

    /// An account `a` whose login is saved.
    fn saved(&self) -> Root {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let name = format!(
            "crm-chat-tiktok-page-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        );
        let root = Root(std::env::temp_dir().join(name));
        let session = Session {
            browser: Browser::new("UTC"),
            cookies: Jar::default(),
            me: Me {
                user_id: ME.to_string(),
                unique_id: "ann".into(),
                nickname: "Ann".into(),
                sec_uid: String::new(),
            },
            domains: Domains {
                im_api: self.address.clone(),
                im_frontier: "wss://127.0.0.1:1".into(),
            },
            cursors: Default::default(),
            guard: None,
        };
        session.save(&root.0.join("a")).unwrap();
        root
    }
}

struct Root(PathBuf);

impl Drop for Root {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// The events up to the first that `wanted` accepts, which has to come.
async fn until(
    accounts: &Accounts,
    wanted: impl Fn(&core::LiveEvent) -> bool,
) -> Vec<core::LiveEvent> {
    let mut seen = Vec::new();
    let found = tokio::time::timeout(Duration::from_secs(10), async {
        while !seen.iter().any(&wanted) {
            seen.extend(accounts.updates("a", false).await.unwrap());
        }
    });
    assert!(found.await.is_ok(), "it never came; seen: {seen:#?}");
    seen
}

fn is(state: core::Connection) -> impl Fn(&core::LiveEvent) -> bool {
    move |event| matches!(event, core::LiveEvent::Connection { state: now } if *now == state)
}

async fn ready(accounts: &Accounts) {
    assert_eq!(accounts.restore().await.unwrap().len(), 1);
    until(accounts, is(core::Connection::Ready)).await;
}

fn failure(events: &[core::LiveEvent], id: &str) -> (String, bool) {
    events
        .iter()
        .find_map(|event| match event {
            core::LiveEvent::SendFailed {
                old_id, message, ..
            } if old_id == id => match &message.sending {
                Some(core::Sending::Failed { error, retry }) => Some((error.clone(), *retry)),
                _ => None,
            },
            _ => None,
        })
        .expect("a failure")
}

fn failed(event: &core::LiveEvent) -> bool {
    matches!(event, core::LiveEvent::SendFailed { .. })
}

fn sent(event: &core::LiveEvent) -> bool {
    matches!(event, core::LiveEvent::Sent { .. })
}

async fn texts(accounts: &Accounts) -> Vec<String> {
    accounts
        .messages("a", PAGE_CHAT, None)
        .await
        .unwrap()
        .into_iter()
        .map(|m| m.text)
        .collect()
}

/// Long enough for several looks at the inbox.
async fn a_while() {
    tokio::time::sleep(Duration::from_millis(300)).await;
}

#[tokio::test]
async fn shows_chats_history_and_names() {
    let tiktok = TikTok::start(
        (1..=5)
            .map(|id| body(id, 1 + id % 2, &format!("m{id}")))
            .collect(),
    )
    .await;
    let root = tiktok.saved();
    let accounts = tiktok.accounts(&root.0);
    ready(&accounts).await;
    let account = accounts.load_account("a").await.unwrap();
    assert_eq!(
        (account.title.as_str(), account.network),
        ("Ann", core::Network::TikTok)
    );
    assert_eq!(
        (
            account.chats[0].id.as_str(),
            account.chats[0].title.as_str()
        ),
        (PAGE_CHAT, "Bo")
    );
    let row = &accounts.chat_previews("a").await.unwrap()[0];
    assert_eq!((row.text.as_str(), row.unread, row.date), ("m5", 1, 5));
    // Two at a time, oldest first, then the page before.
    let newest = accounts.messages("a", PAGE_CHAT, None).await.unwrap();
    assert_eq!(
        newest.iter().map(|m| m.id.as_str()).collect::<Vec<_>>(),
        ["t4", "t5"]
    );
    assert_eq!((newest[0].outgoing, newest[1].outgoing), (true, false));
    let older = accounts.messages("a", PAGE_CHAT, Some("t4")).await.unwrap();
    assert_eq!(
        older.iter().map(|m| m.text.as_str()).collect::<Vec<_>>(),
        ["m2", "m3"]
    );
    assert!(accounts
        .messages("a", PAGE_CHAT, Some("t1"))
        .await
        .unwrap()
        .is_empty());
    // Bo has read up to the second message, which is this account's.
    until(&accounts, |event| {
        matches!(event, core::LiveEvent::Preview { preview } if preview.read_outbox == "@2")
    })
    .await;
}

#[tokio::test]
async fn a_message_is_found_on_this_device() {
    use crm_chat_network::Search;
    let tiktok = TikTok::start(vec![
        body(1, BO, "Счёт за март"),
        body(2, 1, "оплатил счёт"),
        body(3, BO, "спасибо"),
    ])
    .await;
    let root = tiktok.saved();
    let accounts = tiktok.accounts(&root.0);
    ready(&accounts).await;
    accounts.messages("a", PAGE_CHAT, None).await.unwrap();
    accounts.messages("a", PAGE_CHAT, Some("t2")).await.unwrap();
    let search: &dyn Search = &accounts;
    let found = search.search_messages("a", "СЧЁТ").await.unwrap();
    assert_eq!(
        found
            .iter()
            .map(|found| (found.chat_id.as_str(), found.message.id.as_str()))
            .collect::<Vec<_>>(),
        [(PAGE_CHAT, "t2"), (PAGE_CHAT, "t1")]
    );
    let from = |sender: &'static str| search.search_chat_from("a", PAGE_CHAT, "", Some(sender));
    assert_eq!(from("me").await.unwrap().len(), 1);
    assert_eq!(from(format!("user:{BO}").leak()).await.unwrap().len(), 2);
    assert!(search.search_messages("a", " ").await.unwrap().is_empty());
    assert_eq!(
        search.chat_members("a", PAGE_CHAT, "bo").await.unwrap()[0].name,
        "Bo"
    );
    assert_eq!(search.search_chats("a", "bo").await.unwrap().len(), 1);
}

#[tokio::test]
async fn a_sent_message_becomes_tiktoks() {
    let tiktok = TikTok::start(vec![body(1, BO, "hi")]).await;
    let root = tiktok.saved();
    let accounts = tiktok.accounts(&root.0);
    ready(&accounts).await;
    let on_its_way = accounts
        .send_message("a", PAGE_CHAT, "hello", Some("t1"))
        .await
        .unwrap();
    assert_eq!(on_its_way.sending, Some(core::Sending::Pending));
    assert_eq!(on_its_way.reply.unwrap().text, "hi");
    let events = until(&accounts, sent).await;
    let Some(core::LiveEvent::Sent {
        old_id, message, ..
    }) = events.iter().find(|event| sent(event))
    else {
        unreachable!()
    };
    assert_eq!((old_id, message.id.as_str()), (&on_its_way.id, "t2"));
    assert_eq!(message.sending, None);
    // The inbox shows it too: it is neither doubled nor sent again.
    a_while().await;
    assert_eq!(texts(&accounts).await, ["hi", "hello"]);
    assert_eq!(tiktok.asked(100), 1);
    let later = accounts.live("a").await.unwrap().events();
    let again = later
        .iter()
        .any(|event| sent(event) || matches!(event, core::LiveEvent::Message { .. }));
    assert!(!again, "{later:#?}");
}

#[tokio::test]
async fn an_identity_check_fails_the_message_and_is_not_retried() {
    let tiktok = TikTok::start(vec![body(1, BO, "hi")]).await;
    tiktok.says(Answer::IdentityCheck);
    let root = tiktok.saved();
    let accounts = tiktok.accounts(&root.0);
    ready(&accounts).await;
    let message = accounts
        .send_message("a", PAGE_CHAT, "hello", None)
        .await
        .unwrap();
    let (error, retry) = failure(&until(&accounts, failed).await, &message.id);
    assert!(
        error.contains("wants you to verify this account. Open TikTok"),
        "{error}"
    );
    assert!(
        retry,
        "it can work once the person has verified the account"
    );
    a_while().await;
    assert_eq!(tiktok.asked(100), 1, "no second attempt by itself");
    // Nor after a restart, where it is still shown as failed.
    accounts.close().await;
    let accounts = tiktok.accounts(&root.0);
    ready(&accounts).await;
    a_while().await;
    let kept = accounts.messages("a", PAGE_CHAT, None).await.unwrap();
    assert!(
        matches!(&kept[1].sending, Some(core::Sending::Failed { error: kept, .. }) if *kept == error)
    );
    assert_eq!(tiktok.asked(100), 1);
    // The person verified the account and presses Retry.
    tiktok.says(Answer::Take);
    accounts
        .resend("a", PAGE_CHAT, &[message.id])
        .await
        .unwrap();
    until(&accounts, sent).await;
    assert_eq!(tiktok.asked(100), 2);
}

#[tokio::test]
async fn a_sending_ban_fails_everything_waiting() {
    let tiktok = TikTok::start(vec![body(1, BO, "hi")]).await;
    tiktok.says(Answer::SendingBan);
    let root = tiktok.saved();
    let accounts = tiktok.accounts(&root.0);
    ready(&accounts).await;
    let first = accounts
        .send_message("a", PAGE_CHAT, "one", None)
        .await
        .unwrap();
    let second = accounts
        .send_message("a", PAGE_CHAT, "two", None)
        .await
        .unwrap();
    let second_id = second.id.clone();
    let events = until(
        &accounts,
        |event| matches!(event, core::LiveEvent::SendFailed { old_id, .. } if *old_id == second_id),
    )
    .await;
    let (error, retry) = failure(&events, &first.id);
    assert!(
        error.contains("blocked this account from sending messages"),
        "{error}"
    );
    assert!(
        !error.contains("7195") && !error.contains('{'),
        "no raw answer: {error}"
    );
    assert!(!retry);
    assert_eq!(failure(&events, &second.id), (error, false));
    a_while().await;
    assert_eq!(tiktok.asked(100), 1, "the second one was not tried");
    // The person can clear them away.
    accounts
        .delete_messages("a", PAGE_CHAT, &[first.id, second.id], true)
        .await
        .unwrap();
    assert_eq!(texts(&accounts).await, ["hi"]);
}

#[tokio::test]
async fn a_lost_answer_is_settled_by_the_inbox() {
    for answer in [Answer::Lose, Answer::TakeUnnamed] {
        let tiktok = TikTok::start(vec![body(1, BO, "hi")]).await;
        tiktok.says(answer);
        let root = tiktok.saved();
        let accounts = tiktok.accounts(&root.0);
        ready(&accounts).await;
        let message = accounts
            .send_message("a", PAGE_CHAT, "hello", None)
            .await
            .unwrap();
        let found = |event: &core::LiveEvent| {
            matches!(event, core::LiveEvent::Sent { old_id, message: now, .. }
                if *old_id == message.id && now.id == "t2")
        };
        until(&accounts, found).await;
        assert_eq!(texts(&accounts).await, ["hi", "hello"], "{answer:?}");
        assert_eq!(tiktok.asked(100), 1);
    }
}

#[tokio::test]
async fn new_messages_show_without_the_socket_and_with_it() {
    let tiktok = TikTok::start(vec![body(1, BO, "hi")]).await;
    let root = tiktok.saved();
    let accounts = tiktok.accounts(&root.0);
    ready(&accounts).await;
    let arrives = |text: &'static str| move |event: &core::LiveEvent| matches!(event, core::LiveEvent::Message { message, .. } if message.text == text);
    // The socket says nothing.
    tiktok
        .messages
        .lock()
        .unwrap()
        .push(body(2, BO, "from the inbox"));
    until(&accounts, arrives("from the inbox")).await;
    let pushed = body(3, BO, "from the socket");
    let event = Event::Message(Box::new(Message::from_body(&pushed)));
    tiktok
        .socket
        .lock()
        .unwrap()
        .as_ref()
        .unwrap()
        .send(event)
        .unwrap();
    until(&accounts, arrives("from the socket")).await;
}

#[tokio::test]
async fn an_offline_start_keeps_the_account_and_keeps_trying() {
    let tiktok = TikTok::start(vec![body(1, BO, "hi")]).await;
    let root = tiktok.saved();
    let accounts = tiktok.accounts(&root.0);
    ready(&accounts).await;
    a_while().await;
    accounts.close().await;
    tiktok.offline.store(true, Ordering::Relaxed);
    let accounts = tiktok.accounts(&root.0);
    let restored = accounts.restore().await.unwrap();
    assert_eq!(
        (
            restored[0].title.as_str(),
            restored[0].chats[0].title.as_str()
        ),
        ("Ann", "Bo")
    );
    until(&accounts, is(core::Connection::WaitingForNetwork)).await;
    assert_eq!(texts(&accounts).await, ["hi"], "what was kept can be read");
    assert!(!root.0.join("a").join(LOGGED_OUT).exists());
    tiktok.offline.store(false, Ordering::Relaxed);
    until(&accounts, is(core::Connection::Ready)).await;
}

#[tokio::test]
async fn only_a_login_tiktok_ended_is_logged_out() {
    let tiktok = TikTok::start(vec![body(1, BO, "hi")]).await;
    let root = tiktok.saved();
    let accounts = tiktok.accounts(&root.0);
    ready(&accounts).await;
    // One odd answer is not enough.
    tiktok.inbox_says_out.store(true, Ordering::Relaxed);
    until(&accounts, is(core::Connection::WaitingForNetwork)).await;
    assert!(!root.0.join("a").join(LOGGED_OUT).exists());
    tiktok.page_says_out.store(true, Ordering::Relaxed);
    until(&accounts, is(core::Connection::LoggedOut)).await;
    let asked = tiktok.asked.lock().unwrap().len();
    // A later start shows the account and leaves TikTok alone.
    accounts.close().await;
    let accounts = tiktok.accounts(&root.0);
    assert_eq!(accounts.restore().await.unwrap()[0].chats[0].title, "Bo");
    let first = accounts.updates("a", true).await.unwrap();
    assert!(is(core::Connection::LoggedOut)(&first[0]));
    assert_eq!(texts(&accounts).await, ["hi"]);
    let message = accounts
        .send_message("a", PAGE_CHAT, "hello", None)
        .await
        .unwrap();
    let (error, retry) = failure(&until(&accounts, failed).await, &message.id);
    assert!(
        error.contains("logged this account out") && !retry,
        "{error}"
    );
    a_while().await;
    assert_eq!(tiktok.asked.lock().unwrap().len(), asked);
}

#[tokio::test]
async fn a_photo_keeps_its_own_file_after_a_restart() {
    let tiktok = TikTok::start(Vec::new()).await;
    *tiktok.messages.lock().unwrap() = vec![photo(1, &tiktok.address), photo(2, &tiktok.address)];
    let root = tiktok.saved();
    let read = |path: String| std::fs::read_to_string(path).unwrap();
    let file_of = |messages: &[core::Message], id: &str| {
        messages
            .iter()
            .find(|m| m.id == id)
            .unwrap()
            .media
            .as_ref()
            .unwrap()
            .file_id
    };
    let accounts = tiktok.accounts(&root.0);
    ready(&accounts).await;
    let messages = accounts.messages("a", PAGE_CHAT, None).await.unwrap();
    let first = file_of(&messages, "t1");
    assert!(read(accounts.file_path("a", first).await.unwrap()).contains("/photo/1"));
    accounts.close().await;
    // A new message shifts every number; the files stay with their messages.
    tiktok
        .messages
        .lock()
        .unwrap()
        .insert(0, photo(3, &tiktok.address));
    let accounts = tiktok.accounts(&root.0);
    ready(&accounts).await;
    for id in [3, 2] {
        let messages = accounts.messages("a", PAGE_CHAT, None).await.unwrap();
        let path = accounts
            .file_path("a", file_of(&messages, &format!("t{id}")))
            .await
            .unwrap();
        assert!(read(path).contains(&format!("/photo/{id}")));
    }
    let older = accounts.messages("a", PAGE_CHAT, Some("t2")).await.unwrap();
    assert!(read(
        accounts
            .file_path("a", file_of(&older, "t1"))
            .await
            .unwrap()
    )
    .contains("/photo/1"));
    assert_eq!(
        tiktok.photos.load(Ordering::Relaxed),
        3,
        "the first was not downloaded again"
    );
    assert_eq!(
        accounts.file_path("a", 99).await,
        Err("FILE_NOT_FOUND".into())
    );
}

#[tokio::test]
async fn a_file_that_comes_late_does_not_bring_a_removed_account_back() {
    let tiktok = TikTok::start(Vec::new()).await;
    *tiktok.messages.lock().unwrap() = vec![photo(1, &tiktok.address)];
    let root = tiktok.saved();
    let accounts = tiktok.accounts(&root.0);
    ready(&accounts).await;
    let messages = accounts.messages("a", PAGE_CHAT, None).await.unwrap();
    let file = messages[0].media.as_ref().unwrap().file_id;
    tiktok.slow.send_replace(true);
    let (read, ()) = tokio::join!(accounts.file_path("a", file), async {
        while tiktok.photos.load(Ordering::Relaxed) == 0 {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        accounts.logout("a").await.unwrap();
        assert!(!root.0.join("a").exists());
        tiktok.slow.send_replace(false);
    });
    assert!(read.is_err());
    assert_eq!(tiktok.photos.load(Ordering::Relaxed), 1);
    assert!(!root.0.join("a").exists(), "the account came back");
}

#[tokio::test]
async fn reactions_reads_and_deletes() {
    let tiktok = TikTok::start(vec![body(1, BO, "hi"), body(2, ME, "yo")]).await;
    let root = tiktok.saved();
    let accounts = tiktok.accounts(&root.0);
    ready(&accounts).await;
    accounts
        .react("a", PAGE_CHAT, "t1", "❤", true)
        .await
        .unwrap();
    let events = until(&accounts, |event| {
        matches!(event, core::LiveEvent::Reactions { .. })
    })
    .await;
    assert!(events.iter().any(
        |event| matches!(event, core::LiveEvent::Reactions { reactions, .. }
        if reactions[0].emoji == "❤️" && reactions[0].chosen && reactions[0].count == 1)
    ));
    accounts
        .mark_read("a", PAGE_CHAT, &["t1".into()])
        .await
        .unwrap();
    assert_eq!(accounts.chat_previews("a").await.unwrap()[0].unread, 0);
    let actions = accounts
        .message_actions("a", PAGE_CHAT, "t1")
        .await
        .unwrap();
    assert!(actions.can_reply && actions.can_delete_for_self);
    assert!(!actions.can_edit && !actions.can_delete_for_all);
    // Never less than the person asked for.
    let for_all = accounts
        .delete_messages("a", PAGE_CHAT, &["t1".into()], true)
        .await;
    assert!(for_all.unwrap_err().contains("only for you"));
    assert!(tiktok.deleted.lock().unwrap().is_empty());
    accounts
        .delete_messages("a", PAGE_CHAT, &["t1".into()], false)
        .await
        .unwrap();
    assert_eq!(*tiktok.deleted.lock().unwrap(), [1]);
    assert!(accounts
        .send_media("a")
        .await
        .unwrap_err()
        .contains("cannot be sent to TikTok from here yet"));
}

#[tokio::test]
async fn a_removed_account_leaves_nothing() {
    let tiktok = TikTok::start(vec![body(1, BO, "hi")]).await;
    let root = tiktok.saved();
    let accounts = tiktok.accounts(&root.0);
    ready(&accounts).await;
    accounts.logout("a").await.unwrap();
    a_while().await;
    // Nor does what is still being written bring its folder back.
    assert!(crate::session::write_private(&root.0.join("a"), "state.json", b"{}").is_err());
    assert!(!root.0.join("a").exists());
    assert!(accounts.load_account("a").await.is_err());
    assert!(accounts.logout("../a").await.is_err());
}

#[tokio::test]
async fn people_in_the_chats_and_their_pictures() {
    let tiktok = TikTok::start(vec![body(1, BO, "hi")]).await;
    let root = tiktok.saved();
    let accounts = tiktok.accounts(&root.0);
    ready(&accounts).await;
    // TikTok names Bo once the inbox is in.
    let named = tokio::time::timeout(Duration::from_secs(10), async {
        while accounts.person("a", "2").await.is_err() {
            a_while().await;
        }
    });
    assert!(named.await.is_ok(), "Bo was never named");
    let bo = accounts.person("a", "2").await.unwrap();
    assert_eq!((bo.name.as_str(), bo.username.as_str()), ("Bo", "bo"));
    assert_eq!(bo.link, "https://www.tiktok.com/@bo");
    assert_eq!(
        (bo.relation, bo.chat_id.as_deref()),
        (core::Relation::None, Some(PAGE_CHAT))
    );
    assert!(bo.photo.is_some());
    assert_eq!(
        accounts.person_of_chat("a", PAGE_CHAT).await.unwrap(),
        Some(bo.clone())
    );
    assert_eq!(accounts.person_chat("a", "2").await.unwrap().id, PAGE_CHAT);
    assert!(accounts.person("a", "3").await.is_err());
    assert!(accounts
        .person_chat("a", "3")
        .await
        .unwrap_err()
        .contains("in TikTok itself"));
    assert!(accounts.person("a", "bo").await.is_err());
    // The large picture, its own file.
    let photos = accounts.profile_photos("a", "2").await.unwrap();
    let media = photos.photos[0].media.as_ref().unwrap();
    assert_ne!(Some(media.file_id), bo.photo);
    let path = accounts.file_path("a", media.file_id).await.unwrap();
    assert_eq!(std::fs::read(path).unwrap(), b"/avatar/large.jpeg");
    assert!(accounts
        .profile_photos("a", "3")
        .await
        .unwrap()
        .photos
        .is_empty());
}

#[test]
fn ids_stay_apart() {
    assert_eq!(page_id(7), "t7");
    assert_eq!((server_id("t7"), server_id("7")), (Some(7), None));
    assert_eq!(local("a", PAGE_CHAT), Ok(CHAT));
    assert!(local("a", "b:0:1:1:2").is_err());
    assert!(valid_id("../etc").is_err());
    // A message on its way has a number the page shows as not sent.
    let mut state = state::State::default();
    let ids: Vec<i64> = (0..5).map(|_| state.queue(CHAT, "x", None).id).collect();
    assert!(ids.windows(2).all(|pair| pair[0] < pair[1]));
    assert!(ids.iter().all(|id| id % (1 << 20) != 0 && *id < 1 << 53));
}

#[test]
fn every_refusal_has_plain_words() {
    let check = |error: Error, words: &str, may_retry: bool| match live::refusal(&error).step {
        Step::Failed { error, retry, .. } => {
            assert!(error.contains(words), "{error}");
            assert_eq!(retry, may_retry, "{error}");
        }
        step => panic!("{step:?}"),
    };
    let refused = |code: i64, message: &str| Error::Refused {
        code,
        message: message.into(),
    };
    check(
        Error::Verification("v1/message/send".into()),
        "verify this account",
        true,
    );
    check(
        refused(3, r#"filter: {"scene":"sending_ban"}"#),
        "blocked this account",
        false,
    );
    check(refused(3, "filter"), "Community Guidelines", false);
    check(refused(5, "blocked"), "has blocked this account", false);
    check(refused(4242, "secret"), "code 4242", false);
    check(Error::Protocol("HTTP 500".into()), "may have arrived", true);
}

#[test]
fn looks_at_tiktok_at_an_uneven_beat() {
    let base = std::time::Duration::from_secs(60);
    let pauses: Vec<_> = (0..64).map(|_| super::live::paced(base)).collect();
    for pause in &pauses {
        assert!(
            *pause >= base.mul_f64(0.8) && *pause <= base.mul_f64(1.6),
            "{pause:?}"
        );
    }
    assert!(
        pauses.iter().any(|pause| *pause != pauses[0]),
        "the same pause every time"
    );
}

#[tokio::test]
async fn a_login_of_the_same_user_renews_the_account() {
    let tiktok = TikTok::start(vec![body(1, BO, "hi")]).await;
    let root = tiktok.saved();
    std::fs::write(root.0.join("a").join(LOGGED_OUT), b"").unwrap();
    let accounts = tiktok.accounts(&root.0);
    let restored = accounts.restore().await.unwrap();
    assert_eq!(
        (restored[0].user.as_str(), restored[0].handle.as_str()),
        ("1", "@ann")
    );

    // The login window's session, confirmed and saved under its own id.
    let mut new = Session::load(&root.0.join("a")).unwrap();
    new.cookies.set("tiktok.com", "sessionid", "new");
    new.save(&root.0.join("b")).unwrap();
    let account = accounts.renew("b").await.unwrap().expect("renewed");
    assert_eq!(account.id, "a");
    assert!(!root.0.join("b").exists());
    let saved = Session::load(&root.0.join("a")).unwrap();
    assert_eq!(saved.cookies.get("sessionid"), Some("new"));
    until(&accounts, is(core::Connection::Ready)).await;

    // Another user's login is an account of its own.
    new.me.user_id = "7".into();
    new.save(&root.0.join("c")).unwrap();
    assert_eq!(accounts.renew("c").await, Ok(None));
    accounts.close().await;
}

#[tokio::test]
async fn a_read_that_waits_goes_by_ghost_mode() {
    let tiktok = TikTok::start(vec![body(1, BO, "hi"), body(2, ME, "yo")]).await;
    let root = tiktok.saved();
    let accounts = tiktok.accounts(&root.0);
    ready(&accounts).await;
    let read = ["t1".to_owned()];
    for (on, told) in [(true, 0), (false, 1)] {
        accounts.ghosts.set("a", Arc::new(|_| false));
        let held = accounts.open.lock().await;
        let turned = async {
            tokio::time::sleep(Duration::from_millis(100)).await;
            accounts.ghosts.set("a", Arc::new(move |_| on));
            tokio::task::yield_now().await;
            drop(held);
        };
        let (marked, ()) = tokio::join!(accounts.mark_read("a", PAGE_CHAT, &read), turned);
        marked.unwrap();
        assert_eq!(tiktok.asked(2002), told);
    }
    accounts.close().await;
}
