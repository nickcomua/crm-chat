/**
 * Long posts read in the app (`articles`, crates/core `article.rs`): a web
 * page the network made readable (Telegram's Instant View), opened from its
 * link's card, and a message that is one itself. The site is not asked for
 * anything: text and pictures come from the network.
 *
 * Pictures and files load when the reader opens. Something that lives on
 * another site (a video player, a map) is a link to it, which asks as any
 * link does.
 */
import * as Effect from 'effect/Effect'
import * as Option from 'effect/Option'
import * as Schema from 'effect/Schema'
import { Command, type Component, type View } from 'effect/ui'
import type { Html } from 'effect/ui/html'

import {
  Article,
  type Block,
  type RichLine,
  type TableCell,
  mediaOf,
} from './articleSchema'
import { evolveExtras } from './bots'
import { type ChatLine, type Media, clockTime, dayLabel } from './chatFace'
import { closeIcon, playIcon } from './icons'
import { type Model, customEmojiShown as customIn } from './main'
import { stillOf } from './mediaView'
import { Message } from './message'
import { accountIdOf } from './networks'
import { mapsLink } from './places'
import { customEmojiIds, emojiText, richText } from './richText'
import { openGallery } from './stories'
import { accountCall, desktopFailure } from './telegram'
import { withLinks } from './textLinks'
import { t } from './words'

type Step = Component.Step<Model, Message, never>
type Of<T extends Message['_tag']> = Extract<Message, { readonly _tag: T }>

const decode = Schema.decodeUnknownOption(Article)

export const LoadArticle = Command.make(
  'LoadArticle',
  { args: { accountId: Schema.String, url: Schema.String } },
  ({ accountId, url }) =>
    Effect.tryPromise(() => accountCall(accountId, 'article', { url })).pipe(
      Effect.match({
        onSuccess: value =>
          Message.LoadedArticle({
            url,
            ...Option.match(decode(value), {
              onNone: () => ({}),
              onSome: article => ({ article }),
            }),
          }),
        onFailure: error =>
          Message.FailedArticle({ url, error: desktopFailure(error.cause) }),
      }),
    ),
)

/** All of a message that came cut short. */
export const LoadWholeMessage = Command.make(
  'LoadWholeMessage',
  {
    args: {
      accountId: Schema.String,
      chatId: Schema.String,
      messageId: Schema.String,
    },
  },
  ({ accountId, chatId, messageId }) =>
    Effect.tryPromise(() =>
      accountCall(accountId, 'whole_message', { chatId, messageId }),
    ).pipe(
      Effect.match({
        onSuccess: value =>
          Message.LoadedArticle({
            url: messageKey(chatId, messageId),
            ...Option.match(decode(value), {
              onNone: () => ({}),
              onSome: article => ({ article }),
            }),
          }),
        onFailure: error =>
          Message.FailedArticle({
            url: messageKey(chatId, messageId),
            error: desktopFailure(error.cause),
          }),
      }),
    ),
)

/** What names a message's article where a page's has its address. */
const messageKey = (chatId: string, messageId: string): string =>
  `message:${chatId}/${messageId}`

export type ArticleSteps = {
  readonly viewGallery: (step: Step, chatId: string, messageId: string) => Step
  // Loads the pictures, and asks for the custom emoji of the text.
  readonly loadAssets: (
    step: Step,
    accountId: string,
    lines: ReadonlyArray<ChatLine>,
  ) => Step
}

/** Every run of text in an article. */
const linesOf = (parts: ReadonlyArray<Block>): ReadonlyArray<RichLine> =>
  parts.flatMap((part): ReadonlyArray<RichLine> => {
    switch (part._tag) {
      case 'Heading':
      case 'Paragraph':
      case 'Small':
        return [part.text]
      case 'List':
        return part.items.flatMap(item => linesOf(item.blocks))
      case 'Quote':
      case 'Embed':
        return linesOf(part.blocks)
      case 'Details':
        return [part.title, ...linesOf(part.blocks)]
      case 'Table':
        return part.rows.flatMap(row => row.map(cell => cell.text))
      default:
        return []
    }
  })

/** An article as lines, for what loads a thread's files. */
const assetsOf = (article: Article): ReadonlyArray<ChatLine> => [
  ...mediaOf(article.blocks).map((media, index) => ({
    id: `picture${index}`,
    text: media.caption,
    mine: false,
    time: '',
    date: 0,
    media,
  })),
  ...linesOf(article.blocks)
    .filter(line => customEmojiIds(line.entities).length > 0)
    .map(line => ({ ...line, mine: false, time: '' })),
]

const read = (
  $: Step,
  steps: ArticleSteps,
  url: string,
  article: Article | undefined,
  error?: string,
): Step => {
  const reading = Option.getOrUndefined($.model.extras.reading)
  if (reading?.url !== url) {
    return $
  }
  if (article === undefined) {
    // No longer readable here: the page itself is offered.
    return evolveExtras($, state => ({
      ...state,
      reading: Option.some({ ...reading, status: 'Failed' as const }),
    })).evolve({
      notice: error ?? t('This page cannot be shown in the app'),
    })
  }
  return steps.loadAssets(
    evolveExtras($, state => ({
      ...state,
      reading: Option.some({ ...reading, status: 'Loaded' as const, article }),
    })),
    reading.accountId,
    assetsOf(article),
  )
}

export const articleUpdates = (steps: ArticleSteps) => ({
  ClickedArticle: ($: Step, { url }: Of<'ClickedArticle'>): Step =>
    $.model.fixturePreview || $.model.selectedAccountId === ''
      ? $
      : evolveExtras($, state => ({
          ...state,
          reading: Option.some({
            accountId: $.model.selectedAccountId,
            url,
            status: 'Loading' as const,
            toggled: [],
          }),
        })).run(
          LoadArticle.make({ accountId: $.model.selectedAccountId, url }),
        ),
  ClickedWholeMessage: (
    $: Step,
    { chatId, messageId }: Of<'ClickedWholeMessage'>,
  ): Step => {
    const accountId = accountIdOf($.model, chatId)
    const own = $.model.faces
      .find(face => face.id === chatId)
      ?.lines.find(line => line.id === messageId)?.extras?.article
    if (own === undefined) {
      return $
    }
    const url = messageKey(chatId, messageId)
    const opened = evolveExtras($, state => ({
      ...state,
      reading: Option.some({
        accountId,
        url,
        message: { chatId, messageId },
        status: 'Loading' as const,
        toggled: [],
      }),
    }))
    return own.cut === true && !$.model.fixturePreview
      ? opened.run(LoadWholeMessage.make({ accountId, chatId, messageId }))
      : read(opened, steps, url, own)
  },
  LoadedArticle: ($: Step, { url, article }: Of<'LoadedArticle'>): Step =>
    read($, steps, url, article),
  FailedArticle: ($: Step, { url, error }: Of<'FailedArticle'>): Step =>
    read($, steps, url, undefined, error),
  ToggledArticlePart: ($: Step, { part }: Of<'ToggledArticlePart'>): Step =>
    evolveExtras($, state => ({
      ...state,
      reading: Option.map(state.reading, reading => ({
        ...reading,
        toggled: reading.toggled.includes(part)
          ? reading.toggled.filter(known => known !== part)
          : [...reading.toggled, part],
      })),
    })),
  ClickedArticleMedia: (
    $: Step,
    { fileId }: Of<'ClickedArticleMedia'>,
  ): Step => {
    const reading = Option.getOrUndefined($.model.extras.reading)
    const items = assetsOf(reading?.article ?? { blocks: [] }).filter(
      line => line.media !== undefined,
    )
    const first = items.find(line => line.media?.fileId === fileId)?.id
    const chatId = Option.getOrElse($.model.maybeOpenChatId, () => '')
    return first === undefined
      ? $
      : steps.viewGallery(
          openGallery($, { chatId, title: titleOf(reading?.article), items }),
          chatId,
          first,
        )
  },
  ClosedArticle: ($: Step): Step =>
    evolveExtras($, state => ({ ...state, reading: Option.none() })),
})

/** Back closes the reader. */
export const articleBack = (model: Model): Option.Option<Message> =>
  Option.map(model.extras.reading, () => Message.ClosedArticle())

/** An article's title: its first heading, else its first words. */
export const titleOf = (article: Article | undefined): string => {
  const parts = article?.blocks ?? []
  const heading = parts.find(part => part._tag === 'Heading')
  return heading?._tag === 'Heading'
    ? heading.text.text
    : (linesOf(parts)[0]?.text.slice(0, 80) ?? '')
}

// The views.

const words = (
  model: Model,
  line: RichLine,
  h: Html.H<Message>,
): ReadonlyArray<View.Input<Message>> =>
  richText(line.text, withLinks(line.text, line.entities), customIn(model), h)

const HEADINGS = [
  'text-[26px] leading-tight',
  'text-[22px] leading-tight',
  'text-[19px]',
  'text-[17px]',
  'text-[16px]',
  'text-[15px]',
]

const ALIGN = { left: 'text-left', center: 'text-center', right: 'text-right' }

const FILES: ReadonlyArray<Media['kind']> = ['document', 'audio', 'voice']

const picture = (
  model: Model,
  media: Media,
  url: string | undefined,
  h: Html.H<Message>,
): View.Input<Message> => {
  if (FILES.includes(media.kind)) {
    return h.button
      .key(`file${media.fileId}`)
      .class(
        'block w-full cursor-pointer truncate rounded-tg-button border-0 bg-tg-hover px-3 py-2 text-left text-[15px] text-tg-text',
      )
      .attrs({ type: 'button' })
      .on('click', Message.ClickedArticleMedia({ fileId: media.fileId }))
      .children(media.name === '' ? t('Audio') : media.name)
  }
  const { image, blurred } = stillOf(model, media)
  return h.button
    .key(`picture${media.fileId}`)
    .class(
      'relative block w-full cursor-pointer overflow-hidden rounded-tg-thumb border-0 bg-black/10 p-0 *:pointer-events-none',
    )
    .attrs({ type: 'button', 'aria-label': t('View picture') })
    .style({
      aspectRatio:
        media.width > 0 && media.height > 0
          ? `${media.width} / ${media.height}`
          : '16 / 9',
    })
    .on(
      'click',
      url === undefined
        ? Message.ClickedArticleMedia({ fileId: media.fileId })
        : Message.ClickedLink({ url }),
    )
    .children(
      image === undefined
        ? null
        : h.img
            .class(
              `size-full object-cover${blurred ? ' scale-[1.12] blur-[14px]' : ''}`,
            )
            .attrs({ src: image, alt: '', draggable: 'false' }),
      media.kind === 'video' || media.kind === 'animation'
        ? h.span
            .class('absolute inset-0 flex items-center justify-center')
            .children(
              h.span
                .class(
                  'flex size-[52px] items-center justify-center rounded-tg-round bg-black/45 text-white',
                )
                .children(playIcon(h)),
            )
        : null,
    )
}

const cellView = (
  model: Model,
  cell: typeof TableCell.Type,
  bordered: boolean,
  at: number,
  h: Html.H<Message>,
) =>
  (cell.header === true ? h.th : h.td)
    .key(`${at}`)
    .class(
      `px-2 py-1 align-top ${ALIGN[cell.align]}${bordered ? ' border border-tg-border' : ''}${cell.header === true ? ' font-semibold' : ''}`,
    )
    .attrs({ colspan: `${cell.across}`, rowspan: `${cell.down}` })
    .children(...words(model, cell.text, h))

/** Blocks as elements; `at` names each by its place, for what opens. */
const blocksView = (
  model: Model,
  parts: ReadonlyArray<Block>,
  at: string,
  toggled: ReadonlyArray<string>,
  h: Html.H<Message>,
): ReadonlyArray<View.Input<Message>> =>
  parts.map((part, index) => {
    const place = `${at}${index}`
    const inner = (blocks: ReadonlyArray<Block>) =>
      blocksView(model, blocks, `${place}.`, toggled, h)
    const flipped = toggled.includes(place)
    switch (part._tag) {
      case 'Heading':
        return h.p
          .key(place)
          .class(
            `m-0 pt-2 font-semibold ${HEADINGS[part.level - 1] ?? HEADINGS[5] ?? ''}`,
          )
          .attrs({
            role: 'heading',
            'aria-level': `${Math.min(6, Math.max(1, part.level))}`,
          })
          .children(...words(model, part.text, h))
      case 'Paragraph':
        return h.p
          .key(place)
          .class('m-0 whitespace-pre-wrap')
          .children(...words(model, part.text, h))
      case 'Small':
        return h.p
          .key(place)
          .class('m-0 text-[14px] text-tg-muted')
          .children(
            ...words(model, part.text, h),
            part.date === undefined
              ? null
              : `${part.text.text === '' ? '' : ' · '}${dayLabel(part.date)}, ${clockTime(part.date)}`,
          )
      case 'Code':
        return h.pre
          .key(place)
          .class(
            'm-0 overflow-x-auto rounded-tg-well bg-tg-hover p-3 font-mono text-[14px]',
          )
          .children(part.text)
      case 'Divider':
        return h.hr
          .key(place)
          .class('my-1 w-1/3 border-0 border-t border-tg-border')
      case 'List':
        return h.ul
          .key(place)
          .class('m-0 flex list-none flex-col gap-1.5 p-0')
          .children(
            ...part.items.map((item, row) =>
              h.li
                .key(`${row}`)
                .class('flex gap-2')
                .children(
                  item.ticked === undefined
                    ? h.span
                        .class('min-w-5 shrink-0 text-right text-tg-muted')
                        .children(item.label)
                    : h.input
                        .class('mt-1 size-[1.05rem] shrink-0')
                        .attrs({ type: 'checkbox' })
                        .prop('checked', item.ticked)
                        .disabled(true),
                  h.div
                    .class('flex min-w-0 flex-1 flex-col gap-1.5')
                    .children(
                      ...blocksView(
                        model,
                        item.blocks,
                        `${place}.${row}.`,
                        toggled,
                        h,
                      ),
                    ),
                ),
            ),
          )
      case 'Quote':
        return h.blockquote
          .key(place)
          .class(
            'm-0 flex flex-col gap-1.5 border-0 border-l-[3px] border-solid border-tg-primary pl-3 italic',
          )
          .children(
            h.div
              .class(
                `flex flex-col gap-1.5${part.folded === true && !flipped ? ' max-h-[4.5rem] overflow-hidden' : ''}`,
              )
              .children(...inner(part.blocks)),
            part.folded === true
              ? h.button
                  .class(
                    'cursor-pointer self-start border-0 bg-transparent p-0 text-[14px] text-tg-primary',
                  )
                  .attrs({ type: 'button' })
                  .on('click', Message.ToggledArticlePart({ part: place }))
                  .children(flipped ? t('Show less') : t('Show all'))
              : null,
            part.credit === undefined
              ? null
              : h.span
                  .class('text-[14px] text-tg-muted')
                  .children(...words(model, part.credit, h)),
          )
      case 'Media':
        return h.div
          .key(place)
          .class('flex flex-col gap-1.5')
          .children(
            ...part.media.map(media => picture(model, media, part.url, h)),
            part.caption === undefined
              ? null
              : h.span
                  .class('text-[14px] text-tg-muted')
                  .children(...words(model, part.caption, h)),
          )
      case 'Table':
        return h.div
          .key(place)
          .class('overflow-x-auto')
          .children(
            h.table
              .class(
                `w-full border-collapse text-[15px]${part.striped ? ' [&_tr:nth-child(odd)]:bg-tg-hover' : ''}`,
              )
              .children(
                part.caption === undefined
                  ? null
                  : h.caption
                      .class('pb-1 text-[14px] text-tg-muted')
                      .children(...words(model, part.caption, h)),
                h.tbody.children(
                  ...part.rows.map((row, line) =>
                    h.tr
                      .key(`${line}`)
                      .children(
                        ...row.map((cell, column) =>
                          cellView(model, cell, part.bordered, column, h),
                        ),
                      ),
                  ),
                ),
              ),
          )
      case 'Details': {
        const open = part.open !== flipped
        return h.div
          .key(place)
          .class('flex flex-col gap-1.5')
          .children(
            h.button
              .class(
                'cursor-pointer border-0 bg-transparent p-0 text-left text-[16px] font-semibold text-tg-text',
              )
              .attrs({
                type: 'button',
                'aria-expanded': open ? 'true' : 'false',
              })
              .on('click', Message.ToggledArticlePart({ part: place }))
              .children(open ? '▾ ' : '▸ ', ...words(model, part.title, h)),
            ...(open ? inner(part.blocks) : []),
          )
      }
      case 'Embed':
        return h.div
          .key(place)
          .class('flex flex-col gap-1.5 rounded-tg-well bg-tg-hover p-3')
          .children(
            ...inner(part.blocks),
            part.url === ''
              ? null
              : linkRow(part.title === '' ? part.url : part.title, part.url, h),
          )
      case 'Links':
        return h.div
          .key(place)
          .class('flex flex-col gap-1.5 border-t border-tg-border pt-2')
          .children(
            part.title.text === ''
              ? null
              : h.span
                  .class('text-[14px] font-semibold text-tg-muted')
                  .children(...words(model, part.title, h)),
            ...part.items.map(item => linkRow(item.title, item.url, h)),
          )
      case 'Place':
        return linkRow(
          part.caption.text === '' ? t('Show on the map') : part.caption.text,
          mapsLink(part.location, false),
          h,
        )
      case 'Anchor':
        return h.span.key(place).attrs({ id: `article-${part.name}` })
      case 'Unknown':
        return h.p
          .key(place)
          .class('m-0 text-[14px] text-tg-muted')
          .children(t('This part does not show in this app'))
    }
  })

const linkRow = (title: string, url: string, h: Html.H<Message>) =>
  h.a
    .key(url)
    .class('text-tg-link [overflow-wrap:anywhere]')
    .attrs({ href: url, target: '_blank', rel: 'noopener noreferrer' })
    .on('click', Message.ClickedLink({ url }), { preventDefault: true })
    .children(...emojiText(title, h))

/** What shows of a long post in its bubble: the beginning, and Read. */
export const articleBubble = (
  model: Model,
  chatId: string,
  line: ChatLine,
  article: Article,
  h: Html.H<Message>,
): View.Input<Message> =>
  h.div
    .class('tg-article-bubble flex w-[20rem] max-w-full flex-col gap-2')
    .attrs({
      role: 'group',
      'aria-label': t('Post: {post}', { post: titleOf(article) }),
      ...(article.rtl === true ? { dir: 'rtl' } : {}),
    })
    .children(
      h.div
        .class('flex max-h-[18rem] flex-col gap-2 overflow-hidden')
        .children(...blocksView(model, article.blocks.slice(0, 8), 'b', [], h)),
      h.button
        .class(
          'cursor-pointer rounded-tg-button border-0 bg-[color-mix(in_srgb,var(--tg-primary)_14%,transparent)] px-3 py-2 text-[14px] font-medium text-inherit',
        )
        .attrs({ type: 'button' })
        .on(
          'click',
          Message.ClickedWholeMessage({ chatId, messageId: line.id ?? '' }),
        )
        .children(t('Read the post')),
    )

/** "Read here" under a link's card, where the network has the page. */
export const readHere = (line: ChatLine, h: Html.H<Message>) =>
  line.linkPreview?.article !== true
    ? null
    : h.button
        .key('read-here')
        .class(
          'mt-1 w-full cursor-pointer rounded-tg-button border-0 bg-[color-mix(in_srgb,var(--tg-primary)_14%,transparent)] px-3 py-1.5 text-[14px] font-medium text-inherit',
        )
        .attrs({ type: 'button' })
        .on('click', Message.ClickedArticle({ url: line.linkPreview.url }))
        .children(t('⚡ Read here'))

/** The reader, over the page. */
export const articleReader = (model: Model, h: Html.H<Message>) => {
  const reading = Option.getOrUndefined(model.extras.reading)
  if (reading === undefined) {
    return null
  }
  const { article, url, message } = reading
  return h.div
    .class('fixed inset-0 z-90 flex justify-center bg-black/45')
    .children(
      h.div
        .class(
          'tg-article animate-menu-in flex h-dvh w-full max-w-[44rem] flex-col bg-tg-panel text-tg-text',
        )
        .attrs({
          role: 'dialog',
          'aria-modal': 'true',
          'aria-label': t('Article'),
          'aria-busy': reading.status === 'Loading' ? 'true' : 'false',
        })
        .children(
          h.div
            .class(
              'flex shrink-0 items-center gap-2 border-b border-tg-border px-4 py-2',
            )
            .children(
              h.span
                .class('min-w-0 flex-1 truncate text-[15px] text-tg-muted')
                .children(message === undefined ? url : titleOf(article)),
              message === undefined
                ? h.button
                    .class(
                      'cursor-pointer border-0 bg-transparent px-2 text-[14px] font-semibold text-tg-primary',
                    )
                    .attrs({ type: 'button' })
                    .on('click', Message.ClickedLink({ url }))
                    .children(t('Open the site'))
                : null,
              h.button
                .class(
                  'flex size-9 cursor-pointer items-center justify-center rounded-tg-round border-0 bg-transparent text-tg-muted hover:bg-tg-hover',
                )
                .attrs({ type: 'button', 'aria-label': t('Close article') })
                .on('click', Message.ClosedArticle())
                .children(closeIcon(h)),
            ),
          h.div
            .class(
              'flex min-h-0 flex-1 flex-col gap-3 overflow-y-auto px-5 py-4 text-[17px] leading-relaxed [overflow-wrap:anywhere]',
            )
            .attrs(article?.rtl === true ? { dir: 'rtl' } : {})
            .children(
              ...(article === undefined
                ? [
                    h.p
                      .class('m-0 text-[15px] text-tg-muted')
                      .attr('role', 'status')
                      .children(
                        reading.status === 'Loading'
                          ? t('Loading…')
                          : t('This page cannot be shown in the app'),
                      ),
                  ]
                : blocksView(model, article.blocks, '', reading.toggled, h)),
            ),
        ),
    )
}
