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
        network: 'telegram' as const,
        chats: [{ id: 'acct:7', title: 'Ada', kind: 'Dialog' as const }],
        user: '7',
        handle: '@ada',
        reach: { username: 'ada', numbers: ['+15550100'], address: '' },
        added: 1,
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
    expect(wasmInvoke).toHaveBeenCalledWith('telegram_updates', {
      id: 'acct',
      first: false,
    })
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

  test('live messages and edits keep their formatting', async () => {
    const bold = [{ offset: 0, length: 4, type: 'bold' }]
    wasmInvoke.mockResolvedValue([
      {
        _tag: 'Message',
        chatId: 'acct:7',
        message: {
          id: '6',
          text: 'bold',
          outgoing: true,
          date: 0,
          entities: bold,
        },
      },
      {
        _tag: 'Edited',
        chatId: 'acct:7',
        messageId: '6',
        text: 'bold again',
        entities: bold,
      },
    ])
    const { liveUpdates } = await import('./telegram')
    const [message, edited] = await liveUpdates('acct')
    expect(message).toMatchObject({ line: { id: '6', entities: bold } })
    expect(edited).toMatchObject({
      _tag: 'Edited',
      text: 'bold again',
      entities: bold,
    })
  })

  test('history downloads report how far, with the commands the client takes', async () => {
    wasmInvoke.mockResolvedValue([
      {
        _tag: 'HistoryProgress',
        chatId: 'acct:7',
        loaded: 300,
        total: 1200,
        wait: 0,
      },
      {
        _tag: 'Backfill',
        done: 12,
        total: 340,
        current: 'Ann',
        wait: 15,
        finished: false,
      },
      { _tag: 'Backfill', done: 12 },
    ])
    const {
      cancelFirstMessage,
      firstMessage,
      liveUpdates,
      setBackgroundDownload,
    } = await import('./telegram')
    expect(await liveUpdates('acct')).toEqual([
      {
        _tag: 'HistoryProgress',
        chatId: 'acct:7',
        loaded: 300,
        total: 1200,
        wait: 0,
      },
      {
        _tag: 'Backfill',
        done: 12,
        total: 340,
        current: 'Ann',
        wait: 15,
        finished: false,
      },
    ])
    wasmInvoke.mockResolvedValue('1048576')
    await expect(firstMessage('acct', 'acct:7')).resolves.toBe('1048576')
    expect(wasmInvoke).toHaveBeenLastCalledWith('telegram_first_message', {
      id: 'acct',
      chatId: 'acct:7',
    })
    // A chat with no messages has no first one.
    wasmInvoke.mockResolvedValue(null)
    await expect(firstMessage('acct', 'acct:7')).resolves.toBeUndefined()
    wasmInvoke.mockResolvedValue(null)
    await cancelFirstMessage('acct', 'acct:7')
    expect(wasmInvoke).toHaveBeenLastCalledWith(
      'telegram_cancel_first_message',
      { id: 'acct', chatId: 'acct:7' },
    )
    await setBackgroundDownload('acct', true)
    expect(wasmInvoke).toHaveBeenLastCalledWith(
      'telegram_background_download',
      { id: 'acct', on: true },
    )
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
    wasmInvoke.mockImplementation((command: string) =>
      Promise.resolve(
        command === 'telegram_upload_part'
          ? 'part-1'
          : { id: '9', text: 'Document', outgoing: true, date: 0 },
      ),
    )
    const { kindForFile, sendMedia } = await import('./telegram')
    const file = new File(['abc'], 'notes.txt', { type: 'text/plain' })
    await sendMedia('acct', 'acct:7', 'document', file, 'see this')
    // The bytes go ahead in a part (upload.ts); the send names it.
    expect(wasmInvoke).toHaveBeenNthCalledWith(1, 'telegram_upload_part', {
      id: 'acct',
      offset: 0,
      data: btoa('abc'),
    })
    expect(wasmInvoke).toHaveBeenLastCalledWith('telegram_send_media', {
      id: 'acct',
      chatId: 'acct:7',
      upload: {
        kind: 'document',
        name: 'notes.txt',
        part: 'part-1',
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

test('the desktop app saves a file to Downloads itself and plays a big one from disk', async () => {
  const { fileUrl, saveToDevice, savesNatively } = await import('./telegram')
  expect(savesNatively()).toBe(false)
  const calls: Array<Call> = []
  Reflect.set(globalThis, '__TAURI_INTERNALS__', {
    invoke: (command: string, args?: Record<string, unknown>) => {
      calls.push({ command, args })
      return command === 'telegram_save_file'
        ? Promise.resolve('Downloads/archive (1).bin')
        : Promise.reject('FILE_TOO_LARGE')
    },
    convertFileSrc: (path: string, protocol: string) =>
      `${protocol}://localhost/${encodeURIComponent(path)}`,
  })
  expect(savesNatively()).toBe(true)
  // The app copies TDLib's file; its bytes never reach the page.
  expect(
    await saveToDevice('acct', 7, 'archive.bin', 'application/octet-stream'),
  ).toBe('Downloads/archive (1).bin')
  // Past the client's byte limit a video plays from the app's protocol.
  expect(await fileUrl('acct', 9, 'video/mp4')).toBe(
    'tdfile://localhost/acct%2F9%2Fvideo%2Fmp4',
  )
  expect(calls).toEqual([
    {
      command: 'telegram_save_file',
      args: { id: 'acct', fileId: 7, name: 'archive.bin' },
    },
    { command: 'media_server', args: { id: 'acct', fileId: 9 } },
    { command: 'telegram_file', args: { id: 'acct', fileId: 9 } },
  ])
  expect(wasmInvoke).not.toHaveBeenCalled()
})

test.each(['whatsapp', 'instagram', 'messenger', 'tiktok', 'discord'] as const)(
  'a big file of a %s account plays from disk too',
  async network => {
    const { beginNetworkLogin, fileUrl } = await import('./telegram')
    Reflect.set(globalThis, '__TAURI_INTERNALS__', {
      invoke: (command: string) =>
        command === 'media_server'
          ? Promise.resolve(null)
          : Promise.reject('FILE_TOO_LARGE'),
      convertFileSrc: (path: string, protocol: string) =>
        `${protocol}://localhost/${encodeURIComponent(path)}`,
    })
    // The page knows an account's network from its login on.
    await beginNetworkLogin(network, 'other').catch(() => undefined)
    expect(await fileUrl('other', 9, 'video/mp4')).toBe(
      'tdfile://localhost/other%2F9%2Fvideo%2Fmp4',
    )
  },
)

test('a file that fails for another reason, or in a page with no app, has no address', async () => {
  const { fileUrl } = await import('./telegram')
  const shell = (error: string, app: boolean) =>
    Reflect.set(globalThis, '__TAURI_INTERNALS__', {
      invoke: () => Promise.reject(error),
      ...(app ? { convertFileSrc: () => 'tdfile://localhost/x' } : {}),
    })
  shell('No such file', true)
  await expect(fileUrl('acct', 9, 'video/mp4')).rejects.toBe('No such file')
  shell('FILE_TOO_LARGE', false)
  await expect(fileUrl('acct', 9, 'video/mp4')).rejects.toBe('FILE_TOO_LARGE')
})

test('the Linux app plays a video from the address it says, and shows a big picture as the others do', async () => {
  const { fileUrl } = await import('./telegram')
  Reflect.set(globalThis, '__TAURI_INTERNALS__', {
    invoke: (command: string) =>
      command === 'media_server'
        ? Promise.resolve('http://127.0.0.1:4000/secret')
        : Promise.reject('FILE_TOO_LARGE'),
    convertFileSrc: (path: string, protocol: string) =>
      `${protocol}://localhost/${encodeURIComponent(path)}`,
  })
  expect(await fileUrl('acct', 9, 'video/mp4')).toBe(
    'http://127.0.0.1:4000/secret/acct%2F9%2Fvideo%2Fmp4',
  )
  expect(await fileUrl('acct', 8, 'image/png')).toBe(
    'tdfile://localhost/acct%2F8%2Fimage%2Fpng',
  )
})

test('the Android app saves on a thread of its own and answers with an event', async () => {
  const { saveToDevice, savesNatively } = await import('./telegram')
  wasmInvoke.mockResolvedValue('/data/user/0/app/files/tdlib/a/videos/clip.mp4')
  const asked: Array<unknown> = []
  // The app answers later, as MainActivity.kt's saveLater does; a save it
  // could not make answers "".
  Reflect.set(globalThis, 'CrmAndroid', {
    saveLater: (path: string, name: string, mime: string, ticket: string) => {
      asked.push([path, name, mime])
      setTimeout(() => {
        // Another save's answer first: not this one's.
        document.dispatchEvent(
          new CustomEvent('crm:saved', {
            detail: { ticket: `${ticket}0`, where: 'Download/other' },
          }),
        )
        document.dispatchEvent(
          new CustomEvent('crm:saved', {
            detail: {
              ticket,
              where: name === 'clip.mp4' ? 'Download/clip.mp4' : '',
            },
          }),
        )
      }, 0)
    },
  })
  try {
    expect(savesNatively()).toBe(true)
    expect(await saveToDevice('a', 7, 'clip.mp4', 'video/mp4')).toBe(
      'Download/clip.mp4',
    )
    await expect(
      saveToDevice('a', 7, 'locked.bin', 'application/octet-stream'),
    ).rejects.toThrow('Could not save the file.')
    expect(asked[0]).toEqual([
      '/data/user/0/app/files/tdlib/a/videos/clip.mp4',
      'clip.mp4',
      'video/mp4',
    ])
  } finally {
    Reflect.deleteProperty(globalThis, 'CrmAndroid')
  }
})

test("a forward keeps where it goes, and the client's answer is a chat to open or a notice", async () => {
  const { forwardTarget, lineFrom } = await import('./telegram')
  const forward = {
    from: 'News',
    source: 'chat:-100',
    origin: 'Channel',
    chatId: '-100',
    messageId: '5242880',
    savedChatId: '-200',
    savedMessageId: '7340032',
  } as const
  expect(
    lineFrom({ id: '9', text: 'hi', outgoing: false, date: 0, forward })
      .forward,
  ).toEqual(forward)
  const calls: Array<Call> = []
  const answers: Array<unknown> = [
    {
      _tag: 'Message',
      messageId: '5242880',
      chat: {
        id: 'acct:-100',
        text: 'Big news',
        date: 0,
        unread: 0,
        receipt: 'none',
        draft: '',
        title: 'News',
        kind: 'Channel',
        order: '0',
      },
    },
    { _tag: 'Notice', reason: 'The account was hidden by the user' },
    { _tag: 'Chat' },
  ]
  Reflect.set(globalThis, '__TAURI_INTERNALS__', {
    invoke: (command: string, args?: Record<string, unknown>) => {
      calls.push({ command, args })
      return Promise.resolve(answers.shift())
    },
  })
  const post = await forwardTarget('acct', forward)
  expect(post._tag === 'Message' && [post.face.id, post.face.kind]).toEqual([
    'acct:-100',
    'Channel',
  ])
  expect(post._tag === 'Message' && post.messageId).toBe('5242880')
  expect(
    await forwardTarget('acct', { from: 'Bob', origin: 'Hidden' }),
  ).toEqual({ _tag: 'Notice', reason: 'The account was hidden by the user' })
  // A chat the page cannot list is a failure, not a target.
  await expect(forwardTarget('acct', forward)).rejects.toThrow()
  expect(calls[0]).toEqual({
    command: 'telegram_forward_target',
    args: { id: 'acct', forward },
  })
})

describe('commands go to the account’s network', () => {
  test('an account on another network calls that network’s commands', async () => {
    const calls: Array<Call> = []
    Reflect.set(globalThis, '__TAURI_INTERNALS__', {
      invoke: (command: string, args?: Record<string, unknown>) => {
        calls.push({ command, args })
        return Promise.resolve(
          command === 'networks'
            ? ['telegram', 'whatsapp']
            : command === 'whatsapp_restore'
              ? [{ id: 'wa-1', title: 'Ann', network: 'whatsapp', chats: [] }]
              : command === 'telegram_restore'
                ? [{ id: 'tg-1', title: 'Ann', network: 'telegram', chats: [] }]
                : [],
        )
      },
    })
    const {
      commandFor,
      loadMessages,
      networkOf,
      restoreAccounts,
      restoreNetwork,
      shellNetworks,
    } = await import('./telegram')
    expect(await shellNetworks()).toEqual(['telegram', 'whatsapp'])
    const [whatsapp] = await restoreNetwork('whatsapp')
    const [telegram] = await restoreAccounts(123, 'hash')
    expect(whatsapp?.network).toBe('whatsapp')
    expect(telegram?.network).toBe('telegram')
    expect(networkOf('wa-1')).toBe('whatsapp')
    expect(commandFor('wa-1', 'send_message')).toBe('whatsapp_send_message')
    await loadMessages('wa-1', 'wa-1:7')
    await loadMessages('tg-1', 'tg-1:7', '42')
    expect(calls.slice(-2)).toEqual([
      { command: 'whatsapp_messages', args: { id: 'wa-1', chatId: 'wa-1:7' } },
      {
        command: 'telegram_messages',
        args: { id: 'tg-1', chatId: 'tg-1:7', before: '42' },
      },
    ])
  })

  test('a network login routes the new account to its network', async () => {
    const calls: Array<Call> = []
    Reflect.set(globalThis, '__TAURI_INTERNALS__', {
      invoke: (command: string, args?: Record<string, unknown>) => {
        calls.push({ command, args })
        return Promise.resolve({ _tag: 'Code', id: 'dc-1' })
      },
    })
    const { beginNetworkLogin, pollAccount, removeConnection } =
      await import('./telegram')
    await beginNetworkLogin('discord', 'dc-1')
    await pollAccount('dc-1')
    await removeConnection('dc-1')
    expect(calls.map(call => call.command)).toEqual([
      'discord_begin_login',
      'discord_poll',
      'discord_logout',
    ])
    // The way in goes only when the person chose one.
    expect(calls[0]?.args).toEqual({ id: 'dc-1' })
    await beginNetworkLogin('discord', 'dc-2', 'Window')
    expect(calls.at(-1)).toEqual({
      command: 'discord_begin_login',
      args: { id: 'dc-2', method: { _tag: 'Window' } },
    })
    await beginNetworkLogin('slack', 'sl-1', undefined, ['xapp-1', 'xoxp-1'])
    expect(calls.at(-1)).toEqual({
      command: 'slack_begin_login',
      args: {
        id: 'sl-1',
        method: { _tag: 'Keys', keys: ['xapp-1', 'xoxp-1'] },
      },
    })
    // A pasted session, as a renewal.
    await beginNetworkLogin(
      'instagram',
      'ig-2',
      'Keys',
      ['sessionid=1', 'Europe/Kyiv'],
      'ig-1',
    )
    expect(calls.at(-1)).toEqual({
      command: 'instagram_begin_login',
      args: {
        id: 'ig-2',
        method: { _tag: 'Keys', keys: ['sessionid=1', 'Europe/Kyiv'] },
        again: 'ig-1',
      },
    })
  })

  test('the browser has Telegram only', async () => {
    const { inApp, shellNetworks } = await import('./telegram')
    expect(inApp()).toBe(false)
    expect(await shellNetworks()).toEqual(['telegram'])
    expect(wasmInvoke).not.toHaveBeenCalled()
  })
})
