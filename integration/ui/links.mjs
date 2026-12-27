// What a link in a message leads to, for the scenarios: files served on this
// machine in the shapes the sites serve them (`crates/linkmedia`), and
// `links.json` in the mock's folder, which a test build reads instead of
// asking a site (desktop/src/linkmedia.rs, `resolved`). The app downloads
// them, and joins a Short's two halves, as it does a site's.
import { execFile } from 'node:child_process'
import { mkdtemp, readFile, rm, writeFile } from 'node:fs/promises'
import { createServer } from 'node:http'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { promisify } from 'node:util'

import { clip, CLIP_SECONDS } from './clips.mjs'

const run = promisify(execFile)

/** YouTube's halves: one track each, in fragments, their index first. */
const FRAGMENTS = ['-f', 'mp4', '-movflags', '+dash+frag_keyframe+empty_moov+default_base_moof+global_sidx']

/** ffmpeg's outputs of a clip, by name. */
const madeOf = async (clipName, outputs) => {
  const dir = await mkdtemp(join(tmpdir(), 'crm-link-'))
  try {
    await writeFile(join(dir, 'clip.mp4'), await clip(clipName))
    const made = {}
    for (const [name, flags] of Object.entries(outputs)) {
      await run(process.env.CRM_CHAT_FFMPEG, ['-v', 'error', '-i', join(dir, 'clip.mp4'), ...flags, join(dir, name)])
      made[name] = await readFile(join(dir, name))
    }
    return made
  } finally {
    await rm(dir, { recursive: true, force: true })
  }
}

const VIDEO = { kind: 'video', width: 360, height: 640, duration: CLIP_SECONDS }

/** Each link the scenarios name: its address, its files, and what its site says of them. */
const LINKS = {
  'a YouTube Short': {
    url: 'https://www.youtube.com/shorts/aaaaaaaaaaa',
    make: () => madeOf('a portrait video', {
      'v.mp4': ['-map', '0:v', '-c', 'copy', ...FRAGMENTS],
      'a.mp4': ['-map', '0:a', '-c', 'copy', ...FRAGMENTS, '-frag_duration', '5000000'],
    }),
    says: at => ({
      site: 'youTube',
      kind: 'video',
      items: [{ ...VIDEO, fileName: 'youtube-aaaaaaaaaaa.mp4', mime: 'video/mp4', source: { type: 'muxed', video: { url: at('v.mp4') }, audio: { url: at('a.mp4') } } }],
    }),
  },
  'an Instagram reel': {
    url: 'https://www.instagram.com/reel/aaaaaaaaaaa/',
    make: () => madeOf('a portrait video', { 'reel.mp4': ['-c', 'copy'] }),
    says: at => ({
      site: 'instagram',
      kind: 'video',
      items: [{ ...VIDEO, fileName: 'instagram-aaaaaaaaaaa.mp4', mime: 'video/mp4', source: { type: 'http', url: at('reel.mp4') } }],
    }),
  },
  'a YouTube Music song': {
    url: 'https://music.youtube.com/watch?v=aaaaaaaaaaa',
    make: () => madeOf('a portrait video', { 'song.m4a': ['-map', '0:a', '-c', 'copy', ...FRAGMENTS, '-frag_duration', '5000000'] }),
    says: at => ({
      site: 'youTubeMusic',
      kind: 'audio',
      title: 'A song',
      author: { name: 'A singer' },
      items: [{ kind: 'audio', duration: CLIP_SECONDS, fileName: 'youtube-music-aaaaaaaaaaa.m4a', mime: 'audio/mp4', source: { type: 'http', url: at('song.m4a') } }],
    }),
  },
}

export const LINK_NAMES = Object.keys(LINKS)

/** Serves `files`, whole and by ranges; answers its address and how to stop it. */
const serve = files =>
  new Promise((resolve, reject) => {
    const server = createServer((request, response) => {
      const bytes = files[request.url.slice(1)]
      if (bytes === undefined) return response.writeHead(404).end()
      const range = /^bytes=(\d+)-(\d*)$/u.exec(request.headers.range ?? '')
      if (range === null) return response.writeHead(200, { 'content-length': bytes.length }).end(bytes)
      const from = Number(range[1])
      const to = Math.min(range[2] === '' ? Infinity : Number(range[2]), bytes.length - 1)
      if (from > to) return response.writeHead(416, { 'content-range': `bytes */${bytes.length}` }).end()
      response.writeHead(206, { 'content-length': to - from + 1, 'content-range': `bytes ${from}-${to}/${bytes.length}` })
      return response.end(bytes.subarray(from, to + 1))
    })
    server.once('error', reject)
    server.listen(0, '127.0.0.1', () => {
      // It does not keep the runner alive.
      server.unref()
      resolve(name => `http://127.0.0.1:${server.address().port}/${name}`)
    })
  })

/** Puts a link's media in place in the mock's folder; answers the link. */
export const putLink = async (mockRoot, name) => {
  const link = LINKS[name]
  if (link === undefined) throw new Error(`no link ${JSON.stringify(name)}`)
  const at = await serve(await link.make())
  const record = { id: 'aaaaaaaaaaa', url: link.url, ...link.says(at) }
  await writeFile(join(mockRoot, 'links.json'), JSON.stringify({ [link.url]: record }))
  return link.url
}
