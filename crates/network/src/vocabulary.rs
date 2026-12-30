//! What a network can do, by name: one stable string per capability, for
//! the page's feature list (`featuresOf` in `web/src/networks.ts`, to be
//! generated from here), the scenarios' `@needs:<capability>` tags and the
//! test reports.
//!
//! [`Capabilities::of`] reads them off a network: a capability trait's name
//! when its accessor answers `Some`, a behaviour's name when the network
//! says it has it. Names are camelCase; where the page already has a name
//! (its `FEATURES`), it is that name. Never rename one: tags and the page
//! use them.
//!
//! | name | from | page feature |
//! |---|---|---|
//! | `edit` | [`Edits`](crate::Edits) | |
//! | `delete` | [`Deletes`](crate::Deletes) | |
//! | `deleteForAll` | [`Deletes::for_all`](crate::Deletes::for_all) | |
//! | `deleteChat` | [`DeleteChats`](crate::DeleteChats) | yes |
//! | `forward` | [`Forwards`](crate::Forwards) | |
//! | `resend` | [`Resend`](crate::Resend) | |
//! | `albums` | [`Albums`](crate::Albums) | |
//! | `typing` | [`Typing`](crate::Typing) | |
//! | `presence` | [`OnlineStatus`](crate::OnlineStatus) | |
//! | `ownStatus` | [`OnlineStatus::statuses`](crate::OnlineStatus::statuses) not empty | yes |
//! | `ownNote` | [`OnlineStatus::notes`](crate::OnlineStatus::notes) | yes |
//! | `pinMessages` | [`MessagePins`](crate::MessagePins) | |
//! | `pinChats` | [`PinChats`](crate::PinChats) | yes |
//! | `archive` | [`Archive`](crate::Archive) | yes |
//! | `mute` | [`Mute`](crate::Mute) | yes |
//! | `muteFor` | [`Mute::for_a_time`](crate::Mute::for_a_time) | yes |
//! | `noticeLevels` | [`Mute::levels`](crate::Mute::levels) not empty | yes |
//! | `markUnread` | [`MarkUnread`](crate::MarkUnread) | yes |
//! | `privateReading` | [`PrivateReading`](crate::PrivateReading) | yes |
//! | `privateReadingSync` | [`PrivateReading::syncs`](crate::PrivateReading::syncs) | yes |
//! | `autoDelete` | [`AutoDelete`](crate::AutoDelete) | yes |
//! | `search` | [`Search`](crate::Search) | yes |
//! | `wholeSearch` | [`Search::whole`](crate::Search::whole) | yes |
//! | `searchOnEnter` | [`Search::on_enter`](crate::Search::on_enter) | yes |
//! | `jump` | [`Jump`](crate::Jump) | |
//! | `polls` | [`Polls`](crate::Polls) | yes |
//! | `quizzes` | [`Polls::quizzes`](crate::Polls::quizzes) | |
//! | `explainQuizzes` | [`Polls::explains`](crate::Polls::explains) | |
//! | `closePolls` | [`Polls::closes`](crate::Polls::closes) | |
//! | `locations` | [`Locations`](crate::Locations) | yes |
//! | `liveLocations` | [`LiveLocations`](crate::LiveLocations) | yes |
//! | `contacts` | [`Contacts`](crate::Contacts) | yes |
//! | `scheduled` | [`Scheduling`](crate::Scheduling) | yes |
//! | `stickers` | [`Stickers`](crate::Stickers) | yes |
//! | `stickerPacks` | [`Stickers::public_packs`](crate::Stickers::public_packs) | |
//! | `customEmoji` | [`CustomEmojis`](crate::CustomEmojis) | |
//! | `emojiPacks` | [`CustomEmojis::has_packs`](crate::CustomEmojis::has_packs) | yes |
//! | `forums` | [`Forums`](crate::Forums) | |
//! | `startThreads` | [`Forums::starts_threads`](crate::Forums::starts_threads) | yes |
//! | `mentionsInbox` | [`MentionsInbox`](crate::MentionsInbox) | yes |
//! | `keepMessages` | [`KeptMessages`](crate::KeptMessages) | yes |
//! | `personNotes` | [`PersonNotes`](crate::PersonNotes) | yes |
//! | `ownNames` | [`OwnNames`](crate::OwnNames) | yes |
//! | `groupEvents` | [`GroupEvents`](crate::GroupEvents) | yes |
//! | `makeEvents` | [`GroupEvents::makes_events`](crate::GroupEvents::makes_events) | yes |
//! | `communities` | [`Communities`](crate::Communities) | yes |
//! | `quickReplies` | [`QuickReplies`](crate::QuickReplies) | yes |
//! | `comments` | [`Comments`](crate::Comments) | |
//! | `join` | [`Joining::public_channels`](crate::Joining::public_channels) | |
//! | `invites` | [`Joining`](crate::Joining) | yes |
//! | `inviteMembers` | [`Joining::invites_members`](crate::Joining::invites_members) | yes |
//! | `groupAdmin` | [`GroupAdmin`](crate::GroupAdmin) | yes |
//! | `groupMembers` | [`GroupMembers`](crate::GroupMembers) | yes |
//! | `profile` | [`Profiles`](crate::Profiles) | yes |
//! | `savedMessages` | [`SavedMessages`](crate::SavedMessages) | yes |
//! | `savedTopics` | [`SavedTopics`](crate::SavedTopics) | yes |
//! | `linkMedia` | [`LinkDownloads`](crate::LinkDownloads) | |
//! | `backup` | [`Backup`](crate::Backup) | |
//! | `firstMessage` | [`Backfill`](crate::Backfill) | yes |
//! | `translate` | [`Translate`](crate::Translate) | |
//! | `details` | [`Details`](crate::Details) | |
//! | `kept` | [`DeletedMessages`](crate::DeletedMessages) | yes |
//! | `secretMedia` | [`SecretMedia`](crate::SecretMedia) | |
//! | `listened` | [`Listened`](crate::Listened) | |
//! | `approveLogin` | [`ApproveLogin`](crate::ApproveLogin) | yes |
//! | `cloneLogin` | [`CloneLogin`](crate::CloneLogin) | |
//! | `people` | [`People`](crate::People) | yes |
//! | `blocking` | [`People::blocks`](crate::People::blocks) | |
//! | `matchContacts` | [`MatchContacts`](crate::MatchContacts) | yes |
//! | `profilePhotos` | [`ProfilePhotos`](crate::ProfilePhotos) | yes |
//! | `ownPhotos` | [`OwnPhotos`](crate::OwnPhotos) | yes |
//! | `ownBio` | [`OwnBio`](crate::OwnBio) | yes |
//! | `carrierTexts` | [`CarrierTexts`](crate::CarrierTexts) | yes |
//! | `simCards` | [`SimCards`](crate::SimCards) | yes |
//! | `phoneBook` | [`PhoneBook`](crate::PhoneBook) | yes |
//! | `topPeople` | [`TopPeople`](crate::TopPeople) | yes |
//! | `speechToText` | [`SpeechToText`](crate::SpeechToText) | yes |
//! | `writeRules` | [`WriteRules`](crate::WriteRules) | yes |
//! | `moderation` | [`Moderation`](crate::Moderation) | yes |
//! | `groupRules` | [`Moderation::rules`](crate::Moderation::rules) | yes |
//! | `groupModeration` | [`Moderation::moderates_groups`](crate::Moderation::moderates_groups) | no |
//! | `topicRules` | [`Moderation::rules_of_topics`](crate::Moderation::rules_of_topics) | yes |
//! | `slowMode` | [`Moderation::slows`](crate::Moderation::slows) | yes |
//! | `kindRights` | [`Moderation::refuses_kinds`](crate::Moderation::refuses_kinds) | |
//! | `limitMembers` | [`Moderation::limits_members`](crate::Moderation::limits_members) | yes |
//! | `adminRights` | [`Moderation::chooses_rights`](crate::Moderation::chooses_rights) | yes |
//! | `memberTags` | [`Moderation::tags_members`](crate::Moderation::tags_members) | yes |
//! | `adminLog` | [`Moderation::logs_admins`](crate::Moderation::logs_admins) | yes |
//! | `manyLinks` | [`InviteLinks::many_links`](crate::InviteLinks::many_links) | yes |
//! | `changeLinks` | [`InviteLinks::changes_links`](crate::InviteLinks::changes_links) | yes |
//! | `newChannel` | [`Joining::makes_channels`](crate::Joining::makes_channels) | yes |
//! | `channelInvites` | [`Joining::channel_invites`](crate::Joining::channel_invites) | |
//! | `channelAdmins` | [`Joining::channel_admins`](crate::Joining::channel_admins) | |
//! | `channelMedia` | [`Joining::channel_media`](crate::Joining::channel_media) | |
//! | `members` | [`Members`](crate::Members) | yes |
//! | `editChat` | [`EditChat`](crate::EditChat) | yes |
//! | `inviteLinks` | [`InviteLinks`](crate::InviteLinks) | yes |
//! | `clearHistory` | [`ClearHistory`](crate::ClearHistory) | yes |
//! | `editCaption` | [`Edits::captions`](crate::Edits::captions) | no |
//! | `clearForAll` | [`ClearHistory::for_everyone`](crate::ClearHistory::for_everyone) | no |
//! | `editFolders` | [`EditFolders`](crate::EditFolders) | yes |
//! | `folderKinds` | [`EditFolders::takes_kinds`](crate::EditFolders::takes_kinds) | yes |
//! | `shareFolders` | [`EditFolders::shares`](crate::EditFolders::shares) | yes |
//! | `related` | [`Related`](crate::Related) | yes |
//! | `orderPins` | [`PinChats::orders`](crate::PinChats::orders) | yes |
//! | `runForums` | [`RunForums`](crate::RunForums) | yes |
//! | `manageTopics` | [`Forums::manages`](crate::Forums::manages) | yes |
//! | `stories` | [`Stories`](crate::Stories) | yes |
//! | `storyNews` | [`Stories::tells_of_stories`](crate::Stories::tells_of_stories) | no |
//! | `postStories` | [`OwnStories`](crate::OwnStories) | yes |
//! | `undoStoryReaction` | [`Stories::undoes_reactions`](crate::Stories::undoes_reactions) | yes |
//! | `posts` | [`Posts`](crate::Posts) | yes |
//! | `unseenMentions` | `UnseenKind::Mention` in [`Unseen`](crate::Unseen) | yes |
//! | `unseenReactions` | `UnseenKind::Reaction` in [`Unseen`](crate::Unseen) | yes |
//! | `suggestMentions` | [`NamePeople`](crate::NamePeople) | yes |
//! | `hashtags` | [`Hashtags`](crate::Hashtags) | yes |
//! | `whoReacted` | [`WhoReacted`](crate::WhoReacted) | yes |
//! | `quickReaction` | [`QuickReaction`](crate::QuickReaction) | yes |
//! | `anyReaction` | [`Network::any_reaction`] | yes |
//! | `streaming` | [`Streaming`](crate::Streaming) | yes |
//! | `gifs` | [`Gifs`](crate::Gifs) | yes |
//! | `saveGifs` | [`Gifs::saves`](crate::Gifs::saves) | yes |
//! | `quoteReplies` | [`Network::quotes_parts`] | yes |
//! | `replyElsewhere` | [`Network::replies_elsewhere`] | yes |
//! | `devices` | [`Devices`](crate::Devices) | yes |
//! | `ownDetails` | [`OwnProfile`](crate::OwnProfile) | yes |
//! | `moreDetails` | [`OwnProfile::more_details`](crate::OwnProfile::more_details) | |
//! | `ownUsername` | [`OwnProfile::own_username`](crate::OwnProfile::own_username) | |
//! | `privacy` | [`Privacy`](crate::Privacy) | yes |
//! | `privacyNames` | [`Privacy::names_people`](crate::Privacy::names_people) | |
//! | `blockedList` | [`BlockedList`](crate::BlockedList) | yes |
//! | `reportSpam` | [`SpamReports`](crate::SpamReports) | yes |
//! | `newChatTimer` | [`AutoDelete::new_chats`](crate::AutoDelete::new_chats) | yes |
//! | `storage` | [`Storage`](crate::Storage) | yes |
//! | `secretChats` | [`SecretChats`](crate::SecretChats) | yes |
//! | `chatKeys` | [`ChatKeys`](crate::ChatKeys) | yes |
//! | `proxy` | [`Proxies`](crate::Proxies) | yes |
//! | `accountPassword` | [`AccountPassword`](crate::AccountPassword) | yes |
//! | `passkeys` | [`Passkeys`](crate::Passkeys) | yes |
//! | `chatThemes` | [`ChatThemes`](crate::ChatThemes) | yes |
//! | `replaceMedia` | [`Edits::replaces_media`](crate::Edits::replaces_media) | yes |
//! | `hideForwardSender` | [`Forwards::hides_sender`](crate::Forwards::hides_sender) | yes |
//! | `hideForwardCaption` | [`Forwards::hides_caption`](crate::Forwards::hides_caption) | yes |
//! | `manyPins` | [`MessagePins::many_pins`](crate::MessagePins::many_pins) | yes |
//! | `pinNotice` | [`MessagePins::pin_notice`](crate::MessagePins::pin_notice) | yes |
//! | `searchFilters` | [`Search::search_filters`](crate::Search::search_filters) | yes |
//! | `publicPosts` | [`Search::public_posts`](crate::Search::public_posts) | yes |
//! | `jumpToDate` | [`Jump::by_date`](crate::Jump::by_date) | yes |
//! | `openPolls` | [`Polls::open_polls`](crate::Polls::open_polls) | yes |
//! | `pollPhotos` | [`Polls::poll_photos`](crate::Polls::poll_photos) | yes |
//! | `bots` | [`Bots`](crate::Bots) | yes |
//! | `startBots` | [`Bots::starts`](crate::Bots::starts) | |
//! | `runCommands` | [`Bots::runs_commands`](crate::Bots::runs_commands) | yes |
//! | `readBy` | [`Readers`](crate::Readers) | yes |
//! | `starMessages` | [`Stars`](crate::Stars) | yes |
//! | `linkCard` | [`LinkCards`](crate::LinkCards) | yes |
//! | `linkCardLayout` | [`LinkCards::layouts`](crate::LinkCards::layouts) | yes |
//! | `checklists` | [`Checklists`](crate::Checklists) | yes |
//! | `messageEffects` | [`Effects`](crate::Effects) | yes |
//! | `articles` | [`Articles`](crate::Articles) | yes |
//! | `mediaCover` | [`Network::covers_media`] | yes |
//! | `viewOnce` | [`Network::view_once`] | yes |
//! | `mediaTimer` | [`Network::media_timer`] | yes |
//! | `dice` | [`Network::dice`] | yes |
//! | `silent` | [`Network::sends_silently`] | yes |
//! | `serviceLines` | [`Network::tells_service`] | no |
//! | `talk` | [`Network::proves_talk`] | yes |
//! | `ghost` | [`Network::ghost`] | yes |
//! | `photos` | `MediaKind::Photo` in [`Network::sendable`] | yes |
//! | `files` | `MediaKind::Document` in [`Network::sendable`] | yes |
//! | `pictureFiles` | `files`, and [`Network::pictures_as_files`](crate::Network::pictures_as_files) | yes |
//! | `voice` | `MediaKind::Voice` in [`Network::sendable`] | yes |
//! | `roundVideo` | `MediaKind::VideoNote` in [`Network::sendable`] | yes |
//! | `push` | [`Network::pushes`] | |
//! | `news` | [`Network::has_news`] | |
//! | `nativePush` | [`Network::fcm_sender`] is `Some` | |
//! | `pushContent` | [`Network::push_content`] | |
//! | `readPush` | [`Network::read_push`] | |
//! | `readReceipts` | [`Network::read_receipts`] | |
//! | `deliveryReceipts` | [`Network::delivery_receipts`] | |
//! | `recordingStatus` | [`Typing`](crate::Typing) and [`Network::recording_status`] | |
//! | `groups` | [`Network::groups`] | |
//! | `mentions` | [`Network::mentions`] | |
//! | `requests` | [`Requests`](crate::Requests) | yes |
//! | `formatting` | [`Network::formatting`] | |
//! | `spoilers` | [`Network::spoilers`] | |
//! | `draftSync` | [`Network::draft_sync`] | |
//! | `largeFiles` | [`Network::upload_limit`] at least [`LARGE_FILE`] | |
//! | `loginQr` | `LoginKind::Qr` in [`Network::login_kinds`] | |
//! | `loginCode` | `LoginKind::Code` in [`Network::login_kinds`] | |
//! | `loginPairCode` | `LoginKind::PairCode` in [`Network::login_kinds`] | |
//! | `loginPassword` | `LoginKind::Password` in [`Network::login_kinds`] | |
//! | `loginWindow` | `LoginKind::Window` in [`Network::login_kinds`] | |
//! | `loginKeys` | `LoginKind::Keys` in [`Network::login_kinds`] | |
//!
//! Some names are not the network's but the test run's ([`TEST_ONLY`]):
//! `secondSession` (the run has a second session of A, "A elsewhere"),
//! `thirdAccount` (the run has a third account, for strangers),
//! `peerOffline` (B going offline takes all of B offline: no other device
//! of B's stays online to receive for it, as a WhatsApp account's phone
//! does), `customEmojiText` (the run is configured with a text B can
//! send that carries a custom emoji, the alias `:test-custom-emoji:`; on
//! Telegram only a Premium account can send one), `chatTimer` (B can set the
//! chat's timer for new messages), `deleteForBoth` (the
//! network can delete a chat for B too, which only a chat's row says:
//! `can_delete_for_all`), `spareLogin` (the run may lose a session of A: it
//! can make a spare one, or `allow_logout`), `loginPhone` (the run knows a
//! number to log in by), `loginEmail` (the account of that number, or another,
//! logs in by a code sent to an e-mail address), `mediaCaptions` (words sent
//! with a photo stay with it; Instagram sends them as a message of their own),
//! `chatTimer` (B can set the chat's timer in the test), `albumMessages` (each
//! photo of an album is a message of its own) and `mixedFiles` (one message
//! can hold files of different kinds). The network-half
//! configuration adds them (`peer::NetworkRun`), never
//! [`Capabilities::of`].
//!
//! What every network has (the core trait: chat list, history, text,
//! replies, reactions, files, read, push address) has no name: a scenario
//! that needs only the core runs everywhere.

use std::collections::BTreeSet;

use crm_chat_core::{MediaKind, UnseenKind};

use crate::{LoginKind, Moderation, Network, LARGE_FILE};

pub const EDIT: &str = "edit";
pub const DELETE: &str = "delete";
pub const DELETE_FOR_ALL: &str = "deleteForAll";
pub const DELETE_CHAT: &str = "deleteChat";
pub const FORWARD: &str = "forward";
pub const RESEND: &str = "resend";
pub const ALBUMS: &str = "albums";
pub const TYPING: &str = "typing";
pub const PRESENCE: &str = "presence";
pub const OWN_STATUS: &str = "ownStatus";
pub const OWN_NOTE: &str = "ownNote";
pub const PIN_MESSAGES: &str = "pinMessages";
pub const PIN_CHATS: &str = "pinChats";
pub const ARCHIVE: &str = "archive";
pub const MUTE: &str = "mute";
pub const MUTE_FOR: &str = "muteFor";
pub const NOTICE_LEVELS: &str = "noticeLevels";
pub const MARK_UNREAD: &str = "markUnread";
pub const PRIVATE_READING: &str = "privateReading";
pub const PRIVATE_READING_SYNC: &str = "privateReadingSync";
pub const AUTO_DELETE: &str = "autoDelete";
pub const SEARCH: &str = "search";
pub const WHOLE_SEARCH: &str = "wholeSearch";
pub const SEARCH_ON_ENTER: &str = "searchOnEnter";
pub const JUMP: &str = "jump";
pub const POLLS: &str = "polls";
pub const QUIZZES: &str = "quizzes";
pub const EXPLAIN_QUIZZES: &str = "explainQuizzes";
pub const CLOSE_POLLS: &str = "closePolls";
pub const LOCATIONS: &str = "locations";
pub const LIVE_LOCATIONS: &str = "liveLocations";
pub const CONTACTS: &str = "contacts";
pub const SCHEDULED: &str = "scheduled";
pub const STICKERS: &str = "stickers";
pub const STICKER_PACKS: &str = "stickerPacks";
pub const CUSTOM_EMOJI: &str = "customEmoji";
pub const EMOJI_PACKS: &str = "emojiPacks";
pub const FORUMS: &str = "forums";
pub const START_THREADS: &str = "startThreads";
pub const MENTIONS_INBOX: &str = "mentionsInbox";
pub const KEEP_MESSAGES: &str = "keepMessages";
pub const PERSON_NOTES: &str = "personNotes";
pub const OWN_NAMES: &str = "ownNames";
pub const GROUP_EVENTS: &str = "groupEvents";
pub const MAKE_EVENTS: &str = "makeEvents";
pub const COMMUNITIES: &str = "communities";
pub const QUICK_REPLIES: &str = "quickReplies";
pub const COMMENTS: &str = "comments";
pub const JOIN: &str = "join";
pub const INVITES: &str = "invites";
pub const INVITE_MEMBERS: &str = "inviteMembers";
pub const GROUP_ADMIN: &str = "groupAdmin";
pub const PROFILE: &str = "profile";
pub const SAVED_MESSAGES: &str = "savedMessages";
pub const SAVED_TOPICS: &str = "savedTopics";
pub const LINK_MEDIA: &str = "linkMedia";
pub const BACKUP: &str = "backup";
pub const FIRST_MESSAGE: &str = "firstMessage";
pub const TRANSLATE: &str = "translate";
pub const DETAILS: &str = "details";
pub const KEPT: &str = "kept";
pub const SECRET_MEDIA: &str = "secretMedia";
pub const LISTENED: &str = "listened";
pub const APPROVE_LOGIN: &str = "approveLogin";
pub const CLONE_LOGIN: &str = "cloneLogin";
pub const PEOPLE: &str = "people";
pub const BLOCKING: &str = "blocking";
pub const MATCH_CONTACTS: &str = "matchContacts";
pub const PROFILE_PHOTOS: &str = "profilePhotos";
pub const OWN_PHOTOS: &str = "ownPhotos";
pub const OWN_BIO: &str = "ownBio";
pub const GROUP_MEMBERS: &str = "groupMembers";
pub const CARRIER_TEXTS: &str = "carrierTexts";
pub const SIM_CARDS: &str = "simCards";
pub const PHONE_BOOK: &str = "phoneBook";
pub const TOP_PEOPLE: &str = "topPeople";
pub const SPEECH_TO_TEXT: &str = "speechToText";
pub const WRITE_RULES: &str = "writeRules";
pub const MODERATION: &str = "moderation";
pub const GROUP_RULES: &str = "groupRules";
pub const TOPIC_RULES: &str = "topicRules";
pub const GROUP_MODERATION: &str = "groupModeration";
pub const SLOW_MODE: &str = "slowMode";
pub const KIND_RIGHTS: &str = "kindRights";
pub const LIMIT_MEMBERS: &str = "limitMembers";
pub const ADMIN_RIGHTS: &str = "adminRights";
pub const MEMBER_TAGS: &str = "memberTags";
pub const ADMIN_LOG: &str = "adminLog";
pub const MANY_LINKS: &str = "manyLinks";
pub const NEW_CHANNEL: &str = "newChannel";
pub const CHANNEL_INVITES: &str = "channelInvites";
pub const CHANNEL_ADMINS: &str = "channelAdmins";
pub const CHANNEL_MEDIA: &str = "channelMedia";
pub const MEMBERS: &str = "members";
pub const EDIT_CHAT: &str = "editChat";
pub const INVITE_LINKS: &str = "inviteLinks";
pub const CLEAR_HISTORY: &str = "clearHistory";
pub const CLEAR_FOR_ALL: &str = "clearForAll";
pub const EDIT_CAPTION: &str = "editCaption";
pub const EDIT_FOLDERS: &str = "editFolders";
pub const FOLDER_KINDS: &str = "folderKinds";
pub const SHARE_FOLDERS: &str = "shareFolders";
pub const RELATED: &str = "related";
pub const ORDER_PINS: &str = "orderPins";
pub const MANAGE_TOPICS: &str = "manageTopics";
pub const RUN_FORUMS: &str = "runForums";
pub const CHANGE_LINKS: &str = "changeLinks";
pub const STORIES: &str = "stories";
pub const STORY_NEWS: &str = "storyNews";
pub const POST_STORIES: &str = "postStories";
pub const UNDO_STORY_REACTION: &str = "undoStoryReaction";
pub const POSTS: &str = "posts";
pub const UNSEEN_MENTIONS: &str = "unseenMentions";
pub const UNSEEN_REACTIONS: &str = "unseenReactions";
pub const SUGGEST_MENTIONS: &str = "suggestMentions";
pub const HASHTAGS: &str = "hashtags";
pub const WHO_REACTED: &str = "whoReacted";
pub const QUICK_REACTION: &str = "quickReaction";
pub const ANY_REACTION: &str = "anyReaction";
pub const STREAMING: &str = "streaming";
pub const GIFS: &str = "gifs";
pub const SAVE_GIFS: &str = "saveGifs";
pub const QUOTE_REPLIES: &str = "quoteReplies";
pub const REPLY_ELSEWHERE: &str = "replyElsewhere";
pub const DEVICES: &str = "devices";
pub const OWN_DETAILS: &str = "ownDetails";
pub const MORE_DETAILS: &str = "moreDetails";
pub const OWN_USERNAME: &str = "ownUsername";
pub const PRIVACY: &str = "privacy";
pub const PRIVACY_NAMES: &str = "privacyNames";
pub const BLOCKED_LIST: &str = "blockedList";
pub const REPORT_SPAM: &str = "reportSpam";
pub const NEW_CHAT_TIMER: &str = "newChatTimer";
pub const STORAGE: &str = "storage";
pub const SECRET_CHATS: &str = "secretChats";
pub const CHAT_KEYS: &str = "chatKeys";
pub const PROXY: &str = "proxy";
pub const ACCOUNT_PASSWORD: &str = "accountPassword";
pub const PASSKEYS: &str = "passkeys";
pub const CHAT_THEMES: &str = "chatThemes";
pub const REPLACE_MEDIA: &str = "replaceMedia";
pub const HIDE_FORWARD_SENDER: &str = "hideForwardSender";
pub const HIDE_FORWARD_CAPTION: &str = "hideForwardCaption";
pub const MANY_PINS: &str = "manyPins";
pub const PIN_NOTICE: &str = "pinNotice";
pub const SEARCH_FILTERS: &str = "searchFilters";
pub const PUBLIC_POSTS: &str = "publicPosts";
pub const JUMP_TO_DATE: &str = "jumpToDate";
pub const OPEN_POLLS: &str = "openPolls";
pub const POLL_PHOTOS: &str = "pollPhotos";
pub const BOTS: &str = "bots";
pub const START_BOTS: &str = "startBots";
pub const RUN_COMMANDS: &str = "runCommands";
pub const READ_BY: &str = "readBy";
pub const STAR_MESSAGES: &str = "starMessages";
pub const LINK_CARD: &str = "linkCard";
pub const LINK_CARD_LAYOUT: &str = "linkCardLayout";
pub const CHECKLISTS: &str = "checklists";
pub const MESSAGE_EFFECTS: &str = "messageEffects";
pub const ARTICLES: &str = "articles";
pub const MEDIA_COVER: &str = "mediaCover";
pub const VIEW_ONCE: &str = "viewOnce";
/// The text of a message to be seen once that the network gives to the
/// phone alone (WhatsApp: no linked device gets one).
pub const VIEW_ONCE_ON_PHONE: &str = "View once: open it on your phone";
pub const MEDIA_TIMER: &str = "mediaTimer";
pub const DICE: &str = "dice";
pub const SILENT: &str = "silent";
pub const SERVICE_LINES: &str = "serviceLines";
/// Whether a private chat was ever answered can be found out
/// ([`Network::talk`](crate::Network::talk)).
pub const TALK: &str = "talk";
pub const GHOST: &str = "ghost";
pub const HIDE_ONLINE: &str = "hideOnline";
pub const PHOTOS: &str = "photos";
pub const FILES: &str = "files";
/// A photo or a video can go as a file, which is another thing there than a
/// picture.
pub const PICTURE_FILES: &str = "pictureFiles";
pub const VOICE: &str = "voice";
pub const ROUND_VIDEO: &str = "roundVideo";
pub const PUSH: &str = "push";
pub const NEWS: &str = "news";
pub const NATIVE_PUSH: &str = "nativePush";
pub const PUSH_CONTENT: &str = "pushContent";
pub const READ_PUSH: &str = "readPush";
pub const READ_RECEIPTS: &str = "readReceipts";
pub const DELIVERY_RECEIPTS: &str = "deliveryReceipts";
pub const RECORDING_STATUS: &str = "recordingStatus";
pub const GROUPS: &str = "groups";
pub const MENTIONS: &str = "mentions";
pub const REQUESTS: &str = "requests";
pub const FORMATTING: &str = "formatting";
pub const SPOILERS: &str = "spoilers";
pub const DRAFT_SYNC: &str = "draftSync";
pub const LARGE_FILES: &str = "largeFiles";
pub const LOGIN_QR: &str = "loginQr";
pub const LOGIN_CODE: &str = "loginCode";
pub const LOGIN_PAIR_CODE: &str = "loginPairCode";
pub const LOGIN_PASSWORD: &str = "loginPassword";
pub const LOGIN_WINDOW: &str = "loginWindow";
pub const LOGIN_KEYS: &str = "loginKeys";

/// Test-only: the run has a second session of A ("A elsewhere").
pub const SECOND_SESSION: &str = "secondSession";
/// Test-only: the run has a third account (a stranger to A).
pub const THIRD_ACCOUNT: &str = "thirdAccount";
/// Test-only: B going offline takes all of B offline (no other device of
/// B's receives meanwhile).
pub const PEER_OFFLINE: &str = "peerOffline";
/// Test-only: the run is configured with a text B can send that carries a
/// custom emoji (`:test-custom-emoji:`); on Telegram B needs Premium.
pub const CUSTOM_EMOJI_TEXT: &str = "customEmojiText";
/// Test-only: the network can delete the chat with B for B too.
pub const DELETE_FOR_BOTH: &str = "deleteForBoth";
/// Test-only: the run may lose a session of A (a spare one it can make, or
/// its own when the configuration allows that).
pub const SPARE_LOGIN: &str = "spareLogin";
/// Test-only: the run is configured with a phone number to log in by.
pub const LOGIN_PHONE: &str = "loginPhone";
/// Test-only: the run is configured with an account that logs in by a code
/// sent to an e-mail address, which it first asks for.
pub const LOGIN_EMAIL: &str = "loginEmail";
/// Test-only: words sent with a photo are its caption, not a message of
/// their own.
pub const MEDIA_CAPTIONS: &str = "mediaCaptions";
/// Test-only: B can set the chat's timer for new messages, and a message's
/// own timer shows (`Message::expires`).
pub const CHAT_TIMER: &str = "chatTimer";

/// Test-only: each photo of an album is a message of its own, counted unread.
/// On Discord an album is one message.
pub const ALBUM_MESSAGES: &str = "albumMessages";
/// Test-only: one message can hold files of different kinds.
pub const MIXED_FILES: &str = "mixedFiles";

/// The names a test run adds, never a network.
pub const TEST_ONLY: &[&str] = &[
    SECOND_SESSION,
    THIRD_ACCOUNT,
    PEER_OFFLINE,
    CUSTOM_EMOJI_TEXT,
    CHAT_TIMER,
    DELETE_FOR_BOTH,
    SPARE_LOGIN,
    LOGIN_PHONE,
    LOGIN_EMAIL,
    MEDIA_CAPTIONS,
    ALBUM_MESSAGES,
    MIXED_FILES,
];

/// Every name, in the table's order.
pub const ALL: &[&str] = &[
    EDIT,
    DELETE,
    DELETE_FOR_ALL,
    DELETE_CHAT,
    FORWARD,
    RESEND,
    ALBUMS,
    TYPING,
    PRESENCE,
    OWN_STATUS,
    OWN_NOTE,
    PIN_MESSAGES,
    PIN_CHATS,
    ARCHIVE,
    MUTE,
    MUTE_FOR,
    NOTICE_LEVELS,
    MARK_UNREAD,
    PRIVATE_READING,
    PRIVATE_READING_SYNC,
    AUTO_DELETE,
    SEARCH,
    WHOLE_SEARCH,
    SEARCH_ON_ENTER,
    JUMP,
    POLLS,
    QUIZZES,
    EXPLAIN_QUIZZES,
    CLOSE_POLLS,
    LOCATIONS,
    LIVE_LOCATIONS,
    CONTACTS,
    SCHEDULED,
    STICKERS,
    STICKER_PACKS,
    CUSTOM_EMOJI,
    EMOJI_PACKS,
    FORUMS,
    START_THREADS,
    MENTIONS_INBOX,
    KEEP_MESSAGES,
    PERSON_NOTES,
    GROUP_EVENTS,
    MAKE_EVENTS,
    COMMUNITIES,
    QUICK_REPLIES,
    OWN_NAMES,
    COMMENTS,
    JOIN,
    INVITES,
    INVITE_MEMBERS,
    GROUP_ADMIN,
    PROFILE,
    SAVED_MESSAGES,
    SAVED_TOPICS,
    LINK_MEDIA,
    BACKUP,
    FIRST_MESSAGE,
    TRANSLATE,
    DETAILS,
    KEPT,
    SECRET_MEDIA,
    LISTENED,
    APPROVE_LOGIN,
    CLONE_LOGIN,
    PEOPLE,
    BLOCKING,
    MATCH_CONTACTS,
    PROFILE_PHOTOS,
    OWN_PHOTOS,
    OWN_BIO,
    GROUP_MEMBERS,
    CARRIER_TEXTS,
    SIM_CARDS,
    PHONE_BOOK,
    TOP_PEOPLE,
    SPEECH_TO_TEXT,
    WRITE_RULES,
    MODERATION,
    GROUP_RULES,
    NEW_CHANNEL,
    CHANNEL_INVITES,
    CHANNEL_ADMINS,
    CHANNEL_MEDIA,
    MEMBERS,
    EDIT_CHAT,
    INVITE_LINKS,
    CLEAR_HISTORY,
    EDIT_FOLDERS,
    FOLDER_KINDS,
    SHARE_FOLDERS,
    RELATED,
    ORDER_PINS,
    MANAGE_TOPICS,
    STORIES,
    STORY_NEWS,
    POST_STORIES,
    UNDO_STORY_REACTION,
    POSTS,
    UNSEEN_MENTIONS,
    UNSEEN_REACTIONS,
    SUGGEST_MENTIONS,
    HASHTAGS,
    WHO_REACTED,
    QUICK_REACTION,
    ANY_REACTION,
    STREAMING,
    GIFS,
    SAVE_GIFS,
    QUOTE_REPLIES,
    REPLY_ELSEWHERE,
    DEVICES,
    OWN_DETAILS,
    MORE_DETAILS,
    OWN_USERNAME,
    PRIVACY,
    BLOCKED_LIST,
    REPORT_SPAM,
    NEW_CHAT_TIMER,
    STORAGE,
    SECRET_CHATS,
    CHAT_KEYS,
    PROXY,
    ACCOUNT_PASSWORD,
    PASSKEYS,
    CHAT_THEMES,
    REPLACE_MEDIA,
    HIDE_FORWARD_SENDER,
    HIDE_FORWARD_CAPTION,
    MANY_PINS,
    PIN_NOTICE,
    SEARCH_FILTERS,
    PUBLIC_POSTS,
    JUMP_TO_DATE,
    OPEN_POLLS,
    POLL_PHOTOS,
    BOTS,
    START_BOTS,
    RUN_COMMANDS,
    READ_BY,
    STAR_MESSAGES,
    LINK_CARD,
    LINK_CARD_LAYOUT,
    CHECKLISTS,
    MESSAGE_EFFECTS,
    ARTICLES,
    MEDIA_COVER,
    VIEW_ONCE,
    MEDIA_TIMER,
    DICE,
    SILENT,
    SERVICE_LINES,
    TALK,
    CLEAR_FOR_ALL,
    EDIT_CAPTION,
    SLOW_MODE,
    KIND_RIGHTS,
    PRIVACY_NAMES,
    LIMIT_MEMBERS,
    ADMIN_RIGHTS,
    MEMBER_TAGS,
    ADMIN_LOG,
    MANY_LINKS,
    TOPIC_RULES,
    RUN_FORUMS,
    CHANGE_LINKS,
    GROUP_MODERATION,
    GHOST,
    HIDE_ONLINE,
    PHOTOS,
    FILES,
    PICTURE_FILES,
    VOICE,
    ROUND_VIDEO,
    PUSH,
    NEWS,
    NATIVE_PUSH,
    PUSH_CONTENT,
    READ_PUSH,
    READ_RECEIPTS,
    DELIVERY_RECEIPTS,
    RECORDING_STATUS,
    GROUPS,
    MENTIONS,
    REQUESTS,
    FORMATTING,
    SPOILERS,
    DRAFT_SYNC,
    LARGE_FILES,
    LOGIN_QR,
    LOGIN_CODE,
    LOGIN_PAIR_CODE,
    LOGIN_PASSWORD,
    LOGIN_WINDOW,
    LOGIN_KEYS,
];

/// The page's `FEATURES` (`web/src/networks.ts`), in its order: the names
/// the page's feature list is made of.
pub const PAGE_FEATURES: &[&str] = &[
    POLLS,
    ALBUMS,
    LOCATIONS,
    LIVE_LOCATIONS,
    CONTACTS,
    STICKERS,
    SCHEDULED,
    SILENT,
    ARCHIVE,
    PIN_CHATS,
    MUTE,
    MARK_UNREAD,
    PRIVATE_READING,
    PRIVATE_READING_SYNC,
    SAVED_MESSAGES,
    PHOTOS,
    FILES,
    PICTURE_FILES,
    VOICE,
    ROUND_VIDEO,
    AUTO_DELETE,
    FIRST_MESSAGE,
    GHOST,
    HIDE_ONLINE,
    PRESENCE,
    KEPT,
    SEARCH,
    WHOLE_SEARCH,
    SEARCH_ON_ENTER,
    PROFILE,
    SAVED_TOPICS,
    REQUESTS,
    TALK,
    DELETE_CHAT,
    GROUP_ADMIN,
    PEOPLE,
    MATCH_CONTACTS,
    PROFILE_PHOTOS,
    OWN_PHOTOS,
    OWN_BIO,
    INVITES,
    INVITE_MEMBERS,
    GROUP_MEMBERS,
    CARRIER_TEXTS,
    SIM_CARDS,
    PHONE_BOOK,
    TOP_PEOPLE,
    SPEECH_TO_TEXT,
    WRITE_RULES,
    MODERATION,
    GROUP_RULES,
    NEW_CHANNEL,
    MEMBERS,
    EDIT_CHAT,
    INVITE_LINKS,
    CLEAR_HISTORY,
    EDIT_FOLDERS,
    FOLDER_KINDS,
    SHARE_FOLDERS,
    RELATED,
    ORDER_PINS,
    MANAGE_TOPICS,
    STORIES,
    POST_STORIES,
    UNDO_STORY_REACTION,
    POSTS,
    RESEND,
    UNSEEN_MENTIONS,
    UNSEEN_REACTIONS,
    SUGGEST_MENTIONS,
    HASHTAGS,
    WHO_REACTED,
    QUICK_REACTION,
    ANY_REACTION,
    STREAMING,
    GIFS,
    SAVE_GIFS,
    QUOTE_REPLIES,
    REPLY_ELSEWHERE,
    MUTE_FOR,
    NOTICE_LEVELS,
    EMOJI_PACKS,
    OWN_STATUS,
    OWN_NOTE,
    START_THREADS,
    MENTIONS_INBOX,
    KEEP_MESSAGES,
    PERSON_NOTES,
    GROUP_EVENTS,
    MAKE_EVENTS,
    COMMUNITIES,
    QUICK_REPLIES,
    OWN_NAMES,
    APPROVE_LOGIN,
    DEVICES,
    OWN_DETAILS,
    PRIVACY,
    BLOCKED_LIST,
    REPORT_SPAM,
    NEW_CHAT_TIMER,
    STORAGE,
    SECRET_CHATS,
    CHAT_KEYS,
    PROXY,
    ACCOUNT_PASSWORD,
    PASSKEYS,
    CHAT_THEMES,
    REPLACE_MEDIA,
    HIDE_FORWARD_SENDER,
    HIDE_FORWARD_CAPTION,
    MANY_PINS,
    PIN_NOTICE,
    SEARCH_FILTERS,
    PUBLIC_POSTS,
    JUMP_TO_DATE,
    OPEN_POLLS,
    POLL_PHOTOS,
    BOTS,
    START_BOTS,
    RUN_COMMANDS,
    READ_BY,
    STAR_MESSAGES,
    LINK_CARD,
    LINK_CARD_LAYOUT,
    CHECKLISTS,
    MESSAGE_EFFECTS,
    ARTICLES,
    MEDIA_COVER,
    VIEW_ONCE,
    MEDIA_TIMER,
    DICE,
    SLOW_MODE,
    LIMIT_MEMBERS,
    ADMIN_RIGHTS,
    MEMBER_TAGS,
    ADMIN_LOG,
    MANY_LINKS,
    TOPIC_RULES,
    RUN_FORUMS,
    CHANGE_LINKS,
];

/// The capabilities a network has, by name.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Capabilities(BTreeSet<&'static str>);

impl Capabilities {
    /// What `network` has: read off its accessors and behaviours.
    pub fn of<N: Network + ?Sized>(network: &N) -> Self {
        let sendable = network.sendable();
        let logins = network.login_kinds();
        let unseen = |kind| {
            network
                .unseen_marks()
                .is_some_and(|marks| marks.unseen_kinds().contains(&kind))
        };
        let runs = |ask: &dyn Fn(&dyn Moderation) -> bool| network.moderation().is_some_and(ask);
        let pairs = [
            (EDIT, network.edits().is_some()),
            (DELETE, network.deletes().is_some()),
            (
                DELETE_FOR_ALL,
                network.deletes().is_some_and(|deletes| deletes.for_all()),
            ),
            (DELETE_CHAT, network.delete_chats().is_some()),
            (FORWARD, network.forwards().is_some()),
            (RESEND, network.resending().is_some()),
            (ALBUMS, network.albums().is_some()),
            (TYPING, network.typing().is_some()),
            (PRESENCE, network.online_status().is_some()),
            (
                OWN_STATUS,
                network
                    .online_status()
                    .is_some_and(|status| !status.statuses().is_empty()),
            ),
            (
                OWN_NOTE,
                network.online_status().is_some_and(|status| status.notes()),
            ),
            (PIN_MESSAGES, network.message_pins().is_some()),
            (PIN_CHATS, network.pin_chats().is_some()),
            (ARCHIVE, network.archive().is_some()),
            (MUTE, network.mute().is_some()),
            (
                MUTE_FOR,
                network.mute().is_some_and(|mute| mute.for_a_time()),
            ),
            (
                NOTICE_LEVELS,
                network.mute().is_some_and(|mute| !mute.levels().is_empty()),
            ),
            (MARK_UNREAD, network.mark_unread().is_some()),
            (PRIVATE_READING, network.private_reading().is_some()),
            (
                PRIVATE_READING_SYNC,
                network.private_reading().is_some_and(|quiet| quiet.syncs()),
            ),
            (AUTO_DELETE, network.auto_delete().is_some()),
            (SEARCH, network.search().is_some()),
            (
                WHOLE_SEARCH,
                network.search().is_some_and(|search| search.whole()),
            ),
            (
                SEARCH_ON_ENTER,
                network.search().is_some_and(|search| search.on_enter()),
            ),
            (JUMP, network.jump().is_some()),
            (POLLS, network.polls().is_some()),
            (QUIZZES, network.polls().is_some_and(|p| p.quizzes())),
            (
                EXPLAIN_QUIZZES,
                network.polls().is_some_and(|p| p.explains()),
            ),
            (CLOSE_POLLS, network.polls().is_some_and(|p| p.closes())),
            (LOCATIONS, network.locations().is_some()),
            (LIVE_LOCATIONS, network.live_locations().is_some()),
            (CONTACTS, network.contacts().is_some()),
            (SCHEDULED, network.scheduling().is_some()),
            (STICKERS, network.stickers().is_some()),
            (
                STICKER_PACKS,
                network
                    .stickers()
                    .is_some_and(|stickers| stickers.public_packs()),
            ),
            (CUSTOM_EMOJI, network.custom_emojis().is_some()),
            (
                EMOJI_PACKS,
                network
                    .custom_emojis()
                    .is_some_and(|emoji| emoji.has_packs()),
            ),
            (FORUMS, network.forums().is_some()),
            (
                START_THREADS,
                network
                    .forums()
                    .is_some_and(|forums| forums.starts_threads()),
            ),
            (MENTIONS_INBOX, network.mentions_inbox().is_some()),
            (KEEP_MESSAGES, network.kept().is_some()),
            (PERSON_NOTES, network.person_notes().is_some()),
            (OWN_NAMES, network.own_names().is_some()),
            (GROUP_EVENTS, network.events().is_some()),
            (
                MAKE_EVENTS,
                network.events().is_some_and(|events| events.makes_events()),
            ),
            (COMMUNITIES, network.communities().is_some()),
            (QUICK_REPLIES, network.keeps_replies().is_some()),
            (COMMENTS, network.comments().is_some()),
            (
                JOIN,
                network
                    .joining()
                    .is_some_and(|joining| joining.public_channels()),
            ),
            (INVITES, network.joining().is_some()),
            (
                INVITE_MEMBERS,
                network
                    .joining()
                    .is_some_and(|joining| joining.invites_members()),
            ),
            (GROUP_ADMIN, network.group_admin().is_some()),
            (PROFILE, network.profiles().is_some()),
            (SAVED_MESSAGES, network.saved().is_some()),
            (SAVED_TOPICS, network.saved_topic_list().is_some()),
            (LINK_MEDIA, network.link_downloads().is_some()),
            (BACKUP, network.backups().is_some()),
            (FIRST_MESSAGE, network.backfill().is_some()),
            (TRANSLATE, network.translation().is_some()),
            (DETAILS, network.details().is_some()),
            (KEPT, network.kept_deletes().is_some()),
            (SECRET_MEDIA, network.secret_media().is_some()),
            (LISTENED, network.listened().is_some()),
            (APPROVE_LOGIN, network.approve_login().is_some()),
            (CLONE_LOGIN, network.clone_logins().is_some()),
            (PEOPLE, network.people().is_some()),
            (
                BLOCKING,
                network.people().is_some_and(|people| people.blocks()),
            ),
            (MATCH_CONTACTS, network.match_contact().is_some()),
            (PROFILE_PHOTOS, network.photos_of().is_some()),
            (OWN_PHOTOS, network.own_photos().is_some()),
            (OWN_BIO, network.bio().is_some()),
            (GROUP_MEMBERS, network.member_lists().is_some()),
            (CARRIER_TEXTS, network.carrier_text().is_some()),
            (SIM_CARDS, network.sims().is_some()),
            (PHONE_BOOK, network.address_book().is_some()),
            (TOP_PEOPLE, network.top_people_of().is_some()),
            (SPEECH_TO_TEXT, network.speech().is_some()),
            (WRITE_RULES, network.write_rules().is_some()),
            (MODERATION, network.moderation().is_some()),
            (
                GROUP_RULES,
                network.moderation().is_some_and(|groups| groups.rules()),
            ),
            (
                NEW_CHANNEL,
                network
                    .joining()
                    .is_some_and(|joining| joining.makes_channels()),
            ),
            (
                CHANNEL_INVITES,
                network
                    .joining()
                    .is_some_and(|joining| joining.channel_invites()),
            ),
            (
                CHANNEL_ADMINS,
                network
                    .joining()
                    .is_some_and(|joining| joining.channel_admins()),
            ),
            (
                CHANNEL_MEDIA,
                network
                    .joining()
                    .is_some_and(|joining| joining.channel_media()),
            ),
            (MEMBERS, network.members_of().is_some()),
            (EDIT_CHAT, network.edit_chat().is_some()),
            (INVITE_LINKS, network.invites().is_some()),
            (CLEAR_HISTORY, network.clears_history().is_some()),
            (EDIT_FOLDERS, network.edit_folders().is_some()),
            (
                FOLDER_KINDS,
                network
                    .edit_folders()
                    .is_some_and(|folders| folders.takes_kinds()),
            ),
            (
                SHARE_FOLDERS,
                network
                    .edit_folders()
                    .is_some_and(|folders| folders.shares()),
            ),
            (RELATED, network.related().is_some()),
            (
                ORDER_PINS,
                network.pin_chats().is_some_and(|pins| pins.orders()),
            ),
            (RUN_FORUMS, network.run_forums().is_some()),
            (
                CHANGE_LINKS,
                network
                    .invites()
                    .is_some_and(|links| links.many_links() && links.changes_links()),
            ),
            (
                MANAGE_TOPICS,
                network.forums().is_some_and(|forums| forums.manages()),
            ),
            (STORIES, network.story_feed().is_some()),
            (
                STORY_NEWS,
                network
                    .story_feed()
                    .is_some_and(|stories| stories.tells_of_stories()),
            ),
            (POST_STORIES, network.own_stories().is_some()),
            (
                UNDO_STORY_REACTION,
                network
                    .story_feed()
                    .is_some_and(|stories| stories.undoes_reactions()),
            ),
            (POSTS, network.posts_of().is_some()),
            (UNSEEN_MENTIONS, unseen(UnseenKind::Mention)),
            (UNSEEN_REACTIONS, unseen(UnseenKind::Reaction)),
            (SUGGEST_MENTIONS, network.name_people().is_some()),
            (HASHTAGS, network.known_hashtags().is_some()),
            (WHO_REACTED, network.reactors().is_some()),
            (QUICK_REACTION, network.quick_react().is_some()),
            (ANY_REACTION, network.any_reaction()),
            (STREAMING, network.streaming().is_some()),
            (GIFS, network.gifs().is_some()),
            (SAVE_GIFS, network.gifs().is_some_and(|gifs| gifs.saves())),
            (QUOTE_REPLIES, network.quotes_parts()),
            (REPLY_ELSEWHERE, network.replies_elsewhere()),
            (DEVICES, network.device_list().is_some()),
            (OWN_DETAILS, network.own_profile().is_some()),
            (
                MORE_DETAILS,
                network.own_profile().is_some_and(|own| own.more_details()),
            ),
            (
                OWN_USERNAME,
                network.own_profile().is_some_and(|own| own.own_username()),
            ),
            (PRIVACY, network.privacy_rules().is_some()),
            (
                PRIVACY_NAMES,
                network
                    .privacy_rules()
                    .is_some_and(|rules| rules.names_people()),
            ),
            (BLOCKED_LIST, network.blocked_list().is_some()),
            (REPORT_SPAM, network.spam_reports().is_some()),
            (
                NEW_CHAT_TIMER,
                network.auto_delete().is_some_and(|auto| auto.new_chats()),
            ),
            (STORAGE, network.storage_use().is_some()),
            (SECRET_CHATS, network.secret_chats().is_some()),
            (CHAT_KEYS, network.chat_keys().is_some()),
            (PROXY, network.through_proxies().is_some()),
            (ACCOUNT_PASSWORD, network.account_password().is_some()),
            (PASSKEYS, network.passkey_list().is_some()),
            (CHAT_THEMES, network.chat_looks().is_some()),
            (
                REPLACE_MEDIA,
                network.edits().is_some_and(|e| e.replaces_media()),
            ),
            (
                HIDE_FORWARD_SENDER,
                network.forwards().is_some_and(|f| f.hides_sender()),
            ),
            (
                HIDE_FORWARD_CAPTION,
                network.forwards().is_some_and(|f| f.hides_caption()),
            ),
            (
                MANY_PINS,
                network.message_pins().is_some_and(|p| p.many_pins()),
            ),
            (
                PIN_NOTICE,
                network.message_pins().is_some_and(|p| p.pin_notice()),
            ),
            (
                SEARCH_FILTERS,
                network.search().is_some_and(|s| s.search_filters()),
            ),
            (
                PUBLIC_POSTS,
                network.search().is_some_and(|s| s.public_posts()),
            ),
            (JUMP_TO_DATE, network.jump().is_some_and(|j| j.by_date())),
            (OPEN_POLLS, network.polls().is_some_and(|p| p.open_polls())),
            (
                POLL_PHOTOS,
                network.polls().is_some_and(|p| p.poll_photos()),
            ),
            (BOTS, network.bots().is_some()),
            (START_BOTS, network.bots().is_some_and(|bots| bots.starts())),
            (
                RUN_COMMANDS,
                network.bots().is_some_and(|bots| bots.runs_commands()),
            ),
            (READ_BY, network.readers().is_some()),
            (STAR_MESSAGES, network.stars().is_some()),
            (LINK_CARD, network.link_cards().is_some()),
            (
                LINK_CARD_LAYOUT,
                network.link_cards().is_some_and(|l| l.layouts()),
            ),
            (CHECKLISTS, network.checklists().is_some()),
            (MESSAGE_EFFECTS, network.effects().is_some()),
            (ARTICLES, network.articles().is_some()),
            (MEDIA_COVER, network.covers_media()),
            (VIEW_ONCE, network.view_once()),
            (MEDIA_TIMER, network.media_timer()),
            (DICE, !network.dice().is_empty()),
            (SILENT, network.sends_silently()),
            (SERVICE_LINES, network.tells_service()),
            (TALK, network.proves_talk()),
            (
                EDIT_CAPTION,
                network.edits().is_some_and(|edits| edits.captions()),
            ),
            (
                CLEAR_FOR_ALL,
                network
                    .clears_history()
                    .is_some_and(|clears| clears.for_everyone()),
            ),
            (SLOW_MODE, runs(&|r| r.slows())),
            (KIND_RIGHTS, runs(&|r| r.refuses_kinds())),
            (LIMIT_MEMBERS, runs(&|r| r.limits_members())),
            (ADMIN_RIGHTS, runs(&|r| r.chooses_rights())),
            (MEMBER_TAGS, runs(&|r| r.tags_members())),
            (ADMIN_LOG, runs(&|r| r.logs_admins())),
            (TOPIC_RULES, runs(&|r| r.rules_of_topics())),
            (GROUP_MODERATION, runs(&|r| r.moderates_groups())),
            (
                MANY_LINKS,
                network.invites().is_some_and(|links| links.many_links()),
            ),
            (GHOST, network.ghost()),
            (
                HIDE_ONLINE,
                network
                    .online_status()
                    .is_some_and(|online| online.hides_online()),
            ),
            (PHOTOS, sendable.contains(&MediaKind::Photo)),
            (FILES, sendable.contains(&MediaKind::Document)),
            (
                PICTURE_FILES,
                sendable.contains(&MediaKind::Document) && network.pictures_as_files(),
            ),
            (VOICE, sendable.contains(&MediaKind::Voice)),
            (ROUND_VIDEO, sendable.contains(&MediaKind::VideoNote)),
            (PUSH, network.pushes()),
            (NEWS, network.has_news()),
            (NATIVE_PUSH, network.fcm_sender().is_some()),
            (PUSH_CONTENT, network.push_content()),
            (READ_PUSH, network.read_push()),
            (READ_RECEIPTS, network.read_receipts()),
            (DELIVERY_RECEIPTS, network.delivery_receipts()),
            (
                RECORDING_STATUS,
                network.typing().is_some() && network.recording_status(),
            ),
            (GROUPS, network.groups()),
            (MENTIONS, network.mentions()),
            (REQUESTS, network.requests().is_some()),
            (FORMATTING, network.formatting()),
            (SPOILERS, network.spoilers()),
            (DRAFT_SYNC, network.draft_sync()),
            (
                LARGE_FILES,
                network
                    .upload_limit()
                    .is_some_and(|limit| limit >= LARGE_FILE),
            ),
            (LOGIN_QR, logins.contains(&LoginKind::Qr)),
            (LOGIN_CODE, logins.contains(&LoginKind::Code)),
            (LOGIN_PAIR_CODE, logins.contains(&LoginKind::PairCode)),
            (LOGIN_PASSWORD, logins.contains(&LoginKind::Password)),
            (LOGIN_WINDOW, logins.contains(&LoginKind::Window)),
            (LOGIN_KEYS, logins.contains(&LoginKind::Keys)),
        ];
        Self(
            pairs
                .into_iter()
                .filter_map(|(name, has)| has.then_some(name))
                .collect(),
        )
    }

    /// These capabilities and the test run's own (`secondSession`,
    /// `thirdAccount`): only names in [`TEST_ONLY`] are taken.
    pub fn with_test_run(mut self, names: &[&'static str]) -> Self {
        self.0.extend(
            names
                .iter()
                .copied()
                .filter(|name| TEST_ONLY.contains(name)),
        );
        self
    }

    /// Whether the network has the capability `name` (a scenario's
    /// `@needs:<name>`).
    pub fn has(&self, name: &str) -> bool {
        self.0.contains(name)
    }

    /// Every capability it has, sorted by name.
    pub fn names(&self) -> impl Iterator<Item = &'static str> + '_ {
        self.0.iter().copied()
    }

    /// Its row of the page's `featuresOf`: the page features it has, in the
    /// page's order.
    pub fn page_features(&self) -> Vec<&'static str> {
        PAGE_FEATURES
            .iter()
            .copied()
            .filter(|name| self.has(name))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::{Capabilities, ALL, PAGE_FEATURES, SECOND_SESSION, TEST_ONLY, THIRD_ACCOUNT};
    use crate::testing::{Bare, Everything};
    use std::collections::BTreeSet;

    #[test]
    fn names_are_unique() {
        assert_eq!(ALL.iter().collect::<BTreeSet<_>>().len(), ALL.len());
        for name in PAGE_FEATURES {
            assert!(ALL.contains(name), "{name} is not in the vocabulary");
        }
    }

    /// The page's `FEATURES` list, read from `web/src/networks.ts`: every
    /// feature the page knows has its name here, in the same order.
    #[test]
    fn page_features_are_the_pages() {
        let path =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../web/src/networks.ts");
        let source = std::fs::read_to_string(&path)
            .unwrap_or_else(|error| panic!("read {}: {error}", path.display()));
        let list = source
            .split("export const FEATURES = [")
            .nth(1)
            .and_then(|rest| rest.split("] as const").next())
            .expect("web/src/networks.ts has its FEATURES list");
        let page = list
            .lines()
            .map(str::trim)
            .filter(|line| line.starts_with('\''))
            .map(|line| line.trim_end_matches(',').trim_matches('\''))
            .collect::<Vec<_>>();
        assert_eq!(page, PAGE_FEATURES);
    }

    #[test]
    fn a_bare_network_has_its_login_and_sends_files() {
        let capabilities = Capabilities::of(&Bare::default());
        assert_eq!(
            capabilities.names().collect::<Vec<_>>(),
            ["files", "ghost", "loginQr", "photos", "pictureFiles"]
        );
        // The trait's own: a network that takes neither says so.
        assert_eq!(
            capabilities.page_features(),
            ["photos", "files", "pictureFiles", "ghost"]
        );
    }

    #[test]
    fn a_network_with_everything_has_every_name() {
        let capabilities = Capabilities::of(&Everything::default());
        for name in ALL.iter().copied() {
            assert!(capabilities.has(name), "{name} missing");
        }
        assert_eq!(capabilities.page_features(), PAGE_FEATURES);
    }

    #[test]
    fn test_only_names_come_from_the_run() {
        for name in TEST_ONLY {
            assert!(!ALL.contains(name), "{name} is a network's name");
        }
        let network = Capabilities::of(&Everything::default());
        assert!(!network.has(SECOND_SESSION));
        let run = network.with_test_run(&[SECOND_SESSION, "edit-anything"]);
        assert!(run.has(SECOND_SESSION));
        assert!(!run.has(THIRD_ACCOUNT));
        assert!(!run.has("edit-anything"));
    }

    #[test]
    fn the_trait_default_reads_the_accessors() {
        use crate::Network;
        let network: &dyn Network = &Everything::default();
        assert_eq!(network.capabilities(), Capabilities::of(network));
    }
}
