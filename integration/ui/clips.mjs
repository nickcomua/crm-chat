// Videos as people and channels post them, for the player's scenarios. The
// mock's own sample is 12 KB, which hides what a real file does to a player:
// WebKitGTK reads past 2 MiB another way, and so do players when the file's
// index (`moov`) comes last or it has no sound.
//
// Each clip but the GIF is CLIP_SECONDS long (enough for a slow machine to
// look at the picture between two seeks before the clip ends) and tells its time by its colour, so a check
// can see that the right picture is painted, not only that a clock runs: the
// top half is red for the first half of the clip and blue after it. The
// bottom half is noise, for the size.
import { execFile } from 'node:child_process'
import { mkdtemp, readFile, rm } from 'node:fs/promises'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { promisify } from 'node:util'

const run = promisify(execFile)

export const CLIP_SECONDS = 60

/** How each clip is made: what the scenarios call it, and ffmpeg's part of it. */
const SHAPES = {
  'a long video with sound': { mb: 3, flags: ['-movflags', '+faststart'] },
  'a long video with its index last': { mb: 3 },
  'a long video without sound': { mb: 3, silent: true, flags: ['-movflags', '+faststart'] },
  'a portrait video': { mb: 3, size: '360x640' },
  'a very small video': { mb: 0.5, size: '96x96', flags: ['-movflags', '+faststart'] },
  'a video of an unknown format': { mb: 3, unknown: true },
  'a short GIF': { mb: 0.2, seconds: 2, size: '480x270', silent: true, flags: ['-movflags', '+faststart'] },
}

export const CLIPS = Object.keys(SHAPES)

/** The colour (RGB) of a clip's top half at `time`. */
export const colourAt = time => (time < CLIP_SECONDS / 2 ? [255, 0, 0] : [0, 0, 255])

/** The bytes of a clip, by its name above. */
export const clip = async name => {
  const shape = SHAPES[name]
  if (shape === undefined) throw new Error(`no clip ${JSON.stringify(name)}`)
  const ffmpeg = process.env.CRM_CHAT_FFMPEG
  if (ffmpeg === undefined || ffmpeg === '') throw new Error('CRM_CHAT_FFMPEG is not set')
  const seconds = shape.seconds ?? CLIP_SECONDS
  const half = seconds / 2
  const top = (colour, when) => `drawbox=x=0:y=0:w=iw:h=ih/2:color=${colour}:t=fill:enable='${when}'`
  const rate = `${Math.round((shape.mb * 8 * 1024) / seconds)}k`
  const dir = await mkdtemp(join(tmpdir(), 'crm-clip-'))
  try {
    const path = join(dir, 'clip.mp4')
    await run(ffmpeg, [
      '-v', 'error',
      '-f', 'lavfi', '-i', `testsrc2=s=${shape.size ?? '640x360'}:r=25:d=${seconds}`,
      ...(shape.silent ? [] : ['-f', 'lavfi', '-i', `sine=d=${seconds}`, '-c:a', 'aac']),
      '-vf', `noise=alls=60:allf=t,${top('red', `lt(t,${half})`)},${top('blue', `gte(t,${half})`)}`,
      '-c:v', 'libx264', '-preset', 'superfast', '-profile:v', 'high', '-pix_fmt', 'yuv420p',
      '-b:v', rate, '-minrate', rate, '-maxrate', rate, '-bufsize', rate,
      ...(shape.flags ?? []),
      path,
    ])
    const bytes = await readFile(path)
    if (shape.unknown) {
      // A whole MP4 whose pictures and sound are in formats nothing decodes.
      // Chromium looks past the names, at their settings and at the frames.
      for (const known of ['avc1', 'avcC', 'mp4a', 'esds']) {
        const at = bytes.lastIndexOf(known)
        bytes.write('zzzz', at, 'latin1')
      }
      const frames = bytes.indexOf('mdat')
      bytes.fill(0x5a, frames + 4, frames - 4 + bytes.readUInt32BE(frames - 4))
    }
    return bytes
  } finally {
    await rm(dir, { recursive: true, force: true })
  }
}
