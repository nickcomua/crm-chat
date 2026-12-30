/** Where others find an account (crates/core's `Reach`), as the shell says it. */
import * as Schema from 'effect/Schema'

export const Reach = Schema.Struct({
  // Without an `@`; '' where the network has none, or does not say it.
  username: Schema.String,
  numbers: Schema.Array(Schema.String),
  // An e-mail address, or that of the account's page.
  address: Schema.String,
})
export type Reach = typeof Reach.Type

export const noReach: Reach = { username: '', numbers: [], address: '' }

/** What tells it apart, in the core's order (`Reach::handle`). */
export const handleOf = ({ username, numbers, address }: Reach): string =>
  username === '' ? (numbers[0] ?? address) : `@${username}`
