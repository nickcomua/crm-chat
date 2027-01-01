import type { Model } from './main'

/**
 * What a function of some of the Model's fields answered last, for as long
 * as those fields are the same. The whole page renders for every message (a
 * key pressed, a file loaded, someone coming online), and what is worked out
 * from a thousand chats need not be worked out again for each.
 *
 * `work` is given only the fields named, so it cannot read one it would not
 * notice a change of. Fields are replaced and never changed, so comparing
 * them is comparing references.
 */
export const remembered = <Field extends keyof Model, A>(
  fields: ReadonlyArray<Field>,
  work: (model: Pick<Model, Field>) => A,
): ((model: Pick<Model, Field>) => A) => {
  // Two: the Model, and the same as it is drawn (`withNames`).
  type Known = { readonly of: Pick<Model, Field>; readonly answer: A }
  let last: Known | undefined
  let before: Known | undefined
  return model => {
    const known = [last, before].find(
      one =>
        one !== undefined &&
        fields.every(field => one.of[field] === model[field]),
    )
    if (known !== undefined) {
      return known.answer
    }
    const answer = work(model)
    before = last
    last = { of: model, answer }
    return answer
  }
}
