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
  let last: { readonly of: Pick<Model, Field>; readonly answer: A } | undefined
  return model => {
    const known = last
    if (
      known !== undefined &&
      fields.every(field => known.of[field] === model[field])
    ) {
      return known.answer
    }
    const answer = work(model)
    last = { of: model, answer }
    return answer
  }
}
