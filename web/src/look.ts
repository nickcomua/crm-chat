/**
 * How the app looks: its colours, what is behind the messages, the size of
 * their text, and night by itself. This device's own, for every network. A
 * network that keeps a look for a chat, which both people see
 * (`chatThemes`), has it in the chat's profile, and over these.
 *
 * All of it is CSS variables on the page's root (styles.css has the usual
 * ones). Every colour here is this app's own.
 */
import * as Effect from 'effect/Effect'
import * as Option from 'effect/Option'
import * as Queue from 'effect/Queue'
import * as Schema from 'effect/Schema'
import * as Stream from 'effect/Stream'
import { Command, type Component, Subscription, type View } from 'effect/ui'
import type { Html } from 'effect/ui/html'

import {
  ChatTheme,
  type Look,
  NightWhen,
  type ThemeColours,
} from './lookSchema'
import { USUAL_STYLE, accentIn, contrast, knownStyle } from './looks'
import type { Model, Settings } from './main'
import { Message } from './message'
import { accountOfChat, can, canInChat } from './networks'
import { panelHeading, panelHint, panelSelect } from './panelParts'
import { stylePicker } from './stylePicker'
import { accountCall, desktopFailure } from './telegram'
import { english, t } from './words'

type H = Html.H<Message>
type Step = Component.Step<Model, Message, never>
type Of<T extends Message['_tag']> = Extract<Message, { readonly _tag: T }>
type Theme = Model['theme']

const PICTURE_KEY = 'crm-chat.wallpaper'

/** The longest side of an own picture, in pixels. */
const PICTURE_SIDE = 1600

export const usualLook: Look = {
  night: 'hand',
  from: '22:00',
  until: '07:00',
  colour: '',
  wallpaper: '',
  text: 16,
}

export const lookOf = (settings: Settings): Look => settings.look ?? usualLook

type Pair = {
  readonly name: string
  readonly day: string
  readonly night: string
}

/** The accent and the own bubble: `accent bubble` of the day and the night. */
const COLOURS: Readonly<Record<string, Pair>> = {
  sea: {
    name: english('Sea'),
    day: '#0f7c8c #d3f1f3',
    night: '#3fb3c4 #1b5560',
  },
  forest: {
    name: english('Forest'),
    day: '#2f7d3b #dcf3d9',
    night: '#62b56f #27532f',
  },
  plum: {
    name: english('Plum'),
    day: '#8a3fa0 #f3e1f8',
    night: '#c07fd6 #59306a',
  },
  brick: {
    name: english('Brick'),
    day: '#b5472f #fbe3da',
    night: '#e08a70 #6b3325',
  },
  slate: {
    name: english('Slate'),
    day: '#4a5f7a #e1e9f3',
    night: '#8fa9c9 #35465c',
  },
}

const WALLPAPERS: Readonly<Record<string, Pair>> = {
  mist: {
    name: english('Mist'),
    day: 'linear-gradient(160deg, #e6edf2, #c9d6df)',
    night: 'linear-gradient(160deg, #1d2429, #11161a)',
  },
  meadow: {
    name: english('Meadow'),
    day: 'linear-gradient(200deg, #e4efd3, #b9d3a8)',
    night: 'linear-gradient(200deg, #1a2416, #0e150c)',
  },
  dusk: {
    name: english('Dusk'),
    day: 'linear-gradient(180deg, #f4dccd, #c9bfdf)',
    night: 'linear-gradient(180deg, #2b1f2c, #14131f)',
  },
  sand: { name: english('Sand'), day: '#ece3d2', night: '#221e17' },
  black: { name: english('Black and white'), day: '#ffffff', night: '#000000' },
}

const TEXT_SIZES: ReadonlyArray<readonly [string, string]> = [
  ['14', english('Small')],
  ['16', english('Usual##text size')],
  ['19', english('Large')],
  ['22', english('Larger')],
  ['26', english('Largest')],
]

const decodePicture = (kept: string | null): string =>
  kept !== null && /^data:image\/jpeg;base64,[A-Za-z0-9+/=]+$/u.test(kept)
    ? kept
    : ''

export const storedPicture = (): string => {
  try {
    return decodePicture(localStorage.getItem(PICTURE_KEY))
  } catch {
    return ''
  }
}

// Night by itself.

const minuteOf = (hour: string): number => {
  const [hours = 0, minutes = 0] = hour.split(':').map(Number)
  return hours * 60 + minutes
}

/** Whether a time of day is in the night's hours, which may pass midnight. */
export const inHours = (
  minute: number,
  from: string,
  until: string,
): boolean => {
  const [start, end] = [minuteOf(from), minuteOf(until)]
  return start <= end
    ? minute >= start && minute < end
    : minute >= start || minute < end
}

const DARK = '(prefers-color-scheme: dark)'

/** Whether it is night now; none where the person says it by hand. */
export const nightNow = (look: Look): boolean | undefined => {
  if (look.night === 'hand') {
    return undefined
  }
  if (look.night === 'device') {
    return window.matchMedia(DARK).matches
  }
  const now = new Date()
  return inHours(now.getHours() * 60 + now.getMinutes(), look.from, look.until)
}

/** The theme the page starts with. */
export const startTheme = (settings: Settings, stored: Theme): Theme => {
  const night = nightNow(lookOf(settings))
  return night === undefined ? stored : night ? 'Night' : 'Day'
}

const nightSubscription = (look: Look) =>
  Subscription.make('night', `${look.night} ${look.from} ${look.until}`, () =>
    Stream.callback<Message>(queue =>
      Effect.acquireRelease(
        Effect.sync(() => {
          let last: boolean | undefined
          const tell = () => {
            const night = nightNow(look)
            if (night !== undefined && night !== last) {
              last = night
              Queue.offerUnsafe(queue, Message.TurnedNight({ night }))
            }
          }
          tell()
          const device = window.matchMedia(DARK)
          device.addEventListener('change', tell)
          document.addEventListener('visibilitychange', tell)
          const timer = setInterval(tell, 30_000)
          return () => {
            clearInterval(timer)
            device.removeEventListener('change', tell)
            document.removeEventListener('visibilitychange', tell)
          }
        }),
        stop => Effect.sync(stop),
      ),
    ),
  )

// A chat's own look, which the network keeps.

const decodeThemes = Schema.decodeUnknownOption(Schema.Array(ChatTheme))

const loadChatLook = async (chatId: string): Promise<Message> => {
  const account = chatId.slice(0, chatId.indexOf(':'))
  const [themes, theme] = await Promise.all([
    accountCall(account, 'chat_themes'),
    accountCall(account, 'chat_theme', { chatId }),
  ])
  return Message.LoadedChatLook({
    chatId,
    themes: Option.getOrElse(decodeThemes(themes), () => []),
    theme: typeof theme === 'string' ? theme : '',
  })
}

/** The chat whose look is to be known: the open private one. */
const themedChat = (model: Model): string | undefined => {
  const chatId = Option.getOrUndefined(model.maybeOpenChatId)
  return chatId !== undefined &&
    !model.fixturePreview &&
    canInChat(model, chatId, 'chatThemes') &&
    accountOfChat(model.accounts, chatId)?.chats.find(({ id }) => id === chatId)
      ?.kind === 'Dialog'
    ? chatId
    : undefined
}

export const lookSubscriptions = (model: Model) => {
  const look = lookOf(model.settings)
  const chat = themedChat(model)
  return [
    ...(look.night === 'hand' ? [] : [nightSubscription(look)]),
    ...(chat === undefined
      ? []
      : [
          Subscription.make('chat-look', chat, chatId =>
            Stream.fromEffect(
              Effect.tryPromise(() => loadChatLook(chatId)),
              // Its usual look is right until the network answers.
            ).pipe(Stream.catch(() => Stream.empty)),
          ),
        ]),
  ]
}

const SetChatTheme = Command.make(
  'SetChatTheme',
  { args: { chatId: Schema.String, theme: Schema.String } },
  ({ chatId, theme }) =>
    Effect.tryPromise(async () => {
      await accountCall(
        chatId.slice(0, chatId.indexOf(':')),
        'set_chat_theme',
        { chatId, ...(theme === '' ? {} : { theme }) },
      )
      return loadChatLook(chatId)
    }).pipe(
      Effect.match({
        onSuccess: message => message,
        onFailure: ({ cause }) =>
          Message.FailedChatTheme({ chatId, error: desktopFailure(cause) }),
      }),
    ),
)

// An own picture.

/** Scaled down, so that it fits this device's storage. */
const pictureOf = async (file: File): Promise<string> => {
  const bitmap = await createImageBitmap(file)
  const scale = Math.min(
    1,
    PICTURE_SIDE / Math.max(bitmap.width, bitmap.height),
  )
  const canvas = document.createElement('canvas')
  canvas.width = Math.round(bitmap.width * scale)
  canvas.height = Math.round(bitmap.height * scale)
  canvas.getContext('2d')?.drawImage(bitmap, 0, 0, canvas.width, canvas.height)
  bitmap.close()
  return canvas.toDataURL('image/jpeg', 0.8)
}

const LoadPicture = Command.make(
  'LoadPicture',
  { args: { file: Schema.instanceOf(File) } },
  ({ file }) =>
    Effect.tryPromise(async () => {
      const picture = decodePicture(await pictureOf(file))
      localStorage.setItem(PICTURE_KEY, picture)
      return picture
    }).pipe(
      Effect.match({
        onSuccess: picture =>
          picture === ''
            ? Message.FailedWallpaperPicture({
                error: t('This picture could not be read.'),
              })
            : Message.LoadedWallpaperPicture({ picture }),
        onFailure: () =>
          Message.FailedWallpaperPicture({
            error: t('This picture could not be used.'),
          }),
      }),
    ),
)

// The handlers.

export const lookUpdates = (steps: {
  readonly storeSettings: (step: Step, settings: Settings) => Step
}) => {
  const change = ($: Step, look: Partial<Look>): Step =>
    steps.storeSettings($, {
      ...$.model.settings,
      look: { ...lookOf($.model.settings), ...look },
    })
  return {
    ChoseLook: ($: Step, { what, value }: Of<'ChoseLook'>): Step => {
      if (what !== 'night') {
        // A field for the time may be empty while it is written.
        return (what === 'from' || what === 'until') &&
          !/^\d\d:\d\d$/u.test(value)
          ? $
          : change($, { [what]: value })
      }
      const night = NightWhen.literals.find(when => when === value) ?? 'hand'
      return change($, { night })
    },
    ChoseTextSize: ($: Step, { size }: Of<'ChoseTextSize'>): Step =>
      change($, { text: size }),
    TurnedNight: ($: Step, { night }: Of<'TurnedNight'>): Step =>
      $.evolve({ theme: night ? ('Night' as const) : ('Day' as const) }),
    ChoseWallpaperPicture: (
      $: Step,
      { files }: Of<'ChoseWallpaperPicture'>,
    ): Step => {
      const [file] = files
      return file === undefined ? $ : $.run(LoadPicture.make({ file }))
    },
    LoadedWallpaperPicture: (
      $: Step,
      { picture }: Of<'LoadedWallpaperPicture'>,
    ): Step =>
      change($.evolve({ wallpaper: picture }), { wallpaper: 'picture' }),
    FailedWallpaperPicture: (
      $: Step,
      { error }: Of<'FailedWallpaperPicture'>,
    ): Step => $.evolve({ notice: error }),
    LoadedChatLook: (
      $: Step,
      { chatId, themes, theme }: Of<'LoadedChatLook'>,
    ): Step =>
      $.evolve({
        chatLooks: ({ themes: known, ofChat }) => ({
          themes: { ...known, [chatId.slice(0, chatId.indexOf(':'))]: themes },
          ofChat: { ...ofChat, [chatId]: theme },
        }),
      }),
    ChoseChatTheme: ($: Step, { chatId, theme }: Of<'ChoseChatTheme'>): Step =>
      $.run(SetChatTheme.make({ chatId, theme })),
    FailedChatTheme: ($: Step, { error }: Of<'FailedChatTheme'>): Step =>
      $.evolve({ notice: error }),
  }
}

/** The day or night button: from then on by hand. */
export const byHand = (settings: Settings): Settings =>
  lookOf(settings).night === 'hand'
    ? settings
    : { ...settings, look: { ...lookOf(settings), night: 'hand' } }

// The style.

const accentStyle = (accent: string, mine: string): ReadonlyArray<string> => [
  `--tg-primary: ${accent}`,
  `--tg-selected: ${accent}`,
  `--tg-link: ${accent}`,
  `--tg-link-out: ${accent}`,
  `--tg-bubble-out: ${mine}`,
  `--tg-bubble-meta: color-mix(in srgb, ${accent} 60%, var(--tg-muted))`,
]

/** The chosen colours, as a style takes them; nothing for the usual ones. */
const colourStyle = (
  look: Look,
  style: string,
  at: 'day' | 'night',
): ReadonlyArray<string> => {
  const [accent, mine] = COLOURS[look.colour]?.[at].split(' ') ?? []
  return accent === undefined || mine === undefined
    ? []
    : style === USUAL_STYLE
      ? accentStyle(accent, mine)
      : accentIn(style, at, accent)
}

const css = (parts: ReadonlyArray<string>): string => parts.join('; ')

/** The root's style: what the person chose over the usual colours. */
export const lookStyle = (model: Model): string => {
  const look = lookOf(model.settings)
  const at = model.theme === 'Night' ? 'night' : 'day'
  const behind =
    look.wallpaper === 'picture' && model.wallpaper !== ''
      ? `url("${model.wallpaper}") center / cover fixed`
      : WALLPAPERS[look.wallpaper]?.[at]
  return css([
    ...(look.text === usualLook.text ? [] : [`--tg-text-size: ${look.text}px`]),
    ...colourStyle(look, knownStyle(look.style), at),
    ...(behind === undefined ? [] : [`background: ${behind}`]),
  ])
}

/** The style in use, as the page's `data-style` says it. */
export const styleNow = (model: Model): string =>
  knownStyle(lookOf(model.settings).style)

/** The style of the picker's sample: the chosen colours, in that style. */
export const sampleStyle = (model: Model, style: string): string =>
  css(
    colourStyle(
      lookOf(model.settings),
      style,
      model.theme === 'Night' ? 'night' : 'day',
    ),
  )

const isColour = (colour: string): boolean => /^#[0-9a-f]{6}$/iu.test(colour)

const blend = (colours: ReadonlyArray<string>): string | undefined => {
  const known = colours.filter(isColour)
  const [first] = known
  return first === undefined
    ? undefined
    : known.length === 1
      ? first
      : `linear-gradient(160deg, ${known.join(', ')})`
}

/** White or black, whichever is read better on a colour. */
export const readableOn = (colour: string): string => {
  const [red = 0, green = 0, blue = 0] = [1, 3, 5].map(at =>
    Number.parseInt(colour.slice(at, at + 2), 16),
  )
  return (red * 299 + green * 587 + blue * 114) / 1000 > 150
    ? '#222222'
    : '#ffffff'
}

/**
 * A chat's thread, in the look its network keeps for it. The network's
 * colours are checked: a page style is no place for what someone else sent.
 */
export const chatStyle = (model: Model, chatId: string): string => {
  const theme = (
    model.chatLooks.themes[chatId.slice(0, chatId.indexOf(':'))] ?? []
  ).find(({ id }) => id === model.chatLooks.ofChat[chatId])
  if (theme === undefined) {
    return ''
  }
  const colours: ThemeColours =
    model.theme === 'Night' ? theme.night : theme.day
  const mine = colours.mine.find(isColour)
  const behind = blend(colours.background)
  const style = styleNow(model)
  if (style !== USUAL_STYLE) {
    return css([
      ...(isColour(colours.accent) && mine !== undefined
        ? accentIn(
            style,
            model.theme === 'Night' ? 'night' : 'day',
            colours.accent,
            mine,
          )
        : []),
      ...(behind === undefined ? [] : [`background: ${behind}`]),
    ])
  }
  return css([
    ...(isColour(colours.accent) && mine !== undefined
      ? [
          ...accentStyle(colours.accent, mine),
          `--tg-bubble-out-text: ${readableOn(mine)}`,
          // On a bubble as strong as the accent, links and the time would
          // not be seen in it.
          ...(contrast(colours.accent, mine) < 2.5
            ? [
                `--tg-link-out: ${readableOn(mine)}`,
                `--tg-bubble-meta: color-mix(in srgb, ${readableOn(mine)} 75%, ${mine})`,
              ]
            : []),
        ]
      : []),
    ...(behind === undefined ? [] : [`background: ${behind}`]),
  ])
}

// The views.

const named = (
  pairs: Readonly<Record<string, Pair>>,
): ReadonlyArray<readonly [string, string]> =>
  Object.entries(pairs).map(([id, { name }]) => [id, t(name)] as const)

const hourField = (what: 'from' | 'until', label: string, look: Look, h: H) =>
  h.label.class('flex items-center justify-between gap-3 text-[15px]').children(
    label,
    h.input
      .class(
        'rounded-tg-field border-2 border-tg-border bg-tg-panel px-2 py-1.5 text-[15px] text-tg-text outline-none focus:border-tg-primary',
      )
      .attrs({ type: 'time' })
      .value(look[what])
      .on('change', ({ value }) => Message.ChoseLook({ what, value })),
  )

/** Settings' part for it. */
export const lookSettings = (model: Model, h: H) => {
  const look = lookOf(model.settings)
  const chosen = (what: Of<'ChoseLook'>['what']) => (value: string) =>
    Message.ChoseLook({ what, value })
  return h.section
    .key('look')
    .class('flex flex-col gap-2 px-3 py-2')
    .attrs({ 'aria-label': t('Look') })
    .children(
      panelHeading(t('Look'), h),
      stylePicker(model, h),
      panelSelect(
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
      look.night === 'hours' ? hourField('from', t('From'), look, h) : null,
      look.night === 'hours' ? hourField('until', t('Until'), look, h) : null,
      panelSelect(
        {
          label: t('Text size'),
          value: String(look.text),
          options: TEXT_SIZES.map(([size, name]) => [size, t(name)] as const),
        },
        value => Message.ChoseTextSize({ size: Number(value) }),
        h,
      ),
      panelSelect(
        {
          label: t('Colours'),
          value: look.colour,
          options: [['', t('Usual##colours')], ...named(COLOURS)],
        },
        chosen('colour'),
        h,
      ),
      panelSelect(
        {
          label: t('Background'),
          value: look.wallpaper,
          options: [
            ['', t('Plain')],
            ...named(WALLPAPERS),
            ...(model.wallpaper === ''
              ? []
              : [['picture', t('My picture')] as const]),
          ],
        },
        chosen('wallpaper'),
        h,
      ),
      h.label
        .class(
          'flex cursor-pointer items-center self-start rounded-tg-button px-3 py-2 text-[15px] font-semibold text-tg-primary focus-within:bg-tg-hover hover:bg-tg-hover',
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
      panelHint(t('Only on this device; nobody else sees it.'), h),
    )
}

/** A private chat's look, in its profile, where its network keeps one. */
export const chatThemeRow = (
  model: Model,
  chatId: string,
  h: H,
): View.Input<Message> => {
  const account = accountOfChat(model.accounts, chatId)
  const themes = model.chatLooks.themes[account?.id ?? ''] ?? []
  return account === undefined ||
    themes.length === 0 ||
    !can(account.network, 'chatThemes', model.reportedFeatures)
    ? null
    : h.div
        .key('chat-theme')
        .class('flex flex-col gap-1 border-t border-tg-border px-4 py-3')
        .children(
          panelSelect(
            {
              label: t('Chat theme'),
              value: model.chatLooks.ofChat[chatId] ?? '',
              options: [
                ['', t('Usual##chat theme')],
                ...themes.map(({ id, name }) => [id, name] as const),
              ],
            },
            theme => Message.ChoseChatTheme({ chatId, theme }),
            h,
          ),
          panelHint(t('Both of you see it.'), h),
        )
}
