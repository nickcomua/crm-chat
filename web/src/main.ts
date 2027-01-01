import * as Array from 'effect/Array'
import * as Effect from 'effect/Effect'
import * as Option from 'effect/Option'
import * as Queue from 'effect/Queue'
import * as Redacted from 'effect/Redacted'
import * as Schedule from 'effect/Schedule'
import * as Schema from 'effect/Schema'
import * as Stream from 'effect/Stream'
import * as Struct from 'effect/Struct'
import { SecureRandom } from 'effect/crypto'
import {
  Command,
  type Component,
  Mount,
  Subscription,
  UiStruct,
} from 'effect/ui'
import { Html, HtmlCommand, HtmlFiles, HtmlSubscription } from 'effect/ui/html'

import * as BrowserCrypto from '@effect/platform-browser/BrowserCrypto'

import {
  BackfillStatus,
  ChatLine,
  Connection,
  CustomEmoji,
  type Entity,
  Folder,
  type LiveEvent,
  type Media,
  Presence,
  ProfileInfo,
  ProfileState,
  type Reaction,
  type SharedTab,
  StoredFace,
  clockTime,
  countdownKey,
  fileKey,
} from './chatFace'

export { fileKey }
import { accountChooser, accountsWith, forAccount } from './accountManager'
import { AccountChooser } from './accountManagerSchema'
import * as Accounts from './accountPanel'
import { AccountPanel } from './accountPanelSchema'
import { encryptedChat } from './accountTrouble'
import {
  ForwardPicker,
  ForwardRun,
  ShelfState,
  emptyShelfState,
  plainForward,
} from './across'
import { ActivityState, noActivity, received, wrote } from './activity'
import {
  AddressBookState,
  initialAddressBook,
  undoablePeople,
  withoutPage,
} from './addressBookState'
import * as AddressBook from './addressBookView'
import * as Lock from './appLock'
import { AppLock } from './appLockSchema'
import { mediaOf } from './articleSchema'
import * as Articles from './articleView'
import * as AsidePanels from './aside'
import { Aside } from './asideSchema'
import * as AsideView from './asideView'
import { AttachMenuState } from './attach'
import * as Attach from './attachMenu'
import { PlayAudio } from './audioPlayer'
import {
  type Loads,
  choseAutoLoad,
  loadsNow,
  mobileDataSubscription,
} from './autoLoad'
import { AutoLoad } from './autoLoadSchema'
import * as Backup from './backup'
import { BackupDialog, BackupState } from './backupSchema'
import * as Bots from './bots'
import { CameraState } from './camera'
import * as Camera from './cameraView'
import * as Cards from './cardsView'
import * as Carriage from './carriage'
import { CarrierStates } from './carriageSchema'
import type { ChatChange } from './chatChange'
import * as ChatKeys from './chatKey'
import { ChatKeyPanel } from './chatKeySchema'
import * as Clone from './cloneLogin'
import { CloneDialog } from './cloneLoginSchema'
import * as Commands from './commands'
import { connectDialog } from './contactConnect'
import * as ContactShared from './contactShared'
import { contactDialog, contactsPage } from './contactsPage'
import * as Contacts from './contactsView'
import { LoadCrashReport } from './crash'
import * as Deleted from './deleted'
import { deletedPanel } from './deletedView'
import * as Details from './details'
import { diag } from './diag'
import { drawnNames } from './drawnNames'
import * as Duplicates from './duplicates'
import * as Effects from './effects'
import * as Packs from './emojiPacks'
import { EmojiPacks, NO_PACKS } from './emojiPacksSchema'
import * as Export from './export'
import { ExportPanel } from './exportSchema'
import { type Extras, ExtrasState, initialExtras } from './extrasSchema'
import { filesIn } from './filesIn'
import { finderBack, finderDialog, finderUpdates } from './finder'
import { Finder } from './finderSchema'
import * as Formatting from './formatting'
import { LinkField } from './formattingSchema'
import * as Forward from './forward'
import * as Ghost from './ghost'
import { PersonGhost, ghostNotice, isGhost } from './ghost'
import * as Gifs from './gifs'
import { GifPanel } from './gifsSchema'
import { historyFailed, withoutHistory } from './historyFailure'
import { moonIcon, sunIcon } from './icons'
import { cameIn } from './incoming'
import * as Join from './join'
import { InviteDialog, Membership, Requests, noRequests } from './joinLink'
import { knownUpdates } from './knownPeople'
import { KeptLanguage } from './languageSchema'
import { languageSubscriptions, languageUpdates } from './languages'
import * as Later from './later'
import { readSnoozes } from './laterClient'
import { LaterState, initialLater } from './laterState'
import { LibraryState, initialLibrary } from './library'
import * as Library from './libraryUpdates'
import { libraryDialog } from './libraryView'
import {
  linkCardSubscriptions,
  linkCardUpdates,
  withLinkChoice,
} from './linkCard'
import { LinkCardState, initialLinkCard } from './linkCardSchema'
import {
  LinkMediaState,
  initialLinkMedia,
  linkOwner,
  sharedItems,
} from './linkMedia'
import * as LinkMedia from './linkMediaUpdates'
import { makeLivePolls } from './livePolls'
import { Login, LoginAnswer, LoginKeys, LoginMethod, asksAnswer } from './login'
import { loginOver } from './loginOver'
import { loginCancels, loginScreen } from './loginView'
import {
  byHand,
  lookStyle,
  styleNow,
  lookSubscriptions,
  lookUpdates,
  startTheme,
  storedPicture,
} from './look'
import { ChatLooks, Look } from './lookSchema'
import { isLottie } from './lottie'
import { MediaEditorState } from './mediaEditor'
import {
  mediaEditorBack,
  mediaEditorDialog,
  mediaEditorUpdates,
} from './mediaEditorView'
import { shownUrlOf } from './mediaFacts'
import { mediaViewer, viewerItems } from './mediaView'
import { AudioTrack, Message, Secret } from './message'
import {
  DeletedState,
  DetailsState,
  chatSearchKey,
  senderSearchFields,
} from './messageInfo'
import { MessageRow, movedRow } from './messageRows'
import { mutedFor } from './muteMenu'
import { givingDialog } from './myCardView'
import { canLogIn, choosesListing, choosesNetwork } from './networkLogin'
import {
  Network,
  IDS_IN_ORDER,
  ReportedFeatures,
  markupOf,
  accountIdOf,
  accountOfChat,
  canHere,
  can,
  canInChat,
  featureOfFile,
  folderTab,
  listsSlowly,
  networkName,
  networkOfChat,
} from './networks'
import * as Noticed from './noticed'
import * as Notices from './notices'
import { NowPlaying } from './nowPlaying'
import * as OneIndex from './oneIndex'
import * as Ones from './ones'
import * as Outgoing from './outgoing'
import { forget, keepSend } from './outgoingKept'
import {
  Outgoing as OutgoingSend,
  mediaArgs,
  outgoingAlone,
  outgoingKey,
} from './outgoingSchema'
import * as Overlays from './overlays'
import * as OwnBio from './ownBio'
import { OwnBioPanel } from './ownBioSchema'
import { ownChatsSubscriptions } from './ownChatsTold'
import * as OwnPhotos from './ownPhotos'
import { OwnPhotosPanel } from './ownPhotosSchema'
import * as OwnStories from './ownStories'
import { hasPaste, isPasting } from './pasteLogin'
import * as People from './people'
import { PeopleState, noPeople } from './people'
import * as PeopleView from './peopleView'
import * as PhoneForm from './phoneForm'
import * as PhotoAppsView from './photoApps'
import { PhotoApps, Picked, noPhotoApps } from './photoAppsSchema'
import { notSent, sendKey, whyOf } from './pictureFailure'
import { LoadPictureReport, cameAgain } from './pictureLog'
import { PictureReport } from './pictureLogSchema'
import * as Pictures from './pictures'
import * as Pins from './pins'
import { PinsState, initialPins } from './pinsSchema'
import { PlacesState, initialPlaces } from './places'
import * as Places from './placesView'
import * as PlayFiles from './playFiles'
import { PlayFilesState, initialPlayFiles } from './playFilesState'
import {
  PLAYBACK_RATES,
  adjacentTrack,
  currentPlayer,
  trackOf,
  trackTitle,
} from './player'
import { PollState, initialPolls, pollMedia } from './poll'
import * as Polls from './pollView'
import * as Proxies from './proxy'
import { ProxyPanel } from './proxySchema'
import { handleOf } from './reachSchema'
import * as Reactions from './reactions'
import { ReactorList } from './reactionsSchema'
import * as ReadHere from './readHere'
import { replaceUpdates } from './replaceMedia'
import { ReplyDialog, ReplyTarget } from './replySchema'
import * as Replying from './replying'
import { type CustomShown, customEmojiIds, markdownOf } from './richText'
import * as Rooms from './rooms'
import { Rooms as RoomsState } from './roomsSchema'
import * as RoomsView from './roomsView'
import { rosterDialog, rosterUpdates } from './roster'
import { Roster } from './rosterSchema'
import * as Scheduling from './schedule'
import { ScheduleState, initialSchedule } from './scheduled'
import { type SendHow, plainHow } from './sendHow'
import { SendOptions } from './sendOptions'
import { SendPreviewState, batchesOf } from './sendPreview'
import * as SendPreview from './sendPreviewView'
import * as SenderSearch from './senderSearch'
import { SettingsTab } from './settingsSchema'
import * as SettingsView from './settingsView'
import * as ShareIn from './shareIn'
import { Shared } from './shareInSchema'
import * as ShareTargets from './shareTargets'
import { ShareChats } from './shareTargetsSchema'
import { chatShell, loadingShell } from './shellView'
import * as Shortcuts from './shortcutActions'
import { ShortcutCapture, ShortcutSettings } from './shortcuts'
import * as ShownChat from './shownChat'
import { ShownChats, noShownChats, restoredShownChats } from './shownChatState'
import * as Sims from './sims'
import { SimPick } from './simsSchema'
import { LOGIN_KEYS, givesKeys, takesKeys } from './slackLogin'
import * as Spam from './spam'
import { ReportingSpam } from './spamSchema'
import { SpeechState, initialSpeech } from './speech'
import * as Speech from './speechUpdates'
import * as Stars from './stars'
import { StarsState } from './starsSchema'
import * as Shelf from './stickerShelf'
import * as Stories from './stories'
import * as StoriesView from './storiesView'
import * as StoryPlaces from './storyPlaces'
import { StoriesState, initialStories, storedSeen } from './storySchema'
import * as Suggest from './suggest'
import { Caret, Suggestions } from './suggestSchema'
import { Took, heardDraft, takeDraft, tookNothing } from './takenDraft'
import {
  Account,
  MessageActions,
  StickerItem,
  StickerPack,
  accountFaces,
  beginLogin,
  beginNetworkLogin,
  desktopFailure,
  savableUrl,
  inApp,
  kindForFile,
  lineFrom,
  liveUpdates,
  loadAccount,
  loadMessages,
  loadPresence,
  keepSecret,
  markRead,
  readPrivately,
  resendMessages,
  openSecret,
  pinnedMessage,
  pollAccount,
  removeConnection,
  restoreAccounts,
  restoreNetwork,
  saveDraft,
  savesNatively,
  sendMedia,
  sendMessage,
  setOnline,
  showable,
  submitCode,
  submitEmail,
  submitPassword,
  savedMessages,
  setBackgroundDownload,
  shellFeatures,
  shellNetworks,
} from './telegram'
import { inAndroidApp, telegramApp } from './telegramApp'
import { topicModel } from './topicSchema'
import * as Topics from './topics'
import { readTopicHere } from './topicsHere'
import { activityHandlers, activitySubscriptions } from './typing'
import { Undoable, toldArchived, undoable } from './undo'
import {
  UnreadMark,
  isPast,
  markAround,
  markOf,
  markPage,
  readBefore,
} from './unreadMark'
import * as Unseen from './unseen'
import { Shown, Unseen as UnseenState } from './unseenSchema'
import * as Unsent from './unsentTexts'
import { canRecordVideoNotes } from './videoRecorder'
import * as VideoSizesOf from './videoSizes'
import { VideoSizes } from './videoSizesSchema'
import { type WhoSteps, openWho, whoUpdates } from './who'
import { WhoState, noWho } from './whoSchema'
import { english, locale, speak, t, told } from './words'
import * as Writer from './writer'
import { WriterMessage } from './writerSchema'
import * as WritingRules from './writing'
import { Writing } from './writingSchema'

export { Message }

/** Per-device settings, kept in localStorage. */
export const Settings = Schema.Struct({
  // Read receipts, typing and online status stay off everywhere.
  ghost: Schema.Boolean,
  // ...or only in these chats.
  ghostChats: Schema.Array(Schema.String),
  // A person's own switch, by each private chat with them (ghost.ts).
  ghostPeople: Schema.optional(Schema.Record(Schema.String, PersonGhost)),
  // Whom a network shows no online status, and whether this app asked.
  ghostHidden: Schema.optional(Schema.Record(Schema.String, Schema.Boolean)),
  // Whether the last message deleted went for the others too, where there
  // was a choice: the next one's box is as it was left. Not for whole chats.
  deleteForAll: Schema.optional(Schema.Boolean),
  // It was said that "Mark as read" in ghost mode stays on this device.
  toldReadHere: Schema.optional(Schema.Boolean),
  // Hide the app from screen capture where the shell can.
  streamer: Schema.Boolean,
  // Download every chat's whole history in the background.
  download: Schema.optional(Schema.Boolean),
  // Android notifications through Google's FCM where a network sends
  // them, instead of a UnifiedPush distributor (Sunup).
  nativePush: Schema.optional(Schema.Boolean),
  // The desktop app's own notifications of new messages; on unless turned
  // off (notices.ts).
  notices: Schema.optional(Schema.Boolean),
  // The Android app stays connected to WhatsApp, which sends it no
  // pushes, while it is closed. On unless turned off.
  stayConnected: Schema.optional(Schema.Boolean),
  // And to Messenger, which sends no pushes for its encrypted chats. Off
  // unless turned on.
  stayMessenger: Schema.optional(Schema.Boolean),
  // The accounts whose notifications are off on this Android phone
  // (accountPushes.ts).
  quietAccounts: Schema.optional(Schema.Array(Schema.String)),
  // The browser shows new messages as notifications while the site is
  // closed (Web Push, docs/plans/web-push.md). Not in the apps.
  notify: Schema.optional(Schema.Boolean),
  // Chats with someone joined across networks show as one row
  // (addressBookView.ts).
  onePerPerson: Schema.optional(Schema.Boolean),
  // The account each chat of several own accounts is written as, by the
  // chat's name for all of them (ones.ts).
  writeAs: Schema.optional(Schema.Record(Schema.String, Schema.String)),
  // The phone's address book was imported: read again while allowed.
  phoneContacts: Schema.optional(Schema.Boolean),
  // The keyboard shortcuts changed from the usual ones (shortcuts.ts).
  shortcuts: Schema.optional(ShortcutSettings),
  // A double tap's reaction where the network keeps none (reactions.ts).
  quickReaction: Schema.optional(Schema.String),
  // The app's own words (languages.ts); English unless chosen.
  language: Schema.optional(KeptLanguage),
  // Colours, background, text size, night by itself (look.ts).
  look: Schema.optional(Look),
  // The bar with everyone's stories above the chat list; off unless turned
  // on (storyPlaces.ts).
  storyBar: Schema.optional(Schema.Boolean),
  // The chats in Android's share menu; the recent ones unless changed
  // (shareTargets.ts).
  shareChats: Schema.optional(ShareChats),
  // Which chats are shown and notify (shownChat.ts). Chats with nothing but
  // a network's own line are hidden unless turned off.
  hideServiceChats: Schema.optional(Schema.Boolean),
  // By network, where chosen: strangers never answered wait apart.
  strangersApart: Schema.optional(Schema.Record(Schema.String, Schema.Boolean)),
  // Of those, the chats to show all the same.
  shownStrangers: Schema.optional(Schema.Array(Schema.String)),
  // Shared posts and stories do not notify.
  quietShares: Schema.optional(Schema.Boolean),
  // What a chat loads before a tap (autoLoad.ts).
  autoLoad: Schema.optional(AutoLoad),
})
export type Settings = typeof Settings.Type

/** A track in a player: what plays, whether it plays, and where. */
const Player = Schema.Struct({
  track: AudioTrack,
  playing: Schema.Boolean,
  time: Schema.Number,
  duration: Schema.Number,
  seekAt: Schema.Number,
  seekNonce: Schema.Number,
})
type Player = typeof Player.Type

export const Model = Schema.Struct({
  login: Login,
  // The composer's attach menu (attachMenu.ts).
  attachMenu: AttachMenuState,
  // Taking a photo or video (cameraView.ts), and the files about to be sent
  // with their caption (sendPreviewView.ts).
  camera: CameraState,
  sendPreview: SendPreviewState,
  // A photo or video of them being edited (mediaEditorView.ts).
  mediaEditor: MediaEditorState,
  // The music library (library.ts).
  library: LibraryState,
  // Polls: ticks before Vote, the new-poll dialog (pollView.ts).
  polls: PollState,
  // The map and contact pickers, and live locations shared now (places.ts).
  places: PlacesState,
  // The Send button's menu, the schedule picker and a chat's scheduled
  // messages (schedule.ts).
  schedule: ScheduleState,
  // Reminders and snoozed chats (later.ts).
  later: LaterState,
  // Contacts and people joined across networks (addressBookView.ts).
  addressBook: AddressBookState,
  // Links' play and download buttons and their downloads (linkMedia.ts).
  linkMedia: LinkMediaState,
  // Files sent as plain files that play (playFiles.ts).
  playFiles: PlayFilesState,
  // Voice messages as text (speech.ts).
  speech: SpeechState,
  phone: Secret,
  // The number a login begins with (phoneForm.ts): its country, '' for none,
  // and the code's field, digits only.
  countryIso: Schema.String,
  countryDial: Schema.String,
  countryQuery: Schema.String,
  recentCountries: Schema.Array(Schema.String),
  guessedCountry: Schema.String,
  countryOpen: Schema.Boolean,
  authEntry: Schema.Literals(['Qr', 'Phone']),
  theme: Schema.Literals(['Day', 'Night']),
  // The folder tab: 'All', a kind ('Personal', 'Groups', 'Channels'), or a
  // Telegram folder (`folderTab` in networks.ts).
  folder: Schema.String,
  passkeyNote: Schema.Boolean,
  answer: Secret,
  status: Schema.Literals(['Ready', 'Busy']),
  error: Schema.String,
  accounts: Schema.Array(Account),
  // The open chat's account ('' with no accounts): it follows the chat
  // (`openChatStep`), nobody selects it. With no chat open it is the last
  // chat's, and decides nothing.
  selectedAccountId: Schema.String,
  // The page runs in the desktop or Android app, not a browser.
  inApp: Schema.Boolean,
  // The page runs in the Android app.
  androidApp: Schema.Boolean,
  // The networks this shell has a client for (networks.ts).
  networks: Schema.Array(Network),
  // What the shell reported its networks on the Rust trait have; the page
  // prefers it to its own table (networks.ts).
  reportedFeatures: Schema.Array(ReportedFeatures),
  query: Schema.String,
  draft: Schema.String,
  // Times a send took the composer's text: the field then shows `draft`
  // even when the page's draft looks unchanged (typed and sent before the
  // page drew the typing, it went from '' to '' again).
  draftTaken: Schema.Number,
  // What the last of them took, and the field's text as it reported it while
  // that still had it (takenDraft.ts).
  draftTook: Took,
  draftAhead: Schema.Option(Schema.String),
  // The number of the last text heard from the composer's field: with an
  // older one the field knows that `draft` lacks what was typed since.
  draftHeard: Schema.Number,
  // Times the composer was asked to take the focus: a message was chosen to
  // answer or edit (composerFocus.ts).
  composerFocus: Schema.Number,
  maybeOpenChatId: Schema.Option(Schema.String),
  menuOpen: Schema.Boolean,
  headerMenuOpen: Schema.Boolean,
  // The panel under the composer: emoji, or the sticker packs.
  composerTool: Schema.Literals(['Closed', 'Emoji', 'Stickers', 'Gifs']),
  // Its GIFs (gifs.ts).
  gifs: GifPanel,
  // The sizes of the video in the viewer (videoSizes.ts).
  videoSizes: Schema.Option(VideoSizes),
  // What the record button records: a voice message or a round video
  // message (a click on it switches, as in Telegram).
  recordMode: Schema.Literals(['Voice', 'Video']),
  // A voice or round video message being recorded: how long, the
  // microphone's recent levels for the live bars, whether Send was
  // pressed, whether the button is still held (let go, it sends), and
  // whether letting go now would cancel it.
  recording: Schema.Option(
    Schema.Struct({
      kind: Schema.Literals(['Voice', 'Video']),
      send: Schema.Boolean,
      elapsed: Schema.Number,
      levels: Schema.Array(Schema.Number),
      held: Schema.Boolean,
      cancelling: Schema.Boolean,
      // A round video's camera: the front one, and how many there are
      // (the flip shows with two or more).
      front: Schema.Boolean,
      cameras: Schema.Number,
    }),
  ),
  headerTool: Schema.Literals(['Closed', 'Search']),
  autoDeleteOpen: Schema.Boolean,
  // The chat menu's "Ghost mode", its answers shown.
  ghostMenuOpen: Schema.Boolean,
  // "Mute", in the chat's or a row's menu, with its choices shown.
  muteMenuOpen: Schema.Boolean,
  // The accounts the open chat can be written as (writer.ts).
  writerOpen: Schema.Boolean,
  // The open chat's Delete chat dialog: the chat, and whether "Also delete
  // for" is ticked.
  deletingChat: Schema.Option(
    Schema.Struct({
      chatId: Schema.String,
      revoke: Schema.Boolean,
      // As every own account that is in it, not this one alone.
      everywhere: Schema.optional(Schema.Boolean),
    }),
  ),
  // The chat about to be reported as spam (spam.ts).
  reportingSpam: Schema.Option(ReportingSpam),
  // The Log out dialog: the account, and whether Telegram is logging it out.
  loggingOut: Schema.Option(
    Schema.Struct({ accountId: Schema.String, busy: Schema.Boolean }),
  ),
  faces: Schema.Array(StoredFace),
  fixturePreview: Schema.Boolean,
  // From page load until the saved session is restored (or there is none):
  // the view shows a loading chat list instead of the login card.
  starting: Schema.Boolean,
  // Object URLs of downloaded files, by `account:fileId`; '' while loading,
  // 'failed' when the download failed.
  files: Schema.Record(Schema.String, Schema.String),
  // The pictures among them that failed lately (pictures.ts).
  pictures: Schema.Record(Schema.String, Pictures.FailedPicture),
  // Running self-destruct timers: when each ends, ms since the epoch.
  countdowns: Schema.Record(Schema.String, Schema.Number),
  // The clock for those timers, advanced each second while one runs.
  now: Schema.Number,
  // The fullscreen media viewer: the message it shows.
  viewer: Schema.Option(
    Schema.Struct({
      chatId: Schema.String,
      messageId: Schema.String,
      // Opened from the chat's profile: it steps through the profile's
      // photos and videos rather than the thread's.
      profile: Schema.optional(Schema.Boolean),
      // Someone's profile photos or a post (stories.ts): it steps through
      // those.
      gallery: Schema.optional(Schema.Boolean),
    }),
  ),
  // Profile photos, stories and posts (stories.ts).
  stories: StoriesState,
  // The photos panel: the account's own photos or a group's (ownPhotos.ts).
  ownPhotos: Schema.Option(OwnPhotosPanel),
  // Whether each account may send SMS and MMS (carriage.ts).
  carrierTexts: CarrierStates,
  // The choice of a SIM card for a chat (sims.ts).
  simPick: Schema.Option(SimPick),
  // What may be written in the open chat (writing.ts).
  writing: Writing,
  // Chats that turned out to take nothing when they were opened: of several
  // own accounts in one, another is chosen (ones.ts). Apart from `writing`,
  // which changes each second of slow mode, as the chat list asks for it.
  shutChats: Schema.Array(Schema.String),
  // Looking after groups, channels, folders and people (rooms.ts).
  rooms: RoomsState,
  // The panel with the account's own bio (ownBio.ts).
  ownBio: Schema.Option(OwnBioPanel),
  // The custom emoji the open chat takes (emojiPacks.ts).
  emojiPacks: EmojiPacks,
  // The panel opened from a chat, a person or an account (aside.ts), and
  // what people say about now, by chat.
  aside: Schema.Option(Aside),
  statusTexts: Schema.Record(Schema.String, Schema.String),
  // Bots' menus and keyboards, checklists, effects, the open article
  // (extrasSchema.ts).
  extras: ExtrasState,
  // The composer's link's card (linkCard.ts).
  linkCard: LinkCardState,
  // The open chat's pinned messages (pins.ts), a list of people (roster.ts),
  // the search with filters (finder.ts), and messages getting another file,
  // by chat/message (replaceMedia.ts).
  pins: PinsState,
  // The list of starred messages (stars.ts).
  stars: Schema.Option(StarsState),
  roster: Schema.Option(Roster),
  finder: Schema.Option(Finder),
  replacing: Schema.Array(Schema.String),
  // An account's settings on its network (accountPanel.ts).
  accountPanel: Schema.Option(AccountPanel),
  // The person's own background picture, and the looks networks keep for
  // chats (look.ts).
  wallpaper: Schema.String,
  chatLooks: ChatLooks,
  // What another app shared, until a chat is picked (shareIn.ts).
  shared: Schema.Option(Shared),
  // The phone's photo apps, and what was picked in one while it is read
  // (photoApps.ts).
  photoApps: PhotoApps,
  pickedIn: Schema.Option(Picked),
  // What is searched for while chats are chosen for the share menu.
  shareChatsQuery: Schema.Option(Schema.String),
  // The chat being saved to files (export.ts).
  exporting: Schema.Option(ExportPanel),
  // The PIN over the app (appLock.ts).
  appLock: AppLock,
  // The device is on mobile data (autoLoad.ts).
  mobileData: Schema.Boolean,
  // What the last crash left, or nothing (crash.ts).
  crashReport: Schema.String,
  // The pictures that failed lately (pictureLog.ts).
  pictureReport: PictureReport,
  // A chat's encryption (chatKey.ts).
  chatKey: Schema.Option(ChatKeyPanel),
  // A network's proxies (proxy.ts).
  proxyPanel: Schema.Option(ProxyPanel),
  // Who or what each chat is, as last heard: its profile opens with it, and
  // asks again.
  chatInfos: Schema.Record(Schema.String, ProfileInfo),
  // The open chat's profile, beside it or over it.
  profile: Schema.Option(ProfileState),
  // The page of someone with no chat here, and where Back goes (who.ts).
  who: WhoState,
  // The round video message playing (or paused) in its circle.
  roundVideo: Schema.Option(Player),
  // The player bar's speed, for every track (1, 1.5 or 2).
  playbackRate: Schema.Number,
  // The voice note or audio file in the player, and where it is.
  audio: Schema.Option(Player),
  // Big files moving, by `account:fileId`: bytes done of total.
  transfers: Schema.Record(
    Schema.String,
    Schema.Struct({
      done: Schema.Number,
      total: Schema.Number,
      upload: Schema.Boolean,
    }),
  ),
  // Last seen, by private chat id.
  presence: Schema.Record(Schema.String, Presence),
  // Typing status: who is doing what in each chat, and what this account
  // reported last (activity.ts, typing.ts).
  activity: ActivityState,
  // Whether the account is in a chat opened outside its list (search, a
  // forward, a link), by chat id; Join shows where it is not (join.ts).
  membership: Schema.Record(Schema.String, Membership),
  // An invite link's dialog.
  invite: Schema.Option(InviteDialog),
  // The accounts' message requests (join.ts).
  requests: Requests,
  // Who ever wrote in the private chats (shownChat.ts).
  shownChats: ShownChats,
  // People on the networks: found, asking, a chat's person, New group
  // (people.ts).
  people: PeopleState,
  // Temporary ids of sent messages that already got their server id
  // (`Outgoing.inChat`).
  replacedIds: Schema.Array(Schema.String),
  /** Messages that keep the row they had under an earlier id. */
  messageRows: Schema.Array(MessageRow),
  // Files on their way out, and those that failed (outgoing.ts).
  outgoing: Schema.Array(OutgoingSend),
  /** Accounts that had a text on its way when the app closed, not looked for
   *  yet (unsentTexts.ts). */
  unsentOf: Schema.Array(Schema.String),
  // How often each account's login was renewed since the page loaded.
  renewals: Schema.Record(Schema.String, Schema.Number),
  // Each account's connection to Telegram.
  connection: Schema.Record(Schema.String, Connection),
  // Why each account's chats could not be loaded, '' once they were
  // (accountTrouble.ts).
  trouble: Schema.Record(Schema.String, Schema.String),
  // The network's own page where the person has to do something before the
  // account goes on, by account.
  actionPages: Schema.Record(Schema.String, Schema.String),
  // Each account's Telegram folders, in its order.
  folders: Schema.Record(Schema.String, Schema.Array(Folder)),
  // The pinned message each chat's bar shows, by chat id.
  pinnedBar: Schema.Record(Schema.String, ChatLine),
  // The chat list shows the Archive instead of the main list.
  archiveOpen: Schema.Boolean,
  // Telegram's search for the chat-list query: chats, then messages.
  search: Schema.Struct({
    query: Schema.String,
    status: Schema.Literals(['Idle', 'Loading', 'Done']),
    // The accounts that have not answered yet, and those that could not.
    waiting: Schema.Array(Schema.String),
    failed: Schema.Array(Schema.String),
    // Enter was pressed for it: the networks that wait for that are asked.
    entered: Schema.optional(Schema.Boolean),
    chats: Schema.Array(
      Schema.Struct({ face: StoredFace, global: Schema.Boolean }),
    ),
    messages: Schema.Array(
      Schema.Struct({ chatId: Schema.String, line: ChatLine }),
    ),
  }),
  // Search in the open chat (the header's Search): its results, newest
  // first, and the one shown.
  chatSearch: Schema.Struct({
    chatId: Schema.String,
    // What is typed, and what the results are for.
    query: Schema.String,
    searched: Schema.String,
    status: Schema.Literals(['Idle', 'Loading', 'Done', 'Failed']),
    results: Schema.Array(ChatLine),
    index: Schema.Number,
    // "from:" one member, and the member picker (senderSearch.ts).
    ...senderSearchFields,
  }),
  // A message's Details dialog (details.ts).
  details: Schema.Option(DetailsState),
  // The open chat's kept deleted messages, listed (deletedView.ts).
  deletedList: Schema.Option(DeletedState),
  // Messenger's encrypted backup: where each account stands with it, and
  // the dialog that restores earlier messages (backup.ts).
  backups: Schema.Record(Schema.String, BackupState),
  backupDialog: Schema.Option(BackupDialog),
  // The accounts native notifications need a new session for, and the
  // dialog that makes one (cloneLogin.ts).
  cloneWanted: Schema.Array(Schema.String),
  cloneDialog: Schema.Option(CloneDialog),
  // The composer answers this message, or edits it.
  reply: Schema.Option(ReplyTarget),
  // Which part of it is answered, or where (replying.ts).
  replyDialog: Schema.Option(ReplyDialog),
  editing: Schema.Option(
    Schema.Struct({ chatId: Schema.String, messageId: Schema.String }),
  ),
  // A message's context menu: where, and what Telegram allows (loading).
  messageMenu: Schema.Option(
    Schema.Struct({
      chatId: Schema.String,
      messageId: Schema.String,
      x: Schema.Number,
      y: Schema.Number,
      actions: Schema.Option(MessageActions),
      // Every reaction shows, not only the first ones.
      everyReaction: Schema.optional(Schema.Boolean),
    }),
  ),
  // Who reacted to a message, and each account's double tap reaction, by
  // account (reactions.ts).
  reactors: Schema.Option(ReactorList),
  quickReactions: Schema.Record(Schema.String, Schema.String),
  // Messages picked in the open chat, to forward or delete together.
  selection: Schema.Option(
    Schema.Struct({ chatId: Schema.String, ids: Schema.Array(Schema.String) }),
  ),
  // The chat picker for forwarding, the messages on their way to each chat
  // picked, and how many such runs there have been (forward.ts).
  forward: Schema.Option(ForwardPicker),
  forwards: Schema.Array(ForwardRun),
  forwardCount: Schema.Number,
  // The delete dialog: which messages, whether for everyone, and what their
  // network allows for all of them (asked: it has not said yet).
  deleting: Schema.Option(
    Schema.Struct({
      chatId: Schema.String,
      messageIds: Schema.Array(Schema.String),
      forAll: Schema.Boolean,
      canForAll: Schema.Boolean,
      canForSelf: Schema.Boolean,
      // What goes besides, as the network has it all as one message.
      goesWith: Schema.Array(Schema.String),
      asking: Schema.Boolean,
    }),
  ),
  // A chat row's context menu: pin, archive, mute, read.
  chatMenu: Schema.Option(
    Schema.Struct({
      chatId: Schema.String,
      x: Schema.Number,
      y: Schema.Number,
    }),
  ),
  // The sticker panel: the account's packs and recent stickers, and the
  // tab shown ('recent' or a pack id).
  stickers: Schema.Struct({
    status: Schema.Literals(['Idle', 'Loading', 'Loaded', 'Failed']),
    packs: Schema.Array(StickerPack),
    recent: Schema.Array(StickerItem),
    tab: Schema.String,
  }),
  // The app's own stickers, and the other accounts' (stickerShelf.ts).
  shelf: ShelfState,
  // A sticker pack opened from a sticker; its stickers once loaded.
  pack: Schema.Option(
    Schema.Struct({
      setId: Schema.String,
      pack: Schema.Option(StickerPack),
      busy: Schema.Boolean,
    }),
  ),
  // Translations by `chatId/messageId`: '' while loading, 'failed'.
  translations: Schema.Record(Schema.String, Schema.String),
  // Messages whose earlier (edited) texts are shown, by `chatId/messageId`.
  shownEarlier: Schema.Array(Schema.String),
  // Whether the open thread shows its newest message (then no buttons to
  // its first or newest message float over it), and a count bumped to
  // scroll it back to the newest.
  threadAtEnd: Schema.Boolean,
  // The open chat's mentions and reactions not seen yet (unseen.ts).
  unseen: Schema.Option(UnseenState),
  // What of the open chat was on the screen when it last came to rest.
  onScreen: Schema.Option(Shown),
  endNonce: Schema.Number,
  // The message field's caret, or what is chosen in it (none: at the end),
  // what the page asks it to choose, and what is suggested for the word
  // there (suggest.ts) or was closed, by where that word starts.
  caret: Schema.Option(Caret),
  chooseInField: Schema.Option(
    Schema.Struct({ ...Caret.fields, nonce: Schema.Number }),
  ),
  suggestions: Schema.Option(Suggestions),
  suggestionsClosed: Schema.Option(Schema.Number),
  // The address asked for a link in it (formatting.ts).
  linkField: Schema.Option(LinkField),
  // The open chat's "Unread messages" line (unreadMark.ts).
  unreadMark: Schema.Option(UnreadMark),
  // Where the open thread scrolls to: a message, highlighted.
  jump: Schema.Option(
    Schema.Struct({
      chatId: Schema.String,
      messageId: Schema.String,
      nonce: Schema.Number,
    }),
  ),
  // A message looked for page by page in a chat's older history, and how
  // many more pages to ask for (`seekOn`).
  seeking: Schema.Option(
    Schema.Struct({
      chatId: Schema.String,
      messageId: Schema.String,
      pages: Schema.Number,
      // Of another own account, whose ids are others: known by these.
      like: Schema.optional(
        Schema.Struct({ date: Schema.Number, text: Schema.String }),
      ),
    }),
  ),
  // Per-device settings: ghost mode (globally, or per chat) and streamer
  // mode.
  settings: Settings,
  settingsOpen: Schema.Boolean,
  settingsTab: SettingsTab,
  // What is looked for among the settings (settingsView.ts).
  settingsQuery: Schema.String,
  // The shortcut in the settings that waits for its new keys.
  shortcutCapture: Schema.Option(ShortcutCapture),
  // The chat chosen last with the keyboard, whose row the list shows.
  listScroll: Schema.Struct({ id: Schema.String, nonce: Schema.Number }),
  // Which account is it for? (accountManager.ts)
  accountChooser: Schema.Option(AccountChooser),
  // "Go to the first message" loading a chat's whole history: how far, of
  // about how many (0: unknown), a flood wait in seconds, and whether the
  // popup shows (only once it takes a while).
  firstLoad: Schema.Option(
    Schema.Struct({
      accountId: Schema.String,
      chatId: Schema.String,
      loaded: Schema.Number,
      total: Schema.Number,
      wait: Schema.Number,
      shown: Schema.Boolean,
    }),
  ),
  // Each account's background download of every chat, as last reported.
  backfill: Schema.Record(Schema.String, BackfillStatus),
  // A short note at the top ("Saved to Downloads"); '' for none.
  notice: Schema.String,
  // What that note's Undo takes back (undo.ts).
  undo: Schema.Option(Undoable),
  // The page is on screen, for online status.
  visible: Schema.Boolean,
  // Since when the page has been hidden (ms since the epoch).
  hiddenSince: Schema.Option(Schema.Number),
  // The emoji panel's section ('Recent', or a section's name), and the
  // emoji used last, newest first (kept in localStorage).
  emojiTab: Schema.String,
  recentEmoji: Schema.Array(Schema.String),
  // Custom emoji stickers by `account\u0000id`; 'asked' while Telegram is
  // asked, and for ids it does not know.
  customEmoji: Schema.Record(
    Schema.String,
    Schema.Union([CustomEmoji, Schema.Literal('asked')]),
  ),
  // The browser has a network connection.
  browserOnline: Schema.Boolean,
  // Saves waiting for their file to download.
  pendingSave: Schema.Array(
    Schema.Struct({ fileId: Schema.Number, name: Schema.String }),
  ),
  // Mark-reads that failed, tried once more when their account is
  // connected again: at most one per chat.
  unsentReads: Schema.Array(
    Schema.Struct({
      accountId: Schema.String,
      chatId: Schema.String,
      messageIds: Schema.Array(Schema.String),
    }),
  ),
  // Chats read here while the network still counts them, by id
  // (readHere.ts): in ghost mode, or until it took the read mark.
  readHere: Schema.Record(Schema.String, ReadHere.ReadHere),
  // Chats marked unread by hand while a read mark of theirs may wait: it
  // would undo that, so they are marked again once it went.
  unreadAgain: Schema.Array(Schema.String),
  // Forums' topic lists, and the topics and comment threads the page
  // knows, by their chat ids (topics.ts).
  ...topicModel,
})
export type Model = typeof Model.Type

/** The browser shows notifications (Web Push), so the page manages them. */
const notifying = (model: Model): boolean =>
  !model.inApp && !model.fixturePreview && model.settings.notify === true

/** The accounts whose pushes the browser takes: Telegram's, there. */
const pushAccounts = (
  accounts: ReadonlyArray<Account>,
): ReadonlyArray<string> =>
  accounts
    .filter(account => account.network === 'telegram')
    .map(account => account.id)

/**
 * While notifications are on, accounts the page has (again) get their
 * subscription: at start and after a login.
 */
const registerPush = (
  $: Component.Step<Model, Message, never>,
  accounts: ReadonlyArray<Account>,
): Component.Step<Model, Message, never> => {
  // One added twice would notify twice.
  const accountIds = pushAccounts(
    accounts.filter(account => !Duplicates.isExtra($.model, account.id)),
  )
  return notifying($.model) && accountIds.length > 0
    ? $.run(Commands.RegisterPush.make({ accountIds }))
    : $
}

/** A chat opened here: its notification comes down, whichever of the own
 *  accounts in it that is of (ones.ts). */
const closeNotifications = (
  $: Component.Step<Model, Message, never>,
  accountId: string,
  chatId: string,
): Component.Step<Model, Message, never> =>
  notifying($.model)
    ? Ones.forAllOf($, chatId, (step, id) =>
        step.run(
          Commands.CloseChatNotifications.make({
            accountId: id === chatId ? accountId : accountIdOf(step.model, id),
            chatId: id,
          }),
        ),
      )
    : Notices.seen($, chatId)

/**
 * Opens a chat: its history (loaded if new), presence for a person. With
 * `load` false the caller loads the history itself (around a message).
 */
export const openChatStep = (
  $: Component.Step<Model, Message, never>,
  id: string,
  load = true,
): Component.Step<Model, Message, never> => {
  // Every account's chats share the list: opening one makes its account the
  // selected one, which all that follows acts for.
  const owner = accountOfChat($.model.accounts, id)
  if (owner !== undefined && owner.id !== $.model.selectedAccountId) {
    return openChatStep(selectAccount($, owner.id), id, load)
  }
  const { model } = $
  // A forum opens to its topic list (topics.ts); a jump into it opens its
  // messages.
  if (load && Topics.opensTopics(model, id)) {
    return openChatStep($, Topics.topicListId(id))
  }
  const face = model.faces.find(item => item.id === id)
  const known = face !== undefined && face.lines.length > 0
  if (Option.contains(model.maybeOpenChatId, id)) {
    return $.evolve(closedMenus)
  }
  // Read here, a message is not new again.
  const row =
    Topics.unreadRow(model, id) ??
    (face === undefined ? undefined : ReadHere.faceHere(model.readHere, face))
  const unread = row?.unread ?? 0
  const mark = load
    ? markOf(
        id,
        unread,
        // The network's stays where it was while it is read here only.
        IDS_IN_ORDER.has(networkOfChat(model, id)) && !(id in model.readHere)
          ? row?.readInbox
          : undefined,
        row?.unreadAtLeast,
      )
    : Option.none()
  const opened = storeDraft($).evolve({
    maybeOpenChatId: Option.some(id),
    draft: draftFor(model, id),
    // A recording, a reply, an edit, a selection and a search belong to
    // the chat they were started in.
    recording: Option.none(),
    writing: WritingRules.noWriting,
    shutChats: [],
    ...leftChat,
    ...closedMenus,
    unreadMark: known
      ? Option.map(mark, found => markPage(found, face.lines))
      : mark,
  })
  if (model.fixturePreview || model.selectedAccountId === '') {
    return opened
  }
  if (Topics.isTopicList(id)) {
    return Topics.loadTopicList(opened, id)
  }
  const accountId = model.selectedAccountId
  const dialog = model.accounts.some(account =>
    account.chats.some(chat => chat.id === id && chat.kind === 'Dialog'),
  )
  const begun = Bots.openedBotChat(opened, id)
  const presence = closeNotifications(
    dialog ? begun.run(LoadPresence.make({ accountId, chatId: id })) : begun,
    accountId,
    id,
  )
  // Opening a chat marked unread by hand clears the mark, as in Telegram.
  const how = Ghost.readHow(model, id)
  const asked = Unseen.askUnseen(presence, id)
  const next =
    face?.markedUnread === true && how === 'told'
      ? asked
          .evolve({
            faces: faces =>
              faces.map(item =>
                item.id === id ? { ...item, markedUnread: false } : item,
              ),
          })
          .run(
            Commands.ChangeChat.make({
              accountId,
              chatId: id,
              change: 'Read',
              archived: face.archived === true,
            }),
          )
      : face?.markedUnread !== true
        ? asked
        : how === 'here'
          ? readOnlyHere(asked, id)
          : readWhole(asked, accountId, id)
  return known
    ? // Messages that came while another account was selected have not
      // loaded their files or asked about their links yet.
      markOpenRead(
        seekUnread(loadLineAssets(next, accountId, face.lines), id),
        id,
        face.lines,
      )
    : load
      ? historyLoading(next, id).run(
          LoadHistory.make({ accountId, chatId: id }),
        )
      : historyLoading(next, id)
}

/** A row of the list: where the open chat is the same one of another own
 *  account, that stays. */
const openRow = (
  $: Component.Step<Model, Message, never>,
  id: string,
): Component.Step<Model, Message, never> =>
  Option.exists(
    $.model.maybeOpenChatId,
    open => open !== id && Ones.isSameChat($.model, id, open),
  )
    ? $.evolve(closedMenus)
    : openChatStep($, id)

/**
 * The unread messages of a chat being opened begin before its newest page:
 * the history around the last one read is loaded, and the thread opens
 * there. Until then nothing is marked read (`markOpenRead`), so leaving the
 * chat keeps its place.
 */
const seekUnread = (
  $: Component.Step<Model, Message, never>,
  chatId: string,
): Component.Step<Model, Message, never> => {
  const { model } = $
  const mark = Option.getOrUndefined(model.unreadMark)
  const face = model.faces.find(item => item.id === chatId)
  const lastRead =
    mark === undefined || mark.chatId !== chatId || face?.newer !== undefined
      ? undefined
      : readBefore(mark, (Topics.unreadRow(model, chatId) ?? face)?.readInbox)
  return mark === undefined || lastRead === undefined
    ? $
    : $.evolve({
        unreadMark: Option.some({ ...mark, seeking: lastRead }),
      }).run(
        Commands.LoadAround.make({
          accountId: accountIdOf(model, chatId),
          chatId,
          messageId: lastRead,
          unread: true,
        }),
      )
}

/** Another account's chat opens: what was the last account's goes. */
const selectAccount = (
  $: Component.Step<Model, Message, never>,
  id: string,
): Component.Step<Model, Message, never> =>
  storeDraft($).evolve({
    selectedAccountId: id,
    query: '',
    draft: '',
    maybeOpenChatId: Option.none(),
    ...closedMenus,
    ...leftChat,
    viewer: Option.none(),
    // The sticker panel is an account's.
    stickers: noStickers,
  })

const noStickers = {
  status: 'Idle',
  packs: [],
  recent: [],
  tab: 'recent',
} as const

/** What belongs to the open chat and goes when another one opens. */
const leftChat = {
  threadAtEnd: true,
  onScreen: Option.none(),
  unseen: Option.none(),
  reactors: Option.none(),
  caret: Option.none(),
  suggestions: Option.none(),
  suggestionsClosed: Option.none(),
  linkField: Option.none(),
  unreadMark: Option.none(),
  profile: Option.none(),
  who: noWho,
  // A round video plays in its thread: it stops when the chat is left.
  roundVideo: Option.none(),
  reply: Option.none(),
  replyDialog: Option.none(),
  editing: Option.none(),
  selection: Option.none(),
  messageMenu: Option.none(),
  jump: Option.none(),
  composerTool: 'Closed',
  headerTool: 'Closed',
  chatSearch: {
    chatId: '',
    query: '',
    searched: '',
    status: 'Idle',
    results: [],
    index: 0,
  },
  details: Option.none(),
  deletedList: Option.none(),
} as const

/** Marks a chat's history as loading, adding its face if it has none. */
const historyLoading = (
  $: Component.Step<Model, Message, never>,
  chatId: string,
): Component.Step<Model, Message, never> =>
  $.evolve({
    faces: faces =>
      faces.some(face => face.id === chatId)
        ? faces.map(face =>
            face.id === chatId
              ? { ...face, history: 'Loading' as const }
              : face,
          )
        : [
            ...faces,
            {
              id: chatId,
              time: '',
              preview: '',
              unread: 0,
              receipt: 'none' as const,
              lines: [],
              history: 'Loading' as const,
            },
          ],
  })

const loginError = desktopFailure
// Rows from the top of a thread at which the next older page loads.
const OLDER_THRESHOLD = 5
export const BeginLogin = Command.make(
  'BeginLogin',
  {
    args: {
      phone: Secret,
      qr: Schema.Boolean,
    },
  },
  ({ phone, qr }) =>
    Effect.gen(function* () {
      const random = yield* SecureRandom.SecureRandom
      const id = yield* random.uuidV4()
      return yield* Effect.tryPromise(() =>
        beginLogin(
          id,
          telegramApp.apiId,
          telegramApp.apiHash,
          Redacted.value(phone),
          qr,
        ),
      )
    }).pipe(
      Effect.provide(BrowserCrypto.layerSecureRandom),
      Effect.map(result =>
        Message.SucceededAuthenticate({ result, sourceId: '' }),
      ),
      Effect.catch(error =>
        Effect.succeed(
          Message.FailedAuthenticate({
            error: loginError(error.cause),
            sourceId: '',
          }),
        ),
      ),
    ),
)
/**
 * Begins logging in to a network other than Telegram as a new account: its
 * first QR code, or its login window (networkLogin.ts); `method`, the way in
 * the person chose where the network has more than one (Discord).
 */
export const BeginNetworkLogin = Command.make(
  'BeginNetworkLogin',
  {
    args: {
      network: Network,
      method: Schema.optional(LoginMethod),
      keys: Schema.optional(LoginKeys),
      again: Schema.optional(Schema.String),
      phone: Schema.optional(Secret),
      beside: Schema.optional(Schema.Boolean),
    },
  },
  ({ network, method, keys, again, phone, beside }) =>
    Effect.gen(function* () {
      const random = yield* SecureRandom.SecureRandom
      const id = yield* random.uuidV4()
      return yield* Effect.tryPromise(() =>
        network === 'telegram'
          ? Promise.reject(new Error('Telegram has its own login'))
          : beginNetworkLogin(
              network,
              id,
              method,
              // A pasted session goes with this device's time zone.
              method === 'Keys' && keys !== undefined
                ? [
                    ...keys.map(Redacted.value),
                    Intl.DateTimeFormat().resolvedOptions().timeZone,
                  ]
                : keys?.map(Redacted.value),
              again,
              phone === undefined ? undefined : Redacted.value(phone),
              beside,
            ),
      )
    }).pipe(
      Effect.provide(BrowserCrypto.layerSecureRandom),
      Effect.map(result =>
        Message.SucceededAuthenticate({ result, sourceId: '' }),
      ),
      Effect.catch(error =>
        Effect.succeed(
          Message.FailedAuthenticate({
            error: loginError(error.cause),
            sourceId: '',
          }),
        ),
      ),
    ),
)
const answerTo = {
  Code: submitCode,
  Email: submitEmail,
  EmailCode: submitCode,
  Password: submitPassword,
} as const satisfies Record<LoginAnswer, unknown>

const nothingTyped: Readonly<Record<LoginAnswer, string>> = {
  Code: english('Enter the code'),
  Email: english('Enter your e-mail address'),
  EmailCode: english('Enter the code'),
  Password: english('Enter your password'),
}

export const SubmitAnswer = Command.make(
  'SubmitAnswer',
  {
    args: { id: Schema.String, answer: Secret, step: LoginAnswer },
  },
  ({ id, answer, step }) =>
    Effect.tryPromise(() => answerTo[step](id, Redacted.value(answer))).pipe(
      Effect.map(result =>
        Message.SucceededAuthenticate({ result, sourceId: id }),
      ),
      Effect.catch(error =>
        Effect.succeed(
          Message.FailedAuthenticate({
            error: loginError(error.cause),
            sourceId: id,
          }),
        ),
      ),
    ),
)
export const Restore = Command.make('Restore', {}, () =>
  Effect.tryPromise(async () => {
    const [networks, features] = await Promise.all([
      shellNetworks(),
      shellFeatures(),
    ])
    const unread: Array<Network> = []
    // Telegram's accounts, then each other network's this shell has.
    const restored = await Promise.all(
      networks.map(network =>
        network === 'telegram'
          ? restoreAccounts(telegramApp.apiId, telegramApp.apiHash)
          : restoreNetwork(network).catch(() => {
              unread.push(network)
              return []
            }),
      ),
    )
    const accounts = restored.flat()
    const [faces, snoozes] = await Promise.all([
      Promise.all(accounts.map(account => accountFaces(account.id))),
      accounts.length === 0 ? [] : readSnoozes(),
    ])
    return {
      accounts,
      faces: faces.flat(),
      networks,
      unread,
      features,
      snoozes,
    }
  }).pipe(
    Effect.map(restored => Message.CompletedRestore(restored)),
    Effect.catch(() =>
      // What the shell can log in to is still said: the login needs it.
      Effect.promise(shellNetworks).pipe(
        Effect.map(networks =>
          Message.CompletedRestore({ accounts: [], networks }),
        ),
      ),
    ),
  ),
)
export const Refresh = Command.make(
  'Refresh',
  {
    args: { id: Schema.String },
  },
  ({ id }) =>
    Effect.tryPromise(() =>
      loadAccount(id).then(async account => ({
        account,
        faces: await accountFaces(id),
      })),
    ).pipe(
      Effect.map(({ account, faces }) =>
        Message.SucceededRefresh({ account, faces }),
      ),
      Effect.catch(() => Effect.succeed(Message.FailedRefresh())),
    ),
)
export const LoadHistory = Command.make(
  'LoadHistory',
  {
    args: {
      accountId: Schema.String,
      chatId: Schema.String,
      before: Schema.optional(Schema.String),
    },
  },
  ({ accountId, chatId, before }) =>
    Effect.tryPromise(() =>
      Promise.all([
        loadMessages(accountId, chatId, before),
        // The pinned bar comes with the newest page.
        before === undefined
          ? pinnedMessage(accountId, chatId).catch(() => undefined)
          : Promise.resolve(undefined),
      ]),
    ).pipe(
      Effect.map(([messages, pinned]) =>
        Message.LoadedHistory({
          id: chatId,
          ...(before === undefined ? {} : { older: true, before }),
          // Service messages are not shown, but still move the cursor.
          oldestId: messages[0]?.id,
          complete: messages.length === 0,
          lines: messages.map(lineFrom).filter(showable),
          ...(pinned === undefined ? {} : { pinned: lineFrom(pinned) }),
        }),
      ),
      Effect.catch(error =>
        Effect.succeed(
          before === undefined
            ? Message.FailedHistory({
                id: chatId,
                ...historyFailed(error.cause),
              })
            : Message.FailedOlderHistory({
                id: chatId,
                error: desktopFailure(error.cause),
              }),
        ),
      ),
    ),
)
export const SendMessage = Command.make(
  'SendMessage',
  {
    args: {
      accountId: Schema.String,
      chatId: Schema.String,
      text: Schema.String,
      fixture: Schema.Boolean,
      replyTo: Schema.optional(Schema.String),
      // Without sound, or scheduled (schedule.ts).
      options: Schema.optional(SendOptions),
      // How many just like it the chat has (unsentTexts.ts).
      before: Schema.optional(Schema.Number),
    },
  },
  ({ accountId, chatId, text, fixture, replyTo, options, before }) =>
    Effect.tryPromise(async (): Promise<ChatLine> => {
      if (!fixture) {
        const key = Unsent.keepText({
          accountId,
          chatId,
          text,
          // A message of another chat cannot be named here: the text comes
          // back as no answer rather than as one to a wrong message.
          replyTo: options?.replyChat === undefined ? replyTo : undefined,
          schedule: options?.schedule,
          answers: Replying.answersOf(options),
          before,
        })
        try {
          // As the network answered: on its way until `Sent` (Telegram), or
          // already sent (Messenger), which nothing tells of again.
          return lineFrom(
            await sendMessage(accountId, chatId, text, replyTo, options),
          )
        } finally {
          Unsent.forgetTexts([key])
        }
      }
      // The fixture preview has no Telegram; the line only stays in this tab.
      const date = Math.floor(Date.now() / 1000)
      return {
        text,
        date,
        mine: true,
        time: clockTime(date),
        ...(options?.schedule === undefined
          ? {}
          : { id: String(date), scheduled: options.schedule }),
      }
    }).pipe(
      Effect.map(line => Message.SentMessage({ id: chatId, line })),
      Effect.catch(error =>
        Effect.succeed(
          Message.FailedSend({
            id: chatId,
            text,
            error: desktopFailure(error.cause),
            ...(replyTo === undefined ? {} : { replyTo }),
            ...(options === undefined ? {} : { options }),
          }),
        ),
      ),
    ),
)
export const SaveDraft = Command.make(
  'SaveDraft',
  {
    args: {
      accountId: Schema.String,
      chatId: Schema.String,
      text: Schema.String,
    },
  },
  ({ accountId, chatId, text }) =>
    Effect.tryPromise(() => saveDraft(accountId, chatId, text)).pipe(
      // A draft that failed to save stays in this tab and is retried on the
      // next pause or chat switch.
      Effect.match({
        onSuccess: () => Message.CompletedSaveDraft(),
        onFailure: () => Message.CompletedSaveDraft(),
      }),
    ),
)
export const SendMedia = Command.make(
  'SendMedia',
  {
    args: { ...mediaArgs, sending: outgoingKey, alone: outgoingAlone },
  },
  ({
    accountId,
    chatId,
    kind,
    file,
    caption,
    replyTo,
    options,
    duration,
    waveform,
    side,
    still,
    covered,
    timer,
    batch,
    sending,
    alone,
  }) =>
    Effect.tryPromise(async () => {
      if (sending !== undefined) {
        keepSend(sending, { accountId, chatId, caption, alone }, [
          { file, kind },
        ])
      }
      const message = await sendMedia(
        accountId,
        chatId,
        kind,
        file,
        caption,
        replyTo,
        { duration, waveform, side, still, covered, timer, batch, options },
      )
      forget(sending === undefined ? [] : [sending])
      cameAgain(sendKey(sending))
      return message
    }).pipe(
      Effect.map(message =>
        Message.SentMessage({
          id: chatId,
          line: lineFrom(message),
          // What the user picked goes on showing, as in Telegram, instead of
          // an empty box until the upload ends.
          ...(Commands.isVisual(kind) ? { localUrl: shownUrlOf(file) } : {}),
          sending,
        }),
      ),
      Effect.catch(error =>
        Effect.sync(() => {
          if (kind === 'photo') {
            notSent(accountId, error, sending)
          }
          return Message.FailedSend({
            id: chatId,
            text: caption,
            error: desktopFailure(error.cause),
            sending,
          })
        }),
      ),
    ),
)
/** Downloads a file and makes an object URL for it; `key` names it in the Model. */
export const LoadFile = Command.make(
  'LoadFile',
  {
    args: {
      accountId: Schema.String,
      fileId: Schema.Number,
      mime: Schema.String,
      key: Schema.String,
    },
  },
  ({ accountId, fileId, mime, key }) =>
    Effect.tryPromise(() => Pictures.pictureUrl(accountId, fileId, mime)).pipe(
      Effect.match({
        onSuccess: url => {
          cameAgain(key)
          return Message.LoadedFile({ key, url })
        },
        onFailure: error =>
          Message.FailedFile({
            key,
            mime,
            why: whyOf(error),
            at: Date.now(),
          }),
      }),
    ),
)
/** Saves a loaded file to the user's downloads. */
export const SaveFile = Command.make(
  'SaveFile',
  { args: { url: Schema.String, name: Schema.String } },
  ({ url, name }) =>
    Effect.tryPromise(() =>
      savableUrl(url)
        .then(fetch)
        .then(response => response.blob()),
    ).pipe(
      Effect.flatMap(blob =>
        HtmlFiles.download(new File([blob], name, { type: blob.type })),
      ),
      Effect.match({
        onSuccess: () => Message.CompletedQuietly(),
        onFailure: () => Message.CompletedQuietly(),
      }),
    ),
)
export const KeepSecret = Command.make(
  'KeepSecret',
  {
    args: {
      accountId: Schema.String,
      chatId: Schema.String,
      messageId: Schema.String,
    },
  },
  ({ accountId, chatId, messageId }) =>
    Effect.tryPromise(() => keepSecret(accountId, chatId, messageId)).pipe(
      Effect.match({
        onSuccess: message =>
          Message.KeptSecret({ chatId, line: lineFrom(message) }),
        onFailure: () => Message.CompletedQuietly(),
      }),
    ),
)
export const OpenSecret = Command.make(
  'OpenSecret',
  {
    args: {
      accountId: Schema.String,
      chatId: Schema.String,
      messageId: Schema.String,
    },
  },
  ({ accountId, chatId, messageId }) =>
    Effect.tryPromise(() => openSecret(accountId, chatId, messageId)).pipe(
      Effect.match({
        onSuccess: message =>
          Message.OpenedSecret({
            chatId,
            line: lineFrom(message),
            at: Date.now(),
          }),
        onFailure: error =>
          Message.FailedOpenSecret({ error: desktopFailure(error.cause) }),
      }),
    ),
)
/** Starts a countdown for secret media opened on another device. */
export const StartCountdown = Command.make(
  'StartCountdown',
  { args: { key: Schema.String, seconds: Schema.Number } },
  ({ key, seconds }) =>
    Effect.sync(() =>
      Message.StartedCountdown({ key, endsAt: Date.now() + seconds * 1000 }),
    ),
)
export const ResendMessage = Command.make(
  'ResendMessage',
  {
    args: {
      accountId: Schema.String,
      chatId: Schema.String,
      messageId: Schema.String,
    },
  },
  ({ accountId, chatId, messageId }) =>
    Effect.tryPromise(() =>
      resendMessages(accountId, chatId, [messageId]),
    ).pipe(
      Effect.match({
        onSuccess: () => Message.CompletedQuietly(),
        onFailure: error =>
          Message.FailedRetrySend({
            chatId,
            messageId,
            error: desktopFailure(error.cause),
          }),
      }),
    ),
)
export const MarkRead = Command.make(
  'MarkRead',
  {
    args: {
      accountId: Schema.String,
      chatId: Schema.String,
      messageIds: Schema.Array(Schema.String),
      // The one retry after the account reconnected.
      retry: Schema.optional(Schema.Boolean),
      // Read for this account alone, in ghost mode: the whole chat when no
      // messages are named.
      quiet: Schema.optional(Schema.Boolean),
    },
  },
  ({ accountId, chatId, messageIds, retry, quiet }) =>
    Effect.tryPromise(() =>
      quiet === true
        ? readPrivately(accountId, chatId, messageIds)
        : markRead(accountId, chatId, messageIds),
    ).pipe(
      Effect.match({
        onSuccess: (): Message =>
          Message.CompletedMarkRead({ accountId, chatId }),
        // markRead logs it; the page tries once more after a reconnect.
        onFailure: () =>
          Message.FailedMarkRead({
            accountId,
            chatId,
            messageIds,
            retried: retry === true,
          }),
      }),
    ),
)
/**
 * Says in the phone's log why the open chat of a network other than
 * Telegram was not marked read (`markOpenRead`): no ids, no text.
 */
export const NoteReadSkipped = Command.make(
  'NoteReadSkipped',
  { args: { network: Network, reason: Schema.String } },
  ({ network, reason }) =>
    Effect.sync(() => {
      diag(`${network}: mark read skipped: ${reason}`)
      return Message.CompletedQuietly()
    }),
)
/** Saved Messages for an account, which may not be in its chat list yet. */
export const LoadSavedMessages = Command.make(
  'LoadSavedMessages',
  { args: { accountId: Schema.String } },
  ({ accountId }) =>
    Effect.tryPromise(() => savedMessages(accountId)).pipe(
      Effect.match({
        onSuccess: chat => Message.GotSavedMessages({ accountId, chat }),
        onFailure: () => Message.CompletedQuietly(),
      }),
    ),
)
/**
 * Saved Messages for the forward picker, which offers it first as
 * Telegram's does, even before anything was saved there.
 */
export const ListSavedMessages = Command.make(
  'ListSavedMessages',
  { args: { accountId: Schema.String } },
  ({ accountId }) =>
    Effect.tryPromise(() => savedMessages(accountId)).pipe(
      Effect.match({
        onSuccess: chat => Message.ListedSavedMessages({ accountId, chat }),
        onFailure: () => Message.CompletedQuietly(),
      }),
    ),
)
/** Saved Messages joins the account's chat list (at the top) if missing. */
const listSaved = (
  $: Component.Step<Model, Message, never>,
  accountId: string,
  chat: Model['accounts'][number]['chats'][number],
): Component.Step<Model, Message, never> =>
  $.evolve({
    accounts: accounts =>
      accounts.map(account =>
        account.id !== accountId ||
        account.chats.some(known => known.id === chat.id)
          ? account
          : { ...account, chats: [chat, ...account.chats] },
      ),
  })
export const LoadPresence = Command.make(
  'LoadPresence',
  { args: { accountId: Schema.String, chatId: Schema.String } },
  ({ accountId, chatId }) =>
    Effect.tryPromise(() => loadPresence(accountId, chatId)).pipe(
      Effect.match({
        onSuccess: presence => Message.LoadedPresence({ chatId, presence }),
        onFailure: () => Message.CompletedQuietly(),
      }),
    ),
)
export const Disconnect = Command.make(
  'Disconnect',
  {
    args: { id: Schema.String },
  },
  ({ id }) =>
    Effect.tryPromise(() => removeConnection(id)).pipe(
      Effect.match({
        onSuccess: () => Message.CompletedDisconnect(),
        onFailure: () => Message.CompletedDisconnect(),
      }),
    ),
)
const mergeFaces = (
  current: ReadonlyArray<StoredFace>,
  incoming: ReadonlyArray<StoredFace>,
): Array<StoredFace> => {
  const next = [...current]
  // Where each is: at the start a thousand come at once.
  const places = new Map<string, number>()
  for (const [index, face] of next.entries()) {
    if (!places.has(face.id)) {
      places.set(face.id, index)
    }
  }
  for (const face of incoming) {
    const index = places.get(face.id)
    const previous = index === undefined ? undefined : next[index]
    if (index === undefined || previous === undefined) {
      places.set(face.id, next.length)
      next.push(face)
      continue
    }
    // Previews never carry history; keep the loaded lines and their cursor.
    next[index] =
      face.lines.length > 0
        ? face
        : {
            ...face,
            lines: previous.lines,
            oldestId: previous.oldestId,
            older: previous.older,
            olderFailed: previous.olderFailed,
            history: previous.history,
            newer: previous.newer,
          }
  }
  return next
}
/**
 * Sends the composer's text (or saves an edit); without sound or scheduled
 * with `options` (the Send button's menu, schedule.ts).
 */
/** Sends a text of the page's own making (a bot's key or command), past the
 *  composer and what is written in it. */
const sendText = (
  $: Component.Step<Model, Message, never>,
  chatId: string,
  text: string,
  replyTo: string | undefined,
): Component.Step<Model, Message, never> =>
  $.evolve({ jump: Option.none(), error: '' }).run(
    SendMessage.make({
      accountId: accountIdOf($.model, chatId),
      chatId,
      text,
      fixture: $.model.fixturePreview,
      ...(replyTo === undefined ? {} : { replyTo }),
    }),
  )

export const sendDraft = (
  $: Component.Step<Model, Message, never>,
  options?: SendOptions,
): Component.Step<Model, Message, never> => {
  const { model } = $
  const text = model.draft.trim()
  if (
    text === '' ||
    Option.isNone(model.maybeOpenChatId) ||
    (!model.fixturePreview && model.selectedAccountId === '')
  ) {
    return $
  }
  const chatId = model.maybeOpenChatId.value
  // Editing: the composer's text replaces the message's.
  const editing = Option.filter(model.editing, edit => edit.chatId === chatId)
  if (Option.isSome(editing)) {
    const { messageId } = editing.value
    const next = $.evolve({
      ...takeDraft(model, draftFor(model, chatId)),
      editing: Option.none(),
      error: '',
      faces: faces =>
        mapLines(faces, chatId, lines =>
          lines.map(line =>
            line.id === messageId
              ? line.media === undefined
                ? { ...line, text, edited: true }
                : {
                    ...line,
                    text,
                    edited: true,
                    media: { ...line.media, caption: text },
                  }
              : line,
          ),
        ),
    })
    return model.fixturePreview
      ? next
      : next.run(
          Commands.EditMessage.make({
            accountId: model.selectedAccountId,
            chatId,
            messageId,
            text,
            before: linesIn(model, chatId, [messageId]),
          }),
        )
  }
  // Slow mode: what is typed waits in the field.
  if (WritingRules.mustWait(model, chatId)) {
    return $
  }
  // A bot's command is run, not sent.
  const ran =
    options?.schedule === undefined ? Bots.runDraft($, chatId, text) : undefined
  if (ran !== undefined) {
    return ran
  }
  const answered = Replying.replyArgs(model, chatId)
  const how = { ...withLinkChoice(model, options), ...answered.options }
  const before = Unsent.alike(
    model.faces.find(face => face.id === chatId)?.lines ?? [],
    text,
    Math.floor(Date.now() / 1000),
  )
  // Sending clears the network's draft, so only this tab's copy needs
  // clearing. Scheduling may not: that draft goes now, not at the next pause,
  // which an app that closes does not reach.
  const drafted =
    !model.fixturePreview &&
    options?.schedule !== undefined &&
    (model.faces.find(face => face.id === chatId)?.draft ?? '') !== ''
  return WritingRules.wrote($, chatId)
    .evolve({
      ...takeDraft(model),
      composerTool: 'Closed',
      reply: Option.none(),
      linkCard: () => initialLinkCard,
      // Back to the newest messages, where this one goes.
      jump: Option.none(),
      error: '',
      faces: current =>
        current.map(item =>
          item.id === chatId && item.draft !== undefined
            ? { ...item, draft: '' }
            : item,
        ),
    })
    .run(
      SendMessage.make({
        accountId: model.selectedAccountId,
        chatId,
        text,
        fixture: model.fixturePreview,
        ...answered,
        ...(Object.keys(how).length === 0 ? {} : { options: how }),
        ...(before === 0 ? {} : { before }),
      }),
      ...(drafted
        ? [
            SaveDraft.make({
              accountId: model.selectedAccountId,
              chatId,
              text: '',
            }),
          ]
        : []),
    )
}

/**
 * A text that did not go is back in its chat's message field, above what was
 * written since: in the field when that chat is open, else as its draft.
 */
const backInField = (
  $: Component.Step<Model, Message, never>,
  {
    id,
    text,
    replyTo,
    options,
  }: {
    readonly id: string
    readonly text: string
    readonly replyTo?: string | undefined
    readonly options?: SendOptions | undefined
  },
): Component.Step<Model, Message, never> => {
  const { model } = $
  // A draft that is the text itself was kept before it was sent.
  const above = (draft: string) =>
    draft.trim() === ''
      ? text
      : draft === text || draft.startsWith(`${text}\n`)
        ? draft
        : `${text}\n${draft}`
  const inField =
    Option.contains(model.maybeOpenChatId, id) && Option.isNone(model.editing)
  if (inField) {
    return $.evolve({
      draft: above,
      reply: reply =>
        Option.isNone(reply) && replyTo !== undefined
          ? Option.some(Replying.targetOf(id, replyTo, options))
          : reply,
    })
  }
  const draft = above(draftFor(model, id))
  const kept = $.evolve({
    faces: faces =>
      faces.map(face => (face.id === id ? { ...face, draft } : face)),
  })
  const owner = model.accounts.find(account =>
    account.chats.some(chat => chat.id === id),
  )
  return model.fixturePreview || owner === undefined
    ? kept
    : kept.run(SaveDraft.make({ accountId: owner.id, chatId: id, text: draft }))
}

/**
 * Keeps the open chat's composer text as that chat's draft: in the model, and
 * with Telegram when it changed. Call before the composer is cleared or moves
 * to another chat.
 */
const storeDraft = (
  $: Component.Step<Model, Message, never>,
): Component.Step<Model, Message, never> => {
  const { model } = $
  if (Option.isNone(model.maybeOpenChatId) || Option.isSome(model.editing)) {
    // While editing the composer holds the message's text, not a draft; the
    // draft itself was stored when the edit began.
    return $
  }
  const chatId = model.maybeOpenChatId.value
  const text = model.draft.trim() === '' ? '' : model.draft
  const face = model.faces.find(item => item.id === chatId)
  if ((face?.draft ?? '') === text) {
    return $
  }
  const next = $.evolve({
    faces: current =>
      face === undefined
        ? [
            ...current,
            {
              id: chatId,
              time: '',
              preview: '',
              unread: 0,
              receipt: 'none' as const,
              lines: [],
              draft: text,
            },
          ]
        : current.map(item =>
            item.id === chatId ? { ...item, draft: text } : item,
          ),
  })
  return model.fixturePreview || model.selectedAccountId === ''
    ? next
    : next.run(
        SaveDraft.make({
          accountId: model.selectedAccountId,
          chatId,
          text,
        }),
      )
}

/** Ends an edit unsaved: the composer has the chat's own draft again. */
export const editLeft = (
  $: Component.Step<Model, Message, never>,
): Component.Step<Model, Message, never> =>
  Option.match($.model.editing, {
    onNone: () => $,
    onSome: ({ chatId }) =>
      $.evolve({ editing: Option.none(), draft: draftFor($.model, chatId) }),
  })

// Live level bars shown while recording.
export const RECORDING_BARS = 40
// Shorter than this is a slip of the finger, as in Telegram.
const MIN_VOICE_SECONDS = 0.5

/** Starts recording a voice or round video message in the open chat. */
const startRecording = (
  $: Component.Step<Model, Message, never>,
  kind: 'Voice' | 'Video',
  held: boolean,
): Component.Step<Model, Message, never> => {
  const { model } = $
  if (
    model.fixturePreview ||
    Option.isNone(model.maybeOpenChatId) ||
    Option.isSome(model.recording)
  ) {
    return $
  }
  const right = kind === 'Voice' ? 'Voice' : 'RoundVideo'
  return !WritingRules.takes(model, model.maybeOpenChatId.value, right)
    ? $.evolve({ notice: WritingRules.refusal(right) })
    : pauseAudio(pauseRoundVideo($)).evolve({
        recording: Option.some({
          kind,
          send: false,
          elapsed: 0,
          levels: [],
          held,
          cancelling: false,
          front: true,
          cameras: 0,
        }),
        error: '',
      })
}
/** The composer text for a chat: its saved draft, or empty. */
const draftFor = (model: Model, chatId: string): string =>
  model.faces.find(item => item.id === chatId)?.draft ?? ''
/** The chat-list words for a media message without a caption, in English as
 *  the core says them (`shownText`). */
export const mediaLabel = (line: ChatLine): string => {
  switch (line.media?.kind) {
    case 'photo':
      return english('Photo')
    case 'video':
      return english('Video')
    case 'animation':
      return 'GIF'
    case 'sticker':
      return line.media.name === '' ? english('Sticker') : line.media.name
    case 'voice':
      return english('Voice message')
    case 'videoNote':
      return english('Video message')
    case 'audio':
      return line.media.name === '' ? english('Audio file') : line.media.name
    case 'document':
      return line.media.name === '' ? english('File') : line.media.name
    case undefined:
      return ''
  }
}
type WantedFile = { readonly fileId: number; readonly mime: string }
// Larger files wait for a tap.
const AUTO_PHOTO_BYTES = 6 * 1024 * 1024
const AUTO_ANIMATION_BYTES = 8 * 1024 * 1024
/**
 * The file a bubble loads by itself: the image it shows before any tap.
 * Where the person wants no photos or GIFs that way, their thumbnail.
 */
export const autoFile = (
  media: Media,
  loads: Loads = { photos: true, gifs: true },
): WantedFile | undefined => {
  const thumb =
    media.thumbFileId === undefined
      ? undefined
      : { fileId: media.thumbFileId, mime: 'image/jpeg' }
  switch (media.kind) {
    case 'photo':
      return loads.photos && media.size <= AUTO_PHOTO_BYTES
        ? { fileId: media.fileId, mime: 'image/jpeg' }
        : thumb
    case 'animation':
      return loads.gifs && media.size <= AUTO_ANIMATION_BYTES
        ? { fileId: media.fileId, mime: media.mime }
        : thumb
    case 'sticker':
      // Animated (Lottie) stickers show their still thumbnail.
      return isLottie(media.mime)
        ? thumb && { ...thumb, mime: 'image/webp' }
        : { fileId: media.fileId, mime: media.mime }
    case 'voice':
      return undefined
    default:
      return thumb
  }
}
/** Asks for the older chats of the accounts that list theirs slowly. */
const moreChatsStep = (
  $: Component.Step<Model, Message, never>,
  all: boolean,
): Component.Step<Model, Message, never> =>
  Duplicates.shownAccounts($.model)
    .filter(account => listsSlowly(account.network))
    .reduce(
      (step, account) =>
        step.run(Commands.MoreChats.make({ accountId: account.id, all })),
      $,
    )

/** Starts downloads for files not loaded or loading yet. */
export const loadFiles = (
  $: Component.Step<Model, Message, never>,
  accountId: string,
  wanted: ReadonlyArray<WantedFile | undefined>,
): Component.Step<Model, Message, never> => {
  const { model } = $
  if (model.fixturePreview || accountId === '') {
    return $
  }
  const fresh = new Map<string, WantedFile>()
  for (const file of wanted) {
    // One still on its way out is with no client yet (outgoing.ts).
    if (file === undefined || Outgoing.isPicked(file.fileId)) {
      continue
    }
    const key = fileKey(accountId, file.fileId)
    if (!(key in model.files) && !fresh.has(key)) {
      fresh.set(key, file)
    }
  }
  if (fresh.size === 0) {
    return $
  }
  return $.evolve({
    files: files => ({
      ...files,
      ...Object.fromEntries([...fresh.keys()].map(key => [key, ''])),
    }),
  }).run(
    ...[...fresh].map(([key, file]) =>
      LoadFile.make({ accountId, fileId: file.fileId, mime: file.mime, key }),
    ),
  )
}
/** The pictures of stickers in a list. */
export const loadStickers = (
  $: Component.Step<Model, Message, never>,
  stickers: ReadonlyArray<StickerItem>,
): Component.Step<Model, Message, never> =>
  loadFiles($, $.model.selectedAccountId, stickers.map(stickerFile))

/**
 * Puts text in place of a part of what is being written, and the caret
 * after it, or chooses a part of the new text (`chosen`, from its start).
 */
export const replaceInDraft = (
  $: Component.Step<Model, Message, never>,
  from: number,
  to: number,
  text: string,
  chosen: Caret = { start: text.length, end: text.length },
): Component.Step<Model, Message, never> => {
  const at = { start: from + chosen.start, end: from + chosen.end }
  return $.evolve({
    draft: draft => `${draft.slice(0, from)}${text}${draft.slice(to)}`,
    caret: Option.some(at),
    chooseInField: before =>
      Option.some({
        ...at,
        nonce: Option.match(before, {
          onNone: () => 1,
          onSome: ({ nonce }) => nonce + 1,
        }),
      }),
  })
}

/** The photos of people in a list. */
export const loadPeople = (
  $: Component.Step<Model, Message, never>,
  people: ReadonlyArray<{ readonly photo?: number | undefined }>,
): Component.Step<Model, Message, never> =>
  loadFiles(
    $,
    $.model.selectedAccountId,
    people.map(({ photo }) =>
      photo === undefined ? undefined : { fileId: photo, mime: 'image/jpeg' },
    ),
  )

/**
 * Loads files a tap asks for: as `loadFiles`, but one whose download
 * failed before is tried again (by itself the page retries only pictures,
 * pictures.ts).
 */
const retryFiles = (
  $: Component.Step<Model, Message, never>,
  accountId: string,
  wanted: ReadonlyArray<WantedFile>,
): Component.Step<Model, Message, never> => {
  const failed = new Set(
    wanted
      .map(file => fileKey(accountId, file.fileId))
      .filter(key => $.model.files[key] === 'failed'),
  )
  return loadFiles(
    failed.size === 0
      ? $
      : Pictures.forgotten($, [...failed]).evolve({
          files: files =>
            Object.fromEntries(
              Object.entries(files).filter(([key]) => !failed.has(key)),
            ),
        }),
    accountId,
    wanted,
  )
}
/** The files a card, a die or the start of a long post shows. */
const extrasFiles = (
  extras: Extras | undefined,
  loads: Loads,
): ReadonlyArray<WantedFile | undefined> => [
  ...(extras?.card?.media ?? [])
    // Paid media not paid for has no file.
    .filter(media => media.fileId !== 0)
    .map(media => autoFile(media, loads)),
  ...[...(extras?.dice?.rolling ?? []), ...(extras?.dice?.stops ?? [])],
  ...mediaOf(extras?.article?.blocks.slice(0, 8) ?? []).map(media =>
    autoFile(media, loads),
  ),
]

const lineFiles = (lines: ReadonlyArray<ChatLine>, loads: Loads) =>
  lines.flatMap(line => [
    // Telegram's animation of a one-emoji message.
    line.bigEmoji === undefined
      ? undefined
      : { fileId: line.bigEmoji.fileId, mime: line.bigEmoji.mime },
    ...(line.media === undefined
      ? []
      : [
          autoFile(line.media, loads),
          // An animated sticker plays from its TGS file once it is here.
          isLottie(line.media.mime)
            ? { fileId: line.media.fileId, mime: line.media.mime }
            : undefined,
        ]),
    // A link preview's picture, or the stills of its media.
    ...(line.linkPreview?.media ?? []).map(media => autoFile(media, loads)),
    ...(line.poll === undefined
      ? []
      : pollMedia(line.poll).map(media => autoFile(media, loads))),
    // Media downloaded from a link: its stills.
    ...(line.linkMedia?.media ?? []).map(media => autoFile(media, loads)),
    // A card's pictures, a die's, those of a long post.
    ...extrasFiles(line.extras, loads),
  ])

// The emoji panel's Recent section, as Telegram's: this many, kept here.
const RECENT_EMOJI_MOST = 32

const customKey = (accountId: string, id: string) => `${accountId}\u0000${id}`

const ASKED: 'asked' = 'asked'

/**
 * Asks Telegram for the custom emoji the lines use, in their text or their
 * reactions, that the page has not asked for yet.
 */
const askCustomEmoji = (
  $: Component.Step<Model, Message, never>,
  accountId: string,
  lines: ReadonlyArray<{
    readonly entities?: ReadonlyArray<Entity> | undefined
    readonly reactions?: ReadonlyArray<Reaction> | undefined
  }>,
): Component.Step<Model, Message, never> => {
  return askEmojiIds(
    $,
    accountId,
    lines.flatMap(line => [
      ...customEmojiIds(line.entities),
      ...(line.reactions ?? []).flatMap(reaction =>
        reaction.custom === undefined ? [] : [reaction.custom],
      ),
    ]),
  )
}

/** Asks for these custom emoji, but for those asked for already. */
const askEmojiIds = (
  $: Component.Step<Model, Message, never>,
  accountId: string,
  wanted: ReadonlyArray<string>,
): Component.Step<Model, Message, never> => {
  const { model } = $
  if (model.fixturePreview || accountId === '') {
    return $
  }
  const ids = [...new Set(wanted)].filter(
    id => !(customKey(accountId, id) in model.customEmoji),
  )
  if (ids.length === 0) {
    return $
  }
  return $.evolve({
    customEmoji: known => ({
      ...known,
      ...Object.fromEntries(ids.map(id => [customKey(accountId, id), ASKED])),
    }),
  }).run(Commands.LoadCustomEmoji.make({ accountId, ids }))
}

/** Starts what lines show: their files, their custom emoji, and (in the
 * apps) which of their links have a play or download button. */
const loadLineAssets = (
  $: Component.Step<Model, Message, never>,
  accountId: string,
  lines: ReadonlyArray<ChatLine>,
): Component.Step<Model, Message, never> =>
  Speech.findKeptTexts(
    LinkMedia.recogniseLinks(
      askCustomEmoji(
        loadFiles($, accountId, lineFiles(lines, loadsNow($.model))),
        accountId,
        lines,
      ),
      lines,
    ),
    accountId,
    lines,
  )

/** A custom emoji's files: an animated one's still, then its animation. */
const customEmojiFiles = (emoji: CustomEmoji): Array<WantedFile> =>
  emoji.mime === 'application/x-tgsticker'
    ? [
        ...(emoji.thumbFileId === undefined
          ? []
          : [{ fileId: emoji.thumbFileId, mime: 'image/webp' }]),
        { fileId: emoji.fileId, mime: emoji.mime },
      ]
    : [{ fileId: emoji.fileId, mime: emoji.mime }]

/** A downloaded file's object URL, once it is here. */
export const loadedFile = (
  model: Model,
  fileId: number,
): string | undefined => {
  const url = model.files[fileKey(model.selectedAccountId, fileId)]
  return url === undefined || url === '' || url === 'failed' ? undefined : url
}

/**
 * A custom emoji's file to draw, once it is here: an animated one's still
 * until its animation is.
 */
export const customEmojiShown =
  (model: Model) =>
  (id: string): CustomShown | undefined => {
    const emoji = model.customEmoji[customKey(model.selectedAccountId, id)]
    if (emoji === undefined || emoji === ASKED) {
      return undefined
    }
    const src = loadedFile(model, emoji.fileId)
    if (src !== undefined) {
      return { src, mime: emoji.mime }
    }
    const still =
      emoji.thumbFileId === undefined
        ? undefined
        : loadedFile(model, emoji.thumbFileId)
    return still === undefined ? undefined : { src: still, mime: 'image/webp' }
  }
const avatarFiles = (faces: ReadonlyArray<StoredFace>) =>
  faces.map(face =>
    face.photo === undefined
      ? undefined
      : { fileId: face.photo, mime: 'image/jpeg' },
  )
/**
 * An account's own photo, which its chat with itself carries (Saved
 * Messages): the account manager shows it, though that chat's row does not.
 * Other chats' photos load as their avatars show (mediaView.ts).
 */
const loadOwnPhoto = (
  $: Component.Step<Model, Message, never>,
  account: Account,
  faces: ReadonlyArray<StoredFace>,
): Component.Step<Model, Message, never> => {
  const own = new Set(
    account.chats.filter(chat => chat.kind === 'Saved').map(chat => chat.id),
  )
  return loadFiles(
    $,
    account.id,
    avatarFiles(faces.filter(face => own.has(face.id))),
  )
}
/** Marks these messages of a chat read, whatever they are. */
export const markMessages = (
  $: Component.Step<Model, Message, never>,
  chatId: string,
  messageIds: ReadonlyArray<string>,
): Component.Step<Model, Message, never> =>
  $.run(
    MarkRead.make({
      accountId: $.model.selectedAccountId,
      chatId,
      messageIds,
    }),
  )

/** The place where the unread messages begin is not to be had: the chat stays
 *  at its newest ones, and they are read. */
const stopSeekingUnread = (
  $: Component.Step<Model, Message, never>,
  chatId: string,
): Component.Step<Model, Message, never> =>
  markOpenRead(
    $.evolve({
      unreadMark: Option.map(({ seeking: _seeking, ...mark }) => mark),
    }),
    chatId,
    $.model.faces.find(face => face.id === chatId)?.lines ?? [],
  )

/**
 * The open chat is read: so it is in the other own accounts that are in it
 * (ones.ts), as each one's ghost mode has it. Not while something is unread
 * in the open one, or came to another that is not here yet.
 */
const readOthers = (
  $: Component.Step<Model, Message, never>,
  chatId: string,
): Component.Step<Model, Message, never> => {
  const { model } = $
  const others = OneIndex.othersOfOne(model, chatId)
  if (
    others.length === 0 ||
    model.appLock.locked ||
    model.fixturePreview ||
    !Option.contains(model.maybeOpenChatId, chatId)
  ) {
    return $
  }
  const open = model.faces.find(face => face.id === chatId)
  if (
    open === undefined ||
    open.newer !== undefined ||
    ReadHere.isUnread(ReadHere.faceHere(model.readHere, open))
  ) {
    return $
  }
  return others.reduce((step, id) => {
    const face = step.model.faces.find(known => known.id === id)
    if (
      face === undefined ||
      !ReadHere.isUnread(ReadHere.faceHere(step.model.readHere, face)) ||
      (face.date ?? 0) > (open.date ?? 0)
    ) {
      return step
    }
    const accountId = accountIdOf(step.model, id)
    switch (Ghost.readHow(step.model, id)) {
      case 'here':
        return readOnlyHere(step, id, true)
      case 'quiet':
        return readWhole(step, accountId, id)
      case 'told':
        return readShown(step, id)
          .evolve({
            faces: faces =>
              faces.map(known =>
                known.id === id
                  ? { ...known, unread: 0, markedUnread: false }
                  : known,
              ),
          })
          .run(Commands.ReadElsewhere.make({ accountId, chatId: id }))
    }
  }, $)
}

/** Marks the newest incoming messages read while their chat is open, in each
 *  own account that is in it. */
export const markOpenRead = (
  $: Component.Step<Model, Message, never>,
  chatId: string,
  lines: ReadonlyArray<ChatLine>,
): Component.Step<Model, Message, never> =>
  Topics.isTopic(chatId)
    ? readTopicOfOthers(readOpenOne($, chatId, lines), chatId, lines)
    : readOthers(readOpenOne($, chatId, lines), chatId)

/**
 * A topic is read as the other own accounts too, up to the same message:
 * networks with topics give one the same id for every member.
 */
const readTopicOfOthers = (
  $: Component.Step<Model, Message, never>,
  chatId: string,
  lines: ReadonlyArray<ChatLine>,
): Component.Step<Model, Message, never> => {
  const { model } = $
  const forum = Topics.baseChatId(chatId)
  const messageIds = lines
    .flatMap(line =>
      line.id === undefined || line.sending === true ? [] : [line.id],
    )
    .slice(-100)
  if (
    messageIds.length === 0 ||
    !Ones.sharesIds(model, forum) ||
    // Not read as the open one's account yet.
    readSkipped(model, chatId, lines, messageIds) !== undefined ||
    Unseen.holdsReads(model, chatId) ||
    model.appLock.locked ||
    model.fixturePreview ||
    !Option.contains(model.maybeOpenChatId, chatId)
  ) {
    return $
  }
  return OneIndex.othersOfOne(model, forum).reduce((step, other) => {
    const id = `${other}${chatId.slice(forum.length)}`
    const how = Ghost.readHow(step.model, id)
    return how === 'here'
      ? readOnlyHere(step, id, false, lines.at(-1)?.date)
      : step.run(
          MarkRead.make({
            accountId: accountIdOf(step.model, other),
            chatId: id,
            messageIds,
            ...(how === 'quiet' ? { quiet: true } : {}),
          }),
        )
  }, $)
}

/** "Mark as read" of a topic in its forum's list, for each own account that
 *  is there. */
const readListedTopic = (
  $: Component.Step<Model, Message, never>,
  chatId: string,
  topicId: number,
): Component.Step<Model, Message, never> => {
  const { model } = $
  const last = model.topics[chatId]?.topics.find(
    topic => topic.id === topicId,
  )?.last
  const forums = Ones.sharesIds(model, chatId)
    ? OneIndex.chatsOfOne(model, chatId)
    : [chatId]
  return forums.reduce((step, forum) => {
    const id = Topics.topicThreadId(forum, topicId)
    const how = Ghost.readHow(step.model, id)
    const read = readOnlyHere(step, id, false, last?.date)
    return how === 'here' || last?.id === undefined || model.fixturePreview
      ? read
      : read.run(
          MarkRead.make({
            accountId: accountIdOf(step.model, forum),
            chatId: id,
            messageIds: [last.id],
            ...(how === 'quiet' ? { quiet: true } : {}),
          }),
        )
  }, $)
}

const readOpenOne = (
  $: Component.Step<Model, Message, never>,
  chatId: string,
  lines: ReadonlyArray<ChatLine>,
): Component.Step<Model, Message, never> => {
  const { model } = $
  const ids = lines.flatMap(line =>
    !line.mine && line.id !== undefined ? [line.id] : [],
  )
  // Which of them mention this account is asked first (unseen.ts).
  if (
    Unseen.holdsReads(model, chatId) ||
    // Where the unread ones begin is on its way (`seekUnread`).
    Option.exists(
      model.unreadMark,
      mark => mark.chatId === chatId && mark.seeking !== undefined,
    )
  ) {
    return $
  }
  // Lines of a chat that is not open are read when it opens, and nobody sees
  // the ones that come while the app is locked: they are read once it opens.
  if (
    model.appLock.locked ||
    model.fixturePreview ||
    !Option.contains(model.maybeOpenChatId, chatId)
  ) {
    return $
  }
  const skipped = readSkipped(model, chatId, lines, ids)
  if (skipped === undefined) {
    // A newer read replaces one waiting for a retry.
    const fresh =
      ids.length > 0 && $.model.unsentReads.some(read => read.chatId === chatId)
        ? $.evolve({
            unsentReads: reads => reads.filter(read => read.chatId !== chatId),
          })
        : $
    return readShown(fresh, chatId).run(
      MarkRead.make({
        accountId: model.selectedAccountId,
        chatId,
        messageIds: ids.slice(-100),
        ...(Ghost.readHow(model, chatId) === 'quiet' ? { quiet: true } : {}),
      }),
    )
  }
  // Read here in ghost mode: the row shows it read.
  const read =
    skipped !== '' && Ghost.readHow(model, chatId) === 'here'
      ? readOnlyHere($, chatId)
      : $
  // Telegram's own unread count shows a skip; the other networks' rows
  // stay unread with nothing in the log but this.
  const network = accountOfChat(model.accounts, chatId)?.network
  return network === undefined || network === 'telegram' || skipped === ''
    ? read
    : read.run(NoteReadSkipped.make({ network, reason: skipped }))
}

/** The whole chat is read for this account alone, its hand-made mark too. */
const readWhole = (
  $: Component.Step<Model, Message, never>,
  accountId: string,
  chatId: string,
): Component.Step<Model, Message, never> =>
  $.evolve({
    faces: faces =>
      faces.map(face =>
        face.id === chatId ? { ...face, unread: 0, markedUnread: false } : face,
      ),
    readHere: () => ReadHere.readNow($.model, chatId, 'row'),
  }).run(MarkRead.make({ accountId, chatId, messageIds: [], quiet: true }))

/**
 * The open chat's number goes, on this device (readHere.ts); with `all` that
 * of a chat marked read in the list.
 */
const readOnlyHere = (
  $: Component.Step<Model, Message, never>,
  chatId: string,
  all = false,
  date = $.model.faces.find(face => face.id === chatId)?.lines.at(-1)?.date,
): Component.Step<Model, Message, never> => {
  const readHere = Topics.isTopic(chatId)
    ? readTopicHere($.model, chatId, date)
    : ReadHere.readNow($.model, chatId, all)
  return readHere === $.model.readHere
    ? $
    : $.evolve({ readHere: () => readHere })
}

/**
 * The same as the network is told: at once, whether it can be reached or
 * not. Read again, it is not to be marked unread any more.
 */
const readShown = (
  $: Component.Step<Model, Message, never>,
  chatId: string,
): Component.Step<Model, Message, never> => {
  const next = readOnlyHere($, chatId)
  return next.model.unreadAgain.includes(chatId)
    ? next.evolve({
        unreadAgain: chats => chats.filter(id => id !== chatId),
      })
    : next
}

/** The lock's answers: once it opens, the open chat is seen, so it is read. */
const readsOnUnlock =
  <M>(
    update: (
      $: Component.Step<Model, Message, never>,
      message: M,
    ) => Component.Step<Model, Message, never>,
  ) =>
  (
    $: Component.Step<Model, Message, never>,
    message: M,
  ): Component.Step<Model, Message, never> => {
    const next = update($, message)
    const open = next.model.faces.find(({ id }) =>
      Option.contains(next.model.maybeOpenChatId, id),
    )
    return $.model.appLock.locked &&
      !next.model.appLock.locked &&
      open !== undefined
      ? markOpenRead(next, open.id, open.lines)
      : next
  }

/** The open chat or topic was unread as it was opened, or its row says so. */
const showsUnread = (model: Model, chatId: string): boolean => {
  const face = model.faces.find(known => known.id === chatId)
  const row =
    Topics.unreadRow(model, chatId) ??
    (face === undefined ? undefined : ReadHere.faceHere(model.readHere, face))
  return (
    (row?.unread ?? 0) > 0 ||
    Option.exists(model.unreadMark, mark => mark.chatId === chatId)
  )
}

/**
 * Why the open chat's `lines` are not marked read, or nothing when they
 * are: '' when there is nothing to read (only this account's own lines, in
 * a chat that is not unread). One that is unread all the same had its unread
 * message deleted: the network is told that it was opened, with no messages.
 */
const readSkipped = (
  model: Model,
  chatId: string,
  lines: ReadonlyArray<ChatLine>,
  ids: ReadonlyArray<string>,
): string | undefined => {
  const theirs = lines.some(line => !line.mine)
  if (!theirs && !showsUnread(model, chatId)) {
    return ''
  }
  if (model.selectedAccountId === '') {
    return 'no account selected'
  }
  // Ghost mode sends no read receipts; reading nobody else sees goes on.
  const ghost =
    Ghost.readHow(model, chatId) === 'here'
      ? Ghost.ghostWhy(model, chatId)
      : undefined
  if (ghost !== undefined) {
    return {
      everywhere: 'ghost mode is on everywhere',
      chat: 'ghost mode is on in this chat',
      thread: 'ghost mode is on in the chat of this thread',
      person: 'ghost mode is on with this person',
    }[ghost]
  }
  return ids.length > 0 || !theirs ? undefined : 'incoming lines without ids'
}

/**
 * An account connected again: its mark-reads that failed are tried once
 * more. Their chats were opened, so they count as read even if closed
 * since. Where ghost mode was turned on meanwhile only what nobody else sees.
 */
const retryReads = (
  $: Component.Step<Model, Message, never>,
  accountId: string,
): Component.Step<Model, Message, never> => {
  const reads = $.model.unsentReads.filter(read => read.accountId === accountId)
  return reads.length === 0 || $.model.fixturePreview
    ? $
    : $.evolve({
        unsentReads: unsent =>
          unsent.filter(read => read.accountId !== accountId),
      }).run(
        ...reads
          .map(read => [read, Ghost.readHow($.model, read.chatId)] as const)
          .filter(([, how]) => how !== 'here')
          .map(([read, how]) =>
            MarkRead.make({
              ...read,
              retry: true,
              ...(how === 'quiet' ? { quiet: true } : {}),
            }),
          ),
      )
}
/** News of this account's message may be of one on its way (outgoing.ts). */
const ownCameIn = (
  $: Component.Step<Model, Message, never>,
  accountId: string,
  event: LiveEvent,
): Component.Step<Model, Message, never> =>
  event._tag === 'NewLine'
    ? Outgoing.cameIn(
        Outgoing.turnedUp($, event.chatId, [event.line]),
        accountId,
        event.chatId,
        event.line,
      )
    : event._tag === 'Sent' || event._tag === 'SendFailed'
      ? Outgoing.cameIn($, accountId, event.chatId, event.line, event.oldId)
      : $

let batches = 0

/**
 * Sends picked files to a chat in the order they were picked, each as its
 * type says: photos and videos together as albums where the network has
 * them (Telegram, Discord), else one after another. The caption, and the
 * message answered, go with the first.
 */
const sendFiles = (
  $: Component.Step<Model, Message, never>,
  chatId: string,
  files: ReadonlyArray<File>,
  caption: string,
  how: SendHow = plainHow,
): Component.Step<Model, Message, never> =>
  toSent(
    filesOut(
      $.evolve({ draft: '', error: '', reply: Option.none() }),
      chatId,
      files,
      caption,
      how,
      Replying.replyArgs($.model, chatId),
    ),
    chatId,
  )

/** The same to any chat, open or not. */
const filesOut = (
  $: Component.Step<Model, Message, never>,
  chatId: string,
  files: ReadonlyArray<File>,
  caption: string,
  how: SendHow = plainHow,
  answered: ReturnType<typeof Replying.replyArgs> = {},
): Component.Step<Model, Message, never> => {
  const { model } = $
  const accountId = accountIdOf(model, chatId)
  batches += 1
  const batch = String(batches)
  // As a file: whatever it is, its bytes go as they are.
  const kindOf = (file: File) => (how.asFile ? 'document' : kindForFile(file))
  const parts = batchesOf(files, {
    // What goes away after a look goes alone: no album does.
    albums: canInChat(model, chatId, 'albums') && how.timer === '',
    visual: file => {
      const kind = kindOf(file)
      return kind === 'photo' || kind === 'video'
    },
  })
  return parts.reduce<Component.Step<Model, Message, never>>(
    (step, part, index) => {
      const first = {
        accountId,
        chatId,
        caption: index === 0 ? caption : '',
        ...(index === 0 ? answered : {}),
        ...(parts.length > 1 ? { batch } : {}),
        ...(how.covered ? { covered: true } : {}),
      }
      const [file] = part.files
      return part.album || file === undefined
        ? Outgoing.sendFiles(step, { ...first, files: part.files })
        : Outgoing.sendFile(step, {
            ...first,
            kind: kindOf(file),
            file,
            ...(how.timer === '' ? {} : { timer: how.timer }),
          })
    },
    $,
  )
}

/** Shows picked files with a caption before they go (sendPreviewView.ts). */
const previewFiles = (
  $: Component.Step<Model, Message, never>,
  files: ReadonlyArray<File>,
): Component.Step<Model, Message, never> => {
  const { model } = $
  if (
    files.length === 0 ||
    model.fixturePreview ||
    model.selectedAccountId === '' ||
    Option.isNone(model.maybeOpenChatId)
  ) {
    return $
  }
  const next = $.evolve({
    attachMenu: Option.none(),
    camera: Option.none(),
    library: library => ({
      ...library,
      open: false,
      sendTo: Option.none(),
    }),
  })
  // Nothing can be written there: the bar in the composer's place says why.
  const chatId = model.maybeOpenChatId.value
  if (
    WritingRules.closedChat(model, chatId) !== undefined ||
    loginOver(model, chatId) !== undefined
  ) {
    return next
  }
  // Nor what the group does not take.
  const refused = files
    .map(WritingRules.rightOfFile)
    .find(kind => !WritingRules.takes(model, chatId, kind))
  if (refused !== undefined) {
    return next.evolve({ notice: WritingRules.refusal(refused) })
  }
  // The chat's network may take photos and no other file, or neither.
  const taken = files.filter(file => canHere(model, featureOfFile(file)))
  const said =
    taken.length === files.length
      ? next
      : next.evolve({
          notice: t('{network} does not take such a file from here', {
            network: networkName[networkOfChat(model, chatId)],
          }),
        })
  return taken.length === 0
    ? said
    : said.run(
        SendPreview.OpenSendPreview.make({
          chatId,
          files: taken,
        }),
      )
}

/** What sharing into the app needs of the page (shareIn.ts). */
const shareSteps: ShareIn.ShareSteps = {
  openChat: (step, chatId) => openChatStep(step, chatId),
  previewFiles: (step, files) => previewFiles(step, files),
  sendText: (step, chatId, text) => sendText(step, chatId, text, undefined),
  sendFiles: (step, chatId, files, caption) =>
    filesOut(step, chatId, files, caption),
}

/** Where the player reads a track: a message's file, or the library's. */
const audioSource = (model: Model, track: AudioTrack): string =>
  Library.isSong(track)
    ? model.library.source.id === track.messageId
      ? model.library.source.url
      : ''
    : playableUrl(
        model.files[fileKey(accountIdOf(model, track.chatId), track.fileId)],
      )

/** What the system's controls say of the player (nowPlaying.ts). */
const nowPlayingArgs = (model: Model, { track, ...player }: Player) => {
  const song = Library.playingSong(model)
  const voice = track.kind !== 'audio'
  return {
    title:
      song?.title ?? (voice ? t('Voice message') : (track.title ?? t('Audio'))),
    artist: song?.artist ?? (voice ? trackTitle(model, track) : ''),
    cover: song?.cover ?? '',
    playing: player.playing,
    time: player.time,
    duration: player.duration > 0 ? player.duration : track.duration,
    rate: model.playbackRate,
    previous: adjacentTrack(model, track, -1) !== undefined,
    next: adjacentTrack(model, track, 1) !== undefined,
  }
}

/** Adds a line at a thread's end, unless the thread already has it. */
const appendLine = (
  faces: ReadonlyArray<StoredFace>,
  chatId: string,
  line: ChatLine,
): Array<StoredFace> =>
  faces.map(face =>
    face.id !== chatId ||
    (line.id !== undefined && face.lines.some(known => known.id === line.id))
      ? face
      : { ...face, lines: [...face.lines, line] },
  )
const mapLines = (
  faces: ReadonlyArray<StoredFace>,
  chatId: string,
  f: (lines: ReadonlyArray<ChatLine>) => ReadonlyArray<ChatLine>,
): Array<StoredFace> =>
  faces.map(face =>
    face.id === chatId ? { ...face, lines: [...f(face.lines)] } : face,
  )
/** A loaded file's URL, or '' while it loads or after it failed. */
const playableUrl = (url: string | undefined): string =>
  url === undefined || url === 'failed' ? '' : url
const sameTrack = (a: AudioTrack, b: AudioTrack): boolean =>
  a.chatId === b.chatId && a.messageId === b.messageId
/** Puts a track in the player and loads its file; `fraction` is where to start. */
/** A player at `fraction` of `track`, playing. */
const newPlayer = (track: AudioTrack, fraction: number): Player => ({
  track,
  playing: true,
  time: fraction * track.duration,
  duration: track.duration,
  seekAt: fraction * track.duration,
  seekNonce: fraction > 0 ? 1 : 0,
})
/** A player moved to `fraction` of its length, playing from there. */
const seekPlayer = (current: Player, fraction: number): Player => {
  const length =
    current.duration > 0 ? current.duration : current.track.duration
  return {
    ...current,
    playing: true,
    time: fraction * length,
    seekAt: fraction * length,
    seekNonce: current.seekNonce + 1,
  }
}
/** What a player reported; a finished track goes back to its start, paused. */
const reported = (
  current: Player,
  time: number,
  duration: number,
  playing: boolean,
  ended: boolean,
): Player => ({
  ...current,
  time: ended ? 0 : time,
  duration: duration > 0 ? duration : current.duration,
  playing: ended ? false : playing,
})
const pauseAudio = (
  $: Component.Step<Model, Message, never>,
): Component.Step<Model, Message, never> =>
  Option.match($.model.audio, {
    onNone: () => $,
    onSome: current =>
      current.playing
        ? $.evolve({ audio: Option.some({ ...current, playing: false }) })
        : $,
  })
const pauseRoundVideo = (
  $: Component.Step<Model, Message, never>,
): Component.Step<Model, Message, never> =>
  Option.match($.model.roundVideo, {
    onNone: () => $,
    onSome: current =>
      current.playing
        ? $.evolve({ roundVideo: Option.some({ ...current, playing: false }) })
        : $,
  })
/** Puts a track in the player and loads its file; `fraction` is where to start. */
const startTrack = (
  $: Component.Step<Model, Message, never>,
  track: AudioTrack,
  fraction: number,
): Component.Step<Model, Message, never> =>
  Library.isSong(track)
    ? Library.loadSong(
        $.evolve({
          audio: Option.some(newPlayer(track, fraction)),
          roundVideo: Option.none(),
        }),
        track,
      )
    : retryFiles(
        reportPlayed(
          $.evolve({ audio: Option.some(newPlayer(track, fraction)) }),
          track,
        ),
        accountIdOf($.model, track.chatId),
        [{ fileId: track.fileId, mime: track.mime }],
      )

/** What a press on a file that is still to come does. */
const fetchFile = (
  $: Component.Step<Model, Message, never>,
  fileId: number,
  mime: string,
): Component.Step<Model, Message, never> => {
  const { model } = $
  // A file still on its way: there is nothing to fetch.
  if (Outgoing.isPicked(fileId)) {
    return $
  }
  // In the desktop and Android apps a document goes straight to
  // Downloads, as in Telegram Desktop: TDLib fetches it to disk and the
  // app copies it there. Its bytes never pass through the page, which a
  // WebView cannot save, and any size works.
  const media = mediaOfFile(model, fileId)
  if (
    media?.kind === 'document' &&
    savesNatively() &&
    model.selectedAccountId !== ''
  ) {
    return $.run(
      Commands.SaveToDevice.make({
        accountId: model.selectedAccountId,
        fileId,
        name: media.name || 'file',
        mime: media.mime,
      }),
    )
  }
  return retryFiles($, model.selectedAccountId, [{ fileId, mime }])
}

/** Starts a message's sound in the player. */
const playLine = (
  $: Component.Step<Model, Message, never>,
  chatId: string,
  line: ChatLine,
): Component.Step<Model, Message, never> =>
  line.media === undefined
    ? $
    : startTrack(
        $.evolve({ roundVideo: Option.none() }),
        trackOf(chatId, line, line.media),
        0,
      )

/** The track after (1) or before (-1) the one in the player. */
const stepPlayer = (
  $: Component.Step<Model, Message, never>,
  step: number,
): Component.Step<Model, Message, never> =>
  Option.match($.model.audio, {
    onNone: () => $,
    onSome: current => {
      const next = adjacentTrack($.model, current.track, step)
      return next === undefined ? $ : startTrack($, next, 0)
    },
  })

/** A message's line, in its thread or in its chat's open profile. */
const lineOf = (
  model: Model,
  chatId: string,
  messageId: string,
): ChatLine | undefined =>
  lineIn(model, chatId, messageId) ??
  Option.getOrUndefined(model.profile)?.items.find(
    line => line.id === messageId,
  )

/** Marks a message's voice or round video as played, wherever it shows. */
const markListened = (
  $: Component.Step<Model, Message, never>,
  chatId: string,
  messageId: string,
): Component.Step<Model, Message, never> => {
  const listened = (line: ChatLine): ChatLine =>
    line.id === messageId && line.media !== undefined
      ? { ...line, media: { ...line.media, listened: true } }
      : line
  return $.evolve({
    faces: faces => mapLines(faces, chatId, lines => lines.map(listened)),
    profile: profile =>
      Option.map(profile, current =>
        current.chatId === chatId
          ? { ...current, items: current.items.map(listened) }
          : current,
      ),
  })
}

/**
 * A voice or round video message someone sent is played: Telegram is told
 * (it shows as listened, to its sender too), as its apps do. Not in ghost
 * mode, which tells Telegram nothing of what is read or played.
 */
const reportPlayed = (
  $: Component.Step<Model, Message, never>,
  track: Pick<AudioTrack, 'chatId' | 'messageId'>,
): Component.Step<Model, Message, never> => {
  const { model } = $
  const line = lineOf(model, track.chatId, track.messageId)
  if (
    line?.mine === true ||
    line?.media?.listened === true ||
    !isServerId(track.messageId, networkOfChat(model, track.chatId)) ||
    isGhost(model, track.chatId) ||
    model.fixturePreview ||
    model.selectedAccountId === ''
  ) {
    return $
  }
  return markListened($, track.chatId, track.messageId).run(
    Commands.OpenContent.make({
      accountId: accountIdOf(model, track.chatId),
      chatId: track.chatId,
      messageId: track.messageId,
    }),
  )
}
/** A file's media, wherever the page shows it: a thread or a profile. */
const mediaOfFile = (model: Model, fileId: number): Media | undefined => {
  for (const face of model.faces) {
    const found = face.lines.find(line => line.media?.fileId === fileId)
    if (found?.media !== undefined) {
      return found.media
    }
  }
  return Option.getOrUndefined(model.profile)?.items.find(
    line => line.media?.fileId === fileId,
  )?.media
}

/** A profile without its `next` page (a new tab or filter starts over). */
const withoutNext = (profile: ProfileState) => Struct.omit(profile, ['next'])

/** Shows a profile's tab, loading what it lists. */
const loadProfileTab = (
  $: Component.Step<Model, Message, never>,
  profile: ProfileState,
): Component.Step<Model, Message, never> => {
  const next = $.evolve({
    profile: Option.some({ ...profile, status: 'Loading' as const }),
  })
  const { model } = $
  if (model.fixturePreview || model.selectedAccountId === '') {
    return next
  }
  const accountId = accountIdOf(model, profile.chatId)
  if (profile.tab === 'members') {
    return People.loadMembers(next, profile.chatId)
  }
  if (profile.tab === 'posts') {
    return Stories.loadPosts(next, profile.chatId)
  }
  return next.run(
    profile.tab === 'chats'
      ? Commands.LoadSavedTopics.make({ accountId })
      : Commands.LoadSharedMedia.make({
          accountId,
          chatId: profile.chatId,
          tab: profile.tab,
          ...(profile.topic === undefined ? {} : { topic: profile.topic }),
        }),
  )
}

/** Asks Telegram how many messages each of a profile's tabs has. */
const countShared = (
  $: Component.Step<Model, Message, never>,
  profile: ProfileState,
): Component.Step<Model, Message, never> =>
  $.model.fixturePreview ||
  $.model.selectedAccountId === '' ||
  !canInChat($.model, profile.chatId, 'profile')
    ? $
    : $.run(
        Commands.LoadSharedCounts.make({
          accountId: accountIdOf($.model, profile.chatId),
          chatId: profile.chatId,
          ...(profile.topic === undefined ? {} : { topic: profile.topic }),
        }),
      )

/** The tab a chat's profile opens on; none where the network lists nothing. */
const firstProfileTab = (
  model: Model,
  chatId: string,
  kind: 'Dialog' | 'Group' | 'Channel' | 'Saved' | undefined,
): SharedTab | undefined => {
  const saved = kind === 'Saved'
  if (saved && canInChat(model, chatId, 'savedTopics')) {
    return 'chats'
  }
  if (kind === 'Group' && canInChat(model, chatId, 'groupMembers')) {
    return 'members'
  }
  return canInChat(model, chatId, 'profile')
    ? 'media'
    : !saved && canInChat(model, chatId, 'posts')
      ? 'posts'
      : undefined
}

/**
 * Opens a chat's profile on its first tab (Chats in Saved Messages, Members
 * in a group, Media elsewhere), asking the network who the chat is and what its tabs hold.
 */
const openProfile = (
  $: Component.Step<Model, Message, never>,
  chatId: string,
): Component.Step<Model, Message, never> => {
  const { model } = $
  const kind = model.accounts
    .flatMap(account => account.chats)
    .find(chat => chat.id === chatId)?.kind
  const saved = kind === 'Saved'
  const tab = firstProfileTab(model, chatId, kind)
  const known = model.chatInfos[chatId]
  const profile: ProfileState = {
    chatId,
    tab: tab ?? 'media',
    ...(known === undefined ? {} : { info: known }),
    counts: {},
    topics: [],
    items: [],
    status: tab === undefined ? 'Loaded' : 'Loading',
  }
  const shown =
    tab === undefined
      ? $.evolve({ profile: Option.some(profile) })
      : countShared(loadProfileTab($, profile), profile)
  return saved ||
    model.fixturePreview ||
    model.selectedAccountId === '' ||
    !canInChat(model, chatId, 'profile')
    ? shown
    : shown.run(
        Commands.LoadChatProfile.make({
          accountId: accountIdOf(model, chatId),
          chatId,
        }),
      )
}

/** Opens the viewer on a message and loads its full photo or video. */
const viewMedia = (
  $: Component.Step<Model, Message, never>,
  chatId: string,
  messageId: string,
  // From the chat's profile: its photos and videos, not the thread's.
  profile = false,
  // Someone's profile photos or a post's media (stories.ts).
  gallery = false,
): Component.Step<Model, Message, never> => {
  const line = viewerItems($.model, chatId, profile, gallery).find(
    item => item.id === messageId,
  )
  const media = line?.media
  // A post's words alone (mediaView's galleryText) have no file to load.
  if (gallery && line !== undefined && media === undefined) {
    return pauseRoundVideo($).evolve({
      viewer: Option.some({ chatId, messageId, gallery: true }),
    })
  }
  if (line === undefined || media === undefined) {
    return $
  }
  // A round video full screen plays in the page's one player, on from
  // where its circle was; a video with sound plays alone (the player
  // pauses); anything else shown stops a round video, as in Telegram.
  const track = trackOf(chatId, line, media)
  const current = Option.getOrUndefined($.model.roundVideo)
  const quiet =
    media.kind === 'videoNote'
      ? $.evolve({
          audio: Option.none(),
          roundVideo: Option.some(
            current !== undefined && sameTrack(current.track, track)
              ? { ...current, playing: true }
              : newPlayer(track, 0),
          ),
        })
      : media.kind === 'video'
        ? pauseAudio(pauseRoundVideo($))
        : pauseRoundVideo($)
  // A round video watched full screen counts as played, as one played in
  // the thread does.
  const watched =
    media.kind === 'videoNote'
      ? reportPlayed(quiet, { chatId, messageId })
      : quiet
  const opened = watched.evolve({
    viewer: Option.some({
      chatId,
      messageId,
      ...(profile ? { profile: true } : {}),
      ...(gallery ? { gallery: true } : {}),
    }),
  })
  // It plays while it downloads, where the network can give it by pieces.
  if (
    media.kind === 'video' &&
    !gallery &&
    canInChat($.model, chatId, 'streaming')
  ) {
    return VideoSizesOf.openVideo(opened, chatId, messageId, {
      fileId: media.fileId,
      mime: media.mime,
    })
  }
  return retryFiles(opened, accountIdOf($.model, chatId), [
    {
      fileId: media.fileId,
      mime: media.kind === 'photo' ? 'image/jpeg' : media.mime,
    },
  ])
}
/** Replaces a line by id (a kept or opened secret message). */
const replaceLine = (
  faces: ReadonlyArray<StoredFace>,
  chatId: string,
  line: ChatLine,
): Array<StoredFace> =>
  mapLines(faces, chatId, lines =>
    lines.map(known => (known.id === line.id ? line : known)),
  )
// An ended countdown shows "Destroying…" this long before it stops ticking.
const COUNTDOWN_LINGER_MS = 5_000
/**
 * A message this account sent is settled (sent, or refused) as `line`: it
 * takes the place of the one on its way, `oldId`.
 */
const settled = (
  model: Model,
  faces: ReadonlyArray<StoredFace>,
  chatId: string,
  oldId: string,
  line: ChatLine,
): Array<StoredFace> =>
  faces.map(face => {
    if (face.id !== chatId) {
      return face
    }
    const known = face.lines.some(item => item.id === oldId)
    if (known) {
      return {
        ...face,
        lines: face.lines.map(item => (item.id === oldId ? line : item)),
      }
    }
    // The send's own answer can come after this, and is then dropped (its
    // id is replaced), so an open or loaded thread takes the message here,
    // as it would a new one: an empty chat too. A thread not loaded yet
    // gets it with its history, and one scrolled back when it pages
    // forward.
    const unloaded =
      face.lines.length === 0 &&
      face.history !== 'Loaded' &&
      !Option.contains(model.maybeOpenChatId, chatId)
    return face.lines.some(item => item.id === line.id) ||
      unloaded ||
      face.newer !== undefined
      ? face
      : { ...face, lines: [...face.lines, line] }
  })

/**
 * A message's temporary id gave way to `line`'s: a late answer to its send
 * is known by the old one, and what was being done with the message (played,
 * answered, edited, chosen, viewed) goes on.
 */
const tookNewId = (
  $: Component.Step<Model, Message, never>,
  chatId: string,
  oldId: string,
  line: ChatLine,
): Component.Step<Model, Message, never> => {
  const { id } = line
  const next = $.evolve({
    replacedIds: ids => [...ids, Outgoing.inChat(chatId, oldId)].slice(-200),
  })
  if (id === undefined || id === oldId) {
    return next
  }
  const player = (current: Option.Option<Player>) =>
    Option.map(current, playing =>
      playing.track.chatId === chatId && playing.track.messageId === oldId
        ? { ...playing, track: { ...playing.track, messageId: id } }
        : playing,
    )
  const named = <A extends { chatId: string; messageId: string }>(
    current: Option.Option<A>,
  ) =>
    Option.map(current, item =>
      item.chatId === chatId && item.messageId === oldId
        ? { ...item, messageId: id }
        : item,
    )
  const menu = Option.exists(
    $.model.messageMenu,
    open => open.chatId === chatId && open.messageId === oldId,
  )
  // One the thread shows already, as news of the chat, has its row.
  const shown = lineIn($.model, chatId, id) !== undefined
  const moved = next.evolve({
    messageRows: rows => (shown ? rows : movedRow(rows, oldId, id)),
    audio: player,
    roundVideo: player,
    reply: named,
    editing: named,
    messageMenu: named,
    viewer: named,
    selection: selection =>
      Option.map(selection, chosen =>
        chosen.chatId === chatId
          ? {
              ...chosen,
              ids: chosen.ids.map(item => (item === oldId ? id : item)),
            }
          : chosen,
      ),
  })
  // Its menu, opened while it was on its way, has nothing to offer yet.
  return menu && !$.model.fixturePreview && line.failed === undefined
    ? moved.run(
        Commands.LoadMessageActions.make({
          accountId: $.model.selectedAccountId,
          chatId,
          messageId: id,
        }),
      )
    : moved
}

/** A message pinned or not, in its thread and the bar. */
const showPinned = (
  $: Component.Step<Model, Message, never>,
  chatId: string,
  messageId: string,
  pinned: boolean,
): Component.Step<Model, Message, never> => {
  const line = lineIn($.model, chatId, messageId)
  return $.evolve({
    messageMenu: Option.none(),
    faces: faces =>
      mapLines(faces, chatId, lines =>
        lines.map(known =>
          known.id === messageId ? { ...known, pinned } : known,
        ),
      ),
    pinnedBar: bar =>
      pinned && line !== undefined
        ? { ...bar, [chatId]: { ...line, pinned: true } }
        : bar[chatId]?.id === messageId
          ? Object.fromEntries(
              Object.entries(bar).filter(([id]) => id !== chatId),
            )
          : bar,
  })
}

/** The media viewer on the pictures opened with `Stories.openGallery`. */
const viewGallery = (
  $: Component.Step<Model, Message, never>,
  chatId: string,
  messageId: string,
): Component.Step<Model, Message, never> =>
  viewMedia($, chatId, messageId, false, true)

/** Applies one real-time change to the faces and presence. */
const applyLive = (
  $: Component.Step<Model, Message, never>,
  accountId: string,
  event: LiveEvent,
): Component.Step<Model, Message, never> => {
  const loaded = (chatId: string) =>
    $.model.faces.some(face => face.id === chatId && face.lines.length > 0)
  switch (event._tag) {
    case 'NewLine': {
      const { chatId, line } = event
      const activity = line.mine
        ? $.model.activity
        : wrote($.model.activity, chatId, line.sender?.id)
      if (activity !== $.model.activity) {
        return applyLive(
          $.evolve({ activity: () => activity }),
          accountId,
          event,
        )
      }
      // A thread not opened yet loads its history when opened. The open
      // chat takes the message even while its history is still loading.
      const open = Option.contains($.model.maybeOpenChatId, chatId)
      // After a jump to an older message the thread does not reach the
      // newest yet; paging forward brings this one in.
      const detached = $.model.faces.some(
        face => face.id === chatId && face.newer !== undefined,
      )
      if ((!loaded(chatId) && !open) || !showable(line) || detached) {
        return $
      }
      const known = $.model.faces.some(
        face =>
          face.id === chatId &&
          face.lines.some(existing => existing.id === line.id),
      )
      if (
        known ||
        (line.id !== undefined &&
          $.model.replacedIds.includes(Outgoing.inChat(chatId, line.id)))
      ) {
        return $
      }
      // Slow mode counts from the account's own message, sent anywhere.
      const next = (line.mine ? WritingRules.wrote($, chatId) : $).evolve({
        faces: faces =>
          faces.some(face => face.id === chatId)
            ? appendLine(faces, chatId, line)
            : [
                ...faces,
                {
                  id: chatId,
                  time: line.time,
                  preview: line.text,
                  label: line.label,
                  unread: 0,
                  receipt: 'none' as const,
                  lines: [line],
                },
              ],
      })
      // New secret media: save our copy before Telegram can destroy it.
      const keeping =
        line.media?.secret === true &&
        line.media.kept !== true &&
        line.id !== undefined &&
        !$.model.fixturePreview
          ? next.run(
              KeepSecret.make({ accountId, chatId, messageId: line.id ?? '' }),
            )
          : next
      const effect = line.extras?.effect
      const played =
        open && effect !== undefined
          ? Effects.playEffect(keeping, { loadFiles }, chatId, effect)
          : keeping
      return markOpenRead(
        accountId === $.model.selectedAccountId
          ? loadLineAssets(played, accountId, [line])
          : played,
        chatId,
        [line],
      )
    }
    case 'SendFailed': {
      const { chatId, oldId, line } = event
      return tookNewId(
        WritingRules.notSent(
          line.media?.kind === 'photo'
            ? $.run(
                Pictures.NoteUnsent.make({
                  accountId,
                  error: line.failed?.error ?? '',
                }),
              )
            : $,
          chatId,
        ),
        chatId,
        oldId,
        line,
      ).evolve({
        error: t('Could not send a message: {error}.', {
          error: told(line.failed?.error ?? english('Telegram refused it')),
        }),
        faces: faces => settled($.model, faces, chatId, oldId, line),
      })
    }
    case 'Sent': {
      const { chatId, oldId, line } = event
      // The server's copy is a new file (a GIF becomes an MP4): load it.
      const withFile = (step: Component.Step<Model, Message, never>) =>
        accountId === $.model.selectedAccountId
          ? loadLineAssets(step, accountId, [line])
          : step
      return tookNewId(withFile($), chatId, oldId, line).evolve({
        faces: faces => settled($.model, faces, chatId, oldId, line),
      })
    }
    case 'Edited': {
      const { chatId, messageId, text, media, entities, linkPreview } = event
      const edited = $.evolve({
        faces: faces =>
          mapLines(faces, chatId, lines =>
            lines.map(line => {
              if (line.id !== messageId) {
                return line
              }
              // Telegram destroyed secret media we kept: show our copy.
              if (line.media?.kept === true) {
                return media?.secret === true
                  ? {
                      ...line,
                      media: { ...line.media, destruct: media.destruct },
                    }
                  : { ...line, media: { ...line.media, destroyed: true } }
              }
              // Someone else's edit: keep the text it had (KAM-50).
              const earlier =
                !line.mine &&
                line.text.trim() !== '' &&
                line.text !== text &&
                line.earlier?.at(-1) !== line.text
                  ? { earlier: [...(line.earlier ?? []), line.text] }
                  : {}
              return {
                ...Struct.omit(line, ['entities']),
                text,
                ...(entities === undefined || entities.length === 0
                  ? {}
                  : { entities }),
                edited: line.text !== text ? true : line.edited,
                ...earlier,
                ...(media === undefined ? {} : { media }),
                ...(linkPreview === undefined ? {} : { linkPreview }),
              }
            }),
          ),
      })
      // An edit can bring a link, its preview or another file: Telegram
      // sends a link's preview this way, after the message.
      return accountId === $.model.selectedAccountId
        ? loadLineAssets(
            edited,
            accountId,
            edited.model.faces
              .filter(face => face.id === chatId)
              .flatMap(face => face.lines)
              .filter(line => line.id === messageId),
          )
        : askCustomEmoji(edited, accountId, [{ entities }])
    }
    // The place itself changed already (`applyPlacesLive`).
    case 'Location':
      return $
    case 'Extras': {
      const { chatId, messageId, extras } = event
      const next = $.evolve({
        faces: faces =>
          mapLines(faces, chatId, lines =>
            lines.map(line =>
              line.id !== messageId
                ? line
                : {
                    ...Struct.omit(line, ['extras']),
                    ...(extras === undefined ? {} : { extras }),
                  },
            ),
          ),
      })
      return accountId === $.model.selectedAccountId
        ? loadLineAssets(
            next,
            accountId,
            next.model.faces
              .filter(face => face.id === chatId)
              .flatMap(face => face.lines)
              .filter(line => line.id === messageId),
          )
        : next
    }
    case 'Keyboard':
      return Bots.gotKeyboard($, event.chatId, event.keyboard)
    case 'WasEdited': {
      const { chatId, messageId } = event
      return $.evolve({
        faces: faces =>
          mapLines(faces, chatId, lines =>
            lines.map(line =>
              line.id === messageId ? { ...line, edited: true } : line,
            ),
          ),
      })
    }
    case 'Reactions': {
      const { chatId, messageId, reactions } = event
      return askCustomEmoji(
        $.evolve({
          faces: faces =>
            mapLines(faces, chatId, lines =>
              lines.map(line =>
                line.id === messageId ? { ...line, reactions } : line,
              ),
            ),
        }),
        accountId,
        [{ reactions }],
      )
    }
    case 'Connection': {
      const next = $.evolve({
        connection: connection => ({ ...connection, [accountId]: event.state }),
      })
      return event.state === 'Ready'
        ? Pictures.comeBack(
            AddressBook.readAccountBook(retryReads(next, accountId), accountId),
            accountId,
          )
        : next
    }
    case 'Reach':
      return $.evolve({
        accounts: accounts =>
          accounts.map(account =>
            account.id === accountId
              ? {
                  ...account,
                  reach: event.reach,
                  handle: handleOf(event.reach),
                }
              : account,
          ),
      })
    case 'Contacts':
      return AddressBook.readAccountBook($, accountId)
    case 'Stories':
      return Stories.storiesChanged($, accountId)
    case 'PersonNote':
      return AsidePanels.noteChanged($, accountId, event)
    case 'Trouble':
      return $.evolve({
        trouble: trouble => ({ ...trouble, [accountId]: event.text }),
        actionPages: ({ [accountId]: _page, ...pages }) =>
          event.page === undefined
            ? pages
            : { ...pages, [accountId]: event.page },
      })
    case 'Folders':
      return $.evolve({
        folders: folders => ({ ...folders, [accountId]: event.folders }),
        // A folder that went away leaves its tab.
        folder: folder =>
          folder.startsWith(folderTab(accountId, '')) &&
          !event.folders.some(
            known => folderTab(accountId, known.id) === folder,
          )
            ? 'All'
            : folder,
      })
    case 'Pinned': {
      const { chatId, messageId, pinned } = event
      const line = $.model.faces
        .find(face => face.id === chatId)
        ?.lines.find(known => known.id === messageId)
      const shown = $.model.pinnedBar[chatId]?.id === messageId
      const open =
        accountId === $.model.selectedAccountId &&
        Option.contains($.model.maybeOpenChatId, chatId)
      const next = (open ? Pins.loadPins($, chatId) : $).evolve({
        faces: faces =>
          mapLines(faces, chatId, lines =>
            lines.map(known =>
              known.id === messageId ? { ...known, pinned } : known,
            ),
          ),
        // A newly pinned message this page has goes in the bar at once.
        pinnedBar: bar =>
          pinned && line !== undefined
            ? { ...bar, [chatId]: { ...line, pinned: true } }
            : bar,
      })
      // Otherwise Telegram says which is pinned now: the bar's message was
      // unpinned, or one this page has not loaded was pinned.
      return $.model.fixturePreview ||
        accountId !== $.model.selectedAccountId ||
        (pinned && line !== undefined) ||
        (!pinned && !shown)
        ? next
        : next.run(Commands.LoadPinned.make({ accountId, chatId }))
    }
    case 'Deleted': {
      const { chatId, messageIds, kept = [], expired = [] } = event
      return $.evolve({
        faces: faces =>
          mapLines(faces, chatId, lines =>
            lines.flatMap(line => {
              if (line.id === undefined || !messageIds.includes(line.id)) {
                return [line]
              }
              // Kept secret media outlives its deletion in Telegram.
              if (line.media?.kept === true) {
                return [{ ...line, media: { ...line.media, destroyed: true } }]
              }
              // Someone else's message stays as this client's copy (KAM-50).
              // So does anyone's whose timer ran out, marked expired.
              return kept.includes(line.id)
                ? [
                    {
                      ...line,
                      deleted: true,
                      ...(expired.includes(line.id) ? { expired: true } : {}),
                    },
                  ]
                : []
            }),
          ),
        selection: selection =>
          Option.map(selection, current => ({
            ...current,
            ids: current.ids.filter(id => !messageIds.includes(id)),
          })),
      })
    }
    case 'Rules':
      return WritingRules.ruleChanged($, event.chatId)
    case 'Headcount':
      return Rooms.headcountChanged($, event)
    case 'Views':
      return $.evolve({
        faces: faces =>
          mapLines(faces, event.chatId, lines =>
            lines.map(line =>
              line.id === event.messageId
                ? { ...line, views: event.views }
                : line,
            ),
          ),
      })
    case 'Preview': {
      const { face } = event
      const next = $.evolve({
        faces: faces => mergeFaces(faces, [face]),
        // What the network counts unread now, less what was read here.
        readHere: () => ReadHere.settled($.model, [face]),
        shownChats: known => ShownChat.settled(known, [face]),
        // A chat new to this page (a first message, one unarchived) joins
        // its account's list. One in no list (order 0: deleted or left)
        // does not. A known one may have another name now.
        accounts: accounts =>
          face.title === undefined ||
          face.kind === undefined ||
          face.order === '0'
            ? accounts
            : accounts.map(account =>
                account.id !== accountId
                  ? account
                  : account.chats.some(chat => chat.id === face.id)
                    ? renamedChat(account, face.id, face.title ?? '')
                    : {
                        ...account,
                        chats: [
                          ...account.chats,
                          {
                            id: face.id,
                            title: face.title ?? '',
                            kind: face.kind ?? 'Dialog',
                          },
                        ],
                      },
              ),
      })
      return Unseen.moreUnseen(
        Topics.settledRows(next, [face]),
        face.id,
        $.model.faces.find(known => known.id === face.id),
      )
    }
    case 'Opened': {
      // A voice or round video message played: by the other side for one
      // this account sent.
      const listened = markListened($, event.chatId, event.messageId)
      const key = countdownKey(event.chatId, event.messageId)
      const line = $.model.faces
        .find(face => face.id === event.chatId)
        ?.lines.find(known => known.id === event.messageId)
      const seconds = line?.media?.destruct?.after ?? 0
      return key in $.model.countdowns ||
        line === undefined ||
        line.media?.secret !== true
        ? listened
        : listened.run(StartCountdown.make({ key, seconds }))
    }
    case 'Progress': {
      const key = fileKey(accountId, event.fileId)
      const own =
        event.upload && !event.complete
          ? Outgoing.progressed($, accountId, event.fileId)
          : $
      return own.evolve({
        transfers: transfers => {
          if (event.complete) {
            if (!(key in transfers)) {
              return transfers
            }
            const { [key]: _done, ...rest } = transfers
            return rest
          }
          return {
            ...transfers,
            [key]: {
              done: event.done,
              total: event.total,
              upload: event.upload,
            },
          }
        },
      })
    }
    // Only the open chat shows it, and a chat asks for it when it opens. An
    // account hears of thousands of people coming and going: the rest change
    // nothing, except that what a closed chat knew is old now.
    case 'Status':
      return Option.contains($.model.maybeOpenChatId, event.chatId)
        ? $.evolve({
            presence: presence => ({
              ...presence,
              [event.chatId]: event.presence,
            }),
          })
        : $.model.presence[event.chatId] === undefined
          ? $
          : $.evolve({
              presence: ({ [event.chatId]: _old, ...others }) => others,
            })
    // "typing…" and the like, until cancelled or unrenewed (typing.ts).
    case 'Activity':
      return $.evolve({ activity: state => received(state, event) })
    // A forum topic renamed, pinned, read or muted (topics.ts).
    case 'Topic':
      return Topics.topicEvent($, accountId, event)
    case 'TopicGone':
      return Topics.topicGone($, event, threadSteps)
    case 'HistoryProgress': {
      const { chatId, loaded, total, wait } = event
      return $.evolve({
        firstLoad: firstLoad =>
          Option.map(
            Option.filter(firstLoad, current => current.chatId === chatId),
            current => ({ ...current, loaded, total, wait }),
          ).pipe(Option.orElse(() => firstLoad)),
      })
    }
    case 'Backfill': {
      const { _tag: _backfill, ...status } = event
      // Switched off meanwhile: a late report does not bring it back.
      return $.model.settings.download === true
        ? $.evolve({
            backfill: backfill => ({ ...backfill, [accountId]: status }),
          })
        : $
    }
  }
}
const closedMenus = {
  menuOpen: false,
  headerMenuOpen: false,
  autoDeleteOpen: false,
  ghostMenuOpen: false,
  muteMenuOpen: false,
  writerOpen: false,
} as const
const startLogin = (
  $: Component.Step<Model, Message, never>,
  qr: boolean,
): Component.Step<Model, Message, never> => {
  const { model } = $
  const { login } = model
  const byNumber = !qr && login._tag === 'Network' && login.method === 'Phone'
  if (
    model.fixturePreview ||
    model.status === 'Busy' ||
    (login._tag !== 'Editing' && !byNumber)
  ) {
    return $
  }
  // Without a number only the country's code would go to Telegram.
  const missing = qr ? '' : PhoneForm.phoneMissing(model)
  if (missing !== '') {
    return $.evolve({ error: missing })
  }
  const begun = (qr ? $ : PhoneForm.usedCountry($)).evolve({
    status: 'Busy',
    error: '',
  })
  const phone = Redacted.make(PhoneForm.phoneToSend(model))
  return byNumber
    ? begun.run(
        BeginNetworkLogin.make({
          network: login.network,
          ...wayIn(login),
          phone,
        }),
      )
    : begun.run(BeginLogin.make({ phone, qr }))
}
const isNumberId = (id: string): boolean => /^\d+$/.test(id)

/** The account a login under way began, Telegram's or another network's. */
const loginId = (login: Login): string | undefined =>
  'id' in login ? login.id : undefined

/** The account a network's login view began, once it has one. */
const networkLoginId = (login: Login): string | undefined =>
  login._tag === 'Network' ? login.id : undefined

/**
 * The way in a network's login view began, and for whom, kept as its steps
 * come.
 */
const wayIn = (login: Login & { readonly _tag: 'Network' }) => ({
  ...(login.method === undefined ? {} : { method: login.method }),
  ...(login.again === undefined ? {} : { again: login.again }),
})

/**
 * Whether `line` comes after `other` in its thread: by id where ids are in
 * order (`IDS_IN_ORDER`), else by time. Other networks' ids say nothing of
 * order, even where they are numbers (Messenger's encrypted chats have random
 * ones); two messages of the same second count as in order. Anything comes
 * after nothing.
 */
export const comesAfter = (
  line: ChatLine,
  other: ChatLine | undefined,
  network: Network,
): boolean => {
  if (other === undefined) {
    return true
  }
  const past =
    IDS_IN_ORDER.has(network) && line.id !== undefined && other.id !== undefined
      ? isPast(line.id, other.id)
      : undefined
  // Two files of one message have neither past the other.
  return past === undefined ||
    (!past &&
      line.id !== other.id &&
      isPast(other.id ?? '', line.id ?? '') === false)
    ? (line.date ?? 0) >= (other.date ?? 0)
    : past
}

/**
 * Opens a chat of any account, at a message when one is named
 * (reminders, later.ts).
 */
export const openMessage = (
  $: Component.Step<Model, Message, never>,
  chatId: string,
  messageId?: string,
): Component.Step<Model, Message, never> => {
  const owner = accountOfChat($.model.accounts, chatId)
  const own =
    owner === undefined || owner.id === $.model.selectedAccountId
      ? $
      : selectAccount($, owner.id)
  return messageId === undefined
    ? openChatStep(own, chatId)
    : jumpTo(openChatStep(own, chatId, false), chatId, messageId)
}

/**
 * The network's ids of messages it has; a message on its way has another.
 * Telegram's are numbers (multiples of 2^20). Other networks' are their own
 * strings (WhatsApp's `3EB0…`, Google Messages' small numbers); a message on
 * its way there has one of this client's (crates/account-kit,
 * crates/messenger).
 */
export const isServerId = (id: string, network: Network): boolean =>
  // A downloaded link's item is this client's, not the network's.
  id !== '' &&
  linkOwner(id) === undefined &&
  (network === 'telegram' && isNumberId(id)
    ? Number(id) % 1_048_576 === 0
    : !/^(?:local|outbox|sending)-/.test(id))

/** The loaded messages of a chat with these ids, in its order. */
const linesIn = (
  model: Model,
  chatId: string,
  messageIds: ReadonlyArray<string>,
): Array<ChatLine> =>
  (model.faces.find(face => face.id === chatId)?.lines ?? []).filter(
    line => line.id !== undefined && messageIds.includes(line.id),
  )

/** `lines` with `line` as it was: in its place, or back where it stood. */
const putBack = (
  lines: ReadonlyArray<ChatLine>,
  line: ChatLine,
  network: Network,
): Array<ChatLine> => {
  if (lines.some(known => known.id === line.id)) {
    return lines.map(known => (known.id === line.id ? line : known))
  }
  const after = lines.findIndex(known => comesAfter(known, line, network))
  const at = after < 0 ? lines.length : after
  return [...lines.slice(0, at), line, ...lines.slice(at)]
}

/** A loaded message in a chat. */
export const lineIn = (
  model: Model,
  chatId: string,
  messageId: string,
): ChatLine | undefined =>
  Outgoing.outgoingLine(model, chatId, messageId) ??
  model.faces
    .find(face => face.id === chatId)
    ?.lines.find(line => line.id === messageId)

/** A chat of the selected account. */
const chatOf = (model: Model, chatId: string) =>
  model.accounts
    .find(account => account.id === model.selectedAccountId)
    ?.chats.find(chat => chat.id === chatId)

/**
 * Reactions after this account adds or takes back one. Like Telegram for
 * accounts without Premium, one at a time: a new one replaces the last.
 */
export const toggleReaction = (
  reactions: ReadonlyArray<Reaction>,
  emoji: string,
  add: boolean,
): Array<Reaction> => {
  const without = reactions.flatMap(reaction =>
    reaction.chosen
      ? reaction.count > 1
        ? [{ ...reaction, count: reaction.count - 1, chosen: false }]
        : []
      : [reaction],
  )
  if (!add) {
    return without
  }
  return without.some(reaction => reaction.emoji === emoji)
    ? without.map(reaction =>
        reaction.emoji === emoji
          ? { ...reaction, count: reaction.count + 1, chosen: true }
          : reaction,
      )
    : [...without, { emoji, count: 1, chosen: true }]
}

/** Sends a sticker to the open chat, in answer to what is being answered. */
export const sendSticker = (
  $: Component.Step<Model, Message, never>,
  sticker: StickerItem,
): Component.Step<Model, Message, never> => {
  const { model } = $
  if (
    Option.isNone(model.maybeOpenChatId) ||
    model.fixturePreview ||
    model.selectedAccountId === ''
  ) {
    return $
  }
  const chatId = model.maybeOpenChatId.value
  if (!WritingRules.takes(model, chatId, 'Stickers')) {
    return $.evolve({ notice: WritingRules.refusal('Stickers') })
  }
  if (WritingRules.mustWait(model, chatId)) {
    return $
  }
  const answered = Replying.replyArgs(model, chatId)
  return $.evolve({
    composerTool: 'Closed',
    pack: Option.none(),
    reply: Option.none(),
  }).run(
    Commands.SendSticker.make({
      accountId: model.selectedAccountId,
      chatId,
      sticker,
      ...answered,
    }),
  )
}

/** Adds this account's reaction or takes it back: one at a time, as
 * Telegram's free accounts. */
export const reactWith = (
  $: Component.Step<Model, Message, never>,
  chatId: string,
  messageId: string,
  emoji: string,
): Component.Step<Model, Message, never> => {
  const { model } = $
  const line = lineIn(model, chatId, messageId)
  if (line === undefined) {
    return $
  }
  const before = line.reactions ?? []
  const had = before.some(
    reaction => reaction.emoji === emoji && reaction.chosen,
  )
  const after = toggleReaction(before, emoji, !had)
  const next = $.evolve({
    messageMenu: Option.none(),
    faces: faces =>
      mapLines(faces, chatId, lines =>
        lines.map(known =>
          known.id === messageId ? { ...known, reactions: after } : known,
        ),
      ),
  })
  return model.fixturePreview || model.selectedAccountId === ''
    ? next
    : (had ? next : Effects.playReaction(next, chatId, emoji)).run(
        Commands.React.make({
          accountId: model.selectedAccountId,
          chatId,
          messageId,
          emoji,
          add: !had,
          before,
        }),
      )
}

/** A file name's extension for a media type. */
const extensionOf = (mime: string): string => {
  switch (mime) {
    case 'image/jpeg':
      return 'jpg'
    case 'image/png':
      return 'png'
    case 'image/webp':
      return 'webp'
    case 'image/gif':
      return 'gif'
    case 'video/mp4':
      return 'mp4'
    case 'video/webm':
      return 'webm'
    case 'audio/ogg':
      return 'ogg'
    case 'audio/mpeg':
      return 'mp3'
    default:
      return 'bin'
  }
}

/**
 * Scrolls the open thread to a message, highlighted: at once when it is
 * loaded, or after loading the history around it.
 */
export const jumpTo = (
  $: Component.Step<Model, Message, never>,
  chatId: string,
  messageId: string,
): Component.Step<Model, Message, never> => {
  const { model } = $
  if (lineIn(model, chatId, messageId) !== undefined) {
    return $.evolve({
      jump: jump =>
        Option.some({
          chatId,
          messageId,
          nonce: Option.match(jump, {
            onNone: () => 1,
            onSome: j => j.nonce + 1,
          }),
        }),
    })
  }
  return model.fixturePreview || model.selectedAccountId === ''
    ? $
    : $.run(
        Commands.LoadAround.make({
          accountId: model.selectedAccountId,
          chatId,
          messageId,
        }),
      )
}

/**
 * From a forum's topic list to all its messages, where one found is shown;
 * the search goes on there.
 */
const amongMessages = (
  $: Component.Step<Model, Message, never>,
  forumId: string,
): Component.Step<Model, Message, never> => {
  const { chatSearch, headerTool, maybeOpenChatId } = $.model
  if (!Option.contains(maybeOpenChatId, Topics.topicListId(forumId))) {
    return $
  }
  const opened = openChatStep($, forumId, false).evolve({
    chatSearch,
    headerTool,
  })
  return headerTool === 'Search'
    ? opened.run(
        HtmlCommand.focus(Overlays.ChatSearchField, () =>
          Message.CompletedQuietly(),
        ),
      )
    : opened
}

/** The oldest of the messages on the screen, away from the newest ones. */
const lineOnScreen = (model: Model, chatId: string): ChatLine | undefined => {
  const from = Option.getOrUndefined(model.onScreen)?.from
  return model.threadAtEnd || from === undefined
    ? undefined
    : lineIn(model, chatId, from)
}

/**
 * The open chat as another own account sees it (writer.ts), at the place
 * where it was: by the message's id where that is the same for all of them,
 * else by its time, author and words.
 */
const showWriter = (
  $: Component.Step<Model, Message, never>,
  chatId: string,
): Component.Step<Model, Message, never> => {
  const { model } = $
  const from = Option.getOrUndefined(model.maybeOpenChatId)
  const line = from === undefined ? undefined : lineOnScreen(model, from)
  if (from === undefined || line?.id === undefined) {
    return openChatStep($, chatId)
  }
  if (Ones.sharesIds(model, from)) {
    return openMessage($, chatId, line.id)
  }
  const opened = openChatStep($, chatId)
  return seekOn(
    opened.evolve({
      seeking: Option.some({
        chatId,
        messageId: '',
        pages: SEEK_PAGES,
        like: { date: line.date ?? 0, text: line.text },
      }),
    }),
    chatId,
  )
}

/** The message looked for, once it is loaded: by its id, or as another own
 *  account has it. One that is not there: the first after its time. */
const soughtLine = (
  model: Model,
  { chatId, messageId, like }: Option.Option.Value<Model['seeking']>,
): string | undefined => {
  if (like === undefined) {
    return lineIn(model, chatId, messageId)?.id
  }
  const lines = model.faces.find(face => face.id === chatId)?.lines ?? []
  const same = lines.find(
    line => line.date === like.date && line.text === like.text,
  )
  return (
    same?.id ??
    ((lines[0]?.date ?? Infinity) < like.date
      ? lines.find(line => (line.date ?? 0) >= like.date)?.id
      : undefined)
  )
}

/** How many older pages a message is looked for in. */
const SEEK_PAGES = 20

/**
 * The next step of looking for a message in a chat's older history, for the
 * networks that cannot open their history at a message: scrolls to it once
 * it is loaded, else asks for the page before, and says so when there is no
 * such page or the person waited for enough of them.
 */
const seekOn = (
  $: Component.Step<Model, Message, never>,
  chatId: string,
): Component.Step<Model, Message, never> => {
  const { model } = $
  const seeking = Option.getOrUndefined(model.seeking)
  if (seeking === undefined || seeking.chatId !== chatId) {
    return $
  }
  const face = model.faces.find(item => item.id === chatId)
  const done = $.evolve({ seeking: Option.none() })
  if (Option.getOrUndefined(model.maybeOpenChatId) !== chatId) {
    return done
  }
  const found = soughtLine(model, seeking)
  if (found !== undefined) {
    return jumpTo(done, chatId, found)
  }
  // A page is on its way: this goes on when it comes.
  if (face?.history === 'Loading' || face?.older === 'Loading') {
    return $
  }
  const accountId = accountIdOf(model, chatId)
  if (face?.history !== 'Loaded') {
    return historyLoading($, chatId).run(
      LoadHistory.make({ accountId, chatId }),
    )
  }
  if (
    face.oldestId === undefined ||
    face.older === 'Complete' ||
    seeking.pages === 0
  ) {
    // A place kept for another account is no message the person asked for.
    return seeking.like === undefined
      ? done.evolve({ error: t(MESSAGE_NOT_FOUND) })
      : done
  }
  return $.evolve({
    seeking: Option.some({ ...seeking, pages: seeking.pages - 1 }),
    faces: faces =>
      faces.map(item =>
        item.id === chatId ? { ...item, older: 'Loading' as const } : item,
      ),
  }).run(LoadHistory.make({ accountId, chatId, before: face.oldestId }))
}

const MESSAGE_NOT_FOUND = english(
  'That message could not be found in this chat.',
)

/** What opening someone's profile needs (who.ts). */
const whoSteps: WhoSteps = {
  openChatProfile: ($, chatId) =>
    AsidePanels.askStatusText(
      StoryPlaces.askChatStories(
        People.loadPersonOfChat(openProfile($, chatId), chatId),
        chatId,
      ),
      chatId,
    ),
  askStories: StoryPlaces.askStories,
  loadTab: loadProfileTab,
  loadPosts: Stories.loadPosts,
  loadFiles,
}

/**
 * Opens where a forward's "Forwarded from" led: the chat joins the
 * account's list (a public channel not joined opens as a preview, as a
 * search's does) and opens, at the message when there is one. The profile
 * and the viewer cover the chat on a phone, so they close.
 */
const openForwardTarget = (
  $: Component.Step<Model, Message, never>,
  face: StoredFace,
  messageId: string | undefined,
): Component.Step<Model, Message, never> => {
  const accountId = accountIdOf($.model, face.id)
  const listed = $.evolve({
    profile: Option.none(),
    who: noWho,
    viewer: Option.none(),
    faces: faces => mergeFaces(faces, [face]),
    accounts: accounts =>
      accounts.map(account =>
        account.id !== accountId ||
        account.chats.some(chat => chat.id === face.id)
          ? account
          : {
              ...account,
              chats: [
                ...account.chats,
                {
                  id: face.id,
                  title: face.title ?? t('Chat'),
                  kind: face.kind ?? 'Dialog',
                },
              ],
            },
      ),
  })
  return messageId === undefined
    ? openChatStep(listed, face.id)
    : jumpTo(openChatStep(listed, face.id, false), face.id, messageId)
}

/**
 * Add account's network: Telegram's login, or the network's view. `again` is
 * the account whose person logs in again.
 */
const chooseNetwork = (
  $: Component.Step<Model, Message, never>,
  {
    network,
    method,
    again,
    beside,
  }: {
    readonly network: Network
    readonly method?: LoginMethod | undefined
    readonly again?: string | undefined
    readonly beside?: boolean | undefined
  },
): Component.Step<Model, Message, never> => {
  const { model } = $
  const retrying =
    model.login._tag === 'Network' && model.login.network === network
  if (
    model.status === 'Busy' ||
    (model.login._tag !== 'Choosing' && !retrying)
  ) {
    return $
  }
  if (network !== 'telegram') {
    // Trying again is still for the same person.
    const who =
      again ??
      (model.login._tag === 'Network' && retrying
        ? model.login.again
        : undefined)
    const aside =
      beside ??
      (model.login._tag === 'Network' && retrying
        ? model.login.beside
        : undefined)
    const way = {
      ...(method === undefined ? {} : { method }),
      ...(who === undefined ? {} : { again: who }),
      ...(aside === undefined ? {} : { beside: aside }),
    }
    const next = $.evolve({
      login: Login.Network({ network, ...way }),
      error: '',
    })
    // Slack's login begins once the person has given its keys, a pasted
    // session's once it is pasted, and one by a phone number once that is
    // typed; the window or code left for it goes.
    const begun = networkLoginId(model.login)
    if (
      model.fixturePreview ||
      !canLogIn(model, network) ||
      takesKeys(network) ||
      choosesListing(network, method) ||
      method === 'Keys' ||
      method === 'Phone'
    ) {
      return begun === undefined || model.fixturePreview
        ? next
        : next.run(Disconnect.make({ id: begun }))
    }
    const begin = next
      .evolve({ status: 'Busy' })
      .run(BeginNetworkLogin.make({ network, ...way }))
    return begun === undefined
      ? begin
      : begin.run(Disconnect.make({ id: begun }))
  }
  const next = $.evolve({
    login: Login.Editing(),
    authEntry: 'Qr',
    passkeyNote: false,
    error: '',
  })
  if (model.fixturePreview) {
    return next
  }
  return startLogin(next, true)
}

/**
 * The login with no account left, or none yet: the networks' list, or
 * Telegram's QR code where only Telegram logs in (the browser).
 */
const firstLogin = (
  $: Component.Step<Model, Message, never>,
): Component.Step<Model, Message, never> => {
  const next = $.evolve({
    authEntry: 'Qr',
    passkeyNote: false,
    status: 'Ready',
    error: '',
  })
  return choosesNetwork($.model)
    ? next.evolve({ login: Login.Choosing() })
    : startLogin(next.evolve({ login: Login.Editing() }), true)
}

/** The settings, on one of their pages or at their list. */
const openSettings = (
  $: Component.Step<Model, Message, never>,
  settingsTab: SettingsTab,
): Component.Step<Model, Message, never> =>
  Reactions.askQuickReaction(
    Carriage.askCarrierTexts(
      Clone.askCloneWanted(
        $.evolve({
          ...closedMenus,
          settingsOpen: true,
          settingsTab,
          settingsQuery: '',
          accountPanel: Option.none(),
        }),
      ),
    ),
  )

/** Opens an account's Saved Messages, asking for the chat if not listed. */
const openSaved = (
  $: Component.Step<Model, Message, never>,
  accountId: string,
): Component.Step<Model, Message, never> => {
  const saved = $.model.accounts
    .find(account => account.id === accountId)
    ?.chats.find(chat => chat.kind === 'Saved')
  return saved !== undefined
    ? openChatStep($, saved.id)
    : $.model.fixturePreview
      ? $
      : $.run(LoadSavedMessages.make({ accountId }))
}

/** A public chat two accounts found: the same but for the account. */
const foundKey =
  (model: Model) =>
  ({ face }: { readonly face: StoredFace }): string => {
    const account = accountOfChat(model.accounts, face.id)
    return account === undefined
      ? face.id
      : `${account.network}:${face.id.slice(account.id.length + 1)}`
  }

/** Back from an open chat to the list, keeping its draft. */
const backToList = (
  $: Component.Step<Model, Message, never>,
): Component.Step<Model, Message, never> =>
  storeDraft($).evolve({
    draft: '',
    recording: Option.none(),
    maybeOpenChatId: Option.none(),
    ...leftChat,
    ...closedMenus,
  })

/**
 * A change to a chat in Telegram's list (pin, archive, mute, read): shown
 * at once, then made; the chat's next preview from Telegram confirms it.
 */
const changeChat = (
  $: Component.Step<Model, Message, never>,
  chatId: string,
  change: ChatChange,
  f: (face: StoredFace) => StoredFace,
): Component.Step<Model, Message, never> => {
  const { model } = $
  const archived =
    model.faces.find(face => face.id === chatId)?.archived === true
  const next = $.evolve({
    chatMenu: Option.none(),
    headerMenuOpen: false,
    muteMenuOpen: false,
    aside: Option.none(),
    faces: faces =>
      faces.some(face => face.id === chatId)
        ? faces.map(face => (face.id === chatId ? f(face) : face))
        : [
            ...faces,
            f({
              id: chatId,
              time: '',
              preview: '',
              unread: 0,
              receipt: 'none',
              lines: [],
            }),
          ],
  })
  const accountId = accountIdOf(model, chatId)
  return model.fixturePreview || accountId === ''
    ? next
    : next.run(
        Commands.ChangeChat.make({ accountId, chatId, change, archived }),
      )
}

/** A row as before `change`, which the network refused. */
const takenBack = (change: ChatChange): Partial<StoredFace> => {
  switch (change) {
    case 'Pin':
    case 'Unpin':
      return { pinned: change === 'Unpin' }
    case 'Archive':
    case 'Unarchive':
    case 'UnarchivePinned':
      return { archived: change !== 'Archive' }
    case 'Mute':
    case 'Unmute':
      return { muted: change === 'Unmute' }
    case 'Unread':
      return { markedUnread: false }
    // How many were unread comes with the network's next word.
    case 'Read':
      return {}
  }
}

/**
 * "Mark as read" in ghost mode: read for the person, and nobody else is told.
 * Where the network cannot tell their own other devices either, that is said
 * once.
 */
const readInGhost = (
  $: Component.Step<Model, Message, never>,
  chatId: string,
): Component.Step<Model, Message, never> => {
  const { model } = $
  const accountId = accountIdOf(model, chatId)
  const shut = $.evolve({
    chatMenu: Option.none(),
    headerMenuOpen: false,
    unreadAgain: chats => chats.filter(id => id !== chatId),
  })
  const read =
    model.fixturePreview ||
    accountId === '' ||
    Ghost.readHow(model, chatId) === 'here'
      ? readOnlyHere(shut, chatId, true)
      : readWhole(shut, accountId, chatId)
  const seen =
    accountId === '' ? read : closeNotifications(read, accountId, chatId)
  return model.settings.toldReadHere === true ||
    canInChat(model, chatId, 'privateReadingSync')
    ? seen
    : storeSettings(
        seen.evolve({
          notice: t(
            'Read on this device only. In ghost mode {network} is not told, so your other devices still show it as unread.',
            { network: networkName[networkOfChat(model, chatId)] },
          ),
        }),
        { ...model.settings, toldReadHere: true },
      )
}

/** Pin, archive, mute or read, for a chat of the list: as its menu does. The
 *  row may stand for several own accounts: for each it is not so of yet. */
const changeListed = (
  $: Component.Step<Model, Message, never>,
  chatId: string,
  change: Parameters<typeof changeChat>[2],
): Component.Step<Model, Message, never> =>
  Ones.forAllOf($, chatId, (step, id) =>
    id === chatId || !isAlready(step.model, id, change)
      ? changeOne(step, id, change)
      : step,
  )

/** Whether an account's chat is already as a change makes it. */
const isAlready = (
  model: Model,
  chatId: string,
  change: Parameters<typeof changeChat>[2],
): boolean => {
  const face = ReadHere.shownFace(model, chatId)
  switch (change) {
    case 'Pin':
    case 'Unpin':
      return (face.pinned === true) === (change === 'Pin')
    case 'Archive':
    case 'Unarchive':
    case 'UnarchivePinned':
      return (face.archived === true) === (change === 'Archive')
    case 'Mute':
    case 'Unmute':
      return (face.muted === true) === (change === 'Mute')
    case 'Read':
    case 'Unread':
      return ReadHere.isUnread(face) === (change === 'Unread')
  }
}

const changeOne = (
  $: Component.Step<Model, Message, never>,
  chatId: string,
  change: Parameters<typeof changeChat>[2],
): Component.Step<Model, Message, never> => {
  switch (change) {
    case 'Pin':
    case 'Unpin':
      return changeChat($, chatId, change, face => ({
        ...face,
        pinned: change === 'Pin',
      }))
    case 'Archive':
    case 'Unarchive':
    case 'UnarchivePinned':
      return changeChat($, chatId, change, face => ({
        ...face,
        archived: change === 'Archive',
        pinned: change === 'UnarchivePinned',
      }))
    case 'Mute':
    case 'Unmute':
      return changeChat($, chatId, change, face => ({
        ...face,
        muted: change === 'Mute',
      }))
    case 'Read':
    case 'Unread':
      return change === 'Read' && isGhost($.model, chatId)
        ? readInGhost($, chatId)
        : changeChat(
            $.evolve({
              readHere: reads =>
                change === 'Read'
                  ? ReadHere.readNow($.model, chatId, 'row')
                  : ReadHere.unreadAgain(reads, chatId),
              unreadAgain: chats => [
                ...chats.filter(id => id !== chatId),
                ...(change === 'Unread' && chatId in $.model.readHere
                  ? [chatId]
                  : []),
              ],
            }),
            chatId,
            change,
            face => ({
              ...face,
              unread: change === 'Read' ? 0 : face.unread,
              markedUnread: change === 'Unread',
            }),
          )
  }
}

/** Whether a message is deleted for the others too, until the person says:
 *  as the last time there was a choice, and at first yes. */
const forAllAtFirst = (
  model: Pick<Model, 'settings'>,
  canForAll: boolean,
  canForSelf: boolean,
): boolean =>
  canForAll && (!canForSelf || (model.settings.deleteForAll ?? true))

/** Sets a chat's auto-delete timer, in seconds, on its face. */
const withAutoDelete =
  (chatId: string, seconds: number) =>
  (faces: ReadonlyArray<StoredFace>): ReadonlyArray<StoredFace> =>
    faces.map(face =>
      face.id === chatId ? { ...face, autoDelete: seconds } : face,
    )

/** Deletes or leaves one account's chat; it stays until that is done. */
const leaveChat = (
  $: Component.Step<Model, Message, never>,
  chatId: string,
  revoke: boolean,
): Component.Step<Model, Message, never> => {
  const { model } = $
  // A row's menu asks for a chat of any account.
  const accountId = accountIdOf(model, chatId)
  const kind = model.accounts
    .flatMap(account => account.chats)
    .find(chat => chat.id === chatId)?.kind
  // Delete chat leaves a group where the network has it; elsewhere a
  // network that makes groups (`groupAdmin`) leaves one so.
  const leave =
    kind === 'Group' &&
    !revoke &&
    !canInChat(model, chatId, 'deleteChat') &&
    canInChat(model, chatId, 'groupAdmin')
  return model.fixturePreview || accountId === ''
    ? removeChat($, accountId, chatId)
    : $.run(
        leave
          ? People.LeaveGroup.make({
              accountId,
              chatId,
            })
          : Commands.DeleteChat.make({
              accountId,
              chatId,
              revoke,
            }),
      )
}

/** A chat Telegram deleted or left: off the list, and closed if open. */
const removeChat = (
  $: Component.Step<Model, Message, never>,
  accountId: string,
  chatId: string,
): Component.Step<Model, Message, never> => {
  const next = $.evolve({
    accounts: accounts =>
      accounts.map(account =>
        account.id !== accountId
          ? account
          : {
              ...account,
              chats: account.chats.filter(chat => chat.id !== chatId),
            },
      ),
    faces: faces => faces.filter(face => face.id !== chatId),
    viewer: viewer =>
      Option.filter(viewer, current => current.chatId !== chatId),
  })
  // Also with its topics or one of them open.
  return Option.exists(
    $.model.maybeOpenChatId,
    open => Topics.baseChatId(open) === chatId,
  )
    ? next.evolve({
        draft: '',
        recording: Option.none(),
        maybeOpenChatId: Option.none(),
        ...leftChat,
        ...closedMenus,
      })
    : next
}

/**
 * An account Telegram logged out: it leaves the page, which shows another
 * signed-in account, or the first login when none is left.
 */
const loggedOut = (
  $: Component.Step<Model, Message, never>,
  accountId: string,
): Component.Step<Model, Message, never> => {
  const { model } = $
  const remaining = model.accounts.filter(account => account.id !== accountId)
  const { [accountId]: _connection, ...connection } = model.connection
  const { [accountId]: _folders, ...folders } = model.folders
  const { [accountId]: _trouble, ...trouble } = model.trouble
  const { [accountId]: _page, ...actionPages } = model.actionPages
  const { [accountId]: _backup, ...backups } = model.backups
  // Ghost mode was kept by the chats that go.
  const settings = Ghost.mapGhostChats(model.settings, id =>
    id.startsWith(`${accountId}:`) ? undefined : id,
  )
  const quiet =
    JSON.stringify(settings) === JSON.stringify(model.settings)
      ? $
      : storeSettings($, settings)
  const next = Outgoing.forgetAccount(
    Places.forgetShares(
      AddressBook.forgetAccountBook(quiet, accountId),
      accountId,
    ),
    accountId,
  ).evolve({
    accounts: remaining,
    connection,
    trouble,
    actionPages,
    backups,
    backupDialog: Option.filter(dialog => dialog.accountId !== accountId),
    cloneWanted: all => all.filter(id => id !== accountId),
    cloneDialog: Option.filter(dialog => dialog.accountId !== accountId),
    folders,
    faces: faces => faces.filter(face => !face.id.startsWith(`${accountId}:`)),
    readHere: reads => ReadHere.without(reads, accountId),
    requests: requests => Join.withoutRequests(requests, accountId),
    // What it played stops: its files are gone.
    audio: Option.filter(
      audio => !audio.track.chatId.startsWith(`${accountId}:`),
    ),
    accountChooser: Option.none(),
    settingsOpen: open => open && remaining.length > 0,
    accountPanel: Option.filter(panel => panel.accountId !== accountId),
  })
  if (model.selectedAccountId !== accountId && remaining.length > 0) {
    return next
  }
  const away = next.evolve({
    query: '',
    draft: '',
    folder: 'All',
    archiveOpen: false,
    recording: Option.none(),
    maybeOpenChatId: Option.none(),
    viewer: Option.none(),
    stickers: noStickers,
    ...leftChat,
    ...closedMenus,
  })
  const other = remaining[0]
  return other === undefined
    ? firstLogin(away.evolve({ selectedAccountId: '' }))
    : away.evolve({ selectedAccountId: other.id })
}

/** An opened pack plays its stickers: their TGS files and their stills. */
const packFiles = (stickers: ReadonlyArray<StickerItem>) =>
  stickers.flatMap(sticker =>
    isLottie(sticker.mime)
      ? [stickerFile(sticker), { fileId: sticker.fileId, mime: sticker.mime }]
      : [stickerFile(sticker)],
  )

/** The sticker file a panel or pack shows: a still for animated ones. */
export const stickerFile = (sticker: StickerItem): WantedFile =>
  isLottie(sticker.mime) && sticker.thumbFileId !== undefined
    ? { fileId: sticker.thumbFileId, mime: 'image/webp' }
    : { fileId: sticker.fileId, mime: sticker.mime }

/** Loads the account's sticker packs the first time the panel opens. */
const loadStickerPanel = (
  $: Component.Step<Model, Message, never>,
): Component.Step<Model, Message, never> => {
  const { model } = $
  if (
    model.fixturePreview ||
    model.selectedAccountId === '' ||
    model.stickers.status === 'Loading' ||
    model.stickers.status === 'Loaded'
  ) {
    return $
  }
  // A network without stickers of its own still sends the others'.
  if (!canHere(model, 'stickers')) {
    return $.evolve({
      stickers: {
        status: 'Loaded' as const,
        packs: [],
        recent: [],
        tab: 'recent',
      },
    })
  }
  return $.evolve({
    stickers: stickers => ({ ...stickers, status: 'Loading' as const }),
  }).run(Commands.LoadStickers.make({ accountId: model.selectedAccountId }))
}

/** A pack's tab in the panel: its stickers, loaded the first time. */
const showStickerTab = (
  $: Component.Step<Model, Message, never>,
  tab: string,
): Component.Step<Model, Message, never> => {
  const { model } = $
  if (tab === 'recent') {
    return $
  }
  const pack = model.stickers.packs.find(known => known.id === tab)
  if (pack === undefined) {
    return Shelf.showOtherTab($, tab, { loadFiles })
  }
  if (pack.stickers.length > 0) {
    return loadFiles($, model.selectedAccountId, pack.stickers.map(stickerFile))
  }
  return model.fixturePreview || model.selectedAccountId === ''
    ? $
    : $.run(
        Commands.LoadPack.make({
          accountId: model.selectedAccountId,
          setId: tab,
        }),
      )
}

/** The composer takes a message's text to edit it. */
const startEdit = (
  $: Component.Step<Model, Message, never>,
  chatId: string,
  messageId: string,
): Component.Step<Model, Message, never> => {
  const line = lineIn($.model, chatId, messageId)
  return line === undefined
    ? $
    : storeDraft($).evolve({
        messageMenu: Option.none(),
        reply: Option.none(),
        editing: Option.some({ chatId, messageId }),
        composerFocus: asked => asked + 1,
        // Its formatting as markdown, so the edit keeps it.
        draft:
          line.typed ??
          markdownOf(
            line.text,
            line.entities,
            markupOf(networkOfChat($.model, chatId), $.model.reportedFeatures),
          ),
      })
}

/** New settings: applied, and kept for the next visit. */
export const storeSettings = (
  $: Component.Step<Model, Message, never>,
  settings: Settings,
): Component.Step<Model, Message, never> =>
  $.evolve({ settings }).run(
    Commands.StoreSettings.make({ json: JSON.stringify(settings) }),
  )

/**
 * A message this client sent joins its thread's end and becomes the chat's
 * preview. `localUrl`: the picked file, shown while it uploads.
 */
const sentLine = (
  $: Component.Step<Model, Message, never>,
  id: string,
  line: ChatLine,
  localUrl: string | undefined,
): Component.Step<Model, Message, never> => {
  return toSent(addSentLine($, id, line, localUrl), id)
}

/** Sent from further up: the thread goes to it, as in Telegram's apps. */
export const toSent = (
  $: Component.Step<Model, Message, never>,
  id: string,
): Component.Step<Model, Message, never> => {
  if (!Option.contains($.model.maybeOpenChatId, id)) {
    return $
  }
  const left =
    !$.model.threadAtEnd ||
    $.model.faces.find(face => face.id === id)?.newer !== undefined
  // Having answered, nothing before the answer is unread; and the chat is
  // written as this account from now on.
  const answered = Writer.wroteAs(
    $.evolve({ unreadMark: Option.none() }),
    id,
    storeSettings,
  )
  return left ? toNewest(answered) : answered
}

const addSentLine = (
  $: Component.Step<Model, Message, never>,
  id: string,
  line: ChatLine,
  localUrl: string | undefined,
): Component.Step<Model, Message, never> => {
  // The live update already swapped this temporary id for the server's.
  if (
    line.id !== undefined &&
    $.model.replacedIds.includes(Outgoing.inChat(id, line.id))
  ) {
    return $
  }
  const local =
    line.media === undefined ||
    localUrl === undefined ||
    !Outgoing.takesPicked(
      $.model.files[fileKey($.model.selectedAccountId, line.media.fileId)],
      line.media,
    )
      ? {}
      : { [fileKey($.model.selectedAccountId, line.media.fileId)]: localUrl }
  const inGroup = $.model.accounts.some(account =>
    account.chats.some(chat => chat.id === id && chat.kind === 'Group'),
  )
  const next = $.evolve({
    files: files => ({ ...files, ...local }),
    faces: current => {
      const sent = {
        time: line.time,
        date: line.date,
        preview: line.text === '' ? mediaLabel(line) : line.text,
        label: line.text === '',
        unread: 0,
        receipt: 'sent' as const,
        by: inGroup ? 'You' : undefined,
        byId: undefined,
      }
      const index = current.findIndex(face => face.id === id)
      if (index < 0) {
        return [...current, { id, ...sent, lines: [line] }]
      }
      // The network's own row may have come first: it knows better, of a
      // newer message and of how far this one got.
      const told = (face: StoredFace) =>
        (face.date ?? 0) > (line.date ?? 0) ||
        (face.date === line.date &&
          face.preview === sent.preview &&
          (face.receipt === 'delivered' || face.receipt === 'read'))
      return current.map(face =>
        face.id !== id
          ? face
          : {
              ...face,
              ...(told(face) ? {} : sent),
              // The live update may have added it first: mark that one.
              lines:
                line.id !== undefined &&
                face.lines.some(known => known.id === line.id)
                  ? face.lines.map(known =>
                      known.id === line.id
                        ? { ...known, sending: line.sending }
                        : known,
                    )
                  : // A thread scrolled back to an older message gets it
                    // when it pages forward to the end.
                    face.newer === undefined
                    ? [...face.lines, line]
                    : face.lines,
            },
      )
    },
  })
  return loadLineAssets(next, $.model.selectedAccountId, [line])
}

/** Back to the newest messages: reload them when the thread left them. */
const toNewest = (
  $: Component.Step<Model, Message, never>,
): Component.Step<Model, Message, never> => {
  const { model } = $
  if (Option.isNone(model.maybeOpenChatId)) {
    return $
  }
  const chatId = model.maybeOpenChatId.value
  const face = model.faces.find(item => item.id === chatId)
  // The thread scrolls to its newest message (the end's target changes).
  const next = $.evolve({
    jump: Option.none(),
    endNonce: nonce => nonce + 1,
    threadAtEnd: true,
    unreadMark: Option.map(mark => ({ ...mark, opensHere: false })),
  })
  if (
    face?.newer === undefined ||
    model.fixturePreview ||
    model.selectedAccountId === ''
  ) {
    return next
  }
  return next
    .evolve({
      faces: faces =>
        faces.map(item => {
          if (item.id !== chatId) {
            return item
          }
          const { newer: _newer, oldestId: _oldest, ...rest } = item
          return {
            ...rest,
            lines: [],
            older: 'Idle' as const,
            history: 'Loading' as const,
          }
        }),
    })
    .run(LoadHistory.make({ accountId: model.selectedAccountId, chatId }))
}

// A forum topic or a post's comments opens and closes as a chat does
// (topics.ts).
const asideUpdates = AsidePanels.asideUpdates({
  openMessage,
  openFace: ($, face) => openForwardTarget($, face, undefined),
})
const threadSteps: Topics.Steps = {
  openChat: openChatStep,
  jumpTo,
  backToList,
  openPosts: ($, chatId, title) =>
    asideUpdates.OpenedPosts($, {
      _tag: 'OpenedPosts',
      chatId,
      title,
    }),
  askEmoji: askEmojiIds,
}

export const AppDef = Html.component({
  name: 'App',
  model: Model,
  message: Message,
})
export const update = AppDef.update({
  // Typing status (typing.ts), and joining chats and Telegram's links to
  // them (join.ts).
  ...activityHandlers,
  ...Join.joinHandlers({
    openChat: openForwardTarget,
    openWho: openWho(whoSteps),
    loadFiles,
  }),
  // People on the networks (people.ts).
  ...People.peopleHandlers({
    openChat: openForwardTarget,
    loadFiles,
    knewPerson: ($, chatId) =>
      Option.exists($.model.profile, open => open.chatId === chatId)
        ? StoryPlaces.askChatStories($, chatId)
        : $,
  }),
  ...whoUpdates(whoSteps),
  // Profile photos, stories and posts (stories.ts).
  ...Stories.storyUpdates({
    viewGallery,
    loadFiles,
  }),
  ...StoryPlaces.storyPlaceUpdates({ viewGallery, loadFiles, storeSettings }),
  // Putting up a story of one's own (ownStories.ts).
  ...OwnStories.ownStoryUpdates,
  // The account's own photos and a group's (ownPhotos.ts).
  ...OwnPhotos.ownPhotoUpdates({ loadFiles }),
  // The account's own bio (ownBio.ts).
  ...OwnBio.ownBioUpdates,
  // The panels of aside.ts.
  ...asideUpdates,
  // The keyboard shortcuts (shortcutActions.ts).
  ...Shortcuts.shortcutUpdates,
  ...Unseen.unseenUpdates,
  ...Reactions.reactionUpdates,
  ...Suggest.suggestUpdates,
  ...Notices.noticeUpdates,
  ...ShownChat.shownChatHandlers,
  ...Formatting.formattingUpdates,
  ...Replying.replyUpdates,
  ...Gifs.gifUpdates,
  ...VideoSizesOf.videoSizeUpdates,
  PressedChat: ($, { id }) =>
    openRow(
      $.evolve({ listScroll: ({ nonce }) => ({ id, nonce: nonce + 1 }) }),
      id,
    ),
  ...Writer.writerUpdates({ storeSettings, showWriter }),
  CheckedEditLast: ($, { chatId, messageId, canEdit }) =>
    !Option.contains($.model.maybeOpenChatId, chatId) || $.model.draft !== ''
      ? $
      : canEdit
        ? startEdit($, chatId, messageId)
        : $.evolve({ notice: t('This message cannot be edited') }),
  // Bots' buttons, keyboards and commands (bots.ts).
  ...Bots.botUpdates({
    send: (step, chatId, text, replyTo) =>
      sendText(step, chatId, text, replyTo),
  }),
  // Cards and checklists (cardsView.ts), effects (effects.ts), long posts
  // (articleView.ts).
  ...linkCardUpdates,
  ...Pins.pinUpdates({ jumpTo, showPinned }),
  ...Stars.starUpdates({
    openAt: (step, chatId, messageId) =>
      jumpTo(openChatStep(step, chatId, false), chatId, messageId),
    closeMenus: step => step.evolve(closedMenus),
  }),
  ...rosterUpdates,
  ...finderUpdates({
    jumpTo: (step, chatId, messageId) =>
      jumpTo(amongMessages(step, chatId), chatId, messageId),
    openFace: (step, face) => openForwardTarget(step, face, undefined),
    send: (step, chatId, text) => sendText(step, chatId, text, undefined),
  }),
  ...replaceUpdates({ loadAssets: loadLineAssets }),
  ...Cards.cardUpdates({ viewGallery }),
  ...Effects.effectUpdates({ loadFiles }),
  ...Articles.articleUpdates({ viewGallery, loadAssets: loadLineAssets }),
  ...Accounts.accountPanelUpdates,
  ...Proxies.proxyUpdates,
  ...ChatKeys.chatKeyUpdates,
  ...Lock.appLockUpdates,
  AnsweredLock: readsOnUnlock(Lock.appLockUpdates.AnsweredLock),
  AnsweredFingerprint: readsOnUnlock(Lock.appLockUpdates.AnsweredFingerprint),
  ...Export.exportUpdates,
  ...ShareIn.shareInUpdates(shareSteps),
  ...PhotoAppsView.photoAppUpdates({ openChat: openChatStep }),
  GotIncoming: ($, came) => {
    const shared = Option.filter(
      $.model.shared,
      ({ incoming }) => incoming.id === came.id,
    )
    const picked = Option.filter(
      $.model.pickedIn,
      ({ incoming }) => incoming.id === came.id,
    )
    return Option.isSome(shared)
      ? ShareIn.sharedCameIn($, cameIn(shared.value.incoming, came), shareSteps)
      : Option.isSome(picked)
        ? PhotoAppsView.pickedCameIn($, cameIn(picked.value.incoming, came), {
            openChat: openChatStep,
          })
        : $
  },
  ...lookUpdates({ storeSettings }),
  ...ShareTargets.shareTargetUpdates({ storeSettings }),
  ...languageUpdates({ storeSettings }),
  // What goes through the phone's carrier (carriage.ts).
  ...Carriage.carriageUpdates,
  ...Sims.simUpdates,
  ...Spam.spamUpdates,
  // What may be written in the open chat (writing.ts).
  ...WritingRules.writingUpdates({
    passOn: step => Writer.passOn(step, showWriter),
  }),
  // Groups, channels, folders and people (rooms.ts).
  ...Rooms.roomUpdates({
    openChat: openForwardTarget,
    change: changeListed,
    toldArchived,
    loadMembers: People.loadMembers,
    copy: ($, text) => $.run(Commands.CopyText.make({ text })),
    gone: ($, chatId) => {
      const accountId = accountOfChat($.model.accounts, chatId)?.id
      const left =
        Option.exists(
          $.model.maybeOpenChatId,
          open => Topics.baseChatId(open) === chatId,
        ) || Option.exists($.model.profile, ({ chatId: id }) => id === chatId)
      const closed = left
        ? $.evolve({
            maybeOpenChatId: Option.some(chatId),
            profile: Option.none(),
            who: noWho,
          })
        : $
      return accountId === undefined
        ? closed
        : removeChat(closed, accountId, chatId)
    },
  }),
  // The composer's attach menu (attachMenu.ts).
  ...Attach.attachUpdates,
  // The camera, and the files about to be sent (cameraView.ts,
  // sendPreviewView.ts).
  ...Camera.cameraUpdates(previewFiles),
  ...SendPreview.sendPreviewUpdates(sendFiles),
  ...mediaEditorUpdates,
  // The music library (libraryUpdates.ts).
  ...Library.libraryUpdates({
    openChat: openChatStep,
    preview: previewFiles,
    play: startTrack,
    lineOf,
  }),
  // Polls (pollView.ts), the Send button's menu and scheduled messages
  // (schedule.ts).
  ...Polls.pollUpdates,
  ...Polls.pollMoreUpdates({ viewGallery }),
  // Locations (placesView.ts) and contacts (contactsView.ts).
  ...Places.placesUpdates({
    sentLine: (step, chatId, line) => sentLine(step, chatId, line, undefined),
  }),
  ...Contacts.contactUpdates({ openChat: openForwardTarget }),
  // Links' play and download buttons (linkMediaUpdates.ts).
  ...LinkMedia.linkMediaUpdates({
    replaceLine: (step, chatId, line) =>
      loadLineAssets(
        step.evolve({ faces: faces => replaceLine(faces, chatId, line) }),
        step.model.selectedAccountId,
        [line],
      ),
    view: viewMedia,
    play: playLine,
  }),
  // Files sent as plain files that play (playFiles.ts).
  ...PlayFiles.playFilesUpdates({
    view: viewMedia,
    play: playLine,
    lineOf,
    fetch: fetchFile,
    load: (step, fileId, mime) =>
      loadFiles(step, step.model.selectedAccountId, [{ fileId, mime }]),
  }),
  // Voice messages as text (speechUpdates.ts).
  ...Speech.speechUpdates,
  ...Scheduling.scheduleUpdates,
  ...Later.laterUpdates,
  // Contacts and people joined across networks (addressBookView.ts).
  ...knownUpdates,
  ...ContactShared.sharedUpdates({
    loadAssets: loadLineAssets,
    viewGallery,
  }),
  ...AddressBook.addressBookUpdates({
    openFace: openForwardTarget,
    readOpen: $ =>
      Option.match($.model.maybeOpenChatId, {
        onNone: () => $,
        onSome: id =>
          markOpenRead(
            $,
            id,
            $.model.faces.find(face => face.id === id)?.lines ?? [],
          ),
      }),
  }),
  // Forum topics and channel posts' comments (topics.ts).
  ...Topics.topicUpdates(threadSteps),
  ReadTopic: ($, { chatId, topicId }) => readListedTopic($, chatId, topicId),
  // Details, "Messages from" and Deleted messages (details.ts,
  // senderSearch.ts, deleted.ts). These modules do not load main.ts.
  ...Details.detailsUpdates,
  ...SenderSearch.senderSearchUpdates,
  ...Deleted.deletedUpdates,
  // A new session for native notifications (cloneLogin.ts).
  ...Clone.cloneUpdates,
  // Messenger's earlier encrypted messages, from their backup (backup.ts).
  ...Backup.backupUpdates({
    loadOlder: ($, accountId, chatId) => {
      const face = $.model.faces.find(item => item.id === chatId)
      return face?.oldestId === undefined || face.lines.length === 0
        ? historyLoading($, chatId).run(LoadHistory.make({ accountId, chatId }))
        : $.evolve({
            faces: faces =>
              faces.map(item =>
                item.id === chatId
                  ? { ...item, older: 'Loading' as const }
                  : item,
              ),
          }).run(LoadHistory.make({ accountId, chatId, before: face.oldestId }))
    },
  }),
  // The number of a login (phoneForm.ts).
  ...PhoneForm.phoneUpdates,
  ClickedPhoneForm: $ => {
    const { model } = $
    if (model.status === 'Busy') {
      return $
    }
    // From the QR code, or back from the code or the password to put the
    // number right: the login under way is given up, and the number stays in
    // its field.
    const { login } = model
    const begun =
      login._tag === 'Qr' || login._tag === 'Code' || login._tag === 'Password'
        ? login.id
        : undefined
    const next = $.evolve({
      authEntry: 'Phone',
      passkeyNote: false,
      error: '',
      answer: Redacted.make(''),
      login: begun === undefined ? login : Login.Editing(),
    })
    return begun === undefined || model.fixturePreview
      ? next
      : next.run(Disconnect.make({ id: begun }))
  },
  ClickedPasskey: $ => $.evolve({ passkeyNote: true }),
  ClickedTheme: $ => {
    const theme = $.model.theme === 'Day' ? 'Night' : 'Day'
    try {
      localStorage.setItem(
        'crm-chat.theme',
        theme === 'Night' ? 'Dark' : 'Light',
      )
    } catch {
      // The toggle still applies to this view when storage is blocked.
    }
    const settings = byHand($.model.settings)
    const next = $.evolve({ theme })
    return settings === $.model.settings ? next : storeSettings(next, settings)
  },
  // The open chat stays open: a folder only changes the list beside it.
  ClickedFolder: ($, { folder }) => $.evolve({ folder }),
  UpdatedAnswer: ($, { value }) => $.evolve({ answer: value }),
  UpdatedQuery: ($, { value }) =>
    $.evolve({
      query: value,
      ...(value.trim() === ''
        ? {
            search: {
              query: '',
              status: 'Idle' as const,
              waiting: [],
              failed: [],
              chats: [],
              messages: [],
            },
          }
        : {}),
    }),
  UpdatedDraft: ($, { value, nonce, taken, caret }) => {
    const heard = heardDraft($.model, value, taken)
    return Bots.typedCommand(
      Suggest.suggest(
        $.evolve({
          ...heard.changes,
          draftHeard: before => nonce ?? before,
          // A caret in the text with what was sent is none in this one.
          caret: Option.fromUndefinedOr(heard.cut ? undefined : caret),
        }),
      ),
    )
  },
  ClickedPhoneLogin: $ => startLogin($, false),
  ClickedQrLogin: $ =>
    startLogin(
      $.evolve({
        authEntry: 'Qr',
        passkeyNote: false,
      }),
      true,
    ),
  SubmittedAnswer: $ => {
    const { model } = $
    if (
      model.fixturePreview ||
      model.status === 'Busy' ||
      !asksAnswer(model.login)
    ) {
      return $
    }
    if (Redacted.value(model.answer).trim() === '') {
      return $.evolve({
        error: t(nothingTyped[model.login._tag]),
      })
    }
    return $.evolve({
      status: 'Busy',
      error: '',
      answer: Redacted.make(''),
    }).run(
      SubmitAnswer.make({
        id: model.login.id,
        answer: model.answer,
        step: model.login._tag,
      }),
    )
  },
  // Add account (and Back from a login, Telegram's too): which network.
  ClickedAddAccount: $ => {
    const { model } = $
    if (model.status === 'Busy') {
      return $
    }
    const next = $.evolve({
      login: Login.Choosing(),
      answer: Redacted.make(''),
      countryOpen: false,
      error: '',
      settingsOpen: false,
      accountPanel: Option.none(),
      ...closedMenus,
    })
    // A login given up: the account it began goes.
    const begun = loginId(model.login)
    return begun === undefined || model.fixturePreview
      ? next
      : next.run(Disconnect.make({ id: begun }))
  },
  // Telegram's login as before; another network's view (networkLogin.ts).
  // In the network's view, Try again or the other way in (Discord's QR code
  // or login window) begins a new account; the one under way goes.
  ClickedNetwork: ($, chosen) => chooseNetwork($, chosen),
  UpdatedLoginKey: ($, { place, value }) => {
    const { login } = $.model
    if (login._tag !== 'Network') {
      return $
    }
    if (isPasting(login)) {
      return $.evolve({
        login: Login.Network({ ...login, keys: [value] }),
        error: '',
      })
    }
    if (!takesKeys(login.network)) {
      return $
    }
    const keys = Array.makeBy(LOGIN_KEYS, index =>
      index === place ? value : (login.keys?.[index] ?? Redacted.make('')),
    )
    return $.evolve({ login: Login.Network({ ...login, keys }), error: '' })
  },
  SubmittedLoginKeys: $ => {
    const { model } = $
    const { login } = model
    if (
      model.fixturePreview ||
      model.status === 'Busy' ||
      login._tag !== 'Network' ||
      !canLogIn(model, login.network) ||
      !(givesKeys(login) || hasPaste(login))
    ) {
      return $
    }
    const { network, keys, again } = login
    // What was pasted leaves the Model here; Slack's keys stay, to be put
    // right.
    const pasted = isPasting(login)
    const { keys: _pasted, ...rest } = login
    return $.evolve({
      status: 'Busy',
      error: '',
      login: pasted ? Login.Network(rest) : login,
    }).run(
      BeginNetworkLogin.make({
        network,
        ...(pasted ? { method: 'Keys' as const } : {}),
        ...(keys === undefined ? {} : { keys }),
        ...(again === undefined ? {} : { again }),
      }),
    )
  },
  ClickedCancel: $ => {
    const { model } = $
    if (model.status === 'Busy') {
      return $
    }
    const next = $.evolve({
      // With no account, back to the first screen.
      login: Array.isReadonlyArrayNonEmpty(model.accounts)
        ? Login.Closed()
        : choosesNetwork(model)
          ? Login.Choosing()
          : Login.Editing(),
      answer: Redacted.make(''),
      error: '',
      ...closedMenus,
    })
    const begun = loginId(model.login)
    return begun === undefined || model.fixturePreview
      ? next
      : next.run(Disconnect.make({ id: begun }))
  },
  NotifiedChat: $ => $.run(Commands.TakeNotifiedChat.make()),
  ClickedRefresh: $ => {
    const { model } = $
    return model.fixturePreview ||
      model.status === 'Busy' ||
      model.accounts.length === 0
      ? $
      : $.evolve({
          status: 'Busy',
          error: '',
        }).run(
          ...model.accounts.map(account => Refresh.make({ id: account.id })),
        )
  },
  ClickedChat: ($, { id }) => openRow($, id),
  ClickedSavedMessages: $ =>
    forAccount(
      $.evolve(closedMenus),
      { _tag: 'SavedMessages' },
      accountsWith($.model, 'savedMessages'),
      openSaved,
    ),
  ClickedAccounts: $ => openSettings($, 'Home'),
  ClickedSettingsTab: ($, { tab }) => {
    const next = Reactions.askQuickReaction(
      $.evolve({
        ...closedMenus,
        settingsOpen: true,
        settingsTab: tab,
        accountPanel: Option.none(),
        shortcutCapture: Option.none(),
      }),
    )
    switch (tab) {
      case 'Transcription':
        return Speech.openedTab(next)
      case 'Data':
        return next.run(LoadCrashReport.make(), LoadPictureReport.make())
      default:
        return next
    }
  },
  LoadedCrashReport: ($, { report }) => $.evolve({ crashReport: report }),
  ClickedCopyCrashReport: $ =>
    $.run(Commands.CopyText.make({ text: $.model.crashReport })),
  LoadedPictureReport: ($, { report }) => $.evolve({ pictureReport: report }),
  ClickedCopyPictureReport: $ =>
    $.run(Commands.CopyText.make({ text: $.model.pictureReport.text })),
  UpdatedSettingsQuery: ($, { value }) => $.evolve({ settingsQuery: value }),
  ClosedAccountChooser: $ => $.evolve({ accountChooser: Option.none() }),
  ChoseAccount: ($, { accountId }) => {
    const chooser = Option.getOrUndefined($.model.accountChooser)
    if (chooser === undefined || !chooser.accountIds.includes(accountId)) {
      return $
    }
    const closed = $.evolve({ accountChooser: Option.none() })
    switch (chooser.what._tag) {
      case 'SavedMessages':
        return openSaved(closed, accountId)
      case 'Starred':
        return Stars.openStarred(closed, accountId)
      case 'Link':
        return Join.openLink(closed, accountId, chooser.what.url)
    }
  },
  ClickedAccountLogin: ($, { accountId }) => {
    const { model } = $
    const account = model.accounts.find(known => known.id === accountId)
    return account === undefined || model.status === 'Busy'
      ? $
      : chooseNetwork(
          $.evolve({
            login: Login.Choosing(),
            settingsOpen: false,
            accountPanel: Option.none(),
          }),
          { network: account.network, again: account.id },
        )
  },
  // Not in the chat list until something is saved: add it at the top.
  GotSavedMessages: ($, { accountId, chat }) =>
    $.model.accounts.some(account => account.id === accountId)
      ? openChatStep(listSaved($, accountId, chat), chat.id)
      : $,
  ListedSavedMessages: ($, { accountId, chat }) =>
    accountId === $.model.selectedAccountId ? listSaved($, accountId, chat) : $,
  // From a topic to its forum's topics, from comments to their post.
  ClickedBack: $ => Topics.back($, threadSteps),
  ClickedMenu: $ =>
    $.evolve({
      menuOpen: open => !open,
      headerMenuOpen: false,
      autoDeleteOpen: false,
    }),
  ClickedHeaderMenu: $ =>
    $.evolve({
      headerMenuOpen: open => !open,
      autoDeleteOpen: false,
      ghostMenuOpen: false,
      muteMenuOpen: false,
      menuOpen: false,
    }),
  // The search's field takes the focus as it opens.
  ClickedHeaderSearch: $ => {
    const next = $.evolve({
      headerTool: tool => (tool === 'Search' ? 'Closed' : 'Search'),
      headerMenuOpen: false,
      autoDeleteOpen: false,
      chatSearch: leftChat.chatSearch,
    })
    return $.model.headerTool === 'Search'
      ? next
      : next.run(
          HtmlCommand.focus(Overlays.ChatSearchField, () =>
            Message.CompletedQuietly(),
          ),
        )
  },
  ClickedEmoji: $ =>
    Packs.askEmojiPacks(
      $.evolve({
        composerTool: tool => (tool === 'Closed' ? 'Emoji' : 'Closed'),
      }),
    ),
  // The microphone starts recording; the recorder lives on the recording bar.
  ClickedRecordVoice: $ => startRecording($, 'Voice', false),
  // Removing the bar discards the recording.
  ClickedCancelRecording: $ => $.evolve({ recording: Option.none() }),
  // A tap on the record button: voice or video, as in Telegram (a browser
  // that cannot record round videos stays on voice and says so). While a
  // locked recording goes on, the button is Send.
  TappedRecordButton: $ =>
    Option.match($.model.recording, {
      onSome: recording =>
        recording.held
          ? $
          : $.evolve({ recording: Option.some({ ...recording, send: true }) }),
      onNone: () =>
        $.model.recordMode === 'Video'
          ? $.evolve({ recordMode: 'Voice' })
          : canRecordVideoNotes() && canHere($.model, 'roundVideo')
            ? $.evolve({ recordMode: 'Video' })
            : $.evolve({ notice: t('Video messages cannot be recorded here') }),
    }),
  // Held: it records what the button shows, until let go.
  HeldRecord: $ => startRecording($, $.model.recordMode, true),
  LockedRecording: $ =>
    Option.match($.model.recording, {
      onNone: () => $,
      onSome: recording =>
        $.evolve({
          recording: Option.some({
            ...recording,
            held: false,
            cancelling: false,
          }),
        }),
    }),
  DraggedRecording: ($, { cancelling }) =>
    Option.match($.model.recording, {
      onNone: () => $,
      onSome: recording =>
        recording.held
          ? $.evolve({ recording: Option.some({ ...recording, cancelling }) })
          : $,
    }),
  // Let go: it sends, or is cancelled when let go far to the left. On a
  // locked recording the button is Send: a press of any length sends (one
  // dragged away does nothing; its Cancel cancels).
  ReleasedRecording: ($, { cancel }) =>
    Option.match($.model.recording, {
      onNone: () => $,
      onSome: recording =>
        cancel
          ? recording.held
            ? $.evolve({ recording: Option.none() })
            : $
          : $.evolve({
              recording: Option.some({
                ...recording,
                held: false,
                cancelling: false,
                send: true,
              }),
            }),
    }),
  // Enter or Space on the button: a hands-free recording, or Send.
  PressedRecordKey: $ =>
    Option.isSome($.model.recording)
      ? Option.match($.model.recording, {
          onNone: () => $,
          onSome: recording =>
            $.evolve({ recording: Option.some({ ...recording, send: true }) }),
        })
      : startRecording($, $.model.recordMode, false),
  // The other camera, as Telegram's flip: while a round video records.
  ClickedFlipCamera: $ =>
    Option.match($.model.recording, {
      onNone: () => $,
      onSome: recording =>
        recording.kind === 'Video'
          ? $.evolve({
              recording: Option.some({ ...recording, front: !recording.front }),
            })
          : $,
    }),
  FoundCameras: ($, { count }) =>
    Option.match($.model.recording, {
      onNone: () => $,
      onSome: recording =>
        $.evolve({ recording: Option.some({ ...recording, cameras: count }) }),
    }),
  // Where the camera faces once flipped (the old one, if the other failed).
  FacedCamera: ($, { front }) =>
    Option.match($.model.recording, {
      onNone: () => $,
      onSome: recording =>
        $.evolve({ recording: Option.some({ ...recording, front }) }),
    }),
  VideoTicked: ($, { elapsed }) =>
    Option.match($.model.recording, {
      onNone: () => $,
      onSome: recording =>
        $.evolve({ recording: Option.some({ ...recording, elapsed }) }),
    }),
  RecordedVideo: ($, { file, duration, side, still }) => {
    const { model } = $
    const next = $.evolve({ recording: Option.none() })
    // A tap rather than a message: too short to send.
    if (
      duration < MIN_VOICE_SECONDS ||
      Option.isNone(model.maybeOpenChatId) ||
      model.selectedAccountId === ''
    ) {
      return next
    }
    const answered = Replying.replyArgs(model, model.maybeOpenChatId.value)
    return toSent(
      Outgoing.sendFile(next.evolve({ reply: Option.none() }), {
        accountId: model.selectedAccountId,
        chatId: model.maybeOpenChatId.value,
        kind: 'videoNote',
        file,
        caption: '',
        duration,
        side,
        ...(still === undefined ? {} : { still }),
        ...answered,
      }),
      model.maybeOpenChatId.value,
    )
  },
  ClickedSendRecording: $ =>
    Option.match($.model.recording, {
      onNone: () => $,
      onSome: recording =>
        $.evolve({ recording: Option.some({ ...recording, send: true }) }),
    }),
  RecordingTicked: ($, { elapsed, level }) =>
    Option.match($.model.recording, {
      onNone: () => $,
      onSome: recording =>
        $.evolve({
          recording: Option.some({
            ...recording,
            elapsed,
            levels: [...recording.levels, level].slice(-RECORDING_BARS),
          }),
        }),
    }),
  RecordedVoice: ($, { file, duration, waveform }) => {
    const { model } = $
    const next = $.evolve({ recording: Option.none() })
    // A tap rather than a message: too short to send.
    if (
      duration < MIN_VOICE_SECONDS ||
      Option.isNone(model.maybeOpenChatId) ||
      model.selectedAccountId === ''
    ) {
      return next
    }
    const answered = Replying.replyArgs(model, model.maybeOpenChatId.value)
    return toSent(
      Outgoing.sendFile(next.evolve({ reply: Option.none() }), {
        accountId: model.selectedAccountId,
        chatId: model.maybeOpenChatId.value,
        kind: 'voice',
        file,
        caption: '',
        duration,
        ...(waveform === undefined ? {} : { waveform }),
        ...answered,
      }),
      model.maybeOpenChatId.value,
    )
  },
  RecordingFailed: ($, { error }) =>
    $.evolve({ recording: Option.none(), error }),
  ClickedSend: $ => sendDraft($),
  // Enter in the composer: its text as it is then, which the field
  // reports with it so a keystroke just before is never lost.
  SubmittedDraft: ($, { value, taken }) => {
    const heard = heardDraft($.model, value, taken)
    const next = $.evolve(heard.changes)
    return heard.sends ? sendDraft(next) : next
  },
  PausedTyping: $ => storeDraft($),
  CompletedSaveDraft: $ => $,
  // The sent message joins the thread's end and becomes the chat's preview.
  // A scheduled one goes to the chat's scheduled messages instead.
  // It takes the place of the page's own, which showed at once: the thread
  // went to that one already.
  SentMessage: ($, { id, line, localUrl, sending }) => {
    const { step, lines, own } = Outgoing.answered(
      $,
      sending,
      [line],
      tookNewId,
    )
    const shown = lines[0] ?? line
    return line.scheduled !== undefined
      ? Scheduling.sentScheduled(step, id, line)
      : ShownChat.wrote(
          own
            ? addSentLine(step, id, shown, localUrl)
            : sentLine(step, id, shown, localUrl),
          id,
          shown,
        )
  },
  ...Outgoing.outgoingHandlers(),
  // Scheduled messages and polls first (schedule.ts, pollView.ts); a
  // scheduled message never reaches the thread.
  // A forum topic or a post's comments open here take their events too;
  // then topic lists and comment counts follow (topics.ts).
  ReceivedLive: ($, { accountId, events }) =>
    Later.afterArrivals(
      Topics.afterLive(
        Topics.routeLive($.model, events).reduce<
          Component.Step<Model, Message, never>
        >((step, event) => {
          const known = Polls.applyPollLive(
            Scheduling.applyScheduleLive(
              Places.applyPlacesLive(step, accountId, event),
              event,
            ),
            event,
          )
          if (Scheduling.onlyScheduled(event)) {
            return known
          }
          const next = applyLive(
            ownCameIn(known, accountId, event),
            accountId,
            event,
          )
          if (event._tag === 'NewLine') {
            return Notices.arrived(
              ShownChat.wrote(next, event.chatId, event.line),
              accountId,
              event.chatId,
              event.line,
            )
          }
          if (event._tag !== 'Preview') {
            return next
          }
          const { face } = event
          // The open chat's news came to another own account in it, too.
          const open = Option.getOrUndefined(next.model.maybeOpenChatId)
          const read =
            open !== undefined && Ones.isSameChat(next.model, open, face.id)
              ? readOthers(next, open)
              : next
          return face.unread === 0 &&
            step.model.faces.some(
              known => known.id === face.id && known.unread > 0,
            )
            ? Notices.seen(read, face.id)
            : read
        }, $),
        accountId,
        events,
      ),
      events,
    ),
  ShownAvatar: ($, { accountId, fileId }) =>
    loadFiles($, accountId, [{ fileId, mime: 'image/jpeg' }]),
  LoadedFile: ($, { key, url }) => {
    // One sent from here may show the picked file already: it stays.
    const next = $.evolve({
      files: files =>
        Outgoing.hasAddress(files[key]) ? files : { ...files, [key]: url },
    })
    // A Save that waited for the download.
    const waiting = $.model.pendingSave.filter(
      save => fileKey($.model.selectedAccountId, save.fileId) === key,
    )
    return waiting.length === 0
      ? next
      : next
          .evolve({
            pendingSave: saves =>
              saves.filter(
                save => fileKey($.model.selectedAccountId, save.fileId) !== key,
              ),
          })
          .run(...waiting.map(save => SaveFile.make({ url, name: save.name })))
  },
  ...Pictures.pictureUpdates,
  ClickedLoadAgain: ($, { accountId, fileId, mime }) =>
    retryFiles($, accountId, [{ fileId, mime }]),
  FailedFile: ($, failed) => {
    const { key } = failed
    const picture = Pictures.failedPicture($, failed)
    if (picture?.again === true) {
      return picture.step
    }
    const next = (picture?.step ?? $).evolve({
      files: files => ({ ...files, [key]: 'failed' }),
      playFiles: state => ({
        ...state,
        looking: state.looking.filter(known => known !== key),
      }),
    })
    // A Save that waited for the download has nothing to save.
    const others = $.model.pendingSave.filter(
      save => fileKey($.model.selectedAccountId, save.fileId) !== key,
    )
    return others.length === $.model.pendingSave.length
      ? next
      : next.evolve({
          pendingSave: others,
          error: t('Could not download the file.'),
        })
  },
  // A tap loads the full file: a video, a voice note, a document. A failed
  // download is tried again.
  ClickedMedia: ($, { fileId, mime }) => fetchFile($, fileId, mime),
  // Telegram replaces a resent message with a new one (a NewLine) and
  // deletes the failed one; until then it shows as sending.
  ClickedRetrySend: ($, { chatId, messageId }) =>
    $.model.selectedAccountId === ''
      ? $
      : (Outgoing.sendAgain($, messageId) ??
        $.evolve({
          faces: faces =>
            mapLines(faces, chatId, lines =>
              lines.map(line => {
                if (line.id !== messageId) {
                  return line
                }
                const { failed: _failed, ...rest } = line
                return { ...rest, sending: true }
              }),
            ),
        }).run(
          ResendMessage.make({
            accountId: $.model.selectedAccountId,
            chatId,
            messageId,
          }),
        )),
  FailedRetrySend: ($, { chatId, messageId, error }) =>
    $.evolve({
      error,
      faces: faces =>
        mapLines(faces, chatId, lines =>
          lines.map(line =>
            line.id === messageId
              ? {
                  ...Struct.omit(line, ['sending']),
                  failed: { error, retry: true },
                }
              : line,
          ),
        ),
    }),
  ClickedDeleteFailed: ($, { chatId, messageId }) =>
    $.model.selectedAccountId === ''
      ? $
      : (Outgoing.remove($, messageId) ??
        $.evolve({
          faces: faces =>
            mapLines(faces, chatId, lines =>
              lines.filter(line => line.id !== messageId),
            ),
        }).run(
          Commands.DeleteChosen.make({
            accountId: $.model.selectedAccountId,
            chatId,
            messageIds: [messageId],
            revoke: true,
            before: linesIn($.model, chatId, [messageId]),
          }),
        )),
  ClickedOpenSecret: ($, { chatId, messageId }) => {
    const { model } = $
    // Opening tells Telegram (its timer starts, the sender sees it opened);
    // ghost mode tells it nothing. The media shows here either way.
    if (isGhost(model, chatId)) {
      return $.evolve({
        notice: t(
          'Ghost mode is on: turn it off here to open this in Telegram',
        ),
      })
    }
    return model.fixturePreview || model.selectedAccountId === ''
      ? $
      : $.run(
          OpenSecret.make({
            accountId: model.selectedAccountId,
            chatId,
            messageId,
          }),
        )
  },
  // Play or pause; another track replaces the one playing, as in Telegram.
  // One thing plays at a time: audio stops a round video.
  ClickedPlayAudio: ($, { track }) => {
    const current = Option.getOrUndefined($.model.audio)
    const paused = $.evolve({ roundVideo: Option.none() })
    if (current !== undefined && sameTrack(current.track, track)) {
      return paused.evolve({
        audio: Option.some({ ...current, playing: !current.playing }),
      })
    }
    return startTrack(paused, track, 0)
  },
  ClickedSeekAudio: ($, { track, fraction }) => {
    const current = Option.getOrUndefined($.model.audio)
    const paused = $.evolve({ roundVideo: Option.none() })
    return current === undefined || !sameTrack(current.track, track)
      ? startTrack(paused, track, fraction)
      : paused.evolve({ audio: Option.some(seekPlayer(current, fraction)) })
  },
  ReportedAudio: ($, { chatId, messageId, time, duration, playing, ended }) =>
    Option.match($.model.audio, {
      onNone: () => $,
      onSome: current => {
        // The ended track reports `timeupdate`, `pause` and `ended` at once;
        // only the first moves on, or one ending would skip several tracks
        // (and tell Telegram they were heard).
        if (
          current.track.chatId !== chatId ||
          current.track.messageId !== messageId
        ) {
          return $
        }
        // A voice message plays on into the next, audio into the next
        // audio file, as in Telegram; the library's by its queue.
        const next = !ended
          ? undefined
          : Library.isSong(current.track) && $.model.library.repeat === 'one'
            ? current.track
            : adjacentTrack($.model, current.track, 1)
        if (next !== undefined && sameTrack(next, current.track)) {
          // The one song again: its player is there already.
          return $.evolve({ audio: Option.some(seekPlayer(current, 0)) })
        }
        return next !== undefined
          ? startTrack($, next, 0)
          : $.evolve({
              audio: Option.some(
                reported(current, time, duration, playing, ended),
              ),
            })
      },
    }),
  ClickedPlayerToggle: $ =>
    Option.match($.model.audio, {
      onSome: current =>
        $.evolve({
          audio: Option.some({ ...current, playing: !current.playing }),
        }),
      onNone: () =>
        Option.match($.model.roundVideo, {
          onNone: () => $,
          onSome: current =>
            $.evolve({
              roundVideo: Option.some({
                ...current,
                playing: !current.playing,
              }),
            }),
        }),
    }),
  ClickedPlayerClose: $ =>
    PlayFiles.leaveMaking(
      $.evolve({ audio: Option.none(), roundVideo: Option.none() }),
    ),
  ClickedPlayerRate: $ => {
    const at = PLAYBACK_RATES.findIndex(rate => rate === $.model.playbackRate)
    return $.evolve({
      playbackRate: PLAYBACK_RATES[(at + 1) % PLAYBACK_RATES.length] ?? 1,
    })
  },
  ClickedPlayerStep: ($, { step }) => stepPlayer($, step),
  // The notification's, the lock screen's or a headset's buttons.
  PressedSystemMedia: ($, { action, to }) => {
    const current = Option.getOrUndefined($.model.audio)
    if (current === undefined) {
      return $
    }
    switch (action) {
      case 'play':
      case 'pause':
        return $.evolve({
          audio: Option.some({ ...current, playing: action === 'play' }),
        })
      case 'previous':
        return stepPlayer($, -1)
      case 'next':
        return stepPlayer($, 1)
      case 'stop':
        return $.evolve({ audio: Option.none() })
      case 'seek': {
        const length = current.duration || current.track.duration
        return length > 0 && to !== undefined
          ? $.evolve({
              audio: Option.some({
                ...seekPlayer(current, Math.min(1, Math.max(0, to / length))),
                playing: current.playing,
              }),
            })
          : $
      }
    }
  },
  ClickedPlayerTitle: $ =>
    Option.match(currentPlayer($.model), {
      onNone: () => $,
      onSome: ({ track }) =>
        Library.isSong(track)
          ? Library.openLibrary($)
          : jumpTo(
              Option.contains($.model.maybeOpenChatId, track.chatId)
                ? $
                : openChatStep($.evolve({ query: '' }), track.chatId, false),
              track.chatId,
              track.messageId,
            ),
    }),
  ClickedViewMedia: ($, { chatId, messageId }) =>
    viewMedia($.evolve(closedMenus), chatId, messageId),
  ClosedViewer: $ => PlayFiles.leaveMaking($.evolve({ viewer: Option.none() })),
  SteppedViewer: ($, { step }) => {
    const { model } = $
    if (Option.isNone(model.viewer)) {
      return $
    }
    const { chatId, messageId, profile, gallery } = model.viewer.value
    const items = viewerItems(model, chatId, profile === true, gallery === true)
    const next = items[items.findIndex(line => line.id === messageId) + step]
    return next?.id === undefined
      ? $
      : viewMedia(
          PlayFiles.leaveMaking($),
          chatId,
          next.id,
          profile === true,
          gallery === true,
        )
  },
  ClickedProfileTab: ($, { tab }) =>
    Option.match($.model.profile, {
      onNone: () => $,
      onSome: profile =>
        loadProfileTab($, { ...withoutNext(profile), tab, items: [] }),
    }),
  ClickedSavedTopic: ($, { topic }) =>
    Option.match($.model.profile, {
      onNone: () => $,
      onSome: profile => {
        const base = {
          ...Struct.omit(withoutNext(profile), ['topic']),
          counts: {},
          items: [],
        }
        const next =
          topic === undefined
            ? { ...base, tab: 'chats' as const }
            : { ...base, topic, tab: 'messages' as const }
        return countShared(loadProfileTab($, next), next)
      },
    }),
  ClickedMoreShared: $ =>
    Option.match($.model.profile, {
      onNone: () => $,
      onSome: profile =>
        profile.next === undefined || profile.status === 'Loading'
          ? $
          : $.evolve({
              profile: Option.some({ ...profile, status: 'Loading' as const }),
            }).run(
              Commands.LoadSharedMedia.make({
                accountId: accountIdOf($.model, profile.chatId),
                chatId: profile.chatId,
                tab: profile.tab,
                from: profile.next,
                ...(profile.topic === undefined
                  ? {}
                  : { topic: profile.topic }),
              }),
            ),
    }),
  ClickedProfileMedia: ($, { messageId }) =>
    Option.match($.model.profile, {
      onNone: () => $,
      onSome: profile => viewMedia($, profile.chatId, messageId, true),
    }),
  ToggledProfileBio: $ =>
    $.evolve({
      profile: profile =>
        Option.map(profile, current => ({
          ...current,
          wholeBio: current.wholeBio !== true,
        })),
      who: who => ({
        ...who,
        page: Option.map(who.page, page => ({
          ...page,
          wholeBio: !page.wholeBio,
        })),
      }),
    }),
  LoadedChatProfile: ($, { chatId, info }) =>
    $.evolve({
      chatInfos: known => ({ ...known, [chatId]: info }),
      profile: profile =>
        Option.map(profile, current =>
          current.chatId === chatId ? { ...current, info } : current,
        ),
    }),
  LoadedSharedCounts: ($, { chatId, topic, counts }) =>
    $.evolve({
      profile: profile =>
        Option.map(profile, current =>
          current.chatId === chatId && current.topic === topic
            ? { ...current, counts }
            : current,
        ),
    }),
  LoadedSavedTopics: ($, { topics }) => {
    const next = $.evolve({
      profile: profile =>
        Option.map(profile, current => ({
          ...current,
          topics,
          ...(current.tab === 'chats' ? { status: 'Loaded' as const } : {}),
        })),
    })
    return loadFiles(
      next,
      $.model.selectedAccountId,
      topics.flatMap(topic =>
        topic.photo === undefined
          ? []
          : [{ fileId: topic.photo, mime: 'image/jpeg' }],
      ),
    )
  },
  LoadedSharedMedia: ($, { chatId, tab, topic, lines: page, next, more }) => {
    const current = Option.getOrUndefined($.model.profile)
    if (
      current === undefined ||
      current.chatId !== chatId ||
      current.tab !== tab ||
      current.topic !== topic
    ) {
      return $
    }
    // Downloaded link media shows as the tab's own items (linkMedia.ts).
    const lines = sharedItems(tab, page)
    const items = more ? [...current.items, ...lines] : lines
    const accountId = accountIdOf($.model, chatId)
    // A GIF plays in its bubble, so its still is not asked for there; the
    // grid shows stills.
    return loadFiles(
      loadLineAssets(
        $.evolve({
          profile: Option.some({
            ...withoutNext(current),
            items,
            status: 'Loaded' as const,
            ...(next === undefined ? {} : { next }),
          }),
        }),
        accountId,
        lines,
      ),
      accountId,
      lines.map(({ media }) =>
        media?.kind === 'animation' && media.thumbFileId !== undefined
          ? { fileId: media.thumbFileId, mime: 'image/jpeg' }
          : undefined,
      ),
    )
  },
  FailedSharedMedia: ($, { chatId, tab }) =>
    $.evolve({
      profile: profile =>
        Option.map(profile, current =>
          current.chatId === chatId && current.tab === tab
            ? { ...current, status: 'Failed' as const }
            : current,
        ),
    }),
  // One thing plays at a time: a round video stops the audio player.
  TappedRoundVideo: ($, { track }) => {
    const current = Option.getOrUndefined($.model.roundVideo)
    const paused = $.evolve({ audio: Option.none() })
    if (current !== undefined && sameTrack(current.track, track)) {
      return paused.evolve({
        roundVideo: Option.some({ ...current, playing: !current.playing }),
      })
    }
    return retryFiles(
      reportPlayed(
        paused.evolve({ roundVideo: Option.some(newPlayer(track, 0)) }),
        track,
      ),
      $.model.selectedAccountId,
      [{ fileId: track.fileId, mime: track.mime }],
    )
  },
  SeekedRoundVideo: ($, { track, fraction }) =>
    Option.match($.model.roundVideo, {
      onNone: () => $,
      onSome: current =>
        sameTrack(current.track, track)
          ? pauseAudio($).evolve({
              roundVideo: Option.some(seekPlayer(current, fraction)),
            })
          : $,
    }),
  ReportedRoundVideo: ($, { track, time, duration, playing, ended }) =>
    Option.match($.model.roundVideo, {
      onNone: () => $,
      onSome: current =>
        sameTrack(current.track, track)
          ? $.evolve({
              roundVideo: Option.some(
                reported(current, time, duration, playing, ended),
              ),
            })
          : $,
    }),
  KeptSecret: ($, { chatId, line }) =>
    loadLineAssets(
      $.evolve({ faces: faces => replaceLine(faces, chatId, line) }),
      $.model.selectedAccountId,
      [line],
    ),
  OpenedSecret: ($, { chatId, line, at }) => {
    const seconds =
      line.media?.destruct?.left || line.media?.destruct?.after || 0
    const next = loadLineAssets(
      $.evolve({ faces: faces => replaceLine(faces, chatId, line) }),
      $.model.selectedAccountId,
      [line],
    )
    return line.id === undefined
      ? next
      : next.evolve({
          now: at,
          countdowns: countdowns => ({
            ...countdowns,
            [countdownKey(chatId, line.id ?? '')]: at + seconds * 1000,
          }),
        })
  },
  StartedCountdown: ($, { key, endsAt }) =>
    $.evolve({
      countdowns: countdowns =>
        key in countdowns ? countdowns : { ...countdowns, [key]: endsAt },
    }),
  // Timers that ended a while ago stop ticking; the line keeps its state.
  Ticked: ($, { now }) =>
    $.evolve({
      now,
      countdowns: countdowns =>
        Object.fromEntries(
          Object.entries(countdowns).filter(
            ([, endsAt]) => endsAt > now - COUNTDOWN_LINGER_MS,
          ),
        ),
    }),
  FailedOpenSecret: ($, { error }) => $.evolve({ error }),
  ClickedSaveFile: ($, { fileId, name }) => {
    // The desktop and Android apps copy TDLib's file to Downloads (a
    // WebView ignores a page's download).
    if (savesNatively() && $.model.selectedAccountId !== '') {
      return $.run(
        Commands.SaveToDevice.make({
          accountId: $.model.selectedAccountId,
          fileId,
          name,
          mime:
            mediaOfFile($.model, fileId)?.mime ?? 'application/octet-stream',
        }),
      )
    }
    const url = $.model.files[fileKey($.model.selectedAccountId, fileId)]
    const mime = mediaOfFile($.model, fileId)?.mime
    // One that did not load is tried again, and saved once it is here.
    if (url === 'failed' && mime !== undefined) {
      return retryFiles(
        $.evolve({ pendingSave: saves => [...saves, { fileId, name }] }),
        $.model.selectedAccountId,
        [{ fileId, mime }],
      )
    }
    return url === undefined || url === '' || url === 'failed'
      ? $
      : $.run(SaveFile.make({ url, name }))
  },
  // Picked files: shown with a caption first.
  ChoseAttachment: ($, { files }) => previewFiles($, files),
  LoadedPresence: ($, { chatId, presence }) =>
    $.evolve({
      presence: current => ({ ...current, [chatId]: presence }),
    }),
  CompletedQuietly: $ => $,
  ReadFromNotice: $ => $.run(Noticed.TakeNoticeReads.make({ taken: {} })),
  FoundNoticeReads: ($, { reads }) => Noticed.foundNoticeReads($, reads),
  ToldGhost: ($, { kept }) => $.evolve({ error: ghostNotice($.model, kept) }),
  // Marked unread by hand while its read mark waited: that is the later
  // word, and the read mark undid it.
  CompletedMarkRead: ($, { accountId, chatId }) =>
    !$.model.unreadAgain.includes(chatId)
      ? Topics.tookRead($, chatId)
      : $.evolve({
          unreadAgain: chats => chats.filter(id => id !== chatId),
        }).run(
          ...(Ghost.readHow($.model, chatId) === 'here'
            ? []
            : [
                Commands.ChangeChat.make({
                  accountId,
                  chatId,
                  change: 'Unread',
                  archived: false,
                }),
              ]),
        ),
  // Tried once more when the account is connected again (`retryReads`);
  // a retry that fails too is left, logged, for the next opening.
  FailedMarkRead: ($, { accountId, chatId, messageIds, retried }) =>
    retried
      ? $
      : $.evolve({
          unsentReads: reads => [
            ...reads.filter(read => read.chatId !== chatId),
            {
              accountId,
              chatId,
              // One that names no messages takes no other's place.
              // In ghost mode it stands for the whole chat.
              messageIds:
                messageIds.length > 0 ||
                Ghost.readHow($.model, chatId) === 'quiet'
                  ? messageIds
                  : (reads.find(read => read.chatId === chatId)?.messageIds ??
                    []),
            },
          ],
        }),
  // Put the text back so it is not lost, unless something new was typed.
  // What was written is never lost: it goes back in the field, above what
  // was typed since, or in the draft of its chat when that is closed.
  // A file's stay with it, in the message that failed.
  FailedSend: ($, { id, text, error, replyTo, options, sending }) => {
    const own = Outgoing.failed($, sending, error)
    if (own !== undefined) {
      return own
    }
    const failed = $.evolve({ error })
    return text === ''
      ? failed
      : backInField(failed, { id, text, replyTo, options })
  },
  FoundUnsent: ($, { unsent }) =>
    unsent
      .reduceRight<Component.Step<Model, Message, never>>(
        (step, { chatId, text, replyTo, answers }) =>
          backInField(step, { id: chatId, text, replyTo, options: answers }),
        $,
      )
      .evolve({
        notice: current =>
          Unsent.unsentNotice(
            unsent,
            chatId =>
              $.model.accounts
                .flatMap(account => account.chats)
                .find(chat => chat.id === chatId)?.title ?? t('a chat'),
          ) || current,
      }),
  ClickedAutoDelete: $ =>
    $.evolve({
      autoDeleteOpen: open => !open,
      ghostMenuOpen: false,
      muteMenuOpen: false,
    }),
  ClickedGhostMenu: $ =>
    $.evolve({
      ghostMenuOpen: open => !open,
      autoDeleteOpen: false,
      muteMenuOpen: false,
    }),
  ChoseGhost: ($, { chatId, choice }) =>
    // On in this chat, it is so for every own account in it: reading it
    // reads it in all of them.
    storeSettings(
      $.evolve(closedMenus),
      OneIndex.chatsOfOne($.model, chatId).reduce(
        (settings, id) =>
          Ghost.chooseGhost({ ...$.model, settings }, id, choice),
        $.model.settings,
      ),
    ),
  ClickedMuteMenu: $ =>
    $.evolve({
      muteMenuOpen: open => !open,
      autoDeleteOpen: false,
      ghostMenuOpen: false,
    }),
  ChoseMuteFor: ($, { chatId, seconds }) => mutedFor($, chatId, seconds),
  FoundOnlineChange: ($, { accountId, chatId, hidden }) =>
    $.run(
      Ghost.HideOnline.make({
        accountId,
        chatId,
        hidden,
        kept: !hidden && $.model.settings.ghostHidden?.[chatId] === false,
      }),
    ),
  HidOnline: ($, { chatId, hidden, changed }) =>
    storeSettings(
      $,
      Ghost.withHidden($.model.settings, chatId, hidden, changed),
    ),
  // Shown at once and set in Telegram; the chat's next preview confirms it.
  ClickedAutoDeleteChoice: ($, { seconds }) => {
    const { model } = $
    const closed = $.evolve({ autoDeleteOpen: false, headerMenuOpen: false })
    if (Option.isNone(model.maybeOpenChatId)) {
      return closed
    }
    const chatId = model.maybeOpenChatId.value
    const before = model.faces.find(face => face.id === chatId)?.autoDelete ?? 0
    if (before === seconds) {
      return closed
    }
    const next = closed.evolve({ faces: withAutoDelete(chatId, seconds) })
    return model.fixturePreview || model.selectedAccountId === ''
      ? next
      : next.run(
          Commands.SetAutoDelete.make({
            accountId: model.selectedAccountId,
            chatId,
            seconds,
            before,
          }),
        )
  },
  FailedAutoDelete: ($, { chatId, seconds, error }) =>
    $.evolve({ notice: error, faces: withAutoDelete(chatId, seconds) }),
  ClickedMute: $ =>
    Option.match($.model.maybeOpenChatId, {
      onNone: () => $.evolve({ headerMenuOpen: false }),
      onSome: chatId => {
        const muted = Ones.rowOf($.model, chatId).muted !== true
        return changeListed($, chatId, muted ? 'Mute' : 'Unmute')
      },
    }),
  // Telegram's Delete chat (Leave for a group or channel) asks first.
  ClickedDeleteChat: $ =>
    $.evolve({
      // A topic is not left: the group it is in is.
      deletingChat: Option.map($.model.maybeOpenChatId, chatId => ({
        chatId: Topics.baseChatId(chatId),
        revoke: false,
      })),
      headerMenuOpen: false,
      autoDeleteOpen: false,
    }),
  ClickedDeleteListed: ($, { chatId }) =>
    $.evolve({
      deletingChat: Option.some({ chatId, revoke: false }),
      chatMenu: Option.none(),
      headerMenuOpen: false,
    }),
  // It was shown done at once.
  FailedChangeChat: ($, { chatId, change, error }) => {
    const { undo } = $.model
    const undone = Option.exists(undo, one => one.chatIds.includes(chatId))
    return $.evolve({
      error,
      ...(undone ? { notice: '', undo: Option.none() } : {}),
      faces: faces =>
        faces.map(face =>
          face.id === chatId
            ? {
                ...face,
                ...takenBack(change),
                // The Archive had unpinned it.
                ...(change === 'Archive' &&
                Option.exists(undo, one => one.pinned.includes(chatId))
                  ? { pinned: true }
                  : {}),
              }
            : face,
        ),
    })
  },
  ToggledDeleteChatForAll: $ =>
    $.evolve({
      deletingChat: deleting =>
        Option.map(deleting, current => ({
          ...current,
          revoke: !current.revoke,
        })),
    }),
  ClosedDeleteChatDialog: $ => $.evolve({ deletingChat: Option.none() }),
  // The chat stays until Telegram has deleted or left it.
  ConfirmedDeleteChat: $ => {
    const { model } = $
    if (Option.isNone(model.deletingChat)) {
      return $
    }
    const { chatId, revoke, everywhere } = model.deletingChat.value
    const next = $.evolve({ deletingChat: Option.none() })
    return everywhere === true
      ? Ones.forAllOf(next, chatId, (step, id) => leaveChat(step, id, revoke))
      : leaveChat(next, chatId, revoke)
  },
  DeletedChat: ($, { accountId, chatId }) => removeChat($, accountId, chatId),
  ReportedSpam: ($, { accountId, chatId }) =>
    removeChat(
      $.evolve({
        reportingSpam: one =>
          Option.filter(one, known => known.chatId !== chatId),
      }),
      accountId,
      chatId,
    ),
  FailedDeleteChat: ($, { error }) => $.evolve({ notice: error }),
  // Log out asks first, for the account shown.
  // The account of the row, whichever chat is open.
  ClickedLogOut: ($, { accountId }) =>
    $.evolve({
      ...closedMenus,
      loggingOut: Option.some({ accountId, busy: false }),
    }),
  ClosedLogOutDialog: $ =>
    Option.exists($.model.loggingOut, current => current.busy)
      ? $
      : $.evolve({ loggingOut: Option.none() }),
  ConfirmedLogOut: $ => {
    const { model } = $
    if (Option.isNone(model.loggingOut) || model.loggingOut.value.busy) {
      return $
    }
    const { accountId } = model.loggingOut.value
    if (model.fixturePreview) {
      return loggedOut($.evolve({ loggingOut: Option.none() }), accountId)
    }
    return $.evolve({
      loggingOut: Option.some({ accountId, busy: true }),
    }).run(Commands.LogOut.make({ accountId }))
  },
  LoggedOut: ($, { accountId }) =>
    loggedOut(
      Speech.forgetAccount(
        Later.forgetAccount($.evolve({ loggingOut: Option.none() }), accountId),
        accountId,
      ),
      accountId,
    ),
  FailedLogOut: ($, { error }) =>
    $.evolve({ loggingOut: Option.none(), notice: error }),
  ClickedDismissMenu: $ => $.evolve(closedMenus),
  CompletedRestore: (
    $,
    { accounts, faces, networks, unread = [], features, snoozes },
  ) => {
    const known = $.evolve({
      networks: current => networks ?? current,
      reportedFeatures: current => features ?? current,
      notice: current =>
        unread.length === 0
          ? current
          : t(
              'Could not open the saved {networks} accounts. Restart the app to try again.',
              {
                networks: unread
                  .map(network => networkName[network])
                  .join(', '),
              },
            ),
    })
    const { model } = known
    const first = accounts[0]
    if (first !== undefined && model.login._tag === 'Editing') {
      return (
        known
          .evolve({
            starting: false,
            login: Login.Closed(),
            // readAccount already filled these previews. Leaving status Busy
            // until a second Refresh kept the list on "Loading chats…" and
            // kind labels whenever that refresh never finished.
            status: 'Ready',
            error: '',
            accounts,
            selectedAccountId: first.id,
            faces: current =>
              faces === undefined ? current : mergeFaces(current, faces),
            readHere: () => ReadHere.settled($.model, faces ?? []),
            shownChats: known => ShownChat.settled(known, faces ?? []),
            later: current => ({
              ...current,
              snoozes: snoozes ?? current.snoozes,
            }),
          })
          .pipe(next =>
            accounts.reduce(
              (step, account) => loadOwnPhoto(step, account, faces ?? []),
              Topics.settledRows(next, faces ?? []),
            ),
          )
          // A notification that started the app opens its chat.
          .run(Commands.TakeNotifiedChat.make())
          .pipe(step => registerPush(step, accounts))
          // A restored account's message requests are asked for too.
          .pipe(Join.startRequests)
          .pipe(People.startAsking)
          .pipe(Unsent.findUnsent)
          // And each account's people with stories.
          .pipe(Stories.startStories)
      )
    }
    if (
      first === undefined &&
      model.login._tag === 'Editing' &&
      model.authEntry === 'Qr' &&
      !model.fixturePreview
    ) {
      return firstLogin(known.evolve({ starting: false }))
    }
    return known.evolve({ starting: false, status: 'Ready' })
  },
  SucceededAuthenticate: ($, { result, sourceId }) => {
    const { model } = $
    if (
      sourceId !== '' &&
      (!('id' in model.login) || model.login.id !== sourceId)
    ) {
      return $
    }
    if (result._tag === 'Authorized') {
      const { account, faces = [] } = result
      const entered = $.evolve({
        login: Login.Closed(),
        status: 'Busy',
        error: '',
        answer: Redacted.make(''),
        phone: Redacted.make(''),
        query: '',
        draft: '',
        maybeOpenChatId: Option.none(),
        ...closedMenus,
      })
      const old = Duplicates.renewedBy(model, account)
      const added =
        old === undefined
          ? entered.evolve({
              accounts: accounts => Array.append(accounts, account),
              selectedAccountId: account.id,
              faces: current => mergeFaces(current, faces),
            })
          : Duplicates.renew(
              entered.evolve({
                requests: requests => Join.withoutRequests(requests, old.id),
                audio: Option.filter(
                  audio => !audio.track.chatId.startsWith(`${old.id}:`),
                ),
                stickers: noStickers,
              }),
              old,
              account,
              faces,
            )
      return added
        .run(Refresh.make({ id: account.id }))
        .pipe(step => registerPush(step, [account]))
    }
    if (
      result._tag === 'Window' ||
      result._tag === 'Emoji' ||
      result._tag === 'PairCode'
    ) {
      // Only a network's login view has a window, or an emoji to pick or a
      // code to type on the phone; given up meanwhile, the account it began goes.
      if (model.login._tag !== 'Network') {
        return sourceId === '' ? $.run(Disconnect.make({ id: result.id })) : $
      }
      return $.evolve({
        login: Login.Network({
          network: model.login.network,
          ...wayIn(model.login),
          id: result.id,
          ...(result._tag === 'Emoji' ? { emoji: result.emoji } : {}),
          ...(result._tag === 'PairCode' ? { code: result.code } : {}),
        }),
        status: 'Ready',
        error: '',
      })
    }
    if (result._tag === 'Qr') {
      if (model.login._tag === 'Closed') {
        return $
      }
      // Another network's code stays in its own view, refreshed as the
      // network turns its codes over.
      if (model.login._tag === 'Network') {
        return $.evolve({
          login: Login.Network({
            network: model.login.network,
            ...wayIn(model.login),
            id: result.id,
            image: result.image,
          }),
          status: 'Ready',
          error: '',
        })
      }
      return $.evolve({
        login: Login.Qr(result),
        status: 'Ready',
        error: '',
      })
    }
    // The poll answering the step already shown changes nothing: a wrong
    // code or password stays said until A answers again.
    if (
      sourceId !== '' &&
      model.login._tag === result._tag &&
      model.login.id === result.id
    ) {
      return $
    }
    return $.evolve({
      // A step of the login is what the network answered.
      login: result,
      status: 'Ready',
      error: '',
    })
  },
  FailedAuthenticate: ($, { error, sourceId }) => {
    const { model } = $
    return sourceId !== '' &&
      (!('id' in model.login) || model.login.id !== sourceId)
      ? $
      : $.evolve({
          status: 'Ready',
          error,
        })
  },
  SucceededRefresh: ($, { account, faces }) => {
    const open = $.model.faces.find(face =>
      Option.contains($.model.maybeOpenChatId, face.id),
    )
    const refreshed = loadOwnPhoto(
      Unsent.findUnsent(
        People.startAsking(
          Stories.startStories(
            Join.startRequests(
              Topics.settledRows(
                $.evolve({
                  accounts: Array.map(current =>
                    current.id === account.id ? account : current,
                  ),
                  status: 'Ready',
                  faces: current =>
                    faces === undefined ? current : mergeFaces(current, faces),
                  readHere: () => ReadHere.settled($.model, faces ?? []),
                  shownChats: known => ShownChat.settled(known, faces ?? []),
                }),
                faces ?? [],
              ),
            ),
          ),
        ),
      ),
      account,
      faces ?? [],
    )
    // The open chat's row may bring the count before its own event does.
    return open === undefined
      ? refreshed
      : Unseen.moreUnseen(refreshed, open.id, open)
  },
  LoadedHistory: (
    $,
    { id, lines, older, before, oldestId, complete, pinned },
  ) => {
    const network = networkOfChat($.model, id)
    // An older page of messages the thread has left since (a jump, back to
    // the newest): joined here, those between would be missing.
    if (
      before !== undefined &&
      $.model.faces.find(face => face.id === id)?.oldestId !== before
    ) {
      return $
    }
    // One of its messages may be of a file on its way here (outgoing.ts).
    const claimed = lines
      .filter(line => line.sending === true)
      .reduce<Component.Step<Model, Message, never>>(
        (step, line) =>
          Outgoing.cameIn(step, $.model.selectedAccountId, id, line),
        // The others pinned there, for its bar to step through (pins.ts).
        older === true || pinned === undefined ? $ : Pins.loadPins($, id),
      )
    const next = Outgoing.turnedUp(claimed, id, lines).evolve({
      unreadMark: Option.map(mark =>
        mark.chatId === id ? markPage(mark, lines) : mark,
      ),
      pinnedBar: bar =>
        older === true
          ? bar
          : pinned === undefined
            ? Object.fromEntries(
                Object.entries(bar).filter(([chatId]) => chatId !== id),
              )
            : { ...bar, [id]: pinned },
      faces: current => {
        const paging = {
          older: complete === true ? ('Complete' as const) : ('Idle' as const),
          olderFailed: false,
        }
        const index = current.findIndex(face => face.id === id)
        if (index < 0) {
          return [
            ...current,
            {
              id,
              time: '',
              preview: '',
              unread: 0,
              receipt: 'none' as const,
              lines,
              oldestId,
              history: 'Loaded' as const,
              ...paging,
            },
          ]
        }
        return current.map(face => {
          if (face.id !== id) {
            return face
          }
          if (older !== true) {
            // Live messages that arrived while this page loaded, and are
            // newer than it, stay after it.
            const newest = lines.at(-1)
            const pageIds = new Set(lines.map(line => line.id))
            const arrived = face.lines.filter(
              line =>
                line.id !== undefined &&
                !pageIds.has(line.id) &&
                comesAfter(line, newest, network),
            )
            return {
              ...face,
              lines: [...lines, ...arrived],
              oldestId,
              history: 'Loaded' as const,
              ...paging,
            }
          }
          // An older page must move the cursor back. One that doesn't (an
          // empty page, or the same messages again) ends paging, so a client
          // that ignores `before` cannot make the thread request forever.
          const known = new Set(face.lines.map(line => line.id))
          const moved =
            oldestId !== undefined &&
            face.oldestId !== undefined &&
            (network === 'telegram'
              ? Number(oldestId) < Number(face.oldestId)
              : // Other networks' ids carry no order: the page moved when
                // it brought messages this thread does not have yet.
                oldestId !== face.oldestId &&
                lines.some(line => !known.has(line.id)))
          return {
            ...face,
            lines: moved
              ? [...lines.filter(line => !known.has(line.id)), ...face.lines]
              : face.lines,
            oldestId: moved ? oldestId : face.oldestId,
            older: moved && complete !== true ? 'Idle' : 'Complete',
            olderFailed: false,
          }
        })
      },
    })
    const withFiles = loadLineAssets(next, $.model.selectedAccountId, lines)
    // Timers already running in Telegram (opened elsewhere) count down here.
    const running = lines.flatMap(line =>
      line.id !== undefined &&
      line.media?.destroyed !== true &&
      (line.media?.destruct?.left ?? 0) > 0 &&
      !(countdownKey(id, line.id) in $.model.countdowns)
        ? [
            StartCountdown.make({
              key: countdownKey(id, line.id),
              seconds: line.media?.destruct?.left ?? 0,
            }),
          ]
        : [],
    )
    const counting =
      running.length === 0 ? withFiles : withFiles.run(...running)
    const shown = seekOn(
      older === true
        ? counting
        : markOpenRead(seekUnread(counting, id), id, lines),
      id,
    )
    return older !== true || complete === true
      ? Backup.askBackupState(shown, id)
      : shown
  },
  FailedOlderHistory: ($, { id, error }) =>
    $.evolve({
      ...(Option.exists($.model.seeking, seeking => seeking.chatId === id)
        ? { seeking: Option.none(), error: t(MESSAGE_NOT_FOUND) }
        : {}),
      // Messages from an encrypted backup say why they do not come; the
      // other chats ask again as the person scrolls.
      notice: notice =>
        error !== undefined && encryptedChat($.model, id) !== undefined
          ? error
          : notice,
      faces: current =>
        current.map(face =>
          face.id === id
            ? { ...face, older: 'Idle' as const, olderFailed: true }
            : face,
        ),
    }),
  // Load the page before the oldest message once the top rows are on screen.
  ScrolledThread: (scrolled, { id, first, atEnd, shown, resting }) => {
    const step = Unseen.showsMessages(scrolled, id, shown, resting)
    const { model } = step
    // Away from the newest, buttons to the first and newest message show.
    // Its end once seen, the thread follows new messages, no longer kept
    // where the unread ones begin.
    const $ =
      model.threadAtEnd === atEnd &&
      !(atEnd && Option.exists(model.unreadMark, mark => mark.opensHere))
        ? step
        : step.evolve({
            threadAtEnd: atEnd,
            unreadMark: Option.map(mark =>
              atEnd ? { ...mark, opensHere: false } : mark,
            ),
          })
    const face = model.faces.find(item => item.id === id)
    if (
      first > OLDER_THRESHOLD ||
      model.fixturePreview ||
      model.selectedAccountId === '' ||
      face === undefined ||
      face.oldestId === undefined ||
      (face.older ?? 'Idle') !== 'Idle'
    ) {
      return $
    }
    return $.evolve({
      faces: current =>
        current.map(item =>
          item.id === id ? { ...item, older: 'Loading' as const } : item,
        ),
    }).run(
      LoadHistory.make({
        accountId: model.selectedAccountId,
        chatId: id,
        before: face.oldestId,
      }),
    )
  },
  FailedRefresh: $ =>
    $.evolve({
      status: 'Ready',
      error: t('Could not load chats. Try refreshing again.'),
    }),
  CompletedDisconnect: $ => $,
  FailedHistory: ($, { id, error }) =>
    $.evolve({
      seeking: seeking => Option.filter(seeking, at => at.chatId !== id),
      faces: faces =>
        faces.map(face =>
          face.id === id ? withoutHistory(face, error) : face,
        ),
    }),
  FailedAround: ($, { id, messageId }) => {
    if (
      Option.exists(
        $.model.unreadMark,
        mark => mark.chatId === id && mark.seeking === messageId,
      )
    ) {
      return stopSeekingUnread($, id)
    }
    const face = $.model.faces.find(item => item.id === id)
    // Telegram opens its history anywhere, so there the message is gone or
    // the connection is.
    if (networkOfChat($.model, id) === 'telegram') {
      return face === undefined || face.lines.length === 0
        ? $.evolve({
            faces: faces =>
              faces.map(item =>
                item.id === id ? withoutHistory(item, undefined) : item,
              ),
          })
        : $.evolve({ error: t(MESSAGE_NOT_FOUND) })
    }
    const sought = $.evolve({
      seeking: Option.some({ chatId: id, messageId, pages: SEEK_PAGES }),
    })
    // A chat opened at the message has asked for nothing else, though it
    // shows that it loads: its newest page is where the search begins.
    return face === undefined || face.lines.length === 0
      ? historyLoading(sought, id).run(
          LoadHistory.make({
            accountId: accountIdOf($.model, id),
            chatId: id,
          }),
        )
      : seekOn(sought, id)
  },
  ClickedRetryHistory: ($, { id }) => {
    const { model } = $
    return model.fixturePreview || model.selectedAccountId === ''
      ? $
      : historyLoading($, id).run(
          LoadHistory.make({ accountId: model.selectedAccountId, chatId: id }),
        )
  },
  // After a jump, scrolling to the end loads the next newer page.
  ScrolledThreadEnd: (scrolled, { id, shown, resting }) => {
    const $ = Unseen.showsMessages(scrolled, id, shown, resting)
    const { model } = $
    const face = model.faces.find(item => item.id === id)
    const after = face?.lines.at(-1)?.id
    if (
      model.fixturePreview ||
      model.selectedAccountId === '' ||
      face?.newer !== 'Idle' ||
      after === undefined
    ) {
      return $
    }
    return $.evolve({
      faces: faces =>
        faces.map(item =>
          item.id === id ? { ...item, newer: 'Loading' as const } : item,
        ),
    }).run(
      Commands.LoadNewer.make({
        accountId: model.selectedAccountId,
        chatId: id,
        after,
      }),
    )
  },
  LoadedNewer: ($, { id, lines, complete }) => {
    // The page after messages the thread has left since: not shown, not read.
    if ($.model.faces.find(face => face.id === id)?.newer !== 'Loading') {
      return $
    }
    const next = $.evolve({
      faces: faces =>
        faces.map(face => {
          if (face.id !== id) {
            return face
          }
          const known = new Set(face.lines.map(line => line.id))
          const { newer: _newer, ...attached } = face
          const joined = {
            ...face,
            lines: [
              ...face.lines,
              ...lines.filter(line => !known.has(line.id)),
            ],
          }
          return complete
            ? { ...attached, lines: joined.lines }
            : { ...joined, newer: 'Idle' as const }
        }),
    })
    return markOpenRead(
      loadLineAssets(next, $.model.selectedAccountId, lines),
      id,
      lines,
    )
  },
  // A found or quoted message's history replaces the thread, scrolled to it.
  LoadedAround: (
    $,
    { id, messageId, lines, oldestId, newest, start, unread },
  ) => {
    const sought = Option.filter(
      $.model.unreadMark,
      mark => mark.chatId === id && mark.seeking === messageId,
    )
    // The chat was left, or a jump took it elsewhere, before this came.
    if (unread === true && Option.isNone(sought)) {
      return $
    }
    const line = Option.flatMap(sought, mark =>
      markAround(mark, lines, item =>
        comesAfter(
          item,
          { ...item, id: messageId },
          networkOfChat($.model, id),
        ),
      ),
    )
    if (unread === true && Option.isNone(line)) {
      return stopSeekingUnread($, id)
    }
    const next = $.evolve({
      faces: faces => {
        const base = faces.some(face => face.id === id)
          ? faces
          : [
              ...faces,
              {
                id,
                time: '',
                preview: '',
                unread: 0,
                receipt: 'none' as const,
                lines: [],
              },
            ]
        return base.map(face => {
          if (face.id !== id) {
            return face
          }
          const { newer: _newer, ...rest } = face
          const shown = {
            ...rest,
            lines,
            oldestId,
            // From the chat's first message nothing older is left.
            older: start === true ? ('Complete' as const) : ('Idle' as const),
            history: 'Loaded' as const,
          }
          return newest ? shown : { ...shown, newer: 'Idle' as const }
        })
      },
      jump: jump =>
        unread === true
          ? Option.none()
          : Option.some({
              chatId: id,
              messageId,
              nonce: Option.match(jump, {
                onNone: () => 1,
                onSome: j => j.nonce + 1,
              }),
            }),
      // Its place is counted back from the newest message, which the thread
      // has left.
      unreadMark: mark =>
        unread === true
          ? line
          : Option.filter(mark, known => known.messageId !== undefined),
    })
    return markOpenRead(
      loadLineAssets(next, $.model.selectedAccountId, lines),
      id,
      lines,
    )
  },
  ClickedScrollDown: $ => toNewest($),
  OpenedMessageMenu: ($, { chatId, messageId, x, y }) => {
    const { model } = $
    // In selection mode a press picks the message instead.
    if (Option.isSome(model.selection)) {
      return $
    }
    const next = $.evolve({
      ...closedMenus,
      messageMenu: Option.some({
        chatId,
        messageId,
        x,
        y,
        actions: Option.none(),
      }),
    })
    return model.fixturePreview ||
      model.selectedAccountId === '' ||
      !isServerId(messageId, networkOfChat(model, chatId))
      ? next
      : next.run(
          Commands.LoadMessageActions.make({
            accountId: model.selectedAccountId,
            chatId,
            messageId,
          }),
        )
  },
  LoadedMessageActions: ($, { chatId, messageId, actions }) =>
    $.evolve({
      messageMenu: menu =>
        Option.map(menu, current =>
          current.chatId === chatId && current.messageId === messageId
            ? { ...current, actions: Option.some(actions) }
            : current,
        ),
    }),
  ClosedMessageMenu: $ => $.evolve({ messageMenu: Option.none() }),
  ClickedReply: ($, { chatId, messageId }) =>
    editLeft($).evolve({
      messageMenu: Option.none(),
      reply: Option.some({ chatId, messageId }),
      composerFocus: asked => asked + 1,
    }),
  // A swipe on a message in the open chat.
  SwipedReply: ($, { messageId }) =>
    Option.match($.model.maybeOpenChatId, {
      onNone: () => $,
      onSome: chatId =>
        isServerId(messageId, networkOfChat($.model, chatId)) &&
        Option.isNone($.model.selection)
          ? editLeft($).evolve({
              messageMenu: Option.none(),
              reply: Option.some({ chatId, messageId }),
              composerFocus: asked => asked + 1,
            })
          : $,
    }),
  ClickedCancelReply: $ => $.evolve({ reply: Option.none() }),
  // The composer takes the message's text; Send saves it.
  ClickedEdit: ($, { chatId, messageId }) => startEdit($, chatId, messageId),
  ClickedCancelEdit: $ => editLeft($),
  EditedMessage: ($, { chatId, line }) =>
    loadLineAssets(
      $.evolve({
        faces: faces =>
          mapLines(faces, chatId, lines =>
            lines.map(known =>
              known.id === line.id
                ? {
                    ...line,
                    ...(known.media === undefined
                      ? {}
                      : { media: line.media ?? known.media }),
                  }
                : known,
            ),
          ),
      }),
      $.model.selectedAccountId,
      [line],
    ),
  ClickedCopyText: ($, { chatId, messageId }) => {
    const line = lineIn($.model, chatId, messageId)
    const next = $.evolve({ messageMenu: Option.none() })
    return line === undefined || line.text === ''
      ? next
      : next.run(Commands.CopyText.make({ text: line.text }))
  },
  // Asks first, as Telegram does, with "for everyone" when it can.
  ClickedDelete: ($, { chatId, messageIds }) => {
    const { model } = $
    const menuActions = Option.getOrUndefined(
      Option.flatMap(model.messageMenu, menu => menu.actions),
    )
    const lines = messageIds.flatMap(id => {
      const line = lineIn(model, chatId, id)
      return line === undefined ? [] : [line]
    })
    const chat = chatOf(model, chatId)
    // Everyone's copy can go for one's own messages, and in a private chat.
    const canForAll =
      menuActions?.canDeleteForAll ??
      (chat?.kind !== 'Saved' &&
        lines.length > 0 &&
        lines.every(line => line.mine || chat?.kind === 'Dialog'))
    const canForSelf = menuActions?.canDeleteForSelf ?? true
    const asking =
      menuActions === undefined &&
      !model.fixturePreview &&
      model.selectedAccountId !== '' &&
      messageIds.every(id => isServerId(id, networkOfChat(model, chatId)))
    const next = $.evolve({
      messageMenu: Option.none(),
      deleting: Option.some({
        chatId,
        messageIds,
        forAll: forAllAtFirst(model, canForAll, canForSelf),
        canForAll,
        canForSelf,
        goesWith: (menuActions?.goesWith ?? []).filter(
          id => !messageIds.includes(id),
        ),
        asking,
      }),
    })
    return asking
      ? next.run(
          Commands.LoadDeletable.make({
            accountId: model.selectedAccountId,
            chatId,
            messageIds,
          }),
        )
      : next
  },
  // What the network allows for every message chosen; without an answer the
  // first guess stays.
  LoadedDeletable: ($, { chatId, messageIds, allowed }) =>
    $.evolve({
      deleting: deleting =>
        Option.map(deleting, current =>
          current.chatId !== chatId ||
          current.messageIds.join() !== messageIds.join()
            ? current
            : {
                ...current,
                asking: false,
                ...Option.match(allowed, {
                  onNone: () => ({}),
                  onSome: ({ canForAll, canForSelf, goesWith }) => ({
                    canForAll,
                    canForSelf,
                    goesWith: goesWith.filter(id => !messageIds.includes(id)),
                    forAll: forAllAtFirst($.model, canForAll, canForSelf),
                  }),
                }),
              },
        ),
    }),
  ToggledDeleteForAll: $ =>
    $.evolve({
      deleting: deleting =>
        Option.map(deleting, current => ({
          ...current,
          forAll: !current.forAll,
        })),
    }),
  ConfirmedDelete: $ => {
    const { model } = $
    if (Option.isNone(model.deleting)) {
      return $
    }
    const { chatId, forAll, goesWith, canForAll, canForSelf } =
      model.deleting.value
    const messageIds = [...model.deleting.value.messageIds, ...goesWith]
    const kept =
      canForAll &&
      canForSelf &&
      forAll !== (model.settings.deleteForAll ?? true)
        ? storeSettings($, { ...model.settings, deleteForAll: forAll })
        : $
    const next = kept.evolve({
      deleting: Option.none(),
      selection: Option.none(),
      faces: faces =>
        mapLines(faces, chatId, lines =>
          lines.filter(
            line => line.id === undefined || !messageIds.includes(line.id),
          ),
        ),
    })
    return model.fixturePreview || model.selectedAccountId === ''
      ? next
      : next.run(
          Commands.DeleteChosen.make({
            accountId: model.selectedAccountId,
            chatId,
            messageIds: messageIds.filter(id =>
              isServerId(id, networkOfChat(model, chatId)),
            ),
            revoke: forAll,
            before: linesIn(model, chatId, messageIds),
          }),
        )
  },
  ClosedDeleteDialog: $ => $.evolve({ deleting: Option.none() }),
  ClickedReaction: ($, { chatId, messageId, emoji }) =>
    reactWith($, chatId, messageId, emoji),
  FailedReaction: ($, { chatId, messageId, reactions, error }) =>
    $.evolve({
      error,
      faces: faces =>
        mapLines(faces, chatId, lines =>
          lines.map(line =>
            line.id === messageId ? { ...line, reactions } : line,
          ),
        ),
    }),
  ClickedTranslate: ($, { chatId, messageId }) => {
    const { model } = $
    const key = countdownKey(chatId, messageId)
    const next = $.evolve({ messageMenu: Option.none() })
    // A second tap hides the translation.
    if (key in model.translations && model.translations[key] !== 'failed') {
      return next.evolve({
        translations: translations =>
          Object.fromEntries(
            Object.entries(translations).filter(([name]) => name !== key),
          ),
      })
    }
    return model.fixturePreview || model.selectedAccountId === ''
      ? next
      : next.evolve({ translations: t => ({ ...t, [key]: '' }) }).run(
          Commands.Translate.make({
            accountId: model.selectedAccountId,
            chatId,
            messageId,
            key,
          }),
        )
  },
  Translated: ($, { key, text }) =>
    $.evolve({ translations: t => ({ ...t, [key]: text }) }),
  // A reply's quote: to the quoted message, loading around it if needed.
  // One without an id is deleted, or in a chat others do not see.
  ClickedQuote: ($, { chatId, messageId }) =>
    messageId === ''
      ? $.evolve({ notice: t('This message cannot be opened from here') })
      : jumpTo($, chatId, messageId),
  ClickedShowEarlier: ($, { key }) =>
    $.evolve({
      shownEarlier: shown =>
        shown.includes(key)
          ? shown.filter(item => item !== key)
          : [...shown, key],
    }),
  ClickedSelect: ($, { chatId, messageId }) =>
    $.evolve({
      messageMenu: Option.none(),
      reply: Option.none(),
      selection: Option.some({ chatId, ids: [messageId] }),
    }),
  ToggledSelected: ($, { messageId }) =>
    $.evolve({
      selection: selection =>
        Option.flatMap(selection, current => {
          const ids = current.ids.includes(messageId)
            ? current.ids.filter(id => id !== messageId)
            : [...current.ids, messageId]
          // Picking the last one off ends selecting, as in Telegram.
          return ids.length === 0
            ? Option.none()
            : Option.some({ ...current, ids })
        }),
    }),
  ClickedCancelSelection: $ => $.evolve({ selection: Option.none() }),
  ClickedForward: ($, { chatId, messageIds }) => {
    const { model } = $
    const next = $.evolve({
      messageMenu: Option.none(),
      forward: Option.some({
        fromChatId: chatId,
        messageIds: messageIds.filter(id =>
          isServerId(id, networkOfChat(model, chatId)),
        ),
        query: '',
        picked: [],
        how: plainForward,
      }),
    })
    // The picker offers Saved Messages, which the list lacks until
    // something is saved there: ask for it.
    const listed =
      model.accounts
        .find(account => account.id === model.selectedAccountId)
        ?.chats.some(chat => chat.kind === 'Saved') === true
    return listed ||
      model.fixturePreview ||
      model.selectedAccountId === '' ||
      !canHere(model, 'savedMessages')
      ? next
      : next.run(ListSavedMessages.make({ accountId: model.selectedAccountId }))
  },
  ...Forward.forwardHandlers({
    openChat: openChatStep,
    sentLine: (step, chatId, line) => sentLine(step, chatId, line, undefined),
  }),
  SentAlbum: ($, { id, lines, sending }) => {
    const answered = Outgoing.answered($, sending, lines, tookNewId)
    return answered.lines.reduce<Component.Step<Model, Message, never>>(
      (step, line) =>
        answered.own
          ? addSentLine(step, id, line, undefined)
          : sentLine(step, id, line, undefined),
      answered.step,
    )
  },
  SavedToDevice: ($, { where }) =>
    $.evolve({
      notice:
        where === 'clipboard'
          ? t('Copied to clipboard')
          : t('Saved to {where}', { where }),
    }),
  // The context menu's Save: a photo, video, round video, voice or file.
  ClickedSaveMedia: ($, { chatId, messageId }) => {
    const { model } = $
    const media = lineIn(model, chatId, messageId)?.media
    const next = $.evolve({ messageMenu: Option.none() })
    if (
      media === undefined ||
      model.fixturePreview ||
      model.selectedAccountId === ''
    ) {
      return next
    }
    const name =
      media.name || `${media.kind}-${messageId}.${extensionOf(media.mime)}`
    if (savesNatively()) {
      return next.run(
        Commands.SaveToDevice.make({
          accountId: model.selectedAccountId,
          fileId: media.fileId,
          name,
          mime: media.mime,
        }),
      )
    }
    const url = model.files[fileKey(model.selectedAccountId, media.fileId)]
    if (url !== undefined && url !== '' && url !== 'failed') {
      return next.run(SaveFile.make({ url, name }))
    }
    // Not downloaded yet: download, then save once it is here.
    return retryFiles(
      next.evolve({
        pendingSave: saves => [...saves, { fileId: media.fileId, name }],
      }),
      model.selectedAccountId,
      [{ fileId: media.fileId, mime: media.mime }],
    )
  },
  PlayedViewerVideo: $ => pauseAudio(pauseRoundVideo($)),
  ClickedRoundFullscreen: ($, { chatId, messageId }) =>
    viewMedia(
      $.evolve({ ...closedMenus, messageMenu: Option.none() }),
      chatId,
      messageId,
    ),
  SwipedBack: $ => Topics.back($, threadSteps),
  // As a folder does: the open chat stays.
  // The Archive has no search field: what was searched for would hide its
  // chats unseen.
  ClickedArchive: $ =>
    $.evolve({ archiveOpen: open => !open, query: '', ...closedMenus }),
  OpenedChatMenu: ($, { chatId, x, y }) =>
    $.evolve({ ...closedMenus, chatMenu: Option.some({ chatId, x, y }) }),
  ClosedChatMenu: $ => $.evolve({ chatMenu: Option.none() }),
  ClickedPinChat: ($, { chatId, pinned }) =>
    changeListed($, chatId, pinned ? 'Pin' : 'Unpin'),
  ClickedArchiveChat: ($, { chatId, archived }) =>
    toldArchived(
      changeListed($, chatId, archived ? 'Archive' : 'Unarchive'),
      $.model,
      [chatId],
      archived,
    ),
  ClickedUndo: $ => {
    const undo = undoable($.model)
    return undo === undefined
      ? $
      : undo.chatIds.reduce(
          (step, chatId) =>
            changeListed(
              step,
              chatId,
              !undo.archived
                ? 'Archive'
                : undo.pinned.includes(chatId)
                  ? 'UnarchivePinned'
                  : 'Unarchive',
            ),
          $.evolve({ notice: '', undo: Option.none() }),
        )
  },
  ClickedMuteChat: ($, { chatId, muted }) =>
    changeListed($, chatId, muted ? 'Mute' : 'Unmute'),
  ClickedMarkRead: ($, { chatId, read }) =>
    changeListed($, chatId, read ? 'Read' : 'Unread'),
  ScrolledChatListEnd: $ =>
    $.model.fixturePreview ? $ : moreChatsStep($, false),
  // The list's query paused, or Enter was pressed: ask the networks for
  // chats and messages.
  SearchPaused: ($, { query, entered }) => {
    const { model } = $
    const trimmed = query.trim()
    if (
      trimmed === '' ||
      trimmed !== model.query.trim() ||
      model.fixturePreview ||
      model.accounts.length === 0
    ) {
      return $
    }
    // The list itself is searched by name on every network; the rest only
    // where the network's client searches (`searchNote` in shellView.ts).
    const searched = Duplicates.shownAccounts(model).filter(account =>
      can(account.network, 'search', model.reportedFeatures),
    )
    const onEnter = (account: Account) =>
      can(account.network, 'searchOnEnter', model.reportedFeatures)
    // Enter after the pause: only those that waited for it are left to ask.
    if (entered === true && model.search.query === trimmed) {
      const late = searched.filter(onEnter).map(account => account.id)
      return model.search.entered === true || late.length === 0
        ? $
        : $.evolve({
            search: search => ({
              ...search,
              entered: true,
              status: 'Loading' as const,
              waiting: [...search.waiting, ...late],
            }),
          }).run(
            ...late.map(accountId =>
              Commands.SearchTelegram.make({ accountId, query: trimmed }),
            ),
          )
    }
    const waiting = searched
      .filter(account => entered === true || !onEnter(account))
      .map(account => account.id)
    return moreChatsStep($, true)
      .evolve({
        search: {
          query: trimmed,
          status: waiting.length === 0 ? 'Done' : 'Loading',
          waiting,
          failed: [],
          entered: entered === true,
          chats: [],
          messages: [],
        },
      })
      .run(
        ...waiting.map(accountId =>
          Commands.SearchTelegram.make({ accountId, query: trimmed }),
        ),
      )
  },
  FoundChats: ($, { accountId, query, chats, messages, failed }) => {
    const { search } = $.model
    if (
      query !== $.model.query.trim() ||
      query !== search.query ||
      !search.waiting.includes(accountId)
    ) {
      return $
    }
    const waiting = search.waiting.filter(id => id !== accountId)
    // Two accounts find the same public chat: it shows once.
    const known = new Set(
      search.chats.filter(found => found.global).map(foundKey($.model)),
    )
    const next = $.evolve({
      search: {
        ...search,
        status: waiting.length === 0 ? ('Done' as const) : ('Loading' as const),
        waiting,
        failed: failed === true ? [...search.failed, accountId] : search.failed,
        chats: [
          ...search.chats,
          ...chats.filter(
            found => !found.global || !known.has(foundKey($.model)(found)),
          ),
        ],
        // Newest first, whichever account they are in.
        messages: [...search.messages, ...messages].sort(
          (a, b) => (b.line.date ?? 0) - (a.line.date ?? 0),
        ),
      },
    })
    return loadFiles(
      next,
      accountId,
      avatarFiles(chats.map(found => found.face)),
    )
  },
  // A chat a search found: joins the list (a public one as a preview) and opens.
  ClickedFoundChat: ($, { face }) => {
    const accountId = accountIdOf($.model, face.id)
    const listed = $.evolve({
      query: '',
      faces: faces => mergeFaces(faces, [face]),
      accounts: accounts =>
        accounts.map(account =>
          account.id !== accountId ||
          account.chats.some(chat => chat.id === face.id)
            ? account
            : {
                ...account,
                chats: [
                  ...account.chats,
                  {
                    id: face.id,
                    title: face.title ?? t('Chat'),
                    kind: face.kind ?? 'Dialog',
                  },
                ],
              },
        ),
    })
    // A public group or channel the account may not be in: Join (join.ts).
    return Join.checkMembership(openChatStep(listed, face.id), face)
  },
  // The chat opens on the history around the found message.
  // A found message, or "Show in chat" from the profile or the media
  // viewer (both cover the chat on a phone, so they close).
  // A downloaded link's item is shown at its message.
  ClickedFoundMessage: ($, { chatId, messageId }) =>
    jumpTo(
      openChatStep(
        // What was searched for stays in the list: the next one found is
        // one press away, and on a phone Back leads to it.
        $.evolve({
          profile: Option.none(),
          who: noWho,
          viewer: Option.none(),
          addressBook: withoutPage,
        }),
        chatId,
        false,
      ),
      chatId,
      linkOwner(messageId) ?? messageId,
    ),
  // "Forwarded from" goes to the original message, else the sender's
  // chat, else says why it cannot: the client decides.
  ClickedForwardedFrom: ($, { forward }) => {
    const { model } = $
    return model.fixturePreview || model.selectedAccountId === ''
      ? $
      : $.evolve(closedMenus).run(
          Commands.FollowForward.make({
            accountId: model.selectedAccountId,
            forward,
          }),
        )
  },
  FoundForwardTarget: ($, { accountId, target }) => {
    if (accountId !== $.model.selectedAccountId) {
      return $
    }
    switch (target._tag) {
      case 'Notice':
        return $.evolve({ notice: target.reason })
      // A public channel may be one the account is not in: Join (join.ts).
      case 'Chat':
        return Join.checkMembership(
          openForwardTarget($, target.face, undefined),
          target.face,
        )
      case 'Message':
        return Join.checkMembership(
          openForwardTarget($, target.face, target.messageId),
          target.face,
        )
    }
  },
  UpdatedChatQuery: ($, { value }) =>
    $.evolve({
      chatSearch: search => ({
        ...search,
        query: value,
        // With "from:" no words still find that member's messages.
        ...(value.trim() === '' && search.sender === undefined
          ? { results: [], status: 'Idle' as const, index: 0, searched: '' }
          : {}),
      }),
    }),
  ChatSearchPaused: ($, { chatId, query, entered }) => {
    const { model } = $
    const trimmed = query.trim()
    const { sender } = model.chatSearch
    if (
      (trimmed === '' && sender === undefined) ||
      model.chatSearch.picking === true ||
      trimmed !== model.chatSearch.query.trim() ||
      Topics.searchedChat(model) !== chatId ||
      model.fixturePreview ||
      model.selectedAccountId === '' ||
      // This network is asked once Enter is pressed. "from:" without words
      // was chosen, not typed.
      (entered !== true &&
        trimmed !== '' &&
        canInChat(model, chatId, 'searchOnEnter'))
    ) {
      return $
    }
    return $.evolve({
      chatSearch: search => ({
        ...search,
        chatId,
        searched: chatSearchKey(trimmed, sender),
        status: 'Loading' as const,
      }),
    }).run(
      Commands.SearchInChat.make({
        accountId: model.selectedAccountId,
        chatId,
        query: trimmed,
        ...(sender === undefined ? {} : { sender: sender.id }),
      }),
    )
  },
  FoundInChat: ($, { chatId, query, lines, sender, failed }) => {
    const { model } = $
    if (
      query !== model.chatSearch.query.trim() ||
      (sender ?? '') !== (model.chatSearch.sender?.id ?? '') ||
      Topics.searchedChat(model) !== chatId
    ) {
      return $
    }
    const next = $.evolve({
      chatSearch: search => ({
        ...search,
        chatId,
        status: failed === true ? ('Failed' as const) : ('Done' as const),
        results: lines,
        index: 0,
      }),
    })
    const first = lines[0]?.id
    return first === undefined
      ? next
      : jumpTo(amongMessages(next, chatId), chatId, first)
  },
  // Up and down through the open chat's results: older is up.
  SteppedChatResult: ($, { step }) => {
    const { chatSearch } = $.model
    const index = chatSearch.index + step
    const line = chatSearch.results[index]
    return line?.id === undefined
      ? $
      : jumpTo(
          $.evolve({ chatSearch: search => ({ ...search, index }) }),
          chatSearch.chatId,
          line.id,
        )
  },
  ClickedComposerTab: ($, { tab }) => {
    const next = $.evolve({ composerTool: tab })
    return tab === 'Stickers'
      ? loadStickerPanel(Shelf.openShelf(next))
      : tab === 'Gifs'
        ? Gifs.openGifs(next)
        : Packs.askEmojiPacks(next)
  },
  ClickedEmojiChoice: ($, { emoji }) => {
    const recentEmoji = [
      emoji,
      ...$.model.recentEmoji.filter(used => used !== emoji),
    ].slice(0, RECENT_EMOJI_MOST)
    return $.evolve({
      draft: draft => `${draft}${emoji}`,
      recentEmoji,
    }).run(
      Commands.StoreRecentEmoji.make({ json: JSON.stringify(recentEmoji) }),
    )
  },
  ClickedEmojiTab: ($, { tab }) =>
    Packs.showEmojiPack($.evolve({ emojiTab: tab }), { loadFiles }),
  ...Packs.emojiPackUpdates({ loadFiles }),
  LoadedStickers: ($, { accountId, packs, recent }) => {
    if (accountId !== $.model.selectedAccountId) {
      return $
    }
    const tab = recent.length > 0 ? 'recent' : (packs[0]?.id ?? 'recent')
    const next = $.evolve({
      stickers: { status: 'Loaded' as const, packs, recent, tab },
    })
    return showStickerTab(
      loadFiles(next, accountId, [
        ...recent.map(stickerFile),
        ...packs.map(pack =>
          pack.cover === undefined ? undefined : stickerFile(pack.cover),
        ),
      ]),
      tab,
    )
  },
  FailedStickers: $ =>
    $.evolve({
      stickers: stickers => ({ ...stickers, status: 'Failed' as const }),
    }),
  ClickedStickerTab: ($, { tab }) =>
    showStickerTab(
      $.evolve({ stickers: stickers => ({ ...stickers, tab }) }),
      tab,
    ),
  ClickedSticker: ($, { sticker }) => sendSticker($, sticker),
  // A sticker in a chat opens its pack, as in Telegram.
  // Telegram's links open in the app (join.ts), any other outside; one that
  // may be a proxy's is read by the network first.
  ClickedLink: ($, { url }) =>
    Option.match(Proxies.proxyLinkOf($.model, url), {
      onNone: () => Join.clickedLink($, url),
      onSome: network => $.run(Proxies.ReadProxyLink.make({ network, url })),
    }),
  ReadProxyLink: ($, { network, url, proxy }) =>
    Option.match(proxy, {
      onNone: () => Join.clickedLink($, url),
      onSome: found => Proxies.openProxyLink($, network, found),
    }),
  LoadedCustomEmoji: ($, { accountId, ids, emoji }) => {
    const found = new Map(emoji.map(item => [item.id, item]))
    const next = $.evolve({
      customEmoji: known => ({
        ...known,
        ...Object.fromEntries(
          ids.map(id => [customKey(accountId, id), found.get(id) ?? ASKED]),
        ),
      }),
    })
    return accountId === $.model.selectedAccountId
      ? loadFiles(next, accountId, emoji.flatMap(customEmojiFiles))
      : next
  },
  ...Shelf.shelfHandlers({ loadFiles }),
  ClickedOpenPack: ($, { setId }) => {
    const { model } = $
    const known = model.stickers.packs.find(
      pack => pack.id === setId && pack.stickers.length > 0,
    )
    const next = $.evolve({
      ...closedMenus,
      messageMenu: Option.none(),
      pack: Option.some({
        setId,
        pack: known === undefined ? Option.none() : Option.some(known),
        busy: false,
      }),
    })
    if (known !== undefined) {
      return loadFiles(next, model.selectedAccountId, packFiles(known.stickers))
    }
    return model.fixturePreview || model.selectedAccountId === ''
      ? next
      : next.run(
          Commands.LoadPack.make({ accountId: model.selectedAccountId, setId }),
        )
  },
  LoadedPack: ($, { pack }) => {
    const next = $.evolve({
      pack: current =>
        Option.map(current, open =>
          open.setId === pack.id ? { ...open, pack: Option.some(pack) } : open,
        ),
      stickers: stickers => ({
        ...stickers,
        packs: stickers.packs.map(known =>
          known.id === pack.id ? pack : known,
        ),
      }),
    })
    return loadFiles(
      next,
      $.model.selectedAccountId,
      // An opened pack plays its stickers; the panel shows stills.
      Option.exists($.model.pack, open => open.setId === pack.id)
        ? packFiles(pack.stickers)
        : pack.stickers.map(stickerFile),
    )
  },
  FailedPack: ($, { error }) =>
    $.evolve({
      error,
      pack: current => Option.map(current, open => ({ ...open, busy: false })),
    }),
  ClosedPack: $ => $.evolve({ pack: Option.none() }),
  ClickedInstallPack: ($, { setId, installed }) => {
    const { model } = $
    const next = $.evolve({
      pack: current => Option.map(current, open => ({ ...open, busy: true })),
    })
    return model.fixturePreview || model.selectedAccountId === ''
      ? next
      : next.run(
          Commands.InstallPack.make({
            accountId: model.selectedAccountId,
            setId,
            installed,
          }),
        )
  },
  // A pack added or removed: the panel's list follows.
  ChangedPack: ($, { setId, installed }) => {
    const open = Option.getOrUndefined(
      Option.flatMap($.model.pack, current => current.pack),
    )
    return $.evolve({
      notice: installed ? t('Stickers added') : t('Stickers removed'),
      pack: current =>
        Option.map(current, value => ({
          ...value,
          busy: false,
          pack: Option.map(value.pack, pack =>
            pack.id === setId ? { ...pack, installed } : pack,
          ),
        })),
      stickers: stickers => ({
        ...stickers,
        packs: installed
          ? stickers.packs.some(pack => pack.id === setId) || open === undefined
            ? stickers.packs
            : [{ ...open, installed: true }, ...stickers.packs]
          : stickers.packs.filter(pack => pack.id !== setId),
        tab: !installed && stickers.tab === setId ? 'recent' : stickers.tab,
      }),
    })
  },
  ClickedSettings: $ => openSettings($, 'Home'),
  ClosedSettings: $ =>
    $.evolve({
      settingsOpen: false,
      settingsQuery: '',
      accountPanel: Option.none(),
      shortcutCapture: Option.none(),
    }),
  ToggledGhost: $ =>
    storeSettings($, { ...$.model.settings, ghost: !$.model.settings.ghost }),
  ChangedMobileData: ($, { mobile }) => $.evolve({ mobileData: mobile }),
  ChoseAutoLoad: ($, { what, when }) =>
    storeSettings($, choseAutoLoad($.model.settings, what, when)),
  ToggledStreamer: $ => {
    const streamer = !$.model.settings.streamer
    return storeSettings($, { ...$.model.settings, streamer }).run(
      Commands.SetSecure.make({ secure: streamer }),
    )
  },
  // On, the browser asks for permission first (the click is the gesture it
  // needs) and the setting is kept once it is given; off, every account's
  // subscription goes.
  ToggledNotifications: $ => {
    const { model } = $
    const accountIds = pushAccounts(model.accounts)
    if (model.settings.notify === true) {
      const off = storeSettings($, { ...model.settings, notify: false })
      return model.fixturePreview
        ? off
        : off.run(Commands.DisablePush.make({ accountIds }))
    }
    return model.fixturePreview
      ? storeSettings($, { ...model.settings, notify: true })
      : $.run(
          Commands.EnablePush.make({
            accountIds: pushAccounts(Duplicates.shownAccounts(model)),
          }),
        )
  },
  ChangedExtras: ($, { accountIds }) =>
    Duplicates.changedExtras($, accountIds, notifying($.model), registerPush),
  EnabledNotifications: $ =>
    storeSettings($, { ...$.model.settings, notify: true }),
  FailedNotifications: ($, { error }) => $.evolve({ notice: error }),
  // On, each account's download runs while its subscription does
  // (`backgroundDownloads`); off, it stops and its progress goes.
  ToggledNativePush: $ => {
    const nativePush = $.model.settings.nativePush !== true
    return Clone.askCloneWanted(
      storeSettings($, { ...$.model.settings, nativePush }),
    ).run(Commands.SetPushMode.make({ native: nativePush }))
  },
  // An account's notifications on this phone, on its page (accountPushes.ts).
  ToggledAccountNotices: ($, { accountId }) => {
    const quiet = Duplicates.quietAccounts($.model)
    const next = storeSettings($, {
      ...$.model.settings,
      quietAccounts: quiet.includes(accountId)
        ? quiet.filter(id => id !== accountId)
        : [...quiet, accountId],
    })
    return next.run(
      Duplicates.SilenceAccounts.make({
        accountIds: Duplicates.silenced(
          next.model,
          Duplicates.extraAccounts(next.model),
        ),
      }),
    )
  },
  ToggledStayConnected: ($, { network }) => {
    const { settings } = $.model
    const on =
      network === 'whatsapp'
        ? settings.stayConnected === false
        : settings.stayMessenger !== true
    return storeSettings($, {
      ...settings,
      ...(network === 'whatsapp'
        ? { stayConnected: on }
        : { stayMessenger: on }),
    }).run(Commands.SetStayConnected.make({ network, on }))
  },
  ToggledBackgroundDownload: $ => {
    const download = $.model.settings.download !== true
    return storeSettings(download ? $ : $.evolve({ backfill: {} }), {
      ...$.model.settings,
      download,
    })
  },
  ClickedFirstMessage: $ => {
    const { model } = $
    const next = $.evolve(closedMenus)
    if (
      Option.isNone(model.maybeOpenChatId) ||
      model.fixturePreview ||
      model.selectedAccountId === ''
    ) {
      return next
    }
    const chatId = model.maybeOpenChatId.value
    const accountId = model.selectedAccountId
    if (Option.exists(model.firstLoad, load => load.chatId === chatId)) {
      return next
    }
    // One load at a time: another chat's stops (it would run on unseen,
    // and hold up the background download meanwhile).
    const previous = Option.getOrUndefined(model.firstLoad)
    return (
      previous === undefined
        ? next
        : next.run(
            Commands.CancelFirstMessage.make({
              accountId: previous.accountId,
              chatId: previous.chatId,
            }),
          )
    )
      .evolve({
        firstLoad: Option.some({
          accountId,
          chatId,
          loaded: 0,
          total: 0,
          wait: 0,
          shown: false,
        }),
      })
      .run(Commands.FirstMessage.make({ accountId, chatId }))
  },
  RevealedFirstLoad: ($, { chatId }) =>
    $.evolve({
      firstLoad: firstLoad =>
        Option.map(firstLoad, load =>
          load.chatId === chatId ? { ...load, shown: true } : load,
        ),
    }),
  // The history is on this device: the thread shows the first message at
  // the top (scrolled to when loaded, otherwise the page from it), and
  // pages forward from there as it scrolls.
  FoundFirstMessage: ($, { chatId, messageId }) => {
    const { model } = $
    // Cancelled meanwhile.
    if (!Option.exists(model.firstLoad, load => load.chatId === chatId)) {
      return $
    }
    const next = $.evolve({ firstLoad: Option.none() })
    if (
      messageId === undefined ||
      !Option.contains(model.maybeOpenChatId, chatId)
    ) {
      return next
    }
    return lineIn(model, chatId, messageId) === undefined
      ? next.run(
          Commands.LoadStart.make({
            accountId: model.selectedAccountId,
            chatId,
            messageId,
          }),
        )
      : jumpTo(
          next.evolve({
            faces: faces =>
              faces.map(face =>
                face.id === chatId
                  ? { ...face, older: 'Complete' as const }
                  : face,
              ),
          }),
          chatId,
          messageId,
        )
  },
  FailedFirstMessage: ($, { chatId, error }) =>
    Option.exists($.model.firstLoad, load => load.chatId === chatId)
      ? $.evolve({
          firstLoad: Option.none(),
          notice: t('Could not load the messages: {error}', { error }),
        })
      : $,
  ClickedCancelFirstLoad: $ =>
    Option.match($.model.firstLoad, {
      onNone: () => $,
      onSome: ({ accountId, chatId }) =>
        $.evolve({ firstLoad: Option.none() }).run(
          Commands.CancelFirstMessage.make({ accountId, chatId }),
        ),
    }),
  ChangedVisibility: ($, { visible, at }) => {
    const { model } = $
    const next = Lock.lockOnVisibility(
      $.evolve({
        visible,
        hiddenSince: visible
          ? Option.none()
          : Option.orElse(model.hiddenSince, () => Option.some(at)),
      }),
      visible,
      Option.match(model.hiddenSince, {
        onNone: () => 0,
        onSome: since => at - since,
      }),
    )
    // Back after a while: the device may have slept, been frozen in the
    // background or changed networks, leaving dead connections behind.
    const away = Option.match(model.hiddenSince, {
      onNone: () => false,
      onSome: since => visible && at - since >= AWAY_FOR,
    })
    return away ? Pictures.comeBack(next.run(...reconnect(model))) : next
  },
  ChangedConnectivity: ($, { online }) => {
    const { model } = $
    const next = $.evolve({ browserOnline: online })
    return online && !model.browserOnline
      ? Pictures.comeBack(next.run(...reconnect(model)))
      : next
  },
  ChangedNetwork: $ =>
    Pictures.comeBack($.evolve({}).run(...reconnect($.model))),
  DismissedNotice: $ => $.evolve({ notice: '', undo: Option.none() }),
  DismissedError: $ => $.evolve({ error: '' }),
  ClickedActionPage: ($, { accountId }) => {
    const url = $.model.actionPages[accountId]
    return url === undefined ? $ : $.run(Commands.OpenLink.make({ url }))
  },
  ClickedTryAgain: ($, { accountId }) =>
    $.run(Commands.TryAgain.make({ accountId })),
  FailedAction: ($, { error }) => $.evolve({ error }),
  FailedChange: ($, { chatId, before, error }) => {
    const network = networkOfChat($.model, chatId)
    return $.evolve({
      error,
      faces: faces =>
        mapLines(faces, chatId, lines =>
          before.reduce(
            (all: ReadonlyArray<ChatLine>, line) => putBack(all, line, network),
            lines,
          ),
        ),
    })
  },
  FailedPinMessage: ($, { chatId, messageId, pinned, error }) => {
    const { model } = $
    const next = $.evolve({
      error,
      faces: faces =>
        mapLines(faces, chatId, lines =>
          lines.map(line =>
            line.id === messageId ? { ...line, pinned: !pinned } : line,
          ),
        ),
    })
    return model.fixturePreview || model.selectedAccountId === ''
      ? next
      : next.run(
          Commands.LoadPinned.make({
            accountId: model.selectedAccountId,
            chatId,
          }),
        )
  },
  ClickedPinMessage: ($, { chatId, messageId, pinned }) => {
    const next = showPinned($, chatId, messageId, pinned)
    return $.model.fixturePreview || $.model.selectedAccountId === ''
      ? next
      : next.run(
          Commands.SetMessagePinned.make({
            accountId: $.model.selectedAccountId,
            chatId,
            messageId,
            pinned,
          }),
        )
  },
  LoadedPinned: ($, { chatId, line }) =>
    $.evolve({
      pinnedBar: bar =>
        line === undefined
          ? Object.fromEntries(
              Object.entries(bar).filter(([id]) => id !== chatId),
            )
          : { ...bar, [chatId]: line },
    }),
})
/** The account with a chat's name as its network has it now. */
const renamedChat = (
  account: Account,
  chatId: string,
  title: string,
): Account =>
  account.chats.some(
    chat =>
      chat.id === chatId &&
      chat.kind !== 'Saved' &&
      title !== '' &&
      chat.title !== title,
  )
    ? {
        ...account,
        chats: account.chats.map(chat =>
          chat.id === chatId ? { ...chat, title } : chat,
        ),
      }
    : account

export const initialModel: Model = {
  login: Login.Editing(),
  attachMenu: Option.none(),
  camera: Option.none(),
  sendPreview: Option.none(),
  mediaEditor: Option.none(),
  library: initialLibrary,
  polls: initialPolls,
  places: initialPlaces,
  linkMedia: initialLinkMedia,
  playFiles: initialPlayFiles,
  speech: initialSpeech,
  schedule: initialSchedule,
  later: initialLater,
  addressBook: initialAddressBook,
  phone: Redacted.make(''),
  countryIso: '',
  countryDial: '',
  countryQuery: '',
  recentCountries: [],
  guessedCountry: '',
  countryOpen: false,
  authEntry: 'Qr',
  theme: 'Day',
  folder: 'All',
  passkeyNote: false,
  answer: Redacted.make(''),
  status: 'Ready',
  error: '',
  accounts: [],
  renewals: {},
  selectedAccountId: '',
  inApp: false,
  androidApp: false,
  networks: ['telegram'],
  reportedFeatures: [],
  query: '',
  draft: '',
  draftTaken: 0,
  draftTook: tookNothing,
  draftAhead: Option.none(),
  draftHeard: 0,
  composerFocus: 0,
  maybeOpenChatId: Option.none(),
  menuOpen: false,
  headerMenuOpen: false,
  composerTool: 'Closed',
  gifs: Gifs.noGifs,
  videoSizes: Option.none(),
  recordMode: 'Voice',
  recording: Option.none(),
  headerTool: 'Closed',
  autoDeleteOpen: false,
  ghostMenuOpen: false,
  muteMenuOpen: false,
  writerOpen: false,
  deletingChat: Option.none(),
  reportingSpam: Option.none(),
  loggingOut: Option.none(),
  faces: [],
  fixturePreview: false,
  starting: false,
  files: {},
  pictures: {},
  countdowns: {},
  now: 0,
  viewer: Option.none(),
  stories: initialStories(),
  ownPhotos: Option.none(),
  carrierTexts: {},
  simPick: Option.none(),
  writing: WritingRules.noWriting,
  shutChats: [],
  rooms: Rooms.noRooms,
  ownBio: Option.none(),
  emojiPacks: NO_PACKS,
  aside: Option.none(),
  statusTexts: {},
  shortcutCapture: Option.none(),
  listScroll: { id: '', nonce: 0 },
  extras: initialExtras,
  linkCard: initialLinkCard,
  pins: initialPins,
  stars: Option.none(),
  roster: Option.none(),
  finder: Option.none(),
  replacing: [],
  accountPanel: Option.none(),
  proxyPanel: Option.none(),
  mobileData: false,
  crashReport: '',
  pictureReport: { count: 0, text: '' },
  exporting: Option.none(),
  shared: Option.none(),
  photoApps: noPhotoApps,
  pickedIn: Option.none(),
  shareChatsQuery: Option.none(),
  wallpaper: '',
  chatLooks: { themes: {}, ofChat: {} },
  appLock: Lock.noLock,
  chatKey: Option.none(),
  chatInfos: {},
  profile: Option.none(),
  who: noWho,
  roundVideo: Option.none(),
  playbackRate: 1,
  audio: Option.none(),
  transfers: {},
  presence: {},
  activity: noActivity,
  membership: {},
  invite: Option.none(),
  requests: noRequests,
  shownChats: noShownChats,
  people: noPeople,
  replacedIds: [],
  messageRows: [],
  outgoing: [],
  unsentOf: [],
  connection: {},
  trouble: {},
  actionPages: {},
  folders: {},
  pinnedBar: {},
  archiveOpen: false,
  search: {
    query: '',
    status: 'Idle',
    waiting: [],
    failed: [],
    chats: [],
    messages: [],
  },
  chatSearch: {
    chatId: '',
    query: '',
    searched: '',
    status: 'Idle',
    results: [],
    index: 0,
  },
  details: Option.none(),
  deletedList: Option.none(),
  backups: {},
  backupDialog: Option.none(),
  cloneWanted: [],
  cloneDialog: Option.none(),
  reply: Option.none(),
  replyDialog: Option.none(),
  editing: Option.none(),
  messageMenu: Option.none(),
  selection: Option.none(),
  forward: Option.none(),
  forwards: [],
  forwardCount: 0,
  deleting: Option.none(),
  chatMenu: Option.none(),
  stickers: noStickers,
  shelf: emptyShelfState,
  pack: Option.none(),
  translations: {},
  shownEarlier: [],
  threadAtEnd: true,
  onScreen: Option.none(),
  unseen: Option.none(),
  reactors: Option.none(),
  quickReactions: {},
  caret: Option.none(),
  chooseInField: Option.none(),
  suggestions: Option.none(),
  suggestionsClosed: Option.none(),
  linkField: Option.none(),
  endNonce: 0,
  unreadMark: Option.none(),
  jump: Option.none(),
  seeking: Option.none(),
  settings: { ghost: false, ghostChats: [], streamer: false },
  settingsOpen: false,
  settingsTab: 'Home',
  settingsQuery: '',
  accountChooser: Option.none(),
  firstLoad: Option.none(),
  backfill: {},
  notice: '',
  undo: Option.none(),
  visible: true,
  browserOnline: true,
  hiddenSince: Option.none(),
  pendingSave: [],
  unsentReads: [],
  readHere: {},
  unreadAgain: [],
  emojiTab: 'Recent',
  recentEmoji: [],
  customEmoji: {},
  topics: {},
  threads: {},
}
const storedTheme = (): Model['theme'] => {
  try {
    return localStorage.getItem('crm-chat.theme') === 'Dark' ? 'Night' : 'Day'
  } catch {
    return 'Day'
  }
}

const decodeSettings = Schema.decodeUnknownOption(
  Schema.fromJsonString(Settings),
)

/** The settings kept from the last visit, or the defaults. */
const decodeRecentEmoji = Schema.decodeUnknownOption(
  Schema.fromJsonString(Schema.Array(Schema.String)),
)

/** The emoji used last, as this device keeps them. */
const storedRecentEmoji = (): ReadonlyArray<string> => {
  try {
    return Option.getOrElse(
      decodeRecentEmoji(localStorage.getItem(Commands.RECENT_EMOJI_KEY) ?? ''),
      () => [],
    )
  } catch {
    return []
  }
}

const storedSettings = (): Settings => {
  try {
    return Option.getOrElse(
      decodeSettings(localStorage.getItem('crm-chat.settings') ?? ''),
      () => initialModel.settings,
    )
  } catch {
    return initialModel.settings
  }
}

export const showLogin = (model: Model): boolean =>
  model.login._tag !== 'Closed' || Array.isReadonlyArrayEmpty(model.accounts)

/**
 * The document event a shell's Back button sends (the Android app's,
 * MainActivity.kt). It is cancelable: the page cancels it when it closes
 * something, and otherwise the shell does its own Back.
 */
export const BACK_EVENT = 'crm:back'

/**
 * The Android app going to the background (detail false) and coming back
 * (true), sent by MainActivity.kt: its WebView keeps the page "visible"
 * meanwhile, with no `visibilitychange`.
 */
export const APP_EVENT = 'crm:app'

/**
 * A tapped notification has a chat to open, sent by the Android app
 * (MainActivity.kt). The page asks the app which (`TakeNotifiedChat`).
 */
export const NOTIFIED_CHAT_EVENT = 'crm:notified-chat'

/**
 * What Back does here: the message of the control that closes the topmost
 * thing open, as a tap on it would, or none when nothing is open.
 */
export const backMessage = (model: Model): Option.Option<Message> => {
  // Nothing behind the lock is closed; the shell does its own Back.
  if (model.appLock.locked) {
    return Option.none()
  }
  if (model.starting) {
    return Option.none()
  }
  if (showLogin(model)) {
    if (model.countryOpen) {
      return Option.some(Message.ClickedCountry())
    }
    if (model.status === 'Busy') {
      return Option.none()
    }
    // From a login to the networks' list, where there is one.
    if (
      model.login._tag === 'Network' ||
      (choosesNetwork(model) &&
        model.login._tag !== 'Choosing' &&
        model.login._tag !== 'Closed')
    ) {
      return Option.some(Message.ClickedAddAccount())
    }
    // Then Back is the login card's Cancel, while the card shows it.
    return loginCancels(model)
      ? Option.some(Message.ClickedCancel())
      : Option.none()
  }
  if (Option.isSome(model.viewer)) {
    return Option.some(Message.ClosedViewer())
  }
  if (Option.isSome(model.stories.viewer)) {
    return Option.some(Message.ClosedStories())
  }
  if (Option.isSome(model.stories.draft)) {
    return Option.some(Message.ClosedStoryDraft())
  }
  const overAll = Library.libraryBack(model)
  if (Option.isSome(overAll)) {
    return overAll
  }
  const asideBack = AsidePanels.asideBack(model)
  if (Option.isSome(asideBack)) {
    return asideBack
  }
  const botsBack = Option.firstSomeOf([
    Bots.botsBack(model),
    Articles.articleBack(model),
    Pins.pinsBack(model),
    Stars.starsBack(model),
    Option.map(model.roster, () => Message.ClosedRoster()),
    finderBack(model),
  ])
  if (Option.isSome(botsBack)) {
    return botsBack
  }
  // Over the settings.
  if (Option.isSome(model.ownPhotos)) {
    return Option.some(Message.ClosedOwnPhotos())
  }
  const bioBack = OwnBio.ownBioBack(model)
  if (Option.isSome(bioBack)) {
    return bioBack
  }
  if (Option.isSome(model.pickedIn)) {
    return Option.some(Message.ClosedPicked())
  }
  if (Option.isSome(model.shared)) {
    return Option.some(Message.ClosedShared())
  }
  if (Option.isSome(model.shareChatsQuery)) {
    return Option.some(Message.ClosedShareChats())
  }
  if (Option.isSome(model.exporting)) {
    return Option.some(Message.ClosedExport())
  }
  if (Option.isSome(model.chatKey)) {
    return Option.some(Message.ClosedChatKey())
  }
  const proxyBack = Proxies.proxyBack(model)
  if (Option.isSome(proxyBack)) {
    return proxyBack
  }
  // Over the profile it opens from.
  const roomsBack = Rooms.roomsBack(model)
  if (Option.isSome(roomsBack)) {
    return roomsBack
  }
  // A poll's or a scheduled message's dialog or menu (pollView.ts,
  // schedule.ts).
  const ownBack = Option.firstSomeOf([
    Polls.pollBack(model),
    Places.placesBack(model),
    Contacts.contactsBack(model),
    AddressBook.addressBookBack(model),
    Scheduling.scheduleBack(model),
  ])
  if (Option.isSome(ownBack)) {
    return ownBack
  }
  const laterBack = Later.laterBack(model)
  if (Option.isSome(laterBack)) {
    return laterBack
  }
  if (Option.isSome(model.cloneDialog)) {
    return Clone.cloneBack(model)
  }
  if (Option.isSome(model.backupDialog)) {
    return Backup.backupBack(model)
  }
  if (Option.isSome(model.deleting)) {
    return Option.some(Message.ClosedDeleteDialog())
  }
  if (Option.isSome(model.reactors)) {
    return Option.some(Message.ClosedReactors())
  }
  if (Option.isSome(model.replyDialog)) {
    return Option.some(Message.ClosedReplyDialog())
  }
  if (Option.isSome(model.deletingChat)) {
    return Option.some(Message.ClosedDeleteChatDialog())
  }
  if (Option.isSome(model.reportingSpam)) {
    return Option.some(Message.ClosedReportSpam())
  }
  if (Option.isSome(model.people.question)) {
    return Option.some(Message.ClosedPersonQuestion())
  }
  if (Option.isSome(model.people.deletingRequest)) {
    return Option.some(Message.ClosedDeleteRequest())
  }
  if (Option.isSome(model.people.newChat)) {
    return Option.some(Message.ClosedNewChat())
  }
  if (Option.isSome(model.people.newGroup)) {
    return Option.some(Message.ClosedNewGroup())
  }
  if (Option.isSome(model.invite)) {
    return Option.some(Message.ClosedInvite())
  }
  // While Telegram logs out the dialog stays; Back does nothing.
  if (Option.isSome(model.loggingOut)) {
    return Option.some(Message.ClosedLogOutDialog())
  }
  if (Option.isSome(model.forward)) {
    return Option.some(Message.ClosedForward())
  }
  if (Option.isSome(model.pack)) {
    return Option.some(Message.ClosedPack())
  }
  if (Option.isSome(model.details)) {
    return Option.some(Message.ClosedDetails())
  }
  if (Option.isSome(model.deletedList)) {
    return Option.some(
      model.deletedList.value.confirming
        ? Message.CancelledClearDeleted()
        : Message.ClosedDeleted(),
    )
  }
  if (Option.isSome(model.messageMenu)) {
    return Option.some(Message.ClosedMessageMenu())
  }
  if (Option.isSome(model.chatMenu)) {
    return Option.some(Message.ClosedChatMenu())
  }
  if (Option.isSome(model.accountChooser)) {
    return Option.some(Message.ClosedAccountChooser())
  }
  const leaving = SettingsView.settingsBack(model)
  if (Option.isSome(leaving)) {
    return leaving
  }
  // The popup's Cancel.
  if (Option.exists(model.firstLoad, load => load.shown)) {
    return Option.some(Message.ClickedCancelFirstLoad())
  }
  if (model.autoDeleteOpen) {
    return Option.some(Message.ClickedAutoDelete())
  }
  if (model.ghostMenuOpen) {
    return Option.some(Message.ClickedGhostMenu())
  }
  if (model.muteMenuOpen) {
    return Option.some(Message.ClickedMuteMenu())
  }
  if (model.writerOpen) {
    return Option.some(Writer.writerMessage(WriterMessage.ClickedWriter()))
  }
  if (model.headerMenuOpen) {
    return Option.some(Message.ClickedHeaderMenu())
  }
  if (model.menuOpen) {
    return Option.some(Message.ClickedMenu())
  }
  // Menus and dialogs show over the profile, what the chat has open beside
  // it, or under it on a phone.
  if (Option.isSome(model.profile) || Option.isSome(model.who.page)) {
    return Option.some(Message.ClosedProfile())
  }
  if (Option.isSome(model.recording)) {
    return Option.some(Message.ClickedCancelRecording())
  }
  const overChat = mediaEditorBack(model).pipe(
    Option.orElse(() => SendPreview.sendPreviewBack(model)),
    Option.orElse(() => Camera.cameraBack(model)),
  )
  if (Option.isSome(overChat)) {
    return overChat
  }
  const attachBack = Attach.attachBack(model)
  if (Option.isSome(attachBack)) {
    return attachBack
  }
  if (Option.isSome(model.linkField)) {
    return Option.some(Message.ClosedLinkField())
  }
  if (model.composerTool !== 'Closed') {
    return Option.some(Message.ClickedEmoji())
  }
  if (Option.isSome(model.selection)) {
    return Option.some(Message.ClickedCancelSelection())
  }
  if (Option.isSome(model.editing)) {
    return Option.some(Message.ClickedCancelEdit())
  }
  if (Option.isSome(model.reply)) {
    return Option.some(Message.ClickedCancelReply())
  }
  // The member picker closes first, then the search.
  if (model.headerTool === 'Search' && model.chatSearch.picking === true) {
    return Option.some(Message.ClickedSearchByMember())
  }
  if (model.headerTool === 'Search') {
    return Option.some(Message.ClickedHeaderSearch())
  }
  if (Option.isSome(model.maybeOpenChatId)) {
    return Option.some(Message.ClickedBack())
  }
  if (model.query !== '') {
    return Option.some(Message.UpdatedQuery({ value: '' }))
  }
  if (model.archiveOpen) {
    return Option.some(Message.ClickedArchive())
  }
  return Option.none()
}

const themeToggle = (model: Model, h: Html.H<Message>) =>
  h.button
    .class(
      'fixed right-4 top-4 z-70 flex h-10 w-10 items-center justify-center rounded-tg-round bg-tg-card text-[18px] text-tg-primary shadow-[0_1px_4px_rgba(0,0,0,0.18)]',
    )
    .attr(
      'aria-label',
      model.theme === 'Night'
        ? t('Switch to day theme')
        : t('Switch to night theme'),
    )
    .on('click', Message.ClickedTheme())
    .children(model.theme === 'Night' ? sunIcon(h) : moonIcon(h))

/**
 * The whole page. Behind the lock the app stays as it was, a recording or a
 * song going on, but nothing of it is drawn, read out or reached by a key.
 */
export const view = (h: Html.H<Message>, kept: Model) => {
  speak(kept.settings.language)
  // People by the names the person has for them; the Model keeps the networks'.
  const model = drawnNames(kept)
  return h.div
    .class(model.theme === 'Night' ? 'theme-night' : 'theme-day')
    .attrs({ lang: locale(), 'data-style': styleNow(model) })
    .children(
      h.div
        .key('app')
        .class(model.appLock.locked ? 'hidden' : 'contents')
        .attrs(model.appLock.locked ? { inert: '' } : {})
        .children(appView(h, model)),
      model.appLock.locked ? Lock.lockScreen(model, h) : null,
    )
}

const appView = (h: Html.H<Message>, model: Model) =>
  h.div
    .class(
      `app-wallpaper relative min-h-dvh ${model.theme === 'Night' ? 'theme-night' : 'theme-day'}`,
    )
    .attrs({ style: lookStyle(model), 'data-style': styleNow(model) })
    .children(
      !model.starting && showLogin(model) ? themeToggle(model, h) : null,
      Overlays.errorBanner(model, h, model.starting || showLogin(model)),
      model.starting
        ? loadingShell(h)
        : showLogin(model)
          ? loginScreen(model, h)
          : chatShell(model, h),
      // Under the viewers: a picture or a story of somebody opens from it.
      model.starting || showLogin(model) ? null : contactsPage(model, h),
      model.starting || showLogin(model)
        ? null
        : StoriesView.storyViewer(model, h),
      model.starting || showLogin(model) ? null : mediaViewer(model, h),
      ...(model.starting || showLogin(model)
        ? []
        : [
            Overlays.messageMenu(model, h),
            Overlays.chatMenu(model, h),
            Reactions.reactorsDialog(model, h),
            Replying.replyDialog(model, h),
            Overlays.deleteDialog(model, h),
            Overlays.deleteChatDialog(model, h),
            Spam.reportSpamDialog(model, h),
            PeopleView.newChatDialog(model, h),
            PeopleView.newGroupDialog(model, h),
            PeopleView.personQuestion(model, h),
            PeopleView.deleteRequestDialog(model, h),
            Forward.forwardPicker(model, h),
            Forward.forwardTray(model, h),
            Overlays.packDialog(model, h),
            SettingsView.settingsDialog(model, h),
            SettingsView.settingsQuestion(model, h),
            // Opened from the settings, so over them.
            Overlays.logOutDialog(model, h),
            accountChooser(model, h),
            RoomsView.roomDialog(model, h),
            OwnPhotos.ownPhotosDialog(model, h),
            OwnStories.storyDraftDialog(model, h),
            OwnBio.ownBioDialog(model, h),
            AsideView.asideDialog(model, h),
            Articles.articleReader(model, h),
            Pins.pinDialogs(model, h),
            Stars.starredDialog(model, h),
            rosterDialog(model, h),
            finderDialog(model, h),
            Bots.botDialogs(model, h),
            Effects.effectOverlay(model, h),
            ChatKeys.chatKeyDialog(model, h),
            Export.exportDialog(model, h),
            ShareTargets.shareChatsDialog(model, h),
            ShareIn.sharedDialog(model, h),
            PhotoAppsView.pickedDialog(model, h),
            Overlays.firstLoadDialog(model, h),
            Details.detailsDialog(model, h),
            deletedPanel(model, h),
            Join.inviteDialog(model, h),
            Backup.backupDialog(model, h),
            Clone.cloneDialog(model, h),
            Overlays.noticeToast(model, h),
            Camera.cameraDialog(model, h),
            SendPreview.sendPreviewDialog(model, h),
            mediaEditorDialog(model, h),
            libraryDialog(model, h),
            Polls.pollDialog(model, h),
            Polls.stopPollDialog(model, h),
            Places.locationPicker(model, h),
            Places.locationMap(model, h),
            Contacts.contactPicker(model, h),
            Scheduling.sendMenu(model, h),
            Scheduling.scheduledList(model, h),
            Scheduling.schedulePicker(model, h),
            Later.laterList(model, h),
            connectDialog(model, h),
            contactDialog(model, h),
            givingDialog(model, h),
            ContactShared.exportQuestion(model, h),
            Later.laterPicker(model, h),
          ]),
      // Opened from the settings, so over them, and over the login: a network
      // may be reached only through a proxy.
      Proxies.proxyDialog(model, h),
      // The player sits outside the thread, so playback survives scrolling.
      Option.match(model.audio, {
        onNone: () => null,
        onSome: audio =>
          h.div
            .key('player')
            .attr('hidden', '')
            .onMount(
              NowPlaying(nowPlayingArgs(model, audio)).pipe(
                Mount.map(button => Message.PressedSystemMedia(button)),
              ),
            )
            .children(
              h.div
                .key(`player:${audio.track.chatId}/${audio.track.messageId}`)
                .onMount(
                  PlayAudio({
                    src: audioSource(model, audio.track),
                    playing: audio.playing,
                    seekAt: audio.seekAt,
                    seekNonce: audio.seekNonce,
                    rate: model.playbackRate,
                  }).pipe(
                    Mount.map(state =>
                      state.failed
                        ? Message.FailedToPlay({
                            fileId: audio.track.fileId,
                            mime: audio.track.mime,
                          })
                        : Message.ReportedAudio({
                            time: state.time,
                            duration: state.duration,
                            playing: state.playing,
                            ended: state.ended,
                            chatId: audio.track.chatId,
                            messageId: audio.track.messageId,
                          }),
                    ),
                  ),
                ),
            ),
      }),
    )

// Save the draft once typing pauses this long, as Telegram does.
const DRAFT_PAUSE = '1500 millis'
// Restarts on every keystroke (its key is the text), so it fires only after
// a pause, and only while the composer differs from the saved draft.
const typingSubscription = (model: Model) =>
  model.fixturePreview ||
  model.selectedAccountId === '' ||
  Option.isNone(model.maybeOpenChatId) ||
  Option.isSome(model.editing) ||
  (model.draft.trim() === '' ? '' : model.draft) ===
    draftFor(model, model.maybeOpenChatId.value)
    ? []
    : [
        Subscription.make(
          'draft',
          `${model.maybeOpenChatId.value}\u0000${model.draft}`,
          () =>
            Stream.fromEffect(
              Effect.sleep(DRAFT_PAUSE).pipe(Effect.as(Message.PausedTyping())),
            ),
        ),
      ]

// After a failed poll (the account logged out, TDLib restarting), wait this
// long before polling again.
const LIVE_RETRY = '3 seconds'
const livePoll = makeLivePolls(liveUpdates)
/**
 * One long poll per logged-in account. Each poll waits in Rust until
 * Telegram has news, so a new message shows up as soon as it arrives.
 */
const liveSubscriptions = (model: Model) =>
  model.fixturePreview
    ? []
    : model.accounts.map(account => {
        // A renewed account is asked anew: its client is another one.
        const renewals = model.renewals[account.id] ?? 0
        const key = `${account.id}${renewals === 0 ? '' : `\u0000${renewals}`}`
        return Subscription.make('live', key, () => {
          const accountId = account.id
          // The first poll answers at once with the connection state.
          let first = true
          return Stream.fromEffectRepeat(
            Effect.tryPromise(signal => {
              const asked = first
              first = false
              return livePoll(accountId, asked, signal)
            }).pipe(
              Effect.map(events => Message.ReceivedLive({ accountId, events })),
              Effect.catch(() =>
                Effect.sleep(LIVE_RETRY).pipe(
                  Effect.as(Message.ReceivedLive({ accountId, events: [] })),
                ),
              ),
            ),
          )
        })
      })

/** A clock tick each second while a self-destruct countdown runs. */
const tickSubscription = (model: Model) =>
  Object.keys(model.countdowns).length === 0
    ? []
    : [
        Subscription.make('tick', 'countdown', () =>
          Stream.fromEffectSchedule(
            Effect.sync(() => Message.Ticked({ now: Date.now() })),
            Schedule.spaced('1 second'),
          ),
        ),
      ]

// Telegram's search runs once typing pauses this long.
const SEARCH_PAUSE = '400 millis'

/** Telegram's search for the chat list's query, once typing pauses. */
const searchSubscriptions = (model: Model) => {
  const query = model.query.trim()
  const chatQuery = model.chatSearch.query.trim()
  const chatId = Topics.searchedChat(model)
  return [
    ...(query === '' || query === model.search.query || model.fixturePreview
      ? []
      : [
          Subscription.make('search', query, value =>
            Stream.fromEffect(
              Effect.sleep(SEARCH_PAUSE).pipe(
                Effect.as(Message.SearchPaused({ query: value })),
              ),
            ),
          ),
        ]),
    ...((chatQuery === '' && model.chatSearch.sender === undefined) ||
    model.chatSearch.picking === true ||
    chatId === '' ||
    model.headerTool !== 'Search' ||
    (model.chatSearch.chatId === chatId &&
      model.chatSearch.searched ===
        chatSearchKey(chatQuery, model.chatSearch.sender)) ||
    model.fixturePreview
      ? []
      : [
          Subscription.make(
            'chat-search',
            `${chatId}\u0000${chatSearchKey(chatQuery, model.chatSearch.sender)}`,
            () =>
              Stream.fromEffect(
                Effect.sleep(SEARCH_PAUSE).pipe(
                  Effect.as(
                    Message.ChatSearchPaused({ chatId, query: chatQuery }),
                  ),
                ),
              ),
          ),
        ]),
  ]
}

/**
 * Online while the page is on screen, as Telegram's apps are; never in
 * ghost mode. Each account's status is set when it should change.
 */
// Hidden at least this long (ms), the page has Telegram reconnect when it
// is back: it costs a moment, and a phone may well have dropped the old
// connections by then.
const AWAY_FOR = 10_000

/** Every account's TDLib reopens its connections. */
const reconnect = (model: Model) =>
  model.fixturePreview
    ? []
    : model.accounts.map(account =>
        Commands.NetworkChanged.make({ accountId: account.id }),
      )

/**
 * The device's network changing (Wi-Fi to mobile data) while the page is
 * open, from the browser's Network Information API where it has one
 * (Chromium, and so Android's WebView).
 */
const networkChanges = (model: Model) =>
  model.fixturePreview || model.accounts.length === 0
    ? []
    : [
        Subscription.make('network', 'connection', () =>
          Stream.callback<Message>(
            Effect.fnUntraced(function* (queue) {
              const connection: unknown =
                typeof navigator === 'undefined'
                  ? undefined
                  : Reflect.get(navigator, 'connection')
              if (!(connection instanceof EventTarget)) {
                return
              }
              const changed = () =>
                Queue.offerUnsafe(queue, Message.ChangedNetwork())
              yield* Effect.acquireRelease(
                Effect.sync(() =>
                  connection.addEventListener('change', changed),
                ),
                () =>
                  Effect.sync(() =>
                    connection.removeEventListener('change', changed),
                  ),
              )
            }),
          ),
        ),
      ]

const onlineSubscriptions = (model: Model) =>
  model.fixturePreview
    ? []
    : model.accounts.map(account => {
        const online = model.visible && !model.settings.ghost
        return Subscription.make('online', `${account.id}\u0000${online}`, () =>
          Stream.fromEffect(
            Effect.tryPromise(() => setOnline(account.id, online)).pipe(
              Effect.match({
                onSuccess: () => Message.CompletedQuietly(),
                onFailure: () => Message.CompletedQuietly(),
              }),
            ),
          ),
        )
      })

// A notice shows this long, one that can be undone longer, an error until
// it could be read.
const NOTICE_FOR = '2500 millis'
const UNDO_FOR = '6 seconds'
const ERROR_FOR = '10 seconds'

/**
 * "Download all chats in the background": while the setting is on, each
 * signed-in account's client downloads every chat's history. Starting the
 * subscription starts it (again after a reload: the client resumes where
 * it got to); its end (switched off, logged out, the page closed) stops it.
 */
export const backgroundDownloads = (model: Model) =>
  model.fixturePreview || model.settings.download !== true
    ? []
    : model.accounts.map(account =>
        Subscription.make('background-download', account.id, accountId =>
          Stream.callback<Message>(() =>
            Effect.acquireRelease(
              Effect.ignore(
                Effect.tryPromise(() => setBackgroundDownload(accountId, true)),
              ),
              () =>
                Effect.ignore(
                  Effect.tryPromise(() =>
                    setBackgroundDownload(accountId, false),
                  ),
                ),
            ),
          ),
        ),
      )

// "Go to the first message" shows its popup only once loading takes this
// long, so a history already on this device opens without a flash.
const FIRST_LOAD_POPUP = '400 millis'

const firstLoadPopup = (model: Model) =>
  Option.match(model.firstLoad, {
    onNone: () => [],
    onSome: load =>
      load.shown
        ? []
        : [
            Subscription.make('first-load', load.chatId, chatId =>
              Stream.fromEffect(
                Effect.sleep(FIRST_LOAD_POPUP).pipe(
                  Effect.as(Message.RevealedFirstLoad({ chatId })),
                ),
              ),
            ),
          ],
  })

const noticeSubscription = (model: Model) =>
  model.notice === ''
    ? []
    : [
        Subscription.make('notice', model.notice, () =>
          Stream.fromEffect(
            Effect.sleep(
              undoable(model) === undefined && !undoablePeople(model)
                ? NOTICE_FOR
                : UNDO_FOR,
            ).pipe(Effect.as(Message.DismissedNotice())),
          ),
        ),
      ]

// A login's error stays: it says why the page is as it is.
const errorSubscription = (model: Model) =>
  model.error === '' || model.starting || showLogin(model)
    ? []
    : [
        Subscription.make('error', model.error, () =>
          Stream.fromEffect(
            Effect.sleep(ERROR_FOR).pipe(Effect.as(Message.DismissedError())),
          ),
        ),
      ]

export const subscriptions = ({ model }: { readonly model: Model }) => {
  const id = model.fixturePreview
    ? ''
    : model.login._tag === 'Qr' || asksAnswer(model.login)
      ? model.login.id
      : (networkLoginId(model.login) ?? '')
  const typing = [
    ...typingSubscription(model),
    ...liveSubscriptions(model),
    ...Duplicates.extrasSubscription(model),
    ...tickSubscription(model),
    ...WritingRules.writingSubscriptions(model),
    ...Rooms.roomSubscriptions(model),
    ...Rooms.countSubscriptions(model),
    ...PlayFiles.makingSubscriptions(model),
    ...searchSubscriptions(model),
    ...linkCardSubscriptions(model),
    ...SenderSearch.memberSearchSubscriptions(model),
    ...Stories.storyEndSubscriptions(model),
    ...noticeSubscription(model),
    ...errorSubscription(model),
    // Files pasted or dropped with no chat open: which one they go to is
    // asked (shareIn.ts).
    ...(Option.isNone(model.maybeOpenChatId) &&
    !model.starting &&
    !showLogin(model) &&
    !model.settingsOpen &&
    Option.isNone(model.accountPanel) &&
    Option.isNone(backMessage(model))
      ? [
          Subscription.make('files-in', 'none', () =>
            Stream.map(filesIn(document), files =>
              Message.DroppedFiles({ files }),
            ),
          ),
        ]
      : []),
    // Files pasted or dropped into the open chat (filesIn.ts); a dialog over
    // it takes none.
    ...(Option.isSome(model.maybeOpenChatId) &&
    Option.isNone(model.sendPreview) &&
    !model.settingsOpen &&
    Option.isNone(model.accountPanel)
      ? [
          Subscription.make('files-in', 'open', () =>
            Stream.map(filesIn(document), files =>
              Message.ChoseAttachment({ files }),
            ),
          ),
        ]
      : []),
    ...Places.placesSubscriptions(model),
    ...Speech.speechSubscriptions(model),
    ...onlineSubscriptions(model),
    ...Ghost.ghostSubscriptions(model),
    ...ownChatsSubscriptions(model),
    ...ReadHere.keptSubscriptions(model),
    ...Noticed.noticedSubscriptions(model),
    ...Noticed.seenSubscriptions(model),
    // "typing…" sent and shown (typing.ts); never sent in ghost mode.
    ...activitySubscriptions(model, isGhost),
    ...Notices.noticeSubscriptions(model),
    ...ShownChat.shownChatSubscriptions(model),
    HtmlSubscription.onVisibility(visible =>
      Message.ChangedVisibility({ visible, at: Date.now() }),
    ),
    HtmlSubscription.onCustomEvent(APP_EVENT, ({ detail }) =>
      typeof detail === 'boolean'
        ? Message.ChangedVisibility({ visible: detail, at: Date.now() })
        : undefined,
    ),
    // Before the accounts are back the chat waits in the app; restoring
    // takes it (CompletedRestore).
    ...(model.starting
      ? []
      : [
          HtmlSubscription.onCustomEvent(
            NOTIFIED_CHAT_EVENT,
            Message.NotifiedChat(),
          ),
          HtmlSubscription.onCustomEvent(
            ShareIn.SHARED_EVENT,
            Message.SharedIn(),
          ),
          HtmlSubscription.onCustomEvent(
            PhotoAppsView.PICKED_EVENT,
            Message.PickedIn(),
          ),
        ]),
    ...ShareIn.shareInSubscriptions(
      !model.starting && !showLogin(model),
      model,
    ),
    ...ShareTargets.shareTargetSubscriptions(model),
    ...PhotoAppsView.photoAppSubscriptions(
      !model.starting && !showLogin(model),
      model,
    ),
    ...networkChanges(model),
    Pictures.brokenPictures,
    mobileDataSubscription,
    ...lookSubscriptions(model),
    ...Export.exportSubscriptions(model),
    ...Lock.appLockSubscriptions(model),
    ...languageSubscriptions(model),
    ...backgroundDownloads(model),
    ...firstLoadPopup(model),
    ...Later.laterSubscriptions(model),
    ...AddressBook.addressBookSubscriptions(model),
    HtmlSubscription.onConnectivity(online =>
      Message.ChangedConnectivity({ online }),
    ),
    // Only while something can close: otherwise the event stays
    // uncancelled and the shell does its own Back.
    ...Option.match(backMessage(model), {
      onNone: () => [],
      onSome: message => [
        HtmlSubscription.onCustomEvent(BACK_EVENT, message, {
          preventDefault: true,
        }),
      ],
    }),
    Shortcuts.shortcutSubscription(model),
  ]
  if (id === '') {
    return typing
  }
  return [
    ...typing,
    Subscription.make('qr', id, loginId =>
      Stream.fromEffectSchedule(
        Effect.sleep('200 millis').pipe(
          Effect.andThen(Effect.tryPromise(() => pollAccount(loginId))),
          Effect.map(result =>
            Message.SucceededAuthenticate({ result, sourceId: loginId }),
          ),
          Effect.catch(error =>
            Effect.succeed(
              Message.FailedAuthenticate({
                error: loginError(error.cause),
                sourceId: loginId,
              }),
            ),
          ),
        ),
        Schedule.spaced('200 millis'),
      ),
    ),
  ]
}

export const App = AppDef.make({
  init: $ =>
    $.set(
      UiStruct.evolve(
        { ...initialModel, ...PhoneForm.startCountries() },
        {
          theme: () => startTheme(storedSettings(), storedTheme()),
          settings: () => storedSettings(),
          readHere: () => ReadHere.kept(),
          shownChats: () => restoredShownChats(),
          wallpaper: () => storedPicture(),
          recentEmoji: () => storedRecentEmoji(),
          stories: () => initialStories(storedSeen()),
          outgoing: () => Outgoing.restored(),
          unsentOf: () => Unsent.accountsWithTexts(),
          starting: () => true,
          status: () => 'Busy' as const,
          inApp: () => inApp(),
          androidApp: () => inAndroidApp(),
          appLock: () => Lock.restoredLock(),
        },
      ),
    ).pipe(next => {
      const shell = [
        ...Lock.lockStarts(next.model.appLock),
        ...(next.model.settings.streamer
          ? [Commands.SetSecure.make({ secure: true })]
          : []),
        // The Android app keeps the mode for pushes that come while the
        // page is closed; this keeps it in step with the setting.
        ...(next.model.androidApp
          ? [
              Commands.SetPushMode.make({
                native: next.model.settings.nativePush === true,
              }),
              Commands.SetStayConnected.make({
                network: 'whatsapp',
                on: next.model.settings.stayConnected !== false,
              }),
              Commands.SetStayConnected.make({
                network: 'messenger',
                on: next.model.settings.stayMessenger === true,
              }),
            ]
          : []),
      ]
      return next.run(Restore.make(), ...shell)
    }),
  update,
  view,
  subscriptions,
})
