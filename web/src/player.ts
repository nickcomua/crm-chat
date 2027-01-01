/**
 * The page's media player, as Telegram's: one thing plays at a time (a
 * voice message, an audio file or a round video message), and a bar at the
 * top of the chat shows it wherever one is (telegram-tt's AudioPlayer):
 * play or pause, the previous and next track, the speed, close, and the
 * title, which goes to the message.
 */
import * as Option from 'effect/Option'
import type { View } from 'effect/ui'
import type { Html } from 'effect/ui/html'

import { type ChatLine, type Media, durationLabel, faceFor } from './chatFace'
import { calledIn } from './contactBook'
import {
  closeIcon,
  nextTrackIcon,
  pauseIcon,
  playIcon,
  previousTrackIcon,
} from './icons'
import { isSong, trackBeside } from './libraryUpdates'
import { withLinkItems } from './linkMedia'
import { type Model, isServerId } from './main'
import { type AudioTrack, Message } from './message'
import { networkOfChat } from './networks'
import { playedLine } from './playFiles'
import { emojiText } from './richText'
import { t } from './words'

/** The speeds the bar steps through, as Telegram's. */
export const PLAYBACK_RATES = [1, 1.5, 2] as const

/** A message's track: what plays, and what the bar says about it. */
export const trackOf = (
  chatId: string,
  line: ChatLine,
  media: Media,
): AudioTrack => ({
  chatId,
  messageId: line.id ?? '',
  fileId: media.fileId,
  mime: media.mime,
  duration: media.duration,
  kind:
    media.kind === 'audio'
      ? 'audio'
      : media.kind === 'videoNote'
        ? 'videoNote'
        : 'voice',
  title:
    media.kind === 'audio'
      ? media.name || t('Audio')
      : line.mine
        ? t('You')
        : (line.sender?.name ?? ''),
  ...(media.kind === 'audio' || line.mine || line.sender === undefined
    ? {}
    : { senderId: line.sender.id }),
})

/** What the bar calls it: a file's name, or its sender by their contact's. */
export const trackTitle = (
  model: Pick<Model, 'accounts' | 'addressBook'>,
  { chatId, senderId, title = '' }: AudioTrack,
): string =>
  senderId === undefined ? title : calledIn(model, chatId, senderId, title)

/**
 * The track after (step 1) or before (step -1) one in its chat, of its
 * sort: voice messages after a voice message, audio files after an audio
 * file, as Telegram plays them on. Round video messages play in their
 * circle in the thread, so they do not follow on.
 */
export const adjacentTrack = (
  model: Model,
  track: AudioTrack,
  step: number,
): AudioTrack | undefined => {
  if (track.kind === 'videoNote') {
    return undefined
  }
  // The music library's songs follow its queue.
  if (isSong(track)) {
    return trackBeside(model.library, track, step)
  }
  const kind = track.kind === 'audio' ? 'audio' : 'voice'
  const playableIn = (lines: ReadonlyArray<ChatLine>) =>
    lines
      .map(line => playedLine(model, line))
      .filter(
        line =>
          line.id !== undefined &&
          isServerId(line.id, networkOfChat(model, track.chatId)) &&
          line.media?.kind === kind,
      )
  // The thread's messages, oldest first; or, for a track played from the
  // chat's profile (its Voice or Music tab), the profile's, which come
  // newest first.
  const inThread = playableIn(
    withLinkItems(faceFor(model.faces, track.chatId).lines),
  )
  const profile = Option.getOrUndefined(model.profile)
  const playable = inThread.some(line => line.id === track.messageId)
    ? inThread
    : profile?.chatId === track.chatId
      ? [...playableIn(profile.items)].reverse()
      : inThread
  const index = playable.findIndex(line => line.id === track.messageId)
  const next = index < 0 || step === 0 ? undefined : playable[index + step]
  return next?.media === undefined
    ? undefined
    : trackOf(track.chatId, next, next.media)
}

/** What plays now, or was playing last: the audio or the round video. */
export const currentPlayer = (model: Model) =>
  Option.orElse(model.audio, () => model.roundVideo)

const BUTTON =
  'flex size-9 shrink-0 cursor-pointer items-center justify-center rounded-tg-round border-0 bg-transparent text-tg-primary hover:bg-tg-hover disabled:cursor-default disabled:opacity-35'

/** The kind of a track, as the bar says it. */
const kindLabel = (track: AudioTrack): string =>
  track.kind === 'audio'
    ? t('Audio')
    : track.kind === 'videoNote'
      ? t('Video message')
      : t('Voice message')

/**
 * The bar's place: always there (and empty while nothing plays), so the
 * bar coming and going does not move what follows it, which would remount
 * it (the composer's field among them).
 */
export const playerSlot = (model: Model, h: Html.H<Message>) =>
  h.div.class('tg-player-slot contents').children(playerBar(model, h))

/**
 * The bar over the chat while something plays or is paused: Telegram's
 * player. Its line along the bottom is how far the track has played, and
 * seeks where it is dragged.
 */
const playerBar = (model: Model, h: Html.H<Message>) => {
  const current = Option.getOrUndefined(currentPlayer(model))
  if (current === undefined) {
    return null
  }
  const { track } = current
  const chat = model.accounts
    .flatMap(account => account.chats)
    .find(known => known.id === track.chatId)
  const title = trackTitle(model, track) || chat?.title || kindLabel(track)
  const duration = current.duration > 0 ? current.duration : track.duration
  const progress = duration > 0 ? Math.min(1, current.time / duration) : 0
  const previous = adjacentTrack(model, track, -1)
  const next = adjacentTrack(model, track, 1)
  const stepButton = (
    step: number,
    label: string,
    icon: View.Input<Message>,
    enabled: boolean,
  ) =>
    h.button
      .class(BUTTON)
      .attrs({
        type: 'button',
        'aria-label': label,
        ...(enabled ? {} : { disabled: '' }),
      })
      .on('click', Message.ClickedPlayerStep({ step }))
      .children(icon)
  return h.div
    .class(
      'tg-player relative z-5 flex shrink-0 items-center gap-1 border-b border-tg-border bg-tg-panel px-2 py-1',
    )
    .attrs({ role: 'region', 'aria-label': t('Player') })
    .children(
      track.kind === 'videoNote'
        ? null
        : stepButton(
            -1,
            t('Previous track'),
            previousTrackIcon(h),
            previous !== undefined,
          ),
      h.button
        .class(BUTTON)
        .attrs({
          type: 'button',
          'aria-label': current.playing ? t('Pause') : t('Play'),
        })
        .on('click', Message.ClickedPlayerToggle())
        .children(current.playing ? pauseIcon(h) : playIcon(h)),
      track.kind === 'videoNote'
        ? null
        : stepButton(1, t('Next track'), nextTrackIcon(h), next !== undefined),
      h.button
        .class(
          'tg-player-title flex min-w-0 flex-1 cursor-pointer flex-col items-start border-0 bg-transparent px-1 text-left',
        )
        .attrs({ type: 'button', 'aria-label': t('Go to {title}', { title }) })
        .on('click', Message.ClickedPlayerTitle())
        .children(
          h.span
            .class('w-full truncate text-[14px] font-medium text-tg-text')
            .children(...emojiText(title, h)),
          h.span
            .class('w-full truncate text-[12.5px] text-tg-muted')
            .children(
              `${kindLabel(track)} · ${durationLabel(current.time)} / ${durationLabel(duration)}`,
            ),
        ),
      h.button
        .class(
          `${BUTTON} w-auto min-w-9 px-1.5 text-[13px] font-semibold ${model.playbackRate === 1 ? 'text-tg-muted' : ''}`,
        )
        .attrs({
          type: 'button',
          'aria-label': t('Playback speed {rate}×', {
            rate: model.playbackRate,
          }),
        })
        .on('click', Message.ClickedPlayerRate())
        .children(`${model.playbackRate}×`),
      h.button
        .class(`${BUTTON} text-tg-muted`)
        .attrs({ type: 'button', 'aria-label': t('Close player') })
        .on('click', Message.ClickedPlayerClose())
        .children(closeIcon(h)),
      // Along the bottom: how far it has played, and a handle to drag
      // (a finger on a phone too) that seeks as it moves.
      h.input
        .class(SEEK)
        .attrs({
          type: 'range',
          min: '0',
          max: String(SEEK_STEPS),
          step: '1',
          'aria-label': t('Seek'),
          'aria-valuetext': t('{at} of {length}', {
            at: durationLabel(current.time),
            length: durationLabel(duration),
          }),
        })
        .prop('value', String(Math.round(progress * SEEK_STEPS)))
        .style({ '--tg-seek': seekTrack(progress) })
        .on('input', ({ value }) => {
          const fraction = Number(value) / SEEK_STEPS
          return track.kind === 'videoNote'
            ? Message.SeekedRoundVideo({ track, fraction })
            : Message.ClickedSeekAudio({ track, fraction })
        }),
    )
}

// Steps of the bar's seek handle.
const SEEK_STEPS = 1000

/** The seek line: played in the accent colour, the rest in the border's. */
const seekTrack = (progress: number) => {
  const at = `${(progress * 100).toFixed(2)}%`
  return `linear-gradient(to right, var(--color-tg-primary) ${at}, var(--color-tg-border) ${at})`
}

// A thin line along the bar's bottom edge with a round handle, tall enough
// to take a finger; Chrome (and Android's WebView), WebKit and Firefox.
const SEEK = [
  'tg-player-seek absolute inset-x-0 -bottom-[7px] z-1 m-0 block h-4 w-full cursor-pointer touch-none appearance-none bg-transparent',
  '[&::-webkit-slider-runnable-track]:h-[3px] [&::-webkit-slider-runnable-track]:[background:var(--tg-seek)]',
  '[&::-webkit-slider-thumb]:-mt-[5px] [&::-webkit-slider-thumb]:size-3 [&::-webkit-slider-thumb]:appearance-none [&::-webkit-slider-thumb]:rounded-full [&::-webkit-slider-thumb]:bg-tg-primary',
  '[&::-moz-range-track]:h-[3px] [&::-moz-range-track]:[background:var(--tg-seek)]',
  '[&::-moz-range-thumb]:size-3 [&::-moz-range-thumb]:rounded-full [&::-moz-range-thumb]:border-0 [&::-moz-range-thumb]:bg-tg-primary',
].join(' ')
