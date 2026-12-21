import * as Predicate from 'effect/Predicate'
import type { Steps } from 'effect/ui/testing'

import { type App, Message } from './main'
import { LoadPeopleAsking } from './people'
import { LoadStoryAuthors } from './stories'

const accountOf = (args: unknown): string =>
  Predicate.hasProperty(args, 'accountId') && Predicate.isString(args.accountId)
    ? args.accountId
    : ''

/**
 * For tests: settles the loads an account starts once it is open on a
 * network with stories or people. Its story row comes back empty. The poll
 * for people asking to talk would ask again after any answer for a
 * signed-in account, so it is answered for no account: the page ends a poll
 * for an account that is gone.
 */
export const settleStartLoads = <S extends Steps.Steps<typeof App>>(
  s: S,
): S => {
  for (;;) {
    const next = s.pending.find(({ command }) =>
      ['LoadStoryAuthors', 'LoadPeopleAsking'].includes(command.name),
    )
    if (next === undefined) {
      return s
    }
    if (next.command.name === 'LoadStoryAuthors') {
      s.resolve(
        LoadStoryAuthors,
        Message.LoadedStoryAuthors({
          accountId: accountOf(next.command.args),
          authors: [],
        }),
      )
    } else {
      s.resolve(LoadPeopleAsking, Message.LoadedPeopleAsking({ accountId: '' }))
    }
  }
}
