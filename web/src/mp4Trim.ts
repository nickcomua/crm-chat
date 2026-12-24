/**
 * A part of an MPEG-4 video as a file of its own (mediaEditor.ts), without
 * encoding anything anew: the frames wanted are copied and their index is
 * written again, so it is quick, loses nothing, and works in every shell. The
 * picked file is only read, a piece at a time.
 *
 * A part begins at a key frame: only from there can a video be shown, and
 * what is before it is to be gone from the file, not hidden in it. Only the
 * picture and the sound go along; a phone's other tracks and notes (where it
 * was taken) stay behind.
 *
 * The format is ISO/IEC 14496-12.
 */
import { t } from './words'

type Box = {
  readonly type: string
  // With its header.
  readonly start: number
  // Without.
  readonly body: number
  readonly end: number
}

const typeAt = (data: DataView, at: number): string =>
  String.fromCharCode(
    data.getUint8(at),
    data.getUint8(at + 1),
    data.getUint8(at + 2),
    data.getUint8(at + 3),
  )

class Unreadable extends Error {
  constructor() {
    super(t('This video cannot be trimmed here'))
  }
}

const boxesIn = (data: DataView, from: number, to: number): Array<Box> => {
  const boxes: Array<Box> = []
  let at = from
  while (at + 8 <= to) {
    const short = data.getUint32(at)
    const long = short === 1
    if (long && at + 16 > to) {
      throw new Unreadable()
    }
    const size = long
      ? Number(data.getBigUint64(at + 8))
      : short === 0
        ? to - at
        : short
    if (size < (long ? 16 : 8) || at + size > to) {
      throw new Unreadable()
    }
    boxes.push({
      type: typeAt(data, at + 4),
      start: at,
      body: at + (long ? 16 : 8),
      end: at + size,
    })
    at += size
  }
  return boxes
}

const one = (boxes: ReadonlyArray<Box>, type: string): Box => {
  const found = boxes.find(box => box.type === type)
  if (found === undefined) {
    throw new Unreadable()
  }
  return found
}

type Sample = {
  readonly offset: number
  readonly size: number
  // When it is decoded, and how much later it shows, in the track's units.
  readonly time: number
  readonly lasts: number
  readonly later: number
  readonly key: boolean
  // Which of the track's descriptions it needs, and its chunk in the file.
  readonly like: number
  readonly chunk: number
}

type Track = {
  readonly kind: 'vide' | 'soun'
  readonly box: Box
  readonly scale: number
  readonly samples: ReadonlyArray<Sample>
  // What of the track's time shows at 0, in seconds.
  readonly starts: number
}

export type Movie = {
  readonly moov: DataView
  readonly tracks: ReadonlyArray<Track>
  // The movie's units a second.
  readonly scale: number
  readonly duration: number
  /** When the video can begin, in seconds. */
  readonly keys: ReadonlyArray<number>
}

// An index larger than this is of no video a person sends.
const MOST_INDEX = 64 * 1024 * 1024
const MOST_SAMPLES = 5_000_000

const countAt = (data: DataView, box: Box, at: number, each: number) => {
  const count = data.getUint32(at)
  if (at + 4 + count * each > box.end || count > MOST_SAMPLES) {
    throw new Unreadable()
  }
  return count
}

const samplesOf = (
  data: DataView,
  table: ReadonlyArray<Box>,
): ReadonlyArray<Sample> => {
  const sizes = one(table, 'stsz')
  const same = data.getUint32(sizes.body + 4)
  const count =
    same === 0
      ? countAt(data, sizes, sizes.body + 8, 4)
      : data.getUint32(sizes.body + 8)
  if (count > MOST_SAMPLES) {
    throw new Unreadable()
  }
  const size = (index: number) =>
    same === 0 ? data.getUint32(sizes.body + 12 + index * 4) : same

  const lasts: Array<number> = []
  const times = one(table, 'stts')
  const runs = countAt(data, times, times.body + 4, 8)
  for (let run = 0; run < runs; run += 1) {
    const at = times.body + 8 + run * 8
    const many = Math.min(data.getUint32(at), count - lasts.length)
    for (let index = 0; index < many; index += 1) {
      lasts.push(data.getUint32(at + 4))
    }
  }

  const later: Array<number> = []
  const shifts = table.find(box => box.type === 'ctts')
  if (shifts !== undefined) {
    const parts = countAt(data, shifts, shifts.body + 4, 8)
    for (let part = 0; part < parts; part += 1) {
      const at = shifts.body + 8 + part * 8
      const many = Math.min(data.getUint32(at), count - later.length)
      for (let index = 0; index < many; index += 1) {
        // Signed in version 1; no writer means more than 2³¹ in version 0.
        later.push(data.getInt32(at + 4))
      }
    }
  }

  const keys = table.find(box => box.type === 'stss')
  const keyed = new Set<number>()
  if (keys !== undefined) {
    const many = countAt(data, keys, keys.body + 4, 4)
    for (let index = 0; index < many; index += 1) {
      keyed.add(data.getUint32(keys.body + 8 + index * 4) - 1)
    }
  }

  const wide = table.find(box => box.type === 'co64')
  const chunks = wide ?? one(table, 'stco')
  const chunkCount = countAt(
    data,
    chunks,
    chunks.body + 4,
    wide === undefined ? 4 : 8,
  )
  const chunkAt = (index: number) =>
    wide === undefined
      ? data.getUint32(chunks.body + 8 + index * 4)
      : Number(data.getBigUint64(chunks.body + 8 + index * 8))
  const groups = one(table, 'stsc')
  const groupCount = countAt(data, groups, groups.body + 4, 12)

  const samples: Array<Sample> = []
  let time = 0
  for (let group = 0; group < groupCount; group += 1) {
    const at = groups.body + 8 + group * 12
    const first = data.getUint32(at) - 1
    const each = data.getUint32(at + 4)
    const like = data.getUint32(at + 8)
    const after =
      group + 1 < groupCount ? data.getUint32(at + 12) - 1 : chunkCount
    for (let chunk = first; chunk < Math.min(after, chunkCount); chunk += 1) {
      let offset = chunkAt(chunk)
      for (let index = 0; index < each && samples.length < count; index += 1) {
        const number = samples.length
        samples.push({
          offset,
          size: size(number),
          time,
          lasts: lasts[number] ?? 0,
          later: later[number] ?? 0,
          key: keys === undefined || keyed.has(number),
          like,
          chunk,
        })
        offset += size(number)
        time += lasts[number] ?? 0
      }
    }
  }
  if (samples.length !== count) {
    throw new Unreadable()
  }
  return samples
}

/** What of a track's time shows first, from its edit list, in seconds. */
const startOf = (
  data: DataView,
  trak: ReadonlyArray<Box>,
  movieScale: number,
  scale: number,
): number => {
  const edits = trak.find(box => box.type === 'edts')
  const list =
    edits === undefined
      ? undefined
      : boxesIn(data, edits.body, edits.end).find(box => box.type === 'elst')
  if (list === undefined) {
    return 0
  }
  const long = data.getUint8(list.body) === 1
  const each = long ? 20 : 12
  const count = countAt(data, list, list.body + 4, each)
  let empty = 0
  for (let index = 0; index < count; index += 1) {
    const at = list.body + 8 + index * each
    const lasts = long ? Number(data.getBigUint64(at)) : data.getUint32(at)
    const from = long ? Number(data.getBigInt64(at + 8)) : data.getInt32(at + 4)
    if (from >= 0) {
      return from / scale - empty
    }
    // Nothing shows for a while.
    empty += lasts / movieScale
  }
  return 0
}

/** When a sample shows, in seconds. */
const shows = (track: Track, sample: Sample): number =>
  (sample.time + sample.later) / track.scale - track.starts

/** Reads a video's index; throws for one this cannot take a part of. */
export const readMovie = async (file: Blob): Promise<Movie> => {
  let at = 0
  let index: DataView | undefined
  while (at + 8 <= file.size && index === undefined) {
    const head = new DataView(await file.slice(at, at + 16).arrayBuffer())
    const short = head.getUint32(0)
    const size =
      short === 1 && head.byteLength === 16
        ? Number(head.getBigUint64(8))
        : short === 0
          ? file.size - at
          : short
    if (size < 8) {
      throw new Unreadable()
    }
    const type = typeAt(head, 4)
    if (at === 0 && type !== 'ftyp' && type !== 'wide' && type !== 'mdat') {
      throw new Unreadable()
    }
    if (type === 'moov') {
      if (size > MOST_INDEX) {
        throw new Unreadable()
      }
      index = new DataView(await file.slice(at, at + size).arrayBuffer())
    }
    at += size
  }
  if (index === undefined) {
    throw new Unreadable()
  }
  const moov = index
  const all = boxesIn(
    moov,
    one(boxesIn(moov, 0, moov.byteLength), 'moov').body,
    moov.byteLength,
  )
  // Written while it was recorded, its frames are indexed elsewhere.
  if (all.some(box => box.type === 'mvex')) {
    throw new Unreadable()
  }
  const header = one(all, 'mvhd')
  const long = moov.getUint8(header.body) === 1
  const scale = moov.getUint32(header.body + (long ? 20 : 12))
  if (scale === 0) {
    throw new Unreadable()
  }
  const tracks = all
    .filter(box => box.type === 'trak')
    .flatMap((box): ReadonlyArray<Track> => {
      const trak = boxesIn(moov, box.body, box.end)
      const media = one(trak, 'mdia')
      const mdia = boxesIn(moov, media.body, media.end)
      const kind = typeAt(moov, one(mdia, 'hdlr').body + 8)
      if (kind !== 'vide' && kind !== 'soun') {
        return []
      }
      const mdhd = one(mdia, 'mdhd')
      const own = moov.getUint32(
        mdhd.body + (moov.getUint8(mdhd.body) === 1 ? 20 : 12),
      )
      const information = one(mdia, 'minf')
      const minf = boxesIn(moov, information.body, information.end)
      const table = one(minf, 'stbl')
      const samples = samplesOf(moov, boxesIn(moov, table.body, table.end))
      if (own === 0) {
        throw new Unreadable()
      }
      return samples.length === 0
        ? []
        : [
            {
              kind,
              box,
              scale: own,
              samples,
              starts: startOf(moov, trak, scale, own),
            },
          ]
    })
  const video = tracks.find(track => track.kind === 'vide')
  if (
    video === undefined ||
    tracks.filter(track => track.kind === 'vide').length > 1
  ) {
    throw new Unreadable()
  }
  const ends = video.samples.map(
    sample => shows(video, sample) + sample.lasts / video.scale,
  )
  return {
    moov,
    tracks,
    scale,
    duration: ends.reduce((most, end) => Math.max(most, end), 0),
    keys: video.samples
      .filter(sample => sample.key)
      .map(sample => Math.max(0, shows(video, sample))),
  }
}

/** The key frame nearest to `time` that leaves something before `to`. */
export const nearestKey = (
  keys: ReadonlyArray<number>,
  time: number,
  to = Infinity,
): number =>
  keys
    .filter(key => key < to)
    .reduce(
      (best, key) =>
        Math.abs(key - time) < Math.abs(best - time) ? key : best,
      keys[0] ?? 0,
    )

// Writing

const bytesOf = (values: ReadonlyArray<number>): Uint8Array<ArrayBuffer> => {
  const data = new DataView(new ArrayBuffer(values.length * 4))
  values.forEach((value, index) => data.setInt32(index * 4, value | 0))
  return new Uint8Array(data.buffer)
}

const boxOf = (
  type: string,
  ...parts: ReadonlyArray<Uint8Array>
): Uint8Array<ArrayBuffer> => {
  const size = parts.reduce((sum, part) => sum + part.length, 8)
  const made = new Uint8Array(size)
  new DataView(made.buffer).setUint32(0, size)
  for (let index = 0; index < 4; index += 1) {
    made[4 + index] = type.charCodeAt(index)
  }
  let at = 8
  for (const part of parts) {
    made.set(part, at)
    at += part.length
  }
  return made
}

/** Equal values one after another, each run as `[how many, value]`. */
const runsOf = (values: ReadonlyArray<number>): ReadonlyArray<number> => {
  const runs: Array<number> = []
  for (const value of values) {
    if (runs.length > 0 && runs.at(-1) === value) {
      runs[runs.length - 2] = (runs.at(-2) ?? 0) + 1
    } else {
      runs.push(1, value)
    }
  }
  return runs
}

const copyOf = (data: DataView, box: Box): Uint8Array<ArrayBuffer> =>
  new Uint8Array(data.buffer, data.byteOffset, data.byteLength).slice(
    box.start,
    box.end,
  )

/** A header box with its duration set; `at`: where it is, by version. */
const lasting = (
  data: DataView,
  box: Box,
  duration: number,
  at: { readonly short: number; readonly long: number },
): Uint8Array<ArrayBuffer> => {
  const made = copyOf(data, box)
  const view = new DataView(made.buffer)
  const body = box.body - box.start
  if (view.getUint8(body) === 1) {
    view.setBigUint64(body + at.long, BigInt(duration))
  } else {
    view.setUint32(body + at.short, duration)
  }
  return made
}

type Part = {
  readonly track: Track
  readonly samples: ReadonlyArray<Sample>
  // What of its own time shows first, in its units.
  readonly shown: number
}

type Chunk = {
  readonly part: Part
  readonly from: number
  readonly size: number
  readonly count: number
  readonly like: number
}

/** The samples of a part, as they lie together in the picked file. */
const chunksOf = (part: Part): ReadonlyArray<Chunk> => {
  const chunks: Array<Chunk> = []
  let last = -1
  for (const sample of part.samples) {
    const open = chunks.at(-1)
    if (open !== undefined && sample.chunk === last) {
      chunks[chunks.length - 1] = {
        ...open,
        size: open.size + sample.size,
        count: open.count + 1,
      }
    } else {
      chunks.push({
        part,
        from: sample.offset,
        size: sample.size,
        count: 1,
        like: sample.like,
      })
      last = sample.chunk
    }
  }
  return chunks
}

const trackBox = (
  movie: Movie,
  part: Part,
  chunks: ReadonlyArray<Chunk>,
  offsets: ReadonlyArray<number>,
  lasts: number,
): Uint8Array<ArrayBuffer> => {
  const { moov } = movie
  const { track, samples } = part
  const trak = boxesIn(moov, track.box.body, track.box.end)
  const media = one(trak, 'mdia')
  const mdia = boxesIn(moov, media.body, media.end)
  const information = one(mdia, 'minf')
  const minf = boxesIn(moov, information.body, information.end)
  const table = one(minf, 'stbl')
  const stbl = boxesIn(moov, table.body, table.end)
  const later = samples.map(sample => sample.later)
  const keys = samples.flatMap((sample, index) =>
    sample.key ? [index + 1] : [],
  )
  const durations = runsOf(samples.map(sample => sample.lasts))
  const shifts = runsOf(later)
  const shown = Math.round(lasts * movie.scale)
  const own = samples.reduce((sum, sample) => sum + sample.lasts, 0)
  return boxOf(
    'trak',
    lasting(moov, one(trak, 'tkhd'), shown, { short: 20, long: 28 }),
    boxOf(
      'edts',
      boxOf('elst', bytesOf([0, 1, shown, Math.max(0, part.shown), 0x10000])),
    ),
    boxOf(
      'mdia',
      lasting(moov, one(mdia, 'mdhd'), own, { short: 16, long: 24 }),
      copyOf(moov, one(mdia, 'hdlr')),
      boxOf(
        'minf',
        ...minf
          .filter(box => box.type !== 'stbl')
          .map(box => copyOf(moov, box)),
        boxOf(
          'stbl',
          copyOf(moov, one(stbl, 'stsd')),
          boxOf('stts', bytesOf([0, durations.length / 2, ...durations])),
          ...(later.some(value => value !== 0)
            ? [
                boxOf(
                  'ctts',
                  // Version 1: some may show sooner.
                  bytesOf([0x1000000, shifts.length / 2, ...shifts]),
                ),
              ]
            : []),
          ...(keys.length === samples.length
            ? []
            : [boxOf('stss', bytesOf([0, keys.length, ...keys]))]),
          boxOf(
            'stsc',
            bytesOf([
              0,
              chunks.length,
              ...chunks.flatMap((chunk, index) => [
                index + 1,
                chunk.count,
                chunk.like,
              ]),
            ]),
          ),
          boxOf(
            'stsz',
            bytesOf([0, 0, samples.length, ...samples.map(each => each.size)]),
          ),
          boxOf('stco', bytesOf([0, offsets.length, ...offsets])),
        ),
      ),
    ),
  )
}

/**
 * The part of `file` from the key frame nearest to `from` until `to`, in
 * seconds. The pieces are taken from the file as they are needed.
 */
export const trimmed = async (
  file: File,
  from: number,
  to: number,
): Promise<File> => {
  const movie = await readMovie(file)
  const start = nearestKey(movie.keys, from, to)
  const parts = movie.tracks.flatMap((track): ReadonlyArray<Part> => {
    const first =
      track.kind === 'vide'
        ? track.samples.findIndex(
            sample => sample.key && shows(track, sample) >= start - 1e-6,
          )
        : track.samples.findIndex(
            sample => shows(track, sample) + sample.lasts / track.scale > start,
          )
    if (first < 0) {
      return []
    }
    const kept: Array<Sample> = []
    for (const sample of track.samples.slice(first)) {
      // In the order they are decoded: one shown sooner comes after one
      // shown later, and neither goes without the other.
      if (sample.time / track.scale - track.starts >= to) {
        break
      }
      kept.push(sample)
    }
    const head = kept[0]
    return head === undefined
      ? []
      : [
          {
            track,
            samples: kept,
            shown: Math.round((start + track.starts) * track.scale) - head.time,
          },
        ]
  })
  if (!parts.some(part => part.track.kind === 'vide')) {
    throw new Unreadable()
  }
  const chunks = [...parts.flatMap(part => chunksOf(part))].sort(
    (a, b) => a.from - b.from,
  )
  const lasts = Math.min(to, movie.duration) - start
  const all = boxesIn(movie.moov, 8, movie.moov.byteLength)
  const header = lasting(
    movie.moov,
    one(all, 'mvhd'),
    Math.round(lasts * movie.scale),
    { short: 16, long: 24 },
  )
  const type = boxOf(
    'ftyp',
    new TextEncoder().encode('isom\u0000\u0000\u0002\u0000isomiso2mp41'),
  )
  const index = (dataAt: number): Uint8Array<ArrayBuffer> => {
    let at = dataAt
    const places = chunks.map(chunk => {
      const place = at
      at += chunk.size
      return place
    })
    return boxOf(
      'moov',
      header,
      ...parts.map(part => {
        const mine = chunks.flatMap((chunk, number) =>
          chunk.part === part ? [{ chunk, place: places[number] ?? 0 }] : [],
        )
        return trackBox(
          movie,
          part,
          mine.map(each => each.chunk),
          mine.map(each => each.place),
          lasts,
        )
      }),
    )
  }
  const size = chunks.reduce((sum, chunk) => sum + chunk.size, 0)
  // Its places take four bytes each, whatever they are.
  const dataAt = type.length + index(0).length + 8
  if (dataAt + size > 0xffffffff) {
    throw new Unreadable()
  }
  const head = boxOf('mdat')
  new DataView(head.buffer).setUint32(0, size + 8)
  const name = file.name.replace(/\.[^.]*$/, '')
  return new File(
    [
      type,
      index(dataAt),
      head,
      ...chunks.map(chunk => file.slice(chunk.from, chunk.from + chunk.size)),
    ],
    `${name}.mp4`,
    { type: 'video/mp4' },
  )
}
