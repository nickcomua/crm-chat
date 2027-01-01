import * as Effect from 'effect/Effect'
import * as Option from 'effect/Option'
import * as Queue from 'effect/Queue'
import * as Schedule from 'effect/Schedule'
import * as Schema from 'effect/Schema'
import * as Stream from 'effect/Stream'
import {
  Command,
  type Component,
  Mount,
  Subscription,
  type View,
} from 'effect/ui'
import type { Html } from 'effect/ui/html'

import type { ChatLine, LiveEvent } from './chatFace'
import { OpenLink } from './commands'
import { DIALOG, closeButton } from './dialogParts'
/**
 * Locations and live locations in the page. A message's place is a card,
 * drawn without a map; a tap opens the map (`map.ts`), with "Open in maps
 * app". The attach menu's Location opens a map to pick a point on: the pin
 * stands still and the map moves under it. The device is asked where it is
 * only when "My location" or a time to share live for is tapped. A live
 * location is shared for the time chosen, with a bar over the chat and a
 * card in the thread that both stop it.
 *
 * While one is shared the page moves it (`placesSubscriptions`); in the
 * Android app its service does, also in the background
 * (LiveShareService.kt). Schemas and pure rules are in `places.ts`.
 */
import type { Chat } from './generated/core'
import { type Model, isServerId, lineIn } from './main'
import { ShowMap } from './map'
import { Message } from './message'
import { accountOfChat, can, canInChat, networkOfChat } from './networks'
import {
  LIVE_TIMES,
  LivePoint,
  type Location,
  type LocationPicker,
  isLive,
  leftText,
  mapsLink,
  placeLine,
  placeTitle,
  pointText,
  sharesNow,
} from './places'
import {
  SHARING_STOPPED_EVENT,
  forgetSharesOf,
  liveShares,
  locateDevice,
  moveLiveLocation,
  pointOf,
  sendLocation,
  shareInBackground,
  sharesChanged,
  startLiveLocation,
  stopLiveLocation,
} from './placesCalls'
import { emojiText } from './richText'
import { desktopFailure, lineFrom } from './telegram'
import { whoIn } from './whoButton'
import { english, t } from './words'

type Step = Component.Step<Model, Message, never>
type Of<T extends Message['_tag']> = Extract<Message, { readonly _tag: T }>

/** What main.ts does with a sent message. */
export type PlacesSteps = {
  readonly sentLine: (step: Step, chatId: string, line: ChatLine) => Step
}

// Commands

/** Asks the device where it is: `seconds` for a live location, else 0. */
export const LocateDevice = Command.make(
  'LocateDevice',
  {
    args: {
      purpose: Schema.Literals(['Point', 'Live']),
      seconds: Schema.Number,
    },
  },
  ({ purpose, seconds }) =>
    Effect.tryPromise(() => locateDevice()).pipe(
      Effect.match({
        onSuccess: point => Message.LocatedDevice({ purpose, seconds, point }),
        onFailure: error =>
          Message.FailedLocate({ error: desktopFailure(error.cause) }),
      }),
    ),
)

export const SendLocation = Command.make(
  'SendLocation',
  {
    args: {
      accountId: Schema.String,
      chatId: Schema.String,
      latitude: Schema.Number,
      longitude: Schema.Number,
      title: Schema.String,
    },
  },
  ({ accountId, chatId, ...location }) =>
    Effect.tryPromise(() => sendLocation(accountId, chatId, location)).pipe(
      Effect.match({
        onSuccess: message =>
          Message.SentMessage({ id: chatId, line: lineFrom(message) }),
        onFailure: error =>
          Message.FailedAction({ error: desktopFailure(error.cause) }),
      }),
    ),
)

export const StartLive = Command.make(
  'StartLive',
  {
    args: {
      accountId: Schema.String,
      chatId: Schema.String,
      point: LivePoint,
      seconds: Schema.Number,
    },
  },
  ({ accountId, chatId, point, seconds }) =>
    Effect.tryPromise(() =>
      startLiveLocation(accountId, chatId, point, seconds),
    ).pipe(
      Effect.match({
        onSuccess: message =>
          Message.SharedLive({ accountId, chatId, line: lineFrom(message) }),
        onFailure: error =>
          Message.FailedAction({ error: desktopFailure(error.cause) }),
      }),
    ),
)

/** Moves every live location the device shares; one refused is over. */
export const MoveLive = Command.make(
  'MoveLive',
  {
    args: {
      accountId: Schema.String,
      point: LivePoint,
    },
  },
  ({ accountId, point }) =>
    Effect.tryPromise(async () => {
      // Asked anew: a message's id changes once it is sent.
      const shares = await liveShares(accountId)
      await Promise.allSettled(
        shares.map(share =>
          moveLiveLocation(accountId, share.chatId, share.messageId, point),
        ),
      )
      return shares
    }).pipe(
      Effect.match({
        onSuccess: shares => Message.LoadedShares({ accountId, shares }),
        onFailure: () => Message.CompletedQuietly(),
      }),
    ),
)

/** What the account shares now, after `wait` ms. */
export const LoadShares = Command.make(
  'LoadShares',
  { args: { accountId: Schema.String, wait: Schema.Number } },
  ({ accountId, wait }) =>
    Effect.sleep(wait).pipe(
      Effect.andThen(Effect.tryPromise(() => liveShares(accountId))),
      Effect.match({
        onSuccess: shares => Message.LoadedShares({ accountId, shares }),
        onFailure: () => Message.CompletedQuietly(),
      }),
    ),
)

export const StopLive = Command.make(
  'StopLive',
  {
    args: {
      accountId: Schema.String,
      chatId: Schema.String,
      messageId: Schema.String,
    },
  },
  ({ accountId, chatId, messageId }) =>
    Effect.tryPromise(async () => {
      await stopLiveLocation(accountId, chatId, messageId)
      return liveShares(accountId)
    }).pipe(
      Effect.match({
        onSuccess: shares => Message.LoadedShares({ accountId, shares }),
        onFailure: error =>
          Message.FailedStopLive({
            accountId,
            error: desktopFailure(error.cause),
          }),
      }),
    ),
)

/**
 * Tells the Android app's sharing service: go on, or look again; with no
 * network, that the account was logged out.
 */
export const TellService = Command.make(
  'TellService',
  {
    args: {
      network: Schema.String,
      accountId: Schema.String,
      sharing: Schema.Boolean,
    },
  },
  ({ network, accountId, sharing }) =>
    Effect.sync(() => {
      if (sharing) {
        shareInBackground(network, accountId)
      } else if (network === '') {
        forgetSharesOf(accountId)
      } else {
        sharesChanged()
      }
      return Message.CompletedQuietly()
    }),
)

const MAP_FAILED = english('The map could not be loaded. Check the connection.')

// Updates

const evolvePicker = (
  $: Step,
  change: (picker: LocationPicker) => LocationPicker,
): Step =>
  $.evolve({
    places: places => ({
      ...places,
      picker: Option.map(places.picker, change),
    }),
  })

const closePicker = ($: Step): Step =>
  $.evolve({ places: places => ({ ...places, picker: Option.none() }) })

/** The attach menu's Location: the map, over the open chat. */
export const openLocationPicker = ($: Step): Step =>
  Option.match($.model.maybeOpenChatId, {
    onNone: () => $,
    onSome: chatId =>
      $.evolve({
        places: places => ({
          ...places,
          picker: Option.some({
            chatId,
            point: Option.none(),
            here: Option.none(),
            flights: 0,
            locating: false,
            title: '',
            choosing: false,
            error: '',
          }),
        }),
      }),
  })

/** A place that came with a share, on the map to be sent or not. */
export const pickedLocation = (
  $: Step,
  chatId: string,
  {
    title,
    ...point
  }: {
    readonly latitude: number
    readonly longitude: number
    readonly title: string
  },
): Step =>
  $.evolve({
    places: places => ({
      ...places,
      picker: Option.some({
        chatId,
        point: Option.some(point),
        here: Option.none(),
        flights: 0,
        locating: false,
        title,
        choosing: false,
        error: '',
      }),
    }),
  })

/** Whether the chat's network shares live locations. */
const sharesLive = (model: Model, chatId: string): boolean =>
  canInChat(model, chatId, 'liveLocations')

const ownerOf = (model: Model, chatId: string): string =>
  accountOfChat(model.accounts, chatId)?.id ?? model.selectedAccountId

/** A live location in a loaded chat changed. */
const mapPlace = (
  $: Step,
  chatId: string,
  messageId: string,
  change: (place: Location) => Location,
): Step =>
  $.evolve({
    faces: faces =>
      faces.map(face =>
        face.id !== chatId
          ? face
          : {
              ...face,
              lines: face.lines.map(line =>
                line.id === messageId && line.location !== undefined
                  ? { ...line, location: change(line.location) }
                  : line,
              ),
            },
      ),
  })

/** The location messages' handlers, spread into `main.ts`'s update. */
export const placesUpdates = ({ sentLine }: PlacesSteps) => ({
  ClickedMyLocation: ($: Step): Step =>
    Option.isNone($.model.places.picker)
      ? $
      : evolvePicker($, picker => ({
          ...picker,
          locating: true,
          error: '',
        })).run(LocateDevice.make({ purpose: 'Point', seconds: 0 })),
  MovedMap: ($: Step, { latitude, longitude }: Of<'MovedMap'>): Step =>
    evolvePicker($, picker => ({
      ...picker,
      point: Option.some({ latitude, longitude }),
    })),
  FailedMap: ($: Step): Step =>
    $.evolve({ places: places => ({ ...places, mapFailed: true }) }),
  // Its element comes back, and with it another map.
  RetriedMap: ($: Step): Step =>
    $.evolve({ places: places => ({ ...places, mapFailed: false }) }),
  LocatedDevice: (
    $: Step,
    { purpose, seconds, point }: Of<'LocatedDevice'>,
  ): Step => {
    const picker = Option.getOrUndefined($.model.places.picker)
    // Closed meanwhile: nothing is sent, and nothing shared.
    if (picker === undefined) {
      return $
    }
    if (purpose === 'Point') {
      return evolvePicker($, current => ({
        ...current,
        here: Option.some(point),
        point: Option.some({
          latitude: point.latitude,
          longitude: point.longitude,
        }),
        flights: current.flights + 1,
        locating: false,
      }))
    }
    return closePicker($).run(
      StartLive.make({
        accountId: ownerOf($.model, picker.chatId),
        chatId: picker.chatId,
        point,
        seconds,
      }),
    )
  },
  FailedLocate: ($: Step, { error }: Of<'FailedLocate'>): Step =>
    evolvePicker($, picker => ({ ...picker, locating: false, error })),
  UpdatedPlaceTitle: ($: Step, { value }: Of<'UpdatedPlaceTitle'>): Step =>
    evolvePicker($, picker => ({ ...picker, title: value })),
  ClickedSendLocation: ($: Step): Step => {
    const { model } = $
    const picker = Option.getOrUndefined(model.places.picker)
    const point =
      picker === undefined ? undefined : Option.getOrUndefined(picker.point)
    if (picker === undefined || point === undefined) {
      return $
    }
    const next = closePicker($)
    return model.fixturePreview
      ? next
      : next.run(
          SendLocation.make({
            accountId: ownerOf(model, picker.chatId),
            chatId: picker.chatId,
            ...point,
            title: picker.title.trim(),
          }),
        )
  },
  ClickedLiveTimes: ($: Step): Step =>
    evolvePicker($, picker => ({ ...picker, choosing: !picker.choosing })),
  ClickedShareLive: ($: Step, { seconds }: Of<'ClickedShareLive'>): Step => {
    const picker = Option.getOrUndefined($.model.places.picker)
    return picker === undefined ||
      picker.locating ||
      !sharesLive($.model, picker.chatId)
      ? $
      : evolvePicker($, current => ({
          ...current,
          locating: true,
          choosing: false,
          error: '',
        })).run(LocateDevice.make({ purpose: 'Live', seconds }))
  },
  SharedLive: ($: Step, { accountId, chatId, line }: Of<'SharedLive'>): Step =>
    // The client lists it a moment after it is sent.
    sentLine($, chatId, line).run(LoadShares.make({ accountId, wait: 1_000 })),
  ClosedLocationPicker: closePicker,
  ClickedLocation: (
    $: Step,
    { chatId, messageId }: Of<'ClickedLocation'>,
  ): Step =>
    $.evolve({
      places: places => ({
        ...places,
        viewing: Option.some({ chatId, messageId }),
        mapFailed: false,
      }),
    }),
  ClosedLocationMap: ($: Step): Step =>
    $.evolve({ places: places => ({ ...places, viewing: Option.none() }) }),
  ClickedOpenInMaps: (
    $: Step,
    { chatId, messageId }: Of<'ClickedOpenInMaps'>,
  ): Step => {
    const place = lineIn($.model, chatId, messageId)?.location
    return place === undefined
      ? $
      : $.run(OpenLink.make({ url: mapsLink(place, $.model.androidApp) }))
  },
  MovedDevice: ($: Step, { point }: Of<'MovedDevice'>): Step =>
    $.run(
      ...[
        ...new Set(sharesNow($.model.places).map(share => share.accountId)),
      ].map(accountId => MoveLive.make({ accountId, point })),
    ),
  LoadedShares: ($: Step, { accountId, shares }: Of<'LoadedShares'>): Step => {
    const { model } = $
    const account = model.accounts.find(item => item.id === accountId)
    const before = model.places.shares[accountId] ?? []
    // The account was logged out meanwhile.
    if (account === undefined) {
      return $
    }
    const next = $.evolve({
      places: places => ({
        ...places,
        shares: { ...places.shares, [accountId]: shares },
      }),
    })
    return model.androidApp && (shares.length > 0 || before.length > 0)
      ? next.run(
          TellService.make({
            network: account.network,
            accountId,
            sharing: shares.length > 0,
          }),
        )
      : next
  },
  ClickedStopLive: (
    $: Step,
    { chatId, messageId }: Of<'ClickedStopLive'>,
  ): Step => {
    const accountId = ownerOf($.model, chatId)
    const next = mapPlace(
      $.evolve({
        places: places => ({
          ...places,
          shares: {
            ...places.shares,
            [accountId]: (places.shares[accountId] ?? []).filter(
              share => share.chatId !== chatId || share.messageId !== messageId,
            ),
          },
        }),
      }),
      chatId,
      messageId,
      place =>
        place.live === undefined
          ? place
          : { ...place, live: { ...place.live, stopped: true } },
    )
    return $.model.fixturePreview
      ? next
      : next.run(StopLive.make({ accountId, chatId, messageId }))
  },
  // Still shared, then: the bar comes back with why.
  FailedStopLive: ($: Step, { accountId, error }: Of<'FailedStopLive'>): Step =>
    $.evolve({ notice: t('Could not stop sharing: {error}', { error }) }).run(
      LoadShares.make({ accountId, wait: 0 }),
    ),
  TickedPlaces: ($: Step, { now }: Of<'TickedPlaces'>): Step =>
    $.evolve({ places: places => ({ ...places, now }) }),
  StoppedSharing: ($: Step): Step =>
    $.run(
      ...Object.keys($.model.places.shares).map(accountId =>
        LoadShares.make({ accountId, wait: 0 }),
      ),
    ),
})

/**
 * Applies a live change's place before the page's own handling, and asks
 * what the account shares once it is connected: a live location goes on
 * after the app was closed and opened within its time.
 */
export const applyPlacesLive = (
  step: Step,
  accountId: string,
  event: LiveEvent,
): Step => {
  if (event._tag === 'Location') {
    const { chatId, messageId, location } = event
    return mapPlace(step, chatId, messageId, () => location)
  }
  const network = step.model.accounts.find(
    account => account.id === accountId,
  )?.network
  return event._tag === 'Connection' &&
    event.state === 'Ready' &&
    network !== undefined &&
    can(network, 'liveLocations', step.model.reportedFeatures)
    ? step.run(LoadShares.make({ accountId, wait: 2_000 }))
    : step
}

/** The account is logged out: nothing of it is shared any more. */
export const forgetShares = (step: Step, accountId: string): Step => {
  const { [accountId]: gone, ...shares } = step.model.places.shares
  const next = step.evolve({ places: places => ({ ...places, shares }) })
  return step.model.androidApp && gone !== undefined
    ? next.run(TellService.make({ network: '', accountId, sharing: false }))
    : next
}

/** What Android's Back closes: the map, or the point being picked. */
export const placesBack = (model: Model): Option.Option<Message> =>
  Option.isSome(model.places.viewing)
    ? Option.some(Message.ClosedLocationMap())
    : Option.exists(model.places.picker, picker =>
          Option.contains(model.maybeOpenChatId, picker.chatId),
        )
      ? Option.some(Message.ClosedLocationPicker())
      : Option.none()

// Subscriptions

// How often a live location moves at most, and its clock ticks.
const MOVE_EVERY_MS = 10_000
const CLOCK_EVERY = '15 seconds'

const openLines = (model: Model): ReadonlyArray<ChatLine> =>
  Option.match(model.maybeOpenChatId, {
    onNone: () => [],
    onSome: chatId => model.faces.find(face => face.id === chatId)?.lines ?? [],
  })

const now = () => Math.floor(Date.now() / 1000)

export const placesSubscriptions = (model: Model) => {
  const sharing = sharesNow(model.places).length > 0
  const ticking =
    sharing ||
    openLines(model).some(
      line =>
        line.location?.live !== undefined &&
        isLive(line.location, model.places.now),
    )
  return [
    ...(ticking
      ? [
          Subscription.make('places-clock', 'now', () =>
            Stream.fromEffectSchedule(
              Effect.sync(() => Message.TickedPlaces({ now: now() })),
              Schedule.spaced(CLOCK_EVERY),
            ),
          ),
        ]
      : []),
    ...(sharing && !model.fixturePreview
      ? [
          model.androidApp
            ? Subscription.make('places-service', 'stopped', () =>
                Stream.callback<Message>(
                  Effect.fnUntraced(function* (queue) {
                    const stopped = () =>
                      Queue.offerUnsafe(queue, Message.StoppedSharing())
                    yield* Effect.acquireRelease(
                      Effect.sync(() =>
                        document.addEventListener(
                          SHARING_STOPPED_EVENT,
                          stopped,
                        ),
                      ),
                      () =>
                        Effect.sync(() =>
                          document.removeEventListener(
                            SHARING_STOPPED_EVENT,
                            stopped,
                          ),
                        ),
                    )
                  }),
                ),
              )
            : Subscription.make('places-device', 'watch', () =>
                Stream.callback<Message>(
                  Effect.fnUntraced(function* (queue) {
                    let last = 0
                    yield* Effect.acquireRelease(
                      Effect.sync(() =>
                        navigator.geolocation.watchPosition(
                          position => {
                            const at = Date.now()
                            if (at - last >= MOVE_EVERY_MS) {
                              last = at
                              Queue.offerUnsafe(
                                queue,
                                Message.MovedDevice({
                                  point: pointOf(position),
                                }),
                              )
                            }
                          },
                          // Not known now; the last point stays.
                          () => undefined,
                          { enableHighAccuracy: true },
                        ),
                      ),
                      watch =>
                        Effect.sync(() =>
                          navigator.geolocation.clearWatch(watch),
                        ),
                    )
                  }),
                ),
              ),
        ]
      : []),
  ]
}

// Views

const icon = (h: Html.H<Message>, d: string, className = 'size-5') =>
  h.svg
    .class(className)
    .attrs({
      viewBox: '0 0 24 24',
      fill: 'none',
      stroke: 'currentColor',
      'stroke-width': '1.8',
      'stroke-linecap': 'round',
      'stroke-linejoin': 'round',
      'aria-hidden': 'true',
    })
    .children(h.path.attr('d', d))

/** The attach menu's Location, and the pin on a card. */
export const locationIcon = (h: Html.H<Message>, className = 'size-5') =>
  icon(
    h,
    'M12 21.5s7-6.6 7-12a7 7 0 1 0-14 0c0 5.4 7 12 7 12zM12 12a2.5 2.5 0 1 0 0-5 2.5 2.5 0 0 0 0 5z',
    className,
  )
const hereIcon = (h: Html.H<Message>) =>
  icon(
    h,
    'M12 18.5a6.5 6.5 0 1 0 0-13 6.5 6.5 0 0 0 0 13zM12 2.5v3M12 18.5v3M2.5 12h3M18.5 12h3',
  )
const liveIcon = (h: Html.H<Message>, className = 'size-5') =>
  icon(
    h,
    'M12 13.5a1.5 1.5 0 1 0 0-3 1.5 1.5 0 0 0 0 3zM8.2 15.8a5.4 5.4 0 0 1 0-7.6M15.8 8.2a5.4 5.4 0 0 1 0 7.6M5.4 18.6a9.3 9.3 0 0 1 0-13.2M18.6 5.4a9.3 9.3 0 0 1 0 13.2',
    className,
  )

/** A place's picture on its card: streets drawn here, not a map loaded. */
const drawnMap = (live: boolean, h: Html.H<Message>) =>
  h.span
    .class(
      'relative flex h-[7rem] w-full items-center justify-center overflow-hidden rounded-tg-thumb bg-[#dfe9dc]',
    )
    .attr('aria-hidden', 'true')
    .children(
      h.svg
        .class('absolute inset-0 size-full')
        .attrs({
          viewBox: '0 0 280 112',
          preserveAspectRatio: 'xMidYMid slice',
          fill: 'none',
          stroke: '#fff',
          'stroke-width': '7',
        })
        .children(
          h.path.attrs({
            d: 'M196 -6 C186 40 236 66 292 70 L292 -6z',
            fill: '#b5d9ee',
            stroke: 'none',
          }),
          h.path.attr(
            'd',
            'M-8 34 C60 18 120 58 288 92M52 -8 L84 120M146 -8 C136 40 150 70 138 120M-8 88 L112 74',
          ),
        ),
      h.span
        .class(
          `relative mb-5 flex size-10 items-center justify-center rounded-tg-round text-white shadow-[0_2px_6px_rgba(0,0,0,0.35)] ${live ? 'bg-[#31b545]' : 'bg-[#3390ec]'}`,
        )
        .children(live ? liveIcon(h) : locationIcon(h)),
    )

/** This account shares this live location from here, now. */
const sharedHere = (model: Model, chatId: string, messageId: string): boolean =>
  sharesNow(model.places).some(
    share => share.chatId === chatId && share.messageId === messageId,
  )

/** A message's place, inside its bubble. */
export const locationView = (
  model: Model,
  chatId: string,
  line: ChatLine,
  place: Location,
  h: Html.H<Message>,
): View.Input<Message> => {
  const messageId = line.id ?? ''
  const live = place.live !== undefined && isLive(place, model.places.now)
  const title = placeTitle(place)
  const below = placeLine(place, model.places.now)
  return h.div
    .class('tg-location flex w-[min(17.5rem,68vw)] flex-col gap-1 pt-0.5')
    .attrs({
      role: 'group',
      'aria-label': title,
      ...(place.live === undefined ? {} : { 'data-live': String(live) }),
    })
    .children(
      h.button
        .class(
          'flex w-full cursor-pointer flex-col gap-1.5 border-0 bg-transparent p-0 text-left text-inherit',
        )
        .attrs({
          type: 'button',
          'aria-label': t('Show on the map: {title}', { title }),
        })
        .on('click', Message.ClickedLocation({ chatId, messageId }))
        .children(
          drawnMap(live, h),
          h.span
            .class('px-0.5')
            .children(
              h.span
                .class(
                  'block text-[15px] font-semibold leading-[1.3] [overflow-wrap:anywhere]',
                )
                .children(...emojiText(title, h)),
              h.span
                .class(
                  'tg-location-line block text-[13px] text-tg-muted group-[.bubble-out]/bubble:text-tg-bubble-meta [overflow-wrap:anywhere]',
                )
                .children(...emojiText(below, h)),
            ),
        ),
      line.mine && live && sharedHere(model, chatId, messageId)
        ? stopButton(chatId, messageId, h)
        : null,
    )
}

const stopButton = (chatId: string, messageId: string, h: Html.H<Message>) =>
  h.button
    .key('stop')
    .class(
      'cursor-pointer rounded-tg-button border-0 bg-transparent py-1.5 text-[14px] font-semibold text-tg-danger group-[.bubble-out]/bubble:text-[color:var(--tg-bubble-out-text,var(--tg-bubble-text))] hover:bg-tg-hover pointer-coarse:min-h-11',
    )
    .attrs({ type: 'button' })
    .on('click', Message.ClickedStopLive({ chatId, messageId }))
    .children(t('Stop sharing'))

/**
 * Over the thread while this device shares its position in the chat: how
 * long still, and Stop. The chat list has one for every chat (`sharingList`).
 */
export const sharingBar = (model: Model, chat: Chat, h: Html.H<Message>) => {
  const shares = sharesNow(model.places).filter(
    share => share.chatId === chat.id,
  )
  return shares.length === 0
    ? null
    : h.div
        .class(
          'tg-sharing relative z-20 mx-auto mt-1 flex w-[calc(100%-1rem)] max-w-(--tg-column) flex-col rounded-tg-bar bg-tg-panel text-tg-text shadow-tg-edge md:w-[calc(100%-2rem)]',
        )
        .attrs({
          role: 'status',
          'aria-label': t('Sharing your live location'),
          'data-no-swipe': '',
        })
        .children(...shares.map(share => sharingRow(model, chat, share, h)))
}

/** One live location shared: where, how long still, and Stop. */
const sharingRow = (
  model: Model,
  chat: Chat | undefined,
  share: ReturnType<typeof sharesNow>[number],
  h: Html.H<Message>,
) => {
  const { chatId, messageId, until } = share
  const title =
    chatId === chat?.id
      ? t('this chat')
      : (accountOfChat(model.accounts, chatId)?.chats.find(
          item => item.id === chatId,
        )?.title ?? t('a chat'))
  return h.div
    .key(`${chatId}/${messageId}`)
    .class('flex items-center gap-2.5 px-3 py-1.5')
    .children(
      h.span
        .class('flex shrink-0 animate-pulse text-[#31b545]')
        .children(liveIcon(h)),
      h.span
        .class('min-w-0 flex-1')
        .children(
          h.span
            .class('block truncate text-[14px] font-semibold')
            .children(
              ...whoIn(
                t('Live location in {chat}', { chat: title }),
                chatId === chat?.id
                  ? []
                  : [{ id: `chat:${chatId}`, name: title }],
                h,
              ),
            ),
          h.span
            .class('block text-[13px] text-tg-muted')
            .children(leftText(until, model.places.now)),
        ),
      h.button
        .class(
          'shrink-0 cursor-pointer rounded-tg-button border-0 bg-transparent px-2.5 py-1.5 text-[14px] font-semibold text-tg-danger hover:bg-tg-hover',
        )
        .attrs({
          type: 'button',
          'aria-label': t('Stop sharing your live location in {chat}', {
            chat: title,
          }),
        })
        .on('click', Message.ClickedStopLive({ chatId, messageId }))
        .children(t('Stop')),
    )
}

/** Over the chat list, so it is seen with no chat open. */
export const sharingList = (model: Model, h: Html.H<Message>) => {
  const shares = sharesNow(model.places)
  return shares.length === 0
    ? null
    : h.div
        .key('sharing-list')
        .class('tg-sharing-list shrink-0 border-b border-tg-border')
        .attrs({ role: 'status', 'aria-label': t('Live locations you share') })
        .children(
          ...shares.map(share => sharingRow(model, undefined, share, h)),
        )
}

/** Where the map would be: why it is not, and another try. */
const noMap = (h: Html.H<Message>) =>
  h.div
    .key('no-map')
    .class(
      'flex size-full flex-col items-center justify-center gap-2 bg-tg-hover px-6 text-center',
    )
    .children(
      h.p
        .class('m-0 text-[15px] text-tg-text')
        .attr('role', 'alert')
        .children(t(MAP_FAILED)),
      h.button
        .class(DIALOG.button)
        .attrs({ type: 'button' })
        .on('click', Message.RetriedMap())
        .children(t('Try again')),
    )

const mapClass = 'tg-map relative h-[min(24rem,50dvh)] w-full bg-[#e8e6e0]'
const rowButton =
  'flex w-full cursor-pointer items-center gap-3 rounded-tg-item border-0 bg-transparent px-2 py-2 text-left text-[15px] text-tg-text hover:bg-tg-hover disabled:cursor-default disabled:opacity-50'

const dialogHead = (title: string, close: Message, h: Html.H<Message>) =>
  h.div
    .class(DIALOG.listHead)
    .children(
      h.h2.class(DIALOG.title).children(...emojiText(title, h)),
      closeButton(t('Close'), close, h),
    )

/** The point's own label in a list row, with a round icon before it. */
const rowLabel = (
  mark: View.Input<Message>,
  tone: string,
  title: string,
  below: string,
  h: Html.H<Message>,
) => [
  h.span
    .class(
      `flex size-9 shrink-0 items-center justify-center rounded-tg-round text-white ${tone}`,
    )
    .children(mark),
  h.span
    .class('min-w-0 flex-1')
    .children(
      h.span.class('block font-semibold').children(title),
      below === ''
        ? null
        : h.span
            .class('block truncate text-[13px] text-tg-muted')
            .children(below),
    ),
]

/** The map to pick a point on, over the open chat. */
export const locationPicker = (model: Model, h: Html.H<Message>) => {
  const picker = Option.getOrUndefined(model.places.picker)
  if (
    picker === undefined ||
    !Option.contains(model.maybeOpenChatId, picker.chatId)
  ) {
    return null
  }
  const here = Option.getOrUndefined(picker.here)
  const point = Option.getOrUndefined(picker.point)
  return h.div.class(DIALOG.backdrop).children(
    h.div
      .class(DIALOG.map)
      .attrs({
        role: 'dialog',
        'aria-modal': 'true',
        'aria-label': t('Send location'),
      })
      .children(
        dialogHead(t('Send location'), Message.ClosedLocationPicker(), h),
        h.div.class(mapClass).children(
          model.places.mapFailed
            ? noMap(h)
            : h.div
                .key('map')
                // Not `absolute`: MapLibre's own style makes it `relative`.
                .class('size-full')
                .onMount(
                  ShowMap({
                    latitude: here?.latitude ?? 25,
                    longitude: here?.longitude ?? 10,
                    zoom: here === undefined ? 1 : 15,
                    pick: true,
                    flights: picker.flights,
                  }).pipe(
                    Mount.map(event =>
                      event.kind === 'failed'
                        ? Message.FailedMap()
                        : Message.MovedMap({
                            latitude: event.latitude,
                            longitude: event.longitude,
                          }),
                    ),
                  ),
                ),
          // Its tip on the map's middle.
          model.places.mapFailed
            ? null
            : h.span
                .key('pin')
                .class(
                  'pointer-events-none absolute top-1/2 left-1/2 flex -translate-x-1/2 -translate-y-full text-[#e53935] drop-shadow-[0_2px_2px_rgba(0,0,0,0.35)]',
                )
                .attr('aria-hidden', 'true')
                .children(locationIcon(h, 'size-10 fill-white')),
          h.button
            .key('here')
            .class(
              'absolute right-3 bottom-9 flex size-10 cursor-pointer items-center justify-center rounded-tg-round border-0 bg-tg-panel p-0 text-tg-primary shadow-[0_1px_4px_rgba(0,0,0,0.35)] disabled:opacity-60',
            )
            .attrs({ type: 'button', 'aria-label': t('My location') })
            .disabled(picker.locating)
            .on('click', Message.ClickedMyLocation())
            .children(hereIcon(h)),
        ),
        h.div.class('flex flex-col gap-1 overflow-y-auto p-2').children(
          picker.error === ''
            ? null
            : h.p
                .key('error')
                .class('m-0 px-2 py-1 text-[14px] text-tg-danger')
                .attr('role', 'alert')
                .children(picker.error),
          picker.locating
            ? h.p
                .key('locating')
                .class('m-0 px-2 py-1 text-[14px] text-tg-muted')
                .attr('role', 'status')
                .children(t('Finding where you are…'))
            : null,
          h.input
            .key('title')
            .class(
              'mx-1 mb-1 min-w-0 rounded-tg-field border-2 border-tg-border bg-transparent px-3 py-1.5 text-[16px] text-tg-text outline-none placeholder:text-tg-muted focus:border-tg-primary',
            )
            .attrs({
              type: 'text',
              placeholder: t('Name of the place (optional)'),
              'aria-label': t('Name of the place'),
              maxlength: '64',
            })
            .value(picker.title)
            .on('input', ({ value }) => Message.UpdatedPlaceTitle({ value })),
          h.button
            .key('send')
            .class(rowButton)
            .attrs({ type: 'button', 'aria-label': t('Send this location') })
            .disabled(point === undefined)
            .on('click', Message.ClickedSendLocation())
            .children(
              ...rowLabel(
                locationIcon(h),
                'bg-[#3390ec]',
                t('Send this location'),
                point === undefined
                  ? t('Move the map, or tap the target for where you are')
                  : pointText(point),
                h,
              ),
            ),
          sharesLive(model, picker.chatId)
            ? h.button
                .key('live')
                .class(rowButton)
                .attrs({
                  type: 'button',
                  'aria-label': t('Share live location'),
                  'aria-expanded': picker.choosing ? 'true' : 'false',
                })
                .disabled(picker.locating)
                .on('click', Message.ClickedLiveTimes())
                .children(
                  ...rowLabel(
                    liveIcon(h),
                    'bg-[#31b545]',
                    t('Share live location…'),
                    t('Updates as you move, until its time ends'),
                    h,
                  ),
                )
            : null,
          picker.choosing
            ? h.div
                .key('times')
                .class('flex gap-1.5 px-2 pb-1')
                .attrs({ role: 'group', 'aria-label': t('Share for') })
                .children(
                  ...LIVE_TIMES.map(([seconds, label]) =>
                    h.button
                      .key(label)
                      .class(
                        'min-w-0 flex-1 cursor-pointer rounded-tg-button border-0 bg-tg-hover px-2 py-2 text-[14px] font-semibold text-tg-primary',
                      )
                      .attrs({
                        type: 'button',
                        'aria-label': t('Share for {time}', { time: t(label) }),
                      })
                      .on('click', Message.ClickedShareLive({ seconds }))
                      .children(t(label)),
                  ),
                )
            : null,
        ),
      ),
  )
}

/** The map a card opens: the place, and what can be done with it. */
export const locationMap = (model: Model, h: Html.H<Message>) => {
  const viewing = Option.getOrUndefined(model.places.viewing)
  if (viewing === undefined) {
    return null
  }
  const { chatId, messageId } = viewing
  const line = lineIn(model, chatId, messageId)
  const place = line?.location
  if (line === undefined || place === undefined) {
    return null
  }
  const sent =
    model.fixturePreview || isServerId(messageId, networkOfChat(model, chatId))
  return h.div.class(DIALOG.backdrop).children(
    h.div
      .class(DIALOG.map)
      .attrs({
        role: 'dialog',
        'aria-modal': 'true',
        'aria-label': placeTitle(place),
      })
      .children(
        dialogHead(placeTitle(place), Message.ClosedLocationMap(), h),
        h.div.class(mapClass).children(
          model.places.mapFailed
            ? noMap(h)
            : h.div
                .key('map')
                // Not `absolute`: MapLibre's own style makes it `relative`.
                .class('size-full')
                .onMount(
                  ShowMap({
                    latitude: place.latitude,
                    longitude: place.longitude,
                    zoom: 15,
                    pick: false,
                    flights: 0,
                  }).pipe(Mount.map(() => Message.FailedMap())),
                ),
        ),
        h.div.class('flex flex-col gap-1 overflow-y-auto p-2').children(
          h.p
            .key('line')
            .class('m-0 px-2 py-1 text-[14px] text-tg-muted')
            .children(...emojiText(placeLine(place, model.places.now), h)),
          h.button
            .key('maps')
            .class(rowButton)
            .attrs({ type: 'button', 'aria-label': t('Open in maps app') })
            .on('click', Message.ClickedOpenInMaps({ chatId, messageId }))
            .children(
              ...rowLabel(
                locationIcon(h),
                'bg-[#3390ec]',
                t('Open in maps app'),
                pointText(place),
                h,
              ),
            ),
          sent && line.mine && sharedHere(model, chatId, messageId)
            ? stopButton(chatId, messageId, h)
            : null,
        ),
      ),
  )
}
