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
  panelActions,
  panelButton,
  panelField,
  panelLoading,
} from './panelParts'
import {
  TYPE,
  actionRow,
  emptyRow,
  settingsBody,
  settingsGroup,
  settingsPage,
  thingRow,
} from './settingsParts'
import { english, t } from './words'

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
  actionRow(
    {
      label,
      message: Message.OpenedAccountPart({ part }),
      disabled: panel.busy,
      danger: part === 'off',
    },
    h,
  )

const partNames: Readonly<Record<string, string>> = {
  set: english('Set a password'),
  change: english('Change password'),
  off: english('Turn off the password'),
  recoveryEmail: english('Recovery e-mail'),
  recover: english('Forgot password?'),
  loginEmail: english('Login e-mail'),
  confirmLogin: english('Login e-mail'),
  confirmRecovery: english('Recovery e-mail'),
}

/** The name of the open form, for the page's head. */
export const passwordPart = (panel: AccountPanel): string | undefined => {
  const name = panel.page === 'Password' ? partNames[panel.part] : undefined
  return name === undefined ? undefined : t(name)
}

const form = (
  key: string,
  panel: AccountPanel,
  h: H,
  hint: string,
  fields: ReadonlyArray<ReturnType<typeof panelField> | null>,
  act: ReturnType<typeof panelButton>,
) =>
  settingsPage(
    key,
    settingsGroup(
      { hint },
      settingsBody(
        'form',
        [
          ...fields,
          panelActions(
            [
              panelButton(
                t('Cancel'),
                Message.OpenedAccountPart({ part: '' }),
                panel.busy,
                h,
              ),
              act,
            ],
            h,
          ),
        ],
        h,
      ),
      h,
    ),
    h,
  )

const isEmail = (value: string): boolean => /^\S+@\S+\.\S+$/.test(value.trim())

const LOSS = english(
  'If you forget it and have no recovery address, the account can be lost for good. Have you written it down?',
)

/** The fields of a new password, and what it makes of them. */
const fresh = (panel: AccountPanel, h: H) => {
  const next = written(panel, 'new')
  const same = next !== '' && next === written(panel, 'again')
  return {
    fields: [
      field(panel, 'new', t('New password'), h, 'password'),
      field(panel, 'again', t('The same again'), h, 'password'),
      field(panel, 'hint', t('Hint, seen by whoever logs in'), h),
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
        t(
          'It is asked after the login code on every new device. The recovery address gets a code if you forget it.',
        ),
        [...fields, field(panel, 'email', t('Recovery e-mail'), h, 'email')],
        panelButton(
          t('Set password'),
          ask(
            'set_password',
            { change: { ...change, email } },
            [
              email === ''
                ? t(
                    'Set the password without a recovery address? Nobody can bring it back then.',
                  )
                : t('Set this password? Every new login will ask for it.'),
              t(LOSS),
            ],
            t('Set password'),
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
        t('The old password stops working at once.'),
        [field(panel, 'current', t('Password now'), h, 'password'), ...fields],
        panelButton(
          t('Change password'),
          ask(
            'set_password',
            { change: { ...change, current } },
            [
              t(
                'Change the password? Every new login will ask for the new one.',
              ),
              t(LOSS),
            ],
            t('Change password'),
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
        t(
          'Without it, whoever can read your login code gets into the account.',
        ),
        [field(panel, 'current', t('Password now'), h, 'password')],
        dangerButton(
          t('Turn off'),
          ask(
            'set_password',
            { change: { current, new: '' } },
            [
              t('Turn the password off?'),
              t('The login code alone will open the account. Turn it off?'),
            ],
            t('Turn off'),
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
        t(
          'A code goes to the new address. Until it is confirmed, the old one stays.',
        ),
        [
          field(panel, 'current', t('Password now'), h, 'password'),
          field(panel, 'email', t('Recovery e-mail'), h, 'email'),
        ],
        panelButton(
          t('Send the code'),
          ask(
            'set_recovery_email',
            { password: current, email },
            [
              t('Use {email} to recover the password?', { email }),
              t(
                'Whoever reads {email} can replace the password. Is the address right, and yours?',
                { email },
              ),
            ],
            t('Send the code'),
          ),
          panel.busy || current === '' || !isEmail(email),
          h,
        ),
      )
    }
    case 'recover': {
      const { fields, ready, change } = fresh(panel, h)
      const code = written(panel, 'code').trim()
      return form(
        'recover',
        panel,
        h,
        Option.match(panel.code, {
          onNone: () =>
            t(
              'A code went to the recovery address. With it you can set a new password.',
            ),
          onSome: ({ to }) =>
            t('A code went to {to}. With it you can set a new password.', {
              to,
            }),
        }),
        [field(panel, 'code', t('Code'), h), ...fields],
        panelButton(
          t('Set the new password'),
          ask(
            'recover_password',
            { code, change },
            [t('Replace the forgotten password with this one?'), t(LOSS)],
            t('Set the new password'),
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
        t(
          'Login codes go to this address. The old one works until the new one is confirmed.',
        ),
        [field(panel, 'email', t('New login e-mail'), h, 'email')],
        panelButton(
          t('Send the code'),
          ask(
            'set_login_email',
            { email },
            [
              t('Change the login e-mail to {email}?', { email }),
              t(
                'Without {email} you may not be able to log in again. Is the address right, and yours?',
                { email },
              ),
            ],
            t('Send the code'),
          ),
          panel.busy || !isEmail(email),
          h,
        ),
      )
    }
    case 'confirmLogin': {
      const code = written(panel, 'code').trim()
      return form(
        'confirmLogin',
        panel,
        h,
        Option.match(panel.code, {
          onNone: () =>
            t(
              'A code went to the new address. The login e-mail changes once you enter it.',
            ),
          onSome: ({ to }) =>
            t(
              'A code went to {to}. The login e-mail changes once you enter it.',
              { to },
            ),
        }),
        [field(panel, 'code', t('Code'), h)],
        panelButton(
          t('Confirm'),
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
        state.unconfirmed === undefined
          ? t('Enter the code sent to the address.')
          : t('Enter the code sent to {to}.', { to: state.unconfirmed.to }),
        [field(panel, 'code', t('Code'), h)],
        panelButton(
          t('Confirm'),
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
  return settingsPage(
    'password',
    [
      settingsGroup(
        {
          key: 'password',
          hint:
            state.on && !state.recovery && state.unconfirmed === undefined
              ? h.span
                  .class(TYPE.danger)
                  .children(
                    t(
                      'It has no recovery address: if you forget it, nobody can bring it back.',
                    ),
                  )
              : null,
        },
        [
          settingsBody(
            'state',
            h.p.class('tg-password-state m-0').children(
              state.on
                ? state.hint === undefined || state.hint === ''
                  ? t('The password is on.')
                  : t('The password is on. Hint: {hint}', {
                      hint: state.hint,
                    })
                : t(
                    'There is no password: the login code alone opens the account.',
                  ),
            ),
            h,
          ),
          ...(state.on
            ? [
                opens(t('Change password'), 'change', panel, h),
                opens(
                  state.recovery
                    ? t('Change recovery e-mail')
                    : t('Add recovery e-mail'),
                  'recoveryEmail',
                  panel,
                  h,
                ),
                state.recovery
                  ? actionRow(
                      {
                        label: t('Forgot password?'),
                        message: ask(
                          'forgot_password',
                          {},
                          [t('Send a code to the recovery address?')],
                          t('Send the code'),
                        ),
                        disabled: panel.busy,
                      },
                      h,
                    )
                  : null,
                opens(t('Turn off'), 'off', panel, h),
              ]
            : [opens(t('Set a password'), 'set', panel, h)]),
        ],
        h,
      ),
      state.unconfirmed === undefined
        ? null
        : settingsGroup(
            { key: 'unconfirmed' },
            [
              settingsBody(
                'waits',
                t('The recovery address {to} waits for its code.', {
                  to: state.unconfirmed.to,
                }),
                h,
              ),
              opens(t('Enter the code'), 'confirmRecovery', panel, h),
              actionRow(
                {
                  label: t('Drop the address'),
                  message: ask(
                    'confirm_recovery_email',
                    { code: null },
                    [],
                    '',
                  ),
                  disabled: panel.busy,
                },
                h,
              ),
            ],
            h,
          ),
      state.canSetLoginEmail
        ? settingsGroup(
            { title: t('Login e-mail') },
            [
              settingsBody(
                'email',
                state.loginEmail === undefined || state.loginEmail === ''
                  ? t('None')
                  : state.loginEmail,
                h,
              ),
              opens(t('Change login e-mail'), 'loginEmail', panel, h),
            ],
            h,
          )
        : null,
    ],
    h,
  )
}

export const passkeysPage = (panel: AccountPanel, h: H) => {
  const passkeys = Option.getOrUndefined(panel.passkeys)
  if (passkeys === undefined) {
    return panel.busy ? panelLoading(h) : null
  }
  return settingsPage(
    'passkeys',
    settingsGroup(
      passkeys.length === 0
        ? {}
        : {
            list: t('Passkeys'),
            hint: t(
              'Each opens the account without a code. New ones are added in the network’s own app.',
            ),
          },
      passkeys.length === 0
        ? emptyRow(
            t(
              'This account has no passkeys. They are added in the network’s own app.',
            ),
            h,
          )
        : passkeys.map(passkey =>
            thingRow(
              {
                key: passkey.id,
                title: passkey.name,
                details: [
                  [
                    passkey.added > 0
                      ? t('Added {day}', { day: dayOf(passkey.added) })
                      : '',
                    passkey.used > 0
                      ? t('last used {day}', { day: dayOf(passkey.used) })
                      : t('never used'),
                  ]
                    .filter(Boolean)
                    .join(', '),
                ],
              },
              dangerButton(
                t('Remove'),
                ask(
                  'remove_passkey',
                  { passkey: passkey.id },
                  [
                    t('Remove the passkey {name}?', { name: passkey.name }),
                    t(
                      'It will not open the account any more, and cannot be put back from here. Remove it?',
                    ),
                  ],
                  t('Remove'),
                ),
                panel.busy,
                h,
                t('Remove the passkey {name}', { name: passkey.name }),
              ),
              h,
            ),
          ),
      h,
    ),
    h,
  )
}
