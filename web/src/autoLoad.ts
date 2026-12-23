/**
 * What a chat loads by itself, before any tap: photos and GIFs, always, not
 * on mobile data, or never. What is not loaded shows its small blurred
 * preview and loads with a tap; videos, voice messages and files always wait
 * for one. This app's own setting, for every network.
 */
import * as Effect from 'effect/Effect'
import * as Stream from 'effect/Stream'
import { Subscription } from 'effect/ui'
import type { Html } from 'effect/ui/html'

import { type AutoLoad, LoadsWhen } from './autoLoadSchema'
import type { Model, Settings } from './main'
import { Message } from './message'
import { panelHint, panelSelect } from './panelParts'
import { english, t } from './words'

const usual: AutoLoad = { photos: 'always', gifs: 'always' }

/** What may load by itself now. */
export type Loads = { readonly photos: boolean; readonly gifs: boolean }

export const loadsNow = (model: {
  readonly settings: Settings
  readonly mobileData: boolean
}): Loads => {
  const { photos, gifs } = model.settings.autoLoad ?? usual
  const now = (when: LoadsWhen) =>
    when === 'always' || (when === 'unmetered' && !model.mobileData)
  return { photos: now(photos), gifs: now(gifs) }
}

/** The settings with one of them chosen. */
export const choseAutoLoad = (
  settings: Settings,
  what: keyof AutoLoad,
  when: LoadsWhen,
): Settings => ({
  ...settings,
  autoLoad: { ...(settings.autoLoad ?? usual), [what]: when },
})

/**
 * The browser's word on the connection, where it has one (Android). Data
 * saving counts as mobile data: the person asked for less.
 */
const connectionOf = (view: Window): EventTarget | undefined => {
  const found: unknown = Reflect.get(view.navigator, 'connection')
  return found instanceof EventTarget ? found : undefined
}

const isMobile = (connection: EventTarget): boolean =>
  Reflect.get(connection, 'type') === 'cellular' ||
  Reflect.get(connection, 'saveData') === true

export const mobileDataSubscription = Subscription.make(
  'mobile-data',
  'device',
  () => {
    const connection = connectionOf(window)
    return connection === undefined
      ? Stream.empty
      : Stream.concat(
          Stream.fromEffect(Effect.sync(() => isMobile(connection))),
          Stream.map(Stream.fromEventListener(connection, 'change'), () =>
            isMobile(connection),
          ),
        ).pipe(Stream.map(mobile => Message.ChangedMobileData({ mobile })))
  },
)

const options: ReadonlyArray<readonly [LoadsWhen, string]> = [
  ['always', english('Always')],
  ['unmetered', english('Not on mobile data')],
  ['never', english('Never')],
]

/** Settings' rows for it. */
export const autoLoadSettings = (model: Model, h: Html.H<Message>) => {
  const chosen = model.settings.autoLoad ?? usual
  const row = (what: keyof AutoLoad, label: string) =>
    panelSelect(
      {
        label,
        value: chosen[what],
        options: options.map(([when, name]) => [when, t(name)] as const),
      },
      value =>
        Message.ChoseAutoLoad({
          what,
          when: LoadsWhen.literals.find(when => when === value) ?? 'always',
        }),
      h,
    )
  return h.div
    .key('auto-load')
    .class('flex flex-col gap-2 px-3 py-2')
    .children(
      row('photos', t('Load photos by themselves')),
      row('gifs', t('Load GIFs by themselves')),
      panelHint(t('Everything else loads when you tap it.'), h),
    )
}
