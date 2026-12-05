import * as Effect from 'effect/Effect'
import * as Layer from 'effect/Layer'
import { BrowserHost } from 'effect/ui/html'

import { PreviewApp } from './preview'

const root = document.getElementById('root')
if (root !== null) {
  BrowserHost.mount(PreviewApp, {}, root).pipe(Layer.launch, Effect.runFork)
}
