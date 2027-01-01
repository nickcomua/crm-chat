import * as Option from 'effect/Option'
import type { Component, View } from 'effect/ui'
import type { Html } from 'effect/ui/html'

import { ownLabel } from './accountLabels'
import type { AccountChooser } from './accountManagerSchema'
import { pages as accountPages, pagesOf } from './accountPanel'
import type { AccountPanel } from './accountPanelSchema'
import { accountNotices } from './accountPushes'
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
import { timerLabel } from './dates'
/**
 * The accounts in the settings: every one by its network and how it is
 * doing, at the top of the list, and the page of each, with what is set for
 * it, logging in again and out.
 *
 * There is no "current" account to switch to: every account's chats share
 * the one list, and `Model.selectedAccountId` follows the open chat (main.ts,
 * `openChatStep`). What belongs to an account and no chat (Saved Messages,
 * a Telegram link tapped in another network's chat) takes the only account
 * it can be for, or asks which (`accountChooser`).
 */
import { DIALOG } from './dialogParts'
import { isExtra, shownAccounts } from './duplicates'
import {
  blockedIcon,
  devicesIcon,
  emojiIcon,
  eyeIcon,
  folderIcon,
  infoIcon,
  keyIcon,
  logOutIcon,
  networkIcon,
  nextIcon,
  passwordIcon,
  photoIcon,
  quoteIcon,
  spamIcon,
  storeIcon,
  timerIcon,
  trashIcon,
  userIcon,
  userPlusIcon,
} from './icons'
import type { Model } from './main'
import { Message } from './message'
import { byteSize } from './messageInfo'
import {
  type Feature,
  type Network,
  can,
  networkName,
  networksOf,
} from './networks'
import { ownBioOn } from './ownBio'
import { ownPhotosOn } from './ownPhotos'
import { proxyRow } from './proxy'
import { folderAccounts, replyAccounts } from './rooms'
import {
  SHAPE,
  TYPE,
  actionRow,
  navRow,
  settingsGroup,
  settingsHint,
  settingsPage,
} from './settingsParts'
import { opensPage } from './settingsSchema'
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
  // Neither a user name nor a number: only a number of its own is left.
  const nameless = namesake && handle === ''
  const label = nameless ? ownLabel(model.accounts, account.id) : ''
  const title = label.startsWith(account.title) ? label : account.title
  const details = [
    ...(namesake && handle !== '' ? [handle] : []),
    ...(networksOf(model.accounts).length > 1
      ? [networkName[account.network]]
      : []),
  ]
  return details.length === 0 ? title : `${title} (${details.join(', ')})`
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
export const photoOf = (model: Model, account: Account): string | undefined => {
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

export const accountAvatar = (
  model: Model,
  account: Account,
  h: Html.H<Message>,
  size = 'size-11 text-[17px]',
) => {
  const photo = photoOf(model, account)
  return h.span
    .class(
      `flex ${size} shrink-0 items-center justify-center overflow-hidden rounded-tg-avatar bg-tg-primary font-medium text-tg-primary-text`,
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

/** The account is not usable as it is: its network ended it, or it is here
 *  twice. All that is left to do is to log in again or to remove it. */
const standing = (model: Model, account: Account) => {
  const twice = isExtra(model, account.id)
  return {
    twice,
    gone: model.connection[account.id] === 'LoggedOut',
    ...(twice
      ? { text: t('Added twice'), tone: 'bad' as const }
      : accountState(model, account)),
  }
}

const namedOf = (account: Account): string => {
  const handle = account.handle ?? ''
  return handle === '' ? account.title : `${account.title} ${handle}`
}

const toneClass = {
  good: 'bg-[#31b545]',
  wait: 'bg-tg-badge-muted',
  bad: 'bg-tg-danger',
} as const

const stateLine = (
  { text, tone }: ReturnType<typeof standing>,
  id: string,
  h: Html.H<Message>,
  handle = '',
) =>
  h.span
    .class(
      `flex items-baseline gap-1.5 text-[13px] ${tone === 'bad' ? TYPE.danger : 'text-tg-muted'}`,
    )
    .attr('id', id)
    .children(
      h.span
        .class(`size-2 shrink-0 rounded-full ${toneClass[tone]}`)
        .attr('aria-hidden', 'true'),
      h.span
        .class('min-w-0 break-words')
        .children(handle === '' ? text : `${text} · ${handle}`),
    )

/** What an account needs from the person before it works as it should. */
const needs = (model: Model, account: Account, h: Html.H<Message>) => {
  const { twice, gone } = standing(model, account)
  return twice
    ? settingsHint(
        t(
          'Its chats are in the list once already. Removing it here leaves the other login as it is.',
        ),
        h,
      )
    : gone
      ? settingsGroup(
          { key: 'again' },
          actionRow(
            {
              label: t('Log in again'),
              message: Message.ClickedAccountLogin({ accountId: account.id }),
            },
            h,
          ),
          h,
        )
      : cloneOffer(model, account, h)
}

/** Whether the account's own page is the one that shows. */
const isOpen = (model: Model, account: Account): boolean =>
  Option.exists(model.accountPanel, panel => panel.accountId === account.id)

const accountCard = (model: Model, account: Account, h: Html.H<Message>) => {
  const state = standing(model, account)
  const handle = account.handle ?? ''
  const named = namedOf(account)
  const open = isOpen(model, account)
  const stateId = `account-state-${account.id}`
  // The one it doubles has the same name.
  const twiceName = state.twice
    ? t('{named}, {network}, added twice', {
        named,
        network: networkName[account.network],
      })
    : undefined
  return h.li
    .key(account.id)
    .class('tg-account flex flex-col gap-1.5')
    .attr(
      'aria-label',
      twiceName ?? `${named}, ${networkName[account.network]}`,
    )
    .children(
      h.button
        .class(
          `${SHAPE.row} cursor-pointer rounded-tg-row hover:bg-tg-hover ${open ? 'md:bg-tg-hover' : ''}`,
        )
        .attrs({
          type: 'button',
          'aria-label': twiceName ?? t('Settings of {named}', { named }),
          'aria-describedby': stateId,
          'data-opens': opensPage(account.id),
          ...(open ? { 'aria-current': 'page' } : {}),
        })
        .on('click', Message.ClickedAccountSettings({ accountId: account.id }))
        .children(
          accountAvatar(model, account, h),
          h.span
            .class('min-w-0 flex-1')
            .children(
              h.span
                .class('block truncate text-[15px] font-medium')
                .children(account.title),
              stateLine(
                state,
                stateId,
                h,
                handle === account.title ? '' : handle,
              ),
            ),
          h.span
            .class('flex shrink-0 text-tg-muted')
            .attr('aria-hidden', 'true')
            .children(nextIcon(h, 'size-4')),
        ),
      // Beside the account's page it is there.
      open ? null : needs(model, account, h),
    )
}

const networkSection = (model: Model, network: Network, h: Html.H<Message>) =>
  h.section
    .key(network)
    .attr('aria-label', networkName[network])
    .children(
      h.h3
        .class(
          `m-0 flex items-center gap-2 px-4 py-1 ${TYPE.heading} text-tg-muted`,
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
            .map(account => accountCard(model, account, h)),
        ),
    )

/** The accounts, at the top of the settings: each leads to its own page. */
export const accountCards = (model: Model, h: Html.H<Message>) =>
  h.div
    .key('accounts')
    .class('flex flex-col gap-2')
    .children(
      ...networksOf(model.accounts).map(network =>
        networkSection(model, network, h),
      ),
      actionRow(
        {
          label: t('Add account'),
          icon: userPlusIcon(h),
          message: Message.ClickedAddAccount(),
          disabled: model.status === 'Busy',
        },
        h,
      ),
    )

const pageIcons = {
  Details: userIcon,
  Privacy: eyeIcon,
  NewChats: timerIcon,
  Blocked: blockedIcon,
  Spam: spamIcon,
  Devices: devicesIcon,
  Password: passwordIcon,
  Passkeys: keyIcon,
  Storage: storeIcon,
} as const

type PageName = keyof typeof pageIcons

/** What the network said of a page's settings when it was last open. */
const known = (panel: AccountPanel): Partial<Record<PageName, string>> => ({
  ...Option.match(panel.devices, {
    onNone: () => ({}),
    onSome: ({ devices }) => ({ Devices: `${devices.length}` }),
  }),
  ...Option.match(panel.blocked, {
    onNone: () => ({}),
    onSome: ({ blocked, next }) => ({
      Blocked: `${blocked.length}${next === undefined ? '' : '+'}`,
    }),
  }),
  ...Option.match(panel.spam, {
    onNone: () => ({}),
    onSome: ({ length }) => ({ Spam: `${length}` }),
  }),
  ...Option.match(panel.details, {
    onNone: () => ({}),
    onSome: ({ username }) => ({
      Details: (username ?? '') === '' ? '' : `@${username}`,
    }),
  }),
  ...Option.match(panel.newChatTimer, {
    onNone: () => ({}),
    onSome: seconds => ({ NewChats: timerLabel(seconds) }),
  }),
  ...Option.match(panel.password, {
    onNone: () => ({}),
    onSome: ({ on }) => ({ Password: on ? t('On##switch') : t('Off##switch') }),
  }),
  ...Option.match(panel.passkeys, {
    onNone: () => ({}),
    onSome: ({ length }) => ({ Passkeys: `${length}` }),
  }),
  ...Option.match(panel.storage, {
    onNone: () => ({}),
    onSome: ({ parts }) => ({
      Storage: byteSize(parts.reduce((sum, part) => sum + part.size, 0)),
    }),
  }),
})

const profileCard = (model: Model, account: Account, h: Html.H<Message>) => {
  const handle = account.handle ?? ''
  return h.div
    .key('card')
    .class('flex items-center gap-4 px-4')
    .children(
      accountAvatar(model, account, h, 'size-16 text-[24px]'),
      h.div
        .class('min-w-0 flex-1')
        .children(
          h.div
            .class('truncate text-[18px] font-semibold')
            .children(account.title),
          h.div
            .class(`truncate ${TYPE.hint}`)
            .children(
              [networkName[account.network], handle]
                .filter(text => text !== '' && text !== account.title)
                .join(' · '),
            ),
          stateLine(standing(model, account), 'account-page-state', h),
        ),
    )
}

/** An account's own page: all that is set for it, on its network and here. */
export const accountPage = (
  model: Model,
  panel: AccountPanel,
  h: Html.H<Message>,
) => {
  const account = model.accounts.find(({ id }) => id === panel.accountId)
  if (account === undefined) {
    return null
  }
  const accountId = account.id
  const named = namedOf(account)
  const { twice, gone } = standing(model, account)
  const removes = gone || twice
  const pages = removes ? [] : pagesOf(model, account.network)
  const values = known(panel)
  const rows = (...names: ReadonlyArray<PageName>) =>
    names
      .filter(page => pages.includes(page))
      .map(page =>
        navRow(
          {
            icon: pageIcons[page](h),
            title: t(accountPages[page].name),
            value: values[page] ?? '',
            message: Message.OpenedAccountPage({ page }),
            opens: opensPage(accountId, page),
          },
          h,
        ),
      )
  const own = (
    offered: boolean,
    title: string,
    name: string,
    icon: View.Input<Message>,
    message: Message,
    value = '',
  ) =>
    removes || !offered
      ? []
      : [
          navRow(
            {
              icon,
              title,
              value,
              name: value === '' ? name : `${name}, ${value}`,
              message,
            },
            h,
          ),
        ]
  const group = (
    key: string,
    title: string,
    all: ReadonlyArray<ReturnType<typeof navRow>>,
  ) => (all.length === 0 ? null : settingsGroup({ key, title }, all, h))
  return settingsPage(
    'account',
    [
      profileCard(model, account, h),
      needs(model, account, h),
      group('profile', t('Profile'), [
        ...rows('Details'),
        ...own(
          ownPhotosOn(model, account),
          t('Photos'),
          t('Photos of {named}', { named }),
          photoIcon(h),
          Message.ClickedOwnPhotos({ accountId }),
        ),
        ...own(
          ownBioOn(model, account),
          t('Bio'),
          t('Bio of {named}', { named }),
          infoIcon(h),
          Message.ClickedOwnBio({ accountId }),
        ),
        ...own(
          ownStatusOn(model, account),
          t('Status'),
          t('Status of {named}', { named }),
          emojiIcon(h),
          Message.OpenedOwnStatus({ accountId }),
        ),
      ]),
      group(
        'safety',
        t('Privacy and security'),
        rows(
          'Privacy',
          'Blocked',
          'Spam',
          'NewChats',
          'Devices',
          'Password',
          'Passkeys',
        ),
      ),
      group('chats', t('Chats'), [
        ...own(
          folderAccounts(model).includes(account),
          t('Folders'),
          t('Folders of {named}', { named }),
          folderIcon(h),
          Message.OpenedRoom({ view: 'folders', chatId: '', accountId }),
          `${model.folders[accountId]?.length || ''}`,
        ),
        ...own(
          replyAccounts(model).includes(account),
          t('Quick replies'),
          t('Quick replies of {named}', { named }),
          quoteIcon(h),
          Message.OpenedRoom({ view: 'replies', chatId: '', accountId }),
        ),
      ]),
      group('here', t('This device'), rows('Storage')),
      removes ? null : accountNotices(model, account, panel, h),
      removes ? null : carrierSwitch(model, account, h),
      proxyRow(model, account.network, h),
      settingsGroup(
        { key: 'out' },
        actionRow(
          {
            icon: removes ? trashIcon(h) : logOutIcon(h),
            label: removes ? t('Remove') : t('Log out'),
            name: removes
              ? t('Remove {named}', { named })
              : t('Log out of {named}', { named }),
            message: Message.ClickedLogOut({ accountId }),
            danger: true,
          },
          h,
        ),
        h,
      ),
    ],
    h,
  )
}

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
  return h.div.class(DIALOG.backdrop).children(
    h.div
      .class(DIALOG.ask)
      .attrs({ role: 'dialog', 'aria-modal': 'true', 'aria-label': title })
      .children(
        h.h2.class(DIALOG.titleAlone).children(title),
        ...model.accounts
          .filter(account => chooser.accountIds.includes(account.id))
          .map(account =>
            h.button
              .key(account.id)
              .class(
                'flex w-full cursor-pointer items-center gap-3 rounded-tg-row border-0 bg-transparent px-2 py-2 text-left text-tg-text hover:bg-tg-hover',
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
          .class(DIALOG.actions)
          .children(
            h.button
              .class(DIALOG.button)
              .attrs({ type: 'button' })
              .on('click', Message.ClosedAccountChooser())
              .children(t('Cancel')),
          ),
      ),
  )
}
