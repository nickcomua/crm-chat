// Ending what a run started. An app left behind keeps its data folder: the
// next start there shows the first one's window and ends
// (desktop/src/bus.rs), and WebKitWebDriver waits for it for ever.
import { readFileSync, readdirSync } from 'node:fs'

/** The processes `root` started, and those they did, as /proc has them. */
const below = root => {
  const children = new Map()
  for (const entry of readdirSync('/proc')) {
    if (!/^\d+$/.test(entry)) continue
    let stat
    try {
      stat = readFileSync(`/proc/${entry}/stat`, 'utf8')
    } catch {
      // Gone already.
      continue
    }
    // pid (comm) state ppid …: comm may hold spaces, so read after it.
    const parent = Number(stat.slice(stat.lastIndexOf(')') + 2).split(' ')[1])
    children.set(parent, [...(children.get(parent) ?? []), Number(entry)])
  }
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
