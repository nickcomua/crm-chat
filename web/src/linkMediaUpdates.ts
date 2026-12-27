/**
 * Link media's commands and handlers (linkMedia.ts): asking the shell which
 * links have a play or download button, and the download once the person
 * presses it. The view is in `linkMediaView.ts`; kept apart because the view
 * needs `mediaView.ts`, which loads main.ts.
 */
import * as Effect from 'effect/Effect'
import * as Option from 'effect/Option'
import * as Schema from 'effect/Schema'
import { Command, type Component } from 'effect/ui'

import type { ChatLine } from './chatFace'
import {
  type LinkAnswer,
  linkItems,
  linkKey,
  unaskedLinks,
} from './linkMedia'
import type { Model } from './main'
import { Message } from './message'
import {
  desktopFailure,
  downloadLinkMedia,
  lineFrom,
  linkSites,
} from './telegram'

type Step = Component.Step<Model, Message, never>
type Of<T extends Message['_tag']> = Extract<Message, { readonly _tag: T }>

/** What the handlers need from main.ts. */
export type LinkMediaSteps = {
  // Puts a line in place of the one with its id, and starts its files.
  readonly replaceLine: (step: Step, chatId: string, line: ChatLine) => Step
  // Opens the viewer on a message's video, which plays.
  readonly view: (step: Step, chatId: string, messageId: string) => Step
  // Starts a message's track in the player.
  readonly play: (step: Step, chatId: string, line: ChatLine) => Step
}

// Commands

export const RecogniseLinks = Command.make(
  'RecogniseLinks',
  { args: { urls: Schema.Array(Schema.String) } },
  ({ urls }) =>
    Effect.tryPromise(() => linkSites(urls)).pipe(
      Effect.match({
        onSuccess: sites => Message.RecognisedLinks({ urls, sites }),
        // The links get no button; the cards still show.
        onFailure: () =>
          Message.RecognisedLinks({
            urls,
            sites: urls.map((): LinkAnswer => 'none'),
          }),
      }),
    ),
)

export const DownloadLinkMedia = Command.make(
  'DownloadLinkMedia',
  {
    args: {
      accountId: Schema.String,
      chatId: Schema.String,
      messageId: Schema.String,
      url: Schema.String,
      progressId: Schema.Number,
    },
  },
  ({ accountId, chatId, messageId, url, progressId }) =>
    Effect.tryPromise(() =>
      downloadLinkMedia(accountId, chatId, messageId, url, progressId),
    ).pipe(
      Effect.match({
        onSuccess: message =>
          Message.LoadedLinkMedia({ chatId, line: lineFrom(message) }),
        onFailure: error =>
          Message.FailedLinkMedia({
            chatId,
            messageId,
            error: desktopFailure(error.cause),
          }),
      }),
    ),
)

// Updates

/**
 * Asks the shell about the links in `lines` it has not seen, in the apps
 * only (the browser has no downloader). No network: the URL decides.
 */
export const recogniseLinks = (
  $: Step,
  lines: ReadonlyArray<ChatLine>,
): Step => {
  if (!$.model.inApp) {
    return $
  }
  const urls = unaskedLinks($.model.linkMedia, lines)
  return urls.length === 0
    ? $
    : $.evolve({
        linkMedia: state => ({
          ...state,
          sites: {
            ...state.sites,
            ...Object.fromEntries(urls.map(url => [url, ''])),
          },
        }),
      }).run(RecogniseLinks.make({ urls }))
}

/**
 * The id the shell reports a download's progress under: negative, so it
 * never meets a Telegram file's, and stable per message (FNV-1a).
 */
export const progressIdFor = (chatId: string, messageId: string): number => {
  let hash = 0x811c9dc5
  for (const character of `link:${linkKey(chatId, messageId)}`) {
    hash ^= character.charCodeAt(0)
    hash = Math.imul(hash, 0x01000193) >>> 0
  }
  return -((hash % 0x7fffffff) + 1)
}

const withoutKey = <A>(
  record: Readonly<Record<string, A>>,
  key: string,
): Record<string, A> =>
  Object.fromEntries(Object.entries(record).filter(([known]) => known !== key))

/**
 * What was pressed plays as soon as it is here: a press of Play is one
 * press. Not when the person has gone on to something else meanwhile:
 * another chat, or something open in the viewer. Photos (and a post that
 * begins with one) show in the bubble.
 */
const playsNow = (
  $: Step,
  steps: LinkMediaSteps,
  chatId: string,
  line: ChatLine,
): Step => {
  const { model } = $
  const first = linkItems(line)[0]
  if (
    !Option.contains(model.maybeOpenChatId, chatId) ||
    Option.isSome(model.viewer) ||
    first?.id === undefined ||
    first.media === undefined
  ) {
    return $
  }
  return first.media.kind === 'video'
    ? steps.view($, chatId, first.id)
    : first.media.kind === 'audio'
      ? steps.play($, chatId, first)
      : $
}

/** The link media messages' handlers, spread into `main.ts`'s update. */
export const linkMediaUpdates = (steps: LinkMediaSteps) => ({
  RecognisedLinks: ($: Step, { urls, sites }: Of<'RecognisedLinks'>): Step =>
    $.evolve({
      linkMedia: state => ({
        ...state,
        sites: {
          ...state.sites,
          ...Object.fromEntries(
            urls.map((url, index) => [url, sites[index] ?? 'none']),
          ),
        },
      }),
    }),
  ClickedLinkMedia: (
    $: Step,
    { chatId, messageId, url }: Of<'ClickedLinkMedia'>,
  ): Step => {
    const key = linkKey(chatId, messageId)
    const { model } = $
    if (key in model.linkMedia.loading || model.selectedAccountId === '') {
      return $
    }
    const progressId = progressIdFor(chatId, messageId)
    return $.evolve({
      linkMedia: state => ({
        ...state,
        // The shell reports progress under this id; a spinner until then.
        loading: { ...state.loading, [key]: progressId },
        failed: withoutKey(state.failed, key),
        plays: key,
      }),
    }).run(
      DownloadLinkMedia.make({
        accountId: model.selectedAccountId,
        chatId,
        messageId,
        url,
        progressId,
      }),
    )
  },
  LoadedLinkMedia: ($: Step, { chatId, line }: Of<'LoadedLinkMedia'>): Step => {
    const key = linkKey(chatId, line.id ?? '')
    const wanted = $.model.linkMedia.plays === key
    const shown = steps.replaceLine(
      $.evolve({
        linkMedia: state => ({
          ...state,
          loading: withoutKey(state.loading, key),
          plays: wanted ? '' : state.plays,
        }),
      }),
      chatId,
      line,
    )
    return wanted ? playsNow(shown, steps, chatId, line) : shown
  },
  FailedLinkMedia: (
    $: Step,
    { chatId, messageId, error }: Of<'FailedLinkMedia'>,
  ): Step => {
    const key = linkKey(chatId, messageId)
    return $.evolve({
      linkMedia: state => ({
        ...state,
        loading: withoutKey(state.loading, key),
        failed: { ...state.failed, [key]: error },
      }),
    })
  },
})
