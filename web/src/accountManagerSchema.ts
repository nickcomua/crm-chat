/**
 * What the page keeps for the account manager (Settings, Accounts), and its
 * messages. Schemas only, so the Model and the messages can use them
 * without importing the view (`accountManager.ts`).
 */
import * as Schema from 'effect/Schema'

/** The settings' tabs. */
export const SettingsTab = Schema.Literals([
  'General',
  'Accounts',
  'Contacts',
  'Shortcuts',
  'Transcription',
])
export type SettingsTab = typeof SettingsTab.Type

/** What is waiting for the person to say which account it is for. */
export const AccountChooser = Schema.Struct({
  what: Schema.Union([
    Schema.Struct({ _tag: Schema.Literal('SavedMessages') }),
    Schema.Struct({ _tag: Schema.Literal('Starred') }),
    // A Telegram link tapped in another network's chat.
    Schema.Struct({ _tag: Schema.Literal('Link'), url: Schema.String }),
  ]),
  accountIds: Schema.Array(Schema.String),
})
export type AccountChooser = typeof AccountChooser.Type

/** Spread into `Message`. */
export const accountMessages = {
  // The menu's Accounts: the settings, on their Accounts tab.
  ClickedAccounts: {},
  ClickedSettingsTab: { tab: SettingsTab },
  // An account its network logged out: the network's login begins.
  ClickedAccountLogin: { accountId: Schema.String },
  ChoseAccount: { accountId: Schema.String },
  ClosedAccountChooser: {},
  // Which accounts are here twice (duplicates.ts).
  ChangedExtras: { accountIds: Schema.Array(Schema.String) },
}
