import * as Effect from 'effect/Effect'
import * as Layer from 'effect/Layer'
import { BrowserHost } from 'effect/ui/html'

import { App, NOTIFIED_CHAT_EVENT } from './main'
import { listenForNotifiedChats } from './push'
import { sideScrollOnWheel } from './sideScroll'
import { watchRemovedVideos } from './videoTeardown'

document.addEventListener('wheel', sideScrollOnWheel, { passive: false })
watchRemovedVideos(document.body)
// Before the page starts: a clicked notification's chat may be in the
// address the site opened with (push.ts).
listenForNotifiedChats(NOTIFIED_CHAT_EVENT)

const root = document.getElementById('root')
if (root !== null) {
  BrowserHost.mount(App, {}, root).pipe(Layer.launch, Effect.runFork)
}
