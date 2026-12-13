import * as Effect from 'effect/Effect'
import * as Layer from 'effect/Layer'
import { BrowserHost } from 'effect/ui/html'

import { App } from './main'
import { sideScrollOnWheel } from './sideScroll'
import { watchRemovedVideos } from './videoTeardown'

document.addEventListener('wheel', sideScrollOnWheel, { passive: false })
watchRemovedVideos(document.body)

const root = document.getElementById('root')
if (root !== null) {
  BrowserHost.mount(App, {}, root).pipe(Layer.launch, Effect.runFork)
}
