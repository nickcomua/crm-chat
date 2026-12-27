import * as Effect from 'effect/Effect'
import * as Layer from 'effect/Layer'
import { BrowserHost } from 'effect/ui/html'

import { PreviewApp } from './preview'
import { loadLanguage } from './words'

const root = document.getElementById('root')
if (root !== null) {
  const uk =
    new URLSearchParams(window.location.search).get('language') === 'uk'
  // The words first, as no subscription here fetches them.
  Effect.promise(() => loadLanguage(uk ? 'uk' : 'en')).pipe(
    Effect.andThen(BrowserHost.mount(PreviewApp, {}, root).pipe(Layer.launch)),
    Effect.runFork,
  )
}
