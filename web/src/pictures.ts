/*
 * Pictures that did not come, or came and cannot be drawn.
 *
 * A picture's file fails for reasons that pass: the network was away, its
 * address had expired, the phone was short of memory while it was decoded,
 * the system emptied a cache. So a failed one is asked for again by itself,
 * a few times with growing pauses, and once more when the network, the
 * account or the app comes back, or the picture comes back on the screen.
 * Meanwhile its blurred preview or its small copy shows. Only then does the
 * page say "Tap to load again".
 *
 * An <img> whose file cannot be drawn says so with an `error` event, which
 * nothing in a view listens to: one listener on the document hears them all,
 * wherever the picture is, hides the web view's broken-picture icon and has
 * the file fetched anew.
 */
import * as Effect from 'effect/Effect'
import * as Option from 'effect/Option'
import * as Queue from 'effect/Queue'
import * as Schema from 'effect/Schema'
import * as Stream from 'effect/Stream'
import { Command, type Component, Mount, Subscription } from 'effect/ui'
import type { Html } from 'effect/ui/html'

import { fileKey } from './chatFace'
import { diag } from './diag'
import type { Model } from './main'
import { Message } from './message'
import { accountIdOf } from './networks'
import { isPicked } from './outgoing'
import { notSent, whyOf } from './pictureFailure'
import { cameAgain, keepFailure } from './pictureLog'
import { diskUrl, fileUrl, networkOf, releaseUrl } from './telegram'

type Step = Component.Step<Model, Message, never>
type Of<T extends Message['_tag']> = Extract<Message, { readonly _tag: T }>

/** The app's own word for coming to the front and leaving it. */
const APP_EVENT = 'crm:app'

/** How long each new try waits after a failure. */
export const PAUSES = [2_000, 8_000, 30_000]
/** After this long a failure has nothing to do with the ones before. */
const FORGOTTEN_MS = 200_000
/** A picture that is still not here by then counts as failed. */
const SLOW_MS = 120_000
/** How long a picture that was given up rests before coming back on the
 *  screen has it asked for again; longer each time. */
const RESTS = [15_000, 60_000, 300_000, 1_800_000]
/** How many given up are asked for again at once. */
const REVIVED_MOST = 40

/** What the page knows of a picture that failed, by its file's key. */
export const FailedPicture = Schema.Struct({
  mime: Schema.String,
  /** One of `Why`. */
  why: Schema.String,
  /** The tries since it last had an answer. */
  tries: Schema.Number,
  /** How often it was given up. */
  givenUp: Schema.Number,
  /** When it failed last, ms since the epoch. */
  at: Schema.Number,
})
type FailedPicture = typeof FailedPicture.Type

/** The formats some web view cannot draw, by a file's first bytes. */
export const formatOf = (bytes: Uint8Array): string => {
  const text = String.fromCharCode(...bytes.slice(0, 16))
  const brand = text.slice(4, 8) === 'ftyp' ? text.slice(8, 12) : ''
  return /^(heic|heix|hevc|heim|heis|mif1|msf1)$/u.test(brand)
    ? 'heic'
    : /^avi[fs]$/u.test(brand)
      ? 'avif'
      : text.startsWith('\u00ff\u00d8\u00ff')
        ? 'jpeg'
        : text.startsWith('\u0089PNG')
          ? 'png'
          : text.startsWith('GIF8')
            ? 'gif'
            : text.startsWith('RIFF') && text.slice(8, 12) === 'WEBP'
              ? 'webp'
              : 'unknown'
}

/** Drawn as an <img> (or an animated sticker's drawing), so it is fetched
 *  by itself and nobody waits for a tap. */
const isPicture = (mime: string): boolean =>
  mime.startsWith('image/') || mime === 'application/x-tgsticker'

/** The account and file a key of `model.files` names. */
const parsed = (key: string) => {
  const at = key.lastIndexOf(':')
  const fileId = Number(key.slice(at + 1))
  return at < 0 || !Number.isInteger(fileId)
    ? undefined
    : { accountId: key.slice(0, at), fileId }
}

/** A file's address, for a picture within a time. */
export const pictureUrl = (
  accountId: string,
  fileId: number,
  mime: string,
): Promise<string> => {
  const coming = fileUrl(accountId, fileId, mime)
  if (!isPicture(mime)) {
    return coming
  }
  let timer: ReturnType<typeof setTimeout> | undefined
  const late = new Promise<never>((_resolve, reject) => {
    timer = setTimeout(() => reject(new Error('too slow')), SLOW_MS)
  })
  return Promise.race([coming, late]).finally(() => clearTimeout(timer))
}

/** For the log and the list of failures (pictureLog.ts): a kind of failure
 *  and the network, no names. `after` is the pause before the next try. */
export const note = (key: string, why: string, after?: number): void => {
  const { accountId, fileId } = parsed(key) ?? { accountId: '', fileId: 0 }
  const next = after === undefined ? 'given up' : `again in ${after / 1000} s`
  diag(`picture failed: ${why}, ${networkOf(accountId)}, ${next}`)
  keepFailure(key, {
    accountId,
    what: isPicked(fileId) ? 'own preview' : 'picture',
    why,
    end: after === undefined ? 'given up' : 'trying',
  })
}

/** Waits, but not past the moment the network or the app comes back. */
const pause = (ms: number): Promise<void> =>
  new Promise(resolve => {
    const back = (event: Event) => {
      if (Reflect.get(event, 'detail') !== false && !document.hidden) {
        done()
      }
    }
    const done = () => {
      clearTimeout(timer)
      window.removeEventListener('online', back)
      window.removeEventListener(APP_EVENT, back)
      resolve()
    }
    const timer = setTimeout(done, ms)
    window.addEventListener('online', back)
    window.addEventListener(APP_EVENT, back)
  })

/** Fetches a picture that failed once more, after a pause. */
export const LoadAgain = Command.make(
  'LoadAgain',
  {
    args: {
      key: Schema.String,
      mime: Schema.String,
      after: Schema.Number,
      // Why it failed, for the log; empty when that was said before.
      why: Schema.String,
      // From the app's copy on the disk, past the page's own memory.
      disk: Schema.Boolean,
    },
  },
  ({ key, mime, after, why, disk }) =>
    Effect.promise(async () => {
      const file = parsed(key)
      if (why !== '') {
        note(key, why, after)
      }
      if (after > 0) {
        await pause(after)
      }
      try {
        if (file === undefined) {
          throw new Error('no file')
        }
        const { accountId, fileId } = file
        const url = disk
          ? await diskUrl(accountId, fileId, mime)
          : await pictureUrl(accountId, fileId, mime)
        cameAgain(key)
        return Message.LoadedFile({ key, url })
      } catch (error) {
        return Message.FailedFile({
          key,
          mime,
          why: whyOf(error),
          at: Date.now(),
        })
      }
    }),
)

/** Says in the log that a picture was given up, and why. */
export const NotePicture = Command.make(
  'NotePicture',
  { args: { key: Schema.String, why: Schema.String } },
  ({ key, why }) =>
    Effect.sync(() => {
      note(key, why)
      return Message.CompletedQuietly()
    }),
)

/** Says that the network refused a photo it had taken for sending. */
export const NoteUnsent = Command.make(
  'NoteUnsent',
  { args: { accountId: Schema.String, error: Schema.String } },
  ({ accountId, error }) =>
    Effect.sync(() => {
      notSent(accountId, error)
      return Message.CompletedQuietly()
    }),
)

/** The file behind an object URL, and why it cannot be drawn. */
const lookAt = async (url: string) => {
  const blob = await fetch(url).then(
    answer => answer.blob(),
    () => undefined,
  )
  const head = await blob
    ?.slice(0, 16)
    .arrayBuffer()
    .catch(() => undefined)
  return {
    mime: blob?.type,
    why:
      head === undefined
        ? 'not readable'
        : `not decoded (${formatOf(new Uint8Array(head))})`,
  }
}

/** Says why a photo picked here cannot be drawn: it has no other copy. */
export const LookAtPicked = Command.make(
  'LookAtPicked',
  { args: { key: Schema.String, url: Schema.String } },
  ({ key, url }) =>
    Effect.promise(async () => {
      note(key, (await lookAt(url)).why)
      return Message.CompletedQuietly()
    }),
)

/** Finds out what is wrong with an address the web view could not draw. */
export const LookAtBroken = Command.make(
  'LookAtBroken',
  { args: { key: Schema.String, url: Schema.String } },
  ({ key, url }) =>
    Effect.promise(async () => {
      // An object URL's file can be read again. One of the app's own
      // protocol cannot, by the page's rules: the client is asked anew.
      const { mime, why } = url.startsWith('blob:')
        ? await lookAt(url)
        : { mime: undefined, why: 'not readable' }
      releaseUrl(url)
      return Message.FailedFile({
        key,
        mime: mime || 'image/jpeg',
        why,
        at: Date.now(),
      })
    }),
)

/** Whether it is of no use to fetch the file again: it is whole, and the web
 *  view knows no such format. */
const isForeign = (why: string): boolean => /\((heic|avif)\)/u.test(why)

/** Whether a picture is here whole, but this web view cannot draw it. */
export const cannotDraw = (
  model: Model,
  accountId: string,
  fileId: number,
): boolean => isForeign(model.pictures[fileKey(accountId, fileId)]?.why ?? '')

const isBroken = (why: string): boolean => /^not (readable|decoded)/u.test(why)

/** How many tries a failure is worth: what the network itself refuses, its
 *  client has already asked for anew. */
const triesFor = (why: string): number =>
  isForeign(why)
    ? 0
    : why === 'refused' || why === 'missing'
      ? 2
      : PAUSES.length

/**
 * A picture failed: it is tried again, its key still loading; or none is
 * worth it any more, and it is given up (`undefined` for a file that is no
 * picture, which waits for a tap).
 */
export const failedPicture = (
  $: Step,
  { key, mime, why = 'other', at = 0 }: Of<'FailedFile'>,
): { readonly step: Step; readonly again: boolean } | undefined => {
  if (mime === undefined || !isPicture(mime) || parsed(key) === undefined) {
    return undefined
  }
  const before = $.model.pictures[key]
  const tries =
    before === undefined || at - before.at > FORGOTTEN_MS ? 0 : before.tries
  const again = tries < triesFor(why)
  const next: FailedPicture = {
    mime,
    why,
    tries: again ? tries + 1 : tries,
    givenUp: (before?.givenUp ?? 0) + (again ? 0 : 1),
    at,
  }
  const step = $.evolve({
    pictures: pictures => ({ ...pictures, [key]: next }),
    files: files => ({ ...files, [key]: again ? '' : 'failed' }),
  })
  return {
    again,
    step: again
      ? step.run(
          LoadAgain.make({
            key,
            mime,
            after: PAUSES[tries] ?? 0,
            why,
            disk: isBroken(why),
          }),
        )
      : step.run(NotePicture.make({ key, why })),
  }
}

/** Asks for pictures that were given up once more: one try each. */
const revive = ($: Step, keys: ReadonlyArray<string>): Step =>
  keys.length === 0
    ? $
    : $.evolve({
        files: files => ({
          ...files,
          ...Object.fromEntries(keys.map(key => [key, ''])),
        }),
      }).run(
        ...keys.map(key => {
          const known = $.model.pictures[key]
          return LoadAgain.make({
            key,
            mime: known?.mime ?? 'image/jpeg',
            after: 0,
            why: '',
            disk: isBroken(known?.why ?? ''),
          })
        }),
      )

/**
 * The network, an account or the app is back: what was given up for want of
 * it is asked for again, the latest first. What a network refused stays:
 * asking for it at every connection would be a machine's habit.
 */
export const comeBack = ($: Step, accountId?: string): Step =>
  revive(
    $,
    Object.entries($.model.pictures)
      .filter(
        ([key, { why }]) =>
          $.model.files[key] === 'failed' &&
          why !== 'refused' &&
          why !== 'missing' &&
          !isForeign(why) &&
          (accountId === undefined || parsed(key)?.accountId === accountId),
      )
      .sort(([, a], [, b]) => b.at - a.at)
      .slice(0, REVIVED_MOST)
      .map(([key]) => key),
  )

/** Forgets the failures of files a tap asks for: all their tries are new. */
export const forgotten = ($: Step, keys: ReadonlyArray<string>): Step =>
  keys.some(key => key in $.model.pictures)
    ? $.evolve({
        pictures: pictures =>
          Object.fromEntries(
            Object.entries(pictures).filter(([key]) => !keys.includes(key)),
          ),
      })
    : $

export const pictureUpdates = {
  BrokenPicture: ($: Step, { url }: Of<'BrokenPicture'>): Step => {
    const keys = Object.entries($.model.files)
      .filter(([, known]) => known === url)
      .map(([key]) => key)
    // What was picked here has no other copy: a client's file has. The two
    // share an address once the network's message took the other's place.
    const own = keys.filter(key => isPicked(parsed(key)?.fileId ?? 0))
    const theirs = keys.filter(key => !own.includes(key))
    if (keys.length === 0) {
      // Or it was picked and is not sent yet (sendPreviewView.ts).
      const preview = Option.getOrUndefined($.model.sendPreview)
      return preview?.items.some(item => item.url === url) === true
        ? $.run(
            LookAtPicked.make({
              key: fileKey(
                accountIdOf($.model, preview.chatId),
                Number.MIN_SAFE_INTEGER,
              ),
              url,
            }),
          )
        : $
    }
    const looked =
      theirs.length === 0
        ? own.slice(0, 1).map(key => LookAtPicked.make({ key, url }))
        : []
    return $.evolve({
      files: files => ({
        ...files,
        ...Object.fromEntries(own.map(key => [key, 'failed'])),
        ...Object.fromEntries(theirs.map(key => [key, ''])),
      }),
    }).run(...theirs.map(key => LookAtBroken.make({ key, url })), ...looked)
  },
  SawFailedPicture: ($: Step, { key, at }: Of<'SawFailedPicture'>): Step => {
    const known = $.model.pictures[key]
    if (known === undefined || $.model.files[key] !== 'failed') {
      return $
    }
    const rest = RESTS[Math.min(known.givenUp, RESTS.length) - 1] ?? 0
    return isForeign(known.why) || at - known.at < rest ? $ : revive($, [key])
  },
}

/** The attribute of an <img> whose picture could not be drawn (styles.css). */
const BROKEN = 'data-broken'

/** Every <img> of the page that fails, as it does. */
export const brokenPictures = Subscription.make('broken-pictures', 'page', () =>
  Stream.callback<Message>(
    Effect.fnUntraced(function* (queue) {
      const failed = ({ target }: Event) => {
        if (target instanceof HTMLImageElement) {
          const url = target.currentSrc || target.src
          // An emoji's picture has its character in `alt`: that shows.
          if (/^blob:|^https?:\/\/tdfile\.|^tdfile:/u.test(url)) {
            target.setAttribute(BROKEN, '')
            Queue.offerUnsafe(queue, Message.BrokenPicture({ url }))
          }
        }
      }
      const loaded = ({ target }: Event) => {
        if (target instanceof HTMLImageElement) {
          target.removeAttribute(BROKEN)
        }
      }
      yield* Effect.acquireRelease(
        Effect.sync(() => {
          document.addEventListener('error', failed, true)
          document.addEventListener('load', loaded, true)
        }),
        () =>
          Effect.sync(() => {
            document.removeEventListener('error', failed, true)
            document.removeEventListener('load', loaded, true)
          }),
      )
    }),
  ),
)

/** Says when the place of a picture that was given up is on the screen. */
export const WatchFailed = Mount.makeStream(
  'WatchFailed',
  { args: { key: Schema.String } },
  (node: HTMLElement, { key }) =>
    Stream.callback<{ readonly key: string; readonly at: number }>(
      Effect.fnUntraced(function* (queue) {
        yield* Effect.acquireRelease(
          Effect.sync(() => {
            const observer = new IntersectionObserver(entries => {
              if (entries.some(entry => entry.isIntersecting)) {
                Queue.offerUnsafe(queue, { key, at: Date.now() })
              }
            })
            observer.observe(node)
            return observer
          }),
          observer => Effect.sync(() => observer.disconnect()),
        )
      }),
    ),
)

export const watchFailed = (accountId: string, fileId: number) =>
  WatchFailed({ key: fileKey(accountId, fileId) }).pipe(
    Mount.map(seen => Message.SawFailedPicture(seen)),
  )

/** Whether a picture was given up. */
export const isGivenUp = (
  model: Model,
  accountId: string,
  fileId: number,
): boolean => model.files[fileKey(accountId, fileId)] === 'failed'

/** The pill that says so. */
export const LOAD_AGAIN =
  'tg-load-again pointer-events-auto z-3 max-w-[calc(100%-16px)] rounded-tg-pill bg-[rgba(0,0,0,0.55)] px-[12px] py-[6px] text-center text-[13px] leading-tight text-white'

/** The same as a button, on the dark ground of the viewer and of stories. */
export const loadAgain = (
  words: string,
  message: Message,
  h: Html.H<Message>,
) =>
  h.button
    .key('load-again')
    .class(
      'tg-load-again relative z-3 w-max max-w-[80vw] cursor-pointer rounded-tg-pill border-0 bg-[rgba(255,255,255,0.22)] px-[14px] py-[8px] text-center text-[14px] leading-tight text-white',
    )
    .attrs({ type: 'button' })
    .on('click', message)
    .children(words)
