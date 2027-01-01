/**
 * Settings, Appearance: how the app looks (look.ts), with a piece of a chat
 * at the top that shows what each choice makes of it.
 */
import type { Html } from 'effect/ui/html'

import { bubbleClass } from './bubble'
import { COLOURS, TEXT_SIZES, WALLPAPERS, lookOf } from './look'
import type { Look } from './lookSchema'
import type { Model } from './main'
import { Message } from './message'
import { photoAppButtons } from './photoApps'
import {
  SHAPE,
  TYPE,
  pickRow,
  settingsGroup,
  settingsPage,
  swatch,
} from './settingsParts'
import { stylePicker } from './stylePicker'
import { t } from './words'

type H = Html.H<Message>
type Of<T extends Message['_tag']> = Extract<Message, { readonly _tag: T }>

const chosen = (what: Of<'ChoseLook'>['what']) => (value: string) =>
  Message.ChoseLook({ what, value })

/** Two messages on the chosen background, in the chosen colours and size. */
const sample = (model: Model, h: H) => {
  const look = lookOf(model.settings)
  const behind =
    look.wallpaper === 'picture' && model.wallpaper !== ''
      ? `url("${model.wallpaper}") center / cover`
      : (WALLPAPERS[look.wallpaper]?.[
          model.theme === 'Night' ? 'night' : 'day'
        ] ?? 'var(--tg-ground)')
  const line = (text: string, mine: boolean) =>
    h.div
      .class(`tg-line flex ${mine ? 'justify-end' : 'justify-start'}`)
      .children(
        h.div
          .class(
            bubbleClass(mine, true, 'text', {
              first: true,
              last: true,
            }).replace('tg-bubble ', ''),
          )
          .children(text),
      )
  return h.div
    .key('sample')
    .class(
      'flex flex-col gap-2 px-4 py-4 text-[length:var(--tg-text-size,16px)]',
    )
    .attrs({ 'aria-hidden': 'true', style: `background: ${behind}` })
    .children(
      line(t('Is this how it should look?'), false),
      line(t('Just like this'), true),
    )
}

const hourRow = (what: 'from' | 'until', label: string, look: Look, h: H) =>
  h.label
    .key(what)
    .class(`${SHAPE.row} ${TYPE.row}`)
    .children(
      h.span.class('min-w-0 flex-1').children(label),
      h.input
        .class(
          'min-h-11 border-0 bg-transparent text-[16px] text-tg-text focus-visible:outline-2 focus-visible:outline-tg-primary',
        )
        .attrs({ type: 'time' })
        .value(look[what])
        .on('change', ({ value }) => Message.ChoseLook({ what, value })),
    )

/** The size of the messages' text, each shown in its own size. */
const textSizes = (model: Model, look: Look, h: H) =>
  settingsGroup(
    { title: t('Text size') },
    [
      sample(model, h),
      h.div
        .key('sizes')
        .class('flex px-2 py-1')
        .attrs({ role: 'radiogroup', 'aria-label': t('Text size') })
        .children(
          TEXT_SIZES.map(([size, name]) => {
            const on = Number(size) === look.text
            return h.button
              .key(size)
              .class(
                `flex min-h-16 min-w-0 flex-1 cursor-pointer flex-col items-center justify-end gap-1 rounded-tg-button border-0 px-0.5 py-2 hover:bg-tg-hover ${on ? `bg-tg-hover ${TYPE.accent}` : 'bg-transparent text-tg-text'}`,
              )
              .attrs({
                type: 'button',
                role: 'radio',
                'aria-checked': on ? 'true' : 'false',
                'aria-label': t(name),
              })
              .on('click', Message.ChoseTextSize({ size: Number(size) }))
              .children(
                h.span
                  .class('leading-none font-medium')
                  .attrs({
                    'aria-hidden': 'true',
                    style: `font-size:${size}px`,
                  })
                  .children('A'),
                h.span
                  .class(
                    'w-full text-center text-[12px] leading-tight break-words',
                  )
                  .children(t(name)),
              )
          }),
        ),
    ],
    h,
  )

export const lookSettings = (model: Model, h: H) => {
  const look = lookOf(model.settings)
  const at = model.theme === 'Night' ? 'night' : 'day'
  return settingsPage(
    'look',
    [
      settingsGroup(
        { title: t('Style') },
        h.div.class('px-3 py-2').children(stylePicker(model, h)),
        h,
      ),
      settingsGroup(
        { key: 'night' },
        [
          pickRow(
            {
              label: t('Night mode'),
              value: look.night,
              options: [
                ['hand', t('By hand')],
                ['device', t('As this device has it')],
                ['hours', t('At night')],
              ],
            },
            chosen('night'),
            h,
          ),
          look.night === 'hours' ? hourRow('from', t('From'), look, h) : null,
          look.night === 'hours' ? hourRow('until', t('Until'), look, h) : null,
        ],
        h,
      ),
      textSizes(model, look, h),
      settingsGroup(
        { title: t('Colours') },
        h.div
          .class('flex flex-wrap gap-1 px-3 py-2')
          .attrs({ role: 'radiogroup', 'aria-label': t('Colours') })
          .children(
            swatch(
              {
                key: 'usual',
                name: t('Usual##colours'),
                on: COLOURS[look.colour] === undefined,
                paint: halves(at === 'day' ? USUAL.day : USUAL.night),
                message: chosen('colour')(''),
              },
              h,
            ),
            ...Object.entries(COLOURS).map(([id, pair]) =>
              swatch(
                {
                  key: id,
                  name: t(pair.name),
                  on: look.colour === id,
                  paint: halves(pair[at]),
                  message: chosen('colour')(id),
                },
                h,
              ),
            ),
          ),
        h,
      ),
      settingsGroup(
        {
          title: t('Background'),
          hint: t('Only on this device; nobody else sees it.'),
        },
        [
          h.div
            .key('backgrounds')
            .class('flex flex-wrap gap-1 px-3 py-2')
            .attrs({ role: 'radiogroup', 'aria-label': t('Background') })
            .children(
              swatch(
                {
                  key: 'plain',
                  name: t('Plain'),
                  on: look.wallpaper === '',
                  paint: 'var(--tg-ground)',
                  message: chosen('wallpaper')(''),
                  large: true,
                },
                h,
              ),
              ...Object.entries(WALLPAPERS).map(([id, pair]) =>
                swatch(
                  {
                    key: id,
                    name: t(pair.name),
                    on: look.wallpaper === id,
                    paint: pair[at],
                    message: chosen('wallpaper')(id),
                    large: true,
                  },
                  h,
                ),
              ),
              model.wallpaper === ''
                ? null
                : swatch(
                    {
                      key: 'picture',
                      name: t('My picture'),
                      on: look.wallpaper === 'picture',
                      paint: `url('${model.wallpaper}') center / cover`,
                      message: chosen('wallpaper')('picture'),
                      large: true,
                    },
                    h,
                  ),
            ),
          h.label
            .key('own')
            .class(
              `${SHAPE.row} ${TYPE.row} ${TYPE.accent} cursor-pointer focus-within:bg-tg-hover hover:bg-tg-hover`,
            )
            .children(
              t('Choose a picture'),
              h.input
                .class('sr-only')
                .attrs({
                  type: 'file',
                  accept: 'image/*',
                  'aria-label': t('Background picture'),
                })
                .on('change', ({ files }) =>
                  Message.ChoseWallpaperPicture({ files }),
                ),
            ),
          photoAppButtons(model, { _tag: 'Wallpaper' }, h),
        ],
        h,
      ),
    ],
    h,
  )
}

/** The usual colours of the two themes (styles.css), as `COLOURS` has them. */
const USUAL = { day: '#3390ec #eeffde', night: '#8774e1 #8774e1' } as const

/** The accent and the own bubble, half of the disc each. */
const halves = (pair: string): string => {
  const [accent = '', mine = ''] = pair.split(' ')
  return `linear-gradient(135deg, ${accent} 50%, ${mine} 50%)`
}
