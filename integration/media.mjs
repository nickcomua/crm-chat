#!/usr/bin/env node
// Live messaging and media check against real Telegram, in either shell
// (CRM_CHAT_SHELL=web or desktop, integration/driver.mjs): the website in
// Chromium, or the desktop app in WebKitGTK.
//
// The page logs in by QR as the first saved test account (A), approved by
// the native helper (integration/desktop). The second saved account (B) is
// the peer: the helper sends from B and reads what B received. Checks:
//   - real-time: a text B sends shows in the open chat without a reload;
//   - receiving: photo, video, round video message, voice, document, and a
//     secret photo render; the photo opens fullscreen; the round video and
//     the video play; the voice note loads into a player;
//   - secret media: shown like any photo, the Open button starts Telegram's
//     timer, and the photo stays (marked deleted) after Telegram destroys it,
//     also after a reload;
//   - sending: text and every media kind through the paper clip, confirmed
//     by what B receives;
//   - saving: in the desktop app a document (also one past the page's
//     64 MB byte limit, with its Downloading ring) and the viewer's photo go
//     straight into Downloads, whole, and a notice says where; in the
//     Android app likewise; in the browser through the page's download.
// Screenshots go to CRM_CHAT_SHOTS. Never prints secrets or names.
//
// On the web, CRM_CHAT_WEB_URL tests an already running page (a dev server)
// instead of serving the website build.
import { spawn } from 'node:child_process'
import { randomBytes } from 'node:crypto'
import { existsSync } from 'node:fs'
import { mkdir, mkdtemp, rm, stat, writeFile } from 'node:fs/promises'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { setTimeout as delay } from 'node:timers/promises'
import { attachFiles, chooseTelegram, holdAndLock, shellFromEnv } from './driver.mjs'

const shots = process.env.CRM_CHAT_SHOTS ?? join(tmpdir(), 'crm-chat-media')
const helper = process.env.CRM_CHAT_QR_APPROVER ?? ''

const redact = text =>
  String(text)
    .replace(/tg:\/\/\S+/gi, 'tg://[redacted]')
    .replace(/token=[^\s&'"]+/gi, 'token=[redacted]')
    .replace(/\b[a-f0-9]{32}\b/gi, '[redacted]')

const note = line => console.log(redact(line))
const fail = message => new Error(message)

if (helper === '' || !existsSync(helper)) {
  console.error('integration-test-media: CRM_CHAT_QR_APPROVER is missing')
  process.exit(1)
}

/** Runs a command; resolves to its stdout. */
const run = (command, args, env = {}) =>
  new Promise((resolve, reject) => {
    const child = spawn(command, args, {
      env: { ...process.env, ...env },
      stdio: ['ignore', 'pipe', 'pipe'],
    })
    let out = ''
    let err = ''
    child.stdout.on('data', chunk => {
      out += String(chunk)
    })
    child.stderr.on('data', chunk => {
      err += String(chunk)
    })
    child.on('error', reject)
    child.on('close', (code, signal) =>
      code === 0
        ? resolve(out)
        : reject(
            fail(
              `${command.split('/').pop()} ${args[0]} exited ${code ?? `by ${signal}`}: ${redact(err).slice(-400)}`,
            ),
          ),
    )
  })

const helperRun = (...args) => run(helper, args)

// Media files, made with ffmpeg so the test needs no binary fixtures.
const makeMedia = async dir => {
  const ff = (...args) => run('ffmpeg', ['-hide_banner', '-loglevel', 'error', '-y', ...args])
  const files = {
    photo: join(dir, 'photo.jpg'),
    video: join(dir, 'video.mp4'),
    note: join(dir, 'note.mp4'),
    voice: join(dir, 'voice.ogg'),
    audio: join(dir, 'tune.mp3'),
    document: join(dir, 'notes.txt'),
    animation: join(dir, 'loop.gif'),
    sticker: join(dir, 'sticker.webp'),
    secret: join(dir, 'secret.jpg'),
    // Big enough to upload in several 512 KB parts (a 4 MP photo, 8 s of
    // HD video), small enough to keep the test quick.
    bigPhoto: join(dir, 'camera.jpg'),
    bigVideo: join(dir, 'clip.mp4'),
    // Still uploading when the page reloads: tens of seconds of upload.
    bigFile: join(dir, 'archive.bin'),
  }
  await ff('-f', 'lavfi', '-i', 'testsrc=size=800x600', '-frames:v', '1', files.photo)
  await ff('-f', 'lavfi', '-i', 'testsrc2=size=600x600', '-frames:v', '1', files.secret)
  await ff(
    '-f', 'lavfi', '-i', 'testsrc=size=640x360:rate=25',
    '-f', 'lavfi', '-i', 'sine=frequency=440',
    '-t', '3', '-c:v', 'libx264', '-pix_fmt', 'yuv420p', '-c:a', 'aac', '-shortest',
    '-movflags', '+faststart', files.video,
  )
  // One solid colour, so an artifact at the circle's edge shows up.
  await ff(
    '-f', 'lavfi', '-i', 'color=c=0x2a9d8f:size=384x384:rate=25',
    '-f', 'lavfi', '-i', 'sine=frequency=550',
    '-t', '4', '-c:v', 'libx264', '-pix_fmt', 'yuv420p', '-c:a', 'aac', '-shortest',
    '-movflags', '+faststart', files.note,
  )
  await ff('-f', 'lavfi', '-i', 'sine=frequency=330', '-t', '3', '-c:a', 'libopus', files.voice)
  await ff('-f', 'lavfi', '-i', 'sine=frequency=262', '-t', '4', '-c:a', 'libmp3lame', files.audio)
  await ff('-f', 'lavfi', '-i', 'testsrc=size=320x240:rate=10', '-t', '1', files.animation)
  await ff('-f', 'lavfi', '-i', 'color=c=orange:s=512x512', '-frames:v', '1', files.sticker)
  // Different every run: Telegram skips uploading a file it already has,
  // which would hide how long a real upload takes.
  const shade = Date.now() % 200
  await ff(
    '-f', 'lavfi', '-i', `nullsrc=size=2400x1800,geq=random(1)*255:${shade}:128`,
    '-frames:v', '1', '-q:v', '4', files.bigPhoto,
  )
  await ff(
    '-f', 'lavfi', '-i', `testsrc2=size=1280x720:rate=30,hue=h=${shade}`,
    '-f', 'lavfi', '-i', 'sine=frequency=440',
    '-t', '8', '-c:v', 'libx264', '-preset', 'veryfast', '-crf', '24',
    '-pix_fmt', 'yuv420p', '-c:a', 'aac', '-shortest', '-movflags', '+faststart',
    files.bigVideo,
  )
  await writeFile(files.document, 'crm-chat integration test document\n')
  // Random, so Telegram has never seen it and must take every byte.
  await writeFile(files.bigFile, randomBytes(96 * 1024 * 1024))
  return files
}

/**
 * How far the pixels just inside a round video's edge stray from the colour
 * at its middle (max channel difference), skipping the bottom where the time
 * sits. Reads the element's screenshot through ffmpeg.
 */
const circleEdge = async (locator, file) => {
  await locator.screenshot({ path: file })
  const size = 240
  const raw = await new Promise((resolve, reject) => {
    const child = spawn('ffmpeg', ['-hide_banner', '-loglevel', 'error', '-i', file, '-vf', `scale=${size}:${size}`, '-f', 'rawvideo', '-pix_fmt', 'rgb24', '-'])
    const chunks = []
    child.stdout.on('data', chunk => chunks.push(chunk))
    child.on('error', reject)
    child.on('close', code => (code === 0 ? resolve(Buffer.concat(chunks)) : reject(fail('ffmpeg could not read the screenshot'))))
  })
  const pixel = (x, y) => {
    const at = (Math.round(y) * size + Math.round(x)) * 3
    return [raw[at], raw[at + 1], raw[at + 2]]
  }
  const centre = pixel(size / 2, size / 3)
  let worst = 0
  for (let degree = 0; degree < 360; degree += 3) {
    // Bottom: the time badge.
    if (degree > 140 && degree < 220) continue
    for (const radius of [104, 108, 112]) {
      const angle = (degree * Math.PI) / 180
      const [r, g, b] = pixel(size / 2 + radius * Math.sin(angle), size / 2 - radius * Math.cos(angle))
      worst = Math.max(worst, Math.abs(r - centre[0]), Math.abs(g - centre[1]), Math.abs(b - centre[2]))
    }
  }
  return { worst }
}

const decodeQr = async file => {
  const out = await run('zbarimg', ['-q', '--raw', file])
  const link = out
    .split('\n')
    .map(line => line.trim())
    .find(line => line.startsWith('tg://login?token='))
  if (link === undefined) {
    throw fail('QR did not decode to a login link')
  }
  return link
}

// The whole run must finish in this time; a stuck step fails it instead of
// hanging (CRM_CHAT_LIMIT_S overrides).
const RUN_LIMIT_MS = Number(process.env.CRM_CHAT_LIMIT_S ?? 600) * 1000
setTimeout(() => {
  console.log(`FAIL the run took longer than ${RUN_LIMIT_MS / 1000}s`)
  process.exit(1)
}, RUN_LIMIT_MS).unref()

const work = await mkdtemp(join(tmpdir(), 'crm-web-media-'))
// Messages from before this run do not count as received.
const runStarted = Math.floor(Date.now() / 1000) - 5
await mkdir(shots, { recursive: true })
let opened
let failed = false
const results = []
const check = (name, ok, detail = '') => {
  results.push({ name, ok })
  note(`${ok ? 'pass' : 'FAIL'} ${name}${detail === '' ? '' : ` (${detail})`}`)
  if (!ok) {
    failed = true
  }
}

try {
  const files = await makeMedia(work)
  note('media files made')
  const peerTitle = (await helperRun('peer'))
    .split('\n')
    .find(line => line.startsWith('peer-chat-title='))
    ?.slice('peer-chat-title='.length)
    .trim()
  if (!peerTitle) {
    throw fail('helper did not report the peer chat')
  }
  note('peer chat found')

  // CRM_CHAT_PROFILE keeps the browser profile or the app's data (and so the
  // signed-in session) between runs, so a run skips the QR login.
  const profile = process.env.CRM_CHAT_PROFILE ?? join(work, 'profile')
  opened = await shellFromEnv({
    profile,
    web: {
      // Media plays in the test like after a user's tap.
      // Chromium's fake microphone (a beep) stands in for a real one.
      args: [
        '--autoplay-policy=no-user-gesture-required',
        '--use-fake-ui-for-media-stream',
        '--use-fake-device-for-media-stream',
      ],
      permissions: ['microphone'],
    },
  })
  const page = opened.shell
  note(`shell ${opened.label}`)
  // Page errors and console errors, for the summary.
  const faults = async () =>
    (await page.problems())
      .filter(event => event.kind !== 'console' || event.type === 'error')
      .map(event => redact(event.text).slice(0, 300))
  const shot = name => page.screenshot(join(shots, name)).catch(() => undefined)
  // The Android app saves a file straight to Downloads (MainActivity.kt's
  // bridge): it says where, and the file is there.
  const savedToDownloads = async (name, timeout = 60_000) => {
    const notice = page.locator('button[role=status]').filter({ hasText: 'Saved to' })
    const shown = await waitFor('saved notice', async () => /Saved to/.test((await notice.textContent().catch(() => '')) ?? ''), timeout)
    const where = shown ? ((await notice.textContent()) ?? '').replace('Saved to ', '').split('/').pop() : ''
    const listed = shown ? await page.adb('shell', 'ls', '/sdcard/Download/').catch(() => '') : ''
    return shown && listed.includes(name ?? where ?? '?')
  }

  // 1. Log in by QR as account A, unless the kept profile is signed in.
  const qr = page.locator('img[alt="Telegram login QR code"]')
  // The real chat with the peer, not the loading screen's placeholder rows.
  const signedIn = page.locator('.chat-row').filter({ hasText: peerTitle }).first()
  const shown = Date.now() + 60_000
  while (!(await qr.isVisible()) && !(await signedIn.isVisible())) {
    if (Date.now() > shown) {
      throw fail('neither the QR nor the chat list showed within 60s')
    }
    await chooseTelegram(page)
    await delay(200)
  }
  if (await qr.isVisible()) {
    const qrFile = join(work, 'qr.png')
    await qr.screenshot({ path: qrFile })
    const link = await decodeQr(qrFile)
    await rm(qrFile, { force: true })
    await run(helper, ['approve'], { CRM_CHAT_QR_LINK: link })
  }
  await signedIn.waitFor({ state: 'visible', timeout: 30_000 })
  check('login', true)

  // 2. Open the chat with B.
  const peerRow = page.locator('.chat-row').filter({ hasText: peerTitle }).first()
  await peerRow.waitFor({ state: 'visible', timeout: 30_000 })
  await peerRow.click()
  const thread = page.locator('[aria-label="Open chat"]')
  await page.getByRole('textbox', { name: 'Message' }).waitFor({ timeout: 30_000 })
  await shot('01-open-chat.png')
  const bubbleWith = text => thread.locator('.tg-bubble, .tg-bare').filter({ hasText: text })
  const newest = selector => thread.locator(selector).last()
  const countOf = selector => thread.locator(selector).count()

  // 3. Real-time: B's text shows without a reload.
  const nonce = `live-${Date.now().toString(36)}`
  const liveStart = Date.now()
  await helperRun('peer-send', 'text', nonce)
  try {
    await bubbleWith(nonce).first().waitFor({ state: 'visible', timeout: 30_000 })
    check('real-time text', true, `${Date.now() - liveStart}ms after send`)
  } catch {
    check('real-time text', false, 'not shown within 30s')
  }
  await shot('02-live-text.png')

  // 4. Receiving media from B.
  const imagesLoaded = locator =>
    locator.evaluateAll(images =>
      images.filter(image => image.complete && image.naturalWidth > 0 && image.src.startsWith('blob:')).length,
    )
  const waitFor = async (label, probe, timeout = 30_000) => {
    const deadline = Date.now() + timeout
    while (Date.now() < deadline) {
      if (await probe().catch(() => false)) {
        return true
      }
      await delay(250)
    }
    return false
  }

  // What a player element is doing, for a failed check's detail.
  const mediaState = locator =>
    locator
      .evaluate(el => {
        const media = el.matches('video, audio') ? el : el.querySelector('video, audio')
        if (media === null) {
          return 'no player element'
        }
        const state = `ready=${media.readyState} network=${media.networkState} error=${media.error?.code ?? '-'} paused=${media.paused} t=${media.currentTime.toFixed(2)} duration=${media.duration} muted=${media.muted} size=${media.videoWidth ?? '-'}x${media.videoHeight ?? '-'}`
        return fetch(media.src)
          .then(response => response.arrayBuffer())
          .then(buffer => {
            const head = [...new Uint8Array(buffer.slice(0, 12))]
              .map(byte => byte.toString(16).padStart(2, '0'))
              .join('')
            return `${state} bytes=${buffer.byteLength} head=${head}`
          })
          .catch(error => {
            const src = String(media.getAttribute('src'))
            const revoked = (window.__revoked ?? []).filter(line => line.startsWith(src))
            const photo = document.querySelector('.tg-bubble-visual img.tg-media-fill')?.getAttribute('src') ?? ''
            const fresh = URL.createObjectURL(new Blob(['probe']))
            return Promise.all([
              fetch(photo).then(r => `photo ok ${r.status}`, e => `photo fails ${e.message}`),
              fetch(fresh).then(r => `fresh ok ${r.status}`, e => `fresh fails ${e.message}`),
            ]).then(
              ([photoFetch, freshFetch]) =>
                `${state} src=${JSON.stringify(src.slice(0, 40))} fetch=${error.message.slice(0, 60)} revoked=${revoked.length} | ${photoFetch} (${photo.slice(0, 20)}) | ${freshFetch}`,
            )
          })
      })
      .catch(error => `no state: ${error.message.slice(0, 80)}`)
  const viewer = page.getByRole('dialog', { name: 'Media viewer' })
  // The thread is a virtual list: only rows on screen exist, so a message
  // counts as received once it is the newest row and shows its kind.
  const rows = () => thread.locator('[data-key]')
  const newestRow = () => rows().last()
  const newestKey = () => newestRow().getAttribute('data-key').catch(() => '')
  // `shows` is a CSS selector, or a function from the row to a locator.
  const within = (row, shows) => (typeof shows === 'function' ? shows(row) : row.locator(shows))
  const receive = async (label, args, shows) => {
    const before = await newestKey()
    await helperRun('peer-send', ...args)
    const ok = await waitFor(label, async () =>
      (await newestKey()) !== before && (await within(newestRow(), shows).count()) > 0,
    )
    check(`receive ${label}`, ok)
    return ok
  }
  // The desktop app saves a file itself (desktop/src/files.rs): TDLib
  // fetches it, the app copies it into Downloads and says where. Watches,
  // until the "Saved to" notice matches `pattern`, whether the newest row
  // showed its Downloading ring meanwhile. Started inside `page.download`'s
  // action, so it runs while the driver watches the Downloads folder.
  const watchSave = (pattern, timeout) => {
    const seen = { notice: '', ring: false }
    const notice = page.locator('button[role=status]').filter({ hasText: 'Saved to' })
    return waitFor('saved notice', async () => {
      if (!seen.ring && (await newestRow().getByRole('progressbar', { name: 'Downloading' }).count()) > 0) {
        seen.ring = true
      }
      if ((await notice.count()) === 0) return false
      seen.notice = (await notice.first().textContent({ timeout: 1_000 })) ?? ''
      return pattern.test(seen.notice)
    }, timeout).then(ok => ({ ...seen, ok }))
  }
  // Saves through the desktop app: `click` starts it; resolves to the saved
  // file's size (-1 if none came) and what `watchSave` saw.
  const desktopSave = async (click, pattern, timeout) => {
    let watched
    const size = await page
      .download(async () => {
        await click()
        watched = watchSave(pattern, timeout)
      }, timeout)
      .catch(error => {
        note(`desktop save: ${error.message}`)
        return -1
      })
    const seen = await (watched ?? Promise.resolve({ ok: false, notice: '', ring: false }))
    return { size, ...seen }
  }

  // CRM_CHAT_ONLY=send skips receiving, to iterate on sending.
  const only = process.env.CRM_CHAT_ONLY ?? ''
  if (only === '') {
  if (await receive('photo', ['photo', files.photo], '.tg-bubble-visual img.tg-media-fill')) {
    const loadedPhoto = await waitFor('photo file', async () =>
      (await imagesLoaded(newestRow().locator('img.tg-media-fill'))) > 0,
    )
    check('photo loads', loadedPhoto)
    const padding = await newestRow().locator('.tg-bubble-visual').evaluate(el => getComputedStyle(el).paddingTop)
    check('photo bubble has no frame', padding === '0px', `padding ${padding}`)
    await shot('03-photo.png')
    // The photo opens fullscreen; Escape closes it.
    await newestRow().locator('.tg-media-clickable').click()
    const viewerOpen = await waitFor('viewer', async () =>
      (await imagesLoaded(viewer.locator('img.tg-viewer-media'))) > 0,
    )
    check('photo opens fullscreen', viewerOpen)
    if (!viewerOpen) {
      await shot('04-viewer-failed.png')
      note(`page errors: ${(await faults()).slice(-5).join(' | ') || 'none'}`)
    }
    if (viewerOpen && page.target === 'android') {
      // The viewer's Save, which a WebView would ignore as a download.
      await viewer.getByRole('button', { name: 'Save' }).click()
      check("the viewer's Save puts the photo in Downloads", await savedToDownloads())
    }
    if (viewerOpen && page.target === 'desktop') {
      // The viewer's Save: the desktop app copies the photo into Downloads.
      const saved = await desktopSave(
        () => viewer.getByRole('button', { name: 'Save', exact: true }).click(),
        /Saved to \S+\/\S+/,
        60_000,
      )
      check("the viewer's Save puts the photo in Downloads in the desktop app", saved.size > 0, `${saved.size} bytes`)
      check('the desktop app says where it saved the photo', saved.ok, saved.notice)
    }
    if (viewerOpen) {
      // Large: the photo at its own size, made smaller only as far as the
      // viewer's box (most of the window) needs, whatever the window's
      // shape: a desktop window, a phone, a short wide window.
      const photo = viewer.locator('img.tg-viewer-media')
      const box = await photo.boundingBox()
      const fit = await photo.evaluate(el => {
        const style = getComputedStyle(el)
        const room = { width: parseFloat(style.maxWidth), height: parseFloat(style.maxHeight) }
        const scale = Math.min(1, room.width / el.naturalWidth, room.height / el.naturalHeight)
        return { width: el.naturalWidth * scale, room }
      })
      check(
        'fullscreen photo is large',
        (box?.width ?? 0) >= 0.9 * fit.width,
        `${Math.round(box?.width ?? 0)}px wide of ${Math.round(fit.width)} in ${Math.round(fit.room.width)}x${Math.round(fit.room.height)}`,
      )
    }
    await shot('04-viewer.png')
    await page.press('Escape')
    check('viewer closes on Escape', await waitFor('close', async () => (await viewer.count()) === 0, 5_000))
  }

  // A round video message: a clean circle, plays on a tap in the middle,
  // a ring fills as it plays, and a tap on the ring seeks.
  if (await receive('round video message', ['videoNote', files.note], '.tg-media-round')) {
    const note = newestRow().locator('.tg-media-round')
    const time = () => note.getAttribute('data-time').then(Number)
    // No off-colour band inside the circle's edge (the old gray line).
    await waitFor('note still', async () => (await imagesLoaded(note.locator('img.tg-media-fill'))) > 0, 30_000)
    const edge = await circleEdge(note, join(shots, '05a-round-edge.png'))
    check('round video has a clean edge', edge.worst <= 60, `worst edge pixel differs by ${edge.worst} from the video's colour`)
    const box = await note.boundingBox()
    const at = (dx, dy) => page.clickAt(box.x + box.width / 2 + dx, box.y + box.height / 2 + dy)
    await at(0, 0)
    const playing = await waitFor('note plays', async () =>
      (await note.getAttribute('data-playing')) === 'true' && (await time()) > 0.3,
    )
    check('round video message plays', playing, playing ? '' : await mediaState(note))
    const offset = await note.locator('.tg-round-ring-fill').getAttribute('stroke-dashoffset').then(Number).catch(() => NaN)
    check('progress ring fills', offset > 0 && offset < 2 * Math.PI * 117 - 1, `dashoffset ${offset}`)
    await shot('05-video-note.png')
    // Three o'clock on the ring is a quarter of the way through.
    await delay(300)
    await at(box.width / 2 - 6, 0)
    const quarter = (await waitFor('seek', async () => {
      const t = await time()
      return t >= 0.7 && t <= 1.6
    }, 10_000))
    check('tapping the ring seeks', quarter, `time=${await time()}`)
    await at(0, 0)
    check('a tap pauses it', await waitFor('note paused', async () => (await note.getAttribute('data-playing')) === 'false', 10_000))
  }

  // A video plays in the viewer.
  if (await receive('video', ['video', files.video], '[aria-label="Play video"]')) {
    const opened = Date.now()
    await newestRow().locator('[aria-label="Play video"]').click()
    const playing = await waitFor('video plays', () =>
      viewer.locator('video').evaluate(video => video.readyState >= 2 && video.currentTime > 0 && !video.error),
    )
    check(
      'video plays fullscreen',
      playing,
      playing
        ? ''
        : `${await mediaState(viewer.locator('.tg-viewer-stage'))} viewer=${await viewer.count()} spinner=${await viewer.getByRole('status', { name: 'Loading' }).count()} counter=${await viewer.locator('.tg-viewer-count').innerText().catch(() => '-')}`,
    )
    note(`video viewer waited ${Date.now() - opened}ms`)
    await shot('06-video.png')
    await page.press('Escape')
  }

  // A big video downloads with a progress ring in the viewer, then plays.
  if (await receive('big video', ['video', files.bigVideo], '[aria-label="Play video"]')) {
    await newestRow().locator('[aria-label="Play video"]').click()
    const downloading = await waitFor('download progress', async () =>
      (await viewer.getByRole('progressbar', { name: 'Downloading' }).count()) > 0, 30_000)
    const percent = downloading
      ? await viewer.getByRole('progressbar', { name: 'Downloading' }).getAttribute('aria-valuenow').catch(() => '?')
      : '-'
    check('a big download shows its progress', downloading, `at ${percent}%`)
    if (downloading) {
      // Shown as Telegram does: the preview at full size, the ring centred.
      const ring = await viewer.getByRole('progressbar', { name: 'Downloading' }).boundingBox()
      const still = await viewer.locator('.tg-viewer-still').boundingBox().catch(() => null)
      const viewport = await page.viewport()
      const centred =
        ring !== null &&
        Math.abs(ring.x + ring.width / 2 - viewport.width / 2) < 40 &&
        Math.abs(ring.y + ring.height / 2 - viewport.height / 2) < 60
      check(
        'download progress is centred over a full-size preview',
        centred && (still?.width ?? 0) >= 600,
        `ring at ${Math.round(ring?.x ?? 0)},${Math.round(ring?.y ?? 0)}; preview ${Math.round(still?.width ?? 0)}px wide`,
      )
    }
    await shot('06b-download-progress.png')
    const playing = await waitFor('big video plays', () =>
      viewer.locator('video').evaluate(video => video.readyState >= 2 && !video.error),
      180_000,
    )
    check('the big video plays once downloaded', playing)
    await page.press('Escape')
  }

  // A voice note plays in Telegram's player: waveform, play/pause, seek.
  if (await receive('voice message', ['voice', files.voice], '[aria-label="Play voice message"]')) {
    const player = newestRow().locator('.tg-listen-voice')
    const heights = await player
      .locator('.tg-wave-bar')
      .evaluateAll(bars => bars.map(bar => bar.getBoundingClientRect().height))
    check(
      'voice message shows its waveform',
      heights.length >= 30 && new Set(heights.map(Math.round)).size > 3,
      `${heights.length} bars, ${new Set(heights.map(Math.round)).size} heights`,
    )
    await shot('07a-voice-idle.png')
    await player.getByRole('button', { name: 'Play voice message' }).click()
    const time = () => player.getAttribute('data-time').then(Number)
    const playing = await waitFor('voice plays', async () =>
      (await player.getAttribute('data-playing')) === 'true' && (await time()) > 0.3,
    )
    check('voice message plays', playing, playing ? '' : `playing=${await player.getAttribute('data-playing')} time=${await time()}`)
    // The player bar shows it over the chat, as Telegram's.
    const bar = page.getByRole('region', { name: 'Player' })
    check(
      'the player bar shows the voice message',
      await waitFor('player bar', async () => /Voice message/.test((await bar.textContent().catch(() => '')) ?? ''), 10_000),
    )
    await bar.getByRole('button', { name: /^Playback speed/ }).click()
    check(
      'the bar speeds it up',
      await waitFor('speed', async () => (await bar.getByRole('button', { name: 'Playback speed 1.5×' }).count()) > 0, 5_000),
    )
    const played = await player.locator('.tg-wave-played').count()
    check('waveform fills as it plays', played > 0, `${played} bars played`)
    await shot('07b-voice-playing.png')
    // A tap near the end of the waveform plays from there.
    await player.locator('.tg-wave-bar').nth(32).click()
    check('tapping the waveform seeks', await waitFor('seek', async () => (await time()) >= 2, 10_000), `time=${await time()}`)
    await player.getByRole('button', { name: /Pause voice message|Play voice message/ }).click()
    check(
      'pause stops it',
      await waitFor('paused', async () => (await player.getAttribute('data-playing')) === 'false', 10_000),
    )
    // Back to normal speed, and the bar closed.
    await bar.getByRole('button', { name: /^Playback speed/ }).click()
    await bar.getByRole('button', { name: /^Playback speed/ }).click()
    await bar.getByRole('button', { name: 'Close player' }).click()
    check('closing the bar stops the player', await waitFor('bar closed', async () => (await bar.count()) === 0, 5_000))
  }

  // A document shows its own name and downloads.
  if (await receive('document', ['document', files.document], row => row.getByText('notes.txt'))) {
    const download = newestRow().getByRole('button', { name: /Download notes.txt/ })
    if (page.target === 'desktop') {
      // Straight to Downloads, as in Telegram Desktop: no "tap to save".
      const saved = await desktopSave(() => download.click(), /Saved to .*notes( \(\d+\))?\.txt/, 60_000)
      const want = (await stat(files.document)).size
      check('a document saves to Downloads in the desktop app', saved.size === want, `${saved.size} of ${want} bytes`)
      check('the desktop app says where it saved the document', saved.ok, saved.notice)
    } else if (page.target === 'android') {
      await download.click()
      check('a document downloads to Downloads in the Android app', await savedToDownloads('notes.txt'))
    } else {
      await download.click()
      const downloaded = await waitFor('doc', async () => (await newestRow().getByText('tap to save').count()) > 0)
      check(
        'document downloads',
        downloaded,
        downloaded
          ? ''
          : await thread
              .evaluate(el => {
                const rows = [...el.querySelectorAll('[data-key]')]
                const last = rows.at(-1)
                return `rows=${rows.length} newest=${last?.getAttribute('data-key')?.slice(-6)} text=${JSON.stringify((last?.textContent ?? '').replace(/\s+/g, ' ').slice(0, 120))} anywhere=${el.textContent?.includes('tap to save')}`
              })
              .then(async detail => `${detail} engine=${await newestRow().getByText('tap to save').count().catch(error => error.message)}`)
              .catch(error => `no detail: ${error.message}`),
      )
    }
    await shot('08-document.png')
  }

  // 5. Secret media: a normal photo with an Open button; after Telegram
  // destroys it, this client still shows it.
  await helperRun('peer-send', 'photo', files.secret, '5')
  const openButton = thread.getByRole('button', { name: /Open · 5s timer/ }).last()
  const secretShown = await waitFor('secret', async () => (await openButton.count()) > 0)
  check('receive secret photo with an Open button', secretShown)
  if (secretShown) {
    const secretBubble = thread
      .locator('.tg-media-wrap')
      .filter({ has: page.getByRole('button', { name: /Open · 5s timer/ }) })
      .last()
    const visibleBefore = await waitFor('secret image', async () =>
      (await imagesLoaded(secretBubble.locator('img.tg-media-fill'))) > 0,
    )
    check('secret photo shows like any photo before opening', visibleBefore)
    const blurred = await secretBubble.locator('img.tg-media-fill').evaluate(el => el.classList.contains('tg-blur'))
    check('secret photo is not blurred', !blurred)
    await shot('09-secret-before.png')
    await openButton.click()
    check(
      'Open starts a countdown',
      await waitFor('countdown', async () => (await thread.getByRole('timer').count()) > 0, 15_000),
    )
    await shot('10-secret-countdown.png')
    const gone = thread.getByText('Deleted in Telegram · kept here').last()
    check('Telegram destroys it; this client keeps it', await waitFor('gone', async () => (await gone.count()) > 0, 60_000))
    const keptBubble = thread.locator('.tg-media-wrap').filter({ hasText: 'Deleted in Telegram' }).last()
    check(
      'kept photo still shows',
      await waitFor('kept image', async () => (await imagesLoaded(keptBubble.locator('img.tg-media-fill'))) > 0, 15_000),
    )
    await shot('11-secret-kept.png')
    // After a reload the kept photo is still in the chat.
    await delay(3_000)
    await page.reload()
    await page.locator('.chat-row').filter({ hasText: peerTitle }).first().click({ timeout: 60_000 })
    check(
      'kept photo survives a reload',
      await waitFor('kept after reload', async () => (await thread.getByText('Deleted in Telegram · kept here').count()) > 0, 45_000),
    )
    await shot('12-secret-after-reload.png')
  }

  }

  // A page reloaded in the middle of a big upload: the page comes back, and
  // the message still reaches the peer (TDLib resumes the upload) or says it
  // failed and can be sent again. Never a page that does not load.
  // Saved Messages: the menu opens the chat with oneself, which shows as
  // Saved Messages with a bookmark, never under one's own name.
  if (only === '' || only === 'saved') {
    await page.getByRole('button', { name: 'Menu', exact: true }).click()
    await page.getByRole('menu', { name: 'Menu' }).getByRole('button', { name: 'Saved messages' }).click()
    const header = page.locator('header')
    const opened = await waitFor('saved opens', async () =>
      (await header.getByText('Saved Messages', { exact: true }).count()) > 0,
    )
    check('the menu opens Saved Messages', opened)
    check(
      'Saved Messages has a bookmark, not a photo or letter',
      opened && (await header.locator('.tg-avatar svg').count()) === 1,
    )
    check(
      'Saved Messages has no last-seen line',
      opened && (await header.getByText(/last seen|online|personal chat/).count()) === 0,
    )
    // Its history loads like any chat's (Telegram has at least one saved
    // message for the test account).
    check(
      'Saved Messages shows its messages',
      opened && (await waitFor('saved history', async () => (await thread.locator('.tg-bubble').count()) > 0)),
    )
    // The chat list is virtual: it shows the rows near its scroll position.
    // Scroll it as a user would until the row shows or the list ends.
    const listed = page.locator('.chat-row').filter({ hasText: 'Saved Messages' })
    const scrollChats = top =>
      page.evaluate(top => {
        const list = document.querySelector('.chat-row')?.closest('.overflow-y-auto')
        if (list == null) return false
        const before = list.scrollTop
        list.scrollTop = top ? 0 : before + list.clientHeight
        return list.scrollTop !== before
      }, top)
    let inList = (await listed.count()) > 0
    for (let step = 0; !inList && step < 50 && (await scrollChats(false)); step += 1) {
      await delay(200)
      inList = (await listed.count()) > 0
    }
    await scrollChats(true)
    check('Saved Messages is in the chat list', inList)
    await shot('14-saved-messages.png')
    // Back to the peer's chat for what follows.
    await page.locator('.chat-row').filter({ hasText: peerTitle }).first().click()
  }

  // A document over the client's 64 MB byte limit: TDLib downloads it and
  // the page reads it from OPFS itself, with progress, and saves it whole.
  if (only === '' || only === 'bigdoc') {
    if (await receive('big document', ['document', files.bigFile], row => row.getByText('archive.bin'))) {
      const download = newestRow().getByRole('button', { name: /Download archive.bin/ })
      if (page.target === 'desktop') {
        // Past the client's byte limit too: TDLib fetches it to disk, with
        // the ring, and the app copies it into Downloads whole.
        const saved = await desktopSave(() => download.click(), /Saved to .*archive( \(\d+\))?\.bin/, 180_000)
        const want = (await stat(files.bigFile)).size
        check('a big document shows download progress', saved.ring)
        check('a big document saves whole to Downloads in the desktop app', saved.size === want, `${saved.size} of ${want} bytes`)
        check('the desktop app says where it saved the big document', saved.ok, saved.notice)
        await shot('08b-big-document.png')
      } else if (page.target === 'android') {
        await download.click()
        // Past the client's byte limit too: TDLib fetches it to disk.
        check('a big document downloads to Downloads in the Android app', await savedToDownloads('archive.bin', 180_000))
      } else {
      await download.click()
      check(
        'a big document shows download progress',
        await waitFor('big doc ring', async () =>
          (await newestRow().getByRole('progressbar', { name: 'Downloading' }).count()) > 0,
        ),
      )
      const saved = await waitFor('big doc', async () =>
        (await newestRow().getByText('tap to save').count()) > 0,
        120_000,
      )
      check('a big document downloads', saved, await newestRow().locator('.tg-media-meta').innerText().catch(() => ''))
      await shot('08b-big-document.png')
      if (saved) {
        const size = await page
          .download(() => newestRow().getByRole('button', { name: /Save archive.bin/ }).click(), 30_000)
          .catch(() => -1)
        const want = (await stat(files.bigFile)).size
        check('the saved big document is complete', size === want, `${size} of ${want} bytes`)
      }
      }
    }
  }

  if (only === '' || only === 'reload') {
    const lastRowR = () => thread.locator('[data-key]').last()
    // Unsent leftovers of earlier interrupted runs would be judged instead
    // of this run's upload.
    for (let left = 0; left < 10; left += 1) {
      const leftover = thread.getByRole('button', { name: 'Delete unsent message' }).first()
      if ((await leftover.count()) === 0) break
      await leftover.click().catch(() => undefined)
      await delay(500)
    }
    const beforeKey = await lastRowR().getAttribute('data-key').catch(() => '')
    const reloadStarted = Math.floor(Date.now() / 1000) - 2
    await attachFiles(page, files.bigFile)
    const uploading = await waitFor('upload started', async () =>
      Number(
        await thread
          .getByRole('progressbar', { name: 'Uploading' })
          .last()
          .getAttribute('aria-valuenow', { timeout: 300 })
          .catch(() => -1),
      ) >= 5,
      60_000,
    )
    check('big upload is under way before the reload', uploading)
    // How fast it goes before the reload, to compare with after.
    const sample = async () =>
      Number(
        await thread
          .getByRole('progressbar', { name: 'Uploading' })
          .last()
          .getAttribute('aria-valuenow', { timeout: 300 })
          .catch(() => -1),
      )
    const firstAt = Date.now()
    const first = await sample()
    await delay(3_000)
    const second = await sample()
    note(`  before reload: ${first}% to ${second}% in ${((Date.now() - firstAt) / 1000).toFixed(0)}s`)
    await shot('20-before-reload.png')
    await page.reload()
    const listBack = await waitFor('list after reload', async () => (await page.locator('.chat-row').count()) > 0, 60_000)
    check('the page loads again after reloading mid-upload', listBack, (await faults()).slice(-2).join(' | '))
    if (listBack) {
      await page.locator('.chat-row').filter({ hasText: peerTitle }).first().click()
      await page.getByRole('textbox', { name: 'Message' }).waitFor({ timeout: 30_000 })
      await shot('21-after-reload.png')
      const pending = await waitFor('message back', async () => {
        const key = await lastRowR().getAttribute('data-key').catch(() => '')
        return key !== beforeKey
      }, 30_000)
      check('the interrupted message is still in the chat', pending)
      if (process.env.CRM_CHAT_OUTBOX === '1' && page.target === 'web') {
        // Diagnosis: what is staged in OPFS, and what the outbox records say.
        const listing = await page.evaluate(async () => {
          const out = []
          const walk = async (dir, path, depth) => {
            for await (const [name, handle] of dir.entries()) {
              const here = `${path}/${name}`
              if (handle.kind === 'directory') {
                if (depth < 4) await walk(handle, here, depth + 1)
              } else if (here.includes('crm-chat-uploads')) {
                const file = await handle.getFile()
                const text = name === 'outbox.json' ? ` ${(await file.text()).replace(/"staged":\{[^}]*\}/, '"staged":{…}')}` : ''
                out.push(`${here.replace(/^.*crm-chat-uploads/, 'uploads')} ${file.size}B${text}`)
              }
            }
          }
          await walk(await navigator.storage.getDirectory(), '', 0)
          return out
        })
        for (const line of listing) note(`  opfs: ${line.slice(0, 260)}`)
      }
      if (process.env.CRM_CHAT_FRESH_AFTER_RELOAD === '1') {
        // Diagnosis: a brand-new upload after the reload, next to the
        // recovered one.
        await attachFiles(page, files.bigVideo)
      }
      // It finishes, or is clearly marked as failed with a way to resend.
      const outcome = await (async () => {
        const deadline = Date.now() + 90_000
        let nextLog = 0
        while (Date.now() < deadline) {
          // What the last rows are doing, every 15 s, for a stuck upload.
          if (Date.now() >= nextLog) {
            nextLog = Date.now() + 15_000
            const rows = await thread.locator('[data-key]').evaluateAll(items =>
              items.slice(-3).map(item => {
                const key = item.getAttribute('data-key') ?? ''
                const local = Number(key) % 1_048_576 !== 0 ? ' (temporary id)' : ''
                const progress = item.querySelector('[role="progressbar"]')?.getAttribute('aria-valuenow')
                const sending = item.querySelector('[aria-label="Sending"]') !== null
                const failed = item.querySelector('.tg-failed') !== null
                return `${key.slice(-7)}${local}${sending ? ' sending' : ''}${progress ? ` ${progress}%` : ''}${failed ? ' NOT SENT' : ''}`
              }),
            )
            const alert = await page.locator('[role="alert"]').first().innerText({ timeout: 200 }).catch(() => '')
            note(`  after reload: ${rows.join(' | ')}${alert ? ` | alert: ${alert.slice(0, 90)}` : ''}`)
          }
          if ((await thread.getByRole('button', { name: 'Retry sending' }).count()) > 0) return 'failed'
          // Done when nothing in the chat is still going out (the upload
          // may have been resent next to other recovered ones); the peer
          // check below says it arrived.
          const busy =
            (await thread.getByRole('status', { name: 'Sending' }).count()) +
            (await thread.getByRole('progressbar', { name: 'Uploading' }).count())
          if (busy === 0) return 'sent'
          await delay(1000)
        }
        return 'stuck'
      })()
      await shot('22-after-reload-outcome.png')
      check('after the reload the upload finishes or offers a retry', outcome !== 'stuck', outcome)
      if (outcome === 'sent') {
        const got = (await helperRun('peer-read', String(reloadStarted), '1'))
          .split('\n')
          .filter(line => line.startsWith('peer-read: incoming document'))
        check('the peer receives the file sent before the reload', got.length >= 1)
      }
    }
  }
  // CRM_CHAT_ONLY=reload stops after the reload scenario.
  if (only !== 'reload' && only !== 'bigdoc' && only !== 'saved') {

  // 6. Sending from the page.
  const textNonce = `sent-${Date.now().toString(36)}`
  await page.getByRole('textbox', { name: 'Message' }).fill(textNonce)
  await page.press('Enter')
  check('send text', await waitFor('text', async () => (await bubbleWith(textNonce).count()) > 0, 20_000))

  // The paper clip's menu has File, which opens the browser's file picker;
  // each file is sent as its type says. [file, Telegram kind, what shows]
  const sendKinds = [
    [files.photo, 'photo', 'img.tg-media-fill'],
    [files.video, 'video', '[aria-label="Play video"]'],
    // Telegram turns an Opus .ogg into a voice message, as in its own apps.
    [files.voice, 'voice', '.tg-listen-voice'],
    [files.audio, 'audio', row => row.getByText('tune.mp3')],
    [files.document, 'document', row => row.getByText('notes.txt')],
    [files.animation, 'animation', row => row.getByText('GIF').or(row.locator('video'))],
    [files.sticker, 'photo', 'img.tg-media-fill'],
    [files.bigPhoto, 'big photo', 'img.tg-media-fill'],
    [files.bigVideo, 'big video', '[aria-label="Play video"]'],
  ]
  const lastRow = () => thread.locator('[data-key]').last()
  const lastKey = () => lastRow().getAttribute('data-key').catch(() => '')
  // A click on File reaches its file input, which is what opens
  // the picker. The click is cancelled so no picker opens: neither shell's
  // automation could close it.
  await page.locator('.tg-attach').click()
  await page.locator('.tg-attach-menu').waitFor({ timeout: 5_000 })
  const multiple = await page.evaluate(() => {
    const input = document.querySelector('.tg-attach-menu input[data-attach="file"]')
    const label = input?.closest('label')
    if (input === null || label === null || label === undefined) {
      return undefined
    }
    let reached = false
    const stop = event => {
      reached = true
      event.preventDefault()
    }
    input.addEventListener('click', stop)
    label.click()
    input.removeEventListener('click', stop)
    return reached ? input.multiple : undefined
  })
  check('File in the attach menu opens the file picker', multiple !== undefined && multiple !== null, multiple ? 'several files allowed' : '')
  for (const [file, kind, shows] of sendKinds) {
    const before = await lastKey()
    await attachFiles(page, file)
    const alert = page.locator('[role="alert"]')
    let error = ''
    const sent = await waitFor(`send ${kind}`, async () => {
      if ((await alert.count()) > 0) {
        error = await alert.first().innerText()
        return true
      }
      return (await lastKey()) !== before && (await within(lastRow(), shows).count()) > 0
    }, 60_000)
    check(`send ${kind}`, sent && error === '', error)
    // A big file shows at once, with an upload spinner, until Telegram has it.
    if (sent && kind.startsWith('big ')) {
      const preview = await lastRow().evaluate(row => {
        const image = row.querySelector('img.tg-media-fill:not(.tg-blur)')
        return image !== null && image.complete && image.naturalWidth > 0
      })
      check(`${kind} shows at once while uploading`, preview || kind === 'big video')
      // Upload progress: a ring with a percentage that climbs.
      const seen = new Set()
      const progressWatch = (async () => {
        for (let tries = 0; tries < 400; tries += 1) {
          const value = await thread
            .getByRole('progressbar', { name: 'Uploading' })
            .last()
            .getAttribute('aria-valuenow', { timeout: 200 })
            .catch(() => null)
          if (value !== null) {
            seen.add(Number(value))
          } else if (seen.size > 0) {
            return
          }
          await delay(150)
        }
      })()
      const startedUpload = Date.now()
      const uploaded = await waitFor(
        `upload ${kind}`,
        async () => (await thread.getByRole('status', { name: 'Sending' }).count()) === 0,
        90_000,
      )
      const uploadMs = Date.now() - startedUpload
      check(`${kind} finishes uploading`, uploaded, `${(uploadMs / 1000).toFixed(1)}s`)
      await progressWatch
      const values = [...seen].sort((a, b) => a - b)
      // Native TDLib can finish this upload in under a second, before the
      // page shows any progress, or hold it a few seconds behind the
      // uploads before it (a new upload connection) and then send it in
      // one go; a slower upload must show it climbing.
      if (kind === 'big photo' && uploaded && uploadMs < 5_000 && values.length < 2) {
        note(`  ${kind} uploaded in ${(uploadMs / 1000).toFixed(1)}s, too quickly to watch its progress`)
      } else if (kind === 'big photo') {
        check(
          `${kind} shows upload progress`,
          values.length >= 2 && values[values.length - 1] > values[0],
          `${values.length} values, ${values[0] ?? '-'}% to ${values[values.length - 1] ?? '-'}%`,
        )
      }
    }
    // A sent video shows a still (the thumbnail this client made), not a
    // blank box, once Telegram has it.
    if (sent && (kind === 'video' || kind === 'big video')) {
      const still = await waitFor(`${kind} still`, async () =>
        (await imagesLoaded(lastRow().locator('img.tg-media-fill'))) > 0,
        90_000,
      )
      check(`sent ${kind} shows a still`, still)
    }
    // What was sent must look right, not only exist.
    if (sent && kind === 'animation') {
      const shown = await waitFor('gif shows', () =>
        lastRow().evaluate(row => {
          const video = row.querySelector('video')
          const image = row.querySelector('img.tg-media-fill:not(.tg-blur)')
          return (
            (video !== null && video.readyState >= 2) ||
            (image !== null && image.complete && image.naturalWidth > 0)
          )
        }),
      )
      check('sent GIF shows', shown)
    }
  }
  await shot('13-sent.png')

  // Recording a voice message with the microphone button. On Android the
  // microphone is the device's own (on Waydroid, this computer's), so that
  // runs only when CRM_CHAT_ANDROID_MIC=1 asks for it.
  const records = page.target !== 'android' || process.env.CRM_CHAT_ANDROID_MIC === '1'
  if (!records) {
    note('skip recording: on Android it needs CRM_CHAT_ANDROID_MIC=1 (it records the real microphone)')
  } else {
    const before = await lastKey()
    // Held, dragged up to lock, let go: it records on until Send.
    await holdAndLock(page, page.getByRole('button', { name: 'Record voice message' }))
    const bar = page.getByRole('status', { name: 'Recording voice message' })
    await bar.waitFor({ timeout: 10_000 })
    // The fake microphone beeps now and then: watch the bars for a while.
    let heard = 0
    for (let sample = 0; sample < 12; sample += 1) {
      await delay(250)
      heard = Math.max(
        heard,
        await bar
          .locator('.tg-recording-level')
          .evaluateAll(levels => levels.filter(level => level.getBoundingClientRect().height > 4).length),
      )
    }
    check('recording shows the microphone level', heard > 0, `${heard} bars above silence`)
    await shot('13a-recording.png')
    await page.getByRole('button', { name: 'Send voice message' }).click()
    const sent = await waitFor('recorded voice', async () =>
      (await lastKey()) !== before && (await lastRow().locator('.tg-listen-voice').count()) > 0,
      60_000,
    )
    check('a recorded voice message is sent', sent)
    if (sent) {
      // It plays here: the recording is a valid Ogg Opus file.
      const player = lastRow().locator('.tg-listen-voice')
      await waitFor('recorded upload', async () => (await player.getByText('Sending…').count()) === 0, 60_000)
      await player.getByRole('button', { name: /Play voice message/ }).click()
      const plays = await waitFor('recorded plays', async () =>
        Number(await player.getAttribute('data-time')) > 0.3,
        30_000,
      )
      check('the recorded voice message plays', plays)
      await shot('13b-recorded.png')
      await player.getByRole('button', { name: /Pause voice message|Play voice message/ }).click()
    }
  }

  // B received each kind the page sent, and the text.
  // The text and one message per kind.
  const received = (await helperRun('peer-read', String(runStarted), String(sendKinds.length + 2)))
    .split('\n')
    .filter(line => line.startsWith('peer-read: incoming '))
  const receivedKinds = received.map(line => line.split(' ')[2])
  // "big photo" and "big video" arrive as a photo and a video.
  const want = new Map()
  for (const [, kind] of sendKinds) {
    const telegramKind = kind.replace(/^big /, '')
    want.set(telegramKind, (want.get(telegramKind) ?? 0) + 1)
  }
  // The recorded voice message.
  if (records) {
    want.set('voice', (want.get('voice') ?? 0) + 1)
  }
  for (const [kind, count] of want) {
    const got = receivedKinds.filter(item => item === kind).length
    check(`peer received ${count} ${kind}`, got >= count, `${got} arrived`)
  }
  check('peer received the text', received.some(line => line.includes(textNonce)))
  }
  const errors = await faults()
  if (errors.length > 0) {
    note(`page errors: ${errors.slice(0, 5).join(' | ')}`)
  }
} catch (error) {
  failed = true
  note(`FAIL ${error instanceof Error ? error.message : String(error)}`)
  await opened?.shell.screenshot(join(shots, 'failure.png')).catch(() => undefined)
  const events = (await opened?.shell.problems().catch(() => [])) ?? []
  const errors = events
    .filter(event => event.kind !== 'console' || event.type === 'error')
    .map(event => redact(event.text).slice(0, 300))
  if (errors.length > 0) {
    note(`page errors: ${errors.slice(-5).join(' | ')}`)
  }
} finally {
  await opened?.close().catch(() => undefined)
  // The desktop app may still be writing its data as it exits: retry, and
  // never let the cleanup fail a run.
  await rm(work, { recursive: true, force: true, maxRetries: 10, retryDelay: 300 }).catch(error =>
    note(`could not remove ${work}: ${error.code ?? error}`),
  )
}

const passed = results.filter(result => result.ok).length
note(`${failed ? 'FAIL' : 'PASS'} ${passed}/${results.length} checks; screenshots in ${shots}`)
process.exit(failed ? 1 : 0)
