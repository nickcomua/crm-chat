/*
 * The shapes of people on the networks (people.ts, crates/core's people.rs).
 * Schemas only.
 */
import * as Schema from 'effect/Schema'

/** What the account is to someone (`Relation` in crates/core). */
export const Relation = Schema.Literals([
  'none',
  'me',
  'friend',
  'following',
  'asked',
  'asks',
  'blocked',
])
export type Relation = typeof Relation.Type

/** What can be done about someone (`PersonAction` in crates/core). */
export const PersonAction = Schema.Literals([
  'add',
  'cancel',
  'accept',
  'decline',
  'remove',
  'follow',
  'unfollow',
  'block',
  'unblock',
])
export type PersonAction = typeof PersonAction.Type

/** Someone on a network, as the client says (`Person` in crates/core). */
export const Person = Schema.Struct({
  user: Schema.String,
  name: Schema.String,
  username: Schema.optional(Schema.String),
  // Their numbers, where the network tells them.
  phones: Schema.optional(Schema.Array(Schema.String)),
  bio: Schema.optional(Schema.String),
  photo: Schema.optional(Schema.Number),
  mini: Schema.optional(Schema.String),
  link: Schema.optional(Schema.String),
  relation: Relation,
  actions: Schema.optional(Schema.Array(PersonAction)),
  chatId: Schema.optional(Schema.String),
  private: Schema.optional(Schema.Boolean),
})
export type Person = typeof Person.Type

/** Someone in a group (`GroupMember` in crates/core). */
export const GroupMember = Schema.Struct({
  ...Person.fields,
  role: Schema.optional(Schema.Literals(['admin', 'owner'])),
})
export type GroupMember = typeof GroupMember.Type

/** The members a group's open profile lists, and where more begin. */
export const Members = Schema.Struct({
  chatId: Schema.String,
  list: Schema.Array(GroupMember),
  status: Schema.Literals(['Loading', 'Loaded', 'Failed']),
  error: Schema.optional(Schema.String),
  next: Schema.optional(Schema.String),
})
export type Members = typeof Members.Type
