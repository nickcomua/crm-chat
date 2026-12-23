import * as Option from 'effect/Option'
import { UiStruct } from 'effect/ui'
import { Story } from 'effect/ui/testing'
import { expect, test } from 'vitest'

import { SaveChat, StopExport } from './export'
// main.ts first: the page's modules import each other.
import { App, Message, type Model, initialModel } from './main'

const chatId = 'a:b'
const seeded: Model = UiStruct.evolve(initialModel, {
  login: { _tag: 'Closed' },
  inApp: true,
  accounts: [
    {
      id: 'a',
      title: 'Me',
      network: 'signal',
      chats: [{ id: chatId, title: 'B', kind: 'Dialog' }],
    },
  ],
})

const run = (steps: (s: Story.Steps<typeof App>) => void) =>
  steps(Story.start(App, {}).given(seeded))

const names = (s: Story.Steps<typeof App>) =>
  s.pending.map(({ command }) => command.name)

const status = (s: Story.Steps<typeof App>) =>
  Option.getOrUndefined(s.model.exporting)?.status

test('only the chat asked for is saved, once the person starts it', () => {
  run(s => {
    s.send(Message.ClickedExport({ chatId }))
    expect(names(s)).toEqual([])
    s.send(Message.ToggledExportMedia()).send(Message.StartedExport())
    expect(s.pending.map(({ command }) => command.args)).toEqual([
      { network: 'signal', id: 'a', chatId, title: 'B', media: false },
    ])
    expect(status(s)).toBe('Running')
    // A second click starts no second one.
    s.keepPending(SaveChat).send(Message.StartedExport())
    expect(names(s)).toEqual(['SaveChat'])
  })
})

test('closing while it runs stops it; what is saved is said', () => {
  run(s => {
    s.send(Message.ClickedExport({ chatId }))
      .send(Message.StartedExport())
      .keepPending(SaveChat)
      .send(Message.ClosedExport())
    expect(names(s)).toEqual(['SaveChat', 'StopExport'])
    s.resolve(StopExport, Message.CompletedQuietly()).resolve(
      SaveChat,
      Message.FinishedExport({
        folder: '/x',
        progress: Option.some({ messages: 2, files: 1, missing: 1 }),
      }),
    )
    expect(status(s)).toBe('Done')
    s.send(Message.ClosedExport())
    expect(status(s)).toBeUndefined()
  })
})

test('no folder picked is no failure', () => {
  run(s => {
    s.send(Message.ClickedExport({ chatId }))
      .send(Message.StartedExport())
      .resolve(
        SaveChat,
        Message.FinishedExport({ folder: '', progress: Option.none() }),
      )
    expect(status(s)).toBe('Asking')
    expect(Option.getOrThrow(s.model.exporting).note).toBe('')
  })
})
