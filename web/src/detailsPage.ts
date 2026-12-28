/**
 * An account's own name, username, birthday and colour (`ownDetails`). Its
 * photo and bio have panels of their own (ownPhotos.ts, ownBio.ts); its
 * number is only shown.
 */
import * as Option from 'effect/Option'
import type { Html } from 'effect/ui/html'

import type { AccountPanel, OwnDetails } from './accountPanelSchema'
import { monthName } from './dates'
import type { Model } from './main'
import { Message } from './message'
import {
  panelActions,
  panelButton,
  panelField,
  panelHint,
  panelLoading,
} from './panelParts'
import {
  pickRow,
  settingsBody,
  settingsGroup,
  settingsHint,
  settingsPage,
  swatch,
} from './settingsParts'
import { t, told } from './words'

type H = Html.H<Message>

const change = (it: Readonly<Record<string, unknown>>): Message =>
  Message.AskedAccountCall({
    command: 'change_details',
    args: { change: it },
    questions: [],
    act: '',
  })

/** What is written in a field, or what the network has. */
const written = (panel: AccountPanel, field: string, saved: string): string =>
  panel.fields[field] ?? saved

const field = (
  panel: AccountPanel,
  name: string,
  label: string,
  saved: string,
  h: H,
  more: { readonly type?: 'number'; readonly placeholder?: string } = {},
) =>
  panelField(
    {
      label,
      value: written(panel, name, saved),
      disabled: panel.busy,
      ...more,
    },
    value => Message.UpdatedAccountField({ field: name, value }),
    h,
  )

const save = (
  panel: AccountPanel,
  label: string,
  changed: boolean,
  message: Message,
  h: H,
) => panelButton(t('Save'), message, panel.busy || !changed, h, label)

const names = (details: OwnDetails, panel: AccountPanel, h: H) => {
  const name = written(panel, 'name', details.name)
  const last = written(panel, 'lastName', details.lastName ?? '')
  const limit = details.nameLimit
  const long =
    limit !== undefined &&
    ([...name.trim()].length > limit || [...last.trim()].length > limit)
  const changed =
    name.trim() !== details.name || last.trim() !== (details.lastName ?? '')
  return settingsGroup(
    { key: 'names' },
    settingsBody(
      'names',
      [
        field(panel, 'name', t('Name'), details.name, h),
        details.can.includes('lastName')
          ? field(panel, 'lastName', t('Last name'), details.lastName ?? '', h)
          : null,
        long
          ? panelHint(t('A name has at most {limit} characters.', { limit }), h)
          : null,
        panelActions(
          save(
            panel,
            t('Save the name'),
            name.trim() !== '' && !long && changed,
            change({ _tag: 'Name', name: name.trim(), lastName: last.trim() }),
            h,
          ),
          h,
        ),
      ],
      h,
    ),
    h,
  )
}

const username = (details: OwnDetails, panel: AccountPanel, h: H) => {
  const saved = details.username ?? ''
  const value = written(panel, 'username', saved).trim().replace(/^@/, '')
  return settingsGroup(
    {
      key: 'username',
      hint:
        details.link === undefined || details.link === ''
          ? t(
              'Whoever knows it finds this account without its number. Leave it empty to have none.',
            )
          : t(
              'Whoever knows it finds this account without its number, at {link}. Leave it empty to have none.',
              { link: details.link },
            ),
    },
    settingsBody(
      'username',
      [
        field(panel, 'username', t('Username'), saved, h),
        panelActions(
          [
            details.link === undefined || details.link === ''
              ? null
              : panelButton(
                  t('Copy link'),
                  Message.ClickedCopyDetail({ text: details.link }),
                  panel.busy,
                  h,
                ),
            save(
              panel,
              t('Save the username'),
              value !== saved,
              value === '' && saved !== ''
                ? Message.AskedAccountCall({
                    command: 'change_details',
                    args: { change: { _tag: 'Username', username: '' } },
                    questions: [
                      t(
                        'Give up the username {username}? Anyone may take it then.',
                        { username: saved },
                      ),
                    ],
                    act: t('Give it up'),
                  })
                : change({ _tag: 'Username', username: value }),
              h,
            ),
          ],
          h,
        ),
      ],
      h,
    ),
    h,
  )
}

const birthday = (details: OwnDetails, panel: AccountPanel, h: H) => {
  const saved = details.birthday
  const day = written(panel, 'day', saved === undefined ? '' : `${saved.day}`)
  const month = written(
    panel,
    'month',
    saved === undefined ? '1' : `${saved.month}`,
  )
  const year = written(panel, 'year', `${saved?.year ?? ''}`)
  const whole = /^\d{1,2}$/.test(day.trim()) && /^(\d{4})?$/.test(year.trim())
  const same =
    day.trim() === `${saved?.day ?? ''}` &&
    month === `${saved?.month ?? 1}` &&
    year.trim() === `${saved?.year ?? ''}`
  return settingsGroup(
    { key: 'birthday', title: t('Birthday') },
    [
      settingsBody(
        'day',
        h.div.class('grid grid-cols-2 items-end gap-3').children(
          field(panel, 'day', t('Day'), day, h, { type: 'number' }),
          field(panel, 'year', t('Year (may be left out)'), year, h, {
            type: 'number',
          }),
        ),
        h,
      ),
      pickRow(
        {
          label: t('Month'),
          value: month,
          options: Array.from({ length: 12 }, (_, at) => [
            `${at + 1}`,
            monthName(at + 1),
          ]),
          disabled: panel.busy,
        },
        value => Message.UpdatedAccountField({ field: 'month', value }),
        h,
      ),
      h.div
        .key('save')
        .class('px-4 py-1')
        .children(
          panelActions(
            [
              saved === undefined
                ? null
                : panelButton(
                    t('Remove'),
                    change({ _tag: 'Birthday', birthday: null }),
                    panel.busy,
                    h,
                    t('Remove the birthday'),
                  ),
              save(
                panel,
                t('Save the birthday'),
                whole && !same,
                change({
                  _tag: 'Birthday',
                  birthday: {
                    day: Number(day),
                    month: Number(month),
                    ...(year.trim() === '' ? {} : { year: Number(year) }),
                  },
                }),
                h,
              ),
            ],
            h,
          ),
        ),
    ],
    h,
  )
}

const colour = (details: OwnDetails, panel: AccountPanel, model: Model, h: H) =>
  settingsGroup(
    { key: 'colour', title: t('Colour of the name') },
    h.div
      .class('flex flex-wrap gap-1 px-3 py-2')
      .attrs({ role: 'radiogroup', 'aria-label': t('Colour of the name') })
      .children(
        (details.colours ?? []).map((known, at) => {
          const shades = model.theme === 'Night' ? known.night : known.day
          const on = known.id === details.colour
          return swatch(
            {
              key: known.id,
              name: t('Colour {number}', { number: at + 1 }),
              on,
              paint:
                shades.length > 1
                  ? `linear-gradient(135deg,${shades.join(',')})`
                  : (shades[0] ?? 'gray'),
              disabled: panel.busy || on || !details.can.includes('colour'),
              message: change({ _tag: 'Colour', colour: known.id }),
            },
            h,
          )
        }),
      ),
    h,
  )

export const detailsPage = (model: Model, panel: AccountPanel, h: H) => {
  const details = Option.getOrUndefined(panel.details)
  if (details === undefined) {
    return panel.busy ? panelLoading(h) : null
  }
  return settingsPage(
    'details',
    [
      details.can.includes('name') ? names(details, panel, h) : null,
      details.can.includes('username') ? username(details, panel, h) : null,
      details.number === undefined || details.number === ''
        ? null
        : settingsGroup(
            {
              title: t('Number'),
              hint: t(
                'It is changed in the network’s own app: a mistake there would lose the account.',
              ),
            },
            settingsBody('number', details.number, h),
            h,
          ),
      details.can.includes('birthday') ? birthday(details, panel, h) : null,
      (details.colours ?? []).length > 0
        ? colour(details, panel, model, h)
        : null,
      details.note === undefined || details.note === ''
        ? null
        : settingsHint(told(details.note), h),
    ],
    h,
  )
}
