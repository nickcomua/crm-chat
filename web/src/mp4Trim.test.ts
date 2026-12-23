import { expect, test } from 'vitest'

import { nearestKey, readMovie, trimmed } from './mp4Trim'

// Made by ffmpeg: three seconds of its test picture, 32 by 32, with a key frame
// each second and frames shown in another order than decoded, and silence.
const SAMPLE = `\
AAAAIGZ0eXBpc29tAAACAGlzb21pc28yYXZjMW1wNDEAAAAIZnJlZQAAB/NtZGF0AAACmwYF//+X\
3EXpvebZSLeWLNgg2SPu73gyNjQgLSBjb3JlIDE2NSAtIEguMjY0L01QRUctNCBBVkMgY29kZWMg\
LSBDb3B5bGVmdCAyMDAzLTIwMjUgLSBodHRwOi8vd3d3LnZpZGVvbGFuLm9yZy94MjY0Lmh0bWwg\
LSBvcHRpb25zOiBjYWJhYz0xIHJlZj0zIGRlYmxvY2s9MTowOjAgYW5hbHlzZT0weDM6MHgxMTMg\
bWU9aGV4IHN1Ym1lPTcgcHN5PTEgcHN5X3JkPTEuMDA6MC4wMCBtaXhlZF9yZWY9MSBtZV9yYW5n\
ZT0xNiBjaHJvbWFfbWU9MSB0cmVsbGlzPTEgOHg4ZGN0PTEgY3FtPTAgZGVhZHpvbmU9MjEsMTEg\
ZmFzdF9wc2tpcD0xIGNocm9tYV9xcF9vZmZzZXQ9LTIgdGhyZWFkcz0xIGxvb2thaGVhZF90aHJl\
YWRzPTEgc2xpY2VkX3RocmVhZHM9MCBucj0wIGRlY2ltYXRlPTEgaW50ZXJsYWNlZD0wIGJsdXJh\
eV9jb21wYXQ9MCBjb25zdHJhaW5lZF9pbnRyYT0wIGJmcmFtZXM9MiBiX3B5cmFtaWQ9MiBiX2Fk\
YXB0PTEgYl9iaWFzPTAgZGlyZWN0PTEgd2VpZ2h0Yj0xIG9wZW5fZ29wPTAgd2VpZ2h0cD0yIGtl\
eWludD04IGtleWludF9taW49NSBzY2VuZWN1dD0wIGludHJhX3JlZnJlc2g9MCByY19sb29rYWhl\
YWQ9OCByYz1jcmYgbWJ0cmVlPTEgY3JmPTQwLjAgcWNvbXA9MC42MCBxcG1pbj0wIHFwbWF4PTY5\
IHFwc3RlcD00IGlwX3JhdGlvPTEuNDAgYXE9MToxLjAwAIAAAADNZYiEAJ/XXznCVYzJh/3NT7b0\
SOT+aIYRWONev6MXUVnWOqFyGHVgXgsN7YBwlEikXvo+AyEjKk/afikvNFJbO7NjUCswFgWim15s\
gGXEcCktbtyC5Pg+QvLvirAhQOKFEnRz0+K///pi5fTrEgjLw2gamfNY/RiaF/shL3FBvWpps6Ui\
5OQegzMZD24yt8BqYynmd5mR0NE+ez5D8sYn9E+rlQt/xBlYrBUyHdRliNTJ16YGLDeq0M+0WRYm\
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\
AAAAAExhdmY2My4xLjEwMg==\
`

const sample = () =>
  new File(
    [Uint8Array.from(atob(SAMPLE), letter => letter.charCodeAt(0))],
    'holiday.mov',
    { type: 'video/quicktime' },
  )

test('a part of a video is a video of its own, and the picked one is as it was', async () => {
  const file = sample()
  const before = new Uint8Array(await file.arrayBuffer())
  const movie = await readMovie(file)
  expect(movie.duration).toBeCloseTo(3)
  expect(movie.keys).toHaveLength(3)
  const part = await trimmed(file, 1.2, 2)
  expect(part.name).toBe('holiday.mp4')
  expect(part.type).toBe('video/mp4')
  expect(part.size).toBeLessThan(file.size)
  const made = await readMovie(part)
  // A frame or two of after the end stay: those before it are drawn from them.
  // The edit list ends the video before they show.
  expect(made.duration).toBeGreaterThanOrEqual(1)
  expect(made.duration).toBeLessThan(1.3)
  expect(made.tracks.map(track => track.kind)).toEqual(
    movie.tracks.map(track => track.kind),
  )
  // Its frames are the picked file's own.
  const bytes = async (from: File, offset: number, size: number) =>
    new Uint8Array(await from.slice(offset, offset + size).arrayBuffer())
  for (const [index, track] of made.tracks.entries()) {
    // From the key frame at 1 s on; the encoder's lead-in is not counted.
    const skipped =
      track.kind === 'vide'
        ? 8
        : (movie.tracks[index]?.samples ?? []).findIndex(
            each => each.time + each.lasts > 8000 + 1024,
          )
    for (const [number, sampled] of track.samples.entries()) {
      const all = movie.tracks[index]?.samples ?? []
      const own = all[number + skipped]
      expect(own?.size).toBe(sampled.size)
      expect(await bytes(part, sampled.offset, sampled.size)).toEqual(
        await bytes(file, own?.offset ?? 0, sampled.size),
      )
    }
  }
  expect(new Uint8Array(await file.arrayBuffer())).toEqual(before)
})

test('a part begins at the key frame nearest, with something left after it', () => {
  expect(nearestKey([0, 2, 4], 2.9)).toBe(2)
  expect(nearestKey([0, 2, 4], 3.1)).toBe(4)
  expect(nearestKey([0, 2, 4], 9, 3)).toBe(2)
})

test('what is no such video is refused, not made into something broken', async () => {
  for (const bytes of [
    '',
    'x',
    'RIFF1234WEBM',
    '\u0000\u0000\u0000\u0010ftyp',
  ]) {
    await expect(readMovie(new File([bytes], 'a.webm'))).rejects.toThrow(
      'cannot be trimmed',
    )
  }
  const whole = new Uint8Array(await sample().arrayBuffer())
  // Cut off anywhere, or its index spoiled: an error, never a hang.
  for (let cut = 100; cut < whole.length; cut += 997) {
    await readMovie(new File([whole.slice(0, cut)], 'a.mp4')).catch(
      () => undefined,
    )
    const spoiled = whole.slice()
    spoiled.fill(0xff, cut, cut + 4)
    await readMovie(new File([spoiled], 'a.mp4')).catch(() => undefined)
  }
})
