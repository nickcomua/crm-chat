/**
 * The account manager, Settings' Accounts tab: every account by network,
 * how each is doing, logging in again and out, and Add account.
 *
 * There is no "current" account to switch to: every account's chats share
 * the one list, and `Model.selectedAccountId` follows the open chat (main.ts,
 * `openChatStep`). What belongs to an account and no chat (Saved Messages,
 * a Telegram link tapped in another network's chat) takes the only account
 * it can be for, or asks which (`accountChooser`).
 */
import * as Option from 'effect/Option'
import type { Component } from 'effect/ui'
import type { Html } from 'effect/ui/html'

import type { AccountChooser } from './accountManagerSchema'
import { accountSettingsOn } from './accountPanel'
import { ownStatusOn } from './aside'
import { carrierSwitch } from './carriage'
import {
  type Connection,
  connectionEnded,
  connectionLabel,
  fileKey,
  markFor,
} from './chatFace'
import { cloneOffer } from './cloneLogin'
import { isExtra, shownAccounts } from './duplicates'
import { networkIcon, userPlusIcon } from './icons'
import type { Model } from './main'
import { Message } from './message'
import {
  type Feature,
  type Network,
  can,
  networkName,
  networksOf,
} from './networks'
import { ownBioOn } from './ownBio'
import { ownPhotosOn } from './ownPhotos'
import { proxyButtons } from './proxy'
import type { Account } from './telegram'
import { t, told } from './words'

type Step = Component.Step<Model, Message, never>

/** The accounts whose network has one of the page's actions. */
export const accountsWith = (
  model: Model,
  feature: Feature,
): ReadonlyArray<Account> =>
  shownAccounts(model).filter(account =>
    can(account.network, feature, model.reportedFeatures),
  )

/**
 * How a sentence names an account: with its user name or number when
 * another has its name, and with its network once there are more.
 */
export const accountName = (model: Model, account: Account): string => {
  const handle = account.handle ?? ''
  const namesake = model.accounts.some(
    other =>
      other.id !== account.id &&
      other.network === account.network &&
      other.title === account.title,
  )
  const details = [
    ...(namesake && handle !== '' ? [handle] : []),
    ...(networksOf(model.accounts).length > 1
      ? [networkName[account.network]]
      : []),
  ]
  return details.length === 0
    ? account.title
    : `${account.title} (${details.join(', ')})`
}

/**
 * Does something for the one account it can be for, or asks which. No
 * account: nothing.
 */
export const forAccount = (
  $: Step,
  what: AccountChooser['what'],
  accounts: ReadonlyArray<Account>,
  run: (step: Step, accountId: string) => Step,
): Step => {
  const [first, ...others] = accounts
  return first === undefined
    ? $
    : others.length === 0
      ? run($, first.id)
      : $.evolve({
          accountChooser: Option.some({
            what,
            accountIds: accounts.map(account => account.id),
          }),
        })
}

/** How an account is doing, and whether that needs the person. */
export const accountState = (
  model: Model,
  account: Account,
): { readonly text: string; readonly tone: 'good' | 'wait' | 'bad' } => {
  if (model.fixturePreview) {
    return { text: t('Connected'), tone: 'good' }
  }
  const state: Connection | undefined = model.connection[account.id]
  if (state === 'LoggedOut') {
    return { text: t('Logged out'), tone: 'bad' }
  }
  if (connectionEnded(state)) {
    return { text: connectionLabel(state), tone: 'bad' }
  }
  const trouble = model.trouble[account.id] ?? ''
  if (trouble !== '') {
    return { text: told(trouble), tone: 'bad' }
  }
  if (!model.browserOnline) {
    return { text: t('Waiting for network…'), tone: 'wait' }
  }
  const label = connectionLabel(state)
  return label === ''
    ? { text: t('Connected'), tone: 'good' }
    : { text: label, tone: state === 'ActionRequired' ? 'bad' : 'wait' }
}

/**
 * The account's own photo, where the page has it: a network's chat with
 * oneself (Saved Messages) carries it.
 */
const photoOf = (model: Model, account: Account): string | undefined => {
  const saved = account.chats.find(chat => chat.kind === 'Saved')
  const face = model.faces.find(known => known.id === saved?.id)
  const url =
    face?.photo === undefined
      ? undefined
      : model.files[fileKey(account.id, face.photo)]
  return url === undefined || url === '' || url === 'failed'
    ? face?.mini === undefined
      ? undefined
      : `data:image/jpeg;base64,${face.mini}`
    : url
}

const accountAvatar = (model: Model, account: Account, h: Html.H<Message>) => {
  const photo = photoOf(model, account)
  return h.span
    .class(
      'flex size-11 shrink-0 items-center justify-center overflow-hidden rounded-full bg-tg-primary text-[17px] font-medium text-tg-primary-text',
    )
    .attr('aria-hidden', 'true')
    .children(
      photo === undefined
        ? markFor(account.title)
        : h.img
            .class('block size-full object-cover')
            .attrs({ src: photo, alt: '', draggable: 'false' }),
    )
}

const actionClass =
  'cursor-pointer rounded-lg border-0 bg-transparent px-2 py-1.5 text-[14px] font-semibold hover:bg-tg-hover'

const toneClass = {
  good: 'bg-[#31b545]',
  wait: 'bg-tg-badge-muted',
  bad: 'bg-tg-danger',
} as const

const accountRow = (model: Model, account: Account, h: Html.H<Message>) => {
  const twice = isExtra(model, account.id)
  const { text, tone } = twice
    ? { text: t('Added twice'), tone: 'bad' as const }
    : accountState(model, account)
  const gone = model.connection[account.id] === 'LoggedOut'
  const handle = account.handle ?? ''
  const named = handle === '' ? account.title : `${account.title} ${handle}`
  const removes = gone || twice
  return h.li
    .key(account.id)
    .class('tg-account flex flex-col rounded-xl px-3 py-2')
    .attr(
      'aria-label',
      twice
        ? t('{named}, {network}, added twice', {
            named,
            network: networkName[account.network],
          })
        : `${named}, ${networkName[account.network]}`,
    )
    .children(
      h.div.class('flex flex-wrap items-center gap-x-3').children(
        accountAvatar(model, account, h),
        h.div
          .class('min-w-0 flex-1')
          .children(
            h.div
              .class('truncate text-[15px] font-medium')
              .children(account.title),
            handle === '' || handle === account.title
              ? null
              : h.div
                  .class('truncate text-[13px] text-tg-muted')
                  .children(handle),
            h.div
              .class(
                `flex items-baseline gap-1.5 text-[13px] ${tone === 'bad' ? 'text-tg-danger' : 'text-tg-muted'}`,
              )
              .children(
                h.span
                  .class(`size-2 shrink-0 rounded-full ${toneClass[tone]}`)
                  .attr('aria-hidden', 'true'),
                h.span.class('min-w-0').children(text),
              ),
          ),
        // On a phone they have a line of their own, or the name has no room.
        h.div
          .class(
            `flex items-center gap-3 ${removes ? 'shrink-0' : 'max-sm:w-full max-sm:flex-wrap max-sm:justify-end max-sm:gap-x-1 sm:shrink-0'}`,
          )
          .children(
            // Its own profile photos: set, added and deleted (ownPhotos.ts).
            removes || !ownPhotosOn(model, account)
              ? null
              : h.button
                  .class(`${actionClass} shrink-0 text-tg-primary`)
                  .attrs({
                    type: 'button',
                    'aria-label': t('Photos of {named}', { named }),
                  })
                  .on(
                    'click',
                    Message.ClickedOwnPhotos({ accountId: account.id }),
                  )
                  .children(t('Photos')),
            // As what it is shown (aside.ts).
            removes || !ownStatusOn(model, account)
              ? null
              : h.button
                  .class(`${actionClass} shrink-0 text-tg-primary`)
                  .attrs({
                    type: 'button',
                    'aria-label': t('Status of {named}', { named }),
                  })
                  .on(
                    'click',
                    Message.OpenedOwnStatus({ accountId: account.id }),
                  )
                  .children(t('Status')),
            // Its own bio (ownBio.ts).
            removes || !ownBioOn(model, account)
              ? null
              : h.button
                  .class(`${actionClass} shrink-0 text-tg-primary`)
                  .attrs({
                    type: 'button',
                    'aria-label': t('Bio of {named}', { named }),
                  })
                  .on('click', Message.ClickedOwnBio({ accountId: account.id }))
                  .children(t('Bio')),
            // Its settings on its network (accountPanel.ts).
            removes || !accountSettingsOn(model, account)
              ? null
              : h.button
                  .class(`${actionClass} shrink-0 text-tg-primary`)
                  .attrs({
                    type: 'button',
                    'aria-label': t('Settings of {named}', { named }),
                  })
                  .on(
                    'click',
                    Message.ClickedAccountSettings({ accountId: account.id }),
                  )
                  .children(t('Settings')),
            h.button
              .class(`${actionClass} shrink-0 text-tg-danger`)
              .attrs({
                type: 'button',
                'aria-label': removes
                  ? t('Remove {named}', { named })
                  : t('Log out of {named}', { named }),
              })
              .on('click', Message.ClickedLogOut({ accountId: account.id }))
              .children(removes ? t('Remove') : t('Log out')),
          ),
      ),
      twice
        ? h.p
            .class('m-0 ml-14 text-[13px] text-tg-muted')
            .children(
              t(
                'Its chats are in the list once already. Removing it here leaves the other login as it is.',
              ),
            )
        : null,
      gone && !twice
        ? h.button
            .class(`${actionClass} ml-12 self-start text-tg-primary`)
            .attrs({ type: 'button' })
            .on('click', Message.ClickedAccountLogin({ accountId: account.id }))
            .children(t('Log in again'))
        : null,
      removes ? null : carrierSwitch(model, account, h),
      twice ? null : cloneOffer(model, account, h),
    )
}

const networkSection = (model: Model, network: Network, h: Html.H<Message>) =>
  h.section
    .key(network)
    .class('mb-2')
    .attr('aria-label', networkName[network])
    .children(
      h.h3
        .class(
          'm-0 flex items-center gap-2 px-3 py-1 text-[14px] font-semibold text-tg-muted',
        )
        .children(
          networkIcon(h, network, 'size-4 shrink-0'),
          networkName[network],
        ),
      h.ul
        .class('m-0 list-none p-0')
        .children(
          model.accounts
            .filter(account => account.network === network)
            .map(account => accountRow(model, account, h)),
        ),
      ...proxyButtons(model, [network], h),
    )

/** Settings' Accounts tab. */
export const accountsPage = (model: Model, h: Html.H<Message>) =>
  h.div.key('accounts').children(
    ...networksOf(model.accounts).map(network =>
      networkSection(model, network, h),
    ),
    h.button
      .class(
        'flex w-full cursor-pointer items-center gap-3 rounded-xl border-0 bg-transparent px-3 py-2 text-left text-[15px] font-medium text-tg-primary hover:bg-tg-hover disabled:opacity-50',
      )
      .attrs({ type: 'button' })
      .disabled(model.status === 'Busy')
      .on('click', Message.ClickedAddAccount())
      .children(
        h.span
          .class('flex size-11 shrink-0 items-center justify-center')
          .children(userPlusIcon(h)),
        t('Add account'),
      ),
  )

/** Asks which account something is for. */
export const accountChooser = (model: Model, h: Html.H<Message>) => {
  const chooser = Option.getOrUndefined(model.accountChooser)
  if (chooser === undefined) {
    return null
  }
  const title =
    chooser.what._tag === 'SavedMessages'
      ? t('Saved messages of')
      : chooser.what._tag === 'Starred'
        ? t('Starred messages of')
        : t('Open with')
  return h.div
    .class(
      'fixed inset-0 z-100 flex items-center justify-center bg-black/45 p-4',
    )
    .children(
      h.div
        .class(
          'animate-menu-in flex max-h-[calc(100dvh-2rem)] w-full max-w-[24rem] flex-col overflow-y-auto rounded-2xl bg-tg-panel p-4 text-tg-text shadow-[0_0.25rem_1.5rem_rgba(0,0,0,0.4)]',
        )
        .attrs({ role: 'dialog', 'aria-modal': 'true', 'aria-label': title })
        .children(
          h.h2.class('m-0 mb-2 text-[18px] font-semibold').children(title),
          ...model.accounts
            .filter(account => chooser.accountIds.includes(account.id))
            .map(account =>
              h.button
                .key(account.id)
                .class(
                  'flex w-full cursor-pointer items-center gap-3 rounded-xl border-0 bg-transparent px-2 py-2 text-left text-tg-text hover:bg-tg-hover',
                )
                .attrs({ type: 'button' })
                .on('click', Message.ChoseAccount({ accountId: account.id }))
                .children(
                  accountAvatar(model, account, h),
                  h.span
                    .class('min-w-0 flex-1')
                    .children(
                      h.span
                        .class('block truncate text-[15px] font-medium')
                        .children(account.title),
                      h.span
                        .class('block truncate text-[13px] text-tg-muted')
                        .children(
                          [networkName[account.network], account.handle ?? '']
                            .filter(text => text !== '')
                            .join(' · '),
                        ),
                    ),
                ),
            ),
          h.div
            .class('mt-3 flex justify-end')
            .children(
              h.button
                .class(`${actionClass} uppercase text-tg-primary`)
                .attrs({ type: 'button' })
                .on('click', Message.ClosedAccountChooser())
                .children(t('Cancel')),
            ),
        ),
    )
}
