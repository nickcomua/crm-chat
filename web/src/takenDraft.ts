/**
 * What is typed on after a send, before the composer's field has shown that
 * the send took its text. The field still holds the sent text then, and
 * reports it with what follows ("hellox" after "hello" was sent): only what
 * follows is new. Each text the field reports says how many times it had
 * been taken from by then (`taken`), and so tells itself apart.
 */
import * as Option from 'effect/Option'
import * as Schema from 'effect/Schema'

/** What the page last took from the field. */
export const Took = Schema.Struct({
  // What the field may have held then: as it wrote it, and as the page had
  // it (without what an earlier send took).
  texts: Schema.Array(Schema.String),
  // What the page put in its place.
  left: Schema.String,
})
export type Took = typeof Took.Type

export const tookNothing: Took = { texts: [], left: '' }

/** The page's side of the composer's text (main.ts has it in its model). */
type Draft = {
  readonly draft: string
  readonly draftTaken: number
  readonly draftTook: Took
  readonly draftAhead: Option.Option<string>
}

/** What a text has beyond the one taken; none if it is another text. */
export const typedSince = (
  took: Took | undefined,
  text: string,
): string | undefined => {
  const texts = took?.texts ?? []
  // The longest it begins with.
  const taken = texts
    .filter(one => text.startsWith(one))
    .reduce<string | undefined>(
      (best, one) =>
        best === undefined || one.length > best.length ? one : best,
      undefined,
    )
  return taken === undefined
    ? // Erased from the end: all of it was taken already.
      texts.some(one => one.startsWith(text))
      ? ''
      : undefined
    : text.slice(taken.length)
}

/** The changes with which the page takes the field's text, leaving `left`. */
export const takeDraft = (model: Draft, left = '') => ({
  draft: left,
  draftTaken: model.draftTaken + 1,
  draftTook: () => ({
    texts: [...Option.toArray(model.draftAhead), model.draft],
    left,
  }),
  draftAhead: () => Option.none<string>(),
})

/**
 * The composer's text once the field reported `value`, and whether an Enter
 * with it sends: not again what was sent, nor a draft that came in its place
 * and was not on screen yet.
 */
export const heardDraft = (
  model: Draft,
  value: string,
  taken: number | undefined,
) => {
  const behind = taken !== undefined && taken < model.draftTaken
  const since = behind ? typedSince(model.draftTook, value) : undefined
  return {
    changes: {
      draft: since === undefined ? value : `${model.draftTook.left}${since}`,
      draftAhead: () => (behind ? Option.some(value) : Option.none<string>()),
    },
    sends: since === undefined || (since !== '' && model.draftTook.left === ''),
    cut: since !== undefined,
  }
}
