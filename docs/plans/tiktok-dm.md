# TikTok direct messages

How `crates/tiktok` talks to TikTok's DMs, and what TikTok DMs (or the web
protocol) do not offer. Everything here was read from TikTok's own web
client, the IM SDK in the `messages` module that tiktok.com loads
(SDK `version 1.8.5`, `commit feffaa1:master`, December 2026), and is marked
**live** once the CLI example proved it in the test A↔B DM.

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
  | Recall (delete for everyone) | 702 | `v1/message/recall` |

- **Push socket.** `wss://{im_frontier}?token=&aid=1459&fpid=9&device_id=…
  &access_key=md5("9" + appKey + device_id + "f8a69f1719916z")
  &device_platform=web&version_code=…&ttwid=…&Web-Sdk-Ms-Token=…`, with
  subprotocols `binary, base64, pbbp2` and the cookies. Frames are
  `im_proto.Frame` (`service 5`, `method 1`) whose payload is a `Response`,
  LZ4-block-compressed when `payload_encoding` is `__lz4`. New messages
  come as `cmd 500` (`has_new_message_notify`), read marks as
  `cmd 501`. The page sends the text frame `hi` every 15 s as a heartbeat.
- **Ticket guard.** For sends, the page adds `tt-ticket-guard-*` headers
  when its key store works. When it fails, the SDK logs "request sent
  without ZTI signature" and sends anyway, so the crate sends without them.
- **Verification.** An HTTP answer carrying
  `x-tt-verify-idv-decision-conf` means TikTok wants an identity check. The
  crate stops with `Error::Verification` and never retries.

## Message shapes

- **Text.** `message_type 7`, `content` JSON `{"aweType":0,"text":…}`.
- **Reply.** `aweType 703`, plus `ref_msg_info` {referenced server id,
  root id and index, `hint`}. The hint is JSON with the quoted message's
  content, type and sender. Received replies carry `reference_info`.
- **Reactions.** Message properties: key `e:<name>`, one item per user
  (`idempotent_id` = the user's id). Adding uses operation 0, removing 1.
  The page's single-reaction toggle also removes your other `e:*` keys.
  `e:love` is the separate double-tap like.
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

Each item will carry its evidence once checked live.

- **Edit:** _to check._ The SDK has no edit command for DMs.
- **Delete:** recall exists (`cmd 702`); _to check_ whether the web UI
  offers it for DMs and its time limit (`RecallTimeout`).
- **Voice messages:** _to check._ The proto has `audio_card`; the web UI
  has no recorder.
- **Files and video upload:** _to check._
- **Sending photos:** _to check._ The SDK's upload path (`v1/media/upload_config`,
  ImageX upload) needs an upload token.
- **Read receipts:** per chat, not per message (see above).
