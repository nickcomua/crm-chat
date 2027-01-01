# What Telegram has and our client does not

Researched on 2026-12-22 at a22d191d, by reading the code. Nothing was run on
a live account and nothing in the app was changed. The owner picks from this
list; the numbers are the same in the short list sent to them.

**Compared with:** the TDLib we build (1.8.71, `nix/tdlib.nix`: its
`td_api.tl` has 1,114 functions, of which `crates/telegram/src` names about
125), Telegram's blog up to 25 August 2026, Telegram Desktop's changelog up to
7.5.4 (22 December 2026), and press reports of the 2 December 2026
announcement. The phone and web apps were not opened: what they do is from
those sources and from general knowledge of them.

**How "missing" was checked:** the TDLib function or message type is named
nowhere in `crates/telegram/src`, or it is and the page (`web/src`) offers no
way to it. Some calls exist for the scenarios only: `create_chat`,
`invite_link`, `add_member` and `create_topic` are in the desktop's contract
and have no button.

**Columns.** Size is agent work, a rough guess: S under half a day, M up to
about two days, L more. Use: A every day, B every week, C now and then,
D rarely. "TDLib: yes" means the function is in our version, not that it was
tried. "None" under Needs means nothing special.

## The table

### Every day

| # | Feature | In real Telegram | Ours now | TDLib | Size | Needs | Use |
|---|---|---|---|---|---|---|---|
| 1 | Notifications of new messages in the Linux app | A pop-up with sender and text, a click opens the chat, a count on the icon | Nothing while the app runs or is hidden in the tray: `bus::notify` is called for reminders only (`desktop/src/later.rs`). Android and the website have them | yes: notification groups, already read for Android (`push.rs`) | M | none | A |
| 2 | Open a chat where you stopped reading | Opens at the first unread message, under an "Unread messages" line | Always opens at the newest (`threadView.ts`, `scrollTo` End); no line. The chat's read position is not sent to the page | yes: `last_read_inbox_message_id` | M | none | A |
| 3 | Lines such as "Ann joined", "Bob pinned a message" | Small grey lines in the chat | Hidden: `content_text` gives them no text and `showable` drops them | yes | M | none | A |
| 4 | Jump to mentions and reactions to you | "@" and heart buttons with a count over the chat | "@" on the chat's row only; no button in the chat, nothing for reactions | yes: `searchChatMessages` filters, `readAllChatMentions` | S | none | A |
| 5 | Name suggestions while typing @ | A list of members; also emoji for `:word`, hashtags, and stickers for an emoji | Nothing (`emojiField.ts` takes plain text) | yes: `searchChatMembers`, `searchEmojis`, `searchHashtags` | M | none | A |
| 6 | Formatting without typing marks | Select text: bold, italic, link, spoiler, quote; Ctrl+B, Ctrl+I, Ctrl+K | Markdown marks only (`rich.rs`); underline is lost on an edit | yes | M | none | A |
| 7 | Reply to a part of a message, or in another chat | Select words and quote them; "Reply in another chat" | Whole message, same chat (`reply_target` sends `quote: None`). Quotes from others do show | yes | M | none | A |
| 8 | All reactions, and who reacted | Every emoji behind an arrow, a double tap for the quick one, the names behind a chip | The first 8 in the menu (`overlays.ts`); no names, no double tap | yes: `getMessageAddedReactions`, `setDefaultReactionType` | M | none (custom emoji and several at once: Premium) | A |
| 9 | Videos start at once | Play while they download; a choice of quality | The whole file first (`download_file`, `synchronous`); no quality choice | yes: `downloadFile` with an offset, `alternative_videos` | M | none | A |
| 10 | GIFs | A panel of saved GIFs and a search; save one from a chat | GIF files can be sent and play; no panel, search or saving | yes: `getSavedAnimations`, `getInlineQueryResults` | M | none | A |
| 11 | Keyboard shortcuts | Up edits the last message, Ctrl+Up replies, Ctrl+F searches, Alt+arrows change chat, Ctrl+K and more | Ctrl+1 to Ctrl+8 for folders, Esc, arrows in the viewer (`keyboardShortcuts` in `main.ts`) | not needed | S | none | A |
| 12 | Mute for a time, and notification settings | 1 hour, 8 hours, 2 days; sound per chat; defaults for people, groups and channels; preview off | Mute for good or not (`set_muted`) | yes: `setScopeNotificationSettings`, `getSavedNotificationSounds` | M | none | A |

### Chats, groups and channels

| # | Feature | In real Telegram | Ours now | TDLib | Size | Needs | Use |
|---|---|---|---|---|---|---|---|
| 13 | Members in a group's profile | List with "admin" and "online", a tap opens the person; add someone | Only the number of members (`profile.rs`); a picker for search only | yes: `getSupergroupMembers`, `addChatMembers` | M | none | B |
| 14 | Post in your own channel | A message field, "silent broadcast" | "Replies are off" in every channel, your own too (`shellView.ts`); forwarding there is left out as well | yes | S | none | B |
| 15 | Know where you may not write | "Sending messages is not allowed here", slow mode countdown | The message field shows and the send fails: chat permissions are not read | yes | S | none | B |
| 16 | Views on channel posts, and the post's author | An eye with a number under each post | Only in a message's Details | yes: `interaction_info` | S | none | A |
| 17 | Make and change folders | New folder, what goes in it, order, share by link | Shown as tabs only | yes: `createChatFolder`, `editChatFolder` | M | none (limits are higher with Premium) | B |
| 18 | Badges, and how many are online | Verified tick, Premium star, scam warning; "120 members, 14 online" in the header | None; the header says "group" or "channel" | yes: `verification_status`, `updateChatOnlineMemberCount` | S | none | B |
| 19 | Create a channel, change a group's name, description and link | New channel; Edit in the profile | New group (Telegram's small kind) and its photo; the rest exists for tests only | yes | M | none | C |
| 20 | Admin tools | Make admins, permissions, slow mode, remove or ban, member tags, recent actions | None | yes: `setChatMemberStatus`, `setChatPermissions`, `getChatEventLog` | L | being an admin | C |
| 21 | Invite links and join requests | Make, limit and end links; approve people | Joining by a link works; no making of links, no approving | yes: `getChatInviteLinks`, `processChatJoinRequest` | M | being an admin | C |
| 22 | Clear history without losing the chat | "Clear history", or a range of days | Delete chat only | yes: `deleteChatHistory`, `deleteChatMessagesByDate` | S | none | C |
| 23 | Choose many chats at once, mark all read | Tick chats, then archive, mute, read or delete; drag pinned ones | One chat at a time | yes: `readChatList`, `setPinnedChats` | M | none | C |
| 24 | Manage topics | Create, rename, close, pin, mute; custom icons | Read and write in topics (`topics.ts`) | yes: `editForumTopic`, `toggleForumTopicIsClosed` | M | mostly being an admin | C |
| 25 | Common groups, a note, birthday, similar channels | In the profile | None | yes: `getGroupsInCommon`, `setUserNote`, `getChatSimilarChats` | S | none | C |
| 26 | Statistics and boosts | Graphs for channels and groups, boost levels | None | yes: `getChatStatistics`, `getChatBoostStatus` | L | your own larger channel; boosting: Premium | D |
| 27 | Communities (July 2026) | Several groups, channels and bots under one roof | None | yes: `createCommunity`, `getJoinedCommunities` | L | none | D |

### Writing, sending and finding

| # | Feature | In real Telegram | Ours now | TDLib | Size | Needs | Use |
|---|---|---|---|---|---|---|---|
| 28 | Send a photo as a file | "Without compression", spoiler cover, view once or a timer | A picture always goes as a photo, also through File (`kindForFile`); no cover or timer (the client can send a timer, no button does) | yes | S | none | B |
| 29 | Edit a photo or video before sending | Crop, draw, text, trim, cover | None | not needed | L | none | B |
| 30 | See the link's card before sending | Card over the field; turn it off, big or small, above or below | Telegram's default card is sent (`link_preview_options: None`) | yes: `getLinkPreview` | S | none | B |
| 31 | Forward options | Hide the sender or the caption, add a comment | Several chats at once; no options, no comment (`forward` passes `false, false`) | yes: `send_copy`, `remove_caption` | S | none | B |
| 32 | Replace a sent photo or its file | Edit, then another picture | Text and caption only | yes: `editMessageMedia` | M | none | C |
| 33 | Who has read it, and when | Names in small groups; the time in a private chat | Two checks only | yes: `getMessageViewers`, `getMessageReadDate` | S | the time is mutual: both must share theirs, or Premium | B |
| 34 | Search by date and kind | A calendar, media tabs, public posts, hashtags; no end to the results | Words and sender; the search over all chats stops at 50 messages (`search.rs`) | yes: `getChatMessageByDate`, `searchMessages` filters | M | public posts: a few free, then Stars | B |
| 35 | All pinned messages | Step through them, a list, unpin all; pin with a notice | The newest one only, pinned without a notice | yes: the Pinned filter, `unpinAllChatMessages` | S | none | B |
| 36 | Voice message as text | A button on voice and round messages | None | yes: `recognizeSpeech` | S | Premium; a few free tries otherwise | B |
| 37 | Translate a whole chat | A bar "Translate to English" for the chat | One message at a time | yes: `toggleChatIsTranslatable`, `translateMessageText` | M | Premium in Telegram's own apps | C |
| 38 | AI help with text | Fix, rewrite or translate what you write; sum up long posts | None | yes: `composeTextWithAi`, `summarizeMessage` | M | text goes to Telegram's AI; more use needs Premium | C |
| 39 | Checklists, and more in polls | To-do lists with ticks; polls with pictures, own options, who voted | Checklists are invisible; polls without those | yes: `markChecklistTasksAsDone`, `addPollOption`, `getPollVoters` | M | making a checklist: Premium | C |
| 40 | Long posts with tables and pictures inside (rich messages, Instant View) | Shown as a page in the chat | Rich messages are invisible; Instant View opens the site | yes: `messageRichMessage`, `getWebPageInstantView` | L | writing them: Premium | C |
| 41 | Shared stories, gifts, giveaways, bills, paid media | Shown as cards | Invisible: these kinds have no text here | yes | M | none to see them | B |

### Calls, stories, stickers, bots

| # | Feature | In real Telegram | Ours now | TDLib | Size | Needs | Use |
|---|---|---|---|---|---|---|---|
| 42 | Voice and video calls | Ring, talk, video, share the screen | The Call button says "not supported yet"; a past call shows as "Call" | the ringing only: sound and picture need a second library | L | a library such as ntgcalls (LGPL, has Rust bindings); two live accounts to test | B |
| 43 | Video chats in groups | Join, speak, listen, live streams | None | as in 42 | L | as in 42 | C |
| 44 | Buttons under bots' messages | Tap to answer; keyboards; Start; the command menu | None: the buttons are not read at all, and `?start=` in a link is dropped | yes: `getCallbackQueryAnswer`, `sendBotStartMessage`, `getCommands` | M | paying buttons are 46 | A |
| 45 | Mini apps and bots in any chat (@gif, @pic) | A window with the bot's app; results over the field | None | yes: `openWebApp`, `getInlineQueryResults` | L | a mini app is a foreign web page: it needs a closed-off window | B |
| 46 | Stars, gifts and payments | Buy, send, pay bots, see the balance | None | yes: `sendPaymentForm`, `sendGift`, `getStarTransactions` | L | real money; buying Stars may have to go through the store | C |
| 47 | Post stories | Photo or video, who may see it, viewers | See and answer, unseen; posting is for tests only (`post_test_story`) | yes: `postStory` | M | none (some accounts must wait or need Premium) | C |
| 48 | Send custom emoji, favourite and trending stickers, make packs | All in the panel | Custom emoji show but cannot be sent; "Save sticker" keeps it in this app only; no trending, no pack maker | yes: `addFavoriteSticker`, `getTrendingStickerSets`, `createNewStickerSet` | M | custom emoji: Premium, but in Saved Messages | B |
| 49 | Message effects, dice that roll, animated reactions | Confetti, a rolling die | A die shows as a plain emoji | yes: `effect_id`, `messageDice` | M | some effects: Premium | C |

### Settings, safety and the look

| # | Feature | In real Telegram | Ours now | TDLib | Size | Needs | Use |
|---|---|---|---|---|---|---|---|
| 50 | Privacy settings | Who sees the number, last seen, photo; who may call or invite; the blocked list | Ghost mode, and Block on a person; no list, no settings page | yes: `setUserPrivacySettingRules`, `getBlockedMessageSenders` | M | none | B |
| 51 | Devices | See where you are logged in, end a session, link a device by QR | None in the page (`confirm_qr` is for tests) | yes: `getActiveSessions`, `terminateSession` | S | none | B |
| 52 | Your own name, username, number, birthday, colour | Edit profile | Photo and bio only | yes: `setName`, `setUsername` | S | colours and status: Premium | C |
| 53 | Two-step password, login e-mail, passkeys | Set, change, recover | Entering the password works. A login that asks for an e-mail code fails with a wrong text, "Create your Telegram account in an official app first" (`lib.rs`); "Log in by passkey" only says it cannot | yes: `setPassword`, `checkAuthenticationEmailCode` | M | care: a mistake locks the account | C |
| 54 | App lock | A PIN or fingerprint to open the app | None | not needed; `setDatabaseEncryptionKey` could lock the files too | M | none | B |
| 55 | Chat backgrounds, themes, text size | Wallpapers, colours, big text, night mode by itself | Day and Night by hand, one background (`main.ts`, `theme`) | yes for the shared ones: `setChatBackground`, `setChatTheme` | M | none | B |
| 56 | Storage and automatic download | How much space, clear by chat, what loads by itself and where | None: photos up to a fixed size load by themselves, nothing is ever cleared | yes: `getStorageStatistics`, `optimizeStorage` | M | none | B |
| 57 | Secret chats | Start one, compare keys | Existing ones open; none can be started | yes: `createNewSecretChat` | S | Telegram's terms forbid keeping what destroys itself, which we do | C |
| 58 | Proxy | SOCKS, HTTP, MTProto; `t.me/proxy` links | None; the page can say "Connecting to proxy" but nothing sets one | yes: `addProxy` | S | our TDLib is patched to reach Telegram only: check the two together. Important where Telegram is blocked | C |
| 59 | The app in other languages, and for screen readers | Dozens of languages | Ukrainian for the whole page (made by a machine, to be read by a speaker); with the core's sentences and the notifications; what a server writes stays as it is: `languages.md` | not needed | L | a translator for each language | B |
| 60 | Save a chat to files | Export a chat or the whole account | None | history only; the files are ours to write | M | none | D |
| 61 | Viewer and phone extras | True full screen, volume, picture in picture, share into the app from others, home-screen shortcuts | None of these; zoom, speed and seeking are there | not needed | M | a phone for the sharing part | B |

## Not in this list, and why

- **The News tab and Dictator** (December 2026). TDLib 1.8.71 has no function
  for a news feed, so it needs a newer TDLib first; Dictator is a macOS app.
  At its start News was for Premium only, by the press reports.
- **Business tools** (greeting and away messages, opening hours, quick
  replies), **the TON wallet, gift auctions, bot making, paid channel
  messages.** TDLib has them; hardly anyone uses them daily. Ask if wanted.
- **Sponsored messages.** Left out on purpose today. See the next section.

## Telegram's rules

From <https://core.telegram.org/api/terms>, read on 2026-12-22. These are
about what we already have, and the owner should know them:

- 1.4 forbids interfering with "the basic functionality": it names ghost mode,
  hiding online and typing, and keeping self-destructing content. We do all
  three.
- 3.3 asks an app that shows channels to support official sponsored messages.
  We show none.
- 1.5 forbids training AI on Telegram's data. Items 36 to 38 use Telegram's
  own AI and train nothing.
- 4.2: an app that is told and does not change within 10 days loses its access.

## Already there

So that nobody lists these as missing (`ayugram-comparison.md`, of 12
December, is out of date on several): joining by link and username, polls and
quizzes, live locations, contacts, forum topics and comments (reading and
writing), scheduled and silent sending, "typing…", link cards, paste and drop
of files, albums with captions, sticker search, "forwarded from" and its jump,
"Messages from", copy link, photo history, own bio and photos, stories seen
unseen, downloading whole chats, an app tray with "open at login", and the
player with speed.

## What was tried on the real network, and what was not

Of items 28, 30 to 35, 39 to 41, 44 and 49, built on 22 and 23 December 2026.
"Mock" is the made-up network the page is tested against.

**On the mock only, on purpose**: they cost money, need Premium, or need
somebody else's bot or channel.

- Checklists (39): making one needs Premium, so no test account can send one.
- Gifts, bills, giveaways and paid media (41): each costs money to send. The
  cards show them and pay nothing.
- A shared story's card (41): the app cannot share a story into a chat, so no
  test account can send one with it.
- A bot's buttons that pay, open a page or start its small app (44).

- A bot's buttons at all (44): @BotFather shows none to an account without
  bots, and no bot was made or asked for this.
- A long post read whole (40): none was found among some 600 newest posts of
  four public channels.
- Public posts by words (34): Telegram answers `PREMIUM_ACCOUNT_REQUIRED` to
  an account without Premium, on the first search. The app says so and points
  to hashtags.

**On real test accounts too**: 28, 31, 32, 35, a link's card left out, above
the text, big or small (30), who read a message in a private chat and in a
group (33), the search by kind and day, the calendar and public posts by a
hashtag (34), adding an option, who voted and a poll with pictures (39), a
page read in the app (40), @BotFather's Start, command menu and answer to
`/help` (44), a message's effect, a die and a reaction's animation (49).

**Not checked:**

- Videos that start at once (9) in the Android app: written, but not tried on
  a phone, which was out of reach. On the mock it passed in the Linux app and
  in the website (Chromium, at desktop and phone size).

## If the owner has no preference

A first round that is small and felt every day: 14, 4, 11, 16, 15, 28, 31, 51
(all S), then 1, 2, 3, 44 and 9 (M). Calls (42) are the biggest single gap and
the biggest single job; they should start with a trial of the library.
