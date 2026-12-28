/**
 * Formatting a part of the message being written: it is chosen in the field,
 * and the bar over it or the keys put the network's marks around it (or
 * take them away). The text keeps the marks, as typed by hand; the network
 * turns them into formatting when it is sent.
 */
import * as Option from 'effect/Option'
import type { Component } from 'effect/ui'
import { Html, HtmlCommand } from 'effect/ui/html'

import type { FormatKind, LinkField } from './formattingSchema'
import { type Model, replaceInDraft } from './main'
import { MARKS } from './marks'
import { Message } from './message'
import { type Markup, markupOf, networkOfChat } from './networks'
import { SIDE_SCROLL } from './sideScroll'
import type { Caret } from './suggestSchema'
import { english, t } from './words'

type Step = Component.Step<Model, Message, never>
type Of<T extends Message['_tag']> = Extract<Message, { readonly _tag: T }>

const KINDS: ReadonlyArray<{
  readonly kind: FormatKind
  readonly name: string
  readonly sign: string
  readonly look: string
}> = [
  { kind: 'bold', name: english('Bold'), sign: 'B', look: 'font-bold' },
  { kind: 'italic', name: english('Italic'), sign: 'I', look: 'italic' },
  {
    kind: 'underline',
    name: english('Underline'),
    sign: 'U',
    look: 'underline',
  },
  {
    kind: 'strike',
    name: english('Strikethrough'),
    sign: 'S',
    look: 'line-through',
  },
  {
    kind: 'code',
    name: english('Monospace'),
    sign: '<>',
    look: 'font-mono text-[13px]',
  },
  { kind: 'spoiler', name: english('Spoiler'), sign: '▒', look: '' },
  { kind: 'quote', name: english('Quote'), sign: '❝', look: '' },
  { kind: 'link', name: english('Link'), sign: '🔗\uFE0E', look: '' },
]

/** A part of the text put in place of another, and what is chosen in it. */
type Change = {
  readonly from: number
  readonly to: number
  readonly text: string
  readonly chosen: Caret
}

/** The chosen part without the spaces at its ends: marks hold on to words. */
const tight = (text: string, { start, end }: Caret): Caret => {
  const part = text.slice(start, end)
  const lead = part.length - part.trimStart().length
  const tail = part.length - part.trimEnd().length
  return lead === part.length
    ? { start, end: start }
    : { start: start + lead, end: end - tail }
}

const quoted = (text: string, { start, end }: Caret): Change => {
  // Whole lines are quoted.
  const from = text.lastIndexOf('\n', start - 1) + 1
  const next = text.indexOf('\n', end)
  const to = next < 0 ? text.length : next
  const lines = text.slice(from, to).split('\n')
  const off = lines.every(line => line.startsWith('> '))
  const out = lines.map(line => (off ? line.slice(2) : `> ${line}`)).join('\n')
  return { from, to, text: out, chosen: { start: 0, end: out.length } }
}

// A run of the mark's own character beside it is another mark: `*` within
// `**` is not Discord's italic.
const alone = (text: string, at: number, mark: string): boolean => {
  const sign = mark[0]
  const before = text[at - 1] === sign
  const after = text[at + mark.length] === sign
  return mark.length > 1 || (!before && !after)
}

/** The marks of a kind put around the chosen part, or taken off it. */
export const formatted = (
  text: string,
  at: Caret,
  kind: FormatKind,
  markup: Markup,
): Change | undefined => {
  const marks = MARKS[markup][kind]
  const { start, end } = tight(text, at)
  if (marks === undefined || kind === 'link' || start === end) {
    return undefined
  }
  if (kind === 'quote') {
    return quoted(text, { start, end })
  }
  const [open, close] = marks
  const part = text.slice(start, end)
  // The marks stand around what is chosen, or were chosen with it.
  if (
    text.slice(start - open.length, start) === open &&
    text.slice(end, end + close.length) === close &&
    start >= open.length &&
    alone(text, start - open.length, open) &&
    alone(text, end, close)
  ) {
    return {
      from: start - open.length,
      to: end + close.length,
      text: part,
      chosen: { start: 0, end: part.length },
    }
  }
  if (
    part.length > open.length + close.length &&
    part.startsWith(open) &&
    part.endsWith(close) &&
    alone(text, start, open) &&
    alone(text, end - close.length, close)
  ) {
    const bare = part.slice(open.length, part.length - close.length)
    return {
      from: start,
      to: end,
      text: bare,
      chosen: { start: 0, end: bare.length },
    }
  }
  return {
    from: start,
    to: end,
    text: `${open}${part}${close}`,
    chosen: { start: open.length, end: open.length + part.length },
  }
}

/** An address as a link's: with a scheme, or none when it cannot be one. */
export const addressOf = (typed: string): string | undefined => {
  const text = typed.trim()
  const url = /^[a-z][a-z0-9+.-]*:/iu.test(text) ? text : `https://${text}`
  return text === '' ||
    /[\s()]/u.test(text) ||
    !URL.canParse(url) ||
    !/^(https?|tg|mailto|tel):/iu.test(url)
    ? undefined
    : url
}

const markupHere = (model: Model): Markup =>
  Option.match(model.maybeOpenChatId, {
    onNone: () => 'plain',
    onSome: chatId =>
      markupOf(networkOfChat(model, chatId), model.reportedFeatures),
  })

const chosenIn = (model: Model): Caret | undefined => {
  const caret = Option.getOrUndefined(model.caret)
  const length = model.draft.length
  if (caret === undefined || caret.end > length) {
    return undefined
  }
  const { start, end } = tight(model.draft, caret)
  return start < end ? { start, end } : undefined
}

/** Whether something is chosen that this kind of formatting can go around. */
export const formats = (model: Model, kind: FormatKind): boolean =>
  chosenIn(model) !== undefined && MARKS[markupHere(model)][kind] !== undefined

// Updates

/** The handlers of the messages in `formattingSchema.ts`. */
export const formattingUpdates = {
  ClickedFormat: ($: Step, { kind }: Of<'ClickedFormat'>): Step => {
    const { model } = $
    const chosen = chosenIn(model)
    if (chosen === undefined || !formats(model, kind)) {
      return $
    }
    if (kind === 'link') {
      return $.evolve({
        linkField: Option.some({ ...chosen, address: '', wrong: false }),
      }).run(HtmlCommand.focus(LinkAddress, () => Message.CompletedQuietly()))
    }
    const change = formatted(model.draft, chosen, kind, markupHere(model))
    return change === undefined
      ? $
      : replaceInDraft($, change.from, change.to, change.text, change.chosen)
  },
  UpdatedLinkAddress: ($: Step, { value }: Of<'UpdatedLinkAddress'>): Step =>
    $.evolve({
      linkField: Option.map((field: LinkField): LinkField => ({
        ...field,
        address: value,
        wrong: false,
      })),
    }),
  SubmittedLink: ($: Step): Step => {
    const field = Option.getOrUndefined($.model.linkField)
    if (field === undefined) {
      return $
    }
    const address = addressOf(field.address)
    if (address === undefined) {
      return $.evolve({ linkField: Option.some({ ...field, wrong: true }) })
    }
    const text = $.model.draft.slice(field.start, field.end)
    const link = `[${text}](${address})`
    return replaceInDraft(
      $.evolve({ linkField: Option.none() }),
      field.start,
      field.end,
      link,
    )
  },
  // The text is chosen again, as before the address was asked for.
  ClosedLinkField: ($: Step): Step => {
    const field = Option.getOrUndefined($.model.linkField)
    return field === undefined
      ? $
      : replaceInDraft(
          $.evolve({ linkField: Option.none() }),
          field.start,
          field.end,
          $.model.draft.slice(field.start, field.end),
          { start: 0, end: field.end - field.start },
        )
  },
}

// View

const LinkAddress = Html.ref('LinkAddress', 'input')

const buttonClass =
  'flex h-8 min-w-8 shrink-0 cursor-pointer items-center justify-center rounded-tg-button border-0 bg-transparent px-2 text-[15px] text-tg-text hover:bg-tg-hover'

/** The bar over the field while a part of its text is chosen. */
export const formattingBar = (model: Model, h: Html.H<Message>) => {
  const link = Option.getOrUndefined(model.linkField)
  const kinds = KINDS.filter(({ kind }) => formats(model, kind))
  if (link === undefined && kinds.length === 0) {
    return null
  }
  const bar = h.div.class(
    `tg-formatting mx-auto mb-2 flex w-fit max-w-[calc(100%-1.5rem)] items-center gap-0.5 overflow-x-auto rounded-tg-bar bg-tg-panel p-1 shadow-tg-edge ${SIDE_SCROLL}`,
  )
  if (link === undefined) {
    return bar
      .attrs({
        role: 'toolbar',
        'aria-label': t('Formatting'),
        'data-no-swipe': '',
      })
      .children(
        ...kinds.map(({ kind, name, sign, look }) =>
          h.button
            .key(kind)
            .class(`${buttonClass} ${look}`)
            .attrs({ type: 'button', 'aria-label': t(name), title: t(name) })
            // The field keeps what is chosen in it.
            .on('mousedown', () => undefined, { preventDefault: true })
            .on('click', Message.ClickedFormat({ kind }))
            .children(sign),
        ),
      )
  }
  return bar
    .attrs({ role: 'group', 'aria-label': t('Link'), 'data-no-swipe': '' })
    .children(
      h.input
        .class(
          `min-w-0 flex-1 rounded-tg-field border bg-transparent px-2 py-1 text-[15px] text-tg-text outline-none ${link.wrong ? 'border-tg-danger' : 'border-transparent'}`,
        )
        .attrs({
          type: 'url',
          'aria-label': t('Link address'),
          'aria-invalid': link.wrong ? 'true' : 'false',
          placeholder: 'https://',
        })
        .ref(LinkAddress)
        .value(link.address)
        .on('input', ({ value }) => Message.UpdatedLinkAddress({ value }))
        .on('keydown', ({ key }) =>
          key === 'Enter' ? Message.SubmittedLink() : undefined,
        ),
      h.button
        .class(`${buttonClass} font-semibold text-tg-primary`)
        .attr('type', 'button')
        .on('click', Message.SubmittedLink())
        .children(t('Add link')),
      h.button
        .class(`${buttonClass} text-tg-muted`)
        .attrs({ type: 'button', 'aria-label': t('Cancel the link') })
        .on('click', Message.ClosedLinkField())
        .children('✕'),
    )
}
