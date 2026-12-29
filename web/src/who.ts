/**
 * The profile of whoever a name or a picture is of (docs/plans/usability.md):
 * every place that shows one opens it through `OpenedWho`, whatever the
 * network. Who has a chat here opens as that chat's profile; anybody else
 * has a page of their own, asked of the network by the id the place had
 * (`person_named`). Back returns to where the name was: another profile, or
 * the dialog, as it was left (`LeftPlace`).
 */
import * as Effect from 'effect/Effect'
import * as Option from 'effect/Option'
import * as Schema from 'effect/Schema'
import * as Struct from 'effect/Struct'
import { Command, type Component } from 'effect/ui'

import { accountsWith } from './accountManager'
import type { ProfileState } from './chatFace'
import type { Model } from './main'
import { Message } from './message'
import { accountOfChat, can } from './networks'
import { Person } from './peopleSchema'
import { accountCall, desktopFailure } from './telegram'
import { LeavePlace, ReturnToPlace } from './whoPlace'
import { type LeftPlace, type PersonPage, type Who, noWho } from './whoSchema'
import { t } from './words'

type Step = Component.Step<Model, Message, never>
type Of<T extends Message['_tag']> = Extract<Message, { readonly _tag: T }>

/**
 * What stands for the chat of someone who has none, for what is loaded and
 * kept by chat: their posts and photos (stories.ts).
 */
const PAGE_OF = ':person/'

export const pageKey = (accountId: string, user: string): string =>
  `${accountId}${PAGE_OF}${user}`

/** Whether a chat id is no chat's, but such a page's. */
export const isPageKey = (chatId: string): boolean => chatId.includes(PAGE_OF)

export const LoadWho = Command.make(
  'LoadWho',
  {
    args: {
      accountId: Schema.String,
      id: Schema.String,
      // The id is a chat's: whoever it is with.
      ofChat: Schema.Boolean,
    },
  },
  ({ accountId, id, ofChat }) =>
    Effect.tryPromise(async () => {
      const answer = ofChat
        ? await accountCall(accountId, 'person_of_chat', { chatId: id })
        : await accountCall(accountId, 'person_named', { user: id })
      if (answer === null || answer === undefined) {
        throw new Error(t('The network does not say who this chat is with.'))
      }
      return answer
    }).pipe(
      Effect.flatMap(Schema.decodeUnknownEffect(Person)),
      Effect.match({
        onSuccess: person => Message.LoadedWho({ accountId, id, person }),
        onFailure: error =>
          Message.FailedWho({
            accountId,
            id,
            error: desktopFailure('cause' in error ? error.cause : error),
          }),
      }),
    ),
)

/** An id without what it is of: `user:42` and `42` are the same person. */
const bare = (id: string): string => id.replace(/^(?:user|chat):/, '')

/** The chat here with whoever a name is of, if there is one. */
export const chatOfWho = (
  model: Pick<Model, 'accounts' | 'people'>,
  accountId: string,
  who: Pick<Who, 'id' | 'chatId'>,
) => {
  const chats = model.accounts.find(({ id }) => id === accountId)?.chats ?? []
  const named = chats.find(chat => chat.id === who.chatId)
  if (named !== undefined || who.id === '') {
    return named
  }
  const id = bare(who.id)
  const ofPeople = !who.id.startsWith('chat:')
  return chats.find(
    chat =>
      (ofPeople
        ? chat.kind === 'Dialog'
        : chat.kind === 'Group' || chat.kind === 'Channel') &&
      (chat.id === `${accountId}:${id}` ||
        (ofPeople && model.people.ofChat[chat.id]?.user === id)),
  )
}

/** Whether Back leads to something: a profile or a dialog the name was in. */
export const leadsBack = (model: Model): boolean => {
  const place = model.who.left.at(-1)
  return (
    place !== undefined &&
    (place.settingsOpen ||
      place.contactsOpen ||
      [
        place.profile,
        place.page,
        place.viewer,
        place.roster,
        place.reactors,
        place.details,
        place.aside,
        place.room,
        place.accountPanel,
      ].some(open => Option.isSome<unknown>(open)))
  )
}

/** Puts away what is open, for Back, and leaves the screen to a profile. */
export const leave = ($: Step): Step => {
  const { model } = $
  // With no profile open this begins anew.
  const before =
    Option.isSome(model.profile) || Option.isSome(model.who.page)
      ? model.who.left
      : []
  const id = model.who.count + 1
  const left: LeftPlace = {
    id,
    profile: model.profile,
    page: model.who.page,
    members: model.people.members,
    posts: model.stories.posts,
    shown: model.stories.shown,
    viewer: model.stories.viewer,
    roster: model.roster,
    reactors: model.reactors,
    details: model.details,
    aside: model.aside,
    room: model.rooms.panel,
    accountPanel: model.accountPanel,
    settingsOpen: model.settingsOpen,
    contactsOpen: model.addressBook.open,
  }
  return $.evolve({
    menuOpen: false,
    headerMenuOpen: false,
    messageMenu: Option.none(),
    chatMenu: Option.none(),
    profile: Option.none(),
    roster: Option.none(),
    reactors: Option.none(),
    details: Option.none(),
    aside: Option.none(),
    accountPanel: Option.none(),
    settingsOpen: false,
    stories: stories => ({
      ...stories,
      viewer: Option.none(),
      shown: Option.none(),
    }),
    rooms: rooms => ({ ...rooms, panel: Option.none() }),
    addressBook: book => ({ ...book, open: false }),
    who: () => ({
      page: Option.none(),
      left: [...before, left],
      count: id,
    }),
  }).run(LeavePlace.make({ id }))
}

/** Whether the account's network shows people's posts. */
export const hasPosts = (model: Model, accountId: string): boolean =>
  accountsWith(model, 'posts').some(({ id }) => id === accountId)

/** What main.ts lends the handlers. */
export type WhoSteps = {
  readonly openChatProfile: ($: Step, chatId: string) => Step
  readonly loadTab: ($: Step, profile: ProfileState) => Step
  readonly loadPosts: ($: Step, key: string, user: string) => Step
  readonly askStories: ($: Step, accountId: string, person: Person) => Step
  readonly loadFiles: (
    $: Step,
    accountId: string,
    files: ReadonlyArray<{ readonly fileId: number; readonly mime: string }>,
  ) => Step
}

/** What the network is asked about someone by. */
const askedBy = (who: Who): string =>
  who.id === '' ? (who.chatId ?? '') : who.id

const load = ($: Step, accountId: string, who: Who): Step =>
  $.model.fixturePreview
    ? $
    : $.run(
        LoadWho.make({ accountId, id: askedBy(who), ofChat: who.id === '' }),
      )

/** A list whose next page was on its way when it was put away. */
const settled = <A extends { readonly status: string }>(
  list: Option.Option<A>,
): Option.Option<A> =>
  Option.map(list, open =>
    open.status === 'Loading' ? { ...open, status: 'Loaded' as const } : open,
  )

const isOf = (page: PersonPage, accountId: string, id: string): boolean =>
  page.accountId === accountId && askedBy(page.who) === id

/** Closes the profile, or goes back to the place its name was in. */
export const closeProfile = ($: Step, steps: WhoSteps): Step => {
  const { who, stories } = $.model
  const place = who.left.at(-1)
  if (place === undefined) {
    return $.evolve({ profile: Option.none(), who: noWho })
  }
  const back = $.evolve({
    profile: place.profile,
    roster: settled(place.roster),
    reactors: settled(place.reactors),
    details: place.details,
    aside: place.aside,
    accountPanel: place.accountPanel,
    settingsOpen: place.settingsOpen,
    people: people => ({ ...people, members: settled(place.members) }),
    stories: {
      ...stories,
      posts: place.posts,
      shown: place.shown,
      // It waits: what was read meanwhile is no reason to go on.
      viewer: Option.map(place.viewer, viewer => ({ ...viewer, paused: true })),
    },
    rooms: rooms => ({ ...rooms, panel: place.room }),
    addressBook: book => ({ ...book, open: place.contactsOpen }),
    who: { ...who, page: place.page, left: who.left.slice(0, -1) },
  }).run(ReturnToPlace.make({ id: place.id }))
  // What was still loading of a profile, loads again.
  const page = Option.getOrUndefined(place.page)
  if (page?.status === 'Loading') {
    return load(back, page.accountId, page.who)
  }
  const profile = Option.getOrUndefined(place.profile)
  if (profile === undefined) {
    return back
  }
  const known = $.model.chatInfos[profile.chatId]
  const filled =
    profile.info === undefined && known !== undefined
      ? { ...profile, info: known }
      : profile
  return filled.status === 'Loading'
    ? steps.loadTab(back, filled)
    : back.evolve({ profile: Option.some(filled) })
}

/** Opens whoever a name is of. */
export const openWho =
  (steps: WhoSteps, clear: ($: Step) => Step = leave) =>
  ($: Step, who: Who): Step => {
    const { model } = $
    const accountId =
      who.accountId ??
      (who.chatId === undefined
        ? model.selectedAccountId
        : (accountOfChat(model.accounts, who.chatId)?.id ??
          model.selectedAccountId))
    const account = model.accounts.find(({ id }) => id === accountId)
    if (account === undefined) {
      return $
    }
    const chat =
      who.oneself === true ? undefined : chatOfWho(model, accountId, who)
    if (chat === undefined && askedBy(who) === '') {
      return $.evolve({
        notice:
          who.name === ''
            ? t('The network does not say who this is.')
            : t(
                'The network does not say who {name} is, so there is no profile.',
                {
                  name: who.name,
                },
              ),
      })
    }
    const left = clear($)
    if (chat !== undefined) {
      return steps.openChatProfile(left, chat.id)
    }
    const knows = can(account.network, 'people', model.reportedFeatures)
    const shown = left.evolve({
      who: state => ({
        ...state,
        page: Option.some({
          accountId,
          who,
          status: knows ? ('Loading' as const) : ('Failed' as const),
          error: knows ? '' : t('The network tells no more about them.'),
          wholeBio: false,
        }),
      }),
    })
    return knows ? load(shown, accountId, who) : shown
  }

export const whoUpdates = (steps: WhoSteps) => {
  const open = openWho(steps)
  return {
    OpenedWho: ($: Step, { who }: Of<'OpenedWho'>): Step => open($, who),
    ClickedNamed: ($: Step, { user, name }: Of<'ClickedNamed'>): Step =>
      open($, { id: user === '' ? '' : `user:${user}`, name }),
    LoadedWho: ($: Step, { accountId, id, person }: Of<'LoadedWho'>): Step => {
      const page = Option.getOrUndefined($.model.who.page)
      if (page === undefined || !isOf(page, accountId, id)) {
        return $
      }
      const chat =
        person.relation === 'me'
          ? undefined
          : chatOfWho($.model, accountId, {
              id: person.user,
              ...(person.chatId === undefined ? {} : { chatId: person.chatId }),
            })
      // Their chat is here after all: its profile has their media too.
      if (chat !== undefined && chat.kind !== 'Saved') {
        return steps.openChatProfile(
          $.evolve({ who: who => ({ ...who, page: Option.none() }) }),
          chat.id,
        )
      }
      const shown = $.evolve({
        who: who => ({
          ...who,
          page: Option.some({
            ...page,
            status: 'Loaded' as const,
            error: '',
            person,
          }),
        }),
      })
      return steps.loadFiles(
        steps.askStories(
          hasPosts($.model, accountId)
            ? steps.loadPosts(
                shown,
                pageKey(accountId, person.user),
                person.user,
              )
            : shown,
          accountId,
          person,
        ),
        accountId,
        person.photo === undefined
          ? []
          : [{ fileId: person.photo, mime: 'image/jpeg' }],
      )
    },
    FailedWho: ($: Step, { accountId, id, error }: Of<'FailedWho'>): Step =>
      $.evolve({
        who: who => ({
          ...who,
          page: Option.map(who.page, page =>
            isOf(page, accountId, id)
              ? { ...page, status: 'Failed' as const, error }
              : page,
          ),
        }),
      }),
    ClickedWhoAgain: ($: Step): Step => {
      const page = Option.getOrUndefined($.model.who.page)
      return page === undefined || page.status === 'Loading'
        ? $
        : load(
            $.evolve({
              who: who => ({
                ...who,
                page: Option.some({
                  ...Struct.omit(page, ['person']),
                  status: 'Loading' as const,
                  error: '',
                }),
              }),
            }),
            page.accountId,
            page.who,
          )
    },
    // The open chat's own, from its header.
    ClickedChatInfo: ($: Step, { chatId }: Of<'ClickedChatInfo'>): Step =>
      steps.openChatProfile(leave($), chatId),
    // Another account of theirs, in this one's place: Back leads to where
    // the first was opened.
    SwitchedProfile: ($: Step, { member }: Of<'SwitchedProfile'>): Step =>
      openWho(steps, step =>
        step.evolve({
          profile: Option.none(),
          stories: stories => ({ ...stories, shown: Option.none() }),
          who: who => ({ ...who, page: Option.none() }),
        }),
      )($, {
        accountId: member.account,
        id: member.user ?? '',
        name: member.name,
        ...(member.chat === undefined ? {} : { chatId: member.chat }),
      }),
    ClosedProfile: ($: Step): Step => closeProfile($, steps),
    ClosedProfiles: ($: Step): Step =>
      $.evolve({ profile: Option.none(), who: noWho }),
  }
}
