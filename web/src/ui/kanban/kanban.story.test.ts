import * as Effect from 'effect/Effect'
import * as Option from 'effect/Option'
import { HtmlCommand } from 'effect/ui/html'
import { Story } from 'effect/ui/testing'
import { expect, test } from 'vitest'

import { type CaseCard, Kanban, Message, OutMessage } from './kanban'

const pipeline: ReadonlyArray<CaseCard> = [
  {
    id: 'case-a',
    title: 'Alpha',
    summary: 'First',
    status: 'New',
  },
  {
    id: 'case-b',
    title: 'Beta',
    summary: 'Second',
    status: 'New',
  },
  {
    id: 'case-c',
    title: 'Gamma',
    summary: 'Third',
    status: 'Active',
  },
]

test('pointer drag reorders a case inside its status column', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(Kanban, { cases: pipeline })
    s.send(
      Message.PressedDraggable({
        itemId: 'case-a',
        status: 'New',
        index: 0,
        clientX: 0,
        clientY: 0,
      }),
    ).send(
      Message.MovedPointer({
        clientX: 0,
        clientY: 24,
        maybeDropTarget: Option.some({ status: 'New', index: 2 }),
      }),
    )
    expect(s.model.announcement).toBe('Dragging Alpha.')
    s.send(Message.ReleasedPointer()).emitted(
      OutMessage.MovedCase({
        caseId: 'case-a',
        fromStatus: 'New',
        toStatus: 'New',
        toIndex: 2,
      }),
    )
    expect(s.model.cases.map(caseCard => caseCard.id)).toEqual([
      'case-b',
      'case-a',
      'case-c',
    ])
    expect(s.model.cases[1]?.status).toBe('New')
    expect(s.model.announcement).toBe('Moved Alpha to New, slot 2.')
  }).pipe(Effect.scoped, Effect.runSync)
})

test('pointer drag moves a case into another status', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(Kanban, { cases: pipeline })
    s.send(
      Message.PressedDraggable({
        itemId: 'case-a',
        status: 'New',
        index: 0,
        clientX: 0,
        clientY: 0,
      }),
    )
      .send(
        Message.MovedPointer({
          clientX: 40,
          clientY: 0,
          maybeDropTarget: Option.some({ status: 'Active', index: 1 }),
        }),
      )
      .send(Message.ReleasedPointer())
      .emitted(
        OutMessage.MovedCase({
          caseId: 'case-a',
          fromStatus: 'New',
          toStatus: 'Active',
          toIndex: 1,
        }),
      )
    const alpha = s.model.cases.find(caseCard => caseCard.id === 'case-a')
    expect(alpha?.status).toBe('Active')
    expect(
      s.model.cases
        .filter(caseCard => caseCard.status === 'Active')
        .map(caseCard => caseCard.id),
    ).toEqual(['case-c', 'case-a'])
    expect(s.model.announcement).toBe('Moved Alpha to Active, slot 2.')
  }).pipe(Effect.scoped, Effect.runSync)
})

test('keyboard drag moves between columns and can be cancelled', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(Kanban, { cases: pipeline })
    s.send(
      Message.ActivatedKeyboardDrag({
        itemId: 'case-b',
        status: 'New',
        index: 1,
      }),
    )
    expect(s.model.announcement).toContain('Picked up Beta')
    expect(s.model.announcement).toContain('Escape cancels')
    s.send(Message.PressedMoveKey({ direction: 'NextColumn' }))
    expect(s.model.announcement).toBe('Beta over Active, slot 1.')
    expect(
      s.model.cases.find(caseCard => caseCard.id === 'case-b')?.status,
    ).toBe('New')
    s.send(Message.ConfirmedKeyboardDrop())
      .emitted(
        OutMessage.MovedCase({
          caseId: 'case-b',
          fromStatus: 'New',
          toStatus: 'Active',
          toIndex: 0,
        }),
      )
      .resolve(HtmlCommand.Focus, { found: true })
    expect(
      s.model.cases.find(caseCard => caseCard.id === 'case-b')?.status,
    ).toBe('Active')
    expect(s.model.announcement).toBe('Moved Beta to Active, slot 1.')
  }).pipe(Effect.scoped, Effect.runSync)

  Effect.gen(function* () {
    const s = yield* Story.make(Kanban, { cases: pipeline })
    s.send(
      Message.ActivatedKeyboardDrag({
        itemId: 'case-b',
        status: 'New',
        index: 1,
      }),
    )
      .send(Message.CancelledDrag())
      .resolve(HtmlCommand.Focus, { found: true })
    expect(s.model.announcement).toBe('Cancelled moving Beta.')
    expect(
      s.model.cases.find(caseCard => caseCard.id === 'case-b')?.status,
    ).toBe('New')
  }).pipe(Effect.scoped, Effect.runSync)
})

test('keyboard drag reorders within a column', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(Kanban, { cases: pipeline })
    s.send(
      Message.ActivatedKeyboardDrag({
        itemId: 'case-a',
        status: 'New',
        index: 0,
      }),
    )
      .send(Message.PressedMoveKey({ direction: 'Down' }))
      .send(Message.ConfirmedKeyboardDrop())
      .emitted(
        OutMessage.MovedCase({
          caseId: 'case-a',
          fromStatus: 'New',
          toStatus: 'New',
          toIndex: 1,
        }),
      )
      .resolve(HtmlCommand.Focus, { found: true })
    expect(
      s.model.cases
        .filter(caseCard => caseCard.status === 'New')
        .map(caseCard => caseCard.id),
    ).toEqual(['case-b', 'case-a'])
    expect(s.model.announcement).toBe('Moved Alpha to New, slot 2.')
  }).pipe(Effect.scoped, Effect.runSync)
})
