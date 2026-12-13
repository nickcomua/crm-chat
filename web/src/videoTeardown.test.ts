import { expect, test, vi } from 'vitest'

import { watchRemovedVideos } from './videoTeardown'

const settled = () => new Promise(resolve => setTimeout(resolve, 0))

const video = (src: string) => {
  const element = document.createElement('video')
  element.setAttribute('src', src)
  const pause = vi.spyOn(element, 'pause').mockImplementation(() => {})
  const load = vi.spyOn(element, 'load').mockImplementation(() => {})
  return { element, pause, load }
}

test('a video leaving the page stops and lets go of its file', async () => {
  const root = document.createElement('div')
  document.body.append(root)
  const row = document.createElement('div')
  const gif = video('blob:gif')
  const loose = video('blob:loose')
  row.append(gif.element)
  root.append(row, loose.element)
  const observer = watchRemovedVideos(root)
  // Inside a row that goes, and on its own.
  row.remove()
  loose.element.remove()
  await settled()
  for (const gone of [gif, loose]) {
    expect(gone.pause).toHaveBeenCalledOnce()
    expect(gone.load).toHaveBeenCalledOnce()
    expect(gone.element.hasAttribute('src')).toBe(false)
  }
  observer.disconnect()
  root.remove()
})

test('a video only moved within the page plays on', async () => {
  const root = document.createElement('div')
  document.body.append(root)
  const first = document.createElement('div')
  const second = document.createElement('div')
  const moved = video('blob:moved')
  first.append(moved.element)
  root.append(first, second)
  const observer = watchRemovedVideos(root)
  second.append(moved.element)
  await settled()
  expect(moved.pause).not.toHaveBeenCalled()
  expect(moved.element.getAttribute('src')).toBe('blob:moved')
  observer.disconnect()
  root.remove()
})
