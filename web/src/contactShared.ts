/**
 * What somebody's page in Contacts shows from all their chats together: the
 * photos, files and links, newest first whatever the network, and the groups
 * the person is in with them (docs/plans/contacts.md). Each chat is asked for
 * its own page after page; nothing is asked before the page is open.
 *
 * Also writing the contacts to a file, which asks first: it has names,
 * numbers and notes in it.
 */
import * as Effect from 'effect/Effect'
import * as Option from 'effect/Option'
import * as Schema from 'effect/Schema'
import { Command, type Component } from 'effect/ui'
import type { Html } from 'effect/ui/html'

import {
  type AddressBookState,
  PeopleRequest,
  SharedEvent,
  type SharedOfAll,
} from './addressBookState'
import { ChatLine, SharedTab } from './chatFace'
import { type Entry, contactNameOf, entryOf } from './contactBook'
import { DIALOG } from './dialogParts'
import { emptyState } from './emptyParts'
import { photoIcon, usersIcon } from './icons'
import { sharedItems } from './linkMedia'
import type { Model } from './main'
import { Message } from './message'
import { mineUpdate } from './myCardView'
import { accountOfChat, canInChat, networkName, ofAccount } from './networks'
import { gridCell, sharedRow } from './profileView'
import { emojiText } from './richText'
import { commonGroups } from './rooms'
import type { NamedChat } from './roomsSchema'
import { roomFace } from './roomsView'
import { TYPE, actionRow, settingsGroup } from './settingsParts'
import { openGallery } from './stories'
import { desktopFailure, saveText, sharedMedia } from './telegram'
import { t, tCount } from './words'

type Step = Component.Step<Model, Message, never>
type H = Html.H<Message>
type Tab = SharedOfAll['tab']

/** What reading a chat's media does for its lines, from main.ts. */
export type SharedSteps = {
  readonly loadAssets: (
    step: Step,
    accountId: string,
    lines: ReadonlyArray<ChatLine>,
  ) => Step
  readonly viewGallery: (step: Step, chatId: string, messageId: string) => Step
}

export const LoadOfAll = Command.make(
  'LoadOfAll',
  {
    args: {
      accountId: Schema.String,
      chatId: Schema.String,
      tab: SharedTab,
      from: Schema.optional(Schema.String),
    },
  },
  ({ accountId, chatId, tab, from }) =>
    Effect.tryPromise(() =>
      tab === 'chats' || tab === 'messages'
        ? Promise.resolve({ lines: [], next: undefined })
        : sharedMedia(accountId, chatId, tab, from, undefined),
    ).pipe(
      Effect.match({
        onSuccess: ({ lines, next }) =>
          Message.ContactShared({
            event: SharedEvent.Got({
              chatId,
              tab,
              lines,
              ...(next === undefined ? {} : { next }),
            }),
          }),
        onFailure: () =>
          Message.ContactShared({ event: SharedEvent.Failed({ chatId, tab }) }),
      }),
    ),
)

export const LoadGroupsInCommon = Command.make(
  'LoadGroupsInCommon',
  { args: { accountId: Schema.String, chatId: Schema.String } },
  ({ accountId, chatId }) =>
    Effect.tryPromise(() => commonGroups(accountId, chatId)).pipe(
      Effect.match({
        onSuccess: groups =>
          Message.ContactShared({
            event: SharedEvent.GotGroups({ chatId, groups }),
          }),
        // The rest of the page is there without them.
        onFailure: () => Message.CompletedQuietly(),
      }),
    ),
)

export const SaveContactsFile = Command.make(
  'SaveContactsFile',
  { args: { text: Schema.String } },
  ({ text }) =>
    Effect.tryPromise(() =>
      saveText(text, 'crm-chat-contacts.json', 'application/json'),
    ).pipe(
      Effect.match({
        onSuccess: where =>
          Message.ContactShared({ event: SharedEvent.Exported({ where }) }),
        onFailure: error =>
          Message.FailedPeople({ error: desktopFailure(error.cause) }),
      }),
    ),
)

// Rules

/** The newest first. */
const newest = (a: ChatLine, b: ChatLine): number =>
  (b.date ?? 0) - (a.date ?? 0)

type Of = { readonly chatId: string; readonly line: ChatLine }

/**
 * What every chat has of a tab, in one order. A chat with more to load says
 * nothing yet of what is older than the last it gave, so what others have
 * from before then waits: nothing comes in above what was seen already.
 */
export const mergedShared = (
  chats: SharedOfAll['chats'],
): {
  readonly lines: ReadonlyArray<Of>
  readonly next: ReadonlyArray<string>
} => {
  const all = Object.entries(chats)
  // The date each unfinished chat is known down to.
  const reach = all.flatMap(([chatId, { lines, next }]) =>
    next === undefined
      ? []
      : [{ chatId, down: lines.at(-1)?.date ?? Number.POSITIVE_INFINITY }],
  )
  const down = Math.max(Number.NEGATIVE_INFINITY, ...reach.map(one => one.down))
  return {
    lines: all
      .flatMap(([chatId, { lines }]) => lines.map(line => ({ chatId, line })))
      .filter(({ line }) => (line.date ?? 0) >= down)
      .sort((a, b) => newest(a.line, b.line)),
    // Those that hold the rest back.
    next: reach.filter(one => one.down === down).map(({ chatId }) => chatId),
  }
}

/** The chats of somebody that can say what was shared in them. */
const sharing = (model: Model, entry: Entry): ReadonlyArray<string> =>
  entry.members.flatMap(({ chat }) =>
    chat !== undefined && chat !== '' && canInChat(model, chat, 'profile')
      ? [chat]
      : [],
  )

const evolveShared = (
  $: Step,
  change: (shared: SharedOfAll) => Partial<SharedOfAll>,
): Step =>
  $.evolve({
    addressBook: book => ({
      ...book,
      shared: { ...book.shared, ...change(book.shared) },
    }),
  })

const accountIn = (model: Model, chatId: string): string =>
  accountOfChat(model.accounts, chatId)?.id ?? ''

/**
 * Asks the chats of whoever's page is open that were not asked yet: all of
 * them as it opens, and one more once an account is connected.
 */
export const loadOfAll = ($: Step): Step => {
  const { model } = $
  const entry = Option.getOrUndefined(
    Option.flatMap(model.addressBook.shown, who =>
      Option.fromNullishOr(entryOf(model, who)),
    ),
  )
  if (entry === undefined || model.fixturePreview) {
    return $
  }
  const { shared } = model.addressBook
  const chats = sharing(model, entry)
  const fresh = chats.filter(chat => shared.chats[chat] === undefined)
  const related = entry.members.flatMap(({ chat }) =>
    chat !== undefined &&
    chat !== '' &&
    shared.groups[chat] === undefined &&
    canInChat(model, chat, 'related')
      ? [chat]
      : [],
  )
  // An account taken off takes what is its own along.
  const gone = Object.keys(shared.chats).some(chat => !chats.includes(chat))
  if (fresh.length + related.length === 0 && !gone) {
    return $
  }
  const theirs = <A>(record: Readonly<Record<string, A>>): Record<string, A> =>
    Object.fromEntries(
      Object.entries(record).filter(([chat]) =>
        entry.members.some(member => member.chat === chat),
      ),
    )
  const asked = evolveShared($, ({ chats: had, groups }) => ({
    chats: {
      ...theirs(had),
      ...Object.fromEntries(
        fresh.map(chat => [chat, { lines: [], status: 'Loading' as const }]),
      ),
    },
    groups: {
      ...theirs(groups),
      ...Object.fromEntries(related.map(chat => [chat, []])),
    },
  }))
  return related.reduce(
    (step, chatId) =>
      step.run(
        LoadGroupsInCommon.make({
          accountId: accountIn(model, chatId),
          chatId,
        }),
      ),
    fresh.reduce(
      (step, chatId) =>
        step.run(
          LoadOfAll.make({
            accountId: accountIn(model, chatId),
            chatId,
            tab: shared.tab,
          }),
        ),
      asked,
    ),
  )
}

/** What the page of all chats together answers to. */
export const sharedUpdates = ({ loadAssets, viewGallery }: SharedSteps) => ({
  ContactShared: (
    $: Step,
    { event }: Extract<Message, { readonly _tag: 'ContactShared' }>,
  ): Step => {
    const { shared } = $.model.addressBook
    switch (event._tag) {
      case 'Mine':
        return mineUpdate($, event.event)
      case 'Tab':
        return loadOfAll(evolveShared($, () => ({ tab: event.tab, chats: {} })))
      case 'More':
        return mergedShared(shared.chats).next.reduce((step, chatId) => {
          const known = shared.chats[chatId]
          return known?.next === undefined || known.status === 'Loading'
            ? step
            : evolveShared(step, ({ chats }) => ({
                chats: { ...chats, [chatId]: { ...known, status: 'Loading' } },
              })).run(
                LoadOfAll.make({
                  accountId: accountIn($.model, chatId),
                  chatId,
                  tab: shared.tab,
                  from: known.next,
                }),
              )
        }, $)
      case 'Got': {
        const known = shared.chats[event.chatId]
        // Another tab, or somebody else, meanwhile.
        if (known === undefined || event.tab !== shared.tab) {
          return $
        }
        const lines = sharedItems(event.tab, event.lines)
        return loadAssets(
          evolveShared($, ({ chats }) => ({
            chats: {
              ...chats,
              [event.chatId]: {
                lines: [...known.lines, ...lines],
                status: 'Loaded',
                ...(event.next === undefined ? {} : { next: event.next }),
              },
            },
          })),
          accountIn($.model, event.chatId),
          lines,
        )
      }
      case 'Failed': {
        const known = shared.chats[event.chatId]
        return known === undefined || event.tab !== shared.tab
          ? $
          : evolveShared($, ({ chats }) => ({
              chats: {
                ...chats,
                [event.chatId]: { ...known, status: 'Failed' },
              },
            }))
      }
      case 'GotGroups':
        return shared.groups[event.chatId] === undefined
          ? $
          : evolveShared($, ({ groups }) => ({
              groups: { ...groups, [event.chatId]: event.groups },
            }))
      case 'AllGroups':
        return evolveShared($, () => ({ allGroups: true }))
      case 'View': {
        // The viewer goes through the pictures of that chat: a file is its
        // account's.
        const items = (shared.chats[event.chatId]?.lines ?? []).filter(
          ({ media }) => media !== undefined,
        )
        const chat = accountOfChat($.model.accounts, event.chatId)?.chats.find(
          ({ id }) => id === event.chatId,
        )
        return viewGallery(
          openGallery($, {
            chatId: event.chatId,
            title: contactNameOf($.model, event.chatId) ?? chat?.title ?? '',
            items,
          }),
          event.chatId,
          event.messageId,
        )
      }
      case 'AskedExport':
        return $.evolve({
          addressBook: (book): AddressBookState => ({
            ...book,
            exporting: event.open,
            notice: '',
            error: '',
          }),
        })
      case 'Exported':
        return $.evolve({
          addressBook: book => ({
            ...book,
            exporting: false,
            notice: t('The contacts are saved: {where}', {
              where: event.where,
            }),
          }),
        })
    }
  },
})

// Views

const TABS: ReadonlyArray<Tab> = ['media', 'files', 'links']

const tabWords = (tab: Tab): string =>
  tab === 'media' ? t('Media') : tab === 'files' ? t('Files') : t('Links')

const shown = (event: SharedEvent): Message => Message.ContactShared({ event })

const nothing = (tab: Tab): string =>
  tab === 'media'
    ? t('No photos or videos here yet')
    : tab === 'files'
      ? t('No files here yet')
      : t('No links here yet')

/** Their photos, files and links, of all chats together. */
export const sharedOfAll = (model: Model, entry: Entry, h: H) => {
  const { shared } = model.addressBook
  if (sharing(model, entry).length === 0) {
    return null
  }
  const { lines, next } = mergedShared(shared.chats)
  const states = Object.values(shared.chats).map(({ status }) => status)
  const loading = states.includes('Loading')
  const failed =
    !loading && states.length > 0 && states.every(s => s === 'Failed')
  return settingsGroup(
    { key: 'shared', title: t('Photos, files and links'), plain: true },
    [
      h.div
        .key('tabs')
        .class('flex gap-1 p-2')
        .attrs({ role: 'tablist', 'aria-label': t('Photos, files and links') })
        .children(
          ...TABS.map(tab =>
            h.button
              .key(tab)
              .class(
                `min-h-9 flex-1 cursor-pointer rounded-tg-pill border-0 px-3 text-[14px] font-medium pointer-coarse:min-h-11 ${
                  tab === shared.tab
                    ? 'bg-tg-primary text-tg-primary-text'
                    : 'bg-transparent text-tg-muted hover:bg-tg-hover'
                }`,
              )
              .attrs({
                type: 'button',
                role: 'tab',
                'aria-selected': tab === shared.tab ? 'true' : 'false',
              })
              .on('click', shown(SharedEvent.Tab({ tab })))
              .children(tabWords(tab)),
          ),
        ),
      h.div
        .key(`of ${shared.tab}`)
        .class('px-2 py-2')
        .attrs({ role: 'tabpanel', 'aria-label': tabWords(shared.tab) })
        .children(
          lines.length === 0
            ? loading
              ? h.p
                  .class(`m-0 px-2 py-6 text-center ${TYPE.detail}`)
                  .attr('role', 'status')
                  .children(t('Loading…'))
              : emptyState(
                  {
                    icon: photoIcon(h),
                    title: failed
                      ? t('Could not load these')
                      : nothing(shared.tab),
                  },
                  h,
                )
            : shared.tab === 'media'
              ? h.div
                  .class(
                    'grid grid-cols-3 gap-[2px] overflow-hidden rounded-tg-inset sm:grid-cols-4',
                  )
                  .children(
                    ...lines.map(({ chatId, line }) =>
                      gridCell(
                        ofAccount(model, chatId),
                        line,
                        h,
                        shown(
                          SharedEvent.View({
                            chatId,
                            messageId: line.id ?? '',
                          }),
                        ),
                        `${chatId}/${line.id ?? ''}`,
                      ),
                    ),
                  )
              : h.div
                  .class('flex flex-col')
                  .children(
                    ...lines.map(({ chatId, line }) =>
                      sharedRow(
                        ofAccount(model, chatId),
                        chatId,
                        shared.tab,
                        line,
                        h,
                      ),
                    ),
                  ),
          next.length === 0 || lines.length === 0
            ? null
            : h.button
                .key('more')
                .class(DIALOG.button)
                .attrs({ type: 'button' })
                .disabled(loading)
                .on('click', shown(SharedEvent.More()))
                .children(loading ? t('Loading…') : t('Show more')),
        ),
    ],
    h,
  )
}

/** Before the rest is asked for. */
const FEW = 5

/** The groups the person and they are both in, on every network. */
export const groupsInCommon = (model: Model, h: H) => {
  const { groups, allGroups } = model.addressBook.shared
  const known = new Set<string>()
  const all = Object.entries(groups).flatMap(([chatId, some]) => {
    const account = accountOfChat(model.accounts, chatId)
    return some.flatMap(
      (
        group,
      ): ReadonlyArray<{
        readonly group: NamedChat
        readonly network: string
      }> => {
        // The same group from two accounts of one network is one.
        const key = `${account?.network ?? ''} ${group.id.slice((account?.id ?? '').length)}`
        if (account === undefined || known.has(key)) {
          return []
        }
        known.add(key)
        return [{ group, network: networkName[account.network] }]
      },
    )
  })
  if (all.length === 0) {
    return null
  }
  const some = allGroups ? all : all.slice(0, FEW)
  return settingsGroup(
    {
      key: 'groups',
      title: t('Groups in common'),
      plain: true,
      list: t('Groups in common'),
    },
    [
      ...some.map(({ group, network }) =>
        h.li.key(group.id).children(
          h.button
            .class(
              'flex min-h-14 w-full cursor-pointer items-center gap-3 border-0 bg-transparent px-4 py-1.5 text-left text-tg-text hover:bg-tg-hover',
            )
            .attrs({
              type: 'button',
              'aria-label': t('Open {chat}', { chat: group.title }),
            })
            .on('click', Message.ClickedNamedChat({ chat: group }))
            .children(
              roomFace(group.title, group.mini, group.kind, h),
              h.span
                .class('min-w-0 flex-1')
                .children(
                  h.span
                    .class(`block truncate ${TYPE.row}`)
                    .children(...emojiText(group.title, h)),
                  h.span
                    .class(`block truncate ${TYPE.detail}`)
                    .children(
                      (group.members ?? 0) === 0
                        ? network
                        : `${network} · ${tCount(
                            group.members ?? 0,
                            '{count} member',
                            '{count} members',
                          )}`,
                    ),
                ),
            ),
        ),
      ),
      some.length === all.length
        ? null
        : h.li.key('all').children(
            actionRow(
              {
                label: t('Show all {count}', { count: all.length }),
                icon: usersIcon(h),
                message: shown(SharedEvent.AllGroups()),
              },
              h,
            ),
          ),
    ],
    h,
  )
}

/** Asked before the contacts are written to a file. */
export const exportQuestion = (model: Model, h: H) =>
  !model.addressBook.exporting
    ? null
    : h.div
        .key('export-contacts')
        .class(DIALOG.backdrop)
        .children(
          h.div
            .class(DIALOG.ask)
            .attrs({
              role: 'dialog',
              'aria-modal': 'true',
              'aria-label': t('Save the contacts to a file'),
              'aria-describedby': 'export-contacts-text',
            })
            .children(
              h.h2
                .class(DIALOG.titleAlone)
                .children(t('Save the contacts to a file')),
              h.p
                .class(`m-0 ${TYPE.row}`)
                .attr('id', 'export-contacts-text')
                .children(
                  t(
                    'The file has the names, numbers, addresses and private notes of everyone in your contacts, and it is not locked. Keep it where only you can read it. Another device takes it in with Import.',
                  ),
                ),
              h.div.class(DIALOG.partActions).children(
                h.button
                  .class(DIALOG.button)
                  .attrs({ type: 'button' })
                  .on('click', shown(SharedEvent.AskedExport({ open: false })))
                  .children(t('Cancel')),
                h.button
                  .class(DIALOG.button)
                  .attrs({ type: 'button' })
                  .disabled(model.addressBook.busy)
                  .on(
                    'click',
                    Message.AskedPeople({ request: PeopleRequest.Export() }),
                  )
                  .children(t('Save')),
              ),
            ),
        )
