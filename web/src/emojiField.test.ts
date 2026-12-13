import { expect, test } from 'vitest'

import { fieldCaret, fieldText, tidyField } from './emojiField'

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
