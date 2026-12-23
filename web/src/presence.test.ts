import { expect, it } from 'vitest'

import { Presence } from './chatFace'
import type { Network } from './networks'
import { personStatus, statusOffAt } from './presence'

const model = (network: Network, presence: Record<string, Presence> = {}) => ({
  accounts: [{ id: 'a', network, chats: [{ id: 'a:1' }] }],
  selectedAccountId: 'a',
  presence,
})

it('says when someone was last online only where their network tells', () => {
  expect(personStatus(model('telegram'), 'a:1')).toBe('last seen recently')
  expect(personStatus(model('linkedin'), 'a:1')).toBe('LinkedIn')
  expect(personStatus(model('googlemessages'), 'a:1')).toBe('Google Messages')
})

it('claims nothing about someone who does not share it', () => {
  const hidden = { 'a:1': Presence.Hidden() }
  expect(personStatus(model('whatsapp', hidden), 'a:1')).toBe('WhatsApp')
  const online = { 'a:1': Presence.Online() }
  expect(personStatus(model('whatsapp', online), 'a:1')).toBe('online')
  const long = { 'a:1': Presence.LongAgo() }
  expect(personStatus(model('telegram', long), 'a:1')).toBe(
    'last seen a long time ago',
  )
})

it('says why nobody is shown as online', () => {
  const off = { 'a:1': Presence.Off() }
  expect(personStatus(model('instagram', off), 'a:1')).toBe(
    'not shown: your online status is off',
  )
  // Only where the network has the setting do the words lead to it.
  expect(statusOffAt(model('instagram', off), 'a:1')).toBe('a')
  expect(statusOffAt(model('messenger', off), 'a:1')).toBeUndefined()
  const unread = { 'a:1': Presence.Unread() }
  expect(statusOffAt(model('instagram', unread), 'a:1')).toBeUndefined()
  expect(personStatus(model('instagram', unread), 'a:1')).toBe(
    'online status could not be read',
  )
})
