/**
 * Tells the app which chats of the own accounts are the same (ones.ts), as
 * they are and each time that changes. It keeps them for notifications with
 * no page (crates/share/src/own_chats.rs): one for a group several accounts
 * are in, opened and answered as the account it is written as, and none for
 * what one own account writes to another.
 */
import * as Effect from 'effect/Effect'
import * as Stream from 'effect/Stream'
import { Subscription } from 'effect/ui'

import { shownAccounts } from './duplicates'
import type { Model } from './main'
import { Message } from './message'
import { accountOfChat } from './networks'
import { indexOf } from './oneIndex'
import { chosenChat } from './ones'
import { keepOwnTable } from './pushOwn'
import { inApp, invoke } from './telegram'

type Told = Pick<
  Model,
  | 'accounts'
  | 'connection'
  | 'faces'
  | 'fixturePreview'
  | 'settings'
  | 'writing'
>

/** What the app is told: `Table` in own_chats.rs. */
export const ownChatsTable = (model: Told) => {
  const chats: Record<
    string,
    ReadonlyArray<{ readonly account: string; readonly chat: string }>
  > = {}
  for (const [id, ids] of indexOf(model).together) {
    const name = indexOf(model).names.get(id)
    if (name === undefined || id !== ids[0]) {
      continue
    }
    const first = chosenChat(model, id)
    chats[name] = [first, ...ids.filter(other => other !== first)].flatMap(
      chat => {
        const account = accountOfChat(model.accounts, chat)
        return account === undefined ? [] : [{ account: account.id, chat }]
      },
    )
  }
  return {
    accounts: Object.fromEntries(
      shownAccounts(model).flatMap(({ id, network, user }) =>
        user === undefined || user === '' ? [] : [[id, { network, user }]],
      ),
    ),
    chats,
  }
}

type Last = { readonly model: Told; readonly key: string }
let last: Last | undefined

/** The table as text, made anew only when something it is of has changed. */
const keyOf = (model: Told): string => {
  if (
    last === undefined ||
    last.model.accounts !== model.accounts ||
    last.model.faces !== model.faces ||
    last.model.connection !== model.connection ||
    last.model.settings.writeAs !== model.settings.writeAs ||
    last.model.writing.shut !== model.writing.shut
  ) {
    last = { model, key: JSON.stringify(ownChatsTable(model)) }
  }
  return last.key
}

/** How many changes this page told the app. */
let told = 0

export const ownChatsSubscriptions = (model: Told) =>
  model.fixturePreview || model.accounts.length === 0
    ? []
    : [
        Subscription.make('own-chats', keyOf(model), () =>
          Stream.fromEffect(
            Effect.tryPromise(async () => {
              const table = ownChatsTable(model)
              // The site's push workers read the page's own store.
              if (!inApp() && 'caches' in globalThis) {
                await keepOwnTable(table)
              }
              await invoke('across', {
                command: 'own_chats',
                args: {
                  ...table,
                  // Two changes on their way may overtake each other.
                  page: String(performance.timeOrigin),
                  nth: ++told,
                },
              })
            }).pipe(
              // Told again with the next change; until then each account
              // notifies for itself.
              Effect.match({
                onSuccess: () => Message.CompletedQuietly(),
                onFailure: () => Message.CompletedQuietly(),
              }),
            ),
          ),
        ),
      ]
