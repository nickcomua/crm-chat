/*
 * What the page reads from a picked file: a picture's or a video's size, a
 * video's or a song's length, and a video's still frame. Read once a file:
 * the message on its way (outgoing.ts) and the upload (telegram.ts) both
 * want it, and a video opened twice at once is slow to open at all.
 */
import { apartFromPage, letGo, opened } from './mediaOpening'
import { onWebKitGtk, setSilent } from './webKitGtk'
import { t } from './words'

export type Size = {
  readonly width: number
  readonly height: number
  /** In whole seconds; 0 for a picture. */
  readonly duration: number
}

/** A still frame of a video, as a JPEG. */
export type Still = {
  readonly blob: Blob
  readonly width: number
  readonly height: number
}

export type Facts = {
  /** All 0 when the browser cannot read the file. */
  readonly size: Promise<Size>
  /** None for anything but a video the browser can play. */
  readonly still: Promise<Still | undefined>
}

export const NO_SIZE: Size = { width: 0, height: 0, duration: 0 }

/** Stills Telegram's clients send with a video: at most 320 px. */
export const STILL_SIDE = 320

const lengthOf = (media: HTMLMediaElement): number =>
  Number.isFinite(media.duration) ? Math.round(media.duration) : 0

const pictureSize = async (file: File): Promise<Size> => {
  const url = URL.createObjectURL(file)
  try {
    const image = new Image()
    image.src = url
    await image.decode()
    return {
      width: image.naturalWidth,
      height: image.naturalHeight,
      duration: 0,
    }
  } catch {
    return NO_SIZE
  } finally {
    URL.revokeObjectURL(url)
  }
}

const songSize = async (file: File): Promise<Size> => {
  const url = URL.createObjectURL(file)
  const songs: Array<HTMLAudioElement> = []
  try {
    const open = await firstOf(async () => {
      const audio = apartFromPage(document.createElement('audio'))
      songs.push(audio)
      audio.preload = 'metadata'
      audio.src = url
      await opened(audio, 'loadedmetadata')
      return audio
    }, onWebKitGtk())
    return { ...NO_SIZE, duration: lengthOf(open) }
  } catch {
    return NO_SIZE
  } finally {
    for (const audio of songs) {
      letGo(audio)
    }
    URL.revokeObjectURL(url)
  }
}

const covers = new WeakMap<File, number>()

/** The moment of a video, in seconds, its still is of: chosen in the media
 *  editor, before anything asks for the file's facts. */
export const setCover = (file: File, at: number): void => {
  covers.set(file, at)
}

/** Without a still a sent video shows as an empty box at the other side. */
const drawStill = async (
  video: HTMLVideoElement,
  cover: number | undefined,
): Promise<Still | undefined> => {
  // A moment in, past a possibly black first frame.
  await new Promise<void>(resolve => {
    video.onseeked = () => resolve()
    const length = video.duration || 0
    video.currentTime =
      cover === undefined
        ? Math.min(0.5, length / 2)
        : // At its very end some players have no picture.
          Math.max(0, Math.min(cover, length - 0.05))
  })
  const scale = Math.min(
    1,
    STILL_SIDE / Math.max(video.videoWidth, video.videoHeight, 1),
  )
  const width = Math.max(1, Math.round(video.videoWidth * scale))
  const height = Math.max(1, Math.round(video.videoHeight * scale))
  const canvas = document.createElement('canvas')
  canvas.width = width
  canvas.height = height
  canvas.getContext('2d')?.drawImage(video, 0, 0, width, height)
  letGo(video)
  const blob = await new Promise<Blob | null>(resolve =>
    canvas.toBlob(resolve, 'image/jpeg', 0.82),
  )
  return blob === null ? undefined : { blob, width, height }
}

// In the Linux app a file now and then does not open (mediaOpening.ts): one in
// three of 70 MB. Another try beside the first opens it; the first is never
// closed for being slow.
const TRY_BESIDE_MS = 3_000
export const TRIES = 10
/** How many of them are open at once: each reads the whole file. */
export const AT_ONCE = 5
/** How long all of them may take, from the last one's start: then the file is
 *  sent without its size and still, rather than never. */
const GIVE_UP_MS = 120_000

/** The first of up to `TRIES` tries to succeed, each begun when those before
 *  it have failed or taken `TRY_BESIDE_MS`, at most `AT_ONCE` together; one
 *  alone unless `beside`. */
export const firstOf = <A>(
  attempt: () => Promise<A>,
  beside: boolean,
): Promise<A> =>
  new Promise((resolve, reject) => {
    let begun = 0
    let failed = 0
    let done = false
    let timer: ReturnType<typeof setTimeout> | undefined
    const begin = () => {
      begun += 1
      attempt().then(
        result => {
          done = true
          clearTimeout(timer)
          resolve(result)
        },
        error => {
          failed += 1
          const full = begun - failed === AT_ONCE - 1
          if (done || (failed < begun && !(full && begun < TRIES))) {
            return
          }
          clearTimeout(timer)
          if (beside && begun < TRIES) {
            begin()
          } else {
            done = true
            reject(error)
          }
        },
      )
      if (beside && begun < TRIES && begun - failed < AT_ONCE) {
        timer = setTimeout(begin, TRY_BESIDE_MS)
      } else if (beside) {
        timer = setTimeout(() => {
          done = true
          reject(new Error(t('The file did not open.')))
        }, GIVE_UP_MS)
      }
    }
    begin()
  })

const videoFacts = (file: File): Facts => {
  const url = URL.createObjectURL(file)
  let known: (size: Size) => void = () => undefined
  // Its size is known before its first frame is there.
  const sized = new Promise<Size>(resolve => {
    known = resolve
  })
  const videos: Array<HTMLVideoElement> = []
  const open = firstOf(async () => {
    const video = apartFromPage(document.createElement('video'))
    videos.push(video)
    setSilent(video, true)
    video.preload = 'auto'
    video.playsInline = true
    const sizeNow = () =>
      known({
        width: video.videoWidth,
        height: video.videoHeight,
        duration: lengthOf(video),
      })
    video.addEventListener('loadedmetadata', sizeNow, { once: true })
    video.src = url
    await opened(video, 'loadeddata')
    sizeNow()
    return video
  }, onWebKitGtk())
  return {
    size: Promise.race([sized, open.then(() => sized)]).catch(() => NO_SIZE),
    still: open
      .then(video => {
        for (const other of videos) {
          if (other !== video) {
            letGo(other)
          }
        }
        return drawStill(video, covers.get(file))
      })
      .catch(() => {
        for (const video of videos) {
          letGo(video)
        }
        return undefined
      })
      .finally(() => URL.revokeObjectURL(url)),
  }
}

const read = (file: File): Facts => {
  if (file.type.startsWith('video/')) {
    return videoFacts(file)
  }
  const still = Promise.resolve(undefined)
  return file.type.startsWith('image/')
    ? { size: pictureSize(file), still }
    : file.type.startsWith('audio/')
      ? { size: songSize(file), still }
      : { size: Promise.resolve(NO_SIZE), still }
}

// A photo's copy in the page is at most about this long; one with a file no
// bigger than this is taken as it is.
const SHOWN_SIDE = 2_048
const SHOWN_BYTES = 3 * 1024 * 1024
const MOVING_BYTES = 20 * 1024 * 1024

/**
 * A picked picture as the page goes on showing it: in memory, no larger than
 * a screen. The file itself may be out of reach later (Android lends a photo
 * from its gallery for a while, and the camera's file is removed), and a
 * camera's original takes a hundred megabytes and more to draw.
 */
const shownCopy = async (file: File): Promise<Blob | undefined> => {
  const itself = async () =>
    new Blob([await file.arrayBuffer()], { type: file.type })
  if (/^image\/(gif|svg)/u.test(file.type)) {
    return file.size <= MOVING_BYTES ? itself() : undefined
  }
  const image = new Image()
  image.src = urlOf(file)
  await image.decode()
  const { naturalWidth, naturalHeight } = image
  const scale = Math.min(
    1,
    SHOWN_SIDE / Math.max(naturalWidth, naturalHeight, 1),
  )
  if (scale > 0.7 && file.size <= SHOWN_BYTES) {
    return itself()
  }
  const canvas = document.createElement('canvas')
  canvas.width = Math.max(1, Math.round(naturalWidth * scale))
  canvas.height = Math.max(1, Math.round(naturalHeight * scale))
  const pen = canvas.getContext('2d')
  if (pen === null) {
    return undefined
  }
  pen.drawImage(image, 0, 0, canvas.width, canvas.height)
  const type = file.type === 'image/jpeg' ? file.type : 'image/png'
  return new Promise(resolve => {
    canvas.toBlob(blob => resolve(blob ?? undefined), type, 0.9)
  })
}

const shown = new WeakMap<File, string>()

/** Makes a picked picture's copy to show; its address and the file's own. */
export const keepShown = async (
  file: File,
): Promise<{ readonly was: string; readonly now: string } | undefined> => {
  if (!file.type.startsWith('image/')) {
    return undefined
  }
  const copy = await shownCopy(file).catch(() => undefined)
  if (copy === undefined) {
    return undefined
  }
  const now = shown.get(file) ?? urlOf(copy)
  shown.set(file, now)
  return { was: urlOf(file), now }
}

/** What the page shows a picked file from: its copy, once there is one. */
export const shownUrlOf = (file: File): string => shown.get(file) ?? urlOf(file)

const facts = new WeakMap<File, Facts>()

export const factsOf = (file: File): Facts => {
  const known = facts.get(file)
  if (known !== undefined) {
    return known
  }
  const made = read(file)
  facts.set(file, made)
  return made
}

const urls = new WeakMap<Blob, string>()

/** A blob's address in the page, the same each time it is asked for. */
export const urlOf = (blob: Blob): string => {
  const known = urls.get(blob)
  if (known !== undefined) {
    return known
  }
  const url = URL.createObjectURL(blob)
  urls.set(blob, url)
  return url
}
