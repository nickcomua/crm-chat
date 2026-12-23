import * as Schema from 'effect/Schema'
import { UiSchema } from 'effect/ui'

import { Network } from './networks'

/**
 * How a network's login goes, where it has more than one way (Discord,
 * Google Messages): a
 * QR code its phone app scans, or its own login page in a window the shell
 * opens; or a session the person pastes (`Keys`, pasteLogin.ts); or a code
 * to type on the phone with a number (`Phone`, WhatsApp). The shell's
 * `LoginMethod` (`<network>_begin_login`'s `method`).
 */
export const LoginMethod = Schema.Literals(['Qr', 'Window', 'Keys', 'Phone'])
export type LoginMethod = typeof LoginMethod.Type

/**
 * The keys a network's own site gave the person for this app, as typed so
 * far (slackLogin.ts). They go with the login: nothing else holds them.
 */
export const LoginKeys = Schema.Array(Schema.Redacted(Schema.String))

export const Login = UiSchema.TaggedEnum({
  Editing: {},
  Closed: {},
  Code: { id: Schema.String },
  // The e-mail address Telegram sends its codes to, asked of an account
  // that has none yet, and the code it sent there.
  Email: { id: Schema.String },
  EmailCode: { id: Schema.String, address: Schema.String },
  Password: { id: Schema.String },
  Qr: { id: Schema.String, image: Schema.String },
  // Add account: which network the new account is on.
  Choosing: {},
  // Logging in to a network other than Telegram (networkLogin.ts): once
  // begun, the new account's id and the QR code to scan, if the network
  // shows one (Messenger and Instagram open their own login page in a window).
  // `method` is the way in the person chose, where the network has more
  // than one (Discord); none is the network's first. `again` is the account
  // whose person logs in again. `emoji` is the one to pick on the phone
  // (Google Messages), '' until the phone has answered; `code` the one to
  // type there (WhatsApp). `beside`: the network's own website is to stay
  // open too (Google Messages has only one at a time).
  Network: {
    network: Network,
    method: Schema.optional(LoginMethod),
    id: Schema.optional(Schema.String),
    image: Schema.optional(Schema.String),
    emoji: Schema.optional(Schema.String),
    code: Schema.optional(Schema.String),
    keys: Schema.optional(LoginKeys),
    again: Schema.optional(Schema.String),
    beside: Schema.optional(Schema.Boolean),
  },
})
export type Login = typeof Login.Type

/** What a login step asks the person to type, by step. */
export const LoginAnswer = Schema.Literals([
  'Code',
  'Email',
  'EmailCode',
  'Password',
])
export type LoginAnswer = typeof LoginAnswer.Type

const isLoginAnswer = Schema.is(LoginAnswer)

/** A step of Telegram's login that waits for something typed. */
export const asksAnswer = (
  login: Login,
): login is Extract<Login, { readonly _tag: LoginAnswer }> =>
  isLoginAnswer(login._tag)
