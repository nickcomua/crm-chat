/**
 * A link's card before the message is sent (`linkCard`, `linkCardLayout`):
 * a row over the composer shows it once typing pauses. It can be left out,
 * be big or small, and stand over the text or under it. The network makes
 * the card; the site is not asked.
 */
import * as Effect from 'effect/Effect'
import * as Option from 'effect/Option'
import * as Schema from 'effect/Schema'
import * as Stream from 'effect/Stream'
import { Command, type Component, Subscription } from 'effect/ui'
import type { Html } from 'effect/ui/html'

import { LinkPreview } from './chatFace'
import type { Chat } from './generated/core'
import { closeIcon } from './icons'
import { initialLinkCard } from './linkCardSchema'
import type { Model } from './main'
import { Message } from './message'
import { accountIdOf, canInChat } from './networks'
import { emojiText } from './richText'
import { LinkChoice, type SendOptions } from './sendOptions'
import { accountCall } from './telegram'
import { withLinks } from './textLinks'
import { t } from './words'

type Step = Component.Step<Model, Message, never>
type Of<T extends Message['_tag']> = Extract<Message, { readonly _tag: T }>

/** The first link of a text, as it stands there. */
export const firstLink = (text: string): string | undefined => {
  const link = withLinks(text, undefined)?.find(entity => entity.type === 'url')
  return link === undefined
    ? undefined
    : text.slice(link.offset, link.offset + link.length)
}

/** What the composer's card is about; undefined where there is none. */
const keyOf = (model: Model): string | undefined => {
  const chatId = Option.getOrUndefined(model.maybeOpenChatId)
  if (
    chatId === undefined ||
    Option.isSome(model.editing) ||
    !canInChat(model, chatId, 'linkCard')
  ) {
    return undefined
  }
  const link = firstLink(model.draft)
  return link === undefined ? undefined : `${chatId}\u0000${link}`
}

export const LoadLinkCard = Command.make(
  'LoadLinkCard',
  {
    args: {
      accountId: Schema.String,
      chatId: Schema.String,
      text: Schema.String,
      key: Schema.String,
      choice: LinkChoice,
    },
  },
  ({ accountId, chatId, text, key, choice }) =>
    Effect.tryPromise(() =>
      accountCall(accountId, 'link_card', { chatId, text, choice }),
    ).pipe(
      Effect.match({
        onSuccess: value =>
          Message.LoadedLinkCard({
            key,
            choice,
            ...Option.match(Schema.decodeUnknownOption(LinkPreview)(value), {
              onNone: () => ({}),
              onSome: card => ({ card }),
            }),
          }),
        // No card to show: the text goes as it would have.
        onFailure: () => Message.LoadedLinkCard({ key, choice }),
      }),
    ),
)

const same = (one: LinkChoice, other: LinkChoice): boolean =>
  one.off === other.off &&
  one.large === other.large &&
  one.above === other.above

const load = ($: Step, key: string, choice: LinkChoice): Step => {
  const chatId = Option.getOrElse($.model.maybeOpenChatId, () => '')
  return $.model.fixturePreview
    ? $
    : $.run(
        LoadLinkCard.make({
          accountId: accountIdOf($.model, chatId),
          chatId,
          text: $.model.draft,
          key,
          choice,
        }),
      )
}

export const linkCardUpdates = {
  PausedAtLink: ($: Step, { key }: Of<'PausedAtLink'>): Step =>
    keyOf($.model) !== key
      ? $
      : load(
          $.evolve({ linkCard: () => ({ ...initialLinkCard, key }) }),
          key,
          {},
        ),
  LoadedLinkCard: (
    $: Step,
    { key, choice, card }: Of<'LoadedLinkCard'>,
  ): Step =>
    // An answer to a choice since changed is dropped.
    $.model.linkCard.key !== key || !same($.model.linkCard.choice, choice)
      ? $
      : $.evolve({
          linkCard: state => ({
            ...state,
            card: Option.fromUndefinedOr(card),
          }),
        }),
  ChoseLinkCard: ($: Step, { choice }: Of<'ChoseLinkCard'>): Step => {
    const { key } = $.model.linkCard
    const next = $.evolve({ linkCard: state => ({ ...state, choice }) })
    return choice.off === true || key !== keyOf($.model)
      ? next
      : load(next, key, choice)
  },
}

/** Asks for the card once typing pauses on another link. */
export const linkCardSubscriptions = (model: Model) => {
  const key = keyOf(model)
  return key === undefined || key === model.linkCard.key || model.fixturePreview
    ? []
    : [
        Subscription.make('link-card', key, value =>
          Stream.fromEffect(
            Effect.sleep('500 millis').pipe(
              Effect.as(Message.PausedAtLink({ key: value })),
            ),
          ),
        ),
      ]
}

/** What the composer's message goes with: the card as it was chosen. */
export const withLinkChoice = (
  model: Model,
  options: SendOptions | undefined,
): SendOptions | undefined => {
  const { key, choice } = model.linkCard
  return key !== keyOf(model) || Object.keys(choice).length === 0
    ? options
    : { ...options, link: choice }
}

const chip = (label: string, choice: LinkChoice, h: Html.H<Message>) =>
  h.button
    .key(label)
    .class(
      'cursor-pointer rounded-tg-pill border-0 bg-tg-hover px-2.5 py-1 text-[13px] text-tg-text',
    )
    .attrs({ type: 'button' })
    .on('click', Message.ChoseLinkCard({ choice }))
    .children(label)

/** The row over the composer. */
export const linkCardBar = (model: Model, chat: Chat, h: Html.H<Message>) => {
  const { key, choice, card: found } = model.linkCard
  const card = Option.getOrUndefined(found)
  if (card === undefined || key !== keyOf(model)) {
    return null
  }
  const off = choice.off === true
  const large = choice.large ?? card.large === true
  const above = choice.above === true
  return h.div
    .class(
      'tg-link-card-bar mx-auto flex w-[calc(100%-1.5rem)] max-w-[calc(var(--tg-column)+1rem)] items-center gap-2 rounded-t-tg-bar bg-tg-panel px-3 pt-2 pb-1 md:w-[calc(100%-2rem)]',
    )
    .attrs({
      role: 'group',
      'aria-label': t('Link preview'),
      'data-no-swipe': '',
    })
    .children(
      h.div
        .class(
          `min-w-0 flex-1 border-l-2 border-tg-primary pl-2${off ? ' opacity-50' : ''}`,
        )
        .children(
          h.div
            .class('truncate text-[14px] font-semibold text-tg-primary')
            .children(
              ...emojiText(
                off ? t('No link preview') : (card.site ?? card.url),
                h,
              ),
            ),
          h.div
            .class('truncate text-[14px] text-tg-muted')
            .children(
              ...emojiText(card.title ?? card.description ?? card.url, h),
            ),
        ),
      ...(off || !canInChat(model, chat.id, 'linkCardLayout')
        ? []
        : [
            card.resizable !== true
              ? null
              : chip(
                  large ? t('Smaller') : t('Larger'),
                  { ...choice, large: !large },
                  h,
                ),
            chip(
              above ? t('Below the text') : t('Above the text'),
              { ...choice, above: !above },
              h,
            ),
          ]),
      off
        ? chip(t('Show'), {}, h)
        : h.button
            .class(
              'flex size-8 shrink-0 cursor-pointer items-center justify-center rounded-tg-round border-0 bg-transparent text-tg-muted hover:bg-tg-hover',
            )
            .attrs({
              type: 'button',
              'aria-label': t('Send without link preview'),
            })
            .on('click', Message.ChoseLinkCard({ choice: { off: true } }))
            .children(closeIcon(h)),
    )
}
