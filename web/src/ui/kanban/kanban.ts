import * as Array from 'effect/Array'
import * as Effect from 'effect/Effect'
import * as Option from 'effect/Option'
import * as Queue from 'effect/Queue'
import * as Schema from 'effect/Schema'
import * as Stream from 'effect/Stream'
import {
  Component,
  Subscription,
  UiSchema,
  UiStruct,
  type View,
} from 'effect/ui'
import { Html, HtmlCommand, HtmlSubscription } from 'effect/ui/html'

import {
  view as cardView,
  content,
  description,
  footer,
  header,
  title,
} from '../card/card'
import './kanban.css'

// MODEL
export const CaseStatus = Schema.Literals(['New', 'Active', 'Waiting', 'Done'])
export type CaseStatus = typeof CaseStatus.Type

export const caseStatuses: ReadonlyArray<CaseStatus> = [
  'New',
  'Active',
  'Waiting',
  'Done',
]

export const CaseCard = Schema.Struct({
  id: Schema.String,
  title: Schema.String,
  summary: Schema.String,
  status: CaseStatus,
})
export type CaseCard = typeof CaseCard.Type

export const DropTarget = Schema.Struct({
  status: CaseStatus,
  index: Schema.Number,
})
export type DropTarget = typeof DropTarget.Type

export const DragState = UiSchema.TaggedEnum({
  Idle: {},
  Pending: {
    itemId: Schema.String,
    sourceStatus: CaseStatus,
    sourceIndex: Schema.Number,
    startX: Schema.Number,
    startY: Schema.Number,
  },
  Dragging: {
    itemId: Schema.String,
    sourceStatus: CaseStatus,
    sourceIndex: Schema.Number,
    clientX: Schema.Number,
    clientY: Schema.Number,
    maybeDropTarget: Schema.Option(DropTarget),
  },
  KeyboardDragging: {
    itemId: Schema.String,
    sourceStatus: CaseStatus,
    sourceIndex: Schema.Number,
    targetStatus: CaseStatus,
    targetIndex: Schema.Number,
  },
})
export type DragState = typeof DragState.Type

export const MoveDirection = Schema.Literals([
  'Up',
  'Down',
  'PrevColumn',
  'NextColumn',
])
export type MoveDirection = typeof MoveDirection.Type

const isCaseStatus = Schema.is(CaseStatus)

export const Model = Schema.Struct({
  id: Schema.String,
  cases: Schema.Array(CaseCard),
  statuses: Schema.Array(CaseStatus),
  dragState: DragState,
  announcement: Schema.String,
})
export type Model = typeof Model.Type

export const Props = Schema.Struct({
  id: Schema.optional(Schema.String),
  cases: Schema.optional(Schema.Array(CaseCard)),
})
export type Props = typeof Props.Type

// MESSAGE
export const Message = UiSchema.TaggedEnum({
  PressedDraggable: {
    itemId: Schema.String,
    status: CaseStatus,
    index: Schema.Number,
    clientX: Schema.Number,
    clientY: Schema.Number,
  },
  MovedPointer: {
    clientX: Schema.Number,
    clientY: Schema.Number,
    maybeDropTarget: Schema.Option(DropTarget),
  },
  ReleasedPointer: {},
  ActivatedKeyboardDrag: {
    itemId: Schema.String,
    status: CaseStatus,
    index: Schema.Number,
  },
  PressedMoveKey: {
    direction: MoveDirection,
  },
  ConfirmedKeyboardDrop: {},
  CancelledDrag: {},
})
export type Message = typeof Message.Type

export const OutMessage = UiSchema.TaggedEnum({
  MovedCase: {
    caseId: Schema.String,
    fromStatus: CaseStatus,
    toStatus: CaseStatus,
    toIndex: Schema.Number,
  },
})
export type OutMessage = typeof OutMessage.Type

export type InitConfig = Readonly<{
  id?: string | undefined
  cases?: ReadonlyArray<CaseCard> | undefined
}>

const CardRef = Html.ref('KanbanCard', 'div')
const silent = () => Component.noop
const dragThresholdPx = 4

const demoCases: ReadonlyArray<CaseCard> = [
  {
    id: 'case-ada',
    title: 'Ada · billing',
    summary: 'Invoice 1042 does not match the chat.',
    status: 'New',
  },
  {
    id: 'case-lin',
    title: 'Lin · onboarding',
    summary: 'Waiting for the workspace name.',
    status: 'Active',
  },
  {
    id: 'case-sam',
    title: 'Sam · access',
    summary: 'Asked a manager to approve the invite.',
    status: 'Waiting',
  },
  {
    id: 'case-noor',
    title: 'Noor · welcome',
    summary: 'Sent the channel links.',
    status: 'Done',
  },
]

const columnCases = (
  cases: ReadonlyArray<CaseCard>,
  status: CaseStatus,
): ReadonlyArray<CaseCard> =>
  cases.filter(caseCard => caseCard.status === status)

const titleFor = (cases: ReadonlyArray<CaseCard>, caseId: string): string =>
  Option.match(
    Array.findFirst(cases, caseCard => caseCard.id === caseId),
    {
      onNone: () => 'Case',
      onSome: caseCard => caseCard.title,
    },
  )

const replaceColumn = (
  cases: ReadonlyArray<CaseCard>,
  statuses: ReadonlyArray<CaseStatus>,
  status: CaseStatus,
  nextColumn: ReadonlyArray<CaseCard>,
): ReadonlyArray<CaseCard> =>
  Array.flatMap(statuses, columnStatus =>
    columnStatus === status ? nextColumn : columnCases(cases, columnStatus),
  )

const insertCase = (
  items: ReadonlyArray<CaseCard>,
  index: number,
  item: CaseCard,
): ReadonlyArray<CaseCard> => {
  const bounded = Math.min(Math.max(index, 0), items.length)
  return Option.getOrElse(Array.insertAt(items, bounded, item), () => items)
}

const reorderCases = (
  cases: ReadonlyArray<CaseCard>,
  statuses: ReadonlyArray<CaseStatus>,
  fromStatus: CaseStatus,
  fromIndex: number,
  toStatus: CaseStatus,
  slot: number,
): ReadonlyArray<CaseCard> => {
  const source = columnCases(cases, fromStatus)
  const item = source[fromIndex]
  if (item === undefined) {
    return cases
  }
  const moved = UiStruct.evolve(item, { status: toStatus })
  const removed = Array.remove(source, fromIndex)
  if (fromStatus === toStatus) {
    return replaceColumn(
      cases,
      statuses,
      toStatus,
      insertCase(removed, slot, moved),
    )
  }
  const withoutSource = replaceColumn(cases, statuses, fromStatus, removed)
  const destination = columnCases(withoutSource, toStatus)
  return replaceColumn(
    withoutSource,
    statuses,
    toStatus,
    insertCase(destination, slot, moved),
  )
}

const sameBoard = (
  left: ReadonlyArray<CaseCard>,
  right: ReadonlyArray<CaseCard>,
): boolean =>
  left.length === right.length &&
  left.every(
    (caseCard, index) =>
      caseCard.id === right[index]?.id &&
      caseCard.status === right[index]?.status,
  )

const slotLabel = (
  cases: ReadonlyArray<CaseCard>,
  caseId: string,
  status: CaseStatus,
): string => {
  const index = Option.getOrElse(
    Array.findFirstIndex(
      columnCases(cases, status),
      caseCard => caseCard.id === caseId,
    ),
    () => 0,
  )
  return String(index + 1)
}

const draggedItemId = (dragState: DragState): Option.Option<string> =>
  DragState.match(dragState, {
    Idle: () => Option.none(),
    Pending: ({ itemId }) => Option.some(itemId),
    Dragging: ({ itemId }) => Option.some(itemId),
    KeyboardDragging: ({ itemId }) => Option.some(itemId),
  })

const dropTargetOf = (dragState: DragState): Option.Option<DropTarget> =>
  DragState.match(dragState, {
    Idle: () => Option.none(),
    Pending: () => Option.none(),
    Dragging: ({ maybeDropTarget }) => maybeDropTarget,
    KeyboardDragging: ({ targetStatus, targetIndex }) =>
      Option.some({ status: targetStatus, index: targetIndex }),
  })

const hitTestDropTarget = (
  clientX: number,
  clientY: number,
): Option.Option<DropTarget> => {
  if (typeof document === 'undefined') {
    return Option.none()
  }
  const columns = document.querySelectorAll<HTMLElement>('[data-kanban-column]')
  for (const column of columns) {
    const rect = column.getBoundingClientRect()
    if (
      clientX >= rect.left &&
      clientX <= rect.right &&
      clientY >= rect.top &&
      clientY <= rect.bottom
    ) {
      const status = column.dataset['kanbanColumn']
      if (status === undefined || !isCaseStatus(status)) {
        continue
      }
      const cards = column.querySelectorAll<HTMLElement>('[data-kanban-card]')
      let index = cards.length
      for (let i = 0; i < cards.length; i++) {
        const card = cards[i]
        if (card === undefined) continue
        const cardRect = card.getBoundingClientRect()
        if (clientY < cardRect.top + cardRect.height / 2) {
          index = i
          break
        }
      }
      return Option.some({ status, index })
    }
  }
  return Option.none()
}

// INIT
export const initialModel = (config: InitConfig = {}): Model => ({
  id: config.id ?? 'case-pipeline',
  cases: config.cases ?? demoCases,
  statuses: caseStatuses,
  dragState: DragState.Idle(),
  announcement: '',
})

// UPDATE
type Step = Component.Step<Model, Message, OutMessage>

const placeCase = (
  $: Step,
  itemId: string,
  fromStatus: CaseStatus,
  fromIndex: number,
  toStatus: CaseStatus,
  toIndex: number,
  slot: number,
  focusCard: boolean,
) => {
  const nextCases = reorderCases(
    $.model.cases,
    $.model.statuses,
    fromStatus,
    fromIndex,
    toStatus,
    slot,
  )
  const cardTitle = titleFor($.model.cases, itemId)
  const changed = !sameBoard($.model.cases, nextCases)
  const slotText = slotLabel(nextCases, itemId, toStatus)
  const announcement = changed
    ? `Moved ${cardTitle} to ${toStatus}, slot ${slotText}.`
    : `Left ${cardTitle} in ${toStatus}.`
  let next = $.evolve({
    cases: nextCases,
    dragState: DragState.Idle(),
    announcement,
  })
  if (changed) {
    next = next.emit(
      OutMessage.MovedCase({
        caseId: itemId,
        fromStatus,
        toStatus,
        toIndex,
      }),
    )
  }
  if (focusCard) {
    return next.run(
      HtmlCommand.focus(CardRef.at(itemId), silent, { preventScroll: true }),
    )
  }
  return next
}

export const update = ($: Step, message: Message) =>
  Message.match(message, {
    PressedDraggable: ({ itemId, status, index, clientX, clientY }) =>
      $.evolve({
        dragState: DragState.Pending({
          itemId,
          sourceStatus: status,
          sourceIndex: index,
          startX: clientX,
          startY: clientY,
        }),
      }),
    MovedPointer: ({ clientX, clientY, maybeDropTarget }) =>
      DragState.match($.model.dragState, {
        Idle: () => $,
        KeyboardDragging: () => $,
        Pending: ({ itemId, sourceStatus, sourceIndex, startX, startY }) => {
          const distance = Math.hypot(clientX - startX, clientY - startY)
          if (distance < dragThresholdPx) {
            return $
          }
          return $.evolve({
            dragState: DragState.Dragging({
              itemId,
              sourceStatus,
              sourceIndex,
              clientX,
              clientY,
              maybeDropTarget,
            }),
            announcement: `Dragging ${titleFor($.model.cases, itemId)}.`,
          })
        },
        Dragging: ({ itemId, sourceStatus, sourceIndex }) =>
          $.evolve({
            dragState: DragState.Dragging({
              itemId,
              sourceStatus,
              sourceIndex,
              clientX,
              clientY,
              maybeDropTarget,
            }),
          }),
      }),
    ReleasedPointer: () =>
      DragState.match($.model.dragState, {
        Idle: () => $,
        KeyboardDragging: () => $,
        Pending: () => $.evolve({ dragState: DragState.Idle() }),
        Dragging: ({ itemId, sourceStatus, sourceIndex, maybeDropTarget }) =>
          Option.match(maybeDropTarget, {
            onNone: () => $.evolve({ dragState: DragState.Idle() }),
            onSome: ({ status: toStatus, index: toIndex }) => {
              const slot =
                sourceStatus === toStatus && toIndex > sourceIndex
                  ? toIndex - 1
                  : toIndex
              return placeCase(
                $,
                itemId,
                sourceStatus,
                sourceIndex,
                toStatus,
                toIndex,
                slot,
                false,
              )
            },
          }),
      }),
    ActivatedKeyboardDrag: ({ itemId, status, index }) => {
      const cardTitle = titleFor($.model.cases, itemId)
      return $.evolve({
        dragState: DragState.KeyboardDragging({
          itemId,
          sourceStatus: status,
          sourceIndex: index,
          targetStatus: status,
          targetIndex: index,
        }),
        announcement: `Picked up ${cardTitle} from ${status}, slot ${String(index + 1)}. Arrow up and arrow down move within the column. Tab and shift tab move between columns. Enter drops the case. Escape cancels.`,
      })
    },
    PressedMoveKey: ({ direction }) => {
      if ($.model.dragState._tag !== 'KeyboardDragging') {
        return $
      }
      const { itemId, sourceStatus, sourceIndex, targetStatus, targetIndex } =
        $.model.dragState
      let nextStatus = targetStatus
      let nextIndex = targetIndex
      if (direction === 'Up') {
        nextIndex = Math.max(0, targetIndex - 1)
      } else if (direction === 'Down') {
        const colLen = columnCases($.model.cases, targetStatus).length
        const maxIndex =
          targetStatus === sourceStatus ? Math.max(0, colLen - 1) : colLen
        nextIndex = Math.min(maxIndex, targetIndex + 1)
      } else {
        const colIdx = $.model.statuses.indexOf(targetStatus)
        const delta = direction === 'NextColumn' ? 1 : -1
        const candidate = $.model.statuses[colIdx + delta]
        if (candidate !== undefined) {
          nextStatus = candidate
          nextIndex = 0
        }
      }
      if (nextStatus === targetStatus && nextIndex === targetIndex) {
        return $
      }
      const cardTitle = titleFor($.model.cases, itemId)
      return $.evolve({
        dragState: DragState.KeyboardDragging({
          itemId,
          sourceStatus,
          sourceIndex,
          targetStatus: nextStatus,
          targetIndex: nextIndex,
        }),
        announcement: `${cardTitle} over ${nextStatus}, slot ${String(nextIndex + 1)}.`,
      })
    },
    ConfirmedKeyboardDrop: () => {
      if ($.model.dragState._tag !== 'KeyboardDragging') {
        return $
      }
      const { itemId, sourceStatus, sourceIndex, targetStatus, targetIndex } =
        $.model.dragState
      return placeCase(
        $,
        itemId,
        sourceStatus,
        sourceIndex,
        targetStatus,
        targetIndex,
        targetIndex,
        true,
      )
    },
    CancelledDrag: () =>
      DragState.match($.model.dragState, {
        Idle: () => $,
        Pending: () => $.evolve({ dragState: DragState.Idle() }),
        Dragging: ({ itemId }) =>
          $.evolve({
            dragState: DragState.Idle(),
            announcement: `Cancelled moving ${titleFor($.model.cases, itemId)}.`,
          }),
        KeyboardDragging: ({ itemId }) =>
          $.evolve({
            dragState: DragState.Idle(),
            announcement: `Cancelled moving ${titleFor($.model.cases, itemId)}.`,
          }).run(
            HtmlCommand.focus(CardRef.at(itemId), silent, {
              preventScroll: true,
            }),
          ),
      }),
  })

// SUBSCRIPTION
export const subscriptions = ({ model }: { readonly model: Model }) => {
  if (model.dragState._tag === 'KeyboardDragging') {
    return [
      HtmlSubscription.onDocument(
        'keydown',
        ({ key, shift }) => {
          if (key === 'ArrowUp') {
            return Message.PressedMoveKey({ direction: 'Up' })
          }
          if (key === 'ArrowDown') {
            return Message.PressedMoveKey({ direction: 'Down' })
          }
          if (key === 'Tab') {
            return Message.PressedMoveKey({
              direction: shift ? 'PrevColumn' : 'NextColumn',
            })
          }
          if (key === 'ArrowLeft') {
            return Message.PressedMoveKey({ direction: 'PrevColumn' })
          }
          if (key === 'ArrowRight') {
            return Message.PressedMoveKey({ direction: 'NextColumn' })
          }
          if (key === 'Enter' || key === ' ') {
            return Message.ConfirmedKeyboardDrop()
          }
          if (key === 'Escape') {
            return Message.CancelledDrag()
          }
          return undefined
        },
        { preventDefault: true },
      ),
    ]
  }
  if (
    model.dragState._tag === 'Pending' ||
    model.dragState._tag === 'Dragging'
  ) {
    return [
      HtmlSubscription.onDocument('pointerup', () => Message.ReleasedPointer()),
      HtmlSubscription.onDocument('pointercancel', () =>
        Message.CancelledDrag(),
      ),
      Subscription.make('kanban/pointermove', model.id, () =>
        Stream.callback<Message>(queue =>
          Effect.acquireRelease(
            Effect.sync(() => {
              if (typeof window === 'undefined') {
                return undefined
              }
              const onMove = (event: PointerEvent) => {
                Queue.offerUnsafe(
                  queue,
                  Message.MovedPointer({
                    clientX: event.clientX,
                    clientY: event.clientY,
                    maybeDropTarget: hitTestDropTarget(
                      event.clientX,
                      event.clientY,
                    ),
                  }),
                )
              }
              window.addEventListener('pointermove', onMove)
              return onMove
            }),
            onMove =>
              Effect.sync(() => {
                if (onMove !== undefined && typeof window !== 'undefined') {
                  window.removeEventListener('pointermove', onMove)
                }
              }),
          ),
        ),
      ),
    ]
  }
  return []
}

// VIEW
const instructions =
  'Press Space or Enter to pick up a case. Arrow up and arrow down move within the column. Tab and shift tab move between columns. Enter drops the case. Escape cancels.'

const placeholder = (h: Html.H<Message>): View.Content<Message> =>
  h.div.class('ui-kanban-placeholder').attr('aria-hidden', 'true')

const emptyColumn = (h: Html.H<Message>): View.Content<Message> =>
  h.p.class('ui-kanban-empty').children('No cases')

const caseCardView = (
  model: Model,
  caseCard: CaseCard,
  status: CaseStatus,
  index: number,
  h: Html.H<Message>,
): View.Content<Message> => {
  const lifted = Option.match(draggedItemId(model.dragState), {
    onNone: () => false,
    onSome: caseId => caseId === caseCard.id,
  })
  const cardClass = lifted
    ? 'ui-kanban-card ui-kanban-card-lifted'
    : 'ui-kanban-card'
  let cardEl = h.div
    .key(caseCard.id)
    .ref(CardRef.at(caseCard.id))
    .class(cardClass)
    .attrs({
      role: 'option',
      tabindex: '0',
      'aria-label': caseCard.title,
      'aria-describedby': `${model.id}-instructions`,
      'aria-roledescription': 'draggable',
      'aria-grabbed': lifted ? 'true' : 'false',
      'data-kanban-card': caseCard.id,
    })
    .on('pointerdown', ({ button, x, y }) => {
      if (button !== 0 || model.dragState._tag !== 'Idle') {
        return undefined
      }
      return Message.PressedDraggable({
        itemId: caseCard.id,
        status,
        index,
        clientX: x,
        clientY: y,
      })
    })
  if (model.dragState._tag === 'Idle') {
    cardEl = cardEl.on(
      'keydown',
      ({ key }) => {
        if (key === ' ' || key === 'Enter') {
          return Message.ActivatedKeyboardDrag({
            itemId: caseCard.id,
            status,
            index,
          })
        }
        return undefined
      },
      { preventDefault: true },
    )
  }
  return cardEl.children(
    cardView(
      {},
      [
        header(
          {},
          [
            title({}, [caseCard.title], h),
            description({}, [caseCard.summary], h),
          ],
          h,
        ),
        content({}, [caseCard.summary], h),
        footer({}, [status], h),
      ],
      h,
    ),
  )
}

const columnBody = (
  model: Model,
  status: CaseStatus,
  h: Html.H<Message>,
): ReadonlyArray<View.Content<Message>> => {
  const cards = columnCases(model.cases, status)
  const placeholderAt = Option.flatMap(dropTargetOf(model.dragState), target =>
    target.status === status ? Option.some(target.index) : Option.none(),
  )
  const rows = Array.flatMap(cards, (caseCard, index) => {
    const before = Option.match(placeholderAt, {
      onNone: () => Array.empty<View.Content<Message>>(),
      onSome: slot =>
        slot === index
          ? [placeholder(h)]
          : Array.empty<View.Content<Message>>(),
    })
    return Array.append(before, caseCardView(model, caseCard, status, index, h))
  })
  const withEnd = Option.match(placeholderAt, {
    onNone: () => rows,
    onSome: slot =>
      slot >= cards.length ? Array.append(rows, placeholder(h)) : rows,
  })
  if (Array.isReadonlyArrayEmpty(withEnd)) {
    return [emptyColumn(h)]
  }
  return withEnd
}

const columnView = (
  model: Model,
  status: CaseStatus,
  h: Html.H<Message>,
): View.Content<Message> => {
  const count = columnCases(model.cases, status).length
  return h.section
    .key(status)
    .class('ui-kanban-column')
    .attrs({
      role: 'listbox',
      'aria-label': status,
      'data-kanban-column': status,
    })
    .children(
      h.header
        .class('ui-kanban-column-header')
        .children(
          h.h3.class('ui-kanban-column-title').children(status),
          h.span.class('ui-kanban-count').children(String(count)),
        ),
      ...columnBody(model, status, h),
    )
}

const ghost = (
  model: Model,
  h: Html.H<Message>,
): View.Content<Message> | null => {
  if (model.dragState._tag !== 'Dragging') {
    return null
  }
  const { itemId, clientX, clientY } = model.dragState
  return h.div
    .class('ui-kanban-ghost')
    .attr('aria-hidden', 'true')
    .style({
      position: 'fixed',
      left: `${clientX}px`,
      top: `${clientY}px`,
      pointerEvents: 'none',
    })
    .children(titleFor(model.cases, itemId))
}

export const view = (h: Html.H<Message>, model: Model): View.Content<Message> =>
  h.section
    .class('ui-kanban')
    .attr('aria-label', 'Case pipeline')
    .children(
      h.h2.class('ui-sr-only').children('Case pipeline'),
      h.div
        .class('ui-kanban-columns')
        .children(
          ...Array.map(model.statuses, status => columnView(model, status, h)),
        ),
      ghost(model, h),
      h.div
        .id(`${model.id}-status`)
        .class('ui-sr-only')
        .attrs({
          role: 'status',
          'aria-live': 'polite',
          'aria-atomic': 'true',
        })
        .children(model.announcement),
      h.p
        .id(`${model.id}-instructions`)
        .class('ui-sr-only')
        .children(instructions),
    )

export const Kanban = Html.component({
  name: 'Kanban',
  props: Props,
  model: Model,
  message: Message,
  events: OutMessage,
}).make({
  init: ({ props }) => initialModel(props),
  update,
  view,
  subscriptions,
})

/** Static gallery snapshot. Mount Kanban for drag and keyboard. */
export const demo = (h: Html.H<Message>): View.Content<Message> =>
  view(h, initialModel())
