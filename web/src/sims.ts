/**
 * Which of a phone's SIM cards a chat goes by (`simCards`, Google Messages):
 * a line above the message field, where the phone has more than one, and the
 * choice of another, which holds for this chat.
 *
 * What a card without RCS means for the chat (it goes by SMS, and is closed
 * while that is off) is the client's to say: it answers a choice with the
 * chat's row (crates/gmessages/src/sims.rs).
 */
import * as Effect from 'effect/Effect'
import * as Option from 'effect/Option'
import * as Schema from 'effect/Schema'
import { Command, type Component } from 'effect/ui'
import type { Html } from 'effect/ui/html'

import { faceFor } from './chatFace'
import { checkIcon, phoneIcon } from './icons'
import { loginOver } from './loginOver'
import type { Model } from './main'
import { Message } from './message'
import { accountIdOf } from './networks'
import { SimCard, type SimPick } from './simsSchema'
import { accountCall, decodeFace, desktopFailure } from './telegram'
import { t } from './words'

type Step = Component.Step<Model, Message, never>
type Of<T extends Message['_tag']> = Extract<Message, { readonly _tag: T }>

const decodeCards = Schema.decodeUnknownSync(Schema.Array(SimCard))

const place = { accountId: Schema.String, chatId: Schema.String }

const failed = (chatId: string) => (error: { readonly cause?: unknown }) =>
  Message.FailedSimCards({ chatId, error: desktopFailure(error.cause) })

export const LoadSimCards = Command.make(
  'LoadSimCards',
  { args: place },
  ({ accountId, chatId }) =>
    Effect.tryPromise(async () =>
      decodeCards(await accountCall(accountId, 'sim_cards', { chatId })),
    ).pipe(
      Effect.match({
        onSuccess: cards => Message.LoadedSimCards({ chatId, cards }),
        onFailure: failed(chatId),
      }),
    ),
)

export const SetSimCard = Command.make(
  'SetSimCard',
  { args: { ...place, sim: Schema.String } },
  ({ accountId, chatId, sim }) =>
    Effect.tryPromise(async () => {
      const row = await accountCall(accountId, 'set_sim_card', { chatId, sim })
      return decodeFace(row)[0]
    }).pipe(
      Effect.match({
        onSuccess: face =>
          Message.ChangedSimCard({
            chatId,
            ...(face?.sim === undefined ? {} : { sim: face.sim }),
            ...(face?.carriage === undefined
              ? {}
              : { carriage: face.carriage }),
            ...(face?.closed === undefined ? {} : { closed: face.closed }),
          }),
        onFailure: failed(chatId),
      }),
    ),
)

/** Changes the unfolded choice, if it is still this chat's. */
const picked = (
  $: Step,
  chatId: string,
  change: (pick: SimPick) => SimPick,
): Step =>
  $.evolve({
    simPick: pick =>
      Option.map(pick, one => (one.chatId === chatId ? change(one) : one)),
  })

const pickOf = (model: Model, chatId: string): SimPick | undefined =>
  Option.getOrUndefined(
    Option.filter(model.simPick, pick => pick.chatId === chatId),
  )

export const simUpdates = {
  ClickedSimCards: ($: Step, { chatId }: Of<'ClickedSimCards'>): Step =>
    pickOf($.model, chatId) !== undefined
      ? $.evolve({ simPick: Option.none() })
      : $.evolve({
          simPick: Option.some({ chatId, busy: false, note: '' }),
        }).run(
          LoadSimCards.make({
            accountId: accountIdOf($.model, chatId),
            chatId,
          }),
        ),
  LoadedSimCards: ($: Step, { chatId, cards }: Of<'LoadedSimCards'>): Step =>
    picked($, chatId, pick => ({ ...pick, cards })),
  ChoseSimCard: ($: Step, { chatId, sim }: Of<'ChoseSimCard'>): Step => {
    const pick = pickOf($.model, chatId)
    if (pick === undefined || pick.busy) {
      return $
    }
    return faceFor($.model.faces, chatId).sim?.id === sim
      ? $.evolve({ simPick: Option.none() })
      : picked($, chatId, one => ({ ...one, busy: true, note: '' })).run(
          SetSimCard.make({
            accountId: accountIdOf($.model, chatId),
            chatId,
            sim,
          }),
        )
  },
  ChangedSimCard: (
    $: Step,
    { chatId, sim, carriage, closed }: Of<'ChangedSimCard'>,
  ): Step =>
    $.evolve({
      simPick: pick => Option.filter(pick, one => one.chatId !== chatId),
      // The client tells of the chats in its list; a new one is not there.
      faces: faces =>
        faces.map(face => {
          if (face.id !== chatId) {
            return face
          }
          const { sim: _sim, carriage: _way, closed: _closed, ...rest } = face
          return {
            ...rest,
            ...(sim === undefined ? {} : { sim }),
            ...(carriage === undefined ? {} : { carriage }),
            ...(closed === undefined ? {} : { closed }),
          }
        }),
    }),
  FailedSimCards: ($: Step, { chatId, error }: Of<'FailedSimCards'>): Step =>
    picked($, chatId, pick => ({ ...pick, busy: false, note: error })),
}

/** A card as it is named: "Blue, +1 555 0100". */
export const simName = (card: SimCard): string =>
  [card.name, card.number ?? ''].filter(part => part !== '').join(', ')

const simDetail = (card: SimCard): string =>
  card.rcs === true
    ? 'RCS'
    : card.rcs === false
      ? t('SMS and MMS only')
      : t('Your phone does not say whether it has RCS')

/** The line above the message field; null where there is no choice. */
export const simBar = (model: Model, chatId: string, h: Html.H<Message>) => {
  const { sim, closed } = faceFor(model.faces, chatId)
  if (
    sim === undefined ||
    closed === 'NoReplies' ||
    loginOver(model, chatId) !== undefined
  ) {
    return null
  }
  const pick = pickOf(model, chatId)
  return h.div
    .class(
      'tg-sim-bar mx-auto mb-0.5 w-[calc(100%-1.5rem)] max-w-(--tg-column) rounded-tg-bar bg-tg-panel px-3 py-1 text-tg-text shadow-tg-edge md:w-[calc(100%-2rem)]',
    )
    .attr('data-no-swipe', '')
    .children(
      h.button
        .class(
          'flex w-full cursor-pointer items-center gap-2 border-0 bg-transparent p-0 text-left text-[13px] text-tg-muted',
        )
        .attrs({
          type: 'button',
          'aria-label': t('SIM card: {sim}', { sim: simName(sim) }),
          'aria-expanded': pick === undefined ? 'false' : 'true',
        })
        .on('click', Message.ClickedSimCards({ chatId }))
        .children(
          h.span
            .class('min-w-0 flex-1 truncate')
            .children(t('From {sim}', { sim: simName(sim) })),
          h.span
            .class('shrink-0 font-semibold text-tg-primary')
            .children(pick === undefined ? t('Change SIM') : t('Close')),
        ),
      pick?.cards === undefined
        ? null
        : pick.cards.length < 2
          ? h.p
              .class('m-0 py-1 text-[13px] text-tg-muted')
              .children(t('This chat stays with this SIM card'))
          : h.div
              .attrs({ role: 'radiogroup', 'aria-label': t('SIM card') })
              .children(
                ...pick.cards.map(card =>
                  h.button
                    .key(card.id)
                    .class(
                      'flex w-full cursor-pointer items-center gap-3 rounded-tg-item border-0 bg-transparent px-1 py-1.5 text-left text-tg-text hover:bg-tg-hover disabled:opacity-50',
                    )
                    .attrs({
                      type: 'button',
                      role: 'radio',
                      'aria-checked': card.id === sim.id ? 'true' : 'false',
                      'aria-label': simName(card),
                    })
                    .disabled(pick.busy)
                    .on('click', Message.ChoseSimCard({ chatId, sim: card.id }))
                    .children(
                      h.span
                        .class('flex shrink-0 text-tg-muted')
                        .children(phoneIcon(h)),
                      h.span
                        .class('min-w-0 flex-1')
                        .children(
                          h.span
                            .class('block truncate text-[15px]')
                            .children(simName(card)),
                          h.span
                            .class('block text-[13px] text-tg-muted')
                            .children(simDetail(card)),
                        ),
                      card.id === sim.id
                        ? h.span
                            .class('flex shrink-0 text-tg-primary')
                            .children(checkIcon(h))
                        : null,
                    ),
                ),
              ),
      pick === undefined || pick.note === ''
        ? null
        : h.p
            .class('m-0 py-1 text-[13px] break-words text-tg-danger')
            .attr('role', 'alert')
            .children(pick.note),
    )
}
