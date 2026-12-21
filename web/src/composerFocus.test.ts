import { afterEach, beforeEach, expect, test, vi } from 'vitest'

import { focusComposer, takesFocus } from './composerFocus'

const show = vi.fn()

/** The page's screen: a finger or a mouse, wide or narrow. */
const screen = (coarse: boolean, wide: boolean) =>
  vi
    .spyOn(window, 'matchMedia')
    .mockImplementation(query =>
      Object.assign(new EventTarget(), {
        matches: query.includes('coarse') ? coarse : wide,
        media: query,
        onchange: null,
        addListener: () => undefined,
        removeListener: () => undefined,
      }),
    )

const field = () => {
  const node = document.createElement('div')
  node.tabIndex = 0
  document.body.append(node)
  return node
}

beforeEach(() => {
  Reflect.set(globalThis, 'CrmAndroid', { showKeyboard: show })
})
afterEach(() => {
  Reflect.deleteProperty(globalThis, 'CrmAndroid')
  show.mockReset()
  vi.restoreAllMocks()
  document.body.replaceChildren()
})

test('a wide touch screen keeps its keyboard closed', () => {
  expect(takesFocus({ coarse: true, wide: false })).toBe(true)
  expect(takesFocus({ coarse: false, wide: true })).toBe(true)
  expect(takesFocus({ coarse: false, wide: false })).toBe(true)
  expect(takesFocus({ coarse: true, wide: true })).toBe(false)
})

test('on a phone the field is focused without scrolling, and the app opens the keyboard', () => {
  screen(true, false)
  const node = field()
  const focus = vi.spyOn(node, 'focus')
  expect(focusComposer(node)).toBe(true)
  expect(document.activeElement).toBe(node)
  expect(focus).toHaveBeenCalledWith({ preventScroll: true })
  expect(show).toHaveBeenCalledTimes(1)
})

test('on a wide touch screen neither happens', () => {
  screen(true, true)
  const node = field()
  expect(focusComposer(node)).toBe(false)
  expect(document.activeElement).not.toBe(node)
  expect(show).not.toHaveBeenCalled()
})

test('outside the Android app the field is focused alone', () => {
  Reflect.deleteProperty(globalThis, 'CrmAndroid')
  screen(false, true)
  const node = field()
  expect(focusComposer(node)).toBe(true)
  expect(document.activeElement).toBe(node)
})
