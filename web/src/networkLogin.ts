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

import { emojiImage } from './emoji'
import {
  chatIcon,
  devicesIcon,
  globeIcon,
  networkIcon,
  phoneIcon,
  qrIcon,
  userIcon,
} from './icons'
import type { Login, LoginMethod } from './login'
import { type LoginWay, loginWays } from './loginWays'
import type { Model } from './main'
import { Message } from './message'
import { NETWORKS, type Network, isExperimental, networkName } from './networks'
import { isPasting, ownPageWay, pasteLogin, pasteWays } from './pasteLogin'
import { phoneFields } from './phoneForm'
import { slackLogin } from './slackLogin'
import { english, t } from './words'

type OtherNetwork = Exclude<Network, 'telegram'>

type LoginView = (model: Model, h: Html.H<Message>) => View.Input<Message>

const titleClass = 'text-center text-[1.6rem] font-semibold tracking-[-0.02em]'

const noteClass = 'text-tg-muted text-center text-[15px] leading-6'

const markClass =
  'flex shrink-0 items-center justify-center rounded-tg-avatar bg-tg-primary text-tg-primary-text'

// As Telegram's QR steps (loginView.ts): numbered circles.
const stepClass =
  'flex gap-3 [counter-increment:step] before:flex before:size-[1.4rem] before:shrink-0 before:items-center before:justify-center before:rounded-tg-badge before:bg-[color-mix(in_srgb,var(--tg-primary)_16%,transparent)] before:text-[12px] before:font-semibold before:text-tg-primary before:content-[counter(step)]'

/** Linking this app as one of the phone's devices, by a QR code the phone scans. */
const codeLogin =
  (way: {
    readonly app: string
    readonly steps: ReadonlyArray<string>
    readonly note?: string
  }): LoginView =>
  (model, h) => {
    const image = model.login._tag === 'Network' ? model.login.image : undefined
    return h.div.class('flex w-full flex-col items-center gap-4').children(
      image === undefined
        ? h.p
            .class(noteClass)
            .attr('role', 'status')
            .children(t('Getting a code from {app}…', { app: way.app }))
        : h.img.class('w-64 rounded-tg-panel bg-[#f4f8fb] p-3').attrs({
            src: image,
            alt: t('{app} login QR code', { app: way.app }),
          }),
      h.p.class(noteClass).children(
        t('Scan with {app} on your phone to link this app.', {
          app: way.app,
        }),
      ),
      h.ol
        .class(
          'm-0 flex w-full list-none flex-col gap-[0.55rem] p-0 text-[15px] leading-[1.35] text-tg-text [counter-reset:step]',
        )
        .children(
          way.steps.map(step => h.li.class(stepClass).children(t(step))),
        ),
      way.note === undefined
        ? null
        : h.p.class(noteClass).children(t(way.note)),
    )
  }

/**
 * WhatsApp: the account is linked as one of the phone's devices, by
 * scanning a QR code the app turns over every 20 seconds (main.ts polls it;
 * crates/whatsapp asks WhatsApp for new codes when they run out).
 */
const whatsappQr = codeLogin({
  app: 'WhatsApp',
  steps: [
    english('Open WhatsApp on your phone'),
    english('Go to Settings → Linked devices → Link a device'),
    english('Point your phone at this screen to scan the code'),
  ],
})

/** "ABCD-2345", as WhatsApp's own field shows it. */
export const spelledCode = (code: string): string => {
  const plain = code.replace(/[^A-Za-z0-9]/gu, '')
  return plain.length === 8 ? `${plain.slice(0, 4)}-${plain.slice(4)}` : code
}

/** The number whose phone is told to ask for a code. */
const whatsappNumber: LoginView = (model, h) =>
  h.div
    .key('number')
    .class('flex w-full flex-col items-center gap-4')
    .children(
      h.p
        .class(noteClass)
        .children(
          t(
            'Enter the phone number of your WhatsApp. You get a code to type in WhatsApp there, also when it is on this same phone.',
          ),
        ),
      phoneFields(model, Message.ClickedPhoneLogin(), h),
      h.button
        .class(primaryClass)
        .attrs({ type: 'button' })
        .disabled(model.status === 'Busy')
        .on('click', Message.ClickedPhoneLogin())
        .children(t('Next')),
    )

const whatsappCode = (code: string, h: Html.H<Message>) =>
  h.div
    .key('code')
    .class('flex w-full flex-col items-center gap-4')
    .children(
      h.p
        .class(
          'm-0 font-mono text-[2rem] font-semibold tracking-[0.12em] select-all',
        )
        .attrs({
          role: 'status',
          'aria-label': t('Code {code}', { code: spelledCode(code) }),
        })
        .children(spelledCode(code)),
      h.ol
        .class(
          'm-0 flex w-full list-none flex-col gap-[0.55rem] p-0 text-[15px] leading-[1.35] text-tg-text [counter-reset:step]',
        )
        .children(
          h.li
            .class(stepClass)
            .children(
              t(
                'Open WhatsApp on your phone. It may show a notification that asks for the code: tap it, and skip the next step',
              ),
            ),
          h.li
            .class(stepClass)
            .children(
              t(
                'Go to Settings → Linked devices → Link a device → Link with phone number instead',
              ),
            ),
          h.li.class(stepClass).children(t('Type this code there')),
        ),
      h.p
        .class(noteClass)
        .children(
          t(
            'A code lasts about three minutes, then a new one comes by itself.',
          ),
        ),
    )

/**
 * WhatsApp: a QR code, or a code typed on the phone, for a phone that cannot
 * scan this screen: it has no camera to spare, or this is its own screen.
 */
const whatsappLogin: LoginView = (model, h) => {
  if (model.login._tag !== 'Network') {
    return null
  }
  const { code, id, method } = model.login
  const byNumber = method === 'Phone'
  const failed = model.error !== ''
  return h.div.class('flex w-full flex-col items-center gap-4').children(
    !byNumber
      ? whatsappQr(model, h)
      : id === undefined
        ? whatsappNumber(model, h)
        : failed
          ? h.button
              .class(primaryClass)
              .attrs({ type: 'button' })
              .on(
                'click',
                Message.ClickedNetwork({
                  network: 'whatsapp',
                  method: 'Phone',
                }),
              )
              .children(t('Try again'))
          : whatsappCode(code ?? '', h),
  )
}

/** Signal: linked as WhatsApp is. Only what is sent from then on comes here. */
const signalCode = codeLogin({
  app: 'Signal',
  steps: [
    english('Open Signal on your phone'),
    english('Go to Settings → Linked devices → Link a new device'),
    english(
      'Point your phone at this screen, and choose not to transfer messages',
    ),
  ],
  note: english(
    'Older messages stay on your phone: only new ones appear here. A code lasts 90 seconds, then a new one comes by itself.',
  ),
})

/**
 * The same in the Android app, most likely on the phone that has Signal.
 * Signal takes the code from its camera only: the code's link, opened on the
 * phone, just says to scan (its DeviceProvisioningActivity), and its scanner
 * reads no saved picture. So the code has to get onto another screen.
 */
const signalCodeOnPhone = codeLogin({
  app: 'Signal',
  steps: [
    english(
      'If Signal is on another phone, scan this code there: Settings → Linked devices → Link a new device',
    ),
    english(
      'If it is on this phone, take a second device with a camera: a phone, a tablet or a laptop',
    ),
    english(
      'Find Link a new device in Signal first, then come back here for a fresh code',
    ),
    english(
      'Photograph this code with the second device, and scan that photo with Signal within 90 seconds',
    ),
    english('Choose not to transfer messages, and come straight back here'),
  ],
  note: english(
    'Signal cannot scan the screen it is on, and takes no link or saved picture. Older messages stay on your phone: only new ones appear here.',
  ),
})

/** Signal's code; once linking has failed, a way to begin again. */
const signalLogin: LoginView = (model, h) =>
  model.error === ''
    ? (model.androidApp ? signalCodeOnPhone : signalCode)(model, h)
    : h.button
        .class(primaryClass)
        .attrs({ type: 'button' })
        .disabled(model.status === 'Busy')
        .on('click', Message.ClickedNetwork({ network: 'signal' }))
        .children(t('Try again'))

const primaryClass =
  'w-full rounded-tg-button-lg bg-tg-primary px-4 py-[0.8rem] text-[15px] font-semibold case-tg-action tracking-tg-action text-tg-primary-text disabled:opacity-50'

/**
 * Messenger, Instagram and TikTok: the person logs in on the network's own
 * page, in a window the shell opens (desktop/src/messenger_login.rs,
 * instagram_login.rs and tiktok_login.rs). main.ts polls it until the
 * network has let them in, and the window closes by itself.
 *
 * `how` says which of the page's ways in work there: TikTok's window goes
 * nowhere but TikTok, so logins through Google, Facebook or Apple do not.
 */
const windowLogin =
  (site: string, how?: string): LoginView =>
  (model, h) =>
    h.div.class('flex w-full flex-col items-center gap-4').children(
      h.p
        .class(noteClass)
        .attr('role', 'status')
        .children(
          model.login._tag === 'Network' && model.login.id !== undefined
            ? t('Log in to {site} in the window that opened.', { site })
            : t('Opening {site}’s login page…', { site }),
        ),
      how === undefined ? null : h.p.class(noteClass).children(t(how)),
      h.p
        .class(noteClass)
        .children(
          t(
            'You give your password to {site} only. The window closes once you are in, and your chats load here: that can take a minute.',
            { site },
          ),
        ),
    )

/**
 * Discord by QR code: Discord's phone app scans it (Remote Auth). The code
 * lasts until the gateway closes; Try again asks for a new one.
 */
const discordQr: LoginView = (model, h) => {
  const image = model.login._tag === 'Network' ? model.login.image : undefined
  return h.div.class('flex w-full flex-col items-center gap-4').children(
    image === undefined
      ? h.p
          .class(noteClass)
          .attr('role', 'status')
          .children(
            model.status === 'Busy'
              ? t('Getting a code from Discord…')
              : t('Scan a QR code with Discord on your phone.'),
          )
      : h.img
          .class('w-64 rounded-tg-panel bg-[#f4f8fb] p-3')
          .attrs({ src: image, alt: t('Discord login QR code') }),
    image === undefined && model.status !== 'Busy'
      ? null
      : h.p
          .class(noteClass)
          .children(t('Scan with Discord on your phone to log in here.')),
    h.ol
      .class(
        'm-0 flex w-full list-none flex-col gap-[0.55rem] p-0 text-[15px] leading-[1.35] text-tg-text [counter-reset:step]',
      )
      .children(
        h.li.class(stepClass).children(t('Open Discord on your phone')),
        h.li.class(stepClass).children(t('Go to Settings → Scan QR Code')),
        h.li
          .class(stepClass)
          .children(t('Point your phone at this screen and confirm the login')),
      ),
  )
}

/**
 * Discord by email or phone and password, on Discord's own login page in a
 * window the shell opens, as Messenger’s.
 */
const discordWindow = windowLogin(
  'Discord',
  english(
    'Discord’s own checks, such as a code from your authenticator app or a captcha, appear in that window.',
  ),
)

/**
 * Discord: a QR code (its first way in), or Discord's login page in a
 * window. The person picks; Try again begins the way they picked again, and
 * the other way replaces the login under way (main.ts, ClickedNetwork).
 */
const discordLogin: LoginView = (model, h) => {
  const method = model.login._tag === 'Network' ? model.login.method : undefined
  const inWindow = method === 'Window'
  return h.div.class('flex w-full flex-col items-center gap-4').children(
    inWindow ? discordWindow(model, h) : discordQr(model, h),
    model.error === ''
      ? null
      : h.button
          .class(primaryClass)
          .attrs({ type: 'button' })
          .disabled(model.status === 'Busy')
          .on(
            'click',
            Message.ClickedNetwork({
              network: 'discord',
              ...(method === undefined ? {} : { method }),
            }),
          )
          .children(t('Try again')),
  )
}

/** Google Messages, before the emoji: what to set on the phone, and Google's page. */
const googleMessagesWindow = (
  login: Login & { readonly _tag: 'Network' },
  failed: boolean,
  h: Html.H<Message>,
) =>
  h.div.class('flex w-full flex-col items-center gap-4').children(
    h.p
      .class(noteClass)
      .attr('role', 'status')
      .children(
        failed
          ? t('The login did not finish.')
          : login.id === undefined
            ? choosesListing(login.network, login.method)
              ? t(
                  'Your phone keeps one website connected at a time: Messages for web, or this app on another device. As a tablet, this app works beside it; that is not yet tried with a real phone.',
                )
              : t('Opening Google’s login page…')
            : t('Log in to Google in the window that opened.'),
      ),
    h.ol
      .class(
        'm-0 flex w-full list-none flex-col gap-[0.55rem] p-0 text-[15px] leading-[1.35] text-tg-text [counter-reset:step]',
      )
      .children(
        h.li
          .class(stepClass)
          .children(
            t(
              'On your Android phone, open Google Messages, tap your picture, then Device pairing, and choose your Google account',
            ),
          ),
        h.li
          .class(stepClass)
          .children(
            t('Log in to that same account, and no other, in the window'),
          ),
        h.li
          .class(stepClass)
          .children(
            t(
              'Google then opens its Messages page and checks that a person is there. If the window asks for it, click once on an empty place in that page, and pair nothing in it',
            ),
          ),
        h.li
          .class(stepClass)
          .children(t('Pick on your phone the emoji that appears here')),
      ),
    h.p
      .class(noteClass)
      .children(
        t(
          'You give your password to Google only. This app keeps the login, which opens your whole Google account, on this device. If Google says that this browser or app may not be secure, it does not allow the login here.',
        ),
      ),
  )

/**
 * Whether Google Messages can still be told how to log in. The phone keeps
 * one website connected at a time, and tablets beside it: the login as a
 * tablet leaves Messages for web usable.
 */
const asksBeside = (
  model: Model,
  login: Login & { readonly _tag: 'Network' },
): boolean => login.emoji === undefined || model.error !== ''

/**
 * Whether the person says first how their phone is to list this app, before
 * Google's page opens: on a phone that page covers the whole screen, and as a
 * website this app takes the place of the one that was connected.
 */
export const choosesListing = (network: Network, method?: LoginMethod) =>
  network === 'googlemessages' && method === undefined

/** Google Messages: the emoji to pick on the phone, large. */
const googleMessagesEmoji = (emoji: string, h: Html.H<Message>) => {
  const image = emojiImage(emoji)
  return h.div
    .class('flex w-full flex-col items-center gap-4')
    .attr('role', 'status')
    .children(
      ...(emoji === ''
        ? [
            h.p
              .class(noteClass)
              .children(
                t(
                  'If Google’s window is still open, click once on an empty place in its page. Google checks there that a person is logging in, and the window then closes by itself.',
                ),
              ),
            h.p.class(noteClass).children(t('Waiting for your phone…')),
            h.p
              .class(noteClass)
              .children(
                t('Keep it on and connected, and open Google Messages on it.'),
              ),
            h.p
              .class(noteClass)
              .children(
                t('If it is this same phone, wait here for the emoji first.'),
              ),
          ]
        : [
            image === undefined
              ? h.span.class('text-[7rem] leading-none').children(emoji)
              : h.img.class('size-32').attrs({ src: image, alt: emoji }),
            h.p
              .class('text-center text-[17px] leading-6 text-tg-text')
              .children(
                t('Open Google Messages on your phone and tap this emoji.'),
              ),
            h.p
              .class(noteClass)
              .children(
                t(
                  'If it is this same phone, remember the emoji, switch to Google Messages, tap it there, and come back here. You have five minutes.',
                ),
              ),
          ]),
    )
}

/**
 * Google Messages: the person logs in to Google on its own page, in a
 * window, then picks on the phone the emoji shown here (crates/gmessages).
 */
const googleMessagesLogin: LoginView = (model, h) => {
  if (model.login._tag !== 'Network') {
    return null
  }
  const { login } = model
  const failed = model.error !== ''
  return h.div.class('flex w-full flex-col items-center gap-4').children(
    login.emoji === undefined
      ? googleMessagesWindow(login, failed, h)
      : failed
        ? null
        : googleMessagesEmoji(login.emoji, h),
    failed
      ? h.button
          .class(primaryClass)
          .attrs({ type: 'button' })
          .disabled(model.status === 'Busy')
          .on(
            'click',
            Message.ClickedNetwork({
              network: 'googlemessages',
              method: 'Window',
            }),
          )
          .children(t('Try again'))
      : null,
    asksBeside(model, login) && login.beside === true
      ? h.p
          .class(noteClass)
          .children(
            t(
              'Your phone will list this app as a tablet, so Messages for web can stay open beside it. Not yet tried with a real phone.',
            ),
          )
      : null,
  )
}

/** The other ways in that a network's own login has. */
const waysOf = (model: Model, h: Html.H<Message>): ReadonlyArray<LoginWay> => {
  const { login } = model
  if (login._tag !== 'Network') {
    return []
  }
  if (login.network === 'whatsapp') {
    return [
      login.method === 'Phone'
        ? {
            icon: qrIcon(h),
            title: t('Use a QR code instead'),
            message: Message.ClickedNetwork({
              network: 'whatsapp',
              method: 'Qr',
            }),
          }
        : {
            icon: phoneIcon(h),
            title: t('Link with a phone number instead'),
            message: Message.ClickedNetwork({
              network: 'whatsapp',
              method: 'Phone',
            }),
          },
    ]
  }
  if (login.network === 'discord') {
    return [
      login.method === 'Window'
        ? {
            icon: qrIcon(h),
            title: t('Use a QR code instead'),
            message: Message.ClickedNetwork({
              network: 'discord',
              method: 'Qr',
            }),
          }
        : {
            icon: userIcon(h),
            title: t('Log in with email or phone instead'),
            message: Message.ClickedNetwork({
              network: 'discord',
              method: 'Window',
            }),
          },
    ]
  }
  if (login.network === 'googlemessages' && asksBeside(model, login)) {
    if (login.id === undefined && choosesListing(login.network, login.method)) {
      return [
        {
          icon: devicesIcon(h),
          title: t('Log in as a tablet'),
          message: Message.ClickedNetwork({
            network: 'googlemessages',
            method: 'Window',
            beside: true,
          }),
        },
        {
          icon: globeIcon(h),
          title: t('Log in as a website'),
          message: Message.ClickedNetwork({
            network: 'googlemessages',
            method: 'Window',
            beside: false,
          }),
        },
      ]
    }
    const beside = login.beside === true
    return [
      {
        icon: beside ? globeIcon(h) : devicesIcon(h),
        title: beside
          ? t('Log in as a website instead')
          : t('I also use Messages for web: log in as a tablet instead'),
        message: Message.ClickedNetwork({
          network: 'googlemessages',
          method: 'Window',
          beside: !beside,
        }),
      },
    ]
  }
  return []
}

/** Each network's login, by its worker. */
const loginViews: { readonly [N in OtherNetwork]?: LoginView } = {
  whatsapp: whatsappLogin,
  discord: discordLogin,
  signal: signalLogin,
  googlemessages: googleMessagesLogin,
  googlechat: windowLogin('Google'),
  slack: slackLogin,
  linkedin: windowLogin(
    'LinkedIn',
    english(
      'Use your email or phone and password. Continuing with Google, Microsoft or Apple does not work here.',
    ),
  ),
  x: windowLogin(
    'X',
    english(
      'Use your email, phone or username and password. Continuing with Google or Apple does not work here.',
    ),
  ),
  messenger: windowLogin('Facebook'),
  instagram: windowLogin('Instagram'),
  tiktok: windowLogin(
    'TikTok',
    english(
      'Use a QR code, or your phone, email or username. Continuing with Google, Facebook or Apple does not work here.',
    ),
  ),
}

/** What the web shell says of every network but Telegram. */
export const IN_THE_APPS = english('Available in the desktop and Android apps')

/** Why a network cannot be logged in to here, or undefined when it can. */
const unavailable = (model: Model, network: Network): string | undefined =>
  network === 'telegram'
    ? undefined
    : !model.inApp
      ? t(IN_THE_APPS)
      : model.networks.includes(network) && loginViews[network] !== undefined
        ? undefined
        : t('The {network} login arrives with its client.', {
            network: networkName[network],
          })

/** What the login says of a network nobody has tried yet, and Add account in a word. */
const UNTRIED = english('Experimental: not yet tested with a real account')
const UNTRIED_SHORT = english('Experimental')

/** Whether Add account lists a network: an experimental one only where the shell has its client. */
const listed = (model: Model, network: Network): boolean =>
  !isExperimental(network) || (model.inApp && model.networks.includes(network))

/** Whether the page can log in to a network here (and so begins it). */
export const canLogIn = (model: Model, network: Network): boolean =>
  unavailable(model, network) === undefined

/**
 * Whether this shell logs in to more than Telegram: its first screen is then
 * the networks' list, which every login leads back to.
 */
export const choosesNetwork = (model: Model): boolean =>
  NETWORKS.some(network => network !== 'telegram' && canLogIn(model, network))

/** Back to the networks' list, from a login. */
export const otherNetworks = (h: Html.H<Message>): LoginWay => ({
  icon: chatIcon(h),
  title: t('Other networks'),
  message: Message.ClickedAddAccount(),
})

/** Add account's list: every network, each with its mark. */
export const networkChooser = (model: Model, h: Html.H<Message>) =>
  h.div.class('flex w-full flex-col items-center gap-4').children(
    h.h1.class(titleClass).children(t('Add account')),
    h.p.class(noteClass).children(t('Choose the network of the account.')),
    h.ul
      .class('m-0 flex w-full list-none flex-col gap-1 p-0')
      .attr('aria-label', t('Networks'))
      .children(
        NETWORKS.filter(network => listed(model, network)).map(network => {
          // In the browser only Telegram logs in; the list says so.
          const note = isExperimental(network)
            ? t(UNTRIED_SHORT)
            : model.inApp
              ? undefined
              : unavailable(model, network)
          return h.li.key(network).children(
            h.button
              .class(
                'tg-network flex w-full cursor-pointer items-center gap-4 rounded-tg-row border-0 bg-transparent px-3 py-2.5 text-left text-tg-text hover:bg-tg-hover disabled:opacity-50',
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
  const pastes = model.login._tag === 'Network' && isPasting(model.login)
  const view = pastes ? pasteLogin : loginViews[network]
  const note = unavailable(model, network)
  const hasQr =
    model.login._tag === 'Network' && model.login.image !== undefined
  return h.div.class('flex w-full flex-col items-center gap-4').children(
    hasQr
      ? null
      : h.span
          .class(`${markClass} size-[6.5rem]`)
          .children(networkIcon(h, network, 'size-[3.25rem]')),
    h.h1.class(titleClass).children(networkName[network]),
    isExperimental(network)
      ? h.p.class('text-tg-muted text-center text-[14px]').children(t(UNTRIED))
      : null,
    note === undefined && view !== undefined
      ? view(model, h)
      : h.p
          .class(noteClass)
          .attr('role', 'status')
          .children(note ?? ''),
    note === undefined
      ? loginWays(
          pastes
            ? 'Keys'
            : model.login._tag === 'Network'
              ? `${network} ${model.login.method ?? ''}`
              : network,
          pastes
            ? [ownPageWay(network, h)]
            : [...waysOf(model, h), ...pasteWays(network, h)],
          model.status === 'Busy',
          h,
        )
      : null,
  )
}
