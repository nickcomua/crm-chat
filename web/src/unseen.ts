/**
 * The "@" and heart buttons over an open chat: messages that name this
 * account, and its own messages others reacted to, that were not seen yet.
 * Each press goes to the next one, oldest first; a right click or a long
 * press sees them all. For the networks that keep count of them
 * (`unseenMentions`, `unseenReactions`).
 *
 * Opening a chat reads its newest messages, and with them what is unseen in
 * them, so the network is asked which those are first (`holdsReads`).
 */
import * as Effect from 'effect/Effect'
import * as Option from 'effect/Option'
import * as Schema from 'effect/Schema'
import { Command, type Component } from 'effect/ui'
import type { Html } from 'effect/ui/html'

import { isGhost } from './ghost'
import { heartIcon } from './icons'
import { type Model, jumpTo, markMessages, markOpenRead } from './main'
import { Message } from './message'
import { canInChat } from './networks'
import { accountCall } from './telegram'
import { type Shown, type Unseen, UnseenKind } from './unseenSchema'
import { english, t } from './words'

type Step = Component.Step<Model, Message, never>
type Of<T extends Message['_tag']> = Extract<Message, { readonly _tag: T }>

const KINDS = ['mention', 'reaction'] as const

const FEATURE = {
  mention: 'unseenMentions',
  reaction: 'unseenReactions',
} as const

const idList = Schema.decodeUnknownOption(Schema.Array(Schema.String))

// Commands

export const LoadUnseen = Command.make(
  'LoadUnseen',
  {
    args: {
      accountId: Schema.String,
      chatId: Schema.String,
      kind: UnseenKind,
    },
  },
  ({ accountId, chatId, kind }) =>
    Effect.tryPromise(() =>
      accountCall(accountId, 'unseen', { chatId, kind }),
    ).pipe(
      Effect.map(value => Option.getOrElse(idList(value), () => [])),
      // Without them the chat opens as it does where nobody counts them.
      Effect.orElseSucceed((): ReadonlyArray<string> => []),
      Effect.map(ids => Message.LoadedUnseen({ chatId, kind, ids })),
    ),
)

export const SeeAll = Command.make(
  'SeeAll',
  {
    args: {
      accountId: Schema.String,
      chatId: Schema.String,
      kind: UnseenKind,
    },
  },
  ({ accountId, chatId, kind }) =>
    Effect.tryPromise(() =>
      accountCall(accountId, 'see_all', { chatId, kind }),
    ).pipe(Effect.ignore, Effect.as(Message.CompletedQuietly())),
)

// Rules

const none = (chatId: string): Unseen => ({
  chatId,
  mention: [],
  reaction: [],
  asking: [],
})

const stateOf = (model: Model, chatId: string): Unseen =>
  Option.getOrElse(
    Option.filter(model.unseen, unseen => unseen.chatId === chatId),
    () => none(chatId),
  )

const countOf = (model: Model, chatId: string, kind: UnseenKind): number => {
  const face = model.faces.find(known => known.id === chatId)
  return (kind === 'mention' ? face?.mentions : face?.reactions) ?? 0
}

const asks = ($: Step, chatId: string, kinds: ReadonlyArray<UnseenKind>) =>
  kinds.length === 0
    ? $
    : $.evolve({
        unseen: Option.some({
          ...stateOf($.model, chatId),
          asking: [...new Set([...stateOf($.model, chatId).asking, ...kinds])],
        }),
      }).run(
        ...kinds.map(kind =>
          LoadUnseen.make({
            accountId: $.model.selectedAccountId,
            chatId,
            kind,
          }),
        ),
      )

/** A chat opens: what is unseen in it, where the network counts some. */
export const askUnseen = ($: Step, chatId: string): Step =>
  $.model.fixturePreview
    ? $
    : asks(
        $,
        chatId,
        KINDS.filter(
          kind =>
            canInChat($.model, chatId, FEATURE[kind]) &&
            countOf($.model, chatId, kind) > 0,
        ),
      )

/** The open chat's row changed: more reactions than before are asked for. */
export const moreUnseen = (
  $: Step,
  chatId: string,
  before:
    | {
        readonly mentions?: number | undefined
        readonly reactions?: number | undefined
      }
    | undefined,
): Step =>
  $.model.fixturePreview || !Option.contains($.model.maybeOpenChatId, chatId)
    ? $
    : asks(
        $,
        chatId,
        KINDS.filter(
          kind =>
            canInChat($.model, chatId, FEATURE[kind]) &&
            countOf($.model, chatId, kind) >
              ((kind === 'mention' ? before?.mentions : before?.reactions) ??
                0),
        ),
      )

/** Whether the chat's messages wait to be marked read (see the top). */
export const holdsReads = (
  model: Pick<Model, 'unseen'>,
  chatId: string,
): boolean =>
  Option.exists(
    model.unseen,
    unseen => unseen.chatId === chatId && unseen.asking.length > 0,
  )

const without = (unseen: Unseen, seen: ReadonlyArray<string>): Unseen => ({
  ...unseen,
  mention: unseen.mention.filter(id => !seen.includes(id)),
  reaction: unseen.reaction.filter(id => !seen.includes(id)),
})

/** Of the open chat's messages, the ones between those two. */
const between = (
  model: Model,
  chatId: string,
  { from, to }: Shown,
): ReadonlyArray<string> => {
  const lines = model.faces.find(face => face.id === chatId)?.lines ?? []
  const first = lines.findIndex(line => line.id === from)
  const last = lines.findIndex(line => line.id === to)
  return first < 0
    ? []
    : lines
        .slice(first, last < 0 ? undefined : last + 1)
        .flatMap(({ id }) => (id === undefined ? [] : [id]))
}

/** The unseen ones that are on the screen now are seen. */
const seenBetween = ($: Step, chatId: string, shown: Shown): Step => {
  const unseen = unseenIds($.model, chatId)
  return unseen.length === 0
    ? $
    : seenUnseen(
        $,
        chatId,
        between($.model, chatId, shown).filter(id => unseen.includes(id)),
      )
}

/**
 * What the thread has on the screen. Kept once it rests there, for the
 * unseen ones that come later: while it scrolls, each row would draw the
 * page anew.
 */
export const showsMessages = (
  $: Step,
  chatId: string,
  shown: Shown | undefined,
  resting = false,
): Step => {
  if (
    shown === undefined ||
    !Option.contains($.model.maybeOpenChatId, chatId)
  ) {
    return $
  }
  const next =
    resting &&
    !Option.exists(
      $.model.onScreen,
      known => known.from === shown.from && known.to === shown.to,
    )
      ? $.evolve({ onScreen: Option.some(shown) })
      : $
  return seenBetween(next, chatId, shown)
}

/** These of the unseen ones are seen; nobody sees one in a locked app. */
const seenUnseen = ($: Step, chatId: string, ids: ReadonlyArray<string>) =>
  ids.length === 0 || $.model.appLock.locked
    ? $
    : see(
        $.evolve({ unseen: Option.map(unseen => without(unseen, ids)) }),
        chatId,
        ids,
      )

/** The unseen messages of the open chat, for the thread to say which show. */
export const unseenIds = (
  model: Model,
  chatId: string,
): ReadonlyArray<string> => {
  const { mention, reaction } = stateOf(model, chatId)
  return mention.length + reaction.length === 0
    ? []
    : [...new Set([...mention, ...reaction])]
}

// A reaction is seen with its message, also one read long ago.
const see = ($: Step, chatId: string, ids: ReadonlyArray<string>): Step =>
  $.model.fixturePreview || isGhost($.model, chatId)
    ? $
    : markMessages($, chatId, ids)

// Updates

/** The handlers of the messages in `unseenSchema.ts`. */
export const unseenUpdates = {
  LoadedUnseen: ($: Step, { chatId, kind, ids }: Of<'LoadedUnseen'>): Step => {
    const { model } = $
    // The person has left the chat since.
    if (!Option.exists(model.unseen, unseen => unseen.chatId === chatId)) {
      return $
    }
    const next = $.evolve({
      unseen: Option.map(unseen => ({
        ...unseen,
        [kind]: ids,
        asking: unseen.asking.filter(asked => asked !== kind),
      })),
    })
    if (holdsReads(next.model, chatId)) {
      return next
    }
    // Before the thread has said what it shows, it says so soon.
    const seen = Option.match(model.onScreen, {
      onNone: () => next,
      onSome: shown => seenBetween(next, chatId, shown),
    })
    const lines = model.faces.find(face => face.id === chatId)?.lines ?? []
    return markOpenRead(seen, chatId, lines)
  },
  ClickedUnseen: ($: Step, { kind }: Of<'ClickedUnseen'>): Step => {
    const unseen = Option.getOrUndefined($.model.unseen)
    const id = unseen?.[kind][0]
    return unseen === undefined || id === undefined
      ? $
      : jumpTo(seenUnseen($, unseen.chatId, [id]), unseen.chatId, id)
  },
  SawAllUnseen: ($: Step, { kind }: Of<'SawAllUnseen'>): Step => {
    const unseen = Option.getOrUndefined($.model.unseen)
    if (unseen === undefined) {
      return $
    }
    const next = $.evolve({
      unseen: Option.some({ ...unseen, [kind]: [] }),
    })
    return $.model.fixturePreview || isGhost($.model, unseen.chatId)
      ? next
      : next.run(
          SeeAll.make({
            accountId: $.model.selectedAccountId,
            chatId: unseen.chatId,
            kind,
          }),
        )
  },
}

// View

const LABELS = {
  mention: [
    english('Go to the next mention'),
    english('Right click: all mentions seen'),
  ],
  reaction: [
    english('Go to the next reaction to you'),
    english('Right click: all reactions seen'),
  ],
} as const

/** The buttons, over the thread's corner with the others. */
export const unseenButtons = (
  model: Model,
  chatId: string,
  className: string,
  h: Html.H<Message>,
) =>
  KINDS.flatMap(kind => {
    const count = stateOf(model, chatId)[kind].length
    const [label, all] = LABELS[kind]
    return count === 0
      ? []
      : [
          h.button
            .key(kind)
            .class(`${className} relative`)
            .attrs({
              type: 'button',
              'aria-label': `${t(label)} (${count})`,
              title: `${t(label)}. ${t(all)}`,
            })
            .on('click', Message.ClickedUnseen({ kind }))
            .on('contextmenu', () => Message.SawAllUnseen({ kind }), {
              preventDefault: true,
            })
            .children(
              kind === 'mention'
                ? h.span
                    .class('text-[1.25rem] leading-none font-medium')
                    .attr('aria-hidden', 'true')
                    .children('@')
                : heartIcon(h),
              h.span
                .class(
                  'absolute -top-1 left-1/2 min-w-5 -translate-x-1/2 rounded-tg-badge bg-tg-primary px-1.5 text-center text-[11px] leading-5 font-medium text-tg-primary-text',
                )
                .attr('aria-hidden', 'true')
                .children(String(count)),
            ),
        ]
  })
