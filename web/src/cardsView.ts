/**
 * Messages that are a card (a shared story, a gift, a giveaway, a bill, paid
 * media, a game) or a checklist (crates/core `extras.rs`). A card only
 * shows: nothing here buys, pays or opens what is paid for, and it says so.
 * A checklist is ticked and added to where the network lets this account.
 */
import * as Effect from 'effect/Effect'
import * as Option from 'effect/Option'
import * as Schema from 'effect/Schema'
import { Command, type Component, type View } from 'effect/ui'
import type { Html } from 'effect/ui/html'

import { articleBubble } from './articleView'
import { evolveExtras } from './bots'
import { type ChatLine, type Media, clockTime, dayLabel } from './chatFace'
import { senderIn } from './contactBook'
import { diceView } from './effects'
import type { Card, Checklist } from './extrasSchema'
import { playIcon } from './icons'
import type { Model } from './main'
import { stillOf } from './mediaView'
import { Message } from './message'
import { accountIdOf, canInChat } from './networks'
import { emojiText } from './richText'
import { openGallery } from './stories'
import { accountCall, desktopFailure } from './telegram'
import { whoIn } from './whoButton'
import { english, t, told } from './words'

/** The facts and titles that are the core's words, not somebody's. */
const OWN_VALUES = new Set(['Costs', 'For', 'Now', 'Note', 'Prize'])
const UNNAMED = 'Somebody who stays unnamed'
/** Who comes to an event: names, and how many more there are. */
const ANSWERS = new Set(['Going', 'Maybe', "Can't go"])
const valueOf = (label: string, value: string): string => {
  const [, names, count] = ANSWERS.has(label)
    ? (/^(.*) and (\d+) more$/su.exec(value) ?? [])
    : []
  return names !== undefined && count !== undefined
    ? t('{names} and {count} more', { names, count })
    : OWN_VALUES.has(label) || value === UNNAMED
      ? told(value)
      : value
}
const OWN_TITLES = new Set<Card['kind']>(['Gift', 'Giveaway', 'PaidMedia'])

type Step = Component.Step<Model, Message, never>
type Of<T extends Message['_tag']> = Extract<Message, { readonly _tag: T }>

// Commands.

const Task = {
  accountId: Schema.String,
  chatId: Schema.String,
  messageId: Schema.String,
}

export const MarkTask = Command.make(
  'MarkTask',
  { args: { ...Task, task: Schema.Number, done: Schema.Boolean } },
  ({ accountId, chatId, messageId, task, done }) =>
    Effect.tryPromise(() =>
      accountCall(accountId, 'mark_task', { chatId, messageId, task, done }),
    ).pipe(
      Effect.match({
        onSuccess: () => Message.SettledTask({ chatId, messageId, task }),
        onFailure: error =>
          Message.SettledTask({
            chatId,
            messageId,
            task,
            error: desktopFailure(error.cause),
          }),
      }),
    ),
)

export const AddTask = Command.make(
  'AddTask',
  { args: { ...Task, text: Schema.String } },
  ({ accountId, chatId, messageId, text }) =>
    Effect.tryPromise(() =>
      accountCall(accountId, 'add_task', { chatId, messageId, text }),
    ).pipe(
      Effect.match({
        onSuccess: () => Message.CompletedQuietly(),
        onFailure: error =>
          Message.FailedAction({ error: desktopFailure(error.cause) }),
      }),
    ),
)

const lineOf = (
  model: Model,
  chatId: string,
  messageId: string,
): ChatLine | undefined =>
  model.faces
    .find(face => face.id === chatId)
    ?.lines.find(line => line.id === messageId)

/** Pictures as lines, for the media viewer to step through. */
export const pictureLines = (
  media: ReadonlyArray<Media>,
  date: number,
): ReadonlyArray<ChatLine> =>
  media
    // Paid media not paid for has no file (`fileId` 0).
    .filter(item => item.fileId !== 0)
    .map((item, index) => ({
      id: `picture${index}`,
      text: item.caption,
      date,
      mine: false,
      time: clockTime(date),
      media: item,
    }))

const taskKey = (chatId: string, messageId: string, task: number): string =>
  `${chatId}/${messageId}/${task}`

export type CardSteps = {
  readonly viewGallery: (step: Step, chatId: string, messageId: string) => Step
}

/** The handlers, spread into `main.ts`'s update. */
export const cardUpdates = (steps: CardSteps) => ({
  ClickedCardMedia: (
    $: Step,
    { chatId, messageId, index }: Of<'ClickedCardMedia'>,
  ): Step => {
    const line = lineOf($.model, chatId, messageId)
    const card = line?.extras?.card
    const picked = card?.media?.[index]
    if (line === undefined || card === undefined || picked === undefined) {
      return $
    }
    const items = pictureLines(card.media ?? [], line.date ?? 0)
    const first = items.find(item => item.media?.fileId === picked.fileId)?.id
    return first === undefined
      ? $
      : steps.viewGallery(
          openGallery($, { chatId, title: card.title, items }),
          chatId,
          first,
        )
  },
  ClickedTask: (
    $: Step,
    { chatId, messageId, task, done }: Of<'ClickedTask'>,
  ): Step => {
    const key = taskKey(chatId, messageId, task)
    const list = lineOf($.model, chatId, messageId)?.extras?.checklist
    return list?.canMark !== true ||
      $.model.fixturePreview ||
      $.model.extras.marking.includes(key)
      ? $
      : evolveExtras($, state => ({
          ...state,
          marking: [...state.marking, key],
        })).run(
          MarkTask.make({
            accountId: accountIdOf($.model, chatId),
            chatId,
            messageId,
            task,
            done,
          }),
        )
  },
  // The list itself changes as the network says (`Extras`).
  SettledTask: (
    $: Step,
    { chatId, messageId, task, error }: Of<'SettledTask'>,
  ): Step => {
    const key = taskKey(chatId, messageId, task)
    const next = evolveExtras($, state => ({
      ...state,
      marking: state.marking.filter(known => known !== key),
    }))
    return error === undefined ? next : next.evolve({ error })
  },
  ClickedAddTask: (
    $: Step,
    { chatId, messageId }: Of<'ClickedAddTask'>,
  ): Step =>
    evolveExtras($, state => ({
      ...state,
      task: Option.some({ chatId, messageId, text: '' }),
    })),
  UpdatedTask: ($: Step, { value }: Of<'UpdatedTask'>): Step =>
    evolveExtras($, state => ({
      ...state,
      task: Option.map(state.task, task => ({ ...task, text: value })),
    })),
  ClosedTask: ($: Step): Step =>
    evolveExtras($, state => ({ ...state, task: Option.none() })),
  SubmittedTask: ($: Step): Step =>
    Option.match($.model.extras.task, {
      onNone: () => $,
      onSome: ({ chatId, messageId, text }) => {
        const closed = evolveExtras($, state => ({
          ...state,
          task: Option.none(),
        }))
        return text.trim() === '' || $.model.fixturePreview
          ? closed
          : closed.run(
              AddTask.make({
                accountId: accountIdOf($.model, chatId),
                chatId,
                messageId,
                text: text.trim(),
              }),
            )
      },
    }),
})

// The views.

const picture = (
  model: Model,
  media: Media,
  h: Html.H<Message>,
): View.Input<Message> => {
  const { image, blurred } = stillOf(model, media)
  const small = media.kind === 'sticker'
  return h.span
    .class(
      small
        ? 'relative block size-[6rem]'
        : 'relative block w-full overflow-hidden rounded-tg-thumb bg-black/10',
    )
    .style(
      small
        ? {}
        : {
            aspectRatio:
              media.width > 0 && media.height > 0
                ? `${media.width} / ${Math.max(media.height, media.width / 2)}`
                : '16 / 9',
          },
    )
    .children(
      image === undefined
        ? null
        : h.img
            .class(
              `size-full ${small ? 'object-contain' : 'object-cover'}${blurred ? ' scale-[1.12] blur-[14px]' : ''}`,
            )
            .attrs({ src: image, alt: '', draggable: 'false' }),
      media.kind === 'video' || media.kind === 'animation'
        ? h.span
            .class(
              'absolute inset-0 flex items-center justify-center text-white',
            )
            .children(
              h.span
                .class(
                  'flex size-[44px] items-center justify-center rounded-tg-round bg-black/45',
                )
                .children(playIcon(h)),
            )
        : null,
    )
}

const KINDS = {
  Story: english('Story'),
  Gift: english('Gift'),
  Giveaway: english('Giveaway'),
  Bill: english('Bill'),
  PaidMedia: english('Paid media'),
  Game: english('Game'),
  Event: english('Event'),
  Invite: english('Group invite'),
  Other: '',
} as const satisfies Readonly<Record<Card['kind'], string>>

/** A moment of a card's fact: the day and the time. */
const moment = (seconds: string): string => {
  const at = Number(seconds)
  return `${dayLabel(at)}, ${clockTime(at)}`
}

const cardView = (
  model: Model,
  chatId: string,
  line: ChatLine,
  card: Card,
  h: Html.H<Message>,
): View.Input<Message> => {
  const { opens } = card
  const messageId = line.id ?? ''
  const go =
    opens?._tag === 'Link'
      ? {
          label: t('Open link'),
          message: Message.ClickedLink({ url: opens.url }),
        }
      : opens?._tag === 'Message'
        ? {
            label: t('Go to the message'),
            message: Message.ClickedQuote({
              chatId,
              messageId: opens.messageId,
            }),
          }
        : undefined
  const title = OWN_TITLES.has(card.kind) ? told(card.title) : card.title
  return h.div
    .class('tg-card flex w-[17rem] max-w-full flex-col gap-1.5')
    .attrs({
      role: 'group',
      'aria-label': `${t(KINDS[card.kind])}: ${title}`,
    })
    .children(
      KINDS[card.kind] === ''
        ? null
        : h.span
            .class('text-[13px] font-semibold text-tg-primary')
            .children(t(KINDS[card.kind])),
      ...(card.media ?? []).map((media, index) =>
        media.fileId === 0
          ? h.span
              .key(`media${index}`)
              .class('block w-full')
              .children(picture(model, media, h))
          : h.button
              .key(`media${index}`)
              .class(
                'flex w-full cursor-pointer justify-center border-0 bg-transparent p-0 *:pointer-events-none',
              )
              .attrs({ type: 'button', 'aria-label': t('View media') })
              .on(
                'click',
                Message.ClickedCardMedia({ chatId, messageId, index }),
              )
              .children(picture(model, media, h)),
      ),
      h.span
        .class('text-[15px] font-semibold [overflow-wrap:anywhere]')
        .children(...emojiText(title, h)),
      card.text === undefined
        ? null
        : h.span
            .class('whitespace-pre-wrap [overflow-wrap:anywhere]')
            .children(...emojiText(card.text, h)),
      ...(card.facts ?? []).map((fact, index) =>
        h.span
          .key(`fact${index}`)
          .class('flex gap-2 text-[14px]')
          .children(
            h.span.class('shrink-0 opacity-70').children(told(fact.label)),
            h.span
              .class('min-w-0 flex-1 text-right [overflow-wrap:anywhere]')
              .children(
                ...emojiText(
                  fact.date === true
                    ? moment(fact.value)
                    : valueOf(fact.label, fact.value),
                  h,
                ),
              ),
          ),
      ),
      card.locked === undefined
        ? null
        : h.span
            .class('tg-card-locked text-[14px] opacity-80')
            .children(told(card.locked)),
      go === undefined
        ? null
        : h.button
            .class(
              'cursor-pointer rounded-tg-button border-0 bg-[color-mix(in_srgb,var(--tg-primary)_14%,transparent)] px-3 py-2 text-[14px] font-medium text-inherit',
            )
            .attrs({ type: 'button' })
            .on('click', go.message)
            .children(go.label),
    )
}

const checklistView = (
  model: Model,
  chatId: string,
  line: ChatLine,
  list: Checklist,
  h: Html.H<Message>,
): View.Input<Message> => {
  const messageId = line.id ?? ''
  const ours = canInChat(model, chatId, 'checklists')
  const writing = Option.getOrUndefined(
    Option.filter(
      model.extras.task,
      task => task.chatId === chatId && task.messageId === messageId,
    ),
  )
  const done = list.tasks.filter(task => task.done).length
  return h.div
    .class('tg-checklist flex w-[17rem] max-w-full flex-col gap-1')
    .attrs({
      role: 'group',
      'aria-label': t('Checklist: {title}', { title: list.title }),
    })
    .children(
      h.span.class('font-semibold').children(...emojiText(list.title, h)),
      h.span
        .class('text-[13px] opacity-70')
        .children(
          t('{done} of {count} done', { done, count: list.tasks.length }),
        ),
      ...list.tasks.map(task =>
        h.label
          .key(`${task.id}`)
          .class(
            `flex items-start gap-2 py-0.5${list.canMark && ours ? ' cursor-pointer' : ''}`,
          )
          .children(
            h.input
              .class('mt-[3px] size-[1.1rem] accent-[var(--tg-primary)]')
              .attrs({ type: 'checkbox' })
              .prop('checked', task.done)
              .disabled(
                !list.canMark ||
                  !ours ||
                  model.extras.marking.includes(
                    taskKey(chatId, messageId, task.id),
                  ),
              )
              .on(
                'change',
                Message.ClickedTask({
                  chatId,
                  messageId,
                  task: task.id,
                  done: !task.done,
                }),
              ),
            h.span.class('min-w-0 flex-1 [overflow-wrap:anywhere]').children(
              h.span
                .class(task.done ? 'line-through opacity-70' : '')
                .children(...emojiText(task.text, h)),
              task.by === undefined || task.by.name === ''
                ? null
                : h.span.class('block text-[13px] opacity-70').children(
                    ...whoIn(
                      task.by.name,
                      [
                        {
                          ...task.by,
                          called: senderIn(model, chatId, task.by),
                        },
                      ],
                      h,
                    ),
                  ),
            ),
          ),
      ),
      list.canMark || !ours
        ? null
        : h.span
            .class('tg-checklist-closed text-[13px] opacity-70')
            .children(t('This account cannot tick these tasks')),
      !list.canAdd || !ours
        ? null
        : writing === undefined
          ? h.button
              .key('add')
              .class(
                'cursor-pointer border-0 bg-transparent p-0 py-1 text-left text-[14px] font-medium text-tg-primary',
              )
              .attrs({ type: 'button' })
              .on('click', Message.ClickedAddTask({ chatId, messageId }))
              .children(t('Add a task'))
          : h.div
              .key('write')
              .class('flex items-center gap-1')
              .children(
                h.input
                  .class(
                    'min-w-0 flex-1 rounded-tg-field border-2 border-tg-border bg-transparent px-2 py-1 text-[15px] text-inherit outline-none focus:border-tg-primary pointer-coarse:text-[16px]',
                  )
                  .attrs({ type: 'text', 'aria-label': t('New task') })
                  .value(writing.text)
                  .on('input', ({ value }) => Message.UpdatedTask({ value })),
                h.button
                  .class(
                    'cursor-pointer border-0 bg-transparent px-1 text-[14px] font-semibold text-tg-primary',
                  )
                  .attrs({ type: 'button' })
                  .on('click', Message.SubmittedTask())
                  .children(t('Add')),
                h.button
                  .class(
                    'cursor-pointer border-0 bg-transparent px-1 text-[14px] text-tg-muted',
                  )
                  .attrs({ type: 'button' })
                  .on('click', Message.ClosedTask())
                  .children(t('Cancel')),
              ),
    )
}

/** What stands in a bubble for a message whose extras are the message. */
export const extrasView = (
  model: Model,
  chatId: string,
  line: ChatLine,
  h: Html.H<Message>,
): View.Input<Message> => {
  const { extras } = line
  return extras?.card !== undefined
    ? cardView(model, chatId, line, extras.card, h)
    : extras?.checklist !== undefined
      ? checklistView(model, chatId, line, extras.checklist, h)
      : extras?.dice !== undefined
        ? diceView(model, extras.dice, h)
        : extras?.article !== undefined
          ? articleBubble(model, chatId, line, extras.article, h)
          : null
}
