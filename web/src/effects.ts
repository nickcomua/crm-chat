/**
 * Dice, and animations over the chat: the effect a message was sent with,
 * and a given reaction's (`messageEffects`, crates/core `extras.rs`). An
 * effect plays once when its message comes to the open chat, and again from
 * its mark on the message. With reduced motion asked for, none plays.
 */
import * as Effect from 'effect/Effect'
import * as Option from 'effect/Option'
import * as Schema from 'effect/Schema'
import * as Stream from 'effect/Stream'
import { Command, type Component, Mount, type View } from 'effect/ui'
import type { Html } from 'effect/ui/html'

import type { BigEmoji, ChatLine } from './chatFace'
import { BigEmoji as Animation, fileKey } from './chatFace'
import { type Dice, type ExtrasState, MessageEffect } from './extrasSchema'
import { PlayLottie, isLottie } from './lottie'
import type { Model } from './main'
import { Message } from './message'
import { accountIdOf, canInChat } from './networks'
import { emojiText } from './richText'
import { accountCall } from './telegram'
import { silent } from './webKitGtk'
import { t } from './words'

type Step = Component.Step<Model, Message, never>
type Of<T extends Message['_tag']> = Extract<Message, { readonly _tag: T }>

const evolve = ($: Step, change: (state: ExtrasState) => ExtrasState): Step =>
  $.evolve({ extras: change })

const effectKey = (accountId: string, effect: string): string =>
  `${accountId}/${effect}`

// Commands. None of them matters enough to say that it failed.

export const LoadEffects = Command.make(
  'LoadEffects',
  { args: { accountId: Schema.String } },
  ({ accountId }) =>
    Effect.tryPromise(() => accountCall(accountId, 'message_effects')).pipe(
      Effect.match({
        onSuccess: value =>
          Message.LoadedEffects({
            accountId,
            effects: Option.getOrElse(
              Schema.decodeUnknownOption(Schema.Array(MessageEffect))(value),
              () => [],
            ),
          }),
        onFailure: () => Message.CompletedQuietly(),
      }),
    ),
)

/** The effect of one message. */
export const FindEffect = Command.make(
  'FindEffect',
  { args: { accountId: Schema.String, effect: Schema.String } },
  ({ accountId, effect }) =>
    Effect.tryPromise(() =>
      accountCall(accountId, 'message_effect', { effect }),
    ).pipe(
      Effect.match({
        onSuccess: value =>
          Option.match(Schema.decodeUnknownOption(MessageEffect)(value), {
            onNone: () => Message.CompletedQuietly(),
            onSome: found => Message.FoundEffect({ accountId, effect: found }),
          }),
        onFailure: () => Message.CompletedQuietly(),
      }),
    ),
)

export const FindReactionEffect = Command.make(
  'FindReactionEffect',
  { args: { accountId: Schema.String, emoji: Schema.String } },
  ({ accountId, emoji }) =>
    Effect.tryPromise(() =>
      accountCall(accountId, 'reaction_animation', { emoji }),
    ).pipe(
      Effect.match({
        onSuccess: value =>
          Option.match(Schema.decodeUnknownOption(Animation)(value), {
            onNone: () => Message.CompletedQuietly(),
            onSome: animation =>
              Message.FoundReactionEffect({ accountId, emoji, animation }),
          }),
        onFailure: () => Message.CompletedQuietly(),
      }),
    ),
)

export type EffectSteps = {
  readonly loadFiles: (
    step: Step,
    accountId: string,
    files: ReadonlyArray<{ readonly fileId: number; readonly mime: string }>,
  ) => Step
}

/** Starts an animation over the chat, once its file is here. */
const play = (
  $: Step,
  steps: EffectSteps,
  accountId: string,
  emoji: string,
  animation: BigEmoji | undefined,
): Step => {
  const next = evolve($, state => ({
    ...state,
    playing: Option.some({
      nonce:
        Option.match(state.playing, {
          onNone: () => 0,
          onSome: playing => playing.nonce,
        }) + 1,
      accountId,
      emoji,
      ...(animation === undefined ? {} : { animation }),
    }),
  }))
  return animation === undefined
    ? next
    : steps.loadFiles(next, accountId, [animation])
}

/** Plays a message's effect: at once when it is known, else once it is. */
export const playEffect = (
  $: Step,
  steps: EffectSteps,
  chatId: string,
  effect: string,
): Step => {
  if ($.model.fixturePreview || !canInChat($.model, chatId, 'messageEffects')) {
    return $
  }
  const accountId = accountIdOf($.model, chatId)
  const known = $.model.extras.effects[effectKey(accountId, effect)]
  return known === undefined
    ? $.run(FindEffect.make({ accountId, effect }))
    : play($, steps, accountId, known.emoji, known.animation)
}

/** Asks for the animation of a reaction just given. */
export const playReaction = ($: Step, chatId: string, emoji: string): Step =>
  $.model.fixturePreview ||
  emoji === '' ||
  !canInChat($.model, chatId, 'messageEffects')
    ? $
    : $.run(
        FindReactionEffect.make({
          accountId: accountIdOf($.model, chatId),
          emoji,
        }),
      )

export const effectUpdates = (steps: EffectSteps) => ({
  LoadedEffects: ($: Step, { accountId, effects }: Of<'LoadedEffects'>): Step =>
    evolve($, state => ({
      ...state,
      offered: {
        ...state.offered,
        [accountId]: effects.map(effect => effect.id),
      },
      effects: {
        ...state.effects,
        ...Object.fromEntries(
          effects.map(effect => [effectKey(accountId, effect.id), effect]),
        ),
      },
    })),
  FoundEffect: ($: Step, { accountId, effect }: Of<'FoundEffect'>): Step =>
    play(
      evolve($, state => ({
        ...state,
        effects: {
          ...state.effects,
          [effectKey(accountId, effect.id)]: effect,
        },
      })),
      steps,
      accountId,
      effect.emoji,
      effect.animation,
    ),
  FoundReactionEffect: (
    $: Step,
    { accountId, emoji, animation }: Of<'FoundReactionEffect'>,
  ): Step => play($, steps, accountId, emoji, animation),
  ClickedEffect: ($: Step, { chatId, effect }: Of<'ClickedEffect'>): Step =>
    playEffect($, steps, chatId, effect),
  FinishedEffect: ($: Step, { nonce }: Of<'FinishedEffect'>): Step =>
    evolve($, state => ({
      ...state,
      playing: Option.filter(state.playing, playing => playing.nonce !== nonce),
    })),
})

/** The effects a message of this chat can be sent with: only to a person,
 *  and those that cost nothing. */
export const effectsFor = (
  model: Model,
  chatId: string,
): ReadonlyArray<MessageEffect> => {
  const accountId = accountIdOf(model, chatId)
  return (model.extras.offered[accountId] ?? []).flatMap(id => {
    const effect = model.extras.effects[effectKey(accountId, id)]
    return effect === undefined || effect.premium ? [] : [effect]
  })
}

/** Asks for them the first time the menu that has them opens. */
export const wantEffects = ($: Step, chatId: string): Step => {
  const { model } = $
  const accountId = accountIdOf(model, chatId)
  const dialog = model.accounts.some(account =>
    account.chats.some(chat => chat.id === chatId && chat.kind === 'Dialog'),
  )
  return model.fixturePreview ||
    !dialog ||
    accountId in model.extras.offered ||
    !canInChat(model, chatId, 'messageEffects')
    ? $
    : $.run(LoadEffects.make({ accountId }))
}

// The views.

const fileOf = (
  model: Model,
  accountId: string,
  fileId: number,
): string | undefined => {
  const url = model.files[fileKey(accountId, fileId)]
  return url === undefined || url === '' || url === 'failed' ? undefined : url
}

/** Says when the video of this element ended. */
const WatchEnd = Mount.makeStream(
  'WatchEnd',
  { args: {} },
  (video: HTMLElement) =>
    Stream.fromEventListener(video, 'ended').pipe(
      Stream.map(() => 'ended' as const),
    ),
)

/** One animation, played once and left on its last picture. */
const once = (
  src: string,
  mime: string,
  ended: Message,
  h: Html.H<Message>,
): View.Input<Message> =>
  isLottie(mime)
    ? h.span
        .key(`once:${src}`)
        .class('absolute inset-0 block [&>svg]:size-full')
        .onMount(PlayLottie({ src, once: true }).pipe(Mount.map(() => ended)))
    : mime.startsWith('video/')
      ? h.video
          .key(`once:${src}`)
          .class('absolute inset-0 size-full object-contain')
          .attrs({ src, autoplay: '', playsinline: '' })
          .prop('muted', silent().muted)
          .prop('volume', silent().volume)
          .onMount(WatchEnd({}).pipe(Mount.map(() => ended)))
      : h.img
          .class('absolute inset-0 size-full object-contain')
          .attrs({ src, alt: '', draggable: 'false' })

/** A die: rolling until its number is known, then stopping on it. */
export const diceView = (
  model: Model,
  dice: Dice,
  h: Html.H<Message>,
): View.Input<Message> => {
  const layers = dice.value === 0 ? dice.rolling : dice.stops
  const files = (layers ?? []).map(layer => ({
    src: fileOf(model, model.selectedAccountId, layer.fileId),
    mime: layer.mime,
  }))
  const here = files.length > 0 && files.every(file => file.src !== undefined)
  return h.div
    .class('tg-dice relative size-[8.5rem]')
    .attrs({
      role: 'img',
      'aria-label':
        dice.value === 0
          ? t('{emoji} rolling', { emoji: dice.emoji })
          : `${dice.emoji} ${dice.value}`,
    })
    .children(
      ...(here
        ? files.map(({ src, mime }) =>
            once(src ?? '', mime, Message.CompletedQuietly(), h),
          )
        : [
            h.div
              .key('still')
              .class(
                'flex size-full flex-col items-center justify-center text-[15px]',
              )
              .children(
                ...emojiText(dice.emoji, h, 'size-[5rem] object-contain'),
                dice.value === 0 ? null : h.span.children(`${dice.value}`),
              ),
          ]),
    )
}

/** The mark of a message sent with an effect: a tap plays it again. */
export const effectMark = (
  model: Model,
  chatId: string,
  line: ChatLine,
  h: Html.H<Message>,
): View.Input<Message> => {
  const effect = line.extras?.effect
  if (effect === undefined || !canInChat(model, chatId, 'messageEffects')) {
    return null
  }
  const known =
    model.extras.effects[effectKey(accountIdOf(model, chatId), effect)]
  return h.button
    .key('effect')
    .class(
      'tg-effect cursor-pointer rounded-tg-pill border-0 bg-[color-mix(in_srgb,var(--tg-primary)_14%,transparent)] px-2 py-0.5 text-[13px] text-inherit',
    )
    .attrs({ type: 'button', 'aria-label': t('Play the effect again') })
    .on('click', Message.ClickedEffect({ chatId, effect }))
    .children(...emojiText(known?.emoji ?? '✨', h))
}

/** The animation over the chat. */
export const effectOverlay = (model: Model, h: Html.H<Message>) =>
  Option.match(model.extras.playing, {
    onNone: () => null,
    onSome: ({ nonce, accountId, animation }) => {
      const src =
        animation === undefined
          ? undefined
          : fileOf(model, accountId, animation.fileId)
      return animation === undefined || src === undefined
        ? null
        : h.div
            .key(`effect:${nonce}`)
            .class(
              'tg-effect-overlay pointer-events-none fixed inset-0 z-60 flex items-center justify-center motion-reduce:hidden',
            )
            .attr('aria-hidden', 'true')
            .children(
              h.div
                .class('relative size-[min(24rem,80vmin)]')
                .children(
                  once(
                    src,
                    animation.mime,
                    Message.FinishedEffect({ nonce }),
                    h,
                  ),
                ),
            )
    },
  })
