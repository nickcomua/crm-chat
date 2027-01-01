import { readFileSync, readdirSync } from 'node:fs'
import { join } from 'node:path'
import { describe, expect, it } from 'vitest'

import { sideScrollOnWheel } from './sideScroll'

const row = (scrollWidth: number, clientWidth: number): HTMLElement => {
  const element = document.createElement('div')
  element.className = 'tg-side-scroll'
  Object.defineProperty(element, 'scrollWidth', { value: scrollWidth })
  Object.defineProperty(element, 'clientWidth', { value: clientWidth })
  const tab = document.createElement('button')
  element.append(tab)
  document.body.append(element)
  return element
}

const wheel = (target: Element, init: WheelEventInit): WheelEvent => {
  const event = new WheelEvent('wheel', {
    cancelable: true,
    bubbles: true,
    ...init,
  })
  Object.defineProperty(event, 'target', { value: target })
  sideScrollOnWheel(event)
  return event
}

describe('a sideways row under the mouse wheel', () => {
  it('scrolls sideways for an upright wheel', () => {
    const tabs = row(500, 300)
    const event = wheel(tabs.firstElementChild!, { deltaY: 120 })
    expect(tabs.scrollLeft).toBe(120)
    expect(event.defaultPrevented).toBe(true)
  })

  it('stops at its end and lets the page scroll', () => {
    const tabs = row(500, 300)
    tabs.scrollLeft = 200
    const event = wheel(tabs, { deltaY: 120 })
    expect(tabs.scrollLeft).toBe(200)
    expect(event.defaultPrevented).toBe(false)
  })

  it('leaves rows that fit, sideways wheels and other elements alone', () => {
    const fits = row(300, 300)
    expect(wheel(fits, { deltaY: 120 }).defaultPrevented).toBe(false)
    const tabs = row(500, 300)
    expect(wheel(tabs, { deltaX: 40, deltaY: 10 }).defaultPrevented).toBe(false)
    expect(tabs.scrollLeft).toBe(0)
    const other = document.createElement('div')
    document.body.append(other)
    expect(wheel(other, { deltaY: 120 }).defaultPrevented).toBe(false)
  })
})

// Every row of buttons that scrolls sideways: without it the desktop app's
// hidden scrollbar takes the clicks (the tabs of Settings did).
it('is what every row of the page that scrolls sideways has', () => {
  const folder = import.meta.dirname
  const rows = readdirSync(folder)
    .filter(name => name.endsWith('.ts') && !name.endsWith('.test.ts'))
    .map(name => [name, readFileSync(join(folder, name), 'utf8')] as const)
    .flatMap(([file, source]) =>
      [
        ...source.matchAll(
          /(['`])[^'`\n]*\bflex\b[^'`\n]*overflow-x-auto[^'`\n]*\1/gu,
        ),
      ].map(([row]) => ({ file, row })),
    )
  expect(rows.length).toBeGreaterThan(10)
  expect(rows.filter(({ row }) => !row.includes('SIDE_SCROLL'))).toEqual([])
})
