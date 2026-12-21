/**
 * The composer's text field, as Telegram's: an editable element where the
 * emoji typed show as Apple's images while the text is written, as they
 * will in the chat. A plain text field can only draw the device's own.
 *
 * The field's text is its text nodes, with each emoji image as its emoji and
 * each line break as '\n': what the field reports and what is sent.
 */
import * as Effect from 'effect/Effect'
import * as Queue from 'effect/Queue'
import * as Schema from 'effect/Schema'
import * as Stream from 'effect/Stream'
import { Mount } from 'effect/ui'

import { focusComposer } from './composerFocus'
import { pieces } from './emoji'

const EMOJI_CLASS =
  'tg-emoji inline-block size-[1.25em] align-[-0.25em] object-contain'

/** The text a node holds, emoji images as their emoji. */
export const fieldText = (root: Node): string => {
  let out = ''
  const children = Array.from(root.childNodes)
  children.forEach((node, index) => {
    if (node instanceof Text) {
      out += node.data
    } else if (node instanceof HTMLImageElement) {
      out += node.alt
    } else if (node instanceof HTMLBRElement) {
      // A last <br> only holds an empty line open.
      if (index < children.length - 1) {
        out += '\n'
      }
    } else {
      // A block the browser made for a new line.
      if (out !== '' && !out.endsWith('\n')) {
        out += '\n'
      }
      out += fieldText(node)
    }
  })
  return out
}

/** Fills the field with text, its emoji as images. */
const render = (root: HTMLElement, text: string) => {
  const document = root.ownerDocument
  root.replaceChildren(
    ...pieces(text).map(piece => {
      if (piece.kind === 'text') {
        return document.createTextNode(piece.text)
      }
      const image = document.createElement('img')
      image.className = EMOJI_CLASS
      image.src = piece.src
      image.alt = piece.emoji
      image.draggable = false
      return image
    }),
  )
}

/** Where the caret is, as an offset into the field's text. */
const caretOffset = (root: HTMLElement): number | undefined => {
  const selection = root.ownerDocument.getSelection()
  if (selection === null || selection.rangeCount === 0) {
    return undefined
  }
  const caret = selection.getRangeAt(0)
  if (!root.contains(caret.endContainer)) {
    return undefined
  }
  const before = root.ownerDocument.createRange()
  before.selectNodeContents(root)
  before.setEnd(caret.endContainer, caret.endOffset)
  return fieldText(before.cloneContents()).length
}

/** How much of the field's text a node is. */
const lengthOf = (node: Node): number =>
  node instanceof Text
    ? node.data.length
    : node instanceof HTMLImageElement
      ? node.alt.length
      : node instanceof HTMLBRElement
        ? 1
        : fieldText(node).length

/** Puts the caret at an offset into the field's text. */
const placeCaret = (root: HTMLElement, offset: number) => {
  const document = root.ownerDocument
  const range = document.createRange()
  let left = offset
  let placed = false
  for (const node of Array.from(root.childNodes)) {
    const length = lengthOf(node)
    if (node instanceof Text && left <= length) {
      range.setStart(node, left)
      placed = true
      break
    }
    if (left <= length) {
      // Within or right after an image: after it.
      range.setStartAfter(node)
      placed = true
      break
    }
    left -= length
  }
  if (!placed) {
    range.selectNodeContents(root)
    range.collapse(false)
  }
  range.collapse(true)
  const selection = document.getSelection()
  selection?.removeAllRanges()
  selection?.addRange(range)
}

/** Whether the field has emoji typed as characters, not yet images. */
const typedEmoji = (root: HTMLElement): boolean =>
  Array.from(root.childNodes).some(
    node =>
      node instanceof Text &&
      pieces(node.data).some(piece => piece.kind === 'emoji'),
  )

/**
 * After an edit: emoji typed as characters become images, the caret where
 * it was, and an emptied field is empty again (so its placeholder shows).
 * The field's text.
 */
export const tidyField = (node: HTMLElement): string => {
  if (typedEmoji(node)) {
    const caret = caretOffset(node)
    render(node, fieldText(node))
    if (caret !== undefined) {
      placeCaret(node, caret)
    }
  }
  const text = fieldText(node)
  if (text === '' && node.childNodes.length > 0) {
    node.replaceChildren()
  }
  return text
}

/** Where the caret is in a field's text (for tests). */
export const fieldCaret = (node: HTMLElement): number | undefined =>
  caretOffset(node)

/** What the field reports: its text as it is written, or Enter. */
export type FieldEvent =
  | { readonly kind: 'input'; readonly text: string }
  | { readonly kind: 'send'; readonly text: string }

/**
 * Keeps an editable element as the composer's field: reports its text as
 * it is written, turning emoji into Apple's images as they are typed, and
 * shows `text` when the page changes it (a send clears it, Edit fills it,
 * the panel adds an emoji). Enter (without Shift, outside an input
 * method's composition) sends: the field reports it with its text, after
 * the text it reported before, so the last keystroke always goes with it.
 */
export const EmojiField = Mount.makeStream(
  'EmojiField',
  {
    args: {
      text: Schema.String,
      // How many sends took the field's text (left out before the first).
      taken: Schema.optional(Schema.Number),
      // How many times the page asked for the field's focus: choosing a
      // message to answer or edit (left out before the first).
      focus: Schema.optional(Schema.Number),
    },
  },
  (node: HTMLElement, first, changes) =>
    Stream.callback<FieldEvent>(
      Effect.fnUntraced(function* (queue) {
        // Texts reported and not yet back as `text`: those are this
        // field's own, not the page's changes.
        const reported: Array<string> = []
        // How many sends the page has taken the field's text for.
        let taken = first.taken
        // Only a request made while the field is here: one from before (the
        // field was away while a voice message recorded) is not taken up.
        let focus = first.focus
        render(node, first.text)
        const report = () => {
          const text = tidyField(node)
          reported.push(text)
          Queue.offerUnsafe(queue, { kind: 'input', text })
        }
        const onKeydown = (event: KeyboardEvent) => {
          if (
            event.key === 'Enter' &&
            !event.shiftKey &&
            !event.isComposing &&
            // 229: a key an input method took.
            event.keyCode !== 229
          ) {
            event.preventDefault()
            Queue.offerUnsafe(queue, {
              kind: 'send',
              text: fieldText(node),
            })
          }
        }
        // While an input method composes, the text is not final.
        const onInput = (event: Event) => {
          if (!(event instanceof InputEvent && event.isComposing)) {
            report()
          }
        }
        yield* Effect.acquireRelease(
          Effect.sync(() => {
            node.addEventListener('input', onInput)
            node.addEventListener('compositionend', report)
            node.addEventListener('keydown', onKeydown)
          }),
          () =>
            Effect.sync(() => {
              node.removeEventListener('input', onInput)
              node.removeEventListener('compositionend', report)
              node.removeEventListener('keydown', onKeydown)
            }),
        )
        // Shows the page's text, unless it is this field's own coming back.
        const show = (args: typeof first) => {
          const { text } = args
          // A send took the text: what the page has now shows, whatever
          // was reported before it.
          if (args.taken !== taken) {
            taken = args.taken
            reported.length = 0
          }
          const own = reported.indexOf(text)
          if (own >= 0) {
            reported.splice(0, own + 1)
            return
          }
          if (text === fieldText(node)) {
            return
          }
          reported.length = 0
          render(node, text)
          if (node.ownerDocument.activeElement === node) {
            placeCaret(node, text.length)
          }
        }
        yield* Stream.runForEach(changes, args =>
          Effect.sync(() => {
            const asked = args.focus !== focus
            focus = args.focus
            show(args)
            if (asked && focusComposer(node)) {
              placeCaret(node, fieldText(node).length)
            }
          }),
        ).pipe(Effect.forkScoped)
      }),
    ),
)
