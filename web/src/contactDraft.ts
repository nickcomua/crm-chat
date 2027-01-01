/**
 * The form of a contact (docs/plans/contacts.md): what it begins with, what
 * of it changed, and what of that goes to the phone's own contact. Pure
 * functions; the messages are in `addressBookView.ts`.
 */
import * as Equal from 'effect/Equal'
import * as Option from 'effect/Option'

import { writesPhoneBook } from './addressBookCalls'
import {
  type ContactDraft,
  type DraftEdit,
  type DraftValue,
  type Kept,
  ME,
  PeopleRequest,
  type PhoneChange,
  type PhoneWrite,
  type ValueChange,
  type Whom,
  isMe,
} from './addressBookState'
import {
  type Entry,
  type Known,
  type Value,
  entryOf,
  whomOf,
} from './contactBook'
import { myName } from './myCard'
import { pastedNumber } from './phone'

/** The phone's own contact that is them. */
export const phoneCardOf = (entry: Entry): Kept | undefined =>
  entry.cards.find(card => card.source === 'phone' && (card.key ?? '') !== '')

/** What a network says of somebody is the network's: not to be edited. */
const editable = (values: ReadonlyArray<Value>): ReadonlyArray<string> =>
  values.flatMap(({ value, from }) => (typeof from === 'string' ? [value] : []))

/** The form of one's own card: its numbers are the accounts'. */
const myDraft = (model: Known): ContactDraft => {
  const name = myName(model)
  const photo = model.addressBook.book.me?.photo ?? ''
  return {
    who: Option.some(ME),
    whom: [],
    name,
    was: name,
    phones: [],
    emails: [],
    photo,
    wasPhoto: photo,
    toPhone: false,
    count: 0,
  }
}

/** The form of `who`, or of somebody new, who is `of`. */
export const draftOf = (
  model: Known,
  who: Whom | undefined,
  of: Whom | undefined,
): ContactDraft => {
  if (isMe(who)) {
    return myDraft(model)
  }
  const entry = who === undefined ? undefined : entryOf(model, who)
  const made = of === undefined ? undefined : entryOf(model, of)
  const phones = editable(entry?.phones ?? [])
  const emails = editable(entry?.emails ?? [])
  const line = (value: string, key: number): DraftValue => ({
    key,
    from: value,
    to: value,
  })
  const count = phones.length + emails.length
  const name = (entry ?? made)?.name ?? ''
  // A new one begins with a line to write a number in.
  const blank = phones.length === 0
  return {
    who: entry === undefined ? Option.none() : Option.some(whomOf(entry)),
    whom: of === undefined ? [] : [made === undefined ? of : whomOf(made)],
    name,
    was: entry?.name ?? '',
    phones: blank
      ? [{ key: count, from: '', to: '' }]
      : phones.map((value, index) => line(value, index)),
    emails: emails.map((value, index) => line(value, phones.length + index)),
    photo: entry?.person?.photo ?? '',
    wasPhoto: entry?.person?.photo ?? '',
    toPhone:
      entry === undefined
        ? writesPhoneBook()
        : phoneCardOf(entry) !== undefined,
    count: blank ? count + 1 : count,
  }
}

/**
 * An open form by what is known now: the kept contacts may be read only after
 * it opened. One that was written in stays as it is.
 */
export const freshDraft = (
  draft: ContactDraft,
  before: Known,
  now: Known,
): ContactDraft => {
  const who = Option.getOrUndefined(draft.who)
  return who !== undefined &&
    entryOf(now, who) !== undefined &&
    Equal.equals(draft, draftOf(before, who, undefined))
    ? draftOf(now, who, undefined)
    : draft
}

/** The form after something was done in it. */
export const editedDraft = (
  draft: ContactDraft,
  edit: DraftEdit,
): ContactDraft => {
  switch (edit._tag) {
    case 'Name':
      return { ...draft, name: edit.value }
    case 'Photo':
      return { ...draft, photo: edit.photo }
    case 'ToPhone':
      return { ...draft, toPhone: !draft.toPhone }
    case 'Value':
      return {
        ...draft,
        [edit.list]: draft[edit.list].map(one =>
          one.key === edit.key ? { ...one, to: edit.value } : one,
        ),
      }
    case 'AddedValue':
      return {
        ...draft,
        [edit.list]: [
          ...draft[edit.list],
          { key: draft.count, from: '', to: '' },
        ],
        count: draft.count + 1,
      }
    case 'RemovedValue':
      return {
        ...draft,
        // What was there stays in the form, to be taken off.
        [edit.list]: draft[edit.list].flatMap(one =>
          one.key !== edit.key
            ? [one]
            : one.from === ''
              ? []
              : [{ ...one, to: '', off: true }],
        ),
      }
  }
}

const changesOf = (
  values: ReadonlyArray<DraftValue>,
): ReadonlyArray<ValueChange> =>
  values.flatMap(({ from, to }): ReadonlyArray<ValueChange> => {
    const now = to.trim()
    return now === from
      ? []
      : [
          {
            ...(from === '' ? {} : { from }),
            ...(now === '' ? {} : { to: now }),
          },
        ]
  })

/**
 * A number as the networks take it, however it was written or pasted. One
 * without its country's code stays as it is, and so does one nobody changed.
 */
const written = ({ from, to }: DraftValue): string =>
  to.trim() === from ? from : (pastedNumber(to) ?? to.trim())

const phoneChangesOf = (draft: ContactDraft): ReadonlyArray<ValueChange> =>
  changesOf(draft.phones.map(one => ({ ...one, to: written(one) })))

/** Whether the form says anything else than what is kept. */
export const changedDraft = (draft: ContactDraft): boolean =>
  Option.isNone(draft.who) ||
  draft.name.trim() !== draft.was ||
  draft.photo !== draft.wasPhoto ||
  phoneChangesOf(draft).length + changesOf(draft.emails).length > 0

/** Whether there is anything to keep of somebody new. */
export const isKeepable = (draft: ContactDraft): boolean =>
  draft.name.trim() !== '' ||
  Option.isSome(draft.who) ||
  [...draft.phones, ...draft.emails].some(({ to }) => to.trim() !== '')

/** What the shell is asked for. */
export const requestOf = (draft: ContactDraft): PeopleRequest => {
  const phones = phoneChangesOf(draft)
  const emails = changesOf(draft.emails)
  const name = draft.name.trim()
  const given = {
    ...(name === draft.was ? {} : { name }),
    ...(draft.photo === draft.wasPhoto ? {} : { photo: draft.photo }),
    ...(phones.length === 0 ? {} : { phones }),
    ...(emails.length === 0 ? {} : { emails }),
  }
  return Option.match(draft.who, {
    onNone: () => PeopleRequest.Add({ ...given, whom: draft.whom }),
    onSome: who => PeopleRequest.Change({ ...given, who }),
  })
}

/** What of the changes is the phone's contact's: a value it does not have
 *  cannot be changed there, only added. */
const ofCard = (
  changes: ReadonlyArray<ValueChange>,
  has: ReadonlyArray<string>,
): ReadonlyArray<ValueChange> =>
  changes.flatMap(({ from, to }): ReadonlyArray<ValueChange> =>
    from !== undefined && has.includes(from)
      ? [{ from, ...(to === undefined ? {} : { to }) }]
      : to === undefined
        ? []
        : [{ to }],
  )

const changedValues = (
  has: ReadonlyArray<string>,
  changes: ReadonlyArray<ValueChange>,
): ReadonlyArray<string> => [
  ...has.flatMap(value => {
    const change = changes.find(({ from }) => from === value)
    return change === undefined ? [value] : (change.to ?? [])
  }),
  ...changes.flatMap(({ from, to }) =>
    from === undefined && to !== undefined ? [to] : [],
  ),
]

/**
 * What goes to the phone's contacts of a form that was kept: the changed
 * fields alone, or a new contact with all of it. None where the person did
 * not ask for one, and where nothing of the phone's is another.
 */
export const phoneWriteOf = (
  draft: ContactDraft,
  entry: Entry | undefined,
): Pick<PhoneWrite, 'card' | 'change' | 'cardId'> | undefined => {
  const kept = entry === undefined ? undefined : phoneCardOf(entry)
  const name = draft.name.trim()
  if (kept === undefined) {
    const valuesOf = (list: ReadonlyArray<DraftValue>) =>
      list.map(({ to }) => to.trim()).filter(value => value !== '')
    const phones = valuesOf(
      draft.phones.map(one => ({ ...one, to: written(one) })),
    )
    const emails = valuesOf(draft.emails)
    // The import reads no contact without a name or without a value.
    if (!draft.toPhone || name === '' || phones.length + emails.length === 0) {
      return undefined
    }
    return {
      change: {
        key: '',
        name,
        ...(phones.length === 0 ? {} : { phones: phones.map(to => ({ to })) }),
        ...(emails.length === 0 ? {} : { emails: emails.map(to => ({ to })) }),
      },
      card: { name, phones, emails },
    }
  }
  const phones = ofCard(phoneChangesOf(draft), kept.phones ?? [])
  const emails = ofCard(changesOf(draft.emails), kept.emails ?? [])
  const renamed = name !== draft.was && name !== ''
  if (!renamed && phones.length + emails.length === 0) {
    return undefined
  }
  const change: PhoneChange = {
    key: kept.key ?? '',
    ...(renamed ? { name } : {}),
    ...(phones.length === 0 ? {} : { phones }),
    ...(emails.length === 0 ? {} : { emails }),
  }
  return {
    change,
    cardId: kept.id,
    card: {
      name: renamed ? name : kept.name,
      phones: changedValues(kept.phones ?? [], phones),
      emails: changedValues(kept.emails ?? [], emails),
    },
  }
}
