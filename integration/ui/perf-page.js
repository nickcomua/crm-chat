// Runs in the page before its own scripts (CRM_CHAT_MOCK_SCRIPT,
// desktop/src/mock.rs), for perf.mjs: counts what the page asks of the
// shell and what it keeps, and times its frames and its event loop.
// WebKit reports no long tasks, so a timer that comes late says so.
;(() => {
  if (globalThis.crmPerf !== undefined) return
  const now = () => performance.now()
  const perf = {
    // Calls over the bridge by command, and the answers' bytes.
    calls: {},
    bytes: {},
    // Object URLs made and let go, and their bytes.
    urls: 0,
    revoked: 0,
    urlBytes: 0,
    gaps: [],
    marks: {},
  }
  globalThis.crmPerf = perf

  const ask = globalThis.fetch
  globalThis.fetch = function (input, init) {
    const url = typeof input === 'string' ? input : (input?.url ?? String(input))
    const command = /^(?:ipc:\/\/localhost|https?:\/\/ipc\.localhost)\/(.+)$/.exec(url)?.[1]
    const answer = ask.call(this, input, init)
    if (command === undefined) return answer
    const name = decodeURIComponent(command)
    perf.calls[name] = (perf.calls[name] ?? 0) + 1
    return answer.then(reply => {
      // The shell says no length: the text is counted as it is read.
      const text = reply.text.bind(reply)
      const read = async () => {
        const body = await text()
        perf.bytes[name] = (perf.bytes[name] ?? 0) + body.length
        return body
      }
      reply.text = read
      reply.json = async () => JSON.parse(await read())
      return reply
    })
  }

  const make = URL.createObjectURL
  URL.createObjectURL = function (object) {
    perf.urls += 1
    perf.urlBytes += object?.size ?? 0
    return make.call(URL, object)
  }
  const drop = URL.revokeObjectURL
  URL.revokeObjectURL = function (url) {
    perf.revoked += 1
    return drop.call(URL, url)
  }

  // The event loop: how late a timer comes, while watched.
  let watching = false
  perf.watch = () => {
    perf.gaps = []
    if (watching) return
    watching = true
    let last = now()
    const beat = () => {
      const at = now()
      if (at - last > 50) perf.gaps.push([Math.round(last), Math.round(at - last)])
      last = at
      if (watching) setTimeout(beat, 8)
    }
    setTimeout(beat, 8)
  }
  perf.unwatch = () => {
    watching = false
    return perf.gaps
  }
  perf.watch()

  /** The element that scrolls what holds `selector`. */
  perf.scroller = selector => {
    let area = document.querySelector(selector)
    while (area !== null && !(area.scrollHeight > area.clientHeight + 1 && /auto|scroll/.test(getComputedStyle(area).overflowY))) area = area.parentElement
    if (area === null) throw new Error(`nothing scrolls around ${selector}`)
    return area
  }
  /** The next moment the page has drawn what it knows now. */
  perf.frame = () => new Promise(done => requestAnimationFrame(() => setTimeout(done, 0)))
  /** Frames' lengths in ms while `step(n)` runs before each, `count` times. */
  perf.frames = async (count, step) => {
    const lengths = []
    let last
    for (let n = 0; n < count; n += 1) {
      const at = await new Promise(requestAnimationFrame)
      if (last !== undefined) lengths.push(at - last)
      last = at
      step(n)
    }
    return lengths
  }

  // The first moment the chat list shows, and that its photos do. A chat
  // whose photo is still to come shows a blurred preview (a data: URL); one
  // without a photo shows its letter, and is not waited for.
  const look = () => {
    const rows = document.querySelectorAll('.chat-row')
    if (rows.length > 0) perf.marks.rows ??= now()
    const seen = [...rows].filter(row => row.getBoundingClientRect().top < innerHeight)
    const photos = seen.map(row => row.querySelector('.tg-avatar img')).filter(image => image !== null)
    if (photos.length > 0 && photos.every(image => image.src.startsWith('blob:'))) {
      perf.marks.avatars ??= now()
      return
    }
    setTimeout(look, 16)
  }
  setTimeout(look, 0)
})()
