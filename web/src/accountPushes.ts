/**
 * An account's notifications on this Android phone, on its page of the
 * settings: a switch for it alone, and how its pushes stand
 * (`push_state`, crates/account-kit/src/push.rs), so that it can be seen
 * whether the network has this phone's address and sends anything there.
 */
import * as Option from 'effect/Option'
import type { Html } from 'effect/ui/html'

import type { AccountPanel, PushState } from './accountPanelSchema'
import { clockOf } from './dates'
import { quietAccounts } from './duplicates'
import type { Model } from './main'
import { Message } from './message'
import { networkName } from './networks'
import { settingsGroup } from './settingsParts'
import { switchRow } from './switchRow'
import { t, told } from './words'

const standing = (
  state: PushState,
  network: string,
  now: number,
): ReadonlyArray<string> => [
  !state.address
    ? t(
        'This phone has no address for notifications yet. It comes from an app such as Sunup.',
      )
    : state.given !== undefined
      ? t('{network} took this phone’s address: {when}.', {
          network,
          when: clockOf(state.given, now),
        })
      : state.refused !== undefined
        ? t('{network} did not take this phone’s address: {why}.', {
            network,
            why: told(state.refused),
          })
        : t('{network} is given this phone’s address when it connects next.', {
            network,
          }),
  state.last === undefined
    ? t('No push has come yet.')
    : t('Last push: {when}.', { when: clockOf(state.last, now) }),
]

/** The switch, on the account's page. */
export const accountNotices = (
  model: Model,
  account: Model['accounts'][number],
  panel: AccountPanel,
  h: Html.H<Message>,
) => {
  if (!model.androidApp) {
    return null
  }
  const on = !quietAccounts(model).includes(account.id)
  const state = Option.getOrUndefined(panel.pushes)
  const hint = !on
    ? t('This phone shows no notifications of this account.')
    : state === undefined
      ? undefined
      : standing(state, networkName[account.network], model.now).join(' ')
  return settingsGroup(
    { key: 'notices', ...(hint === undefined ? {} : { hint }) },
    switchRow(
      null,
      t('Notifications on this phone'),
      '',
      on,
      Message.ToggledAccountNotices({ accountId: account.id }),
      h,
    ),
    h,
  )
}
