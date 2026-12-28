/**
 * "Restore earlier messages" in Messenger's encrypted chats: this device
 * has only what came since it was added, and older messages are in the
 * account's encrypted backup. The dialog opens the backup with the recovery
 * code or the PIN (crates/messenger's `backup`), which adds this app to it
 * as one more device; from then on older pages load as any chat's do.
 *
 * One press is one attempt. Nothing here sends a PIN or a code by itself,
 * and a PIN only after a check has said how many attempts are left.
 *
 * The client says whether this is offered at all (`BackupState`): it is
 * `off` while the client's own switch is.
 */
import * as Effect from 'effect/Effect'
import * as Option from 'effect/Option'
import * as Redacted from 'effect/Redacted'
import * as Schema from 'effect/Schema'
import { Command, type Component } from 'effect/ui'
import type { Html } from 'effect/ui/html'

import { encryptedChat } from './accountTrouble'
import {
  BackupCheck,
  type BackupDialog,
  BackupMethod,
  BackupState,
} from './backupSchema'
import type { ChatFace } from './chatFace'
import type { Model } from './main'
import { Message } from './message'
import { accountOfChat } from './networks'
import { accountCall, desktopFailure } from './telegram'
import { t, tCount, told } from './words'

type Step = Component.Step<Model, Message, never>
type Of<T extends Message['_tag']> = Extract<Message, { readonly _tag: T }>

/** Asks this device where the account stands with its backup. */
export const LoadBackupState = Command.make(
  'LoadBackupState',
  { args: { accountId: Schema.String, chatId: Schema.String } },
  ({ accountId, chatId }) =>
    Effect.tryPromise(() => accountCall(accountId, 'backup', { chatId })).pipe(
      Effect.flatMap(Schema.decodeUnknownEffect(BackupState)),
      Effect.match({
        onSuccess: state => Message.GotBackupState({ accountId, state }),
        onFailure: () => Message.GotBackupState({ accountId, state: 'off' }),
      }),
    ),
)

/** Asks Messenger how many PIN attempts are left. It uses none. */
export const CheckBackup = Command.make(
  'CheckBackup',
  { args: { accountId: Schema.String } },
  ({ accountId }) =>
    Effect.tryPromise(() => accountCall(accountId, 'backup_check')).pipe(
      Effect.flatMap(Schema.decodeUnknownEffect(BackupCheck)),
      Effect.match({
        onSuccess: check => Message.CheckedBackup({ accountId, check }),
        onFailure: error =>
          Message.FailedBackup({
            accountId,
            error: desktopFailure('cause' in error ? error.cause : undefined),
          }),
      }),
    ),
)

/** One attempt to open the backup, or to finish an unfinished restore. */
export const RestoreBackup = Command.make(
  'RestoreBackup',
  {
    args: {
      accountId: Schema.String,
      method: BackupMethod,
      secret: Schema.Redacted(Schema.String),
    },
  },
  ({ accountId, method, secret }) =>
    Effect.tryPromise(() =>
      accountCall(accountId, 'backup_restore', {
        method,
        ...(method === 'finish' ? {} : { secret: Redacted.value(secret) }),
      }),
    ).pipe(
      Effect.match({
        onSuccess: () => Message.RestoredBackup({ accountId }),
        onFailure: error =>
          Message.FailedBackup({
            accountId,
            error: desktopFailure(error.cause),
          }),
      }),
    ),
)

/**
 * After a page of a chat's history: in an encrypted chat, whether what is
 * before this device's messages can be restored.
 */
export const askBackupState = ($: Step, chatId: string): Step => {
  const { model } = $
  const account = accountOfChat(model.accounts, chatId)
  return model.fixturePreview ||
    account === undefined ||
    encryptedChat(model, chatId) !== 'Dialog'
    ? $
    : $.run(LoadBackupState.make({ accountId: account.id, chatId }))
}

const empty = Redacted.make('')

const change = ($: Step, next: (dialog: BackupDialog) => BackupDialog): Step =>
  $.evolve({ backupDialog: Option.map(next) })

/** The dialog, unless it waits for Messenger. */
const idle = ($: Step): BackupDialog | undefined =>
  Option.getOrUndefined(
    Option.filter($.model.backupDialog, dialog => dialog.busy === 'No'),
  )

const stateOf = (model: Model, accountId: string): BackupState =>
  model.backups[accountId] ?? 'off'

/**
 * What the page does. `loadOlder` loads the page before a chat's oldest
 * message, or the chat when it is empty (main.ts's history loading).
 */
export const backupUpdates = (steps: {
  readonly loadOlder: ($: Step, accountId: string, chatId: string) => Step
}) => ({
  GotBackupState: ($: Step, { accountId, state }: Of<'GotBackupState'>): Step =>
    $.evolve({ backups: backups => ({ ...backups, [accountId]: state }) }),
  // Opening the dialog asks Messenger nothing yet.
  ClickedRestoreEarlier: (
    $: Step,
    { chatId }: Of<'ClickedRestoreEarlier'>,
  ): Step => {
    const account = accountOfChat($.model.accounts, chatId)
    const state = stateOf($.model, account?.id ?? '')
    return account === undefined ||
      (state !== 'missing' && state !== 'unfinished')
      ? $
      : $.evolve({
          backupDialog: Option.some({
            accountId: account.id,
            chatId,
            method: 'code' as const,
            secret: empty,
            shown: false,
            busy: 'No' as const,
            check: Option.none(),
            error: '',
          }),
        })
  },
  ClosedBackupDialog: ($: Step): Step =>
    idle($) === undefined ? $ : $.evolve({ backupDialog: Option.none() }),
  ChoseBackupMethod: ($: Step, { method }: Of<'ChoseBackupMethod'>): Step => {
    const dialog = idle($)
    return dialog === undefined || dialog.method === method
      ? $
      : change($, current => ({
          ...current,
          method,
          secret: empty,
          shown: false,
          error: '',
        }))
  },
  UpdatedBackupSecret: ($: Step, { value }: Of<'UpdatedBackupSecret'>): Step =>
    idle($) === undefined
      ? $
      : change($, current => ({ ...current, secret: value })),
  ToggledBackupSecret: ($: Step): Step =>
    change($, current => ({ ...current, shown: !current.shown })),
  ClickedBackupCheck: ($: Step): Step => {
    const dialog = idle($)
    return dialog === undefined || $.model.fixturePreview
      ? $
      : change($, current => ({
          ...current,
          busy: 'Checking',
          check: Option.none(),
          error: '',
        })).run(CheckBackup.make({ accountId: dialog.accountId }))
  },
  CheckedBackup: ($: Step, { accountId, check }: Of<'CheckedBackup'>): Step =>
    change($, current =>
      current.accountId === accountId
        ? { ...current, busy: 'No', check: Option.some(check) }
        : current,
    ),
  SubmittedBackup: ($: Step): Step => {
    const { model } = $
    const dialog = idle($)
    if (dialog === undefined || model.fixturePreview) {
      return $
    }
    const unfinished = stateOf(model, dialog.accountId) === 'unfinished'
    if (!unfinished && !canSubmit(dialog)) {
      return $
    }
    // The field is emptied as it is sent, and a PIN's check is used up:
    // another PIN starts with how many attempts are left then.
    return change($, current => ({
      ...current,
      busy: 'Restoring',
      secret: empty,
      shown: false,
      check: Option.none(),
      error: '',
    })).run(
      RestoreBackup.make({
        accountId: dialog.accountId,
        method: unfinished ? 'finish' : dialog.method,
        secret: unfinished ? empty : dialog.secret,
      }),
    )
  },
  RestoredBackup: ($: Step, { accountId }: Of<'RestoredBackup'>): Step => {
    const open = Option.getOrUndefined($.model.maybeOpenChatId)
    const next = $.evolve({
      backupDialog: Option.none(),
      backups: backups => ({ ...backups, [accountId]: 'ready' as const }),
      notice: t('Earlier messages now load as you scroll up'),
      // These chats had ended where this device's messages do.
      faces: faces =>
        faces.map(face =>
          face.id.startsWith(`${accountId}:e:`) && face.older === 'Complete'
            ? { ...face, older: 'Idle' as const }
            : face,
        ),
    })
    return open?.startsWith(`${accountId}:e:`) === true
      ? steps.loadOlder(next, accountId, open)
      : next
  },
  FailedBackup: ($: Step, { accountId, error }: Of<'FailedBackup'>): Step => {
    const dialog = Option.getOrUndefined($.model.backupDialog)
    return dialog?.accountId !== accountId
      ? $
      : // It may have got as far as leaving something to finish.
        askBackupState(
          change($, current => ({ ...current, busy: 'No', error })),
          dialog.chatId,
        )
  },
})

/** Back closes the dialog, but not while it waits for Messenger. */
export const backupBack = (model: Model): Option.Option<Message> =>
  Option.map(model.backupDialog, () => Message.ClosedBackupDialog())

// What the page shows

const pinReady = (dialog: BackupDialog): boolean =>
  Option.exists(dialog.check, check => check.pin && check.refusal === null)

const canSubmit = (dialog: BackupDialog): boolean =>
  Redacted.value(dialog.secret).trim() !== '' &&
  (dialog.method === 'code' || pinReady(dialog))

const offerClass =
  'cursor-pointer rounded-tg-pill border-0 bg-tg-primary px-4 py-2 text-[14px] font-semibold text-tg-primary-text'

/**
 * The control, where an encrypted chat's messages on this device begin.
 * Nothing while the client does not offer it.
 */
export const restoreOffer = (
  model: Model,
  chatId: string,
  face: ChatFace,
  h: Html.H<Message>,
) => {
  const account = accountOfChat(model.accounts, chatId)
  const state = stateOf(model, account?.id ?? '')
  const begins =
    face.lines.length === 0
      ? face.history === 'Loaded'
      : face.older === 'Complete'
  return !begins ||
    (state !== 'missing' && state !== 'unfinished') ||
    encryptedChat(model, chatId) !== 'Dialog'
    ? null
    : h.div
        .key('restore-earlier')
        .class('flex justify-center py-3')
        .children(
          h.button
            .class(offerClass)
            .attrs({ type: 'button' })
            .on('click', Message.ClickedRestoreEarlier({ chatId }))
            .children(
              state === 'unfinished'
                ? t('Finish restoring earlier messages')
                : t('Restore earlier messages'),
            ),
        )
}

const textButton =
  'cursor-pointer rounded-tg-button border-0 bg-transparent px-3 py-2 text-[14px] font-semibold case-tg-action text-tg-primary hover:bg-tg-hover disabled:opacity-50'

const fieldClass =
  'w-full min-w-0 rounded-tg-field border-2 border-tg-border bg-transparent px-3 py-2 text-[16px] text-tg-text outline-none placeholder:text-tg-muted focus:border-tg-primary disabled:opacity-50'

const attemptsText = (check: BackupCheck): string =>
  (check.refusal === null ? undefined : told(check.refusal)) ??
  (check.attempts === 1
    ? t('1 PIN attempt is left.')
    : tCount(
        check.attempts ?? 0,
        '{count} PIN attempt is left. Sending a PIN can use one, even when it is right.',
        '{count} PIN attempts are left. Sending a PIN can use one, even when it is right.',
      ))

const methodChoice = (dialog: BackupDialog, h: Html.H<Message>) =>
  h.div
    .class('mb-3 flex gap-1 rounded-tg-well bg-tg-hover p-1')
    .attrs({ role: 'radiogroup', 'aria-label': t('Open the backup with') })
    .children(
      ...(['code', 'pin'] as const).map(method =>
        h.button
          .key(method)
          .class(
            `flex-1 cursor-pointer rounded-tg-inset border-0 px-2 py-1.5 text-[14px] font-medium disabled:opacity-50 ${dialog.method === method ? 'bg-tg-panel text-tg-primary' : 'bg-transparent text-tg-muted'}`,
          )
          .attrs({
            type: 'button',
            role: 'radio',
            'aria-checked': dialog.method === method ? 'true' : 'false',
          })
          .disabled(dialog.busy !== 'No')
          .on('click', Message.ChoseBackupMethod({ method }))
          .children(method === 'code' ? t('Recovery code') : t('PIN')),
      ),
    )

const secretField = (dialog: BackupDialog, h: Html.H<Message>) => {
  const code = dialog.method === 'code'
  return h.div.class('flex items-center gap-1').children(
    h.input
      .key(dialog.method)
      .class(fieldClass)
      .attrs({
        type: dialog.shown ? 'text' : 'password',
        placeholder: code ? t('40 letters and digits') : t('6 digits'),
        'aria-label': code ? t('Recovery code') : t('PIN'),
        autocomplete: 'off',
        autocapitalize: 'off',
        spellcheck: 'false',
        ...(code ? {} : { inputmode: 'numeric', maxlength: '6' }),
      })
      .value(Redacted.value(dialog.secret))
      .disabled(dialog.busy !== 'No')
      .on('input', ({ value }) =>
        Message.UpdatedBackupSecret({ value: Redacted.make(value) }),
      ),
    h.button
      .class(textButton)
      .attrs({
        type: 'button',
        'aria-pressed': dialog.shown ? 'true' : 'false',
      })
      .on('click', Message.ToggledBackupSecret())
      .children(dialog.shown ? t('Hide') : t('Show')),
  )
}

const openWith = (dialog: BackupDialog, h: Html.H<Message>) => {
  const check = Option.getOrUndefined(dialog.check)
  return [
    methodChoice(dialog, h),
    dialog.method === 'code'
      ? h.p
          .key('about-code')
          .class('m-0 mb-2 text-[14px] text-tg-muted')
          .children(
            t(
              'The recovery code is the one Messenger gave you to save when secure storage was set up. Using it spends no PIN attempts.',
            ),
          )
      : h.p
          .key('attempts')
          .class('m-0 mb-2 text-[14px] text-tg-muted')
          .attr('role', 'status')
          .children(
            check === undefined
              ? t(
                  'After too many wrong PINs, Messenger stops accepting the PIN for good. First check how many attempts are left; checking uses none.',
                )
              : attemptsText(check),
          ),
    dialog.method === 'code' || pinReady(dialog)
      ? secretField(dialog, h)
      : null,
  ]
}

/** The dialog: what restoring does, then the recovery code or the PIN. */
export const backupDialog = (model: Model, h: Html.H<Message>) => {
  const dialog = Option.getOrUndefined(model.backupDialog)
  if (dialog === undefined) {
    return null
  }
  const unfinished = stateOf(model, dialog.accountId) === 'unfinished'
  const busy = dialog.busy !== 'No'
  const checks =
    !unfinished && dialog.method === 'pin' && Option.isNone(dialog.check)
  return h.div
    .class(
      'fixed inset-0 z-100 flex items-center justify-center bg-black/45 p-4',
    )
    .children(
      h.form
        .class(
          'animate-menu-in flex max-h-[calc(100dvh-2rem)] w-full max-w-[24rem] flex-col overflow-y-auto rounded-tg-panel bg-tg-panel p-4 text-tg-text shadow-tg-panel',
        )
        .attrs({
          role: 'dialog',
          'aria-modal': 'true',
          'aria-label': t('Restore earlier messages'),
          novalidate: '',
          autocomplete: 'off',
        })
        // Enter does what the button does.
        .on(
          'submit',
          checks ? Message.ClickedBackupCheck() : Message.SubmittedBackup(),
        )
        .children(
          h.h2
            .class('m-0 mb-2 text-[18px] font-semibold')
            .children(t('Restore earlier messages')),
          h.p
            .class('m-0 mb-3 text-[15px]')
            .children(
              unfinished
                ? t(
                    'Adding this app to your backup was begun, but Messenger’s answer did not arrive. Finishing sends the same request once more; the PIN or code is not needed again.',
                  )
                : t(
                    'Messenger keeps an encrypted backup of your end-to-end encrypted chats. Restoring adds this app to that backup as one more device and changes nothing else in it. Facebook may log this account out here because of it.',
                  ),
            ),
          ...(unfinished ? [] : openWith(dialog, h)),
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
              .disabled(busy)
              .on('click', Message.ClosedBackupDialog())
              .children(t('Cancel')),
            h.button
              .class(textButton)
              .attrs({ type: 'submit' })
              .disabled(busy || (!checks && !unfinished && !canSubmit(dialog)))
              .children(
                dialog.busy === 'Checking'
                  ? t('Checking…')
                  : dialog.busy === 'Restoring'
                    ? t('Restoring…')
                    : checks
                      ? t('Check attempts')
                      : unfinished
                        ? t('Finish')
                        : t('Restore'),
              ),
          ),
        ),
    )
}
