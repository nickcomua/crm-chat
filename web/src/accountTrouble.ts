// Why an account's chats are not in the chat list: the line above the list
// for each account that could not be loaded, and what an empty list or an
// empty encrypted chat says instead of looking broken.
//
// Every account's chats share the list, so once there are several each is
// named here; the connection's own line (`connectionLine`) says it all while
// there is one.
//
// An account its network paused until the person does something on its own
// site says so there too, with that page to open and a way to say it is done.

import type { Html } from 'effect/ui/html'

import { type Connection, connectionEnded, connectionLabel } from './chatFace'
import { shownAccounts } from './duplicates'
import type { Model } from './main'
import { Message } from './message'
import {
  type Network,
  accountOfChat,
  networkName,
  triesAgain,
} from './networks'
import type { Account } from './telegram'
import { t, told } from './words'

/** The accounts a tab of the chat list is about: a network's, or all. */
const accountsOf = (model: Model, network: Network | undefined) =>
  network === undefined
    ? shownAccounts(model)
    : shownAccounts(model).filter(account => account.network === network)

/** An account in a line about it: its network, and which one of several. */
const nameOf = (model: Model, account: Account): string =>
  accountsOf(model, account.network).length > 1
    ? `${networkName[account.network]} (${account.title})`
    : networkName[account.network]

/**
 * What an open chat's header says while its account has no way to the
 * network: on a phone the chat covers the list's own line. "" otherwise.
 */
export const chatOffline = (model: Model, chatId: string): string => {
  const account = accountOfChat(model.accounts, chatId)
  const state = account && model.connection[account.id]
  return model.fixturePreview ||
    state === undefined ||
    connectionEnded(state) ||
    state === 'ActionRequired'
    ? ''
    : !model.browserOnline || state === 'WaitingForNetwork'
      ? connectionLabel('WaitingForNetwork')
      : state === 'Connecting' || state === 'ConnectingToProxy'
        ? connectionLabel(state)
        : ''
}

/**
 * The line over the chat list while the accounts are not all connected, and
 * whether nothing is on its way any more: the one account's connection; of
 * several, those still trying (the ones that ended are named by
 * `troublesIn`). Undefined when there is nothing to say.
 */
export const connectionLine = (
  model: Model,
): { readonly text: string; readonly ended: boolean } | undefined => {
  if (model.fixturePreview) {
    return undefined
  }
  const stateOf = (account: Account): Connection | undefined =>
    model.connection[account.id]
  // Nothing is on its way for a connection that ended, nor for one that
  // waits for the person.
  const settled = (account: Account): boolean =>
    connectionEnded(stateOf(account)) || stateOf(account) === 'ActionRequired'
  // An account added twice is the other one's business.
  const accounts = shownAccounts(model)
  const [only, ...others] = accounts
  if (only !== undefined && others.length === 0 && settled(only)) {
    return { text: connectionLabel(stateOf(only)), ended: true }
  }
  const trying = accounts.filter(account => !settled(account))
  if (trying.length > 0 && !model.browserOnline) {
    return { text: t('Waiting for network…'), ended: false }
  }
  const waiting = trying.filter(
    account => connectionLabel(stateOf(account)) !== '',
  )
  const first = waiting[0]
  if (first === undefined) {
    return undefined
  }
  const text = connectionLabel(stateOf(first))
  return {
    text:
      waiting.length === accounts.length
        ? text
        : `${nameOf(model, first)}: ${text}`,
    ended: false,
  }
}

interface Trouble {
  readonly id: string
  readonly text: string
  /** The network whose own page the person has to open first. */
  readonly open?: string
  /** What asks the network again at once. */
  readonly again?: string
}

/** What is wrong with the accounts a tab shows, a sentence each. */
export const troublesIn = (
  model: Model,
  network: Network | undefined,
): ReadonlyArray<Trouble> =>
  accountsOf(model, network).flatMap(account => {
    const state = model.connection[account.id]
    // A ban for a while: the network said until when.
    const end = model.trouble[account.id] ?? ''
    if (state === 'Banned' && end !== '') {
      return [{ id: account.id, text: told(end) }]
    }
    if (connectionEnded(state)) {
      // The only account's is the connection's line.
      return shownAccounts(model).length === 1
        ? []
        : [
            {
              id: account.id,
              text: `${nameOf(model, account)}: ${connectionLabel(state)}`,
            },
          ]
    }
    const text = model.trouble[account.id] ?? ''
    const name = networkName[account.network]
    if (state === 'ActionRequired') {
      return [
        {
          id: account.id,
          text:
            text === ''
              ? t('{name} wants you to confirm something on its own site.', {
                  name,
                })
              : told(text),
          ...(model.actionPages[account.id] !== undefined && { open: name }),
          again: t('I’ve done it'),
        },
      ]
    }
    // Without a network the connection's line says all there is to say.
    return text === '' || !model.browserOnline
      ? []
      : [
          {
            id: account.id,
            text: told(text),
            ...(triesAgain(account.network) && { again: t('Try again') }),
          },
        ]
  })

const button =
  'cursor-pointer rounded-tg-inset border-0 bg-transparent p-0 text-[13px] font-medium text-tg-primary hover:underline'

export const accountTroubles = (
  model: Model,
  network: Network | undefined,
  h: Html.H<Message>,
) => {
  const troubles = model.fixturePreview ? [] : troublesIn(model, network)
  return troubles.length === 0
    ? null
    : h.div
        .class('flex flex-col gap-1 px-4 py-1 text-[13px] text-tg-danger')
        .attrs({ role: 'status', 'aria-label': t('Chats not loaded') })
        .children(
          ...troubles.map(({ id, text, open, again }) =>
            h.div.key(id).children(
              h.p.class('m-0').children(text),
              open === undefined && again === undefined
                ? null
                : h.div.class('flex gap-4 py-1').children(
                    open === undefined
                      ? null
                      : h.button
                          .class(button)
                          .attrs({ type: 'button' })
                          .on(
                            'click',
                            Message.ClickedActionPage({ accountId: id }),
                          )
                          .children(t('Open {network}', { network: open })),
                    again === undefined
                      ? null
                      : h.button
                          .class(button)
                          .attrs({ type: 'button' })
                          .on(
                            'click',
                            Message.ClickedTryAgain({ accountId: id }),
                          )
                          .children(again),
                  ),
            ),
          ),
        )
}

/** What an empty chat list says. */
export const emptyListText = (
  model: Model,
  network: Network | undefined,
): string => {
  if (model.fixturePreview) {
    return model.archiveOpen ? t('No archived chats') : t('No chats')
  }
  const accounts = accountsOf(model, network)
  const states = accounts.map(account => model.connection[account.id])
  if (accounts.some(account => (model.trouble[account.id] ?? '') !== '')) {
    return t('The chats could not be loaded.')
  }
  // The network may still be sending the list.
  if (
    accounts.length === 0 ||
    states.some(
      state =>
        state === undefined || state === 'Connecting' || state === 'Updating',
    )
  ) {
    return t('Loading chats…')
  }
  if (model.archiveOpen) {
    return t('No archived chats')
  }
  if (states.includes('WaitingForNetwork')) {
    return t('The chats show here once the account is connected.')
  }
  return accounts.every(account => account.network === 'messenger') &&
    states.every(state => state === 'Ready')
    ? t(
        'Messenger has no chats in this account’s inbox. Message requests are in Messenger only.',
      )
    : t('No chats')
}

/** Which kind of Messenger's encrypted chats a chat is, if it is one. */
export const encryptedChat = (
  model: Model,
  chatId: string,
): 'Dialog' | 'Group' | undefined => {
  const account = accountOfChat(model.accounts, chatId)
  if (account?.network !== 'messenger') {
    return undefined
  }
  const local = chatId.slice(account.id.length + 1)
  return local.startsWith('e:')
    ? 'Dialog'
    : local.startsWith('eg:')
      ? 'Group'
      : undefined
}
