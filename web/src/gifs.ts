/**
 * The composer panel's GIFs: those the account saved, and a search, for the
 * networks that have them (`gifs`). A GIF of a chat is saved from its
 * message's menu.
 *
 * The panel shows stills. Only the one under the pointer moves, so that a
 * panel of them does not open a player each: in the Linux app's web view
 * many at once stop the page (webKitGtk.ts).
 */
import * as Effect from 'effect/Effect'
import * as Option from 'effect/Option'
import * as Schema from 'effect/Schema'
import { Command, type Component } from 'effect/ui'
import type { Html } from 'effect/ui/html'

import { fileKey } from './chatFace'
import {
  GifItem as Gif,
  type GifItem,
  GifPage,
  type GifPanel,
} from './gifsSchema'
import { closeIcon } from './icons'
import { type Model, loadFiles, toSent } from './main'
import { loopVideo } from './mediaView'
import { Message } from './message'
import { canHere } from './networks'
import { replyArgs } from './replying'
import { SendOptions, sendOptionsArg } from './sendOptions'
import {
  accountCall,
  desktopFailure,
  lineFrom,
  messageOrFail,
} from './telegram'
import { t } from './words'
import { mustWait, refusal, takes } from './writing'

type Step = Component.Step<Model, Message, never>
type Of<T extends Message['_tag']> = Extract<Message, { readonly _tag: T }>

/** A search starts once nothing was typed for this long. */
const PAUSE_MS = 400

export const noGifs: GifPanel = {
  accountId: '',
  status: 'Loading',
  saved: [],
  query: '',
  found: [],
  search: 'Idle',
  playing: '',
}

const gifList = Schema.decodeUnknownEffect(Schema.Array(Gif))
const gifPage = Schema.decodeUnknownEffect(GifPage)

// Commands

export const LoadGifs = Command.make(
  'LoadGifs',
  { args: { accountId: Schema.String } },
  ({ accountId }) =>
    Effect.tryPromise(() => accountCall(accountId, 'saved_gifs')).pipe(
      Effect.flatMap(gifList),
      Effect.match({
        onSuccess: gifs => Message.LoadedGifs({ accountId, gifs }),
        onFailure: () => Message.FailedGifs({ accountId }),
      }),
    ),
)

export const PauseGifQuery = Command.make(
  'PauseGifQuery',
  { args: { query: Schema.String } },
  ({ query }) =>
    Effect.sleep(PAUSE_MS).pipe(Effect.as(Message.PausedGifQuery({ query }))),
)

export const SearchGifs = Command.make(
  'SearchGifs',
  {
    args: {
      accountId: Schema.String,
      query: Schema.String,
      from: Schema.optional(Schema.String),
    },
  },
  ({ accountId, query, from }) =>
    Effect.tryPromise(() =>
      accountCall(accountId, 'search_gifs', {
        query,
        ...(from === undefined ? {} : { from }),
      }),
    ).pipe(
      Effect.flatMap(gifPage),
      Effect.match({
        onSuccess: page => Message.FoundGifs({ accountId, query, page }),
        onFailure: () => Message.FailedGifSearch({ accountId, query }),
      }),
    ),
)

export const SaveGif = Command.make(
  'SaveGif',
  {
    args: {
      accountId: Schema.String,
      chatId: Schema.String,
      messageId: Schema.String,
    },
  },
  ({ accountId, chatId, messageId }) =>
    Effect.tryPromise(() =>
      accountCall(accountId, 'save_gif', { chatId, messageId }),
    ).pipe(
      Effect.match({
        onSuccess: () =>
          Message.ChangedGifs({ accountId, notice: t('GIF saved') }),
        onFailure: error =>
          Message.FailedAction({ error: desktopFailure(error.cause) }),
      }),
    ),
)

export const UnsaveGif = Command.make(
  'UnsaveGif',
  { args: { accountId: Schema.String, gif: Gif } },
  ({ accountId, gif }) =>
    Effect.tryPromise(() => accountCall(accountId, 'unsave_gif', { gif })).pipe(
      Effect.match({
        onSuccess: () => Message.ChangedGifs({ accountId, notice: '' }),
        onFailure: error =>
          Message.FailedAction({ error: desktopFailure(error.cause) }),
      }),
    ),
)

export const SendGif = Command.make(
  'SendGif',
  {
    args: {
      accountId: Schema.String,
      chatId: Schema.String,
      gif: Gif,
      replyTo: Schema.optional(Schema.String),
      options: Schema.optional(SendOptions),
    },
  },
  ({ accountId, chatId, gif, replyTo, options }) =>
    Effect.tryPromise(async () =>
      messageOrFail(
        await accountCall(accountId, 'send_gif', {
          chatId,
          gif,
          ...(replyTo === undefined ? {} : { replyTo }),
          ...(options === undefined
            ? {}
            : { options: sendOptionsArg(options) }),
        }),
      ),
    ).pipe(
      Effect.match({
        onSuccess: message =>
          Message.SentMessage({ id: chatId, line: lineFrom(message) }),
        onFailure: error =>
          Message.FailedSend({
            id: chatId,
            text: '',
            error: desktopFailure(error.cause),
          }),
      }),
    ),
)

// Updates

const stills = ($: Step, accountId: string, gifs: ReadonlyArray<GifItem>) =>
  loadFiles(
    $,
    accountId,
    gifs.map(({ thumbFileId, fileId, mime }) =>
      thumbFileId === undefined
        ? { fileId, mime }
        : { fileId: thumbFileId, mime: 'image/jpeg' },
    ),
  )

/**
 * The panel opens on the GIFs: the account's saved ones, loaded once; where
 * the network saves none (`saveGifs`), those in fashion.
 */
export const openGifs = ($: Step): Step => {
  const accountId = $.model.selectedAccountId
  if (
    $.model.gifs.accountId === accountId &&
    $.model.gifs.status !== 'Failed'
  ) {
    return $
  }
  return canHere($.model, 'saveGifs')
    ? $.evolve({ gifs: { ...noGifs, accountId } }).run(
        LoadGifs.make({ accountId }),
      )
    : $.evolve({
        gifs: { ...noGifs, accountId, status: 'Loaded', search: 'Loading' },
      }).run(SearchGifs.make({ accountId, query: '' }))
}

/** An answer for the account and the words the panel still shows. */
const searches = (model: Model, accountId: string, query: string): boolean =>
  model.gifs.accountId === accountId && model.gifs.query.trim() === query

export const gifUpdates = {
  LoadedGifs: ($: Step, { accountId, gifs }: Of<'LoadedGifs'>): Step =>
    $.model.gifs.accountId === accountId
      ? stills(
          $.evolve({
            gifs: panel => ({
              ...panel,
              status: 'Loaded' as const,
              saved: gifs,
            }),
          }),
          accountId,
          gifs,
        )
      : $,
  FailedGifs: ($: Step, { accountId }: Of<'FailedGifs'>): Step =>
    $.model.gifs.accountId === accountId
      ? $.evolve({
          gifs: panel => ({ ...panel, status: 'Failed' as const }),
        })
      : $,
  UpdatedGifQuery: ($: Step, { value }: Of<'UpdatedGifQuery'>): Step => {
    const query = value.trim()
    // Without words the saved ones show, where there are any.
    const idle = query === '' && canHere($.model, 'saveGifs')
    const next = $.evolve({
      gifs: ({ next: _next, ...panel }) => ({
        ...panel,
        query: value,
        found: [],
        search: idle ? ('Idle' as const) : ('Loading' as const),
      }),
    })
    return idle ? next : next.run(PauseGifQuery.make({ query }))
  },
  PausedGifQuery: ($: Step, { query }: Of<'PausedGifQuery'>): Step => {
    const { accountId, search } = $.model.gifs
    return search === 'Loading' && searches($.model, accountId, query)
      ? $.run(SearchGifs.make({ accountId, query }))
      : $
  },
  ClickedMoreGifs: ($: Step): Step => {
    const { accountId, next, query, search } = $.model.gifs
    return next === undefined || search === 'Loading'
      ? $
      : $.evolve({
          gifs: panel => ({ ...panel, search: 'Loading' as const }),
        }).run(SearchGifs.make({ accountId, query: query.trim(), from: next }))
  },
  FoundGifs: ($: Step, { accountId, query, page }: Of<'FoundGifs'>): Step => {
    if (!searches($.model, accountId, query)) {
      return $
    }
    const known = new Set($.model.gifs.found.map(gif => gif.id))
    const fresh = page.gifs.filter(gif => !known.has(gif.id))
    return stills(
      $.evolve({
        gifs: ({ next: _next, ...panel }) => ({
          ...panel,
          search: 'Idle' as const,
          found: [...panel.found, ...fresh],
          // A page with nothing new is the last.
          ...(page.next === undefined || fresh.length === 0
            ? {}
            : { next: page.next }),
        }),
      }),
      accountId,
      fresh,
    )
  },
  FailedGifSearch: (
    $: Step,
    { accountId, query }: Of<'FailedGifSearch'>,
  ): Step =>
    searches($.model, accountId, query)
      ? $.evolve({
          gifs: panel => ({
            ...panel,
            search: 'Failed' as const,
            // What the panel opens on is asked for again the next time.
            ...(query === '' ? { status: 'Failed' as const } : {}),
          }),
        })
      : $,
  PointedGif: ($: Step, { id }: Of<'PointedGif'>): Step => {
    const { accountId, found, saved } = $.model.gifs
    const gif = [...saved, ...found].find(known => known.id === id)
    const next = $.evolve({ gifs: panel => ({ ...panel, playing: id }) })
    return gif === undefined
      ? next
      : loadFiles(next, accountId, [{ fileId: gif.fileId, mime: gif.mime }])
  },
  ClickedGif: ($: Step, { gif }: Of<'ClickedGif'>): Step => {
    const { model } = $
    const chatId = Option.getOrUndefined(model.maybeOpenChatId)
    if (
      chatId === undefined ||
      model.fixturePreview ||
      model.selectedAccountId === ''
    ) {
      return $
    }
    // The networks refuse GIFs with stickers, as one.
    if (!takes(model, chatId, 'Stickers')) {
      return $.evolve({ notice: refusal('Stickers') })
    }
    if (mustWait(model, chatId)) {
      return $
    }
    const sent = $.evolve({
      composerTool: 'Closed',
      reply: Option.none(),
      gifs: panel => ({
        ...panel,
        playing: '',
        // The network puts one sent first among the saved ones.
        saved: canHere(model, 'saveGifs')
          ? [gif, ...panel.saved.filter(known => known.id !== gif.id)]
          : [],
      }),
    }).run(
      SendGif.make({
        accountId: model.selectedAccountId,
        chatId,
        gif,
        ...replyArgs(model, chatId),
      }),
    )
    return toSent(sent, chatId)
  },
  ClickedSaveGif: (
    $: Step,
    { chatId, messageId }: Of<'ClickedSaveGif'>,
  ): Step =>
    $.evolve({ messageMenu: Option.none() }).run(
      SaveGif.make({
        accountId: $.model.selectedAccountId,
        chatId,
        messageId,
      }),
    ),
  ClickedUnsaveGif: ($: Step, { gif }: Of<'ClickedUnsaveGif'>): Step =>
    $.evolve({
      gifs: panel => ({
        ...panel,
        playing: '',
        saved: panel.saved.filter(known => known.id !== gif.id),
      }),
    }).run(UnsaveGif.make({ accountId: $.model.gifs.accountId, gif })),
  ChangedGifs: ($: Step, { accountId, notice }: Of<'ChangedGifs'>): Step => {
    const next = notice === '' ? $ : $.evolve({ notice })
    // The panel of that account, once it was opened, has them anew.
    return next.model.gifs.accountId === accountId
      ? next.run(LoadGifs.make({ accountId }))
      : next
  },
}

// Views

const said = (text: string, role: 'status' | 'alert', h: Html.H<Message>) =>
  h.p
    .class('m-0 p-6 text-center text-[14px] text-tg-muted')
    .attr('role', role)
    .children(text)

const picture = (model: Model, gif: GifItem, h: Html.H<Message>) => {
  const { accountId, playing } = model.gifs
  const at = (fileId: number | undefined) =>
    fileId === undefined
      ? undefined
      : model.files[fileKey(accountId, fileId)] || undefined
  const full = at(gif.fileId)
  const still = at(gif.thumbFileId)
  if (full !== undefined && gif.mime === 'image/gif') {
    return h.img.class('size-full object-cover').attrs({ src: full, alt: '' })
  }
  if (full !== undefined && (playing === gif.id || still === undefined)) {
    return loopVideo(full, 'cover', h)
  }
  const mini =
    gif.mini === undefined ? undefined : `data:image/jpeg;base64,${gif.mini}`
  const src = still ?? mini
  return src === undefined
    ? null
    : h.img
        .class(`size-full object-cover${still === undefined ? ' blur-sm' : ''}`)
        .attrs({ src, alt: '' })
}

const tile = (
  model: Model,
  gif: GifItem,
  saved: boolean,
  index: number,
  h: Html.H<Message>,
) =>
  h.li
    .key(gif.id)
    .class(
      'relative h-24 min-w-16 flex-auto overflow-hidden rounded-tg-inset bg-tg-hover',
    )
    .style({
      width: `${(6 * Math.max(gif.width, 1)) / Math.max(gif.height, 1)}rem`,
    })
    .children(
      // The button takes the press, not the picture in it: a tap changes the
      // still for the video and back, and a press on a picture that is gone
      // before it ends is no click, so the GIF was not sent.
      h.button
        .class(
          'block size-full cursor-pointer border-0 bg-transparent p-0 [&>*]:pointer-events-none',
        )
        .attrs({
          type: 'button',
          'aria-label': t('Send GIF {number}', { number: index + 1 }),
        })
        .on('pointerenter', Message.PointedGif({ id: gif.id }))
        .on('pointerleave', Message.PointedGif({ id: '' }))
        .on('focus', Message.PointedGif({ id: gif.id }))
        .on('click', Message.ClickedGif({ gif }))
        .children(picture(model, gif, h)),
      saved
        ? h.button
            .class(
              'absolute top-1 right-1 flex size-6 cursor-pointer items-center justify-center rounded-tg-round border-0 bg-black/50 p-0 text-white [&_svg]:size-3.5',
            )
            .attrs({
              type: 'button',
              'aria-label': t('Remove GIF {number}', { number: index + 1 }),
            })
            .on('click', Message.ClickedUnsaveGif({ gif }))
            .children(closeIcon(h))
        : null,
    )

const grid = (
  model: Model,
  gifs: ReadonlyArray<GifItem>,
  saved: boolean,
  h: Html.H<Message>,
) =>
  h.ul
    .class('m-0 flex list-none flex-wrap gap-1 p-1.5')
    .attr('aria-label', saved ? t('Saved GIFs') : t('GIFs found'))
    .children(...gifs.map((gif, index) => tile(model, gif, saved, index, h)))

const body = (model: Model, h: Html.H<Message>) => {
  const { found, next, query, saved, search, status } = model.gifs
  if (query.trim() !== '' || !canHere(model, 'saveGifs')) {
    return [
      found.length === 0
        ? search === 'Loading'
          ? said(
              query.trim() === '' ? t('Loading GIFs…') : t('Searching…'),
              'status',
              h,
            )
          : search === 'Failed'
            ? said(t('Could not search GIFs'), 'alert', h)
            : said(t('No GIFs found'), 'status', h)
        : grid(model, found, false, h),
      found.length > 0 && next !== undefined
        ? h.button
            .class(
              'mx-auto mb-2 block cursor-pointer rounded-tg-button border-0 bg-transparent px-3 py-2 text-[14px] font-semibold text-tg-primary hover:bg-tg-hover disabled:opacity-50',
            )
            .attrs({
              type: 'button',
              ...(search === 'Loading' ? { disabled: '' } : {}),
            })
            .on('click', Message.ClickedMoreGifs())
            .children(t('More GIFs'))
        : null,
    ]
  }
  return [
    status === 'Loading'
      ? said(t('Loading GIFs…'), 'status', h)
      : status === 'Failed'
        ? said(t('Could not load GIFs'), 'alert', h)
        : saved.length === 0
          ? said(
              t(
                'No saved GIFs. Save one from the menu of a message with a GIF.',
              ),
              'status',
              h,
            )
          : grid(model, saved, true, h),
  ]
}

/** The panel's GIFs side. */
export const gifPanel = (model: Model, h: Html.H<Message>) =>
  h.div.class('flex min-h-0 flex-1 flex-col').children(
    h.input
      .class(
        'mx-2 mt-1.5 shrink-0 rounded-tg-search border-2 border-transparent bg-tg-hover px-3 py-[0.25rem] text-[14px] text-tg-text outline-none placeholder:text-tg-muted focus:border-tg-primary pointer-coarse:text-[16px]',
      )
      .attrs({
        type: 'search',
        placeholder: t('Search GIFs'),
        'aria-label': t('Search GIFs'),
      })
      .value(model.gifs.query)
      .on('input', ({ value }) => Message.UpdatedGifQuery({ value })),
    h.div.class('min-h-0 flex-1 overflow-y-auto').children(...body(model, h)),
  )
