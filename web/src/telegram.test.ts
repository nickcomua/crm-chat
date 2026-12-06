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
    : []

const runCommands = async (): Promise<void> => {
  const { beginLogin, loadMessages, pollAccount, restoreAccounts } =
    await import('./telegram')
  await beginLogin('acct', 123, 'hash', '+100', false)
  await restoreAccounts(123, 'hash')
  await loadMessages('acct', '7')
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
      { id: 'acct:7', text: 'see you', date: 0, unread: 2, receipt: 'read' },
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
