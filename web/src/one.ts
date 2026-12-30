/**
 * Which chats of several own accounts are the same chat: the core's rule
 * (crates/core/src/one.rs) as the page says it. Both are held to
 * crates/core/src/one_samples.json.
 */
import * as Schema from 'effect/Schema'

import type { Network } from './networks'

/** What a chat is for every member (crates/core's `One`). */
export const One = Schema.Union([
  Schema.Struct({ group: Schema.String }),
  Schema.Struct({ with: Schema.String, way: Schema.optional(Schema.String) }),
])
export type One = typeof One.Type
export const isOne = Schema.is(One)

/** A chat's name that is the same for each of its members' accounts. */
export const oneName = (
  network: Network,
  me: string,
  one: One,
): string | undefined => {
  if ('group' in one) {
    return `${network} g ${one.group}`
  }
  if (me === '' || one.with === me) {
    return undefined
  }
  const [first, second] = me < one.with ? [me, one.with] : [one.with, me]
  return `${network} p${one.way ?? ''} ${first} ${second}`
}

/** A supergroup or channel of Telegram, not a small group: -(10^12 + its id). */
export const isTelegramChannel = (group: string): boolean =>
  Number(group) < -1_000_000_000_000

/**
 * Whether a message of it has the same id for every member. Telegram numbers
 * those of a small group for each member anew (docs/plans/own-accounts.md).
 */
export const sharesMessageIds = (network: Network, one: One): boolean =>
  'group' in one &&
  (network === 'telegram'
    ? isTelegramChannel(one.group)
    : network === 'discord' || network === 'slack')
