# CRM Chat

A local messaging client for Telegram and other networks. Three shells open one page.

## Language

**Shell**:
One opening of the product page. This product has a web shell, a desktop shell and an Android shell.
_Avoid_: app, client, frontend

**Web shell**:
The shell that opens the page in a browser.
_Avoid_: web app, site, frontend

**Desktop shell**:
The shell that opens the page in a desktop window.
_Avoid_: native app, desktop app, Tauri app

**Android shell**:
The shell that opens the page in an Android app.
_Avoid_: mobile app, phone app, Tauri Android app

**Page**:
The one UI every shell opens.
_Avoid_: screen, view, frontend

## Networks

**Network**:
A messaging service an account belongs to: Telegram, WhatsApp, Instagram, Messenger, Discord or TikTok.
_Avoid_: platform, messenger, service, provider

**Account**:
One person's login on one network. A shell can hold several accounts, on any networks.
_Avoid_: session, login, user, profile

## Chats

**Chat**:
A dialog, a group, or a channel.
_Avoid_: conversation, thread, peer, dialog

**Chat list**:
The list of chats the page shows, from every account on every network.
_Avoid_: dialog list, sidebar, inbox

**Dialog**:
A private chat, including the chat with yourself.
_Avoid_: DM, direct message, user, Telegram dialog

**Saved Messages**:
The dialog with yourself.
_Avoid_: favorites, saved, cloud drafts

**Group**:
A multi-person chat, including a supergroup. Not a broadcast channel.
_Avoid_: channel, room, supergroup

**Channel**:
A broadcast chat. A supergroup is not a channel.
_Avoid_: feed, group, supergroup

**Chat id**:
The identity of one chat.
_Avoid_: peer id, external id, username

**Archive**:
Telegram's second chat list, for chats put away. The chat list shows it as one row.
_Avoid_: archived folder, hidden chats

**Pinned chat**:
A chat kept at the top of its list in Telegram.
_Avoid_: favourite, starred chat

**Album**:
Photos and videos sent together, shown as one message.
_Avoid_: gallery, media group, grid

**Reply**:
A message that answers another and quotes it.
_Avoid_: thread, quote message, response

**Forum**:
A group whose messages are kept in topics; it opens to its topic list.
_Avoid_: topic group, community

**Topic**:
One of a forum's threads of messages, with its own name and icon.
_Avoid_: sub-chat, subchannel, saved from

**Comments**:
The replies to a channel's post, kept in the channel's discussion group.
_Avoid_: replies, discussion, thread

**Forward**:
Sending a copy of a message to another chat, marked with where it came from.
_Avoid_: share, repost

**Reaction**:
An emoji a person puts on a message.
_Avoid_: like, emoji response

**Poll**:
A message that asks a question with options to vote for. A quiz is a poll with one right answer.
_Avoid_: survey, questionnaire, vote

**Scheduled message**:
A message Telegram keeps to send at a set time, or once the other user is online. It is not in the chat until it is sent.
_Avoid_: delayed message, queued message, reminder

**Send without sound**:
Sending a message that notifies its recipients without a sound.
_Avoid_: silent mode, quiet message, muted message

**Sticker pack**:
A named set of stickers a person can add to their account.
_Avoid_: sticker set, sticker album

**Custom emoji**:
A Premium emoji drawn from its own sticker, inline in a message's text.
_Avoid_: premium emoji, animated emoji, sticker emoji

**Big emoji**:
A message of one to three emoji and nothing else, shown big without a bubble; one emoji plays Telegram's animation of it.
_Avoid_: jumbo emoji, emoji sticker

**Formatting**:
Bold, italic, links, spoilers and the other marks Telegram keeps on a message's text.
_Avoid_: markup, rich text, styles

**Link preview**:
Telegram's card for a link in a message: the site, a title, a picture, and sometimes Telegram's own copy of the media.
_Avoid_: embed, unfurl, web page

**Link media**:
The video, music or photos behind a link in a message, downloaded by this client when asked and then kept as that message's media.
_Avoid_: embed, attachment, download

**Player**:
The one thing playing (a voice message, an audio file, a round video message or link media's music), and the bar over the chat that shows it.
_Avoid_: audio player, media bar, now playing

**Profile**:
A chat's panel of who or what it is and what was shared in it, by tab.
_Avoid_: chat info, details, sidebar

**Saved from**:
A chat that Saved Messages has messages from; choosing it filters Saved Messages to them.
_Avoid_: saved dialog, topic, folder

**Kept copy**:
This client's copy of a message someone else edited or deleted, shown with what Telegram has now.
_Avoid_: backup, archive, history

**Typing status**:
What someone is doing in a chat right now (typing, recording a voice message, choosing a sticker), as Telegram shows it under the chat's name and in its row.
_Avoid_: chat action, presence, activity indicator

**Invite link**:
A link that joins a group or channel, also a private one, after showing what it leads to.
_Avoid_: join link, share link

**Ghost mode**:
A setting that sends no read receipts, typing or online status.
_Avoid_: stealth mode, incognito, invisible mode

**Streamer mode**:
A setting that hides the shell from screenshots and screen capture where the device allows it.
_Avoid_: privacy mode, secure mode
