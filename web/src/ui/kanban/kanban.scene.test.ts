import * as Effect from 'effect/Effect'
import * as Option from 'effect/Option'
import { HtmlCommand } from 'effect/ui/html'
import { HtmlLocator, HtmlScene } from 'effect/ui/html/testing'
import { Locator } from 'effect/ui/testing'
import { expect, test } from 'vitest'

import { Kanban, Message, OutMessage } from './kanban'

test('board exposes status columns, draggable cases, and a live region', () => {
  Effect.gen(function* () {
    const s = yield* HtmlScene.make(Kanban, {})
    s.expect(HtmlLocator.role('region', { name: 'Case pipeline' }))
      .toExist()
      .expect(HtmlLocator.role('listbox', { name: 'New' }))
      .toExist()
      .expect(HtmlLocator.role('listbox', { name: 'Active' }))
      .toExist()
      .expect(HtmlLocator.role('listbox', { name: 'Waiting' }))
      .toExist()
      .expect(HtmlLocator.role('listbox', { name: 'Done' }))
      .toExist()
      .expect(HtmlLocator.role('option'))
      .toHaveCount(4)
      .expect(HtmlLocator.role('option', { name: 'Ada · billing' }))
      .toHaveAttributes({
        'aria-roledescription': 'draggable',
        'aria-grabbed': 'false',
        'aria-describedby': 'case-pipeline-instructions',
      })
      .expect(Locator.attr('id', 'case-pipeline-instructions'))
      .toHaveText(/Space or Enter/)
      .expect(HtmlLocator.role('status'))
      .toExist()
  }).pipe(Effect.scoped, Effect.runSync)
})

test('keyboard pickup, move, and drop announce the new status', () => {
  Effect.gen(function* () {
    const s = yield* HtmlScene.make(Kanban, {})
    s.keydown(HtmlLocator.role('option', { name: 'Ada · billing' }), ' ')
      .expect(HtmlLocator.role('option', { name: 'Ada · billing' }))
      .toHaveAttribute('aria-grabbed', 'true')
      .expect(HtmlLocator.role('status'))
      .toHaveText(/Picked up Ada · billing/)
      .fireDocument('keydown', { key: 'Tab' })
      .expect(HtmlLocator.role('status'))
      .toHaveText(/Ada · billing over Active/)
      .fireDocument('keydown', { key: 'Enter' })
      .emitted(
        OutMessage.MovedCase({
          caseId: 'case-ada',
          fromStatus: 'New',
          toStatus: 'Active',
          toIndex: 0,
        }),
      )
      .resolve(HtmlCommand.Focus, { found: true })
      .expect(HtmlLocator.role('status'))
      .toHaveText('Moved Ada · billing to Active, slot 1.')
      .expect(HtmlLocator.role('listbox', { name: 'Active' }))
      .toHaveText(/Ada · billing/)
    expect(
      Locator.textOf(s.get(HtmlLocator.role('listbox', { name: 'New' }))),
    ).not.toContain('Ada · billing')
  }).pipe(Effect.scoped, Effect.runSync)
})

test('touch drag moves a case between columns', () => {
  Effect.gen(function* () {
    const s = yield* HtmlScene.make(Kanban, {})
    s.fire(
      HtmlLocator.role('option', { name: 'Lin · onboarding' }),
      'pointerdown',
      {
        pointerType: 'touch',
        button: 0,
        x: 0,
        y: 0,
      },
    )
      .subscription(
        'kanban/pointermove:"case-pipeline"',
        Message.MovedPointer({
          clientX: 12,
          clientY: 20,
          maybeDropTarget: Option.some({ status: 'Done', index: 1 }),
        }),
      )
      .expect(HtmlLocator.role('status'))
      .toHaveText(/Dragging Lin · onboarding/)
      .fireDocument('pointerup', {})
      .emitted(
        OutMessage.MovedCase({
          caseId: 'case-lin',
          fromStatus: 'Active',
          toStatus: 'Done',
          toIndex: 1,
        }),
      )
      .expect(HtmlLocator.role('status'))
      .toHaveText('Moved Lin · onboarding to Done, slot 2.')
      .expect(HtmlLocator.role('listbox', { name: 'Done' }))
      .toHaveText(/Lin · onboarding/)
  }).pipe(Effect.scoped, Effect.runSync)
})

test('mouse drag reorders within a column when two cases share a status', () => {
  Effect.gen(function* () {
    const s = yield* HtmlScene.make(Kanban, {
      cases: [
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
      ],
    })
    s.fire(HtmlLocator.role('option', { name: 'Alpha' }), 'pointerdown', {
      pointerType: 'mouse',
      button: 0,
      x: 0,
      y: 0,
    })
      .subscription(
        'kanban/pointermove:"case-pipeline"',
        Message.MovedPointer({
          clientX: 0,
          clientY: 30,
          maybeDropTarget: Option.some({ status: 'New', index: 2 }),
        }),
      )
      .fireDocument('pointerup', {})
      .emitted(
        OutMessage.MovedCase({
          caseId: 'case-a',
          fromStatus: 'New',
          toStatus: 'New',
          toIndex: 2,
        }),
      )
      .expect(HtmlLocator.role('status'))
      .toHaveText('Moved Alpha to New, slot 2.')
      .expect(HtmlLocator.role('listbox', { name: 'New' }))
      .toHaveText(/Beta/)
  }).pipe(Effect.scoped, Effect.runSync)
})

test('escape cancels a keyboard drag and announces it', () => {
  Effect.gen(function* () {
    const s = yield* HtmlScene.make(Kanban, {})
    s.keydown(HtmlLocator.role('option', { name: 'Sam · access' }), 'Enter')
      .expect(HtmlLocator.role('status'))
      .toHaveText(/Picked up Sam · access/)
      .fireDocument('keydown', { key: 'Escape' })
      .resolve(HtmlCommand.Focus, { found: true })
      .expect(HtmlLocator.role('status'))
      .toHaveText('Cancelled moving Sam · access.')
      .expect(HtmlLocator.role('listbox', { name: 'Waiting' }))
      .toHaveText(/Sam · access/)
      .expect(HtmlLocator.role('option', { name: 'Sam · access' }))
      .toHaveAttribute('aria-grabbed', 'false')
  }).pipe(Effect.scoped, Effect.runSync)
})
