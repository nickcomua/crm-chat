import * as Effect from 'effect/Effect'
import * as Option from 'effect/Option'
import * as Schema from 'effect/Schema'
import { Command, type Component, Mount } from 'effect/ui'
import type { Html } from 'effect/ui/html'

import {
  type KeptSticker,
  StickerChoice,
  keptUrl,
  removeSticker,
  saveSticker,
  searchStickers,
  sendAnySticker,
  stickerShelf,
} from './across'
import type { ChatLine } from './chatFace'
import { fileKey } from './chatFace'
import { starIcon, timerIcon } from './icons'
import { PlayLottie, isLottie } from './lottie'
import type { Model } from './main'
import { Message } from './message'
import { type Network, can, networkName } from './networks'
import { tabClass } from './overlays'
/**
 * The composer's stickers, of every network in one panel (across.ts): the
 * ones sent lately, the ones saved in the app, the open chat's account's
 * packs, and the other accounts'. Any of them goes to any chat: the client
 * makes it what the chat's network takes. A search finds them by emoji and
 * by name.
 */
import { replyArgs } from './replying'
import { SendOptions } from './sendOptions'
import { SIDE_SCROLL } from './sideScroll'
import {
  StickerItem,
  type StickerPack,
  desktopFailure,
  lineFrom,
  stickerPack,
  stickerPacks,
} from './telegram'
import { looping, silent } from './webKitGtk'
import { t } from './words'

type Step = Component.Step<Model, Message, never>
type Of<T extends Message['_tag']> = Extract<Message, { readonly _tag: T }>
type Files = ReadonlyArray<{ readonly fileId: number; readonly mime: string }>

/** What the panel needs of main.ts. */
export type ShelfSteps = {
  readonly loadFiles: (step: Step, accountId: string, files: Files) => Step
}

/** The key of a kept sticker's file in the Model's `files`. */
const keptKey = (key: string) => `kept:${key}`

/** The tab of another account's pack. */
export const otherTab = (accountId: string, setId: string) =>
  `other:${accountId}:${setId}`

/** The file a sticker is drawn from: its still, when it has one to play over. */
const drawnFrom = (sticker: StickerItem) =>
  isLottie(sticker.mime) && sticker.thumbFileId !== undefined
    ? { fileId: sticker.thumbFileId, mime: 'image/webp' }
    : { fileId: sticker.fileId, mime: sticker.mime }

export const LoadShelf = Command.make('LoadShelf', {}, () =>
  Effect.tryPromise(() => stickerShelf()).pipe(
    Effect.match({
      onSuccess: shelf => Message.LoadedShelf({ shelf }),
      onFailure: error =>
        Message.FailedShelf({ error: desktopFailure(error.cause) }),
    }),
  ),
)

export const LoadKept = Command.make(
  'LoadKept',
  { args: { key: Schema.String, mime: Schema.String } },
  ({ key, mime }) =>
    Effect.tryPromise(() => keptUrl(key, mime)).pipe(
      Effect.match({
        onSuccess: url => Message.LoadedFile({ key: keptKey(key), url }),
        onFailure: () => Message.FailedFile({ key: keptKey(key) }),
      }),
    ),
)

export const LoadOtherPacks = Command.make(
  'LoadOtherPacks',
  { args: { accountId: Schema.String } },
  ({ accountId }) =>
    Effect.tryPromise(() => stickerPacks(accountId)).pipe(
      Effect.match({
        onSuccess: packs => Message.LoadedOtherPacks({ accountId, packs }),
        // An account away has no packs to show now.
        onFailure: () => Message.LoadedOtherPacks({ accountId, packs: [] }),
      }),
    ),
)

export const LoadOtherPack = Command.make(
  'LoadOtherPack',
  { args: { accountId: Schema.String, setId: Schema.String } },
  ({ accountId, setId }) =>
    Effect.tryPromise(() => stickerPack(accountId, setId)).pipe(
      Effect.match({
        onSuccess: pack => Message.LoadedOtherPack({ accountId, pack }),
        onFailure: error =>
          Message.FailedShelf({ error: desktopFailure(error.cause) }),
      }),
    ),
)

// How long typing rests before the accounts are searched.
const SEARCH_AFTER = 350

export const SearchStickers = Command.make(
  'SearchStickers',
  {
    args: { accountId: Schema.String, query: Schema.String },
    // Typed on: the search still waiting is not made.
    mode: 'switch',
    group: ['accountId'],
  },
  ({ accountId, query }) =>
    Effect.sleep(SEARCH_AFTER).pipe(
      Effect.andThen(Effect.tryPromise(() => searchStickers(accountId, query))),
      Effect.match({
        onSuccess: stickers =>
          Message.FoundAccountStickers({ query, accountId, stickers }),
        onFailure: () =>
          Message.FoundAccountStickers({ query, accountId, stickers: [] }),
      }),
    ),
)

export const SaveSticker = Command.make(
  'SaveSticker',
  { args: { accountId: Schema.String, sticker: StickerItem } },
  ({ accountId, sticker }) =>
    Effect.tryPromise(() => saveSticker(accountId, sticker)).pipe(
      Effect.match({
        onSuccess: () => Message.SavedSticker(),
        onFailure: error =>
          Message.FailedShelf({ error: desktopFailure(error.cause) }),
      }),
    ),
)

export const RemoveSticker = Command.make(
  'RemoveSticker',
  { args: { key: Schema.String } },
  ({ key }) =>
    Effect.tryPromise(() => removeSticker(key)).pipe(
      Effect.match({
        onSuccess: () => Message.CompletedQuietly(),
        onFailure: error =>
          Message.FailedShelf({ error: desktopFailure(error.cause) }),
      }),
    ),
)

export const SendAnySticker = Command.make(
  'SendAnySticker',
  {
    args: {
      accountId: Schema.String,
      chatId: Schema.String,
      choice: StickerChoice,
      replyTo: Schema.optional(Schema.String),
      options: Schema.optional(SendOptions),
    },
  },
  ({ accountId, chatId, choice, replyTo, options }) =>
    Effect.tryPromise(() =>
      sendAnySticker(accountId, chatId, choice, replyTo, options),
    ).pipe(
      Effect.match({
        onSuccess: message =>
          Message.SentMessage({
            id: chatId,
            line: lineFrom(message),
          }),
        onFailure: error =>
          Message.FailedSend({
            id: chatId,
            text: '',
            error: desktopFailure(error.cause),
          }),
      }),
    ),
)

/** The accounts whose network keeps stickers for them. */
const withStickers = (model: Model) =>
  model.accounts.filter(account =>
    can(account.network, 'stickers', model.reportedFeatures),
  )

const others = (model: Model) =>
  withStickers(model).filter(account => account.id !== model.selectedAccountId)

/** Loads the kept stickers' files not here yet. */
const loadKept = ($: Step, kept: ReadonlyArray<KeptSticker>): Step => {
  const wanted = new Map(
    kept
      .filter(sticker => !(keptKey(sticker.key) in $.model.files))
      .map(sticker => [sticker.key, sticker]),
  )
  return wanted.size === 0
    ? $
    : $.evolve({
        files: files => ({
          ...files,
          ...Object.fromEntries(
            [...wanted.keys()].map(key => [keptKey(key), '']),
          ),
        }),
      }).run(
        ...[...wanted.values()].map(({ key, mime }) =>
          LoadKept.make({ key, mime }),
        ),
      )
}

/**
 * The panel opened: the app's own stickers as they are now, and the other
 * accounts' packs the first time.
 */
export const openShelf = ($: Step): Step => {
  const { model } = $
  if (model.fixturePreview || model.selectedAccountId === '') {
    return $
  }
  const known = new Set(model.shelf.others.map(({ accountId }) => accountId))
  return $.evolve({
    shelf: shelf => ({ ...shelf, removing: false }),
  }).run(
    LoadShelf.make(),
    ...others(model)
      .filter(account => !known.has(account.id))
      .map(account => LoadOtherPacks.make({ accountId: account.id })),
  )
}

/** The stickers of the tab `tab`, when it is another account's pack. */
const otherPack = (model: Model, tab: string) => {
  for (const { accountId, packs } of model.shelf.others) {
    const pack = packs.find(known => otherTab(accountId, known.id) === tab)
    if (pack !== undefined) {
      return { accountId, pack }
    }
  }
  return undefined
}

/** Another account's pack chosen: its stickers, loaded the first time. */
export const showOtherTab = ($: Step, tab: string, steps: ShelfSteps): Step => {
  const found = otherPack($.model, tab)
  if (found === undefined) {
    return $
  }
  const { accountId, pack } = found
  return pack.stickers.length > 0
    ? steps.loadFiles($, accountId, pack.stickers.map(drawnFrom))
    : $.run(LoadOtherPack.make({ accountId, setId: pack.id }))
}

/** A message's sticker as a sticker of its account. */
const stickerOf = (line: ChatLine): StickerItem | undefined =>
  line.media?.kind !== 'sticker'
    ? undefined
    : {
        fileId: line.media.fileId,
        ...(line.media.thumbFileId === undefined
          ? {}
          : { thumbFileId: line.media.thumbFileId }),
        // Telegram names a sticker's file by its emoji.
        emoji: /\p{Extended_Pictographic}/u.test(line.media.name)
          ? line.media.name
          : '',
        name: /\p{Extended_Pictographic}/u.test(line.media.name)
          ? ''
          : line.media.name.replace(/\.\w{2,5}$/, ''),
        mime: line.media.mime,
        width: line.media.width,
        height: line.media.height,
        setId: line.media.setId ?? '',
      }

/** The handlers for the messages of stickers (spread into `update`). */
export const shelfHandlers = (steps: ShelfSteps) => ({
  LoadedShelf: ($: Step, { shelf }: Of<'LoadedShelf'>): Step =>
    loadKept($.evolve({ shelf: known => ({ ...known, shelf }) }), [
      ...shelf.recent,
      ...shelf.saved,
    ]),
  LoadedOtherPacks: (
    $: Step,
    { accountId, packs }: Of<'LoadedOtherPacks'>,
  ): Step =>
    steps.loadFiles(
      $.evolve({
        shelf: known => ({
          ...known,
          others: [
            ...known.others.filter(other => other.accountId !== accountId),
            { accountId, packs },
          ],
        }),
      }),
      accountId,
      packs.flatMap(pack =>
        pack.cover === undefined ? [] : [drawnFrom(pack.cover)],
      ),
    ),
  LoadedOtherPack: (
    $: Step,
    { accountId, pack }: Of<'LoadedOtherPack'>,
  ): Step =>
    steps.loadFiles(
      $.evolve({
        shelf: known => ({
          ...known,
          others: known.others.map(other =>
            other.accountId === accountId
              ? {
                  ...other,
                  packs: other.packs.map(old =>
                    old.id === pack.id ? pack : old,
                  ),
                }
              : other,
          ),
        }),
      }),
      accountId,
      pack.stickers.map(drawnFrom),
    ),
  ClickedAnySticker: ($: Step, { choice }: Of<'ClickedAnySticker'>): Step => {
    const { model } = $
    if (
      Option.isNone(model.maybeOpenChatId) ||
      model.fixturePreview ||
      model.selectedAccountId === ''
    ) {
      return $
    }
    const chatId = model.maybeOpenChatId.value
    const answered = replyArgs(model, chatId)
    return $.evolve({ composerTool: 'Closed', reply: Option.none() }).run(
      SendAnySticker.make({
        accountId: model.selectedAccountId,
        chatId,
        choice,
        ...answered,
      }),
    )
  },
  UpdatedStickerQuery: (
    $: Step,
    { value }: Of<'UpdatedStickerQuery'>,
  ): Step => {
    const { model } = $
    const query = value.trim()
    const next = $.evolve({
      shelf: shelf => ({
        ...shelf,
        query: value,
        found: query === shelf.query.trim() ? shelf.found : [],
      }),
    })
    return query === '' ||
      query === model.shelf.query.trim() ||
      model.fixturePreview
      ? next
      : next.run(
          ...withStickers(model).map(account =>
            SearchStickers.make({ accountId: account.id, query }),
          ),
        )
  },
  FoundAccountStickers: (
    $: Step,
    { query, accountId, stickers }: Of<'FoundAccountStickers'>,
  ): Step =>
    // Typed on since.
    query !== $.model.shelf.query.trim()
      ? $
      : steps.loadFiles(
          $.evolve({
            shelf: shelf => ({
              ...shelf,
              found: [
                ...shelf.found.filter(other => other.accountId !== accountId),
                { accountId, stickers },
              ],
            }),
          }),
          accountId,
          stickers.map(drawnFrom),
        ),
  ClickedSaveSticker: (
    $: Step,
    { chatId, messageId }: Of<'ClickedSaveSticker'>,
  ): Step => {
    const { model } = $
    const closed = $.evolve({ messageMenu: Option.none() })
    const line = model.faces
      .find(face => face.id === chatId)
      ?.lines.find(known => known.id === messageId)
    const sticker = line === undefined ? undefined : stickerOf(line)
    return sticker === undefined ||
      model.fixturePreview ||
      model.selectedAccountId === ''
      ? closed
      : closed.run(
          SaveSticker.make({ accountId: model.selectedAccountId, sticker }),
        )
  },
  SavedSticker: ($: Step): Step => $.evolve({ notice: t('Sticker saved') }),
  FailedShelf: ($: Step, { error }: Of<'FailedShelf'>): Step =>
    $.evolve({ notice: error }),
  ToggledRemoveStickers: ($: Step): Step =>
    $.evolve({
      shelf: shelf => ({ ...shelf, removing: !shelf.removing }),
    }),
  ClickedRemoveSticker: ($: Step, { key }: Of<'ClickedRemoveSticker'>): Step =>
    $.evolve({
      shelf: state => {
        const saved = state.shelf.saved.filter(known => known.key !== key)
        return {
          ...state,
          shelf: { ...state.shelf, saved },
          removing: state.removing && saved.length > 0,
        }
      },
    }).run(RemoveSticker.make({ key })),
})

/** A sticker as the panel draws it. */
type Drawn = {
  readonly id: string
  // Its file in the Model's `files`, and what that is.
  readonly file: string
  readonly mime: string
  readonly label: string
  readonly message: Message
}

const kept =
  (removing: boolean) =>
  (sticker: KeptSticker): Drawn => ({
    id: `kept:${sticker.key}`,
    file: keptKey(sticker.key),
    mime: sticker.mime,
    label: sticker.emoji === '' ? sticker.name : sticker.emoji,
    message: removing
      ? Message.ClickedRemoveSticker({ key: sticker.key })
      : Message.ClickedAnySticker({ choice: { key: sticker.key } }),
  })

const owned =
  (model: Model, accountId: string) =>
  (sticker: StickerItem, index: number): Drawn => {
    const file = drawnFrom(sticker)
    return {
      id: `${accountId}:${sticker.fileId}:${index}`,
      file: fileKey(accountId, file.fileId),
      mime: file.mime,
      label: sticker.emoji === '' ? (sticker.name ?? '') : sticker.emoji,
      message:
        accountId === model.selectedAccountId
          ? Message.ClickedSticker({ sticker })
          : Message.ClickedAnySticker({ choice: { accountId, sticker } }),
    }
  }

/** A sticker's picture; one with nothing but its animation plays. */
const picture = (
  model: Model,
  drawn: Pick<Drawn, 'file' | 'mime' | 'label'>,
  h: Html.H<Message>,
) => {
  const url = model.files[drawn.file]
  if (url === undefined || url === '' || url === 'failed') {
    return h.span.class(
      'block size-full animate-skeleton-pulse rounded-tg-media bg-tg-hover motion-reduce:animate-none',
    )
  }
  if (isLottie(drawn.mime)) {
    return h.span
      .key(`lottie:${url}`)
      .class('block size-full [&>svg]:size-full')
      .onMount(
        PlayLottie({ src: url }).pipe(
          Mount.map(() => Message.CompletedQuietly()),
        ),
      )
  }
  return drawn.mime === 'video/webm'
    ? h.video
        // By its file, never another in the same element (mediaView.ts).
        .key(`video:${url}`)
        .class('block size-full object-contain')
        .attrs({ src: url, autoplay: '', ...looping(), playsinline: '' })
        .prop('muted', silent().muted)
        .prop('volume', silent().volume)
    : h.img
        .class('block size-full object-contain')
        .attrs({ src: url, alt: drawn.label, draggable: 'false' })
}

const grid = (
  model: Model,
  stickers: ReadonlyArray<Drawn>,
  h: Html.H<Message>,
  removing = false,
) =>
  h.div
    .class(
      'tg-sticker-grid grid grid-cols-[repeat(auto-fill,minmax(4.5rem,1fr))] gap-1 p-2',
    )
    .children(
      ...stickers.map(drawn =>
        h.button
          .key(drawn.id)
          .class(
            `tg-sticker-choice relative aspect-square cursor-pointer rounded-tg-media border-0 bg-transparent p-1 hover:bg-tg-hover ${
              removing ? 'opacity-70' : ''
            }`,
          )
          .attrs({
            type: 'button',
            'aria-label': removing
              ? t('Remove sticker {sticker}', { sticker: drawn.label })
              : t('Sticker {sticker}', { sticker: drawn.label }),
          })
          .on('click', drawn.message)
          .children(
            picture(model, drawn, h),
            removing
              ? h.span
                  .class(
                    'absolute top-0 right-0 flex size-5 items-center justify-center rounded-tg-badge bg-tg-danger text-[14px] leading-none text-tg-danger-text',
                  )
                  .attr('aria-hidden', 'true')
                  .children('×')
              : null,
          ),
      ),
    )

const said = (text: string, role: 'status' | 'alert', h: Html.H<Message>) =>
  h.p
    .class('m-0 p-4 text-center text-[14px] text-tg-muted')
    .attr('role', role)
    .children(text)

/** A name and a grid under it, in what a search found. */
const section = (
  model: Model,
  title: string,
  stickers: ReadonlyArray<Drawn>,
  h: Html.H<Message>,
) =>
  stickers.length === 0
    ? null
    : h.div
        .key(title)
        .children(
          h.p
            .class('m-0 px-3 pt-2 text-[13px] font-medium text-tg-muted')
            .children(title),
          grid(model, stickers, h),
        )

/** The kept stickers with this emoji, or these words in their names. */
const matching = (
  stickers: ReadonlyArray<KeptSticker>,
  query: string,
): ReadonlyArray<KeptSticker> => {
  const words = query.toLowerCase()
  const plain = words.replaceAll('\uFE0F', '')
  return stickers.filter(
    sticker =>
      sticker.name.toLowerCase().includes(words) ||
      (sticker.emoji !== '' &&
        plain !== '' &&
        sticker.emoji.replaceAll('\uFE0F', '').includes(plain)),
  )
}

const searched = (model: Model, query: string, h: Html.H<Message>) => {
  const { shelf, found } = model.shelf
  const all = new Map(
    [...shelf.saved, ...shelf.recent].map(sticker => [sticker.key, sticker]),
  )
  const mine = matching([...all.values()], query).map(kept(false))
  const accounts = withStickers(model).flatMap(account => {
    const hit = found.find(({ accountId }) => accountId === account.id)
    return hit === undefined
      ? []
      : [
          {
            title: networkName[account.network],
            stickers: hit.stickers.map(owned(model, account.id)),
          },
        ]
  })
  const waiting = accounts.length < withStickers(model).length
  if (
    mine.length === 0 &&
    accounts.every(({ stickers }) => stickers.length === 0)
  ) {
    return said(waiting ? t('Searching…') : t('No stickers found'), 'status', h)
  }
  return h.div.children(
    section(model, t('Saved and recent'), mine, h),
    ...accounts.map(({ title, stickers }) =>
      section(model, title, stickers, h),
    ),
  )
}

/** The network's own recents, after the app's of other networks. */
const recents = (model: Model, network: Network | undefined) => {
  const own = model.stickers.recent
  const { recent } = model.shelf.shelf
  return [
    // The account's list has its own network's already.
    ...(own.length === 0
      ? recent
      : recent.filter(sticker => sticker.network !== network)
    ).map(kept(false)),
    ...own.map(owned(model, model.selectedAccountId)),
  ]
}

const tabButton = (
  tab: string,
  label: string,
  model: Model,
  h: Html.H<Message>,
) =>
  h.button
    .key(tab)
    .attrs({
      type: 'button',
      role: 'tab',
      'aria-label': label,
      title: label,
      'aria-selected': model.stickers.tab === tab ? 'true' : 'false',
    })
    .on('click', Message.ClickedStickerTab({ tab }))

const packTab = (
  model: Model,
  tab: string,
  accountId: string,
  pack: StickerPack,
  h: Html.H<Message>,
) =>
  tabButton(tab, pack.title, model, h)
    .class(
      `${model.stickers.tab === tab ? 'bg-tg-hover' : 'bg-transparent'} size-9 shrink-0 cursor-pointer rounded-tg-button border-0 p-0.5 text-tg-text`,
    )
    .children(
      pack.cover === undefined
        ? pack.title.slice(0, 1)
        : picture(model, owned(model, accountId)(pack.cover, 0), h),
    )

const shown = (model: Model, h: Html.H<Message>) => {
  const { stickers, shelf } = model
  const { tab } = stickers
  const network = model.accounts.find(
    account => account.id === model.selectedAccountId,
  )?.network
  if (tab === 'recent') {
    const recent = recents(model, network)
    if (recent.length > 0) {
      return grid(model, recent, h)
    }
    return said(
      stickers.packs.length === 0
        ? t(
            'No stickers yet. Save one from a chat, or tap a sticker to add its pack.',
          )
        : t('No recent stickers'),
      'status',
      h,
    )
  }
  if (tab === 'saved') {
    const { saved } = shelf.shelf
    return saved.length === 0
      ? said(
          t(
            'No saved stickers. A sticker’s menu in a chat has “Save sticker”.',
          ),
          'status',
          h,
        )
      : h.div.children(
          h.div.class('flex justify-end px-2 pt-1').children(
            h.button
              .class(
                'cursor-pointer rounded-tg-button border-0 bg-transparent px-2 py-1 text-[13px] font-medium text-tg-primary hover:bg-tg-hover',
              )
              .attrs({ type: 'button' })
              .on('click', Message.ToggledRemoveStickers())
              .children(shelf.removing ? t('Done') : t('Remove…')),
          ),
          grid(model, saved.map(kept(shelf.removing)), h, shelf.removing),
        )
  }
  const other = otherPack(model, tab)
  const pack = other?.pack ?? stickers.packs.find(known => known.id === tab)
  const account = other?.accountId ?? model.selectedAccountId
  return pack === undefined || pack.stickers.length === 0
    ? said(t('Loading stickers…'), 'status', h)
    : grid(model, pack.stickers.map(owned(model, account)), h)
}

/** The panel's Stickers side: search, the tabs, and the stickers. */
export const stickerPanel = (model: Model, h: Html.H<Message>) => {
  const { stickers, shelf } = model
  const query = shelf.query.trim()
  return h.div.class('flex min-h-0 flex-1 flex-col').children(
    h.input
      .class(
        'mx-2 mt-1.5 shrink-0 rounded-tg-search border-2 border-transparent bg-tg-hover px-3 py-[0.25rem] text-[14px] text-tg-text outline-none placeholder:text-tg-muted focus:border-tg-primary pointer-coarse:text-[16px]',
      )
      .attrs({
        type: 'search',
        placeholder: t('Search by emoji or name'),
        'aria-label': t('Search stickers'),
      })
      .value(shelf.query)
      .on('input', ({ value }) => Message.UpdatedStickerQuery({ value })),
    query !== '' || stickers.status !== 'Loaded'
      ? null
      : h.div
          .class(
            `flex shrink-0 gap-1 overflow-x-auto border-b border-tg-border px-2 py-1 ${SIDE_SCROLL}`,
          )
          .attrs({ role: 'tablist', 'aria-label': t('Sticker packs') })
          .children(
            tabButton('recent', t('Recent stickers'), model, h)
              .class(
                `${tabClass(stickers.tab === 'recent')} shrink-0 [&_svg]:size-5`,
              )
              .children(timerIcon(h)),
            tabButton('saved', t('Saved stickers'), model, h)
              .class(
                `${tabClass(stickers.tab === 'saved')} shrink-0 [&_svg]:size-5`,
              )
              .children(starIcon(h)),
            ...stickers.packs.map(pack =>
              packTab(model, pack.id, model.selectedAccountId, pack, h),
            ),
            ...shelf.others
              .filter(({ accountId }) => accountId !== model.selectedAccountId)
              .flatMap(({ accountId, packs }) =>
                packs.map(pack =>
                  packTab(
                    model,
                    otherTab(accountId, pack.id),
                    accountId,
                    pack,
                    h,
                  ),
                ),
              ),
          ),
    h.div
      .class('min-h-0 flex-1 overflow-y-auto')
      .children(
        stickers.status === 'Loading' || stickers.status === 'Idle'
          ? said(t('Loading stickers…'), 'status', h)
          : stickers.status === 'Failed'
            ? said(t('Could not load stickers'), 'alert', h)
            : query === ''
              ? shown(model, h)
              : searched(model, query, h),
      ),
  )
}
