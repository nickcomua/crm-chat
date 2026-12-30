/**
 * Whether a chat is in the chat list, counts in the unread numbers and may
 * notify. The rule is `crates/core/src/shown.rs`'s, which the pushes go by
 * with the app closed (`crates/share/src/shown.rs`); both are tested on
 * `shownCases.json`. In short:
 *
 * - a private chat with nothing but the network's own line ("You are now
 *   friends") is in no list until somebody writes; a search and Contacts
 *   find it;
 * - one with somebody never answered waits on the network's "Not answered
 *   yet", where that is on;
 * - a shared post without a word is no news, where the person chose so.
 *
 * What was said in a chat only its history tells. The shell reads it, one
 * chat at a time and marking nothing read (`shown_talk`); until it is known
 * the chat is shown like any other.
 */
import * as Effect from 'effect/Effect'
import * as Option from 'effect/Option'
import * as Schema from 'effect/Schema'
import * as Stream from 'effect/Stream'
import { type Component, Subscription } from 'effect/ui'

import type { AddressBookState, Book } from './addressBookState'
import {
  type ChatFace,
  type ChatLine,
  type StoredFace,
  facesById,
} from './chatFace'
import { kept } from './contactBook'
import { shownAccounts } from './duplicates'
import type { Chat, Network } from './generated/core'
import { type Model, storeSettings } from './main'
import { Message } from './message'
import { NETWORKS, accountOfChat, can } from './networks'
import { ownChats } from './oneIndex'
import { faceHere, shownFace } from './readHere'
import { remembered } from './remembered'
import {
  Found,
  type Kept,
  ShownMessage,
  type Talk,
  Talks,
  keepShownChats,
} from './shownChatState'
import { invoke } from './telegram'

type Step = Component.Step<Model, Message, never>
type Of<T extends ShownMessage['_tag']> = Extract<
  ShownMessage,
  { readonly _tag: T }
>

/** The app's message with one of this feature's. */
export const shownMessage = (message: ShownMessage): Message =>
  Message.GotShownMessage({ message })

/** Where a chat goes, as `Place` in the core. */
export type Place = 'shown' | 'hidden' | 'aside'

/** What the person chose, as `ShownRules` in the core. */
export type Rules = {
  readonly hideService: boolean
  readonly aside: Readonly<Record<string, boolean>>
  readonly shown: ReadonlyArray<string>
  readonly quietShares: boolean
}

type Row = Pick<
  StoredFace,
  | 'id'
  | 'archived'
  | 'date'
  | 'draft'
  | 'markedUnread'
  | 'pinned'
  | 'receipt'
  | 'serviceLine'
  | 'shared'
  | 'unread'
>

/** By default where anybody can write to anybody, and does. */
export const setsAside = (
  rules: Pick<Rules, 'aside'>,
  network: Network,
): boolean =>
  rules.aside[network] ?? (network === 'messenger' || network === 'instagram')

const keptByHand = (row: Row): boolean =>
  row.pinned === true ||
  row.archived === true ||
  row.markedUnread === true ||
  (row.draft ?? '') !== ''

/** The newest message is this account's own; the network's line may count
 *  as written by it. */
const answeredLast = (row: Row): boolean =>
  row.receipt !== 'none' && row.serviceLine !== true

/** Whether anything said about the chat could change where it goes. */
export const asks = (
  rules: Rules,
  network: Network,
  kind: Chat['kind'],
  row: Row,
): boolean =>
  kind === 'Dialog' &&
  !keptByHand(row) &&
  !answeredLast(row) &&
  ((rules.hideService && row.serviceLine === true) ||
    (setsAside(rules, network) && !rules.shown.includes(row.id)))

export const placeOf = (
  rules: Rules,
  network: Network,
  kind: Chat['kind'],
  row: Row,
  talk: Talk,
): Place => {
  if (kind !== 'Dialog' || keptByHand(row) || answeredLast(row)) {
    return 'shown'
  }
  const aside = setsAside(rules, network) && !rules.shown.includes(row.id)
  return talk === 'service' && row.serviceLine === true
    ? rules.hideService
      ? 'hidden'
      : 'shown'
    : aside && (talk === 'service' || talk === 'unanswered')
      ? 'aside'
      : 'shown'
}

const wordlessLast = (rules: Rules, kind: Chat['kind'], row: Row): boolean =>
  kind === 'Dialog' &&
  ((rules.hideService && row.serviceLine === true) ||
    (rules.quietShares && row.shared === true))

/** Whether how many unread messages are without a word has to be found out. */
const counts = (rules: Rules, kind: Chat['kind'], row: Row): boolean =>
  rules.quietShares && row.unread > 1 && wordlessLast(rules, kind, row)

/** The unread messages that count, in every number and for a notification. */
export const unreadOf = (
  rules: Rules,
  network: Network,
  kind: Chat['kind'],
  row: Row,
  talk: Talk,
  wordless: number,
): number =>
  placeOf(rules, network, kind, row, talk) !== 'shown'
    ? 0
    : wordlessLast(rules, kind, row)
      ? Math.max(
          0,
          row.unread - (rules.quietShares ? Math.max(1, wordless) : 1),
        )
      : row.unread

const LINKS = /^\s*https?:\/\/\S*(?:\s+https?:\/\/\S*)*\s*$/u

/** Whether nobody's own word is in a message, as `Message::is_shared`. */
export const isShared = (
  line: Pick<
    ChatLine,
    | 'deleted'
    | 'forward'
    | 'label'
    | 'linkMedia'
    | 'linkPreview'
    | 'service'
    | 'shared'
    | 'text'
  >,
): boolean =>
  line.service === undefined &&
  line.deleted !== true &&
  (line.shared === true ||
    line.forward !== undefined ||
    ((line.linkPreview !== undefined || line.linkMedia !== undefined) &&
      (line.label === true || line.text.trim() === '')) ||
    LINKS.test(line.text))

// The page's own part: the rules as they are chosen, and what is known.

/** The private chats with somebody in the contacts of the phone or the
 *  app's own. A friend on the network alone is not one. */
const contactChats = kept((book: Book): ReadonlyArray<string> => [
  ...new Set([
    ...book.people.flatMap(person =>
      person.members.flatMap(({ chat = '' }) => (chat === '' ? [] : [chat])),
    ),
    ...book.matches.flatMap(({ account, found }) =>
      found.map(({ person }) => `${account}:${person.user}`),
    ),
  ]),
])

type Chosen = {
  readonly settings: Model['settings']
  readonly addressBook: Pick<AddressBookState, 'book' | 'loaded'>
  readonly shownChats: Pick<Model['shownChats'], 'contacts'>
}

/** Until the contacts are read, those of the last visit. */
const contactsOf = ({ addressBook, shownChats }: Omit<Chosen, 'settings'>) =>
  addressBook.loaded ? contactChats(addressBook.book) : shownChats.contacts

const rulesFrom = kept(
  (settings: Model['settings'], contacts: ReadonlyArray<string>): Rules => ({
    hideService: settings.hideServiceChats !== false,
    aside: settings.strangersApart ?? {},
    shown: [...(settings.shownStrangers ?? []), ...contacts],
    quietShares: settings.quietShares === true,
  }),
)

export const rulesOf = (model: Chosen): Rules =>
  rulesFrom(model.settings, contactsOf(model))

type Known = Pick<
  Model,
  | 'accounts'
  | 'addressBook'
  | 'connection'
  | 'faces'
  | 'settings'
  | 'shownChats'
>

type Seen = {
  readonly places: ReadonlyMap<string, Place>
  readonly unread: ReadonlyMap<string, number>
}

/** Of a chat as it is now: an answer holds, how many are without a word
 *  only until the next message. */
const wordlessNow = (found: Found | undefined, row: Row): number =>
  found !== undefined && found.date >= (row.date ?? 0)
    ? (found.wordless ?? 0)
    : 0

/** Only the chats that are not simply shown, with all their messages. */
const seen = remembered(
  ['accounts', 'addressBook', 'connection', 'faces', 'settings', 'shownChats'],
  (model): Seen => {
    const own = ownChats(model)
    const rules = rulesOf(model)
    const faces = facesById(model.faces)
    const places = new Map<string, Place>()
    const unread = new Map<string, number>()
    for (const { network, chats } of model.accounts) {
      for (const { id, kind } of chats) {
        const row = faces.get(id)
        // One's own accounts writing to each other are no strangers.
        if (kind !== 'Dialog' || row === undefined || own.has(id)) {
          continue
        }
        const found = model.shownChats.talks[id]
        const talk = found?.talk ?? 'unknown'
        const place = placeOf(rules, network, kind, row, talk)
        if (place !== 'shown') {
          places.set(id, place)
        }
        const counted = unreadOf(
          rules,
          network,
          kind,
          row,
          talk,
          wordlessNow(found, row),
        )
        if (counted !== row.unread) {
          unread.set(id, counted)
        }
      }
    }
    return { places, unread }
  },
)

/** Where a chat goes now. */
export const placeIn = (model: Known, chatId: string): Place =>
  seen(model).places.get(chatId) ?? 'shown'

/** A chat's face with the unread messages that count alone. */
const counted = <F extends ChatFace>(
  model: Known,
  chatId: string,
  face: F,
): F => {
  const most = seen(model).unread.get(chatId)
  return most === undefined || face.unread <= most
    ? face
    : {
        ...face,
        unread: most,
        unreadAtLeast: false,
        ...(most === 0 ? { mentions: 0 } : {}),
      }
}

/** A chat's face as the list, the tabs and the app's icon count it. */
export const listedFace = (
  model: Known & Pick<Model, 'readHere'>,
  chatId: string,
): ChatFace => counted(model, chatId, shownFace(model, chatId))

export const countedFace = (
  model: Known & Pick<Model, 'readHere'>,
  face: StoredFace,
): StoredFace => counted(model, face.id, faceHere(model.readHere, face))

/** The chats of "Not answered yet" on a network, newest first. */
export const notAnswered = (
  model: Model,
  network: Network,
): ReadonlyArray<StoredFace> => {
  const { places } = seen(model)
  const faces = facesById(model.faces)
  return shownAccounts(model)
    .filter(account => account.network === network)
    .flatMap(account => account.chats)
    .flatMap(({ id }) => {
      const face = faces.get(id)
      return places.get(id) === 'aside' &&
        face !== undefined &&
        face.order !== '0'
        ? [face]
        : []
    })
    .sort((a, b) => (b.date ?? 0) - (a.date ?? 0))
}

/**
 * Whether a message that came may notify: `ask` when the chat's history has
 * to say first, for somebody who may never have been answered.
 */
export const mayNotify = (
  model: Model,
  chatId: string,
  line: ChatLine,
): boolean | 'ask' => {
  const account = accountOfChat(model.accounts, chatId)
  const kind = account?.chats.find(chat => chat.id === chatId)?.kind
  if (account === undefined || kind !== 'Dialog') {
    return true
  }
  const rules = rulesOf(model)
  const { network } = account
  const own = line.service !== undefined && line.service._tag !== 'Call'
  if ((own && rules.hideService) || (rules.quietShares && isShared(line))) {
    return false
  }
  const row: Row = {
    ...shownFace(model, chatId),
    id: chatId,
    receipt: 'none',
    serviceLine: own,
  }
  return model.shownChats.talks[chatId]?.talk !== 'answered' &&
    asks(rules, network, kind, row) &&
    can(network, 'talk', model.reportedFeatures)
    ? 'ask'
    : true
}

// Finding out.

const Told = Schema.decodeUnknownOption(Talks)
const Answer = Schema.decodeUnknownOption(Found)

const now = (): number => Math.floor(Date.now() / 1_000)

type Asked = {
  readonly network: string
  readonly account: string
  readonly chat: string
  readonly date: number
}

/** Asks the shell what was said in a chat; nothing when it cannot say. */
export const askTalk = (asked: Asked): Effect.Effect<Found | undefined> =>
  Effect.tryPromise(() =>
    invoke('across', { command: 'shown_talk', args: asked }),
  ).pipe(
    Effect.map(answer => Option.getOrUndefined(Answer(answer))),
    Effect.orElseSucceed(() => undefined),
  )

/** Between two chats: reading histories in a row is not what a person does. */
const PACE = '3 seconds'

/** The chats looked at in one run, besides those something new came in. */
const MOST = 60

/** The next chat to look at: the newest whose history has to say. */
export const nextToAsk = remembered(
  [
    'accounts',
    'addressBook',
    'connection',
    'faces',
    'reportedFeatures',
    'settings',
    'shownChats',
  ],
  (model): Asked | undefined => {
    const { talks, asked, since, told } = model.shownChats
    if (!told) {
      return undefined
    }
    const rules = rulesOf(model)
    const faces = facesById(model.faces)
    const own = ownChats(model)
    const enough = Object.keys(asked).length >= MOST
    let next: Asked | undefined
    for (const account of model.accounts) {
      if (
        model.connection[account.id] !== 'Ready' ||
        !can(account.network, 'talk', model.reportedFeatures)
      ) {
        continue
      }
      for (const { id, kind } of account.chats) {
        const row = faces.get(id)
        const date = row?.date ?? 0
        if (
          row === undefined ||
          own.has(id) ||
          date <= (next?.date ?? 0) ||
          asked[id] === date ||
          (enough && date < since)
        ) {
          continue
        }
        const found = talks[id]
        const isNew = found === undefined || found.date < date
        if (
          isNew &&
          (counts(rules, kind, row) ||
            (found?.talk !== 'answered' &&
              asks(rules, account.network, kind, row)))
        ) {
          next = {
            network: account.network,
            account: account.id,
            chat: id,
            date,
          }
        }
      }
    }
    return next
  },
)

/** How many changes this page told the shell. */
let told = 0

/** Tells the shell the rules, for the pushes; then looks at the chats that
 *  need it, one at a time. */
export const shownChatSubscriptions = (model: Model) => {
  if (
    model.fixturePreview ||
    model.starting ||
    model.accounts.length === 0 ||
    // Who is a contact is not known yet.
    model.addressBook.loaded === false
  ) {
    return []
  }
  const rules = rulesOf(model)
  const next = nextToAsk(model)
  return [
    Subscription.make('shown-rules', JSON.stringify(rules), () =>
      Stream.fromEffect(
        Effect.tryPromise(() =>
          invoke('across', {
            command: 'shown_rules',
            args: {
              ...rules,
              page: String(performance.timeOrigin),
              nth: ++told,
            },
          }),
        ).pipe(
          Effect.map(answer => Option.getOrElse(Told(answer), () => ({}))),
          Effect.orElseSucceed(() => ({})),
          Effect.map(talks =>
            shownMessage(ShownMessage.ToldShown({ talks, at: now() })),
          ),
        ),
      ),
    ),
    ...(model.shownChats.told
      ? [
          Subscription.make('shown-kept', toKeep(model), kept =>
            Stream.fromEffectDrain(keepShownChats(kept)),
          ),
        ]
      : []),
    ...(next === undefined
      ? []
      : [
          Subscription.make('shown-look', JSON.stringify(next), () =>
            Stream.fromEffect(
              Effect.sleep(PACE).pipe(
                Effect.andThen(askTalk(next)),
                Effect.map(found =>
                  shownMessage(
                    ShownMessage.FoundTalk({
                      chatId: next.chat,
                      date: next.date,
                      ...(found === undefined ? {} : { found }),
                    }),
                  ),
                ),
              ),
            ),
          ),
        ]),
  ]
}

const withTalk = (
  shownChats: Model['shownChats'],
  chatId: string,
  found: Found,
): Model['shownChats'] => ({
  ...shownChats,
  talks: { ...shownChats.talks, [chatId]: found },
})

/** The account wrote in a chat, here or on another device: answered. */
export const wrote = (
  $: Step,
  chatId: string,
  line: Pick<ChatLine, 'date' | 'mine' | 'service'>,
): Step =>
  !line.mine ||
  line.service !== undefined ||
  $.model.shownChats.talks[chatId]?.talk === 'answered'
    ? $
    : $.evolve({
        shownChats: known =>
          withTalk(known, chatId, { talk: 'answered', date: line.date ?? 0 }),
      })

/** The chats whose newest message is the account's own were answered. */
export const settled = (
  shownChats: Model['shownChats'],
  faces: ReadonlyArray<StoredFace>,
): Model['shownChats'] => {
  const answered = faces.filter(face => {
    const talk = shownChats.talks[face.id]?.talk
    return talk !== undefined && talk !== 'answered' && answeredLast(face)
  })
  return answered.reduce(
    (known, face) =>
      withTalk(known, face.id, { talk: 'answered', date: face.date ?? 0 }),
    shownChats,
  )
}

/** What the shell knows and this page does not: from a push, say. What was
 *  found out here since goes before; that somebody answered always holds. */
const newerOf = (told: Talks, known: Talks): Talks =>
  Object.fromEntries(
    Object.entries(told).filter(([id, { talk, date }]) => {
      const here = known[id]
      return (
        here === undefined ||
        (here.talk !== 'answered' && (talk === 'answered' || date > here.date))
      )
    }),
  )

/** The chats out of the list alone: the others show anyhow. */
const MOST_KEPT = 500
const toKeep = remembered(
  ['addressBook', 'shownChats'],
  ({ addressBook, shownChats }): string =>
    JSON.stringify({
      talks: Object.fromEntries(
        Object.entries(shownChats.talks)
          .filter(([, { talk }]) => talk === 'service' || talk === 'unanswered')
          .sort(([, a], [, b]) => b.date - a.date)
          .slice(0, MOST_KEPT),
      ),
      contacts: contactsOf({ addressBook, shownChats }),
    } satisfies Kept),
)

const updates = {
  ToldShown: ($: Step, { talks, at }: Of<'ToldShown'>): Step =>
    $.evolve({
      shownChats: known => ({
        ...known,
        told: true,
        since: known.since === 0 ? at : known.since,
        talks: { ...known.talks, ...newerOf(talks, known.talks) },
      }),
    }),
  FoundTalk: ($: Step, { chatId, date, found }: Of<'FoundTalk'>): Step =>
    $.evolve({
      shownChats: known => {
        const asked = { ...known.asked, [chatId]: date }
        // Answered here while the shell was looking.
        return found === undefined || known.talks[chatId]?.talk === 'answered'
          ? { ...known, asked }
          : { ...withTalk(known, chatId, found), asked }
      },
    }),
  ClickedNotAnswered: ($: Step, { network }: Of<'ClickedNotAnswered'>): Step =>
    $.evolve({ shownChats: known => ({ ...known, open: network }) }),
  ClickedShowInChats: ($: Step, { chatId }: Of<'ClickedShowInChats'>): Step =>
    storeSettings($, {
      ...$.model.settings,
      shownStrangers: [
        ...($.model.settings.shownStrangers ?? []).filter(id => id !== chatId),
        chatId,
      ],
    }),
  ToggledHideService: ($: Step): Step =>
    storeSettings($, {
      ...$.model.settings,
      hideServiceChats: $.model.settings.hideServiceChats === false,
    }),
  ToggledQuietShares: ($: Step): Step =>
    storeSettings($, {
      ...$.model.settings,
      quietShares: $.model.settings.quietShares !== true,
    }),
  ToggledStrangersApart: (
    $: Step,
    { network }: Of<'ToggledStrangersApart'>,
  ): Step => {
    const known = NETWORKS.find(one => one === network)
    const rules = rulesOf($.model)
    return known === undefined
      ? $
      : storeSettings($, {
          ...$.model.settings,
          strangersApart: {
            ...$.model.settings.strangersApart,
            [known]: !setsAside(rules, known),
          },
        })
  },
}

export const shownChatHandlers = {
  GotShownMessage: ($: Step, { message }: { message: ShownMessage }): Step =>
    ShownMessage.match(message, {
      ToldShown: one => updates.ToldShown($, one),
      FoundTalk: one => updates.FoundTalk($, one),
      ClickedNotAnswered: one => updates.ClickedNotAnswered($, one),
      ClickedShowInChats: one => updates.ClickedShowInChats($, one),
      ToggledStrangersApart: one => updates.ToggledStrangersApart($, one),
      ToggledHideService: () => updates.ToggledHideService($),
      ToggledQuietShares: () => updates.ToggledQuietShares($),
    }),
}
