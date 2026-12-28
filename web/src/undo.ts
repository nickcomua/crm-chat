/**
 * A chat put in the Archive (or taken out) leaves the list at once: a note
 * says where it went and takes it back (docs/plans/usability.md).
 */
import * as Option from 'effect/Option'
import * as Schema from 'effect/Schema'
import type { Component } from 'effect/ui'

import type { Model } from './main'
import type { Message } from './message'
import { t, tCount } from './words'

type Step = Component.Step<Model, Message, never>

/** What the note's Undo takes back. */
export const Undoable = Schema.Struct({
  // The note it stands in: another note takes its place, and Undo with it.
  notice: Schema.String,
  chatIds: Schema.Array(Schema.String),
  archived: Schema.Boolean,
  // Those that were pinned: the Archive unpins them.
  pinned: Schema.Array(Schema.String),
})
export type Undoable = typeof Undoable.Type

/** Says that `chatIds` were archived or taken out, after `before`. */
export const toldArchived = (
  $: Step,
  before: Pick<Model, 'faces'>,
  chatIds: ReadonlyArray<string>,
  archived: boolean,
): Step => {
  if (chatIds.length === 0) {
    return $
  }
  const count = chatIds.length
  const one = count === 1
  const notice = archived
    ? one
      ? t('Chat archived')
      : tCount(count, '{count} chat archived', '{count} chats archived')
    : one
      ? t('Chat taken out of the Archive')
      : tCount(
          count,
          '{count} chat taken out of the Archive',
          '{count} chats taken out of the Archive',
        )
  return $.evolve({
    notice,
    undo: Option.some({
      notice,
      chatIds,
      archived,
      pinned: chatIds.filter(id =>
        before.faces.some(face => face.id === id && face.pinned === true),
      ),
    }),
  })
}

/** What Undo in the note on the screen would take back. */
export const undoable = (
  model: Pick<Model, 'notice' | 'undo'>,
): Undoable | undefined =>
  Option.getOrUndefined(
    Option.filter(model.undo, undo => undo.notice === model.notice),
  )
