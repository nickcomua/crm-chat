/**
 * An account's settings on its network: where it is logged in, its own
 * details, who may see and reach it, what it keeps on this device, its
 * password (crates/network/src/settings.rs). This is the frame: the calls,
 * the handlers `main.ts` spreads into its update, and the panel with its
 * menu. Each page is a module of its own; schemas in
 * `accountPanelSchema.ts`.
 *
 * A page is a list of what the network said and buttons that call it. What
 * can lock or log out the account is asked twice before the call.
 */
import * as Effect from 'effect/Effect'
import * as Option from 'effect/Option'
import * as Schema from 'effect/Schema'
import { Command, type Component, type View } from 'effect/ui'
import type { Html } from 'effect/ui/html'

import {
  AccountPage,
  type AccountPanel,
  BlockedPage,
  DeviceList,
  EmailCode,
  Named,
  OwnDetails,
  Passkey,
  PasswordState,
  PrivacySetting,
  StorageUse,
} from './accountPanelSchema'
import { detailsPage } from './detailsPage'
import { devicesPage } from './devicesPage'
import { closeIcon } from './icons'
import type { Model } from './main'
import { Message } from './message'
import { type Feature, can } from './networks'
import { newChatsPage } from './newChatsPage'
import { dangerButton, panelButton, panelNote } from './panelParts'
import { passkeysPage, passwordPage } from './passwordPage'
import { blockedPage, privacyPage } from './privacyPage'
import { spamPage } from './spamPage'
import { SpamChat } from './spamSchema'
import { storagePage } from './storagePage'
import { accountCall, desktopFailure } from './telegram'
import { english, t } from './words'

type Step = Component.Step<Model, Message, never>
type Of<T extends Message['_tag']> = Extract<Message, { readonly _tag: T }>
type Args = Readonly<Record<string, unknown>>

/** Each page: its name in the menu, what it needs, and what it loads. */
const pages: Readonly<
  Record<
    Exclude<AccountPage, 'Menu'>,
    { readonly name: string; readonly needs: Feature; readonly load: string }
  >
> = {
  Details: {
    name: english('Name and username'),
    needs: 'ownDetails',
    load: 'own_details',
  },
  Privacy: { name: english('Privacy'), needs: 'privacy', load: 'privacy' },
  NewChats: {
    name: english('Disappearing messages in new chats'),
    needs: 'newChatTimer',
    load: 'new_chat_timer',
  },
  Blocked: {
    name: english('Blocked people'),
    needs: 'blockedList',
    load: 'blocked',
  },
  Spam: { name: english('Spam'), needs: 'reportSpam', load: 'spam_chats' },
  Devices: { name: english('Devices'), needs: 'devices', load: 'devices' },
  Password: {
    name: english('Password and login e-mail'),
    needs: 'accountPassword',
    load: 'password_state',
  },
  Passkeys: { name: english('Passkeys'), needs: 'passkeys', load: 'passkeys' },
  Storage: { name: english('Storage'), needs: 'storage', load: 'storage' },
}

const pageNames: ReadonlyArray<Exclude<AccountPage, 'Menu'>> = [
  'Details',
  'Privacy',
  'NewChats',
  'Blocked',
  'Spam',
  'Devices',
  'Password',
  'Passkeys',
  'Storage',
]

/** The pages an account's network has. */
const pagesOf = (
  model: Model,
  network: Model['accounts'][number]['network'],
): ReadonlyArray<Exclude<AccountPage, 'Menu'>> =>
  pageNames.filter(page =>
    can(network, pages[page].needs, model.reportedFeatures),
  )

/** Whether an account has any settings of its network's here. */
export const accountSettingsOn = (
  model: Model,
  account: { readonly network: Model['accounts'][number]['network'] },
): boolean => pagesOf(model, account.network).length > 0

// The call.

export const CallAccount = Command.make(
  'CallAccount',
  {
    args: {
      accountId: Schema.String,
      command: Schema.String,
      args: Schema.Record(Schema.String, Schema.Unknown),
    },
  },
  ({ accountId, command, args }) =>
    Effect.tryPromise(() => accountCall(accountId, command, args)).pipe(
      Effect.match({
        onSuccess: value =>
          Message.CompletedAccountCall({ accountId, command, value }),
        onFailure: ({ cause }) =>
          Message.FailedAccountCall({
            accountId,
            command,
            error: desktopFailure(cause),
          }),
      }),
    ),
)

// What an answer changes.

const keep =
  <A>(
    schema: Schema.ConstraintDecoder<A>,
    put: (panel: AccountPanel, value: A) => Partial<AccountPanel>,
  ) =>
  (panel: AccountPanel, value: unknown): AccountPanel =>
    Option.match(Schema.decodeUnknownOption(schema)(value), {
      onNone: () => ({
        ...panel,
        note: t('The network answered something unexpected.'),
      }),
      onSome: known => ({ ...panel, ...put(panel, known) }),
    })

const details = keep(OwnDetails, (_, value) => ({
  details: Option.some(value),
  part: '',
  fields: {},
}))
const newChatTimer = keep(Schema.Number, (_, value) => ({
  newChatTimer: Option.some(value),
}))
const storage = keep(StorageUse, (_, value) => ({
  storage: Option.some(value),
}))
const passkeys = keep(Schema.Array(Passkey), (_, value) => ({
  passkeys: Option.some(value),
}))
const password = keep(PasswordState, (_, value) => ({
  password: Option.some(value),
  part: '',
  fields: {},
  code: Option.none(),
}))
const code =
  (part: string) =>
  (panel: AccountPanel, value: unknown): AccountPanel =>
    keep(EmailCode, (_, sent) => ({ code: Option.some(sent), part }))(
      panel,
      value,
    )

/** What each answer is, by the call it is for. */
const answers: Readonly<
  Record<string, (panel: AccountPanel, value: unknown) => AccountPanel>
> = {
  devices: keep(DeviceList, (_, value) => ({ devices: Option.some(value) })),
  own_details: details,
  change_details: details,
  privacy: keep(Schema.Array(PrivacySetting), (_, value) => ({
    privacy: Option.some(value),
  })),
  set_privacy: keep(PrivacySetting, (panel, value) => ({
    privacy: Option.map(panel.privacy, all =>
      all.map(known => (known.key === value.key ? value : known)),
    ),
  })),
  new_chat_timer: newChatTimer,
  set_new_chat_timer: newChatTimer,
  // The next page of the blocked is added to those shown.
  blocked: keep(BlockedPage, (panel, value) => ({
    blocked: Option.some({
      ...value,
      blocked: [
        ...Option.match(panel.blocked, {
          onNone: () => [],
          onSome: ({ blocked, next }) => (next === undefined ? [] : blocked),
        }),
        ...value.blocked,
      ],
    }),
  })),
  spam_chats: keep(Schema.Array(SpamChat), (_, value) => ({
    spam: Option.some(value),
  })),
  find_people: keep(Schema.Array(Named), (_, value) => ({
    found: value,
    note: value.length === 0 ? t('Nobody was found.') : '',
  })),
  storage,
  clear_storage: storage,
  password_state: password,
  set_password: password,
  set_recovery_email: password,
  confirm_recovery_email: password,
  recover_password: password,
  confirm_login_email: password,
  forgot_password: code('recover'),
  set_login_email: code('confirmLogin'),
  passkeys,
  remove_passkey: passkeys,
}

/** The calls after which the page is asked for again. */
const reloads: ReadonlySet<string> = new Set([
  'end_device',
  'end_other_devices',
  'set_idle_days',
  'confirm_qr',
  'unblock',
  'not_spam',
])

// The handlers.

const fresh = (accountId: string, title: string): AccountPanel => ({
  accountId,
  title,
  page: 'Menu',
  busy: false,
  note: '',
  asking: Option.none(),
  fields: {},
  part: '',
  devices: Option.none(),
  details: Option.none(),
  privacy: Option.none(),
  newChatTimer: Option.none(),
  blocked: Option.none(),
  spam: Option.none(),
  storage: Option.none(),
  password: Option.none(),
  passkeys: Option.none(),
  code: Option.none(),
  found: [],
})

/** Changes the panel, when it is open and for this account. */
const withPanel = (
  $: Step,
  change: (panel: AccountPanel) => AccountPanel,
  accountId?: string,
): Step =>
  $.evolve({
    accountPanel: Option.map($.model.accountPanel, panel =>
      accountId === undefined || panel.accountId === accountId
        ? change(panel)
        : panel,
    ),
  })

/** Makes a call, unless one is on its way. */
const calls = ($: Step, command: string, args: Args): Step => {
  const panel = Option.getOrUndefined($.model.accountPanel)
  return panel === undefined || panel.busy
    ? $
    : withPanel($, known => ({
        ...known,
        busy: true,
        note: '',
        asking: Option.none(),
      })).run(CallAccount.make({ accountId: panel.accountId, command, args }))
}

export const accountPanelUpdates = {
  ClickedAccountSettings: (
    $: Step,
    { accountId, page }: Of<'ClickedAccountSettings'>,
  ): Step => {
    const account = $.model.accounts.find(known => known.id === accountId)
    if (account === undefined || $.model.fixturePreview) {
      return $
    }
    const all = pagesOf($.model, account.network)
    // One page needs no menu.
    const wanted = all.length === 1 ? all[0] : all.find(known => known === page)
    const open = $.evolve({
      accountPanel: Option.some(fresh(accountId, account.title)),
    })
    return wanted === undefined
      ? open
      : calls(
          withPanel(open, panel => ({ ...panel, page: wanted })),
          pages[wanted].load,
          {},
        )
  },
  ClosedAccountSettings: ($: Step): Step =>
    $.evolve({ accountPanel: Option.none() }),
  OpenedAccountPage: ($: Step, { page }: Of<'OpenedAccountPage'>): Step => {
    const next = withPanel($, panel => ({
      ...fresh(panel.accountId, panel.title),
      page,
      // An answer on its way is for the page that was left.
      busy: false,
    }))
    return page === 'Menu' ? next : calls(next, pages[page].load, {})
  },
  OpenedAccountPart: ($: Step, { part }: Of<'OpenedAccountPart'>): Step =>
    withPanel($, panel => ({
      ...panel,
      part,
      fields: {},
      found: [],
      note: '',
    })),
  UpdatedAccountField: (
    $: Step,
    { field, value }: Of<'UpdatedAccountField'>,
  ): Step =>
    withPanel($, panel => ({
      ...panel,
      fields: { ...panel.fields, [field]: value },
      note: '',
    })),
  AskedAccountCall: (
    $: Step,
    { command, args, questions, act }: Of<'AskedAccountCall'>,
  ): Step =>
    questions.length === 0
      ? calls($, command, args)
      : withPanel($, panel => ({
          ...panel,
          note: '',
          asking: Option.some({ command, args, questions, act }),
        })),
  AnsweredAccountQuestion: (
    $: Step,
    { yes }: Of<'AnsweredAccountQuestion'>,
  ): Step => {
    const asking = Option.flatMap($.model.accountPanel, panel => panel.asking)
    if (Option.isNone(asking) || !yes) {
      return withPanel($, panel => ({ ...panel, asking: Option.none() }))
    }
    const [, ...left] = asking.value.questions
    return left.length === 0
      ? calls($, asking.value.command, asking.value.args)
      : withPanel($, panel => ({
          ...panel,
          asking: Option.some({ ...asking.value, questions: left }),
        }))
  },
  CompletedAccountCall: (
    $: Step,
    { accountId, command, value }: Of<'CompletedAccountCall'>,
  ): Step => {
    const panel = Option.getOrUndefined($.model.accountPanel)
    if (panel?.accountId !== accountId) {
      return $
    }
    const answer = answers[command]
    const next = withPanel($, known => {
      const done = { ...known, busy: false }
      return answer === undefined ? done : answer(done, value)
    })
    if (reloads.has(command) && panel.page !== 'Menu') {
      return calls(
        withPanel(next, known => ({
          ...known,
          part: '',
          fields: {},
          blocked: Option.none(),
        })),
        pages[panel.page].load,
        {},
      )
    }
    // The new name is the account's everywhere on the page.
    const named = Option.flatMap(next.model.accountPanel, open => open.details)
    return command === 'change_details' && Option.isSome(named)
      ? withTitle(
          next,
          accountId,
          [named.value.name, named.value.lastName ?? ''].join(' ').trim(),
        )
      : next
  },
  FailedAccountCall: (
    $: Step,
    { accountId, error }: Of<'FailedAccountCall'>,
  ): Step =>
    withPanel($, panel => ({ ...panel, busy: false, note: error }), accountId),
}

const withTitle = ($: Step, accountId: string, title: string): Step =>
  $.evolve({
    accounts: $.model.accounts.map(account =>
      account.id === accountId ? { ...account, title } : account,
    ),
    accountPanel: Option.map($.model.accountPanel, panel => ({
      ...panel,
      title,
    })),
  })

/** Back: out of a question, a part, a page, then the panel. */
export const accountPanelBack = (model: Model): Option.Option<Message> =>
  Option.map(model.accountPanel, panel => {
    if (Option.isSome(panel.asking)) {
      return Message.AnsweredAccountQuestion({ yes: false })
    }
    if (panel.part !== '') {
      return Message.OpenedAccountPart({ part: '' })
    }
    const account = model.accounts.find(({ id }) => id === panel.accountId)
    return panel.page !== 'Menu' &&
      account !== undefined &&
      pagesOf(model, account.network).length > 1
      ? Message.OpenedAccountPage({ page: 'Menu' })
      : Message.ClosedAccountSettings()
  })

// The view.

const menu = (
  model: Model,
  panel: AccountPanel,
  h: Html.H<Message>,
): View.Input<Message> => {
  const account = model.accounts.find(({ id }) => id === panel.accountId)
  return account === undefined
    ? null
    : h.div
        .key('menu')
        .children(
          pagesOf(model, account.network).map(page =>
            h.button
              .key(page)
              .class(
                'block w-full cursor-pointer rounded-xl border-0 bg-transparent px-3 py-3 text-left text-[15px] font-medium text-tg-text hover:bg-tg-hover',
              )
              .attrs({ type: 'button' })
              .on('click', Message.OpenedAccountPage({ page }))
              .children(t(pages[page].name)),
          ),
        )
}

const pageView = (
  model: Model,
  panel: AccountPanel,
  h: Html.H<Message>,
): View.Input<Message> => {
  switch (panel.page) {
    case 'Menu':
      return menu(model, panel, h)
    case 'Devices':
      return devicesPage(model, panel, h)
    case 'Details':
      return detailsPage(model, panel, h)
    case 'Privacy':
      return privacyPage(panel, model.settings.ghost, h)
    case 'NewChats':
      return newChatsPage(model, panel, h)
    case 'Blocked':
      return blockedPage(panel, h)
    case 'Spam':
      return spamPage(panel, h)
    case 'Storage':
      return storagePage(panel, h)
    case 'Password':
      return passwordPage(panel, h)
    case 'Passkeys':
      return passkeysPage(panel, h)
  }
}

const question = (panel: AccountPanel, h: Html.H<Message>) => {
  const asking = Option.getOrUndefined(panel.asking)
  if (asking === undefined) {
    return null
  }
  const last = asking.questions.length === 1
  return h.div
    .key(`ask-${asking.questions.length}`)
    .class('flex flex-col gap-3')
    .attrs({ role: 'alertdialog', 'aria-label': t('Are you sure?') })
    .children(
      h.p.class('m-0 text-[15px] break-words').children(asking.questions[0]),
      h.div
        .class('flex justify-end gap-1')
        .children(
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
        ),
    )
}

/** The panel with an account's settings, over everything, while open. */
export const accountPanelDialog = (model: Model, h: Html.H<Message>) => {
  const panel = Option.getOrUndefined(model.accountPanel)
  if (panel === undefined) {
    return null
  }
  const name =
    panel.page === 'Menu'
      ? t('Settings of {account}', { account: panel.title })
      : t(pages[panel.page].name)
  const back = Option.getOrUndefined(accountPanelBack(model))
  const goesBack = back !== undefined && back._tag !== 'ClosedAccountSettings'
  return h.div
    .class(
      'fixed inset-0 z-100 flex items-center justify-center bg-black/45 p-4',
    )
    .children(
      h.div
        .class(
          'tg-account-settings animate-menu-in flex max-h-[calc(100dvh-2rem)] w-full max-w-[28rem] flex-col gap-3 rounded-2xl bg-tg-panel p-4 text-tg-text shadow-[0_0.25rem_1.5rem_rgba(0,0,0,0.4)]',
        )
        .attrs({
          role: 'dialog',
          'aria-modal': 'true',
          'aria-label': name,
          'aria-busy': panel.busy ? 'true' : 'false',
        })
        .children(
          h.div.class('flex items-center gap-2').children(
            goesBack ? panelButton(t('Back'), back, false, h) : null,
            h.h2
              .class(
                'm-0 min-w-0 flex-1 text-[18px] leading-snug font-semibold break-words',
              )
              .children(name),
            h.button
              .class(
                'flex size-9 cursor-pointer items-center justify-center rounded-full border-0 bg-transparent text-tg-muted hover:bg-tg-hover',
              )
              .attrs({
                type: 'button',
                'aria-label': t('Close account settings'),
              })
              .on('click', Message.ClosedAccountSettings())
              .children(closeIcon(h)),
          ),
          panelNote(panel.note, h),
          h.div
            .class('-mx-2 min-h-0 overflow-y-auto overscroll-contain px-2')
            .children(
              Option.isSome(panel.asking)
                ? question(panel, h)
                : pageView(model, panel, h),
            ),
        ),
    )
}
