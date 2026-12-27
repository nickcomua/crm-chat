/**
 * What a message being written answers: another message, a part of it (a
 * quote), or a message of another chat of the account, on the networks that
 * have those (`quoteReplies`, `replyElsewhere`).
 *
 * A part is chosen with the mouse in the message itself before its menu
 * opens, or in the dialog the bar above the message field opens: that works
 * with a finger too, where a long press on a message is its menu.
 */
import * as Effect from 'effect/Effect'
import * as Option from 'effect/Option'
import * as Schema from 'effect/Schema'
import { Command, type Component } from 'effect/ui'
import type { Html } from 'effect/ui/html'

import { closedChat } from './carriage'
import type { ChatLine } from './chatFace'
import { closeIcon, replyIcon } from './icons'
import { type Model, editLeft, lineIn, openChatStep } from './main'
import { avatar } from './mediaView'
import { Message } from './message'
import { accountOfChat, canInChat } from './networks'
import { byOrder, dialogBackdrop, dialogClass, primaryButton } from './overlays'
import type { ReplyTarget } from './replySchema'
import { emojiText } from './richText'
import type { Quote, SendOptions } from './sendOptions'
import { t } from './words'

type Step = Component.Step<Model, Message, never>
type Of<T extends Message['_tag']> = Extract<Message, { readonly _tag: T }>

const PART_FIELD = 'reply-part'

/** Chats listed at most: a search finds the rest. */
const MOST_CHATS = 200

/** The answer being written in a chat. */
export const targetIn = (
  model: Pick<Model, 'reply'>,
  chatId: string,
): ReplyTarget | undefined =>
  Option.getOrUndefined(
    Option.filter(model.reply, reply => reply.chatId === chatId),
  )

/** What a send takes of it: nothing for a message that answers none. */
export const replyArgs = (
  model: Pick<Model, 'reply'>,
  chatId: string,
): { readonly replyTo?: string; readonly options?: SendOptions } => {
  const reply = targetIn(model, chatId)
  if (reply === undefined) {
    return {}
  }
  const { messageId, from, quote } = reply
  return from === undefined && quote === undefined
    ? { replyTo: messageId }
    : {
        replyTo: messageId,
        options: {
          ...(quote === undefined ? {} : { quote }),
          ...(from === undefined ? {} : { replyChat: from }),
        },
      }
}

/** What of the options says what is answered, for a text kept until it is
 *  sent (unsentTexts.ts). */
export const answersOf = (
  options: SendOptions | undefined,
): SendOptions | undefined =>
  options?.quote === undefined && options?.replyChat === undefined
    ? undefined
    : {
        ...(options.quote === undefined ? {} : { quote: options.quote }),
        ...(options.replyChat === undefined
          ? {}
          : { replyChat: options.replyChat }),
      }

/** The answer a send took, put back after it failed. */
export const targetOf = (
  chatId: string,
  messageId: string,
  options: SendOptions | undefined,
): ReplyTarget => ({
  chatId,
  messageId,
  ...(options?.quote === undefined ? {} : { quote: options.quote }),
  ...(options?.replyChat === undefined ? {} : { from: options.replyChat }),
})

/** The message answered, wherever it is. */
export const answeredLine = (
  model: Model,
  reply: ReplyTarget,
): ChatLine | undefined =>
  lineIn(model, reply.from ?? reply.chatId, reply.messageId)

/**
 * Where a chosen part starts in the message's text; undefined when it is not
 * in it, as when more than the text was chosen. Spaces at its ends go.
 */
export const partOf = (text: string, chosen: string): Quote | undefined => {
  const part = chosen.trim()
  const position = part === '' ? -1 : text.indexOf(part)
  return position < 0 ? undefined : { text: part, position }
}

/** A chosen range of the message's text as its part. */
export const partAt = (text: string, start: number, end: number): Quote => {
  const chosen = text.slice(start, end)
  const lead = chosen.length - chosen.trimStart().length
  return { text: chosen.trim(), position: start + lead }
}

// Commands

/** What is chosen in a message on the page, if all of it is in there. */
const FindChosenPart = Command.make(
  'FindChosenPart',
  { args: { chatId: Schema.String, messageId: Schema.String } },
  ({ chatId, messageId }) =>
    Effect.sync(() => {
      const chosen = window.getSelection()
      const row = [
        ...document.querySelectorAll<HTMLElement>('[data-message-id]'),
      ].find(node => node.dataset['messageId'] === messageId)
      const inside =
        chosen !== null &&
        row !== undefined &&
        row.contains(chosen.anchorNode) &&
        row.contains(chosen.focusNode)
      return Message.FoundChosenPart({
        chatId,
        messageId,
        text: inside ? chosen.toString() : '',
      })
    }),
)

const ReadPart = Command.make('ReadPart', {}, () =>
  Effect.sync(() => {
    const field = document.getElementById(PART_FIELD)
    return Message.ChosePart({
      quote:
        field instanceof HTMLTextAreaElement
          ? partAt(field.value, field.selectionStart, field.selectionEnd)
          : { text: '', position: 0 },
    })
  }),
)

export const replyCommands = { FindChosenPart, ReadPart }

// Updates

const answer = ($: Step, reply: ReplyTarget): Step =>
  editLeft($).evolve({
    messageMenu: Option.none(),
    reply: Option.some(reply),
    composerFocus: asked => asked + 1,
  })

export const replyUpdates = {
  ClickedReplyPart: (
    $: Step,
    { chatId, messageId }: Of<'ClickedReplyPart'>,
  ): Step => $.run(FindChosenPart.make({ chatId, messageId })),
  FoundChosenPart: (
    $: Step,
    { chatId, messageId, text }: Of<'FoundChosenPart'>,
  ): Step => {
    const line = lineIn($.model, chatId, messageId)
    const quote = line === undefined ? undefined : partOf(line.text, text)
    return quote === undefined
      ? answer($, { chatId, messageId }).evolve({
          replyDialog: Option.some({ step: 'Part' as const, query: '' }),
        })
      : answer($, { chatId, messageId, quote })
  },
  OpenedReplyDialog: ($: Step): Step =>
    Option.match($.model.reply, {
      onNone: () => $,
      onSome: reply =>
        $.evolve({
          replyDialog: Option.some({
            step: canQuote($.model, reply)
              ? ('Part' as const)
              : ('Chats' as const),
            query: '',
          }),
        }),
    }),
  ClosedReplyDialog: ($: Step): Step =>
    $.evolve({ replyDialog: Option.none() }),
  ClickedUsePart: ($: Step): Step => $.run(ReadPart.make()),
  ChosePart: ($: Step, { quote }: Of<'ChosePart'>): Step =>
    $.evolve({
      replyDialog: Option.none(),
      reply: Option.map(({ quote: _quote, ...reply }) => ({
        ...reply,
        ...(quote.text === '' ? {} : { quote }),
      })),
      composerFocus: asked => asked + 1,
    }),
  ClickedReplyElsewhere: ($: Step): Step =>
    $.evolve({
      replyDialog: Option.some({ step: 'Chats' as const, query: '' }),
    }),
  UpdatedReplyQuery: ($: Step, { value }: Of<'UpdatedReplyQuery'>): Step =>
    $.evolve({
      replyDialog: Option.map(dialog => ({ ...dialog, query: value })),
    }),
  ChoseReplyChat: ($: Step, { chatId }: Of<'ChoseReplyChat'>): Step => {
    const reply = Option.getOrUndefined($.model.reply)
    if (reply === undefined) {
      return $
    }
    const { messageId, quote } = reply
    const from = reply.from ?? reply.chatId
    return openChatStep(
      $.evolve({ replyDialog: Option.none() }),
      chatId,
    ).evolve({
      reply: Option.some({
        chatId,
        messageId,
        ...(from === chatId ? {} : { from }),
        ...(quote === undefined ? {} : { quote }),
      }),
      composerFocus: asked => asked + 1,
    })
  },
}

// Views

const canQuote = (model: Model, reply: ReplyTarget): boolean =>
  canInChat(model, reply.chatId, 'quoteReplies') &&
  (answeredLine(model, reply)?.text ?? '') !== ''

/** Whether the bar above the message field opens the dialog. */
export const hasReplyDialog = (model: Model, reply: ReplyTarget): boolean =>
  canQuote(model, reply) || canInChat(model, reply.chatId, 'replyElsewhere')

const partStep = (model: Model, reply: ReplyTarget, h: Html.H<Message>) => [
  h.p
    .class('m-0 mb-2 text-[14px] text-tg-muted')
    .children(
      t(
        'Choose the part of the message to answer. With nothing chosen, the whole message is answered.',
      ),
    ),
  h.textarea
    .class(
      'h-40 w-full resize-none rounded-tg-field border border-tg-border bg-transparent p-2 text-[15px] leading-6 text-tg-text outline-none focus:border-tg-primary',
    )
    .attrs({
      id: PART_FIELD,
      readonly: '',
      'aria-label': t('Message to quote from'),
    })
    .value(answeredLine(model, reply)?.text ?? ''),
  h.div
    .class('mt-3 flex flex-wrap justify-end gap-1')
    .children(
      canInChat(model, reply.chatId, 'replyElsewhere')
        ? h.button
            .class(primaryButton)
            .attrs({ type: 'button' })
            .on('click', Message.ClickedReplyElsewhere())
            .children(t('Reply in another chat'))
        : null,
      h.button
        .class(primaryButton)
        .attrs({ type: 'button' })
        .on('click', Message.ClickedUsePart())
        .children(t('Quote')),
    ),
]

const chatsStep = (
  model: Model,
  reply: ReplyTarget,
  query: string,
  h: Html.H<Message>,
) => {
  const needle = query.trim().toLowerCase()
  const order = byOrder(model)
  const chats = (accountOfChat(model.accounts, reply.chatId)?.chats ?? [])
    .filter(
      chat =>
        chat.kind !== 'Channel' &&
        closedChat(model, chat.id) === undefined &&
        (needle === '' || chat.title.toLowerCase().includes(needle)),
    )
    .sort(order)
    .slice(0, MOST_CHATS)
  return [
    h.input
      .class(
        'mb-2 w-full rounded-tg-search border-2 border-transparent bg-tg-hover px-4 py-[0.4rem] text-[15px] text-tg-text outline-none placeholder:text-tg-muted focus:border-tg-primary pointer-coarse:text-[16px]',
      )
      .attrs({
        type: 'search',
        placeholder: t('Search'),
        'aria-label': t('Search chats to reply in'),
      })
      .value(query)
      .on('input', ({ value }) => Message.UpdatedReplyQuery({ value })),
    h.ul.class('m-0 max-h-[50dvh] list-none overflow-y-auto p-0').children(
      ...(chats.length === 0
        ? [
            h.li
              .class('px-3 py-6 text-center text-[14px] text-tg-muted')
              .children(t('No chats')),
          ]
        : chats.map(chat =>
            h.li.key(chat.id).children(
              h.button
                .class(
                  'flex w-full min-w-0 cursor-pointer items-center gap-3 rounded-tg-row border-0 bg-transparent px-2 py-1.5 text-left text-tg-text hover:bg-tg-hover',
                )
                .attrs({
                  type: 'button',
                  'aria-label': t('Reply in {chat}', { chat: chat.title }),
                })
                .on('click', Message.ChoseReplyChat({ chatId: chat.id }))
                .children(
                  avatar(model, chat, 'size-10 text-sm', h),
                  h.span
                    .class('truncate text-[15px] font-medium')
                    .children(...emojiText(chat.title, h)),
                ),
            ),
          )),
    ),
  ]
}

/** Which part is answered, or in which other chat. */
export const replyDialog = (model: Model, h: Html.H<Message>) => {
  const dialog = Option.getOrUndefined(model.replyDialog)
  const reply = Option.getOrUndefined(model.reply)
  if (dialog === undefined || reply === undefined) {
    return null
  }
  const title =
    dialog.step === 'Part' ? t('Quote a part') : t('Reply in another chat')
  return h.div.class(dialogBackdrop).children(
    h.div
      .class(dialogClass)
      .attrs({ role: 'dialog', 'aria-modal': 'true', 'aria-label': title })
      .children(
        h.div.class('mb-3 flex items-center gap-2').children(
          h.span.class('flex shrink-0 text-tg-primary').children(replyIcon(h)),
          h.h2.class('m-0 flex-1 text-[17px] font-semibold').children(title),
          h.button
            .class(
              'flex size-9 cursor-pointer items-center justify-center rounded-tg-round border-0 bg-transparent text-tg-muted hover:bg-tg-hover',
            )
            .attrs({ type: 'button', 'aria-label': t('Close') })
            .on('click', Message.ClosedReplyDialog())
            .children(closeIcon(h)),
        ),
        ...(dialog.step === 'Part'
          ? partStep(model, reply, h)
          : chatsStep(model, reply, dialog.query, h)),
      ),
  )
}
