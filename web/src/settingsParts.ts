/**
 * What the settings are made of: a page is groups of rows, and there is one
 * kind of row for each kind of choice. A row that leads somewhere shows its
 * value and an arrow, one that is on or off is a switch, one of several opens
 * the device's own list, one of a few that are worth seeing is a radio, and
 * what does something or takes something away is a coloured line of its own.
 *
 * Every shape, edge and type size of the settings is in `SHAPE` and `TYPE`,
 * and nowhere else.
 */
import type { View } from 'effect/ui'
import type { Html } from 'effect/ui/html'

import { nextIcon } from './icons'
import type { Message } from './message'
import { t } from './words'

type H = Html.H<Message>
type Views = View.Input<Message>

export const SHAPE = {
  /** The window: the whole screen on a phone. */
  window:
    'flex h-dvh w-full overflow-hidden bg-tg-panel text-tg-text md:h-[min(46rem,calc(100dvh-2rem))] md:max-w-[58rem] md:rounded-tg-panel md:shadow-tg-panel',
  dialog:
    'flex w-full max-w-[24rem] flex-col gap-3 rounded-tg-panel bg-tg-panel p-4 text-tg-text shadow-tg-panel',
  /** Behind the groups, so that each is seen as one thing. */
  ground: 'bg-[color-mix(in_srgb,var(--tg-panel)_50%,var(--tg-ground))]',
  group:
    'm-0 list-none divide-y divide-tg-border overflow-hidden rounded-tg-card bg-tg-panel p-0',
  /** A tap target of 44 px or more. */
  row: 'flex min-h-12 w-full items-center gap-3 border-0 bg-transparent px-4 py-2 text-left',
  round:
    'flex size-11 shrink-0 cursor-pointer items-center justify-center rounded-tg-round border-0 bg-transparent text-tg-muted hover:bg-tg-hover',
} as const

export const TYPE = {
  title: 'text-[18px] font-semibold',
  row: 'text-[15px]',
  value: 'text-[15px] text-tg-muted',
  detail: 'text-[13px] text-tg-muted',
  /** On the ground the usual grey would be too pale. */
  hint: 'text-[13px] text-[color-mix(in_srgb,var(--tg-muted)_80%,var(--tg-text))]',
  heading: 'text-[14px] font-semibold',
  /** The accent, darkened until it can be read as text. */
  accent: 'text-[color-mix(in_srgb,var(--tg-primary)_75%,var(--tg-text))]',
  danger: 'text-[color-mix(in_srgb,var(--tg-danger)_80%,var(--tg-text))]',
} as const

const pressed = 'cursor-pointer hover:bg-tg-hover'
const off = 'disabled:cursor-default disabled:opacity-50'

const chevron = (h: H) =>
  h.span
    .class('flex shrink-0 text-tg-muted')
    .attr('aria-hidden', 'true')
    .children(nextIcon(h, 'size-4'))

const rowIcon = (icon: View.Input<Message>, h: H) =>
  icon === undefined
    ? null
    : h.span
        .class('flex size-6 shrink-0 items-center justify-center text-tg-muted')
        .attr('aria-hidden', 'true')
        .children(icon)

/** A page: its groups under each other. */
export const settingsPage = (key: string, children: Views, h: H) =>
  h.div.key(key).class('flex flex-col gap-5').children(children)

/**
 * Rows that belong together. `named` makes it a landmark and shows its name;
 * the hint is for what the rows' names do not say.
 */
export const settingsGroup = (
  options: {
    readonly key?: string
    readonly title?: string
    readonly hint?: View.Input<Message>
    /** Its rows are items of a list with the title's name, or this one. */
    readonly list?: string
    /** Not a landmark, where the page has several others. */
    readonly plain?: boolean
  },
  rows: Views,
  h: H,
) => {
  const key = options.key ?? options.title ?? 'group'
  const told = options.hint !== undefined && options.hint !== null
  const hintId = `settings-hint-${key.replace(/\s+/gu, '-')}`
  return h.section
    .key(key)
    .class('flex flex-col gap-1.5')
    .attrs({
      ...(options.title === undefined
        ? { role: 'group' }
        : {
            'aria-label': options.title,
            ...(options.plain === true ? { role: 'group' } : {}),
          }),
      // Heard on the way to the first row, not only after the last.
      ...(told ? { 'aria-describedby': hintId } : {}),
    })
    .children(
      options.title === undefined
        ? null
        : h.h3
            .class(`m-0 px-4 ${TYPE.heading} ${TYPE.accent}`)
            .children(options.title),
      options.list === undefined
        ? h.div.class(SHAPE.group).children(rows)
        : h.ul
            .class(SHAPE.group)
            .attrs({ 'aria-label': options.list })
            .children(rows),
      told ? settingsHint(options.hint, h, hintId) : null,
    )
}

export const settingsHint = (text: View.Input<Message>, h: H, id?: string) =>
  h.p
    .class(`m-0 px-4 break-words ${TYPE.hint}`)
    .attrs(id === undefined ? {} : { id })
    .children(text)

/** Something that is not a row, inside a group: fields, a sentence. */
export const settingsBody = (key: string, children: Views, h: H) =>
  h.div
    .key(key)
    .class(`flex flex-col gap-3 px-4 py-3 ${TYPE.row}`)
    .children(children)

/** Leads to another page. `opens` names it, to give the focus back to. */
export const navRow = (
  row: {
    readonly title: string
    readonly message: Message
    readonly opens?: string
    readonly icon?: View.Input<Message>
    readonly value?: string
    /** The page it leads to is the one beside the list. */
    readonly current?: boolean
    /** On its own, not in a group's card. */
    readonly loose?: boolean
    readonly name?: string
    readonly disabled?: boolean
  },
  h: H,
) =>
  h.button
    .key(row.opens ?? row.title)
    .class(
      `${SHAPE.row} ${pressed} ${off} ${row.loose === true ? 'rounded-tg-row' : ''} ${row.current === true ? 'md:bg-tg-hover' : ''}`,
    )
    .attrs({
      type: 'button',
      ...(row.opens === undefined ? {} : { 'data-opens': row.opens }),
      ...(row.name === undefined ? {} : { 'aria-label': row.name }),
      ...(row.current === true ? { 'aria-current': 'page' } : {}),
    })
    .disabled(row.disabled ?? false)
    .on('click', row.message)
    .children(
      rowIcon(row.icon, h),
      h.span
        .class(`min-w-0 flex-1 break-words ${TYPE.row}`)
        .children(row.title),
      row.value === undefined || row.value === ''
        ? null
        : h.span
            .class(`max-w-[50%] shrink-0 truncate ${TYPE.value}`)
            .children(row.value),
      chevron(h),
    )

/** One of several: the device's own list opens over the row. */
export const pickRow = (
  row: {
    readonly label: string
    readonly value: string
    readonly options: ReadonlyArray<readonly [value: string, name: string]>
    readonly disabled?: boolean
    readonly icon?: View.Input<Message>
    // One short line under the name.
    readonly hint?: string
  },
  chosen: (value: string) => Message,
  h: H,
) =>
  h.label
    .key(row.label)
    .class(
      `${SHAPE.row} relative ${row.disabled === true ? 'opacity-50' : 'cursor-pointer focus-within:bg-tg-hover hover:bg-tg-hover'}`,
    )
    .children(
      rowIcon(row.icon, h),
      h.span
        .class(`min-w-0 flex-1 break-words ${TYPE.row}`)
        .children(
          row.label,
          row.hint === undefined
            ? null
            : h.span.class(`block ${TYPE.hint}`).children(row.hint),
        ),
      h.span
        .class(`max-w-[55%] shrink-0 truncate ${TYPE.value}`)
        .attr('aria-hidden', 'true')
        .children(
          row.options.find(([value]) => value === row.value)?.[1] ?? '',
        ),
      chevron(h),
      // Over the whole row, so that all of it is the target.
      h.select
        .class(
          'absolute inset-0 size-full cursor-pointer appearance-none border-0 bg-tg-panel text-[16px] text-tg-text opacity-0',
        )
        .attrs({
          'aria-label': row.label,
          ...(row.hint === undefined ? {} : { 'aria-description': row.hint }),
        })
        .disabled(row.disabled ?? false)
        .on('change', ({ value }) => chosen(value))
        .children(
          row.options.map(([value, name]) =>
            h.option
              .key(value)
              .attrs({ value })
              .prop('selected', value === row.value)
              .children(name),
          ),
        ),
    )

/** One of a few, each a line; put them in a group with role radiogroup. */
export const radioRow = (
  row: {
    readonly label: string
    readonly detail?: string
    readonly on: boolean
    readonly message: Message
    readonly lang?: string
  },
  h: H,
) =>
  h.button
    .key(row.label)
    .class(`${SHAPE.row} ${pressed}`)
    .attrs({
      type: 'button',
      role: 'radio',
      'aria-checked': row.on ? 'true' : 'false',
      'aria-label': row.label,
      ...(row.lang === undefined ? {} : { lang: row.lang }),
    })
    .on('click', row.message)
    .children(
      h.span
        .class(
          `size-5 shrink-0 rounded-full ${row.on ? 'border-[6px] border-tg-primary' : 'border-2 border-tg-muted'}`,
        )
        .attr('aria-hidden', 'true'),
      h.span
        .class('min-w-0 flex-1')
        .children(
          h.span.class(`block ${TYPE.row}`).children(row.label),
          row.detail === undefined || row.detail === ''
            ? null
            : h.span.class(`block ${TYPE.detail}`).children(row.detail),
        ),
    )

export const radioGroup = (label: string, rows: Views, h: H) =>
  h.div
    .class('divide-y divide-tg-border')
    .attrs({ role: 'radiogroup', 'aria-label': label })
    .children(rows)

/** Does something, or, as `danger`, takes something away. */
export const actionRow = (
  row: {
    readonly label: string
    readonly message: Message
    readonly name?: string
    readonly disabled?: boolean
    readonly danger?: boolean
    readonly icon?: View.Input<Message>
  },
  h: H,
) =>
  h.button
    .key(row.name ?? row.label)
    .class(
      `${SHAPE.row} ${pressed} ${off} ${TYPE.row} ${row.danger === true ? TYPE.danger : TYPE.accent}`,
    )
    .attrs({
      type: 'button',
      ...(row.name === undefined ? {} : { 'aria-label': row.name }),
    })
    .disabled(row.disabled ?? false)
    .on('click', row.message)
    .children(
      row.icon === undefined
        ? null
        : h.span
            .class('flex size-6 shrink-0 items-center justify-center')
            .attr('aria-hidden', 'true')
            .children(row.icon),
      h.span.class('min-w-0 flex-1 break-words').children(row.label),
    )

/** A thing of a list, with what can be done to it at its right. */
export const thingRow = (
  row: {
    readonly key: string
    readonly title: string
    readonly details?: ReadonlyArray<View.Input<Message>>
    readonly class?: string
    readonly name?: string
    /** The title as a button of its own: a person's leads to them. */
    readonly titled?: View.Input<Message>
  },
  actions: Views,
  h: H,
) =>
  h.li
    .key(row.key)
    .class(`${SHAPE.row} ${row.class ?? ''}`)
    .attrs(row.name === undefined ? {} : { 'aria-label': row.name })
    .children(
      h.div
        .class('min-w-0 flex-1')
        .children(
          h.div.class(`truncate ${TYPE.row}`).children(row.titled ?? row.title),
          ...(row.details ?? []).map(detail =>
            detail === null || detail === ''
              ? null
              : h.div.class(`break-words ${TYPE.detail}`).children(detail),
          ),
        ),
      actions,
    )

/** What is not here yet, or never: said in the group's own place. */
export const emptyRow = (text: string, h: H) =>
  h.p.key('empty').class(`m-0 px-4 py-3 ${TYPE.value}`).children(text)

/** The search of a list, as the chat list has it. */
export const searchField = (
  field: { readonly label: string; readonly value: string },
  written: (value: string) => Message,
  icon: View.Input<Message>,
  h: H,
) =>
  h.label
    .class(
      'flex min-h-11 items-center gap-2 rounded-tg-search bg-tg-hover px-3 text-tg-muted focus-within:outline-2 focus-within:outline-tg-primary',
    )
    .children(
      h.span.class('flex shrink-0').attr('aria-hidden', 'true').children(icon),
      h.input
        .class(
          'min-w-0 flex-1 border-0 bg-transparent text-[16px] text-tg-text outline-none placeholder:text-tg-muted',
        )
        .attrs({
          type: 'search',
          placeholder: field.label,
          'aria-label': field.label,
          autocomplete: 'off',
          spellcheck: 'false',
        })
        .value(field.value)
        .on('input', ({ value }) => written(value)),
    )

/** The head of a page: the way back, its name, and the window's close. */
export const settingsHead = (
  head: {
    readonly title: string
    readonly back?: Message
    /** Beside the list the way back is the list itself. */
    readonly backOnPhoneOnly?: boolean
    readonly close?: View.Input<Message>
  },
  backIcon: View.Input<Message>,
  h: H,
) =>
  h.div.class('flex min-h-14 shrink-0 items-center gap-1 px-2 py-1').children(
    head.back === undefined
      ? null
      : h.button
          .class(
            `${SHAPE.round} ${head.backOnPhoneOnly === true ? 'md:hidden' : ''}`,
          )
          .attrs({ type: 'button', 'aria-label': t('Back') })
          .on('click', head.back)
          .children(backIcon),
    h.h2
      .class(
        `m-0 min-w-0 flex-1 px-2 py-1 leading-snug break-words outline-none ${TYPE.title}`,
      )
      .attrs({ tabindex: '-1' })
      .children(head.title),
    head.close ?? null,
  )

/** A colour or a background to choose, in a radiogroup. */
export const swatch = (
  one: {
    readonly key: string
    readonly name: string
    readonly on: boolean
    readonly paint: string
    readonly message: Message
    readonly disabled?: boolean
    /** A piece of the chat's background, with its name under it. */
    readonly large?: boolean
  },
  h: H,
) =>
  h.button
    .key(one.key)
    .class(
      `flex cursor-pointer flex-col items-center gap-1 rounded-tg-well border-0 bg-transparent p-1 disabled:cursor-default ${TYPE.detail} ${one.large === true ? 'w-20' : 'min-h-11 min-w-11 justify-center'}`,
    )
    .attrs({
      type: 'button',
      role: 'radio',
      'aria-checked': one.on ? 'true' : 'false',
      'aria-label': one.name,
    })
    .disabled(one.disabled ?? false)
    .on('click', one.message)
    .children(
      h.span
        .class(
          `block shrink-0 border border-tg-border outline-offset-2 ${one.on ? 'outline-2 outline-tg-primary' : ''} ${one.large === true ? 'h-24 w-full rounded-tg-well' : 'size-9 rounded-tg-round'}`,
        )
        .attrs({ 'aria-hidden': 'true', style: `background:${one.paint}` }),
      one.large === true
        ? h.span
            .class(
              `w-full text-center break-words ${one.on ? TYPE.accent : ''}`,
            )
            .children(one.name)
        : null,
    )
