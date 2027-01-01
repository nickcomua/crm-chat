import { endBeside, letGo } from './mediaOpening'

/**
 * Stops each video that leaves the page at once, letting go of its file so
 * its player shuts down, instead of leaving that to the garbage collector.
 * A thread scrolled fast past GIFs and video stickers leaves many players
 * behind, and WebKitGTK's web process crashed with them (in its video
 * compositing, `CoordinatedPlatformLayerBufferVideo`), taking the desktop
 * app's page down. A video that was only moved (removed and put back in
 * the same change) is left alone.
 */
export const stopRemovedVideos = (records: ReadonlyArray<MutationRecord>) => {
  for (const record of records) {
    for (const node of record.removedNodes) {
      const videos =
        node instanceof HTMLVideoElement
          ? [node]
          : node instanceof Element
            ? [...node.querySelectorAll('video')]
            : []
      for (const video of videos) {
        if (video.isConnected) {
          continue
        }
        endBeside(video)
        if (!video.hasAttribute('src')) {
          continue
        }
        letGo(video)
      }
    }
  }
}

/** Watches the page for videos leaving it (`stopRemovedVideos`). */
export const watchRemovedVideos = (root: Node): MutationObserver => {
  const observer = new MutationObserver(stopRemovedVideos)
  observer.observe(root, { childList: true, subtree: true })
  return observer
}
