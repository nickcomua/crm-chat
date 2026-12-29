/**
 * Search by sender, as Telegram's apps do it. In a group, a message's menu
 * has "Messages from <name>": the in-chat search opens with "from: <name>"
 * and steps through that member's messages, newest first; words typed then
 * narrow them. The search's "Search by member" button picks the member
 * from the group's (`searchChatMembers`, by name as it is typed). The
 * client searches with `searchChatMessages`' `sender_id`.
 *
 * The search's own words, paging and jumps are main.ts's (`ChatSearchPaused`,
 * `FoundInChat`); this module adds the member.
 */
import * as Effect from 'effect/Effect'
import * as Option from 'effect/Option'
import * as Schema from 'effect/Schema'
import * as Stream from 'effect/Stream'
import * as Struct from 'effect/Struct'
import { Command, type Component, Subscription } from 'effect/ui'
import type { Html } from 'effect/ui/html'

import type { Sender } from './chatFace'
import * as Commands from './commands'
import { senderIn } from './contactBook'
import type { Chat } from './generated/core'
import type { Model } from './main'
import { Message } from './message'
import { chatSearchKey } from './messageInfo'
import { emojiText } from './richText'
import { chatMembers } from './telegram'
import { searchedChat } from './topics'
import { t } from './words'

type Step = Component.Step<Model, Message, never>
type Of<T extends Message['_tag']> = Extract<Message, { readonly _tag: T }>

/** The group's members matching the words, for the picker. */
export const LoadMembers = Command.make(
  'LoadMembers',
  {
    args: {
      accountId: Schema.String,
      chatId: Schema.String,
      query: Schema.String,
    },
  },
  ({ accountId, chatId, query }) =>
    Effect.tryPromise(() => chatMembers(accountId, chatId, query)).pipe(
      Effect.match({
        onSuccess: members => Message.LoadedMembers({ chatId, query, members }),
        onFailure: () => Message.LoadedMembers({ chatId, query, members: [] }),
      }),
    ),
)

/**
 * Who "Messages from" is for: a message's author in a group, or this
 * account for its own (`me`, named as the account is).
 */
export const senderOf = (
  model: Model,
  chatId: string,
  line: { readonly mine: boolean; readonly sender?: Sender | undefined },
): Sender | undefined => {
  const account = model.accounts.find(
    known => known.id === model.selectedAccountId,
  )
  const chat = account?.chats.find(known => known.id === chatId)
  if (chat?.kind !== 'Group') {
    return undefined
  }
  if (line.mine) {
    return { id: 'me', name: account?.title ?? t('You') }
  }
  return line.sender !== undefined && line.sender.name !== ''
    ? line.sender
    : undefined
}

/** The open chat's search, for one member: from the start, or for its words. */
const searchFrom = ($: Step, chatId: string, sender: Sender, query: string) => {
  const { model } = $
  const next = $.evolve({
    messageMenu: Option.none(),
    headerTool: 'Search',
    headerMenuOpen: false,
    chatSearch: search => ({
      chatId,
      query,
      searched: chatSearchKey(query, sender),
      status: 'Loading' as const,
      results: [],
      index: 0,
      sender,
      ...(search.chatId === chatId && search.members !== undefined
        ? { members: search.members }
        : {}),
    }),
  })
  return model.fixturePreview || model.selectedAccountId === ''
    ? next
    : next.run(
        Commands.SearchInChat.make({
          accountId: model.selectedAccountId,
          chatId,
          query: query.trim(),
          sender: sender.id,
        }),
      )
}

export const senderSearchUpdates = {
  ClickedMessagesFrom: (
    $: Step,
    { chatId, sender }: Of<'ClickedMessagesFrom'>,
  ): Step =>
    searchedChat($.model) === chatId ? searchFrom($, chatId, sender, '') : $,
  // Opens the member picker (the field then finds members), or closes it.
  ClickedSearchByMember: ($: Step): Step => {
    const { model } = $
    const chatId = searchedChat(model)
    if (chatId === '') {
      return $
    }
    if (model.chatSearch.picking === true) {
      return $.evolve({
        chatSearch: search => ({ ...search, picking: false, query: '' }),
      })
    }
    const next = $.evolve({
      headerTool: 'Search',
      chatSearch: search => ({
        ...search,
        chatId,
        picking: true,
        query: '',
        membersQuery: '',
      }),
    })
    return model.fixturePreview || model.selectedAccountId === ''
      ? next
      : next.run(
          LoadMembers.make({
            accountId: model.selectedAccountId,
            chatId,
            query: '',
          }),
        )
  },
  MemberSearchPaused: (
    $: Step,
    { chatId, query }: Of<'MemberSearchPaused'>,
  ): Step => {
    const { model } = $
    const search = model.chatSearch
    if (
      search.picking !== true ||
      searchedChat(model) !== chatId ||
      query !== search.query.trim() ||
      model.fixturePreview ||
      model.selectedAccountId === ''
    ) {
      return $
    }
    return $.evolve({
      chatSearch: current => ({ ...current, membersQuery: query }),
    }).run(
      LoadMembers.make({ accountId: model.selectedAccountId, chatId, query }),
    )
  },
  LoadedMembers: (
    $: Step,
    { chatId, query, members }: Of<'LoadedMembers'>,
  ): Step => {
    const search = $.model.chatSearch
    return search.picking === true &&
      search.chatId === chatId &&
      query === (search.membersQuery ?? '')
      ? $.evolve({ chatSearch: current => ({ ...current, members }) })
      : $
  },
  ChoseSearchSender: ($: Step, { sender }: Of<'ChoseSearchSender'>): Step => {
    const chatId = searchedChat($.model)
    return chatId === '' ? $ : searchFrom($, chatId, sender, '')
  },
  // "from:" goes: the words alone search again (once typing pauses).
  ClearedSearchSender: ($: Step): Step =>
    $.evolve({
      chatSearch: search => ({
        ...Struct.omit(search, ['sender']),
        searched: '',
        results: [],
        index: 0,
        status: 'Idle' as const,
      }),
    }),
}

// Members are asked for once typing pauses this long.
const MEMBER_PAUSE = '300 millis'

/** The picker asks for members by the words typed, once typing pauses. */
export const memberSearchSubscriptions = (model: Model) => {
  const search = model.chatSearch
  const query = search.query.trim()
  const chatId = searchedChat(model)
  return search.picking !== true ||
    model.headerTool !== 'Search' ||
    chatId === '' ||
    query === (search.membersQuery ?? '') ||
    model.fixturePreview
    ? []
    : [
        Subscription.make('member-search', `${chatId}\u0000${query}`, () =>
          Stream.fromEffect(
            Effect.sleep(MEMBER_PAUSE).pipe(
              Effect.as(Message.MemberSearchPaused({ chatId, query })),
            ),
          ),
        ),
      ]
}

const memberName = (model: Model, member: Sender): string =>
  senderIn(
    model,
    Option.getOrElse(model.maybeOpenChatId, () => ''),
    member,
  )

/** The members the picker lists: Telegram's for the words, matched here too. */
export const pickerMembers = (model: Model): ReadonlyArray<Sender> => {
  const words = model.chatSearch.query.trim().toLowerCase()
  const members = model.chatSearch.members ?? []
  return words === ''
    ? members
    : members.filter(member =>
        // By either name.
        [member.name, memberName(model, member)].some(name =>
          name.toLowerCase().includes(words),
        ),
      )
}

const personIcon = (h: Html.H<Message>) =>
  h.svg
    .class('size-5')
    .attrs({
      viewBox: '0 0 24 24',
      fill: 'none',
      stroke: 'currentColor',
      'stroke-width': '1.8',
      'stroke-linecap': 'round',
      'stroke-linejoin': 'round',
      'aria-hidden': 'true',
    })
    .children(
      h.path.attr(
        'd',
        'M12 12a4 4 0 1 0 0-8 4 4 0 0 0 0 8zM4.5 20.5a7.5 7.5 0 0 1 15 0',
      ),
    )

const roundButton =
  'flex size-8 shrink-0 cursor-pointer items-center justify-center rounded-tg-round border-0 bg-transparent text-tg-muted hover:bg-tg-hover'

/**
 * The search bar's "from:" chip, with a button that takes it off; in a
 * group without one, the button that opens the member picker.
 */
export const senderControl = (model: Model, chat: Chat, h: Html.H<Message>) => {
  const { sender, picking } = model.chatSearch
  if (sender !== undefined) {
    const name = senderIn(model, chat.id, sender)
    return h.span
      .key('sender')
      .class(
        'tg-search-sender flex max-w-[45%] shrink-0 items-center gap-1 rounded-tg-pill bg-tg-hover py-0.5 pr-0.5 pl-2.5 text-[13.5px] text-tg-text',
      )
      .children(
        h.span.class('text-tg-muted').children(t('from:')),
        h.span.class('truncate font-medium').children(...emojiText(name, h)),
        h.button
          .class(`${roundButton} size-6 text-[15px] leading-none`)
          .attrs({
            type: 'button',
            'aria-label': t('Clear from: {sender}', { sender: name }),
          })
          .on('click', Message.ClearedSearchSender())
          .children('×'),
      )
  }
  return chat.kind !== 'Group'
    ? null
    : h.button
        .key('pick-member')
        .class(`${roundButton}${picking === true ? ' text-tg-primary' : ''}`)
        .attrs({
          type: 'button',
          'aria-label': t('Search by member'),
          'aria-pressed': picking === true ? 'true' : 'false',
        })
        .on('click', Message.ClickedSearchByMember())
        .children(personIcon(h))
}

/** The member picker under the search bar, while it is open. */
export const memberPicker = (model: Model, h: Html.H<Message>) => {
  if (model.chatSearch.picking !== true) {
    return null
  }
  const members = pickerMembers(model)
  const asked = model.chatSearch.members !== undefined
  return h.div
    .key('members')
    .class(
      'absolute top-full right-0 left-0 z-30 mt-1 max-h-[18rem] overflow-y-auto rounded-tg-menu bg-tg-panel py-1 shadow-[0_0.25rem_1rem_rgba(0,0,0,0.3)]',
    )
    .attrs({ role: 'listbox', 'aria-label': t('Members') })
    .children(
      ...(members.length === 0
        ? [
            h.p
              .key('empty')
              .class('m-0 px-4 py-3 text-[14px] text-tg-muted')
              .children(asked ? t('No members found') : t('Loading members…')),
          ]
        : members.map(member => {
            const name = memberName(model, member)
            return h.button
              .key(member.id)
              .class(
                'flex w-full cursor-pointer items-center gap-3 border-0 bg-transparent px-4 py-2 text-left text-[15px] text-tg-text hover:bg-tg-hover',
              )
              .attrs({
                type: 'button',
                role: 'option',
                'aria-selected': 'false',
              })
              .on('click', Message.ChoseSearchSender({ sender: member }))
              .children(
                h.span
                  .class(
                    'flex size-8 shrink-0 items-center justify-center rounded-tg-avatar bg-tg-primary text-[14px] font-medium text-tg-primary-text',
                  )
                  .children([...name][0]?.toUpperCase() ?? '?'),
                h.span.class('truncate').children(...emojiText(name, h)),
              )
          })),
    )
}
