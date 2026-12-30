/**
 * Chats read from their notification in ghost mode, in the Android app. It
 * may run without this page then, so it keeps which, and up to when
 * (crates/share/src/noticed.rs), until the page asks: as it starts, when the
 * app comes back on screen, and at once when it is told (`NOTICED_EVENT`).
 * From then on they are what was read on this device (readHere.ts).
 *
 * The other way round, the app is told all that was read here
 * (`seenHere`): the network counts it as unread still, and what the app
 * notifies of goes by the network.
 */
import * as Effect from 'effect/Effect'
import * as Schema from 'effect/Schema'
import * as Stream from 'effect/Stream'
import { Command, type Component, Subscription } from 'effect/ui'
import { HtmlSubscription } from 'effect/ui/html'

import { facesById } from './chatFace'
import type { Model } from './main'
import { Message } from './message'
import { type ReadHere, since } from './readHere'
import { invoke } from './telegram'
import { isThread, isTopic } from './topics'
import { readForumHere } from './topicsHere'

/** Sent by the Android app after "Mark as read" or a reply (PushWork.kt). */
export const NOTICED_EVENT = 'crm:read-here'

/** Chats by id, each read up to a time (Unix seconds). */
export const NoticeReads = Schema.Record(Schema.String, Schema.Number)
export type NoticeReads = typeof NoticeReads.Type

const decode = Schema.decodeUnknownPromise(NoticeReads)

/** What waits, but for what the page has by now. */
const ask = (taken: NoticeReads) =>
  Effect.tryPromise(async () =>
    decode(await invoke('across', { command: 'read_here', args: { taken } })),
  ).pipe(
    Effect.match({
      onSuccess: (reads): Message =>
        Object.keys(reads).length === 0
          ? Message.CompletedQuietly()
          : Message.FoundNoticeReads({ reads }),
      // It waits there for the next time.
      onFailure: () => Message.CompletedQuietly(),
    }),
  )

export const TakeNoticeReads = Command.make(
  'TakeNoticeReads',
  { args: { taken: NoticeReads } },
  ({ taken }) => ask(taken),
)

export const noticedSubscriptions = (
  model: Pick<
    Model,
    'androidApp' | 'fixturePreview' | 'starting' | 'visible' | 'accounts'
  >,
) =>
  !model.androidApp ||
  model.fixturePreview ||
  model.starting ||
  model.accounts.length === 0
    ? []
    : [
        ...(model.visible
          ? [
              Subscription.make('noticed', 'visible', () =>
                Stream.fromEffect(ask({})),
              ),
            ]
          : []),
        HtmlSubscription.onCustomEvent(NOTICED_EVENT, Message.ReadFromNotice()),
      ]

type Reads = Readonly<Record<string, ReadHere>>

/** The chats that were read here, each up to when. */
export const seenHere = (
  model: Pick<Model, 'faces' | 'readHere'>,
): NoticeReads => {
  const faces = facesById(model.faces)
  return Object.fromEntries(
    Object.entries(model.readHere).flatMap(([chatId, read]) =>
      read.date === undefined ||
      (isThread(chatId) && !isTopic(chatId)) ||
      // Of a forum, one topic may have been read, and another not: each is
      // told by itself.
      (faces.get(chatId)?.forum === true && read.whole !== true)
        ? []
        : [[chatId, read.date] as const],
    ),
  )
}

/** How many changes this page told the app. */
let told = 0

const tellSeen = (reads: NoticeReads) =>
  Effect.tryPromise(async () => {
    await invoke('across', {
      command: 'seen_here',
      // Two changes on their way may overtake each other.
      args: { reads, page: String(performance.timeOrigin), nth: ++told },
    })
    const bridge: unknown = Reflect.get(globalThis, 'CrmAndroid')
    if (typeof bridge === 'object' && bridge !== null) {
      const seen: unknown = Reflect.get(bridge, 'seenHere')
      if (typeof seen === 'function') {
        Reflect.apply(seen, bridge, [])
      }
    }
  }).pipe(
    // Told again with the next change.
    Effect.match({
      onSuccess: () => Message.CompletedQuietly(),
      onFailure: () => Message.CompletedQuietly(),
    }),
  )

export const seenSubscriptions = (
  model: Pick<
    Model,
    'accounts' | 'faces' | 'fixturePreview' | 'inApp' | 'readHere' | 'starting'
  >,
) => {
  if (
    !model.inApp ||
    model.fixturePreview ||
    model.starting ||
    model.accounts.length === 0
  ) {
    return []
  }
  const reads = seenHere(model)
  return [
    Subscription.make('seen-here', JSON.stringify(reads), () =>
      Stream.fromEffect(tellSeen(reads)),
    ),
  ]
}

/** A chat was read here, up to `date`; what is newer is unread still. */
const readUpTo = (
  model: Pick<Model, 'faces' | 'topics'>,
  reads: Reads,
  chatId: string,
  date: number,
): Reads => {
  const was = reads[chatId]
  const face = model.faces.find(known => known.id === chatId)
  if (was?.date !== undefined && was.date > date) {
    return reads
  }
  if (face === undefined) {
    // All that the network's first word on it counts, but for what is newer.
    return {
      ...reads,
      [chatId]: { ...was, count: Number.MAX_SAFE_INTEGER, date },
    }
  }
  const all: ReadHere = {
    count: face.unread,
    date,
    ...(face.markedUnread === true ? { marked: true } : {}),
  }
  const newer = Math.max(
    since(face, all),
    face.lines.filter(
      line =>
        !line.mine && line.service === undefined && (line.date ?? 0) > date,
    ).length,
  )
  const next = {
    ...reads,
    [chatId]: { ...all, count: Math.max(0, face.unread - newer) },
  }
  return face.forum === true ? readForumHere(model, next, face, date) : next
}

/** The chats the app says were read, of the accounts that are here. */
export const foundNoticeReads = (
  $: Component.Step<Model, Message, never>,
  reads: NoticeReads,
): Component.Step<Model, Message, never> => {
  const { model } = $
  const here = Object.entries(reads).filter(([chatId]) =>
    model.accounts.some(account => chatId.startsWith(`${account.id}:`)),
  )
  return $.evolve({
    readHere: current =>
      here.reduce(
        (all, [chatId, date]) => readUpTo(model, all, chatId, date),
        current,
      ),
  }).run(TakeNoticeReads.make({ taken: reads }))
}
