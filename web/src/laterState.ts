/**
 * The page's state and messages for what the person put off on this device:
 * reminders of a chat or a message, and snoozed chats (crates/core's
 * `later.rs`), and the desktop app's own settings (desktop/src's
 * `background.rs`). Schemas only: `message.ts` merges these messages, so
 * this module imports none of the page's Components. Views, Commands and
 * updates are in `later.ts`.
 */
import * as Option from 'effect/Option'
import * as Schema from 'effect/Schema'

/** A reminder, as crates/core's `Reminder` says it; times are Unix seconds. */
export const Reminder = Schema.Struct({
  id: Schema.String,
  account: Schema.String,
  chatId: Schema.String,
  messageId: Schema.optional(Schema.String),
  title: Schema.String,
  text: Schema.String,
  at: Schema.Number,
  fired: Schema.Boolean,
})
export type Reminder = typeof Reminder.Type

/** A snoozed chat; without `until` it waits for a new message alone. */
export const Snooze = Schema.Struct({
  account: Schema.String,
  chatId: Schema.String,
  title: Schema.String,
  until: Schema.optional(Schema.Number),
  newest: Schema.Number,
})
export type Snooze = typeof Snooze.Type

/** A text the app sends at its time, where the network schedules none. */
export const LaterSend = Schema.Struct({
  id: Schema.String,
  network: Schema.String,
  account: Schema.String,
  chatId: Schema.String,
  title: Schema.String,
  text: Schema.String,
  at: Schema.Number,
  tried: Schema.Boolean,
  // Why it did not go.
  problem: Schema.optional(Schema.String),
})
export type LaterSend = typeof LaterSend.Type

/** Everything put off (`Later`). */
export const Later = Schema.Struct({
  reminders: Schema.Array(Reminder),
  snoozes: Schema.Array(Snooze),
  sends: Schema.optional(Schema.Array(LaterSend)),
})
export type Later = typeof Later.Type

/** A change, as crates/core's `LaterChange` reads it. */
export const LaterChange = Schema.Union([
  Schema.TaggedStruct('Remind', {
    account: Schema.String,
    chatId: Schema.String,
    messageId: Schema.optional(Schema.String),
    title: Schema.String,
    text: Schema.String,
    at: Schema.Number,
  }),
  Schema.TaggedStruct('SendAt', {
    network: Schema.String,
    account: Schema.String,
    chatId: Schema.String,
    title: Schema.String,
    text: Schema.String,
    at: Schema.Number,
  }),
  Schema.TaggedStruct('SendNow', { id: Schema.String }),
  Schema.TaggedStruct('DropSend', { id: Schema.String }),
  Schema.TaggedStruct('Forget', { id: Schema.String }),
  Schema.TaggedStruct('Snooze', {
    account: Schema.String,
    chatId: Schema.String,
    title: Schema.String,
    until: Schema.optional(Schema.Number),
    newest: Schema.Number,
  }),
  Schema.TaggedStruct('Unsnooze', { chatId: Schema.String }),
  Schema.TaggedStruct('Arrived', {
    chatId: Schema.String,
    date: Schema.Number,
  }),
  Schema.TaggedStruct('LoggedOut', { account: Schema.String }),
])
export type LaterChange = typeof LaterChange.Type

/** The desktop app's settings, and whether a tray icon shows. */
export const DesktopSettings = Schema.Struct({
  closeToTray: Schema.Boolean,
  openAtLogin: Schema.Boolean,
  tray: Schema.Boolean,
})
export type DesktopSettings = typeof DesktopSettings.Type

export const LaterState = Schema.Struct({
  reminders: Schema.Array(Reminder),
  snoozes: Schema.Array(Snooze),
  sends: Schema.Array(LaterSend),
  // When the two above were read, in Unix seconds; 0 before.
  readAt: Schema.Number,
  // Choosing a time: to be reminded, for a chat to come back, for what is
  // written to go, or for a chat to be heard again.
  picker: Schema.Option(
    Schema.Struct({
      kind: Schema.Literals(['Remind', 'Snooze', 'Send', 'Mute']),
      chatId: Schema.String,
      messageId: Schema.optional(Schema.String),
      date: Schema.String,
      time: Schema.String,
      error: Schema.String,
    }),
  ),
  // "Reminders and snoozed chats", open.
  listOpen: Schema.Boolean,
  // A clicked notification's reminder, until the reminders are read.
  opening: Schema.Option(Schema.String),
  desktop: Schema.Option(DesktopSettings),
})
export type LaterState = typeof LaterState.Type

export const initialLater: LaterState = {
  reminders: [],
  snoozes: [],
  sends: [],
  readAt: 0,
  picker: Option.none(),
  listOpen: false,
  opening: Option.none(),
  desktop: Option.none(),
}

export const laterMessages = {
  // A time came, or the shell says something changed: read again.
  LaterCame: {},
  // `now` is the clock it was read by; `due` are reminders the page itself
  // has to show (the browser; the apps notify of theirs).
  LoadedLater: {
    later: Later,
    now: Schema.Number,
    due: Schema.optional(Schema.Array(Reminder)),
  },
  FailedLater: { error: Schema.String },
  ClickedRemind: {
    chatId: Schema.String,
    messageId: Schema.optional(Schema.String),
  },
  ClickedSendLater: {},
  ClickedSendNow: { id: Schema.String },
  ClickedDropSend: { id: Schema.String },
  ClickedSnooze: { chatId: Schema.String },
  ClickedUnsnooze: { chatId: Schema.String },
  // The picker: a ready choice (none: until a new message), or its fields.
  ChoseLater: { at: Schema.optional(Schema.Number) },
  UpdatedLaterDate: { value: Schema.String },
  UpdatedLaterTime: { value: Schema.String },
  ConfirmedLater: {},
  ClosedLaterPicker: {},
  ClickedLaterList: {},
  ClosedLaterList: {},
  ClickedReminder: { id: Schema.String },
  ClickedForgetReminder: { id: Schema.String },
  ClickedSnoozedChat: { chatId: Schema.String },
  // The desktop's settings.
  AskedDesktopSettings: {},
  LoadedDesktopSettings: { settings: DesktopSettings },
  ToggledCloseToTray: {},
  ToggledOpenAtLogin: {},
} as const
