/*
 * The shapes of an account's settings on its network (accountPanel.ts,
 * crates/core/src/settings.rs): what the Model keeps of the panel, and its
 * messages, which `main.ts` and `message.ts` add to their own.
 */
import * as Schema from 'effect/Schema'

import { SpamChat } from './spamSchema'

const words = Schema.optional(Schema.String)

/** A device or app the account is logged in on. */
export const Device = Schema.Struct({
  id: Schema.String,
  name: Schema.String,
  app: words,
  system: words,
  place: words,
  address: words,
  since: Schema.Number,
  active: Schema.Number,
  current: Schema.Boolean,
  // The network is not sure the person logged in there.
  doubtful: Schema.optional(Schema.Boolean),
  canEnd: Schema.Boolean,
})
export type Device = typeof Device.Type

/** How an account's pushes stand on this phone (crates/core/src/push.rs). */
export const PushState = Schema.Struct({
  address: Schema.Boolean,
  given: Schema.optional(Schema.Number),
  refused: words,
  last: Schema.optional(Schema.Number),
})
export type PushState = typeof PushState.Type

export const DeviceList = Schema.Struct({
  devices: Schema.Array(Device),
  endsOthers: Schema.Boolean,
  idleDays: Schema.optional(Schema.Number),
  idleChoices: Schema.optional(Schema.Array(Schema.Number)),
})
export type DeviceList = typeof DeviceList.Type

export const Birthday = Schema.Struct({
  day: Schema.Number,
  month: Schema.Number,
  year: Schema.optional(Schema.Number),
})
export type Birthday = typeof Birthday.Type

export const NameColour = Schema.Struct({
  id: Schema.String,
  day: Schema.Array(Schema.String),
  night: Schema.Array(Schema.String),
})

/** What the account says of itself, but for its photo and bio. */
export const OwnDetails = Schema.Struct({
  name: Schema.String,
  lastName: words,
  username: words,
  link: words,
  number: words,
  birthday: Schema.optional(Birthday),
  colour: words,
  colours: Schema.optional(Schema.Array(NameColour)),
  can: Schema.Array(
    Schema.Literals(['name', 'lastName', 'username', 'birthday', 'colour']),
  ),
  nameLimit: Schema.optional(Schema.Number),
  note: words,
})
export type OwnDetails = typeof OwnDetails.Type

export const PrivacyKey = Schema.Literals([
  'lastSeen',
  'online',
  'photo',
  'bio',
  'birthday',
  'number',
  'foundByNumber',
  'forwards',
  'messages',
  'calls',
  'groups',
  'voice',
  'readReceipts',
  'stories',
  'activityStatus',
])
export type PrivacyKey = typeof PrivacyKey.Type

export const Audience = Schema.Literals(['everyone', 'contacts', 'nobody'])
export type Audience = typeof Audience.Type

export const Named = Schema.Struct({
  user: Schema.String,
  name: Schema.String,
})
export type Named = typeof Named.Type

export const PrivacySetting = Schema.Struct({
  key: PrivacyKey,
  audience: Audience,
  choices: Schema.Array(Audience),
  always: Schema.optional(Schema.Array(Named)),
  never: Schema.optional(Schema.Array(Named)),
  namesAlways: Schema.Boolean,
  namesNever: Schema.Boolean,
  // Parts of it that are kept and cannot be shown here.
  also: words,
  note: words,
})
export type PrivacySetting = typeof PrivacySetting.Type

export const BlockedPage = Schema.Struct({
  blocked: Schema.Array(Named),
  next: words,
})
export type BlockedPage = typeof BlockedPage.Type

export const StorageKind = Schema.Literals([
  'photos',
  'videos',
  'voice',
  'music',
  'files',
  'small',
  'other',
])
export type StorageKind = typeof StorageKind.Type

/** What the network's files take on this device. */
export const StorageUse = Schema.Struct({
  parts: Schema.Array(
    Schema.Struct({
      kind: StorageKind,
      size: Schema.Number,
      count: Schema.Number,
    }),
  ),
  chats: Schema.Array(
    Schema.Struct({
      chatId: Schema.String,
      title: Schema.String,
      size: Schema.Number,
      count: Schema.Number,
    }),
  ),
  database: Schema.Number,
  onlyHere: Schema.Number,
})
export type StorageUse = typeof StorageUse.Type

export const EmailCode = Schema.Struct({
  to: Schema.String,
  length: Schema.Number,
})
export type EmailCode = typeof EmailCode.Type

export const PasswordState = Schema.Struct({
  on: Schema.Boolean,
  hint: words,
  recovery: Schema.Boolean,
  unconfirmed: Schema.optional(EmailCode),
  loginEmail: words,
  canSetLoginEmail: Schema.Boolean,
})
export type PasswordState = typeof PasswordState.Type

export const Passkey = Schema.Struct({
  id: Schema.String,
  name: Schema.String,
  added: Schema.Number,
  used: Schema.Number,
})
export type Passkey = typeof Passkey.Type

/** The panel's pages; `Menu` lists those the network has. */
export const AccountPage = Schema.Literals([
  'Menu',
  'Devices',
  'Details',
  'Privacy',
  'NewChats',
  'Blocked',
  'Spam',
  'Storage',
  'Password',
  'Passkeys',
])
export type AccountPage = typeof AccountPage.Type

/** A call to the account's network, with its arguments. */
const call = {
  command: Schema.String,
  args: Schema.Record(Schema.String, Schema.Unknown),
}

/**
 * What the person is asked before a call: one question after another. What
 * can lock or log out the account has two.
 */
export const Asking = Schema.Struct({
  ...call,
  questions: Schema.Array(Schema.String),
  // The button that says yes to the last one.
  act: Schema.String,
})
export type Asking = typeof Asking.Type

/** One account's settings on its network, over the settings. */
export const AccountPanel = Schema.Struct({
  accountId: Schema.String,
  title: Schema.String,
  page: AccountPage,
  // A call is on its way: nothing else is pressed meanwhile.
  busy: Schema.Boolean,
  // Why the network did not do it.
  note: Schema.String,
  asking: Schema.Option(Asking),
  // What is written in the page's fields, by their names.
  fields: Schema.Record(Schema.String, Schema.String),
  // The part of the page that is open: a privacy setting, a form.
  part: Schema.String,
  pushes: Schema.Option(PushState),
  devices: Schema.Option(DeviceList),
  details: Schema.Option(OwnDetails),
  privacy: Schema.Option(Schema.Array(PrivacySetting)),
  newChatTimer: Schema.Option(Schema.Number),
  blocked: Schema.Option(BlockedPage),
  spam: Schema.Option(Schema.Array(SpamChat)),
  storage: Schema.Option(StorageUse),
  password: Schema.Option(PasswordState),
  passkeys: Schema.Option(Schema.Array(Passkey)),
  // Where the code that is waited for went.
  code: Schema.Option(EmailCode),
  // Whom a search found, to be named in a setting.
  found: Schema.Array(Named),
})
export type AccountPanel = typeof AccountPanel.Type

/** The panel's messages, which `message.ts` adds to its own. */
export const accountPanelMessages = {
  // "Settings" on an account in Settings, Accounts, or words elsewhere that
  // lead to one of its pages.
  ClickedAccountSettings: {
    accountId: Schema.String,
    page: Schema.optional(AccountPage),
  },
  ClosedAccountSettings: {},
  // The switch of an account's notifications on this phone (accountPushes.ts).
  ToggledAccountNotices: { accountId: Schema.String },
  OpenedAccountPage: { page: AccountPage },
  OpenedAccountPart: { part: Schema.String },
  UpdatedAccountField: { field: Schema.String, value: Schema.String },
  // The person wants a call made: at once, or after the questions.
  AskedAccountCall: {
    ...call,
    questions: Schema.Array(Schema.String),
    act: Schema.String,
  },
  AnsweredAccountQuestion: { yes: Schema.Boolean },
  CompletedAccountCall: {
    accountId: Schema.String,
    command: Schema.String,
    value: Schema.Unknown,
  },
  FailedAccountCall: {
    accountId: Schema.String,
    command: Schema.String,
    error: Schema.String,
  },
}
