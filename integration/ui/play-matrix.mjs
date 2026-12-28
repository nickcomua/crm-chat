#!/usr/bin/env node
// Which files the app plays (docs/plans/media-playback.md): B sends each file
// of a folder, as media and as a plain file, A presses play, and one line of
// JSON says what came of it: how it is drawn, whether its time moved, whether
// pictures were decoded and painted, and whether sound came out.
//
//   node integration/ui/play-matrix.mjs <folder> [part of a name, …]
//
// The environment is run.mjs's (CRM_CHAT_SHELL desktop or web). PLAY_AS
// (default "media,document") says how they are sent; "octet" is a plain file
// of no known type, and "bare" one without an extension too.
import { spawn } from 'node:child_process'
import { mkdtemp, readFile, readdir, rm } from 'node:fs/promises'
import { createServer } from 'node:net'
import { tmpdir } from 'node:os'
import { dirname, join } from 'node:path'
import { setTimeout as delay } from 'node:timers/promises'
import { fileURLToPath } from 'node:url'

import { World } from './world.mjs'

const [folder, ...parts] = process.argv.slice(2)
const shell = process.env.CRM_CHAT_SHELL ?? 'desktop'
const ways = (process.env.PLAY_AS ?? 'media,document').split(',')
/** How long a file may take to play a second. */
const PATIENCE = Number(process.env.PLAY_WITHIN_MS || 25_000)

const need = name => {
  const value = process.env[name] ?? ''
  if (value === '') throw new Error(`${name} is missing`)
  return value
}
const freePort = () =>
  new Promise((resolve, reject) => {
    const probe = createServer()
    probe.once('error', reject)
    probe.listen(0, '127.0.0.1', () => {
      const { port } = probe.address()
      probe.close(() => resolve(port))
    })
  })

const VIDEO = /\.(mp4|m4v|mov|mkv|webm|avi|ts|mts|mpg|wmv|flv|3gp)$/iu
const kindOf = name => (/\.gif$/iu.test(name) ? 'animation' : /\.webp$/iu.test(name) ? 'photo' : VIDEO.test(name) ? 'video' : 'audio')

/** The loudest sample of the app's private sound output in the next second and a half. */
const loudness = (runtime, pulseaudio) =>
  new Promise(resolve => {
    const recorder = spawn(join(dirname(pulseaudio), 'parec'), ['-d', 'speakers.monitor', '--format=s16le', '--rate=8000', '--channels=1'], {
      env: { ...process.env, PULSE_SERVER: `unix:${join(runtime, 'pulse', 'native')}` },
      stdio: ['ignore', 'pipe', 'ignore'],
    })
    let peak = 0
    recorder.stdout.on('data', bytes => {
      for (let at = 0; at + 1 < bytes.length; at += 2) peak = Math.max(peak, Math.abs(bytes.readInt16LE(at)))
    })
    recorder.once('error', () => resolve(undefined))
    recorder.once('close', () => resolve(peak))
    setTimeout(() => recorder.kill('SIGKILL'), 1500)
  })

/** What plays: the viewer's video, or the page's player of voice and audio. */
const readPlayer = () => {
  const viewer = document.querySelector('[role=dialog][aria-label="Media viewer"]')
  const video = viewer?.querySelector('video')
  const row = [...document.querySelectorAll('.tg-open-chat .tg-message')].at(-1)
  const listen = row?.querySelector('[data-time]')
  const picture = viewer?.querySelector('img.tg-viewer-media:not(.tg-viewer-still)')
  return {
    viewer: viewer !== null,
    // A GIF or picture shows: it has no clock to look at.
    picture: picture != null && picture.complete && picture.naturalWidth > 0,
    video: video == null ? null : {
      time: video.currentTime,
      length: Number.isFinite(video.duration) ? video.duration : 0,
      size: `${video.videoWidth}x${video.videoHeight}`,
      frames: video.getVideoPlaybackQuality?.().totalVideoFrames ?? video.webkitDecodedFrameCount ?? 0,
      sound: video.webkitAudioDecodedByteCount,
      error: video.error?.message || video.error?.code,
    },
    audio: listen == null ? null : { time: Number(listen.dataset.time), playing: listen.dataset.playing },
    says: viewer?.querySelector('[role=alert]')?.textContent ?? row?.querySelector('[role=alert]')?.textContent ?? null,
  }
}

const drawnAs = () => {
  const row = [...document.querySelectorAll('.tg-open-chat .tg-message')].at(-1)
  if (row === undefined) return 'nothing'
  return row.querySelector('[aria-label="Play video"]') !== null ? 'video'
    : row.querySelector('[aria-label="Play audio"], [aria-label="Play voice message"]') !== null ? 'audio'
    : row.querySelector('[aria-label="Open GIF"]') !== null ? 'gif'
    : row.querySelector('[aria-label="Open photo"]') !== null ? 'photo'
    : row.querySelector('[aria-label^="Download "], [aria-label^="Save "], [aria-label^="Open "]') !== null ? 'file'
    : 'other'
}

const work = await mkdtemp(join(tmpdir(), 'crm-play-'))
let site
let browser
if (shell === 'web') {
  const port = await freePort()
  const url = `http://127.0.0.1:${port}/`
  site = spawn(process.execPath, [fileURLToPath(new URL('../static-serve.mjs', import.meta.url)), need('CRM_CHAT_WEBSITE'), String(port), '/'], { stdio: 'ignore' })
  while (!(await fetch(url).then(reply => reply.ok, () => false))) await delay(50)
  browser = { target: 'web', options: { url, profile: join(work, 'browser'), executable: need('CHROMIUM') } }
}
const pulseaudio = need('CRM_CHAT_PULSEAUDIO')
const world = new World({
  shell,
  browser,
  profile: work,
  port: await freePort(),
  host: need('CRM_CHAT_MOCK_HOST'),
  shellOptions: {
    home: join(work, 'shell'),
    app: need('CRM_CHAT_DESKTOP_APP'),
    webdriver: need('CRM_CHAT_WEBDRIVER'),
    xvfb: need('CRM_CHAT_XVFB'),
    pulseaudio,
    identifier: 'app.crmchat.desktop',
  },
})

/** The chat with B, open. */
const ready = async () => {
  await world.ensureShell()
  await world.open({ kind: 'direct' })
  await world.page.locator('.tg-open-chat .tg-message').first().waitFor({ timeout: 15_000 }).catch(() => undefined)
}

const play = async (name, way) => {
  const data = (await readFile(join(folder, name))).toString('base64')
  const kind = way === 'media' ? kindOf(name) : 'document'
  // "octet": the type says nothing; "bare": nor does the name.
  const sent = way === 'bare' ? 'recording' : name
  const mime = way === 'octet' || way === 'bare' ? 'application/octet-stream' : undefined
  const newest = () => {
    const rows = [...document.querySelectorAll('.tg-open-chat .tg-message')]
    return [rows.length, rows.at(-1)?.closest('[id]')?.id ?? '', rows.at(-1)?.textContent ?? ''].join('|')
  }
  const before = await world.page.evaluate(newest)
  await world.peer('b', 'send_media', { chat: 'direct', kind, name: sent, ...(mime === undefined ? {} : { mime }), duration: kind === 'document' ? 0 : 12, data })
  for (const until = Date.now() + 15_000; Date.now() < until; await delay(200)) {
    if ((await world.page.evaluate(newest)) !== before && !['nothing', 'other'].includes(await world.page.evaluate(drawnAs))) break
  }
  await delay(700)
  const drawn = await world.page.evaluate(drawnAs)
  const button = drawn === 'video' ? '[aria-label="Play video"]' : drawn === 'audio' ? '[aria-label^="Play "]' : '[aria-label^="Open "], [aria-label^="Download "]'
  await world.page.locator('.tg-open-chat .tg-message').last().locator(button).first().click()
  let last
  let first
  let moved = false
  for (const until = Date.now() + PATIENCE; Date.now() < until; await delay(250)) {
    last = await world.page.evaluate(readPlayer)
    const time = last.video?.time ?? last.audio?.time ?? 0
    first ??= time > 0 ? Date.now() : undefined
    if (time >= 1) {
      moved = true
      break
    }
    if (last.picture || last.says !== null || (drawn === 'file' && last.video === null && last.audio === null && Date.now() > until - PATIENCE + 6000)) break
  }
  const sound = moved ? (shell === 'desktop' ? await loudness(world.shell.dirs.runtime, pulseaudio) : last.video?.sound) : 0
  const after = await world.page.evaluate(readPlayer)
  // It stops: the next file's sound must be its own.
  if (last.viewer) await world.page.press('Escape')
  else if (moved) await world.page.getByRole('button', { name: 'Close player', exact: true }).click().catch(() => undefined)
  await delay(300)
  return {
    file: name,
    way,
    drawn,
    // A video whose picture is not decoded has sound and no frames.
    plays: after.picture || moved && (after.video?.time ?? after.audio?.time ?? 0) >= 1 && (after.video === null || !VIDEO.test(name) || after.video.frames > 0),
    ...(after.video === null ? {} : { frames: after.video.frames, size: after.video.size, length: Math.round(after.video.length * 10) / 10, error: after.video.error }),
    sound,
    says: after.says,
  }
}

try {
  await world.begin()
  await ready()
  const files = (await readdir(folder)).sort().filter(name => parts.length === 0 || parts.some(part => name.includes(part)))
  for (const name of files) {
    for (const way of ways) {
      const told = await play(name, way).catch(error => ({ file: name, way, failed: String(error?.message ?? error).slice(0, 300) }))
      process.stdout.write(`${JSON.stringify(told)}\n`)
      if (told.failed !== undefined) {
        // A page that no longer answers is started again.
        await world.restart().catch(() => undefined)
        await ready()
      }
    }
  }
} finally {
  await Promise.race([world.end(), delay(20_000)])
  site?.kill('SIGKILL')
  await rm(work, { recursive: true, force: true, maxRetries: 10, retryDelay: 200 }).catch(() => undefined)
}
process.exit(0)
