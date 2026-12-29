/*
 * The last pictures that failed, kept on this device: a failure is seen long
 * before anybody can look for its cause, and the app's own log is gone by
 * then. When, what kind of failure, which network, how it ended, and whether
 * it was a picture that came or one of one's own: no name, id or address.
 *
 * One line is one picture, however often it was asked for. Which picture a
 * line is about is known to this page only, and not kept.
 */
import * as Effect from 'effect/Effect'
import * as Option from 'effect/Option'
import * as Schema from 'effect/Schema'
import { Command } from 'effect/ui'
import type { Html } from 'effect/ui/html'

import type { Model } from './main'
import { Message } from './message'
import type { PictureReport } from './pictureLogSchema'
import { actionRow, settingsGroup } from './settingsParts'
import { networkOf } from './telegram'
import { t } from './words'

const KEY = 'crm-chat.picture-failures'
/** The newest that are kept. */
const MOST = 50
/** The same picture failing within this time is the same failure. */
const SAME_MS = 200_000
/** Photos sent together fail together: one line. */
const TOGETHER_MS = 5_000

const Failure = Schema.Struct({
  /** Ms since the epoch; no two lines have the same. */
  at: Schema.Number,
  network: Schema.String,
  what: Schema.Literals(['picture', 'own preview', 'sending']),
  why: Schema.String,
  tries: Schema.Number,
  end: Schema.Literals(['trying', 'given up', 'came again']),
})
type Failure = typeof Failure.Type

const decode = Schema.decodeUnknownOption(
  Schema.fromJsonString(Schema.Array(Failure)),
)

const read = (): ReadonlyArray<Failure> => {
  try {
    return Option.getOrElse(decode(localStorage.getItem(KEY) ?? '[]'), () => [])
  } catch {
    // No storage here (blocked): nothing is kept.
    return []
  }
}

const write = (failures: ReadonlyArray<Failure>) => {
  try {
    localStorage.setItem(KEY, JSON.stringify(failures.slice(-MOST)))
  } catch {
    // Storage is blocked or full: the list is only a help.
  }
}

/** The line of each picture that failed in this page, by its key. */
const lines = new Map<string, number>()

/** Keeps that a picture failed; `key` tells it from others in this page. */
export const keepFailure = (
  key: string,
  failure: Pick<Failure, 'what' | 'why' | 'end'> & {
    readonly accountId: string
  },
  now = Date.now(),
): void => {
  const known = read()
  const { accountId, ...told } = failure
  const network = networkOf(accountId)
  const before = known.find(
    ({ at, ...line }) =>
      (at === lines.get(key) && now - at < SAME_MS) ||
      (told.what === 'sending' &&
        line.what === 'sending' &&
        line.network === network &&
        line.end !== 'came again' &&
        now - at < TOGETHER_MS),
  )
  const at = before?.at ?? Math.max(now, (known.at(-1)?.at ?? 0) + 1)
  lines.set(key, at)
  write(
    before === undefined
      ? [...known, { ...told, at, network, tries: 1 }]
      : known.map(line =>
          line === before ? { ...line, ...told, tries: line.tries + 1 } : line,
        ),
  )
}

/** It is here after all. Nothing happens for one that never failed. */
export const cameAgain = (key: string): void => {
  const at = lines.get(key)
  if (at !== undefined) {
    lines.delete(key)
    write(
      read().map(line =>
        line.at === at ? { ...line, end: 'came again' as const } : line,
      ),
    )
  }
}

const two = (value: number): string => String(value).padStart(2, '0')

const moment = (at: number): string => {
  const date = new Date(at)
  return `${date.getFullYear()}-${two(date.getMonth() + 1)}-${two(date.getDate())} ${two(date.getHours())}:${two(date.getMinutes())}:${two(date.getSeconds())}`
}

/** The list as text, for whoever looks for the cause: in English, as the
 *  crash report is. */
export const pictureReport = (): PictureReport => {
  const failures = read()
  const here = new Set(lines.values())
  return {
    count: failures.length,
    text: failures
      .map(({ at, network, what, why, tries, end }) =>
        [
          moment(at),
          network,
          what,
          why,
          `failed ${tries}x`,
          end === 'trying' && !here.has(at) ? 'the app closed first' : end,
        ].join(', '),
      )
      .join('\n'),
  }
}

export const LoadPictureReport = Command.make('LoadPictureReport', {}, () =>
  Effect.sync(() => Message.LoadedPictureReport({ report: pictureReport() })),
)

/** On the settings' page about data, beside the last crash (crash.ts). */
export const pictureSettings = (model: Model, h: Html.H<Message>) =>
  model.pictureReport.count === 0
    ? null
    : settingsGroup(
        {
          key: 'picture-failures',
          title: t('Pictures that failed: {count}', {
            count: model.pictureReport.count,
          }),
          hint: t(
            'The list is on this device only. It has the time, the kind of failure and the network, nothing from your chats.',
          ),
        },
        [
          actionRow(
            {
              label: t('Copy the report'),
              name: t('Copy the report about pictures'),
              message: Message.ClickedCopyPictureReport(),
            },
            h,
          ),
        ],
        h,
      )
