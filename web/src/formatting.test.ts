import * as Effect from 'effect/Effect'
import * as Option from 'effect/Option'
import { UiStruct } from 'effect/ui'
import { HtmlCommand } from 'effect/ui/html'
import { Story } from 'effect/ui/testing'
import { expect, test } from 'vitest'

// First, as in the app: formatting.ts and main.ts import each other.
import './main'
import { addressOf, formats, formatted } from './formatting'
import type { FormatKind } from './formattingSchema'
import { App, Message, type Model, initialModel } from './main'
import type { Markup } from './networks'

const having = (network: 'telegram' | 'whatsapp' | 'linkedin'): Model =>
  UiStruct.evolve(initialModel, {
    starting: false,
    login: { _tag: 'Closed' },
    accounts: [
      {
        id: 'a',
        title: 'Me',
        network,
        chats: [{ id: 'a:1', title: 'Ann', kind: 'Dialog' }],
      },
    ],
    selectedAccountId: 'a',
    maybeOpenChatId: Option.some('a:1'),
  })

/** The text after, with what is chosen in it between ‹ and ›. */
const after = (marked: string, kind: FormatKind, markup: Markup) => {
  const start = marked.indexOf('‹')
  const end = marked.indexOf('›') - 1
  const text = marked.replace(/[‹›]/gu, '')
  const change = formatted(text, { start, end }, kind, markup)
  if (change === undefined) {
    return undefined
  }
  const { from, to, text: put, chosen } = change
  return `${text.slice(0, from)}${put.slice(0, chosen.start)}‹${put.slice(chosen.start, chosen.end)}›${put.slice(chosen.end)}${text.slice(to)}`
}

test("the network's marks go around the chosen words, and off again", () => {
  expect(after('a ‹b c› d', 'bold', 'telegram')).toBe('a **‹b c›** d')
  expect(after('a **‹b c›** d', 'bold', 'telegram')).toBe('a ‹b c› d')
  expect(after('a ‹**b c**› d', 'bold', 'telegram')).toBe('a ‹b c› d')
  // The spaces chosen with the words stay outside.
  expect(after('a‹ b ›c', 'bold', 'whatsapp')).toBe('a *‹b›* c')
  expect(after('‹x›', 'underline', 'telegram')).toBe('<u>‹x›</u>')
  expect(after('‹x›', 'underline', 'whatsapp')).toBeUndefined()
  expect(after('‹  ›', 'bold', 'telegram')).toBeUndefined()
  // Bold is not two of Discord's italics.
  expect(after('**‹x›**', 'italic', 'discord')).toBe('***‹x›***')
})

test('whole lines are quoted', () => {
  expect(after('one\nt‹wo\nth›ree\nfour', 'quote', 'telegram')).toBe(
    'one\n‹> two\n> three›\nfour',
  )
  expect(after('> t‹w›o', 'quote', 'telegram')).toBe('‹two›')
})

test('addresses', () => {
  expect(addressOf(' example.com ')).toBe('https://example.com')
  expect(addressOf('tg://user?id=1')).toBe('tg://user?id=1')
  expect(addressOf('javascript:alert(1)')).toBeUndefined()
  expect(addressOf('javascript:x')).toBeUndefined()
  expect(addressOf('two words')).toBeUndefined()
  expect(addressOf('')).toBeUndefined()
})

test('a link is asked for its address, and the text stays when it is given up', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given(having('telegram'))
    const choose = () =>
      s
        .send(Message.UpdatedDraft({ value: 'see here now' }))
        .send(Message.MovedCaret({ start: 4, end: 8 }))
    choose()
    expect(formats(s.model, 'link')).toBe(true)
    s.send(Message.ClickedFormat({ kind: 'link' })).resolve(HtmlCommand.Focus, {
      found: true,
    })
    s.send(Message.UpdatedLinkAddress({ value: 'no way' })).send(
      Message.SubmittedLink(),
    )
    expect(Option.getOrThrow(s.model.linkField).wrong).toBe(true)
    s.send(Message.ClosedLinkField())
    expect(s.model.draft).toBe('see here now')
    expect(s.model.caret).toEqual(Option.some({ start: 4, end: 8 }))
    s.send(Message.ClickedFormat({ kind: 'link' })).resolve(HtmlCommand.Focus, {
      found: true,
    })
    s.send(Message.UpdatedLinkAddress({ value: 'example.com' })).send(
      Message.SubmittedLink(),
    )
    expect(s.model.draft).toBe('see [here](https://example.com) now')
  }).pipe(Effect.scoped, Effect.runSync)
})

test('a network without marks offers none', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given(having('linkedin'))
      .send(Message.UpdatedDraft({ value: 'words' }))
      .send(Message.MovedCaret({ start: 0, end: 5 }))
    expect(formats(s.model, 'bold')).toBe(false)
    s.send(Message.ClickedFormat({ kind: 'bold' }))
    expect(s.model.draft).toBe('words')
  }).pipe(Effect.scoped, Effect.runSync)
})
