/**
 * The calls behind contacts and joined people: the shells' `people_*`
 * commands (crates/share's `people`, through `across`, the same in every
 * shell), a network's `person_chat`, and the Android app's address book
 * (PhoneContacts.kt). One request at a time: each reads the shell's file
 * and writes it anew.
 */
import * as Option from 'effect/Option'
import * as Schema from 'effect/Schema'

import {
  Book,
  Card,
  type Member,
  type Own,
  type PeopleRequest,
  type PhoneChange,
  PhoneSaved,
} from './addressBookState'
import type { StoredFace } from './chatFace'
import { accountCall, decodeFace, invoke } from './telegram'

let last: Promise<unknown> = Promise.resolve()

const inTurn = <A>(work: () => Promise<A>): Promise<A> => {
  const next = last.then(work, work)
  last = next.catch(() => undefined)
  return next
}

const decodeBook = Schema.decodeUnknownSync(Book)

/** Only what is to be another. */
const given = (
  request: Extract<PeopleRequest, { readonly _tag: 'Add' | 'Change' }>,
): Record<string, unknown> =>
  Object.fromEntries(
    (['name', 'note', 'photo', 'phones', 'emails'] as const).flatMap(field =>
      request[field] === undefined ? [] : [[field, request[field]]],
    ),
  )

/** The command and its arguments for a request. */
const commandOf = (
  request: PeopleRequest,
): readonly [string, Record<string, unknown>] => {
  switch (request._tag) {
    case 'Book':
      return ['people_book', {}]
    case 'Import':
      return ['people_import', { text: request.text }]
    case 'Phone':
      return ['people_phone', { cards: request.cards }]
    case 'Forget':
      return [
        'people_forget',
        request.source === undefined ? {} : { source: request.source },
      ]
    case 'Matching':
      return [
        'people_matching',
        { network: request.network, account: request.account, on: request.on },
      ]
    case 'Account':
      return [
        'people_account',
        { network: request.network, account: request.account, on: request.on },
      ]
    case 'Join':
      return ['people_join', { whom: request.whom }]
    case 'Split':
      return [
        'people_split',
        {
          person: request.person,
          ...(request.off === undefined ? {} : { off: request.off }),
        },
      ]
    case 'Apart':
      return ['people_apart', { whom: request.whom }]
    case 'Add':
      return ['people_add', { ...given(request), whom: request.whom }]
    case 'Change':
      return ['people_change', { ...given(request), who: request.who }]
    case 'Saved':
      return ['people_saved', { who: request.who, cards: request.cards }]
    case 'Delete':
      return ['people_delete', { who: request.who, phone: request.phone }]
    case 'Undo':
      return ['people_undo', {}]
    case 'Export':
      return ['people_export', {}]
  }
}

/**
 * Does `request`; answers the book as it is then. `chats` are the page's
 * private chats, which the suggestions are over, and `own` the accounts
 * logged in here, which are nobody's but the person's own.
 */
export const askPeople = (
  request: PeopleRequest,
  chats: ReadonlyArray<Member>,
  own: ReadonlyArray<Own>,
): Promise<Book> =>
  inTurn(async () => {
    const [command, args] = commandOf(request)
    return decodeBook(
      await invoke('across', { command, args: { ...args, chats, own } }),
    )
  })

/** Someone's private chat on an account, made when there is none. */
export const memberChat = async (
  member: Member,
): Promise<StoredFace | undefined> =>
  decodeFace(
    await accountCall(member.account, 'person_chat', {
      user: member.user ?? '',
    }),
  )[0]

// The Android app's address book.

/** How the Android app answers (PhoneContacts.kt). */
export const PHONE_CONTACTS_EVENT = 'crm:phone-contacts'

const PhoneAnswer = Schema.Struct({
  allowed: Schema.Boolean,
  cards: Schema.optional(Schema.Array(Card)),
})

/** The event's detail, or none when it is not one. */
export const phoneAnswer = (
  detail: unknown,
): Option.Option<typeof PhoneAnswer.Type> =>
  Schema.decodeUnknownOption(PhoneAnswer)(detail)

const bridgeCall = (name: string, ...args: ReadonlyArray<string>): boolean => {
  const bridge: unknown = Reflect.get(globalThis, 'CrmAndroid')
  if (typeof bridge !== 'object' || bridge === null) {
    return false
  }
  const call: unknown = Reflect.get(bridge, name)
  if (typeof call !== 'function') {
    return false
  }
  Reflect.apply(call, bridge, args)
  return true
}

const bridgeHas = (name: string): boolean => {
  const bridge: unknown = Reflect.get(globalThis, 'CrmAndroid')
  return (
    typeof bridge === 'object' &&
    bridge !== null &&
    typeof Reflect.get(bridge, name) === 'function'
  )
}

/** Whether this shell can read the phone's address book. */
export const hasPhoneBook = (): boolean => bridgeHas('importPhoneContacts')

/** "Import phone contacts": Android asks for the permission first. */
export const importPhoneContacts = (): boolean =>
  bridgeCall('importPhoneContacts')

/** The address book again, if the app may still read it; never asks. */
export const refreshPhoneContacts = (): boolean => bridgeCall('phoneContacts')

// Writing to it (docs/plans/contacts.md, "Writing to the phone: the call").

/** How the Android app answers a change. */
export const PHONE_SAVED_EVENT = 'crm:phone-contact'

/** The event's detail, or none when it is not one. */
export const phoneSaved = (detail: unknown): Option.Option<PhoneSaved> =>
  Schema.decodeUnknownOption(PhoneSaved)(detail)

/** Whether this shell can write to the phone's address book. */
export const writesPhoneBook = (): boolean => bridgeHas('savePhoneContact')

/** Asks for a change; the answer is `PHONE_SAVED_EVENT` with `id`. */
export const savePhoneContact = (id: string, change: PhoneChange): boolean =>
  bridgeCall('savePhoneContact', id, JSON.stringify(change))

/** Deletes one, after a question of its own; answered in the same way. */
export const deletePhoneContact = (id: string, key: string): boolean =>
  bridgeCall('deletePhoneContact', id, key)
