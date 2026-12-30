import * as Schema from 'effect/Schema'
import { UiSchema } from 'effect/ui'

import { accountMessages } from './accountManagerSchema'
import { accountPanelMessages } from './accountPanelSchema'
import { acrossMessages } from './across'
import { activityMessages } from './activity'
import { addressBookMessages } from './addressBookState'
import { appLockMessages } from './appLockSchema'
import { asideMessages } from './asideSchema'
import { attachMessages } from './attach'
import { autoLoadMessages } from './autoLoadSchema'
import { backupMessages } from './backupSchema'
import { cameraMessages } from './camera'
import { carriageMessages } from './carriageSchema'
import { ChatChange } from './chatChange'
import {
  ChatLine,
  CustomEmoji,
  ForwardInfo,
  LiveEvent,
  Presence,
  ProfileInfo,
  Reaction,
  SavedTopic,
  SharedTab,
  StoredFace,
} from './chatFace'
import { chatKeyMessages } from './chatKeySchema'
import { cloneMessages } from './cloneLoginSchema'
import { crashMessages } from './crashSchema'
import { emojiPackMessages } from './emojiPacksSchema'
import { exportMessages } from './exportSchema'
import { extrasMessages } from './extrasSchema'
import { finderMessages } from './finderSchema'
import { formattingMessages } from './formattingSchema'
import { gifMessages } from './gifsSchema'
import { incomingMessages } from './incomingSchema'
import { joinMessages } from './joinLink'
import { languageMessages } from './languageSchema'
import { Snooze, laterMessages } from './laterState'
import { libraryMessages } from './library'
import { linkCardMessages } from './linkCardSchema'
import { linkMediaMessages } from './linkMedia'
import { LoginMethod } from './login'
import { lookMessages } from './lookSchema'
import { mediaEditorMessages } from './mediaEditor'
import { messageInfoMessages } from './messageInfo'
import { Network, ReportedFeatures, StaysConnected } from './networks'
import { outgoingKey } from './outgoingSchema'
import { ownBioMessages } from './ownBioSchema'
import { ownPhotoMessages } from './ownPhotosSchema'
import { peopleMessages } from './people'
import { photoAppMessages } from './photoAppsSchema'
import { pictureLogMessages } from './pictureLogSchema'
import { pinMessages } from './pinsSchema'
import { contactMessages, placesMessages } from './places'
import { playFilesMessages } from './playFilesState'
import { pollMessages } from './poll'
import { proxyMessages } from './proxySchema'
import { reactionMessages } from './reactionsSchema'
import { replaceMediaMessages } from './replaceMediaSchema'
import { replyMessages } from './replySchema'
import { roomMessages } from './roomsSchema'
import { rosterMessages } from './rosterSchema'
import { scheduleMessages } from './scheduled'
import { SendOptions } from './sendOptions'
import { sendPreviewMessages } from './sendPreview'
import { settingsMessages } from './settingsSchema'
import { shareInMessages } from './shareInSchema'
import { shareTargetMessages } from './shareTargetsSchema'
import { shortcutMessages } from './shortcuts'
import { shownChatMessages } from './shownChatState'
import { simMessages } from './simsSchema'
import { spamMessages } from './spamSchema'
import { speechMessages } from './speech'
import { starMessages } from './starsSchema'
import { storyMessages } from './storySchema'
import { Caret, suggestMessages } from './suggestSchema'
import {
  Account,
  AuthResult,
  ChatSchema,
  ForwardTarget,
  MessageActions,
  StickerItem,
  StickerPack,
} from './telegram'
import { topicMessages } from './topicSchema'
import { Shown, unseenMessages } from './unseenSchema'
import { UnsentText } from './unsentSchema'
import { videoSizeMessages } from './videoSizesSchema'
import { whoMessages } from './whoSchema'
import { writerMessages } from './writerSchema'
import { writingMessages } from './writingSchema'

export const Secret = Schema.Redacted(Schema.String)

/** A voice note or audio file the player can play. */
export const AudioTrack = Schema.Struct({
  chatId: Schema.String,
  messageId: Schema.String,
  fileId: Schema.Number,
  mime: Schema.String,
  duration: Schema.Number,
  // What the player bar says: a voice message, an audio file or a round
  // video message, and who sent it (or the file's name).
  kind: Schema.optional(Schema.Literals(['voice', 'audio', 'videoNote'])),
  title: Schema.optional(Schema.String),
  // The `Sender.id` of who `title` names.
  senderId: Schema.optional(Schema.String),
})
export type AudioTrack = typeof AudioTrack.Type

// A File is not plain data: it travels in a message, and is in the Model only
// while it waits to be sent (sendPreview.ts, outgoing.ts).
const Files = Schema.Array(Schema.instanceOf(File))

export const Message = UiSchema.TaggedEnum({
  // The composer's attach menu (attach.ts).
  ...attachMessages,
  // The camera (camera.ts), and the files about to be sent (sendPreview.ts).
  ...cameraMessages,
  ...sendPreviewMessages,
  // The media editor (mediaEditor.ts).
  ...mediaEditorMessages,
  // The music library (library.ts), and the system's media buttons
  // (nowPlaying.ts).
  ...libraryMessages,
  PressedSystemMedia: {
    action: Schema.Literals([
      'play',
      'pause',
      'previous',
      'next',
      'stop',
      'seek',
    ]),
    to: Schema.optional(Schema.Number),
  },
  // Polls (poll.ts), and sending without sound or scheduled (scheduled.ts).
  ...pollMessages,
  // Locations and contacts (places.ts).
  ...placesMessages(ChatLine),
  ...contactMessages(StoredFace),
  // Contacts and people joined across networks (addressBookView.ts).
  ...addressBookMessages,
  // Links' play and download buttons (linkMedia.ts).
  ...linkMediaMessages,
  // Files sent as plain files that play (playFiles.ts).
  ...playFilesMessages,
  // Voice messages as text (speech.ts).
  ...speechMessages,
  // Details, "Messages from" and Deleted messages (messageInfo.ts).
  ...messageInfoMessages,
  ...scheduleMessages,
  // Reminders, snoozed chats, the desktop's settings (laterState.ts).
  ...laterMessages,
  // Forum topics and channel posts' comments (topics.ts).
  ...topicMessages,
  // Typing status (typing.ts), and joining chats and links to them (join.ts).
  ...activityMessages,
  ...joinMessages,
  ...peopleMessages,
  ...whoMessages,
  // Sending messages on to any network, and the app's stickers (across.ts).
  ...acrossMessages,
  // Restoring Messenger's encrypted chats from their backup (backup.ts).
  ...backupMessages,
  // A new session for native notifications (cloneLogin.ts).
  ...cloneMessages,
  ...accountMessages,
  ...settingsMessages,
  // Profile photos, stories and posts (storySchema.ts).
  ...storyMessages,
  // The account's own photos and a group's (ownPhotosSchema.ts).
  ...ownPhotoMessages,
  // The account's own bio (ownBioSchema.ts).
  ...ownBioMessages,
  // The panels of aside.ts (asideSchema.ts).
  ...asideMessages,
  ...emojiPackMessages,
  // Bots, checklists, effects and long posts (extrasSchema.ts).
  ...extrasMessages,
  ...linkCardMessages,
  ...pinMessages,
  // Starred messages (starsSchema.ts).
  ...starMessages,
  ...rosterMessages,
  ...finderMessages,
  ...replaceMediaMessages,
  // An account's settings on its network (accountPanelSchema.ts).
  ...accountPanelMessages,
  // Shared in from another app, and home-screen icons (shareIn.ts).
  ...shareInMessages,
  // Files of another app as they come, and photos picked in one.
  ...incomingMessages,
  ...photoAppMessages,
  // The chats in Android's share menu (shareTargets.ts).
  ...shareTargetMessages,
  // Saving a chat to files (export.ts).
  ...exportMessages,
  // How the app looks (look.ts).
  ...lookMessages,
  ...languageMessages,
  // The PIN over the app (appLock.ts).
  ...appLockMessages,
  // The last crash's report (crash.ts).
  ...crashMessages,
  // The pictures that failed lately (pictureLog.ts).
  ...pictureLogMessages,
  // What loads by itself (autoLoad.ts).
  ...autoLoadMessages,
  // A chat's encryption (chatKeySchema.ts).
  ...chatKeyMessages,
  // A network's proxies (proxySchema.ts).
  ...proxyMessages,
  // What goes through the phone's carrier (carriageSchema.ts).
  ...carriageMessages,
  // Settings: the desktop's notifications of new messages (notices.ts).
  ToggledNotices: {},
  // The keyboard shortcuts and their settings (shortcuts.ts).
  ...shortcutMessages,
  // Mentions and reactions not seen yet (unseen.ts).
  ...unseenMessages,
  // Reactions in full, and the double tap's (reactions.ts).
  ...reactionMessages,
  // Suggestions while a message is written (suggest.ts).
  ...suggestMessages,
  ...replyMessages,
  ...gifMessages,
  ...videoSizeMessages,
  // Formatting what is chosen in it (formatting.ts).
  ...formattingMessages,
  // A chat chosen with the keyboard: the list shows its row.
  PressedChat: { id: Schema.String },
  // The phone's SIM cards (simsSchema.ts).
  ...simMessages,
  // Which chats are shown and notify (shownChatState.ts).
  ...shownChatMessages,
  // Reporting a chat as spam (spamSchema.ts).
  ...spamMessages,
  // What may be written in the open chat (writingSchema.ts).
  ...writingMessages,
  // Looking after groups, channels, folders and people (roomsSchema.ts).
  ...roomMessages,
  // A long bio in a chat's profile: all of it, or its first lines.
  ToggledProfileBio: {},
  UpdatedPhone: { value: Secret },
  UpdatedPhoneCode: { value: Secret },
  ClickedCountry: {},
  UpdatedCountryQuery: { value: Schema.String },
  SelectedCountry: { iso: Schema.String },
  ClickedPhoneForm: {},
  ClickedPasskey: {},
  ClickedTheme: {},
  // A folder tab: All, a kind ('Personal', 'Groups', 'Channels'), or a
  // Telegram folder ('f' and its id).
  ClickedFolder: { folder: Schema.String },
  UpdatedAnswer: { value: Secret },
  UpdatedQuery: { value: Schema.String },
  // The composer's text, with its number among those the field reported.
  UpdatedDraft: {
    value: Schema.String,
    nonce: Schema.optional(Schema.Number),
    // How many times its text had been taken by then (takenDraft.ts).
    taken: Schema.optional(Schema.Number),
    caret: Schema.optional(Caret),
  },
  // Enter in the composer, with its text as it is then.
  SubmittedDraft: {
    value: Schema.String,
    taken: Schema.optional(Schema.Number),
  },
  ClickedPhoneLogin: {},
  ClickedQrLogin: {},
  SubmittedAnswer: {},
  ClickedAddAccount: {},
  // Add account's network: Telegram's login, or the network's view.
  // In the view, `method` is the way in the person chose (Discord's QR code
  // or its login window); Try again begins the same way again.
  ClickedNetwork: {
    network: Network,
    method: Schema.optional(LoginMethod),
    beside: Schema.optional(Schema.Boolean),
  },
  // A network that logs in with keys from its site (Slack): one typed or
  // pasted, by its place, and all of them given in.
  UpdatedLoginKey: { place: Schema.Number, value: Secret },
  SubmittedLoginKeys: {},
  ClickedCancel: {},
  ClickedRefresh: {},
  ClickedChat: { id: Schema.String },
  // A tapped notification asks the page to open its chat (Android).
  NotifiedChat: {},
  ClickedBack: {},
  ClickedMenu: {},
  ClickedHeaderMenu: {},
  ClickedHeaderSearch: {},
  ClickedEmoji: {},
  // Recording a voice message: start, the recorder's ticks, and the end.
  ClickedRecordVoice: {},
  ClickedCancelRecording: {},
  ClickedSendRecording: {},
  RecordingTicked: { elapsed: Schema.Number, level: Schema.Number },
  RecordedVoice: {
    file: Schema.instanceOf(File),
    duration: Schema.Number,
    waveform: Schema.optional(Schema.Array(Schema.Number)),
  },
  RecordingFailed: { error: Schema.String },
  // The record button (recordButton.ts), as Telegram's: a tap switches
  // between voice and video (or, while a locked recording goes on, sends
  // it), a hold records, dragged up it locks, let go it sends (or cancels,
  // let go far to the left); Enter starts hands-free.
  TappedRecordButton: {},
  HeldRecord: {},
  LockedRecording: {},
  DraggedRecording: { cancelling: Schema.Boolean },
  ReleasedRecording: { cancel: Schema.Boolean },
  PressedRecordKey: {},
  // A round video message's recorder (videoRecorder.ts): the time, the
  // camera flip (Telegram's), how many cameras, which way it faces.
  VideoTicked: { elapsed: Schema.Number },
  ClickedFlipCamera: {},
  FoundCameras: { count: Schema.Number },
  FacedCamera: { front: Schema.Boolean },
  RecordedVideo: {
    file: Schema.instanceOf(File),
    duration: Schema.Number,
    side: Schema.Number,
    still: Schema.optional(Schema.instanceOf(Blob)),
  },
  ClickedSend: {},
  ClickedAutoDelete: {},
  // An auto-delete timer for the open chat, in seconds (0 is off).
  ClickedAutoDeleteChoice: { seconds: Schema.Number },
  // Telegram refused it: the timer it had before goes back.
  FailedAutoDelete: {
    chatId: Schema.String,
    seconds: Schema.Number,
    error: Schema.String,
  },
  ClickedMute: {},
  // The open chat's Delete chat (or Leave): the dialog, its "Also delete
  // for" box, and what Telegram answered.
  ClickedDeleteChat: {},
  ToggledDeleteChatForAll: {},
  ConfirmedDeleteChat: {},
  ClosedDeleteChatDialog: {},
  DeletedChat: { accountId: Schema.String, chatId: Schema.String },
  FailedDeleteChat: { error: Schema.String },
  // The same from a row's menu, for a chat that need not be open.
  ClickedDeleteListed: { chatId: Schema.String },
  // The network refused a change of a chat's row: it is taken back.
  FailedChangeChat: {
    chatId: Schema.String,
    change: ChatChange,
    error: Schema.String,
  },
  // The menu's Log out, for the account shown: the dialog and the result.
  ClickedLogOut: { accountId: Schema.String },
  ConfirmedLogOut: {},
  ClosedLogOutDialog: {},
  LoggedOut: { accountId: Schema.String },
  FailedLogOut: { error: Schema.String },
  ClickedDismissMenu: {},
  // The menu's Saved messages: opens the chat with oneself.
  ClickedSavedMessages: {},
  GotSavedMessages: { accountId: Schema.String, chat: ChatSchema },
  // Saved Messages fetched for the forward picker: listed, not opened.
  ListedSavedMessages: { accountId: Schema.String, chat: ChatSchema },
  CompletedRestore: {
    accounts: Schema.Array(Account),
    faces: Schema.optional(Schema.Array(StoredFace)),
    // The networks the shell has a client for.
    networks: Schema.optional(Schema.Array(Network)),
    // The networks whose saved accounts could not be read.
    unread: Schema.optional(Schema.Array(Network)),
    // What the shell's networks on the Rust trait have (networks.ts).
    features: Schema.optional(Schema.Array(ReportedFeatures)),
    // The snoozed chats: known before the list first draws, or they would
    // show until it is read (later.ts).
    snoozes: Schema.optional(Schema.Array(Snooze)),
  },
  SucceededAuthenticate: { result: AuthResult, sourceId: Schema.String },
  FailedAuthenticate: { error: Schema.String, sourceId: Schema.String },
  SucceededRefresh: {
    account: Account,
    faces: Schema.optional(Schema.Array(StoredFace)),
  },
  LoadedHistory: {
    id: Schema.String,
    lines: Schema.Array(ChatLine),
    // A page of older messages to put before the loaded ones.
    older: Schema.optional(Schema.Boolean),
    // The message that page was asked before.
    before: Schema.optional(Schema.String),
    // The page's oldest message id, including messages without text.
    oldestId: Schema.optional(Schema.String),
    // No messages before this page.
    complete: Schema.optional(Schema.Boolean),
    // With the newest page: the chat's pinned message, if any.
    pinned: Schema.optional(ChatLine),
  },
  FailedOlderHistory: {
    id: Schema.String,
    error: Schema.optional(Schema.String),
  },
  PausedTyping: {},
  ReceivedLive: { accountId: Schema.String, events: Schema.Array(LiveEvent) },
  // An avatar whose photo is not here yet came on the screen (mediaView.ts).
  ShownAvatar: { accountId: Schema.String, fileId: Schema.Number },
  LoadedFile: { key: Schema.String, url: Schema.String },
  // With a `mime`, a file the page loads by itself: a picture is tried again
  // (pictures.ts). `why` is a kind of failure, never an error's own text.
  FailedFile: {
    key: Schema.String,
    mime: Schema.optional(Schema.String),
    why: Schema.optional(Schema.String),
    at: Schema.optional(Schema.Number),
  },
  // The web view could not draw the picture at an address.
  BrokenPicture: { url: Schema.String },
  // The place of a picture that was given up is on the screen.
  SawFailedPicture: { key: Schema.String, at: Schema.Number },
  ClickedLoadAgain: {
    accountId: Schema.String,
    fileId: Schema.Number,
    mime: Schema.String,
  },
  ClickedMedia: { fileId: Schema.Number, mime: Schema.String },
  ClickedOpenSecret: { chatId: Schema.String, messageId: Schema.String },
  // A message Telegram refused: send it again, or give it up.
  ClickedRetrySend: { chatId: Schema.String, messageId: Schema.String },
  // The network could not be asked: the message is still not sent.
  FailedRetrySend: {
    chatId: Schema.String,
    messageId: Schema.String,
    error: Schema.String,
  },
  ClickedDeleteFailed: { chatId: Schema.String, messageId: Schema.String },
  ClickedViewMedia: { chatId: Schema.String, messageId: Schema.String },
  ClickedPlayAudio: { track: AudioTrack },
  // A tap on the waveform or progress bar: play from that point.
  ClickedSeekAudio: { track: AudioTrack, fraction: Schema.Number },
  // The player's state, for the track it was playing: reports still on
  // their way when the next track starts are left out.
  ReportedAudio: {
    chatId: Schema.String,
    messageId: Schema.String,
    time: Schema.Number,
    duration: Schema.Number,
    playing: Schema.Boolean,
    ended: Schema.Boolean,
  },
  // The player bar: play or pause, close, the speed, the next or previous
  // track, and its title (which goes to the message).
  ClickedPlayerToggle: {},
  ClickedPlayerClose: {},
  ClickedPlayerRate: {},
  ClickedPlayerStep: { step: Schema.Number },
  ClickedPlayerTitle: {},
  ClosedViewer: {},
  SteppedViewer: { step: Schema.Number },
  // A round video message: a tap in the middle, a tap or drag on its ring,
  // and where its player is.
  TappedRoundVideo: { track: AudioTrack },
  SeekedRoundVideo: { track: AudioTrack, fraction: Schema.Number },
  ReportedRoundVideo: {
    track: AudioTrack,
    time: Schema.Number,
    duration: Schema.Number,
    playing: Schema.Boolean,
    ended: Schema.Boolean,
  },
  // A secret message, kept (saved) or opened, replacing its line.
  KeptSecret: { chatId: Schema.String, line: ChatLine },
  OpenedSecret: { chatId: Schema.String, line: ChatLine, at: Schema.Number },
  StartedCountdown: { key: Schema.String, endsAt: Schema.Number },
  Ticked: { now: Schema.Number },
  FailedOpenSecret: { error: Schema.String },
  // The network took a read mark, or ghost mode kept it here.
  CompletedMarkRead: { accountId: Schema.String, chatId: Schema.String },
  // Marking a chat read failed; `retried` when it was the retry after the
  // account reconnected.
  FailedMarkRead: {
    accountId: Schema.String,
    chatId: Schema.String,
    messageIds: Schema.Array(Schema.String),
    retried: Schema.Boolean,
  },
  ClickedSaveFile: { fileId: Schema.Number, name: Schema.String },
  // Files picked with the paper clip.
  ChoseAttachment: { files: Files },
  LoadedPresence: { chatId: Schema.String, presence: Presence },
  CompletedQuietly: {},
  // The shell heard the rules of ghost mode, and kept them or could not.
  ToldGhost: { kept: Schema.Boolean },
  // A chat was read from its notification in ghost mode (noticed.ts): the
  // Android app has one, and which they are.
  ReadFromNotice: {},
  FoundNoticeReads: { reads: Schema.Record(Schema.String, Schema.Number) },
  CompletedSaveDraft: {},
  // `localUrl`: the picked file, shown while it uploads.
  SentMessage: {
    id: Schema.String,
    line: ChatLine,
    localUrl: Schema.optional(Schema.String),
    sending: outgoingKey,
  },
  // What a file on its way looks like (outgoing.ts).
  SawOutgoing: {
    id: Schema.String,
    size: Schema.optional(
      Schema.Struct({
        width: Schema.Number,
        height: Schema.Number,
        duration: Schema.Number,
      }),
    ),
    still: Schema.optional(Schema.String),
    // A picture's copy to show in place of the picked file.
    picture: Schema.optional(
      Schema.Struct({ was: Schema.String, now: Schema.String }),
    ),
  },
  FailedSend: {
    id: Schema.String,
    text: Schema.String,
    error: Schema.String,
    replyTo: Schema.optional(Schema.String),
    options: Schema.optional(SendOptions),
    sending: outgoingKey,
  },
  // Texts that were on their way when the app closed, and are not in their
  // chats (unsentTexts.ts).
  FoundUnsent: { unsent: Schema.Array(UnsentText) },
  // The thread scrolled: its first row shown, and whether its end is in view.
  ScrolledThread: {
    id: Schema.String,
    first: Schema.Number,
    atEnd: Schema.Boolean,
    // What is on the screen (unseen.ts), and whether it stays there: not
    // while it scrolls.
    shown: Schema.optional(Shown),
    resting: Schema.optional(Schema.Boolean),
  },
  FailedRefresh: {},
  CompletedDisconnect: {},
  // History: a page failed to load; Retry asks again.
  FailedHistory: { id: Schema.String, error: Schema.optional(Schema.String) },
  // The history around a message did not come.
  FailedAround: { id: Schema.String, messageId: Schema.String },
  ClickedRetryHistory: { id: Schema.String },
  // Paging forward after a jump: near the end, a page newer than the last.
  ScrolledThreadEnd: {
    id: Schema.String,
    shown: Schema.optional(Shown),
    resting: Schema.optional(Schema.Boolean),
  },
  LoadedNewer: {
    id: Schema.String,
    lines: Schema.Array(ChatLine),
    // No newer messages: the thread reached the chat's newest.
    complete: Schema.Boolean,
  },
  // The thread shows the history around a message, scrolled to it.
  LoadedAround: {
    id: Schema.String,
    messageId: Schema.String,
    lines: Schema.Array(ChatLine),
    oldestId: Schema.optional(Schema.String),
    newest: Schema.Boolean,
    // The message is the chat's first: nothing older to page to.
    start: Schema.optional(Schema.Boolean),
    // Around the last message read: the unread ones follow it.
    unread: Schema.optional(Schema.Boolean),
  },
  ClickedScrollDown: {},
  // "Go to the first message" (the chat's menu): the whole history loads to
  // this device, a popup shows how far once it takes a while, and Cancel
  // stops it. Then the thread shows the first message.
  ClickedFirstMessage: {},
  RevealedFirstLoad: { chatId: Schema.String },
  FoundFirstMessage: {
    chatId: Schema.String,
    messageId: Schema.optional(Schema.String),
  },
  FailedFirstMessage: { chatId: Schema.String, error: Schema.String },
  ClickedCancelFirstLoad: {},
  // A message: its context menu (right click, long press), and its actions.
  OpenedMessageMenu: {
    chatId: Schema.String,
    messageId: Schema.String,
    x: Schema.Number,
    y: Schema.Number,
  },
  LoadedMessageActions: {
    chatId: Schema.String,
    messageId: Schema.String,
    actions: MessageActions,
  },
  LoadedDeletable: {
    chatId: Schema.String,
    messageIds: Schema.Array(Schema.String),
    // None when the network did not say.
    allowed: Schema.Option(
      Schema.Struct({
        canForAll: Schema.Boolean,
        canForSelf: Schema.Boolean,
        goesWith: Schema.Array(Schema.String),
      }),
    ),
  },
  ClosedMessageMenu: {},
  ClickedReply: { chatId: Schema.String, messageId: Schema.String },
  SwipedReply: { messageId: Schema.String },
  ClickedCancelReply: {},
  ClickedEdit: { chatId: Schema.String, messageId: Schema.String },
  ClickedCancelEdit: {},
  EditedMessage: { chatId: Schema.String, line: ChatLine },
  ClickedCopyText: { chatId: Schema.String, messageId: Schema.String },
  ClickedDelete: {
    chatId: Schema.String,
    messageIds: Schema.Array(Schema.String),
  },
  ToggledDeleteForAll: {},
  ConfirmedDelete: {},
  ClosedDeleteDialog: {},
  ClickedReaction: {
    chatId: Schema.String,
    messageId: Schema.String,
    emoji: Schema.String,
  },
  // The reaction was refused: put the old ones back.
  FailedReaction: {
    chatId: Schema.String,
    messageId: Schema.String,
    reactions: Schema.Array(Reaction),
    error: Schema.String,
  },
  ClickedTranslate: { chatId: Schema.String, messageId: Schema.String },
  Translated: { key: Schema.String, text: Schema.String },
  ClickedQuote: { chatId: Schema.String, messageId: Schema.String },
  ClickedShowEarlier: { key: Schema.String },
  // Selecting messages, and forwarding them.
  ClickedSelect: { chatId: Schema.String, messageId: Schema.String },
  ToggledSelected: { messageId: Schema.String },
  ClickedCancelSelection: {},
  ClickedForward: {
    chatId: Schema.String,
    messageIds: Schema.Array(Schema.String),
  },
  UpdatedForwardQuery: { value: Schema.String },
  ChoseForwardChat: { chatId: Schema.String },
  ClosedForward: {},
  // Saving a file: to Downloads in the Android app.
  SavedToDevice: { where: Schema.String },
  ClickedSaveMedia: { chatId: Schema.String, messageId: Schema.String },
  ClickedRoundFullscreen: { chatId: Schema.String, messageId: Schema.String },
  // The viewer's video started: nothing else plays with it.
  PlayedViewerVideo: {},
  // The swipe from an open chat back to the list (on a phone).
  SwipedBack: {},
  // The chat list's end is on screen.
  ScrolledChatListEnd: {},
  // The chat list: archive, pinned, a row's context menu.
  ClickedArchive: {},
  OpenedChatMenu: { chatId: Schema.String, x: Schema.Number, y: Schema.Number },
  ClosedChatMenu: {},
  ClickedPinChat: { chatId: Schema.String, pinned: Schema.Boolean },
  ClickedArchiveChat: { chatId: Schema.String, archived: Schema.Boolean },
  ClickedMuteChat: { chatId: Schema.String, muted: Schema.Boolean },
  // What "Mute" opens in a menu (muteMenu.ts).
  ClickedMuteMenu: {},
  // Which own account a chat goes as (writerSchema.ts).
  ...writerMessages,
  ChoseMuteFor: { chatId: Schema.String, seconds: Schema.Number },
  ClickedMuteUntil: { chatId: Schema.String },
  ClickedMarkRead: { chatId: Schema.String, read: Schema.Boolean },
  // Telegram's search: chats and messages, and within the open chat.
  // `entered`: Enter was pressed, so the networks that wait for it are asked.
  SearchPaused: {
    query: Schema.String,
    entered: Schema.optional(Schema.Boolean),
  },
  FoundChats: {
    accountId: Schema.String,
    query: Schema.String,
    chats: Schema.Array(
      Schema.Struct({ face: StoredFace, global: Schema.Boolean }),
    ),
    messages: Schema.Array(
      Schema.Struct({ chatId: Schema.String, line: ChatLine }),
    ),
    // The account could not be asked, or not for all of it.
    failed: Schema.optional(Schema.Boolean),
  },
  ClickedFoundChat: { face: StoredFace },
  ClickedFoundMessage: { chatId: Schema.String, messageId: Schema.String },
  // A tap on a forward's "Forwarded from", and where the client says it goes.
  ClickedForwardedFrom: { forward: ForwardInfo },
  FoundForwardTarget: { accountId: Schema.String, target: ForwardTarget },
  UpdatedChatQuery: { value: Schema.String },
  ChatSearchPaused: {
    chatId: Schema.String,
    query: Schema.String,
    entered: Schema.optional(Schema.Boolean),
  },
  FoundInChat: {
    chatId: Schema.String,
    query: Schema.String,
    lines: Schema.Array(ChatLine),
    // The member the search was for ("from:").
    sender: Schema.optional(Schema.String),
    // The network could not be asked.
    failed: Schema.optional(Schema.Boolean),
  },
  SteppedChatResult: { step: Schema.Number },
  // Stickers: the panel's packs, a pack opened, sending one.
  ClickedComposerTab: { tab: Schema.Literals(['Emoji', 'Stickers', 'Gifs']) },
  ClickedEmojiChoice: { emoji: Schema.String },
  LoadedStickers: {
    accountId: Schema.String,
    packs: Schema.Array(StickerPack),
    recent: Schema.Array(StickerItem),
  },
  FailedStickers: {},
  ClickedStickerTab: { tab: Schema.String },
  ClickedSticker: { sticker: StickerItem },
  ClickedOpenPack: { setId: Schema.String },
  // A chat's profile: opened from the chat's avatar or name, its tabs, a
  // Saved Messages topic, more of a tab, and a photo or video in it.
  ClickedChatInfo: { chatId: Schema.String },
  ClosedProfile: {},
  ClickedProfileTab: { tab: SharedTab },
  ClickedSavedTopic: { topic: Schema.optional(Schema.String) },
  ClickedMoreShared: {},
  ClickedProfileMedia: { messageId: Schema.String },
  LoadedChatProfile: { chatId: Schema.String, info: ProfileInfo },
  LoadedSharedCounts: {
    chatId: Schema.String,
    topic: Schema.optional(Schema.String),
    counts: Schema.Record(Schema.String, Schema.Number),
  },
  LoadedSavedTopics: { topics: Schema.Array(SavedTopic) },
  LoadedSharedMedia: {
    chatId: Schema.String,
    tab: SharedTab,
    topic: Schema.optional(Schema.String),
    lines: Schema.Array(ChatLine),
    next: Schema.optional(Schema.String),
    // A further page, added to what is there.
    more: Schema.Boolean,
  },
  FailedSharedMedia: { chatId: Schema.String, tab: SharedTab },
  // The emoji panel's section: 'Recent', or a section's name.
  ClickedEmojiTab: { tab: Schema.String },
  // A link in a message: it opens outside the page.
  ClickedLink: { url: Schema.String },
  // Custom emoji stickers Telegram answered, by the ids asked.
  LoadedCustomEmoji: {
    accountId: Schema.String,
    ids: Schema.Array(Schema.String),
    emoji: Schema.Array(CustomEmoji),
  },
  LoadedPack: { pack: StickerPack },
  FailedPack: { error: Schema.String },
  ClosedPack: {},
  ClickedInstallPack: { setId: Schema.String, installed: Schema.Boolean },
  ChangedPack: { setId: Schema.String, installed: Schema.Boolean },
  // Settings: ghost mode, streamer mode, background download, native
  // notifications.
  ClickedSettings: {},
  ClosedSettings: {},
  ToggledGhost: {},
  // The chat menu's "Ghost mode", and what was chosen in it or in the
  // profile (ghost.ts).
  ClickedGhostMenu: {},
  ChoseGhost: {
    chatId: Schema.String,
    choice: Schema.Literals(['General', 'Always', 'Never', 'Chat']),
  },
  // Someone the online status is to be hidden from, or shown again to.
  FoundOnlineChange: {
    accountId: Schema.String,
    chatId: Schema.String,
    hidden: Schema.Boolean,
  },
  HidOnline: {
    chatId: Schema.String,
    hidden: Schema.Boolean,
    changed: Schema.Boolean,
  },
  ToggledStreamer: {},
  ToggledBackgroundDownload: {},
  ToggledNativePush: {},
  ToggledStayConnected: { network: StaysConnected },
  // Notifications in the browser (Web Push, docs/plans/web-push.md).
  ToggledNotifications: {},
  EnabledNotifications: {},
  FailedNotifications: { error: Schema.String },
  // The page became visible or hidden, `at` ms since the epoch: online
  // status follows, and coming back after a while reopens Telegram's
  // connections.
  ChangedVisibility: { visible: Schema.Boolean, at: Schema.Number },
  ChangedConnectivity: { online: Schema.Boolean },
  // The device's network changed (Wi-Fi to mobile data, say).
  ChangedNetwork: {},
  DismissedNotice: {},
  ClickedUndo: {},
  DismissedError: {},
  // The line of an account that is not connected (accountTrouble.ts).
  ClickedActionPage: { accountId: Schema.String },
  ClickedTryAgain: { accountId: Schema.String },
  // Pinned messages: pin or unpin one, the bar's tap, and what loaded.
  ClickedPinMessage: {
    chatId: Schema.String,
    messageId: Schema.String,
    pinned: Schema.Boolean,
  },
  ClickedPinnedBar: { chatId: Schema.String, messageId: Schema.String },
  LoadedPinned: { chatId: Schema.String, line: Schema.optional(ChatLine) },
  // Telegram refused an action: why, for the error line.
  FailedAction: { error: Schema.String },
  // An edit or a deletion the network refused: the messages as they were.
  FailedChange: {
    chatId: Schema.String,
    before: Schema.Array(ChatLine),
    error: Schema.String,
  },
  FailedPinMessage: {
    chatId: Schema.String,
    messageId: Schema.String,
    pinned: Schema.Boolean,
    error: Schema.String,
  },
  // An album went out: its messages.
  SentAlbum: {
    id: Schema.String,
    lines: Schema.Array(ChatLine),
    sending: outgoingKey,
  },
})
export type Message = typeof Message.Type
