/**
 * Search with filters (`searchFilters`): words, a kind of message, and days
 * from and to; in the open chat, in every chat, or among the posts of
 * public channels (`publicPosts`). Results come a page at a time, to the
 * last one there is. A hashtag in a message opens it. The calendar in the
 * chat's search goes to a day (`jumpToDate`).
 */
import * as Effect from 'effect/Effect'
import * as Equal from 'effect/Equal'
import * as Option from 'effect/Option'
import * as Schema from 'effect/Schema'
import { Command, type Component } from 'effect/ui'
import type { Html } from 'effect/ui/html'

import type { StoredFace } from './chatFace'
import {
  type Finder,
  FinderAsk,
  type FinderKind,
  type FinderScope,
  newFinder,
} from './finderSchema'
import type { Model } from './main'
import { Message } from './message'
import { accountIdOf, canInChat } from './networks'
import { dialogBackdrop, previewText, primaryButton } from './overlays'
import { emojiText } from './richText'
import { SIDE_SCROLL } from './sideScroll'
import {
  accountCall,
  decodeFace,
  desktopFailure,
  lineFrom,
  messagesFrom,
} from './telegram'
import { searchedChat } from './topics'
import { english, t, told } from './words'

type Step = Component.Step<Model, Message, never>
type Of<T extends Message['_tag']> = Extract<Message, { readonly _tag: T }>

/** A day's first second here, Unix; undefined when it is no day. */
export const dayStart = (value: string, later = 0): number | undefined => {
  const day = /^(\d{4})-(\d{2})-(\d{2})$/.exec(value)
  return day === null
    ? undefined
    : Math.floor(
        new Date(
          Number(day[1]),
          Number(day[2]) - 1,
          Number(day[3]) + later,
        ).getTime() / 1000,
      )
}

/** The search as crates/core's `SearchQuery` reads it. */
export const queryOf = (ask: FinderAsk, from?: string) => ({
  chatId: ask.scope === 'chat' ? ask.chatId : '',
  text: ask.text.trim(),
  ...(ask.kind === '' ? {} : { kind: ask.kind }),
  after: dayStart(ask.after) ?? 0,
  // Up to the end of the day named.
  before: dayStart(ask.before, 1) ?? 0,
  public: ask.scope === 'public',
  ...(from === undefined ? {} : { from }),
})

const Page = Schema.Struct({
  messages: Schema.Array(
    Schema.Struct({ chatId: Schema.String, message: Schema.Unknown }),
  ),
  chats: Schema.optional(Schema.Array(Schema.Unknown)),
  next: Schema.optional(Schema.String),
  refusal: Schema.optional(Schema.String),
})

export const FindMessages = Command.make(
  'FindMessages',
  { args: { ask: FinderAsk, from: Schema.optional(Schema.String) } },
  ({ ask, from }) => {
    const asked = { ask, ...(from === undefined ? {} : { from }) }
    return Effect.tryPromise(() =>
      accountCall(ask.accountId, 'find_messages', {
        query: queryOf(ask, from),
      }),
    ).pipe(
      Effect.flatMap(Schema.decodeUnknownEffect(Page)),
      Effect.match({
        onSuccess: page =>
          Message.LoadedFinder({
            ...asked,
            results: page.messages.flatMap(({ chatId, message }) =>
              messagesFrom([message]).map(found => ({
                chatId,
                line: lineFrom(found),
              })),
            ),
            faces: (page.chats ?? []).flatMap(decodeFace),
            ...(page.next === undefined ? {} : { next: page.next }),
            note: told(page.refusal ?? ''),
          }),
        onFailure: error =>
          Message.LoadedFinder({
            ...asked,
            results: [],
            faces: [],
            note: desktopFailure('cause' in error ? error.cause : error),
          }),
      }),
    )
  },
)

export const FindDay = Command.make(
  'FindDay',
  {
    args: {
      accountId: Schema.String,
      chatId: Schema.String,
      date: Schema.Number,
    },
  },
  ({ accountId, chatId, date }) =>
    Effect.tryPromise(() =>
      accountCall(accountId, 'message_at', { chatId, date }),
    ).pipe(
      Effect.match({
        onSuccess: value =>
          Message.FoundDay({
            chatId,
            ...(typeof value === 'string' ? { messageId: value } : {}),
          }),
        onFailure: error =>
          Message.FoundDay({ chatId, error: desktopFailure(error.cause) }),
      }),
    ),
)

export type FinderSteps = {
  readonly jumpTo: (step: Step, chatId: string, messageId: string) => Step
  readonly send: (step: Step, chatId: string, text: string) => Step
  readonly openFace: (step: Step, face: StoredFace) => Step
}

/** Every account's chats. */
const chatsOf = (model: Model) =>
  model.accounts.flatMap(account => account.chats)

/** Whether there is something to look for. */
const askable = (ask: FinderAsk): boolean =>
  ask.scope === 'public'
    ? ask.text.trim() !== ''
    : ask.text.trim() !== '' ||
      ask.kind !== '' ||
      ask.after !== '' ||
      ask.before !== ''

const search = ($: Step, ask: FinderAsk): Step => {
  const next = $.evolve({
    finder: Option.some({
      ...newFinder(ask),
      status: askable(ask) ? ('Loading' as const) : ('Idle' as const),
      asked: Option.some(ask),
    }),
  })
  return $.model.fixturePreview || !askable(ask)
    ? next
    : next.run(FindMessages.make({ ask }))
}

/** Any day. */
const anyDay = (): Pick<FinderAsk, 'after' | 'before'> => ({
  after: '',
  before: '',
})

export const finderUpdates = (steps: FinderSteps) => ({
  ClickedFinder: ($: Step, { chatId, accountId }: Of<'ClickedFinder'>): Step =>
    // From the chat list the words are there: they are looked for at once.
    chatId === ''
      ? search($, {
          accountId: accountId ?? $.model.selectedAccountId,
          chatId,
          scope: 'all',
          text: $.model.query,
          kind: '',
          ...anyDay(),
        })
      : $.evolve({
          headerMenuOpen: false,
          finder: Option.some(
            newFinder({
              accountId: accountIdOf($.model, chatId),
              chatId,
              scope: 'chat',
              text: $.model.chatSearch.query,
              kind: '',
              ...anyDay(),
            }),
          ),
        }),
  ClickedTag: ($: Step, { tag }: Of<'ClickedTag'>): Step => {
    const chatId = Option.getOrElse($.model.maybeOpenChatId, () => '')
    if (chatId === '' || $.model.fixturePreview) {
      return $
    }
    if (tag.startsWith('/')) {
      // Only to a bot that is here.
      return ($.model.extras.menus[chatId]?.commands ?? []).length === 0
        ? $
        : steps.send($, chatId, tag)
    }
    return canInChat($.model, chatId, 'searchFilters')
      ? search($, {
          accountId: accountIdOf($.model, chatId),
          chatId,
          scope: 'all',
          text: tag,
          kind: '',
          ...anyDay(),
        })
      : $.evolve({ query: tag })
  },
  // Words wait for Enter; a filter searches at once.
  ChangedFinder: ($: Step, { ask }: Of<'ChangedFinder'>): Step =>
    Option.match($.model.finder, {
      onNone: () => $,
      onSome: finder =>
        ask.text === finder.ask.text
          ? search($, ask)
          : $.evolve({ finder: Option.some({ ...finder, ask }) }),
    }),
  SubmittedFinder: ($: Step): Step =>
    Option.match($.model.finder, {
      onNone: () => $,
      onSome: finder => search($, finder.ask),
    }),
  LoadedFinder: (
    $: Step,
    { ask, from, results, faces, next, note }: Of<'LoadedFinder'>,
  ): Step =>
    Option.match($.model.finder, {
      onNone: () => $,
      onSome: finder =>
        // An answer to a search since changed.
        !Option.exists(finder.asked, asked => Equal.equals(asked, ask)) ||
        (from !== undefined && from !== finder.next)
          ? $
          : $.evolve({
              finder: Option.some({
                ask: finder.ask,
                asked: finder.asked,
                status: 'Done' as const,
                results: [...finder.results, ...results],
                faces: [...finder.faces, ...faces],
                ...(next === undefined ? {} : { next }),
                note,
              }),
            }),
    }),
  ClickedMoreFinder: ($: Step): Step =>
    Option.match($.model.finder, {
      onNone: () => $,
      onSome: finder => {
        const asked = Option.getOrUndefined(finder.asked)
        return finder.next === undefined ||
          finder.status === 'Loading' ||
          asked === undefined
          ? $
          : $.evolve({
              finder: Option.some({ ...finder, status: 'Loading' as const }),
            }).run(FindMessages.make({ ask: asked, from: finder.next }))
      },
    }),
  ClickedFinderResult: (
    $: Step,
    { chatId, messageId }: Of<'ClickedFinderResult'>,
  ): Step => {
    const face = Option.getOrUndefined($.model.finder)?.faces.find(
      known => known.id === chatId,
    )
    const closed = $.evolve({ finder: Option.none() })
    const listed = chatsOf($.model).some(chat => chat.id === chatId)
    return steps.jumpTo(
      face === undefined || listed ? closed : steps.openFace(closed, face),
      chatId,
      messageId,
    )
  },
  ClosedFinder: ($: Step): Step => $.evolve({ finder: Option.none() }),
  ChoseDay: ($: Step, { chatId, value }: Of<'ChoseDay'>): Step => {
    const date = dayStart(value)
    return date === undefined || $.model.fixturePreview
      ? $
      : $.run(
          FindDay.make({
            accountId: accountIdOf($.model, chatId),
            chatId,
            date,
          }),
        )
  },
  FoundDay: ($: Step, { chatId, messageId, error }: Of<'FoundDay'>): Step =>
    searchedChat($.model) !== chatId
      ? $
      : messageId === undefined
        ? $.evolve({ notice: error ?? t('There are no messages here') })
        : steps.jumpTo($, chatId, messageId),
})

export const finderBack = (model: Model): Option.Option<Message> =>
  Option.map(model.finder, () => Message.ClosedFinder())

// The views.

const KINDS: ReadonlyArray<readonly [FinderKind, string]> = [
  ['', english('All')],
  ['media', english('Photos and videos')],
  ['files', english('Files')],
  ['links', english('Links')],
  ['music', english('Music')],
  ['voice', english('Voice')],
  ['gifs', english('GIFs')],
]

const SCOPES = {
  chat: english('This chat'),
  all: english('All chats'),
  public: english('Public posts'),
} as const

const tab = (
  label: string,
  selected: boolean,
  message: Message,
  h: Html.H<Message>,
) =>
  h.button
    .key(label)
    .class(
      `shrink-0 cursor-pointer rounded-tg-pill border-0 px-3 py-1.5 text-[14px] ${selected ? 'bg-tg-primary text-tg-primary-text' : 'bg-tg-hover text-tg-text'}`,
    )
    .attrs({
      type: 'button',
      role: 'tab',
      'aria-selected': selected ? 'true' : 'false',
    })
    .on('click', message)
    .children(label)

const field =
  'min-w-0 rounded-tg-field border-2 border-tg-border bg-transparent px-2 py-1.5 text-[15px] text-tg-text outline-none focus:border-tg-primary pointer-coarse:text-[16px]'

const day = (
  label: string,
  name: string,
  value: string,
  change: (value: string) => Message,
  h: Html.H<Message>,
) =>
  h.label
    .key(label)
    .class('flex min-w-0 flex-1 items-center gap-2 text-[14px] text-tg-muted')
    .children(
      label,
      h.input
        .class(`${field} flex-1`)
        .attrs({ type: 'date', 'aria-label': name })
        .value(value)
        .on('change', event => change(event.value)),
    )

const resultRow = (
  model: Model,
  finder: Finder,
  { chatId, line }: Finder['results'][number],
  h: Html.H<Message>,
) => {
  const title =
    chatsOf(model).find(chat => chat.id === chatId)?.title ??
    finder.faces.find(face => face.id === chatId)?.title ??
    t('Chat')
  const who = line.mine ? t('You') : (line.sender?.name ?? '')
  return h.li.key(`${chatId}/${line.id ?? ''}`).children(
    h.button
      .class(
        'tg-finder-result flex w-full cursor-pointer flex-col gap-0.5 rounded-tg-item border-0 bg-transparent px-2 py-2 text-left text-tg-text hover:bg-tg-hover',
      )
      .attrs({ type: 'button' })
      .on(
        'click',
        Message.ClickedFinderResult({ chatId, messageId: line.id ?? '' }),
      )
      .children(
        h.span
          .class('flex w-full items-baseline justify-between gap-3')
          .children(
            h.span
              .class('min-w-0 truncate text-[14px] font-semibold')
              .children(
                ...emojiText(
                  who === '' || who === title ? title : `${title} · ${who}`,
                  h,
                ),
              ),
            h.span
              .class('shrink-0 text-[13px] text-tg-muted')
              .children(line.time),
          ),
        h.span
          .class('block w-full truncate text-[15px]')
          .children(...emojiText(previewText(line), h)),
      ),
  )
}

export const finderDialog = (model: Model, h: Html.H<Message>) => {
  const finder = Option.getOrUndefined(model.finder)
  if (finder === undefined) {
    return null
  }
  const { ask, status, results, note } = finder
  const change = (part: Partial<FinderAsk>): Message =>
    Message.ChangedFinder({ ask: { ...ask, ...part } })
  const scopes: ReadonlyArray<FinderScope> = [
    ...(ask.chatId === '' ? [] : (['chat'] as const)),
    'all',
    ...(publicHere(model, ask.accountId) ? (['public'] as const) : []),
  ]
  return h.div.class(dialogBackdrop).children(
    h.div
      .class(
        'tg-finder animate-menu-in flex h-[calc(100dvh-2rem)] max-h-[44rem] w-full max-w-[32rem] flex-col gap-2 rounded-tg-panel bg-tg-panel p-4 text-tg-text shadow-tg-panel',
      )
      .attrs({
        role: 'dialog',
        'aria-modal': 'true',
        'aria-label': t('Find messages'),
        'aria-busy': status === 'Loading' ? 'true' : 'false',
      })
      .children(
        h.div.class('flex items-center gap-2').children(
          h.input
            .class(`${field} flex-1`)
            .attrs({
              type: 'search',
              placeholder: t('Words or #hashtag'),
              'aria-label': t('Find'),
              autofocus: '',
            })
            .value(ask.text)
            .on('input', ({ value }) => change({ text: value }))
            .on('keydown', ({ key }) =>
              key === 'Enter' ? Message.SubmittedFinder() : undefined,
            ),
          h.button
            .class(primaryButton)
            .attrs({ type: 'button' })
            .on('click', Message.SubmittedFinder())
            .children(t('Find')),
        ),
        h.div
          .class(`flex shrink-0 gap-1.5 overflow-x-auto ${SIDE_SCROLL}`)
          .attrs({ role: 'tablist', 'aria-label': t('Where') })
          .children(
            ...scopes.map(scope =>
              tab(t(SCOPES[scope]), ask.scope === scope, change({ scope }), h),
            ),
          ),
        ask.scope === 'public'
          ? null
          : h.div
              .key('kinds')
              .class(`flex shrink-0 gap-1.5 overflow-x-auto ${SIDE_SCROLL}`)
              .attrs({ role: 'tablist', 'aria-label': t('Kind') })
              .children(
                ...KINDS.map(([kind, label]) =>
                  tab(t(label), ask.kind === kind, change({ kind }), h),
                ),
              ),
        ask.scope === 'public'
          ? null
          : h.div
              .key('days')
              .class('flex shrink-0 gap-2')
              .children(
                day(
                  t('From##date'),
                  t('From date'),
                  ask.after,
                  after => change({ after }),
                  h,
                ),
                day(
                  t('To##date'),
                  t('To date'),
                  ask.before,
                  before => change({ before }),
                  h,
                ),
              ),
        h.ul
          .class(
            'm-0 flex min-h-0 flex-1 list-none flex-col overflow-y-auto p-0',
          )
          .attr('aria-label', t('Found'))
          .children(
            ...results.map(found => resultRow(model, finder, found, h)),
            finder.next === undefined || status === 'Loading'
              ? null
              : h.li
                  .key('more')
                  .children(
                    h.button
                      .class(primaryButton)
                      .attrs({ type: 'button' })
                      .on('click', Message.ClickedMoreFinder())
                      .children(t('Show more')),
                  ),
          ),
        h.div.class('flex items-center justify-between gap-2').children(
          h.span
            .class('text-[14px] text-tg-muted')
            .attr('role', 'status')
            .children(
              status === 'Loading'
                ? t('Searching…')
                : note !== ''
                  ? note
                  : status === 'Done' && results.length === 0
                    ? t('Nothing found')
                    : status === 'Done' && finder.next === undefined
                      ? t('That is all')
                      : '',
            ),
          h.button
            .class(primaryButton)
            .attrs({ type: 'button' })
            .on('click', Message.ClosedFinder())
            .children(t('Close')),
        ),
      ),
  )
}

/** Whether the account's network finds public posts. */
const publicHere = (model: Model, accountId: string): boolean => {
  const chat = model.accounts.find(account => account.id === accountId)
    ?.chats[0]
  return chat !== undefined && canInChat(model, chat.id, 'publicPosts')
}
