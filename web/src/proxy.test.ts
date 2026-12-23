import * as Option from 'effect/Option'
import { UiStruct } from 'effect/ui'
import { Story } from 'effect/ui/testing'
import { expect, test } from 'vitest'

// main.ts first: the page's modules import each other.
import { App, Message, type Model, initialModel } from './main'
import { CallProxies, ReadProxyLink, proxyOf } from './proxy'
import type { ProxyForm } from './proxySchema'

const form: ProxyForm = {
  kind: 'socks5',
  server: '192.0.2.1',
  port: '1080',
  user: '',
  password: '',
  secret: '',
}

const seeded: Model = UiStruct.evolve(initialModel, {
  login: { _tag: 'Closed' },
  accounts: [{ id: 'a', title: 'Me', network: 'telegram', chats: [] }],
  reportedFeatures: [{ network: 'telegram', features: ['proxy'] }],
  selectedAccountId: 'a',
})

const network = 'telegram' as const
const socks = { kind: 'socks5' as const, server: '192.0.2.1', port: 1080 }

const run = (steps: (s: Story.Steps<typeof App>) => void) =>
  steps(Story.start(App, {}).given(seeded))

const opened = (s: Story.Steps<typeof App>, list: unknown) =>
  s
    .send(Message.ClickedProxies({ network }))
    .resolve(
      CallProxies,
      Message.AnsweredProxyCall({
        network,
        call: 'kinds',
        value: ['secret', 'socks5'],
      }),
    )
    .resolve(
      CallProxies,
      Message.AnsweredProxyCall({ network, call: 'list', value: list }),
    )

const pending = (s: Story.Steps<typeof App>) =>
  s.pending
    .filter(({ command }) => command.name === 'CallProxies')
    .map(({ command }) => command.args)

test('a form is a proxy only with an address, a port and its secret', () => {
  expect(proxyOf(form)).toEqual(socks)
  expect(proxyOf({ ...form, server: 'proxy.example.org' })).toMatch(/numbers/)
  expect(proxyOf({ ...form, port: '70000' })).toMatch(/port/)
  expect(proxyOf({ ...form, kind: 'secret' })).toMatch(/secret/)
  expect(proxyOf({ ...form, server: '2001:db8::1' })).toMatchObject({
    server: '2001:db8::1',
  })
})

test('going without a proxy is asked first, and the one in use is not removed', () => {
  run(s => {
    opened(s, { proxies: [socks], using: 0 }).send(
      Message.RemovedProxy({ at: 0 }),
    )
    expect(pending(s)).toEqual([])
    s.send(Message.ChoseProxy({ at: undefined }))
    expect(pending(s)).toEqual([])
    s.send(Message.AnsweredNoProxy({ yes: true }))
    expect(pending(s)).toEqual([
      { network, call: 'save', args: { list: { proxies: [socks] } } },
    ])
  })
})

test('a name is looked up only once the person says so', () => {
  run(s => {
    opened(s, { proxies: [] })
      .send(Message.ClickedNewProxy())
      .send(
        Message.UpdatedProxyField({
          field: 'server',
          value: 'proxy.example.org',
        }),
      )
      .send(Message.UpdatedProxyField({ field: 'kind', value: 'socks5' }))
      .send(Message.UpdatedProxyField({ field: 'port', value: '1080' }))
      .send(Message.SavedProxy())
      .send(Message.AskedProxyName())
    expect(pending(s)).toEqual([])
    s.send(Message.AnsweredProxyName({ yes: true }))
    expect(pending(s)).toEqual([
      { network, call: 'lookUp', args: { server: 'proxy.example.org' } },
    ])
    s.resolve(
      CallProxies,
      Message.AnsweredProxyCall({
        network,
        call: 'lookUp',
        value: ['192.0.2.1'],
      }),
    ).send(Message.SavedProxy())
    expect(pending(s)).toEqual([
      { network, call: 'save', args: { list: { proxies: [socks], using: 0 } } },
    ])
  })
})

test('a list that cannot be read shows nothing as in use', () => {
  run(s => {
    s.send(Message.ClickedProxies({ network }))
      .resolve(
        CallProxies,
        Message.AnsweredProxyCall({ network, call: 'kinds', value: ['http'] }),
      )
      .resolve(
        CallProxies,
        Message.FailedProxyCall({ network, call: 'list', error: 'Offline' }),
      )
    const panel = Option.getOrThrow(s.model.proxyPanel)
    expect(panel.note).toBe('Offline')
    expect(Option.getOrThrow(panel.list).using).toBe(-1)
  })
})

test('a proxy’s link opens the form, and is used only when saved', () => {
  run(s => {
    const url = 'https://t.me/socks?server=192.0.2.1&port=1080'
    s.send(Message.ClickedLink({ url })).resolve(
      ReadProxyLink,
      Message.ReadProxyLink({ network, url, proxy: Option.some(socks) }),
    )
    expect(
      Option.getOrThrow(Option.getOrThrow(s.model.proxyPanel).form),
    ).toMatchObject({ server: '192.0.2.1', port: '1080' })
    expect(pending(s).map(args => args)).not.toContainEqual(
      expect.objectContaining({ call: 'save' }),
    )
  })
})
