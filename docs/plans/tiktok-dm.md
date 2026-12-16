# TikTok direct messages

How `crates/tiktok` talks to TikTok's DMs, and what TikTok DMs (or the web
protocol) do not offer. The protocol was read from TikTok's own web client,
the IM SDK in the `messages` module that tiktok.com loads (SDK `1.8.5`,
build `feffaa1:master`, December 2026). "Read in the page" below means that
JavaScript, not a live test; the next section says what was proven live.

## State

**Sending is blocked.** On 2026-12-16 the first text sent by the CLI from
test account A was answered with `x-tt-verify-idv-decision-conf`: TikTok
wants that account to pass an identity check. All live use stopped there, and
nothing was retried. Everything that had to follow a send is untested.

| Feature | Code | Live |
| --- | --- | --- |
| Inbox and history | `Im::inbox`, `Im::history` | **Works**, from both accounts, each seeing the other's messages (3 messages, one page; paging further back not exercised) |
| Push socket | `push::Push` | **Connects** and stayed open 55 s with heartbeats. No event has arrived on it yet: the send it was waiting for was refused |
| Send text | `Im::send_text` | **Refused** with the identity check (account A, one try) |
| Reply, react, mark read, read positions | `Im::send_text`, `react`, `mark_read`, `read_positions` | Not run |
| Received photo | `Im::download` | Not run; the test chat has no photo. Decryption has a unit test on a file made by the test |

A possible cause, not confirmed: the page signs each send with its ticket
guard headers (below) and this client does not. TikTok may also simply want
the account checked after its login moved to another client.

## Protocol

- **Transport.** Requests are protobuf `im_proto.Request` posted to
  `{im_api}/{path}` with `Content-Type`/`Accept: application/x-protobuf`
  and the account's cookies (the login is the `sessionid` cookie). The
  answer is an `im_proto.Response`. The `im_api` and `im_frontier` hosts
  depend on the account's region and come from the page's `api-domains`
  (`session.json` `domains`).
- **Request envelope.** `cmd`, `sequence_id`, `sdk_version 1.8.5`,
  `build_number feffaa1:master`, `refer 3` (PC), `device_id` (the web id),
  `device_platform web`, `channel web`, `version_code 1.0.0`,
  `auth_type 1` (session cookie), `inbox_type 0`, and a `headers` map the
  page fills: `from_appID 1988`, `app_name tiktok_web`, `channel web`,
  `app_language`, `locale`, `user_agent`, `Web-Sdk-Ms-Token` (the
  `msToken` cookie), `referer`. Sends also carry the query
  `aid=1988&version_code=1.0.0&app_name=tiktok_web&device_platform=web_pc`.
- **Commands used.**

  | Command | `cmd` | Path |
  | --- | --- | --- |
  | Inbox (all chats with recent messages) | 203 | `v2/message/get_by_user_init` |
  | History of one chat | 301 | `v1/message/get_by_conversation` |
  | Send (text, reply) | 100 | `v1/message/send` |
  | React | 705 | `v1/message/set_property` |
  | Mark read | 2002 | `v3/conversation/mark_read` |
  | Other side's read position | 2000 | `v3/conversation/get_read_index` |

- **Push socket.** `wss://{im_frontier}?token=&aid=1459&fpid=9&device_id=…
  &access_key=md5("9" + appKey + device_id + "f8a69f1719916z")
  &device_platform=web&version_code=…&ttwid=…&Web-Sdk-Ms-Token=…`, with
  subprotocols `binary, base64, pbbp2` and the cookies. Frames are
  `im_proto.Frame` (`service 5`, `method 1`) whose payload is a `Response`,
  LZ4-block-compressed when `payload_encoding` is `__lz4`. New messages
  come as `cmd 500` (`has_new_message_notify`), read marks as
  `cmd 501`. The page sends the text frame `hi` every 15 s as a heartbeat.
- **Ticket guard.** For sends (`cmd 100` only), the page adds
  `tt-ticket-guard-*` headers made with a key it keeps. When that fails, its
  SDK logs "request sent without ZTI signature" and sends anyway. The crate
  has no such key and sends without them.
- **Verification.** An HTTP answer carrying
  `x-tt-verify-idv-decision-conf` means TikTok wants an identity check. The
  page hands it to a check of its own, then sends the same message again
  with the ticket it got. The crate stops with `Error::Verification` and
  never retries.

## Message shapes

- **Text.** `message_type 7`, `content` JSON `{"aweType":0,"text":…}`.
- **Reply.** `aweType 703`, plus `ref_msg_info` {referenced server id,
  root id and index, `hint`}. The hint is JSON with the quoted message's
  content, type and sender. Received replies carry `reference_info`.
- **Reactions.** Message properties: the key is `e:` and the emoji itself
  (`e:😂`), with one item per user (`idempotent_id` = the user's id). Adding
  uses operation 0, removing 1. A person has one emoji reaction: the page
  removes the old one in the same request. `e:love` is the separate
  double-tap heart. Changes are pushed as a message of type 70002 that
  carries the target's client id and its whole new set of reactions.
- **Photos.** `message_type 1802` (picture card). `content_pb.picture_card`
  holds `image`/`thumbnail` URLs plus a hex `decrypt_key`. The file is
  AES-256-GCM: the first 12 bytes are the IV and the rest is ciphertext and
  tag. The download sends `X-User: md5(user id)` and the page's fixed
  `mint-token`. Only the `aes-256-gcm` cipher exists in the SDK (it
  rejects `aes-256-gcm-chunks` and `cenc-aes-ctr`).
- **Read marks.** You mark a chat read up to a conversation index
  (`read_message_index`). The other side's position is a participant read
  index; a message is seen when the index has passed it. There are no
  per-message receipts.

## Not supported, or not exposed on the web

All read in the page (its 102 cached script files), none tested live.

- **Edit:** none. No edit command, path or label exists in the page.
- **Delete:** a message's menu has Delete (`dm-new-delete-msg-btn`), on
  received messages as well as your own, so it seems to remove only your
  copy (`cmd 701`, `v1/message/delete`).
- **Recall** (delete for everyone, `cmd 702`): in the SDK, with a
  `RecallTimeout` refusal, but no button that calls it was found. Not
  implemented.
- **Voice messages:** the page never asks for a microphone (no `getUserMedia`
  or `MediaRecorder`), so it cannot record one. The protocol has an
  `audio_card` for received ones; not implemented.
- **Sending photos and videos:** the page can, with limits on how many, how
  large and how long (`dm_cam_select_nine_toast`, `dm_cam_imageLimit_error`,
  `dm_cam_videoLimit_error`, `dm_cam_mediaTooLong_error`). Uploads start
  with `v1/media/upload_config`. Not implemented.
- **Received videos:** `message_type 1803` (video card), with a `video_model`
  instead of plain addresses. Not implemented.
- **Other files:** the protocol has `MsgTypeFile` (101); the page's upload
  code sets only the photo and video types.
- **Read receipts:** per chat, not per message: each person has one read
  position. Whether TikTok shares the other person's position, and whether
  both must allow it, is untested.
