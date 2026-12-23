import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'

import { historyFailed, reasonShown, withoutHistory } from './historyFailure'

const REFUSED =
  'Discord refused this connection. A VPN or the network you are on can be the reason. Try again in a minute.'

describe('why messages did not load', () => {
  beforeEach(() => {
    vi.spyOn(console, 'error').mockImplementation(() => {})
  })
  afterEach(() => {
    vi.restoreAllMocks()
  })

  it('shows a sentence', () => {
    expect(reasonShown(REFUSED)).toBe(REFUSED)
    expect(
      reasonShown('Discord does not let this account read these messages.'),
    ).not.toBe('')
  })

  it.each([
    '',
    'CHANNEL_PRIVATE',
    'Discord API error (HTTP 403, code Some(40333)): internal network error',
    'Could not reach https://example.org/x.',
    'invalid Discord topic id',
    'The account answered FLOOD_WAIT.',
  ])('keeps an error’s own text to the log: %s', text => {
    expect(reasonShown(text)).toBe('')
  })

  it('logs what it hides', () => {
    expect(historyFailed('CHANNEL_PRIVATE')).toEqual({})
    expect(console.error).toHaveBeenCalledWith(
      'messages not loaded:',
      'CHANNEL_PRIVATE',
    )
    expect(historyFailed(new Error(REFUSED))).toEqual({ error: REFUSED })
  })

  it('a later failure without a reason does not keep the earlier one', () => {
    const face = {
      id: 'dc:1',
      time: '',
      preview: '',
      unread: 0,
      receipt: 'none' as const,
      lines: [],
    }
    const first = withoutHistory(face, REFUSED)
    expect(first.historyError).toBe(REFUSED)
    expect(withoutHistory(first, undefined).historyError).toBe('')
  })
})
