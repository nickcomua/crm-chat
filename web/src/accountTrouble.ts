// Why an account's chats are not in the chat list: the line above the list
// for each account that could not be loaded, and what an empty list or an
// empty encrypted chat says instead of looking broken.
//
// An account its network paused until the person does something on its own
// site says so there too, with that page to open and a way to say it is done.
//
// The connection's own line (overlays.ts) is the selected account's; every
// account's chats share the list, so this one names the others too.

import type { Html } from 'effect/ui/html'

import { connectionEnded, connectionLabel } from './chatFace'
import type { Model } from './main'
import { Message } from './message'
import {
  type Network,
  accountOfChat,
  networkName,
  triesAgain,
} from './networks'

/** The accounts a tab of the chat list is about: a network's, or all. */
const accountsOf = (model: Model, network: Network | undefined) =>
  network === undefined
    ? model.accounts
    : model.accounts.filter(account => account.network === network)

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
      return [{ id: account.id, text: end }]
    }
    if (connectionEnded(state)) {
      // The selected account's is the connection's line.
      return account.id === model.selectedAccountId
        ? []
        : [
            {
              id: account.id,
              text: `${networkName[account.network]}: ${connectionLabel(state)}`,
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
              ? `${name} wants you to confirm something on its own site.`
              : text,
          ...(model.actionPages[account.id] !== undefined && { open: name }),
          again: 'I’ve done it',
        },
      ]
    }
    // Without a network the connection's line says all there is to say.
    return text === '' || !model.browserOnline
      ? []
      : [
          {
            id: account.id,
            text,
            ...(triesAgain(account.network) && { again: 'Try again' }),
          },
        ]
  })

const button =
  'cursor-pointer rounded-md border-0 bg-transparent p-0 text-[13px] font-medium text-tg-primary hover:underline'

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
        .attrs({ role: 'status', 'aria-label': 'Chats not loaded' })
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
                          .children(`Open ${open}`),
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
    return model.archiveOpen ? 'No archived chats' : 'No chats'
  }
  const accounts =
    network === undefined
      ? model.accounts.filter(account => account.id === model.selectedAccountId)
      : accountsOf(model, network)
  const states = accounts.map(account => model.connection[account.id])
  if (accounts.some(account => (model.trouble[account.id] ?? '') !== '')) {
    return 'The chats could not be loaded.'
  }
  // The network may still be sending the list.
  if (
    accounts.length === 0 ||
    states.some(
      state =>
        state === undefined || state === 'Connecting' || state === 'Updating',
    )
  ) {
    return 'Loading chats…'
  }
  if (model.archiveOpen) {
    return 'No archived chats'
  }
  if (states.includes('WaitingForNetwork')) {
    return 'The chats show here once the account is connected.'
  }
  return accounts.every(account => account.network === 'messenger') &&
    states.every(state => state === 'Ready')
    ? 'Messenger has no chats in this account’s inbox. Message requests are in Messenger only.'
    : 'No chats'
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
