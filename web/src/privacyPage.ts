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
import { eyeIcon } from './icons'
import { Message } from './message'
import {
  panelButton,
  panelField,
  panelHeading,
  panelHint,
  panelLoading,
  panelSelect,
} from './panelParts'
import { switchRow } from './switchRow'
import { english, t } from './words'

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

/** What Instagram's core says of its switch, word for word. */
const activityNote = english(
  'People you follow and anyone you message see when you are online or last were. Turned off, you do not see it of others either.',
)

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
  return h.section.key(which).children(
    panelHeading(title, h),
    people.length === 0 ? panelHint(t('No one is named.'), h) : null,
    h.ul
      .class('m-0 list-none p-0')
      .attrs({ 'aria-label': title })
      .children(
        people.map(person =>
          h.li
            .key(person.user)
            .class('flex items-center gap-2')
            .children(
              h.span
                .class('min-w-0 flex-1 truncate text-[15px]')
                .children(person.name),
              panelButton(
                t('Remove'),
                set(setting, { [which]: without(people, person.user) }),
                panel.busy,
                h,
                t('Remove {person}', { person: person.name }),
              ),
            ),
        ),
      ),
  )
}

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
  return h.section
    .key('find')
    .class('flex flex-col gap-2')
    .children(
      panelHeading(t('Name someone'), h),
      panelField(
        {
          label: t('Name, username or number'),
          value: query,
          disabled: panel.busy,
        },
        value => Message.UpdatedAccountField({ field: 'who', value }),
        h,
      ),
      h.div.class('flex justify-end').children(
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
      ),
      h.ul
        .class('m-0 list-none p-0')
        .attrs({ 'aria-label': t('Found') })
        .children(
          panel.found.map(person =>
            h.li
              .key(person.user)
              .class('flex flex-wrap items-center gap-1')
              .children(
                h.span
                  .class('min-w-0 flex-1 truncate text-[15px]')
                  .children(person.name),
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
              ),
          ),
        ),
    )
}

/** It shows what the network last said: a change it refuses leaves it. */
const switchPage = (setting: PrivacySetting, ghost: boolean, h: H) => {
  const on = setting.audience !== 'nobody'
  const audience = setting.choices.find(choice => (choice === 'nobody') === on)
  return h.div
    .key(setting.key)
    .class('flex flex-col gap-3')
    .children(
      switchRow(
        eyeIcon(h),
        t(settingName[setting.key]),
        setting.note === activityNote ? t(activityNote) : (setting.note ?? ''),
        on,
        set(setting, audience === undefined ? {} : { audience }),
        h,
      ),
      on && ghost
        ? panelHint(
            t(
              'Ghost mode is on in this app, so it does not show you as online.',
            ),
            h,
          )
        : null,
    )
}

const settingPage = (setting: PrivacySetting, panel: AccountPanel, h: H) =>
  h.div
    .key(setting.key)
    .class('flex flex-col gap-3')
    .children(
      setting.choices.length === 0
        ? panelHint(
            `${t(settingName[setting.key])}: ${t(audienceName[setting.audience])}`,
            h,
          )
        : panelSelect(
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
      setting.also === undefined || setting.also === ''
        ? null
        : panelHint(setting.also, h),
      setting.note === undefined || setting.note === ''
        ? null
        : panelHint(setting.note, h),
      setting.namesAlways ? exceptions(setting, 'always', panel, h) : null,
      setting.namesNever ? exceptions(setting, 'never', panel, h) : null,
      setting.namesAlways || setting.namesNever
        ? finder(setting, panel, h)
        : null,
    )

export const privacyPage = (panel: AccountPanel, ghost: boolean, h: H) => {
  const all = Option.getOrUndefined(panel.privacy)
  if (all === undefined) {
    return panel.busy ? panelLoading(h) : null
  }
  // One setting needs no list.
  const open =
    all.length === 1 ? all[0] : all.find(setting => setting.key === panel.part)
  return open !== undefined
    ? isSwitch(open)
      ? switchPage(open, ghost, h)
      : settingPage(open, panel, h)
    : h.div.key('privacy').children(
        all.map(setting =>
          h.button
            .key(setting.key)
            .class(
              'flex w-full cursor-pointer items-center gap-3 rounded-xl border-0 bg-transparent px-3 py-2.5 text-left text-[15px] text-tg-text hover:bg-tg-hover',
            )
            .attrs({ type: 'button' })
            .on('click', Message.OpenedAccountPart({ part: setting.key }))
            .children(
              h.span
                .class('min-w-0 flex-1 font-medium')
                .children(t(settingName[setting.key])),
              h.span.class('text-tg-muted').children(summary(setting)),
            ),
        ),
      )
}

export const blockedPage = (panel: AccountPanel, h: H) => {
  const page = Option.getOrUndefined(panel.blocked)
  if (page === undefined) {
    return panel.busy ? panelLoading(h) : null
  }
  return h.div
    .key('blocked')
    .class('flex flex-col gap-2')
    .children(
      page.blocked.length === 0
        ? panelHint(t('No one is blocked.'), h)
        : panelHint(
            t(
              'They cannot write to you, call you or see when you were last here.',
            ),
            h,
          ),
      h.ul
        .class('m-0 list-none p-0')
        .attrs({ 'aria-label': t('Blocked people') })
        .children(
          page.blocked.map(person =>
            h.li
              .key(person.user)
              .class('flex items-center gap-2')
              .children(
                h.span
                  .class('min-w-0 flex-1 truncate text-[15px]')
                  .children(person.name),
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
              ),
          ),
        ),
      page.next === undefined
        ? null
        : panelButton(
            t('Show more'),
            Message.AskedAccountCall({
              command: 'blocked',
              args: { from: page.next },
              questions: [],
              act: '',
            }),
            panel.busy,
            h,
          ),
    )
}
