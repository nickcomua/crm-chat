/**
 * Suggestions while a message is written, over the field: the chat's people
 * after "@", hashtags written before after "#", emoji by their names after
 * ":", and the account's stickers when the text is one emoji. The arrow keys
 * go through them, Enter or Tab takes one, Escape closes them.
 *
 * People and hashtags are the network's (`suggestMentions`, `hashtags`);
 * emoji are the page's own, and stickers those of the sticker panel.
 */
import * as Effect from 'effect/Effect'
import * as Option from 'effect/Option'
import * as Schema from 'effect/Schema'
import { Command, type Component } from 'effect/ui'
import type { Html } from 'effect/ui/html'

import { searchStickers } from './across'
import { emojiNamed, onlyEmoji } from './emoji'
import type { FieldEvent } from './emojiField'
import {
  type Model,
  loadPeople,
  loadStickers,
  replaceInDraft,
  sendSticker,
} from './main'
import { loaded } from './mediaView'
import { Message } from './message'
import { canInChat, selectedNetwork, takesStickers } from './networks'
import { stickerImage } from './overlays'
import { emojiText } from './richText'
import {
  type Caret,
  Mentionable,
  type SuggestFor,
  type Suggestions,
} from './suggestSchema'
import { accountCall } from './telegram'

type Step = Component.Step<Model, Message, never>
type Of<T extends Message['_tag']> = Extract<Message, { readonly _tag: T }>

/** A pause this long in typing before the network is asked. */
const PAUSE_MS = 150

const MOST_EMOJI = 24
const MOST_STICKERS = 24

// Commands

const list = <S extends Schema.Codec<unknown, unknown>>(
  schema: S,
  accountId: string,
  command: string,
  args: Record<string, unknown>,
): Effect.Effect<ReadonlyArray<S['Type']>> =>
  Effect.sleep(PAUSE_MS).pipe(
    Effect.andThen(
      Effect.tryPromise(() => accountCall(accountId, command, args)),
    ),
    Effect.flatMap(Schema.decodeUnknownEffect(Schema.Array(schema))),
    // Typing goes on without them.
    Effect.orElseSucceed((): ReadonlyArray<S['Type']> => []),
  )

export const FindPeopleToName = Command.make(
  'FindPeopleToName',
  {
    args: {
      accountId: Schema.String,
      chatId: Schema.String,
      query: Schema.String,
    },
  },
  ({ accountId, chatId, query }) =>
    list(Mentionable, accountId, 'mentionable', { chatId, query }).pipe(
      Effect.map(people =>
        Message.FoundPeopleToName({ chatId, query, people }),
      ),
    ),
)

export const FindHashtags = Command.make(
  'FindHashtags',
  { args: { accountId: Schema.String, query: Schema.String } },
  ({ accountId, query }) =>
    list(Schema.String, accountId, 'hashtags', { prefix: query }).pipe(
      Effect.map(hashtags => Message.FoundHashtags({ query, hashtags })),
    ),
)

export const FindEmojiStickers = Command.make(
  'FindEmojiStickers',
  { args: { accountId: Schema.String, query: Schema.String } },
  ({ accountId, query }) =>
    Effect.sleep(PAUSE_MS).pipe(
      Effect.andThen(Effect.tryPromise(() => searchStickers(accountId, query))),
      Effect.orElseSucceed(() => []),
      Effect.map(stickers => Message.FoundEmojiStickers({ query, stickers })),
    ),
)

// Rules

// A mark at the text's start or after a space or an opening bracket, and
// what is typed of the word after it.
const AT = /(?:^|[\s([{"'])([@#:])([\p{L}\p{N}_.+-]*)$/u

/** What the caret stands in, if suggestions could help there. */
export const wantedAt = (
  text: string,
  caret: Caret,
): SuggestFor | undefined => {
  if (caret.start !== caret.end) {
    return undefined
  }
  if (onlyEmoji(text) === 1 && caret.end === text.length) {
    return { kind: 'stickers', query: text.trim(), from: 0, to: text.length }
  }
  const found = AT.exec(text.slice(0, caret.end))
  const query = found?.[2] ?? ''
  const at = { query, from: caret.end - query.length - 1, to: caret.end }
  switch (found?.[1]) {
    case '@':
      return { kind: 'people', ...at }
    case '#':
      return query === '' ? undefined : { kind: 'hashtags', ...at }
    // ":)" and "12:30" are not names; one letter would match everything.
    case ':':
      return query.length >= 2 ? { kind: 'emoji', ...at } : undefined
    default:
      return undefined
  }
}

const nothing = (wanted: SuggestFor): Suggestions => ({
  for: wanted,
  people: [],
  hashtags: [],
  emoji: [],
  stickers: [],
  at: 0,
})

/** How many are offered. */
export const countOf = (shown: Suggestions): number =>
  shown[shown.for.kind].length

const MARKS = { people: '@', hashtags: '#', emoji: ':', stickers: '' }

/** What is offered over the field, while the text it is for is there: it
 *  takes the arrows and Enter. */
export const offered = (model: Model): Suggestions | undefined =>
  Option.getOrUndefined(
    Option.filter(
      model.suggestions,
      shown =>
        countOf(shown) > 0 &&
        model.draft.slice(shown.for.from, shown.for.to).trim() ===
          `${MARKS[shown.for.kind]}${shown.for.query}`,
    ),
  )

const same = (a: SuggestFor, b: SuggestFor) =>
  a.kind === b.kind && a.query === b.query && a.from === b.from

/** The text or the caret changed: what is offered now. */
export const suggest = ($: Step): Step => {
  const { model } = $
  const chatId = Option.getOrUndefined(model.maybeOpenChatId)
  const end = model.draft.length
  const wanted =
    chatId === undefined
      ? undefined
      : wantedAt(
          model.draft,
          Option.getOrElse(model.caret, () => ({ start: end, end })),
        )
  if (wanted === undefined || chatId === undefined) {
    return Option.isNone(model.suggestions) &&
      Option.isNone(model.suggestionsClosed)
      ? $
      : $.evolve({
          suggestions: Option.none(),
          suggestionsClosed: Option.none(),
        })
  }
  // Closed with Escape: until another one is begun.
  if (Option.contains(model.suggestionsClosed, wanted.from)) {
    return $
  }
  const before = Option.getOrUndefined(model.suggestions)
  if (before !== undefined && same(before.for, wanted)) {
    return $
  }
  if (wanted.kind === 'emoji') {
    return $.evolve({
      suggestions: Option.some({
        ...nothing(wanted),
        emoji: emojiNamed(wanted.query, MOST_EMOJI),
      }),
    })
  }
  const accountId = model.selectedAccountId
  const allowed =
    !model.fixturePreview &&
    accountId !== '' &&
    (wanted.kind === 'people'
      ? canInChat(model, chatId, 'suggestMentions')
      : wanted.kind === 'hashtags'
        ? canInChat(model, chatId, 'hashtags')
        : // An edited message cannot become a sticker.
          Option.isNone(model.editing) && takesStickers(selectedNetwork(model)))
  if (!allowed) {
    return $.evolve({ suggestions: Option.none() })
  }
  // The last ones stay until the new ones are here, so the list does not
  // blink with each letter.
  const next = $.evolve({
    suggestions: Option.some(
      before?.for.kind === wanted.kind
        ? { ...before, for: wanted, at: 0 }
        : nothing(wanted),
    ),
  })
  const { query } = wanted
  switch (wanted.kind) {
    case 'people':
      return next.run(FindPeopleToName.make({ accountId, chatId, query }))
    case 'hashtags':
      return next.run(FindHashtags.make({ accountId, query }))
    case 'stickers':
      return next.run(FindEmojiStickers.make({ accountId, query }))
  }
}

const found = (
  $: Step,
  kind: SuggestFor['kind'],
  query: string,
  items: Partial<Suggestions>,
): Step =>
  Option.exists(
    $.model.suggestions,
    shown => shown.for.kind === kind && shown.for.query === query,
  )
    ? $.evolve({
        suggestions: Option.map(shown => ({ ...shown, ...items, at: 0 })),
      })
    : $

const take = ($: Step, index: number): Step => {
  const shown = Option.getOrUndefined($.model.suggestions)
  if (shown === undefined) {
    return $
  }
  const { from, to, kind } = shown.for
  const closed = $.evolve({ suggestions: Option.none() })
  if (kind === 'stickers') {
    const sticker = shown.stickers[index]
    return sticker === undefined
      ? $
      : sendSticker(replaceInDraft(closed, 0, to, ''), sticker)
  }
  const text =
    kind === 'people'
      ? shown.people[index]?.insert
      : kind === 'hashtags'
        ? shown.hashtags[index] === undefined
          ? undefined
          : `#${shown.hashtags[index]}`
        : shown.emoji[index]
  return text === undefined
    ? $
    : replaceInDraft(closed, from, to, kind === 'emoji' ? text : `${text} `)
}

/** What the message field reports (emojiField.ts). */
export const written = (event: FieldEvent): Message => {
  switch (event.kind) {
    case 'input':
      return Message.UpdatedDraft({
        value: event.text,
        ...(event.caret === undefined ? {} : { caret: event.caret }),
      })
    case 'send':
      return Message.SubmittedDraft({ value: event.text })
    case 'caret':
      return Message.MovedCaret({ start: event.start, end: event.end })
    case 'suggestion':
      return Message.PressedInSuggestions({ key: event.key })
  }
}

// Updates

/** The handlers of the messages in `suggestSchema.ts`. */
export const suggestUpdates = {
  MovedCaret: ($: Step, { start, end }: Of<'MovedCaret'>): Step =>
    suggest($.evolve({ caret: Option.some({ start, end }) })),
  PressedInSuggestions: (
    $: Step,
    { key }: Of<'PressedInSuggestions'>,
  ): Step => {
    const shown = offered($.model)
    if (shown === undefined) {
      return $
    }
    const count = countOf(shown)
    switch (key) {
      case 'take':
        return take($, shown.at)
      case 'close':
        return $.evolve({
          suggestions: Option.none(),
          suggestionsClosed: Option.some(shown.for.from),
        })
      case 'up':
      case 'down':
        return $.evolve({
          suggestions: Option.some({
            ...shown,
            at: (shown.at + (key === 'down' ? 1 : count - 1)) % count,
          }),
        })
    }
  },
  FoundPeopleToName: (
    $: Step,
    { chatId, query, people }: Of<'FoundPeopleToName'>,
  ): Step =>
    Option.contains($.model.maybeOpenChatId, chatId)
      ? loadPeople(found($, 'people', query, { people }), people)
      : $,
  FoundHashtags: ($: Step, { query, hashtags }: Of<'FoundHashtags'>): Step =>
    found($, 'hashtags', query, { hashtags }),
  FoundEmojiStickers: (
    $: Step,
    { query, stickers }: Of<'FoundEmojiStickers'>,
  ): Step => {
    const most = stickers.slice(0, MOST_STICKERS)
    return loadStickers(found($, 'stickers', query, { stickers: most }), most)
  },
  ClickedSuggestion: ($: Step, { index }: Of<'ClickedSuggestion'>): Step =>
    take($, index),
}

// View

const optionAttrs = (label: string, chosen: boolean) =>
  ({
    type: 'button',
    role: 'option',
    'aria-label': label,
    'aria-selected': chosen ? 'true' : 'false',
    tabindex: '-1',
  }) as const

const rowClass = (chosen: boolean) =>
  `flex w-full cursor-pointer items-center gap-3 border-0 px-3 py-1.5 text-left text-[15px] text-tg-text hover:bg-tg-hover ${chosen ? 'bg-tg-hover' : 'bg-transparent'}`

/** The list over the message field. */
export const suggestionList = (model: Model, h: Html.H<Message>) => {
  const shown = offered(model)
  if (shown === undefined) {
    return null
  }
  const { kind } = shown.for
  const labels = {
    people: 'People to mention',
    hashtags: 'Hashtags',
    emoji: 'Emoji',
    stickers: 'Stickers',
  }
  const choose = (index: number) => Message.ClickedSuggestion({ index })
  const options =
    kind === 'people'
      ? shown.people.map((person, index) => {
          const photo = loaded(model, person.photo)
          return (
            h.button
              .key(person.user)
              .class(rowClass(index === shown.at))
              .attrs(optionAttrs(person.name, index === shown.at))
              // The field keeps its focus.
              .on('mousedown', () => undefined, { preventDefault: true })
              .on('click', choose(index))
              .children(
                h.span
                  .class(
                    'flex size-8 shrink-0 items-center justify-center overflow-hidden rounded-full bg-tg-primary text-[14px] font-medium text-white',
                  )
                  .children(
                    photo === undefined
                      ? ([...person.name][0]?.toUpperCase() ?? '?')
                      : h.img
                          .class('block size-full object-cover')
                          .attrs({ src: photo, alt: '' }),
                  ),
                h.span
                  .class('truncate font-medium')
                  .children(...emojiText(person.name, h)),
                (person.username ?? '') === ''
                  ? null
                  : h.span
                      .class('truncate text-tg-muted')
                      .children(`@${person.username}`),
              )
          )
        })
      : kind === 'hashtags'
        ? shown.hashtags.map((hashtag, index) =>
            h.button
              .key(hashtag)
              .class(rowClass(index === shown.at))
              .attrs(optionAttrs(`#${hashtag}`, index === shown.at))
              .on('mousedown', () => undefined, { preventDefault: true })
              .on('click', choose(index))
              .children(h.span.class('truncate').children(`#${hashtag}`)),
          )
        : (kind === 'emoji'
            ? shown.emoji.map(emoji => ({
                key: emoji,
                label: emoji,
                size: 'size-10',
                view: emojiText(emoji, h, 'size-[1.75rem] object-contain'),
              }))
            : shown.stickers.map(sticker => ({
                key: String(sticker.fileId),
                label: `Sticker ${sticker.emoji}`,
                size: 'size-16',
                view: [stickerImage(model, sticker, h)],
              }))
          ).map(({ key, label, size, view }, index) =>
            h.button
              .key(key)
              .class(
                `flex ${size} shrink-0 cursor-pointer items-center justify-center rounded-lg border-0 p-1 hover:bg-tg-hover ${index === shown.at ? 'bg-tg-hover' : 'bg-transparent'}`,
              )
              .attrs(optionAttrs(label, index === shown.at))
              .on('mousedown', () => undefined, { preventDefault: true })
              .on('click', choose(index))
              .children(...view),
          )
  return h.div
    .class(
      `tg-suggestions mx-auto mb-2 max-h-[min(15rem,40dvh)] w-[calc(100%-1.5rem)] max-w-[calc(var(--tg-column)+1rem)] overflow-y-auto rounded-xl bg-tg-panel py-1 shadow-tg-edge md:w-[calc(100%-2rem)] ${kind === 'emoji' || kind === 'stickers' ? 'flex flex-wrap gap-0.5 px-1' : ''}`,
    )
    .attrs({
      role: 'listbox',
      'aria-label': labels[kind],
      'data-no-swipe': '',
    })
    .children(...options)
}
