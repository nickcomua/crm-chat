/**
 * What the viewer's video asks of the window around the page: the whole
 * screen, a small window of its own over other programs, and how loud it
 * is. Each is offered only where the browser or the app has it.
 */
import { isSilent } from './webKitGtk'

const VOLUME_KEY = 'crm-chat.video-volume'

/** The volume the person set last, 0 to 1; full when none was. */
export const storedVolume = (): number => {
  try {
    const kept = Number(localStorage.getItem(VOLUME_KEY) ?? '1')
    return kept > 0 && kept <= 1 ? kept : 1
  } catch {
    return 1
  }
}

/** Keeps it for the next video; silence is not kept. */
export const storeVolume = (volume: number): void => {
  try {
    if (volume > 0) {
      localStorage.setItem(VOLUME_KEY, String(volume))
    }
  } catch {
    // It still holds for this video.
  }
}

/** Sets a video's volume; 0 is silence, anything else ends it. */
export const setVolume = (
  video: Pick<HTMLMediaElement, 'muted' | 'volume'>,
  volume: number,
): void => {
  if (volume > 0) {
    video.muted = false
  }
  video.volume = Math.min(1, Math.max(0, volume))
}

/** What its volume bar shows. */
export const shownVolume = (
  video: Pick<HTMLMediaElement, 'muted' | 'volume'>,
): number => (isSilent(video) ? 0 : video.volume)

/** The Android app, which hides the phone's own bars. */
const phone = (): ((full: boolean) => void) | undefined => {
  const bridge: unknown = Reflect.get(globalThis, 'CrmAndroid')
  const call: unknown =
    typeof bridge === 'object' && bridge !== null
      ? Reflect.get(bridge, 'fullScreen')
      : undefined
  return typeof call === 'function'
    ? full => {
        Reflect.apply(call, bridge, [full])
      }
    : undefined
}

/** The whole screen for `root`; none where there is no such thing. */
export const fullScreenOf = (
  root: HTMLElement,
  changed: (full: boolean) => void,
):
  | {
      readonly isFull: () => boolean
      readonly toggle: () => void
      readonly dispose: () => void
    }
  | undefined => {
  const doc = root.ownerDocument
  const bars = phone()
  if (bars !== undefined) {
    // The player fills the page already: only the phone's bars go.
    let full = false
    const set = (next: boolean) => {
      if (full !== next) {
        full = next
        bars(next)
        changed(next)
      }
    }
    return {
      isFull: () => full,
      toggle: () => set(!full),
      dispose: () => set(false),
    }
  }
  if (typeof root.requestFullscreen !== 'function') {
    return undefined
  }
  const isFull = () => doc.fullscreenElement === root
  const onChange = () => changed(isFull())
  const leave = () => {
    doc.exitFullscreen().catch(() => undefined)
  }
  doc.addEventListener('fullscreenchange', onChange)
  return {
    isFull,
    toggle: () => {
      if (isFull()) {
        leave()
      } else {
        root.requestFullscreen().catch(() => undefined)
      }
    },
    dispose: () => {
      doc.removeEventListener('fullscreenchange', onChange)
      if (isFull()) {
        leave()
      }
    },
  }
}

/** A small window for the video; none where there is no such thing. */
export const smallWindowOf = (
  video: HTMLVideoElement,
):
  | { readonly toggle: () => void; readonly dispose: () => void }
  | undefined => {
  const doc = video.ownerDocument
  if (
    doc.pictureInPictureEnabled !== true ||
    typeof video.requestPictureInPicture !== 'function'
  ) {
    return undefined
  }
  const leave = () => {
    if (doc.pictureInPictureElement === video) {
      doc.exitPictureInPicture().catch(() => undefined)
    }
  }
  return {
    toggle: () => {
      if (doc.pictureInPictureElement === video) {
        leave()
      } else {
        // Refused before it has a picture: the button can be pressed again.
        video.requestPictureInPicture().catch(() => undefined)
      }
    },
    dispose: leave,
  }
}
