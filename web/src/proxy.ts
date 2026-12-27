/**
 * Going to a network through a proxy (`proxy`, crates/network/src/settings.rs):
 * the kept ones, the one in use, a form for a new one. It holds for every
 * account of that network and for no other network, and the panel says so.
 *
 * A proxy's name is looked up only when the person says so: the DNS server
 * learns it. Schemas in `proxySchema.ts`; `main.ts` spreads the handlers.
 */
import * as Effect from 'effect/Effect'
import * as Option from 'effect/Option'
import * as Schema from 'effect/Schema'
import { Command, type Component, type View } from 'effect/ui'
import type { Html } from 'effect/ui/html'

import { closeIcon, networkIcon } from './icons'
import type { Model } from './main'
import { Message } from './message'
import { NETWORKS, Network, can, networkName } from './networks'
import {
  dangerButton,
  panelButton,
  panelField,
  panelHint,
  panelLoading,
  panelNote,
  panelSelect,
} from './panelParts'
import {
  Proxy,
  ProxyCall,
  type ProxyForm,
  ProxyKind,
  ProxyList,
  type ProxyPanel,
} from './proxySchema'
import { navRow, settingsGroup } from './settingsParts'
import { desktopFailure, invoke } from './telegram'
import { t } from './words'

type H = Html.H<Message>
type Step = Component.Step<Model, Message, never>
type Of<T extends Message['_tag']> = Extract<Message, { readonly _tag: T }>

const commands: Readonly<Record<ProxyCall, string>> = {
  list: 'proxies',
  kinds: 'proxy_kinds',
  save: 'set_proxies',
  try: 'test_proxy',
  lookUp: 'look_up_proxy',
}

export const CallProxies = Command.make(
  'CallProxies',
  {
    args: {
      network: Network,
      call: ProxyCall,
      args: Schema.Record(Schema.String, Schema.Unknown),
    },
  },
  ({ network, call, args }) =>
    Effect.tryPromise(() => invoke(`${network}_${commands[call]}`, args)).pipe(
      Effect.match({
        onSuccess: value => Message.AnsweredProxyCall({ network, call, value }),
        onFailure: ({ cause }) =>
          Message.FailedProxyCall({
            network,
            call,
            error: desktopFailure(cause),
          }),
      }),
    ),
)

/** Asks the network's client whether a tapped link is a proxy's. */
export const ReadProxyLink = Command.make(
  'ReadProxyLink',
  { args: { network: Network, url: Schema.String } },
  ({ network, url }) =>
    Effect.tryPromise(() => invoke(`${network}_proxy_link`, { url })).pipe(
      Effect.match({
        onSuccess: value =>
          Message.ReadProxyLink({
            network,
            url,
            proxy: Schema.decodeUnknownOption(Proxy)(value),
          }),
        onFailure: () =>
          Message.ReadProxyLink({ network, url, proxy: Option.none() }),
      }),
    ),
)

/** The networks that go through a proxy here. */
export const proxyNetworks = (model: Model): ReadonlyArray<Network> =>
  NETWORKS.filter(
    network =>
      can(network, 'proxy', model.reportedFeatures) &&
      // A browser page makes no connections of its own to put through one,
      // unless its shell says it can.
      (model.inApp ||
        model.reportedFeatures.some(known => known.network === network)),
  )

/** The network to ask whether a link is a proxy's, if it looks like one. */
export const proxyLinkOf = (
  model: Model,
  url: string,
): Option.Option<Network> =>
  !model.fixturePreview && /[/](?:proxy|socks)\/?\?/iu.test(url)
    ? Option.fromUndefinedOr(proxyNetworks(model)[0])
    : Option.none()

// The handlers.

const emptyForm = (kind: ProxyKind): ProxyForm => ({
  kind,
  server: '',
  port: '',
  user: '',
  password: '',
  secret: '',
})

const formOf = (proxy: Proxy): ProxyForm => ({
  kind: proxy.kind,
  server: proxy.server,
  port: String(proxy.port),
  user: proxy.user ?? '',
  password: proxy.password ?? '',
  secret: proxy.secret ?? '',
})

const isAddress = (server: string): boolean =>
  /^(?:\d{1,3}\.){3}\d{1,3}$/u.test(server) || server.includes(':')

/** The form as a proxy, or what is wrong with it. */
export const proxyOf = (form: ProxyForm): Proxy | string => {
  const server = form.server.trim()
  const port = Number(form.port)
  if (server === '') {
    return t('Enter the address of the proxy.')
  }
  if (!isAddress(server)) {
    return t(
      'The address must be numbers, such as 192.0.2.1. Look the name up first.',
    )
  }
  if (!Number.isInteger(port) || port < 1 || port > 65_535) {
    return t('The port is a number from 1 to 65535.')
  }
  if (form.kind === 'secret') {
    return form.secret.trim() === ''
      ? t('Enter the secret of the proxy.')
      : { kind: form.kind, server, port, secret: form.secret.trim() }
  }
  return {
    kind: form.kind,
    server,
    port,
    ...(form.user === '' ? {} : { user: form.user }),
    ...(form.password === '' ? {} : { password: form.password }),
  }
}

const withPanel = (
  $: Step,
  change: (panel: ProxyPanel) => ProxyPanel,
  network?: Network,
): Step =>
  $.evolve({
    proxyPanel: Option.map($.model.proxyPanel, panel =>
      network === undefined || panel.network === network
        ? change(panel)
        : panel,
    ),
  })

const calls = (
  $: Step,
  call: ProxyCall,
  args: Readonly<Record<string, unknown>>,
): Step => {
  const panel = Option.getOrUndefined($.model.proxyPanel)
  return panel === undefined || panel.busy
    ? $
    : withPanel($, known => ({
        ...known,
        busy: true,
        note: '',
        good: '',
        asksName: false,
        asksNone: false,
      })).run(CallProxies.make({ network: panel.network, call, args }))
}

const open = ($: Step, network: Network, form: Option.Option<ProxyForm>) =>
  $.evolve({
    proxyPanel: Option.some({
      network,
      kinds: [],
      list: Option.none(),
      form,
      busy: true,
      note: '',
      good: '',
      asksName: false,
      asksNone: false,
    }),
  }).run(
    CallProxies.make({ network, call: 'kinds', args: {} }),
    CallProxies.make({ network, call: 'list', args: {} }),
  )

/** Saves a changed list. */
const saves = (
  $: Step,
  change: (list: ProxyList) => ProxyList | undefined,
): Step => {
  const list = Option.flatMap($.model.proxyPanel, panel => panel.list).pipe(
    Option.map(change),
    Option.getOrUndefined,
  )
  return list === undefined ? $ : calls($, 'save', { list })
}

export const proxyUpdates = {
  ClickedProxies: ($: Step, { network }: Of<'ClickedProxies'>): Step =>
    $.model.fixturePreview ? $ : open($, network, Option.none()),
  ClosedProxies: ($: Step): Step => $.evolve({ proxyPanel: Option.none() }),
  ClickedNewProxy: ($: Step): Step =>
    withPanel($, panel => ({
      ...panel,
      note: '',
      good: '',
      form: Option.some(emptyForm(panel.kinds[0] ?? 'socks5')),
    })),
  ClosedProxyForm: ($: Step): Step =>
    withPanel($, panel => ({
      ...panel,
      note: '',
      good: '',
      asksName: false,
      form: Option.none(),
    })),
  UpdatedProxyField: (
    $: Step,
    { field, value }: Of<'UpdatedProxyField'>,
  ): Step =>
    withPanel($, panel => ({
      ...panel,
      note: '',
      good: '',
      asksName: false,
      form: Option.map(panel.form, form => {
        if (field !== 'kind') {
          return { ...form, [field]: value }
        }
        const kind = ProxyKind.literals.find(known => known === value)
        return kind === undefined ? form : { ...form, kind }
      }),
    })),
  SavedProxy: ($: Step): Step => {
    const form = Option.flatMap($.model.proxyPanel, panel => panel.form)
    if (Option.isNone(form)) {
      return $
    }
    const proxy = proxyOf(form.value)
    return typeof proxy === 'string'
      ? withPanel($, panel => ({ ...panel, note: proxy }))
      : saves($, ({ proxies }) => ({
          proxies: [...proxies, proxy],
          using: proxies.length,
        }))
  },
  ChoseProxy: ($: Step, { at }: Of<'ChoseProxy'>): Step =>
    at === undefined
      ? withPanel($, panel => ({
          ...panel,
          asksNone: true,
          note: '',
          good: '',
        }))
      : saves($, ({ proxies }) => ({ proxies, using: at })),
  AnsweredNoProxy: ($: Step, { yes }: Of<'AnsweredNoProxy'>): Step =>
    yes
      ? saves($, ({ proxies }) => ({ proxies }))
      : withPanel($, panel => ({ ...panel, asksNone: false })),
  // The one in use is not removed: that would be going straight, unasked.
  RemovedProxy: ($: Step, { at }: Of<'RemovedProxy'>): Step =>
    saves($, ({ proxies, using }) =>
      using === at
        ? undefined
        : {
            proxies: proxies.filter((_, index) => index !== at),
            ...(using === undefined
              ? {}
              : { using: using > at ? using - 1 : using }),
          },
    ),
  TriedProxy: ($: Step, { at }: Of<'TriedProxy'>): Step => {
    const proxy = Option.flatMap($.model.proxyPanel, panel => panel.list).pipe(
      Option.map(list => list.proxies[at]),
      Option.getOrUndefined,
    )
    return proxy === undefined ? $ : calls($, 'try', { proxy })
  },
  AskedProxyName: ($: Step): Step =>
    withPanel($, panel => ({ ...panel, asksName: true, note: '', good: '' })),
  AnsweredProxyName: ($: Step, { yes }: Of<'AnsweredProxyName'>): Step => {
    const form = Option.flatMap($.model.proxyPanel, panel => panel.form)
    return yes && Option.isSome(form)
      ? calls($, 'lookUp', { server: form.value.server.trim() })
      : withPanel($, panel => ({ ...panel, asksName: false }))
  },
  AnsweredProxyCall: (
    $: Step,
    { network, call, value }: Of<'AnsweredProxyCall'>,
  ): Step =>
    withPanel(
      $,
      panel => {
        const odd = {
          ...panel,
          busy: false,
          note: t('The network answered something unexpected.'),
        }
        switch (call) {
          case 'kinds':
            return Option.match(
              Schema.decodeUnknownOption(Schema.Array(ProxyKind))(value),
              { onNone: () => odd, onSome: kinds => ({ ...panel, kinds }) },
            )
          case 'list':
          case 'save':
            return Option.match(Schema.decodeUnknownOption(ProxyList)(value), {
              onNone: () => odd,
              onSome: list => ({
                ...panel,
                busy: false,
                list: Option.some(list),
                form: call === 'save' ? Option.none() : panel.form,
              }),
            })
          case 'try':
            return {
              ...panel,
              busy: false,
              good: t('It works: the answer took {count} ms.', {
                count: Number(value),
              }),
            }
          case 'lookUp': {
            const [address] = Option.getOrElse(
              Schema.decodeUnknownOption(Schema.Array(Schema.String))(value),
              () => [],
            )
            return address === undefined
              ? odd
              : {
                  ...panel,
                  busy: false,
                  good: t('The address was found.'),
                  form: Option.map(panel.form, form => ({
                    ...form,
                    server: address,
                  })),
                }
          }
        }
      },
      network,
    ),
  FailedProxyCall: (
    $: Step,
    { network, call, error }: Of<'FailedProxyCall'>,
  ): Step =>
    withPanel(
      $,
      panel => ({
        ...panel,
        busy: false,
        note: error,
        // A list that cannot be read can still be written anew; until then
        // the network is offline, so none of the choices is the one in use.
        list:
          call === 'list'
            ? Option.some({ proxies: [], using: -1 })
            : panel.list,
      }),
      network,
    ),
}

/** A tapped link that is a proxy's: the form, filled in, to be agreed to. */
export const openProxyLink = ($: Step, network: Network, proxy: Proxy): Step =>
  open($, network, Option.some(formOf(proxy)))

export const proxyBack = (model: Model): Option.Option<Message> =>
  Option.map(model.proxyPanel, panel => {
    if (panel.asksName) {
      return Message.AnsweredProxyName({ yes: false })
    }
    if (panel.asksNone) {
      return Message.AnsweredNoProxy({ yes: false })
    }
    return Option.isSome(panel.form)
      ? Message.ClosedProxyForm()
      : Message.ClosedProxies()
  })

// The view.

const kindName = (network: Network): Readonly<Record<ProxyKind, string>> => ({
  secret:
    network === 'telegram'
      ? 'MTProto'
      : t("{network}'s own", { network: networkName[network] }),
  socks5: 'SOCKS5',
  http: 'HTTP',
})

const formView = (panel: ProxyPanel, form: ProxyForm, h: H) => {
  const names = kindName(panel.network)
  const field = (
    name: Of<'UpdatedProxyField'>['field'],
    label: string,
    value: string,
    type: 'text' | 'password' | 'number' = 'text',
  ) =>
    panelField(
      { label, value, type, disabled: panel.busy },
      written => Message.UpdatedProxyField({ field: name, value: written }),
      h,
    )
  const server = form.server.trim()
  return h.div
    .key('form')
    .class('flex flex-col gap-3')
    .children(
      panelSelect(
        {
          label: t('Kind'),
          value: form.kind,
          options: (panel.kinds.length === 0 ? [form.kind] : panel.kinds).map(
            kind => [kind, names[kind]] as const,
          ),
          disabled: panel.busy,
        },
        value => Message.UpdatedProxyField({ field: 'kind', value }),
        h,
      ),
      field('server', t('Address'), form.server),
      server !== '' && !isAddress(server)
        ? panel.asksName
          ? h.div
              .key('ask-name')
              .class('flex flex-col gap-1')
              .attrs({
                role: 'alertdialog',
                'aria-label': t('Look up the name?'),
              })
              .children(
                panelHint(
                  t('Your DNS server will learn that you look for {server}.', {
                    server,
                  }),
                  h,
                ),
                h.div
                  .class('flex justify-end gap-1')
                  .children(
                    panelButton(
                      t('Cancel'),
                      Message.AnsweredProxyName({ yes: false }),
                      false,
                      h,
                    ),
                    panelButton(
                      t('Look up'),
                      Message.AnsweredProxyName({ yes: true }),
                      false,
                      h,
                    ),
                  ),
              )
          : panelButton(
              t('Look up its address'),
              Message.AskedProxyName(),
              panel.busy,
              h,
            )
        : null,
      field('port', t('Port'), form.port, 'number'),
      form.kind === 'secret'
        ? field('secret', t('Secret'), form.secret, 'password')
        : null,
      form.kind === 'secret' ? null : field('user', t('User name'), form.user),
      form.kind === 'secret'
        ? null
        : field('password', t('Password'), form.password, 'password'),
      h.div
        .class('flex justify-end gap-1')
        .children(
          panelButton(t('Cancel'), Message.ClosedProxyForm(), panel.busy, h),
          panelButton(t('Save and use'), Message.SavedProxy(), panel.busy, h),
        ),
    )
}

const listView = (panel: ProxyPanel, list: ProxyList, h: H) => {
  const name = networkName[panel.network]
  const kinds = kindName(panel.network)
  const choice = (label: string, chosen: boolean, message: Message) =>
    h.label
      .class(
        'flex min-w-0 flex-1 cursor-pointer items-center gap-2 text-[15px]',
      )
      .children(
        h.input
          .attrs({ type: 'radio', name: 'proxy', 'aria-label': label })
          .prop('checked', chosen)
          .disabled(panel.busy)
          .on('change', message),
        h.span.class('min-w-0 truncate').children(label),
      )
  return h.div
    .key('list')
    .class('flex flex-col gap-3')
    .children(
      panel.asksNone
        ? h.div
            .key('ask-none')
            .class('flex flex-col gap-1')
            .attrs({
              role: 'alertdialog',
              'aria-label': t('Go without a proxy?'),
            })
            .children(
              h.p
                .class('m-0 text-[15px]')
                .children(
                  t(
                    'Without a proxy {network} sees your own address, and your provider sees that you use {network}.',
                    { network: name },
                  ),
                ),
              h.div
                .class('flex justify-end gap-1')
                .children(
                  panelButton(
                    t('Cancel'),
                    Message.AnsweredNoProxy({ yes: false }),
                    false,
                    h,
                  ),
                  dangerButton(
                    t('Go without'),
                    Message.AnsweredNoProxy({ yes: true }),
                    false,
                    h,
                  ),
                ),
            )
        : null,
      h.div
        .class('flex flex-col gap-2')
        .attrs({ role: 'radiogroup', 'aria-label': t('Proxies') })
        .children(
          choice(
            t('No proxy'),
            list.using === undefined,
            Message.ChoseProxy({ at: undefined }),
          ),
          list.proxies.map((proxy, at) => {
            const label = `${kinds[proxy.kind]} ${proxy.server}:${proxy.port}`
            return h.div
              .key(`${at}-${label}`)
              .class('flex items-center gap-1')
              .children(
                choice(label, list.using === at, Message.ChoseProxy({ at })),
                panelButton(
                  t('Try##a proxy'),
                  Message.TriedProxy({ at }),
                  panel.busy,
                  h,
                  t('Try {proxy}', { proxy: label }),
                ),
                list.using === at
                  ? null
                  : dangerButton(
                      t('Remove'),
                      Message.RemovedProxy({ at }),
                      panel.busy,
                      h,
                      t('Remove {proxy}', { proxy: label }),
                    ),
              )
          }),
        ),
      panelButton(t('Add a proxy'), Message.ClickedNewProxy(), panel.busy, h),
    )
}

/** The panel with a network's proxies, over everything, while open. */
export const proxyDialog = (model: Model, h: H): View.Input<Message> => {
  const panel = Option.getOrUndefined(model.proxyPanel)
  if (panel === undefined) {
    return null
  }
  const name = networkName[panel.network]
  const form = Option.getOrUndefined(panel.form)
  const list = Option.getOrUndefined(panel.list)
  return h.div
    .class(
      'fixed inset-0 z-100 flex items-center justify-center bg-black/45 p-4',
    )
    .children(
      h.div
        .class(
          'tg-proxies animate-menu-in flex max-h-[calc(100dvh-2rem)] w-full max-w-[28rem] flex-col gap-3 overflow-y-auto rounded-tg-panel bg-tg-panel p-4 text-tg-text shadow-tg-panel',
        )
        .attrs({
          role: 'dialog',
          'aria-modal': 'true',
          'aria-label': t('Proxy for {network}', { network: name }),
          'aria-busy': panel.busy ? 'true' : 'false',
        })
        .children(
          h.div.class('flex items-center gap-2').children(
            h.h2
              .class('m-0 min-w-0 flex-1 truncate text-[18px] font-semibold')
              .children(t('Proxy for {network}', { network: name })),
            h.button
              .class(
                'flex size-9 cursor-pointer items-center justify-center rounded-tg-round border-0 bg-transparent text-tg-muted hover:bg-tg-hover',
              )
              .attrs({ type: 'button', 'aria-label': t('Close proxies') })
              .on('click', Message.ClosedProxies())
              .children(closeIcon(h)),
          ),
          panelHint(
            t(
              "For all your {network} accounts, and for {network} only: other networks, maps, links and a phone's push service go without it. While the proxy does not answer, {network} stays offline. That was checked on Linux, connection by connection, and not yet on a phone.",
              { network: name },
            ),
            h,
          ),
          panelNote(panel.note, h),
          panel.good === ''
            ? null
            : h.p
                .key('good')
                .class('m-0 text-[14px]')
                .attr('role', 'status')
                .children(panel.good),
          form === undefined
            ? list === undefined
              ? panelLoading(h)
              : listView(panel, list, h)
            : formView(panel, form, h),
        ),
    )
}

/** A button per network that has proxies, on the login screen. */
export const proxyButtons = (
  model: Model,
  networks: ReadonlyArray<Network>,
  h: H,
) =>
  proxyNetworks(model)
    .filter(network => networks.includes(network))
    .map(network =>
      h.button
        .key(`proxy-${network}`)
        .class(
          'cursor-pointer rounded-tg-button border-0 bg-transparent px-3 py-2 text-[15px] text-tg-primary hover:bg-tg-hover',
        )
        .attrs({ type: 'button' })
        .on('click', Message.ClickedProxies({ network }))
        .children(t('Proxy for {network}', { network: networkName[network] })),
    )

/** An account's way to its network's proxies, in the settings. */
export const proxyRow = (model: Model, network: Network, h: H) =>
  proxyNetworks(model).includes(network)
    ? settingsGroup(
        { key: 'proxy' },
        navRow(
          {
            icon: networkIcon(h, network, 'size-5'),
            title: t('Proxy for {network}', { network: networkName[network] }),
            message: Message.ClickedProxies({ network }),
          },
          h,
        ),
        h,
      )
    : null
