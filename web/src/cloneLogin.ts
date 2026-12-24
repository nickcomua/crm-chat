/**
 * "Log in again for native notifications", in the Android app's settings.
 * Telegram ties a session to the application it logged in as, and sends FCM
 * pushes to some applications' sessions only
 * (docs/plans/android-native-push.md). An account whose session is another
 * application's gets a new one, which the session it has here approves
 * (crates/telegram's `clone.rs`): no phone number and no code.
 *
 * A new device appears in the account's list, so nothing is done before the
 * person has read that and pressed the button.
 */
import * as Effect from 'effect/Effect'
import * as Option from 'effect/Option'
import * as Redacted from 'effect/Redacted'
import * as Schema from 'effect/Schema'
import { Command, type Component } from 'effect/ui'
import type { Html } from 'effect/ui/html'

import type { CloneDialog } from './cloneLoginSchema'
import type { Model } from './main'
import { Message } from './message'
import { accountCall, desktopFailure } from './telegram'
import { telegramApp } from './telegramApp'
import { t } from './words'

type Step = Component.Step<Model, Message, never>
type Of<T extends Message['_tag']> = Extract<Message, { readonly _tag: T }>

const application = {
  apiId: String(telegramApp.apiId),
  apiHash: telegramApp.apiHash,
}

/** Whether the account's session is another application's than this app's. */
export const LoadCloneWanted = Command.make(
  'LoadCloneWanted',
  { args: { accountId: Schema.String } },
  ({ accountId }) =>
    Effect.tryPromise(() =>
      accountCall(accountId, 'clone_wanted', application),
    ).pipe(
      Effect.flatMap(Schema.decodeUnknownEffect(Schema.Boolean)),
      Effect.match({
        onSuccess: wanted => Message.GotCloneWanted({ accountId, wanted }),
        onFailure: () => Message.GotCloneWanted({ accountId, wanted: false }),
      }),
    ),
)

const Answer = Schema.Struct({
  _tag: Schema.Literals(['Authorized', 'Password']),
  hint: Schema.optional(Schema.String),
})

const answered = (accountId: string, call: () => Promise<unknown>) =>
  Effect.tryPromise(call).pipe(
    Effect.flatMap(Schema.decodeUnknownEffect(Answer)),
    Effect.match({
      onSuccess: ({ _tag, hint = '' }) =>
        _tag === 'Password'
          ? Message.AskedClonePassword({ accountId, hint })
          : Message.LoggedInAgain({ accountId }),
      onFailure: error =>
        Message.FailedLogInAgain({
          accountId,
          error: desktopFailure('cause' in error ? error.cause : undefined),
        }),
    }),
  )

export const LogInAgain = Command.make(
  'LogInAgain',
  { args: { accountId: Schema.String } },
  ({ accountId }) =>
    answered(accountId, () =>
      accountCall(accountId, 'clone_login', application),
    ),
)

export const SendClonePassword = Command.make(
  'SendClonePassword',
  {
    args: {
      accountId: Schema.String,
      password: Schema.Redacted(Schema.String),
    },
  },
  ({ accountId, password }) =>
    answered(accountId, () =>
      accountCall(accountId, 'clone_password', {
        password: Redacted.value(password),
      }),
    ),
)

/** The new session, which waits for a password, is given up. */
export const CancelClone = Command.make(
  'CancelClone',
  { args: { accountId: Schema.String } },
  ({ accountId }) =>
    Effect.tryPromise(() => accountCall(accountId, 'clone_cancel')).pipe(
      Effect.match({
        onSuccess: () => Message.CompletedQuietly(),
        onFailure: () => Message.CompletedQuietly(),
      }),
    ),
)

/**
 * After the switch: the app registers the account's pushes again
 * (`syncPushes` in MainActivity.kt), and the page starts anew, because the
 * file ids it holds are the old session's.
 */
export const StartAnew = Command.make('StartAnew', {}, () =>
  Effect.sync(() => {
    const bridge: unknown = Reflect.get(globalThis, 'CrmAndroid')
    if (typeof bridge === 'object' && bridge !== null) {
      const sync: unknown = Reflect.get(bridge, 'syncPushes')
      if (typeof sync === 'function') {
        Reflect.apply(sync, bridge, [])
      }
    }
    globalThis.location.reload()
    return Message.CompletedQuietly()
  }),
)

/**
 * Asks about each Telegram account when the settings show native
 * notifications on.
 */
export const askCloneWanted = ($: Step): Step => {
  const { model } = $
  return model.fixturePreview ||
    !model.androidApp ||
    model.settings.nativePush !== true
    ? $
    : $.run(
        ...model.accounts
          .filter(account => account.network === 'telegram')
          .map(account => LoadCloneWanted.make({ accountId: account.id })),
      )
}

const empty = Redacted.make('')

const change = ($: Step, next: (dialog: CloneDialog) => CloneDialog): Step =>
  $.evolve({ cloneDialog: Option.map(next) })

/** The dialog, unless it waits for Telegram. */
const idle = ($: Step): CloneDialog | undefined =>
  Option.getOrUndefined(
    Option.filter($.model.cloneDialog, dialog => !dialog.busy),
  )

const isOpenFor = ($: Step, accountId: string): boolean =>
  Option.exists($.model.cloneDialog, dialog => dialog.accountId === accountId)

export const cloneUpdates = {
  GotCloneWanted: (
    $: Step,
    { accountId, wanted }: Of<'GotCloneWanted'>,
  ): Step =>
    $.evolve({
      cloneWanted: all =>
        wanted
          ? [...all.filter(id => id !== accountId), accountId]
          : all.filter(id => id !== accountId),
    }),
  ClickedLogInAgain: ($: Step, { accountId }: Of<'ClickedLogInAgain'>): Step =>
    Option.isSome($.model.cloneDialog)
      ? $
      : $.evolve({
          cloneDialog: Option.some({
            accountId,
            step: 'Ask' as const,
            hint: '',
            secret: empty,
            busy: false,
            error: '',
          }),
        }),
  ConfirmedLogInAgain: ($: Step): Step => {
    const dialog = idle($)
    return dialog === undefined ||
      dialog.step !== 'Ask' ||
      $.model.fixturePreview
      ? $
      : change($, current => ({ ...current, busy: true, error: '' })).run(
          LogInAgain.make({ accountId: dialog.accountId }),
        )
  },
  UpdatedClonePassword: (
    $: Step,
    { value }: Of<'UpdatedClonePassword'>,
  ): Step =>
    idle($) === undefined
      ? $
      : change($, current => ({ ...current, secret: value })),
  SubmittedClonePassword: ($: Step): Step => {
    const dialog = idle($)
    return dialog === undefined ||
      dialog.step !== 'Password' ||
      Redacted.value(dialog.secret) === '' ||
      $.model.fixturePreview
      ? $
      : // The field is emptied as it is sent.
        change($, current => ({
          ...current,
          busy: true,
          secret: empty,
          error: '',
        })).run(
          SendClonePassword.make({
            accountId: dialog.accountId,
            password: dialog.secret,
          }),
        )
  },
  AskedClonePassword: (
    $: Step,
    { accountId, hint }: Of<'AskedClonePassword'>,
  ): Step =>
    isOpenFor($, accountId)
      ? change($, current => ({
          ...current,
          busy: false,
          step: 'Password',
          hint,
        }))
      : $,
  LoggedInAgain: ($: Step, { accountId }: Of<'LoggedInAgain'>): Step =>
    $.evolve({
      cloneDialog: Option.none(),
      cloneWanted: all => all.filter(id => id !== accountId),
    }).run(StartAnew.make()),
  FailedLogInAgain: (
    $: Step,
    { accountId, error }: Of<'FailedLogInAgain'>,
  ): Step =>
    isOpenFor($, accountId)
      ? change($, current => ({ ...current, busy: false, error }))
      : $,
  ClosedCloneDialog: ($: Step): Step => {
    const dialog = idle($)
    if (dialog === undefined) {
      return $
    }
    const closed = $.evolve({ cloneDialog: Option.none() })
    return dialog.step === 'Password' && !$.model.fixturePreview
      ? closed.run(CancelClone.make({ accountId: dialog.accountId }))
      : closed
  },
}

/** Back closes the dialog, but not while it waits for Telegram. */
export const cloneBack = (model: Model): Option.Option<Message> =>
  Option.map(model.cloneDialog, () => Message.ClosedCloneDialog())

// What the page shows

const titleOf = (model: Model, accountId: string): string =>
  model.accounts.find(account => account.id === accountId)?.title ?? ''

const needsClone = (model: Model, accountId: string): boolean =>
  model.androidApp &&
  model.settings.nativePush === true &&
  model.cloneWanted.includes(accountId)

/** Under "Native notifications": some accounts need a new session. */
export const cloneHint = (model: Model, h: Html.H<Message>) =>
  model.accounts.some(account => needsClone(model, account.id))
    ? h.div
        .key('clone-hint')
        .class('flex flex-col items-start gap-1 pb-2 pl-[3.25rem] pr-3')
        .children(
          h.p
            .class('m-0 text-[13px] text-tg-muted')
            .children(t('Some accounts have to log in again for these.')),
          h.button
            .class(
              'cursor-pointer border-0 bg-transparent p-0 text-[14px] font-semibold text-tg-primary',
            )
            .attrs({ type: 'button' })
            .on('click', Message.ClickedSettingsTab({ tab: 'Accounts' }))
            .children(t('Show accounts')),
        )
    : null

/** In the account manager, under an account that needs a new session. */
export const cloneOffer = (
  model: Model,
  account: { readonly id: string; readonly title: string },
  h: Html.H<Message>,
) =>
  needsClone(model, account.id)
    ? h.div
        .key('clone-offer')
        .class('flex flex-col items-start gap-1 pt-1 pl-14')
        .children(
          h.p
            .class('m-0 text-[13px] text-tg-muted')
            .children(
              t(
                'Telegram does not send native notifications to the login it has here.',
              ),
            ),
          h.button
            .class(
              'cursor-pointer rounded-full border-0 bg-tg-primary px-4 py-2 text-[14px] font-semibold text-tg-primary-text',
            )
            .attrs({ type: 'button' })
            .on('click', Message.ClickedLogInAgain({ accountId: account.id }))
            .children(t('Log in again for native notifications')),
        )
    : null

const textButton =
  'cursor-pointer rounded-lg border-0 bg-transparent px-3 py-2 text-[14px] font-semibold uppercase text-tg-primary hover:bg-tg-hover disabled:opacity-50'

/** What logging in again does, then the two-step password if one is set. */
export const cloneDialog = (model: Model, h: Html.H<Message>) => {
  const dialog = Option.getOrUndefined(model.cloneDialog)
  if (dialog === undefined) {
    return null
  }
  const asks = dialog.step === 'Ask'
  return h.div
    .class(
      'fixed inset-0 z-100 flex items-center justify-center bg-black/45 p-4',
    )
    .children(
      h.form
        .class(
          'animate-menu-in flex max-h-[calc(100dvh-2rem)] w-full max-w-[24rem] flex-col overflow-y-auto rounded-2xl bg-tg-panel p-4 text-tg-text shadow-[0_0.25rem_1.5rem_rgba(0,0,0,0.4)]',
        )
        .attrs({
          role: 'dialog',
          'aria-modal': 'true',
          'aria-label': t('Log in again'),
          novalidate: '',
          autocomplete: 'off',
        })
        .on(
          'submit',
          asks
            ? Message.ConfirmedLogInAgain()
            : Message.SubmittedClonePassword(),
        )
        .children(
          h.h2
            .class('m-0 mb-2 text-[18px] font-semibold')
            .children(t('Log in again')),
          ...(asks
            ? [
                h.p
                  .key('what')
                  .class('m-0 mb-2 text-[15px]')
                  .children(
                    t(
                      'This logs {title} in to Telegram once more on this phone. The login you have here approves it, so no phone number or code is needed.',
                      { title: titleOf(model, dialog.accountId) },
                    ),
                  ),
                h.p
                  .key('devices')
                  .class('m-0 text-[15px]')
                  .children(
                    t(
                      'A new device will appear in Telegram’s list of devices. The old one stays there until you end it. Your chats and this app’s settings stay as they are.',
                    ),
                  ),
              ]
            : [
                h.p
                  .key('password')
                  .class('m-0 mb-2 text-[15px]')
                  .children(
                    t(
                      'This account has two-step verification. Enter its password to finish.',
                    ),
                  ),
                dialog.hint === ''
                  ? null
                  : h.p
                      .key('hint')
                      .class('m-0 mb-2 text-[14px] text-tg-muted')
                      .children(`Hint: ${dialog.hint}`),
                h.input
                  .key('secret')
                  .class(
                    'w-full min-w-0 rounded-lg border-2 border-tg-border bg-transparent px-3 py-2 text-[16px] text-tg-text outline-none placeholder:text-tg-muted focus:border-tg-primary disabled:opacity-50',
                  )
                  .attrs({
                    type: 'password',
                    placeholder: t('Password'),
                    'aria-label': t('Password'),
                    autocomplete: 'current-password',
                  })
                  .value(Redacted.value(dialog.secret))
                  .disabled(dialog.busy)
                  .on('input', ({ value }) =>
                    Message.UpdatedClonePassword({
                      value: Redacted.make(value),
                    }),
                  ),
              ]),
          dialog.error === ''
            ? null
            : h.p
                .key('error')
                .class('m-0 mt-3 text-[14px] text-tg-danger')
                .attr('role', 'alert')
                .children(dialog.error),
          h.div.class('mt-3 flex justify-end gap-1').children(
            h.button
              .class(textButton)
              .attrs({ type: 'button' })
              .disabled(dialog.busy)
              .on('click', Message.ClosedCloneDialog())
              .children(t('Cancel')),
            h.button
              .class(textButton)
              .attrs({ type: 'submit' })
              .disabled(
                dialog.busy || (!asks && Redacted.value(dialog.secret) === ''),
              )
              .children(dialog.busy ? t('Logging in…') : t('Log in')),
          ),
        ),
    )
}
