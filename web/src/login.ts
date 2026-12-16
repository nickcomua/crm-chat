import * as Schema from 'effect/Schema'
import { UiSchema } from 'effect/ui'

import { Network } from './networks'

export const Login = UiSchema.TaggedEnum({
  Editing: {},
  Closed: {},
  Code: { id: Schema.String },
  Password: { id: Schema.String },
  Qr: { id: Schema.String, image: Schema.String },
  // Add account: which network the new account is on.
  Choosing: {},
  // Logging in to a network other than Telegram (networkLogin.ts): once
  // begun, the new account's id and the QR code to scan, if the network
  // shows one (Messenger and Instagram open their own login page in a window).
  Network: {
    network: Network,
    id: Schema.optional(Schema.String),
    image: Schema.optional(Schema.String),
  },
})
export type Login = typeof Login.Type
