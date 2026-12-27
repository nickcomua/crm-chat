/**
 * People on the networks (docs/plans/people.md), the same for every network
 * with the `people` capability: the page has no rule about any one network.
 *
 * - "Search on networks" under the search's own results asks the networks
 *   (every account with `people`, or the one picked) who goes by what was
 *   typed. Nothing typed goes to a network before that tap. The people
 *   found come grouped by account, each with Message (their private chat,
 *   made when there is none, then opened) and the buttons of what can be
 *   done about them now (`Person.actions`).
 * - New chat, in the menu: the same search in a dialog of its own, by name,
 *   username or number.
 * - Those who ask the account to be friends, and those it asked, wait with
 *   the message requests, with the same buttons.
 * - A private chat's profile shows its person's buttons.
 * - A group's profile lists who is in it (`groupMembers`), each opening
 *   their private chat (membersView.ts).
 * - New group: people picked from the account's private chats, a title,
 *   Create (`groupAdmin`).
 *
 * Every call here is one tap of the person's.
 */
import * as Effect from 'effect/Effect'
import * as Equal from 'effect/Equal'
import * as Option from 'effect/Option'
import * as Schema from 'effect/Schema'
import { Command, type Component } from 'effect/ui'

import { accountsWith } from './accountManager'
import { StoredFace } from './chatFace'
import { joinChat } from './joinLink'
import type { Model } from './main'
import { Message } from './message'
import { accountOfChat, can } from './networks'
import { accountCall, decodeFace, desktopFailure } from './telegram'
import { english, t } from './words'

type Step = Component.Step<Model, Message, never>
type Of<T extends Message['_tag']> = Extract<Message, { readonly _tag: T }>

/** What the account is to someone (`Relation` in crates/core). */
export const Relation = Schema.Literals([
  'none',
  'me',
  'friend',
  'following',
  'asked',
  'asks',
  'blocked',
])
export type Relation = typeof Relation.Type

/** What can be done about someone (`PersonAction` in crates/core). */
export const PersonAction = Schema.Literals([
  'add',
  'cancel',
  'accept',
  'decline',
  'remove',
  'follow',
  'unfollow',
  'block',
  'unblock',
])
export type PersonAction = typeof PersonAction.Type

/** Someone on a network, as the client says (`Person` in crates/core). */
export const Person = Schema.Struct({
  user: Schema.String,
  name: Schema.String,
  username: Schema.optional(Schema.String),
  bio: Schema.optional(Schema.String),
  photo: Schema.optional(Schema.Number),
  mini: Schema.optional(Schema.String),
  link: Schema.optional(Schema.String),
  relation: Relation,
  actions: Schema.optional(Schema.Array(PersonAction)),
  chatId: Schema.optional(Schema.String),
  private: Schema.optional(Schema.Boolean),
})
export type Person = typeof Person.Type

/** Someone in a group (`GroupMember` in crates/core). */
export const GroupMember = Schema.Struct({
  ...Person.fields,
  role: Schema.optional(Schema.Literals(['admin', 'owner'])),
})
export type GroupMember = typeof GroupMember.Type

/** The members a group's open profile lists, and where more begin. */
export const Members = Schema.Struct({
  chatId: Schema.String,
  list: Schema.Array(GroupMember),
  status: Schema.Literals(['Loading', 'Loaded', 'Failed']),
  error: Schema.optional(Schema.String),
  next: Schema.optional(Schema.String),
})
export type Members = typeof Members.Type

/** One account's answer to "Search on networks". */
export const Found = Schema.Struct({
  accountId: Schema.String,
  status: Schema.Literals(['Loading', 'Done', 'Failed']),
  people: Schema.Array(Person),
  error: Schema.optional(Schema.String),
})
export type Found = typeof Found.Type

/** The New group dialog. */
export const NewGroup = Schema.Struct({
  accountId: Schema.String,
  title: Schema.String,
  // The private chats whose people join.
  picked: Schema.Array(Schema.String),
  // Those with the people written to most (`topPeople`).
  top: Schema.Array(Schema.String),
  busy: Schema.Boolean,
  error: Schema.optional(Schema.String),
})
export type NewGroup = typeof NewGroup.Type

/** Someone about to be blocked, or let go: asked before it is done. */
export const PersonQuestion = Schema.Struct({
  accountId: Schema.String,
  user: Schema.String,
  name: Schema.String,
  action: PersonAction,
})
export type PersonQuestion = typeof PersonQuestion.Type

/**
 * Whether one of a person's buttons asks first: the other side may see it,
 * and letting a friend go is taken back only if they agree.
 */
export const asksFirst = (action: PersonAction): boolean =>
  action === 'remove' || action === 'block'

export const PeopleState = Schema.Struct({
  // What "Search on networks" looked for, and where ('' every account).
  query: Schema.String,
  where: Schema.String,
  found: Schema.Array(Found),
  // Those asking each account, and those it asked.
  asking: Schema.Array(
    Schema.Struct({ accountId: Schema.String, person: Person }),
  ),
  // The accounts whose people asking are asked for, again now and then.
  askingStarted: Schema.Array(Schema.String),
  // A private chat's person, for its profile, by chat id.
  ofChat: Schema.Record(Schema.String, Person),
  // Taps under way: `<account> <user>`.
  busy: Schema.Array(Schema.String),
  // The New chat dialog: what is typed in it.
  newChat: Schema.Option(Schema.String),
  newGroup: Schema.Option(NewGroup),
  question: Schema.Option(PersonQuestion),
  // The message request (its chat) about to be deleted: asked first.
  deletingRequest: Schema.Option(Schema.String),
  // Who is in the group whose profile was opened last.
  members: Schema.Option(Members),
})
export type PeopleState = typeof PeopleState.Type

export const noPeople: PeopleState = {
  query: '',
  where: '',
  found: [],
  asking: [],
  askingStarted: [],
  ofChat: {},
  busy: [],
  newChat: Option.none(),
  newGroup: Option.none(),
  question: Option.none(),
  deletingRequest: Option.none(),
  members: Option.none(),
}

/** The page's messages for people (spread into `Message`). */
export const peopleMessages = {
  // "Search on networks": which account ('' every one), the tap, answers.
  ChangedPeopleWhere: { accountId: Schema.String },
  ClickedSearchNetworks: {},
  FoundPeople: {
    accountId: Schema.String,
    query: Schema.String,
    people: Schema.optional(Schema.Array(Person)),
    error: Schema.optional(Schema.String),
  },
  // A person's Message, and the chat it opens.
  ClickedPersonMessage: { accountId: Schema.String, user: Schema.String },
  OpenedPersonChat: {
    accountId: Schema.String,
    user: Schema.String,
    face: Schema.optional(StoredFace),
    error: Schema.optional(Schema.String),
  },
  // One of a person's buttons, and the person as they are after it.
  ClickedPersonAction: {
    accountId: Schema.String,
    user: Schema.String,
    action: PersonAction,
  },
  // Remove or Block, before it is sure; and its Cancel.
  AskedPersonAction: PersonQuestion.fields,
  ClosedPersonQuestion: {},
  RelatedPerson: {
    accountId: Schema.String,
    user: Schema.String,
    person: Schema.optional(Person),
    error: Schema.optional(Schema.String),
  },
  LoadedPeopleAsking: {
    accountId: Schema.String,
    people: Schema.optional(Schema.Array(Person)),
  },
  LoadedPersonOfChat: { chatId: Schema.String, person: Person },
  // Who is in a group: a page of them, or why not; and the next page.
  LoadedGroupMembers: {
    chatId: Schema.String,
    members: Schema.Array(GroupMember),
    next: Schema.optional(Schema.String),
    more: Schema.Boolean,
  },
  FailedGroupMembers: { chatId: Schema.String, error: Schema.String },
  ClickedMoreMembers: {},
  // A message request's Delete, and how it went.
  // The request's Delete asks first; the dialog's Delete deletes.
  AskedDeleteRequest: { chatId: Schema.String },
  ClosedDeleteRequest: {},
  ClickedDeleteRequest: { chatId: Schema.String },
  DeletedRequest: {
    accountId: Schema.String,
    chatId: Schema.String,
    error: Schema.optional(Schema.String),
  },
  // New chat: the field, and Find.
  ClickedNewChat: {},
  ChangedNewChat: { query: Schema.String },
  SubmittedNewChat: {},
  ClosedNewChat: {},
  // New group.
  ClickedNewGroup: {},
  ChangedNewGroupAccount: { accountId: Schema.String },
  ChangedNewGroupTitle: { title: Schema.String },
  ToggledNewGroupMember: { chatId: Schema.String },
  ClickedCreateGroup: {},
  ClosedNewGroup: {},
  // Those the network says one writes to most, by their private chats.
  LoadedTopPeople: {
    accountId: Schema.String,
    chatIds: Schema.Array(Schema.String),
  },
  CreatedGroup: {
    accountId: Schema.String,
    face: Schema.optional(StoredFace),
    error: Schema.optional(Schema.String),
  },
}

// The client's calls.

const decodePeople = Schema.decodeUnknownOption(Schema.Array(Person))
const decodePerson = Schema.decodeUnknownOption(Person)
const decodeNullablePerson = Schema.decodeUnknownOption(Schema.NullOr(Person))
const decodeChat = Schema.decodeUnknownOption(
  Schema.Struct({
    id: Schema.String,
    title: Schema.String,
    kind: Schema.Literals(['Dialog', 'Group', 'Channel', 'Saved']),
  }),
)

const failed = () =>
  new Error(t('The network gave an answer the page cannot read.'))

const person = (value: unknown): Person =>
  Option.getOrThrowWith(decodePerson(value), failed)

export const findPeople = async (
  id: string,
  query: string,
): Promise<ReadonlyArray<Person>> =>
  Option.getOrThrowWith(
    decodePeople(await accountCall(id, 'find_people', { query })),
    failed,
  )

export const peopleAsking = async (
  id: string,
): Promise<ReadonlyArray<Person>> =>
  Option.getOrThrowWith(
    decodePeople(await accountCall(id, 'people_asking')),
    failed,
  )

export const relate = async (
  id: string,
  user: string,
  action: PersonAction,
): Promise<Person> =>
  person(await accountCall(id, 'relate', { user, action, note: '' }))

export const personOfChat = async (
  id: string,
  chatId: string,
): Promise<Person | null> =>
  Option.getOrThrowWith(
    decodeNullablePerson(await accountCall(id, 'person_of_chat', { chatId })),
    failed,
  )

const decodeMembers = Schema.decodeUnknownOption(
  Schema.Struct({
    members: Schema.Array(GroupMember),
    next: Schema.optional(Schema.String),
  }),
)

export const groupMembers = async (
  id: string,
  chatId: string,
  from: string | undefined,
) =>
  Option.getOrThrowWith(
    decodeMembers(
      await accountCall(id, 'group_members', {
        chatId,
        ...(from === undefined ? {} : { from }),
      }),
    ),
    failed,
  )

export const personChat = async (
  id: string,
  user: string,
): Promise<StoredFace> => {
  return faceOf(await accountCall(id, 'person_chat', { user }))
}

/** The chat's row a call answered with. */
export const faceOf = (answer: unknown): StoredFace => {
  const [face] = decodeFace(answer)
  if (face === undefined) {
    throw failed()
  }
  return face
}

/** Accepts or turns down a message request. */
export const answerRequest = async (
  id: string,
  chatId: string,
  accept: boolean,
): Promise<void> => {
  await accountCall(id, 'answer_request', { chatId, accept })
}

/** Leaves a group (`groupAdmin`). */
export const leaveGroup = async (id: string, chatId: string): Promise<void> => {
  await accountCall(id, 'leave_group', { chatId })
}

/**
 * Makes a group of the account and the people of the picked private
 * chats. Each chat's person is asked for where the network has `people`;
 * elsewhere the chat's own id names its person.
 */
export const createGroup = async (
  id: string,
  title: string,
  chatIds: ReadonlyArray<string>,
  people: boolean,
): Promise<StoredFace> => {
  const members = await Promise.all(
    chatIds.map(async chatId => {
      if (!people) {
        return chatId.slice(chatId.indexOf(':') + 1)
      }
      const found = await personOfChat(id, chatId)
      if (found === null) {
        throw new Error(t('Someone picked is no person to add.'))
      }
      return found.user
    }),
  )
  const chat = Option.getOrThrowWith(
    decodeChat(await accountCall(id, 'create_group', { title, members })),
    failed,
  )
  return {
    id: chat.id,
    title: chat.title,
    kind: chat.kind,
    time: '',
    preview: '',
    unread: 0,
    receipt: 'none',
    lines: [],
  }
}

const reason = (error: { readonly cause?: unknown }) =>
  desktopFailure(error.cause)

// Commands.

export const FindPeople = Command.make(
  'FindPeople',
  { args: { accountId: Schema.String, query: Schema.String } },
  ({ accountId, query }) =>
    Effect.tryPromise(() => findPeople(accountId, query)).pipe(
      Effect.match({
        onSuccess: people => Message.FoundPeople({ accountId, query, people }),
        onFailure: error =>
          Message.FoundPeople({ accountId, query, error: reason(error) }),
      }),
    ),
)

export const OpenPersonChat = Command.make(
  'OpenPersonChat',
  { args: { accountId: Schema.String, user: Schema.String } },
  ({ accountId, user }) =>
    Effect.tryPromise(() => personChat(accountId, user)).pipe(
      Effect.match({
        onSuccess: face => Message.OpenedPersonChat({ accountId, user, face }),
        onFailure: error =>
          Message.OpenedPersonChat({ accountId, user, error: reason(error) }),
      }),
    ),
)

export const Relate = Command.make(
  'Relate',
  {
    args: {
      accountId: Schema.String,
      user: Schema.String,
      action: PersonAction,
    },
  },
  ({ accountId, user, action }) =>
    Effect.tryPromise(() => relate(accountId, user, action)).pipe(
      Effect.match({
        onSuccess: person => Message.RelatedPerson({ accountId, user, person }),
        onFailure: error =>
          Message.RelatedPerson({ accountId, user, error: reason(error) }),
      }),
    ),
)

// How often those asking are asked for again: no client says when.
const ASKING_EVERY = 5_000

export const LoadPeopleAsking = Command.make(
  'LoadPeopleAsking',
  { args: { accountId: Schema.String, wait: Schema.Number } },
  ({ accountId, wait }) =>
    Effect.sleep(wait).pipe(
      Effect.andThen(Effect.tryPromise(() => peopleAsking(accountId))),
      Effect.match({
        onSuccess: people => Message.LoadedPeopleAsking({ accountId, people }),
        onFailure: () => Message.LoadedPeopleAsking({ accountId }),
      }),
    ),
)

export const LoadPersonOfChat = Command.make(
  'LoadPersonOfChat',
  { args: { accountId: Schema.String, chatId: Schema.String } },
  ({ accountId, chatId }) =>
    Effect.tryPromise(() => personOfChat(accountId, chatId)).pipe(
      Effect.match({
        onSuccess: person =>
          person === null
            ? Message.CompletedQuietly()
            : Message.LoadedPersonOfChat({ chatId, person }),
        onFailure: () => Message.CompletedQuietly(),
      }),
    ),
)

/** Those with a chat of their own: the dialog offers no others. */
export const LoadTopPeople = Command.make(
  'LoadTopPeople',
  { args: { accountId: Schema.String } },
  ({ accountId }) =>
    Effect.tryPromise(async () =>
      Option.getOrThrowWith(
        decodePeople(await accountCall(accountId, 'top_people')),
        failed,
      ),
    ).pipe(
      Effect.match({
        onSuccess: people =>
          Message.LoadedTopPeople({
            accountId,
            chatIds: people.flatMap(({ chatId }) =>
              chatId === undefined ? [] : [chatId],
            ),
          }),
        // The list is whole without it.
        onFailure: () => Message.CompletedQuietly(),
      }),
    ),
)

export const LoadGroupMembers = Command.make(
  'LoadGroupMembers',
  {
    args: {
      accountId: Schema.String,
      chatId: Schema.String,
      from: Schema.optional(Schema.String),
    },
  },
  ({ accountId, chatId, from }) =>
    Effect.tryPromise(() => groupMembers(accountId, chatId, from)).pipe(
      Effect.match({
        onSuccess: page =>
          Message.LoadedGroupMembers({
            chatId,
            ...page,
            more: from !== undefined,
          }),
        onFailure: error =>
          Message.FailedGroupMembers({ chatId, error: reason(error) }),
      }),
    ),
)

/**
 * A message request's Accept: `answer_request`, or joining the chat where
 * the network answers requests so (Telegram's, `joinChat`).
 */
export const acceptRequest = async (
  accountId: string,
  chatId: string,
): Promise<void> => {
  try {
    await answerRequest(accountId, chatId, true)
  } catch {
    await joinChat(accountId, chatId)
  }
}

export const DeleteRequest = Command.make(
  'DeleteRequest',
  { args: { accountId: Schema.String, chatId: Schema.String } },
  ({ accountId, chatId }) =>
    Effect.tryPromise(() => answerRequest(accountId, chatId, false)).pipe(
      Effect.match({
        onSuccess: () => Message.DeletedRequest({ accountId, chatId }),
        onFailure: error =>
          Message.DeletedRequest({ accountId, chatId, error: reason(error) }),
      }),
    ),
)

/** Leave group, where the network makes and leaves groups. */
export const LeaveGroup = Command.make(
  'LeaveGroup',
  { args: { accountId: Schema.String, chatId: Schema.String } },
  ({ accountId, chatId }) =>
    Effect.tryPromise(() => leaveGroup(accountId, chatId)).pipe(
      Effect.match({
        onSuccess: () => Message.DeletedChat({ accountId, chatId }),
        onFailure: error =>
          Message.FailedDeleteChat({
            error: t('Could not leave the group: {reason}', {
              reason: reason(error),
            }),
          }),
      }),
    ),
)

export const CreateGroup = Command.make(
  'CreateGroup',
  {
    args: {
      accountId: Schema.String,
      title: Schema.String,
      chatIds: Schema.Array(Schema.String),
      people: Schema.Boolean,
    },
  },
  ({ accountId, title, chatIds, people }) =>
    Effect.tryPromise(() =>
      createGroup(accountId, title, chatIds, people),
    ).pipe(
      Effect.match({
        onSuccess: face => Message.CreatedGroup({ accountId, face }),
        onFailure: error =>
          Message.CreatedGroup({ accountId, error: reason(error) }),
      }),
    ),
)

// What the page shows.

/** The accounts "Search on networks" asks: every one with `people`. */
export const peopleAccounts = (model: Model) => accountsWith(model, 'people')

/** A person's button label, the same on every network. */
export const actionLabel: Readonly<Record<PersonAction, string>> = {
  add: english('Add'),
  cancel: english('Cancel request'),
  accept: english('Accept'),
  decline: english('Decline'),
  remove: english('Remove'),
  follow: english('Follow'),
  unfollow: english('Unfollow'),
  block: english('Block'),
  unblock: english('Unblock'),
}

/** The question before a button that asks first (`asksFirst`). */
export const actionQuestion = (action: PersonAction, name: string): string =>
  action === 'block'
    ? t('Block {name}?', { name })
    : t('Remove {name}?', { name })

/** What the account is to someone, in words; '' for nothing. */
export const relationLabel: Readonly<Record<Relation, string>> = {
  none: '',
  me: english('You'),
  friend: english('Friends'),
  following: english('Following'),
  asked: english('Request sent'),
  asks: english('Asks to be friends'),
  blocked: english('Blocked'),
}

const busyKey = (accountId: string, user: string) => `${accountId} ${user}`

export const isBusy = (model: Model, accountId: string, user: string) =>
  model.people.busy.includes(busyKey(accountId, user))

/** The person as they are now, wherever the page shows them. */
const withPerson = (
  state: PeopleState,
  accountId: string,
  user: string,
  after: Person,
): PeopleState => {
  const same = (known: Person) => known.user === user
  return {
    ...state,
    found: state.found.map(found =>
      found.accountId !== accountId
        ? found
        : {
            ...found,
            people: found.people.map(known => (same(known) ? after : known)),
          },
    ),
    // Gone from those asking once nobody asks any more.
    asking: state.asking.flatMap(entry =>
      entry.accountId !== accountId || !same(entry.person)
        ? [entry]
        : after.relation === 'asks' || after.relation === 'asked'
          ? [{ accountId, person: after }]
          : [],
    ),
    ofChat: Object.fromEntries(
      Object.entries(state.ofChat).map(([chatId, known]) => [
        chatId,
        same(known) && isAccountsChat(chatId, accountId) ? after : known,
      ]),
    ),
  }
}

/** Whether a chat id is one of the account's (`<account>:…`). */
const isAccountsChat = (chatId: string, accountId: string) =>
  chatId.startsWith(`${accountId}:`)

const evolvePeople = (
  step: Step,
  change: (state: PeopleState) => PeopleState,
): Step => step.evolve({ people: change })

const signedIn = (model: Model, accountId: string) =>
  model.accounts.some(account => account.id === accountId)

/**
 * Every account with `people` begins to be asked who asks it; once per
 * account.
 */
export const startAsking = (step: Step): Step => {
  const { model } = step
  const fresh = model.fixturePreview
    ? []
    : peopleAccounts(model)
        .map(account => account.id)
        .filter(id => !model.people.askingStarted.includes(id))
  return fresh.length === 0
    ? step
    : evolvePeople(step, state => ({
        ...state,
        askingStarted: [...state.askingStarted, ...fresh],
      })).run(
        ...fresh.map(accountId =>
          LoadPeopleAsking.make({ accountId, wait: 0 }),
        ),
      )
}

/** A private chat's profile opened: its person is asked for. */
export const loadPersonOfChat = (step: Step, chatId: string): Step => {
  const { model } = step
  const account = accountOfChat(model.accounts, chatId)
  const kind = account?.chats.find(chat => chat.id === chatId)?.kind
  return model.fixturePreview ||
    account === undefined ||
    kind !== 'Dialog' ||
    !can(account.network, 'people', model.reportedFeatures)
    ? step
    : step.run(LoadPersonOfChat.make({ accountId: account.id, chatId }))
}

/** The members the page has of a group, with nothing said of how it went. */
const membersOf = (state: PeopleState, chatId: string) =>
  Option.match(state.members, {
    onNone: () => ({ chatId, list: [] }),
    onSome: known =>
      known.chatId === chatId
        ? {
            chatId,
            list: known.list,
            ...(known.next === undefined ? {} : { next: known.next }),
          }
        : { chatId, list: [] },
  })

/**
 * A group's members, asked for anew each time they are shown: people come
 * and go. Those already here stay in sight meanwhile.
 */
export const loadMembers = (step: Step, chatId: string): Step => {
  const account = accountOfChat(step.model.accounts, chatId)
  return account === undefined || step.model.fixturePreview
    ? step
    : evolvePeople(step, state => ({
        ...state,
        members: Option.some({
          ...membersOf(state, chatId),
          status: 'Loading' as const,
        }),
      })).run(LoadGroupMembers.make({ accountId: account.id, chatId }))
}

/** The accounts New group may make a group on. */
export const groupAccounts = (model: Model) => accountsWith(model, 'groupAdmin')

/** Asks whom the dialog's account writes to most, where that is known. */
const askTop = ($: Step): Step => {
  const accountId = Option.getOrUndefined($.model.people.newGroup)?.accountId
  return accountId === undefined ||
    $.model.fixturePreview ||
    !accountsWith($.model, 'topPeople').some(({ id }) => id === accountId)
    ? $
    : $.run(LoadTopPeople.make({ accountId }))
}

/** Asks the picked accounts' networks who goes by `query`. */
const searchNetworks = ($: Step, query: string): Step => {
  const { model } = $
  const accounts = peopleAccounts(model).filter(
    account => model.people.where === '' || account.id === model.people.where,
  )
  if (query === '' || accounts.length === 0 || model.fixturePreview) {
    return $
  }
  return evolvePeople($, state => ({
    ...state,
    query,
    found: accounts.map(account => ({
      accountId: account.id,
      status: 'Loading' as const,
      people: [],
    })),
  })).run(
    ...accounts.map(account =>
      FindPeople.make({ accountId: account.id, query }),
    ),
  )
}

/** Whether what a search asked for is still being looked for. */
export const isSearching = (state: PeopleState, query: string): boolean =>
  state.query === query &&
  state.found.some(({ status }) => status === 'Loading')

/** What main.ts lends the handlers. */
export type PeopleSteps = {
  readonly openChat: (
    step: Step,
    face: StoredFace,
    messageId: string | undefined,
  ) => Step
  readonly loadFiles: (
    step: Step,
    accountId: string,
    files: ReadonlyArray<
      { readonly fileId: number; readonly mime: string } | undefined
    >,
  ) => Step
}

/** The update's handlers for people, given main.ts's steps. */
export const peopleHandlers = (steps: PeopleSteps) => ({
  ChangedPeopleWhere: (
    $: Step,
    { accountId }: Of<'ChangedPeopleWhere'>,
  ): Step => evolvePeople($, state => ({ ...state, where: accountId })),
  ClickedSearchNetworks: ($: Step): Step =>
    searchNetworks($, $.model.query.trim()),
  ClickedNewChat: ($: Step): Step =>
    peopleAccounts($.model).length === 0
      ? $
      : evolvePeople($, state => ({ ...state, newChat: Option.some('') })),
  ChangedNewChat: ($: Step, { query }: Of<'ChangedNewChat'>): Step =>
    evolvePeople($, state => ({
      ...state,
      newChat: Option.map(state.newChat, () => query),
    })),
  // Enter while the same is looked for already asks nobody twice.
  SubmittedNewChat: ($: Step): Step => {
    const query = Option.getOrElse($.model.people.newChat, () => '').trim()
    return isSearching($.model.people, query) ? $ : searchNetworks($, query)
  },
  ClosedNewChat: ($: Step): Step =>
    evolvePeople($, state => ({ ...state, newChat: Option.none() })),
  FoundPeople: (
    $: Step,
    { accountId, query, people, error }: Of<'FoundPeople'>,
  ): Step =>
    $.model.people.query !== query
      ? $
      : evolvePeople($, state => ({
          ...state,
          found: state.found.map(found =>
            found.accountId !== accountId
              ? found
              : error === undefined
                ? { accountId, status: 'Done' as const, people: people ?? [] }
                : { accountId, status: 'Failed' as const, people: [], error },
          ),
        })),
  ClickedPersonMessage: (
    $: Step,
    { accountId, user }: Of<'ClickedPersonMessage'>,
  ): Step =>
    $.model.fixturePreview || isBusy($.model, accountId, user)
      ? $
      : evolvePeople($, state => ({
          ...state,
          busy: [...state.busy, busyKey(accountId, user)],
        })).run(OpenPersonChat.make({ accountId, user })),
  OpenedPersonChat: (
    $: Step,
    { accountId, user, face, error }: Of<'OpenedPersonChat'>,
  ): Step => {
    const idle = evolvePeople($, state => ({
      ...state,
      busy: state.busy.filter(key => key !== busyKey(accountId, user)),
    }))
    if (!signedIn($.model, accountId)) {
      return idle
    }
    return face === undefined
      ? idle.evolve({ notice: error ?? t('Could not open the chat') })
      : steps.openChat(
          evolvePeople(idle, state => ({
            ...state,
            newChat: Option.none(),
          })).evolve({ query: '', chatKey: Option.none() }),
          face,
          undefined,
        )
  },
  ClickedPersonAction: (
    $: Step,
    { accountId, user, action }: Of<'ClickedPersonAction'>,
  ): Step =>
    $.model.fixturePreview || isBusy($.model, accountId, user)
      ? $
      : evolvePeople($, state => ({
          ...state,
          question: Option.none(),
          busy: [...state.busy, busyKey(accountId, user)],
        })).run(Relate.make({ accountId, user, action })),
  AskedPersonAction: ($: Step, question: Of<'AskedPersonAction'>): Step =>
    evolvePeople($, state => ({
      ...state,
      question: Option.some({
        accountId: question.accountId,
        user: question.user,
        name: question.name,
        action: question.action,
      }),
    })),
  ClosedPersonQuestion: ($: Step): Step =>
    evolvePeople($, state => ({ ...state, question: Option.none() })),
  RelatedPerson: (
    $: Step,
    { accountId, user, person, error }: Of<'RelatedPerson'>,
  ): Step => {
    const idle = evolvePeople($, state => ({
      ...state,
      busy: state.busy.filter(key => key !== busyKey(accountId, user)),
    }))
    return person === undefined
      ? idle.evolve({ notice: error ?? t('The network did not do it') })
      : evolvePeople(idle, state => withPerson(state, accountId, user, person))
  },
  LoadedPeopleAsking: (
    $: Step,
    { accountId, people }: Of<'LoadedPeopleAsking'>,
  ): Step => {
    // Logged out: asking ends.
    if (!signedIn($.model, accountId)) {
      return evolvePeople($, state => ({
        ...state,
        askingStarted: state.askingStarted.filter(id => id !== accountId),
        asking: state.asking.filter(entry => entry.accountId !== accountId),
      }))
    }
    // Asked every few seconds, and nearly always answered the same: then
    // nothing changes, and nothing is drawn again.
    const known =
      people === undefined ||
      Equal.equals(
        people,
        $.model.people.asking.flatMap(entry =>
          entry.accountId === accountId ? [entry.person] : [],
        ),
      )
        ? $
        : evolvePeople($, state => ({
            ...state,
            asking: [
              ...state.asking.filter(entry => entry.accountId !== accountId),
              ...people.map(person => ({ accountId, person })),
            ],
          }))
    return known.run(LoadPeopleAsking.make({ accountId, wait: ASKING_EVERY }))
  },
  LoadedPersonOfChat: (
    $: Step,
    { chatId, person }: Of<'LoadedPersonOfChat'>,
  ): Step =>
    evolvePeople($, state => ({
      ...state,
      ofChat: { ...state.ofChat, [chatId]: person },
    })),
  LoadedGroupMembers: (
    $: Step,
    { chatId, members, next, more }: Of<'LoadedGroupMembers'>,
  ): Step => {
    const { people, accounts } = $.model
    const account = accountOfChat(accounts, chatId)
    const known = Option.getOrUndefined(people.members)
    if (known?.chatId !== chatId || account === undefined) {
      return $
    }
    const before = more ? known.list : []
    const seen = new Set(before.map(member => member.user))
    const added = members.filter(member => !seen.has(member.user))
    return steps.loadFiles(
      evolvePeople($, state => ({
        ...state,
        members: Option.some({
          chatId,
          list: [...before, ...added],
          status: 'Loaded' as const,
          ...(next === undefined ? {} : { next }),
        }),
      })),
      account.id,
      added.map(({ photo }) =>
        photo === undefined ? undefined : { fileId: photo, mime: 'image/jpeg' },
      ),
    )
  },
  FailedGroupMembers: (
    $: Step,
    { chatId, error }: Of<'FailedGroupMembers'>,
  ): Step =>
    Option.exists($.model.people.members, known => known.chatId === chatId)
      ? evolvePeople($, state => ({
          ...state,
          members: Option.some({
            ...membersOf(state, chatId),
            status: 'Failed' as const,
            error,
          }),
        }))
      : $,
  ClickedMoreMembers: ($: Step): Step =>
    Option.match($.model.people.members, {
      onNone: () => $,
      onSome: known => {
        const account = accountOfChat($.model.accounts, known.chatId)
        return known.next === undefined ||
          known.status === 'Loading' ||
          account === undefined
          ? $
          : evolvePeople($, state => ({
              ...state,
              members: Option.some({
                ...membersOf(state, known.chatId),
                status: 'Loading' as const,
              }),
            })).run(
              LoadGroupMembers.make({
                accountId: account.id,
                chatId: known.chatId,
                from: known.next,
              }),
            )
      },
    }),
  AskedDeleteRequest: ($: Step, { chatId }: Of<'AskedDeleteRequest'>): Step =>
    evolvePeople($, state => ({
      ...state,
      deletingRequest: Option.some(chatId),
    })),
  ClosedDeleteRequest: ($: Step): Step =>
    evolvePeople($, state => ({ ...state, deletingRequest: Option.none() })),
  ClickedDeleteRequest: (
    $: Step,
    { chatId }: Of<'ClickedDeleteRequest'>,
  ): Step => {
    const account = accountOfChat($.model.accounts, chatId)
    const closed = evolvePeople($, state => ({
      ...state,
      deletingRequest: Option.none(),
    }))
    return $.model.fixturePreview || account === undefined
      ? closed
      : closed.run(DeleteRequest.make({ accountId: account.id, chatId }))
  },
  DeletedRequest: ($: Step, { chatId, error }: Of<'DeletedRequest'>): Step =>
    error !== undefined
      ? $.evolve({ notice: error })
      : $.evolve({
          requests: requests => {
            const faces = requests.faces.filter(face => face.id !== chatId)
            return {
              ...requests,
              faces,
              open: requests.open && faces.length > 0,
            }
          },
        }),
  ClickedNewGroup: ($: Step): Step => {
    const first = groupAccounts($.model)[0]
    return first === undefined
      ? $
      : askTop(
          evolvePeople($.evolve({ menuOpen: false }), state => ({
            ...state,
            newGroup: Option.some({
              accountId:
                $.model.selectedAccountId !== '' &&
                groupAccounts($.model).some(
                  account => account.id === $.model.selectedAccountId,
                )
                  ? $.model.selectedAccountId
                  : first.id,
              title: '',
              picked: [],
              top: [],
              busy: false,
            }),
          })),
        )
  },
  LoadedTopPeople: (
    $: Step,
    { accountId, chatIds }: Of<'LoadedTopPeople'>,
  ): Step =>
    evolvePeople($, state => ({
      ...state,
      newGroup: Option.map(state.newGroup, group =>
        group.accountId === accountId ? { ...group, top: chatIds } : group,
      ),
    })),
  ChangedNewGroupAccount: (
    $: Step,
    { accountId }: Of<'ChangedNewGroupAccount'>,
  ): Step =>
    askTop(
      evolvePeople($, state => ({
        ...state,
        newGroup: Option.map(state.newGroup, group => ({
          ...group,
          accountId,
          picked: [],
          top: [],
        })),
      })),
    ),
  ChangedNewGroupTitle: (
    $: Step,
    { title }: Of<'ChangedNewGroupTitle'>,
  ): Step =>
    evolvePeople($, state => ({
      ...state,
      newGroup: Option.map(state.newGroup, group => ({ ...group, title })),
    })),
  ToggledNewGroupMember: (
    $: Step,
    { chatId }: Of<'ToggledNewGroupMember'>,
  ): Step =>
    evolvePeople($, state => ({
      ...state,
      newGroup: Option.map(state.newGroup, group => ({
        ...group,
        picked: group.picked.includes(chatId)
          ? group.picked.filter(id => id !== chatId)
          : [...group.picked, chatId],
      })),
    })),
  ClickedCreateGroup: ($: Step): Step =>
    Option.match($.model.people.newGroup, {
      onNone: () => $,
      onSome: group => {
        const account = $.model.accounts.find(
          known => known.id === group.accountId,
        )
        if (
          group.busy ||
          group.title.trim() === '' ||
          group.picked.length === 0 ||
          account === undefined ||
          $.model.fixturePreview
        ) {
          return $
        }
        return evolvePeople($, state => ({
          ...state,
          newGroup: Option.some({ ...group, busy: true }),
        })).run(
          CreateGroup.make({
            accountId: group.accountId,
            title: group.title.trim(),
            chatIds: group.picked,
            people: can(account.network, 'people', $.model.reportedFeatures),
          }),
        )
      },
    }),
  ClosedNewGroup: ($: Step): Step =>
    Option.exists($.model.people.newGroup, group => group.busy)
      ? $
      : evolvePeople($, state => ({ ...state, newGroup: Option.none() })),
  CreatedGroup: ($: Step, { face, error }: Of<'CreatedGroup'>): Step => {
    if (face === undefined) {
      return evolvePeople($, state => ({
        ...state,
        newGroup: Option.map(state.newGroup, group => {
          const { error: _, ...rest } = group
          return {
            ...rest,
            busy: false,
            ...(error === undefined ? {} : { error }),
          }
        }),
      }))
    }
    return steps.openChat(
      evolvePeople($, state => ({ ...state, newGroup: Option.none() })),
      face,
      undefined,
    )
  },
})
