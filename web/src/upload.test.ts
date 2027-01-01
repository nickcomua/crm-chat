import { afterEach, describe, expect, test, vi } from 'vitest'

// Imported once, here: a cold import inside a test could take longer than
// the test's 5 s when every file loads at once (the Nix check).
import { sendAlbum } from './telegram'
import { PIECE_BYTES, inOrder, streamFile, withinAfter } from './upload'

const { wasmInvoke } = vi.hoisted(() => ({ wasmInvoke: vi.fn() }))

vi.mock('./telegramWasm', () => ({ wasmInvoke }))

afterEach(() => {
  wasmInvoke.mockReset()
})

type Call = { command: string; args: Record<string, unknown> }

/**
 * A client that keeps parts as the Rust one does (crates/telegram/src/
 * parts.rs): pieces in order, at the part's length.
 */
const fakeClient = (fail?: (call: Call) => boolean) => {
  const calls: Array<Call> = []
  const parts = new Map<string, string>()
  let next = 0
  const invoke = (
    command: string,
    args: Record<string, unknown> = {},
  ): Promise<unknown> => {
    calls.push({ command, args })
    if (fail?.({ command, args }) === true) {
      return Promise.reject(new Error('FILE_INVALID'))
    }
    // streamFile names commands without a network; the adapter sends them
    // as the account's network's (`telegram_upload_part`).
    const name = command.replace(/^telegram_/, '')
    if (name === 'upload_abort') {
      parts.delete(String(args['part']))
      return Promise.resolve(null)
    }
    if (name !== 'upload_part') {
      return Promise.resolve(null)
    }
    const bytes = atob(String(args['data']))
    const named = args['part']
    if (named === undefined) {
      next += 1
      parts.set(`part-${next}`, bytes)
      return Promise.resolve(`part-${next}`)
    }
    const sofar = parts.get(String(named))
    if (sofar === undefined || sofar.length !== args['offset']) {
      return Promise.reject(new Error('FILE_INVALID'))
    }
    parts.set(String(named), sofar + bytes)
    return Promise.resolve(named)
  }
  return { calls, parts, invoke }
}

const pieces = (calls: ReadonlyArray<Call>) =>
  calls.filter(call => call.command === 'upload_part')

describe('streaming a file to the client', () => {
  test('a big file goes in pieces, in order, and arrives whole', async () => {
    const client = fakeClient()
    const file = new File(['0123456789'], 'digits.txt', { type: 'text/plain' })
    const part = await streamFile(client.invoke, 'acct', file, 4)
    expect(part).toBe('part-1')
    expect(client.parts.get('part-1')).toBe('0123456789')
    // The first piece starts the part; the rest name it. No piece carries
    // more than its share of the file.
    expect(pieces(client.calls).map(call => call.args)).toEqual([
      { id: 'acct', offset: 0, data: btoa('0123') },
      { id: 'acct', part: 'part-1', offset: 4, data: btoa('4567') },
      { id: 'acct', part: 'part-1', offset: 8, data: btoa('89') },
    ])
  })

  test('a small file is one piece, and so is an empty one', async () => {
    const client = fakeClient()
    const small = new File(['hello'], 'hi.txt')
    await expect(streamFile(client.invoke, 'acct', small)).resolves.toBe(
      'part-1',
    )
    await expect(
      streamFile(client.invoke, 'acct', new File([], 'empty.txt')),
    ).resolves.toBe('part-2')
    expect(pieces(client.calls).map(call => call.args)).toEqual([
      { id: 'acct', offset: 0, data: btoa('hello') },
      { id: 'acct', offset: 0, data: '' },
    ])
    expect(PIECE_BYTES).toBe(2 * 1024 * 1024)
  })

  test('a piece that fails removes the part and passes the error on', async () => {
    const client = fakeClient(
      call => call.command === 'upload_part' && call.args['offset'] === 4,
    )
    const file = new File(['0123456789'], 'digits.txt')
    await expect(streamFile(client.invoke, 'acct', file, 4)).rejects.toThrow(
      'FILE_INVALID',
    )
    expect(client.calls.at(-1)).toEqual({
      command: 'upload_abort',
      args: { id: 'acct', part: 'part-1' },
    })
    expect(client.parts.size).toBe(0)
  })

  test('the Linux app gets the pieces as their bytes', async () => {
    const client = fakeClient()
    const got: Array<string> = []
    const file = new File(['0123456789'], 'digits.txt')
    const part = await streamFile(
      client.invoke,
      'acct',
      file,
      4,
      (bytes, offset, named) => {
        got.push(`${named}@${offset}:${new TextDecoder().decode(bytes)}`)
        return Promise.resolve('part-9')
      },
    )
    expect(part).toBe('part-9')
    expect(got).toEqual(['undefined@0:0123', 'part-9@4:4567', 'part-9@8:89'])
    expect(client.calls).toEqual([])
  })

  test('files stream one after another, never side by side', async () => {
    const client = fakeClient()
    const first = new File(['aaaaaaaa'], 'a.txt')
    const second = new File(['bbbbbbbb'], 'b.txt')
    await Promise.all([
      streamFile(client.invoke, 'acct', first, 2),
      streamFile(client.invoke, 'acct', second, 2),
    ])
    const order = pieces(client.calls).map(call =>
      atob(String(call.args['data'])),
    )
    expect(order).toEqual(['aa', 'aa', 'aa', 'aa', 'bb', 'bb', 'bb', 'bb'])
    expect(client.parts.get('part-1')).toBe('aaaaaaaa')
    expect(client.parts.get('part-2')).toBe('bbbbbbbb')
  })
})

describe('sending streamed files', () => {
  test('an album whose file cannot be streamed drops the other parts', async () => {
    const client = fakeClient(
      call =>
        call.command === 'telegram_upload_part' &&
        atob(String(call.args['data'])) === 'broken',
    )
    wasmInvoke.mockImplementation(client.invoke)
    const files = [
      new File(['fine'], 'one.txt', { type: 'text/plain' }),
      new File(['broken'], 'two.txt', { type: 'text/plain' }),
    ]
    await expect(sendAlbum('acct', 'acct:7', files, '')).rejects.toThrow(
      'FILE_INVALID',
    )
    expect(client.calls.map(call => call.command)).not.toContain(
      'telegram_send_album',
    )
    expect(client.calls).toContainEqual({
      command: 'telegram_upload_abort',
      args: { id: 'acct', part: 'part-1' },
    })
    expect(client.parts.size).toBe(0)
  })

  test('an album names each file by its part', async () => {
    const client = fakeClient()
    wasmInvoke.mockImplementation(client.invoke)
    const files = [
      new File(['one'], 'one.txt', { type: 'text/plain' }),
      new File(['two'], 'two.txt', { type: 'text/plain' }),
    ]
    await sendAlbum('acct', 'acct:7', files, 'both')
    const album = client.calls.find(
      call => call.command === 'telegram_send_album',
    )
    expect(album?.args['uploads']).toMatchObject([
      { name: 'one.txt', part: 'part-1', caption: 'both' },
      { name: 'two.txt', part: 'part-2', caption: '' },
    ])
    expect(client.parts.get('part-1')).toBe('one')
    expect(client.parts.get('part-2')).toBe('two')
  })
})

describe('files picked together', () => {
  test('go out in the order they were picked, whichever is ready first', async () => {
    const sent: Array<string> = []
    const ready: Array<() => void> = []
    const file = (name: string) =>
      inOrder(
        'order',
        new Promise<string>(resolve => {
          ready.push(() => resolve(name))
        }),
        prepared => {
          sent.push(prepared)
          return Promise.resolve(prepared)
        },
      )
    const all = [file('a'), file('b'), file('c')]
    ready[2]?.()
    ready[1]?.()
    await Promise.resolve()
    expect(sent).toEqual([])
    ready[0]?.()
    await Promise.all(all)
    expect(sent).toEqual(['a', 'b', 'c'])
  })

  test('one that fails holds up none after it', async () => {
    const first = inOrder(
      'failing',
      Promise.reject<string>(new Error('unreadable')),
      name => Promise.resolve(name),
    )
    const second = inOrder('failing', Promise.resolve('b'), name =>
      Promise.resolve(name),
    )
    await expect(first).rejects.toThrow('unreadable')
    await expect(second).resolves.toBe('b')
  })
})

describe('withinAfter', () => {
  const later = <A>(ms: number, value: A) =>
    new Promise<A>(resolve => setTimeout(resolve, ms, value))

  test('counts the seconds from the end of the upload', async () => {
    vi.useFakeTimers()
    try {
      // The upload takes 8 s, the still 10: within 5 s of the upload's end.
      const still = withinAfter(
        later(8_000, 'part'),
        5_000,
        later(10_000, 'still'),
        '',
      )
      // One that never comes holds the message back only that long.
      const none = withinAfter(
        later(8_000, 'part'),
        5_000,
        new Promise<string>(() => undefined),
        '',
      )
      await vi.advanceTimersByTimeAsync(10_000)
      await expect(still).resolves.toBe('still')
      await vi.advanceTimersByTimeAsync(3_000)
      await expect(none).resolves.toBe('')
      // A failed upload is the send's to report.
      const failed = withinAfter(
        Promise.reject(new Error('no')),
        1_000,
        new Promise<string>(() => undefined),
        'x',
      )
      await vi.advanceTimersByTimeAsync(1_000)
      await expect(failed).resolves.toBe('x')
    } finally {
      vi.useRealTimers()
    }
  })
})
