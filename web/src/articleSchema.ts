/** A long post as blocks (crates/core `article.rs`), drawn by
 *  `articleView.ts`. */
import * as Schema from 'effect/Schema'

import { Entity, Media } from './chatFace'
import { Location } from './places'

// `chatFace.ts` imports this module while it still makes these.
const media = Schema.suspend((): typeof Media => Media)
const entity = Schema.suspend((): typeof Entity => Entity)

export const RichLine = Schema.Struct({
  text: Schema.String,
  entities: Schema.optional(Schema.Array(entity)),
})
export type RichLine = typeof RichLine.Type

export const TableCell = Schema.Struct({
  text: RichLine,
  header: Schema.optional(Schema.Boolean),
  across: Schema.Number,
  down: Schema.Number,
  align: Schema.Literals(['left', 'center', 'right']),
})

type Line = RichLine
type Pictures = ReadonlyArray<Media>

/** One block of an article. */
export type Block =
  | { readonly _tag: 'Heading'; readonly level: number; readonly text: Line }
  | { readonly _tag: 'Paragraph'; readonly text: Line }
  | {
      readonly _tag: 'Small'
      readonly text: Line
      readonly date?: number | undefined
    }
  | {
      readonly _tag: 'Code'
      readonly text: string
      readonly language?: string | undefined
    }
  | { readonly _tag: 'Divider' }
  | {
      readonly _tag: 'List'
      readonly items: ReadonlyArray<{
        readonly label: string
        readonly ticked?: boolean | undefined
        readonly blocks: ReadonlyArray<Block>
      }>
    }
  | {
      readonly _tag: 'Quote'
      readonly blocks: ReadonlyArray<Block>
      readonly credit?: Line | undefined
      readonly folded?: boolean | undefined
    }
  | {
      readonly _tag: 'Media'
      readonly media: Pictures
      readonly caption?: Line | undefined
      readonly url?: string | undefined
    }
  | {
      readonly _tag: 'Table'
      readonly caption?: Line | undefined
      readonly rows: ReadonlyArray<ReadonlyArray<typeof TableCell.Type>>
      readonly bordered: boolean
      readonly striped: boolean
    }
  | {
      readonly _tag: 'Details'
      readonly title: Line
      readonly blocks: ReadonlyArray<Block>
      readonly open: boolean
    }
  | {
      readonly _tag: 'Embed'
      readonly url: string
      readonly title: string
      readonly blocks: ReadonlyArray<Block>
    }
  | {
      readonly _tag: 'Links'
      readonly title: Line
      readonly items: ReadonlyArray<{
        readonly url: string
        readonly title: string
        readonly text?: string | undefined
      }>
    }
  | {
      readonly _tag: 'Place'
      readonly location: Location
      readonly caption: Line
    }
  | { readonly _tag: 'Anchor'; readonly name: string }
  | { readonly _tag: 'Unknown' }

const blocks = Schema.Array(Schema.suspend((): Schema.Codec<Block> => Block))

export const Block: Schema.Codec<Block> = Schema.Union([
  Schema.TaggedStruct('Heading', { level: Schema.Number, text: RichLine }),
  Schema.TaggedStruct('Paragraph', { text: RichLine }),
  Schema.TaggedStruct('Small', {
    text: RichLine,
    date: Schema.optional(Schema.Number),
  }),
  Schema.TaggedStruct('Code', {
    text: Schema.String,
    language: Schema.optional(Schema.String),
  }),
  Schema.TaggedStruct('Divider', {}),
  Schema.TaggedStruct('List', {
    items: Schema.Array(
      Schema.Struct({
        label: Schema.String,
        ticked: Schema.optional(Schema.Boolean),
        blocks,
      }),
    ),
  }),
  Schema.TaggedStruct('Quote', {
    blocks,
    credit: Schema.optional(RichLine),
    folded: Schema.optional(Schema.Boolean),
  }),
  Schema.TaggedStruct('Media', {
    media: Schema.Array(media),
    caption: Schema.optional(RichLine),
    url: Schema.optional(Schema.String),
  }),
  Schema.TaggedStruct('Table', {
    caption: Schema.optional(RichLine),
    rows: Schema.Array(Schema.Array(TableCell)),
    bordered: Schema.Boolean,
    striped: Schema.Boolean,
  }),
  Schema.TaggedStruct('Details', {
    title: RichLine,
    blocks,
    open: Schema.Boolean,
  }),
  Schema.TaggedStruct('Embed', {
    url: Schema.String,
    title: Schema.String,
    blocks,
  }),
  Schema.TaggedStruct('Links', {
    title: RichLine,
    items: Schema.Array(
      Schema.Struct({
        url: Schema.String,
        title: Schema.String,
        text: Schema.optional(Schema.String),
      }),
    ),
  }),
  Schema.TaggedStruct('Place', { location: Location, caption: RichLine }),
  Schema.TaggedStruct('Anchor', { name: Schema.String }),
  Schema.TaggedStruct('Unknown', {}),
])

export const Article = Schema.Struct({
  // The page it was made from; absent for a message.
  url: Schema.optional(Schema.String),
  blocks: Schema.Array(Block),
  rtl: Schema.optional(Schema.Boolean),
  // There is more of it than came.
  cut: Schema.optional(Schema.Boolean),
})
export type Article = typeof Article.Type

/** Every picture, video and file of an article, in order. */
export const mediaOf = (parts: ReadonlyArray<Block>): ReadonlyArray<Media> =>
  parts.flatMap((part): ReadonlyArray<Media> => {
    switch (part._tag) {
      case 'Media':
        return part.media
      case 'Quote':
      case 'Details':
      case 'Embed':
        return mediaOf(part.blocks)
      case 'List':
        return part.items.flatMap(item => mediaOf(item.blocks))
      default:
        return []
    }
  })
