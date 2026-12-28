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
import { Took, typedSince } from './takenDraft'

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

/** A place in the field's text, or a part of it. */
type Chosen = { readonly start: number; readonly end: number }

/** What is chosen in the field, as offsets into its text. */
export const fieldSelection = (root: HTMLElement): Chosen | undefined => {
  const selection = root.ownerDocument.getSelection()
  if (selection === null || selection.rangeCount === 0) {
    return undefined
  }
  const chosen = selection.getRangeAt(0)
  if (
    !root.contains(chosen.endContainer) ||
    !root.contains(chosen.startContainer)
  ) {
    return undefined
  }
  const until = (node: Node, offset: number) => {
    const before = root.ownerDocument.createRange()
    before.selectNodeContents(root)
    before.setEnd(node, offset)
    return fieldText(before.cloneContents()).length
  }
  const end = until(chosen.endContainer, chosen.endOffset)
  return {
    start: chosen.collapsed
      ? end
      : until(chosen.startContainer, chosen.startOffset),
    end,
  }
}

/** Where the caret is, as an offset into the field's text. */
const caretOffset = (root: HTMLElement): number | undefined =>
  fieldSelection(root)?.end

/** How much of the field's text a node is. */
const lengthOf = (node: Node): number =>
  node instanceof Text
    ? node.data.length
    : node instanceof HTMLImageElement
      ? node.alt.length
      : node instanceof HTMLBRElement
        ? 1
        : fieldText(node).length

/** The place in the field at an offset into its text, as a range there. */
const placeOf = (root: HTMLElement, offset: number): Range => {
  const range = root.ownerDocument.createRange()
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
  return range
}

/** Puts the caret at an offset into the field's text, or chooses up to `end`. */
const placeCaret = (root: HTMLElement, offset: number, end = offset) => {
  const range = placeOf(root, offset)
  if (end !== offset) {
    const until = placeOf(root, end)
    range.setEnd(until.startContainer, until.startOffset)
  }
  const selection = root.ownerDocument.getSelection()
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

/** What the field reports: its text as it is written, or Enter; where its
 *  caret is, when it is not at the text's end or was not; and the keys that
 *  go through suggestions while there are some. */
export type FieldEvent =
  | {
      readonly kind: 'input'
      readonly text: string
      // Its number among this field's texts, which comes back as `heard`.
      readonly nonce?: number
      // How many times the page had taken the field's text by then.
      readonly taken?: number
      // Where the caret is, unless at the text's end.
      readonly caret?: Chosen
    }
  | { readonly kind: 'send'; readonly text: string; readonly taken?: number }
  | { readonly kind: 'caret'; readonly start: number; readonly end: number }
  | {
      readonly kind: 'suggestion'
      readonly key: 'up' | 'down' | 'take' | 'close'
    }

const SUGGESTION_KEYS: Readonly<
  Record<string, 'up' | 'down' | 'take' | 'close'>
> = {
  ArrowUp: 'up',
  ArrowDown: 'down',
  Enter: 'take',
  Tab: 'take',
  Escape: 'close',
}

/** The page's side of the field: its text, and what it knows of the field's. */
type PageText = {
  readonly text: string
  readonly taken?: number | undefined
  readonly heard?: number | undefined
  readonly took?: Took | undefined
}

/**
 * Keeps the field's text and the page's one. The page draws after it was
 * told, and late when it is busy: until it has heard the last text the field
 * reported, its own is an older one, and showing that would take away what
 * was typed since.
 */
export const sharedText = (node: HTMLElement, first: PageText) => {
  // How many texts were reported; a field put back goes on from the last's.
  let sent = first.heard ?? 0
  // How many sends the page has taken the field's text for.
  let taken = first.taken ?? 0
  // The text both had last.
  let known = first.text
  render(node, first.text)
  return {
    /** What tells the page of the field's text. */
    input: (text: string) => {
      known = text
      sent += 1
      return { kind: 'input' as const, text, nonce: sent, taken }
    },
    /** What tells the page of Enter. */
    send: (text: string) => ({ kind: 'send' as const, text, taken }),
    /** Shows the page's text, if the page changed it. */
    show: (page: PageText): void => {
      // A send took the text: what the page has now shows, whatever was
      // reported before it.
      const took = (page.taken ?? 0) !== taken
      const behind = (page.heard ?? 0) < sent
      if (!took && (behind || page.text === known)) {
        return
      }
      taken = page.taken ?? 0
      const now = fieldText(node)
      // What was typed since, which the page is yet to hear, stays.
      const since = behind ? typedSince(page.took, now) : undefined
      known =
        since === undefined ? page.text : `${page.took?.left ?? ''}${since}`
      if (known === now) {
        return
      }
      render(node, known)
      if (node.ownerDocument.activeElement === node) {
        placeCaret(node, known.length)
      }
    },
  }
}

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
      // What the last of them took.
      took: Schema.optional(Took),
      // The number of the last text the page heard from the field (left out
      // before the first).
      heard: Schema.optional(Schema.Number),
      // How many times the page asked for the field's focus: choosing a
      // message to answer or edit (left out before the first).
      focus: Schema.optional(Schema.Number),
      // Suggestions show over the field: the arrows, Enter, Tab and Escape
      // are theirs.
      suggesting: Schema.optional(Schema.Boolean),
      // What the page wants chosen in the text it changed, by number (left
      // out before the first).
      choose: Schema.optional(
        Schema.Struct({
          nonce: Schema.Number,
          start: Schema.Number,
          end: Schema.Number,
        }),
      ),
    },
  },
  (node: HTMLElement, first, changes) =>
    Stream.callback<FieldEvent>(
      Effect.fnUntraced(function* (queue) {
        const shared = sharedText(node, first)
        // Only a request made while the field is here: one from before (the
        // field was away while a voice message recorded) is not taken up.
        let focus = first.focus
        let suggesting = first.suggesting === true
        let chosen = first.choose?.nonce
        // The caret last reported; without a report it is at the end.
        let caret: Chosen | undefined
        const report = () => {
          const text = tidyField(node)
          const event = shared.input(text)
          caret = awayFromEnd(text)
          Queue.offerUnsafe(queue, {
            ...event,
            ...(caret === undefined ? {} : { caret }),
          })
        }
        const awayFromEnd = (text: string): Chosen | undefined => {
          const now = fieldSelection(node)
          return now === undefined ||
            (now.start === text.length && now.end === text.length)
            ? undefined
            : now
        }
        const reportCaret = () => {
          const text = fieldText(node)
          const now = awayFromEnd(text)
          if (now?.start !== caret?.start || now?.end !== caret?.end) {
            caret = now
            const { start, end } = now ?? {
              start: text.length,
              end: text.length,
            }
            Queue.offerUnsafe(queue, { kind: 'caret', start, end })
          }
        }
        // Also once something elsewhere is chosen: nothing is here then.
        const onSelection = () => reportCaret()
        const onKeydown = (event: KeyboardEvent) => {
          const key = suggesting ? SUGGESTION_KEYS[event.key] : undefined
          if (
            key !== undefined &&
            !event.isComposing &&
            event.keyCode !== 229 &&
            !event.shiftKey &&
            !event.ctrlKey &&
            !event.altKey &&
            !event.metaKey
          ) {
            event.preventDefault()
            event.stopPropagation()
            Queue.offerUnsafe(queue, { kind: 'suggestion', key })
            return
          }
          if (
            event.key === 'Enter' &&
            !event.shiftKey &&
            !event.isComposing &&
            // 229: a key an input method took.
            event.keyCode !== 229
          ) {
            event.preventDefault()
            Queue.offerUnsafe(queue, shared.send(fieldText(node)))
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
            node.ownerDocument.addEventListener('selectionchange', onSelection)
          }),
          () =>
            Effect.sync(() => {
              node.removeEventListener('input', onInput)
              node.removeEventListener('compositionend', report)
              node.removeEventListener('keydown', onKeydown)
              node.ownerDocument.removeEventListener(
                'selectionchange',
                onSelection,
              )
            }),
        )
        yield* Stream.runForEach(changes, args =>
          Effect.sync(() => {
            const asked = args.focus !== focus
            focus = args.focus
            suggesting = args.suggesting === true
            shared.show(args)
            if (args.choose !== undefined && args.choose.nonce !== chosen) {
              chosen = args.choose.nonce
              focusComposer(node)
              placeCaret(node, args.choose.start, args.choose.end)
              reportCaret()
            }
            if (asked && focusComposer(node)) {
              placeCaret(node, fieldText(node).length)
            }
          }),
        ).pipe(Effect.forkScoped)
      }),
    ),
)
