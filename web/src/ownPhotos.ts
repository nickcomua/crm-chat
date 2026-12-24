/**
 * The account's own profile photos, and a group's or channel's where the
 * account may change them (`ownPhotos`, docs/plans/people.md): the calls,
 * the Commands, the handlers `main.ts` spreads into its update, and the
 * panel. Schemas are in `ownPhotosSchema.ts`.
 *
 * Each change is one tap of the person's. A picked picture goes as a
 * square JPEG, 640 pixels a side, made here: WhatsApp takes only a JPEG,
 * and every network takes one. What a network refuses (no rights in the
 * group, one photo kept) it says, and the panel shows it.
 */
import * as Effect from 'effect/Effect'
import * as Option from 'effect/Option'
import * as Schema from 'effect/Schema'
import { Command, type Component } from 'effect/ui'
import type { Html } from 'effect/ui/html'

import { type ChatLine, fileKey } from './chatFace'
import { closeIcon } from './icons'
import type { Model } from './main'
import { Message } from './message'
import { accountOfChat, can, canInChat } from './networks'
import { OwnPhotoChange, type OwnPhotosPanel } from './ownPhotosSchema'
import { TdMessage, accountCall, desktopFailure, lineFrom } from './telegram'
import { readBase64 } from './upload'
import { t } from './words'

type Step = Component.Step<Model, Message, never>
type Of<T extends Message['_tag']> = Extract<Message, { readonly _tag: T }>

/** What the handlers need of main.ts. */
export type OwnPhotoSteps = {
  readonly loadFiles: (
    step: Step,
    accountId: string,
    wanted: ReadonlyArray<{ readonly fileId: number; readonly mime: string }>,
  ) => Step
}

/** A picture's side, as it goes. */
export const PHOTO_SIDE = 640

// The client's calls.

const PhotoPage = Schema.Struct({ photos: Schema.Array(TdMessage) })

const page = (value: unknown): ReadonlyArray<ChatLine> =>
  Option.getOrThrowWith(Schema.decodeUnknownOption(PhotoPage)(value), () =>
    Error(t('The network answered something unexpected.')),
  ).photos.map(lineFrom)

/** The account's own user, as its network names it to `profile_photos`. */
const ownUser = async (accountId: string): Promise<string> =>
  Option.getOrThrowWith(
    Schema.decodeUnknownOption(Schema.String)(
      await accountCall(accountId, 'own_user_id'),
    ),
    () => Error(t('The network does not say who this account is.')),
  )

const photosOf = async (
  accountId: string,
  chatId: string | undefined,
): Promise<ReadonlyArray<ChatLine>> =>
  page(
    chatId === undefined
      ? await accountCall(accountId, 'profile_photos', {
          user: await ownUser(accountId),
        })
      : await accountCall(accountId, 'chat_photos', { chatId }),
  )

/**
 * A picture as a square JPEG, its middle cut out and scaled to
 * `PHOTO_SIDE`; base64.
 */
export const squareJpeg = async (file: File): Promise<string> => {
  const bitmap = await createImageBitmap(file)
  const side = Math.min(bitmap.width, bitmap.height)
  const canvas = document.createElement('canvas')
  canvas.width = PHOTO_SIDE
  canvas.height = PHOTO_SIDE
  const context = canvas.getContext('2d')
  if (context === null || side === 0) {
    bitmap.close()
    throw Error(t('This picture could not be read.'))
  }
  context.drawImage(
    bitmap,
    (bitmap.width - side) / 2,
    (bitmap.height - side) / 2,
    side,
    side,
    0,
    0,
    PHOTO_SIDE,
    PHOTO_SIDE,
  )
  bitmap.close()
  const blob = await new Promise<Blob | null>(resolve =>
    canvas.toBlob(resolve, 'image/jpeg', 0.9),
  )
  if (blob === null) {
    throw Error(t('This picture could not be read.'))
  }
  return readBase64(blob)
}

/** The upload a picture of `squareJpeg` goes as. */
export const photoUpload = (data: string) => ({
  kind: 'photo',
  name: 'photo.jpg',
  data,
  width: PHOTO_SIDE,
  height: PHOTO_SIDE,
})

/** Makes the change; answers the photos as they are afterwards. */
const change = async (
  accountId: string,
  chatId: string | undefined,
  what: OwnPhotoChange,
): Promise<ReadonlyArray<ChatLine>> => {
  const chat = chatId === undefined ? {} : { chatId }
  const own = chatId === undefined
  switch (what._tag) {
    case 'Add':
      return page(
        await accountCall(accountId, own ? 'add_own_photo' : 'add_chat_photo', {
          ...chat,
          upload: photoUpload(await squareJpeg(what.file)),
        }),
      )
    case 'Set':
      return page(
        await accountCall(accountId, 'set_own_photo', { photo: what.photo }),
      )
    case 'Delete':
      return page(
        await accountCall(
          accountId,
          own ? 'delete_own_photo' : 'delete_chat_photo',
          { ...chat, photo: what.photo },
        ),
      )
  }
}

// Commands.

const answered = (
  accountId: string,
  chatId: string | undefined,
  work: () => Promise<ReadonlyArray<ChatLine>>,
) =>
  Effect.tryPromise(work).pipe(
    Effect.match({
      onSuccess: photos =>
        Message.LoadedOwnPhotos({
          accountId,
          photos,
          ...(chatId === undefined ? {} : { chatId }),
        }),
      onFailure: error =>
        Message.FailedOwnPhotos({
          accountId,
          error: desktopFailure(error.cause),
          ...(chatId === undefined ? {} : { chatId }),
        }),
    }),
  )

export const LoadOwnPhotos = Command.make(
  'LoadOwnPhotos',
  {
    args: {
      accountId: Schema.String,
      chatId: Schema.optional(Schema.String),
    },
  },
  ({ accountId, chatId }) =>
    answered(accountId, chatId, () => photosOf(accountId, chatId)),
)

export const ChangeOwnPhotos = Command.make(
  'ChangeOwnPhotos',
  {
    args: {
      accountId: Schema.String,
      chatId: Schema.optional(Schema.String),
      change: OwnPhotoChange,
    },
  },
  ({ accountId, chatId, change: what }) =>
    answered(accountId, chatId, () => change(accountId, chatId, what)),
)

// The handlers.

const target = (panel: OwnPhotosPanel) => ({
  accountId: panel.accountId,
  ...(panel.chatId === undefined ? {} : { chatId: panel.chatId }),
})

/** The panel, when the answer is for it. */
const panelFor = (
  model: Model,
  accountId: string,
  chatId: string | undefined,
): OwnPhotosPanel | undefined => {
  const panel = Option.getOrUndefined(model.ownPhotos)
  return panel?.accountId === accountId && panel.chatId === chatId
    ? panel
    : undefined
}

const open = ($: Step, panel: OwnPhotosPanel): Step =>
  $.evolve({ ownPhotos: Option.some(panel) }).run(
    LoadOwnPhotos.make(target(panel)),
  )

/** Sends a change, the panel busy meanwhile; one at a time. */
const send = ($: Step, what: OwnPhotoChange): Step => {
  const panel = Option.getOrUndefined($.model.ownPhotos)
  if (panel === undefined || panel.status !== 'Loaded') {
    return $
  }
  return $.evolve({
    ownPhotos: Option.some({ ...panel, status: 'Busy' as const, note: '' }),
  }).run(ChangeOwnPhotos.make({ ...target(panel), change: what }))
}

export const ownPhotoUpdates = (steps: OwnPhotoSteps) => ({
  ClickedOwnPhotos: ($: Step, { accountId }: Of<'ClickedOwnPhotos'>): Step => {
    const account = $.model.accounts.find(known => known.id === accountId)
    if (account === undefined || $.model.fixturePreview) {
      return $
    }
    return open($, {
      accountId,
      title: account.title,
      status: 'Loading',
      photos: [],
      note: '',
    })
  },
  ClickedChatOwnPhotos: ($: Step): Step => {
    const profile = Option.getOrUndefined($.model.profile)
    if (profile === undefined || $.model.fixturePreview) {
      return $
    }
    const account = accountOfChat($.model.accounts, profile.chatId)
    const chat = account?.chats.find(known => known.id === profile.chatId)
    if (account === undefined || chat === undefined) {
      return $
    }
    return open($, {
      accountId: account.id,
      chatId: chat.id,
      title: chat.title,
      status: 'Loading',
      photos: [],
      note: '',
    })
  },
  LoadedOwnPhotos: (
    $: Step,
    { accountId, chatId, photos }: Of<'LoadedOwnPhotos'>,
  ): Step => {
    const panel = panelFor($.model, accountId, chatId)
    if (panel === undefined) {
      return $
    }
    return steps.loadFiles(
      $.evolve({
        ownPhotos: Option.some({
          ...panel,
          status: 'Loaded' as const,
          photos,
        }),
      }),
      accountId,
      photos.flatMap(line =>
        line.media === undefined
          ? []
          : [
              {
                fileId: line.media.thumbFileId ?? line.media.fileId,
                mime: 'image/jpeg',
              },
            ],
      ),
    )
  },
  FailedOwnPhotos: (
    $: Step,
    { accountId, chatId, error }: Of<'FailedOwnPhotos'>,
  ): Step => {
    const panel = panelFor($.model, accountId, chatId)
    return panel === undefined
      ? $
      : $.evolve({
          ownPhotos: Option.some({
            ...panel,
            status: 'Loaded' as const,
            note: error,
          }),
        })
  },
  ChoseOwnPhoto: ($: Step, { files }: Of<'ChoseOwnPhoto'>): Step => {
    const file = files[0]
    return file === undefined ? $ : send($, { _tag: 'Add', file })
  },
  ClickedSetOwnPhoto: ($: Step, { photo }: Of<'ClickedSetOwnPhoto'>): Step =>
    send($, { _tag: 'Set', photo }),
  ClickedDeleteOwnPhoto: (
    $: Step,
    { photo }: Of<'ClickedDeleteOwnPhoto'>,
  ): Step => send($, { _tag: 'Delete', photo }),
  ClosedOwnPhotos: ($: Step): Step => $.evolve({ ownPhotos: Option.none() }),
})

// The view.

/** Whether an account's own photos can be changed here. */
export const ownPhotosOn = (
  model: Model,
  account: { readonly network: Model['accounts'][number]['network'] },
): boolean => can(account.network, 'ownPhotos', model.reportedFeatures)

/** Whether a chat's profile offers to change its photo. */
export const chatPhotosOn = (
  model: Model,
  chat: { readonly id: string; readonly kind: string },
): boolean =>
  (chat.kind === 'Group' || chat.kind === 'Channel') &&
  canInChat(model, chat.id, 'ownPhotos')

const buttonClass =
  'cursor-pointer rounded-lg border-0 bg-transparent px-2 py-1 text-[14px] font-semibold hover:bg-tg-hover disabled:cursor-default disabled:opacity-50'

const photoCell = (
  model: Model,
  panel: OwnPhotosPanel,
  line: ChatLine,
  index: number,
  h: Html.H<Message>,
) => {
  const id = line.id ?? ''
  const media = line.media
  const url =
    media === undefined
      ? undefined
      : model.files[fileKey(panel.accountId, media.thumbFileId ?? media.fileId)]
  const busy = panel.status !== 'Loaded'
  const label =
    index === 0
      ? t('Current photo')
      : t('Photo {number}', { number: index + 1 })
  return h.li
    .key(id)
    .class('tg-own-photo flex flex-col items-center gap-1')
    .attrs({ 'aria-label': label, 'data-photo': id })
    .children(
      h.span
        .class(
          'flex size-24 items-center justify-center overflow-hidden rounded-xl bg-tg-hover',
        )
        .children(
          url === undefined || url === '' || url === 'failed'
            ? null
            : h.img
                .class('block size-full object-cover')
                .attrs({ src: url, alt: '', draggable: 'false' }),
        ),
      index === 0
        ? h.span.class('text-[13px] text-tg-muted').children(t('Current'))
        : // A group keeps no older photo to make current again.
          panel.chatId !== undefined
          ? null
          : h.button
              .class(`${buttonClass} text-tg-primary`)
              .attrs({
                type: 'button',
                'aria-label': t('Set photo {number}', { number: index + 1 }),
              })
              .disabled(busy)
              .on('click', Message.ClickedSetOwnPhoto({ photo: id }))
              .children(t('Set photo')),
      h.button
        .class(`${buttonClass} text-tg-danger`)
        .attrs({
          type: 'button',
          'aria-label':
            index === 0
              ? t('Delete current photo')
              : t('Delete photo {number}', { number: index + 1 }),
        })
        .disabled(busy)
        .on('click', Message.ClickedDeleteOwnPhoto({ photo: id }))
        .children(t('Delete')),
    )
}

/** The photos panel, over everything, while open. */
export const ownPhotosDialog = (model: Model, h: Html.H<Message>) => {
  const panel = Option.getOrUndefined(model.ownPhotos)
  if (panel === undefined) {
    return null
  }
  const busy = panel.status !== 'Loaded'
  const title =
    panel.chatId === undefined
      ? t('Your photos')
      : t('Photos of {panel}', { panel: panel.title })
  return h.div
    .class(
      'fixed inset-0 z-100 flex items-center justify-center bg-black/45 p-4',
    )
    .children(
      h.div
        .class(
          'tg-own-photos animate-menu-in flex max-h-[calc(100dvh-2rem)] w-full max-w-[26rem] flex-col gap-3 overflow-y-auto rounded-2xl bg-tg-panel p-4 text-tg-text shadow-[0_0.25rem_1.5rem_rgba(0,0,0,0.4)]',
        )
        .attrs({
          role: 'dialog',
          'aria-modal': 'true',
          'aria-label': t('Photos'),
          'aria-busy': busy ? 'true' : 'false',
        })
        .children(
          h.div.class('flex items-center gap-2').children(
            h.h2
              .class('m-0 min-w-0 flex-1 truncate text-[18px] font-semibold')
              .children(title),
            h.button
              .class(
                'flex size-9 cursor-pointer items-center justify-center rounded-full border-0 bg-transparent text-tg-muted hover:bg-tg-hover',
              )
              .attrs({ type: 'button', 'aria-label': t('Close photos') })
              .on('click', Message.ClosedOwnPhotos())
              .children(closeIcon(h)),
          ),
          // A label around a hidden file input opens the shell's picker.
          h.label
            .class(
              `${buttonClass} self-start text-tg-primary ${busy ? 'pointer-events-none opacity-50' : ''}`,
            )
            .children(
              t('Add photo'),
              h.input
                .class('sr-only')
                .attrs({
                  type: 'file',
                  accept: 'image/*',
                  'aria-label': t('Add photo'),
                })
                .disabled(busy)
                .on('change', ({ files }) => Message.ChoseOwnPhoto({ files })),
            ),
          panel.note === ''
            ? null
            : h.p
                .class('m-0 text-[14px] text-tg-danger')
                .attr('role', 'alert')
                .children(panel.note),
          panel.status === 'Loading'
            ? h.p.class('m-0 text-[14px] text-tg-muted').children(t('Loading…'))
            : panel.photos.length === 0
              ? h.p
                  .class('m-0 text-[14px] text-tg-muted')
                  .children(t('No photo'))
              : h.ul
                  .class('m-0 grid list-none grid-cols-3 gap-3 p-0')
                  .attr('aria-label', t('Photos'))
                  .children(
                    ...panel.photos.map((line, index) =>
                      photoCell(model, panel, line, index, h),
                    ),
                  ),
        ),
    )
}
