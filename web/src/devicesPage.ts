/**
 * Where an account is logged in (`devices`): each device and app, logging
 * them out, letting a new one in, and when an unused one goes by itself.
 */
import * as Option from 'effect/Option'
import type { Html } from 'effect/ui/html'

import type { AccountPanel, Device } from './accountPanelSchema'
import { dayOf, daysLabel, momentOf } from './dates'
import type { Model } from './main'
import { Message } from './message'
import { can } from './networks'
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
  pickRow,
  settingsBody,
  settingsGroup,
  settingsPage,
  thingRow,
} from './settingsParts'
import { t } from './words'

type H = Html.H<Message>

const ask = (
  command: string,
  args: Readonly<Record<string, unknown>>,
  questions: ReadonlyArray<string>,
  act: string,
): Message => Message.AskedAccountCall({ command, args, questions, act })

const deviceRow = (device: Device, model: Model, panel: AccountPanel, h: H) => {
  const where = [device.place, device.address].filter(Boolean).join(', ')
  const made = [device.app, device.system].filter(Boolean).join(', ')
  return thingRow(
    {
      key: device.id,
      class: 'tg-device',
      name: device.name,
      title: device.name === '' ? t('Unknown device') : device.name,
      details: [
        made,
        where,
        [
          device.current
            ? t('This app')
            : device.active > 0
              ? t('Last used {when}', {
                  when: momentOf(device.active, model.now),
                })
              : '',
          device.since > 0
            ? t('logged in {day}', { day: dayOf(device.since) })
            : '',
        ]
          .filter(Boolean)
          .join(', '),
        device.doubtful === true
          ? h.span
              .class(TYPE.danger)
              .children(
                t(
                  'Not confirmed yet. If this was not you, log it out and change your password.',
                ),
              )
          : null,
      ],
    },
    device.canEnd
      ? dangerButton(
          t('Log out'),
          ask(
            'end_device',
            { device: device.id },
            [
              t(
                'Log out {device}? It will have to log in again to use this account.',
                { device: device.name },
              ),
              t(
                '{device} loses this account at once, with anything not sent from it and its secret chats. This cannot be taken back. Log it out?',
                { device: device.name },
              ),
            ],
            t('Log out'),
          ),
          panel.busy,
          h,
          t('Log out {device}', { device: device.name }),
        )
      : null,
    h,
  )
}

/** Letting a new device in by the link its QR code holds. */
const linkForm = (panel: AccountPanel, h: H) => {
  const link = (panel.fields['link'] ?? '').trim()
  return settingsPage(
    'link',
    settingsGroup(
      {
        hint: t(
          'The other device shows a QR code when it logs in. Scan it with any QR reader and put the link it holds here. Whoever has that link gets into the account, so use only one from your own device.',
        ),
      },
      settingsBody(
        'form',
        [
          panelField(
            {
              label: t('Login link'),
              value: panel.fields['link'] ?? '',
              disabled: panel.busy,
            },
            value => Message.UpdatedAccountField({ field: 'link', value }),
            h,
          ),
          panelActions(
            [
              panelButton(
                t('Cancel'),
                Message.OpenedAccountPart({ part: '' }),
                panel.busy,
                h,
              ),
              panelButton(
                t('Let it in'),
                ask(
                  'confirm_qr',
                  { link },
                  [
                    t(
                      'The device that shows this code will read and write everything in this account. Is it yours?',
                    ),
                  ],
                  t('Let it in'),
                ),
                panel.busy || link === '',
                h,
              ),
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
}

export const devicesPage = (model: Model, panel: AccountPanel, h: H) => {
  const list = Option.getOrUndefined(panel.devices)
  const network = model.accounts.find(
    ({ id }) => id === panel.accountId,
  )?.network
  const lets =
    network !== undefined &&
    can(network, 'approveLogin', model.reportedFeatures)
  if (panel.part === 'link') {
    return linkForm(panel, h)
  }
  if (list === undefined) {
    return panel.busy ? panelLoading(h) : null
  }
  const choices = [
    ...new Set([
      ...(list.idleChoices ?? []),
      ...(list.idleDays === undefined ? [] : [list.idleDays]),
    ]),
  ].sort((a, b) => a - b)
  return settingsPage(
    'devices',
    [
      settingsGroup(
        { key: 'devices', list: t('Devices') },
        list.devices.map(device => deviceRow(device, model, panel, h)),
        h,
      ),
      lets || list.endsOthers
        ? settingsGroup(
            { key: 'others' },
            [
              lets
                ? actionRow(
                    {
                      label: t('Log in a new device'),
                      message: Message.OpenedAccountPart({ part: 'link' }),
                      disabled: panel.busy,
                    },
                    h,
                  )
                : null,
              list.endsOthers
                ? actionRow(
                    {
                      label: t('Log out all other devices'),
                      message: ask(
                        'end_other_devices',
                        {},
                        [
                          t('Log out every device but this one?'),
                          t(
                            'All of them lose this account at once, with anything not sent from them and their secret chats. This cannot be taken back. Log them all out?',
                          ),
                        ],
                        t('Log out all'),
                      ),
                      disabled: panel.busy,
                      danger: true,
                    },
                    h,
                  )
                : null,
            ],
            h,
          )
        : null,
      list.idleDays === undefined
        ? null
        : settingsGroup(
            { title: t('Unused devices') },
            pickRow(
              {
                label: t('Log out after'),
                value: String(list.idleDays),
                options: choices.map(days => [String(days), daysLabel(days)]),
                disabled: panel.busy || (list.idleChoices ?? []).length === 0,
              },
              value => ask('set_idle_days', { days: Number(value) }, [], ''),
              h,
            ),
            h,
          ),
    ],
    h,
  )
}
