// Slack's login (networkLogin.ts). Slack's own way in for an app like this
// one is an app of the person's, in their own workspace: they make it from
// the description in slackManifest.json and paste its two keys here
// (crates/slack, docs/plans/new-networks.md).

import * as Redacted from 'effect/Redacted'
import type { View } from 'effect/ui'
import type { Html } from 'effect/ui/html'

import type { Login } from './login'
import type { Model } from './main'
import { Message } from './message'
import type { Network } from './networks'
import manifest from './slackManifest.json'
import { t } from './words'

type NetworkLogin = Login & { readonly _tag: 'Network' }

/** How many keys Slack's login takes. */
export const LOGIN_KEYS = 2

/** Whether a network logs in with keys its site gave the person. */
export const takesKeys = (network: Network): boolean => network === 'slack'

/** Whether every key is typed. */
export const givesKeys = (login: NetworkLogin): boolean =>
  takesKeys(login.network) &&
  login.keys?.length === LOGIN_KEYS &&
  login.keys.every(key => Redacted.value(key).trim() !== '')

/** Slack's page for making an app, filled in from the description. */
export const SLACK_APP_PAGE = `https://api.slack.com/apps?new_app=1&manifest_json=${encodeURIComponent(
  JSON.stringify(manifest),
)}`

const noteClass = 'text-tg-muted text-center text-[15px] leading-6'

const stepClass =
  'relative pl-[2.15rem] [counter-increment:step] before:absolute before:left-0 before:top-0 before:flex before:size-[1.4rem] before:items-center before:justify-center before:rounded-tg-badge before:bg-[color-mix(in_srgb,var(--tg-primary)_16%,transparent)] before:text-[12px] before:font-semibold before:text-tg-primary before:content-[counter(step)]'

const fieldClass =
  'w-full rounded-tg-field-lg border border-tg-border bg-transparent px-4 py-3 text-[16px] text-tg-text outline-none placeholder:text-tg-muted focus:border-tg-primary'

const primaryClass =
  'w-full rounded-tg-button-lg bg-tg-primary px-4 py-[0.8rem] text-[15px] font-semibold case-tg-action tracking-tg-action text-tg-primary-text disabled:opacity-50'

const keyField = (
  model: Model,
  h: Html.H<Message>,
  place: number,
  label: string,
  begins: string,
) => {
  const key =
    model.login._tag === 'Network' ? model.login.keys?.[place] : undefined
  return h.input
    .class(fieldClass)
    .attrs({
      type: 'password',
      autocomplete: 'off',
      spellcheck: 'false',
      placeholder: `${label} (${begins}…)`,
      'aria-label': label,
    })
    .disabled(model.status === 'Busy')
    .value(key === undefined ? '' : Redacted.value(key))
    .on('input', ({ value }) =>
      Message.UpdatedLoginKey({ place, value: Redacted.make(value) }),
    )
}

export const slackLogin = (
  model: Model,
  h: Html.H<Message>,
): View.Input<Message> => {
  const busy = model.status === 'Busy'
  const ready = model.login._tag === 'Network' && givesKeys(model.login)
  return h.div.class('flex w-full flex-col items-center gap-4').children(
    h.p
      .class(noteClass)
      .children(
        t(
          'Slack gives your chats to an app you make in your own workspace. It takes a few minutes, once for each workspace and device.',
        ),
      ),
    h.ol
      .class(
        'm-0 flex w-full list-none flex-col gap-[0.55rem] p-0 text-[15px] leading-[1.35] text-tg-text [counter-reset:step]',
      )
      .children(
        h.li.class(stepClass).children(
          h.a
            .class('font-medium text-tg-primary')
            .attrs({
              href: SLACK_APP_PAGE,
              target: '_blank',
              rel: 'noopener noreferrer',
            })
            .children(t('Make the app on Slack’s page')),
          t(': choose your workspace, then Next and Create'),
        ),
        h.li
          .class(stepClass)
          .children(
            t(
              'In Basic Information → App-Level Tokens, generate a token with the scope connections:write and copy it',
            ),
          ),
        h.li
          .class(stepClass)
          .children(
            t(
              'In Install App, install it to your workspace and copy the User OAuth Token',
            ),
          ),
      ),
    h.form
      .class('flex w-full flex-col gap-3')
      .on('submit', Message.SubmittedLoginKeys(), { preventDefault: true })
      .children(
        keyField(model, h, 0, 'App-Level Token', 'xapp-'),
        keyField(model, h, 1, t('User OAuth Token'), 'xoxp-'),
        h.button
          .class(primaryClass)
          .attrs({ type: 'submit' })
          .disabled(busy || !ready)
          .children(busy ? t('Logging in…') : t('Log in')),
      ),
    h.p
      .class(noteClass)
      .children(
        t(
          'The keys open your Slack chats. They stay on this device: give them to nobody. Some workspaces need an administrator to approve the app.',
        ),
      ),
  )
}
