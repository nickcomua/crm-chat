/** What a hand does to a message's reactions (`reactions.ts`). */
export type ReactionEvent =
  | { readonly kind: 'tap'; readonly messageId: string }
  | { readonly kind: 'who'; readonly messageId: string; readonly emoji: string }

/** What a double tap means something else on. */
const NOT_TAPPED =
  'button, a, input, textarea, select, video, audio, [role="slider"], [contenteditable]'

const messageOf = (target: Element) =>
  target.closest<HTMLElement>('[data-message-id]')?.dataset['messageId']

/** Whether a double click at this point chose the word under it. */
const choseWord = (x: number, y: number): boolean => {
  const chosen = window.getSelection()
  return (
    chosen !== null &&
    chosen.rangeCount > 0 &&
    chosen.toString().trim() !== '' &&
    [...chosen.getRangeAt(0).getClientRects()].some(
      box =>
        x >= box.left && x <= box.right && y >= box.top && y <= box.bottom,
    )
  )
}

/**
 * On the open chat: a double click or tap on a message, and a right click or
 * long press on one of its reactions (`data-reaction`), before the message's
 * own menu takes it. A double click that chose a word of the text is not a
 * reaction. Answers what stops listening.
 */
export const listenForReactions = (
  node: HTMLElement,
  report: (event: ReactionEvent) => void,
): (() => void) => {
  const onDouble = (event: MouseEvent) => {
    const { target } = event
    if (
      !(target instanceof Element) ||
      target.closest(NOT_TAPPED) !== null ||
      choseWord(event.clientX, event.clientY)
    ) {
      return
    }
    const messageId = messageOf(target)
    if (messageId !== undefined && messageId !== '') {
      // Beside the text, the browser chooses the nearest word.
      window.getSelection()?.removeAllRanges()
      report({ kind: 'tap', messageId })
    }
  }
  const onMenu = (event: MouseEvent) => {
    const { target } = event
    const chip =
      target instanceof Element
        ? target.closest<HTMLElement>('[data-reaction]')
        : null
    const messageId = chip === null ? undefined : messageOf(chip)
    if (chip === null || messageId === undefined) {
      return
    }
    event.preventDefault()
    event.stopPropagation()
    report({ kind: 'who', messageId, emoji: chip.dataset['reaction'] ?? '' })
  }
  node.addEventListener('dblclick', onDouble)
  node.addEventListener('contextmenu', onMenu, true)
  return () => {
    node.removeEventListener('dblclick', onDouble)
    node.removeEventListener('contextmenu', onMenu, true)
  }
}
