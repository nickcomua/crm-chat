/**
 * An account's own name, username, birthday and colour (`ownDetails`). Its
 * photo and bio have panels of their own (ownPhotos.ts, ownBio.ts); its
 * number is only shown.
 */
import * as Option from 'effect/Option'
import type { Html } from 'effect/ui/html'

import type { AccountPanel, OwnDetails } from './accountPanelSchema'
import type { Model } from './main'
import { Message } from './message'
import {
  panelButton,
  panelField,
  panelHeading,
  panelHint,
  panelLoading,
  panelSelect,
} from './panelParts'

type H = Html.H<Message>

const months = [
  'January',
  'February',
  'March',
  'April',
  'May',
  'June',
  'July',
  'August',
  'September',
  'October',
  'November',
  'December',
]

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
) =>
  h.div
    .class('flex justify-end')
    .children(panelButton('Save', message, panel.busy || !changed, h, label))

const names = (details: OwnDetails, panel: AccountPanel, h: H) => {
  const name = written(panel, 'name', details.name)
  const last = written(panel, 'lastName', details.lastName ?? '')
  const limit = details.nameLimit
  const long =
    limit !== undefined &&
    ([...name.trim()].length > limit || [...last.trim()].length > limit)
  return h.section
    .key('names')
    .class('flex flex-col gap-2')
    .children(
      field(panel, 'name', 'Name', details.name, h),
      details.can.includes('lastName')
        ? field(panel, 'lastName', 'Last name', details.lastName ?? '', h)
        : null,
      long ? panelHint(`A name has at most ${limit} characters.`, h) : null,
      save(
        panel,
        'Save the name',
        name.trim() !== '' &&
          !long &&
          (name.trim() !== details.name ||
            last.trim() !== (details.lastName ?? '')),
        change({ _tag: 'Name', name: name.trim(), lastName: last.trim() }),
        h,
      ),
    )
}

const username = (details: OwnDetails, panel: AccountPanel, h: H) => {
  const saved = details.username ?? ''
  const value = written(panel, 'username', saved).trim().replace(/^@/, '')
  return h.section
    .key('username')
    .class('flex flex-col gap-2')
    .children(
      field(panel, 'username', 'Username', saved, h),
      panelHint(
        details.link === undefined || details.link === ''
          ? 'Whoever knows it finds this account without its number. Leave it empty to have none.'
          : `Whoever knows it finds this account without its number, at ${details.link}. Leave it empty to have none.`,
        h,
      ),
      save(
        panel,
        'Save the username',
        value !== saved,
        value === '' && saved !== ''
          ? Message.AskedAccountCall({
              command: 'change_details',
              args: { change: { _tag: 'Username', username: '' } },
              questions: [
                `Give up the username ${saved}? Anyone may take it then.`,
              ],
              act: 'Give it up',
            })
          : change({ _tag: 'Username', username: value }),
        h,
      ),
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
  return h.section
    .key('birthday')
    .class('flex flex-col gap-2')
    .children(
      panelHeading('Birthday', h),
      field(panel, 'day', 'Day', day, h, { type: 'number' }),
      panelSelect(
        {
          label: 'Month',
          value: month,
          options: months.map((name, at) => [`${at + 1}`, name]),
          disabled: panel.busy,
        },
        value => Message.UpdatedAccountField({ field: 'month', value }),
        h,
      ),
      field(panel, 'year', 'Year (may be left out)', year, h, {
        type: 'number',
      }),
      h.div.class('flex justify-end gap-1').children(
        saved === undefined
          ? null
          : panelButton(
              'Remove',
              change({ _tag: 'Birthday', birthday: null }),
              panel.busy,
              h,
              'Remove the birthday',
            ),
        panelButton(
          'Save',
          change({
            _tag: 'Birthday',
            birthday: {
              day: Number(day),
              month: Number(month),
              ...(year.trim() === '' ? {} : { year: Number(year) }),
            },
          }),
          panel.busy || !whole || same,
          h,
          'Save the birthday',
        ),
      ),
    )
}

const colour = (details: OwnDetails, panel: AccountPanel, model: Model, h: H) =>
  h.section
    .key('colour')
    .class('flex flex-col gap-2')
    .children(
      panelHeading('Colour of the name', h),
      h.div
        .class('flex flex-wrap gap-2')
        .attrs({ role: 'radiogroup', 'aria-label': 'Colour of the name' })
        .children(
          (details.colours ?? []).map((known, at) => {
            const shades = model.theme === 'Night' ? known.night : known.day
            const on = known.id === details.colour
            return h.button
              .key(known.id)
              .class(
                `size-9 cursor-pointer rounded-full border-4 ${on ? 'border-tg-text' : 'border-transparent'}`,
              )
              .attrs({
                type: 'button',
                role: 'radio',
                'aria-checked': on ? 'true' : 'false',
                'aria-label': `Colour ${at + 1}`,
                style: `background:${
                  shades.length > 1
                    ? `linear-gradient(135deg,${shades.join(',')})`
                    : (shades[0] ?? 'gray')
                }`,
              })
              .disabled(panel.busy || on || !details.can.includes('colour'))
              .on('click', change({ _tag: 'Colour', colour: known.id }))
          }),
        ),
    )

export const detailsPage = (model: Model, panel: AccountPanel, h: H) => {
  const details = Option.getOrUndefined(panel.details)
  if (details === undefined) {
    return panel.busy ? panelLoading(h) : null
  }
  return h.div
    .key('details')
    .class('flex flex-col gap-4')
    .children(
      details.can.includes('name') ? names(details, panel, h) : null,
      details.can.includes('username') ? username(details, panel, h) : null,
      details.number === undefined || details.number === ''
        ? null
        : h.div
            .key('number')
            .children(
              panelHeading('Number', h),
              h.p.class('m-0 text-[15px]').children(details.number),
              panelHint(
                'It is changed in the network’s own app: a mistake there would lose the account.',
                h,
              ),
            ),
      details.can.includes('birthday') ? birthday(details, panel, h) : null,
      (details.colours ?? []).length > 0
        ? colour(details, panel, model, h)
        : null,
      details.note === undefined || details.note === ''
        ? null
        : panelHint(details.note, h),
    )
}
