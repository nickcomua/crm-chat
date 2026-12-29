/*
 * Files on their way out: a message with a file shows in its chat at once,
 * on every network, before its network has it.
 *
 * Handing a big file to the network's client takes seconds, and some clients
 * (WhatsApp's) also upload it before there is a message at all. So the page
 * shows a message of its own from the start, with the file's still or name
 * and its progress. It stands in for one message, never beside it:
 *
 * - The send's answer brings the network's message, which takes its place.
 * - The message may come before the answer, as news of the chat (Discord
 *   says it that way first). The page's own hides from then on.
 * - A send that fails leaves the page's own, which says so and can be sent
 *   again or removed.
 *
 * They are kept beside the chats' messages, not among them, so nothing that
 * reloads or pages a chat touches them. What a client already has is the
 * client's to show after a restart; what none had yet is then marked failed
 * (outgoingKept.ts), and goes once the message turns up after all.
 */
import * as Effect from 'effect/Effect'
import * as Schema from 'effect/Schema'
import { Command, type Component } from 'effect/ui'

import { ChatLine, type Media, MediaKind, clockTime, fileKey } from './chatFace'
import { SendAlbum, isVisual } from './commands'
import { type Model, SendMedia, lineIn } from './main'
import { factsOf, keepShown, shownUrlOf, urlOf } from './mediaFacts'
import { Message } from './message'
import { movedRow } from './messageRows'
import * as Kept from './outgoingKept'
import { Outgoing } from './outgoingSchema'
import type { SendOptions } from './sendOptions'
import { kindForFile } from './telegram'
import { withinAfter } from './upload'
import { english } from './words'

type Step = Component.Step<Model, Message, never>

/** Past every id a client or the page gives a file. */
const FIRST_FILE = -(2 ** 40)

let made = 0

/** Whether a file is one the page is still handing over: no client has it. */
export const isPicked = (fileId: number): boolean => fileId <= FIRST_FILE

/** A message's name among those of all chats: some networks number each chat anew. */
export const inChat = (chatId: string, messageId: string): string =>
  `${chatId} ${messageId}`

export const isOutgoing = (messageId: string): boolean =>
  messageId.startsWith('sending-')

// How long a video's still may take to open before the message goes without.
const LOOK_MS = 10_000

/** Reads the size and still of a file on its way, for its message. */
export const LookAtOutgoing = Command.make(
  'LookAtOutgoing',
  { args: { id: Schema.String, file: Schema.instanceOf(File) } },
  ({ id, file }) =>
    Effect.promise(async () => {
      const facts = factsOf(file)
      const still = await withinAfter(
        Promise.resolve(),
        LOOK_MS,
        facts.still,
        undefined,
      )
      const size = await withinAfter(
        Promise.resolve(),
        LOOK_MS,
        facts.size,
        undefined,
      )
      const picture = await withinAfter(
        Promise.resolve(),
        LOOK_MS,
        keepShown(file),
        undefined,
      )
      return Message.SawOutgoing({
        id,
        ...(picture === undefined ? {} : { picture }),
        ...(size === undefined ? {} : { size }),
        ...(still === undefined ? {} : { still: urlOf(still.blob) }),
      })
    }),
)

/** Forgets sends this device kept: the network has them, or nobody wants
 *  them any more. */
export const ForgetOutgoing = Command.make(
  'ForgetOutgoing',
  { args: { keys: Schema.Array(Schema.String) } },
  ({ keys }) =>
    Effect.sync(() => {
      Kept.forget(keys)
      return Message.CompletedQuietly()
    }),
)

/** What the page knows of one file before anything has read it. */
type Picked = {
  readonly file: Pick<File, 'name' | 'type' | 'size'>
  readonly kind: MediaKind
  readonly caption: string
  readonly replyTo?: string | undefined
  readonly options?: SendOptions | undefined
  readonly duration?: number | undefined
  readonly waveform?: ReadonlyArray<number> | undefined
  readonly side?: number | undefined
  readonly still?: Blob | undefined
  readonly covered?: boolean | undefined
  readonly timer?: number | undefined
}

/** The message a file is on its way as. */
const lineOf = (
  model: Model | undefined,
  chatId: string,
  id: string,
  picked: Picked,
  album?: string,
  date = Kept.now(),
): ChatLine => {
  made += 1
  const fileId = FIRST_FILE - 2 * made
  const side = picked.side ?? 0
  const media: Media = {
    kind: picked.kind,
    fileId,
    thumbFileId: fileId - 1,
    width: side,
    height: side,
    duration: Math.round(picked.duration ?? 0),
    name: picked.file.name,
    mime: picked.file.type,
    size: picked.file.size,
    caption: picked.caption,
    secret: picked.timer !== undefined,
    spoiler: picked.covered === true,
    ...(picked.timer === undefined
      ? {}
      : { destruct: { after: picked.timer, left: 0 } }),
    ...(picked.waveform === undefined ? {} : { waveform: picked.waveform }),
  }
  const answered =
    picked.replyTo === undefined || model === undefined
      ? undefined
      : lineIn(model, picked.options?.replyChat ?? chatId, picked.replyTo)
  return {
    id,
    date,
    time: clockTime(date),
    mine: true,
    text: picked.caption,
    media,
    sending: true,
    ...(album === undefined ? {} : { album }),
    ...(picked.replyTo === undefined || answered === undefined
      ? {}
      : {
          reply: {
            messageId: picked.replyTo,
            sender: answered.mine ? 'You' : (answered.sender?.name ?? ''),
            ...(answered.mine || answered.sender === undefined
              ? {}
              : { senderId: answered.sender.id }),
            text: picked.options?.quote?.text ?? answered.text,
            ...(picked.options?.replyChat === undefined
              ? {}
              : { chatId: picked.options.replyChat }),
            ...(picked.options?.quote === undefined ? {} : { quoted: true }),
          },
        }),
  }
}

/** What a file on its way shows at once: a picture itself, a round video its
 *  still. A video shows once its still is read: opening it to play here too
 *  would only slow that down. */
const shownAtOnce = (
  accountId: string,
  line: ChatLine,
  picked: Picked & { readonly file: File },
): Record<string, string> => {
  const { media } = line
  if (media === undefined) {
    return {}
  }
  return {
    ...(isVisual(picked.kind) && picked.file.type.startsWith('image/')
      ? { [fileKey(accountId, media.fileId)]: shownUrlOf(picked.file) }
      : {}),
    ...(picked.still === undefined || media.thumbFileId === undefined
      ? {}
      : { [fileKey(accountId, media.thumbFileId)]: urlOf(picked.still) }),
  }
}

// Unlike those of an earlier start, which this device may still keep.
const freshKey = (): string => {
  made += 1
  return `sending-${Date.now().toString(36)}-${made}`
}

/** The file one of its messages is of; none once the app was closed. */
const fileOf = ({ send }: Outgoing, index: number): File | undefined =>
  send._tag === 'Media'
    ? send.args.file
    : send._tag === 'Album'
      ? send.args.files[index]
      : undefined

/** Whether nothing else is on its way to its chat, here or in the network's
 *  client. */
const isAlone = (model: Model, { key, chatId }: Outgoing): boolean =>
  !model.outgoing.some(item => item.chatId === chatId && item.key !== key) &&
  model.faces
    .find(face => face.id === chatId)
    ?.lines.some(line => line.sending === true) !== true

/** Runs a send, and reads what its messages show. */
const go = ($: Step, sending: Outgoing): Step => {
  const looks = sending.lines.flatMap((line, index) => {
    const file = fileOf(sending, index)
    const { id, media } = line
    return id !== undefined &&
      file !== undefined &&
      media !== undefined &&
      isVisual(media.kind) &&
      media.width === 0
      ? [LookAtOutgoing.make({ id, file })]
      : []
  })
  const { key, send } = sending
  const own = {
    sending: key,
    ...(isAlone($.model, sending) ? { alone: true } : {}),
  }
  return send._tag === 'Album'
    ? $.run(SendAlbum.make({ ...send.args, ...own }), ...looks)
    : send._tag === 'Media'
      ? $.run(SendMedia.make({ ...send.args, ...own }), ...looks)
      : $
}

const start = ($: Step, sending: Outgoing, files: Record<string, string>) =>
  go(
    $.evolve({
      outgoing: outgoing => [...outgoing, sending],
      files: known => ({ ...known, ...files }),
    }),
    sending,
  )

/** Sends one file: its message shows at once. */
export const sendFile = (
  $: Step,
  args: Extract<Outgoing['send'], { _tag: 'Media' }>['args'],
): Step => {
  const key = freshKey()
  const line = lineOf($.model, args.chatId, `${key}-0`, args)
  return start(
    $,
    {
      key,
      accountId: args.accountId,
      chatId: args.chatId,
      send: { _tag: 'Media', args },
      lines: [line],
      arrived: {},
    },
    shownAtOnce(args.accountId, line, args),
  )
}

/** Sends photos and videos as one album, which shows at once. */
export const sendFiles = (
  $: Step,
  args: Extract<Outgoing['send'], { _tag: 'Album' }>['args'],
): Step => {
  const key = freshKey()
  const picked = args.files.map((file, index) => ({
    file,
    kind: kindForFile(file),
    caption: index === 0 ? args.caption : '',
    covered: args.covered,
    ...(index === 0 ? { replyTo: args.replyTo, options: args.options } : {}),
  }))
  const lines = picked.map((item, index) =>
    lineOf($.model, args.chatId, `${key}-${index}`, item, key),
  )
  return start(
    $,
    {
      key,
      accountId: args.accountId,
      chatId: args.chatId,
      send: { _tag: 'Album', args },
      lines,
      arrived: {},
    },
    Object.assign(
      {},
      ...lines.map((line, index) => {
        const item = picked[index]
        return item === undefined ? {} : shownAtOnce(args.accountId, line, item)
      }),
    ),
  )
}

/** The messages on their way in a chat that nothing else shows yet. */
const waiting = (outgoing: ReadonlyArray<Outgoing>, chatId: string) =>
  outgoing
    .filter(item => item.chatId === chatId)
    .flatMap(item =>
      item.lines.filter(
        line => line.id !== undefined && !(line.id in item.arrived),
      ),
    )

/** A thread's messages, those on their way at its end. A thread scrolled
 *  back to an older part does not reach its end. */
export const withOutgoing = (
  model: Model,
  chatId: string,
  face: { readonly lines: ReadonlyArray<ChatLine>; readonly newer?: unknown },
): ReadonlyArray<ChatLine> => {
  if (model.outgoing.length === 0 || face.newer !== undefined) {
    return face.lines
  }
  const own = waiting(model.outgoing, chatId)
  return own.length === 0 ? face.lines : [...face.lines, ...own]
}

const evolveLine = (
  $: Step,
  id: string,
  f: (line: ChatLine) => ChatLine,
): Step =>
  $.evolve({
    outgoing: outgoing =>
      outgoing.map(item =>
        item.lines.some(line => line.id === id)
          ? {
              ...item,
              lines: item.lines.map(line => (line.id === id ? f(line) : line)),
            }
          : item,
      ),
  })

/**
 * Whether a file has an address in the page. One that has keeps it: another
 * for the same file would start a video that plays anew.
 */
export const hasAddress = (url: string | undefined): boolean =>
  url !== undefined && url !== '' && url !== 'failed'

/**
 * Whether the network's file may show the picked one: not while it has an
 * address, and not the MP4 Telegram makes of a GIF, which plays as a video.
 */
export const takesPicked = (url: string | undefined, media: Media): boolean =>
  !hasAddress(url) && (media.kind !== 'animation' || media.mime === 'image/gif')

/** What the page's own message shows goes on showing in the network's. */
const withPictures = (
  $: Step,
  accountId: string,
  own: Media | undefined,
  media: Media | undefined,
): Step => {
  if (own === undefined || media === undefined) {
    return $
  }
  const picture = $.model.files[fileKey(accountId, own.fileId)]
  const still =
    own.thumbFileId === undefined
      ? undefined
      : $.model.files[fileKey(accountId, own.thumbFileId)]
  return $.evolve({
    files: files => ({
      ...files,
      ...(picture === undefined ||
      !hasAddress(picture) ||
      !takesPicked(files[fileKey(accountId, media.fileId)], media)
        ? {}
        : { [fileKey(accountId, media.fileId)]: picture }),
      ...(still === undefined ||
      media.thumbFileId === undefined ||
      hasAddress(files[fileKey(accountId, media.thumbFileId)])
        ? {}
        : { [fileKey(accountId, media.thumbFileId)]: still }),
    }),
  })
}

// How a network may keep what was sent: a round video as a video, a song as
// a file.
const looksLike = (own: Media, media: Media): boolean =>
  own.kind === media.kind || isVisual(own.kind) === isVisual(media.kind)

/**
 * A message of this account came as news of its chat. When it is new there,
 * it is the first one on its way there with its words: that one hides. A
 * wrong guess (the same words sent from another device at that moment) ends
 * with the send's own answer.
 */
export const cameIn = (
  $: Step,
  accountId: string,
  chatId: string,
  line: ChatLine,
  oldId?: string,
): Step => {
  const { id, media } = line
  const { model } = $
  if (
    !model.outgoing.some(item => item.send._tag !== 'Gone') ||
    !line.mine ||
    id === undefined ||
    media === undefined
  ) {
    return $
  }
  const ids = [id, ...(oldId === undefined ? [] : [oldId])]
  const known =
    ids.some(item => model.replacedIds.includes(inChat(chatId, item))) ||
    model.faces.some(
      face =>
        face.id === chatId &&
        face.lines.some(item => item.id !== undefined && ids.includes(item.id)),
    )
  if (known) {
    return $
  }
  const own = waiting(model.outgoing, chatId).find(
    item =>
      item.failed === undefined &&
      item.text === line.text &&
      item.media !== undefined &&
      looksLike(item.media, media),
  )
  const ownId = own?.id
  return ownId === undefined
    ? $
    : withPictures($, accountId, own?.media, media).evolve({
        messageRows: rows => movedRow(rows, ownId, id),
        outgoing: outgoing =>
          outgoing.map(item =>
            item.lines.some(known => known.id === ownId)
              ? { ...item, arrived: { ...item.arrived, [ownId]: id } }
              : item,
          ),
      })
}

/**
 * A client tells how far a file is up that no message has: one that uploads
 * before there is a message (WhatsApp's) is at the first file on its way.
 */
export const progressed = (
  $: Step,
  accountId: string,
  fileId: number,
): Step => {
  const { model } = $
  if (
    model.outgoing.length === 0 ||
    fileKey(accountId, fileId) in model.transfers ||
    model.faces.some(face =>
      face.lines.some(line => line.media?.fileId === fileId),
    ) ||
    model.outgoing.some(item =>
      item.lines.some(line => line.media?.fileId === fileId),
    )
  ) {
    return $
  }
  const own = model.outgoing
    .filter(item => item.accountId === accountId)
    .flatMap(item =>
      item.lines.filter(
        line => line.id === undefined || !(line.id in item.arrived),
      ),
    )
    .find(
      line =>
        line.sending === true &&
        line.media !== undefined &&
        isPicked(line.media.fileId),
    )
  const ownId = own?.id
  const media = own?.media
  return ownId === undefined || media === undefined
    ? $
    : evolveLine(
        withPictures($, accountId, media, { ...media, fileId }),
        ownId,
        line => ({ ...line, media: { ...media, fileId } }),
      )
}

/**
 * A send was answered with the network's messages: they take the place of
 * the page's own. `moved` says a message's id changed (what was open of it
 * stays open).
 */
export const answered = (
  $: Step,
  key: string | undefined,
  lines: ReadonlyArray<ChatLine>,
  moved: (step: Step, chatId: string, oldId: string, line: ChatLine) => Step,
): { step: Step; lines: ReadonlyArray<ChatLine>; own: boolean } => {
  const sending = $.model.outgoing.find(item => item.key === key)
  if (sending === undefined) {
    return { step: $, lines, own: false }
  }
  const { accountId, chatId } = sending
  // A video's still shows until the network's own is there, if it has none.
  const kept = lines.map((line, index): ChatLine => {
    const still = sending.lines[index]?.media?.thumbFileId
    return line.media === undefined ||
      line.media.thumbFileId !== undefined ||
      still === undefined ||
      !(fileKey(accountId, still) in $.model.files)
      ? line
      : { ...line, media: { ...line.media, thumbFileId: still } }
  })
  const step = kept.reduce<Step>((next, line, index) => {
    const own = sending.lines[index]
    return own?.id === undefined
      ? next
      : moved(
          withPictures(next, accountId, own.media, line.media),
          chatId,
          own.id,
          line,
        )
  }, $)
  return { step: drop(step, sending.key), lines: kept, own: true }
}

const drop = ($: Step, key: string): Step =>
  $.evolve({ outgoing: outgoing => outgoing.filter(item => item.key !== key) })

/** A send failed. Its message says so; undefined when there is none. */
export const failed = (
  $: Step,
  key: string | undefined,
  error: string,
): Step | undefined => {
  const sending = $.model.outgoing.find(item => item.key === key)
  if (sending === undefined) {
    return undefined
  }
  // The network may have said so itself, in a message of its own.
  const told = Object.values(sending.arrived).some(
    id => lineIn($.model, sending.chatId, id)?.failed !== undefined,
  )
  const said = $.evolve({ error })
  return told
    ? drop(said, sending.key)
    : said.evolve({
        outgoing: outgoing =>
          outgoing.map(item =>
            item.key === sending.key
              ? {
                  ...item,
                  arrived: {},
                  lines: item.lines.map(({ sending: _sending, ...line }) => ({
                    ...line,
                    failed: { error, retry: true },
                  })),
                }
              : item,
          ),
      })
}

const owner = (model: Model, messageId: string): Outgoing | undefined =>
  model.outgoing.find(item => item.lines.some(line => line.id === messageId))

/** Sends a failed one again, with what goes with it; undefined when the
 *  message is not one of these. */
export const sendAgain = ($: Step, messageId: string): Step | undefined => {
  const sending = owner($.model, messageId)
  if (sending === undefined) {
    return undefined
  }
  if (sending.send._tag === 'Gone') {
    return $
  }
  const again: Outgoing = {
    ...sending,
    lines: sending.lines.map(({ failed: _failed, ...line }) => ({
      ...line,
      sending: true,
    })),
  }
  return go(
    $.evolve({
      error: '',
      // At the end, as it goes after what was sent since.
      outgoing: outgoing => [
        ...outgoing.filter(item => item.key !== sending.key),
        again,
      ],
    }),
    again,
  )
}

/** Removes one that failed; undefined when the message is not one of these. */
export const remove = ($: Step, messageId: string): Step | undefined => {
  const sending = owner($.model, messageId)
  return sending === undefined
    ? undefined
    : drop($, sending.key).run(ForgetOutgoing.make({ keys: [sending.key] }))
}

/** What an account had on its way goes with it (what this device kept of it
 *  goes as it is logged out: commands.ts `LogOut`). */
export const forgetAccount = ($: Step, accountId: string): Step =>
  $.evolve({
    outgoing: outgoing => outgoing.filter(item => item.accountId !== accountId),
  })

/** What was on its way when the app last closed, as the page starts. */
export const restored = (): Array<Outgoing> =>
  Kept.readKept().map(item => ({
    key: item.key,
    accountId: item.accountId,
    chatId: item.chatId,
    send: { _tag: 'Gone' as const, alone: item.alone === true, at: Kept.now() },
    lines: item.files.map(({ kind, name, mime, size }, index) => {
      const { sending: _sending, ...line } = lineOf(
        undefined,
        item.chatId,
        `${item.key}-${index}`,
        {
          file: { name, type: mime, size },
          kind,
          caption: index === 0 ? item.caption : '',
        },
        item.files.length > 1 ? item.key : undefined,
        item.date,
      )
      return {
        ...line,
        failed: {
          error: english('The app closed before it was sent'),
          retry: false,
        },
      }
    }),
    arrived: {},
  }))

// How long after it was picked a message without its size may still be it:
// a network that makes photos and videos anew has only their time to go by.
const REMADE_SECONDS = 2 * 60

// Networks write a name their own way ("my_file.pdf").
const plainName = (name: string): string =>
  name.toLowerCase().replaceAll(/[^\p{L}\p{N}]/gu, '')

/**
 * Whether a message of the network is the file the app closed on. Its size
 * says so. Without it, only for a photo or video (made anew by the network),
 * and only when it was sent at that time, before this page started, and no
 * other file was on its way there. Unsure is no: a "Not sent" too many is
 * seen and removed, one too few hides that nobody got the file.
 */
const isSentAs = (
  own: ChatLine,
  { alone, at }: { readonly alone: boolean; readonly at: number },
  line: ChatLine,
): boolean => {
  if (own.media === undefined || line.media === undefined) {
    return false
  }
  const since = own.date ?? Number.POSITIVE_INFINITY
  const date = line.date ?? 0
  if (
    !line.mine ||
    line.text !== own.text ||
    line.media.kind !== own.media.kind ||
    date < since ||
    (line.media.name !== '' &&
      plainName(line.media.name) !== plainName(own.media.name))
  ) {
    return false
  }
  return (
    line.media.size === own.media.size ||
    (isVisual(own.media.kind) &&
      alone &&
      date <= Math.min(since + REMADE_SECONDS, at))
  )
}

/**
 * Messages of a chat: one marked as closed with the app may be among them,
 * sent after all. It is not shown twice. One message stands for one file:
 * with fewer messages than files they could be, which one went is unknown,
 * and all stay marked.
 */
export const turnedUp = (
  $: Step,
  chatId: string,
  lines: ReadonlyArray<ChatLine>,
): Step => {
  const gone = $.model.outgoing.flatMap(item =>
    item.send._tag === 'Gone' && item.chatId === chatId
      ? [{ key: item.key, lines: item.lines, send: item.send }]
      : [],
  )
  if (gone.length === 0) {
    return $
  }
  // An album's may have come one by one, or lie on two pages.
  const ids = new Set(lines.map(line => line.id))
  const face = $.model.faces.find(known => known.id === chatId)
  const known = [
    ...(face?.lines ?? []).filter(line => !ids.has(line.id)),
    ...lines,
  ]
  const files = gone.flatMap(({ key, lines: own, send }) =>
    own.map(line => ({
      key,
      found: new Set(known.filter(other => isSentAs(line, send, other))),
    })),
  )
  const went = files.map(
    ({ found }) =>
      found.size > 0 &&
      files.filter(other => [...other.found].some(line => found.has(line)))
        .length <= found.size,
  )
  const keys = gone
    .map(item => item.key)
    .filter(key =>
      files.every((file, index) => file.key !== key || went[index]),
    )
  return keys.length === 0
    ? $
    : $.evolve({
        outgoing: outgoing => outgoing.filter(item => !keys.includes(item.key)),
      }).run(ForgetOutgoing.make({ keys }))
}

export const outgoingHandlers = () => ({
  SawOutgoing: (
    $: Step,
    message: Extract<Message, { _tag: 'SawOutgoing' }>,
  ): Step => {
    const { id, size, still, picture } = message
    if (picture !== undefined) {
      // The network's message may show the picked file already.
      const { picture: _picture, ...rest } = message
      return outgoingHandlers().SawOutgoing(
        $.evolve({
          files: files =>
            Object.fromEntries(
              Object.entries(files).map(([key, url]) => [
                key,
                url === picture.was ? picture.now : url,
              ]),
            ),
        }),
        rest,
      )
    }
    const sending = owner($.model, id)
    const media = sending?.lines.find(line => line.id === id)?.media
    if (sending === undefined || media === undefined) {
      return $
    }
    const { accountId } = sending
    const file = fileOf(
      sending,
      sending.lines.findIndex(line => line.id === id),
    )
    const seen = evolveLine($, id, line => ({
      ...line,
      media: { ...media, ...size },
    }))
    return still === undefined ||
      file === undefined ||
      media.thumbFileId === undefined
      ? seen
      : seen.evolve({
          files: {
            ...seen.model.files,
            [fileKey(accountId, media.thumbFileId)]: still,
            // The viewer plays the picked file itself.
            [fileKey(accountId, media.fileId)]: urlOf(file),
          },
        })
  },
})

/** A message on its way, by its id. */
export const outgoingLine = (
  model: Model,
  chatId: string,
  messageId: string,
): ChatLine | undefined =>
  isOutgoing(messageId)
    ? model.outgoing
        .filter(item => item.chatId === chatId)
        .flatMap(item => item.lines)
        .find(line => line.id === messageId)
    : undefined
