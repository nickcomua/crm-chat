import * as Effect from 'effect/Effect'
import * as Schema from 'effect/Schema'
import { Mount, UiSchema } from 'effect/ui'
import { BrowserHost, Html } from 'effect/ui/html'
import { describe, expect, it, vi } from 'vitest'

import {
  FAILED_AFTER_MS,
  HIDE_AFTER_MS,
  STUCK_AFTER_MS,
  type SeekStep,
  ViewerVideo,
  type ViewerVideoEvent,
  attachViewerVideo,
  bufferedUntil,
  clockLabel,
  finishSeek,
  fractionOf,
  nextRate,
  rateLabel,
  requestSeek,
  seekTrack,
  skipTo,
  timeAt,
} from './viewerVideo'

describe('the player maths', () => {
  it('shows times as m:ss, and h:mm:ss from an hour', () => {
    expect(clockLabel(0)).toBe('0:00')
    expect(clockLabel(7.9)).toBe('0:07')
    expect(clockLabel(83)).toBe('1:23')
    expect(clockLabel(599.99)).toBe('9:59')
    expect(clockLabel(3723)).toBe('1:02:03')
    // The time takes the length's form, so the two line up.
    expect(clockLabel(7, 3723)).toBe('0:00:07')
    expect(clockLabel(3599.5, 3599.5)).toBe('59:59')
    // An unknown length (NaN before the file's header is read) is 0:00.
    expect(clockLabel(Number.NaN)).toBe('0:00')
    expect(clockLabel(-3)).toBe('0:00')
    expect(clockLabel(Number.POSITIVE_INFINITY)).toBe('0:00')
  })

  it('turns a time into a share of the video and back', () => {
    expect(fractionOf(25, 100)).toBe(0.25)
    expect(timeAt(0.25, 100)).toBe(25)
    expect(timeAt(fractionOf(37.5, 150), 150)).toBe(37.5)
    // Kept within the video.
    expect(fractionOf(120, 100)).toBe(1)
    expect(fractionOf(-5, 100)).toBe(0)
    expect(timeAt(1.5, 100)).toBe(100)
    expect(timeAt(-1, 100)).toBe(0)
    // No length yet: the start.
    expect(fractionOf(10, Number.NaN)).toBe(0)
    expect(fractionOf(10, 0)).toBe(0)
    expect(timeAt(0.5, Number.NaN)).toBe(0)
    expect(timeAt(Number.NaN, 100)).toBe(0)
  })

  it('skips within the video', () => {
    expect(skipTo(10, 5, 100)).toBe(15)
    expect(skipTo(3, -5, 100)).toBe(0)
    expect(skipTo(98, 5, 100)).toBe(100)
    expect(skipTo(10, 5, Number.NaN)).toBe(15)
  })

  it('seeks at once when the video is not seeking, else keeps only the latest', () => {
    expect(requestSeek(false, 10)).toEqual({ apply: 10, pending: undefined })
    expect(requestSeek(true, 20)).toEqual({ apply: undefined, pending: 20 })
    expect(finishSeek(20)).toEqual({ apply: 20, pending: undefined })
    expect(finishSeek(undefined)).toEqual({
      apply: undefined,
      pending: undefined,
    })
  })

  it('a fast drag seeks to its first and last places, not every one between', () => {
    // A video whose seeks end only when told, fed a drag of four moves.
    let seeking = false
    let pending: number | undefined
    const made: Array<number> = []
    const take = (step: SeekStep) => {
      pending = step.pending
      if (step.apply !== undefined) {
        made.push(step.apply)
        seeking = true
      }
    }
    const seeked = () => {
      seeking = false
      take(finishSeek(pending))
    }
    for (const target of [10, 20, 30, 40]) {
      take(requestSeek(seeking, target))
    }
    expect(made).toEqual([10])
    seeked()
    expect(made).toEqual([10, 40])
    take(requestSeek(seeking, 50))
    seeked()
    expect(made).toEqual([10, 40, 50])
    seeked()
    expect(made).toEqual([10, 40, 50])
    expect(seeking).toBe(false)
  })

  it('steps the speed 1×, 1.5×, 2×, then 1× again', () => {
    expect(nextRate(1)).toBe(1.5)
    expect(nextRate(1.5)).toBe(2)
    expect(nextRate(2)).toBe(1)
    expect(nextRate(1.25)).toBe(1.5)
    expect(nextRate(3)).toBe(1)
    expect(rateLabel(1.5)).toBe('1.5×')
  })

  it('reads how far the video is loaded, and draws it on the track', () => {
    const ranges = (...spans: Array<readonly [number, number]>) => ({
      length: spans.length,
      start: (index: number) => spans[index]?.[0] ?? 0,
      end: (index: number) => spans[index]?.[1] ?? 0,
    })
    expect(bufferedUntil(ranges([0, 30], [50, 80]), 10)).toBe(30)
    expect(bufferedUntil(ranges([0, 30], [50, 80]), 60)).toBe(80)
    expect(bufferedUntil(ranges([0, 30]), 40)).toBe(40)
    expect(bufferedUntil(ranges(), 5)).toBe(5)
    expect(seekTrack(0.25, 0.5)).toBe(
      'linear-gradient(to right, #fff 25.00%, rgba(255,255,255,0.5) 25.00%, rgba(255,255,255,0.5) 50.00%, rgba(255,255,255,0.22) 50.00%)',
    )
    // Loaded never shows behind where it plays.
    expect(seekTrack(0.5, 0.1)).toContain(
      '50.00%, rgba(255,255,255,0.22) 50.00%',
    )
  })
})

/**
 * happy-dom's `<video>` plays nothing: it has no length, never seeks, and
 * keeps any `currentTime`. The stub gives it a 100 s length, and makes each
 * `currentTime` a seek that lasts until `seeked()`.
 */
const stubVideo = (video: HTMLVideoElement) => {
  let seeking = false
  let time = 0
  const seeks: Array<number> = []
  Object.defineProperty(video, 'duration', { get: () => 100 })
  Object.defineProperty(video, 'seeking', { get: () => seeking })
  Object.defineProperty(video, 'currentTime', {
    get: () => time,
    set: (to: number) => {
      time = to
      seeks.push(to)
      seeking = true
    },
  })
  return {
    seeks,
    seeked: () => {
      seeking = false
      video.dispatchEvent(new Event('seeked'))
    },
  }
}

const setUp = () => {
  const host = document.createElement('div')
  document.body.append(host)
  const events: Array<ViewerVideoEvent> = []
  const player = attachViewerVideo(host, { src: 'blob:clip' }, event =>
    events.push(event),
  )
  const video = host.querySelector('video')!
  const seek = host.querySelector<HTMLInputElement>('input[aria-label="Seek"]')!
  const button = (name: string) =>
    host.querySelector<HTMLButtonElement>(`button[aria-label="${name}"]`)
  return {
    host,
    events,
    player,
    video,
    seek,
    button,
    ...stubVideo(video),
  }
}

const drag = (seek: HTMLInputElement, step: number) => {
  seek.value = String(step)
  seek.dispatchEvent(new Event('input', { bubbles: true }))
}

const key = (target: Element, name: string) => {
  const event = new KeyboardEvent('keydown', {
    key: name,
    bubbles: true,
    cancelable: true,
  })
  target.dispatchEvent(event)
  return event
}

describe('the viewer video player', () => {
  it('is built anew in WebKitGTK when its file does not open or changes meanwhile', () => {
    vi.useFakeTimers()
    const load = vi
      .spyOn(HTMLMediaElement.prototype, 'load')
      .mockImplementation(() => {})
    const opening = vi
      .spyOn(HTMLMediaElement.prototype, 'networkState', 'get')
      .mockReturnValue(2)
    const host = document.createElement('div')
    document.body.append(host)
    const player = attachViewerVideo(
      host,
      { src: 'blob:clip' },
      () => undefined,
      true,
    )
    const first = host.querySelector('video')
    vi.advanceTimersByTime(10_000)
    const second = host.querySelector('video')
    expect(second).not.toBe(first)
    player.update({ src: 'blob:other' })
    const third = host.querySelector('video')
    expect(third).not.toBe(second)
    expect(third?.getAttribute('src')).toBe('blob:other')
    expect(host.querySelectorAll('video')).toHaveLength(1)
    player.dispose()
    // None of them was closed while it opened.
    expect(load).not.toHaveBeenCalled()
    host.remove()
    opening.mockRestore()
    load.mockRestore()
    vi.useRealTimers()
  })

  it('starts where another size of the video was, once it knows its length', () => {
    const { player, seeks, video, seeked } = setUp()
    player.update({ src: 'blob:small', from: 42 })
    expect(seeks).toEqual([])
    video.dispatchEvent(new Event('loadedmetadata'))
    expect(seeks).toEqual([42])
    seeked()
    // Only once: the metadata of the same file again moves nothing.
    video.dispatchEvent(new Event('loadedmetadata'))
    expect(seeks).toEqual([42])
    player.dispose()
  })

  it('builds a video and Telegram-style controls, and takes them away', () => {
    const { host, video, seek, button, player, events } = setUp()
    expect(video.hasAttribute('playsinline')).toBe(true)
    expect(video.hasAttribute('autoplay')).toBe(true)
    expect(video.hasAttribute('controls')).toBe(false)
    expect(video.getAttribute('src')).toBe('blob:clip')
    expect(seek.type).toBe('range')
    // It started playing, and said so once.
    expect(video.paused).toBe(false)
    expect(events).toEqual([{ kind: 'playing' }])
    expect(button('Pause')).not.toBeNull()
    expect(button('Mute')).not.toBeNull()
    expect(button('Playback speed 1×')).not.toBeNull()
    player.dispose()
    expect(host.childElementCount).toBe(0)
    expect(video.paused).toBe(true)
    expect(events).toEqual([{ kind: 'playing' }])
    host.remove()
  })

  it('drags: the picture follows the handle, one seek at a time, latest wins', () => {
    const { seek, video, seeks, seeked, events, button, host, player } = setUp()
    seek.dispatchEvent(
      new PointerEvent('pointerdown', { bubbles: true, pointerType: 'touch' }),
    )
    // Paused under the finger, but still shown as playing.
    expect(video.paused).toBe(true)
    expect(button('Pause')).not.toBeNull()
    drag(seek, 250)
    expect(seeks).toEqual([25])
    // Seeking: the next places wait, and only the last is kept.
    drag(seek, 500)
    drag(seek, 750)
    expect(seeks).toEqual([25])
    expect(host.textContent).toContain('1:15 / 1:40')
    seeked()
    expect(seeks).toEqual([25, 75])
    seeked()
    expect(seeks).toEqual([25, 75])
    // The handle stays under the finger while the video catches up.
    expect(seek.value).toBe('750')
    // Let go: it plays on from there, and the page hears nothing new.
    seek.dispatchEvent(new Event('change', { bubbles: true }))
    expect(video.paused).toBe(false)
    expect(seeks).toEqual([25, 75])
    expect(events).toEqual([{ kind: 'playing' }])
    player.dispose()
    host.remove()
  })

  it('a drag let go mid-seek plays on once that seek is done', () => {
    const { seek, video, seeks, seeked, events, host, player } = setUp()
    seek.dispatchEvent(new PointerEvent('pointerdown', { bubbles: true }))
    drag(seek, 100)
    drag(seek, 900)
    window.dispatchEvent(new PointerEvent('pointerup'))
    expect(video.paused).toBe(true)
    seeked()
    expect(seeks).toEqual([10, 90])
    expect(video.paused).toBe(true)
    seeked()
    expect(video.paused).toBe(false)
    expect(events).toEqual([{ kind: 'playing' }])
    player.dispose()
    host.remove()
  })

  it('a paused video stays paused after a drag', () => {
    const { seek, video, seeks, seeked, button, host, player } = setUp()
    button('Pause')!.click()
    expect(video.paused).toBe(true)
    seek.dispatchEvent(new PointerEvent('pointerdown', { bubbles: true }))
    drag(seek, 400)
    seeked()
    seek.dispatchEvent(new Event('change', { bubbles: true }))
    expect(seeks).toEqual([40])
    expect(video.paused).toBe(true)
    expect(button('Play')).not.toBeNull()
    player.dispose()
    host.remove()
  })

  it('says a video that fails does not play, and offers to save it', () => {
    vi.useFakeTimers()
    const { video, events, host, player } = setUp()
    const fails = (error: unknown) =>
      Object.defineProperty(video, 'error', {
        configurable: true,
        value: error,
      })
    // One that the page opens again at once (`watchOpenings`) has not failed.
    fails({ code: 4 })
    video.dispatchEvent(new Event('error'))
    fails(null)
    vi.advanceTimersByTime(FAILED_AFTER_MS)
    expect(host.querySelector('[role=alert]')).toBeNull()
    fails({ code: 4 })
    video.dispatchEvent(new Event('error'))
    vi.advanceTimersByTime(FAILED_AFTER_MS)
    const note = host.querySelector('[role=alert]')
    expect(note?.textContent).toContain("This video doesn't play here.")
    note?.querySelector('button')?.click()
    expect(events.at(-1)).toEqual({ kind: 'save' })
    // The next video starts afresh.
    fails(null)
    player.update({ src: 'blob:next' })
    expect(host.querySelector('[role=alert]')).toBeNull()
    player.dispose()
    host.remove()
    vi.useRealTimers()
  })

  it('says so when a video never starts moving, until it does', () => {
    vi.useFakeTimers()
    const { video, host, player } = setUp()
    const note = () => host.querySelector('[role=alert]')
    vi.advanceTimersByTime(STUCK_AFTER_MS - 1000)
    expect(note()).toBeNull()
    vi.advanceTimersByTime(2000)
    expect(note()).not.toBeNull()
    video.currentTime = 1
    vi.advanceTimersByTime(1000)
    expect(note()).toBeNull()
    // A paused one is not stuck.
    video.pause()
    vi.advanceTimersByTime(STUCK_AFTER_MS * 2)
    expect(note()).toBeNull()
    player.dispose()
    host.remove()
    vi.useRealTimers()
  })

  it('has no controls and takes no keys while it says it does not play, and has them again after', () => {
    vi.useFakeTimers()
    const { video, seeks, host, player } = setUp()
    const root = host.firstElementChild!
    const controls = () =>
      host.querySelector('[aria-label="Video controls"]') !== null
    const viewer: Array<string> = []
    const listen = (event: KeyboardEvent) => viewer.push(event.key)
    document.addEventListener('keydown', listen)
    expect(controls()).toBe(true)
    vi.advanceTimersByTime(STUCK_AFTER_MS + 1000)
    expect(host.querySelector('[role=alert]')).not.toBeNull()
    expect(controls()).toBe(false)
    expect(host.querySelectorAll('button')).toHaveLength(1)
    // The arrows step through the viewer's media.
    expect(key(root, 'ArrowRight').defaultPrevented).toBe(false)
    key(root, ' ')
    video.click()
    expect(viewer).toEqual(['ArrowRight', ' '])
    expect(seeks).toEqual([])
    expect(video.paused).toBe(false)
    // The pointer is not hidden from the note's button.
    vi.advanceTimersByTime(HIDE_AFTER_MS * 2)
    expect(root.classList.contains('cursor-none')).toBe(false)
    // Another video, and this one again once it moves.
    player.update({ src: 'blob:next' })
    expect(controls()).toBe(true)
    vi.advanceTimersByTime(STUCK_AFTER_MS + 1000)
    expect(controls()).toBe(false)
    video.currentTime = 1
    vi.advanceTimersByTime(1000)
    expect(controls()).toBe(true)
    key(root, ' ')
    expect(video.paused).toBe(true)
    document.removeEventListener('keydown', listen)
    player.dispose()
    host.remove()
    vi.useRealTimers()
  })

  it('a tap on the video plays and pauses, and the viewer behind never sees it', () => {
    const { video, events, host, player } = setUp()
    const behind: Array<string> = []
    const listen = (event: Event) => behind.push(event.type)
    document.body.addEventListener('click', listen)
    video.click()
    expect(video.paused).toBe(true)
    video.click()
    expect(video.paused).toBe(false)
    expect(events).toEqual([{ kind: 'playing' }, { kind: 'playing' }])
    expect(behind).toEqual([])
    document.body.removeEventListener('click', listen)
    player.dispose()
    host.remove()
  })

  it('keeps pointer events on the controls from the viewer behind', () => {
    const { seek, host, player } = setUp()
    const behind: Array<string> = []
    const listen = (event: Event) => behind.push(event.type)
    for (const type of ['pointerdown', 'pointermove', 'pointerup']) {
      document.body.addEventListener(type, listen)
    }
    for (const type of ['pointerdown', 'pointermove', 'pointerup']) {
      seek.dispatchEvent(new PointerEvent(type, { bubbles: true }))
    }
    expect(behind).toEqual([])
    for (const type of ['pointerdown', 'pointermove', 'pointerup']) {
      document.body.removeEventListener(type, listen)
    }
    player.dispose()
    host.remove()
  })

  it('takes Space and the arrows while it has focus, and keeps them from the viewer', () => {
    const { seek, video, seeks, seeked, host, player } = setUp()
    const viewer: Array<string> = []
    const listen = (event: KeyboardEvent) => viewer.push(event.key)
    document.addEventListener('keydown', listen)
    expect(key(seek, 'ArrowRight').defaultPrevented).toBe(true)
    expect(seeks).toEqual([5])
    seeked()
    key(seek, 'ArrowLeft')
    expect(seeks).toEqual([5, 0])
    const root = host.firstElementChild!
    key(root, ' ')
    expect(video.paused).toBe(true)
    key(root, ' ')
    expect(video.paused).toBe(false)
    expect(viewer).toEqual([])
    // Escape is the viewer's; keys outside the player are too.
    key(root, 'Escape')
    key(document.body, 'ArrowRight')
    expect(viewer).toEqual(['Escape', 'ArrowRight'])
    expect(seeks).toEqual([5, 0])
    document.removeEventListener('keydown', listen)
    player.dispose()
    host.remove()
  })

  it('tells the page it ended once, and played again', () => {
    const { video, events, host, player } = setUp()
    video.pause()
    video.dispatchEvent(new Event('ended'))
    video.dispatchEvent(new Event('ended'))
    expect(events).toEqual([{ kind: 'playing' }, { kind: 'ended' }])
    video.click()
    expect(events).toEqual([
      { kind: 'playing' },
      { kind: 'ended' },
      { kind: 'playing' },
    ])
    player.dispose()
    host.remove()
  })

  it('steps the speed, mutes, and takes a new speed or file from the page', () => {
    const { video, button, host, player } = setUp()
    button('Playback speed 1×')!.click()
    expect(video.playbackRate).toBe(1.5)
    button('Playback speed 1.5×')!.click()
    expect(video.playbackRate).toBe(2)
    button('Mute')!.click()
    expect(video.muted).toBe(true)
    expect(button('Unmute')).not.toBeNull()
    player.update({ src: 'blob:clip', rate: 1.5 })
    expect(video.playbackRate).toBe(1.5)
    expect(video.defaultPlaybackRate).toBe(1.5)
    player.update({ src: 'blob:other', rate: 1.5 })
    expect(video.getAttribute('src')).toBe('blob:other')
    player.dispose()
    host.remove()
  })
})

// The mount on a page, as the media viewer holds it.
const VideoTestMessage = UiSchema.TaggedEnum({
  StartedVideo: {},
  EndedVideo: {},
})

const VideoTest = Html.component({
  name: 'VideoTest',
  props: Schema.Struct({ src: Schema.String }),
  model: Schema.Struct({ heard: Schema.Array(Schema.String) }),
  message: VideoTestMessage,
}).make({
  init: () => ({ heard: [] }),
  update: {
    StartedVideo: $ => $.evolve({ heard: heard => [...heard, 'playing'] }),
    EndedVideo: $ => $.evolve({ heard: heard => [...heard, 'ended'] }),
  },
  view: h =>
    h.div
      .class('stage')
      .children(
        h.div
          .class('video-host')
          .onMount(
            ViewerVideo({ src: h.props.src }).pipe(
              Mount.map((event: ViewerVideoEvent) =>
                event.kind === 'playing'
                  ? VideoTestMessage.StartedVideo()
                  : VideoTestMessage.EndedVideo(),
              ),
            ),
          ),
      ),
})

const settle = Effect.promise(
  () => new Promise<void>(resolve => setTimeout(resolve, 10)),
)

describe('the ViewerVideo mount', () => {
  it('is named by its args', () => {
    expect(ViewerVideo({ src: 'blob:a', rate: 1.5 }).args).toEqual({
      src: 'blob:a',
      rate: 1.5,
    })
  })

  it('plays in its element, reports to the page, and goes with it', async () => {
    const container = document.createElement('div')
    document.body.append(container)
    const left = await Effect.gen(function* () {
      const root = yield* BrowserHost.mountEffect(
        VideoTest,
        { src: 'blob:clip' },
        container,
        { head: false },
      )
      yield* settle
      const video =
        container.querySelector<HTMLVideoElement>('.video-host video')
      expect(video).not.toBeNull()
      expect(video?.getAttribute('src')).toBe('blob:clip')
      video?.dispatchEvent(new Event('ended'))
      yield* settle
      expect(root.model()?.heard).toEqual(['playing', 'ended'])
      root.setProps({ src: 'blob:next' })
      yield* settle
      expect(video?.getAttribute('src')).toBe('blob:next')
      return video
    }).pipe(Effect.scoped, Effect.runPromise)
    expect(left?.isConnected).toBe(false)
    expect(left?.paused).toBe(true)
    container.remove()
  })
})
