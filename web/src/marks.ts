/**
 * The marks each network's texts are formatted with, for formatting what is
 * written (`formatting.ts`) and for editing what was sent (`richText.ts`).
 */
import type { FormatKind } from './formattingSchema'
import type { Markup } from './networks'

/** Before and after a part, by network; none for what it cannot mark. As
 *  `marks` in crates/network/src/markup.rs, with Telegram's underline. */
export const MARKS: Readonly<
  Record<Markup, Partial<Record<FormatKind, readonly [string, string]>>>
> = {
  plain: {},
  telegram: {
    bold: ['**', '**'],
    italic: ['__', '__'],
    underline: ['<u>', '</u>'],
    strike: ['~~', '~~'],
    spoiler: ['||', '||'],
    code: ['`', '`'],
    quote: ['> ', ''],
    link: ['[', ')'],
  },
  whatsapp: {
    bold: ['*', '*'],
    italic: ['_', '_'],
    strike: ['~', '~'],
    code: ['`', '`'],
    quote: ['> ', ''],
  },
  discord: {
    bold: ['**', '**'],
    italic: ['*', '*'],
    underline: ['__', '__'],
    strike: ['~~', '~~'],
    spoiler: ['||', '||'],
    code: ['`', '`'],
    quote: ['> ', ''],
    link: ['[', ')'],
  },
  signal: {
    bold: ['**', '**'],
    italic: ['__', '__'],
    strike: ['~~', '~~'],
    spoiler: ['||', '||'],
    code: ['`', '`'],
  },
}
