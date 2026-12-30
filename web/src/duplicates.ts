/**
 * One user, one account. Logging in again as somebody already here renews
 * that account (crates/network's `renewal.rs`): the client answers with the
 * account the page has, whose files and chats it reads again.
 *
 * An account added twice before that existed stays until the person removes
 * one; nothing is logged out by itself. Of the two the page uses one, and
 * the other (`extraAccounts`) only shows in the account manager, as "Added
 * twice": its chats are the first one's, so they are neither listed nor
 * searched nor notified a second time. Two different users in the same chat
 * are no duplicates, and both keep it.
 */
import * as Effect from 'effect/Effect'
import * as Schema from 'effect/Schema'
import * as Stream from 'effect/Stream'
import { Command, type Component, Subscription } from 'effect/ui'

import { type StoredFace, connectionEnded } from './chatFace'
import * as Commands from './commands'
import { mapGhostChats } from './ghost'
import type { Model } from './main'
import { Message } from './message'
import type { Account } from './telegram'
import { english, t } from './words'

type Step = Component.Step<Model, Message, never>
type Known = Pick<Model, 'accounts' | 'connection'>

export const RENEWED = english(
  'This account was already added; its login was renewed.',
)

const sameUser = (one: Account, other: Account): boolean =>
  one.id !== other.id &&
  one.network === other.network &&
  (one.user ?? '') !== '' &&
  one.user === other.user

/** Whether the first of two logins of one user is the one to use. */
const goesFirst = (model: Known, one: Account, other: Account): boolean => {
  const works = (account: Account) => {
    const state = model.connection[account.id]
    return connectionEnded(state) || state === 'ActionRequired' ? 0 : 1
  }
  const order =
    works(one) - works(other) || (one.added ?? 0) - (other.added ?? 0)
  return order === 0 ? one.id > other.id : order > 0
}

/**
 * The accounts that are here twice: of each user on each network all but
 * one, which is one whose login works, and of those the one added last. The
 * same rule as `extras` in crates/network/src/renewal.rs.
 */
export const extraAccounts = (model: Known): ReadonlySet<string> =>
  new Set(
    model.accounts
      .filter(account =>
        model.accounts.some(
          other => sameUser(account, other) && goesFirst(model, other, account),
        ),
      )
      .map(account => account.id),
  )

/** The accounts whose chats the page shows. */
export const shownAccounts = (model: Known): ReadonlyArray<Account> => {
  const extra = extraAccounts(model)
  return extra.size === 0
    ? model.accounts
    : model.accounts.filter(account => !extra.has(account.id))
}

/**
 * The account a login's result takes the place of: the one it renewed, or
 * one of the same user that had been logged out, where the client could not
 * keep its id (Telegram in the browser).
 */
export const renewedBy = (model: Known, result: Account): Account | undefined =>
  model.accounts.find(account => account.id === result.id) ??
  model.accounts.find(
    account =>
      sameUser(account, result) && model.connection[account.id] === 'LoggedOut',
  )

const without = <A>(
  record: Readonly<Record<string, A>>,
  accountId: string,
  separator: string,
): Record<string, A> =>
  Object.fromEntries(
    Object.entries(record).filter(
      ([key]) => !key.startsWith(`${accountId}${separator}`),
    ),
  )

/**
 * Puts a renewed account where the old one was. What the page read through
 * the old session goes: file ids are a session's own.
 */
export const renew = (
  $: Step,
  old: Account,
  account: Account,
  faces: ReadonlyArray<StoredFace>,
): Step => {
  const { [old.id]: _connection, ...connection } = $.model.connection
  const { [old.id]: _trouble, ...trouble } = $.model.trouble
  const moved = (chatId: string): string =>
    chatId.startsWith(`${old.id}:`)
      ? `${account.id}${chatId.slice(old.id.length)}`
      : chatId
  return $.evolve({
    accounts: accounts =>
      accounts.map(known => (known.id === old.id ? account : known)),
    selectedAccountId: account.id,
    connection,
    trouble,
    faces: current => [
      ...current.filter(face => !face.id.startsWith(`${old.id}:`)),
      ...faces,
    ],
    files: files => without(files, old.id, ':'),
    transfers: transfers => without(transfers, old.id, ':'),
    customEmoji: known => without(known, old.id, '\u0000'),
    pinnedBar: known => without(known, old.id, ':'),
    settings: settings => ({
      ...mapGhostChats(settings, moved),
      ...(settings.quietAccounts === undefined
        ? {}
        : {
            quietAccounts: settings.quietAccounts.map(id =>
              id === old.id ? account.id : id,
            ),
          }),
    }),
    renewals: renewals => ({
      ...renewals,
      [account.id]: (renewals[account.id] ?? 0) + 1,
    }),
    notice: t(RENEWED),
  })
}

/** The accounts whose notifications the person turned off on this phone
 *  (accountPushes.ts). */
export const quietAccounts = (model: Model): ReadonlyArray<string> =>
  model.settings.quietAccounts ?? []

/** Those, and `extra`, which are here twice: they get no pushes. */
export const silenced = (
  model: Model,
  extra: Iterable<string>,
): ReadonlyArray<string> =>
  [...new Set([...extra, ...quietAccounts(model)])].sort()

/** The Android app gives these accounts no pushes (`Pushes.silence`). */
export const SilenceAccounts = Command.make(
  'SilenceAccounts',
  { args: { accountIds: Schema.Array(Schema.String) } },
  ({ accountIds }) =>
    Effect.sync(() => {
      const bridge: unknown = Reflect.get(globalThis, 'CrmAndroid')
      if (typeof bridge === 'object' && bridge !== null) {
        const set: unknown = Reflect.get(bridge, 'silenceAccounts')
        if (typeof set === 'function') {
          Reflect.apply(set, bridge, [accountIds.join(' ')])
        }
      }
      return Message.CompletedQuietly()
    }),
)

/** Tells the update which accounts are extra, at the start and on change. */
export const extrasSubscription = (model: Model) =>
  model.fixturePreview || model.starting || model.accounts.length === 0
    ? []
    : [
        Subscription.make(
          'extra-accounts',
          [...extraAccounts(model)].sort().join(' '),
          ids =>
            Stream.succeed(
              Message.ChangedExtras({
                accountIds: ids === '' ? [] : ids.split(' '),
              }),
            ),
        ),
      ]

/**
 * An extra account notifies nobody: its chats' pushes come through the
 * other one. `register` gives those accounts their pushes.
 */
export const changedExtras = (
  $: Step,
  accountIds: ReadonlyArray<string>,
  notifying: boolean,
  register: (step: Step, accounts: ReadonlyArray<Account>) => Step,
): Step => {
  const { model } = $
  if (model.androidApp) {
    return $.run(
      SilenceAccounts.make({ accountIds: silenced(model, accountIds) }),
    )
  }
  const extra = model.accounts
    .filter(
      account =>
        account.network === 'telegram' && accountIds.includes(account.id),
    )
    .map(account => account.id)
  return notifying && extra.length > 0
    ? register(
        $.run(Commands.DisablePush.make({ accountIds: extra })),
        shownAccounts(model),
      )
    : $
}

/** Whether an account is one too many. */
export const isExtra = (model: Known, accountId: string): boolean =>
  extraAccounts(model).has(accountId)
