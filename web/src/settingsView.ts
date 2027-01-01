/**
 * The settings: one window with a list and the page chosen from it, beside
 * each other on a wide screen, one after the other on a phone. The list has
 * the search, the accounts (each leads to what its network keeps for it,
 * accountManager.ts and accountPanel.ts), and the pages of the app's own
 * settings, which are kept on this device.
 */
import * as Option from 'effect/Option'
import type { View } from 'effect/ui'
import type { Html } from 'effect/ui/html'

import { accountCards, accountPage, accountsWith } from './accountManager'
import {
  accountPageKey,
  accountPageTitle,
  pages as accountPages,
  accountPanelBack,
  accountPanelPage,
  pagesOf,
} from './accountPanel'
import type { AccountPanel } from './accountPanelSchema'
import { contactsSettings, onePerPersonSetting } from './addressBookView'
import { appLockSettings } from './appLock'
import { ownStatusOn } from './aside'
import { autoLoadSettings } from './autoLoad'
import { buildLabel } from './build'
import { cloneHint } from './cloneLogin'
import { crashSettings } from './crash'
import {
  backIcon,
  bellIcon,
  chatIcon,
  closeIcon,
  globeIcon,
  keyboardIcon,
  paintIcon,
  searchIcon,
  shieldIcon,
  speechIcon,
  storeIcon,
  usersIcon,
} from './icons'
import { languageName, languageSettings, languageTitle } from './languages'
import { desktopNotices, desktopSection } from './later'
import { lookSettings } from './lookPage'
import type { Model } from './main'
import { Message } from './message'
import { networkName } from './networks'
import { backfillLabel } from './overlays'
import { ownBioOn } from './ownBio'
import { ownPhotosOn } from './ownPhotos'
import {
  dangerButton,
  panelActions,
  panelButton,
  panelNote,
} from './panelParts'
import { pictureSettings } from './pictureLog'
import { quickReactionSetting } from './reactions'
import { folderAccounts, replyAccounts } from './rooms'
import {
  SHAPE,
  TYPE,
  emptyRow,
  navRow,
  searchField,
  settingsGroup,
  settingsHead,
  settingsPage,
} from './settingsParts'
import type { SettingsTab } from './settingsSchema'
import { shareChatsSetting } from './shareTargets'
import { shortcutsSettings } from './shortcutsView'
import { shownChatSettings } from './shownChatView'
import { speechSettings } from './speechView'
import { storyBarSetting } from './storyPlaces'
import { switchRow } from './switchRow'
import { english, t } from './words'

type H = Html.H<Message>
type PageTab = Exclude<SettingsTab, 'Home'>

/** Beside the list, until another is chosen. */
const FIRST: PageTab = 'Privacy'

const TITLES: Readonly<Record<PageTab, string>> = {
  Privacy: english('Privacy and lock'),
  Notifications: english('Notifications'),
  Appearance: english('Appearance'),
  Chats: english('Chats'),
  Data: english('Data and downloads'),
  Contacts: english('Contacts'),
  Shortcuts: english('Shortcuts'),
  Transcription: english('Transcription'),
  Language: english('Language'),
}

const titleOf = (model: Model, tab: PageTab): string =>
  tab === 'Language' ? languageTitle(model) : t(TITLES[tab])

const isWide = (): boolean => window.matchMedia('(min-width: 768px)').matches

/** What Back and Escape close or leave first. */
export const settingsBack = (model: Model): Option.Option<Message> => {
  const inAccount = Option.filter(
    accountPanelBack(model),
    message => message._tag !== 'ClosedAccountSettings',
  )
  if (Option.isSome(inAccount)) {
    return inAccount
  }
  const inPanel = Option.isSome(model.accountPanel)
  if (!model.settingsOpen) {
    // An account's page opened from elsewhere goes back there.
    return inPanel ? Option.some(Message.ClosedSettings()) : Option.none()
  }
  // Side by side, there is nothing to go back to but what is under both.
  if (!isWide()) {
    if (inPanel) {
      return Option.some(Message.ClosedAccountSettings())
    }
    if (model.settingsTab !== 'Home') {
      return Option.some(Message.ClickedSettingsTab({ tab: 'Home' }))
    }
  }
  return Option.some(
    model.settingsQuery === ''
      ? Message.ClosedSettings()
      : Message.UpdatedSettingsQuery({ value: '' }),
  )
}

// The app's own pages.

const privacyPage = (model: Model, h: H) =>
  settingsPage(
    'app-privacy',
    [
      settingsGroup(
        {
          key: 'ghost',
          hint: t(
            'No read receipts, typing or online status while you read. Sending a message still shows you online, as Telegram requires.',
          ),
        },
        switchRow(
          null,
          t('Ghost mode'),
          '',
          model.settings.ghost,
          Message.ToggledGhost(),
          h,
        ),
        h,
      ),
      settingsGroup(
        {
          key: 'streamer',
          hint: t(
            'Hides the app from screenshots and screen capture where the device allows it (the Android app).',
          ),
        },
        switchRow(
          null,
          t('Streamer mode'),
          '',
          model.settings.streamer,
          Message.ToggledStreamer(),
          h,
        ),
        h,
      ),
      appLockSettings(model, h),
    ],
    h,
  )

const notificationsPage = (model: Model, h: H) =>
  settingsPage(
    'app-notifications',
    [
      model.androidApp
        ? settingsGroup(
            {
              key: 'native',
              hint: t(
                "Through Google's push service (FCM), as the official apps get them, for the networks that send it; the others keep using UnifiedPush (Sunup).",
              ),
            },
            switchRow(
              null,
              t('Native notifications'),
              '',
              model.settings.nativePush === true,
              Message.ToggledNativePush(),
              h,
            ),
            h,
          )
        : null,
      cloneHint(model, h),
      model.androidApp
        ? settingsGroup(
            {
              key: 'connected',
              hint: t(
                'WhatsApp sends this app no pushes, so the app stays connected by itself while it is closed and shows new messages. What that costs in battery is not measured yet. Off, it looks about every 15 minutes.',
              ),
            },
            switchRow(
              null,
              t('Stay connected to WhatsApp'),
              '',
              model.settings.stayConnected !== false,
              Message.ToggledStayConnected({ network: 'whatsapp' }),
              h,
            ),
            h,
          )
        : null,
      model.androidApp
        ? settingsGroup(
            {
              key: 'connected-messenger',
              hint: t(
                'Messenger sends this app no notifications for encrypted chats, and most of its chats are. While this is off and the app is closed, you hear of a message there only when you open the app. On, the app stays connected by itself while it is closed and shows new messages. What that costs in battery is not measured yet.',
              ),
            },
            switchRow(
              null,
              t('Stay connected to Messenger'),
              '',
              model.settings.stayMessenger === true,
              Message.ToggledStayConnected({ network: 'messenger' }),
              h,
            ),
            h,
          )
        : null,
      desktopNotices(model, h),
      desktopSection(model, h),
      // The apps show notifications of their own (Android).
      model.inApp
        ? null
        : settingsGroup(
            {
              key: 'browser',
              hint: t(
                'Shows new messages while this site is closed. The browser asks for permission first.',
              ),
            },
            switchRow(
              null,
              t('Notifications'),
              '',
              model.settings.notify === true,
              Message.ToggledNotifications(),
              h,
            ),
            h,
          ),
    ],
    h,
  )

const chatsPage = (model: Model, h: H) =>
  settingsPage(
    'app-chats',
    [
      quickReactionSetting(model, h),
      ...shownChatSettings(model, h),
      onePerPersonSetting(model, h),
      storyBarSetting(model, h),
      shareChatsSetting(model, h),
    ],
    h,
  )

const downloads = (model: Model, h: H) =>
  h.div
    .key('downloads')
    .class(`px-4 py-2 ${TYPE.detail}`)
    .attrs({ role: 'status', 'aria-label': t('Background download') })
    .children(
      model.accounts.map(account =>
        h.p
          .key(account.id)
          .class('m-0')
          .children(
            model.accounts.length > 1
              ? `${account.title}: ${backfillLabel(model.backfill[account.id])}`
              : backfillLabel(model.backfill[account.id]),
          ),
      ),
    )

const dataPage = (model: Model, h: H) => {
  const kept = model.accounts.filter(account =>
    pagesOf(model, account.network).includes('Storage'),
  )
  return settingsPage(
    'app-data',
    [
      autoLoadSettings(model, h),
      settingsGroup(
        {
          key: 'download',
          hint: t(
            "Keeps every chat's messages on this device, a chat at a time and slowly. Nothing is marked as read.",
          ),
        },
        [
          switchRow(
            null,
            t('Download all chats in the background'),
            '',
            model.settings.download === true,
            Message.ToggledBackgroundDownload(),
            h,
          ),
          model.settings.download === true ? downloads(model, h) : null,
        ],
        h,
      ),
      kept.length === 0
        ? null
        : settingsGroup(
            { title: t('Storage') },
            kept.map(account =>
              navRow(
                {
                  title: account.title,
                  value: networkName[account.network],
                  name: t('Storage of {account}', {
                    account: `${account.title}, ${networkName[account.network]}`,
                  }),
                  message: Message.ClickedAccountSettings({
                    accountId: account.id,
                    page: 'Storage',
                  }),
                },
                h,
              ),
            ),
            h,
          ),
      crashSettings(model, h),
      pictureSettings(model, h),
    ],
    h,
  )
}

const pageOf = (model: Model, tab: PageTab, h: H): View.Input<Message> => {
  switch (tab) {
    case 'Privacy':
      return privacyPage(model, h)
    case 'Notifications':
      return notificationsPage(model, h)
    case 'Appearance':
      return lookSettings(model, h)
    case 'Chats':
      return chatsPage(model, h)
    case 'Data':
      return dataPage(model, h)
    case 'Contacts':
      return contactsSettings(model, h)
    case 'Shortcuts':
      return shortcutsSettings(model, h)
    case 'Transcription':
      return speechSettings(model, h)
    case 'Language':
      return languageSettings(model, h)
  }
}

// The list.

const icons = {
  Privacy: shieldIcon,
  Notifications: bellIcon,
  Appearance: paintIcon,
  Chats: chatIcon,
  Data: storeIcon,
  Contacts: usersIcon,
  Shortcuts: keyboardIcon,
  Transcription: speechIcon,
  Language: globeIcon,
} as const

const TABS: ReadonlyArray<PageTab> = [
  'Privacy',
  'Notifications',
  'Appearance',
  'Chats',
  'Data',
  'Contacts',
  'Shortcuts',
  'Transcription',
  'Language',
]

/** What is set, at the right of a page's row, where one word says it. */
const valueOf = (model: Model, tab: PageTab): string => {
  const { settings } = model
  switch (tab) {
    case 'Privacy':
      return settings.ghost
        ? t('Ghost mode')
        : Option.isSome(model.appLock.stored)
          ? t('PIN')
          : ''
    case 'Notifications':
      return model.androidApp
        ? ''
        : (model.inApp ? settings.notices !== false : settings.notify === true)
          ? t('On##switch')
          : t('Off##switch')
    case 'Appearance':
      return model.theme === 'Night' ? t('Night mode') : t('Day mode')
    case 'Language':
      return languageName(model)
    default:
      return ''
  }
}

type Found = {
  readonly key: string
  readonly title: string
  readonly where: string
  readonly message: Message
  /** Other words it is looked for by. */
  readonly words?: string
}

/** What each page of the app has, for the search. */
const ownSettings = (model: Model): ReadonlyArray<Found> => {
  const on: Readonly<Record<PageTab, ReadonlyArray<string>>> = {
    Privacy: [t('Ghost mode'), t('Streamer mode'), t('App lock')],
    Notifications: model.androidApp
      ? [
          t('Native notifications'),
          t('Stay connected to WhatsApp'),
          t('Stay connected to Messenger'),
        ]
      : model.inApp
        ? [t('Keep running when closed'), t('Open at login')]
        : [],
    Appearance: [
      t('Night mode'),
      t('Style'),
      t('Text size'),
      t('Colours'),
      t('Background'),
    ],
    Chats: [
      t('Double tap reaction'),
      t('Hide chats nobody wrote in'),
      ...(accountsWith(model, 'talk').length === 0
        ? []
        : [t('Put people I never answered aside')]),
      t('Shared posts and stories don’t notify'),
      t('One row per person'),
      ...(accountsWith(model, 'stories').length === 0
        ? []
        : [t('Stories above the chat list')]),
      ...(model.androidApp ? [t('Chats in the share menu')] : []),
    ],
    Data: [
      t('Loading by itself'),
      t('Photos'),
      t('GIFs'),
      t('Download all chats in the background'),
    ],
    Contacts: [
      t('Import contacts from a file'),
      t('Find contacts on networks'),
    ],
    Shortcuts: [],
    Transcription: [t('Auto-Detect'), t('Languages')],
    Language: [],
  }
  return TABS.flatMap(tab =>
    [titleOf(model, tab), ...on[tab]].map((title, at) => ({
      key: `${tab} ${at}`,
      title,
      where: at === 0 ? t('This app') : titleOf(model, tab),
      message: Message.ClickedSettingsTab({ tab }),
    })),
  )
}

const accountSettings = (model: Model): ReadonlyArray<Found> =>
  model.accounts.flatMap(account => {
    const { id: accountId, network } = account
    const where = `${account.title} · ${networkName[network]}`
    const own = Message.ClickedAccountSettings({ accountId })
    const found = (title: string, message: Message): Found => ({
      key: `${accountId} ${title}`,
      title,
      where,
      message,
    })
    return [
      {
        ...found(account.title, own),
        where: networkName[network],
        words: account.handle ?? '',
      },
      ...pagesOf(model, network).map(page => ({
        ...found(
          t(accountPages[page].name),
          Message.ClickedAccountSettings({ accountId, page }),
        ),
        words:
          page === 'Privacy'
            ? [t('Last seen'), t('Profile photo'), t('Calls')].join(' ')
            : page === 'Details'
              ? t('Birthday')
              : '',
      })),
      ...(ownPhotosOn(model, account)
        ? [found(t('Photos'), Message.ClickedOwnPhotos({ accountId }))]
        : []),
      ...(ownBioOn(model, account)
        ? [found(t('Bio'), Message.ClickedOwnBio({ accountId }))]
        : []),
      ...(ownStatusOn(model, account)
        ? [found(t('Status'), Message.OpenedOwnStatus({ accountId }))]
        : []),
      ...(folderAccounts(model).includes(account)
        ? [
            found(
              t('Folders'),
              Message.OpenedRoom({ view: 'folders', chatId: '', accountId }),
            ),
          ]
        : []),
      ...(replyAccounts(model).includes(account)
        ? [
            found(
              t('Quick replies'),
              Message.OpenedRoom({ view: 'replies', chatId: '', accountId }),
            ),
          ]
        : []),
      found(t('Log out'), own),
    ]
  })

/** The settings with every word that was written, in the order of the list. */
export const foundSettings = (model: Model): ReadonlyArray<Found> => {
  const words = model.settingsQuery.trim().toLowerCase().split(/\s+/u)
  return [...ownSettings(model), ...accountSettings(model)].filter(found => {
    const text = `${found.title} ${found.words ?? ''} ${found.where}`
    const lower = text.toLowerCase()
    return words.every(word => lower.includes(word))
  })
}

const results = (model: Model, h: H) => {
  const found = foundSettings(model)
  return found.length === 0
    ? emptyRow(t('No setting has this name.'), h)
    : h.ul
        .key('found')
        .class('m-0 list-none p-0')
        .attrs({ 'aria-label': t('Settings found') })
        .children(
          found.map(one =>
            h.li.key(one.key).children(
              h.button
                .class(
                  `${SHAPE.row} cursor-pointer rounded-tg-row hover:bg-tg-hover`,
                )
                .attrs({ type: 'button' })
                .on('click', one.message)
                .children(
                  h.span
                    .class('min-w-0 flex-1')
                    .children(
                      h.span
                        .class(`block break-words ${TYPE.row}`)
                        .children(one.title),
                      h.span
                        .class(`block truncate ${TYPE.detail}`)
                        .children(one.where),
                    ),
                ),
            ),
          ),
        )
}

const list = (model: Model, h: H) =>
  h.div
    .key('list')
    .class('flex flex-col gap-3')
    .children(
      accountCards(model, h),
      h.section
        .key('app')
        .class('border-t border-tg-border pt-3')
        .attr('aria-label', t('This app'))
        .children(
          h.h3
            .class(`m-0 px-4 py-1 ${TYPE.heading} text-tg-muted`)
            .children(t('This app')),
          ...TABS.map(tab =>
            navRow(
              {
                icon: icons[tab](h),
                title: titleOf(model, tab),
                value: valueOf(model, tab),
                message: Message.ClickedSettingsTab({ tab }),
                opens: tab,
                loose: true,
                current:
                  Option.isNone(model.accountPanel) &&
                  (model.settingsTab === tab ||
                    (model.settingsTab === 'Home' && tab === FIRST)),
              },
              h,
            ),
          ),
        ),
      h.p
        .key('build')
        .class(`m-0 px-4 pb-3 select-text ${TYPE.detail}`)
        .children(`crm-chat ${buildLabel()}`),
    )

// The window.

type Shown = {
  readonly key: string
  readonly title: string
  readonly back: Message | undefined
  readonly backOnPhoneOnly: boolean
  readonly busy: boolean
  readonly page: View.Input<Message>
}

const shownAccount = (model: Model, panel: AccountPanel, h: H): Shown => {
  const back = Option.getOrUndefined(
    accountPanelBack({
      ...model,
      accountPanel: Option.some({ ...panel, asking: Option.none() }),
    }),
  )
  const toList = back === undefined || back._tag === 'ClosedAccountSettings'
  return {
    key: accountPageKey(panel),
    title: accountPageTitle(panel),
    back: toList ? Message.ClosedAccountSettings() : back,
    backOnPhoneOnly: toList,
    busy: panel.busy,
    page:
      panel.page === 'Menu'
        ? accountPage(model, panel, h)
        : accountPanelPage(model, panel, h),
  }
}

const shownOf = (model: Model, h: H): Shown =>
  Option.match(model.accountPanel, {
    onSome: panel => shownAccount(model, panel, h),
    onNone: () => {
      const tab = model.settingsTab === 'Home' ? FIRST : model.settingsTab
      return {
        key: model.settingsTab,
        title: titleOf(model, tab),
        back: Message.ClickedSettingsTab({ tab: 'Home' }),
        backOnPhoneOnly: true,
        busy: false,
        page: pageOf(model, tab, h),
      }
    },
  })

const closeButton = (h: H, phone: 'phone' | 'wide') =>
  h.button
    .class(`${SHAPE.round} ${phone === 'phone' ? 'md:hidden' : ''}`)
    .attrs({ type: 'button', 'aria-label': t('Close settings') })
    .on('click', Message.ClosedSettings())
    .children(closeIcon(h))

const SCROLLS = 'min-h-0 flex-1 overflow-y-auto overscroll-contain'

export const settingsDialog = (model: Model, h: H) => {
  const panel = Option.getOrUndefined(model.accountPanel)
  if (!model.settingsOpen && panel === undefined) {
    return null
  }
  const shown = shownOf(model, h)
  const atList = panel === undefined && model.settingsTab === 'Home'
  return h.div
    .class(
      'fixed inset-0 z-100 flex items-center justify-center bg-black/45 md:p-4',
    )
    .children(
      h.div
        .class(SHAPE.window)
        .attrs({
          role: 'dialog',
          'aria-modal': 'true',
          'aria-label': t('Settings'),
          // To give the focus back when the page changes (pageFocus.ts).
          'data-settings-page': shown.key,
        })
        .children(
          h.nav
            .key('list')
            .class(
              `${atList ? 'flex' : 'hidden md:flex'} w-full shrink-0 flex-col border-tg-border md:w-[20rem] md:border-r`,
            )
            .attrs({ 'aria-label': t('Settings') })
            .children(
              settingsHead(
                { title: t('Settings'), close: closeButton(h, 'phone') },
                null,
                h,
              ),
              h.div.class('shrink-0 px-3 pb-2').children(
                searchField(
                  {
                    label: t('Search settings'),
                    value: model.settingsQuery,
                  },
                  value => Message.UpdatedSettingsQuery({ value }),
                  searchIcon(h),
                  h,
                ),
              ),
              h.div
                .class(`${SCROLLS} px-1`)
                .children(
                  model.settingsQuery.trim() === ''
                    ? list(model, h)
                    : results(model, h),
                ),
            ),
          h.section
            .key('page')
            .class(
              `${atList ? 'hidden md:flex' : 'flex'} min-w-0 flex-1 flex-col ${SHAPE.ground} ${panel === undefined ? '' : 'tg-account-settings'}`,
            )
            .attrs({
              'aria-label': shown.title,
              'data-settings-pane': '',
              ...(panel === undefined
                ? {}
                : { 'aria-busy': shown.busy ? 'true' : 'false' }),
            })
            .children(
              settingsHead(
                {
                  title: shown.title,
                  backOnPhoneOnly: shown.backOnPhoneOnly,
                  close: closeButton(h, 'wide'),
                  ...(shown.back === undefined ? {} : { back: shown.back }),
                },
                backIcon(h),
                h,
              ),
              panel === undefined || panel.note === ''
                ? null
                : h.div
                    .key('note')
                    .class('shrink-0 px-7 pb-2')
                    .children(panelNote(panel.note, h)),
              h.div
                .key(shown.key)
                .class(`${SCROLLS} px-3 pt-1 pb-6`)
                .children(shown.page),
            ),
        ),
    )
}

/** Asks before what an account loses by it, over the settings. */
export const settingsQuestion = (model: Model, h: H) => {
  const asking = Option.getOrUndefined(
    Option.flatMap(model.accountPanel, panel => panel.asking),
  )
  if (asking === undefined) {
    return null
  }
  const last = asking.questions.length === 1
  return h.div
    .key(`ask-${asking.questions.length}`)
    .class(
      'fixed inset-0 z-100 flex items-center justify-center bg-black/45 p-4',
    )
    .children(
      h.div
        .class(SHAPE.dialog)
        .attrs({
          role: 'alertdialog',
          'aria-modal': 'true',
          'aria-label': t('Are you sure?'),
          'aria-describedby': 'settings-question',
        })
        .children(
          h.p
            .class(`m-0 break-words ${TYPE.row}`)
            .attrs({ id: 'settings-question' })
            .children(asking.questions[0]),
          panelActions(
            [
              panelButton(
                t('Cancel'),
                Message.AnsweredAccountQuestion({ yes: false }),
                false,
                h,
              ),
              dangerButton(
                last ? asking.act : t('Continue'),
                Message.AnsweredAccountQuestion({ yes: true }),
                false,
                h,
              ),
            ],
            h,
          ),
        ),
    )
}
