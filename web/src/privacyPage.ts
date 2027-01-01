/**
 * Who may see and reach an account (`privacy`), with the people each
 * setting names, and the blocked ones (`blockedList`).
 */
import * as Option from 'effect/Option'
import type { Html } from 'effect/ui/html'

import type {
  AccountPanel,
  Audience,
  Named,
  PrivacyKey,
  PrivacySetting,
} from './accountPanelSchema'
import { Message } from './message'
import {
  panelActions,
  panelButton,
  panelField,
  panelLoading,
} from './panelParts'
import {
  actionRow,
  emptyRow,
  navRow,
  pickRow,
  settingsBody,
  settingsGroup,
  settingsHint,
  settingsPage,
  thingRow,
} from './settingsParts'
import { opensPage } from './settingsSchema'
import { switchRow } from './switchRow'
import { NAME, whoButton } from './whoButton'
import { english, t, told } from './words'

type H = Html.H<Message>

const settingName: Readonly<Record<PrivacyKey, string>> = {
  lastSeen: english('Last seen'),
  online: english('Online now'),
  photo: english('Profile photo'),
  bio: english('Bio'),
  birthday: english('Birthday'),
  number: english('Phone number'),
  foundByNumber: english('Finding you by your number'),
  forwards: english('Your name on forwarded messages'),
  messages: english('Writing to you first'),
  calls: english('Calls'),
  groups: english('Adding you to groups'),
  voice: english('Voice and video messages'),
  readReceipts: english('Read receipts'),
  stories: english('Stories'),
  activityStatus: english('Show when you’re online'),
}

const audienceName: Readonly<Record<Audience, string>> = {
  everyone: english('Everyone'),
  contacts: english('Contacts'),
  nobody: english('Nobody'),
}

const list = (people: ReadonlyArray<Named> | undefined) => people ?? []

/** The settings that are on or off, off for nobody. */
const isSwitch = (setting: PrivacySetting) => setting.key === 'activityStatus'

/** "Contacts, but for 2". */
const summary = (setting: PrivacySetting): string => {
  if (isSwitch(setting)) {
    return setting.audience === 'nobody' ? t('Off##switch') : t('On##switch')
  }
  const { length: always } = list(setting.always)
  const { length: never } = list(setting.never)
  return [
    t(audienceName[setting.audience]),
    ...(always > 0 ? [`+${always}`] : []),
    ...(never > 0 ? [`−${never}`] : []),
  ].join(' ')
}

const set = (
  setting: PrivacySetting,
  change: {
    readonly audience?: Audience
    readonly always?: ReadonlyArray<Named>
    readonly never?: ReadonlyArray<Named>
  },
): Message =>
  Message.AskedAccountCall({
    command: 'set_privacy',
    args: {
      key: setting.key,
      rule: {
        audience: change.audience ?? setting.audience,
        always: list(change.always ?? setting.always).map(({ user }) => user),
        never: list(change.never ?? setting.never).map(({ user }) => user),
      },
    },
    questions: [],
    act: '',
  })

const without = (people: ReadonlyArray<Named> | undefined, user: string) =>
  list(people).filter(known => known.user !== user)

const exceptions = (
  setting: PrivacySetting,
  which: 'always' | 'never',
  panel: AccountPanel,
  h: H,
) => {
  const people = list(setting[which])
  const title = which === 'always' ? t('Always allowed') : t('Never allowed')
  return settingsGroup(
    { title, ...(people.length === 0 ? {} : { list: title }) },
    people.length === 0
      ? emptyRow(t('No one is named.'), h)
      : people.map(person =>
          thingRow(
            named(panel.accountId, person, h),
            panelButton(
              t('Remove'),
              set(setting, { [which]: without(people, person.user) }),
              panel.busy,
              h,
              t('Remove {person}', { person: person.name }),
            ),
            h,
          ),
        ),
    h,
  )
}

/** Someone named in a list here: a tap opens their profile. */
const named = (accountId: string, person: Named, h: H) => ({
  key: person.user,
  title: person.name,
  titled: whoButton(
    { accountId, id: person.user, name: person.name },
    `${NAME} min-h-8 max-w-full truncate pointer-coarse:min-h-11`,
    h,
  ).children(person.name),
})

/** Finding someone to name in a setting. */
const finder = (setting: PrivacySetting, panel: AccountPanel, h: H) => {
  const query = panel.fields['who'] ?? ''
  const add = (person: Named, which: 'always' | 'never') => {
    const other = which === 'always' ? 'never' : 'always'
    return set(setting, {
      [which]: [...without(setting[which], person.user), person],
      [other]: without(setting[other], person.user),
    })
  }
  return settingsGroup(
    { key: 'find', title: t('Name someone') },
    [
      settingsBody(
        'who',
        [
          panelField(
            {
              label: t('Name, username or number'),
              value: query,
              disabled: panel.busy,
            },
            value => Message.UpdatedAccountField({ field: 'who', value }),
            h,
          ),
          panelActions(
            panelButton(
              t('Find'),
              Message.AskedAccountCall({
                command: 'find_people',
                args: { query: query.trim() },
                questions: [],
                act: '',
              }),
              panel.busy || query.trim() === '',
              h,
            ),
            h,
          ),
        ],
        h,
      ),
      panel.found.length === 0
        ? null
        : h.ul
            .key('found')
            .class('m-0 list-none divide-y divide-tg-border p-0')
            .attrs({ 'aria-label': t('Found') })
            .children(
              panel.found.map(person =>
                thingRow(
                  named(panel.accountId, person, h),
                  [
                    setting.namesAlways
                      ? panelButton(
                          t('Always##allowed'),
                          add(person, 'always'),
                          panel.busy,
                          h,
                          t('Always allow {person}', { person: person.name }),
                        )
                      : null,
                    setting.namesNever
                      ? panelButton(
                          t('Never##allowed'),
                          add(person, 'never'),
                          panel.busy,
                          h,
                          t('Never allow {person}', { person: person.name }),
                        )
                      : null,
                  ],
                  h,
                ),
              ),
            ),
    ],
    h,
  )
}

/** It shows what the network last said: a change it refuses leaves it. */
const switchPage = (setting: PrivacySetting, ghost: boolean, h: H) => {
  const on = setting.audience !== 'nobody'
  const audience = setting.choices.find(choice => (choice === 'nobody') === on)
  const note = told(setting.note ?? '')
  return settingsPage(
    setting.key,
    [
      settingsGroup(
        note === '' ? { key: 'switch' } : { key: 'switch', hint: note },
        switchRow(
          null,
          t(settingName[setting.key]),
          '',
          on,
          set(setting, audience === undefined ? {} : { audience }),
          h,
        ),
        h,
      ),
      on && ghost
        ? settingsHint(
            t(
              'Ghost mode is on in this app, so it does not show you as online.',
            ),
            h,
          )
        : null,
    ],
    h,
  )
}

const settingPage = (setting: PrivacySetting, panel: AccountPanel, h: H) => {
  const notes = [setting.also, setting.note].flatMap(note =>
    note === undefined || note === '' ? [] : [told(note)],
  )
  return settingsPage(
    setting.key,
    [
      settingsGroup(
        {
          key: 'who',
          ...(notes.length === 0 ? {} : { hint: notes.join(' ') }),
        },
        setting.choices.length === 0
          ? settingsBody(
              'fixed',
              `${t(settingName[setting.key])}: ${t(audienceName[setting.audience])}`,
              h,
            )
          : pickRow(
              {
                label: t(settingName[setting.key]),
                value: setting.audience,
                options: setting.choices.map(choice => [
                  choice,
                  t(audienceName[choice]),
                ]),
                disabled: panel.busy,
              },
              value => {
                const audience = setting.choices.find(known => known === value)
                return set(setting, audience === undefined ? {} : { audience })
              },
              h,
            ),
        h,
      ),
      setting.namesAlways ? exceptions(setting, 'always', panel, h) : null,
      setting.namesNever ? exceptions(setting, 'never', panel, h) : null,
      setting.namesAlways || setting.namesNever
        ? finder(setting, panel, h)
        : null,
    ],
    h,
  )
}

/** The one of the settings that is open; one alone needs no list. */
const openSetting = (panel: AccountPanel): PrivacySetting | undefined => {
  const all = Option.getOrElse(panel.privacy, () => [])
  return all.length === 1
    ? all[0]
    : all.find(setting => setting.key === panel.part)
}

/** The name of the open setting, for the page's head. */
export const privacyPart = (panel: AccountPanel): string | undefined => {
  const open =
    panel.page === 'Privacy' && panel.part !== ''
      ? openSetting(panel)
      : undefined
  return open === undefined ? undefined : t(settingName[open.key])
}

export const privacyPage = (panel: AccountPanel, ghost: boolean, h: H) => {
  const all = Option.getOrUndefined(panel.privacy)
  if (all === undefined) {
    return panel.busy ? panelLoading(h) : null
  }
  const open = openSetting(panel)
  return open !== undefined
    ? isSwitch(open)
      ? switchPage(open, ghost, h)
      : settingPage(open, panel, h)
    : settingsPage(
        'privacy',
        settingsGroup(
          { key: 'settings' },
          all.map(setting =>
            navRow(
              {
                title: t(settingName[setting.key]),
                value: summary(setting),
                message: Message.OpenedAccountPart({ part: setting.key }),
                opens: opensPage(panel.accountId, 'Privacy', setting.key),
              },
              h,
            ),
          ),
          h,
        ),
        h,
      )
}

export const blockedPage = (panel: AccountPanel, h: H) => {
  const page = Option.getOrUndefined(panel.blocked)
  if (page === undefined) {
    return panel.busy ? panelLoading(h) : null
  }
  return settingsPage(
    'blocked',
    [
      settingsGroup(
        page.blocked.length === 0
          ? { key: 'blocked' }
          : {
              key: 'blocked',
              list: t('Blocked people'),
              hint: t(
                'They cannot write to you, call you or see when you were last here.',
              ),
            },
        page.blocked.length === 0
          ? emptyRow(t('No one is blocked.'), h)
          : page.blocked.map(person =>
              thingRow(
                named(panel.accountId, person, h),
                panelButton(
                  t('Unblock'),
                  Message.AskedAccountCall({
                    command: 'unblock',
                    args: { user: person.user },
                    questions: [],
                    act: '',
                  }),
                  panel.busy,
                  h,
                  t('Unblock {person}', { person: person.name }),
                ),
                h,
              ),
            ),
        h,
      ),
      page.next === undefined
        ? null
        : settingsGroup(
            { key: 'more' },
            actionRow(
              {
                label: t('Show more'),
                message: Message.AskedAccountCall({
                  command: 'blocked',
                  args: { from: page.next },
                  questions: [],
                  act: '',
                }),
                disabled: panel.busy,
              },
              h,
            ),
            h,
          ),
    ],
    h,
  )
}
