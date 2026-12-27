import * as Effect from 'effect/Effect'
import * as Layer from 'effect/Layer'
import { BrowserHost } from 'effect/ui/html'

import { forgetChosenFiles } from './fileInput'
import { App, NOTIFIED_CHAT_EVENT } from './main'
import { letGoOfAll, watchOpenings } from './mediaOpening'
import { watchFocus } from './pageFocus'
import { listenForNotifiedChats } from './push'
import { sideScrollOnWheel } from './sideScroll'
import { watchRemovedVideos } from './videoTeardown'
import { markWebKitGtk, watchLoops } from './webKitGtk'
import { watchNames } from './whoPlace'
import { keptLanguage, loadLanguage } from './words'

/**
 * Starts the page. `around` is what a test build puts around the app
 * (entry.inspect.ts); the site and the apps people get have nothing there.
 */
export const start = (around: Layer.Layer<never> = Layer.empty): void => {
  document.addEventListener('wheel', sideScrollOnWheel, { passive: false })
  watchRemovedVideos(document.body)
  watchOpenings(document)
  watchFocus(document)
  watchNames(document)
  forgetChosenFiles(document)
  markWebKitGtk(document.documentElement)
  watchLoops(document)
  // The desktop app asks for this before it quits.
  Reflect.set(globalThis, 'crmLetGoOfAll', () => letGoOfAll(document))
  // Before the page starts: a clicked notification's chat may be in the
  // address the site opened with (push.ts).
  listenForNotifiedChats(NOTIFIED_CHAT_EVENT)

  const root = document.getElementById('root')
  if (root === null) {
    return
  }
  const mount = () => {
    BrowserHost.mount(App, {}, root).pipe(
      Layer.provide(around),
      Layer.launch,
      Effect.runFork,
    )
  }
  const language = keptLanguage()
  if (language === 'en') {
    mount()
  } else {
    // Without its words the app starts all the same, in English.
    loadLanguage(language).then(mount, mount)
  }
}
