// Add account: the network list, and logging in to a network other than
// Telegram (Telegram's own login is loginView.ts).
//
// A network's worker adds its login view to `loginViews` when its client
// lands; the page shows it once the shell has that client (`Model.networks`,
// from desktop/src/networks.rs). Until then the network's view says its
// login comes with its client. The web shell has Telegram only: the others
// say they are in the desktop and Android apps.

import type { View } from 'effect/ui'
import type { Html } from 'effect/ui/html'

import { networkIcon } from './icons'
import type { Model } from './main'
import { Message } from './message'
import { NETWORKS, type Network, networkName } from './networks'

type OtherNetwork = Exclude<Network, 'telegram'>

type LoginView = (model: Model, h: Html.H<Message>) => View.Input<Message>

const titleClass = 'text-center text-[1.6rem] font-semibold tracking-[-0.02em]'

const noteClass = 'text-tg-muted text-center text-[15px] leading-6'

const markClass =
  'flex shrink-0 items-center justify-center rounded-full bg-tg-primary text-tg-primary-text'

// As Telegram's QR steps (loginView.ts): numbered circles.
const stepClass =
  'flex gap-3 [counter-increment:step] before:flex before:size-[1.4rem] before:shrink-0 before:items-center before:justify-center before:rounded-[999px] before:bg-[color-mix(in_srgb,var(--tg-primary)_16%,transparent)] before:text-[12px] before:font-semibold before:text-tg-primary before:content-[counter(step)]'

/**
 * WhatsApp: the account is linked as one of the phone's devices, by
 * scanning a QR code the app turns over every 20 seconds (main.ts polls it;
 * crates/whatsapp asks WhatsApp for new codes when they run out).
 */
const whatsappLogin: LoginView = (model, h) => {
  const image = model.login._tag === 'Network' ? model.login.image : undefined
  return h.div
    .class('flex w-full flex-col items-center gap-4')
    .children(
      image === undefined
        ? h.p
            .class(noteClass)
            .attr('role', 'status')
            .children('Getting a code from WhatsApp…')
        : h.img
            .class('w-64 rounded-2xl bg-[#f4f8fb] p-3')
            .attrs({ src: image, alt: 'WhatsApp login QR code' }),
      h.p
        .class(noteClass)
        .children('Scan with WhatsApp on your phone to link this app.'),
      h.ol
        .class(
          'm-0 flex w-full list-none flex-col gap-[0.55rem] p-0 text-[15px] leading-[1.35] text-tg-text [counter-reset:step]',
        )
        .children(
          h.li.class(stepClass).children('Open WhatsApp on your phone'),
          h.li
            .class(stepClass)
            .children('Go to Settings → Linked devices → Link a device'),
          h.li
            .class(stepClass)
            .children('Point your phone at this screen to scan the code'),
        ),
    )
}

/**
 * Messenger: the person logs in on Facebook's own page, in a window the
 * shell opens (desktop/src/messenger_login.rs). main.ts polls it until
 * Facebook has let them in, and the window closes by itself.
 */
const messengerLogin: LoginView = (model, h) =>
  h.div.class('flex w-full flex-col items-center gap-4').children(
    h.p
      .class(noteClass)
      .attr('role', 'status')
      .children(
        model.login._tag === 'Network' && model.login.id !== undefined
          ? 'Log in to Facebook in the window that opened.'
          : 'Opening Facebook’s login page…',
      ),
    h.p
      .class(noteClass)
      .children(
        'You give your password to Facebook only. The window closes once you are in.',
      ),
  )

/**
 * TikTok: as Messenger, on TikTok's own page in a window the shell opens
 * (desktop/src/tiktok_login.rs). The window goes nowhere but TikTok, so the
 * logins that pass through Google, Facebook or Apple do not work in it.
 */
const tiktokLogin: LoginView = (model, h) =>
  h.div.class('flex w-full flex-col items-center gap-4').children(
    h.p
      .class(noteClass)
      .attr('role', 'status')
      .children(
        model.login._tag === 'Network' && model.login.id !== undefined
          ? 'Log in to TikTok in the window that opened.'
          : 'Opening TikTok’s login page…',
      ),
    h.p
      .class(noteClass)
      .children(
        'Use a QR code, or your phone, email or username. Continuing with Google, Facebook or Apple does not work here.',
      ),
    h.p
      .class(noteClass)
      .children(
        'You give your password to TikTok only. The window closes once you are in.',
      ),
  )

/** Each network's login, by its worker. */
const loginViews: { readonly [N in OtherNetwork]?: LoginView } = {
  whatsapp: whatsappLogin,
  messenger: messengerLogin,
  tiktok: tiktokLogin,
}

/** What the web shell says of every network but Telegram. */
export const IN_THE_APPS = 'Available in the desktop and Android apps'

/** Why a network cannot be logged in to here, or undefined when it can. */
const unavailable = (model: Model, network: Network): string | undefined =>
  network === 'telegram'
    ? undefined
    : !model.inApp
      ? IN_THE_APPS
      : model.networks.includes(network) && loginViews[network] !== undefined
        ? undefined
        : `The ${networkName[network]} login arrives with its client.`

/** Whether the page can log in to a network here (and so begins it). */
export const canLogIn = (model: Model, network: Network): boolean =>
  unavailable(model, network) === undefined

/** Add account's list: every network, each with its mark. */
export const networkChooser = (model: Model, h: Html.H<Message>) =>
  h.div.class('flex w-full flex-col items-center gap-4').children(
    h.h1.class(titleClass).children('Add account'),
    h.p.class(noteClass).children('Choose the network of the account.'),
    h.ul
      .class('m-0 flex w-full list-none flex-col gap-1 p-0')
      .attr('aria-label', 'Networks')
      .children(
        NETWORKS.map(network => {
          // In the browser only Telegram logs in; the list says so.
          const note = model.inApp ? undefined : unavailable(model, network)
          return h.li.key(network).children(
            h.button
              .class(
                'tg-network flex w-full cursor-pointer items-center gap-4 rounded-xl border-0 bg-transparent px-3 py-2.5 text-left text-tg-text hover:bg-tg-hover disabled:opacity-50',
              )
              .attrs({ type: 'button', 'aria-label': networkName[network] })
              .disabled(model.status === 'Busy')
              .on('click', Message.ClickedNetwork({ network }))
              .children(
                h.span
                  .class(`${markClass} size-10`)
                  .children(networkIcon(h, network, 'size-[1.35rem]')),
                h.span
                  .class('flex min-w-0 flex-col')
                  .children(
                    h.span
                      .class('text-[16px] font-medium')
                      .children(networkName[network]),
                    note === undefined
                      ? null
                      : h.span
                          .class('text-[14px] text-tg-muted')
                          .children(note),
                  ),
              ),
          )
        }),
      ),
  )

/** Logging in to a network other than Telegram. */
export const networkLogin = (
  model: Model,
  network: OtherNetwork,
  h: Html.H<Message>,
) => {
  const view = loginViews[network]
  const note = unavailable(model, network)
  return h.div.class('flex w-full flex-col items-center gap-4').children(
    h.span
      .class(`${markClass} size-[6.5rem]`)
      .children(networkIcon(h, network, 'size-[3.25rem]')),
    h.h1.class(titleClass).children(networkName[network]),
    note === undefined && view !== undefined
      ? view(model, h)
      : h.p
          .class(noteClass)
          .attr('role', 'status')
          .children(note ?? ''),
    h.button
      .class(
        'bg-transparent px-2 py-[0.35rem] text-[15px] font-medium uppercase tracking-[0.04em] text-tg-primary disabled:opacity-50',
      )
      .attrs({ type: 'button' })
      .disabled(model.status === 'Busy')
      .on('click', Message.ClickedAddAccount())
      .children('Other networks'),
  )
}
