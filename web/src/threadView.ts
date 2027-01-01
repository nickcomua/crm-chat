/**
 * The open chat's messages: their states (loading, failed, empty), rows
 * (an album of photos and videos is one row), and what a bubble carries
 * besides its text or media: the author in a group, "Forwarded from", the
 * replied message, edited and deleted marks, earlier texts, a translation,
 * and reactions. A message's context menu opens on a right click or a long
 * press; in selection mode a tap picks it.
 */
import * as Option from 'effect/Option'
import type { View } from 'effect/ui'
import type { Html } from 'effect/ui/html'
import { VirtualList } from 'effect/ui/kit'

import { ownLabel } from './accountLabels'
import { encryptedChat } from './accountTrouble'
import { readHere } from './articleView'
import { restoreOffer } from './backup'
import { aboutBot, buttonsUnder } from './bots'
import { bubbleClass, tailClass } from './bubble'
import { extrasView } from './cardsView'
import { turnOf } from './carriage'
import type { Carriage } from './carriageSchema'
import {
  type ChatFace,
  type ChatLine,
  type ForwardInfo,
  countdownKey,
  dayLabel,
  dayOf,
  faceFor,
  hasOlder,
  shortCount,
  shownText,
} from './chatFace'
import { calledIn, senderIn } from './contactBook'
import { contactsView } from './contactsView'
import { effectMark } from './effects'
import { onlyEmoji } from './emoji'
import { extrasAreIt } from './extrasSchema'
import type { Chat } from './generated/core'
import {
  checkIcon,
  checksIcon,
  downIcon,
  eyeIcon,
  firstIcon,
  forwardIcon,
  pinIcon,
  starIcon,
} from './icons'
import { linkMediaBlock } from './linkMediaView'
import { linkPreviewCard } from './linkPreviewView'
import { chatStyle } from './look'
import {
  type Model,
  customEmojiShown,
  isServerId,
  lineIn,
  loadedFile,
} from './main'
import { albumCell, mediaBubble, mediaLayout } from './mediaView'
import { Message } from './message'
import { type MessageRow, rowOf } from './messageRows'
import { canInChat, networkOfChat, selectedNetwork } from './networks'
import { ownSide } from './oneIndex'
import { ownWriter } from './oneIndex'
import { isOutgoing, withOutgoing } from './outgoing'
import { locationView } from './placesView'
import type { Poll } from './poll'
import { pollView } from './pollView'
import { customEmojiView, emojiText, richText } from './richText'
import { withLinks } from './textLinks'
import { WatchThread } from './threadWatch'
import { commentsBar } from './topicsView'
import { unseenButtons, unseenIds } from './unseen'
import type { Shown } from './unseenSchema'
import { whoButton, whoIn } from './whoButton'
import { t, tCount, told } from './words'

/** One row of the thread: a message, or an album sent together. */
export type Row = {
  readonly key: string
  readonly lines: ReadonlyArray<ChatLine>
}

const inAlbum = (line: ChatLine): boolean =>
  line.album !== undefined &&
  (line.media?.kind === 'photo' || line.media?.kind === 'video')

/**
 * Lines as rows: consecutive photos and videos of one album share one. A
 * message whose id changed keeps its row's key (messageRows.ts), unless
 * another row has it: the send it was taken for shows again after all.
 */
export const rowsOf = (
  lines: ReadonlyArray<ChatLine>,
  moved: ReadonlyArray<MessageRow> = [],
): Array<Row> => {
  const rows: Array<{ key: string; lines: Array<ChatLine> }> = []
  const named = new Map(moved.map(({ id, row }) => [id, row]))
  const taken = new Set(moved.length === 0 ? [] : lines.map(line => line.id))
  const keyOf = (id: string): string => {
    const row = named.get(id)
    if (row === undefined || taken.has(row)) {
      return id
    }
    taken.add(row)
    return row
  }
  lines.forEach((line, index) => {
    const last = rows.at(-1)
    const previous = last?.lines.at(-1)
    if (
      last !== undefined &&
      previous !== undefined &&
      inAlbum(line) &&
      inAlbum(previous) &&
      previous.album === line.album &&
      previous.mine === line.mine
    ) {
      last.lines.push(line)
      return
    }
    rows.push({
      key: line.id === undefined ? `#${index}` : keyOf(line.id),
      lines: [line],
    })
  })
  return rows
}

/**
 * How many photos each row of an album holds, as Telegram lays them out:
 * one wide on top of three, two side by side, rows of two and three.
 */
export const albumLayout = (count: number): Array<number> => {
  if (count <= 2) {
    return [count]
  }
  if (count === 3) {
    return [1, 2]
  }
  if (count === 4) {
    return [2, 2]
  }
  const rows: Array<number> = []
  let left = count
  while (left > 0) {
    // Threes, ending with two twos rather than a lone one.
    const take = left === 4 ? 2 : Math.min(3, left)
    rows.push(take)
    left -= take
  }
  return rows
}

/** A photo's shape in an album row, kept within sane bounds. */
const ratioOf = (line: ChatLine): number => {
  const media = line.media
  const ratio =
    media === undefined || media.width <= 0 || media.height <= 0
      ? 1
      : media.width / media.height
  return Math.min(2.4, Math.max(0.55, ratio))
}

/** A colour per author, as Telegram tints names in groups. */
const SENDER_COLORS = [
  'text-tg-name-1',
  'text-tg-name-2',
  'text-tg-name-3',
  'text-tg-name-4',
  'text-tg-name-5',
  'text-tg-name-6',
  'text-tg-name-7',
  'text-tg-name-8',
] as const

const senderColor = (id: string): string => {
  let hash = 0
  for (const character of id) {
    hash = (hash * 31 + character.charCodeAt(0)) | 0
  }
  return (
    SENDER_COLORS[Math.abs(hash) % SENDER_COLORS.length] ?? 'text-tg-primary'
  )
}

const isLastInGroup = (rows: ReadonlyArray<Row>, index: number): boolean => {
  const line = rows[index]?.lines[0]
  const next = rows[index + 1]?.lines[0]
  return (
    line !== undefined &&
    (next === undefined ||
      next.mine !== line.mine ||
      next.service !== undefined)
  )
}

const isFirstInGroup = (rows: ReadonlyArray<Row>, index: number): boolean => {
  const line = rows[index]?.lines[0]
  const previous = rows[index - 1]?.lines[0]
  return (
    line !== undefined &&
    (previous === undefined ||
      previous.service !== undefined ||
      previous.mine !== line.mine ||
      previous.sender?.id !== line.sender?.id)
  )
}

const messageTail = (mine: boolean, h: Html.H<Message>) =>
  h.span.attr('aria-hidden', 'true').class(tailClass(mine))

/** The bubble's time, with "edited" before it as Telegram writes it. */
/**
 * How far a message this account sent has got, as Telegram marks it by its
 * time: a spinner while it is on its way, one check once Telegram has it,
 * two once the other side has read it.
 */
/**
 * Whether the other side has read one of this account's messages.
 * `readOutbox` is written by `ReadMark` (`crates/core/src/preview.rs`):
 * Telegram's is the newest read message's id, as its ids are numbers in
 * sending order. A network whose ids carry no order (WhatsApp's `3EB0…`,
 * Messenger's random 64-bit numbers) gives `@` and the time, in Unix
 * seconds, up to which the other side has read. A bare number against an
 * id that is no number is a time too, as such marks were once written.
 */
export const isRead = (
  readOutbox: string | undefined,
  line: ChatLine,
): boolean => {
  if (readOutbox === undefined || line.id === undefined) {
    return false
  }
  const byTime = (until: string) =>
    line.date !== undefined && line.date > 0 && line.date <= Number(until)
  const time = /^@(\d+)$/.exec(readOutbox)
  if (time !== null) {
    return byTime(time[1] ?? '0')
  }
  if (!/^\d+$/.test(readOutbox)) {
    return false
  }
  return /^\d+$/.test(line.id)
    ? BigInt(line.id) <= BigInt(readOutbox)
    : byTime(readOutbox)
}

const asMine = new WeakMap<ChatLine, ChatLine>()

/**
 * What another own account wrote in a group stands on the own side, too
 * (docs/plans/own-accounts.md). Two of them alone in a chat keep their sides.
 * Only as it is drawn: what may be done with it goes by the open account.
 */
const onOwnSide = (
  model: Model,
  chatId: string,
  lines: ReadonlyArray<ChatLine>,
): ReadonlyArray<ChatLine> =>
  model.accounts.length < 2 || ownSide(model, chatId) !== undefined
    ? lines
    : lines.map(line => {
        if (
          line.mine ||
          ownWriter(model, chatId, line.sender?.id) === undefined
        ) {
          return line
        }
        const known = asMine.get(line)
        if (known !== undefined) {
          return known
        }
        const mine = { ...line, mine: true }
        asMine.set(line, mine)
        return mine
      })

/** The own account a message was written as, where it is not the open one. */
const otherWriter = (
  model: Model,
  chatId: string,
  line: ChatLine,
  h: Html.H<Message>,
) => {
  const account = ownWriter(model, chatId, line.sender?.id)
  return account === undefined
    ? null
    : h.div
        .class(
          'tg-own-writer truncate text-[14px] font-semibold text-tg-primary',
        )
        .children(ownLabel(model.accounts, account.id))
}

const deliveryMark = (
  model: Model,
  chatId: string,
  line: ChatLine,
  h: Html.H<Message>,
) => {
  if (
    !line.mine ||
    line.failed !== undefined ||
    line.deleted === true ||
    // How far another own account's message got, only that one is told.
    ownWriter(model, chatId, line.sender?.id) !== undefined
  ) {
    return null
  }
  if (
    line.sending === true ||
    line.id === undefined ||
    // Another picture is on its way into it (replaceMedia.ts).
    model.replacing.includes(`${chatId}/${line.id}`) ||
    !isServerId(line.id, networkOfChat(model, chatId))
  ) {
    return h.span
      .class(
        'tg-delivery ml-1 inline-block size-[11px] animate-spin rounded-full border-[1.5px] border-current border-t-transparent align-[-1px]',
      )
      .attrs({ role: 'img', 'aria-label': t('Sending') })
  }
  const face = faceFor(model.faces, chatId)
  const read = isRead(face.readOutbox, line)
  // The chat's receipt is its last message's; messages reach the other
  // side's device in order, so one delivered there means every earlier
  // one is too.
  const delivered =
    !read && (face.receipt === 'delivered' || face.receipt === 'read')
  return h.span
    .class(
      `tg-delivery ml-0.5 inline-flex align-[-3px] [&_svg]:size-[15px]${delivered ? ' opacity-60' : ''}`,
    )
    .attrs({
      role: 'img',
      'aria-label': read ? t('Read') : delivered ? t('Delivered') : t('Sent'),
    })
    .children(read || delivered ? checksIcon(h) : checkIcon(h))
}

const timeOf = (
  model: Model,
  chatId: string,
  line: ChatLine,
  h: Html.H<Message>,
) =>
  h.span
    .class(
      'bubble-time float-right -mr-1 -mb-[0.35rem] mt-[0.45rem] ml-[0.6rem] text-[11px] leading-none text-tg-bubble-meta',
    )
    .children(
      line.expired === true
        ? h.span
            .class('tg-expired-mark mr-1')
            .attr('title', t('Its disappearing timer ran out; kept here'))
            .children(t('expired'))
        : null,
      line.deleted === true && line.expired !== true
        ? h.span
            .class('tg-deleted-mark mr-1 text-tg-danger')
            .children(t('deleted'))
        : null,
      line.pinned === true
        ? h.span
            .class(
              'tg-pinned-mark mr-1 inline-flex align-[-2px] [&_svg]:size-3',
            )
            .attrs({ role: 'img', 'aria-label': t('Pinned') })
            .children(pinIcon(h))
        : null,
      line.extras?.starred === true
        ? h.span
            .class(
              'tg-starred-mark mr-1 inline-flex align-[-2px] [&_svg]:size-3',
            )
            .attrs({ role: 'img', 'aria-label': t('Starred') })
            .children(starIcon(h))
        : null,
      line.edited === true
        ? h.span.class('tg-edited-mark mr-1').children(t('edited'))
        : null,
      // A channel's post: how many saw it, and who wrote it.
      line.views === undefined || line.views === 0
        ? null
        : h.span
            .class(
              'tg-views mr-1 inline-flex items-center gap-0.5 align-[-2px] [&_svg]:size-3.5',
            )
            .attrs({
              role: 'img',
              'aria-label': tCount(line.views, '{count} view', '{count} views'),
            })
            .children(eyeIcon(h), shortCount(line.views)),
      line.author === undefined || line.author === ''
        ? null
        : h.span.class('tg-post-author mr-1').children(`${line.author},`),
      line.time,
      deliveryMark(model, chatId, line, h),
    )

/** A group's message names its author, coloured, at the top of a run. */
const senderName = (
  model: Model,
  chatId: string,
  line: ChatLine,
  h: Html.H<Message>,
) =>
  line.sender === undefined || line.sender.name === ''
    ? null
    : whoButton(
        { id: line.sender.id, name: senderIn(model, chatId, line.sender) },
        `tg-sender block w-fit max-w-full truncate border-0 bg-transparent px-0.5 pt-0 pb-0.5 text-left text-[14px] font-semibold leading-[1.2] hover:underline ${senderColor(line.sender.id)} group-[.tg-bubble-visual]/bubble:px-[0.625rem] group-[.tg-bubble-visual]/bubble:pt-[0.375rem]`,
        h,
      ).children(senderIn(model, chatId, line.sender))

/** Whom a forwarded message is from, where it leads to nobody's message. */
const forwardedBy = (forward: ForwardInfo): string | undefined =>
  (forward.source ?? '').startsWith('user:') &&
  (forward.messageId ?? '') === '' &&
  (forward.savedMessageId ?? '') === ''
    ? forward.source
    : undefined

/**
 * "Forwarded from", as Telegram shows it; a tap goes to the original
 * message, or the sender's profile, or says why it cannot.
 */
const forwardedFrom = (
  model: Model,
  chatId: string,
  line: ChatLine,
  h: Html.H<Message>,
) => {
  const forward = line.forward
  if (forward === undefined) {
    return null
  }
  // Discord says that a message was forwarded, and not whose it was.
  if (forward.from === '' && (forward.source ?? '') === '') {
    return h.div
      .class(
        'tg-forwarded flex items-center gap-1 px-0.5 pb-1 text-[13.5px] leading-[1.2] text-tg-muted group-[.bubble-out]/bubble:text-tg-bubble-meta group-[.tg-bubble-visual]/bubble:px-[0.625rem] group-[.tg-bubble-visual]/bubble:pt-[0.375rem]',
      )
      .children(forwardIcon(h), t('Forwarded'))
  }
  const name =
    calledIn(model, chatId, forward.source ?? '', forward.from) ||
    t('a hidden user')
  const by = forwardedBy(forward)
  return h.button
    .class(
      'tg-forwarded flex w-full min-w-0 cursor-pointer items-center gap-1 border-0 bg-transparent px-0.5 pb-1 text-left text-[13.5px] leading-[1.2] text-tg-primary group-[.bubble-out]/bubble:text-tg-bubble-meta group-[.tg-bubble-visual]/bubble:px-[0.625rem] group-[.tg-bubble-visual]/bubble:pt-[0.375rem]',
    )
    .attrs({
      type: 'button',
      'aria-label':
        by === undefined
          ? t('Go to the original message from {name}', { name })
          : t('Profile of {name}', { name }),
      ...(by === undefined ? {} : { 'data-who': by }),
    })
    .on(
      'click',
      by === undefined
        ? Message.ClickedForwardedFrom({ forward })
        : Message.OpenedWho({ who: { id: by, name } }),
    )
    .children(
      forwardIcon(h),
      h.span.class('truncate').children(t('Forwarded from {name}', { name })),
    )
}

/** The replied message, as Telegram quotes it; a tap goes there. */
const replyQuote = (
  model: Model,
  chatId: string,
  line: ChatLine,
  h: Html.H<Message>,
) => {
  const reply = line.reply
  if (reply === undefined) {
    return null
  }
  // By the id it came with; else by the message, where it is loaded.
  const answered = lineIn(model, chatId, reply.messageId)?.sender
  const sender =
    // The clients call this account so.
    reply.sender === 'You'
      ? t('You')
      : calledIn(
          model,
          reply.chatId || chatId,
          reply.senderId ||
            (answered?.name === reply.sender ? answered.id : ''),
          reply.sender,
        )
  // A message of another chat opens there, as "Forwarded from" does: the
  // client says where, or why it cannot.
  const target =
    reply.chatId === undefined || reply.chatId === ''
      ? Message.ClickedQuote({ chatId, messageId: reply.messageId })
      : Message.ClickedForwardedFrom({
          forward: {
            from: reply.sender,
            chatId: reply.chatId,
            messageId: reply.messageId,
          },
        })
  return h.button
    .class(
      'tg-reply-quote mb-1 flex w-full min-w-[9rem] cursor-pointer flex-col overflow-hidden rounded-tg-inset border-0 border-l-[3px] border-l-tg-primary bg-[color-mix(in_srgb,var(--tg-primary)_10%,transparent)] px-2 py-[3px] text-left group-[.bubble-out]/bubble:border-l-tg-bubble-meta group-[.bubble-out]/bubble:bg-[color-mix(in_srgb,var(--tg-own-tint,var(--tg-bubble-meta))_14%,transparent)] group-[.tg-bubble-visual]/bubble:mx-[0.375rem] group-[.tg-bubble-visual]/bubble:mt-[0.375rem] group-[.tg-bubble-visual]/bubble:w-[calc(100%-0.75rem)]',
    )
    .attrs({
      type: 'button',
      'aria-label': t('Reply to {name}: {text}', {
        name: sender || t('a message'),
        text: shownText(reply),
      }),
    })
    .on('click', target)
    .children(
      h.span
        .class(
          'truncate text-[13.5px] font-semibold leading-[1.25] text-tg-primary group-[.bubble-out]/bubble:text-tg-bubble-meta',
        )
        .children(sender || t('Message')),
      h.span
        .class(
          reply.quoted === true
            ? 'line-clamp-3 text-[13.5px] leading-[1.25] italic text-tg-bubble-text'
            : 'truncate text-[13.5px] leading-[1.25] text-tg-bubble-text',
        )
        .children(...emojiText(shownText(reply) || t('Message'), h)),
    )
}

/** Texts it had before someone edited it (this client's copy). */
const earlierTexts = (
  model: Model,
  chatId: string,
  line: ChatLine,
  h: Html.H<Message>,
) => {
  const earlier = line.earlier ?? []
  if (earlier.length === 0 || line.id === undefined) {
    return null
  }
  const key = countdownKey(chatId, line.id)
  const shown = model.shownEarlier.includes(key)
  return h.div
    .class('tg-earlier mt-1 text-[13px] leading-[1.3] text-tg-bubble-meta')
    .children(
      h.button
        .class(
          'cursor-pointer border-0 bg-transparent p-0 text-[13px] underline-offset-2 hover:underline text-tg-bubble-meta',
        )
        .attrs({ type: 'button', 'aria-expanded': shown ? 'true' : 'false' })
        .on('click', Message.ClickedShowEarlier({ key }))
        .children(
          shown
            ? t('Hide earlier versions')
            : earlier.length === 1
              ? t('Edited · show the original')
              : tCount(
                  earlier.length,
                  'Edited · show {count} earlier version',
                  'Edited · show {count} earlier versions',
                ),
        ),
      shown
        ? h.ol
            .class('m-0 mt-0.5 list-none p-0')
            .attrs({ 'aria-label': t('Earlier versions') })
            .children(
              ...earlier.map(text =>
                h.li
                  .class('whitespace-pre-wrap line-through decoration-[1px]')
                  .children(...emojiText(text, h)),
              ),
            )
        : null,
    )
}

/** A translation under the text, the original kept above it. */
const translation = (
  model: Model,
  chatId: string,
  line: ChatLine,
  h: Html.H<Message>,
) => {
  if (line.id === undefined) {
    return null
  }
  const text = model.translations[countdownKey(chatId, line.id)]
  if (text === undefined) {
    return null
  }
  return h.div
    .class(
      'tg-translation mt-1 border-t border-[color-mix(in_srgb,var(--tg-bubble-meta)_35%,transparent)] pt-1 text-[15px] italic whitespace-pre-wrap group-[.tg-bubble-visual]/bubble:px-[0.625rem]',
    )
    .attrs({ role: 'note', 'aria-label': t('Translation') })
    .children(
      ...(text === ''
        ? [t('Translating…')]
        : text === 'failed'
          ? [t('This message could not be translated.')]
          : text.trim() === line.text.trim()
            ? [t('There is nothing to translate here.')]
            : emojiText(text, h)),
    )
}

// A reaction's emoji in its chip.
const REACTION_EMOJI = 'inline-block size-[18px] object-contain'

/**
 * Reactions under the message; a tap adds or takes back one's own. Custom
 * emoji reactions (Premium's) show, but only Premium can add them.
 */
const reactionsRow = (
  model: Model,
  chatId: string,
  line: ChatLine,
  h: Html.H<Message>,
) => {
  const reactions = line.reactions ?? []
  if (reactions.length === 0 || line.id === undefined) {
    return null
  }
  const messageId = line.id
  const who = canInChat(model, chatId, 'whoReacted')
  return h.div
    .class(
      'tg-reactions mt-1 flex flex-wrap gap-1 group-[.tg-bubble-visual]/bubble:w-0 group-[.tg-bubble-visual]/bubble:min-w-full group-[.tg-bubble-visual]/bubble:px-[0.5rem] group-[.tg-bubble-visual]/bubble:pb-[0.375rem] group-[.tg-bare]/bubble:mt-1',
    )
    .attrs({ role: 'group', 'aria-label': t('Reactions') })
    .children(
      ...reactions.map(reaction =>
        h.button
          .key(reaction.custom ?? reaction.emoji)
          .class(
            `tg-reaction flex h-[1.75rem] cursor-pointer items-center gap-1 rounded-tg-pill border-0 px-2 text-[13px] font-semibold ${
              reaction.chosen
                ? 'bg-tg-primary text-tg-primary-text group-[.bubble-out]/bubble:bg-tg-bubble-meta group-[.bubble-out]/bubble:text-tg-chosen-text'
                : 'bg-[color-mix(in_srgb,var(--tg-primary)_14%,transparent)] text-tg-primary group-[.bubble-out]/bubble:bg-[color-mix(in_srgb,var(--tg-own-tint,var(--tg-bubble-meta))_18%,transparent)] group-[.bubble-out]/bubble:text-tg-bubble-meta'
            }`,
          )
          .attrs({
            type: 'button',
            // A right click or a long press: who (reactions.ts).
            ...(who ? { 'data-reaction': reaction.emoji } : {}),
            'aria-pressed': reaction.chosen ? 'true' : 'false',
            'aria-label': `${reaction.custom === undefined ? reaction.emoji : t('Custom emoji')} ${reaction.count}`,
          })
          .on(
            'click',
            reaction.custom === undefined
              ? Message.ClickedReaction({
                  chatId,
                  messageId,
                  emoji: reaction.emoji,
                })
              : Message.CompletedQuietly(),
          )
          .children(
            h.span
              .class('flex text-[15px] leading-none')
              .children(...reactionEmoji(model, reaction, h)),
            String(reaction.count),
          ),
      ),
    )
}

/** What sits above a bubble's text or media. */
const headerOf = (
  model: Model,
  chat: Chat,
  line: ChatLine,
  first: boolean,
  h: Html.H<Message>,
): ReadonlyArray<View.Input<Message>> => [
  // Groups name the author at the top of each run; channels and private
  // chats do not.
  chat.kind === 'Group' && first
    ? line.mine
      ? otherWriter(model, chat.id, line, h)
      : senderName(model, chat.id, line, h)
    : null,
  forwardedFrom(model, chat.id, line, h),
  replyQuote(model, chat.id, line, h),
]

/** The fixture preview's stand-in picture over a caption. */
const photoArt = (h: Html.H<Message>) =>
  h.svg
    .class('absolute inset-0 size-full')
    .attrs({
      viewBox: '0 0 240 144',
      preserveAspectRatio: 'xMidYMid slice',
      'aria-hidden': 'true',
    })
    .children(
      h.circle.attrs({ cx: '184', cy: '38', r: '14', fill: '#ffe7a3' }),
      h.path.attrs({
        d: 'M0 112 52 64l34 30 44-46 58 56 52-30v70H0z',
        fill: 'rgba(255,255,255,0.22)',
      }),
      h.path.attrs({
        d: 'M0 128 64 92l40 22 50-34 86 48v16H0z',
        fill: 'rgba(0,0,0,0.22)',
      }),
    )

/** A fixture line's captioned picture (the preview has no real media). */
const fixtureCaption = (caption: string, h: Html.H<Message>) =>
  h.div
    .class('-mx-2 -mt-1 mb-[0.4rem] overflow-hidden rounded-[0.8rem]')
    .children(
      h.div
        .class(
          'relative h-[9.5rem] min-w-[15rem] bg-[linear-gradient(160deg,#6aa7d8_0%,#8f7fd8_55%,#3d4a7a_100%)]',
        )
        .children(
          photoArt(h),
          h.span
            .class(
              'absolute bottom-2 left-2 rounded-tg-pill bg-black/35 px-2 py-[0.1rem] text-[12px] text-white',
            )
            .children(caption),
        ),
    )

/** A reaction's emoji: Apple's image, or a custom emoji's sticker. */
export const reactionEmoji = (
  model: Model,
  reaction: { readonly emoji: string; readonly custom?: string | undefined },
  h: Html.H<Message>,
): Array<View.Input<Message>> => {
  if (reaction.custom === undefined) {
    return emojiText(reaction.emoji, h, REACTION_EMOJI)
  }
  const shown = customEmojiShown(model)(reaction.custom)
  return shown === undefined
    ? [h.span.class(`${REACTION_EMOJI} rounded-full bg-current/20`)]
    : [customEmojiView(shown, t('Custom emoji'), h, REACTION_EMOJI)]
}

/**
 * Whether a text message shows big and without a bubble, as Telegram shows
 * it: one emoji with Telegram's animation, or up to three emoji and
 * nothing else. A reply or a forward keeps its bubble.
 */
const bigEmoji = (line: ChatLine): boolean =>
  line.media === undefined &&
  line.reply === undefined &&
  line.forward === undefined &&
  line.deleted !== true &&
  (line.entities ?? []).every(entity => entity.type === 'customEmoji') &&
  (line.bigEmoji !== undefined || onlyEmoji(line.text) > 0)

// Emoji sizes for a message of one, two or three emoji.
const BIG_SIZES = ['size-[5rem]', 'size-[3.75rem]', 'size-[3.25rem]']

/** A big emoji message: Telegram's animation, or the emoji themselves. */
const bigEmojiBubble = (
  model: Model,
  chat: Chat,
  line: ChatLine,
  h: Html.H<Message>,
): ReadonlyArray<View.Input<Message>> => {
  const animation = line.bigEmoji
  const src =
    animation === undefined ? undefined : loadedFile(model, animation.fileId)
  const content =
    animation !== undefined
      ? h.div
          .class('tg-big-emoji relative size-[8.5rem]')
          .attrs({ role: 'img', 'aria-label': line.text })
          .children(
            src === undefined
              ? h.div
                  .class('flex size-full items-center justify-center')
                  .children(
                    ...emojiText(line.text, h, 'size-[5rem] object-contain'),
                  )
              : customEmojiView(
                  { src, mime: animation.mime },
                  line.text,
                  h,
                  'block size-full object-contain',
                ),
          )
      : h.div
          .class('tg-big-emoji flex items-center gap-1 leading-none')
          .attrs({ role: 'img', 'aria-label': line.text })
          .children(
            ...richText(
              line.text.trim(),
              line.entities,
              customEmojiShown(model),
              h,
              `inline-block object-contain ${BIG_SIZES[onlyEmoji(line.text) - 1] ?? BIG_SIZES[0]}`,
            ),
          )
  return [
    content,
    h.span
      .class(
        'tg-big-emoji-time pointer-events-none absolute right-0 bottom-0 z-2 rounded-tg-pill bg-[rgba(0,0,0,0.42)] px-[7px] py-[2px] [&_.bubble-time]:float-none [&_.bubble-time]:m-0 [&_.bubble-time]:text-white',
      )
      .children(timeOf(model, chat.id, line, h)),
    earlierTexts(model, chat.id, line, h),
    reactionsRow(model, chat.id, line, h),
  ]
}

/** A poll's bubble content: the poll (pollView.ts), then the time. */
const pollBubble = (
  model: Model,
  chat: Chat,
  line: ChatLine,
  poll: Poll,
  first: boolean,
  tail: boolean,
  h: Html.H<Message>,
): ReadonlyArray<View.Input<Message>> => [
  ...headerOf(model, chat, line, first, h),
  pollView(model, chat.id, line, poll, h),
  timeOf(model, chat.id, line, h),
  reactionsRow(model, chat.id, line, h),
  tail ? messageTail(line.mine, h) : null,
]

/** A place's or contacts' bubble content (placesView.ts, contactsView.ts). */
const cardBubble = (
  model: Model,
  chat: Chat,
  line: ChatLine,
  card: View.Input<Message>,
  first: boolean,
  tail: boolean,
  h: Html.H<Message>,
): ReadonlyArray<View.Input<Message>> => [
  ...headerOf(model, chat, line, first, h),
  card,
  timeOf(model, chat.id, line, h),
  reactionsRow(model, chat.id, line, h),
  tail ? messageTail(line.mine, h) : null,
]

/** A text message's bubble content. */
const textBubble = (
  model: Model,
  chat: Chat,
  line: ChatLine,
  first: boolean,
  tail: boolean,
  h: Html.H<Message>,
): ReadonlyArray<View.Input<Message>> => [
  ...headerOf(model, chat, line, first, h),
  line.caption === undefined ? null : fixtureCaption(line.caption, h),
  line.unshown === undefined
    ? null
    : h.div
        .class('tg-unshown text-tg-bubble-meta italic')
        .children(
          t('{what} (not shown in this app yet)', { what: told(line.unshown) }),
        ),
  line.linkPreview?.aboveText === true
    ? linkPreviewCard(model, chat.id, line, h)
    : null,
  h.span
    .class(
      line.deleted === true
        ? 'tg-text whitespace-pre-wrap opacity-70'
        : 'tg-text whitespace-pre-wrap',
    )
    .children(
      ...richText(
        line.text === line.unshown ? '' : shownText(line),
        withLinks(line.text, line.entities),
        customEmojiShown(model),
        h,
      ),
    ),
  line.linkPreview?.aboveText === true
    ? null
    : linkPreviewCard(model, chat.id, line, h),
  readHere(line, h),
  linkMediaBlock(model, chat.id, line, h),
  timeOf(model, chat.id, line, h),
  earlierTexts(model, chat.id, line, h),
  translation(model, chat.id, line, h),
  reactionsRow(model, chat.id, line, h),
  tail ? messageTail(line.mine, h) : null,
]

/** An album: its photos and videos in rows, the caption and time below. */
const albumBubble = (
  model: Model,
  chat: Chat,
  lines: ReadonlyArray<ChatLine>,
  first: boolean,
  h: Html.H<Message>,
): ReadonlyArray<View.Input<Message>> => {
  const head = lines[0]
  const last = lines.at(-1)
  if (head === undefined || last === undefined) {
    return []
  }
  const caption = lines.find(line => line.text !== '')
  let at = 0
  const grid = albumLayout(lines.length).map((count, row) => {
    const cells = lines.slice(at, at + count)
    at += count
    return h.div
      .key(`row${row}`)
      .class('flex gap-[2px]')
      .children(
        ...cells.map(line => {
          const cell = h.div
            .key(
              line.id === undefined
                ? `${row}`
                : rowOf(model.messageRows, line.id),
            )
            .class('contents')
          // Each photo has its own menu: Save and Reply act on it.
          return (
            line.id !== undefined &&
            isServerId(line.id, networkOfChat(model, chat.id))
              ? cell.on(
                  'contextmenu',
                  ({ x, y }) =>
                    Message.OpenedMessageMenu({
                      chatId: chat.id,
                      messageId: line.id ?? '',
                      x,
                      y,
                    }),
                  { preventDefault: true },
                )
              : cell
          ).children(albumCell(model, chat.id, line, ratioOf(line), h))
        }),
      )
  })
  const reactions = lines.find(line => (line.reactions ?? []).length > 0)
  return [
    ...headerOf(model, chat, head, first, h),
    h.div
      .class('tg-album flex w-[min(22.5rem,75vw)] flex-col gap-[2px]')
      .attrs({
        role: 'group',
        'aria-label': t('Album of {count}', { count: lines.length }),
      })
      .children(...grid),
    caption === undefined
      ? h.span
          .class(
            'pointer-events-none absolute right-[6px] bottom-[6px] z-2 rounded-tg-pill bg-[rgba(0,0,0,0.42)] px-[7px] py-[2px] [&_.bubble-time]:float-none [&_.bubble-time]:m-0 [&_.bubble-time]:text-white',
          )
          .children(timeOf(model, chat.id, last, h))
      : h.div
          .class(
            'w-0 min-w-full px-[0.625rem] py-[0.375rem] whitespace-pre-wrap [overflow-wrap:anywhere]',
          )
          .children(
            ...richText(
              caption.text,
              withLinks(caption.text, caption.entities),
              customEmojiShown(model),
              h,
            ),
            timeOf(model, chat.id, last, h),
          ),
    reactions === undefined ? null : reactionsRow(model, chat.id, reactions, h),
  ]
}

/** A selection mark beside a message in selection mode. */
const selectMark = (selected: boolean, h: Html.H<Message>) =>
  h.span
    .class(
      `flex size-[1.375rem] shrink-0 items-center justify-center self-center rounded-tg-tick border-2 ${
        selected
          ? 'border-tg-primary bg-tg-primary text-tg-primary-text'
          : 'border-white/80 bg-black/10'
      }`,
    )
    .attrs({ 'aria-hidden': 'true' })
    .children(selected ? checkIcon(h) : null)

const failedActionClass =
  'cursor-pointer rounded-tg-button border-0 bg-transparent px-1 font-semibold text-tg-primary hover:bg-tg-hover pointer-coarse:min-h-11 pointer-coarse:min-w-11'

/**
 * Under a message its network refused: why, and Retry or Delete. Telegram's
 * reasons are codes, which only the banner shows; the other networks' are
 * sentences the person has to act on, so they stay with the message.
 */
const failedRow = (
  model: Model,
  chatId: string,
  line: ChatLine,
  h: Html.H<Message>,
) => {
  const messageId = line.id ?? ''
  const reason =
    selectedNetwork(model) === 'telegram' ? undefined : line.failed?.error
  return h.div
    .class(
      'tg-failed mt-1 flex max-w-[30rem] items-center gap-2 text-[13px] text-tg-danger',
    )
    .attr('role', 'alert')
    .children(
      h.span
        .class(
          'inline-flex size-[18px] shrink-0 items-center justify-center rounded-tg-badge bg-tg-danger text-[12px] font-bold text-tg-danger-text',
        )
        .attr('aria-hidden', 'true')
        .children('!'),
      h.span.children(
        reason === undefined || reason === ''
          ? t('Not sent')
          : t('Not sent: {reason}.', { reason: told(reason) }),
      ),
      line.failed?.retry === true &&
        (isOutgoing(messageId) || canInChat(model, chatId, 'resend'))
        ? h.button
            .class(failedActionClass)
            .attrs({ type: 'button', 'aria-label': t('Retry sending') })
            .on('click', Message.ClickedRetrySend({ chatId, messageId }))
            .children(t('Retry'))
        : null,
      h.button
        .class(failedActionClass)
        .attrs({ type: 'button', 'aria-label': t('Delete unsent message') })
        .on('click', Message.ClickedDeleteFailed({ chatId, messageId }))
        .children(t('Delete')),
    )
}

/** How the message before a row went, as far as that is known. */
const wayBefore = (
  rows: ReadonlyArray<Row>,
  index: number,
): Carriage | undefined => {
  for (let at = index - 1; at >= 0; at -= 1) {
    const way = rows[at]?.lines.at(-1)?.carriage
    if (way !== undefined) {
      return way
    }
  }
  return undefined
}

const dayPill = (date: number, h: Html.H<Message>) =>
  h.div
    .class(
      'tg-day mx-auto mt-2 mb-[0.625rem] w-fit rounded-tg-pill bg-tg-pill px-[0.625rem] py-1 text-[14px] font-medium text-tg-pill-text',
    )
    .children(dayLabel(date))

const serviceClass =
  'tg-service mx-auto my-1 block w-fit max-w-[90%] rounded-tg-service border-0 bg-tg-pill px-[0.625rem] py-1 text-center text-[13px] text-tg-pill-text [overflow-wrap:anywhere]'

/** What happened in the chat, as a grey line; a pin's goes to its message. */
const serviceLine = (
  model: Model,
  chatId: string,
  line: ChatLine,
  h: Html.H<Message>,
) => {
  const pinned = line.service?.messageId ?? ''
  const people = [
    ...(line.service?.who ?? []).map(({ id, name }) => ({
      id: id ?? '',
      name,
    })),
    ...(line.sender === undefined ? [] : [line.sender]),
  ].map(({ id, name }) => ({
    id,
    name,
    called: calledIn(model, chatId, id, name),
  }))
  // The names lead to their profiles, a pin's other words to its message.
  return h.div.class(serviceClass).children(
    ...whoIn(
      shownText(line),
      people,
      h,
      pinned === ''
        ? undefined
        : words => [
            h.button
              .class(
                'tg-service-pin inline cursor-pointer border-0 bg-transparent p-0 whitespace-pre-wrap text-inherit [font:inherit]',
              )
              .attrs({ type: 'button' })
              .on('click', Message.ClickedQuote({ chatId, messageId: pinned }))
              .children(...emojiText(words, h)),
          ],
    ),
  )
}

/** One row of the thread: a day pill when the day changes, then the bubble. */
const rowView = (
  model: Model,
  chat: Chat,
  rows: ReadonlyArray<Row>,
  index: number,
  // The first unread message when the chat was opened: said above it.
  unreadFrom: boolean,
  h: Html.H<Message>,
) => {
  const row = rows[index]
  const line = row?.lines[0]
  if (row === undefined || line === undefined) {
    return []
  }
  const tail = isLastInGroup(rows, index)
  const first = isFirstInGroup(rows, index)
  const previous = rows[index - 1]?.lines.at(-1)
  const newDay =
    line.date !== undefined &&
    (previous?.date === undefined || dayOf(previous.date) !== dayOf(line.date))
  if (line.service !== undefined) {
    return [
      newDay && line.date !== undefined ? dayPill(line.date, h) : null,
      serviceLine(model, chat.id, line, h),
    ]
  }
  // RCS or the carrier, where the messages before it went the other way.
  const turn =
    line.carriage === undefined ? '' : turnOf(line, wayBefore(rows, index))
  const album = row.lines.length > 1
  const messageId = line.id
  const selection = Option.getOrUndefined(
    Option.filter(model.selection, current => current.chatId === chat.id),
  )
  const selected =
    selection !== undefined &&
    row.lines.some(
      item => item.id !== undefined && selection.ids.includes(item.id),
    )
  const jumped = Option.exists(
    model.jump,
    jump =>
      jump.chatId === chat.id &&
      row.lines.some(item => item.id === jump.messageId),
  )
  const content = album
    ? albumBubble(model, chat, row.lines, first, h)
    : line.media !== undefined
      ? [
          ...headerOf(model, chat, line, first, h),
          ...mediaBubble(
            model,
            chat.id,
            line,
            timeOf(model, chat.id, line, h),
            tail ? messageTail(line.mine, h) : null,
            h,
          ),
          earlierTexts(model, chat.id, line, h),
          translation(model, chat.id, line, h),
          reactionsRow(model, chat.id, line, h),
        ]
      : line.poll !== undefined
        ? pollBubble(model, chat, line, line.poll, first, tail, h)
        : line.location !== undefined
          ? cardBubble(
              model,
              chat,
              line,
              locationView(model, chat.id, line, line.location, h),
              first,
              tail,
              h,
            )
          : line.contacts !== undefined
            ? cardBubble(
                model,
                chat,
                line,
                contactsView(model, line.contacts, h),
                first,
                tail,
                h,
              )
            : extrasAreIt(line.extras)
              ? cardBubble(
                  model,
                  chat,
                  line,
                  extrasView(model, chat.id, line, h),
                  first,
                  // A die has no bubble for a tail to be on.
                  tail && line.extras?.dice === undefined,
                  h,
                )
              : bigEmoji(line)
                ? bigEmojiBubble(model, chat, line, h)
                : textBubble(model, chat, line, first, tail, h)
  const bubble = h.div
    .class(
      bubbleClass(
        line.mine,
        tail && !album,
        album
          ? line.text === '' && row.lines.every(item => item.text === '')
            ? 'visual-only'
            : 'visual'
          : line.media !== undefined
            ? mediaLayout(line)
            : bigEmoji(line) || line.extras?.dice !== undefined
              ? 'bare'
              : 'text',
        { first, last: tail || isFirstInGroup(rows, index + 1) },
      ),
    )
    // A channel post's comments bar, at the bubble's foot (topicsView.ts).
    .children(
      ...content,
      effectMark(model, chat.id, line, h),
      buttonsUnder(model, chat.id, line, h),
      commentsBar(model, chat, row.lines, h),
    )
  // Sent messages have a menu and can be swiped to reply to.
  const actionable =
    messageId !== undefined &&
    isServerId(messageId, networkOfChat(model, chat.id))
  const holder = h.div.class(
    `tg-message tg-line relative flex gap-2 pointer-coarse:select-none pointer-coarse:[-webkit-touch-callout:none] ${line.mine ? 'justify-end' : 'justify-start'}${line.failed === undefined ? '' : ' flex-col items-end'}${jumped ? ' tg-jumped animate-jump-highlight rounded-tg-row' : ''}${selection === undefined ? '' : ' cursor-pointer'}${line.deleted === true ? ' tg-deleted' : ''}`,
  )
  const withAttrs = actionable
    ? holder.attrs({
        'data-message-id': messageId,
        ...(selection === undefined
          ? {}
          : { 'aria-selected': selected ? 'true' : 'false' }),
      })
    : holder
  // In selection mode a tap picks or drops the message; otherwise a right
  // click or a long press opens its menu.
  const interactive = !actionable
    ? withAttrs
    : selection !== undefined
      ? withAttrs
      : withAttrs.on(
          'contextmenu',
          ({ x, y }) =>
            Message.OpenedMessageMenu({ chatId: chat.id, messageId, x, y }),
          { preventDefault: true },
        )
  return [
    newDay && line.date !== undefined ? dayPill(line.date, h) : null,
    unreadFrom
      ? h.div
          .class(
            'tg-unread-mark mt-1 mb-2 rounded-tg-pill bg-tg-pill py-1 text-center text-[14px] font-medium text-tg-pill-text',
          )
          .attrs({ role: 'separator', 'aria-label': t('Unread messages') })
          .children(t('Unread messages'))
      : null,
    turn === ''
      ? null
      : h.div
          .class(
            'tg-carriage-turn mx-auto mt-1 mb-2 w-fit rounded-tg-pill bg-tg-pill px-[0.625rem] py-0.5 text-[13px] text-tg-pill-text',
          )
          .children(turn),
    interactive.children(
      selection === undefined ? null : selectMark(selected, h),
      // While selecting, a tap anywhere on the message picks it, not what
      // is inside it (a photo, a player).
      selection === undefined || !actionable
        ? null
        : h.button
            .class(
              'absolute inset-0 z-10 cursor-pointer rounded-tg-row border-0 bg-transparent',
            )
            .attrs({
              type: 'button',
              'aria-label': selected
                ? t('Deselect message')
                : t('Select message'),
            })
            .on('click', Message.ToggledSelected({ messageId })),
      bubble,
      line.failed === undefined ? null : failedRow(model, chat.id, line, h),
    ),
  ]
}

const scrollClass =
  'tg-scroll overscroll-contain [scrollbar-color:color-mix(in_srgb,var(--tg-muted)_45%,transparent)_transparent] [scrollbar-width:thin] [&::-webkit-scrollbar]:w-1.5 [&::-webkit-scrollbar-thumb]:rounded-[3px] [&::-webkit-scrollbar-thumb]:bg-[color-mix(in_srgb,var(--tg-muted)_45%,transparent)]'

const statePill =
  'rounded-tg-pill bg-tg-state px-[0.9rem] py-[0.45rem] text-[14px] text-tg-state-text'

/** Placeholder bubbles while a chat's history loads. */
const loadingBubbles = (h: Html.H<Message>) =>
  h.div
    .class(
      'flex min-h-0 flex-1 flex-col justify-end gap-2 overflow-hidden px-3 py-3 md:px-4',
    )
    .attrs({ role: 'status', 'aria-label': t('Loading messages') })
    .children(
      ...[
        [false, 58],
        [true, 42],
        [false, 70],
        [false, 36],
        [true, 52],
      ].map(([mine, width], index) =>
        h.div
          .key(`skeleton${index}`)
          .class(
            `mx-auto flex w-full max-w-(--tg-column) ${mine === true ? 'justify-end' : 'justify-start'}`,
          )
          .children(
            h.div
              .class(
                'h-9 animate-skeleton-pulse rounded-tg-bubble bg-[color-mix(in_srgb,var(--tg-panel)_70%,transparent)] motion-reduce:animate-none',
              )
              .style({
                width: `${String(width)}%`,
                animationDelay: `${index * 120}ms`,
              }),
          ),
      ),
      h.p
        .class(`${statePill} mx-auto mt-2 w-fit`)
        .children(t('Loading messages…')),
    )

/**
 * The thread: messages, or what is happening instead (loading, failed,
 * none yet). Scrolls to the newest, or to a message the page jumped to.
 */
const FLOAT_BUTTON =
  'flex size-12 cursor-pointer items-center justify-center rounded-tg-round border-0 bg-tg-panel text-tg-muted shadow-tg-edge'

/** The messages on the screen: those of the rows from `first` to `last`. */
const shownBetween = (
  rows: ReadonlyArray<Row>,
  first: number,
  last: number,
): { readonly shown?: Shown } => {
  // One on its way has no id yet.
  const ids = rows
    .slice(first, last + 1)
    .flatMap(row => row.lines)
    .flatMap(({ id }) => (id === undefined ? [] : [id]))
  const [from] = ids
  const to = ids.at(-1)
  return from === undefined || to === undefined ? {} : { shown: { from, to } }
}

// Fewer rows than this may all be on the screen at once.
const SCREENFUL = 20

/**
 * How many of the first rows are not drawn yet: the very first, while
 * messages before it are still to load. Only they tell whether it begins a
 * day, names its sender or belongs to an album, and what it draws changes its
 * height. The list keeps the top of the row cut by the screen's top in place,
 * so one that got shorter there took all below it up. It is drawn with the
 * page before it, or once that page fails to load.
 */
export const heldRows = (
  face: ChatFace,
  rows: ReadonlyArray<Row>,
  // Rows scrolled to: always drawn.
  sought: ReadonlyArray<Row | undefined>,
): 0 | 1 =>
  hasOlder(face) &&
  face.olderFailed !== true &&
  rows.length > SCREENFUL &&
  !sought.includes(rows[0])
    ? 1
    : 0

export const threadView = (
  model: Model,
  chat: Chat,
  face: ChatFace,
  h: Html.H<Message>,
) => {
  const lines = withOutgoing(model, chat.id, face)
  if (lines.length === 0) {
    const encrypted = encryptedChat(model, chat.id)
    if (encrypted === 'Group') {
      return h.div
        .class('flex min-h-0 flex-1 items-center justify-center')
        .children(
          h.p
            .class(`${statePill} max-w-80 text-center`)
            .attr('role', 'status')
            .children(
              t(
                'This group is end-to-end encrypted. The app cannot read such groups yet.',
              ),
            ),
        )
    }
    if (face.history === 'Loading') {
      return loadingBubbles(h)
    }
    if (face.history === 'Failed') {
      return h.div
        .class('flex min-h-0 flex-1 flex-col items-center justify-center gap-3')
        .attrs({ role: 'alert', style: chatStyle(model, chat.id) })
        .children(
          h.p.class(statePill).children(t('Could not load messages')),
          face.historyError === undefined || face.historyError === ''
            ? null
            : h.p
                .class(`${statePill} max-w-80 text-center`)
                .children(told(face.historyError)),
          h.button
            .class(
              'cursor-pointer rounded-tg-pill border-0 bg-tg-primary px-4 py-2 text-[14px] font-semibold text-tg-primary-text',
            )
            .attrs({ type: 'button' })
            .on('click', Message.ClickedRetryHistory({ id: chat.id }))
            .children(t('Retry')),
        )
    }
    return h.div
      .class('flex min-h-0 flex-1 flex-col items-center justify-center')
      .attrs({ style: chatStyle(model, chat.id) })
      .children(
        h.p
          .class(`${statePill} max-w-80 text-center`)
          .attr('role', 'status')
          .children(
            encrypted === 'Dialog' && face.history === 'Loaded'
              ? t(
                  'This chat is end-to-end encrypted. Its earlier messages are not on this device; new ones show here.',
                )
              : face.history === 'Loaded'
                ? t('No messages here yet')
                : t('No messages yet'),
          ),
        aboutBot(model, chat.id, h),
        restoreOffer(model, chat.id, face, h),
      )
  }
  const rows = rowsOf(onOwnSide(model, chat.id, lines), model.messageRows)
  const jump = Option.getOrUndefined(
    Option.filter(model.jump, current => current.chatId === chat.id),
  )
  const jumpRow =
    jump === undefined
      ? undefined
      : rows.find(row => row.lines.some(line => line.id === jump.messageId))
  const mark = Option.getOrUndefined(
    Option.filter(model.unreadMark, current => current.chatId === chat.id),
  )
  // The row the unread messages begin at (unreadMark.ts).
  const unreadRow =
    mark?.messageId === undefined
      ? undefined
      : rows.find(row => row.lines.some(line => line.id === mark.messageId))
  const held = model.fixturePreview
    ? 0
    : heldRows(face, rows, [jumpRow, unreadRow])
  const detached = face.newer !== undefined
  const unseen = unseenIds(model, chat.id)
  const thread = h.div
    .class('relative flex min-h-0 flex-1 flex-col')
    .attrs({ style: chatStyle(model, chat.id) })
  return thread.children(
    VirtualList(h, {
      key: `thread:${chat.id}`,
      props: {
        // Keyed by message id: an older page added before the loaded rows
        // leaves the rows on screen in place.
        keys: rows.slice(held).map(row => row.key),
        setSize: rows.length,
        firstPosition: held + 1,
        itemSize: 48,
        dataset: chat.id,
        initialCount: 30,
        // Newer messages are not loaded after a jump: no following the end.
        followEnd: !detached,
        // No `reserveStart`: space kept for an older page goes once there is
        // none, and at the chat's start took what is on screen up with it.
        scrollTo:
          jump === undefined || jumpRow === undefined
            ? unreadRow === undefined || mark?.opensHere !== true
              ? {
                  target: { _tag: 'End' },
                  id: `${chat.id}:end:${model.endNonce}`,
                }
              : // Its end, where the unread ones fit the screen.
                {
                  target: { _tag: 'Key', key: unreadRow.key },
                  align: 'start',
                  id: `${chat.id}:unread:${unreadRow.key}`,
                }
            : {
                target: { _tag: 'Key', key: jumpRow.key },
                align: 'center',
                id: `${chat.id}:${jump.nonce}`,
              },
      },
      onEmit: {
        Scrolled: ({ first, last, atEnd, scrolling }) => {
          const place = {
            id: chat.id,
            resting: !scrolling,
            ...shownBetween(rows, first + held, last + held),
          }
          return detached && last + held >= rows.length - 3
            ? Message.ScrolledThreadEnd(place)
            : Message.ScrolledThread({ ...place, first, atEnd })
        },
      },
      view: virtualList =>
        virtualList
          .viewport(
            h.div
              .class(
                `${scrollClass} flex min-h-0 flex-1 flex-col overflow-y-auto px-3 py-3 md:px-4`,
              )
              .onMount(WatchThread({ first: rows[0]?.key ?? '' })),
          )
          .children(
            virtualList
              .list(
                // Few messages are at the bottom from their first frame on.
                // Not with the list's `contentAlignment`: until the rows are
                // measured that puts them by a guess of their height, and the
                // first message of a chat jumped by what the guess missed.
                h.div.class(
                  'mx-auto mt-auto w-full max-w-(--tg-column) shrink-0',
                ),
              )
              .children(
                virtualList.items.map(place => {
                  const index = place + held
                  return virtualList
                    .item({
                      element: h.div.key(
                        rows[index]?.key ?? `${chat.id}:${index}`,
                      ),
                      index: place,
                    })
                    .class(
                      index === rows.length - 1
                        ? ''
                        : isLastInGroup(rows, index)
                          ? 'pb-(--tg-run-gap)'
                          : 'pb-(--tg-line-gap)',
                    )
                    .children(
                      index === 0
                        ? restoreOffer(model, chat.id, face, h)
                        : null,
                      ...rowView(
                        model,
                        chat,
                        rows,
                        index,
                        rows[index] === unreadRow,
                        h,
                      ),
                    )
                }),
              ),
          ),
    }),
    // Scrolled up (or after a jump): round buttons over the thread's
    // corner, to its first message and to its newest.
    detached || !model.threadAtEnd || unseen.length > 0
      ? h.div
          // Beside the messages' column where there is room, else over it.
          .class(
            'tg-thread-buttons absolute right-[max(1rem,calc(50%-var(--tg-column)/2-4rem))] bottom-3 z-10 flex flex-col gap-2',
          )
          .children(
            ...unseenButtons(model, chat.id, FLOAT_BUTTON, h),
            ...(detached || !model.threadAtEnd
              ? [
                  h.button
                    .class(FLOAT_BUTTON)
                    .attrs({
                      type: 'button',
                      'aria-label': t('Go to first message'),
                      title: t('Go to first message'),
                    })
                    .on('click', Message.ClickedFirstMessage())
                    .children(firstIcon(h)),
                  h.button
                    .class(FLOAT_BUTTON)
                    .attrs({
                      type: 'button',
                      'aria-label': t('Scroll to newest messages'),
                    })
                    .on('click', Message.ClickedScrollDown())
                    .children(downIcon(h)),
                ]
              : []),
          )
      : null,
    face.newer === 'Loading'
      ? h.div
          .class(
            'pointer-events-none absolute bottom-3 left-1/2 z-5 -translate-x-1/2 rounded-tg-pill bg-black/45 px-3 py-1 text-[0.8125rem] text-white',
          )
          .attr('role', 'status')
          .children(t('Loading newer messages…'))
      : null,
  )
}
