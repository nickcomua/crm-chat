import { afterEach, expect, test, vi } from 'vitest'

import { forgetChosenFiles } from './fileInput'

afterEach(() => vi.useRealTimers())

test('a file input forgets its files once the page has read them', () => {
  vi.useFakeTimers()
  forgetChosenFiles(document)
  const input = document.createElement('input')
  input.type = 'file'
  document.body.append(input)
  const cleared = vi.spyOn(input, 'value', 'set')
  input.dispatchEvent(new Event('change', { bubbles: true }))
  expect(cleared).not.toHaveBeenCalled()
  vi.runAllTimers()
  expect(cleared).toHaveBeenCalledExactlyOnceWith('')
  input.remove()
})

// Put back on every redraw, it can empty the input before its `change`.
test("no file input's value is the page's to hold", () => {
  const sources = import.meta.glob<string>(['./*.ts', '!./*.test.ts'], {
    query: '?raw',
    import: 'default',
    eager: true,
  })
  const inputs = Object.entries(sources).flatMap(([file, source]) =>
    source
      .split('h.input')
      .slice(1)
      .map(rest => rest.slice(0, rest.indexOf(".on('change'")))
      .filter(input => /type: 'file'/.test(input))
      .map(input => ({ file, held: input.includes('.value(') })),
  )
  expect(inputs.length).toBeGreaterThanOrEqual(5)
  expect(inputs.filter(({ held }) => held)).toEqual([])
})
