//! crm-chat: reading TDLib's JSON without going by the caller's stack.
//!
//! What a person sends can nest (a formatted post's blocks and texts), and
//! the sender picks how deep. Decoding goes down with it, through generated
//! types that are large, so on a usual 2 MB thread it can run out of stack,
//! and that ends the whole process. Therefore:
//!
//! - Decoding has a stack of its own when the caller's is too small.
//! - A message content deeper than [`DEEPEST`] is taken out of the payload
//!   before anything goes down into it, and an empty one put in its place:
//!   the message is there, and the rest of the answer with it.
//! - A payload that cannot be read at all still answers its request.

use std::ops::Range;

use serde_json::Value;

/// How deep a payload's objects and arrays may nest. Telegram allows 16
/// levels in a message (`rich_message_depth_max`), each two or a few of
/// these. The app copies and drops contents on threads of its own, which go
/// down as well, so this is well below the 127 serde_json reads.
pub(crate) const DEEPEST: usize = 64;

/// What stands for a content that is too deep. A formatted post stays one,
/// said not to be whole.
fn instead(content: &str) -> &'static str {
    if content.starts_with(r#"{"@type":"messageRichMessage""#) {
        r#"{"@type":"messageRichMessage","message":{"@type":"richMessage","blocks":[],"is_rtl":false,"is_full":false}}"#
    } else {
        r#"{"@type":"messageUnsupported"}"#
    }
}

/// Stack that must be free for decoding; when it is not, twice that is made.
/// The deepest payload serde_json reads took 2.1 MB in an unoptimised build.
#[cfg(not(target_os = "emscripten"))]
const NEED: usize = 4 * 1024 * 1024;

/// Runs `work` with the stack decoding needs. The browser build is linked
/// with a stack of 8 MB and has no way to make another.
#[cfg(not(target_os = "emscripten"))]
pub(crate) fn roomy<T>(work: impl FnOnce() -> T) -> T {
    stacker::maybe_grow(NEED, NEED * 2, work)
}

#[cfg(target_os = "emscripten")]
pub(crate) fn roomy<T>(work: impl FnOnce() -> T) -> T {
    work()
}

/// The payload as a value, too deep contents replaced; None when it is not
/// JSON or too deep elsewhere.
pub(crate) fn parse(payload: &str) -> Option<Value> {
    let found = scan(payload.as_bytes());
    if found.too_deep {
        return None;
    }
    let mut whole = String::new();
    let payload = if found.cut.is_empty() {
        payload
    } else {
        log::warn!("a message was nested too deep to be read");
        let mut from = 0;
        for cut in &found.cut {
            whole.push_str(&payload[from..cut.start]);
            whole.push_str(instead(&payload[cut.clone()]));
            from = cut.end;
        }
        whole.push_str(&payload[from..]);
        &whole
    };
    roomy(|| serde_json::from_str(payload).ok())
}

/// The request a payload answers, read without parsing the rest.
pub(crate) fn extra(payload: &str) -> Option<u32> {
    let digits = payload.get(scan(payload.as_bytes()).extra?..)?;
    let end = digits
        .find(|c: char| !c.is_ascii_digit())
        .unwrap_or(digits.len());
    digits[..end].parse().ok()
}

#[derive(Default)]
struct Found {
    /// Message contents to take out, in order and none inside another.
    cut: Vec<Range<usize>>,
    /// Too deep outside any message content.
    too_deep: bool,
    /// Where the value of the payload's own `@extra` starts.
    extra: Option<usize>,
}

struct Open {
    start: usize,
    content: bool,
    cut: bool,
}

/// Goes over the JSON once, without going down.
fn scan(json: &[u8]) -> Found {
    let mut found = Found::default();
    let mut open: Vec<Open> = Vec::new();
    let mut at = 0;
    while at < json.len() {
        match json[at] {
            b'"' => {
                let start = at;
                at += 1;
                while at < json.len() && json[at] != b'"' {
                    at += if json[at] == b'\\' { 2 } else { 1 };
                }
                if open.len() == 1
                    && json[start..].starts_with(b"\"@extra\":")
                    && json.get(start + 9).is_some_and(u8::is_ascii_digit)
                {
                    found.extra = Some(start + 9);
                }
            }
            b'{' | b'[' => {
                open.push(Open {
                    start: at,
                    content: is_content(json, at),
                    cut: false,
                });
                // What is inside one that goes out anyway is not looked at.
                if open.len() > DEEPEST && !found.too_deep && !open.iter().any(|open| open.cut) {
                    match open.iter_mut().rev().find(|open| open.content) {
                        Some(content) => content.cut = true,
                        None => found.too_deep = true,
                    }
                }
            }
            b'}' | b']' => {
                if let Some(closed) = open.pop()
                    && closed.cut
                {
                    // Those inside it go with it.
                    found.cut.retain(|cut| cut.start < closed.start);
                    found.cut.push(closed.start..at + 1);
                }
            }
            _ => {}
        }
        at += 1;
    }
    found
}

/// Whether the object at `at` is a `MessageContent`: `"content":{` or
/// `"new_content":{`, and a type `message…`. TDLib writes no spaces, and the
/// type first.
fn is_content(json: &[u8], at: usize) -> bool {
    let kind = b"{\"@type\":\"message";
    json[..at].ends_with(b"content\":")
        && json[at..].starts_with(kind)
        && json
            .get(at + kind.len())
            .is_some_and(u8::is_ascii_uppercase)
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::{DEEPEST, scan};
    use crate::{OBSERVER, decode_incoming, decode_response, enums, types};

    /// The app's smallest: a Java thread's, on which Android's notifications
    /// ask. Unoptimised, decoding the deepest post takes more.
    const SMALL: usize = 1024 * 1024;

    fn on_a_small_stack(work: impl FnOnce() + Send + 'static) {
        std::thread::Builder::new()
            .stack_size(SMALL)
            .spawn(work)
            .unwrap()
            .join()
            .unwrap();
    }

    /// A message as TDLib writes it, with the content put in as text: the
    /// deepest ones are more than serde_json itself would build.
    fn message(id: i64, content: &str) -> String {
        let message = json!({"@type": "message", "id": id, "chat_id": 7,
            "sender_id": {"@type": "messageSenderUser", "user_id": 42},
            "is_outgoing": false, "is_pinned": false, "is_from_offline": false,
            "can_be_saved": true, "has_timestamped_media": false,
            "is_channel_post": false, "is_paid_star_suggested_post": false,
            "is_paid_gram_suggested_post": false, "contains_unread_mention": false,
            "contains_unread_poll_votes": false, "date": 1, "edit_date": 1,
            "unread_reactions": [], "self_destruct_in": 0.0, "auto_delete_in": 0.0,
            "via_bot_user_id": 0, "sender_business_bot_user_id": 0,
            "sender_boost_count": 0, "sender_tag": "", "paid_message_star_count": 0,
            "author_signature": "", "media_album_id": "0", "effect_id": "0",
            "summary_language_code": "", "ephemeral_message_id": 0,
            "chat_instance": "0", "content": "CONTENT"})
        .to_string();
        message.replace("\"CONTENT\"", content)
    }

    const TEXT: &str =
        r#"{"@type":"messageText","text":{"@type":"formattedText","text":"hi","entities":[]}}"#;

    /// `blocks` in one another, and in the innermost `texts` in one another.
    fn post(blocks: usize, texts: usize) -> String {
        let plain = r#"{"@type":"richTextPlain","text":"\"content\":{\"@type\":\"messageX"}"#;
        let block =
            format!(r#"{{"@type":"pageBlockDetails","is_open":false,"header":{plain},"blocks":["#);
        [
            r#"{"@type":"messageRichMessage","message":{"@type":"richMessage","is_rtl":false,"is_full":true,"blocks":["#,
            &block.repeat(blocks),
            r#"{"@type":"pageBlockParagraph","text":"#,
            &r#"{"@type":"richTextBold","text":"#.repeat(texts),
            plain,
            &"}".repeat(texts),
            "}",
            &"]}".repeat(blocks),
            "]}}",
        ]
        .concat()
    }

    fn update(content: &str) -> String {
        format!(
            r#"{{"@type":"updateNewMessage","message":{},"@client_id":4}}"#,
            message(1, content)
        )
    }

    fn is_empty_post(content: &enums::MessageContent) -> bool {
        matches!(content, enums::MessageContent::MessageRichMessage(post)
            if post.message.blocks.is_empty() && !post.message.is_full)
    }

    fn content_of(payload: &str) -> enums::MessageContent {
        match decode_incoming(payload) {
            Some((enums::Update::NewMessage(update), 4)) => update.message.content,
            other => panic!("no message: {}", other.is_some()),
        }
    }

    #[test]
    fn the_deepest_post_that_is_read_needs_no_stack_of_the_callers() {
        on_a_small_stack(|| {
            // Three levels around the content, three to its first block.
            for (blocks, texts) in [(0, DEEPEST - 7), ((DEEPEST - 8) / 2, 0), (16, 16)] {
                let payload = update(&post(blocks, texts));
                assert!(scan(payload.as_bytes()).cut.is_empty(), "{blocks} {texts}");
                let content = content_of(&payload);
                assert!(matches!(
                    content,
                    enums::MessageContent::MessageRichMessage(_)
                ));
                // Copying, comparing and dropping go down as well.
                let copy = content.clone();
                assert!(copy == content);
            }
            assert!(matches!(
                content_of(&update(TEXT)),
                enums::MessageContent::MessageText(_)
            ));
        });
    }

    #[test]
    fn a_deeper_post_comes_without_its_words() {
        on_a_small_stack(|| {
            for (blocks, texts) in [(0, DEEPEST), (DEEPEST, 0), (100_000, 100_000)] {
                assert!(is_empty_post(&content_of(&update(&post(blocks, texts)))));
            }
            // No other kind nests today; one that did would be unknown.
            let other = post(1000, 0).replace("messageRichMessage", "messagePoll");
            assert_eq!(
                content_of(&update(&other)),
                enums::MessageContent::MessageUnsupported
            );
            let edited = format!(
                r#"{{"@type":"updateMessageContent","chat_id":7,"message_id":1,"new_content":{},"@client_id":4}}"#,
                post(1000, 0)
            );
            let Some((enums::Update::MessageContent(edited), 4)) = decode_incoming(&edited) else {
                panic!("no update");
            };
            assert!(is_empty_post(&edited.new_content));
        });
    }

    #[test]
    fn a_page_of_history_opens_with_a_too_deep_post_in_it() {
        on_a_small_stack(|| {
            let mut asked = OBSERVER.subscribe(4_000_000_001);
            let page = format!(
                r#"{{"@type":"messages","total_count":3,"messages":[{},{},{}],"@client_id":4,"@extra":4000000001}}"#,
                message(3, TEXT),
                message(2, &post(5000, 9)),
                message(1, TEXT),
            );
            assert!(decode_incoming(&page).is_none());
            let answer: Value = asked.try_recv().unwrap().expect("an answer");
            let page: types::Messages = decode_response(answer).expect("a page");
            let empty: Vec<bool> = page
                .messages
                .into_iter()
                .map(|message| is_empty_post(&message.unwrap().content))
                .collect();
            assert_eq!(empty, [false, true, false]);
        });
    }

    #[test]
    fn an_answer_that_cannot_be_read_is_an_error_and_no_endless_wait() {
        on_a_small_stack(|| {
            for (extra, wrong) in [
                (
                    4_000_000_002_u32,
                    "[".repeat(300_000) + &"]".repeat(300_000),
                ),
                (4_000_000_003, "nonsense".into()),
            ] {
                let mut asked = OBSERVER.subscribe(extra);
                let payload = format!(
                    r#"{{"@type":"text","text":"\"@extra\":5","pages":{wrong},"@extra":{extra},"@client_id":4}}"#
                );
                assert!(decode_incoming(&payload).is_none());
                let answer: Value = asked.try_recv().unwrap().expect("an answer");
                assert_eq!(
                    decode_response::<types::Text>(answer).unwrap_err().code,
                    500
                );
            }
        });
    }

    #[test]
    fn a_too_deep_reply_goes_alone_or_with_its_message() {
        let deep = post(DEEPEST, 0);
        let quoted = |inner: &str, outer: &str| {
            format!(r#"{{"reply_to":{{"content":{inner}}},"content":{outer}}}"#)
        };
        let cut = |json: &str| scan(json.as_bytes()).cut.len();
        assert_eq!(cut(&quoted(&deep, TEXT)), 1);
        assert_eq!(cut(&quoted(&deep, &deep)), 2);
        // One inside another, and the outer too deep after it as well.
        let both = format!(
            r#"{{"content":{{"@type":"messageA","content":{deep},"x":{}{}}}}}"#,
            "[".repeat(200),
            "]".repeat(200)
        );
        assert_eq!(cut(&both), 1);
    }
}
