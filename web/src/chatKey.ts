/**
 * A chat's end-to-end encryption (`chatKeys`, `secretChats`,
 * crates/network/src/settings.rs): its key, for both people to compare, and
 * starting or ending an encrypted chat beside the usual one. Opened from a
 * private chat's profile. Schemas in `chatKeySchema.ts`.
 */
import * as Effect from 'effect/Effect'
import * as Option from 'effect/Option'
import * as Schema from 'effect/Schema'
import { Command, type Component, type View } from 'effect/ui'
import type { Html } from 'effect/ui/html'

import { ChatKey, type ChatKeyPanel } from './chatKeySchema'
import { closeIcon } from './icons'
import type { Model } from './main'
import { Message } from './message'
import { canInChat } from './networks'
import {
  dangerButton,
  panelButton,
  panelHint,
  panelLoading,
  panelNote,
} from './panelParts'
import { faceOf } from './people'
import { accountCall, desktopFailure } from './telegram'
import { t } from './words'

type H = Html.H<Message>
type Step = Component.Step<Model, Message, never>
type Of<T extends Message['_tag']> = Extract<Message, { readonly _tag: T }>

const accountOf = (chatId: string): string =>
  chatId.slice(0, chatId.indexOf(':'))

export const LoadChatKey = Command.make(
  'LoadChatKey',
  { args: { chatId: Schema.String } },
  ({ chatId }) =>
    Effect.tryPromise(() =>
      accountCall(accountOf(chatId), 'chat_key', { chatId }),
    ).pipe(
      Effect.match({
        onSuccess: value =>
          Message.LoadedChatKey({
            chatId,
            key: Schema.decodeUnknownOption(ChatKey)(value),
          }),
        onFailure: ({ cause }) =>
          Message.FailedChatKey({ chatId, error: desktopFailure(cause) }),
      }),
    ),
)

export const StartSecretChat = Command.make(
  'StartSecretChat',
  { args: { chatId: Schema.String, user: Schema.String } },
  ({ chatId, user }) =>
    Effect.tryPromise(async () =>
      faceOf(
        await accountCall(accountOf(chatId), 'start_secret_chat', { user }),
      ),
    ).pipe(
      Effect.match({
        // As any chat with a person that was just opened (people.ts).
        onSuccess: face =>
          Message.OpenedPersonChat({
            accountId: accountOf(chatId),
            user,
            face,
          }),
        onFailure: ({ cause }) =>
          Message.FailedChatKey({ chatId, error: desktopFailure(cause) }),
      }),
    ),
)

export const EndSecretChat = Command.make(
  'EndSecretChat',
  { args: { chatId: Schema.String } },
  ({ chatId }) =>
    Effect.tryPromise(async () => {
      await accountCall(accountOf(chatId), 'end_secret_chat', { chatId })
      return accountCall(accountOf(chatId), 'chat_key', { chatId })
    }).pipe(
      Effect.match({
        onSuccess: value =>
          Message.LoadedChatKey({
            chatId,
            key: Schema.decodeUnknownOption(ChatKey)(value),
          }),
        onFailure: ({ cause }) =>
          Message.FailedChatKey({ chatId, error: desktopFailure(cause) }),
      }),
    ),
)

const withPanel = (
  $: Step,
  change: (panel: ChatKeyPanel) => ChatKeyPanel,
  chatId?: string,
): Step =>
  $.evolve({
    chatKey: Option.map($.model.chatKey, panel =>
      chatId === undefined || panel.chatId === chatId ? change(panel) : panel,
    ),
  })

const busy = (panel: ChatKeyPanel): ChatKeyPanel => ({
  ...panel,
  status: 'Loading',
  note: '',
  ending: false,
})

export const chatKeyUpdates = {
  ClickedChatKey: ($: Step, { chatId }: Of<'ClickedChatKey'>): Step => {
    const chat = $.model.accounts
      .flatMap(account => account.chats)
      .find(known => known.id === chatId)
    return $.model.fixturePreview || chat === undefined
      ? $
      : $.evolve({
          chatKey: Option.some({
            chatId,
            title: chat.title,
            status: 'Loading' as const,
            key: Option.none(),
            note: '',
            ending: false,
          }),
        }).run(LoadChatKey.make({ chatId }))
  },
  LoadedChatKey: ($: Step, { chatId, key }: Of<'LoadedChatKey'>): Step =>
    withPanel($, panel => ({ ...panel, status: 'Loaded', key }), chatId),
  FailedChatKey: ($: Step, { chatId, error }: Of<'FailedChatKey'>): Step =>
    withPanel(
      $,
      panel => ({ ...panel, status: 'Failed', note: error }),
      chatId,
    ),
  ClosedChatKey: ($: Step): Step => $.evolve({ chatKey: Option.none() }),
  ClickedStartSecretChat: ($: Step): Step => {
    const panel = Option.getOrUndefined($.model.chatKey)
    const user =
      panel === undefined
        ? undefined
        : $.model.people.ofChat[panel.chatId]?.user
    return panel === undefined || panel.status === 'Loading'
      ? $
      : user === undefined
        ? withPanel($, known => ({
            ...known,
            note: t('The network did not say yet who this is. Try again.'),
          }))
        : withPanel($, busy).run(
            StartSecretChat.make({ chatId: panel.chatId, user }),
          )
  },
  ClickedEndSecretChat: ($: Step): Step =>
    withPanel($, panel => ({ ...panel, ending: true })),
  AnsweredEndSecretChat: (
    $: Step,
    { yes }: Of<'AnsweredEndSecretChat'>,
  ): Step => {
    const panel = Option.getOrUndefined($.model.chatKey)
    return panel === undefined
      ? $
      : yes
        ? withPanel($, busy).run(EndSecretChat.make({ chatId: panel.chatId }))
        : withPanel($, known => ({ ...known, ending: false }))
  },
}

// The view.

/** The four shades of the key's picture, as Telegram's apps draw them. */
const SHADES = ['#ffffff', '#d5e6f3', '#2d5775', '#2f99c9'] as const

const picture = (cells: ReadonlyArray<number>, h: H) => {
  const side = Math.round(Math.sqrt(cells.length))
  return h.div
    .class(
      'tg-key-picture mx-auto grid size-48 overflow-hidden rounded-tg-thumb',
    )
    .attrs({
      role: 'img',
      'aria-label': t('The key as a picture'),
      style: `grid-template-columns: repeat(${side}, 1fr)`,
    })
    .children(
      cells.map((shade, at) =>
        h.span
          .key(String(at))
          .attrs({ style: `background: ${SHADES[shade] ?? SHADES[0]}` }),
      ),
    )
}

const keyView = (
  model: Model,
  panel: ChatKeyPanel,
  key: ChatKey,
  h: H,
): ReadonlyArray<View.Input<Message>> => [
  key.state === 'waiting'
    ? panelHint(
        t(
          'Waiting for the other person to come online: nothing can be sent before that, and there is no key yet.',
        ),
        h,
      )
    : null,
  key.state === 'ended'
    ? panelHint(t('This chat was ended: nothing more can be sent in it.'), h)
    : null,
  key.picture === undefined || key.picture.length === 0
    ? null
    : picture(key.picture, h),
  key.groups.length === 0
    ? null
    : h.p
        .class(
          'tg-key-text m-0 text-center font-mono text-[14px] leading-6 break-words select-text',
        )
        .attrs({ 'aria-label': t('The key as text') })
        .children(key.groups.join(' ')),
  key.groups.length === 0
    ? null
    : panelHint(
        t(
          'Compare this with what the other person sees, face to face or in a call. When both are the same, nobody can read along.',
        ),
        h,
      ),
  key.state !== 'ended' && canInChat(model, panel.chatId, 'secretChats')
    ? panel.ending
      ? h.div
          .key('ending')
          .class('flex flex-col gap-1')
          .attrs({
            role: 'alertdialog',
            'aria-label': t('End the secret chat?'),
          })
          .children(
            h.p
              .class('m-0 text-[15px]')
              .children(
                t(
                  'It ends for both of you and cannot be started again. A new one has a new key.',
                ),
              ),
            h.div
              .class('flex justify-end gap-1')
              .children(
                panelButton(
                  t('Cancel'),
                  Message.AnsweredEndSecretChat({ yes: false }),
                  false,
                  h,
                ),
                dangerButton(
                  t('End it'),
                  Message.AnsweredEndSecretChat({ yes: true }),
                  false,
                  h,
                ),
              ),
          )
      : dangerButton(
          t('End secret chat'),
          Message.ClickedEndSecretChat(),
          panel.status === 'Loading',
          h,
        )
    : null,
]

export const chatKeyDialog = (model: Model, h: H): View.Input<Message> => {
  const panel = Option.getOrUndefined(model.chatKey)
  if (panel === undefined) {
    return null
  }
  const key = Option.getOrUndefined(panel.key)
  return h.div
    .class(
      'fixed inset-0 z-100 flex items-center justify-center bg-black/45 p-4',
    )
    .children(
      h.div
        .class(
          'tg-chat-key animate-menu-in flex max-h-[calc(100dvh-2rem)] w-full max-w-[24rem] flex-col gap-3 overflow-y-auto rounded-tg-panel bg-tg-panel p-4 text-tg-text shadow-tg-panel',
        )
        .attrs({
          role: 'dialog',
          'aria-modal': 'true',
          'aria-label': t('Encryption'),
        })
        .children(
          h.div.class('flex items-center gap-2').children(
            h.h2
              .class('m-0 min-w-0 flex-1 truncate text-[18px] font-semibold')
              .children(t('Encryption')),
            h.button
              .class(
                'flex size-9 cursor-pointer items-center justify-center rounded-tg-round border-0 bg-transparent text-tg-muted hover:bg-tg-hover',
              )
              .attrs({ type: 'button', 'aria-label': t('Close encryption') })
              .on('click', Message.ClosedChatKey())
              .children(closeIcon(h)),
          ),
          panelNote(panel.note, h),
          ...(panel.status === 'Loading'
            ? [panelLoading(h)]
            : key !== undefined
              ? keyView(model, panel, key, h)
              : panel.status === 'Failed'
                ? // Not known, so nothing is claimed.
                  []
                : [
                    h.p
                      .class('m-0 text-[15px]')
                      .children(
                        t(
                          'This chat with {name} is not encrypted end to end: the network can read it.',
                          { name: panel.title },
                        ),
                      ),
                    canInChat(model, panel.chatId, 'secretChats')
                      ? panelHint(
                          t(
                            'A secret chat can be read only on this device and on theirs, and stays on this device: your other devices do not show it.',
                          ),
                          h,
                        )
                      : null,
                    canInChat(model, panel.chatId, 'secretChats')
                      ? panelButton(
                          t('Start secret chat'),
                          Message.ClickedStartSecretChat(),
                          false,
                          h,
                        )
                      : null,
                  ]),
        ),
    )
}

/** The profile's way in, in a private chat of a network that has keys. */
export const chatKeyButton = (model: Model, chatId: string, h: H) =>
  canInChat(model, chatId, 'chatKeys')
    ? h.div
        .key('encryption')
        .class('border-t border-tg-border px-2 py-2')
        .children(
          panelButton(
            t('Encryption'),
            Message.ClickedChatKey({ chatId }),
            false,
            h,
          ),
        )
    : null
