/**
 * The panels opened from a chat, a person or an account, one at a time,
 * for the networks that have them (networks.ts):
 *
 * - what a chat tells of, and a mute that ends (`noticeLevels`, `muteFor`);
 * - the messages that mention the account, and those it kept
 *   (`mentionsInbox`, `keepMessages`);
 * - as what the account is shown, with a few words (`ownStatus`);
 * - the account's own note on a person (`personNotes`);
 * - the account's own name in a group (`ownNames`);
 * - what a group plans (`groupEvents`), and planning something
 *   (`makeEvents`);
 * - the posts of a forum's topic, and starting a thread (`startThreads`).
 *
 * The shapes are in `asideSchema.ts`, the views in `asideView.ts`.
 */
import * as Effect from 'effect/Effect'
import * as Option from 'effect/Option'
import * as Schema from 'effect/Schema'
import { Command, type Component } from 'effect/ui'

import {
  type Aside,
  FoundTab,
  NoticeLevel,
  type PlanFields,
  PlannedEvent,
  StatusKind,
} from './asideSchema'
import type { Model } from './main'
import { Message } from './message'
import { accountIdOf, can, canInChat } from './networks'
import { defaultSchedule, scheduledUnix } from './sendOptions'
import { TdMessage, accountCall, desktopFailure, lineFrom } from './telegram'
import {
  TdTopic,
  baseChatId,
  forumTopics,
  topicFrom,
  topicThreadId,
} from './topics'

type Step = Component.Step<Model, Message, never>
type Of<T extends Message['_tag']> = Extract<Message, { readonly _tag: T }>
type Panel<T extends Aside['_tag']> = Extract<Aside, { readonly _tag: T }>

/** What these updates need of the app; this module does not load main.ts. */
export type Steps = {
  readonly openMessage: ($: Step, chatId: string, messageId?: string) => Step
}

const orFail =
  <A>(schema: Schema.Codec<A, unknown>) =>
  (value: unknown): A =>
    Option.getOrThrowWith(Schema.decodeUnknownOption(schema)(value), () =>
      Error('The network answered something unexpected.'),
    )

const failed = (error: { readonly cause?: unknown }): Message =>
  Message.FailedAside({ error: desktopFailure(error.cause) })

/** A call whose answer is only that it is done. */
const finishing = (call: () => Promise<unknown>, close: boolean) =>
  Effect.tryPromise(call).pipe(
    Effect.match({
      onSuccess: () => Message.FinishedAside({ close }),
      onFailure: failed,
    }),
  )

// Commands

const ofChat = { accountId: Schema.String, chatId: Schema.String }

const noticeLevel = orFail(NoticeLevel)

export const LoadNoticeLevel = Command.make(
  'LoadNoticeLevel',
  { args: ofChat },
  ({ accountId, chatId }) =>
    Effect.tryPromise(async () =>
      noticeLevel(await accountCall(accountId, 'notice_level', { chatId })),
    ).pipe(
      Effect.match({
        onSuccess: level => Message.LoadedNoticeLevel({ chatId, level }),
        onFailure: failed,
      }),
    ),
)

export const SetNoticeLevel = Command.make(
  'SetNoticeLevel',
  { args: { ...ofChat, level: NoticeLevel } },
  ({ accountId, chatId, level }) =>
    finishing(
      () => accountCall(accountId, 'set_notice_level', { chatId, level }),
      false,
    ),
)

export const MuteFor = Command.make(
  'MuteFor',
  { args: { ...ofChat, seconds: Schema.Number } },
  ({ accountId, chatId, seconds }) =>
    finishing(
      () => accountCall(accountId, 'mute_for', { chatId, seconds }),
      true,
    ),
)

const notedPage = orFail(
  Schema.Struct({
    messages: Schema.Array(
      Schema.Struct({
        chatId: Schema.String,
        title: Schema.String,
        message: TdMessage,
      }),
    ),
    next: Schema.optional(Schema.String),
  }),
)

export const LoadFound = Command.make(
  'LoadFound',
  {
    args: {
      accountId: Schema.String,
      tab: FoundTab,
      from: Schema.optional(Schema.String),
    },
  },
  ({ accountId, tab, from }) =>
    Effect.tryPromise(async () =>
      notedPage(
        await accountCall(
          accountId,
          tab === 'Mentions' ? 'mentions_of_me' : 'kept_messages',
          from === undefined ? {} : { from },
        ),
      ),
    ).pipe(
      Effect.match({
        onSuccess: page =>
          Message.LoadedFound({
            accountId,
            tab,
            rows: page.messages.map(({ chatId, title, message }) => ({
              chatId,
              title,
              line: lineFrom(message),
            })),
            ...(page.next === undefined ? {} : { next: page.next }),
            more: from !== undefined,
          }),
        onFailure: failed,
      }),
    ),
)

export const DropMention = Command.make(
  'DropMention',
  { args: { accountId: Schema.String, messageId: Schema.String } },
  ({ accountId, messageId }) =>
    finishing(
      () => accountCall(accountId, 'drop_mention', { messageId }),
      false,
    ),
)

export const KeepMessage = Command.make(
  'KeepMessage',
  { args: { ...ofChat, messageId: Schema.String, keep: Schema.Boolean } },
  ({ accountId, chatId, messageId, keep }) =>
    Effect.tryPromise(() =>
      accountCall(accountId, 'keep_message', { chatId, messageId, keep }),
    ).pipe(
      Effect.match({
        onSuccess: () =>
          keep
            ? Message.KeptMessage()
            : Message.FinishedAside({ close: false }),
        onFailure: error =>
          keep
            ? Message.FailedAction({ error: desktopFailure(error.cause) })
            : failed(error),
      }),
    ),
)

const ownStatus = orFail(
  Schema.Struct({ kind: StatusKind, text: Schema.String }),
)

export const LoadOwnStatus = Command.make(
  'LoadOwnStatus',
  { args: { accountId: Schema.String } },
  ({ accountId }) =>
    Effect.tryPromise(async () =>
      ownStatus(await accountCall(accountId, 'own_status')),
    ).pipe(
      Effect.match({
        onSuccess: status => Message.LoadedOwnStatus({ accountId, ...status }),
        onFailure: failed,
      }),
    ),
)

export const SetOwnStatus = Command.make(
  'SetOwnStatus',
  {
    args: { accountId: Schema.String, kind: StatusKind, text: Schema.String },
  },
  ({ accountId, kind, text }) =>
    finishing(
      () =>
        accountCall(accountId, 'set_own_status', { status: { kind, text } }),
      true,
    ),
)

const words = orFail(Schema.String)

export const LoadNote = Command.make(
  'LoadNote',
  { args: { accountId: Schema.String, user: Schema.String } },
  ({ accountId, user }) =>
    Effect.tryPromise(async () =>
      words(await accountCall(accountId, 'person_note', { user })),
    ).pipe(
      Effect.match({
        onSuccess: text => Message.LoadedNote({ user, text }),
        onFailure: failed,
      }),
    ),
)

export const SetNote = Command.make(
  'SetNote',
  {
    args: {
      accountId: Schema.String,
      user: Schema.String,
      text: Schema.String,
    },
  },
  ({ accountId, user, text }) =>
    finishing(
      () => accountCall(accountId, 'set_person_note', { user, text }),
      true,
    ),
)

export const LoadOwnName = Command.make(
  'LoadOwnName',
  { args: ofChat },
  ({ accountId, chatId }) =>
    Effect.tryPromise(async () =>
      words(await accountCall(accountId, 'own_name_in', { chatId })),
    ).pipe(
      Effect.match({
        onSuccess: text => Message.LoadedOwnName({ chatId, text }),
        onFailure: failed,
      }),
    ),
)

export const SetOwnName = Command.make(
  'SetOwnName',
  { args: { ...ofChat, name: Schema.String } },
  ({ accountId, chatId, name }) =>
    finishing(
      () => accountCall(accountId, 'set_own_name_in', { chatId, name }),
      true,
    ),
)

const plans = orFail(Schema.Array(PlannedEvent))

export const LoadPlans = Command.make(
  'LoadPlans',
  { args: ofChat },
  ({ accountId, chatId }) =>
    Effect.tryPromise(async () =>
      plans(await accountCall(accountId, 'group_events', { chatId })),
    ).pipe(
      Effect.match({
        onSuccess: events => Message.LoadedPlans({ chatId, events }),
        onFailure: failed,
      }),
    ),
)

export const Come = Command.make(
  'Come',
  { args: { ...ofChat, event: Schema.String, come: Schema.Boolean } },
  ({ accountId, chatId, event, come }) =>
    finishing(
      () => accountCall(accountId, 'join_event', { chatId, event, come }),
      false,
    ),
)

export const MakePlan = Command.make(
  'MakePlan',
  {
    args: {
      ...ofChat,
      title: Schema.String,
      description: Schema.String,
      place: Schema.String,
      start: Schema.Number,
      end: Schema.optional(Schema.Number),
    },
  },
  ({ accountId, chatId, ...plan }) =>
    Effect.tryPromise(() =>
      accountCall(accountId, 'make_event', { chatId, plan }),
    ).pipe(
      Effect.match({
        onSuccess: () => Message.MadePlan({ chatId }),
        onFailure: failed,
      }),
    ),
)

export const LoadPosts = Command.make(
  'LoadPosts',
  { args: { ...ofChat, next: Schema.optional(Schema.String) } },
  ({ accountId, chatId, next }) =>
    Effect.tryPromise(() => forumTopics(accountId, chatId, next)).pipe(
      Effect.match({
        onSuccess: page =>
          Message.LoadedForumPosts({
            chatId,
            topics: page.topics,
            ...(page.next === undefined ? {} : { next: page.next }),
            more: next !== undefined,
          }),
        onFailure: failed,
      }),
    ),
)

const startedTopic = orFail(TdTopic)

export const StartThread = Command.make(
  'StartThread',
  {
    args: {
      ...ofChat,
      messageId: Schema.optional(Schema.String),
      name: Schema.String,
      text: Schema.String,
    },
  },
  ({ accountId, chatId, messageId, name, text }) =>
    Effect.tryPromise(async () =>
      topicFrom(
        startedTopic(
          await accountCall(accountId, 'start_thread', {
            chatId,
            thread: {
              name,
              text,
              ...(messageId === undefined ? {} : { message: messageId }),
            },
          }),
        ),
      ),
    ).pipe(
      Effect.match({
        onSuccess: topic =>
          Message.StartedThread({ chatId: baseChatId(chatId), topic }),
        onFailure: failed,
      }),
    ),
)

/** What a person says about now; nothing when the network does not know. */
export const LoadStatusText = Command.make(
  'LoadStatusText',
  { args: ofChat },
  ({ accountId, chatId }) =>
    Effect.tryPromise(async () =>
      words(await accountCall(accountId, 'status_text', { chatId })),
    ).pipe(
      Effect.match({
        onSuccess: text => Message.LoadedStatusText({ chatId, text }),
        onFailure: () => Message.CompletedQuietly(),
      }),
    ),
)

// The panel

const open = ($: Step, aside: Aside): Step =>
  $.evolve({
    aside: Option.some(aside),
    chatMenu: Option.none(),
    headerMenuOpen: false,
    messageMenu: Option.none(),
  })

const isPanel = <T extends Aside['_tag']>(
  panel: Aside | undefined,
  tag: T,
): panel is Panel<T> => panel?._tag === tag

/** Changes the open panel, when it is one of this kind. */
const change = <T extends Aside['_tag']>(
  $: Step,
  tag: T,
  f: (panel: Panel<T>) => Aside,
): Step =>
  $.evolve({
    aside: Option.map((panel: Aside) =>
      isPanel(panel, tag) ? f(panel) : panel,
    ),
  })

const panelOf = <T extends Aside['_tag']>(
  model: Model,
  tag: T,
): Panel<T> | undefined => {
  const panel = Option.getOrUndefined(model.aside)
  return isPanel(panel, tag) ? panel : undefined
}

const fresh = (accountId: string) => ({
  accountId,
  status: 'Loading' as const,
  error: '',
})

const loaded = { status: 'Loaded' as const, error: '' }

/** The lists the network of an account has, in the panel's order. */
export const foundTabs = (
  model: Model,
  accountId: string,
): ReadonlyArray<FoundTab> => {
  const account = model.accounts.find(known => known.id === accountId)
  if (account === undefined) {
    return []
  }
  const has = (feature: 'mentionsInbox' | 'keepMessages') =>
    can(account.network, feature, model.reportedFeatures)
  return [
    ...(has('mentionsInbox') ? (['Mentions'] as const) : []),
    ...(has('keepMessages') ? (['Kept'] as const) : []),
  ]
}

/** When a new event is; undefined while a date or a time is missing. */
const planTimes = (
  fields: PlanFields,
): { readonly start: number; readonly end?: number } | undefined => {
  const start = scheduledUnix(fields.date, fields.time)
  if (start === undefined) {
    return undefined
  }
  if (fields.endDate === '' && fields.endTime === '') {
    return { start }
  }
  // An end with no day of its own is on the first one.
  const end = scheduledUnix(fields.endDate || fields.date, fields.endTime)
  return end === undefined ? undefined : { start, end }
}

/** What may be sent now: nothing twice, and nothing without its name. */
export const canSubmit = (panel: Aside): boolean => {
  if (panel.status !== 'Loaded') {
    return false
  }
  switch (panel._tag) {
    case 'Thread':
      return (
        panel.name.trim() !== '' && (!panel.post || panel.text.trim() !== '')
      )
    case 'NewPlan':
      return (
        panel.fields.name.trim() !== '' && planTimes(panel.fields) !== undefined
      )
    default:
      return true
  }
}

const submit = ($: Step, panel: Aside): Step => {
  switch (panel._tag) {
    case 'Status':
      return $.run(
        SetOwnStatus.make({
          accountId: panel.accountId,
          kind: panel.kind,
          text: panel.text.trim(),
        }),
      )
    case 'Note':
      return $.run(
        SetNote.make({
          accountId: panel.accountId,
          user: panel.user,
          text: panel.text.trim(),
        }),
      )
    case 'OwnName':
      return $.run(
        SetOwnName.make({
          accountId: panel.accountId,
          chatId: panel.chatId,
          name: panel.text.trim(),
        }),
      )
    case 'Thread':
      return $.run(
        StartThread.make({
          accountId: panel.accountId,
          chatId: panel.chatId,
          ...(panel.messageId === undefined
            ? {}
            : { messageId: panel.messageId }),
          name: panel.name.trim(),
          text: panel.text.trim(),
        }),
      )
    case 'NewPlan': {
      const { name, about, place } = panel.fields
      const times = planTimes(panel.fields)
      return times === undefined
        ? $
        : $.run(
            MakePlan.make({
              accountId: panel.accountId,
              chatId: panel.chatId,
              title: name.trim(),
              description: about.trim(),
              place: place.trim(),
              ...times,
            }),
          )
    }
    default:
      return $
  }
}

/** The group's plans, read anew. */
const openPlans = ($: Step, chatId: string): Step => {
  const accountId = accountIdOf($.model, chatId)
  const next = open($, {
    _tag: 'Plans',
    ...fresh(accountId),
    chatId,
    events: [],
  })
  return $.model.fixturePreview
    ? next
    : next.run(LoadPlans.make({ accountId, chatId }))
}

/** A forum's thread, opened under its name. */
const openThread = (
  $: Step,
  { openMessage }: Steps,
  chatId: string,
  topic: { readonly id: number; readonly name: string; readonly color: number },
): Step => {
  const id = topicThreadId(chatId, topic.id)
  return openMessage(
    $.evolve({
      aside: Option.none(),
      threads: threads => ({
        ...threads,
        [id]: { chatId, title: topic.name, color: topic.color },
      }),
    }),
    id,
  )
}

/** A chat's profile opens: what its person says about now. */
export const askStatusText = ($: Step, chatId: string): Step => {
  const { model } = $
  const dialog = model.accounts.some(account =>
    account.chats.some(chat => chat.id === chatId && chat.kind === 'Dialog'),
  )
  return model.fixturePreview ||
    !dialog ||
    !canInChat(model, chatId, 'ownStatus')
    ? $
    : $.run(
        LoadStatusText.make({ accountId: accountIdOf(model, chatId), chatId }),
      )
}

export const asideUpdates = (steps: Steps) => ({
  OpenedNotices: ($: Step, { chatId }: Of<'OpenedNotices'>): Step => {
    const accountId = accountIdOf($.model, chatId)
    const levels = canInChat($.model, chatId, 'noticeLevels')
    const next = open($, {
      _tag: 'Notices',
      ...fresh(accountId),
      ...(levels ? {} : loaded),
      chatId,
      level: 'all',
    })
    return levels && !$.model.fixturePreview
      ? next.run(LoadNoticeLevel.make({ accountId, chatId }))
      : next
  },
  LoadedNoticeLevel: (
    $: Step,
    { chatId, level }: Of<'LoadedNoticeLevel'>,
  ): Step =>
    change($, 'Notices', panel =>
      // One chosen meanwhile stays.
      panel.chatId === chatId && panel.status === 'Loading'
        ? { ...panel, ...loaded, level }
        : panel,
    ),
  ChoseMute: ($: Step, { seconds }: Of<'ChoseMute'>): Step => {
    const panel = panelOf($.model, 'Notices')
    if (panel === undefined) {
      return $
    }
    const { accountId, chatId } = panel
    return change($, 'Notices', open => ({
      ...open,
      status: 'Busy',
      error: '',
    })).run(MuteFor.make({ accountId, chatId, seconds }))
  },
  ChoseNoticeLevel: ($: Step, { level }: Of<'ChoseNoticeLevel'>): Step => {
    const panel = panelOf($.model, 'Notices')
    return panel === undefined
      ? $
      : change($, 'Notices', open => ({
          ...open,
          level,
          status: 'Busy',
          error: '',
        })).run(
          SetNoticeLevel.make({
            accountId: panel.accountId,
            chatId: panel.chatId,
            level,
          }),
        )
  },
  OpenedFound: ($: Step, { accountId, tab }: Of<'OpenedFound'>): Step => {
    const next = open($, {
      _tag: 'Found',
      ...fresh(accountId),
      tab,
      rows: [],
    })
    return $.model.fixturePreview
      ? next
      : next.run(LoadFound.make({ accountId, tab }))
  },
  LoadedFound: (
    $: Step,
    { accountId, tab, rows, next, more }: Of<'LoadedFound'>,
  ): Step =>
    change($, 'Found', panel => {
      if (panel.accountId !== accountId || panel.tab !== tab) {
        return panel
      }
      const { next: _next, ...rest } = panel
      return {
        ...rest,
        ...loaded,
        rows: more ? [...panel.rows, ...rows] : rows,
        ...(next === undefined ? {} : { next }),
      }
    }),
  ClickedMoreFound: ($: Step): Step => {
    const panel = panelOf($.model, 'Found')
    return panel?.next === undefined || panel.status !== 'Loaded'
      ? $
      : change($, 'Found', open => ({ ...open, status: 'Busy' })).run(
          LoadFound.make({
            accountId: panel.accountId,
            tab: panel.tab,
            from: panel.next,
          }),
        )
  },
  ClickedFoundLine: (
    $: Step,
    { chatId, messageId }: Of<'ClickedFoundLine'>,
  ): Step => {
    const panel = panelOf($.model, 'Found')
    const row = panel?.rows.find(
      one => one.chatId === chatId && one.line.id === messageId,
    )
    const forum = baseChatId(chatId)
    return steps.openMessage(
      $.evolve({
        aside: Option.none(),
        threads: threads =>
          chatId === forum || threads[chatId] !== undefined
            ? threads
            : {
                ...threads,
                [chatId]: { chatId: forum, title: row?.title ?? 'Topic' },
              },
      }),
      chatId,
      messageId,
    )
  },
  ClickedDropFound: (
    $: Step,
    { chatId, messageId }: Of<'ClickedDropFound'>,
  ): Step => {
    const panel = panelOf($.model, 'Found')
    if (panel === undefined) {
      return $
    }
    const { accountId, tab } = panel
    const next = change($, 'Found', open => ({
      ...open,
      rows: open.rows.filter(
        row => row.chatId !== chatId || row.line.id !== messageId,
      ),
    }))
    return tab === 'Mentions'
      ? next.run(DropMention.make({ accountId, messageId }))
      : next.run(
          KeepMessage.make({ accountId, chatId, messageId, keep: false }),
        )
  },
  ClickedKeepMessage: (
    $: Step,
    { chatId, messageId }: Of<'ClickedKeepMessage'>,
  ): Step => {
    const next = $.evolve({ messageMenu: Option.none() })
    return $.model.fixturePreview
      ? next
      : next.run(
          KeepMessage.make({
            accountId: accountIdOf($.model, chatId),
            chatId,
            messageId,
            keep: true,
          }),
        )
  },
  KeptMessage: ($: Step): Step =>
    $.evolve({ notice: 'Kept. It is in Mentions and kept messages.' }),
  OpenedOwnStatus: ($: Step, { accountId }: Of<'OpenedOwnStatus'>): Step => {
    const account = $.model.accounts.find(known => known.id === accountId)
    if (account === undefined) {
      return $
    }
    const next = open($, {
      _tag: 'Status',
      ...fresh(accountId),
      title: account.title,
      kind: 'online',
      text: '',
    })
    return $.model.fixturePreview
      ? next
      : next.run(LoadOwnStatus.make({ accountId }))
  },
  LoadedOwnStatus: (
    $: Step,
    { accountId, kind, text }: Of<'LoadedOwnStatus'>,
  ): Step =>
    change($, 'Status', panel =>
      panel.accountId === accountId && panel.status === 'Loading'
        ? { ...panel, ...loaded, kind, text }
        : panel,
    ),
  ChoseStatusKind: ($: Step, { kind }: Of<'ChoseStatusKind'>): Step =>
    change($, 'Status', panel => ({ ...panel, kind })),
  OpenedNote: ($: Step, { chatId }: Of<'OpenedNote'>): Step => {
    const person = $.model.people.ofChat[chatId]
    if (person === undefined) {
      return $
    }
    const accountId = accountIdOf($.model, chatId)
    const { user, name } = person
    const next = open($, {
      _tag: 'Note',
      ...fresh(accountId),
      user,
      title: name,
      text: '',
    })
    return $.model.fixturePreview
      ? next
      : next.run(LoadNote.make({ accountId, user }))
  },
  LoadedNote: ($: Step, { user, text }: Of<'LoadedNote'>): Step =>
    change($, 'Note', panel =>
      panel.user === user && panel.status === 'Loading'
        ? { ...panel, ...loaded, text }
        : panel,
    ),
  OpenedOwnName: ($: Step, { chatId, title }: Of<'OpenedOwnName'>): Step => {
    const accountId = accountIdOf($.model, chatId)
    const next = open($, {
      _tag: 'OwnName',
      ...fresh(accountId),
      chatId,
      title,
      text: '',
    })
    return $.model.fixturePreview
      ? next
      : next.run(LoadOwnName.make({ accountId, chatId }))
  },
  LoadedOwnName: ($: Step, { chatId, text }: Of<'LoadedOwnName'>): Step =>
    change($, 'OwnName', panel =>
      panel.chatId === chatId && panel.status === 'Loading'
        ? { ...panel, ...loaded, text }
        : panel,
    ),
  OpenedPlans: ($: Step, { chatId }: Of<'OpenedPlans'>): Step =>
    openPlans($, chatId),
  OpenedNewPlan: ($: Step, { chatId }: Of<'OpenedNewPlan'>): Step =>
    open($, {
      _tag: 'NewPlan',
      ...fresh(accountIdOf($.model, chatId)),
      ...loaded,
      chatId,
      fields: {
        name: '',
        place: '',
        about: '',
        ...defaultSchedule(new Date()),
        endDate: '',
        endTime: '',
      },
    }),
  UpdatedPlanField: (
    $: Step,
    { field, value }: Of<'UpdatedPlanField'>,
  ): Step =>
    change($, 'NewPlan', panel => ({
      ...panel,
      fields: { ...panel.fields, [field]: value },
      error: '',
    })),
  MadePlan: ($: Step, { chatId }: Of<'MadePlan'>): Step =>
    // Closed meanwhile, the page stays where it is.
    panelOf($.model, 'NewPlan') === undefined ? $ : openPlans($, chatId),
  LoadedPlans: ($: Step, { chatId, events }: Of<'LoadedPlans'>): Step =>
    change($, 'Plans', panel =>
      panel.chatId === chatId ? { ...panel, ...loaded, events } : panel,
    ),
  ClickedCome: ($: Step, { event, come }: Of<'ClickedCome'>): Step => {
    const panel = panelOf($.model, 'Plans')
    if (panel === undefined || panel.status !== 'Loaded') {
      return $
    }
    const { accountId, chatId } = panel
    return change($, 'Plans', open => ({
      ...open,
      status: 'Busy',
      error: '',
      events: open.events.map(one =>
        one.id === event && one.mine !== come
          ? { ...one, mine: come, coming: one.coming + (come ? 1 : -1) }
          : one,
      ),
    })).run(Come.make({ accountId, chatId, event, come }))
  },
  OpenedPosts: ($: Step, { chatId, title }: Of<'OpenedPosts'>): Step => {
    const accountId = accountIdOf($.model, chatId)
    const next = open($, {
      _tag: 'Posts',
      ...fresh(accountId),
      chatId,
      title,
      topics: [],
    })
    return $.model.fixturePreview
      ? next
      : next.run(LoadPosts.make({ accountId, chatId }))
  },
  LoadedForumPosts: (
    $: Step,
    { chatId, topics, next, more }: Of<'LoadedForumPosts'>,
  ): Step =>
    change($, 'Posts', panel => {
      if (panel.chatId !== chatId) {
        return panel
      }
      const { next: _next, ...rest } = panel
      const known = more ? panel.topics : []
      return {
        ...rest,
        ...loaded,
        topics: [
          ...known,
          ...topics.filter(topic => !known.some(one => one.id === topic.id)),
        ],
        ...(next === undefined ? {} : { next }),
      }
    }),
  ClickedMorePosts: ($: Step): Step => {
    const panel = panelOf($.model, 'Posts')
    return panel?.next === undefined || panel.status !== 'Loaded'
      ? $
      : change($, 'Posts', open => ({ ...open, status: 'Busy' })).run(
          LoadPosts.make({
            accountId: panel.accountId,
            chatId: panel.chatId,
            next: panel.next,
          }),
        )
  },
  ClickedForumPost: ($: Step, { topicId }: Of<'ClickedForumPost'>): Step => {
    const panel = panelOf($.model, 'Posts')
    const topic = panel?.topics.find(one => one.id === topicId)
    return panel === undefined || topic === undefined
      ? $
      : openThread($, steps, baseChatId(panel.chatId), topic)
  },
  OpenedNewThread: (
    $: Step,
    { chatId, messageId, post }: Of<'OpenedNewThread'>,
  ): Step =>
    open($, {
      _tag: 'Thread',
      ...fresh(accountIdOf($.model, chatId)),
      ...loaded,
      chatId,
      ...(messageId === undefined ? {} : { messageId }),
      post,
      name: '',
      text: '',
    }),
  StartedThread: ($: Step, { chatId, topic }: Of<'StartedThread'>): Step =>
    // Closed meanwhile, the page stays where it is.
    panelOf($.model, 'Thread') === undefined
      ? $
      : openThread($, steps, chatId, topic),
  UpdatedAsideName: ($: Step, { value }: Of<'UpdatedAsideName'>): Step =>
    change($, 'Thread', panel => ({ ...panel, name: value, error: '' })),
  UpdatedAsideText: ($: Step, { value }: Of<'UpdatedAsideText'>): Step =>
    $.evolve({
      aside: Option.map((panel: Aside) =>
        panel._tag === 'Status' ||
        panel._tag === 'Note' ||
        panel._tag === 'OwnName' ||
        panel._tag === 'Thread'
          ? { ...panel, text: value, error: '' }
          : panel,
      ),
    }),
  SubmittedAside: ($: Step): Step => {
    const panel = Option.getOrUndefined($.model.aside)
    return panel === undefined || !canSubmit(panel)
      ? $
      : submit(
          $.evolve({
            aside: Option.some({
              ...panel,
              status: 'Busy' as const,
              error: '',
            }),
          }),
          panel,
        )
  },
  FinishedAside: ($: Step, { close }: Of<'FinishedAside'>): Step =>
    $.evolve({
      aside: Option.flatMap((panel: Aside) =>
        panel.status !== 'Busy'
          ? Option.some(panel)
          : close
            ? Option.none()
            : Option.some({ ...panel, ...loaded }),
      ),
    }),
  FailedAside: ($: Step, { error }: Of<'FailedAside'>): Step =>
    $.evolve({
      aside: Option.map((panel: Aside) => ({
        ...panel,
        status:
          panel.status === 'Loading'
            ? ('Failed' as const)
            : ('Loaded' as const),
        error,
      })),
    }),
  ClosedAside: ($: Step): Step => $.evolve({ aside: Option.none() }),
  LoadedStatusText: ($: Step, { chatId, text }: Of<'LoadedStatusText'>): Step =>
    $.evolve({ statusTexts: known => ({ ...known, [chatId]: text }) }),
})

/** Back closes the panel. */
export const asideBack = (model: Model): Option.Option<Message> =>
  Option.map(model.aside, () => Message.ClosedAside())

/** Whether an account's own status can be chosen here. */
export const ownStatusOn = (
  model: Model,
  account: { readonly network: Model['accounts'][number]['network'] },
): boolean => can(account.network, 'ownStatus', model.reportedFeatures)

/** Where the main menu's "Mentions and kept messages" goes, if anywhere. */
export const foundFrom = (
  model: Model,
): { readonly accountId: string; readonly tab: FoundTab } | undefined => {
  const ids = [
    model.selectedAccountId,
    ...model.accounts.map(account => account.id),
  ]
  for (const accountId of ids) {
    const tab = foundTabs(model, accountId)[0]
    if (tab !== undefined) {
      return { accountId, tab }
    }
  }
  return undefined
}
