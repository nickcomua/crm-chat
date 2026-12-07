import { Mount, type View } from 'effect/ui'
import type { Html } from 'effect/ui/html'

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
import type { Chat } from './generated/core'
import type { Model } from './main'
import { Message } from './message'
import { PlayRoundVideo, type RoundEvent } from './roundVideo'

/** A downloaded file's object URL; undefined while loading or missing. */
const loaded = (
  model: Model,
  fileId: number | undefined,
): string | undefined => {
  if (fileId === undefined) {
    return undefined
  }
  const url = model.files[fileKey(model.selectedAccountId, fileId)]
  return url === undefined || url === '' || url === 'failed' ? undefined : url
}

const loading = (model: Model, fileId: number): boolean =>
  model.files[fileKey(model.selectedAccountId, fileId)] === ''

const failed = (model: Model, fileId: number): boolean =>
  model.files[fileKey(model.selectedAccountId, fileId)] === 'failed'

const miniUrl = (mini: string | undefined): string | undefined =>
  mini === undefined ? undefined : `data:image/jpeg;base64,${mini}`

/** A chat's round avatar: its photo, a blurred inline preview, or its letter. */
export const avatar = (
  model: Model,
  chat: Chat,
  sizeClass: string,
  h: Html.H<Message>,
) => {
  const face = faceFor(model.faces, chat.id)
  const photo = loaded(model, face.photo)
  const blur = photo === undefined ? miniUrl(face.mini) : undefined
  const image = photo ?? blur
  return h.div
    .class(
      `tg-avatar flex ${sizeClass} shrink-0 items-center justify-center overflow-hidden rounded-full font-medium text-white ${tintFor(chat.kind)}`,
    )
    .children(
      image === undefined
        ? markFor(chat.title)
        : h.img
            .class(
              blur === undefined
                ? 'size-full object-cover'
                : 'tg-blur size-full object-cover',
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
  h.span.class('tg-media-play').attr('aria-hidden', 'true').children('▶')

const spinner = (h: Html.H<Message>) =>
  h.span
    .class('tg-media-spinner')
    .attr('role', 'status')
    .attr('aria-label', 'Loading')

/** A file's transfer, while TDLib moves it: bytes done of total. */
const transferOf = (model: Model, fileId: number) => {
  const transfer = model.transfers[fileKey(model.selectedAccountId, fileId)]
  return transfer === undefined || transfer.total <= 0 ? undefined : transfer
}

// The ring is a 44 px circle; its stroke runs round the 19 px radius.
const PROGRESS_RADIUS = 19
const PROGRESS_LENGTH = 2 * Math.PI * PROGRESS_RADIUS

/**
 * How far a big file has come up or down, as Telegram shows it: a ring that
 * fills, with the percentage. A spinner until TDLib reports the first bytes.
 */
const transfer = (model: Model, fileId: number, h: Html.H<Message>) => {
  const moving = transferOf(model, fileId)
  if (moving === undefined) {
    return spinner(h)
  }
  const fraction = Math.min(1, moving.done / moving.total)
  const percent = Math.round(fraction * 100)
  return h.span
    .class('tg-progress')
    .attrs({
      role: 'progressbar',
      'aria-label': moving.upload ? 'Uploading' : 'Downloading',
      'aria-valuemin': '0',
      'aria-valuemax': '100',
      'aria-valuenow': String(percent),
    })
    .children(
      h.svg
        .attrs({
          viewBox: '0 0 44 44',
          width: '44',
          height: '44',
          'aria-hidden': 'true',
        })
        .children(
          h.circle.attrs({
            cx: '22',
            cy: '22',
            r: String(PROGRESS_RADIUS),
            class: 'tg-progress-track',
          }),
          h.circle.attrs({
            cx: '22',
            cy: '22',
            r: String(PROGRESS_RADIUS),
            class: 'tg-progress-fill',
            'stroke-dasharray': PROGRESS_LENGTH.toFixed(1),
            'stroke-dashoffset': (PROGRESS_LENGTH * (1 - fraction)).toFixed(1),
          }),
        ),
      h.span.class('tg-progress-label').children(`${percent}%`),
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
      .class('tg-secret tg-secret-gone')
      .children('🔥 Deleted in Telegram · kept here')
  }
  const left = secondsLeft(model, chatId, messageId)
  if (left !== undefined) {
    return h.span
      .class('tg-secret tg-secret-running')
      .attr('role', 'timer')
      .children(left > 0 ? `🔥 ${left}s` : '🔥 Destroying…')
  }
  if ((media.destruct?.left ?? 0) > 0) {
    return h.span
      .class('tg-secret tg-secret-running')
      .children('🔥 Timer running')
  }
  const after = media.destruct?.after ?? 0
  return h.button
    .class('tg-secret tg-secret-open')
    .attrs({
      type: 'button',
      title: 'Opens it in Telegram, which starts its self-destruct timer',
    })
    .on('click', Message.ClickedOpenSecret({ chatId, messageId }))
    .children(after > 0 ? `🔥 Open · ${after}s timer` : '🔥 Open · view once')
}

/** What a visual media box shows before (or instead of) its full file. */
const stillOf = (model: Model, media: Media) => {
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
  h: Html.H<Message>,
) =>
  image === undefined
    ? null
    : h.img
        .class(blurred ? 'tg-blur tg-media-fill' : 'tg-media-fill')
        .attrs({ src: image, alt, draggable: 'false' })

/** A looping, muted video: GIFs and video stickers. */
const loopVideo = (src: string, h: Html.H<Message>) =>
  h.video
    .class('tg-media-fill')
    .attrs({ src, autoplay: '', loop: '', playsinline: '' })
    // The property, not the attribute, is what lets autoplay start.
    .prop('muted', true)

/** Photo, video and GIF: edge to edge in the bubble; a click opens the viewer. */
const visual = (
  model: Model,
  chatId: string,
  line: ChatLine,
  media: Media,
  h: Html.H<Message>,
) => {
  const { full, image, blurred } = stillOf(model, media)
  const messageId = line.id ?? ''
  // A GIF still on its way up is a GIF file; Telegram's copy is an MP4.
  const shown =
    media.kind === 'animation' &&
    full !== undefined &&
    media.mime !== 'image/gif'
      ? loopVideo(full, h)
      : media.kind === 'animation' && full !== undefined
        ? stillImage(full, false, media.caption || 'GIF', h)
        : stillImage(image, blurred, media.caption || media.kind, h)
  return h.div.class('tg-media-wrap').children(
    h.div
      .class('tg-media tg-media-clickable')
      .style(boxSize(media))
      .attrs({
        role: 'button',
        tabindex: '0',
        'aria-label':
          media.kind === 'video'
            ? 'Play video'
            : media.kind === 'animation'
              ? 'Open GIF'
              : 'Open photo',
      })
      .on('click', Message.ClickedViewMedia({ chatId, messageId }))
      .children(
        shown,
        line.sending === true
          ? h.div
              .class('tg-media-center')
              .attrs({ role: 'status', 'aria-label': 'Sending' })
              .children(
                h.span
                  .class('tg-media-tap')
                  .children(transfer(model, media.fileId, h)),
              )
          : media.kind === 'video'
            ? h.div
                .class('tg-media-center')
                .children(h.span.class('tg-media-tap').children(playIcon(h)))
            : null,
        media.kind === 'photo' &&
          full === undefined &&
          loading(model, media.fileId)
          ? h.div
              .class('tg-media-center')
              .children(transfer(model, media.fileId, h))
          : null,
        media.kind === 'video' || media.kind === 'animation'
          ? h.span
              .class('tg-media-badge')
              .children(
                media.kind === 'animation'
                  ? 'GIF'
                  : durationLabel(media.duration),
              )
          : null,
      ),
    h.div
      .class('tg-media-pills')
      .children(secretPill(model, chatId, line, media, h)),
  )
}

// The progress ring's radius in a 240 px circle, inside its 4 px stroke.
const RING_RADIUS = 117
const RING_LENGTH = 2 * Math.PI * RING_RADIUS

/**
 * A round video message, as in Telegram: a tap in the middle plays or
 * pauses it with sound, a ring around it fills as it plays, and a tap or
 * drag on the ring seeks.
 */
const videoNote = (
  model: Model,
  chatId: string,
  line: ChatLine,
  media: Media,
  h: Html.H<Message>,
) => {
  const { full, image, blurred } = stillOf(model, media)
  const track = {
    chatId,
    messageId: line.id ?? '',
    fileId: media.fileId,
    mime: media.mime,
    duration: media.duration,
  }
  const player =
    model.roundVideo._tag === 'Some' &&
    model.roundVideo.value.track.chatId === chatId &&
    model.roundVideo.value.track.messageId === track.messageId
      ? model.roundVideo.value
      : undefined
  const playing = player?.playing === true
  const time = player?.time ?? 0
  const duration =
    player !== undefined && player.duration > 0
      ? player.duration
      : media.duration
  const progress = duration > 0 ? Math.min(1, time / duration) : 0
  // Once tapped, the video stays in the circle, paused or playing.
  const src = player !== undefined && full !== undefined ? full : ''
  return h.div.class('tg-media-wrap').children(
    h.div
      .key(`round:${chatId}/${track.messageId}`)
      .class('tg-media tg-media-round tg-media-clickable')
      .attrs({
        role: 'button',
        tabindex: '0',
        'aria-label': playing ? 'Pause video message' : 'Play video message',
        'data-playing': playing ? 'true' : 'false',
        'data-time': time.toFixed(1),
      })
      .onMount(
        PlayRoundVideo({
          src,
          playing,
          seekAt: player?.seekAt ?? 0,
          seekNonce: player?.seekNonce ?? 0,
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
          ? stillImage(image, blurred, 'Video message', h)
          : h.video
              .class('tg-media-fill')
              .attrs({ src, playsinline: '', preload: 'auto' })
              .prop('muted', false),
        player === undefined
          ? null
          : h.svg
              .class('tg-round-ring')
              .attrs({ viewBox: '0 0 240 240', 'aria-hidden': 'true' })
              .children(
                h.circle.attrs({
                  cx: '120',
                  cy: '120',
                  r: String(RING_RADIUS),
                  class: 'tg-round-ring-track',
                }),
                h.circle.attrs({
                  cx: '120',
                  cy: '120',
                  r: String(RING_RADIUS),
                  class: 'tg-round-ring-fill',
                  'stroke-dasharray': RING_LENGTH.toFixed(1),
                  'stroke-dashoffset': (RING_LENGTH * (1 - progress)).toFixed(
                    1,
                  ),
                }),
              ),
        playing
          ? null
          : h.div
              .class('tg-media-center')
              .children(
                line.sending === true ||
                  (player !== undefined && full === undefined)
                  ? transfer(model, media.fileId, h)
                  : h.span.class('tg-media-tap').children(playIcon(h)),
              ),
        h.span
          .class('tg-media-badge tg-media-badge-bottom')
          .children(durationLabel(player === undefined ? duration : time)),
      ),
    h.div
      .class('tg-media-pills')
      .children(secretPill(model, chatId, line, media, h)),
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
  return h.div
    .class('tg-media tg-media-sticker')
    .style({
      width: `${Math.round(media.width > 0 ? media.width * scale : 180)}px`,
      height: `${Math.round(media.height > 0 ? media.height * scale : 180)}px`,
    })
    .children(
      media.mime === 'video/webm' && full !== undefined
        ? loopVideo(full, h)
        : stillImage(image, blurred, media.name || 'Sticker', h),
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
 * Voice note and audio file, as in Telegram: a round play/pause button, the
 * voice note's waveform (an audio file's progress bar) filling as it plays,
 * and the time. A tap on the waveform plays from there.
 */
const listen = (
  model: Model,
  chatId: string,
  line: ChatLine,
  media: Media,
  h: Html.H<Message>,
) => {
  const voice = media.kind === 'voice'
  const track = {
    chatId,
    messageId: line.id ?? '',
    fileId: media.fileId,
    mime: media.mime,
    duration: media.duration,
  }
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
  return h.div
    .class(`tg-listen ${voice ? 'tg-listen-voice' : 'tg-listen-audio'}`)
    .attrs({
      'data-playing': playing ? 'true' : 'false',
      'data-time': time.toFixed(1),
    })
    .children(
      h.button
        .class(
          `tg-listen-button${cover !== undefined && !voice ? ' tg-listen-cover' : ''}`,
        )
        .attrs({
          type: 'button',
          'aria-label': playing
            ? voice
              ? 'Pause voice message'
              : 'Pause audio'
            : voice
              ? 'Play voice message'
              : 'Play audio',
        })
        .style(
          cover !== undefined && !voice
            ? { backgroundImage: `url("${cover}")` }
            : {},
        )
        .on('click', Message.ClickedPlayAudio({ track }))
        .children(
          waiting
            ? transfer(model, media.fileId, h)
            : playing
              ? pauseGlyph(h)
              : playGlyph(h),
        ),
      h.div.class('tg-listen-body').children(
        voice
          ? null
          : h.div.class('tg-listen-title').children(media.name || 'Audio'),
        voice
          ? h.div
              .class('tg-wave')
              .attrs({
                role: 'slider',
                'aria-label': 'Voice message position',
                'aria-valuemin': '0',
                'aria-valuemax': String(Math.round(duration)),
                'aria-valuenow': String(Math.round(time)),
              })
              .children(
                ...bars.map((value, bar) =>
                  h.span
                    .class(
                      (bar + 0.5) / bars.length <= progress
                        ? 'tg-wave-bar tg-wave-played'
                        : 'tg-wave-bar',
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
              .class('tg-track')
              .attrs({ role: 'slider', 'aria-label': 'Audio position' })
              .children(
                h.span
                  .class('tg-track-fill')
                  .style({ width: `${(progress * 100).toFixed(1)}%` }),
                ...Array.from({ length: 20 }, (_, part) =>
                  h.span
                    .class('tg-track-hit')
                    .style({ left: `${part * 5}%` })
                    .on('click', seek(part / 20)),
                ),
              ),
        h.div
          .class('tg-media-meta')
          .children(
            line.sending === true
              ? 'Sending…'
              : active === undefined
                ? [
                    durationLabel(duration),
                    voice || media.size <= 0 ? '' : sizeLabel(media.size),
                  ]
                    .filter(part => part !== '')
                    .join(' · ')
                : `${durationLabel(time)} / ${durationLabel(duration)}`,
          ),
      ),
    )
}

/** A document: icon, name, size, and Save once downloaded. */
const file = (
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
  return h.div.class('tg-media-row').children(
    h.button
      .class('tg-file-icon')
      .attrs({
        type: 'button',
        'aria-label':
          full === undefined ? `Download ${media.name}` : `Save ${media.name}`,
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
          ? sending || loading(model, media.fileId)
            ? transfer(model, media.fileId, h)
            : full === undefined
              ? '↓'
              : extension.toUpperCase() || 'FILE'
          : h.img
              .class('size-full rounded-lg object-cover')
              .attrs({ src: thumb, alt: '' }),
      ),
    h.div
      .class('min-w-0 flex-1')
      .children(
        h.div
          .class('truncate text-[14px] font-medium')
          .children(media.name || 'File'),
        h.div
          .class('tg-media-meta')
          .children(
            sending
              ? (transferLabel(model, media.fileId) ??
                  `${sizeLabel(media.size)} · Sending…`)
              : failed(model, media.fileId)
                ? 'Download failed · tap to retry'
                : full === undefined
                  ? (transferLabel(model, media.fileId) ??
                    sizeLabel(media.size))
                  : `${sizeLabel(media.size)} · tap to save`,
          ),
      ),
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

/** The bubble class for a media message. */
export const mediaBubbleClass = (line: ChatLine, bubble: string): string => {
  switch (layoutOf(line)) {
    case 'bare':
      return `tg-bare ${line.mine ? 'tg-bare-out' : 'tg-bare-in'}`
    case 'visual':
      // Media is clipped to the bubble's rounded corners, so it has no tail.
      return `${bubble.replace(/tg-bubble-tail-(in|out)/, '')} tg-bubble-visual${line.text === '' ? ' tg-bubble-visual-only' : ''}`
    case 'row':
      return `${bubble} tg-bubble-row`
  }
}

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
  const overlayTime = h.span.class('tg-time-overlay').children(time)
  switch (layoutOf(line)) {
    case 'bare':
      return [
        media.kind === 'videoNote'
          ? videoNote(model, chatId, line, media, h)
          : sticker(model, media, h),
        overlayTime,
      ]
    case 'visual':
      return line.text === ''
        ? [visual(model, chatId, line, media, h), overlayTime]
        : [
            visual(model, chatId, line, media, h),
            h.div.class('tg-media-caption').children(line.text, time),
          ]
    case 'row':
      return [
        media.kind === 'document'
          ? file(model, media, line.sending === true, h)
          : listen(model, chatId, line, media, h),
        media.secret && line.id !== undefined
          ? h.div
              .class('tg-media-pills-row')
              .children(secretPill(model, chatId, line, media, h))
          : null,
        line.text === ''
          ? null
          : h.div.class('tg-media-caption').children(line.text),
        time,
        tail,
      ]
  }
}

/** The media in a chat the viewer steps through: photos, videos, GIFs. */
export const viewerItems = (
  model: Model,
  chatId: string,
): ReadonlyArray<ChatLine> =>
  faceFor(model.faces, chatId).lines.filter(
    line =>
      line.id !== undefined &&
      (line.media?.kind === 'photo' ||
        line.media?.kind === 'video' ||
        line.media?.kind === 'animation'),
  )

const viewerButton = (
  label: string,
  icon: string,
  message: Message,
  h: Html.H<Message>,
) =>
  h.button
    .class('tg-viewer-button')
    .attrs({ type: 'button', 'aria-label': label, title: label })
    .on('click', message)
    .children(icon)

/**
 * The fullscreen media viewer, as in Telegram Web: the photo or video at
 * full size on a dark backdrop, with previous/next, save and close. Escape
 * and the arrow keys work too.
 */
export const mediaViewer = (model: Model, h: Html.H<Message>) => {
  if (model.viewer._tag === 'None') {
    return null
  }
  const { chatId, messageId } = model.viewer.value
  const items = viewerItems(model, chatId)
  const index = items.findIndex(line => line.id === messageId)
  const line = items[index]
  const media = line?.media
  if (line === undefined || media === undefined) {
    return null
  }
  const { full, image, blurred } = stillOf(model, media)
  const content =
    media.kind === 'photo'
      ? h.img
          .class(
            full === undefined && blurred
              ? 'tg-viewer-media tg-blur'
              : 'tg-viewer-media',
          )
          .attrs({
            src: full ?? image ?? '',
            alt: media.caption || 'Photo',
            draggable: 'false',
          })
      : full !== undefined
        ? media.kind === 'animation'
          ? h.video
              .key(`viewer:${messageId}`)
              .class('tg-viewer-media')
              .attrs({ src: full, autoplay: '', loop: '', playsinline: '' })
              .prop('muted', true)
          : h.video
              .key(`viewer:${messageId}`)
              .class('tg-viewer-media')
              .attrs({ src: full, autoplay: '', controls: '', playsinline: '' })
        : image === undefined
          ? null
          : h.img
              .class(
                blurred
                  ? 'tg-viewer-media tg-viewer-still tg-blur'
                  : 'tg-viewer-media tg-viewer-still',
              )
              .attrs({
                src: image,
                alt: media.caption || 'Video',
                draggable: 'false',
              })
              // The preview is small; shown at the video's own size it
              // holds the place the video will take.
              .style({
                width: `min(calc(100vw - 140px), ${media.width > 0 ? media.width : 960}px)`,
                aspectRatio: `${media.width > 0 ? media.width : 16} / ${media.height > 0 ? media.height : 9}`,
              })
  return h.div
    .class('tg-viewer')
    .attrs({
      role: 'dialog',
      'aria-modal': 'true',
      'aria-label': 'Media viewer',
    })
    .children(
      h.button
        .class('tg-viewer-backdrop')
        .attrs({ type: 'button', 'aria-label': 'Close viewer', tabindex: '-1' })
        .on('click', Message.ClosedViewer()),
      h.div.class('tg-viewer-top').children(
        h.span
          .class('tg-viewer-count')
          .children(`${index + 1} of ${items.length}`),
        h.span.class('flex-1'),
        full === undefined
          ? null
          : viewerButton(
              'Save',
              '⤓',
              Message.ClickedSaveFile({
                fileId: media.fileId,
                name:
                  media.name ||
                  `${media.kind}-${messageId}.${media.kind === 'photo' ? 'jpg' : 'mp4'}`,
              }),
              h,
            ),
        viewerButton('Close', '✕', Message.ClosedViewer(), h),
      ),
      h.div
        .class('tg-viewer-stage')
        .children(
          content,
          full === undefined &&
            (media.kind !== 'photo' || loading(model, media.fileId))
            ? h.div
                .class('tg-media-center')
                .children(
                  h.span
                    .class('tg-viewer-progress')
                    .children(transfer(model, media.fileId, h)),
                )
            : null,
        ),
      index > 0
        ? h.div
            .class('tg-viewer-side tg-viewer-prev')
            .children(
              viewerButton(
                'Previous',
                '‹',
                Message.SteppedViewer({ step: -1 }),
                h,
              ),
            )
        : null,
      index < items.length - 1
        ? h.div
            .class('tg-viewer-side tg-viewer-next')
            .children(
              viewerButton('Next', '›', Message.SteppedViewer({ step: 1 }), h),
            )
        : null,
      media.caption === ''
        ? null
        : h.div.class('tg-viewer-caption').children(media.caption),
    )
}
