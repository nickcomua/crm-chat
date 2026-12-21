/**
 * The composer takes the focus when a message is chosen to answer or edit,
 * and a phone's keyboard opens with it, as in Telegram.
 *
 * A page may focus a field at any time, but the keyboard is the system's:
 * Android's WebView shows it only for a focus it counts as part of a tap,
 * and the page focuses after its update and draw, and after a swipe, which
 * is no tap at all. So in the Android app the page also asks the app, whose
 * `showKeyboard` (MainActivity.kt) opens it.
 */
import * as Predicate from 'effect/Predicate'

/**
 * Whether focusing the field is right here. Not on a wide touch screen (a
 * tablet, a touch laptop without a mouse): its keyboard would cover half
 * the page for someone who may be reading, and the field is a tap away.
 */
export const takesFocus = (screen: {
  readonly coarse: boolean
  readonly wide: boolean
}): boolean => !(screen.coarse && screen.wide)

const screenOf = (view: Window) => ({
  coarse: view.matchMedia('(pointer: coarse)').matches,
  // The width from which the chat shows beside the chat list.
  wide: view.matchMedia('(min-width: 768px)').matches,
})

/** Asks the Android app for the keyboard; nothing elsewhere. */
const askForKeyboard = () => {
  const bridge: unknown = Reflect.get(globalThis, 'CrmAndroid')
  if (!Predicate.isObject(bridge)) {
    return
  }
  const show: unknown = Reflect.get(bridge, 'showKeyboard')
  if (typeof show === 'function') {
    Reflect.apply(show, bridge, [])
  }
}

/**
 * Focuses the composer's field without scrolling anything to it (the
 * thread stays where it is), with the keyboard on a phone. Whether it did.
 */
export const focusComposer = (node: HTMLElement): boolean => {
  const view = node.ownerDocument.defaultView
  if (view === null || !takesFocus(screenOf(view))) {
    return false
  }
  node.focus({ preventScroll: true })
  askForKeyboard()
  return true
}
