// The long polls for an account's live events (`liveUpdates`, telegram.ts).
// The shell gives an event to one poll only, and a poll cannot be called
// back. When an account's login is renewed, its subscription starts anew
// while the last one's poll still waits: what that poll is given goes to the
// new subscription, or the account would stay "Connecting…".

import type { LiveEvent } from './chatFace'

type Events = ReadonlyArray<LiveEvent>
type Poll = {
  readonly answer: Promise<Events>
  /** Asked by a subscription that has ended. */
  old: boolean
}

export type LivePoll = (
  accountId: string,
  first: boolean,
  signal: AbortSignal,
) => Promise<Events>

export const makeLivePolls = (
  ask: (accountId: string, first: boolean) => Promise<Events>,
): LivePoll => {
  const waiting = new Map<string, Set<Poll>>()
  return async (accountId, first, signal) => {
    const polls = waiting.get(accountId) ?? new Set<Poll>()
    waiting.set(accountId, polls)
    const start = (anew: boolean) => {
      polls.add({ answer: ask(accountId, anew), old: false })
    }
    if (first) {
      for (const poll of polls) {
        poll.old = true
      }
    }
    if (first || ![...polls].some(poll => !poll.old)) {
      start(first)
    }
    const poll = await Promise.race(
      [...polls].map(one =>
        one.answer.then(
          () => one,
          () => one,
        ),
      ),
    )
    // Given up meanwhile: the next subscription finds the answer.
    if (signal.aborted) {
      return []
    }
    polls.delete(poll)
    if (!poll.old) {
      return poll.answer
    }
    // Its state may be the old login's: the state now is asked for.
    start(true)
    const events = await poll.answer.catch((): Events => [])
    return events.filter(event => event._tag !== 'Connection')
  }
}
