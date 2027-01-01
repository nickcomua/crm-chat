/**
 * A video in the viewer, on a network that can give a file by pieces
 * (`streaming`): it plays while it downloads, and one the network keeps in
 * several sizes can be changed to another, which goes on from the same
 * place.
 */
import * as Effect from 'effect/Effect'
import * as Option from 'effect/Option'
import * as Schema from 'effect/Schema'
import { Command, type Component } from 'effect/ui'
import type { Html } from 'effect/ui/html'

import { fileKey } from './chatFace'
import type { Model } from './main'
import { Message } from './message'
import * as Outgoing from './outgoing'
import { accountCall, playableUrl } from './telegram'
import { VideoSize, type VideoSizes } from './videoSizesSchema'
import { t } from './words'

type Step = Component.Step<Model, Message, never>
type Of<T extends Message['_tag']> = Extract<Message, { readonly _tag: T }>

const sizeList = Schema.decodeUnknownEffect(Schema.Array(VideoSize))

/** Where to play a video from; the apps answer before it is downloaded. */
export const StreamFile = Command.make(
  'StreamFile',
  {
    args: {
      accountId: Schema.String,
      fileId: Schema.Number,
      mime: Schema.String,
      key: Schema.String,
    },
  },
  ({ accountId, fileId, mime, key }) =>
    Effect.tryPromise(() => playableUrl(accountId, fileId, mime)).pipe(
      Effect.match({
        onSuccess: url => Message.LoadedFile({ key, url }),
        onFailure: () => Message.FailedFile({ key }),
      }),
    ),
)

/** Without an answer the video has its one size. */
export const LoadVideoSizes = Command.make(
  'LoadVideoSizes',
  {
    args: {
      accountId: Schema.String,
      chatId: Schema.String,
      messageId: Schema.String,
    },
  },
  ({ accountId, chatId, messageId }) =>
    Effect.tryPromise(() =>
      accountCall(accountId, 'video_qualities', { chatId, messageId }),
    ).pipe(
      Effect.flatMap(sizeList),
      Effect.orElseSucceed((): ReadonlyArray<VideoSize> => []),
      Effect.map(sizes => Message.LoadedVideoSizes({ messageId, sizes })),
    ),
)

/** Asks the player itself: the page does not follow a video's time. */
export const FindVideoPlace = Command.make(
  'FindVideoPlace',
  { args: { messageId: Schema.String, fileId: Schema.Number } },
  ({ messageId, fileId }) =>
    Effect.sync(() => {
      const video = document.querySelector<HTMLVideoElement>(
        '.tg-viewer-stage video',
      )
      return Message.FoundVideoPlace({
        messageId,
        fileId,
        from: video?.currentTime ?? 0,
      })
    }),
)

const stream = ($: Step, fileId: number, mime: string): Step => {
  const accountId = $.model.selectedAccountId
  const key = fileKey(accountId, fileId)
  const known = $.model.files[key]
  if (
    $.model.fixturePreview ||
    accountId === '' ||
    Outgoing.isPicked(fileId) ||
    (known !== undefined && known !== 'failed')
  ) {
    return $
  }
  return $.evolve({ files: files => ({ ...files, [key]: '' }) }).run(
    StreamFile.make({ accountId, fileId, mime, key }),
  )
}

/** The viewer opened on a video of a network with `streaming`. */
export const openVideo = (
  $: Step,
  chatId: string,
  messageId: string,
  file: { readonly fileId: number; readonly mime: string },
): Step => {
  const next = stream(
    $.evolve({ videoSizes: Option.none() }),
    file.fileId,
    file.mime,
  )
  return $.model.fixturePreview ||
    $.model.selectedAccountId === '' ||
    Outgoing.isPicked(file.fileId)
    ? next
    : next.run(
        LoadVideoSizes.make({
          accountId: $.model.selectedAccountId,
          chatId,
          messageId,
        }),
      )
}

const isOpen = (model: Model, messageId: string): boolean =>
  Option.exists(model.viewer, viewer => viewer.messageId === messageId)

/** What is known of the video the viewer shows. */
export const sizesOf = (
  model: Model,
  messageId: string,
): VideoSizes | undefined =>
  Option.getOrUndefined(
    Option.filter(model.videoSizes, known => known.messageId === messageId),
  )

export const videoSizeUpdates = {
  LoadedVideoSizes: (
    $: Step,
    { messageId, sizes }: Of<'LoadedVideoSizes'>,
  ): Step =>
    isOpen($.model, messageId)
      ? $.evolve({ videoSizes: Option.some({ messageId, sizes }) })
      : $,
  ChoseVideoSize: ($: Step, { fileId }: Of<'ChoseVideoSize'>): Step =>
    Option.match($.model.viewer, {
      onNone: () => $,
      onSome: ({ messageId }) =>
        $.run(FindVideoPlace.make({ messageId, fileId })),
    }),
  FoundVideoPlace: (
    $: Step,
    { messageId, fileId, from }: Of<'FoundVideoPlace'>,
  ): Step => {
    const known = sizesOf($.model, messageId)
    const size = known?.sizes.find(one => one.fileId === fileId)
    return known === undefined ||
      size === undefined ||
      !isOpen($.model, messageId)
      ? $
      : stream(
          $.evolve({
            videoSizes: Option.some({ ...known, chosen: fileId, from }),
          }),
          fileId,
          size.mime,
        )
  },
}

/** "720p": by the short side, as sizes are named everywhere. */
export const sizeName = (size: VideoSize): string =>
  `${Math.min(size.width, size.height)}p`

/** The sizes in the viewer's top bar, when there is a choice. */
export const sizeButtons = (
  known: VideoSizes | undefined,
  shown: number,
  h: Html.H<Message>,
) =>
  known === undefined || known.sizes.length < 2
    ? null
    : h.div
        .key('sizes')
        .class('flex items-center gap-[2px]')
        .attrs({ role: 'radiogroup', 'aria-label': t('Video quality') })
        .children(
          known.sizes.map(size =>
            h.button
              .key(`${size.fileId}`)
              .class(
                `h-[32px] cursor-pointer rounded-tg-pill border-0 px-[10px] text-[13px] text-white hover:bg-[rgba(255,255,255,0.12)] ${
                  size.fileId === shown
                    ? 'bg-[rgba(255,255,255,0.2)] font-semibold'
                    : 'bg-transparent opacity-75'
                }`,
              )
              .attrs({
                type: 'button',
                role: 'radio',
                'aria-checked': size.fileId === shown ? 'true' : 'false',
              })
              .on('click', Message.ChoseVideoSize({ fileId: size.fileId }))
              .children(sizeName(size)),
          ),
        )
