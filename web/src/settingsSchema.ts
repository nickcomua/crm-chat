/**
 * The pages of the app's own settings (settingsView.ts), their messages, and
 * the names pages go by when the focus is given back. Schemas only, so the
 * Model and the messages can use them without importing the views.
 */
import * as Schema from 'effect/Schema'

/** `Home` is the list: beside it, on a wide screen, the first page. */
export const SettingsTab = Schema.Literals([
  'Home',
  'Privacy',
  'Notifications',
  'Appearance',
  'Chats',
  'Data',
  'Contacts',
  'Shortcuts',
  'Transcription',
  'Language',
])
export type SettingsTab = typeof SettingsTab.Type

/** Spread into `Message`. */
export const settingsMessages = {
  // The menu's Accounts: the settings, which begin with them.
  ClickedAccounts: {},
  ClickedSettingsTab: { tab: SettingsTab },
  UpdatedSettingsQuery: { value: Schema.String },
}

/** The name of an account's page, or of a part of one (`data-opens`). */
export const opensPage = (
  accountId: string,
  page = 'Menu',
  part = '',
): string => [accountId, page, part].join('|')
