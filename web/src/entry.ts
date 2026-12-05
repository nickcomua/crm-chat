import * as Effect from 'effect/Effect'
import * as Layer from 'effect/Layer'
import { BrowserHost } from 'effect/ui/html'

import { App } from './main'

const root = document.getElementById('root')
if (root !== null) {
  BrowserHost.mount(App, {}, root).pipe(Layer.launch, Effect.runFork)
}
