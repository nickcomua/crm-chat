/**
 * What the page keeps for three message tools, and how it words them:
 * a message's Details (crates/telegram's `MessageDetails`), a chat's
 * Deleted messages (the kept copies of what Telegram deleted), and the
 * in-chat search's "from:" (one member's messages). Schemas and pure
 * helpers only, so the Model and the messages can use them without
 * importing the views (`details.ts`, `deletedView.ts`, `senderSearch.ts`).
 */
import * as Schema from 'effect/Schema'

import { ChatLine, Sender, type StoredFace } from './chatFace'
import { dayOf, daysLabel } from './dates'
import { type Network, networkName } from './networks'
import { english, locale, t } from './words'

/** Who sent a message, or whom a forward is from. */
export const DetailsPeer = Schema.Struct({
  // `user:<id>` or `chat:<id>`.
  id: Schema.String,
  // Telegram's own number for the user or chat.
  number: Schema.String,
  name: Schema.String,
  // Without the @; '' when there is none.
  username: Schema.String,
})
export type DetailsPeer = typeof DetailsPeer.Type

/** A message's details, as the client reads them from TDLib. */
export const MessageDetails = Schema.Struct({
  id: Schema.String,
  // Telegram's number for the message, as in its links; '' while sending.
  messageId: Schema.String,
  chatId: Schema.String,
  date: Schema.Number,
  editDate: Schema.Number,
  sender: Schema.optional(DetailsPeer),
  signature: Schema.String,
  forward: Schema.optional(
    Schema.Struct({
      from: Schema.optional(DetailsPeer),
      name: Schema.String,
      date: Schema.Number,
    }),
  ),
  views: Schema.Number,
  forwards: Schema.Number,
  replies: Schema.Number,
  // Seconds from opening to destruction; 0: once viewed.
  selfDestruct: Schema.optional(Schema.Number),
  autoDeleteIn: Schema.Number,
  file: Schema.optional(
    Schema.Struct({
      name: Schema.String,
      size: Schema.Number,
      mime: Schema.String,
      width: Schema.Number,
      height: Schema.Number,
      duration: Schema.Number,
      downloaded: Schema.Boolean,
    }),
  ),
  // '' where Telegram gives no link (private chats, basic groups).
  link: Schema.String,
  linkPublic: Schema.Boolean,
})
export type MessageDetails = typeof MessageDetails.Type

/** The Details dialog: the message, and what Telegram said of it. */
export const DetailsState = Schema.Struct({
  chatId: Schema.String,
  messageId: Schema.String,
  // `Kept`: Telegram has no such message any more (a deleted one this
  // client kept), so only what was kept shows.
  status: Schema.Literals(['Loading', 'Loaded', 'Kept']),
  details: Schema.optional(MessageDetails),
})
export type DetailsState = typeof DetailsState.Type

/** A chat's deleted messages this client kept, listed newest first. */
export const DeletedState = Schema.Struct({
  chatId: Schema.String,
  status: Schema.Literals(['Loading', 'Loaded', 'Failed']),
  lines: Schema.Array(ChatLine),
  // Clear asks first; then the client forgets them.
  confirming: Schema.Boolean,
  clearing: Schema.Boolean,
})
export type DeletedState = typeof DeletedState.Type

/**
 * The in-chat search's "from:": only this member's messages, the member
 * picker open (the field then finds members), and the members it found
 * for the words it was asked.
 */
export const senderSearchFields = {
  sender: Schema.optional(Sender),
  picking: Schema.optional(Schema.Boolean),
  members: Schema.optional(Schema.Array(Sender)),
  membersQuery: Schema.optional(Schema.String),
}

/**
 * What a chat search's results are for: its words, and the member they
 * are from. Without a member it is the words alone, as before.
 */
export const chatSearchKey = (
  query: string,
  sender: Sender | undefined,
): string =>
  sender === undefined ? query.trim() : `${sender.id}\u0000${query.trim()}`

const pad = (value: number) => value.toString().padStart(2, '0')

// TDLib numbers the messages Telegram has in steps of 2^20.
const SERVER_STEP = 1_048_576

/**
 * Telegram's own number for a message (as in its links), from TDLib's id;
 * '' for one still being sent.
 */
export const serverNumber = (id: string | undefined): string => {
  const value = Number(id)
  return Number.isSafeInteger(value) && value > 0 && value % SERVER_STEP === 0
    ? String(value / SERVER_STEP)
    : ''
}

/**
 * What a network calls a message: Telegram's own number, elsewhere the id as
 * it is. '' for one this client made up while the message is on its way.
 */
export const shownId = (id: string | undefined, network: Network): string =>
  network === 'telegram'
    ? serverNumber(id)
    : id === undefined || /^(?:local|outbox)-/.test(id)
      ? ''
      : id

const MONTHS = [
  'Jan',
  'Feb',
  'Mar',
  'Apr',
  'May',
  'Jun',
  'Jul',
  'Aug',
  'Sep',
  'Oct',
  'Nov',
  'Dec',
] as const

/** A date to the second, as AyuGram's details show it: "12 Dec 2026, 14:03:27". */
export const fullTime = (unix: number): string => {
  if (!Number.isFinite(unix) || unix <= 0) {
    return ''
  }
  const date = new Date(unix * 1000)
  const day =
    locale() === 'en'
      ? `${date.getDate()} ${MONTHS[date.getMonth()] ?? ''} ${date.getFullYear()}`
      : dayOf(unix)
  return `${day}, ${pad(date.getHours())}:${pad(date.getMinutes())}:${pad(date.getSeconds())}`
}

/** A size in bytes as Telegram writes it: "512 B", "1.5 KB", "12.3 MB". */
export const byteSize = (bytes: number): string => {
  if (!Number.isFinite(bytes) || bytes <= 0) {
    return t('{size} B', { size: '0' })
  }
  const units = [
    english('{size} B'),
    english('{size} KB'),
    english('{size} MB'),
    english('{size} GB'),
  ] as const
  let value = bytes
  let unit = 0
  while (value >= 1024 && unit < units.length - 1) {
    value /= 1024
    unit += 1
  }
  const shown =
    unit === 0 || value >= 100 ? Math.round(value) : value.toFixed(1)
  const text = units[unit] ?? units[0]
  return t(text, { size: String(shown) })
}

/** A length in seconds: "0:07", "12:05", "1:02:03". */
export const clockLength = (seconds: number): string => {
  const total = Math.max(0, Math.round(seconds))
  const hours = Math.floor(total / 3600)
  const minutes = Math.floor((total % 3600) / 60)
  const rest = pad(total % 60)
  return hours > 0 ? `${hours}:${pad(minutes)}:${rest}` : `${minutes}:${rest}`
}

/** A span of seconds in words: "30 s", "5 min", "2 h", "3 days". */
export const spanWords = (seconds: number): string =>
  seconds < 60
    ? t('{count} s', { count: Math.max(0, Math.round(seconds)) })
    : seconds < 3600
      ? t('{count} min', { count: Math.round(seconds / 60) })
      : seconds < 86_400
        ? t('{count} h', { count: Math.round(seconds / 3600) })
        : daysLabel(Math.round(seconds / 86_400))

/** A person or chat as the details name them: "Ann Lee (@ann)". */
export const peerLabel = (peer: DetailsPeer): string =>
  peer.username === ''
    ? peer.name || peer.number
    : `${peer.name || peer.number} (@${peer.username})`

// The kinds whose files Telegram names.
const NAMED: ReadonlySet<string> = new Set([
  'document',
  'audio',
  'video',
  'animation',
])

/** One line of the Details dialog; `copy` is what its Copy puts on the clipboard. */
export type DetailRow = {
  readonly label: string
  readonly value: string
  readonly copy?: string
  // Whose name it is.
  readonly who?: { readonly id: string; readonly name: string }
}

/**
 * The Details dialog's lines for a message: what the client read from
 * TDLib, else (a kept copy of a deleted message) what the page kept.
 */
export const detailRows = (
  line: ChatLine,
  details: MessageDetails | undefined,
  chatId: string,
  network: Network,
): ReadonlyArray<DetailRow> => {
  const rows: Array<DetailRow> = []
  const add = (
    label: string,
    value: string,
    copy?: string,
    who?: DetailRow['who'],
  ) => {
    if (value !== '') {
      rows.push({
        label,
        value,
        ...(copy === undefined ? {} : { copy }),
        ...(who === undefined ? {} : { who }),
      })
    }
  }
  const date = details?.date ?? line.date ?? 0
  add(t('Sent'), fullTime(date))
  if (details !== undefined && details.editDate > 0) {
    add(t('Edited'), fullTime(details.editDate))
  } else if (line.edited === true) {
    add(t('Edited'), t('yes'))
  }
  if (line.deleted === true) {
    add(
      t('Deleted'),
      t('in {network} · kept here', { network: networkName[network] }),
    )
  }
  const number = details?.messageId ?? shownId(line.id, network)
  add(t('Message ID'), number, number)
  const sender = details?.sender
  if (sender !== undefined) {
    add(t('From##sender'), peerLabel(sender), undefined, sender)
    add(t('Sender ID'), sender.number, sender.number)
  } else if (line.sender !== undefined) {
    add(t('From##sender'), line.sender.name, undefined, line.sender)
    const number = line.sender.id.split(':')[1] ?? ''
    add(t('Sender ID'), number, number)
  }
  if (details?.signature !== undefined) {
    add(t('Signed'), details.signature)
  }
  const chatNumber = details?.chatId ?? chatId.split(':').pop() ?? ''
  add(t('Chat ID'), chatNumber, chatNumber)
  if (details?.forward !== undefined) {
    const { from, name } = details.forward
    add(
      t('Forwarded from'),
      from === undefined
        ? name
        : name === ''
          ? peerLabel(from)
          : `${peerLabel(from)} · ${name}`,
      undefined,
      from,
    )
    add(t('Originally sent'), fullTime(details.forward.date))
  } else if (line.forward !== undefined) {
    add(t('Forwarded from'), line.forward.from)
  }
  if (details !== undefined) {
    if (details.views > 0)
      add(t('Views'), details.views.toLocaleString(locale('en-US')))
    if (details.forwards > 0) {
      add(t('Forwards'), details.forwards.toLocaleString(locale('en-US')))
    }
    if (details.replies > 0) {
      add(t('Replies'), details.replies.toLocaleString(locale('en-US')))
    }
    if (details.selfDestruct !== undefined) {
      add(
        t('Self-destructs'),
        details.selfDestruct === 0
          ? t('once viewed')
          : t('{time} after opening', {
              time: spanWords(details.selfDestruct),
            }),
      )
    }
    if (details.autoDeleteIn > 0) {
      add(t('Auto-deletes in'), spanWords(details.autoDeleteIn))
    }
  } else if (line.media?.destruct !== undefined) {
    add(
      t('Self-destructs'),
      line.media.destruct.after === 0
        ? t('once viewed')
        : t('{time} after opening', {
            time: spanWords(line.media.destruct.after),
          }),
    )
  }
  const file = details?.file
  const media = line.media
  if (file !== undefined) {
    add(t('File name'), file.name)
    add(t('Size'), byteSize(file.size))
    add(t('Type'), file.mime)
    if (file.width > 0 && file.height > 0) {
      add(t('Dimensions'), `${file.width} × ${file.height}`)
    }
    if (file.duration > 0) add(t('Duration'), clockLength(file.duration))
  } else if (media !== undefined) {
    // A sticker's name is its emoji, and a voice message has none.
    if (NAMED.has(media.kind)) add(t('File name'), media.name)
    if (media.size > 0) add(t('Size'), byteSize(media.size))
    add(t('Type'), media.mime)
    if (media.width > 0 && media.height > 0) {
      add(t('Dimensions'), `${media.width} × ${media.height}`)
    }
    if (media.duration > 0) add(t('Duration'), clockLength(media.duration))
  }
  return rows
}

const At = { chatId: Schema.String, messageId: Schema.String }

/** The messages of Details, "Messages from" and Deleted messages. */
export const messageInfoMessages = {
  // A message's menu: Details, its answer from the client, and the
  // dialog's Copy buttons.
  ClickedDetails: At,
  LoadedDetails: { ...At, details: MessageDetails },
  FailedDetails: At,
  ClosedDetails: {},
  ClickedCopyDetail: { text: Schema.String },
  // "Messages from <name>" (a message's menu in a group), and the in-chat
  // search's member picker: its button, the words it finds members by,
  // what it found, a member chosen, and "from:" taken off.
  ClickedMessagesFrom: { chatId: Schema.String, sender: Sender },
  ClickedSearchByMember: {},
  MemberSearchPaused: { chatId: Schema.String, query: Schema.String },
  LoadedMembers: {
    chatId: Schema.String,
    query: Schema.String,
    members: Schema.Array(Sender),
  },
  ChoseSearchSender: { sender: Sender },
  ClearedSearchSender: {},
  // The open chat's menu: Deleted messages, the list, Clear (asked first),
  // and a row, which goes to the message in the thread.
  ClickedDeletedMessages: { chatId: Schema.String },
  LoadedDeleted: { chatId: Schema.String, lines: Schema.Array(ChatLine) },
  FailedDeleted: { chatId: Schema.String },
  ClosedDeleted: {},
  ClickedClearDeleted: {},
  CancelledClearDeleted: {},
  ConfirmedClearDeleted: {},
  ClearedDeleted: { chatId: Schema.String },
  FailedClearDeleted: { chatId: Schema.String },
  ClickedDeletedLine: At,
}

/** A loaded message of a chat, from the page's chats. */
export const lineOf = (
  model: { readonly faces: ReadonlyArray<StoredFace> },
  chatId: string,
  messageId: string,
): ChatLine | undefined =>
  model.faces
    .find(face => face.id === chatId)
    ?.lines.find(line => line.id === messageId)
