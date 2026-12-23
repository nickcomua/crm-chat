/** The shapes of the proxy panel (proxy.ts): its model and its messages. */
import * as Schema from 'effect/Schema'

import { Network } from './networks'

export const ProxyKind = Schema.Literals(['secret', 'socks5', 'http'])
export type ProxyKind = typeof ProxyKind.Type

const text = Schema.optional(Schema.String)

/** A proxy a network can go through (crates/core/src/settings.rs). */
export const Proxy = Schema.Struct({
  kind: ProxyKind,
  server: Schema.String,
  port: Schema.Number,
  user: text,
  password: text,
  secret: text,
})
export type Proxy = typeof Proxy.Type

export const ProxyList = Schema.Struct({
  proxies: Schema.Array(Proxy),
  using: Schema.optional(Schema.Number),
})
export type ProxyList = typeof ProxyList.Type

/** The form a proxy is written in. */
export const ProxyForm = Schema.Struct({
  kind: ProxyKind,
  server: Schema.String,
  port: Schema.String,
  user: Schema.String,
  password: Schema.String,
  secret: Schema.String,
})
export type ProxyForm = typeof ProxyForm.Type

/** What a call was for, so that its answer is known. */
export const ProxyCall = Schema.Literals([
  'list',
  'kinds',
  'save',
  'try',
  'lookUp',
])
export type ProxyCall = typeof ProxyCall.Type

export const ProxyPanel = Schema.Struct({
  network: Network,
  kinds: Schema.Array(ProxyKind),
  list: Schema.Option(ProxyList),
  form: Schema.Option(ProxyForm),
  busy: Schema.Boolean,
  // Why it was not done, or what a try or a look-up found.
  note: Schema.String,
  good: Schema.String,
  // The name whose look-up the person is asked about.
  asksName: Schema.Boolean,
  // Going straight again is asked about: the network sees the address.
  asksNone: Schema.Boolean,
})
export type ProxyPanel = typeof ProxyPanel.Type

export const proxyMessages = {
  ClickedProxies: { network: Network },
  ClosedProxies: {},
  ClickedNewProxy: {},
  ClosedProxyForm: {},
  UpdatedProxyField: {
    field: Schema.Literals([
      'kind',
      'server',
      'port',
      'user',
      'password',
      'secret',
    ]),
    value: Schema.String,
  },
  // Adds the form's proxy, and goes through it at once.
  SavedProxy: {},
  // A place in the list; none is straight to the network.
  ChoseProxy: { at: Schema.optional(Schema.Number) },
  AnsweredNoProxy: { yes: Schema.Boolean },
  RemovedProxy: { at: Schema.Number },
  TriedProxy: { at: Schema.Number },
  AskedProxyName: {},
  AnsweredProxyName: { yes: Schema.Boolean },
  AnsweredProxyCall: {
    network: Network,
    call: ProxyCall,
    value: Schema.Unknown,
  },
  FailedProxyCall: { network: Network, call: ProxyCall, error: Schema.String },
  // What a tapped link was: a proxy, or anything else to open as before.
  ReadProxyLink: {
    network: Network,
    url: Schema.String,
    proxy: Schema.Option(Proxy),
  },
}
