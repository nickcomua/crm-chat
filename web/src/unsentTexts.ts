/*
 * Texts on their way out as the app closes. The message field is emptied as
 * soon as a text is sent or scheduled, before the network's client has it: an
 * app that ends in that moment took the text with it, without a word. So
 * this device keeps each text until the client has answered for it. What is
 * still kept at the next start is looked for in its chat (or among its
 * scheduled messages), and what is not there comes back to the message field,
 * said as such. Files have their own (outgoingKept.ts).
 */
import * as Effect from 'effect/Effect'
import * as Option from 'effect/Option'
import * as Schema from 'effect/Schema'
import { Command, type Component } from 'effect/ui'

import type { ChatLine } from './chatFace'
import type { Model } from './main'
import { Message } from './message'
import { Schedule, SendOptions } from './sendOptions'
import { lineFrom, loadMessages, scheduledMessages } from './telegram'
import type { UnsentText } from './unsentSchema'
import { t } from './words'

type Step = Component.Step<Model, Message, never>

export const TEXTS_KEY = 'crm-chat.outgoing-texts'
/** The newest that are kept. */
const MOST = 50
/** How far a network's clock may be behind this device's, in seconds. */
const CLOCKS_APART = 5 * 60
/** When the chat is looked at again, in ms after the look before: a client
 *  that has just started fetches what it missed first. */
const LOOKS = [0, 1000, 1000, 2000, 4000]

export const KeptText = Schema.Struct({
  key: Schema.String,
  accountId: Schema.String,
  chatId: Schema.String,
  /** Unix seconds. */
  date: Schema.Number,
  text: Schema.String,
  replyTo: Schema.optional(Schema.String),
  schedule: Schema.optional(Schedule),
  /** The part it answers, or the other chat it answers in. */
  answers: Schema.optional(SendOptions),
  /** How many messages with this text the chat had already (`alike`). */
  before: Schema.optional(Schema.Number),
})
export type KeptText = typeof KeptText.Type

const decode = Schema.decodeUnknownOption(
  Schema.fromJsonString(Schema.Array(KeptText)),
)

export const readTexts = (): ReadonlyArray<KeptText> => {
  try {
    return Option.getOrElse(
      decode(localStorage.getItem(TEXTS_KEY) ?? '[]'),
      () => [],
    )
  } catch {
    // No storage here (blocked): nothing is kept.
    return []
  }
}

const write = (kept: ReadonlyArray<KeptText>) => {
  try {
    if (kept.length === 0) {
      localStorage.removeItem(TEXTS_KEY)
    } else {
      localStorage.setItem(TEXTS_KEY, JSON.stringify(kept.slice(-MOST)))
    }
  } catch {
    // Storage is blocked or full: the text is sent all the same.
  }
}

/** Texts this page is sending now: not lost, however long they take. */
const going = new Set<string>()

/** Keeps a text that is on its way; what is answered lets it go again. */
export const keepText = (text: Omit<KeptText, 'key' | 'date'>): string => {
  const key = crypto.randomUUID()
  going.add(key)
  write([...readTexts(), { ...text, key, date: Math.floor(Date.now() / 1000) }])
  return key
}

export const forgetTexts = (keys: ReadonlyArray<string>): void => {
  for (const key of keys) {
    going.delete(key)
  }
  const kept = readTexts()
  if (kept.some(item => keys.includes(item.key))) {
    write(kept.filter(item => !keys.includes(item.key)))
  }
}

/** Nothing of an account that was logged out stays. */
export const forgetTextsOf = (accountId: string): void =>
  forgetTexts(
    readTexts()
      .filter(item => item.accountId === accountId)
      .map(item => item.key),
  )

/** The accounts that had a text on its way when the app last closed. */
export const accountsWithTexts = (): Array<string> => [
  ...new Set(readTexts().map(item => item.accountId)),
]

/** A text as any network gives it back: marks of formatting and spaces are
 *  each network's own. One of signs alone is taken as it is. */
const plain = (text: string): string =>
  text.toLowerCase().replaceAll(/[^\p{L}\p{N}]/gu, '') ||
  text.replaceAll(/\s/gu, '')

/** How many of these are the person's own with this text, from `since` on. */
export const alike = (
  lines: ReadonlyArray<ChatLine>,
  text: string,
  since: number,
): number =>
  lines.filter(
    line =>
      line.mine &&
      line.media === undefined &&
      (line.date ?? 0) >= since - CLOCKS_APART &&
      plain(line.text) === plain(text),
  ).length

/** The place a kept text went to: its chat, or a time in it. */
const placeOf = ({ chatId, text, schedule }: KeptText): string =>
  JSON.stringify([
    chatId,
    plain(text),
    schedule?._tag,
    schedule?._tag === 'At' ? schedule.date : 0,
  ])

/** How many of the texts kept for one place turned up there. */
const arrived = (
  first: KeptText,
  thread: ReadonlyArray<ChatLine>,
  waiting: ReadonlyArray<ChatLine>,
): number => {
  const { schedule, text } = first
  if (schedule === undefined) {
    return alike(thread, text, first.date) - (first.before ?? 0)
  }
  const there = waiting.filter(
    line =>
      plain(line.text) === plain(text) &&
      line.scheduled?._tag === schedule._tag &&
      (line.scheduled._tag !== 'At' ||
        schedule._tag !== 'At' ||
        Math.abs(line.scheduled.date - schedule.date) < 60),
  ).length
  // Its time may have come meanwhile.
  const since = schedule._tag === 'At' ? schedule.date : first.date
  return there + alike(thread, text, since)
}

/** Looks once for what is kept of an account; answers what is not there.
 *  All of it stays kept until the last look: which of two like ones went is
 *  known by their number alone. */
const look = async (
  accountId: string,
): Promise<{
  readonly missing: ReadonlyArray<KeptText>
  readonly unseen: ReadonlySet<string>
  readonly looked: ReadonlyArray<string>
}> => {
  const kept = readTexts().filter(
    item => item.accountId === accountId && !going.has(item.key),
  )
  const places = new Map<string, Array<KeptText>>()
  for (const item of kept) {
    const place = placeOf(item)
    places.set(place, [...(places.get(place) ?? []), item])
  }
  const unseen = new Set<string>()
  const missing: Array<KeptText> = []
  for (const texts of places.values()) {
    const [first] = texts
    if (first === undefined) {
      continue
    }
    try {
      const [thread, waiting] = await Promise.all([
        loadMessages(accountId, first.chatId),
        first.schedule === undefined
          ? []
          : scheduledMessages(accountId, first.chatId),
      ])
      const found = Math.max(
        0,
        arrived(first, thread.map(lineFrom), waiting.map(lineFrom)),
      )
      missing.push(...texts.slice(found))
    } catch {
      // The client is not ready, or has no such chat (any more).
      unseen.add(first.chatId)
      missing.push(...texts)
    }
  }
  return { missing, unseen, looked: kept.map(item => item.key) }
}

/** Finds what of an account's texts did not go before the app closed. */
export const FindUnsent = Command.make(
  'FindUnsent',
  { args: { accountId: Schema.String } },
  ({ accountId }) =>
    Effect.promise(async () => {
      let last: Awaited<ReturnType<typeof look>> | undefined
      for (const wait of LOOKS) {
        await new Promise(resolve => {
          setTimeout(resolve, wait)
        })
        last = await look(accountId)
        if (last.missing.length === 0) {
          break
        }
      }
      const { missing = [], unseen = new Set<string>() } = last ?? {}
      forgetTexts(last?.looked ?? [])
      return Message.FoundUnsent({
        unsent: missing.map(({ chatId, text, replyTo, schedule, answers }) => ({
          chatId,
          text,
          ...(replyTo === undefined ? {} : { replyTo }),
          ...(answers === undefined ? {} : { answers }),
          scheduled: schedule !== undefined,
          sure: !unseen.has(chatId),
        })),
      })
    }),
)

/** Looks once per start for the texts of the accounts that are here now. */
export const findUnsent = (step: Step): Step => {
  const { model } = step
  const here = model.unsentOf.filter(id =>
    model.accounts.some(account => account.id === id),
  )
  return here.length === 0
    ? step
    : step
        .evolve({
          unsentOf: ids => ids.filter(id => !here.includes(id)),
        })
        .run(...here.map(accountId => FindUnsent.make({ accountId })))
}

/** What the page says of texts that came back to their chats' fields. */
export const unsentNotice = (
  unsent: ReadonlyArray<UnsentText>,
  title: (chatId: string) => string,
): string => {
  const [first] = unsent
  if (first === undefined) {
    return ''
  }
  const chats = [...new Set(unsent.map(item => title(item.chatId)))]
  const many = unsent.length > 1
  const scheduled = unsent.every(item => item.scheduled)
  const sure = unsent.every(item => item.sure)
  const values = { chats: chats.join(', ') }
  if (many) {
    return sure
      ? scheduled
        ? t(
            'The app closed before your messages to {chats} were scheduled. They are back in the message field.',
            values,
          )
        : t(
            'The app closed before your messages to {chats} were sent. They are back in the message field.',
            values,
          )
      : scheduled
        ? t(
            'The app closed as your messages to {chats} were being scheduled: look whether they went. They are back in the message field.',
            values,
          )
        : t(
            'The app closed as your messages to {chats} were being sent: look whether they went. They are back in the message field.',
            values,
          )
  }
  return sure
    ? scheduled
      ? t(
          'The app closed before your message to {chats} was scheduled. It is back in the message field.',
          values,
        )
      : t(
          'The app closed before your message to {chats} was sent. It is back in the message field.',
          values,
        )
    : scheduled
      ? t(
          'The app closed as your message to {chats} was being scheduled: look whether it went. It is back in the message field.',
          values,
        )
      : t(
          'The app closed as your message to {chats} was being sent: look whether it went. It is back in the message field.',
          values,
        )
}
