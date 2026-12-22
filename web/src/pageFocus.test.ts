import { afterEach, beforeEach, expect, test, vi } from 'vitest'

import { watchFocus } from './pageFocus'

let observer: MutationObserver

const mouse = (fine: boolean) =>
  vi.spyOn(window, 'matchMedia').mockImplementation(query =>
    Object.assign(new EventTarget(), {
      matches: !fine,
      media: query,
      onchange: null,
      addListener: () => undefined,
      removeListener: () => undefined,
    }),
  )

/** The observer has seen what changed. */
const settled = () => new Promise(resolve => setTimeout(resolve, 0))

const add = (html: string): HTMLElement => {
  const holder = document.createElement('div')
  holder.innerHTML = html
  const node = holder.firstElementChild
  if (!(node instanceof HTMLElement)) {
    throw new Error('no element')
  }
  document.body.append(node)
  return node
}

const press = (key: string, more: KeyboardEventInit = {}) => {
  const event = new KeyboardEvent('keydown', {
    key,
    bubbles: true,
    cancelable: true,
    ...more,
  })
  const target = document.activeElement ?? document.body
  target.dispatchEvent(event)
  return event
}

const composer = () =>
  add(
    '<div class="tg-composer-field" contenteditable="plaintext-only" tabindex="0">half</div>',
  )

test('up and down go through an open menu, which gives the focus back', async () => {
  const opener = add('<button>Chat menu</button>')
  opener.focus()
  const menu = add(
    '<div role="menu"><button>Mute</button><button>Leave</button></div>',
  )
  const [mute, leave] = [...menu.querySelectorAll('button')]
  await settled()
  const at = (key: string) => {
    press(key)
    return document.activeElement
  }
  expect(at('ArrowDown')).toBe(mute)
  expect(at('ArrowDown')).toBe(leave)
  expect(at('ArrowDown')).toBe(mute)
  expect(at('ArrowUp')).toBe(leave)
  menu.remove()
  await settled()
  expect(document.activeElement).toBe(opener)
})

test("a login's field takes the focus, and takes it back once refused", async () => {
  const field = add('<input data-first-field aria-label="Login code">')
  await settled()
  expect(document.activeElement).toBe(field)
  field.setAttribute('disabled', '')
  field.blur()
  field.removeAttribute('disabled')
  add('<p role="alert">The code is wrong.</p>')
  await settled()
  expect(document.activeElement).toBe(field)
})

const dialog = (inside: string) =>
  add(`<div role="dialog" aria-modal="true">${inside}</div>`)

beforeEach(() => {
  mouse(true)
  // Nothing is laid out here: everything counts as shown.
  vi.spyOn(HTMLElement.prototype, 'getClientRects').mockReturnValue(
    Object.assign([new DOMRect(0, 0, 1, 1)], { item: () => null }),
  )
  observer = watchFocus(document)
})

afterEach(() => {
  observer.disconnect()
  document.body.replaceChildren()
  vi.restoreAllMocks()
})

test('typing with no field focused writes in the message field', () => {
  const field = composer()
  press('h')
  expect(document.activeElement).toBe(field)
})

test('a shortcut, Space on a button and another field keep their keys', () => {
  const field = composer()
  press('k', { ctrlKey: true })
  expect(document.activeElement).not.toBe(field)
  const button = add('<button>Search</button>')
  button.focus()
  press(' ')
  expect(document.activeElement).toBe(button)
  const other = add('<input type="search">')
  other.focus()
  press('h')
  expect(document.activeElement).toBe(other)
})

test("the chat's search comes before the message field", () => {
  composer()
  const search = add('<div class="tg-chat-search"><input type="search"></div>')
  // The document's order decides: the search is above the thread.
  document.body.prepend(search)
  press('h')
  expect(document.activeElement).toBe(search.querySelector('input'))
})

test('a dialog takes the focus, keeps Tab inside and gives the focus back', async () => {
  const opener = add('<button>Delete</button>')
  opener.focus()
  const open = dialog('<button>Cancel</button><button>Delete</button>')
  await settled()
  expect(document.activeElement).toBe(open)
  const [first, last] = open.querySelectorAll('button')
  press('Tab')
  expect(document.activeElement).toBe(first)
  press('Tab', { shiftKey: true })
  expect(document.activeElement).toBe(last)
  press('Tab')
  expect(document.activeElement).toBe(first)
  open.remove()
  await settled()
  expect(document.activeElement).toBe(opener)
})

test('typing goes nowhere behind a dialog', async () => {
  const field = composer()
  dialog('<button>Cancel</button>')
  await settled()
  press('h')
  expect(document.activeElement).not.toBe(field)
})

test("a dialog's field takes the focus, but not on a touch screen", async () => {
  const open = dialog('<button>Close</button><input type="search">')
  await settled()
  expect(document.activeElement).toBe(open.querySelector('input'))
  open.remove()
  mouse(false)
  const again = dialog('<button>Close</button><input type="search">')
  await settled()
  expect(document.activeElement).toBe(again)
})

test('Up and Down go from chat to chat', () => {
  const list = add(
    '<ul><li class="chat-row" tabindex="0">A</li><li class="chat-row" tabindex="0">B</li></ul>',
  )
  const [one, two] = list.querySelectorAll<HTMLElement>('li')
  one?.focus()
  press('ArrowDown')
  expect(document.activeElement).toBe(two)
  press('ArrowDown')
  expect(document.activeElement).toBe(two)
  press('ArrowUp')
  expect(document.activeElement).toBe(one)
})
