/**
 * Typing status, sent and expired (the state is `activity.ts`).
 *
 * This account's: while text is typed, a voice or round video message is
 * recorded, or the sticker panel is open in the open chat, the page tells
 * Telegram (`sendChatAction`), and again each time that report lapses
 * (every 5 s while it goes on). Once nothing is going on there any more
 * (the draft cleared or sent, the recording over, another chat opened), a
 * report still standing is cancelled. A pause in typing keeps the draft, so
 * it cancels nothing: Telegram's "typing…" fades by itself, as its apps
 * let it. Nothing at all in ghost mode for that chat, not even a cancel.
 *
 * Others': each activity shown goes after 6 s without renewal.
 */
import * as Effect from 'effect/Effect'
import * as Option from 'effect/Option'
import * as Stream from 'effect/Stream'
import { type Component, Subscription } from 'effect/ui'

import {
  type ActivityKind,
  OWN_EVERY_MS,
  type OwnAction,
  type OwnState,
  SHOWN_FOR_MS,
  engaged,
  expired,
  lapsed,
  reported,
  wanted,
} from './activity'
import type { Model } from './main'
import { Message } from './message'
import { sendChatAction } from './telegram'

type Step = Component.Step<Model, Message, never>

/** Whether ghost mode is on for a chat (main.ts's `isGhost`). */
type Ghost = (model: Model, chatId: string) => boolean

/** Where the account is and what it is doing there. */
export const ownStateOf = (model: Model, isGhost: Ghost): OwnState => {
  const chatId = Option.getOrUndefined(model.maybeOpenChatId)
  const drafting =
    chatId !== undefined &&
    Option.isNone(model.editing) &&
    model.draft.trim() !== ''
  // The draft Telegram keeps for the chat: a pause in typing saves it.
  const saved = model.faces.find(face => face.id === chatId)?.draft ?? ''
  return {
    accountId: model.selectedAccountId,
    chatId,
    ghost: chatId !== undefined && isGhost(model, chatId),
    recording:
      chatId === undefined
        ? undefined
        : Option.getOrUndefined(model.recording)?.kind,
    stickers: chatId !== undefined && model.composerTool === 'Stickers',
    typing: drafting && model.draft !== saved,
    drafting,
  }
}

const send = (
  accountId: string,
  chatId: string,
  action: ActivityKind,
): Effect.Effect<void> =>
  Effect.ignore(
    Effect.tryPromise(() => sendChatAction(accountId, chatId, action)),
  )

/** Whether a report standing should be cancelled now. */
const cancels = (model: Model, own: OwnState, isGhost: Ghost): boolean =>
  Option.exists(model.activity.reported, last => {
    const here = own.accountId === last.accountId && own.chatId === last.chatId
    // Nothing going on where it was reported (something else that is
    // reported replaces it), and ghost mode is not on there now.
    const over =
      !here || (engaged(own) !== last.action && wanted(own) === undefined)
    return over && !isGhost(model, last.chatId)
  })

/** What to report now, unless a report of it stands. */
const toReport = (model: Model, own: OwnState): OwnAction | undefined => {
  const action = wanted(own)
  const standing = Option.exists(
    model.activity.reported,
    last =>
      last.accountId === own.accountId &&
      last.chatId === own.chatId &&
      last.action === action,
  )
  return own.chatId === undefined ||
    own.accountId === '' ||
    own.ghost ||
    standing
    ? undefined
    : action
}

/** This account's reports: renewed, lapsing, cancelled. */
const ownSubscriptions = (model: Model, isGhost: Ghost) => {
  const own = ownStateOf(model, isGhost)
  const lapses = Option.match(model.activity.reported, {
    onNone: () => [],
    // Each report stands this long, then may be renewed.
    onSome: last => [
      Subscription.make('chat-action-lapse', String(last.nonce), () =>
        Stream.fromEffect(
          Effect.sleep(OWN_EVERY_MS).pipe(
            Effect.as(Message.LapsedChatAction({ nonce: last.nonce })),
          ),
        ),
      ),
      ...(cancels(model, own, isGhost)
        ? [
            Subscription.make('chat-action-cancel', String(last.nonce), () =>
              Stream.fromEffect(
                send(last.accountId, last.chatId, 'Cancel').pipe(
                  Effect.as(Message.LapsedChatAction({ nonce: last.nonce })),
                ),
              ),
            ),
          ]
        : []),
    ],
  })
  const action = toReport(model, own)
  const { accountId, chatId } = own
  return action === undefined || chatId === undefined
    ? lapses
    : [
        ...lapses,
        Subscription.make(
          'chat-action',
          `${accountId}\u0000${chatId}\u0000${action}`,
          () =>
            Stream.fromEffect(
              send(accountId, chatId, action).pipe(
                Effect.as(
                  Message.ReportedChatAction({ accountId, chatId, action }),
                ),
              ),
            ),
        ),
      ]
}

/**
 * Typing status's subscriptions: others' activity expiring, and this
 * account's reports (none in the fixture preview).
 */
export const activitySubscriptions = (model: Model, isGhost: Ghost) => [
  ...Object.entries(model.activity.chats).flatMap(([chatId, shown]) =>
    shown.map(({ senderId, seq }) =>
      Subscription.make(
        'chat-activity',
        `${chatId}\u0000${senderId}\u0000${seq}`,
        () =>
          Stream.fromEffect(
            Effect.sleep(SHOWN_FOR_MS).pipe(
              Effect.as(Message.ExpiredActivity({ chatId, senderId, seq })),
            ),
          ),
      ),
    ),
  ),
  ...(model.fixturePreview ? [] : ownSubscriptions(model, isGhost)),
]

/** The update's handlers for typing status's messages. */
export const activityHandlers = {
  ReportedChatAction: (
    $: Step,
    {
      accountId,
      chatId,
      action,
    }: {
      readonly accountId: string
      readonly chatId: string
      readonly action: OwnAction
    },
  ): Step =>
    $.evolve({
      activity: state => reported(state, accountId, chatId, action),
    }),
  LapsedChatAction: ($: Step, { nonce }: { readonly nonce: number }): Step =>
    $.evolve({ activity: state => lapsed(state, nonce) }),
  ExpiredActivity: (
    $: Step,
    {
      chatId,
      senderId,
      seq,
    }: {
      readonly chatId: string
      readonly senderId: string
      readonly seq: number
    },
  ): Step =>
    $.evolve({ activity: state => expired(state, chatId, senderId, seq) }),
}
