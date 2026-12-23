/**
 * An account's second password, its recovery address and the login's
 * e-mail (`accountPassword`), and its passkeys (`passkeys`).
 *
 * A mistake here can lock the account, so each change says what it does
 * and is asked twice, and a new password is written twice.
 */
import * as Option from 'effect/Option'
import type { Html } from 'effect/ui/html'

import type { AccountPanel, PasswordState } from './accountPanelSchema'
import { dayOf } from './dates'
import { Message } from './message'
import {
  dangerButton,
  panelButton,
  panelField,
  panelHeading,
  panelHint,
  panelLoading,
} from './panelParts'

type H = Html.H<Message>

const ask = (
  command: string,
  args: Readonly<Record<string, unknown>>,
  questions: ReadonlyArray<string>,
  act: string,
): Message => Message.AskedAccountCall({ command, args, questions, act })

const written = (panel: AccountPanel, field: string): string =>
  panel.fields[field] ?? ''

const field = (
  panel: AccountPanel,
  name: string,
  label: string,
  h: H,
  type: 'text' | 'password' | 'email' = 'text',
) =>
  panelField(
    {
      label,
      value: written(panel, name),
      type,
      disabled: panel.busy,
      autocomplete:
        type !== 'password'
          ? 'off'
          : name === 'current'
            ? 'current-password'
            : 'new-password',
    },
    value => Message.UpdatedAccountField({ field: name, value }),
    h,
  )

const opens = (label: string, part: string, panel: AccountPanel, h: H) =>
  panelButton(label, Message.OpenedAccountPart({ part }), panel.busy, h)

const form = (
  key: string,
  panel: AccountPanel,
  h: H,
  hint: string,
  fields: ReadonlyArray<ReturnType<typeof panelField> | null>,
  act: ReturnType<typeof panelButton>,
) =>
  h.div
    .key(key)
    .class('flex flex-col gap-3')
    .children(
      panelHint(hint, h),
      ...fields,
      h.div
        .class('flex justify-end gap-1')
        .children(opens('Cancel', '', panel, h), act),
    )

const isEmail = (value: string): boolean => /^\S+@\S+\.\S+$/.test(value.trim())

const LOSS =
  'If you forget it and have no recovery address, the account can be lost for good. Have you written it down?'

/** The fields of a new password, and what it makes of them. */
const fresh = (panel: AccountPanel, h: H) => {
  const next = written(panel, 'new')
  const same = next !== '' && next === written(panel, 'again')
  return {
    fields: [
      field(panel, 'new', 'New password', h, 'password'),
      field(panel, 'again', 'The same again', h, 'password'),
      field(panel, 'hint', 'Hint, seen by whoever logs in', h),
    ],
    ready: same && written(panel, 'hint') !== next,
    change: { new: next, hint: written(panel, 'hint').trim() },
  }
}

const partPage = (
  state: PasswordState,
  panel: AccountPanel,
  h: H,
): ReturnType<typeof form> | null => {
  const current = written(panel, 'current')
  switch (panel.part) {
    case 'set': {
      const { fields, ready, change } = fresh(panel, h)
      const email = written(panel, 'email').trim()
      return form(
        'set',
        panel,
        h,
        'It is asked after the login code on every new device. The recovery address gets a code if you forget it.',
        [...fields, field(panel, 'email', 'Recovery e-mail', h, 'email')],
        panelButton(
          'Set password',
          ask(
            'set_password',
            { change: { ...change, email } },
            [
              email === ''
                ? 'Set the password without a recovery address? Nobody can bring it back then.'
                : 'Set this password? Every new login will ask for it.',
              LOSS,
            ],
            'Set password',
          ),
          panel.busy || !ready || (email !== '' && !isEmail(email)),
          h,
        ),
      )
    }
    case 'change': {
      const { fields, ready, change } = fresh(panel, h)
      return form(
        'change',
        panel,
        h,
        'The old password stops working at once.',
        [field(panel, 'current', 'Password now', h, 'password'), ...fields],
        panelButton(
          'Change password',
          ask(
            'set_password',
            { change: { ...change, current } },
            [
              'Change the password? Every new login will ask for the new one.',
              LOSS,
            ],
            'Change password',
          ),
          panel.busy || !ready || current === '',
          h,
        ),
      )
    }
    case 'off':
      return form(
        'off',
        panel,
        h,
        'Without it, whoever can read your login code gets into the account.',
        [field(panel, 'current', 'Password now', h, 'password')],
        dangerButton(
          'Turn off',
          ask(
            'set_password',
            { change: { current, new: '' } },
            [
              'Turn the password off?',
              'The login code alone will open the account. Turn it off?',
            ],
            'Turn off',
          ),
          panel.busy || current === '',
          h,
        ),
      )
    case 'recoveryEmail': {
      const email = written(panel, 'email').trim()
      return form(
        'recoveryEmail',
        panel,
        h,
        'A code goes to the new address. Until it is confirmed, the old one stays.',
        [
          field(panel, 'current', 'Password now', h, 'password'),
          field(panel, 'email', 'Recovery e-mail', h, 'email'),
        ],
        panelButton(
          'Send the code',
          ask(
            'set_recovery_email',
            { password: current, email },
            [
              `Use ${email} to recover the password?`,
              `Whoever reads ${email} can replace the password. Is the address right, and yours?`,
            ],
            'Send the code',
          ),
          panel.busy || current === '' || !isEmail(email),
          h,
        ),
      )
    }
    case 'recover': {
      const { fields, ready, change } = fresh(panel, h)
      const code = written(panel, 'code').trim()
      const to = Option.match(panel.code, {
        onNone: () => 'the recovery address',
        onSome: sent => sent.to,
      })
      return form(
        'recover',
        panel,
        h,
        `A code went to ${to}. With it you can set a new password.`,
        [field(panel, 'code', 'Code', h), ...fields],
        panelButton(
          'Set the new password',
          ask(
            'recover_password',
            { code, change },
            ['Replace the forgotten password with this one?', LOSS],
            'Set the new password',
          ),
          panel.busy || !ready || code === '',
          h,
        ),
      )
    }
    case 'loginEmail': {
      const email = written(panel, 'email').trim()
      return form(
        'loginEmail',
        panel,
        h,
        'Login codes go to this address. The old one works until the new one is confirmed.',
        [field(panel, 'email', 'New login e-mail', h, 'email')],
        panelButton(
          'Send the code',
          ask(
            'set_login_email',
            { email },
            [
              `Change the login e-mail to ${email}?`,
              `Without ${email} you may not be able to log in again. Is the address right, and yours?`,
            ],
            'Send the code',
          ),
          panel.busy || !isEmail(email),
          h,
        ),
      )
    }
    case 'confirmLogin': {
      const code = written(panel, 'code').trim()
      const to = Option.match(panel.code, {
        onNone: () => 'the new address',
        onSome: sent => sent.to,
      })
      return form(
        'confirmLogin',
        panel,
        h,
        `A code went to ${to}. The login e-mail changes once you enter it.`,
        [field(panel, 'code', 'Code', h)],
        panelButton(
          'Confirm',
          ask('confirm_login_email', { code }, [], ''),
          panel.busy || code === '',
          h,
        ),
      )
    }
    case 'confirmRecovery': {
      const code = written(panel, 'code').trim()
      return form(
        'confirmRecovery',
        panel,
        h,
        `Enter the code sent to ${state.unconfirmed?.to ?? 'the address'}.`,
        [field(panel, 'code', 'Code', h)],
        panelButton(
          'Confirm',
          ask('confirm_recovery_email', { code }, [], ''),
          panel.busy || code === '',
          h,
        ),
      )
    }
    default:
      return null
  }
}

export const passwordPage = (panel: AccountPanel, h: H) => {
  const state = Option.getOrUndefined(panel.password)
  if (state === undefined) {
    return panel.busy ? panelLoading(h) : null
  }
  const part = partPage(state, panel, h)
  if (part !== null) {
    return part
  }
  return h.div
    .key('password')
    .class('flex flex-col items-start gap-2')
    .children(
      h.p
        .class('tg-password-state m-0 text-[15px]')
        .children(
          state.on
            ? `The password is on.${state.hint === undefined || state.hint === '' ? '' : ` Hint: ${state.hint}`}`
            : 'There is no password: the login code alone opens the account.',
        ),
      state.on
        ? h.div
            .key('on')
            .class('flex flex-wrap gap-1')
            .children(
              opens('Change password', 'change', panel, h),
              opens(
                state.recovery
                  ? 'Change recovery e-mail'
                  : 'Add recovery e-mail',
                'recoveryEmail',
                panel,
                h,
              ),
              state.recovery
                ? panelButton(
                    'Forgot password?',
                    ask(
                      'forgot_password',
                      {},
                      ['Send a code to the recovery address?'],
                      'Send the code',
                    ),
                    panel.busy,
                    h,
                  )
                : null,
              opens('Turn off', 'off', panel, h),
            )
        : opens('Set a password', 'set', panel, h),
      state.on && !state.recovery && state.unconfirmed === undefined
        ? h.p
            .class('m-0 text-[13px] text-tg-danger')
            .children(
              'It has no recovery address: if you forget it, nobody can bring it back.',
            )
        : null,
      state.unconfirmed === undefined
        ? null
        : h.div
            .key('unconfirmed')
            .class('flex flex-wrap items-center gap-1')
            .children(
              panelHint(
                `The recovery address ${state.unconfirmed.to} waits for its code.`,
                h,
              ),
              opens('Enter the code', 'confirmRecovery', panel, h),
              panelButton(
                'Drop the address',
                ask('confirm_recovery_email', { code: null }, [], ''),
                panel.busy,
                h,
              ),
            ),
      state.canSetLoginEmail
        ? h.div
            .key('login')
            .class('flex flex-col items-start gap-1')
            .children(
              panelHeading('Login e-mail', h),
              h.p
                .class('m-0 text-[15px]')
                .children(
                  state.loginEmail === undefined || state.loginEmail === ''
                    ? 'None'
                    : state.loginEmail,
                ),
              opens('Change login e-mail', 'loginEmail', panel, h),
            )
        : null,
    )
}

export const passkeysPage = (panel: AccountPanel, h: H) => {
  const passkeys = Option.getOrUndefined(panel.passkeys)
  if (passkeys === undefined) {
    return panel.busy ? panelLoading(h) : null
  }
  return h.div
    .key('passkeys')
    .class('flex flex-col gap-2')
    .children(
      panelHint(
        passkeys.length === 0
          ? 'This account has no passkeys. They are added in the network’s own app.'
          : 'Each opens the account without a code. New ones are added in the network’s own app.',
        h,
      ),
      h.ul
        .class('m-0 list-none p-0')
        .attrs({ 'aria-label': 'Passkeys' })
        .children(
          passkeys.map(passkey =>
            h.li
              .key(passkey.id)
              .class('flex items-center gap-2')
              .children(
                h.div
                  .class('min-w-0 flex-1')
                  .children(
                    h.div
                      .class('truncate text-[15px] font-medium')
                      .children(passkey.name),
                    panelHint(
                      [
                        passkey.added > 0
                          ? `Added ${dayOf(passkey.added)}`
                          : '',
                        passkey.used > 0
                          ? `last used ${dayOf(passkey.used)}`
                          : 'never used',
                      ]
                        .filter(Boolean)
                        .join(', '),
                      h,
                    ),
                  ),
                dangerButton(
                  'Remove',
                  ask(
                    'remove_passkey',
                    { passkey: passkey.id },
                    [
                      `Remove the passkey ${passkey.name}?`,
                      'It will not open the account any more, and cannot be put back from here. Remove it?',
                    ],
                    'Remove',
                  ),
                  panel.busy,
                  h,
                  `Remove the passkey ${passkey.name}`,
                ),
              ),
          ),
        ),
    )
}
