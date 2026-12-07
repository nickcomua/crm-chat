import * as Schema from 'effect/Schema'
import { UiSchema } from 'effect/ui'

import { ChatLine, LiveEvent, Presence, StoredFace } from './chatFace'
import { Account, AuthResult, ChatSchema } from './telegram'

export const Secret = Schema.Redacted(Schema.String)
export const RuntimeCredentials = UiSchema.TaggedEnum({
  Absent: {},
  Present: { apiId: Schema.String, apiHash: Secret },
})

/** A voice note or audio file the player can play. */
export const AudioTrack = Schema.Struct({
  chatId: Schema.String,
  messageId: Schema.String,
  fileId: Schema.Number,
  mime: Schema.String,
  duration: Schema.Number,
})
export type AudioTrack = typeof AudioTrack.Type

// A File is not plain data: it travels in a message, never in the Model.
const Files = Schema.Array(Schema.instanceOf(File))

export const Message = UiSchema.TaggedEnum({
  UpdatedApiId: { value: Schema.String },
  UpdatedApiHash: { value: Secret },
  UpdatedPhone: { value: Secret },
  ClickedCountry: {},
  SelectedCountry: { iso: Schema.String },
  ClickedPhoneForm: {},
  ClickedPasskey: {},
  ClickedTheme: {},
  ClickedFolder: {
    folder: Schema.Literals(['All', 'Personal', 'Groups', 'Channels']),
  },
  UpdatedAnswer: { value: Secret },
  UpdatedQuery: { value: Schema.String },
  UpdatedDraft: { value: Schema.String },
  ClickedPhoneLogin: {},
  ClickedQrLogin: {},
  SubmittedAnswer: {},
  ClickedAddAccount: {},
  ClickedCancel: {},
  SelectedAccount: { id: Schema.String },
  ClickedRefresh: {},
  ClickedChat: { id: Schema.String },
  ClickedBack: {},
  ClickedMenu: {},
  ClickedMore: {},
  ClickedHeaderMenu: {},
  ClickedHeaderSearch: {},
  ClickedCall: {},
  ClickedEmoji: {},
  // Recording a voice message: start, the recorder's ticks, and the end.
  ClickedRecordVoice: {},
  ClickedCancelRecording: {},
  ClickedSendRecording: {},
  RecordingTicked: { elapsed: Schema.Number, level: Schema.Number },
  RecordedVoice: { file: Schema.instanceOf(File), duration: Schema.Number },
  RecordingFailed: { error: Schema.String },
  ClickedSend: {},
  ClickedAutoDelete: {},
  ClickedAutoDeleteChoice: { value: Schema.String },
  ClickedMute: {},
  ClickedDeleteChat: {},
  ClickedDismissMenu: {},
  // The menu's Saved messages: opens the chat with oneself.
  ClickedSavedMessages: {},
  GotSavedMessages: { accountId: Schema.String, chat: ChatSchema },
  CompletedLoadAppCredentials: { credentials: RuntimeCredentials },
  CompletedRestore: {
    accounts: Schema.Array(Account),
    faces: Schema.optional(Schema.Array(StoredFace)),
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
    // The page's oldest message id, including messages without text.
    oldestId: Schema.optional(Schema.String),
    // No messages before this page.
    complete: Schema.optional(Schema.Boolean),
  },
  FailedOlderHistory: { id: Schema.String },
  PausedTyping: {},
  ReceivedLive: { accountId: Schema.String, events: Schema.Array(LiveEvent) },
  LoadedFile: { key: Schema.String, url: Schema.String },
  FailedFile: { key: Schema.String },
  ClickedMedia: { fileId: Schema.Number, mime: Schema.String },
  ClickedOpenSecret: { chatId: Schema.String, messageId: Schema.String },
  // A message Telegram refused: send it again, or give it up.
  ClickedRetrySend: { chatId: Schema.String, messageId: Schema.String },
  ClickedDeleteFailed: { chatId: Schema.String, messageId: Schema.String },
  ClickedViewMedia: { chatId: Schema.String, messageId: Schema.String },
  ClickedPlayAudio: { track: AudioTrack },
  // A tap on the waveform or progress bar: play from that point.
  ClickedSeekAudio: { track: AudioTrack, fraction: Schema.Number },
  ReportedAudio: {
    time: Schema.Number,
    duration: Schema.Number,
    playing: Schema.Boolean,
    ended: Schema.Boolean,
  },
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
  ClickedSaveFile: { fileId: Schema.Number, name: Schema.String },
  // Files picked with the paper clip.
  ChoseAttachment: { files: Files },
  LoadedPresence: { chatId: Schema.String, presence: Presence },
  CompletedQuietly: {},
  CompletedSaveDraft: {},
  // `localUrl`: the picked file, shown while it uploads.
  SentMessage: {
    id: Schema.String,
    line: ChatLine,
    localUrl: Schema.optional(Schema.String),
  },
  FailedSend: { id: Schema.String, text: Schema.String, error: Schema.String },
  ScrolledThread: { id: Schema.String, first: Schema.Number },
  FailedRefresh: {},
  CompletedDisconnect: {},
})
export type Message = typeof Message.Type
