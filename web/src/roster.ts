/**
 * Who read a message and when, and who voted for a poll's option: a list
 * over the page, asked for when it opens. Where the network does not say,
 * the list says why in its words.
 */
import * as Effect from 'effect/Effect'
import * as Option from 'effect/Option'
import * as Schema from 'effect/Schema'
import { Command, type Component } from 'effect/ui'
import type { Html } from 'effect/ui/html'

import { clockTime, dayLabel } from './chatFace'
import type { Model } from './main'
import { Message } from './message'
import { accountIdOf } from './networks'
import { OpenPersonChat } from './people'
import { emojiText } from './richText'
import { PersonAt, type Roster, RosterOf } from './rosterSchema'
import { accountCall, desktopFailure } from './telegram'

type Step = Component.Step<Model, Message, never>
type Of<T extends Message['_tag']> = Extract<Message, { readonly _tag: T }>

// `ReadBy` and `PeoplePage` of crates/core in one.
const Answer = Schema.Struct({
  people: Schema.Array(PersonAt),
  next: Schema.optional(Schema.String),
  refusal: Schema.optional(Schema.String),
})

export const LoadRoster = Command.make(
  'LoadRoster',
  {
    args: {
      accountId: Schema.String,
      of: RosterOf,
      from: Schema.optional(Schema.String),
    },
  },
  ({ accountId, of, from }) =>
    Effect.tryPromise(() =>
      of.optionId === undefined
        ? accountCall(accountId, 'read_by', {
            chatId: of.chatId,
            messageId: of.messageId,
          })
        : accountCall(accountId, 'poll_voters_page', {
            chatId: of.chatId,
            messageId: of.messageId,
            optionId: of.optionId,
            ...(from === undefined ? {} : { from }),
          }),
    ).pipe(
      Effect.flatMap(Schema.decodeUnknownEffect(Answer)),
      Effect.match({
        onSuccess: ({ people, next, refusal }) =>
          Message.LoadedRoster({
            of,
            people,
            ...(next === undefined ? {} : { next }),
            note: refusal ?? '',
          }),
        onFailure: error =>
          Message.LoadedRoster({
            of,
            people: [],
            note: desktopFailure('cause' in error ? error.cause : error),
          }),
      }),
    ),
)

const isOf = (roster: Roster, of: RosterOf): boolean =>
  roster.of.chatId === of.chatId &&
  roster.of.messageId === of.messageId &&
  roster.of.optionId === of.optionId

const load = ($: Step, of: RosterOf, from?: string): Step =>
  $.model.fixturePreview
    ? $
    : $.run(
        LoadRoster.make({
          accountId: accountIdOf($.model, of.chatId),
          of,
          ...(from === undefined ? {} : { from }),
        }),
      )

export const rosterUpdates = {
  ClickedRoster: ($: Step, { of }: Of<'ClickedRoster'>): Step =>
    load(
      $.evolve({
        messageMenu: Option.none(),
        roster: Option.some({
          of,
          status: 'Loading' as const,
          people: [],
          note: '',
        }),
      }),
      of,
    ),
  LoadedRoster: (
    $: Step,
    { of, people, next, note }: Of<'LoadedRoster'>,
  ): Step =>
    $.evolve({
      roster: current =>
        Option.map(current, roster =>
          isOf(roster, of)
            ? {
                of,
                status: 'Loaded' as const,
                people: [...roster.people, ...people],
                ...(next === undefined ? {} : { next }),
                note,
              }
            : roster,
        ),
    }),
  ClickedMoreRoster: ($: Step): Step => {
    const roster = Option.getOrUndefined($.model.roster)
    return roster?.next === undefined || roster.status === 'Loading'
      ? $
      : load(
          $.evolve({
            roster: current =>
              Option.map(current, shown => ({
                ...shown,
                status: 'Loading' as const,
              })),
          }),
          roster.of,
          roster.next,
        )
  },
  ClickedRosterPerson: (
    $: Step,
    { who }: Of<'ClickedRosterPerson'>,
  ): Step => {
    const roster = Option.getOrUndefined($.model.roster)
    return roster === undefined || $.model.fixturePreview
      ? $
      : $.evolve({ roster: Option.none() }).run(
          OpenPersonChat.make({
            accountId: accountIdOf($.model, roster.of.chatId),
            user: who.id,
          }),
        )
  },
  ClosedRoster: ($: Step): Step => $.evolve({ roster: Option.none() }),
}

const when = (at: number): string =>
  at === 0 ? '' : `${dayLabel(at)}, ${clockTime(at)}`

const quiet = 'm-0 py-2 text-[14px] text-tg-muted'

export const rosterDialog = (model: Model, h: Html.H<Message>) => {
  const roster = Option.getOrUndefined(model.roster)
  if (roster === undefined) {
    return null
  }
  const { of, people, status, note, next } = roster
  return h.div
    .class(
      'fixed inset-0 z-100 flex items-center justify-center bg-black/45 p-4',
    )
    .children(
      h.div
        .class(
          'tg-roster animate-menu-in flex max-h-[calc(100dvh-2rem)] w-full max-w-[24rem] flex-col rounded-2xl bg-tg-panel p-4 text-tg-text shadow-[0_0.25rem_1.5rem_rgba(0,0,0,0.4)]',
        )
        .attrs({
          role: 'dialog',
          'aria-modal': 'true',
          'aria-label': of.title,
          'aria-busy': status === 'Loading' ? 'true' : 'false',
        })
        .children(
          h.h2
            .class('m-0 mb-2 text-[18px] font-semibold')
            .children(...emojiText(of.title, h)),
          h.ul
            .class('m-0 flex min-h-0 list-none flex-col overflow-y-auto p-0')
            .children(
              ...people.map(({ who, at }, index) =>
                h.li
                  .key(`${who.id}/${index}`)
                  .children(
                    h.button
                      .class(
                        'flex w-full cursor-pointer items-baseline justify-between gap-3 rounded-lg border-0 bg-transparent px-2 py-2 text-left text-[15px] text-tg-text hover:bg-tg-hover disabled:cursor-default',
                      )
                      .attrs({ type: 'button' })
                      // Some networks give only the name.
                      .disabled(who.id === '')
                      .on('click', Message.ClickedRosterPerson({ who }))
                      .children(
                        h.span
                          .class('min-w-0 truncate')
                          .children(...emojiText(who.name || 'Someone', h)),
                        h.span
                          .class('shrink-0 text-[13px] text-tg-muted')
                          .children(when(at)),
                      ),
                  ),
              ),
            ),
          status === 'Loading'
            ? h.p.class(quiet).attr('role', 'status').children('Loading…')
            : note !== ''
              ? h.p.class(quiet).attr('role', 'status').children(note)
              : people.length === 0
                ? h.p
                    .class(quiet)
                    .attr('role', 'status')
                    .children('Nobody yet')
                : null,
          h.div
            .class('mt-2 flex justify-end gap-1')
            .children(
              next === undefined || status === 'Loading'
                ? null
                : h.button
                    .class(button)
                    .attrs({ type: 'button' })
                    .on('click', Message.ClickedMoreRoster())
                    .children('Show more'),
              h.button
                .class(button)
                .attrs({ type: 'button' })
                .on('click', Message.ClosedRoster())
                .children('Close'),
            ),
        ),
    )
}

const button =
  'cursor-pointer rounded-lg border-0 bg-transparent px-3 py-2 text-[14px] font-semibold uppercase text-tg-primary hover:bg-tg-hover'
