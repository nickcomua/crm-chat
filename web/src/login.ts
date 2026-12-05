import * as Schema from 'effect/Schema'
import { UiSchema } from 'effect/ui'

export const Login = UiSchema.TaggedEnum({
  Editing: {},
  Closed: {},
  Code: { id: Schema.String },
  Password: { id: Schema.String },
  Qr: { id: Schema.String, image: Schema.String },
})
export type Login = typeof Login.Type
