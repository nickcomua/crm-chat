// Ending what a run started. An app left behind keeps its data folder: the
// next start there shows the first one's window and ends
// (desktop/src/bus.rs), and WebKitWebDriver waits for it for ever.
import { processTree } from '../driver.mjs'

/** The processes `root` started, and those they did. */
const below = root => {
  const children = processTree()
  const found = []
  for (let at = [root]; at.length > 0; ) {
    at = at.flatMap(pid => children.get(pid) ?? [])
    found.push(...at)
  }
  return found
}

/** Kills all that this process started and that still runs. */
export const killBelow = () => {
  for (const pid of below(process.pid)) {
    try {
      process.kill(pid, 'SIGKILL')
    } catch {
      // Gone already.
    }
  }
}
