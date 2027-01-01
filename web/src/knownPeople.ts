/**
 * Whom the networks know, for Contacts: each account is asked for its
 * network's own contact list (`contacts`) when Contacts opens, and answers
 * from what its client keeps. No number is looked up, and nobody's contacts
 * are kept: a phone's own (`phoneBook`) come only with their switch in
 * Settings → Contacts.
 */
import * as Effect from 'effect/Effect'
import * as Schema from 'effect/Schema'
import { Command, type Component } from 'effect/ui'

import { accountsWith } from './accountManager'
import type { Model } from './main'
import { Message } from './message'
import { listContacts } from './placesCalls'

type Step = Component.Step<Model, Message, never>
type Of<T extends Message['_tag']> = Extract<Message, { readonly _tag: T }>

export const LoadKnown = Command.make(
  'LoadKnown',
  { args: { accountId: Schema.String } },
  ({ accountId }) =>
    Effect.tryPromise(() => listContacts(accountId)).pipe(
      Effect.match({
        onSuccess: contacts => Message.LoadedKnown({ accountId, contacts }),
        // The chats are there without it.
        onFailure: () => Message.CompletedQuietly(),
      }),
    ),
)

/** Asks each connected account for its network's contact list. */
export const askKnown = ($: Step): Step => {
  const { model } = $
  const phones = accountsWith(model, 'phoneBook').map(({ id }) => id)
  return model.fixturePreview
    ? $
    : accountsWith(model, 'contacts')
        .filter(
          ({ id }) => model.connection[id] === 'Ready' && !phones.includes(id),
        )
        .reduce(
          (step, { id }) => step.run(LoadKnown.make({ accountId: id })),
          $,
        )
}

export const knownUpdates = {
  LoadedKnown: ($: Step, { accountId, contacts }: Of<'LoadedKnown'>): Step =>
    $.evolve({
      addressBook: book => ({
        ...book,
        known: { ...book.known, [accountId]: contacts },
      }),
    }),
}
