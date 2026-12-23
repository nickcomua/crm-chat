/*
 * What the Linux app's web view (WebKitGTK) does differently from the
 * browsers. A muted video or stream never moves on there: it says it plays,
 * its time stays 0 and a camera's preview never gets a picture. At volume 0
 * it plays. And a muted video out of view has its player stopped, which
 * freezes the whole page when the file is just opening (WebKitGTK 2.54.1).
 * So what plays without sound, or only shows a frame, is muted everywhere
 * else, and turned down there.
 */

/** Whether a user agent is WebKitGTK's: Safari's on Linux. */
export const isWebKitGtk = (userAgent: string): boolean =>
  /AppleWebKit/.test(userAgent) &&
  /Safari/.test(userAgent) &&
  /(X11|Linux)/.test(userAgent) &&
  !/(Chrome|Chromium|Android)/.test(userAgent)

/** Whether this page runs in WebKitGTK. */
export const onWebKitGtk = (): boolean =>
  typeof navigator !== 'undefined' && isWebKitGtk(navigator.userAgent)

/**
 * Marks the page of WebKitGTK for styles.css, which gives its scrollbars room
 * of their own there. GTK's lie unseen over the content and take the clicks
 * on what is under them, so a control at the right edge of a panel that
 * scrolls was dead (WebKitGTK 2.54.1).
 */
export const markWebKitGtk = (
  root: Element,
  webKitGtk = onWebKitGtk(),
): void => {
  root.classList.toggle('webkitgtk', webKitGtk)
}

/** A media element's sound. */
type Sound = Pick<HTMLMediaElement, 'muted' | 'volume'>

/** The properties of a media element that plays without sound. */
export const silent = (
  webKitGtk = onWebKitGtk(),
): { readonly muted: boolean; readonly volume: number } =>
  webKitGtk ? { muted: false, volume: 0 } : { muted: true, volume: 1 }

/** Whether a media element makes no sound. */
export const isSilent = (media: Sound): boolean =>
  media.muted || media.volume === 0

/** Turns a media element's sound off or on. */
export const setSilent = (
  media: Sound,
  off: boolean,
  webKitGtk = onWebKitGtk(),
): void => {
  const { muted, volume } = off
    ? silent(webKitGtk)
    : { muted: false, volume: 1 }
  media.muted = muted
  media.volume = volume
}

/**
 * The attribute of a video that starts again each time it ends. WebKitGTK
 * loops one with `loop` by seeking without a flush, from the moment it
 * starts: the player then waits for its own thread, which waits for room in
 * a full queue, and the whole page freezes (WebKitGTK 2.54.1; a chat full of
 * GIFs, within minutes). There `watchLoops` plays it again instead, with a
 * short stop between.
 */
export const looping = (
  webKitGtk = onWebKitGtk(),
): Readonly<Record<string, string>> =>
  webKitGtk ? { 'data-loop': '' } : { loop: '' }

/**
 * Whether WebKit composites the page, on a GPU or in Mesa's software GL.
 * Without any GL it does not, and has no 3D transforms. (Asking for WebGL
 * instead ends the page there.)
 */
const composites = (): boolean =>
  typeof matchMedia === 'function' &&
  matchMedia('(-webkit-transform-3d)').matches

/**
 * Plays again, each time it ends, a video that is `looping`. Not where
 * WebKitGTK composites nothing: there the player's thread waits for the page
 * to paint each frame, and playing again makes the page wait for that
 * thread, so a chat of GIFs froze within minutes. A GIF plays once there and
 * keeps its last picture; the viewer plays it again.
 */
export const watchLoops = (
  root: Document,
  webKitGtk = onWebKitGtk(),
  composited = composites(),
): void => {
  if (!webKitGtk || !composited) {
    return
  }
  // Media events do not bubble.
  root.addEventListener(
    'ended',
    ({ target }) => {
      if (
        target instanceof HTMLVideoElement &&
        target.hasAttribute('data-loop')
      ) {
        // Playing it would do this too, and takes twice as long.
        target.currentTime = 0
        target.play().catch(() => undefined)
      }
    },
    true,
  )
}

/**
 * Stops a camera's or microphone's tracks, which `shown` may be showing.
 * WebKitGTK freezes the whole page when a track ends while a video element
 * still plays it: the page waits for the picture's thread, and that thread
 * for the page. So the element lets go of the stream first there; elsewhere
 * it keeps its last picture.
 */
export const stopTracks = (
  tracks: ReadonlyArray<Pick<MediaStreamTrack, 'stop'>>,
  shown: Pick<HTMLVideoElement, 'pause' | 'srcObject'> | null,
  webKitGtk = onWebKitGtk(),
): void => {
  if (webKitGtk && shown !== null && shown.srcObject !== null) {
    shown.pause()
    shown.srcObject = null
  }
  for (const track of tracks) {
    track.stop()
  }
}
