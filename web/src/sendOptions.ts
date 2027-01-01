/**
 * How a message is sent besides at once (crates/telegram's `schedule.rs`):
 * without sound, at a time, or when the other user is online, and the
 * words and dates for those. Schemas and pure functions only:
 * `chatFace.ts` imports this module, so it imports none of the page's.
 */
import * as Schema from 'effect/Schema'
import { UiSchema } from 'effect/ui'

import { locale, t } from './words'

/** When a scheduled message goes out: a Unix time, or once online. */
export const Schedule = UiSchema.TaggedEnum({
  At: { date: Schema.Number },
  WhenOnline: {},
})
export type Schedule = typeof Schedule.Type

/** A part of a message: its words, and where they start (UTF-16). */
export const Quote = Schema.Struct({
  text: Schema.String,
  position: Schema.Number,
})
export type Quote = typeof Quote.Type

/** What becomes of the link's card (crates/core `LinkCard`); what is not
 *  here is as the network does it. */
export const LinkChoice = Schema.Struct({
  off: Schema.optional(Schema.Boolean),
  large: Schema.optional(Schema.Boolean),
  above: Schema.optional(Schema.Boolean),
})
export type LinkChoice = typeof LinkChoice.Type

/** "Send without sound", "Schedule message", and what of a message, or a
 *  message of which other chat, is answered (replying.ts). */
export const SendOptions = Schema.Struct({
  silent: Schema.optional(Schema.Boolean),
  schedule: Schema.optional(Schedule),
  quote: Schema.optional(Quote),
  replyChat: Schema.optional(Schema.String),
  link: Schema.optional(LinkChoice),
  // An animation that plays when it arrives, by its id.
  effect: Schema.optional(Schema.String),
})
export type SendOptions = typeof SendOptions.Type

/** The options as crates/telegram's `SendOptions` reads them. */
export const sendOptionsArg = (options: SendOptions) => ({
  silent: options.silent === true,
  ...(options.link === undefined ? {} : { link: options.link }),
  ...(options.effect === undefined ? {} : { effect: options.effect }),
  ...(options.schedule === undefined
    ? {}
    : {
        schedule:
          options.schedule._tag === 'At'
            ? { _tag: 'At', date: options.schedule.date }
            : { _tag: 'WhenOnline' },
      }),
  ...(options.quote === undefined ? {} : { quote: options.quote }),
  ...(options.replyChat === undefined ? {} : { replyChat: options.replyChat }),
})

/** Telegram takes a scheduled time at most this far ahead. */
export const SCHEDULE_DAYS_MAX = 365

const pad = (value: number): string => value.toString().padStart(2, '0')

/** A date input's value (local `YYYY-MM-DD`) for a moment. */
export const dateValue = (date: Date): string =>
  `${date.getFullYear()}-${pad(date.getMonth() + 1)}-${pad(date.getDate())}`

/** A time input's value (local `HH:MM`) for a moment. */
export const timeValue = (date: Date): string =>
  `${pad(date.getHours())}:${pad(date.getMinutes())}`

/**
 * The picker's first choice: the next whole hour at least ten minutes
 * away, as a date and a time.
 */
export const defaultSchedule = (
  now: Date,
): { readonly date: string; readonly time: string } => {
  const at = new Date(now.getTime() + 10 * 60_000)
  at.setMinutes(0, 0, 0)
  at.setHours(at.getHours() + 1)
  return { date: dateValue(at), time: timeValue(at) }
}

/** A date and time typed in, as a Unix time; undefined when not a time. */
export const scheduledUnix = (
  date: string,
  time: string,
): number | undefined => {
  const day = /^(\d{4})-(\d{2})-(\d{2})$/.exec(date)
  const clock = /^(\d{2}):(\d{2})/.exec(time)
  if (day === null || clock === null) {
    return undefined
  }
  const at = new Date(
    Number(day[1]),
    Number(day[2]) - 1,
    Number(day[3]),
    Number(clock[1]),
    Number(clock[2]),
  )
  const unix = Math.floor(at.getTime() / 1000)
  return Number.isFinite(unix) ? unix : undefined
}

/** Why a time cannot be chosen; '' when it can. */
export const scheduleProblem = (
  unix: number | undefined,
  now: Date,
): string => {
  const seconds = Math.floor(now.getTime() / 1000)
  if (unix === undefined) {
    return t('Choose a date and a time')
  }
  if (unix <= seconds + 30) {
    return t('Choose a time in the future')
  }
  if (unix > seconds + SCHEDULE_DAYS_MAX * 86_400) {
    return t('Choose a time within a year')
  }
  return ''
}

const startOfDay = (date: Date): number =>
  new Date(date.getFullYear(), date.getMonth(), date.getDate()).getTime()

/** "today at 14:05", "tomorrow at 09:00", "on December 13 at 09:00". */
export const atLabel = (unix: number, now: Date): string => {
  const date = new Date(unix * 1000)
  const days = Math.round((startOfDay(date) - startOfDay(now)) / 86_400_000)
  const time = timeValue(date)
  if (days === 0) {
    return t('today at {time}', { time })
  }
  if (days === 1) {
    return t('tomorrow at {time}', { time })
  }
  const day = date.toLocaleDateString(locale('en-US'), {
    month: 'long',
    day: 'numeric',
    ...(date.getFullYear() === now.getFullYear() ? {} : { year: 'numeric' }),
  })
  return t('on {day} at {time}', { day, time })
}

/** When a scheduled message goes out, as its row says it. */
export const scheduleLabel = (schedule: Schedule, now: Date): string =>
  schedule._tag === 'WhenOnline'
    ? t('When online')
    : (() => {
        const label = atLabel(schedule.date, now)
        return label.charAt(0).toUpperCase() + label.slice(1)
      })()

/** The picker's button: "Send today at 14:05", as Telegram's says. */
export const sendAtLabel = (unix: number | undefined, now: Date): string =>
  unix === undefined
    ? t('Schedule')
    : t('Send {at}', { at: atLabel(unix, now) })
