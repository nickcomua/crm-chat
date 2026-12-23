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
  panelButton,
  panelField,
  panelHeading,
  panelHint,
  panelLoading,
  panelSelect,
} from './panelParts'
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
  return h.li
    .key(device.id)
    .class('tg-device flex items-start gap-2 py-2')
    .attrs({ 'aria-label': device.name })
    .children(
      h.div.class('min-w-0 flex-1').children(
        h.div
          .class('truncate text-[15px] font-medium')
          .children(device.name === '' ? t('Unknown device') : device.name),
        made === '' ? null : panelHint(made, h),
        where === '' ? null : panelHint(where, h),
        panelHint(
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
          h,
        ),
        device.doubtful === true
          ? h.p
              .class('m-0 text-[13px] text-tg-danger')
              .children(
                t(
                  'Not confirmed yet. If this was not you, log it out and change your password.',
                ),
              )
          : null,
      ),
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
    )
}

/** Letting a new device in by the link its QR code holds. */
const linkForm = (panel: AccountPanel, h: H) => {
  const link = (panel.fields['link'] ?? '').trim()
  return h.div
    .key('link')
    .class('flex flex-col gap-2')
    .children(
      panelHint(
        t(
          'The other device shows a QR code when it logs in. Scan it with any QR reader and put the link it holds here. Whoever has that link gets into the account, so use only one from your own device.',
        ),
        h,
      ),
      panelField(
        {
          label: t('Login link'),
          value: panel.fields['link'] ?? '',
          disabled: panel.busy,
        },
        value => Message.UpdatedAccountField({ field: 'link', value }),
        h,
      ),
      h.div
        .class('flex justify-end gap-1')
        .children(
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
        ),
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
  return h.div
    .key('devices')
    .class('flex flex-col gap-2')
    .children(
      h.ul
        .class('m-0 list-none divide-y divide-tg-border p-0')
        .attrs({ 'aria-label': t('Devices') })
        .children(
          list.devices.map(device => deviceRow(device, model, panel, h)),
        ),
      lets
        ? panelButton(
            t('Log in a new device'),
            Message.OpenedAccountPart({ part: 'link' }),
            panel.busy,
            h,
          )
        : null,
      list.endsOthers
        ? dangerButton(
            t('Log out all other devices'),
            ask(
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
            panel.busy,
            h,
          )
        : null,
      list.idleDays === undefined
        ? null
        : h.div.class('flex flex-col gap-1').children(
            panelHeading(t('Unused devices'), h),
            panelSelect(
              {
                label: t('Log out after'),
                value: String(list.idleDays),
                options: choices.map(days => [String(days), daysLabel(days)]),
                disabled: panel.busy || (list.idleChoices ?? []).length === 0,
              },
              value => ask('set_idle_days', { days: Number(value) }, [], ''),
              h,
            ),
          ),
    )
}
