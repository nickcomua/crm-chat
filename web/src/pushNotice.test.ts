import * as Option from 'effect/Option'
import { describe, expect, test } from 'vitest'

import {
  accountOfScope,
  pushAction,
  scopeFor,
  siteOfScope,
  tagFor,
} from './pushNotice'

// Telegram's Web Push as its web clients get it, decrypted: a flat JSON
// object (docs/plans/web-push.md).
const push = (fields: Record<string, unknown>): string => JSON.stringify(fields)

describe('a Telegram push shows', () => {
  test('a message from a person: its title and text, tagged by the chat', () => {
    expect(
      pushAction(
        'acc1',
        push({
          loc_key: 'MESSAGE_TEXT',
          loc_args: ['Ann', 'hi'],
          title: 'Ann',
          description: 'hi',
          mute: '0',
          custom: { from_id: '777', msg_id: '12' },
        }),
      ),
    ).toEqual({
      _tag: 'Show',
      tag: 'acc1:777',
      title: 'Ann',
      body: 'hi',
      silent: false,
      chatId: 'acc1:777',
      message: '12',
    })
  })

  test('a basic group by -chat_id, a channel by -(10^12 + channel_id)', () => {
    const group = pushAction(
      'a',
      push({
        loc_key: 'CHAT_MESSAGE_TEXT',
        title: 'Test group',
        description: 'Ann: hi',
        custom: { chat_id: 4242, from_id: 7 },
      }),
    )
    expect(group).toMatchObject({ chatId: 'a:-4242', tag: 'a:-4242' })
    const channel = pushAction(
      'a',
      push({
        loc_key: 'CHANNEL_MESSAGE_TEXT',
        title: 'News',
        description: 'out now',
        custom: { channel_id: '1234567890' },
      }),
    )
    expect(channel).toMatchObject({ chatId: 'a:-1001234567890' })
  })

  test('silent when Telegram says so', () => {
    expect(
      pushAction(
        'a',
        push({
          loc_key: 'MESSAGE_TEXT',
          title: 'Ann',
          description: 'shh',
          custom: { from_id: 1, silent: '1' },
        }),
      ),
    ).toMatchObject({ silent: true })
  })

  test('no text when Telegram leaves it out: the worker has words for it', () => {
    expect(
      pushAction(
        'a',
        push({
          loc_key: 'MESSAGE_NOTEXT',
          title: 'Ann',
          custom: { from_id: 1 },
        }),
      ),
    ).toMatchObject({ title: 'Ann', body: '' })
  })

  test('the fields wrapped in data, as Telegram documents them', () => {
    expect(
      pushAction(
        'a',
        push({
          data: {
            loc_key: 'MESSAGE_TEXT',
            title: 'Ann',
            description: 'wrapped',
            custom: { from_id: 5 },
          },
        }),
      ),
    ).toMatchObject({ body: 'wrapped', chatId: 'a:5' })
  })

  test('a push it cannot read: a message for the account', () => {
    for (const text of ['', 'not json', push({ loc_key: '' }), '[1]']) {
      expect(pushAction('acc', text)).toEqual({
        _tag: 'Show',
        tag: 'acc:',
        title: 'Telegram',
        body: '',
        silent: false,
        chatId: '',
        message: '',
      })
    }
  })
})

describe('a Telegram push shows nothing', () => {
  test('for a muted chat', () => {
    for (const mute of ['1', 1]) {
      expect(
        pushAction(
          'a',
          push({
            loc_key: 'MESSAGE_TEXT',
            title: 'Ann',
            description: 'hi',
            mute,
            custom: { from_id: 1 },
          }),
        ),
      ).toEqual({ _tag: 'Nothing' })
    }
  })

  test('for what Telegram says is not to be shown', () => {
    for (const key of ['MESSAGE_MUTED', 'SESSION_REVOKE', 'READ_STORIES']) {
      expect(
        pushAction('a', push({ loc_key: key, custom: { from_id: 1 } })),
      ).toEqual({ _tag: 'Nothing' })
    }
  })
})

describe('a chat read or deleted elsewhere', () => {
  test("takes the chat's notification down", () => {
    for (const key of ['READ_HISTORY', 'READ_REACTION', 'MESSAGE_DELETED']) {
      expect(
        pushAction(
          'a',
          push({ loc_key: key, custom: { channel_id: 9, max_id: 3 } }),
        ),
      ).toEqual({ _tag: 'Close', tag: 'a:-1000000000009' })
    }
  })

  test('without a chat: nothing', () => {
    expect(pushAction('a', push({ loc_key: 'READ_HISTORY' }))).toEqual({
      _tag: 'Nothing',
    })
  })
})

describe('scopes', () => {
  test('one per account under the site, and back', () => {
    const scope = scopeFor('https://x.github.io/crm-chat/', 'acc-1_a')
    expect(scope).toBe('https://x.github.io/crm-chat/push/acc-1_a/')
    expect(accountOfScope(scope)).toEqual(Option.some('acc-1_a'))
    expect(siteOfScope(scope)).toBe('https://x.github.io/crm-chat/')
    expect(accountOfScope('https://x.github.io/crm-chat/')).toEqual(
      Option.none(),
    )
  })

  test("an account's tag is its chat's, or the account's own", () => {
    expect(tagFor('a', 'a:5')).toBe('a:5')
    expect(tagFor('a', '')).toBe('a:')
  })
})
