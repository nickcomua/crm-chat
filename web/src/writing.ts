/**
 * What the account may write in a chat: why the composer is not there, the
 * kinds of message the chat refuses, and slow mode's wait.
 *
 * A chat's row says when nothing can be written at all; the rest is asked
 * when the chat opens, and again when the network says it changed. The
 * network refuses by the same rule; the page only does not offer what
 * would be refused.
 */
import * as Effect from 'effect/Effect'
import * as Option from 'effect/Option'
import * as Schedule from 'effect/Schedule'
import * as Schema from 'effect/Schema'
import * as Stream from 'effect/Stream'
import * as Struct from 'effect/Struct'
import { type Component, Subscription } from 'effect/ui'
import type { Html } from 'effect/ui/html'

import { closedBar as carrierBar } from './carriage'
import type { Closed } from './carriageSchema'
import { loginOver, loginOverBar } from './loginOver'
import type { Model } from './main'
import { Message } from './message'
import { canInChat } from './networks'
import { accountCall } from './telegram'
import { baseChatId, isThread, isTopicList } from './topics'
import { english, t } from './words'
import { type MemberRight, WriteRule, type Writing } from './writingSchema'

type Step = Component.Step<Model, Message, never>
type Of<T extends Message['_tag']> = Extract<Message, { readonly _tag: T }>

/** Nothing is known of the open chat: it takes everything. */
export const noWriting: Writing = {
  chatId: '',
  rule: { slow: 0, nextAt: 0 },
  now: 0,
  asked: 0,
}

const seconds = (): number => Math.floor(Date.now() / 1000)

// The rule.

/** The rule of a chat, as far as it is known. */
const ruleOf = (model: Model, chatId: string): WriteRule =>
  model.writing.chatId === chatId ? model.writing.rule : noWriting.rule

/** Why nothing can be written in the chat; undefined: it can. */
export const closedChat = (
  model: Model,
  chatId: string,
): Closed | undefined => {
  const base = baseChatId(chatId)
  const face = model.faces.find(known => known.id === base)
  const channel =
    face?.kind === 'Channel' ||
    model.accounts.some(account =>
      account.chats.some(chat => chat.id === base && chat.kind === 'Channel'),
    )
  const own = ruleOf(model, chatId).closed
  // Who may post in a channel says nothing of the comments under its posts.
  if (channel && isThread(chatId)) {
    return face?.closed === 'AdminsOnly' ? own : (face?.closed ?? own)
  }
  const why = face?.closed ?? own
  // A channel whose row has not come yet: most take no posts from readers.
  return why === undefined && face === undefined && channel ? 'AdminsOnly' : why
}

/**
 * Whether a closed chat takes no reactions either: there one may go as a
 * text of its own, or there is nobody to see it.
 */
export const closedToReactions = (why: Closed | undefined): boolean =>
  why !== undefined &&
  why !== 'AdminsOnly' &&
  why !== 'Restricted' &&
  why !== 'TopicClosed'

/** Whether the chat takes this kind of message from the account. */
export const takes = (
  model: Model,
  chatId: string,
  kind: MemberRight,
): boolean => ruleOf(model, chatId).refused?.includes(kind) !== true

/** Seconds until slow mode lets the next message go; 0: now. */
export const waitIn = (model: Model, chatId: string): number =>
  model.writing.chatId === chatId
    ? Math.max(0, model.writing.rule.nextAt - model.writing.now)
    : 0

/** Seconds until the next message may go, at this moment. */
export const mustWait = (model: Model, chatId: string): boolean =>
  ruleOf(model, chatId).nextAt > seconds()

/** The right a picked file needs. */
export const rightOfFile = (file: Pick<File, 'type'>): MemberRight =>
  file.type.startsWith('image/')
    ? 'Photos'
    : file.type.startsWith('video/')
      ? 'Videos'
      : file.type.startsWith('audio/')
        ? 'Music'
        : 'Files'

const REFUSED: Record<MemberRight, string> = {
  Text: english('Text messages are not allowed here'),
  Photos: english('Photos are not allowed here'),
  Videos: english('Videos are not allowed here'),
  Files: english('Files are not allowed here'),
  Music: english('Music is not allowed here'),
  Voice: english('Voice messages are not allowed here'),
  RoundVideo: english('Video messages are not allowed here'),
  Stickers: english('Stickers and GIFs are not allowed here'),
  Polls: english('Polls are not allowed here'),
  Links: english('Link previews are not allowed here'),
  Invite: english('Adding people is not allowed here'),
  Pin: english('Pinning is not allowed here'),
  ChangeInfo: english('Changing the group is not allowed here'),
  Topics: english('New topics are not allowed here'),
}

/** What the page says of a kind the chat does not take. */
export const refusal = (kind: MemberRight): string => t(REFUSED[kind])

// The handlers.

/** The network says a chat's rule changed: the open chat asks again. */
export const ruleChanged = ($: Step, chatId: string): Step =>
  Option.exists(
    $.model.maybeOpenChatId,
    open => baseChatId(open) === baseChatId(chatId),
  )
    ? $.evolve({
        writing: known => ({ ...known, asked: known.asked + 1 }),
      })
    : $

/** The account wrote in a chat: slow mode's wait begins. */
export const wrote = ($: Step, chatId: string): Step => {
  const { writing } = $.model
  const now = seconds()
  const wrote = { chatId: baseChatId(chatId), at: now }
  return writing.rule.slow === 0 ||
    baseChatId(writing.chatId) !== baseChatId(chatId)
    ? // The rule may be on its way still, made before this message.
      $.evolve({ writing: known => ({ ...known, wrote }) })
    : $.evolve({
        writing: known => ({
          ...known,
          wrote,
          now,
          rule: {
            ...known.rule,
            nextAt: Math.max(known.rule.nextAt, now + known.rule.slow),
          },
        }),
      })
}

/** A message did not go: slow mode's wait is not what was thought. */
export const notSent = ($: Step, chatId: string): Step =>
  $.model.writing.rule.slow === 0
    ? $.evolve({ writing: known => Struct.omit(known, ['wrote']) })
    : ruleChanged(
        $.evolve({ writing: known => Struct.omit(known, ['wrote']) }),
        chatId,
      )

/** A rule as it is after what the account wrote while it was asked for. */
const sinceWrote = (
  rule: WriteRule,
  chatId: string,
  wrote: Writing['wrote'],
): WriteRule =>
  rule.slow === 0 || wrote?.chatId !== baseChatId(chatId)
    ? rule
    : { ...rule, nextAt: Math.max(rule.nextAt, wrote.at + rule.slow) }

/** The chats that take nothing, once more is known of one. */
const shutOf = (
  shut: ReadonlyArray<string>,
  chatId: string,
  closed: boolean,
): ReadonlyArray<string> => {
  // Who may write in a chat is not said of a thread in it.
  if (isThread(chatId) || shut.includes(chatId) === closed) {
    return shut
  }
  const others = shut.filter(id => id !== chatId)
  return closed ? [...others, chatId] : others
}

export const writingUpdates = (steps: {
  readonly passOn: ($: Step) => Step
}) => ({
  LoadedWriteRule: (
    $: Step,
    { chatId, rule, now }: Of<'LoadedWriteRule'>,
  ): Step =>
    Option.contains($.model.maybeOpenChatId, chatId)
      ? steps.passOn(
          $.evolve({
            shutChats: shut => shutOf(shut, chatId, rule.closed !== undefined),
            writing: known => ({
              ...known,
              chatId,
              rule: sinceWrote(rule, chatId, known.wrote),
              now,
            }),
          }),
        )
      : $,
  WaitedToWrite: ($: Step, { now }: Of<'WaitedToWrite'>): Step =>
    $.evolve({ writing: known => ({ ...known, now }) }),
})

const askWriteRule = (accountId: string, chatId: string) =>
  Effect.tryPromise(() =>
    accountCall(accountId, 'write_rule', { chatId }),
  ).pipe(
    Effect.flatMap(Schema.decodeUnknownEffect(WriteRule)),
    Effect.match({
      onSuccess: rule =>
        Message.LoadedWriteRule({ chatId, rule, now: seconds() }),
      // The row's own word stands, and the network refuses the rest.
      onFailure: () => Message.CompletedQuietly(),
    }),
  )

/**
 * Asks what may be written in the open chat, where its network tells, and
 * again when that changed; and a tick each second of slow mode's wait.
 */
export const writingSubscriptions = (model: Model) => {
  const chatId = Option.getOrElse(model.maybeOpenChatId, () => '')
  const accountId = model.selectedAccountId
  return [
    ...(chatId === '' ||
    accountId === '' ||
    model.fixturePreview ||
    isTopicList(chatId) ||
    !canInChat(model, baseChatId(chatId), 'writeRules')
      ? []
      : [
          Subscription.make(
            'write-rule',
            [accountId, chatId, model.writing.asked],
            () => Stream.fromEffect(askWriteRule(accountId, chatId)),
          ),
        ]),
    ...(waitIn(model, chatId) > 0
      ? [
          Subscription.make('slow-mode', chatId, () =>
            Stream.fromEffectSchedule(
              Effect.sync(() => Message.WaitedToWrite({ now: seconds() })),
              Schedule.spaced('1 second'),
            ),
          ),
        ]
      : []),
  ]
}

// The views.

const WHY: Record<
  Exclude<Closed, 'NoReplies' | 'CarrierOff' | 'RcsOff'>,
  string
> = {
  AdminsOnly: english('Only admins can write here'),
  Restricted: english('An admin has stopped you from writing here'),
  NotMember: english('You are no longer in this group'),
  TopicClosed: english('This topic is closed'),
  Blocked: english('You blocked this person'),
  Gone: english('This account was deleted'),
  ContactsOnly: english('This person takes messages only from their contacts'),
}

/** What stands in the composer's place where nothing can be written: why. */
export const closedBar = (model: Model, chatId: string, h: Html.H<Message>) => {
  const why = closedChat(model, chatId)
  // First what holds in every chat of the account.
  return loginOver(model, chatId) !== undefined
    ? loginOverBar(model, chatId, h)
    : why === undefined
      ? null
      : why === 'NoReplies' || why === 'CarrierOff' || why === 'RcsOff'
        ? carrierBar(model, chatId, h)
        : h.div
            .class(
              'tg-closed-chat flex min-w-0 flex-1 items-center justify-center px-4 py-2 text-center text-[14px] text-tg-muted',
            )
            .attrs({ role: 'note' })
            .children(t(WHY[why]))
}

/** "0:09", "1:00:00": slow mode's wait. */
export const waitLabel = (wait: number): string => {
  const two = (value: number) => String(value).padStart(2, '0')
  const [hours, minutes] = [Math.floor(wait / 3600), Math.floor(wait / 60) % 60]
  return hours > 0
    ? `${hours}:${two(minutes)}:${two(wait % 60)}`
    : `${minutes}:${two(wait % 60)}`
}

/** In the Send button's place while slow mode makes one wait. */
export const waitBadge = (wait: number, h: Html.H<Message>) =>
  h.div
    .key('slow-mode')
    .class(
      'tg-slow-mode flex h-12 min-w-12 shrink-0 items-center justify-center rounded-tg-pill bg-tg-panel px-2 text-[14px] text-tg-muted tabular-nums',
    )
    .attrs({
      role: 'timer',
      title: t('Slow mode is on: one message at a time'),
      'aria-label': t('Slow mode: the next message can go in {time}', {
        time: waitLabel(wait),
      }),
    })
    .children(waitLabel(wait))
