import { expect, test } from 'vitest'

import { fieldCaret, fieldText, sharedText, tidyField } from './emojiField'

const field = (...children: Array<Node>) => {
  const node = document.createElement('div')
  node.setAttribute('contenteditable', 'plaintext-only')
  node.append(...children)
  document.body.append(node)
  return node
}

const image = (emoji: string) => {
  const node = document.createElement('img')
  node.alt = emoji
  return node
}

test("a field's text has its emoji images as emoji and breaks as lines", () => {
  const node = field(
    document.createTextNode('a'),
    image('😀'),
    document.createTextNode('b'),
    document.createElement('br'),
    document.createTextNode('c'),
    // The browser's last <br> only holds an empty line open.
    document.createElement('br'),
  )
  expect(fieldText(node)).toBe('a😀b\nc')
})

test('emoji typed into the field become images, the caret where it was', () => {
  const typed = document.createTextNode('hi 👍 there')
  const node = field(typed)
  // The caret right after the emoji.
  const caret = document.createRange()
  caret.setStart(typed, 5)
  caret.collapse(true)
  document.getSelection()?.removeAllRanges()
  document.getSelection()?.addRange(caret)

  expect(tidyField(node)).toBe('hi 👍 there')
  const images = node.querySelectorAll('img')
  expect(images).toHaveLength(1)
  expect(images[0]?.alt).toBe('👍')
  expect(images[0]?.getAttribute('src')).toBe('/emoji/1f44d.webp')
  expect(fieldCaret(node)).toBe(5)
})

test('an emptied field is empty, so its placeholder shows', () => {
  const node = field(document.createElement('br'))
  expect(tidyField(node)).toBe('')
  expect(node.childNodes).toHaveLength(0)
})

test('a letter typed stays while the page has not heard of it', () => {
  const node = field()
  const shared = sharedText(node, { text: '' })
  node.textContent = 's'
  const { nonce } = shared.input('s')
  // A busy page draws what it had before.
  shared.show({ text: '' })
  expect(fieldText(node)).toBe('s')
  node.textContent = 'st'
  const { nonce: next } = shared.input('st')
  shared.show({ text: 's', heard: nonce })
  expect(fieldText(node)).toBe('st')
  shared.show({ text: 'st', heard: next })
  expect(fieldText(node)).toBe('st')
  // Once it heard, what it changes shows, also back to an older text.
  shared.show({ text: '', heard: next })
  expect(fieldText(node)).toBe('')
})

test('an unfinished word stays when the page draws the text it had', () => {
  const node = field()
  const shared = sharedText(node, { text: 'a ' })
  // An input method composes: not reported yet.
  node.textContent = 'a wor'
  shared.show({ text: 'a ' })
  expect(fieldText(node)).toBe('a wor')
})

test('a send empties the field, though the page heard nothing of it', () => {
  const node = field()
  const shared = sharedText(node, { text: '' })
  node.textContent = 'hello'
  shared.input('hello')
  shared.show({ text: '', taken: 1 })
  expect(fieldText(node)).toBe('')
})

test('a field put back goes on with the numbers of the one before', () => {
  const node = field()
  const shared = sharedText(node, { text: '', heard: 7 })
  node.textContent = 's'
  expect(shared.input('s').nonce).toBe(8)
  shared.show({ text: '', heard: 7 })
  expect(fieldText(node)).toBe('s')
})
