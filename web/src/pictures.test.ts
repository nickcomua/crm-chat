import * as Effect from 'effect/Effect'
import * as Option from 'effect/Option'
import { UiStruct } from 'effect/ui'
import { Story } from 'effect/ui/testing'
import { expect, test } from 'vitest'

// First: the page's modules import each other, and this one starts them all.
import './main'
import { App, LoadFile, Message, type Model, initialModel } from './main'
import { whyOf } from './pictureFailure'
import {
  LoadAgain,
  LookAtBroken,
  LookAtPicked,
  NotePicture,
  PAUSES,
  formatOf,
  note,
} from './pictures'
import { plainHow } from './sendHow'

const KEY = 'a:7'
const T = 1_000_000

const signedIn: Model = UiStruct.evolve(initialModel, {
  login: { _tag: 'Closed' },
  accounts: [
    {
      id: 'a',
      title: 'Me',
      network: 'instagram' as const,
      chats: [{ id: 'a:1', title: 'Ann', kind: 'Dialog' as const }],
    },
  ],
  selectedAccountId: 'a',
})

const failure = (why: string, at = T, key = KEY) =>
  Message.FailedFile({ key, mime: 'image/jpeg', why, at })
const here = (url: string) => Message.LoadedFile({ key: KEY, url })

const story = (
  play: (
    s: Effect.Success<ReturnType<typeof make>>,
    waits: () => ReadonlyArray<unknown>,
  ) => void,
) =>
  Effect.gen(function* () {
    const s = yield* make()
    s.given(signedIn).send(Message.ShownAvatar({ accountId: 'a', fileId: 7 }))
    play(s, () =>
      s.pending.flatMap(({ command }) =>
        command.name === 'LoadAgain' ? [Object(command.args).after] : [],
      ),
    )
  }).pipe(Effect.scoped, Effect.runSync)

const make = () => Story.make(App, {})

test('a picture that failed loads again by itself, after growing pauses', () => {
  story((s, waits) => {
    s.resolve(LoadFile, failure('other'))
    for (const [tried, pause] of PAUSES.entries()) {
      expect(waits()).toEqual([pause])
      // Meanwhile it is loading, not failed.
      expect(s.model.files[KEY]).toBe('')
      if (tried < PAUSES.length - 1) {
        s.resolve(LoadAgain, failure('other', T + tried))
      }
    }
    s.resolve(LoadAgain, here('blob:7'))
    expect(s.model.files[KEY]).toBe('blob:7')
  })
})

test('what the network refuses is asked for less, and a tap starts anew', () => {
  story((s, waits) => {
    s.resolve(LoadFile, failure('refused'))
      .resolve(LoadAgain, failure('refused'))
      .resolve(LoadAgain, failure('refused'))
      .resolve(NotePicture, Message.CompletedQuietly())
    expect(s.model.files[KEY]).toBe('failed')
    // A new connection does not ask for it.
    s.send(Message.ChangedConnectivity({ online: true }))
    expect(waits()).toEqual([])
    s.send(
      Message.ClickedLoadAgain({
        accountId: 'a',
        fileId: 7,
        mime: 'image/jpeg',
      }),
    ).resolve(LoadFile, failure('refused'))
    expect(waits()).toEqual([PAUSES[0]])
    s.resolve(LoadAgain, here('blob:7'))
  })
})

const givenUp = (s: Effect.Success<ReturnType<typeof make>>) => {
  s.resolve(LoadFile, failure('offline'))
  for (const _pause of PAUSES) {
    s.resolve(LoadAgain, failure('offline'))
  }
  s.resolve(NotePicture, Message.CompletedQuietly())
  expect(s.model.files[KEY]).toBe('failed')
}

test('a picture given up without a network comes with the account', () => {
  story((s, waits) => {
    givenUp(s)
    const ready = (accountId: string) =>
      Message.ReceivedLive({
        accountId,
        events: [{ _tag: 'Connection', state: 'Ready' }],
      })
    s.send(ready('other'))
    expect(waits()).toEqual([])
    s.send(ready('a'))
    expect(waits()).toEqual([0])
    s.resolve(LoadAgain, here('blob:7'))
    expect(s.model.files[KEY]).toBe('blob:7')
  })
})

test('a picture given up comes when it is seen again, not at once', () => {
  story((s, waits) => {
    givenUp(s)
    s.send(Message.SawFailedPicture({ key: KEY, at: T + 1_000 }))
    expect(waits()).toEqual([])
    s.send(Message.SawFailedPicture({ key: KEY, at: T + 20_000 }))
    expect(waits()).toEqual([0])
    // Given up again, it rests longer.
    s.resolve(LoadAgain, failure('offline', T + 20_000))
      .resolve(NotePicture, Message.CompletedQuietly())
      .send(Message.SawFailedPicture({ key: KEY, at: T + 40_000 }))
    expect(waits()).toEqual([])
  })
})

test('an address the web view cannot draw is let go of and fetched anew', () => {
  story((s, waits) => {
    s.resolve(LoadFile, here('blob:7'))
      .send(Message.BrokenPicture({ url: 'blob:none' }))
      .send(Message.BrokenPicture({ url: 'blob:7' }))
      .keepPending(LookAtBroken)
      // The same picture somewhere else on the page.
      .send(Message.BrokenPicture({ url: 'blob:7' }))
    expect(s.model.files[KEY]).toBe('')
    s.resolve(LookAtBroken, failure('not readable'))
    expect(waits()).toEqual([PAUSES[0]])
    s.resolve(LoadAgain, here('blob:8'))
    expect(s.model.files[KEY]).toBe('blob:8')
  })
})

test('a format no web view knows is not fetched again and again', () => {
  story((s, waits) => {
    s.resolve(LoadFile, here('blob:7'))
      .send(Message.BrokenPicture({ url: 'blob:7' }))
      .resolve(LookAtBroken, failure('not decoded (heic)'))
    expect(waits()).toEqual([])
    s.resolve(NotePicture, Message.CompletedQuietly())
    expect(s.model.files[KEY]).toBe('failed')
  })
})

test('why a picture failed says a kind, never an address', () => {
  const kinds: ReadonlyArray<readonly [string, string]> = [
    ['http: media answered 403', 'refused'],
    ['http: the file answered HTTP 410', 'refused'],
    ['Messenger is not connected yet.', 'offline'],
    ['error sending request for url (https://cdn.example/a?s=403)', 'offline'],
    ['something else', 'other'],
    ['FILE_NOT_FOUND', 'missing'],
    ['FILE_NOT_DOWNLOADED', 'missing'],
    ['FILE_TOO_LARGE', 'too large'],
    ['FLOOD_WAIT_5', 'too often'],
    ['too slow', 'slow'],
  ]
  for (const [text, kind] of kinds) {
    expect(whyOf(new Error('wrapped', { cause: text }))).toBe(kind)
  }
})

test('a picture says its format by its first bytes', () => {
  const bytes = (text: string) =>
    Uint8Array.from(text, char => char.charCodeAt(0))
  expect(formatOf(bytes('\0\0\0\u0018ftypheic\0\0\0\0'))).toBe('heic')
  expect(formatOf(bytes('\0\0\0\u001cftypavif\0\0\0\0'))).toBe('avif')
  expect(formatOf(bytes('\u00ff\u00d8\u00ff\u00e0'))).toBe('jpeg')
  expect(formatOf(bytes('RIFF\0\0\0\0WEBPVP8 '))).toBe('webp')
  expect(formatOf(bytes('no picture'))).toBe('unknown')
})

test("the app's log has the kind of failure and the network only", () => {
  const lines: Array<unknown> = []
  Reflect.set(globalThis, 'CrmAndroid', {
    log: (line: unknown) => lines.push(line),
  })
  note('someone:7', 'refused', 2_000)
  Reflect.deleteProperty(globalThis, 'CrmAndroid')
  expect(lines).toEqual([
    'crm-chat: page picture failed: refused, telegram, again in 2 s',
  ])
})

test('a picked photo that cannot be drawn before it is sent is told of', () => {
  Effect.gen(function* () {
    const s = yield* make()
    s.given(
      UiStruct.evolve(signedIn, {
        sendPreview: Option.some({
          chatId: 'a:1',
          items: [
            {
              key: 1,
              file: new File(['x'], 'photo.jpg', { type: 'image/jpeg' }),
              kind: 'picture' as const,
              url: 'blob:picked',
            },
          ],
          caption: '',
          how: plainHow,
        }),
      }),
    )
      .send(Message.BrokenPicture({ url: 'blob:picked' }))
      .resolve(LookAtPicked, Message.CompletedQuietly())
  }).pipe(Effect.scoped, Effect.runSync)
})
