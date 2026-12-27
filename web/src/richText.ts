/**
 * A message's text as Telegram shows it: its formatting (bold, links,
 * spoilers…), its custom emoji (Premium's, drawn from their stickers), and
 * every other emoji as Apple's image (`emoji.ts`).
 */
import * as Schema from 'effect/Schema'
import { Mount, type View } from 'effect/ui'
import type { Html } from 'effect/ui/html'

import type { Entity } from './chatFace'
import { pieces } from './emoji'
import { FormatKind } from './formattingSchema'
import { PlayLottie } from './lottie'
import { MARKS } from './marks'
import { Message } from './message'
import type { Markup } from './networks'
import { looping, silent } from './webKitGtk'
import { t } from './words'

/** A custom emoji's file, once it is here: its object URL and type. */
export type CustomShown = { readonly src: string; readonly mime: string }

/** Finds a custom emoji's file by the emoji's id. */
export type CustomLookup = (id: string) => CustomShown | undefined

/** Inline emoji: a little larger than the text, as Telegram draws them. */
const INLINE =
  'tg-emoji inline-block size-[1.25em] align-[-0.25em] object-contain'

/** Text with its emoji as Apple's images. `size` classes each image. */
export const emojiText = (
  text: string,
  h: Html.H<Message>,
  size: string = INLINE,
): Array<View.Input<Message>> =>
  pieces(text).map(piece =>
    piece.kind === 'text'
      ? piece.text
      : h.img.class(size).attrs({
          src: piece.src,
          alt: piece.emoji,
          draggable: 'false',
          loading: 'lazy',
        }),
  )

/**
 * A custom emoji from its file: a still, a looping video, or a Lottie
 * animation. `emoji` is the ordinary emoji it stands for, its alt text.
 */
export const customEmojiView = (
  shown: CustomShown,
  emoji: string,
  h: Html.H<Message>,
  size: string = INLINE,
): View.Input<Message> => {
  if (shown.mime === 'application/x-tgsticker') {
    return h.span
      .key(`custom:${shown.src}`)
      .class(`tg-custom-emoji ${size} [&>svg]:size-full`)
      .attrs({ role: 'img', 'aria-label': emoji })
      .onMount(
        PlayLottie({ src: shown.src }).pipe(
          Mount.map(() => Message.CompletedQuietly()),
        ),
      )
  }
  if (shown.mime === 'video/webm') {
    return h.video
      .key(`custom:${shown.src}`)
      .class(`tg-custom-emoji ${size}`)
      .attrs({
        src: shown.src,
        autoplay: '',
        ...looping(),
        playsinline: '',
        'aria-label': emoji,
      })
      .prop('muted', silent().muted)
      .prop('volume', silent().volume)
  }
  return h.img
    .class(`tg-custom-emoji ${size}`)
    .attrs({ src: shown.src, alt: emoji, draggable: 'false' })
}

/** A run of text between entity edges, with the entities over it. */
type Run = {
  readonly start: number
  readonly text: string
  readonly over: ReadonlyArray<Entity>
}

/** The text cut at every entity's edges. */
const runsOf = (text: string, entities: ReadonlyArray<Entity>): Array<Run> => {
  const clamp = (at: number) => Math.max(0, Math.min(text.length, at))
  const cuts = [
    ...new Set([
      0,
      text.length,
      ...entities.flatMap(entity => [
        clamp(entity.offset),
        clamp(entity.offset + entity.length),
      ]),
    ]),
  ].sort((a, b) => a - b)
  return cuts.slice(1).map((end, index) => {
    const start = cuts[index] ?? 0
    return {
      start,
      text: text.slice(start, end),
      over: entities.filter(
        entity =>
          entity.offset <= start && entity.offset + entity.length >= end,
      ),
    }
  })
}

// Telegram's link colour: its accent, in an outgoing bubble that one's.
const ACCENT = 'text-tg-primary group-[.bubble-out]/bubble:text-tg-bubble-meta'

// Blue in both themes, and underlined: on the night theme's purple bubble the
// colour alone would not tell a link from the text.
const LINK =
  'tg-link cursor-pointer text-tg-link underline decoration-1 underline-offset-2 [overflow-wrap:anywhere] group-[.bubble-out]/bubble:text-tg-link-out'

/** Where a link entity goes, or undefined for one that goes nowhere. */
const hrefOf = (entity: Entity, text: string): string | undefined => {
  switch (entity.type) {
    case 'textUrl':
      return entity.url
    case 'url':
      return /^[a-z][a-z0-9+.-]*:/i.test(text) ? text : `https://${text}`
    case 'email':
      return `mailto:${text}`
    case 'phone':
      return `tel:${text.replace(/[^\d+]/g, '')}`
    default:
      return undefined
  }
}

/** Wraps a run's content in what one entity (over `text`) makes of it. */
const wrap = (
  entity: Entity,
  text: string,
  content: ReadonlyArray<View.Input<Message>>,
  h: Html.H<Message>,
): ReadonlyArray<View.Input<Message>> => {
  switch (entity.type) {
    case 'bold':
      return [h.strong.class('font-semibold').children(...content)]
    case 'italic':
      return [h.em.children(...content)]
    case 'underline':
      return [h.u.children(...content)]
    case 'strike':
      return [h.s.children(...content)]
    case 'code':
      return [
        h.code
          .class(
            'tg-code rounded-tg-code bg-black/8 night:bg-white/12 px-[3px] font-mono text-[0.9em]',
          )
          .children(...content),
      ]
    case 'pre':
      return [
        h.code
          .class(
            'tg-pre my-1 block rounded-tg-inset bg-black/8 night:bg-white/12 px-2 py-1 font-mono text-[0.9em] whitespace-pre-wrap',
          )
          .children(...content),
      ]
    case 'quote':
      return [
        h.span
          .class(
            'tg-quote my-1 block border-l-[3px] border-tg-primary pl-2 italic group-[.bubble-out]/bubble:border-tg-bubble-meta',
          )
          .children(...content),
      ]
    // Hidden until tapped (or focused), as Telegram veils it.
    case 'spoiler':
      return [
        h.span
          .class('tg-spoiler')
          .attrs({ tabindex: '0', 'aria-label': t('Spoiler: tap to show') })
          .children(...content),
      ]
    // An @username opens its profile, a group's or channel's its chat
    // (join.ts). A
    // #hashtag, $cashtag or /command is no address: t.me has a stranger there.
    case 'mention': {
      const run = text.slice(entity.offset, entity.offset + entity.length)
      // A tag is looked for, a bot's command is sent to it (finder.ts).
      if (!run.startsWith('@')) {
        return [
          h.span
            .class(`tg-mention ${ACCENT} cursor-pointer`)
            .attrs({ role: 'button', tabindex: '0' })
            .on('click', Message.ClickedTag({ tag: run }))
            .children(...content),
        ]
      }
      const url = `https://t.me/${run.slice(1)}`
      return [
        h.a
          .class(`tg-mention ${LINK}`)
          .attrs({
            href: url,
            target: '_blank',
            rel: 'noopener noreferrer',
            'data-who': '',
          })
          .on('click', Message.ClickedHandle({ url }), { preventDefault: true })
          .children(...content),
      ]
    }
    case 'mentionName':
      return [
        h.button
          .class(
            `tg-who tg-mention ${ACCENT} inline cursor-pointer border-0 bg-transparent p-0 text-left [font:inherit] hover:underline`,
          )
          .attrs({ type: 'button', 'data-who': entity.userId ?? '' })
          .on(
            'click',
            Message.ClickedNamed({
              user: entity.userId ?? '',
              name: text
                .slice(entity.offset, entity.offset + entity.length)
                .replace(/^@/, ''),
            }),
          )
          .children(...content),
      ]
    default: {
      const href = hrefOf(
        entity,
        text.slice(entity.offset, entity.offset + entity.length),
      )
      return href === undefined
        ? content
        : [
            h.a
              .class(LINK)
              .attrs({ href, target: '_blank', rel: 'noopener noreferrer' })
              .on('click', Message.ClickedLink({ url: href }), {
                preventDefault: true,
              })
              .children(...content),
          ]
    }
  }
}

/**
 * A message's text with Telegram's entities: formatting, links, spoilers,
 * custom emoji (`custom` finds their files; until then the ordinary emoji
 * shows), and Apple's emoji images.
 */
export const richText = (
  text: string,
  entities: ReadonlyArray<Entity> | undefined,
  custom: CustomLookup,
  h: Html.H<Message>,
  // Classes for each emoji image: inline by default, big for a message
  // that is only emoji.
  size: string = INLINE,
): Array<View.Input<Message>> => {
  if (entities === undefined || entities.length === 0) {
    return emojiText(text, h, size)
  }
  return runsOf(text, entities).flatMap(run => {
    const emoji = run.over.find(entity => entity.type === 'customEmoji')
    let content: ReadonlyArray<View.Input<Message>>
    if (emoji !== undefined) {
      // One custom emoji however many runs its entity spans.
      if (emoji.offset !== run.start) {
        return []
      }
      const fallback = text.slice(emoji.offset, emoji.offset + emoji.length)
      const shown = emoji.id === undefined ? undefined : custom(emoji.id)
      content =
        shown === undefined
          ? emojiText(fallback, h, size)
          : [customEmojiView(shown, fallback, h, size)]
    } else {
      content = emojiText(run.text, h, size)
    }
    return run.over
      .filter(entity => entity.type !== 'customEmoji')
      .reduce<ReadonlyArray<View.Input<Message>>>(
        (inner, entity) => wrap(entity, text, inner, h),
        content,
      )
  })
}

/**
 * A text for a preview (the pinned bar, search results) with its spoilers
 * veiled, as Telegram shows them there: each of their characters as '▒'.
 */
export const veiled = (
  text: string,
  entities: ReadonlyArray<Entity> | undefined,
): string => {
  const spoilers = (entities ?? []).filter(entity => entity.type === 'spoiler')
  if (spoilers.length === 0) {
    return text
  }
  let at = 0
  let out = ''
  for (const char of text) {
    const hidden = spoilers.some(
      spoiler => at >= spoiler.offset && at < spoiler.offset + spoiler.length,
    )
    out += hidden && char.trim() !== '' ? '▒' : char
    at += char.length
  }
  return out
}

const isFormat = Schema.is(FormatKind)

/** What goes before and after a run of formatted text. */
const marksOf = (
  entity: Entity,
  markup: Markup,
): readonly [string, string] | undefined => {
  if (entity.type === 'textUrl' && entity.url !== undefined) {
    return MARKS[markup].link === undefined
      ? undefined
      : ['[', `](${entity.url})`]
  }
  // Somebody without a handle is named by a link, as TDLib reads it.
  if (entity.type === 'mentionName') {
    return markup === 'telegram' && (entity.userId ?? '') !== ''
      ? ['[', `](tg://user?id=${entity.userId})`]
      : undefined
  }
  if (entity.type === 'pre') {
    return markup === 'plain' ? undefined : ['```', '```']
  }
  return isFormat(entity.type) ? MARKS[markup][entity.type] : undefined
}

/** A quote is marked at each of its lines. */
const quotedLines = (text: string, entity: Entity): ReadonlyArray<Entity> => {
  const end = entity.offset + entity.length
  const lines: Array<Entity> = []
  for (let at = entity.offset; at < end;) {
    const next = text.indexOf('\n', at)
    const until = next < 0 || next > end ? end : next
    lines.push({ ...entity, offset: at, length: until - at })
    at = until + 1
  }
  return lines
}

/**
 * A message's text as markdown, for editing it: its formatting as the
 * composer takes it (`**bold**`, `||spoiler||`, `[text](url)`…, in the
 * network's marks), so an edit keeps it. Kinds it has no mark for stay plain.
 */
export const markdownOf = (
  text: string,
  entities: ReadonlyArray<Entity> | undefined,
  markup: Markup,
): string => {
  const marked = (entities ?? [])
    .flatMap(entity =>
      entity.type === 'quote' ? quotedLines(text, entity) : [entity],
    )
    .flatMap(entity => {
      const marks = marksOf(entity, markup)
      return marks === undefined ? [] : [{ entity, marks }]
    })
  if (marked.length === 0) {
    return text
  }
  // Opening marks by position (the longer entity first, so it encloses),
  // closing ones in reverse (the inner one first).
  const opens = new Map<number, Array<string>>()
  const closes = new Map<number, Array<string>>()
  const sorted = [...marked].sort(
    (a, b) =>
      a.entity.offset - b.entity.offset || b.entity.length - a.entity.length,
  )
  for (const { entity, marks } of sorted) {
    const end = entity.offset + entity.length
    opens.set(entity.offset, [...(opens.get(entity.offset) ?? []), marks[0]])
    closes.set(end, [marks[1], ...(closes.get(end) ?? [])])
  }
  let out = ''
  for (let at = 0; at <= text.length; at += 1) {
    out += (closes.get(at) ?? []).join('') + (opens.get(at) ?? []).join('')
    out += text[at] ?? ''
  }
  return out
}

/** The custom emoji ids a text's entities name. */
export const customEmojiIds = (
  entities: ReadonlyArray<Entity> | undefined,
): Array<string> =>
  (entities ?? []).flatMap(entity =>
    entity.type === 'customEmoji' && entity.id !== undefined ? [entity.id] : [],
  )
