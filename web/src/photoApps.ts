/**
 * Android only: a photo or video out of another app's own picker, beside the
 * phone's: Google Photos, whose cloud Android's picker often does not show,
 * by a button of its own, and any other through "More apps" (PhotoApps.kt).
 * What is picked goes where the page's own file input would have put it.
 */
import * as Effect from 'effect/Effect'
import * as Option from 'effect/Option'
import * as Schema from 'effect/Schema'
import * as Stream from 'effect/Stream'
import { Command, type Component, Subscription } from 'effect/ui'
import type { Html } from 'effect/ui/html'

import { DIALOG } from './dialogParts'
import { photoIcon } from './icons'
import {
  app,
  failedCount,
  filesLine,
  filesRead,
  incomingOf,
  incomingProgress,
  isReading,
  readAgain,
  readOn,
} from './incoming'
import type { Incoming } from './incomingSchema'
import type { Model } from './main'
import { MENU_ITEM, menuLabel } from './menuParts'
import { Message } from './message'
import { accountOfChat } from './networks'
import {
  PhotoApps,
  PhotoPurpose,
  type Picked,
  PickedAbout,
} from './photoAppsSchema'
import { t } from './words'

type H = Html.H<Message>
type Step = Component.Step<Model, Message, never>
type Of<T extends Message['_tag']> = Extract<Message, { readonly _tag: T }>

/** Something was picked in a photo app (MainActivity.kt). */
export const PICKED_EVENT = 'crm:picked'

const LoadPhotoApps = Effect.sync(() =>
  Option.match(
    Schema.decodeUnknownOption(Schema.fromJsonString(PhotoApps))(
      app('photoApps'),
    ),
    {
      onNone: () => Message.CompletedQuietly(),
      onSome: photoApps => Message.LoadedPhotoApps({ photoApps }),
    },
  ),
)

const asJson = Schema.encodeSync(Schema.fromJsonString(PhotoPurpose))

export const OpenPhotoApp = Command.make(
  'OpenPhotoApp',
  { args: { component: Schema.String, purpose: PhotoPurpose } },
  ({ component, purpose }) =>
    Effect.sync(() => {
      app(
        'openPhotoApp',
        component,
        // One picture is one picture everywhere but in a chat.
        purpose._tag === 'Message',
        ['Message', 'Replace', 'Story'].includes(purpose._tag),
        asJson(purpose),
      )
      return Message.CompletedQuietly()
    }),
)

/** Takes what was picked; `done`: the pick the page is done with. */
export const TakePicked = Command.make(
  'TakePicked',
  { args: { done: Schema.optional(Schema.String) } },
  ({ done }) =>
    Effect.sync(() => {
      if (done !== undefined) {
        app('doneIncoming', done)
      }
      return Option.match(
        Schema.decodeUnknownOption(Schema.fromJsonString(PickedAbout))(
          app('takePicked'),
        ),
        {
          onNone: () => Message.CompletedQuietly(),
          onSome: about => Message.GotPicked(about),
        },
      )
    }),
)

const messageFor = (
  purpose: PhotoPurpose,
  files: ReadonlyArray<File>,
): Message => {
  switch (purpose._tag) {
    case 'Message':
      return Message.ChoseAttachment({ files })
    case 'Replace':
      return Message.ChoseReplacement({
        chatId: purpose.chatId,
        messageId: purpose.messageId,
        files,
      })
    case 'OwnPhoto':
      return Message.ChoseOwnPhoto({ files })
    case 'Story':
      return Message.ChoseStoryFile({ files })
    case 'Room':
      return Message.ChoseRoomPhoto({ files })
    case 'Wallpaper':
      return Message.ChoseWallpaperPicture({ files })
    case 'Poll':
      return Message.ChosePollPhoto({ index: purpose.index, files })
  }
}

/** The files, as if this page's own input had them. */
export const HandOver = Command.make(
  'HandOver',
  {
    args: {
      purpose: PhotoPurpose,
      files: Schema.Array(Schema.instanceOf(File)),
    },
  },
  ({ purpose, files }) => Effect.sync(() => messageFor(purpose, files)),
)

export type PhotoAppSteps = {
  readonly openChat: ($: Step, chatId: string) => Step
}

const finish = ($: Step, id: string): Step =>
  $.evolve({ pickedIn: Option.none() }).run(TakePicked.make({ done: id }))

const handOver = ($: Step, picked: Picked, steps: PhotoAppSteps): Step => {
  const { purpose, incoming, id } = picked
  const files = filesRead(incoming)
  const done = finish($, id)
  if (files.length === 0) {
    return done
  }
  // The page may have been loaded again meanwhile, with no chat open.
  const there =
    purpose._tag === 'Message' &&
    !Option.contains($.model.maybeOpenChatId, purpose.chatId)
      ? accountOfChat($.model.accounts, purpose.chatId) === undefined
        ? undefined
        : steps.openChat(done, purpose.chatId)
      : done
  return there === undefined
    ? done
    : there.run(HandOver.make({ purpose, files }))
}

/** Another look at a picked file brought something. */
export const pickedCameIn = (
  $: Step,
  incoming: Incoming,
  steps: PhotoAppSteps,
): Step => {
  const picked = Option.getOrUndefined($.model.pickedIn)
  if (picked === undefined) {
    return $
  }
  const now = { ...picked, incoming }
  return isReading(incoming)
    ? $.evolve({ pickedIn: Option.some(now) }).run(...readOn(incoming))
    : failedCount(incoming) > 0
      ? $.evolve({ pickedIn: Option.some(now) })
      : handOver($, now, steps)
}

export const photoAppUpdates = (steps: PhotoAppSteps) => ({
  LoadedPhotoApps: ($: Step, { photoApps }: Of<'LoadedPhotoApps'>): Step =>
    $.evolve({ photoApps }),
  ClickedPhotoApp: (
    $: Step,
    { component, purpose }: Of<'ClickedPhotoApp'>,
  ): Step =>
    $.evolve({
      attachMenu: Option.none(),
      ...(purpose._tag === 'Replace' ? { messageMenu: Option.none() } : {}),
    }).run(OpenPhotoApp.make({ component, purpose })),
  PickedIn: ($: Step): Step => $.run(TakePicked.make({})),
  GotPicked: (
    $: Step,
    { id, purpose, files, over, refused }: Of<'GotPicked'>,
  ): Step => {
    if (Option.exists($.model.pickedIn, picked => picked.id === id)) {
      return $
    }
    if (files.length === 0) {
      return finish($, id).evolve({
        notice:
          refused > 0
            ? t('{files} could not be read.', { files: filesLine(refused) })
            : t('This app could not be opened'),
      })
    }
    const incoming = incomingOf(id, files)
    return $.evolve({
      pickedIn: Option.some({ id, purpose, incoming }),
      ...(over > 0
        ? {
            notice: t(
              'Only the first {files} are taken; {over} more were picked.',
              { files: filesLine(files.length), over },
            ),
          }
        : {}),
    }).run(...readOn(incoming))
  },
  ClickedReadPickedAgain: ($: Step): Step =>
    Option.match($.model.pickedIn, {
      onNone: () => $,
      onSome: picked => {
        const incoming = readAgain(picked.incoming)
        return $.evolve({
          pickedIn: Option.some({ ...picked, incoming }),
        }).run(...readOn(incoming))
      },
    }),
  ClickedWithoutUnread: ($: Step): Step =>
    Option.match($.model.pickedIn, {
      onNone: () => $,
      onSome: picked => handOver($, picked, steps),
    }),
  ClosedPicked: ($: Step): Step =>
    Option.match($.model.pickedIn, {
      onNone: () => $,
      onSome: ({ id }) => finish($, id),
    }),
})

/** Which photo apps there are, whenever the app comes back to the screen (one
 *  may be new), and what was picked before this page was loaded. */
export const photoAppSubscriptions = (ready: boolean, model: Model) =>
  !model.androidApp
    ? []
    : [
        ...(model.visible
          ? [
              Subscription.make('photo-apps', 'visible', () =>
                Stream.fromEffect(LoadPhotoApps),
              ),
            ]
          : []),
        ...(ready
          ? [
              Subscription.make('picked-waits', 'start', () =>
                Stream.succeed(Message.PickedIn()),
              ),
            ]
          : []),
      ]

const appIcon = (icon: string, h: H) =>
  h.img.class('size-6 shrink-0').attrs({ src: icon, alt: '' })

/** The apps, and Android's list of the rest. */
const waysOf = (model: Model, h: H) => [
  ...model.photoApps.apps.map(({ component, name, icon }) => ({
    component,
    name,
    icon: appIcon(icon, h),
  })),
  ...(model.photoApps.others
    ? [{ component: '', name: t('More apps'), icon: photoIcon(h) }]
    : []),
]

/** The entries of a menu, below its own for photos. */
export const photoAppItems = (model: Model, purpose: PhotoPurpose, h: H) =>
  waysOf(model, h).map(({ component, name, icon }) =>
    h.button
      .key(`photo-app:${component}`)
      .class(MENU_ITEM)
      .attrs({ type: 'button', role: 'menuitem' })
      .on('click', Message.ClickedPhotoApp({ component, purpose }))
      .children(...menuLabel(icon, name, h)),
  )

/** Buttons beside another place's own for a photo; none where the phone has
 *  no such app. */
export const photoAppButtons = (
  model: Model,
  purpose: PhotoPurpose,
  h: H,
  disabled = false,
) => {
  const ways = waysOf(model, h)
  return ways.length === 0
    ? null
    : h.div
        .key('photo-apps')
        .class('flex flex-wrap items-center gap-1')
        .children(
          ...ways.map(({ component, name, icon }) =>
            h.button
              .key(component)
              .class(`${DIALOG.button} flex items-center gap-2`)
              .attrs({ type: 'button' })
              .disabled(disabled)
              .on('click', Message.ClickedPhotoApp({ component, purpose }))
              .children(icon, name),
          ),
        )
}

/** The apps by their icons alone, where there is room for no more. */
export const photoAppIcons = (
  model: Model,
  purpose: PhotoPurpose,
  what: string,
  h: H,
) =>
  model.photoApps.apps.map(({ component, name, icon }) =>
    h.button
      .key(`photo-app:${component}`)
      .class(
        'flex size-9 shrink-0 cursor-pointer items-center justify-center rounded-tg-button border-0 bg-transparent p-0 hover:bg-tg-hover',
      )
      .attrs({ type: 'button', title: name, 'aria-label': `${what}: ${name}` })
      .on('click', Message.ClickedPhotoApp({ component, purpose }))
      .children(appIcon(icon, h)),
  )

/** Getting what was picked: said once it takes more than a moment. */
export const pickedDialog = (model: Model, h: H) => {
  const picked = Option.getOrUndefined(model.pickedIn)
  if (picked === undefined) {
    return null
  }
  const { incoming } = picked
  const read = filesRead(incoming).length
  if (
    isReading(incoming) &&
    read === 0 &&
    incoming.part.size === 0 &&
    incoming.quiet === 0
  ) {
    return null
  }
  const failed = isReading(incoming) ? 0 : failedCount(incoming)
  const button = (label: string, message: Message) =>
    h.button
      .key(label)
      .class(DIALOG.button)
      .attrs({ type: 'button' })
      .on('click', message)
      .children(label)
  return h.div.class(DIALOG.backdrop).children(
    h.div
      .class(DIALOG.ask)
      .attrs({
        role: 'dialog',
        'aria-modal': 'true',
        'aria-label': t('Picked files'),
      })
      .children(
        incomingProgress(incoming, h),
        failed > 0
          ? h.p
              .key('failed')
              .class('m-0 text-[15px]')
              .attr('role', 'alert')
              .children(
                t(
                  '{files} could not be fetched. Check the connection and try again.',
                  { files: filesLine(failed) },
                ),
              )
          : null,
        h.div
          .class(DIALOG.actions)
          .children(
            button(t('Cancel'), Message.ClosedPicked()),
            failed > 0 && read > 0
              ? button(
                  t('Go on with {files}', { files: filesLine(read) }),
                  Message.ClickedWithoutUnread(),
                )
              : null,
            failed > 0
              ? button(t('Try again'), Message.ClickedReadPickedAgain())
              : null,
          ),
      ),
  )
}
