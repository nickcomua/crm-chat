import { afterEach, describe, expect, test, vi } from 'vitest'

import { clockTime } from './chatFace'
import { desktopFailure } from './telegram'

// The TDLib protocol (login phases, chats, history) lives in Rust,
// crates/telegram, and is tested there. Both shells reach it through the
// same commands; these tests pin that command layer.

const { wasmInvoke } = vi.hoisted(() => ({ wasmInvoke: vi.fn() }))

vi.mock('./telegramWasm', () => ({ wasmInvoke }))

afterEach(() => {
  Reflect.deleteProperty(globalThis, '__TAURI_INTERNALS__')
  wasmInvoke.mockReset()
})

type Call = { command: string; args: Record<string, unknown> | undefined }

const respond = (command: string): unknown =>
  command === 'telegram_begin_login' || command === 'telegram_poll'
    ? { _tag: 'Code', id: 'acct' }
    : command === 'telegram_send_message'
      ? { id: '9', text: 'hi', outgoing: true, date: 0 }
      : command === 'telegram_set_draft'
        ? null
        : []

const runCommands = async (): Promise<void> => {
  const {
    beginLogin,
    loadMessages,
    pollAccount,
    restoreAccounts,
    saveDraft,
    sendMessage,
  } = await import('./telegram')
  await beginLogin('acct', 123, 'hash', '+100', false)
  await restoreAccounts(123, 'hash')
  await loadMessages('acct', '7')
  await sendMessage('acct', '7', 'hi')
  await saveDraft('acct', '7', 'later')
  await pollAccount('acct')
}

const expectedCalls: Array<Call> = [
  {
    command: 'telegram_begin_login',
    args: {
      id: 'acct',
      phone: '+100',
      qr: false,
      apiId: '123',
      apiHash: 'hash',
    },
  },
  { command: 'telegram_restore', args: { apiId: '123', apiHash: 'hash' } },
  { command: 'telegram_messages', args: { id: 'acct', chatId: '7' } },
  {
    command: 'telegram_send_message',
    args: { id: 'acct', chatId: '7', text: 'hi' },
  },
  {
    command: 'telegram_set_draft',
    args: { id: 'acct', chatId: '7', text: 'later' },
  },
  { command: 'telegram_poll', args: { id: 'acct' } },
]

describe('Telegram commands', () => {
  test('desktop commands use Tauri camelCase argument names', async () => {
    const calls: Array<Call> = []
    Reflect.set(globalThis, '__TAURI_INTERNALS__', {
      invoke: (command: string, args?: Record<string, unknown>) => {
        calls.push({ command, args })
        return Promise.resolve(respond(command))
      },
    })
    await runCommands()
    expect(calls).toEqual(expectedCalls)
    expect(wasmInvoke).not.toHaveBeenCalled()
  })

  test('the browser sends the same commands to the wasm client', async () => {
    const calls: Array<Call> = []
    wasmInvoke.mockImplementation(
      (command: string, args?: Record<string, unknown>) => {
        calls.push({ command, args })
        return Promise.resolve(respond(command))
      },
    )
    await runCommands()
    expect(calls).toEqual(expectedCalls)
  })

  test('Authorized matches the Rust account shape and carries chat previews', async () => {
    const rustStep = {
      _tag: 'Authorized',
      account: {
        id: 'acct',
        title: 'Ada',
        chats: [{ id: 'acct:7', title: 'Ada', kind: 'Dialog' as const }],
      },
    }
    const previews = [
      {
        id: 'acct:7',
        text: 'see you',
        date: 0,
        unread: 2,
        receipt: 'read',
        draft: 'call me',
      },
      { id: 'acct:8', text: 42 },
    ]
    wasmInvoke.mockImplementation((command: string) =>
      Promise.resolve(
        command === 'telegram_chat_previews' ? previews : rustStep,
      ),
    )
    const { pollAccount } = await import('./telegram')
    await expect(pollAccount('acct')).resolves.toEqual({
      _tag: 'Authorized',
      account: rustStep.account,
      faces: [
        {
          id: 'acct:7',
          time: '',
          preview: 'see you',
          unread: 2,
          receipt: 'read',
          lines: [],
          draft: 'call me',
        },
      ],
    })
    expect(wasmInvoke).toHaveBeenLastCalledWith('telegram_chat_previews', {
      id: 'acct',
    })
  })

  test('a QR step renders the login link as an image', async () => {
    wasmInvoke.mockResolvedValue({
      _tag: 'Qr',
      id: 'acct',
      link: 'tg://login?token=abc',
    })
    const { beginLogin } = await import('./telegram')
    const step = await beginLogin('acct', 1, 'hash', '', true)
    expect(step._tag).toBe('Qr')
    expect(step._tag === 'Qr' && step.image.startsWith('data:image/png')).toBe(
      true,
    )
  })

  test('a rejected command keeps the Rust error string', async () => {
    wasmInvoke.mockRejectedValue('PHONE_NUMBER_INVALID')
    const { beginLogin } = await import('./telegram')
    const error = await beginLogin('acct', 1, 'hash', 'x', false).catch(
      (failure: unknown) => failure,
    )
    expect(desktopFailure(error)).toBe(
      'Enter your phone number with its country code.',
    )
  })

  test('shows the desktop error string instead of a generic failure', () => {
    expect(desktopFailure('TDLib: database is locked')).toBe(
      'TDLib: database is locked',
    )
    expect(desktopFailure(new Error('PHONE_CODE_INVALID'))).toBe(
      'The code is incorrect. Try again.',
    )
    expect(desktopFailure({})).toBe(
      'Telegram could not complete the request. Retry or cancel and start again.',
    )
  })

  test('clockTime formats local hours and minutes', () => {
    expect(clockTime(0)).toBe('')
    expect(clockTime(1_700_000_000)).toMatch(/^\d{2}:\d{2}$/)
  })
})

describe('real-time updates and media', () => {
  const photo = {
    kind: 'photo',
    fileId: 2,
    thumbFileId: 1,
    mini: 'AAAA',
    width: 1280,
    height: 853,
    duration: 0,
    name: '',
    mime: 'image/jpeg',
    size: 900,
    caption: 'sunset',
    secret: true,
    spoiler: false,
  }

  test('Rust live events decode into the page shapes', async () => {
    wasmInvoke.mockResolvedValue([
      {
        _tag: 'Message',
        chatId: 'acct:7',
        message: {
          id: '5',
          text: 'sunset',
          outgoing: false,
          date: 0,
          media: photo,
        },
      },
      { _tag: 'Deleted', chatId: 'acct:7', messageIds: ['4'] },
      {
        _tag: 'Status',
        chatId: 'acct:7',
        status: { _tag: 'Offline', wasOnline: 100 },
      },
      {
        _tag: 'Preview',
        preview: {
          id: 'acct:7',
          text: 'Photo',
          date: 50,
          unread: 1,
          receipt: 'none',
          draft: '',
          photo: 9,
        },
      },
      { _tag: 'Something new', chatId: 'acct:7' },
    ])
    const { liveUpdates } = await import('./telegram')
    const events = await liveUpdates('acct')
    expect(wasmInvoke).toHaveBeenCalledWith('telegram_updates', { id: 'acct' })
    expect(events.map(event => event._tag)).toEqual([
      'NewLine',
      'Deleted',
      'Status',
      'Preview',
    ])
    const [message, , status, preview] = events
    // A media message's text is its caption, and the media rides along.
    expect(message).toMatchObject({
      chatId: 'acct:7',
      line: { id: '5', text: 'sunset', mine: false, media: photo },
    })
    expect(status).toMatchObject({
      presence: { _tag: 'Offline', wasOnline: 100 },
    })
    expect(preview).toMatchObject({
      face: { id: 'acct:7', date: 50, photo: 9 },
    })
  })

  test('files arrive as base64 and become object URLs of the given type', async () => {
    wasmInvoke.mockResolvedValue(btoa('hello'))
    const created: Array<Blob> = []
    const createObjectURL = vi
      .spyOn(URL, 'createObjectURL')
      .mockImplementation(blob => {
        created.push(blob instanceof Blob ? blob : new Blob())
        return 'blob:file'
      })
    const { fileUrl } = await import('./telegram')
    await expect(fileUrl('acct', 2, 'image/jpeg')).resolves.toBe('blob:file')
    expect(wasmInvoke).toHaveBeenCalledWith('telegram_file', {
      id: 'acct',
      fileId: 2,
    })
    expect(created[0]?.type).toBe('image/jpeg')
    expect(await created[0]?.text()).toBe('hello')
    createObjectURL.mockRestore()
  })

  test('a chosen file is sent as its kind with its caption', async () => {
    wasmInvoke.mockResolvedValue({
      id: '9',
      text: 'Document',
      outgoing: true,
      date: 0,
    })
    const { kindForFile, sendMedia } = await import('./telegram')
    const file = new File(['abc'], 'notes.txt', { type: 'text/plain' })
    await sendMedia('acct', 'acct:7', 'document', file, 'see this')
    expect(wasmInvoke).toHaveBeenCalledWith('telegram_send_media', {
      id: 'acct',
      chatId: 'acct:7',
      upload: {
        kind: 'document',
        name: 'notes.txt',
        data: btoa('abc'),
        caption: 'see this',
        width: 0,
        height: 0,
        duration: 0,
      },
    })
    const gif = new File([''], 'a.gif', { type: 'image/gif' })
    const clip = new File([''], 'a.mp4', { type: 'video/mp4' })
    const photo = new File([''], 'a.jpg', { type: 'image/jpeg' })
    const tune = new File([''], 'a.mp3', { type: 'audio/mpeg' })
    const vector = new File([''], 'a.svg', { type: 'image/svg+xml' })
    expect(kindForFile(photo)).toBe('photo')
    expect(kindForFile(gif)).toBe('animation')
    expect(kindForFile(clip)).toBe('video')
    expect(kindForFile(tune)).toBe('audio')
    expect(kindForFile(vector)).toBe('document')
    expect(kindForFile(file)).toBe('document')
  })
})

test('secret media is kept and opened through its own commands', async () => {
  const kept = {
    id: '2',
    text: 'Photo',
    outgoing: false,
    date: 0,
    media: {
      kind: 'photo',
      fileId: -77,
      width: 1,
      height: 1,
      duration: 0,
      name: '',
      mime: 'image/jpeg',
      size: 1,
      caption: '',
      secret: true,
      spoiler: false,
      destruct: { after: 10, left: 10 },
      kept: true,
    },
  }
  wasmInvoke.mockResolvedValue(kept)
  const { keepSecret, liveUpdates, openSecret } = await import('./telegram')
  await expect(keepSecret('acct', 'acct:7', '2')).resolves.toEqual(kept)
  expect(wasmInvoke).toHaveBeenLastCalledWith('telegram_keep', {
    id: 'acct',
    chatId: 'acct:7',
    messageId: '2',
  })
  await openSecret('acct', 'acct:7', '2')
  expect(wasmInvoke).toHaveBeenLastCalledWith('telegram_open_secret', {
    id: 'acct',
    chatId: 'acct:7',
    messageId: '2',
  })
  wasmInvoke.mockResolvedValue([
    { _tag: 'Opened', chatId: 'acct:7', messageId: '2' },
  ])
  await expect(liveUpdates('acct')).resolves.toEqual([
    { _tag: 'Opened', chatId: 'acct:7', messageId: '2' },
  ])
})

test('voice waveforms pack into Telegram’s 5-bit format', async () => {
  const { packWaveform } = await import('./telegram')
  const samples = Array.from({ length: 40 }, (_, i) => (i * 7) % 32)
  const bytes = Uint8Array.from(atob(packWaveform(samples)), c =>
    c.charCodeAt(0),
  )
  // Unpacked the way crates/telegram's decode_waveform reads it.
  const unpacked = Array.from(
    { length: Math.floor((bytes.length * 8) / 5) },
    (_, i) => {
      const bit = i * 5
      const word = (bytes[bit >> 3] ?? 0) | ((bytes[(bit >> 3) + 1] ?? 0) << 8)
      return (word >> (bit % 8)) & 31
    },
  )
  expect(unpacked).toEqual(samples)
})

test('a message still sending, or refused, keeps that state', async () => {
  const { lineFrom } = await import('./telegram')
  const base = { id: '9', text: 'hi', outgoing: true, date: 0 }
  expect(lineFrom({ ...base, sending: { _tag: 'Pending' } }).sending).toBe(true)
  expect(
    lineFrom({
      ...base,
      sending: { _tag: 'Failed', error: 'FILE_PART_MISSING', retry: true },
    }).failed,
  ).toEqual({ error: 'FILE_PART_MISSING', retry: true })
  expect(lineFrom(base).sending).toBeUndefined()
})
