import * as Effect from 'effect/Effect'
import * as Option from 'effect/Option'
import * as Schema from 'effect/Schema'
import * as Stream from 'effect/Stream'
import { Command, type Component, Subscription } from 'effect/ui'

import { accountsWith } from './accountManager'
/**
 * Looking after groups, channels, folders and people: who is in a chat and
 * what each may do, its name, links and history, the account's folders and
 * new channels, a forum's topics, and what a person's profile leads to.
 *
 * One panel shows one view of it at a time (`RoomPanel`, roomsSchema.ts).
 * A view asks its network when it opens (`load`), and what is changed goes
 * as the network's commands one after another (`RoomCall`). What a network
 * offers is a capability; what this account may do in a chat is asked when
 * the chat's profile opens (`RoomAccess`). roomsView.ts draws it.
 */
import { withoutPage } from './addressBookState'
import type { StoredFace } from './chatFace'
import type { Model } from './main'
import { Message } from './message'
import { type Feature, accountOfChat, canInChat } from './networks'
import { photoUpload, squareJpeg } from './ownPhotos'
import { personOfChat } from './people'
import { faceHere, isUnread, shownFace } from './readHere'
import {
  AdminAction,
  type AdminRight,
  type ChosenChange,
  ClearRule,
  EditRule,
  FolderRules,
  ForumRule,
  InviteLink,
  JoinAsk,
  Member,
  NamedChat,
  QuickReply,
  Role,
  type RoomAccess,
  RoomCall,
  RoomPanel,
  type RoomPart,
  RoomThen,
  type RoomView,
  type Rooms,
  TopicGroup,
  TopicIcon,
} from './roomsSchema'
import {
  accountCall,
  chatProfile,
  decodeFace,
  desktopFailure,
} from './telegram'
import {
  LoadTopic,
  baseChatId,
  isTopicList,
  opensTopics,
  topicThreadId,
} from './topics'
import { noWho } from './whoSchema'
import { english, locale, t, tCount } from './words'
import { MemberRight } from './writingSchema'

type Step = Component.Step<Model, Message, never>
type Of<T extends Message['_tag']> = Extract<Message, { readonly _tag: T }>

/** What the handlers need of main.ts. */
export type RoomSteps = {
  /** Opens a chat that may not be in the list. */
  readonly openChat: (
    step: Step,
    face: StoredFace,
    messageId: string | undefined,
  ) => Step
  /** One change to a chat of the list, shown at once. */
  readonly change: (step: Step, chatId: string, change: ChosenChange) => Step
  /** Says what went to the Archive, or came out, with Undo. */
  readonly toldArchived: (
    step: Step,
    before: Model,
    chatIds: ReadonlyArray<string>,
    archived: boolean,
  ) => Step
  /** Asks for the group's members again, for its profile. */
  readonly loadMembers: (step: Step, chatId: string) => Step
  /** Puts a text on the clipboard. */
  readonly copy: (step: Step, text: string) => Step
  /** A chat that is no more leaves the list. */
  readonly gone: (step: Step, chatId: string) => Step
}

export const noRooms: Rooms = {
  panel: Option.none(),
  access: Option.none(),
  counts: {},
  chosen: Option.none(),
  dragged: '',
}

const noParts = {
  members: [],
  total: 0,
  links: [],
  asks: [],
  log: [],
  chats: [],
  icons: [],
  groups: [],
  replies: [],
  fields: {},
  picks: [],
}

// Asking the network.

const GroupRules = Schema.Struct({
  refused: Schema.Array(MemberRight),
  slow: Schema.Number,
  // The ones there are to choose; absent: all.
  choices: Schema.optional(Schema.Array(MemberRight)),
})
const MemberPage = Schema.Struct({
  members: Schema.Array(Member),
  total: Schema.Number,
  next: Schema.optional(Schema.String),
})
const LogPage = Schema.Struct({
  actions: Schema.Array(AdminAction),
  next: Schema.optional(Schema.String),
})
const ChatPage = Schema.Struct({
  chats: Schema.Array(NamedChat),
  total: Schema.Number,
  next: Schema.optional(Schema.String),
})

/** The groups a private chat's person and the account are both in, all of
 *  them: a page has a hundred or so. */
export const commonGroups = async (
  accountId: string,
  chatId: string,
): Promise<ReadonlyArray<NamedChat>> => {
  const found: Array<NamedChat> = []
  let next: string | undefined
  for (let page = 0; page < 10; page += 1) {
    const { chats, next: after } = await ask(
      ChatPage,
      accountId,
      'common_groups',
      { chatId, ...(next === undefined ? {} : { next }) },
    )
    found.push(...chats)
    if (after === undefined || chats.length === 0) {
      break
    }
    next = after
  }
  return found
}

const ask = async <S extends Schema.Decoder<unknown>>(
  shape: S,
  accountId: string,
  command: string,
  args: Record<string, unknown> = {},
): Promise<S['Type']> =>
  Option.getOrThrowWith(
    Schema.decodeUnknownOption(shape)(
      await accountCall(accountId, command, args),
    ),
    () => new Error(t('The network answered something unexpected.')),
  )

/** The kinds of chat a folder takes whole, and what it leaves out of them. */
export const FOLDER_KINDS = [
  ['contacts', english('Contacts')],
  ['others', english('People who are not contacts')],
  ['groups', english('Groups')],
  ['channels', english('Channels')],
  ['bots', english('Bots')],
] as const
export const FOLDER_LESS = [
  ['noMuted', english('Leave out muted chats')],
  ['noRead', english('Leave out read chats')],
  ['noArchived', english('Leave out archived chats')],
] as const

const folderFields = (rules: FolderRules) => ({
  fields: {
    title: rules.title,
    icon: rules.icon,
    // Chats a folder leaves out are kept as they are.
    without: JSON.stringify(rules.without),
  },
  picks: [
    ...[...FOLDER_KINDS, ...FOLDER_LESS].flatMap(([kind]) =>
      rules[kind] ? [kind] : [],
    ),
    ...rules.chats,
  ],
})

const strings = Schema.decodeUnknownOption(
  Schema.fromJsonString(Schema.Array(Schema.String)),
)

/** A folder's rules, as its form has them. */
export const folderRules = (
  panel: Pick<RoomPanel, 'fields' | 'picks'>,
): FolderRules => {
  const has = (pick: string) => panel.picks.includes(pick)
  return {
    title: (panel.fields['title'] ?? '').trim(),
    icon: panel.fields['icon'] ?? '',
    chats: panel.picks.filter(pick => pick.includes(':')),
    without: Option.getOrElse(strings(panel.fields['without']), () => []),
    contacts: has('contacts'),
    others: has('others'),
    groups: has('groups'),
    channels: has('channels'),
    bots: has('bots'),
    noMuted: has('noMuted'),
    noRead: has('noRead'),
    noArchived: has('noArchived'),
  }
}

/** Whose rules are looked at: a topic's own, or the chat's. */
const ruled = ({ chatId, topic }: RoomPanel): string =>
  topic === undefined ? chatId : topicThreadId(chatId, topic)

/** What a view shows, from its network; `next` for the page after. */
const load = async (
  panel: RoomPanel,
  next: string | undefined,
): Promise<RoomPart> => {
  const { accountId, chatId, view } = panel
  const page = next === undefined ? {} : { next }
  switch (view) {
    case 'members':
      return ask(MemberPage, accountId, 'members', {
        chatId,
        filter: panel.filter,
        query: panel.query.trim(),
        ...page,
      })
    case 'edit': {
      const rule = await ask(EditRule, accountId, 'edit_rule', { chatId })
      if (!rule.description && !rule.publicName) {
        // Only its name: the network may have no profile of it to ask for.
        return { fields: { title: panel.title, description: '', name: '' } }
      }
      const about = await chatProfile(accountId, chatId)
      return {
        fields: {
          title: panel.title,
          description: about.bio,
          name: about.username,
        },
      }
    }
    case 'permissions': {
      const rules = await ask(GroupRules, accountId, 'group_rules', {
        chatId: ruled(panel),
      })
      return {
        fields: {
          slow: String(rules.slow),
          choices: (rules.choices ?? []).join(' '),
        },
        picks: MemberRight.literals.filter(
          right => !rules.refused.includes(right),
        ),
      }
    }
    case 'links':
      return {
        links: await ask(Schema.Array(InviteLink), accountId, 'invite_links', {
          chatId,
        }),
      }
    case 'asks':
      return {
        asks: await ask(Schema.Array(JoinAsk), accountId, 'join_asks', {
          chatId,
        }),
      }
    case 'log': {
      const found = await ask(LogPage, accountId, 'admin_log', {
        chatId,
        ...page,
      })
      return {
        log: found.actions,
        ...(found.next === undefined ? {} : { next: found.next }),
      }
    }
    case 'common':
      return ask(ChatPage, accountId, 'common_groups', { chatId, ...page })
    case 'similar':
      return ask(ChatPage, accountId, 'similar_channels', { chatId })
    case 'folder':
      return folderFields(
        await ask(FolderRules, accountId, 'folder_rules', {
          folder: panel.folder,
        }),
      )
    case 'topic':
      return {
        // Topics have pictures, or stand in groups.
        ...(panel.runs === true
          ? {
              groups: await ask(
                Schema.Array(TopicGroup),
                accountId,
                'topic_groups',
                { chatId },
              ),
            }
          : {
              icons: await ask(
                Schema.Array(TopicIcon),
                accountId,
                'topic_icons',
              ),
            }),
      }
    case 'topicGroups':
      return {
        groups: await ask(Schema.Array(TopicGroup), accountId, 'topic_groups', {
          chatId,
        }),
        fields: { name: '' },
      }
    case 'replies':
      return {
        replies: await ask(
          Schema.Array(QuickReply),
          accountId,
          'quick_replies',
        ),
      }
    case 'member':
    case 'add':
    case 'link':
    case 'clear':
    case 'folders':
    case 'channel':
    case 'reply':
    case 'forum':
    case 'dropTopic':
    case 'dropForum':
      return {}
  }
}

/** Whether a view has nothing to ask: its form stands at once. */
const asksNothing = (panel: RoomPanel): boolean =>
  [
    'member',
    'add',
    'link',
    'clear',
    'folders',
    'channel',
    'reply',
    'forum',
    'dropTopic',
    'dropForum',
  ].includes(panel.view) ||
  (panel.view === 'folder' && panel.folder === undefined)

// Commands.

const reason = (error: { readonly cause?: unknown }) =>
  desktopFailure(error.cause)

export const LoadRoom = Command.make(
  'LoadRoom',
  { args: { panel: RoomPanel, next: Schema.optional(Schema.String) } },
  ({ panel, next }) =>
    Effect.tryPromise(() => load(panel, next)).pipe(
      Effect.match({
        onSuccess: part =>
          Message.LoadedRoom({
            view: panel.view,
            chatId: panel.chatId,
            more: next !== undefined,
            query: `${panel.filter} ${panel.query}`,
            part,
          }),
        onFailure: error => Message.FailedRoom({ error: reason(error) }),
      }),
    ),
)

const isMade = Schema.is(Schema.Struct({ id: Schema.Number }))

/** Makes the changes one after another, and says what follows. */
export const ChangeRoom = Command.make(
  'ChangeRoom',
  {
    args: {
      accountId: Schema.String,
      chatId: Schema.String,
      calls: Schema.Array(RoomCall),
      then: RoomThen,
    },
  },
  ({ accountId, chatId, calls, then }) =>
    Effect.tryPromise(async () => {
      let answer: unknown
      for (const { command, args } of calls) {
        answer = await accountCall(accountId, command, args)
      }
      return answer
    }).pipe(
      Effect.match({
        onSuccess: answer => {
          const [face] = then === 'Open' ? decodeFace(answer) : []
          return Message.ChangedRoom({
            chatId,
            then,
            ...(face === undefined ? {} : { face }),
            ...(typeof answer === 'string' ? { link: answer } : {}),
            ...(['create_topic', 'new_topic'].includes(
              calls.at(-1)?.command ?? '',
            ) && isMade(answer)
              ? { topicId: answer.id }
              : {}),
          })
        },
        onFailure: error => Message.FailedRoom({ error: reason(error) }),
      }),
    ),
)

/** Reads a picture into the form, small and square. */
export const ReadRoomPhoto = Command.make(
  'ReadRoomPhoto',
  { args: { file: Schema.instanceOf(File) } },
  ({ file }) =>
    Effect.tryPromise(() => squareJpeg(file)).pipe(
      Effect.match({
        onSuccess: value => Message.EditedRoomField({ name: 'photo', value }),
        onFailure: error => Message.FailedRoom({ error: reason(error) }),
      }),
    ),
)

/** Adds the people of these private chats. */
export const AddToRoom = Command.make(
  'AddToRoom',
  {
    args: {
      accountId: Schema.String,
      chatId: Schema.String,
      people: Schema.Array(Schema.String),
    },
  },
  ({ accountId, chatId, people }) =>
    Effect.tryPromise(async () => {
      for (const chat of people) {
        const person = await personOfChat(accountId, chat)
        if (person === null) {
          throw new Error(t('Someone picked is no person to add.'))
        }
        try {
          await accountCall(accountId, 'add_member', {
            chatId,
            userId: person.user,
          })
        } catch (error) {
          return Message.RefusedRoomPerson({
            error: desktopFailure(error),
            person: { chat, user: person.user },
          })
        }
      }
      return Message.ChangedRoom({ chatId, then: 'Back' })
    }).pipe(
      Effect.match({
        onSuccess: said => said,
        onFailure: error => Message.FailedRoom({ error: reason(error) }),
      }),
    ),
)

/** Sends one who could not be added an invite of their own. */
export const InviteToRoom = Command.make(
  'InviteToRoom',
  {
    args: {
      accountId: Schema.String,
      chatId: Schema.String,
      chat: Schema.String,
      user: Schema.String,
    },
  },
  ({ accountId, chatId, chat, user }) =>
    Effect.tryPromise(() =>
      accountCall(accountId, 'invite_member', { chatId, userId: user }),
    ).pipe(
      Effect.match({
        onSuccess: () => Message.InvitedRefused({ chat }),
        onFailure: error => Message.FailedRoom({ error: reason(error) }),
      }),
    ),
)

// What this account may do.

const accessOf = (model: Model, chatId: string): RoomAccess | undefined =>
  Option.getOrUndefined(
    Option.filter(model.rooms.access, access => access.chatId === chatId),
  )

/** Whether the account may do this in the chat. */
export const may = (
  model: Model,
  chatId: string,
  right: AdminRight,
): boolean => {
  const role = accessOf(model, chatId)?.role
  return (
    role?._tag === 'Owner' ||
    (role?._tag === 'Admin' && role.rights.includes(right))
  )
}

export const runs = (model: Model, chatId: string): boolean => {
  const role = accessOf(model, chatId)?.role
  return role?._tag === 'Owner' || role?._tag === 'Admin'
}

export const editRule = (model: Model, chatId: string): EditRule | undefined =>
  accessOf(model, chatId)?.edit

export const clearRule = (
  model: Model,
  chatId: string,
): ClearRule | undefined => accessOf(model, chatId)?.clear

/** What it may do in a forum that is run from the app; asked with the rest. */
export const forumRule = (
  model: Model,
  chatId: string,
): ForumRule | undefined => accessOf(model, chatId)?.forum

const askAccess = (model: Model, accountId: string, chatId: string) => {
  const offered = (feature: Feature) => canInChat(model, chatId, feature)
  // What one question fails to answer is not offered; the rest stands.
  const part = <S extends Schema.Decoder<unknown>>(
    wanted: boolean,
    shape: S,
    command: string,
  ): Promise<S['Type'] | undefined> =>
    wanted
      ? ask(shape, accountId, command, { chatId }).catch(() => undefined)
      : Promise.resolve(undefined)
  const group = isRoom(model, chatId)
  const wants = {
    role: group && offered('members'),
    edit: group && offered('editChat'),
    clear: offered('clearHistory'),
    forum: group && offered('runForums') && opensTopics(model, chatId),
  }
  return Effect.promise(async () => {
    const [role, edit, clear, forum] = await Promise.all([
      part(wants.role, Role, 'own_role'),
      part(wants.edit, EditRule, 'edit_rule'),
      part(wants.clear, ClearRule, 'clear_rule'),
      part(wants.forum, ForumRule, 'forum_rule'),
    ])
    return Message.LoadedRoomAccess({
      access: {
        chatId,
        ...(role === undefined ? {} : { role }),
        ...(edit === undefined ? {} : { edit }),
        ...(clear === undefined ? {} : { clear }),
        ...(forum === undefined ? {} : { forum }),
      },
    })
  })
}

const kindOf = (model: Model, chatId: string) =>
  accountOfChat(model.accounts, chatId)?.chats.find(chat => chat.id === chatId)
    ?.kind

/** Whether a chat is a group or channel. */
export const isRoom = (model: Model, chatId: string): boolean => {
  const kind = kindOf(model, chatId)
  return kind === 'Group' || kind === 'Channel'
}

/** The chat looked after: the open panel's, else the open profile's. */
export const lookedAfter = (model: Model): string => {
  // A forum's topic is changed from the topic list, with no profile open.
  const inPanel = Option.match(model.rooms.panel, {
    onNone: () => '',
    onSome: panel => panel.chatId,
  })
  if (inPanel !== '') {
    return inPanel
  }
  if (Option.isSome(model.profile)) {
    return model.profile.value.chatId
  }
  // The rules of a forum's topics are opened from its topic list.
  const open = Option.getOrElse(model.maybeOpenChatId, () => '')
  const forum = baseChatId(open)
  return isTopicList(open) &&
    (['topicRules', 'runForums'] as const).some(feature =>
      canInChat(model, forum, feature),
    )
    ? forum
    : ''
}

/**
 * Has the network count who is online in a group until the stream ends,
 * however it ends: also when the start of it failed.
 */
export const countingOnline = (
  accountId: string,
  chatId: string,
  call: typeof accountCall = accountCall,
): Stream.Stream<Message> => {
  const turn = (on: boolean) =>
    Effect.ignore(
      Effect.tryPromise(() => call(accountId, 'count_online', { chatId, on })),
    )
  return Stream.callback<Message>(() =>
    Effect.acquireRelease(turn(true), () => turn(false)),
  )
}

/** While a group's profile is open and the app is in front. */
export const countSubscriptions = (model: Model) => {
  const chatId = Option.match(model.profile, {
    onNone: () => '',
    onSome: profile => profile.chatId,
  })
  const accountId = accountOfChat(model.accounts, chatId)?.id
  return accountId === undefined ||
    model.fixturePreview ||
    !model.visible ||
    kindOf(model, chatId) !== 'Group' ||
    !canInChat(model, chatId, 'profile')
    ? []
    : [
        Subscription.make('count-online', [accountId, chatId], () =>
          countingOnline(accountId, chatId),
        ),
      ]
}

/** Asks what the account may do in the chat it looks after. */
export const roomSubscriptions = (model: Model) => {
  const chatId = lookedAfter(model)
  const accountId = accountOfChat(model.accounts, chatId)?.id
  return accountId === undefined ||
    model.fixturePreview ||
    !(['members', 'editChat', 'clearHistory', 'runForums'] as const).some(
      feature => canInChat(model, chatId, feature),
    )
    ? []
    : [
        Subscription.make(
          'room-access',
          [accountId, chatId, model.writing.asked],
          () => Stream.fromEffect(askAccess(model, accountId, chatId)),
        ),
      ]
}

// The words.

/** "120 members, 14 online", "2 subscribers"; '' where nothing is known. */
export const headcount = (model: Model, chatId: string): string => {
  const known = model.rooms.counts[chatId]
  const info = model.chatInfos[chatId]
  const members = known?.members ?? info?.members ?? 0
  const online = known?.online ?? info?.online ?? 0
  if (members === 0) {
    return ''
  }
  return [
    kindOf(model, chatId) === 'Channel'
      ? tCount(members, '{count} subscriber', '{count} subscribers')
      : tCount(members, '{count} member', '{count} members'),
    ...(online === 0 ? [] : [t('{online} online', { online })]),
  ].join(', ')
}

export const birthdayLabel = (
  birthday:
    | {
        readonly day: number
        readonly month: number
        readonly year?: number | undefined
      }
    | undefined,
): string =>
  birthday === undefined
    ? ''
    : new Date(
        Date.UTC(birthday.year ?? 2000, birthday.month - 1, birthday.day),
      ).toLocaleDateString(locale('en-GB'), {
        timeZone: 'UTC',
        day: 'numeric',
        month: 'long',
        ...(birthday.year !== undefined && { year: 'numeric' }),
      })

// The changes.

/** A list with one of its items at another place. */
export const placed = <A>(
  list: ReadonlyArray<A>,
  from: number,
  to: number,
): ReadonlyArray<A> => {
  const rest = list.filter((_, at) => at !== from)
  return [
    ...rest.slice(0, to),
    ...list.slice(from, from + 1),
    ...rest.slice(to),
  ]
}

const sorted = (picks: ReadonlyArray<string>): string =>
  [...picks].sort().join()

const DAY = 86_400
const now = (): number => Math.floor(Date.now() / 1000)

/** The ends and limits of links that are made once and never changed. */
export const LINK_SPANS = [
  ['0', english('Never')],
  [String(1800), english('30 minutes')],
  [String(3600), english('1 hour')],
  [String(6 * 3600), english('6 hours')],
  [String(12 * 3600), english('12 hours')],
  [String(DAY), english('1 day')],
  [String(7 * DAY), english('1 week')],
] as const
export const LINK_LIMITS = ['0', '1', '5', '10', '25', '50', '100'] as const

/** Seconds from now until a limit or a link ends; '0': never. */
export const SPANS = [
  ['0', english('For good')],
  [String(3600), english('1 hour')],
  [String(DAY), english('1 day')],
  [String(7 * DAY), english('1 week')],
  [String(30 * DAY), english('30 days')],
] as const

const until = (span: string | undefined): number => {
  const seconds = Number(span ?? '0')
  return seconds > 0 ? now() + seconds : 0
}

/** The local day of `2026-12-23`: its first second, or its last. */
export const dayEdge = (day: string, end: boolean): number | undefined => {
  const parts = /^(\d{4})-(\d\d)-(\d\d)$/.exec(day)
  return parts === null
    ? undefined
    : Math.floor(
        new Date(
          Number(parts[1]),
          Number(parts[2]) - 1,
          Number(parts[3]) + (end ? 1 : 0),
        ).getTime() / 1000,
      ) - (end ? 1 : 0)
}

const roleOfForm = (panel: RoomPanel): Role => {
  const picked = new Set(panel.picks)
  switch (panel.fields['role']) {
    case 'Admin':
      return { _tag: 'Admin', rights: rightsOf(picked) }
    case 'Restricted':
      return {
        _tag: 'Restricted',
        // The ticks are what they may do.
        refused: MemberRight.literals.filter(right => !picked.has(right)),
        until: until(panel.fields['span']),
      }
    case 'Banned':
      return { _tag: 'Banned', until: until(panel.fields['span']) }
    default:
      return { _tag: 'Member' }
  }
}

const rightsOf = (picked: ReadonlySet<string>): ReadonlyArray<AdminRight> =>
  ADMIN_RIGHTS.flatMap(([right]) => (picked.has(right) ? [right] : []))

/** What an admin may do, in words. */
export const ADMIN_RIGHTS: ReadonlyArray<readonly [AdminRight, string]> = [
  ['ChangeInfo', english('Change the name, photo and description')],
  ['Post', english('Post messages')],
  ['EditPosts', english('Edit the posts of others')],
  ['DeleteMessages', english('Delete messages')],
  ['Invite', english('Add people')],
  ['Ban', english('Restrict and ban people')],
  ['Pin', english('Pin messages')],
  ['Topics', english('Manage topics')],
  ['AddAdmins', english('Add admins')],
  ['Calls', english('Manage calls')],
  ['Stories', english('Post stories')],
  ['Tags', english('Change the tags of others')],
  ['Anonymous', english('Remain anonymous')],
]

/** What a plain member may do, in words. */
export const MEMBER_RIGHTS: ReadonlyArray<readonly [MemberRight, string]> = [
  ['Text', english('Send text messages')],
  ['Photos', english('Send photos')],
  ['Videos', english('Send videos')],
  ['Files', english('Send files')],
  ['Music', english('Send music##may')],
  ['Voice', english('Send voice messages')],
  ['RoundVideo', english('Send video messages')],
  ['Stickers', english('Send stickers and GIFs')],
  ['Polls', english('Send polls')],
  ['Links', english('Show link previews')],
  ['Invite', english('Add people')],
  ['Pin', english('Pin messages')],
  ['ChangeInfo', english('Change the name, photo and description')],
  ['Topics', english('Create topics')],
]

/** Those the network lets a group's admins choose. Where writing is one
 *  right as a whole, 'Text' is it. */
export const rightsToChoose = (
  panel: Pick<RoomPanel, 'fields'>,
): ReadonlyArray<readonly [MemberRight, string]> => {
  const choices = (panel.fields['choices'] ?? '').split(' ').filter(Boolean)
  return choices.length === 0
    ? MEMBER_RIGHTS
    : MEMBER_RIGHTS.filter(([right]) => choices.includes(right)).map(
        ([right, words]) =>
          right === 'Text' && !choices.includes('Photos')
            ? [right, english('Send messages')]
            : [right, words],
      )
}

/** Slow mode's steps, in seconds. */
export const SLOW = [
  ['0', english('Off##slow mode')],
  ['10', english('10 seconds')],
  ['30', english('30 seconds')],
  ['60', english('1 minute')],
  ['300', english('5 minutes')],
  ['900', english('15 minutes')],
  ['3600', english('1 hour')],
] as const

type Change = {
  readonly calls: ReadonlyArray<RoomCall>
  readonly then: RoomThen
}

/**
 * What the form's button changes; undefined while the form is not whole.
 * `clear` is what the account may do with the chat's history.
 */
export const submission = (
  panel: RoomPanel,
  clear?: ClearRule,
): Change | undefined => {
  const { chatId, fields, picks, was } = panel
  const field = (name: string) => (fields[name] ?? '').trim()
  const changed = (name: string) => field(name) !== (was[name] ?? '').trim()
  const ticksChanged = sorted(picks) !== (was['ticks'] ?? '')
  const call = (command: string, args: Record<string, unknown>): RoomCall => ({
    command,
    args: chatId === '' ? args : { chatId, ...args },
  })
  switch (panel.view) {
    case 'edit':
      return field('title') === ''
        ? undefined
        : {
            calls: [
              ...(changed('title')
                ? [call('set_title', { title: field('title') })]
                : []),
              ...(changed('description')
                ? [call('set_description', { text: field('description') })]
                : []),
              ...(changed('name')
                ? [
                    call('set_public_name', {
                      name: field('name').replace(/^@/, ''),
                    }),
                  ]
                : []),
            ],
            then: 'Close',
          }
    case 'member': {
      const user = panel.member?.user.id
      const role = roleOfForm(panel)
      const roleChanged = changed('role') || changed('span') || ticksChanged
      return user === undefined || field('role') === 'Owner'
        ? undefined
        : {
            calls: [
              ...(roleChanged ? [call('set_role', { user, role })] : []),
              ...(changed('tag')
                ? [call('set_tag', { user, tag: field('tag') })]
                : []),
            ],
            then: 'Back',
          }
    }
    case 'permissions':
      return {
        calls: [
          ...(ticksChanged
            ? [
                call('set_refused', {
                  chatId: ruled(panel),
                  refused: MemberRight.literals.filter(
                    right => !picks.includes(right),
                  ),
                }),
              ]
            : []),
          // Last: a small group becomes another chat with it.
          ...(changed('slow')
            ? [
                call('set_slow_mode', {
                  chatId: ruled(panel),
                  seconds: Number(field('slow')),
                }),
              ]
            : []),
        ],
        then: 'Close',
      }
    case 'link': {
      const asks = picks.includes('asks')
      const rules = {
        name: field('name'),
        expires:
          field('span') === 'kept'
            ? Number(field('expires'))
            : until(field('span')),
        // Those an admin lets in are not counted.
        limit: asks ? 0 : Math.max(0, Math.floor(Number(field('limit'))) || 0),
        asks,
      }
      return {
        calls: [
          panel.link === undefined
            ? call('make_link', { rules })
            : call('change_link', { link: panel.link, rules }),
        ],
        then: 'Back',
      }
    }
    case 'clear': {
      const days = field('what') === 'days'
      const everyone =
        picks.includes('everyone') && (!days || clear?.daysEveryone === true)
      if (!days) {
        return {
          calls: [call('clear_history', { from: 0, to: 0, everyone })],
          then: 'Close',
        }
      }
      const from = dayEdge(field('from'), false)
      const to = dayEdge(field('to') || field('from'), true)
      return from === undefined || to === undefined || to < from
        ? undefined
        : {
            calls: [call('clear_history', { from, to, everyone })],
            then: 'Close',
          }
    }
    case 'folder': {
      const rules = folderRules(panel)
      const holds =
        rules.chats.length > 0 || FOLDER_KINDS.some(([kind]) => rules[kind])
      return rules.title === '' || !holds
        ? undefined
        : {
            calls: [
              call('save_folder', {
                rules,
                ...(panel.folder === undefined ? {} : { folder: panel.folder }),
              }),
            ],
            then: 'Back',
          }
    }
    case 'channel':
      return field('title') === ''
        ? undefined
        : {
            calls: [
              call('create_chat', {
                title: field('title'),
                description: field('description'),
                channel: true,
              }),
            ],
            then: 'Open',
          }
    case 'topic':
      return field('name') === ''
        ? undefined
        : panel.topic === undefined
          ? {
              calls: [
                panel.runs === true
                  ? call('new_topic', {
                      topic: {
                        name: field('name'),
                        kind: field('kind'),
                        group: field('group'),
                      },
                    })
                  : call('create_topic', { name: field('name') }),
              ],
              then: 'Close',
            }
          : {
              calls: [
                call('edit_topic', {
                  topicId: panel.topic,
                  name: field('name'),
                  ...(changed('icon') ? { icon: field('icon') } : {}),
                }),
              ],
              then: 'Close',
            }
    case 'forum':
      return field('title') === ''
        ? undefined
        : {
            calls: [
              {
                command: 'new_forum',
                args: {
                  title: field('title'),
                  ...(field('photo') === ''
                    ? {}
                    : { photo: photoUpload(field('photo')) }),
                },
              },
            ],
            then: 'Close',
          }
    case 'topicGroups':
      return field('name') === ''
        ? undefined
        : {
            calls: [call('new_topic_group', { name: field('name') })],
            then: 'Again',
          }
    case 'dropTopic':
      return {
        calls: [call('delete_topic', { topicId: panel.topic })],
        then: 'Close',
      }
    case 'dropForum':
      return { calls: [call('delete_group', {})], then: 'Gone' }
    case 'reply':
      return !/^\/?[^\s/]+$/u.test(field('shortcut')) || field('text') === ''
        ? undefined
        : {
            calls: [
              call('save_quick_reply', {
                quickReply: {
                  id: panel.reply?.id ?? '',
                  shortcut: field('shortcut').replace(/^\//u, ''),
                  text: field('text'),
                },
              }),
            ],
            then: 'Back',
          }
    case 'members':
    case 'add':
    case 'links':
    case 'asks':
    case 'log':
    case 'common':
    case 'similar':
    case 'folders':
    case 'replies':
      return undefined
  }
}

/** The form's fields and ticks as a view opens with them. */
const opening = (
  model: Model,
  panel: RoomPanel,
): Pick<RoomPanel, 'fields' | 'picks'> => {
  const { member } = panel
  switch (panel.view) {
    case 'member': {
      const role = member?.role ?? { _tag: 'Member' as const }
      return {
        fields: {
          role: role._tag === 'Left' ? 'Member' : role._tag,
          tag: member?.tag ?? '',
          span: '0',
        },
        picks:
          role._tag === 'Admin'
            ? rightsOf(new Set(role.rights))
            : role._tag === 'Restricted'
              ? MemberRight.literals.filter(
                  right => !role.refused.includes(right),
                )
              : [],
      }
    }
    case 'link': {
      const link = panel.links.find(known => known.link === panel.link)
      return {
        fields: {
          name: link?.name ?? '',
          limit: String(link?.limit ?? 0),
          expires: String(link?.expires ?? 0),
          span: (link?.expires ?? 0) > 0 ? 'kept' : '0',
        },
        picks: link?.asks === true ? ['asks'] : [],
      }
    }
    case 'clear':
      return {
        fields: { what: 'all', from: '', to: '' },
        // A channel's history goes for everyone or not at all.
        picks:
          clearRule(model, panel.chatId)?.own === false ? ['everyone'] : [],
      }
    case 'topic': {
      const topic = model.topics[panel.chatId]?.topics.find(
        known => known.id === panel.topic,
      )
      return {
        fields: {
          name: topic?.name ?? '',
          icon: topic?.emoji ?? '',
          kind: 'text',
          group: '',
        },
        picks: [],
      }
    }
    case 'reply':
      return {
        fields: {
          shortcut: panel.reply?.shortcut ?? '',
          text: panel.reply?.text ?? '',
        },
        picks: [],
      }
    default:
      return { fields: {}, picks: [] }
  }
}

// The handlers.

const evolveRooms = ($: Step, change: (rooms: Rooms) => Partial<Rooms>): Step =>
  $.evolve({ rooms: known => ({ ...known, ...change(known) }) })

const withPanel = ($: Step, change: Partial<RoomPanel>): Step =>
  evolveRooms($, rooms => ({
    panel: Option.map(rooms.panel, panel => ({ ...panel, ...change })),
  }))

/** The fields as they came, to tell what the person changed. */
const asCame = (panel: Pick<RoomPanel, 'fields' | 'picks'>) => ({
  ...panel.fields,
  ticks: sorted(panel.picks),
})

/** A topic's name, where the view is about one's own rules. */
const titled = (
  model: Model,
  chatId: string,
  view: RoomView,
  topic: number | undefined,
): string | undefined =>
  view === 'permissions'
    ? model.topics[chatId]?.topics.find(({ id }) => id === topic)?.name
    : undefined

/** Shows a view: at once where it asks nothing, else once answered. */
const show = ($: Step, next: RoomPanel): Step => {
  const form = opening($.model, next)
  const still = asksNothing(next)
  const panel: RoomPanel = {
    ...next,
    ...form,
    was: asCame(form),
    note: '',
    refused: undefined,
    status: still ? 'Loaded' : 'Loading',
  }
  const shown = evolveRooms($, () => ({ panel: Option.some(panel) }))
  return still ? shown : shown.run(LoadRoom.make({ panel }))
}

/** Loads the open view again, what it shows standing meanwhile. */
const again = ($: Step): Step =>
  Option.match($.model.rooms.panel, {
    onNone: () => $,
    onSome: panel =>
      asksNothing(panel)
        ? withPanel($, { status: 'Loaded' })
        : withPanel($, { status: 'Loading' }).run(LoadRoom.make({ panel })),
  })

const back = ($: Step): Step =>
  Option.match($.model.rooms.panel, {
    onNone: () => $,
    onSome: panel => {
      const [view, ...from] = panel.from
      return view === undefined
        ? closed($)
        : show($, { ...panel, view, from, next: undefined })
    },
  })

const closed = ($: Step): Step =>
  evolveRooms($, () => ({ panel: Option.none() }))

const send = ($: Step, { calls, then }: Change): Step => {
  const panel = Option.getOrUndefined($.model.rooms.panel)
  if (panel === undefined || panel.status !== 'Loaded') {
    return $
  }
  if (calls.length === 0) {
    return then === 'Close' ? closed($) : then === 'Back' ? back($) : $
  }
  return withPanel($, { status: 'Busy', note: '' }).run(
    ChangeRoom.make({
      accountId: panel.accountId,
      chatId: panel.chatId,
      calls,
      then,
    }),
  )
}

/** A chat of the account's list, or of none. */
const isAccounts = (model: Model, chatId: string) => (id: string) =>
  accountOfChat(model.accounts, id)?.id ===
  accountOfChat(model.accounts, chatId)?.id

/** The pinned chats beside this one, as they stand. */
export const pinnedBeside = (
  model: Model,
  chatId: string,
): ReadonlyArray<string> => {
  const archived =
    model.faces.find(face => face.id === chatId)?.archived === true
  const own = isAccounts(model, chatId)
  return model.faces
    .filter(
      face =>
        face.pinned === true &&
        (face.archived === true) === archived &&
        own(face.id),
    )
    .sort((a, b) => {
      const [first, second] = [BigInt(a.order ?? '0'), BigInt(b.order ?? '0')]
      return first === second ? 0 : first < second ? 1 : -1
    })
    .map(face => face.id)
}

export const OrderPinned = Command.make(
  'OrderPinned',
  {
    args: {
      accountId: Schema.String,
      chatIds: Schema.Array(Schema.String),
      archived: Schema.Boolean,
    },
  },
  ({ accountId, chatIds, archived }) =>
    Effect.tryPromise(() =>
      accountCall(accountId, 'order_pinned', { chatIds, archived }),
    ).pipe(
      Effect.match({
        onSuccess: () => Message.CompletedQuietly(),
        onFailure: error => Message.FailedRoom({ error: reason(error) }),
      }),
    ),
)

/** Puts a pinned chat at another's place; shown at once. */
const movePinned = ($: Step, chatId: string, to: number): Step => {
  const { model } = $
  const order = pinnedBeside(model, chatId)
  const at = order.indexOf(chatId)
  const accountId = accountOfChat(model.accounts, chatId)?.id
  if (
    at < 0 ||
    to < 0 ||
    to >= order.length ||
    to === at ||
    accountId === undefined
  ) {
    return $
  }
  const chatIds = placed(order, at, to)
  // Each takes the sort key of the place it has now.
  const keys = order.map(
    id => model.faces.find(face => face.id === id)?.order ?? '0',
  )
  const moved = $.evolve({
    chatMenu: Option.none(),
    faces: faces =>
      faces.map(face => {
        const place = chatIds.indexOf(face.id)
        return place < 0 ? face : { ...face, order: keys[place] ?? '0' }
      }),
  })
  return model.fixturePreview
    ? moved
    : moved.run(
        OrderPinned.make({
          accountId,
          chatIds,
          archived:
            model.faces.find(face => face.id === chatId)?.archived === true,
        }),
      )
}

/** A live word on how many are online. */
export const headcountChanged = (
  $: Step,
  event: {
    readonly chatId: string
    readonly online: number
    readonly members?: number | undefined
  },
): Step =>
  evolveRooms($, rooms => {
    const members = event.members ?? rooms.counts[event.chatId]?.members
    return {
      counts: {
        ...rooms.counts,
        [event.chatId]: {
          online: event.online,
          ...(members === undefined ? {} : { members }),
        },
      },
    }
  })

export const roomUpdates = (steps: RoomSteps) => ({
  OpenedRoom: ($: Step, opened: Of<'OpenedRoom'>): Step => {
    const { model } = $
    const before = Option.getOrUndefined(model.rooms.panel)
    const { chatId, view } = opened
    // From one view to the next: Back leads to the first.
    if (before !== undefined && before.chatId === chatId) {
      return before.status !== 'Loaded'
        ? $
        : show($, {
            ...before,
            view,
            title: titled(model, chatId, view, before.topic) ?? before.title,
            from: [before.view, ...before.from],
            next: undefined,
            ...(view === 'member' ? { member: opened.member } : {}),
            ...(view === 'link' ? { link: opened.link } : {}),
            ...(view === 'folder' ? { folder: opened.folder } : {}),
            ...(view === 'reply' ? { reply: opened.reply } : {}),
          })
    }
    const accountId =
      opened.accountId ?? accountOfChat(model.accounts, chatId)?.id
    if (accountId === undefined || model.fixturePreview) {
      return $
    }
    const title =
      titled(model, chatId, view, opened.topic) ??
      model.accounts
        .flatMap(account => account.chats)
        .find(chat => chat.id === chatId)?.title ??
      ''
    return show($.evolve({ menuOpen: false, headerMenuOpen: false }), {
      ...noParts,
      accountId,
      chatId,
      title,
      view,
      from: [],
      status: 'Loading',
      note: '',
      filter: 'All',
      query: '',
      was: {},
      member: opened.member,
      link: opened.link,
      folder: opened.folder,
      topic: opened.topic,
      reply: opened.reply,
      runs: canInChat(model, chatId, 'runForums'),
    })
  },
  LoadedRoom: (
    $: Step,
    { view, chatId, more, query, part }: Of<'LoadedRoom'>,
  ): Step => {
    const panel = Option.getOrUndefined($.model.rooms.panel)
    if (
      panel === undefined ||
      panel.view !== view ||
      panel.chatId !== chatId ||
      `${panel.filter} ${panel.query}` !== query
    ) {
      return $
    }
    const joined = <A>(
      old: ReadonlyArray<A>,
      fresh: ReadonlyArray<A> | undefined,
    ) => (fresh === undefined ? old : more ? [...old, ...fresh] : fresh)
    const fields = part.fields ?? panel.fields
    const picks = part.picks ?? panel.picks
    return withPanel($, {
      status: 'Loaded',
      members: joined(panel.members, part.members),
      log: joined(panel.log, part.log),
      chats: joined(panel.chats, part.chats),
      links: part.links ?? panel.links,
      asks: part.asks ?? panel.asks,
      icons: part.icons ?? panel.icons,
      groups: part.groups ?? panel.groups,
      replies: part.replies ?? panel.replies,
      total: part.total ?? panel.total,
      next: part.next,
      fields,
      picks,
      was: asCame({ fields, picks }),
    })
  },
  FailedRoom: ($: Step, { error }: Of<'FailedRoom'>): Step =>
    Option.isNone($.model.rooms.panel)
      ? $.evolve({ notice: error })
      : withPanel($, { status: 'Loaded', note: error }),
  RefusedRoomPerson: (
    $: Step,
    { error, person }: Of<'RefusedRoomPerson'>,
  ): Step =>
    Option.match($.model.rooms.panel, {
      onNone: () => $.evolve({ notice: error }),
      onSome: panel =>
        withPanel($, {
          status: 'Loaded',
          note: error,
          refused: person,
          // Those before them are in.
          picks: panel.picks.slice(
            Math.max(0, panel.picks.indexOf(person.chat)),
          ),
        }),
    }),
  ClickedInviteRefused: ($: Step): Step => {
    const panel = Option.getOrUndefined($.model.rooms.panel)
    return panel?.refused === undefined || panel.status !== 'Loaded'
      ? $
      : withPanel($, { status: 'Busy', note: '' }).run(
          InviteToRoom.make({
            accountId: panel.accountId,
            chatId: panel.chatId,
            ...panel.refused,
          }),
        )
  },
  InvitedRefused: ($: Step, { chat }: Of<'InvitedRefused'>): Step => {
    const panel = Option.getOrUndefined($.model.rooms.panel)
    if (panel?.refused?.chat !== chat) {
      return $
    }
    const picks = panel.picks.filter(pick => pick !== chat)
    const invited = withPanel($, {
      status: 'Loaded',
      note: '',
      refused: undefined,
      picks,
    })
    return picks.length === 0 ? back(invited) : invited
  },
  ChangedRoom: (
    $: Step,
    { chatId, then, face, link, topicId }: Of<'ChangedRoom'>,
  ): Step => {
    if (!Option.exists($.model.rooms.panel, panel => panel.chatId === chatId)) {
      return $
    }
    // What the account may do is asked anew with the profile's next look.
    const settled = withPanel($, { status: 'Loaded' })
    switch (then) {
      case 'Close': {
        const done = refreshed(closed(settled), chatId)
        const accountId = accountOfChat($.model.accounts, chatId)?.id
        // A long list of topics does not take in one it only hears of.
        return topicId === undefined || accountId === undefined
          ? done
          : done.run(LoadTopic.make({ accountId, chatId, topicId }))
      }
      case 'Back': {
        const view = Option.getOrUndefined($.model.rooms.panel)?.view
        const done = back(settled)
        // The profile behind the dialog lists and counts them too.
        return (view === 'member' || view === 'add') &&
          Option.exists($.model.people.members, at => at.chatId === chatId)
          ? steps.loadMembers(refreshed(done, chatId), chatId)
          : done
      }
      case 'Again':
        return again(settled)
      case 'Gone':
        return steps.gone(closed(settled), chatId)
      case 'Open':
        return face === undefined
          ? closed(settled)
          : steps.openChat(closed(settled), face, undefined)
      case 'Link':
        return link === undefined
          ? settled
          : withPanel(settled, {
              fields: Option.match(settled.model.rooms.panel, {
                onNone: () => ({}),
                onSome: panel => ({ ...panel.fields, shared: link }),
              }),
            })
    }
  },
  PickedRoomAccount: ($: Step, { accountId }: Of<'PickedRoomAccount'>): Step =>
    again(withPanel($, { accountId, replies: [] })),
  EditedRoomField: ($: Step, { name, value }: Of<'EditedRoomField'>): Step =>
    Option.match($.model.rooms.panel, {
      onNone: () => $,
      onSome: panel =>
        withPanel($, {
          fields: { ...panel.fields, [name]: value },
          // Another role has other ticks: what most of them get.
          ...(panel.view === 'member' && name === 'role'
            ? { picks: usualPicks(value) }
            : {}),
        }),
    }),
  ChoseRoomPhoto: ($: Step, { files }: Of<'ChoseRoomPhoto'>): Step => {
    const file = files[0]
    return file === undefined ? $ : $.run(ReadRoomPhoto.make({ file }))
  },
  ToggledRoomPick: ($: Step, { pick }: Of<'ToggledRoomPick'>): Step =>
    Option.match($.model.rooms.panel, {
      onNone: () => $,
      onSome: panel =>
        withPanel($, {
          picks: panel.picks.includes(pick)
            ? panel.picks.filter(known => known !== pick)
            : [...panel.picks, pick],
        }),
    }),
  FilteredRoomMembers: ($: Step, { filter }: Of<'FilteredRoomMembers'>): Step =>
    again(withPanel($, { filter, members: [], next: undefined })),
  SearchedRoomMembers: ($: Step, { query }: Of<'SearchedRoomMembers'>): Step =>
    again(withPanel($, { query, next: undefined })),
  ClickedMoreRoom: ($: Step): Step =>
    Option.match($.model.rooms.panel, {
      onNone: () => $,
      onSome: panel =>
        panel.next === undefined || panel.status !== 'Loaded'
          ? $
          : withPanel($, { status: 'Loading' }).run(
              LoadRoom.make({ panel, next: panel.next }),
            ),
    }),
  SubmittedRoom: ($: Step): Step => {
    const panel = Option.getOrUndefined($.model.rooms.panel)
    if (panel === undefined || panel.status !== 'Loaded') {
      return $
    }
    if (panel.view === 'add') {
      return panel.picks.length === 0
        ? $
        : withPanel($, { status: 'Busy', note: '', refused: undefined }).run(
            AddToRoom.make({
              accountId: panel.accountId,
              chatId: panel.chatId,
              people: panel.picks,
            }),
          )
    }
    const change = submission(panel, clearRule($.model, panel.chatId))
    return change === undefined ? $ : send($, change)
  },
  PressedRoom: ($: Step, change: Of<'PressedRoom'>): Step => send($, change),
  ClickedRoomBack: ($: Step): Step => back($),
  ClosedRoom: ($: Step): Step => closed($),
  CopiedRoomLink: ($: Step, { link }: Of<'CopiedRoomLink'>): Step =>
    steps.copy($, link),
  ClickedNamedChat: ($: Step, { chat }: Of<'ClickedNamedChat'>): Step =>
    steps.openChat(
      closed($).evolve({
        profile: Option.none(),
        who: noWho,
        addressBook: withoutPage,
      }),
      {
        id: chat.id,
        title: chat.title,
        kind: chat.kind,
        time: '',
        preview: '',
        unread: 0,
        receipt: 'none',
        lines: [],
        ...(chat.photo === undefined ? {} : { photo: chat.photo }),
        ...(chat.mini === undefined ? {} : { mini: chat.mini }),
      },
      undefined,
    ),
  LoadedRoomAccess: ($: Step, { access }: Of<'LoadedRoomAccess'>): Step =>
    evolveRooms($, () => ({ access: Option.some(access) })),
  ClickedChooseChats: ($: Step, { chatId }: Of<'ClickedChooseChats'>): Step =>
    evolveRooms($.evolve({ menuOpen: false, chatMenu: Option.none() }), () => ({
      chosen: Option.some(chatId === undefined ? [] : [chatId]),
    })),
  ToggledChosenChat: ($: Step, { chatId }: Of<'ToggledChosenChat'>): Step =>
    evolveRooms($, rooms => ({
      chosen: Option.map(rooms.chosen, chosen =>
        chosen.includes(chatId)
          ? chosen.filter(id => id !== chatId)
          : [...chosen, chatId],
      ),
    })),
  ClosedChosenChats: ($: Step): Step =>
    evolveRooms($, () => ({ chosen: Option.none() })),
  ClickedChosenChange: (
    $: Step,
    { change }: Of<'ClickedChosenChange'>,
  ): Step => {
    const chosen = Option.getOrElse($.model.rooms.chosen, () => []).filter(
      chatId => takesChange($.model, chatId, change),
    )
    const changed = chosen.reduce(
      (step, chatId) => steps.change(step, chatId, change),
      evolveRooms($, () => ({ chosen: Option.none() })),
    )
    return change === 'Archive' || change === 'Unarchive'
      ? steps.toldArchived(changed, $.model, chosen, change === 'Archive')
      : changed
  },
  // Every chat with something unread that is in the list now, not the
  // Archive's: as if each were marked by hand.
  ClickedReadAll: ($: Step): Step =>
    unreadChats($.model).reduce(
      // Read with another own account's already (ones.ts).
      (step, chatId) =>
        isUnread(shownFace(step.model, chatId))
          ? steps.change(step, chatId, 'Read')
          : step,
      $.evolve({ menuOpen: false }),
    ),
  ClickedMovePinned: ($: Step, { chatId, by }: Of<'ClickedMovePinned'>): Step =>
    movePinned(
      $.evolve({ chatMenu: Option.none() }),
      chatId,
      pinnedBeside($.model, chatId).indexOf(chatId) + by,
    ),
  DraggedPinned: ($: Step, { chatId }: Of<'DraggedPinned'>): Step =>
    evolveRooms($, () => ({ dragged: chatId })),
  DroppedPinned: ($: Step, { chatId }: Of<'DroppedPinned'>): Step => {
    const { dragged } = $.model.rooms
    const dropped = evolveRooms($, () => ({ dragged: '' }))
    return dragged === ''
      ? dropped
      : movePinned(
          dropped,
          dragged,
          pinnedBeside($.model, dragged).indexOf(chatId),
        )
  },
})

/** What a change of several chats needs of each one's network. */
export const CHOSEN_NEEDS: Readonly<Record<ChosenChange, Feature>> = {
  Read: 'markUnread',
  Mute: 'mute',
  Unmute: 'mute',
  Archive: 'archive',
  Unarchive: 'archive',
  Pin: 'pinChats',
  Unpin: 'pinChats',
}

/** Whether a chat takes the change: every network's chats can be read. */
export const takesChange = (
  model: Model,
  chatId: string,
  change: ChosenChange,
): boolean =>
  change === 'Read' || canInChat(model, chatId, CHOSEN_NEEDS[change])

/** Whether choosing this chat leads anywhere: its network can take one of the
 *  changes the bar of chosen chats has. TikTok's takes none. */
export const canBeChosen = (model: Model, chatId: string): boolean =>
  Object.values(CHOSEN_NEEDS).some(need => canInChat(model, chatId, need))

/** The chats "Mark all as read" marks: unread, and not in the Archive. */
export const unreadChats = (model: Model): ReadonlyArray<string> =>
  model.faces
    .filter(
      face =>
        isUnread(faceHere(model.readHere, face)) && face.archived !== true,
    )
    .map(face => face.id)

/** What someone newly in a role usually may do. */
const usualPicks = (role: string): ReadonlyArray<string> =>
  role === 'Admin'
    ? ['ChangeInfo', 'DeleteMessages', 'Invite', 'Ban', 'Pin', 'Topics']
    : []

/** Asks for a chat's profile and rights again after a change to them. */
const refreshed = ($: Step, chatId: string): Step => {
  const accountId = accountOfChat($.model.accounts, chatId)?.id
  return accountId === undefined ||
    !canInChat($.model, chatId, 'profile') ||
    !Option.exists($.model.profile, profile => profile.chatId === chatId)
    ? $
    : $.run(ReloadProfile.make({ accountId, chatId }))
}

const ReloadProfile = Command.make(
  'ReloadProfile',
  { args: { accountId: Schema.String, chatId: Schema.String } },
  ({ accountId, chatId }) =>
    Effect.tryPromise(() => chatProfile(accountId, chatId)).pipe(
      Effect.match({
        onSuccess: info => Message.LoadedChatProfile({ chatId, info }),
        onFailure: () => Message.CompletedQuietly(),
      }),
    ),
)

/** The accounts that make channels, and those with folders to change. */
export const channelAccounts = (model: Model) =>
  accountsWith(model, 'newChannel')
export const forumAccounts = (model: Model) => accountsWith(model, 'runForums')
export const folderAccounts = (model: Model) =>
  accountsWith(model, 'editFolders')

export const replyAccounts = (model: Model) =>
  accountsWith(model, 'quickReplies')

/** Whether an account's folders can do more than hold the chats chosen. */
export const foldersCan = (
  model: Model,
  accountId: string,
  feature: 'folderKinds' | 'shareFolders',
): boolean =>
  accountsWith(model, feature).some(account => account.id === accountId)

/** What Back does to the panel, or to choosing chats. */
export const roomsBack = (model: Model): Option.Option<Message> =>
  Option.isSome(model.rooms.panel)
    ? Option.some(Message.ClickedRoomBack())
    : Option.isSome(model.rooms.chosen)
      ? Option.some(Message.ClosedChosenChats())
      : Option.none()

/** Shown while a view of `RoomView` is up. */
export const viewTitle: Readonly<Record<RoomView, string>> = {
  members: english('Members'),
  member: english('Member'),
  add: english('Add people##button'),
  edit: english('Edit'),
  permissions: english('What members may do'),
  links: english('Invite links'),
  link: english('Invite link'),
  asks: english('Requests to join'),
  log: english('Recent actions'),
  clear: english('Clear history'),
  common: english('Groups in common'),
  similar: english('Similar channels'),
  folders: english('Folders'),
  folder: english('Folder'),
  channel: english('New channel'),
  topic: english('Topic'),
  forum: english('New server'),
  topicGroups: english('Groups of topics'),
  dropTopic: english('Delete topic'),
  dropForum: english('Delete server'),
  replies: english('Quick replies'),
  reply: english('Quick reply'),
}
