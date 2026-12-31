import * as Option from 'effect/Option'
import * as Schema from 'effect/Schema'
import { Mount, type View } from 'effect/ui'
import type { Html } from 'effect/ui/html'

import { type BubbleLayout } from './bubble'
import {
  type ChatLine,
  type Media,
  countdownKey,
  durationLabel,
  faceFor,
  fileKey,
  markFor,
  sizeLabel,
  tintFor,
} from './chatFace'
import { photoChatOf } from './contactBook'
import type { Chat } from './generated/core'
import {
  closeIcon,
  downloadIcon,
  forwardIcon,
  nextIcon,
  pauseIcon,
  playIcon as playBarIcon,
  previousIcon,
  savedIcon,
  showInChatIcon,
} from './icons'
import { withLinkItems } from './linkMedia'
import { PlayLottie, isLottie } from './lottie'
import { type Model, customEmojiShown } from './main'
import { Message } from './message'
import { rowOf } from './messageRows'
import { accountOfChat, ofAccount } from './networks'
import { silentLoop } from './onScreenVideo'
import { isPicked, withOutgoing } from './outgoing'
import {
  LOAD_AGAIN,
  cannotDraw,
  isGivenUp,
  loadAgain,
  watchFailed,
} from './pictures'
import {
  doesNotSound,
  isLookedAt,
  isOther,
  makingOf,
  playedLine,
  playedMedia,
} from './playFiles'
import { mayPlay } from './playable'
import { trackOf } from './player'
import { emojiText, richText } from './richText'
import { PlayRoundVideo, type RoundEvent } from './roundVideo'
import { speechButton, speechText } from './speechView'
import { opensElsewhere } from './telegram'
import { withLinks } from './textLinks'
import { sizeButtons, sizesOf } from './videoSizes'
import {
  NOTE,
  NOTE_BUTTON,
  NOTE_SAVE,
  NOTE_WORDS,
  ViewerVideo,
  type ViewerVideoEvent,
} from './viewerVideo'
import { ZoomPhoto } from './viewerZoom'
import { looping, silent } from './webKitGtk'
import { t } from './words'

/** A downloaded file's object URL; undefined while loading or missing. */
export const loaded = (
  model: Model,
  fileId: number | undefined,
  accountId: string = model.selectedAccountId,
): string | undefined => {
  if (fileId === undefined) {
    return undefined
  }
  const url = model.files[fileKey(accountId, fileId)]
  return url === undefined || url === '' || url === 'failed' ? undefined : url
}

const loading = (model: Model, fileId: number): boolean =>
  model.files[fileKey(model.selectedAccountId, fileId)] === ''

const failed = (model: Model, fileId: number): boolean =>
  model.files[fileKey(model.selectedAccountId, fileId)] === 'failed'

/** A blurred inline preview, scaled up so its soft edge stays outside. */
const BLUR = 'tg-blur blur-[14px] scale-[1.12]'

const miniUrl = (mini: string | undefined): string | undefined =>
  mini === undefined ? undefined : `data:image/jpeg;base64,${mini}`

/**
 * Asks for an avatar's photo once the avatar is on the page. A list renders
 * only the rows near its screen, so the photos of a thousand chats are not
 * all fetched, decoded and kept when the app starts.
 */
export const ShowAvatar = Mount.makeStream(
  'ShowAvatar',
  { args: { accountId: Schema.String, fileId: Schema.Number } },
  (_node: HTMLElement, _first, changes) => changes,
)

/**
 * A chat's round avatar: its photo, a blurred inline preview, or its letter.
 * Of the photo chosen for a contact, where there is one (contactBook.ts).
 */
export const avatar = (
  model: Model,
  chat: Chat,
  sizeClass: string,
  h: Html.H<Message>,
) => ownAvatar(model, chat, sizeClass, h, photoChatOf(model, chat.id))

/** The same with the network's own photo, whatever was chosen. */
export const ownAvatar = (
  model: Model,
  chat: Chat,
  sizeClass: string,
  h: Html.H<Message>,
  // The chat whose photo it is.
  photoOf: string = chat.id,
) => {
  const face = faceFor(model.faces, photoOf)
  // Every account's chats share the list: the photo is its account's file.
  const accountId = accountOfChat(model.accounts, photoOf)?.id
  const photo = loaded(model, face.photo, accountId)
  const blur = photo === undefined ? miniUrl(face.mini) : undefined
  const image = photo ?? blur
  const round = h.div.class(
    `tg-avatar flex ${sizeClass} shrink-0 items-center justify-center overflow-hidden rounded-tg-avatar font-medium text-white ${tintFor(chat.kind)}`,
  )
  return (
    face.photo === undefined ||
    accountId === undefined ||
    (fileKey(accountId, face.photo) in model.files &&
      !isGivenUp(model, accountId, face.photo))
      ? round
      : isGivenUp(model, accountId, face.photo)
        ? round.onMount(watchFailed(accountId, face.photo))
        : round.onMount(
            ShowAvatar({ accountId, fileId: face.photo }).pipe(
              Mount.map(wanted => Message.ShownAvatar(wanted)),
            ),
          )
  ).children(
    // Saved Messages shows a bookmark, never one's own photo, as in Telegram.
    chat.kind === 'Saved'
      ? savedIcon(h)
      : image === undefined
        ? markFor(chat.title)
        : h.img
            .class(
              blur === undefined
                ? 'block size-full object-cover'
                : `${BLUR} block size-full object-cover`,
            )
            .attrs({ src: image, alt: '', draggable: 'false' }),
  )
}

// Bubble media is at most this wide and this tall, keeping its shape, as
// Telegram Web sizes it.
const MAX_WIDTH = 360
const MAX_HEIGHT = 420
const MIN_SIDE = 100

const boxSize = (media: Media): { width: string; height: string } => {
  const width = media.width > 0 ? media.width : 320
  const height = media.height > 0 ? media.height : 240
  const scale = Math.min(MAX_WIDTH / width, MAX_HEIGHT / height, 1)
  return {
    width: `${Math.max(MIN_SIDE, Math.round(width * scale))}px`,
    height: `${Math.max(MIN_SIDE, Math.round(height * scale))}px`,
  }
}

const playIcon = (h: Html.H<Message>) =>
  h.span.class('ml-[2px] flex').children(playBarIcon(h))

/** A file's transfer, while TDLib moves it: bytes done of total. */
const transferOf = (model: Model, fileId: number) => {
  const transfer = model.transfers[fileKey(model.selectedAccountId, fileId)]
  return transfer === undefined || transfer.total <= 0 ? undefined : transfer
}

// The ring is drawn in a 44-unit box and scales with the element that
// holds it; its stroke runs round the 19-unit radius.
const PROGRESS_RADIUS = 19
const PROGRESS_LENGTH = 2 * Math.PI * PROGRESS_RADIUS

/**
 * Where a transfer shows: over media (a dark disc, so it reads on any
 * picture), filling a round or square button (voice, audio, file), or large
 * in the viewer.
 */
type TransferPlace = 'media' | 'button' | 'viewer'

const TRANSFER_BOX: Record<TransferPlace, string> = {
  media: 'size-[54px] rounded-tg-round bg-black/45 backdrop-blur-sm',
  button: 'size-full',
  viewer: 'size-[76px] rounded-tg-round bg-black/55',
}

// The ring inside its box: inset so the stroke clears the box's edge.
const TRANSFER_RING: Record<TransferPlace, string> = {
  media: 'inset-[5px]',
  button: 'inset-[4px]',
  viewer: 'inset-[8px]',
}

const TRANSFER_LABEL: Record<TransferPlace, string> = {
  media: 'text-[11px]',
  button: 'text-[11px]',
  viewer: 'text-[15px]',
}

/**
 * How far a big file has come up or down, as Telegram shows it: a ring that
 * fills, with the percentage. A spinning arc until TDLib reports the first
 * bytes. Centred in its box at every size.
 */
const transfer = (
  model: Model,
  fileId: number,
  place: TransferPlace,
  h: Html.H<Message>,
) => {
  const moving = transferOf(model, fileId)
  const box = `relative inline-flex shrink-0 items-center justify-center text-white ${TRANSFER_BOX[place]}`
  const ring = `absolute ${TRANSFER_RING[place]} -rotate-90`
  if (moving === undefined) {
    return h.span
      .class(box)
      .attrs({
        role: 'status',
        'aria-label': isPicked(fileId) ? t('Preparing') : t('Loading'),
      })
      .children(
        h.svg
          .attrs({
            class: `${ring} animate-spin`,
            viewBox: '0 0 44 44',
            'aria-hidden': 'true',
          })
          .children(
            h.circle.attrs({
              cx: '22',
              cy: '22',
              r: String(PROGRESS_RADIUS),
              fill: 'none',
              stroke: 'currentColor',
              'stroke-width': '3',
              'stroke-linecap': 'round',
              'stroke-dasharray': `${(PROGRESS_LENGTH * 0.3).toFixed(1)} ${PROGRESS_LENGTH.toFixed(1)}`,
            }),
          ),
      )
  }
  const fraction = Math.min(1, moving.done / moving.total)
  const percent = Math.round(fraction * 100)
  return h.span
    .class(box)
    .attrs({
      role: 'progressbar',
      'aria-label': moving.upload ? t('Uploading') : t('Downloading'),
      'aria-valuemin': '0',
      'aria-valuemax': '100',
      'aria-valuenow': String(percent),
    })
    .children(
      h.svg
        .attrs({ class: ring, viewBox: '0 0 44 44', 'aria-hidden': 'true' })
        .children(
          h.circle.attrs({
            cx: '22',
            cy: '22',
            r: String(PROGRESS_RADIUS),
            fill: 'none',
            stroke: 'currentColor',
            'stroke-opacity': '0.3',
            'stroke-width': '3',
          }),
          h.circle.attrs({
            class: 'transition-[stroke-dashoffset] duration-200 ease-linear',
            cx: '22',
            cy: '22',
            r: String(PROGRESS_RADIUS),
            fill: 'none',
            stroke: 'currentColor',
            'stroke-width': '3',
            'stroke-linecap': 'round',
            'stroke-dasharray': PROGRESS_LENGTH.toFixed(1),
            'stroke-dashoffset': (PROGRESS_LENGTH * (1 - fraction)).toFixed(1),
          }),
        ),
      h.span
        .class(`relative font-semibold tabular-nums ${TRANSFER_LABEL[place]}`)
        .children(`${percent}%`),
    )
}

/** "1.2 MB / 5.4 MB" while a file moves. */
const transferLabel = (model: Model, fileId: number): string | undefined => {
  const moving = transferOf(model, fileId)
  return moving === undefined
    ? undefined
    : `${sizeLabel(moving.done)} / ${sizeLabel(moving.total)}`
}

/** Seconds left on a running self-destruct timer, if one runs. */
const secondsLeft = (
  model: Model,
  chatId: string,
  messageId: string,
): number | undefined => {
  const endsAt = model.countdowns[countdownKey(chatId, messageId)]
  return endsAt === undefined
    ? undefined
    : Math.max(0, Math.ceil((endsAt - model.now) / 1000))
}

// The secret pill's shape; its colours say open, running or gone.
const SECRET =
  'min-w-0 self-start truncate rounded-tg-pill border-0 px-[10px] py-[4px] text-[12.5px] leading-[1.4] font-semibold'

/**
 * Secret media shows like any other media. This pill starts Telegram's
 * self-destruct timer, counts it down, and says when Telegram destroyed it;
 * this client keeps its copy either way.
 */
const secretPill = (
  model: Model,
  chatId: string,
  line: ChatLine,
  media: Media,
  h: Html.H<Message>,
) => {
  if (!media.secret || line.id === undefined) {
    return null
  }
  const messageId = line.id
  if (media.destroyed === true) {
    return h.span
      .class(`tg-destroyed ${SECRET} bg-[rgba(0,0,0,0.55)] text-white`)
      .children(...emojiText(t('🔥 Deleted in Telegram · kept here'), h))
  }
  // Only Telegram has a timer to start. Elsewhere it says what it is.
  if (
    (accountOfChat(model.accounts, chatId)?.network ?? 'telegram') !==
    'telegram'
  ) {
    return h.span
      .class(`${SECRET} bg-[rgba(0,0,0,0.55)] text-white`)
      .children(...emojiText(t('🔥 View once · kept here'), h))
  }
  const left = secondsLeft(model, chatId, messageId)
  if (left !== undefined) {
    return h.span
      .class(`${SECRET} bg-[rgba(232,83,42,0.9)] text-white tabular-nums`)
      .attr('role', 'timer')
      .children(
        ...emojiText(
          left > 0
            ? t('🔥 {seconds}s', { seconds: left })
            : t('🔥 Destroying…'),
          h,
        ),
      )
  }
  if ((media.destruct?.left ?? 0) > 0) {
    return h.span
      .class(`${SECRET} bg-[rgba(232,83,42,0.9)] text-white tabular-nums`)
      .children(...emojiText(t('🔥 Timer running'), h))
  }
  const after = media.destruct?.after ?? 0
  return h.button
    .class(
      `${SECRET} cursor-pointer bg-[linear-gradient(90deg,#ff6a3d,#ff3d71)] text-white shadow-[0_2px_8px_rgba(255,61,113,0.35)] hover:brightness-[1.08]`,
    )
    .attrs({
      type: 'button',
      title: t('Opens it in Telegram, which starts its self-destruct timer'),
    })
    .on('click', Message.ClickedOpenSecret({ chatId, messageId }))
    .children(
      ...emojiText(
        after > 0
          ? t('🔥 Open · {seconds}s timer', { seconds: after })
          : t('🔥 Open · view once'),
        h,
      ),
    )
}

/**
 * How media fills its box: cropped to cover it, whole (stickers), or
 * cropped and scaled a hair past a round video's clip circle.
 */
type Fit = 'cover' | 'contain' | 'round'

const FILL: Record<Fit, string> = {
  cover: 'tg-media-fill block size-full object-cover',
  contain: 'tg-media-fill block size-full object-contain',
  round: 'tg-media-fill block size-full object-cover scale-[1.01]',
}

// In a round video the fill's own scale replaces the blur's.
const fillClass = (fit: Fit, blurred: boolean): string =>
  !blurred
    ? FILL[fit]
    : fit === 'round'
      ? `tg-blur blur-[14px] ${FILL[fit]}`
      : `${BLUR} ${FILL[fit]}`

/** A media box: rounded on its own, square when it fills a bubble. */
const BOX =
  'relative max-w-full overflow-hidden group-[.tg-bubble-visual]/bubble:rounded-none'

/** Centres what it holds over the whole media box. */
const CENTER = 'absolute inset-0 flex items-center justify-center'

/** The round play button over a video. */
const TAP =
  'flex size-[54px] cursor-pointer items-center justify-center rounded-tg-round border-0 bg-[rgba(0,0,0,0.45)] text-[20px] text-white backdrop-blur-[6px]'

/** A pill over media: a video's length, or GIF. */
const BADGE =
  'absolute rounded-tg-pill bg-[rgba(0,0,0,0.45)] px-[7px] py-px text-[12px] text-white'

/** Where the secret pill sits over media; gone when there is none. It
 *  stops short of the time in the corner, so on a narrow phone it truncates. */
const PILLS =
  'absolute bottom-[8px] left-[8px] z-3 flex max-w-[calc(100%-4.5rem)] gap-[6px] empty:hidden'

/** What a visual media box shows before (or instead of) its full file. */
export const stillOf = (model: Model, media: Media) => {
  const full = loaded(model, media.fileId)
  const thumb = loaded(model, media.thumbFileId)
  const mini = miniUrl(media.mini)
  const image =
    (media.kind === 'photo' || media.kind === 'sticker' ? full : undefined) ??
    thumb ??
    mini
  return { full, image, blurred: image !== undefined && image === mini }
}

const stillImage = (
  image: string | undefined,
  blurred: boolean,
  alt: string,
  fit: Fit,
  h: Html.H<Message>,
) =>
  image === undefined
    ? null
    : h.img
        .class(fillClass(fit, blurred))
        .attrs({ src: image, alt, draggable: 'false' })

// Each video is keyed by its file. Another file in the same element would
// close the first at once, even while it opens, which can freeze the Linux
// app's page (mediaOpening.ts); an element that goes is let go of safely
// (videoTeardown.ts).

/** A looping, muted video: GIFs and video stickers. `still` shows until it
 *  plays. */
export const loopVideo = (
  src: string,
  fit: Fit,
  h: Html.H<Message>,
  still?: string,
) =>
  silentLoop(`video:${src}`, src, h)
    .class(FILL[fit])
    .attrs(still === undefined ? {} : { poster: still })

/** A video's first frame, paused and silent: a video with no still yet
 *  (one still uploading, its file the page's own) shows this instead. */
const videoFrame = (src: string, h: Html.H<Message>) =>
  h.video
    .key(`video:${src}`)
    .class(FILL.cover)
    .attrs({ src, preload: 'auto', playsinline: '' })
    .prop('muted', silent().muted)
    .prop('volume', silent().volume)

/**
 * A cell of a profile's Media or GIFs grid, filled: its still, or where the
 * network gave none, the first frame of the file once it is here (a GIF's
 * comes by itself).
 */
export const gridPicture = (
  model: Model,
  media: Media,
  h: Html.H<Message>,
): View.Input<Message> => {
  const { full, image, blurred } = stillOf(model, media)
  const moving = media.kind === 'animation' || media.kind === 'video'
  if ((image === undefined || blurred) && moving && full !== undefined) {
    return media.mime === 'image/gif'
      ? stillImage(full, false, '', 'cover', h)
      : videoFrame(full, h)
  }
  return image === undefined && media.kind === 'video'
    ? h.span.class(`${CENTER} text-tg-muted`).children(playIcon(h))
    : stillImage(image, blurred, '', 'cover', h)
}

/** The file of a photo that was given up: its own, or the small one it shows
 *  where the photo itself waits for a tap. */
const givenUpFile = (model: Model, media: Media): number | undefined =>
  media.kind !== 'photo' || isPicked(media.fileId)
    ? undefined
    : failed(model, media.fileId)
      ? media.fileId
      : media.thumbFileId !== undefined &&
          loaded(model, media.fileId) === undefined &&
          !loading(model, media.fileId) &&
          failed(model, media.thumbFileId)
        ? media.thumbFileId
        : undefined

/** What a photo that was given up says, and what a tap on it does. */
const givenUpPhoto = (
  model: Model,
  media: Media,
  messageId: string,
): { fileId: number; words: string; tap: Message } | undefined => {
  const fileId = givenUpFile(model, media)
  const accountId = model.selectedAccountId
  return fileId === undefined
    ? undefined
    : cannotDraw(model, accountId, fileId)
      ? {
          fileId,
          words: t('This picture cannot be shown here. Tap to save it'),
          tap: Message.ClickedSaveFile({
            fileId: media.fileId,
            name: media.name || `photo-${messageId}.jpg`,
          }),
        }
      : {
          fileId,
          words: t('Tap to load again'),
          tap: Message.ClickedLoadAgain({
            accountId,
            fileId,
            mime: 'image/jpeg',
          }),
        }
}

// What is shown in the frame that opens the viewer takes no press itself: the
// picture and the ring of its download change places as it comes, and a press
// on one that is gone when it is let go of is no click.
const PRESS_FRAME = '*:pointer-events-none'

/** Photo, video and GIF: edge to edge in the bubble; a click opens the viewer. */
const visual = (
  model: Model,
  chatId: string,
  line: ChatLine,
  media: Media,
  h: Html.H<Message>,
  // In an album: the cell's width-to-height ratio in its row.
  cell?: number,
) => {
  const { full, image, blurred } = stillOf(model, media)
  const messageId = line.id ?? ''
  const givenUp = givenUpPhoto(model, media, messageId)
  // A GIF still on its way up is a GIF file; Telegram's copy is an MP4.
  const shown =
    media.kind === 'animation' &&
    full !== undefined &&
    media.mime !== 'image/gif'
      ? loopVideo(full, 'cover', h, loaded(model, media.thumbFileId))
      : media.kind === 'animation' && full !== undefined
        ? stillImage(full, false, media.caption || 'GIF', 'cover', h)
        : media.kind === 'video' && image === undefined && full !== undefined
          ? videoFrame(full, h)
          : stillImage(image, blurred, media.caption || media.kind, 'cover', h)
  return h.div
    .class(
      cell === undefined
        ? 'tg-media-wrap relative'
        : 'tg-album-cell relative min-w-0',
    )
    .style(
      cell === undefined
        ? {}
        : { flex: `${cell} 1 0%`, aspectRatio: `${cell}` },
    )
    .children(
      h.div
        .class(
          cell === undefined
            ? `tg-media-clickable ${PRESS_FRAME} ${BOX} cursor-pointer rounded-tg-media bg-[rgba(0,0,0,0.08)]`
            : `tg-media-clickable ${PRESS_FRAME} relative size-full cursor-pointer overflow-hidden bg-[rgba(0,0,0,0.08)]`,
        )
        .style(cell === undefined ? boxSize(media) : {})
        .attrs({
          role: 'button',
          tabindex: '0',
          'aria-label':
            media.kind === 'video'
              ? t('Play video')
              : media.kind === 'animation'
                ? t('Open GIF')
                : givenUp === undefined
                  ? t('Open photo')
                  : givenUp.words,
        })
        .on(
          'click',
          givenUp === undefined
            ? Message.ClickedViewMedia({ chatId, messageId })
            : givenUp.tap,
        )
        .children(
          shown,
          givenUp === undefined
            ? null
            : h.div
                .key('load-again')
                .class(CENTER)
                .onMount(watchFailed(model.selectedAccountId, givenUp.fileId))
                .children(h.span.class(LOAD_AGAIN).children(givenUp.words)),
          line.sending === true
            ? h.div
                .class(CENTER)
                .attrs({ role: 'status', 'aria-label': t('Sending') })
                .children(transfer(model, media.fileId, 'media', h))
            : media.kind === 'video'
              ? h.div
                  .class(CENTER)
                  .children(h.span.class(TAP).children(playIcon(h)))
              : null,
          media.kind === 'photo' &&
            full === undefined &&
            loading(model, media.fileId)
            ? h.div
                .class(CENTER)
                .children(transfer(model, media.fileId, 'media', h))
            : null,
          media.kind === 'video' || media.kind === 'animation'
            ? h.span
                .class(`${BADGE} top-[8px] left-[8px]`)
                .children(
                  media.kind === 'animation'
                    ? t('GIF')
                    : durationLabel(media.duration),
                )
            : null,
        ),
      h.div.class(PILLS).children(secretPill(model, chatId, line, media, h)),
    )
}

// The progress ring's radius in a 240 px circle, inside its 4 px stroke.
const RING_RADIUS = 117
const RING_LENGTH = 2 * Math.PI * RING_RADIUS

/** The round video player, when it has this message. */
const roundPlayer = (model: Model, chatId: string, messageId: string) =>
  Option.getOrUndefined(
    Option.filter(
      model.roundVideo,
      player =>
        player.track.chatId === chatId && player.track.messageId === messageId,
    ),
  )

/** Whether the media viewer shows this message now. */
const inViewer = (model: Model, chatId: string, messageId: string) =>
  Option.exists(
    model.viewer,
    viewer => viewer.chatId === chatId && viewer.messageId === messageId,
  )

/**
 * A round video message's circle, as in Telegram: a tap in the middle plays
 * or pauses it with sound, a ring around it fills as it plays, and a tap or
 * drag on the ring seeks. In the thread, or bigger in the media viewer;
 * while the viewer has it, the thread's circle shows its still, so one
 * copy plays.
 */
const roundCircle = (
  model: Model,
  chatId: string,
  line: ChatLine,
  media: Media,
  place: 'thread' | 'viewer',
  h: Html.H<Message>,
) => {
  const { full, image, blurred } = stillOf(model, media)
  const track = trackOf(chatId, line, media)
  const player = roundPlayer(model, chatId, track.messageId)
  const playing = player?.playing === true
  const time = player?.time ?? 0
  const duration =
    player !== undefined && player.duration > 0
      ? player.duration
      : media.duration
  const progress = duration > 0 ? Math.min(1, time / duration) : 0
  // Once tapped, the video stays in the circle, paused or playing.
  const src =
    player !== undefined &&
    full !== undefined &&
    (place === 'viewer' || !inViewer(model, chatId, track.messageId))
      ? full
      : ''
  return (
    h.div
      .key(
        `${place === 'viewer' ? 'viewer-round' : 'round'}:${chatId}/${rowOf(model.messageRows, track.messageId)}`,
      )
      // A clip path, not a rounded corner with overflow: the latter leaves
      // a sliver of the video's square edge showing in Chrome. A drag on
      // the ring seeks instead of scrolling the thread.
      .class(
        place === 'viewer'
          ? `tg-viewer-round relative size-[min(80vw,62dvh)] cursor-pointer touch-none overflow-hidden rounded-full bg-black [clip-path:circle(50%)]`
          : `tg-media-round tg-media-clickable ${BOX} size-[240px] cursor-pointer touch-none rounded-full bg-transparent [clip-path:circle(50%)]`,
      )
      .attrs({
        role: 'button',
        tabindex: '0',
        'aria-label': playing
          ? t('Pause video message')
          : t('Play video message'),
        'data-playing': playing ? 'true' : 'false',
        'data-time': time.toFixed(1),
      })
      .onMount(
        PlayRoundVideo({
          src,
          playing,
          seekAt: player?.seekAt ?? 0,
          seekNonce: player?.seekNonce ?? 0,
          rate: model.playbackRate,
          startAt: time,
        }).pipe(
          Mount.map((event: RoundEvent) =>
            event.kind === 'toggle'
              ? Message.TappedRoundVideo({ track })
              : event.kind === 'seek'
                ? Message.SeekedRoundVideo({ track, fraction: event.fraction })
                : Message.ReportedRoundVideo({
                    track,
                    time: event.time,
                    duration: event.duration,
                    playing: event.playing,
                    ended: event.ended,
                  }),
          ),
        ),
      )
      .children(
        src === ''
          ? stillImage(image, blurred, t('Video message'), 'round', h)
          : h.video
              .key(`video:${src}`)
              .class(FILL.round)
              .attrs({ src, playsinline: '', preload: 'auto' })
              .prop('muted', false),
        player === undefined
          ? null
          : h.svg
              .attrs({
                class:
                  'pointer-events-none absolute inset-0 size-full -rotate-90',
                viewBox: '0 0 240 240',
                'aria-hidden': 'true',
              })
              .children(
                h.circle.attrs({
                  cx: '120',
                  cy: '120',
                  r: String(RING_RADIUS),
                  class: 'fill-none stroke-[rgba(255,255,255,0.28)] stroke-4',
                }),
                h.circle.attrs({
                  cx: '120',
                  cy: '120',
                  r: String(RING_RADIUS),
                  class:
                    'tg-round-ring-fill fill-none stroke-white stroke-4 [stroke-linecap:round] [transition:stroke-dashoffset_0.25s_linear]',
                  'stroke-dasharray': RING_LENGTH.toFixed(1),
                  'stroke-dashoffset': (RING_LENGTH * (1 - progress)).toFixed(
                    1,
                  ),
                }),
              ),
        playing
          ? null
          : h.div
              .class(CENTER)
              .children(
                line.sending === true ||
                  (player !== undefined && full === undefined)
                  ? transfer(model, media.fileId, 'media', h)
                  : h.span.class(TAP).children(playIcon(h)),
              ),
        // In the viewer the time and the controls are under the circle,
        // where its clip cannot cut them.
        place === 'viewer'
          ? null
          : h.span
              .class(`${BADGE} bottom-[12px] left-1/2 -translate-x-1/2`)
              .children(
                durationLabel(player === undefined ? duration : time),
                unplayedDot(line, media, h),
              ),
      )
  )
}

/** A round video message in the thread. */
const videoNote = (
  model: Model,
  chatId: string,
  line: ChatLine,
  media: Media,
  h: Html.H<Message>,
) =>
  h.div
    .class('tg-media-wrap relative')
    .children(
      roundCircle(model, chatId, line, media, 'thread', h),
      h.div.class(PILLS).children(secretPill(model, chatId, line, media, h)),
    )

// Steps of the viewer's seek bar for a round video.
const SEEK_STEPS = 1000

/**
 * A round video message full screen: its circle, and under it what the
 * circle would cut off: play or pause, the time, and a seek bar.
 */
const roundViewer = (
  model: Model,
  chatId: string,
  line: ChatLine,
  media: Media,
  h: Html.H<Message>,
) => {
  const track = trackOf(chatId, line, media)
  const player = roundPlayer(model, chatId, track.messageId)
  const playing = player?.playing === true
  const time = player?.time ?? 0
  const duration =
    player !== undefined && player.duration > 0
      ? player.duration
      : media.duration
  const progress = duration > 0 ? Math.min(1, time / duration) : 0
  return h.div.class('flex flex-col items-center gap-4').children(
    roundCircle(model, chatId, line, media, 'viewer', h),
    h.div
      .class(
        'tg-viewer-round-controls flex w-[min(80vw,62dvh)] items-center gap-3 rounded-tg-pill bg-[rgba(0,0,0,0.45)] px-2 py-1',
      )
      .attr('role', 'group')
      .attr('aria-label', t('Video message controls'))
      .children(
        h.button
          .class(
            'flex size-9 shrink-0 cursor-pointer items-center justify-center rounded-tg-round border-0 bg-transparent text-white hover:bg-white/15',
          )
          .attrs({
            type: 'button',
            'aria-label': playing ? t('Pause') : t('Play'),
          })
          .on('click', Message.TappedRoundVideo({ track }))
          .children(playing ? pauseIcon(h) : playBarIcon(h)),
        h.span
          .class('shrink-0 text-[13px] tabular-nums opacity-90')
          .children(`${durationLabel(time)} / ${durationLabel(duration)}`),
        h.input
          .class('min-w-0 flex-1 cursor-pointer accent-white')
          .attrs({
            type: 'range',
            min: '0',
            max: String(SEEK_STEPS),
            step: '1',
            'aria-label': t('Seek'),
          })
          .prop('value', String(Math.round(progress * SEEK_STEPS)))
          .on('input', ({ value }) =>
            Message.SeekedRoundVideo({
              track,
              fraction: Number(value) / SEEK_STEPS,
            }),
          ),
      ),
  )
}

/** A sticker: no bubble; video stickers loop. */
const sticker = (model: Model, media: Media, h: Html.H<Message>) => {
  const { full, image, blurred } = stillOf(model, media)
  // Telegram shows stickers at most 180 px, keeping their shape.
  const scale = Math.min(
    180 / Math.max(media.width, 1),
    180 / Math.max(media.height, 1),
    1,
  )
  const box = h.div
    .class(
      `tg-sticker ${BOX} rounded-tg-media bg-transparent [&:has([data-lottie=playing])>img]:invisible${media.setId === undefined ? '' : ' cursor-pointer'}`,
    )
    .style({
      width: `${Math.round(media.width > 0 ? media.width * scale : 180)}px`,
      height: `${Math.round(media.height > 0 ? media.height * scale : 180)}px`,
    })
  // A tap opens the sticker's pack, as in Telegram.
  return (
    media.setId === undefined
      ? box
      : box
          .attrs({
            role: 'button',
            tabindex: '0',
            'aria-label': t('Sticker {sticker}: open its pack', {
              sticker: media.name,
            }),
          })
          .on('click', Message.ClickedOpenPack({ setId: media.setId }))
  ).children(
    media.mime === 'video/webm' && full !== undefined
      ? loopVideo(full, 'contain', h, loaded(model, media.thumbFileId))
      : stillImage(image, blurred, media.name || t('Sticker'), 'contain', h),
    animatedSticker(model, media, h),
  )
}

/**
 * An animated (Lottie) sticker plays over its still once its TGS file is
 * here; the still hides when the animation draws.
 */
export const animatedSticker = (
  model: Model,
  media: { readonly fileId: number; readonly mime: string },
  h: Html.H<Message>,
) => {
  if (!isLottie(media.mime)) {
    return null
  }
  const src = loaded(model, media.fileId)
  return src === undefined
    ? null
    : h.div
        .key(`lottie:${src}`)
        .class('tg-lottie-box absolute inset-0 [&>svg]:size-full')
        .attr('aria-hidden', 'true')
        .onMount(
          PlayLottie({ src }).pipe(Mount.map(() => Message.CompletedQuietly())),
        )
}

// Waveform bars a voice note shows, and the height range they span.
const WAVE_BARS = 40
const WAVE_MIN_PX = 3
const WAVE_MAX_PX = 22

/** Resamples Telegram's 0–31 samples to `count` bars (the loudest wins). */
export const waveBars = (
  samples: ReadonlyArray<number>,
  count: number,
): ReadonlyArray<number> => {
  if (samples.length === 0) {
    // No waveform sent: a low, even line, as Telegram draws one.
    return Array.from({ length: count }, () => 2)
  }
  return Array.from({ length: count }, (_, bar) => {
    const from = Math.floor((bar * samples.length) / count)
    const to = Math.max(
      from + 1,
      Math.floor(((bar + 1) * samples.length) / count),
    )
    return Math.max(...samples.slice(from, to))
  })
}

const WAVE_BAR =
  'tg-wave-bar w-[3px] shrink-0 rounded-[2px] [transition:background-color_0.12s]'

const playGlyph = (h: Html.H<Message>) =>
  h.svg
    .attrs({
      viewBox: '0 0 24 24',
      'aria-hidden': 'true',
      width: '22',
      height: '22',
    })
    .children(h.path.attrs({ d: 'M8 5.5v13l11-6.5z', fill: 'currentColor' }))

const pauseGlyph = (h: Html.H<Message>) =>
  h.svg
    .attrs({
      viewBox: '0 0 24 24',
      'aria-hidden': 'true',
      width: '22',
      height: '22',
    })
    .children(
      h.path.attrs({
        d: 'M7 5h3.5v14H7zM13.5 5H17v14h-3.5z',
        fill: 'currentColor',
      }),
    )

/**
 * Telegram's dot by a voice or round video message nobody has played yet:
 * this account, for one it received; the other side, for one it sent.
 */
const unplayedDot = (line: ChatLine, media: Media, h: Html.H<Message>) =>
  (media.kind === 'voice' || media.kind === 'videoNote') &&
  media.listened !== true &&
  line.sending !== true &&
  line.id !== undefined
    ? h.span
        .class(
          'tg-unplayed ml-1.5 inline-block size-[6px] rounded-full bg-(--listen-accent,var(--tg-primary)) align-middle',
        )
        .attrs({ role: 'img', 'aria-label': t('Not played yet') })
    : null

/**
 * Voice note and audio file, as in Telegram: a round play/pause button, the
 * voice note's waveform (an audio file's progress bar) filling as it plays,
 * and the time. A tap on the waveform plays from there.
 */
export const listen = (
  model: Model,
  chatId: string,
  line: ChatLine,
  media: Media,
  h: Html.H<Message>,
) => {
  const voice = media.kind === 'voice'
  const track = trackOf(chatId, line, media)
  const active =
    model.audio._tag === 'Some' &&
    model.audio.value.track.chatId === chatId &&
    model.audio.value.track.messageId === track.messageId
      ? model.audio.value
      : undefined
  const playing = active?.playing === true
  const time = active?.time ?? 0
  const duration =
    active !== undefined && active.duration > 0
      ? active.duration
      : media.duration
  const progress = duration > 0 ? Math.min(1, time / duration) : 0
  const waiting = playing && loaded(model, media.fileId) === undefined
  const cover = loaded(model, media.thumbFileId)
  const seek = (fraction: number) =>
    Message.ClickedSeekAudio({ track, fraction })
  const bars = voice ? waveBars(media.waveform ?? [], WAVE_BARS) : []
  // The player's colours: Telegram's blue, its green in this account's own
  // messages, white on the night theme's violet.
  return h.div
    .class(
      `${voice ? 'tg-listen-voice' : ''} flex min-w-[240px] items-center gap-[10px] px-[2px] pt-[4px] [--listen-accent:var(--tg-primary)] [--listen-bar:rgba(51,144,236,0.35)] group-[.bubble-out]/bubble:[--listen-accent:#4fae4e] group-[.bubble-out]/bubble:[--listen-bar:rgba(79,174,78,0.38)] night:group-[.bubble-out]/bubble:[--listen-accent:#ffffff] night:group-[.bubble-out]/bubble:[--listen-bar:rgba(255,255,255,0.4)]`,
    )
    .attrs({
      'data-playing': playing ? 'true' : 'false',
      'data-time': time.toFixed(1),
    })
    .children(
      h.button
        .class(
          `flex size-[48px] shrink-0 cursor-pointer items-center justify-center rounded-tg-round border-0 bg-cover bg-center text-white [background-color:var(--listen-accent)] [transition:filter_0.15s] hover:brightness-[1.08] night:group-[.bubble-out]/bubble:text-tg-bubble-out [&_svg]:ml-px ${cover !== undefined && !voice ? '[&_svg]:[filter:drop-shadow(0_1px_2px_rgba(0,0,0,0.6))]' : ''}`,
        )
        .attrs({
          type: 'button',
          'aria-label': playing
            ? voice
              ? t('Pause voice message')
              : t('Pause audio')
            : voice
              ? t('Play voice message')
              : t('Play audio'),
        })
        .style(
          cover !== undefined && !voice
            ? { backgroundImage: `url("${cover}")` }
            : {},
        )
        .on('click', Message.ClickedPlayAudio({ track }))
        .children(
          waiting
            ? transfer(model, media.fileId, 'button', h)
            : playing
              ? pauseGlyph(h)
              : playGlyph(h),
        ),
      h.div.class('flex min-w-0 flex-1 flex-col gap-[3px]').children(
        voice
          ? null
          : h.div
              .class('truncate text-[14.5px] font-semibold')
              .children(media.name || t('Audio')),
        voice
          ? h.div
              .class('flex h-[24px] cursor-pointer items-end gap-[2px]')
              .attrs({
                role: 'slider',
                'aria-label': t('Voice message position'),
                'aria-valuemin': '0',
                'aria-valuemax': String(Math.round(duration)),
                'aria-valuenow': String(Math.round(time)),
              })
              .children(
                ...bars.map((value, bar) =>
                  h.span
                    .class(
                      (bar + 0.5) / bars.length <= progress
                        ? `${WAVE_BAR} tg-wave-played [background-color:var(--listen-accent)]`
                        : `${WAVE_BAR} [background-color:var(--listen-bar)]`,
                    )
                    .style({
                      height: `${Math.round(
                        WAVE_MIN_PX +
                          (value / 31) * (WAVE_MAX_PX - WAVE_MIN_PX),
                      )}px`,
                    })
                    .on('click', seek(bar / bars.length)),
                ),
              )
          : h.div
              .class(
                'relative mt-[6px] mb-[4px] h-[4px] cursor-pointer rounded-[2px] [background-color:var(--listen-bar)]',
              )
              .attrs({ role: 'slider', 'aria-label': t('Audio position') })
              .children(
                h.span
                  .class(
                    'absolute inset-y-0 left-0 rounded-[2px] [background-color:var(--listen-accent)]',
                  )
                  .style({ width: `${(progress * 100).toFixed(1)}%` }),
                ...Array.from({ length: 20 }, (_, part) =>
                  h.span
                    // A wide invisible hit area: the thin bar is easy to tap.
                    .class('absolute top-[-8px] h-[20px] w-[5%]')
                    .style({ left: `${part * 5}%` })
                    .on('click', seek(part / 20)),
                ),
              ),
        h.div.class(META).children(
          line.sending === true
            ? t('Sending…')
            : active !== undefined &&
                makingOf(model, media.fileId) !== undefined
              ? t('Getting it ready to play… {percent}%', {
                  percent: makingOf(model, media.fileId) ?? 0,
                })
              : active === undefined && doesNotSound(model, media.fileId)
                ? [
                    t("This file doesn't play here."),
                    opensElsewhere()
                      ? h.button
                          .class(
                            'ml-[6px] cursor-pointer border-0 bg-transparent p-0 font-semibold text-inherit underline',
                          )
                          .attrs({ type: 'button' })
                          .on(
                            'click',
                            Message.ClickedOpenElsewhere({
                              fileId: media.fileId,
                              mime: media.mime,
                              name: media.name || 'audio',
                            }),
                          )
                          .children(t('Open in another app'))
                      : null,
                  ]
                : active === undefined
                  ? [
                      durationLabel(duration),
                      voice || media.size <= 0 ? '' : sizeLabel(media.size),
                    ]
                      .filter(part => part !== '')
                      .join(' · ')
                  : `${durationLabel(time)} / ${durationLabel(duration)}`,
          unplayedDot(line, media, h),
        ),
      ),
      voice ? speechButton(model, chatId, line, 'voice', h) : null,
    )
}

const META = 'tg-media-meta text-[12.5px] text-tg-bubble-meta'

/** A document: icon, name, size, and Save once downloaded. */
export const file = (
  model: Model,
  media: Media,
  sending: boolean,
  h: Html.H<Message>,
) => {
  const full = loaded(model, media.fileId)
  const thumb = loaded(model, media.thumbFileId)
  const extension = media.name.includes('.')
    ? (media.name.split('.').pop()?.slice(0, 4) ?? '')
    : ''
  return h.div
    .class(
      'flex min-w-[220px] items-center gap-[10px] px-[2px] pt-[4px] pb-[2px]',
    )
    .children(
      h.button
        .class(
          'flex size-[46px] shrink-0 cursor-pointer items-center justify-center overflow-hidden rounded-tg-media border-0 bg-tg-primary text-[12px] font-bold text-tg-primary-text group-[.bubble-out]/bubble:bg-tg-bubble-meta',
        )
        .attrs({
          type: 'button',
          'aria-label': isPicked(media.fileId)
            ? media.name || t('File')
            : full === undefined
              ? t('Download {file}', { file: media.name })
              : t('Save {file}', { file: media.name }),
        })
        .on(
          'click',
          full === undefined
            ? Message.ClickedMedia({ fileId: media.fileId, mime: media.mime })
            : Message.ClickedSaveFile({
                fileId: media.fileId,
                name: media.name || 'file',
              }),
        )
        .children(
          thumb === undefined
            ? // Also while the desktop or Android app saves it to Downloads.
              sending ||
              loading(model, media.fileId) ||
              transferOf(model, media.fileId) !== undefined
              ? transfer(model, media.fileId, 'button', h)
              : full === undefined && !isPicked(media.fileId)
                ? '↓'
                : extension.toUpperCase() || t('FILE')
            : h.img
                .class('size-full rounded-tg-thumb object-cover')
                .attrs({ src: thumb, alt: '' }),
        ),
      h.div.class('min-w-0 flex-1').children(
        h.div
          .class('truncate text-[14px] font-medium')
          .children(media.name || t('File')),
        h.div.class(META).children(
          sending
            ? (transferLabel(model, media.fileId) ??
                `${sizeLabel(media.size)} · ${isPicked(media.fileId) ? t('Preparing…') : t('Sending…')}`)
            : failed(model, media.fileId)
              ? t('Download failed · tap to retry')
              : full === undefined
                ? (transferLabel(model, media.fileId) ?? sizeLabel(media.size))
                : t('{size} · tap to save', {
                    size: sizeLabel(media.size),
                  }),
        ),
      ),
    )
}

const FILE_ROW =
  'flex min-w-[220px] items-center gap-[10px] px-[2px] pt-[4px] pb-[2px]'
const FILE_BUTTON =
  'flex size-[46px] shrink-0 cursor-pointer items-center justify-center overflow-hidden border-0 bg-tg-primary text-[12px] font-bold text-tg-primary-text group-[.bubble-out]/bubble:bg-tg-bubble-meta'

/** Saves a file that plays: there is no other press that would. */
const saveBeside = (media: Media, h: Html.H<Message>) =>
  h.button
    .class(
      'flex size-[36px] shrink-0 cursor-pointer items-center justify-center rounded-tg-round border-0 bg-transparent text-tg-primary hover:bg-tg-hover group-[.bubble-out]/bubble:text-tg-bubble-meta',
    )
    .attrs({
      type: 'button',
      'aria-label': t('Save {file}', { file: media.name || t('File') }),
    })
    .on(
      'click',
      Message.ClickedMedia({ fileId: media.fileId, mime: media.mime }),
    )
    .children(downloadIcon(h))

/**
 * A message's plain file. A video or music sent as one plays like the
 * network's own (playable.ts), and can be saved beside that. One whose type
 * and name say nothing is looked at when it is pressed, and plays if it can.
 */
export const fileOrPlayer = (
  model: Model,
  chatId: string,
  line: ChatLine,
  media: Media,
  h: Html.H<Message>,
  // In the chat's profile: its viewer steps through what the tab lists.
  profile = false,
): View.Input<Message> => {
  const sending = line.sending === true || isPicked(media.fileId)
  const messageId = line.id
  const played = playedMedia(model, media)
  if (sending || messageId === undefined || media.destroyed === true) {
    return file(model, media, sending, h)
  }
  if (played.kind === 'audio') {
    return h.div
      .class('flex items-center gap-[4px]')
      .children(
        h.div
          .class('min-w-0 flex-1')
          .children(
            listen(model, chatId, { ...line, media: played }, played, h),
          ),
        saveBeside(media, h),
      )
  }
  const looking = isLookedAt(model, media.fileId)
  const gif = played.kind === 'animation'
  const video = played.kind === 'video' || gif
  if (!video && !looking && (isOther(model, media) || !mayPlay(media))) {
    return file(model, media, sending, h)
  }
  const thumb = loaded(model, media.thumbFileId)
  return h.div.class(FILE_ROW).children(
    h.button
      .class(
        `${FILE_BUTTON} ${video ? 'rounded-tg-round bg-cover bg-center [&_svg]:ml-px' : 'rounded-tg-media'}`,
      )
      .attrs({
        type: 'button',
        'aria-label': gif
          ? t('Open GIF')
          : video
            ? t('Play video')
            : t('Open {file}', { file: media.name || t('File') }),
      })
      .style(thumb === undefined ? {} : { backgroundImage: `url("${thumb}")` })
      .on(
        'click',
        !video
          ? Message.ClickedUnknownFile({
              chatId,
              messageId,
              fileId: media.fileId,
              mime: media.mime,
            })
          : profile
            ? Message.ClickedProfileMedia({ messageId })
            : Message.ClickedViewMedia({ chatId, messageId }),
      )
      .children(
        video
          ? playGlyph(h)
          : looking || transferOf(model, media.fileId) !== undefined
            ? transfer(model, media.fileId, 'button', h)
            : '↓',
      ),
    h.div
      .class('min-w-0 flex-1')
      .children(
        h.div
          .class('truncate text-[14px] font-medium')
          .children(media.name || (video ? t('Video') : t('File'))),
        h.div
          .class(META)
          .children(
            failed(model, media.fileId) && !video
              ? t('Download failed · tap to retry')
              : (transferLabel(model, media.fileId) ?? sizeLabel(media.size)),
          ),
      ),
    video ? saveBeside(media, h) : null,
  )
}

/** How a media message is laid out in the thread. */
export type MediaLayout = 'visual' | 'bare' | 'row'

export const layoutOf = (line: ChatLine): MediaLayout => {
  switch (line.media?.kind) {
    case 'photo':
    case 'video':
    case 'animation':
      return 'visual'
    case 'sticker':
    case 'videoNote':
      return line.text === '' ? 'bare' : 'visual'
    default:
      return 'row'
  }
}

/** How a media message's bubble holds it (see `bubbleClass`). */
export const mediaLayout = (line: ChatLine): BubbleLayout => {
  switch (layoutOf(line)) {
    case 'bare':
      return 'bare'
    case 'visual':
      return line.text === '' ? 'visual-only' : 'visual'
    case 'row':
      return 'row'
  }
}

// Under a player or file; under media filling a bubble, padded as text is
// and never wider than the media: the bubble is the photo's width, as in
// Telegram, and a long caption wraps under it.
const CAPTION =
  'group-[.tg-bubble-visual]/bubble:w-0 group-[.tg-bubble-visual]/bubble:min-w-[max(100%,12rem)] px-[4px] pt-[6px] whitespace-pre-wrap [overflow-wrap:anywhere] group-[.tg-bubble-visual]/bubble:py-[0.375rem] group-[.tg-bubble-visual]/bubble:pr-[0.5rem] group-[.tg-bubble-visual]/bubble:pl-[0.625rem]'

/**
 * A media message's bubble content. `time` is the bubble's time; over media
 * without a caption it sits on the media, as in Telegram.
 */
export const mediaBubble = (
  model: Model,
  chatId: string,
  line: ChatLine,
  time: View.Input<Message>,
  tail: View.Input<Message>,
  h: Html.H<Message>,
): ReadonlyArray<View.Input<Message>> => {
  const media = line.media
  if (media === undefined) {
    return []
  }
  const overlayTime = h.span
    .class(
      'pointer-events-none absolute right-[6px] bottom-[6px] z-2 rounded-tg-pill bg-[rgba(0,0,0,0.42)] px-[7px] py-[2px] [&_.bubble-time]:float-none [&_.bubble-time]:m-0 [&_.bubble-time]:text-white',
    )
    .children(time)
  switch (layoutOf(line)) {
    case 'bare':
      return media.kind === 'videoNote'
        ? [
            // The time stays on the circle, whatever is said under it.
            h.div
              .class('relative w-fit')
              .children(
                videoNote(model, chatId, line, media, h),
                speechButton(model, chatId, line, 'round', h),
                overlayTime,
              ),
            speechText(model, chatId, line, h),
          ]
        : [sticker(model, media, h), overlayTime]
    case 'visual':
      return line.text === ''
        ? [visual(model, chatId, line, media, h), overlayTime]
        : [
            visual(model, chatId, line, media, h),
            h.div
              .class(CAPTION)
              .children(
                ...richText(
                  line.text,
                  withLinks(line.text, line.entities),
                  customEmojiShown(model),
                  h,
                ),
                time,
              ),
          ]
    case 'row':
      return [
        media.kind === 'document'
          ? fileOrPlayer(model, chatId, line, media, h)
          : listen(model, chatId, line, media, h),
        speechText(model, chatId, line, h),
        media.secret && line.id !== undefined
          ? h.div
              .class('pt-[4px] pb-[2px]')
              .children(secretPill(model, chatId, line, media, h))
          : null,
        line.text === ''
          ? null
          : h.div
              .class(CAPTION)
              .children(
                ...richText(
                  line.text,
                  withLinks(line.text, line.entities),
                  customEmojiShown(model),
                  h,
                ),
              ),
        time,
        tail,
      ]
  }
}

/** An album's photo or video, sized by its row (see `threadView`). */
export const albumCell = (
  model: Model,
  chatId: string,
  line: ChatLine,
  ratio: number,
  h: Html.H<Message>,
) =>
  line.media === undefined
    ? null
    : visual(model, chatId, line, line.media, h, ratio)

/**
 * The media in a chat the viewer steps through: photos, videos, GIFs, and
 * round video messages opened full screen.
 */
export const viewerItems = (
  model: Model,
  chatId: string,
  // From the chat's profile: the photos and videos its tab lists.
  profile = false,
  // Someone's profile photos, or a post's media and words (stories.ts).
  gallery = false,
): ReadonlyArray<ChatLine> =>
  gallery
    ? Option.match(model.stories.gallery, {
        onNone: () => [],
        onSome: shown =>
          shown.chatId === chatId
            ? shown.items.filter(line => line.id !== undefined)
            : [],
      })
    : (profile
        ? Option.match(model.profile, {
            onNone: () => [],
            onSome: shown => (shown.chatId === chatId ? shown.items : []),
          })
        : withLinkItems(
            withOutgoing(model, chatId, faceFor(model.faces, chatId)),
          )
      )
        .map(line => playedLine(model, line))
        .filter(
          line =>
            line.id !== undefined &&
            (line.media?.kind === 'photo' ||
              line.media?.kind === 'video' ||
              line.media?.kind === 'animation' ||
              line.media?.kind === 'videoNote'),
        )

const viewerButton = (
  label: string,
  icon: View.Input<Message>,
  message: Message,
  size: 'top' | 'side',
  h: Html.H<Message>,
) =>
  // Keyed by its label: Save comes in before Show in chat once the full
  // photo loads, and would otherwise take Show in chat's node.
  h.button
    .key(label)
    .class(
      `flex cursor-pointer items-center justify-center rounded-tg-round border-0 bg-transparent text-white hover:bg-[rgba(255,255,255,0.12)] ${
        size === 'side' ? 'size-[56px]' : 'size-[44px]'
      }`,
    )
    .attrs({ type: 'button', 'aria-label': label, title: label })
    .on('click', message)
    .children(icon)

// The box the viewer's media fits in, set on the viewer: the whole width on
// a phone (the arrows sit over the media), room for the arrows from `md` up.
const VIEWER_BOX =
  '[--tg-viewer-h:calc(100dvh_-_120px)] [--tg-viewer-w:100vw] md:[--tg-viewer-w:calc(100vw_-_140px)]'

const VIEWER_MEDIA =
  'tg-viewer-media block max-h-(--tg-viewer-h) max-w-(--tg-viewer-w) select-none'

const VIEWER_SIDE = 'absolute top-1/2 z-2 -translate-y-1/2'

/**
 * The fullscreen media viewer, as in Telegram Web: the photo or video at
 * full size on a dark backdrop, with previous/next, save and close. Escape
 * and the arrow keys work too.
 */
export const mediaViewer = (whole: Model, h: Html.H<Message>) => {
  if (whole.viewer._tag === 'None') {
    return null
  }
  const { chatId, messageId } = whole.viewer.value
  const model = ofAccount(whole, chatId)
  const gallery = whole.viewer.value.gallery === true
  const items = viewerItems(
    model,
    chatId,
    whole.viewer.value.profile === true,
    gallery,
  )
  const index = items.findIndex(line => line.id === messageId)
  const line = items[index]
  const media = line?.media
  // A post's words alone, in a post opened from a profile.
  if (line !== undefined && media === undefined && gallery) {
    return galleryText(model, line, index, items.length, h)
  }
  if (line === undefined || media === undefined) {
    return null
  }
  const link = gallery
    ? Option.getOrUndefined(model.stories.gallery)?.link
    : undefined
  // A video may show in another size than its own (videoSizes.ts).
  const sizes =
    media.kind === 'video' && !gallery ? sizesOf(model, messageId) : undefined
  const fileId = sizes?.chosen ?? media.fileId
  const { full, image, blurred } = stillOf(model, { ...media, fileId })
  const making = makingOf(model, fileId)
  const save = Message.ClickedSaveFile({
    fileId,
    name:
      media.name ||
      `${media.kind}-${messageId}.${media.kind === 'photo' ? 'jpg' : 'mp4'}`,
  })
  const content =
    media.kind === 'videoNote'
      ? roundViewer(model, chatId, line, media, h)
      : media.kind === 'photo'
        ? (full ?? image) === undefined
          ? null
          : h.img
              .class(
                full === undefined && blurred
                  ? `${VIEWER_MEDIA} object-contain ${BLUR}`
                  : `${VIEWER_MEDIA} object-contain`,
              )
              .attrs({
                src: full ?? image ?? '',
                alt: media.caption || t('Photo'),
                draggable: 'false',
              })
        : full !== undefined
          ? media.kind === 'animation' && media.mime === 'image/gif'
            ? // No <video> but WebKitGTK's plays a GIF file.
              h.img
                .key(`viewer:${full}`)
                .class(`${VIEWER_MEDIA} object-contain`)
                .attrs({
                  src: full,
                  alt: media.caption || t('GIF'),
                  draggable: 'false',
                })
            : media.kind === 'animation'
              ? h.video
                  // By its file alone: a message just sent gets another id.
                  .key(`viewer:${full}`)
                  .class(`${VIEWER_MEDIA} object-contain`)
                  .attrs({
                    src: full,
                    autoplay: '',
                    ...looping(),
                    playsinline: '',
                  })
                  .prop('muted', silent().muted)
                  .prop('volume', silent().volume)
              : // The viewer's own player: its timeline moves the picture
                // while it is dragged, as Telegram's does (a WebView's native
                // one shows the frame only once the handle is let go).
                h.div
                  .key(`viewer:${full}`)
                  .class('flex')
                  .onMount(
                    ViewerVideo({
                      src: full,
                      rate: model.playbackRate,
                      ...(making === undefined ? {} : { making }),
                      ...(opensElsewhere() ? { opens: true } : {}),
                      ...(sizes?.from === undefined
                        ? {}
                        : { from: sizes.from }),
                    }).pipe(
                      Mount.map((event: ViewerVideoEvent) =>
                        event.kind === 'playing'
                          ? Message.PlayedViewerVideo()
                          : event.kind === 'failed'
                            ? Message.FailedToPlay({ fileId, mime: media.mime })
                            : event.kind === 'save'
                              ? save
                              : event.kind === 'open'
                                ? Message.ClickedOpenElsewhere({
                                    fileId,
                                    mime: media.mime,
                                    name: media.name || 'video',
                                  })
                                : Message.CompletedQuietly(),
                      ),
                    ),
                  )
          : image === undefined
            ? null
            : h.img
                .class(
                  blurred
                    ? `${VIEWER_MEDIA} tg-viewer-still h-auto object-cover ${BLUR}`
                    : `${VIEWER_MEDIA} tg-viewer-still h-auto object-cover`,
                )
                .attrs({
                  src: image,
                  alt: media.caption || t('Video'),
                  draggable: 'false',
                })
                // The preview is small; shown at the video's own size it
                // holds the place the video will take.
                .style({
                  width: `min(var(--tg-viewer-w), ${media.width > 0 ? media.width : 960}px)`,
                  aspectRatio: `${media.width > 0 ? media.width : 16} / ${media.height > 0 ? media.height : 9}`,
                })
  // It could not be loaded: the same words as for one the player cannot play.
  const unloaded = media.kind !== 'photo' && failed(model, fileId)
  const givenUp = givenUpPhoto(model, { ...media, fileId }, messageId)
  const plainStage = h.div.class(
    'tg-viewer-stage relative z-1 flex max-h-(--tg-viewer-h) max-w-(--tg-viewer-w) items-center justify-center overflow-hidden',
  )
  // A photo zooms in its own stage (a pinch, a double tap, Ctrl and the
  // wheel), as in Telegram; the page itself does not zoom, so nothing
  // stays zoomed when the viewer closes.
  const stage =
    media.kind === 'photo'
      ? plainStage.onMount(
          ZoomPhoto({ id: messageId }).pipe(
            Mount.map(() => Message.CompletedQuietly()),
          ),
        )
      : plainStage
  return h.div
    .class(
      `fixed inset-0 z-100 flex items-center justify-center bg-[rgba(0,0,0,0.92)] text-white ${VIEWER_BOX}`,
    )
    .attrs({
      role: 'dialog',
      'aria-modal': 'true',
      'aria-label': t('Media viewer'),
    })
    .children(
      h.button
        .class('absolute inset-0 cursor-default border-0 bg-transparent')
        .attrs({
          type: 'button',
          'aria-label': t('Close viewer'),
          tabindex: '-1',
        })
        .on('click', Message.ClosedViewer()),
      h.div
        .class(
          'absolute inset-x-0 top-0 z-2 flex items-center gap-[4px] bg-[linear-gradient(rgba(0,0,0,0.55),transparent)] px-[14px] py-[10px]',
        )
        .children(
          h.span.class('tg-viewer-count text-[14px] opacity-85').children(
            t('{number} of {count}', {
              number: index + 1,
              count: items.length,
            }),
          ),
          h.span.class('flex-1'),
          sizeButtons(sizes, fileId, h),
          full === undefined
            ? null
            : viewerButton(t('Save'), downloadIcon(h), save, 'top', h),
          // Where it was sent: the chat, at its message (from the chat's
          // profile too), as Telegram's "Show in chat". A profile photo or
          // a post is in no chat; a post's link can be sent to one.
          gallery
            ? null
            : viewerButton(
                t('Show in chat'),
                showInChatIcon(h),
                Message.ClickedFoundMessage({ chatId, messageId }),
                'top',
                h,
              ),
          link === undefined
            ? null
            : viewerButton(
                t('Send to chat'),
                forwardIcon(h),
                Message.ClickedSendLink(),
                'top',
                h,
              ),
          viewerButton(
            t('Close'),
            closeIcon(h),
            Message.ClosedViewer(),
            'top',
            h,
          ),
        ),
      stage.children(
        content,
        full === undefined &&
          !unloaded &&
          (media.kind !== 'photo' || loading(model, fileId))
          ? h.div.class(CENTER).children(transfer(model, fileId, 'viewer', h))
          : null,
      ),
      givenUp === undefined
        ? null
        : h.div
            .key('load-again')
            .class(`${CENTER} pointer-events-none z-2`)
            .onMount(watchFailed(model.selectedAccountId, givenUp.fileId))
            .children(
              h.span
                .class('pointer-events-auto flex')
                .children(loadAgain(givenUp.words, givenUp.tap, h)),
            ),
      unloaded
        ? h.div
            .class(`${NOTE} z-2`)
            .attrs({ role: 'alert' })
            .children(
              h.span.children(t(NOTE_WORDS)),
              h.button
                .class(NOTE_BUTTON)
                .attrs({ type: 'button' })
                .on('click', save)
                .children(t(NOTE_SAVE)),
            )
        : null,
      index > 0
        ? h.div
            .class(`${VIEWER_SIDE} left-[12px]`)
            .children(
              viewerButton(
                t('Previous'),
                previousIcon(h),
                Message.SteppedViewer({ step: -1 }),
                'side',
                h,
              ),
            )
        : null,
      index < items.length - 1
        ? h.div
            .class(`${VIEWER_SIDE} right-[12px]`)
            .children(
              viewerButton(
                t('Next##picture'),
                nextIcon(h),
                Message.SteppedViewer({ step: 1 }),
                'side',
                h,
              ),
            )
        : null,
      media.caption === ''
        ? null
        : h.div
            .class(
              'absolute bottom-[18px] left-1/2 z-2 w-max max-w-[min(640px,calc(100vw_-_2rem))] -translate-x-1/2 rounded-tg-media bg-[rgba(0,0,0,0.5)] px-[14px] py-[8px] text-center text-[15px]',
            )
            .children(media.caption),
    )
}

/**
 * A post's words alone, in the viewer that opened the post (stories.ts):
 * on a card, with the same buttons as its photos'.
 */
const galleryText = (
  model: Model,
  line: ChatLine,
  index: number,
  count: number,
  h: Html.H<Message>,
) => {
  const link = Option.getOrUndefined(model.stories.gallery)?.link
  return h.div
    .class(
      `fixed inset-0 z-100 flex items-center justify-center bg-[rgba(0,0,0,0.92)] text-white ${VIEWER_BOX}`,
    )
    .attrs({
      role: 'dialog',
      'aria-modal': 'true',
      'aria-label': t('Media viewer'),
    })
    .children(
      h.button
        .class('absolute inset-0 cursor-default border-0 bg-transparent')
        .attrs({
          type: 'button',
          'aria-label': t('Close viewer'),
          tabindex: '-1',
        })
        .on('click', Message.ClosedViewer()),
      h.div
        .class(
          'absolute inset-x-0 top-0 z-2 flex items-center gap-[4px] px-[14px] py-[10px]',
        )
        .children(
          h.span
            .class('tg-viewer-count text-[14px] opacity-85')
            .children(t('{number} of {count}', { number: index + 1, count })),
          h.span.class('flex-1'),
          link === undefined
            ? null
            : viewerButton(
                t('Send to chat'),
                forwardIcon(h),
                Message.ClickedSendLink(),
                'top',
                h,
              ),
          viewerButton(
            t('Close'),
            closeIcon(h),
            Message.ClosedViewer(),
            'top',
            h,
          ),
        ),
      h.div
        .class(
          'tg-viewer-text relative z-1 max-w-[min(36rem,calc(100vw_-_2rem))] rounded-[14px] bg-tg-card px-6 py-5 text-[17px] whitespace-pre-wrap text-tg-text',
        )
        .children(...emojiText(line.text, h)),
      index > 0
        ? h.div
            .class(`${VIEWER_SIDE} left-[12px]`)
            .children(
              viewerButton(
                t('Previous'),
                previousIcon(h),
                Message.SteppedViewer({ step: -1 }),
                'side',
                h,
              ),
            )
        : null,
      index < count - 1
        ? h.div
            .class(`${VIEWER_SIDE} right-[12px]`)
            .children(
              viewerButton(
                t('Next##picture'),
                nextIcon(h),
                Message.SteppedViewer({ step: 1 }),
                'side',
                h,
              ),
            )
        : null,
    )
}
