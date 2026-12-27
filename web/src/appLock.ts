/**
 * The app lock: a PIN, or on the phone a fingerprint, to see the app. It
 * covers the whole window on start, by hand, and once the app was left or
 * not touched for the chosen time. For every network: nothing here is a
 * network's.
 *
 * What it is and is not: it keeps out someone who picks up the device. The
 * files on the disk are not encrypted by it, and the page says so. A
 * forgotten PIN is opened with the recovery code written down when the lock
 * was made; nothing is deleted by it, and there is no button that would.
 *
 * Only hashes are kept (pinHash.ts), in this device's storage. A kept lock
 * that cannot be read keeps the app shut.
 */
import * as Effect from 'effect/Effect'
import * as Option from 'effect/Option'
import * as Queue from 'effect/Queue'
import * as Redacted from 'effect/Redacted'
import * as Schema from 'effect/Schema'
import * as Stream from 'effect/Stream'
import { Command, type Component, Subscription } from 'effect/ui'
import { type Html, HtmlSubscription } from 'effect/ui/html'

import { type AppLock, StoredLock } from './appLockSchema'
import { tellLockState } from './lockTold'
import type { Model } from './main'
import { Message } from './message'
import {
  dangerButton,
  panelButton,
  panelField,
  panelHeading,
  panelHint,
  panelNote,
  panelSelect,
} from './panelParts'
import { hashOf, newCode, newHashes, plainCode, waitAfter } from './pinHash'
import { english, t } from './words'

type H = Html.H<Message>
type Step = Component.Step<Model, Message, never>
type Of<T extends Message['_tag']> = Extract<Message, { readonly _tag: T }>

const KEY = 'crm-chat.lock'
const FINGERPRINT_EVENT = 'crm:fingerprint'
const none = Redacted.make('')

const open: AppLock = {
  stored: Option.none(),
  locked: false,
  broken: false,
  canFingerprint: false,
  entry: none,
  recovering: false,
  busy: false,
  note: '',
  form: 'None',
  pin: none,
  again: none,
  code: Option.none(),
}

/** No lock: what the page starts from before it has looked. */
export const noLock = open

// The shell (Android, Fingerprint.kt).

const asks = (name: string, ...args: ReadonlyArray<unknown>): unknown => {
  const bridge: unknown = Reflect.get(globalThis, 'CrmAndroid')
  const call: unknown =
    typeof bridge === 'object' && bridge !== null
      ? Reflect.get(bridge, name)
      : undefined
  return typeof call === 'function'
    ? Reflect.apply(call, bridge, args)
    : undefined
}

const decodeLock = Schema.decodeUnknownOption(Schema.fromJsonString(StoredLock))

/** The lock as this device has it: shut, when there is one. */
export const restoredLock = (): AppLock => {
  const canFingerprint = asks('fingerprintReady') === true
  const kept = (() => {
    try {
      return localStorage.getItem(KEY)
    } catch {
      // Storage is blocked: no lock could have been made either.
      return null
    }
  })()
  if (kept === null) {
    return { ...open, canFingerprint }
  }
  const stored = decodeLock(kept)
  return {
    ...open,
    canFingerprint,
    stored,
    locked: true,
    broken: Option.isNone(stored),
  }
}

export const StoreLock = Command.make(
  'StoreLock',
  { args: { stored: Schema.Option(StoredLock) } },
  ({ stored }) =>
    Effect.sync(() => {
      try {
        if (Option.isSome(stored)) {
          localStorage.setItem(KEY, JSON.stringify(stored.value))
        } else {
          localStorage.removeItem(KEY)
        }
      } catch {
        // It still holds for this page.
      }
      // Android's list of recent apps shows no picture of a locked app.
      asks('coverRecents', Option.isSome(stored))
      return Message.CompletedQuietly()
    }),
)

const MakeLock = Command.make(
  'MakeLock',
  { args: { pin: Schema.Redacted(Schema.String) } },
  ({ pin }) =>
    Effect.promise(async () => {
      const code = newCode()
      const hashes = await newHashes(Redacted.value(pin), code)
      return Message.MadeLock({
        stored: {
          ...hashes,
          idle: 5,
          fingerprint: false,
          wrong: 0,
          waitUntil: 0,
        },
        code: Redacted.make(code),
      })
    }),
)

/** Whether what was written is the PIN, or the recovery code. */
export const TryLock = Command.make(
  'TryLock',
  {
    args: {
      written: Schema.Redacted(Schema.String),
      recovery: Schema.Boolean,
      stored: StoredLock,
    },
  },
  ({ written, recovery, stored }) =>
    Effect.promise(async () => {
      const at = Date.now()
      if (at < stored.waitUntil) {
        return Message.AnsweredLock({ right: false, at, waits: true })
      }
      const text = Redacted.value(written)
      const hash = await hashOf(
        recovery ? plainCode(text) : text,
        stored.salt,
        stored.rounds,
      )
      return Message.AnsweredLock({
        right: hash === (recovery ? stored.recovery : stored.hash),
        at,
        waits: false,
      })
    }),
)

/** A video in a window of its own would show past the lock. */
const LeaveSmallWindow = Command.make('LeaveSmallWindow', {}, () =>
  Effect.promise(async () => {
    try {
      if (document.pictureInPictureElement) {
        await document.exitPictureInPicture()
      }
    } catch {
      // It was closed meanwhile.
    }
    return Message.CompletedQuietly()
  }),
)

const AskFingerprint = Command.make('AskFingerprint', {}, () =>
  Effect.sync(() => {
    asks('askFingerprint')
    return Message.CompletedQuietly()
  }),
)

// The handlers.

const withLock = ($: Step, change: Partial<AppLock>): Step =>
  $.evolve({ appLock: { ...$.model.appLock, ...change } })

const store = ($: Step, stored: Option.Option<StoredLock>): Step =>
  withLock($, { stored }).run(StoreLock.make({ stored }))

const isPin = (pin: string): boolean => /^\d{4,12}$/u.test(pin)

const minutes = (ms: number): string => {
  const seconds = Math.ceil(ms / 1000)
  return seconds < 60
    ? t('{count} s', { count: seconds })
    : t('{count} min', { count: Math.ceil(seconds / 60) })
}

const tries = ($: Step, written: AppLock['entry'], recovery: boolean): Step => {
  const { stored, busy } = $.model.appLock
  return Option.isNone(stored) || busy || Redacted.value(written) === ''
    ? $
    : withLock($, { busy: true, note: '' }).run(
        TryLock.make({ written, recovery, stored: stored.value }),
      )
}

/** Shut, and the fingerprint asked for where the person chose it. */
const shut = ($: Step): Step => {
  const { stored, canFingerprint } = $.model.appLock
  const next = withLock($, {
    locked: true,
    entry: none,
    recovering: false,
    busy: false,
    note: '',
    form: 'None',
    pin: none,
    again: none,
    code: Option.none(),
  }).run(LeaveSmallWindow.make())
  return canFingerprint &&
    Option.exists(stored, ({ fingerprint }) => fingerprint)
    ? next.run(AskFingerprint.make())
    : next
}

/** On start: the shell is told of the lock, the fingerprint asked for. */
export const lockStarts = ({ stored, canFingerprint }: AppLock) =>
  Option.match(stored, {
    onNone: () => [],
    onSome: ({ fingerprint }) => [
      StoreLock.make({ stored }),
      ...(canFingerprint && fingerprint ? [AskFingerprint.make()] : []),
    ],
  })

export const appLockUpdates = {
  OpenedLockForm: ($: Step, { form }: Of<'OpenedLockForm'>): Step =>
    withLock($, { form, pin: none, again: none, note: '' }),
  UpdatedLockField: ($: Step, { field, value }: Of<'UpdatedLockField'>): Step =>
    withLock($, { [field]: value, note: '' }),
  SavedLock: ($: Step): Step => {
    const { form, pin, again, busy } = $.model.appLock
    if (busy) {
      return $
    }
    if (form === 'Remove') {
      return tries($, pin, false)
    }
    return !isPin(Redacted.value(pin))
      ? withLock($, { note: t('A PIN is 4 to 12 digits.') })
      : Redacted.value(pin) !== Redacted.value(again)
        ? withLock($, { note: t('The two are not the same.') })
        : withLock($, { busy: true, note: '' }).run(MakeLock.make({ pin }))
  },
  // Not kept before the code was written down: closing the page now leaves
  // the app without a lock, not locked with a code nobody has.
  MadeLock: ($: Step, { stored, code }: Of<'MadeLock'>): Step =>
    withLock($, {
      busy: false,
      form: 'None',
      pin: none,
      again: none,
      stored: Option.some(stored),
      code: Option.some(code),
    }),
  WroteDownCode: ($: Step): Step =>
    store(withLock($, { code: Option.none() }), $.model.appLock.stored),
  RemovedLock: ($: Step): Step =>
    store(
      withLock($, { form: 'None', pin: none, locked: false }),
      Option.none(),
    ),
  ChoseLockIdle: ($: Step, { idle }: Of<'ChoseLockIdle'>): Step =>
    store(
      $,
      Option.map($.model.appLock.stored, stored => ({ ...stored, idle })),
    ),
  ToggledFingerprint: ($: Step): Step =>
    store(
      $,
      Option.map($.model.appLock.stored, stored => ({
        ...stored,
        fingerprint: !stored.fingerprint,
      })),
    ),
  ToggledLockWords: ($: Step): Step =>
    store(
      $,
      Option.map($.model.appLock.stored, stored => ({
        ...stored,
        showWords: stored.showWords !== true,
      })),
    ),
  LockedApp: ($: Step): Step => {
    const { stored, locked, code } = $.model.appLock
    return Option.isNone(stored) || locked || Option.isSome(code) ? $ : shut($)
  },
  TriedLock: ($: Step): Step =>
    tries($, $.model.appLock.entry, $.model.appLock.recovering),
  AnsweredLock: ($: Step, { right, at, waits }: Of<'AnsweredLock'>): Step => {
    const { stored, locked, recovering, busy } = $.model.appLock
    // A fingerprint may have opened it meanwhile.
    if (Option.isNone(stored) || !busy) {
      return $
    }
    const idle = { busy: false, entry: none, pin: none }
    if (right) {
      const known = withLock($, { ...idle, note: '' })
      // The code opens the app and takes the lock away: its PIN is not
      // known, so a new one is to be made.
      return !locked || recovering
        ? appLockUpdates.RemovedLock(known)
        : store(
            withLock(known, { locked: false }),
            Option.some({ ...stored.value, wrong: 0, waitUntil: 0 }),
          )
    }
    if (waits) {
      return withLock($, {
        ...idle,
        note: t('Too many wrong tries. Wait {time}.', {
          time: minutes(stored.value.waitUntil - at),
        }),
      })
    }
    const wrong = stored.value.wrong + 1
    const wait = waitAfter(wrong)
    const what =
      locked && recovering
        ? t('That is not the code.')
        : t('That is not the PIN.')
    return store(
      withLock($, {
        ...idle,
        note:
          wait === 0
            ? what
            : `${what} ${t('Wait {time} before the next try.', { time: minutes(wait) })}`,
      }),
      Option.some({
        ...stored.value,
        wrong,
        waitUntil: wait === 0 ? 0 : at + wait,
      }),
    )
  },
  ToggledRecovery: ($: Step): Step =>
    withLock($, {
      recovering: !$.model.appLock.recovering,
      entry: none,
      note: '',
    }),
  AskedFingerprint: ($: Step): Step => $.run(AskFingerprint.make()),
  AnsweredFingerprint: (
    $: Step,
    { passed }: Of<'AnsweredFingerprint'>,
  ): Step => {
    const { stored, locked } = $.model.appLock
    return passed && locked && Option.exists(stored, lock => lock.fingerprint)
      ? store(
          withLock($, { locked: false, busy: false, entry: none, note: '' }),
          Option.map(stored, lock => ({ ...lock, wrong: 0, waitUntil: 0 })),
        )
      : $
  },
}

/**
 * The app was left, or is back after `away` ms, by the page or by the shell:
 * Android's page, and the desktop's in the tray, stay "visible" to
 * themselves. Shuts it where that is long enough.
 */
export const lockOnVisibility = (
  $: Step,
  visible: boolean,
  away: number,
): Step =>
  Option.exists(
    $.model.appLock.stored,
    ({ idle }) =>
      (idle === 0 && !visible) ||
      (idle > 0 && visible && away >= idle * 60_000),
  )
    ? appLockUpdates.LockedApp($)
    : $

// When it shuts by itself.

const TOUCHES = ['pointerdown', 'pointermove', 'keydown', 'wheel'] as const

/**
 * Shuts the app after `idle` minutes without a touch, or as soon as it is
 * left (0). A sleeping device runs no timers, so coming back looks at the
 * clock first, before anything is drawn.
 */
const idleSubscription = (idle: number) =>
  Subscription.make('app-lock-idle', String(idle), () =>
    Stream.callback<Message>(queue =>
      Effect.acquireRelease(
        Effect.sync(() => {
          let last = Date.now()
          const lock = () => Queue.offerUnsafe(queue, Message.LockedApp())
          const look = () => {
            if (idle > 0 && Date.now() - last >= idle * 60_000) {
              lock()
            }
          }
          const touched = () => {
            look()
            last = Date.now()
          }
          const seen = () => {
            if (idle === 0 && document.hidden) {
              lock()
            }
            look()
          }
          for (const name of TOUCHES) {
            document.addEventListener(name, touched, {
              capture: true,
              passive: true,
            })
          }
          document.addEventListener('visibilitychange', seen)
          const timer = setInterval(look, 5000)
          return () => {
            clearInterval(timer)
            document.removeEventListener('visibilitychange', seen)
            for (const name of TOUCHES) {
              document.removeEventListener(name, touched, { capture: true })
            }
          }
        }),
        stop => Effect.sync(stop),
      ),
    ),
  )

/** What notifications may say now; a lock being made is none yet. */
export const lockStateOf = ({ stored, locked, broken, code }: AppLock) => ({
  hides:
    broken ||
    (Option.isNone(code) &&
      Option.exists(stored, ({ showWords }) => showWords !== true)),
  locked,
  idle: Option.match(stored, { onNone: () => -1, onSome: ({ idle }) => idle }),
})

export const appLockSubscriptions = (model: Model) => {
  const { stored, locked, canFingerprint } = model.appLock
  const state = lockStateOf(model.appLock)
  return [
    ...(model.fixturePreview
      ? []
      : [
          Subscription.make('app-lock-told', JSON.stringify(state), () =>
            Stream.fromEffect(
              Effect.promise(() =>
                tellLockState(state).catch((error: unknown) => {
                  console.error('notifications: lock not told', error)
                }),
              ).pipe(Effect.as(Message.CompletedQuietly())),
            ),
          ),
        ]),
    ...(Option.isSome(stored) && !locked && stored.value.idle >= 0
      ? [idleSubscription(stored.value.idle)]
      : []),
    ...(canFingerprint
      ? [
          HtmlSubscription.onCustomEvent(FINGERPRINT_EVENT, ({ detail }) =>
            Message.AnsweredFingerprint({ passed: detail === true }),
          ),
        ]
      : []),
  ]
}

// The views.

/** The screen over everything while the app is shut. */
export const lockScreen = (model: Model, h: H) => {
  const lock = model.appLock
  const { recovering } = lock
  const fingerprint =
    lock.canFingerprint && Option.exists(lock.stored, kept => kept.fingerprint)
  return h.div
    .key('app-lock')
    .class(
      'tg-lock fixed inset-0 z-200 flex flex-col items-center justify-center gap-4 bg-tg-panel p-6 text-tg-text',
    )
    .attrs({
      role: 'dialog',
      'aria-modal': 'true',
      'aria-label': t('App locked'),
    })
    .children(
      h.h1.class('m-0 text-[22px] font-semibold').children(t('Locked')),
      lock.broken
        ? h.p
            .class('m-0 max-w-[24rem] text-center text-[15px]')
            .attr('role', 'alert')
            .children(
              t(
                'The saved lock cannot be read, so the app stays shut. Nothing was deleted. The only way in is to delete the app’s data on this device yourself: that logs it out, and what is only here, such as kept deleted messages, is lost.',
              ),
            )
        : h.div
            .key(recovering ? 'recovery' : 'pin')
            .class('flex w-full max-w-[20rem] flex-col gap-3')
            .children(
              h.label
                .class('flex flex-col gap-1 text-[13px] text-tg-muted')
                .children(
                  recovering ? t('Recovery code') : t('PIN'),
                  h.input
                    .class(
                      'block w-full rounded-tg-field border-2 border-tg-border bg-transparent px-3 py-2 text-center text-[20px] text-tg-text outline-none focus:border-tg-primary',
                    )
                    .attrs({
                      type: recovering ? 'text' : 'password',
                      inputmode: recovering ? 'text' : 'numeric',
                      autocomplete: 'off',
                      autocapitalize: 'characters',
                      spellcheck: 'false',
                      autofocus: '',
                    })
                    .disabled(lock.busy)
                    .value(Redacted.value(lock.entry))
                    .on('input', ({ value }) =>
                      Message.UpdatedLockField({
                        field: 'entry',
                        value: Redacted.make(value),
                      }),
                    )
                    .on('keydown', ({ key }) =>
                      key === 'Enter' ? Message.TriedLock() : undefined,
                    ),
                ),
              panelNote(lock.note, h),
              panelButton(t('Unlock'), Message.TriedLock(), lock.busy, h),
              fingerprint
                ? panelButton(
                    t('Use fingerprint'),
                    Message.AskedFingerprint(),
                    lock.busy,
                    h,
                  )
                : null,
              panelButton(
                recovering ? t('Use the PIN') : t('Forgot the PIN?'),
                Message.ToggledRecovery(),
                lock.busy,
                h,
              ),
              recovering
                ? panelHint(
                    t(
                      'The code was shown when the lock was made. It opens the app and takes the lock away; nothing is deleted. Without the PIN and the code the only way left is to delete the app’s data on this device yourself: that logs it out, and what is only here, such as kept deleted messages, is lost.',
                    ),
                    h,
                  )
                : null,
            ),
    )
}

const idles: ReadonlyArray<readonly [string, string]> = [
  ['0', english('As soon as I leave the app')],
  ['1', english('After 1 minute')],
  ['5', english('After 5 minutes')],
  ['60', english('After 1 hour')],
  ['-1', english('Only at the start and by hand')],
]

const secretField = (
  label: string,
  field: 'pin' | 'again',
  lock: AppLock,
  h: H,
) =>
  panelField(
    {
      label,
      value: Redacted.value(lock[field]),
      type: 'password',
      disabled: lock.busy,
      numeric: true,
    },
    value => Message.UpdatedLockField({ field, value: Redacted.make(value) }),
    h,
  )

/** Settings' part for it. */
export const appLockSettings = (model: Model, h: H) => {
  const lock = model.appLock
  const stored = Option.getOrUndefined(lock.stored)
  const code = Option.getOrUndefined(lock.code)
  return h.section
    .key('app-lock')
    .class('flex flex-col gap-2 px-3 py-2')
    .attrs({ 'aria-label': t('App lock') })
    .children(
      panelHeading(t('App lock'), h),
      code !== undefined
        ? h.div
            .key('code')
            .class('flex flex-col gap-2')
            .children(
              h.p
                .class('m-0 text-[15px]')
                .children(
                  t(
                    'Write this recovery code down and keep it away from this device. It is the only way in when you forget the PIN, and it is not shown again.',
                  ),
                ),
              h.p
                .class(
                  'tg-lock-code m-0 text-center font-mono text-[17px] select-text',
                )
                .attrs({ 'aria-label': t('Recovery code') })
                .children(Redacted.value(code)),
              panelButton(
                t('I wrote it down, turn the lock on'),
                Message.WroteDownCode(),
                false,
                h,
              ),
              panelButton(t('Cancel'), Message.RemovedLock(), false, h),
            )
        : lock.form !== 'None'
          ? h.div
              .key(lock.form)
              .class('flex flex-col gap-2')
              .children(
                secretField(
                  lock.form === 'New' ? t('New PIN') : t('PIN'),
                  'pin',
                  lock,
                  h,
                ),
                lock.form === 'New'
                  ? secretField(t('New PIN again'), 'again', lock, h)
                  : null,
                panelNote(lock.note, h),
                h.div
                  .class('flex justify-end gap-1')
                  .children(
                    panelButton(
                      t('Cancel'),
                      Message.OpenedLockForm({ form: 'None' }),
                      lock.busy,
                      h,
                    ),
                    panelButton(
                      lock.form === 'New' ? t('Save PIN') : t('Turn off'),
                      Message.SavedLock(),
                      lock.busy,
                      h,
                    ),
                  ),
              )
          : stored === undefined
            ? h.div
                .key('off')
                .class('flex flex-col items-start gap-1')
                .children(
                  panelHint(
                    t(
                      'A PIN keeps out someone who picks up this device. It does not encrypt the files on it, and while it is locked, notifications say only that there is a new message.',
                    ),
                    h,
                  ),
                  panelButton(
                    t('Set a PIN'),
                    Message.OpenedLockForm({ form: 'New' }),
                    false,
                    h,
                  ),
                )
            : h.div
                .key('on')
                .class('flex flex-col gap-2')
                .children(
                  panelSelect(
                    {
                      label: t('Lock##when'),
                      value: String(stored.idle),
                      options: idles.map(
                        ([id, name]) => [id, t(name)] as const,
                      ),
                    },
                    value => Message.ChoseLockIdle({ idle: Number(value) }),
                    h,
                  ),
                  lock.canFingerprint
                    ? h.label
                        .class(
                          'flex cursor-pointer items-center gap-3 text-[15px]',
                        )
                        .children(
                          h.input
                            .class(
                              'size-[1.1rem] shrink-0 accent-[var(--tg-primary)]',
                            )
                            .attrs({ type: 'checkbox' })
                            .prop('checked', stored.fingerprint)
                            .on('change', Message.ToggledFingerprint()),
                          t('Open with fingerprint'),
                        )
                    : null,
                  h.label
                    .class('flex cursor-pointer items-center gap-3 text-[15px]')
                    .children(
                      h.input
                        .class(
                          'size-[1.1rem] shrink-0 accent-[var(--tg-primary)]',
                        )
                        .attrs({ type: 'checkbox' })
                        .prop('checked', stored.showWords === true)
                        .on('change', Message.ToggledLockWords()),
                      t('Show names and text in notifications while locked'),
                    ),
                  h.div
                    .class('flex flex-wrap gap-1')
                    .children(
                      panelButton(t('Lock now'), Message.LockedApp(), false, h),
                      dangerButton(
                        t('Turn the lock off'),
                        Message.OpenedLockForm({ form: 'Remove' }),
                        false,
                        h,
                      ),
                    ),
                ),
    )
}
