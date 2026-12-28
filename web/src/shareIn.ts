/**
 * Android only: what another app shares into this one goes to a chat the
 * person picks, and stays unsent there until they send it (ShareIn.kt); and
 * a chat's own icon on the home screen (Shortcuts.kt).
 */
import * as Effect from 'effect/Effect'
import * as Option from 'effect/Option'
import * as Schema from 'effect/Schema'
import { Command, type Component } from 'effect/ui'
import type { Html } from 'effect/ui/html'

import { closedChat } from './carriage'
import { fileKey } from './chatFace'
import { closeIcon, networkIcon } from './icons'
import type { Model } from './main'
import { avatar } from './mediaView'
import { Message } from './message'
import { accountOfChat, networkName } from './networks'
import { byOrder, dialogBackdrop, dialogClass } from './overlays'
import { panelButton, panelHint } from './panelParts'
import { emojiText } from './richText'
import { opensTopics } from './topics'
import { t, tCount } from './words'

type H = Html.H<Message>
type Step = Component.Step<Model, Message, never>

/** The app has something shared for the page (MainActivity.kt). */
export const SHARED_EVENT = 'crm:shared'

const MOST_ROWS = 100

/** Calls the Android app; undefined where it has no such call. */
const app = (name: string, ...args: ReadonlyArray<unknown>): unknown => {
  const bridge: unknown = Reflect.get(globalThis, 'CrmAndroid')
  if (typeof bridge !== 'object' || bridge === null) {
    return undefined
  }
  const call: unknown = Reflect.get(bridge, name)
  return typeof call === 'function'
    ? Reflect.apply(call, bridge, args)
    : undefined
}

const Share = Schema.fromJsonString(
  Schema.Struct({
    text: Schema.String,
    files: Schema.Array(
      Schema.Struct({ name: Schema.String, mime: Schema.String }),
    ),
  }),
)

/** Reads one shared file part by part; undefined when it cannot be read. */
const readFile = async (
  index: number,
  { name, mime }: { readonly name: string; readonly mime: string },
): Promise<File | undefined> => {
  const parts: Array<Blob> = []
  for (;;) {
    const part = app('readShared', index)
    if (typeof part !== 'string' || part === '!') {
      return undefined
    }
    if (part === '') {
      return new File(parts, name, { type: mime })
    }
    // A blob, so that a long video does not lie in the page's memory.
    parts.push(
      new Blob([Uint8Array.from(atob(part), byte => byte.charCodeAt(0))]),
    )
    // The page goes on drawing between the parts.
    await new Promise(resolve => setTimeout(resolve, 0))
  }
}

export const TakeShared = Command.make('TakeShared', {}, () =>
  Effect.promise(async () => {
    const taken = Schema.decodeUnknownOption(Share)(app('takeShared'))
    if (Option.isNone(taken)) {
      return Message.CompletedQuietly()
    }
    const files: Array<File> = []
    for (const [index, about] of taken.value.files.entries()) {
      const file = await readFile(index, about)
      if (file !== undefined) {
        files.push(file)
      }
    }
    return Message.GotShared({
      text: taken.value.text,
      files,
      missing: taken.value.files.length - files.length,
    })
  }),
)

const ICON = 192

/** A chat's photo as a round PNG; "" when it cannot be drawn. */
const roundPicture = async (url: string): Promise<string> => {
  if (url === '') {
    return ''
  }
  try {
    const picture = new Image()
    picture.src = url
    await picture.decode()
    const canvas = document.createElement('canvas')
    canvas.width = ICON
    canvas.height = ICON
    const pen = canvas.getContext('2d')
    if (pen === null) {
      return ''
    }
    pen.arc(ICON / 2, ICON / 2, ICON / 2, 0, 2 * Math.PI)
    pen.clip()
    pen.drawImage(picture, 0, 0, ICON, ICON)
    return canvas.toDataURL('image/png')
  } catch {
    return ''
  }
}

const AddShortcut = Command.make(
  'AddShortcut',
  {
    args: {
      chatId: Schema.String,
      title: Schema.String,
      photo: Schema.String,
    },
  },
  ({ chatId, title, photo }) =>
    Effect.promise(async () => {
      return app('addShortcut', chatId, title, await roundPicture(photo)) ===
        true
        ? Message.CompletedQuietly()
        : Message.FailedAction({
            error: t('This home screen takes no icons from apps'),
          })
    }),
)

/** Asks for what was shared, in the Android app. */
export const askShared = ($: Step): Step =>
  $.model.androidApp ? $.run(TakeShared.make()) : $

/** What sharing needs of main.ts. */
export type ShareSteps = {
  readonly openChat: ($: Step, chatId: string) => Step
  readonly previewFiles: ($: Step, files: ReadonlyArray<File>) => Step
}

export const shareInUpdates = (steps: ShareSteps) => ({
  SharedIn: ($: Step): Step => $.run(TakeShared.make()),
  GotShared: (
    $: Step,
    {
      text,
      files,
      missing,
    }: {
      readonly text: string
      readonly files: ReadonlyArray<File>
      readonly missing: number
    },
  ): Step =>
    $.evolve({ shared: Option.some({ text, files, missing, query: '' }) }),
  UpdatedSharedQuery: ($: Step, { value }: { readonly value: string }): Step =>
    $.evolve({
      shared: Option.map($.model.shared, shared => ({
        ...shared,
        query: value,
      })),
    }),
  ChoseSharedChat: ($: Step, { chatId }: { readonly chatId: string }): Step => {
    const shared = Option.getOrUndefined($.model.shared)
    if (shared === undefined) {
      return $
    }
    const opened = steps.openChat($.evolve({ shared: Option.none() }), chatId)
    // What was being written there stays, above what was shared.
    const written =
      shared.text === ''
        ? opened
        : opened.evolve({
            draft: draft =>
              draft.trim() === '' ? shared.text : `${draft}\n${shared.text}`,
          })
    return steps.previewFiles(written, shared.files)
  },
  ClosedShared: ($: Step): Step => $.evolve({ shared: Option.none() }),
  ClickedAddShortcut: (
    $: Step,
    { chatId }: { readonly chatId: string },
  ): Step => {
    const account = accountOfChat($.model.accounts, chatId)
    const chat = account?.chats.find(({ id }) => id === chatId)
    if (account === undefined || chat === undefined) {
      return $
    }
    const photo = $.model.faces.find(({ id }) => id === chatId)?.photo
    const file =
      photo === undefined
        ? undefined
        : $.model.files[fileKey(account.id, photo)]
    return $.run(
      AddShortcut.make({
        chatId,
        title: chat.title,
        photo: file ?? '',
      }),
    )
  },
})

/** The chats a share can go to: those that can be written to. */
export const sharedChats = (model: Model, query: string) => {
  const needle = query.trim().toLowerCase()
  const order = byOrder(model)
  const saved = (kind: string) => Number(kind === 'Saved')
  return model.accounts
    .flatMap(account => account.chats.map(chat => ({ account, chat })))
    .filter(
      ({ chat }) =>
        chat.kind !== 'Channel' &&
        // A forum takes messages only in one of its topics.
        !opensTopics(model, chat.id) &&
        closedChat(model, chat.id) === undefined &&
        chat.title.toLowerCase().includes(needle),
    )
    .sort((a, b) => order(a.chat, b.chat))
    .sort((a, b) => saved(b.chat.kind) - saved(a.chat.kind))
    .slice(0, MOST_ROWS)
}

const filesLine = (count: number): string =>
  tCount(count, '{count} file', '{count} files')

export const sharedDialog = (model: Model, h: H) => {
  const shared = Option.getOrUndefined(model.shared)
  if (shared === undefined) {
    return null
  }
  const chats = sharedChats(model, shared.query)
  return h.div.class(dialogBackdrop).children(
    h.div
      .class(`${dialogClass} flex max-h-[min(36rem,85dvh)] flex-col gap-2 p-3`)
      .attrs({
        role: 'dialog',
        'aria-modal': 'true',
        'aria-label': t('Send what was shared to'),
      })
      .children(
        h.div.class('flex items-center gap-2').children(
          h.h2
            .class('m-0 min-w-0 flex-1 truncate text-[18px] font-semibold')
            .children(
              shared.files.length > 0
                ? t('Send {files} to…', {
                    files: filesLine(shared.files.length),
                  })
                : t('Send to…'),
            ),
          h.button
            .class(
              'flex size-9 cursor-pointer items-center justify-center rounded-tg-round border-0 bg-transparent text-tg-muted hover:bg-tg-hover',
            )
            .attrs({ type: 'button', 'aria-label': t('Close') })
            .on('click', Message.ClosedShared())
            .children(closeIcon(h)),
        ),
        shared.missing > 0
          ? panelHint(
              t('{files} could not be read.', {
                files: filesLine(shared.missing),
              }),
              h,
            )
          : null,
        h.input
          .class(
            'rounded-tg-search border-2 border-transparent bg-tg-hover px-4 py-[0.4rem] text-[16px] text-tg-text outline-none placeholder:text-tg-muted focus:border-tg-primary',
          )
          .attrs({
            type: 'search',
            placeholder: t('Search'),
            'aria-label': t('Search chats to send to'),
          })
          .value(shared.query)
          .on('input', ({ value }) => Message.UpdatedSharedQuery({ value })),
        h.ul.class('m-0 min-h-0 flex-1 list-none overflow-y-auto p-0').children(
          ...(chats.length === 0
            ? [
                h.li
                  .class('px-3 py-6 text-center text-[14px] text-tg-muted')
                  .children(t('No chats')),
              ]
            : chats.map(({ account, chat }) =>
                h.li.key(chat.id).children(
                  h.button
                    .class(
                      'flex w-full cursor-pointer items-center gap-3 rounded-tg-row border-0 bg-transparent px-2 py-2 text-left text-tg-text hover:bg-tg-hover',
                    )
                    .attrs({
                      type: 'button',
                      'aria-label': t('Send to {chat}', { chat: chat.title }),
                    })
                    .on('click', Message.ChoseSharedChat({ chatId: chat.id }))
                    .children(
                      avatar(model, chat, 'size-10 text-sm', h),
                      h.span
                        .class('flex min-w-0 flex-col')
                        .children(
                          h.span
                            .class('truncate text-[15px] font-medium')
                            .children(...emojiText(chat.title, h)),
                          h.span
                            .class(
                              'flex items-center gap-1 text-[13px] text-tg-muted',
                            )
                            .children(
                              networkIcon(
                                h,
                                account.network,
                                'size-3.5 shrink-0',
                              ),
                              networkName[account.network],
                            ),
                        ),
                    ),
                ),
              )),
        ),
      ),
  )
}

/** The profile's way to a home-screen icon, in the Android app. */
export const shortcutButton = (model: Model, chatId: string, h: H) =>
  model.androidApp
    ? h.div
        .key('shortcut')
        .class('border-t border-tg-border px-2 py-2')
        .children(
          panelButton(
            t('Add to home screen'),
            Message.ClickedAddShortcut({ chatId }),
            false,
            h,
          ),
        )
    : null
