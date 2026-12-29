import * as Effect from 'effect/Effect'
import * as Option from 'effect/Option'
import * as Schema from 'effect/Schema'
import { Command, type Component, type View } from 'effect/ui'
import type { Html } from 'effect/ui/html'

import { type StoredFace, markFor, tintFor } from './chatFace'
import { CopyText } from './commands'
/**
 * Contacts in the page. A message's contacts are cards with the name and
 * the number, and Message (opens the chat, when they are on the network),
 * Copy and Save. The attach menu's Contact lists the network's own
 * contacts; "From the phone" is the system's picker, which gives the app
 * only the one that is tapped, so it needs no permission. A chosen contact
 * is shown before it is sent.
 *
 * Schemas and pure rules are in `places.ts`, the calls in
 * `placesCalls.ts`.
 */
import { DIALOG } from './dialogParts'
import type { Model } from './main'
import { Message } from './message'
import {
  accountOfChat,
  canInChat,
  networkName,
  selectedNetwork,
} from './networks'
import {
  Contact,
  type ContactPicker,
  contactName,
  contactText,
  foundContacts,
} from './places'
import {
  contactChat,
  deviceHasContacts,
  listContacts,
  pickDeviceContact,
  saveContact,
  savesContacts,
  sendContact,
} from './placesCalls'
import { emojiText } from './richText'
import { desktopFailure, lineFrom } from './telegram'
import { whoButton } from './whoButton'
import { t } from './words'

type Step = Component.Step<Model, Message, never>
type Of<T extends Message['_tag']> = Extract<Message, { readonly _tag: T }>

/** What opening a chat does, from main.ts. */
export type ContactSteps = {
  readonly openChat: (
    step: Step,
    face: StoredFace,
    messageId: string | undefined,
  ) => Step
}

// Commands

export const LoadContacts = Command.make(
  'LoadContacts',
  { args: { accountId: Schema.String, chatId: Schema.String } },
  ({ accountId, chatId }) =>
    Effect.tryPromise(() => listContacts(accountId)).pipe(
      Effect.match({
        onSuccess: contacts => Message.LoadedContacts({ chatId, contacts }),
        onFailure: error =>
          Message.FailedContacts({ error: desktopFailure(error.cause) }),
      }),
    ),
)

export const PickDeviceContact = Command.make('PickDeviceContact', {}, () =>
  Effect.tryPromise(() => pickDeviceContact()).pipe(
    Effect.match({
      onSuccess: contact =>
        contact === undefined
          ? Message.CompletedQuietly()
          : Message.PickedContact({ contact }),
      onFailure: error =>
        Message.FailedContacts({ error: desktopFailure(error.cause) }),
    }),
  ),
)

export const SendContact = Command.make(
  'SendContact',
  {
    args: { accountId: Schema.String, chatId: Schema.String, contact: Contact },
  },
  ({ accountId, chatId, contact }) =>
    Effect.tryPromise(() => sendContact(accountId, chatId, contact)).pipe(
      Effect.match({
        onSuccess: message =>
          Message.SentMessage({ id: chatId, line: lineFrom(message) }),
        onFailure: error =>
          Message.FailedAction({ error: desktopFailure(error.cause) }),
      }),
    ),
)

/** The chat with a contact, asked of the network when its card is tapped. */
export const FindContactChat = Command.make(
  'FindContactChat',
  { args: { accountId: Schema.String, contact: Contact } },
  ({ accountId, contact }) =>
    Effect.tryPromise(() => contactChat(accountId, contact)).pipe(
      Effect.match({
        onSuccess: face =>
          Message.FoundContactChat({
            contact,
            accountId,
            ...(face === undefined ? {} : { face }),
          }),
        onFailure: error =>
          Message.FailedAction({ error: desktopFailure(error.cause) }),
      }),
    ),
)

export const SaveContact = Command.make(
  'SaveContact',
  { args: { contact: Contact } },
  ({ contact }) =>
    Effect.sync(() => {
      saveContact(contact)
      return Message.CompletedQuietly()
    }),
)

// Updates

const evolvePicker = (
  $: Step,
  change: (picker: ContactPicker) => ContactPicker,
): Step =>
  $.evolve({
    places: places => ({
      ...places,
      contacts: Option.map(places.contacts, change),
    }),
  })

const closePicker = ($: Step): Step =>
  $.evolve({ places: places => ({ ...places, contacts: Option.none() }) })

/** Whether there is anywhere to pick a contact from. */
export const hasContacts = (model: Model, chatId: string): boolean =>
  canInChat(model, chatId, 'contacts') || deviceHasContacts()

/** The attach menu's Contact: the list, over the open chat. */
export const openContactPicker = ($: Step): Step =>
  Option.match($.model.maybeOpenChatId, {
    onNone: () => $,
    onSome: chatId => {
      const { model } = $
      const own = canInChat(model, chatId, 'contacts')
      const next = $.evolve({
        places: places => ({
          ...places,
          contacts: Option.some({
            chatId,
            // A network without a list of its own: the phone's picker alone.
            contacts: own ? Option.none() : Option.some([]),
            query: '',
            chosen: Option.none(),
            error: '',
          }),
        }),
      })
      return own && !model.fixturePreview
        ? next.run(
            LoadContacts.make({
              accountId:
                accountOfChat(model.accounts, chatId)?.id ??
                model.selectedAccountId,
              chatId,
            }),
          )
        : next
    },
  })

/** A contact that came with a share, to be sent to the chat or not. */
export const chosenContact = (
  $: Step,
  chatId: string,
  contact: Contact,
): Step =>
  $.evolve({
    places: places => ({
      ...places,
      contacts: Option.some({
        chatId,
        contacts: Option.some([]),
        query: '',
        chosen: Option.some(contact),
        error: '',
      }),
    }),
  })

/** The contact messages' handlers, spread into `main.ts`'s update. */
export const contactUpdates = ({ openChat }: ContactSteps) => ({
  LoadedContacts: ($: Step, { chatId, contacts }: Of<'LoadedContacts'>): Step =>
    evolvePicker($, picker =>
      picker.chatId === chatId
        ? { ...picker, contacts: Option.some(contacts) }
        : picker,
    ),
  FailedContacts: ($: Step, { error }: Of<'FailedContacts'>): Step =>
    evolvePicker($, picker => ({
      ...picker,
      contacts: Option.orElseSome(picker.contacts, () => []),
      error,
    })),
  UpdatedContactQuery: ($: Step, { value }: Of<'UpdatedContactQuery'>): Step =>
    evolvePicker($, picker => ({ ...picker, query: value })),
  ClickedDeviceContacts: ($: Step): Step => $.run(PickDeviceContact.make()),
  PickedContact: ($: Step, { contact }: Of<'PickedContact'>): Step =>
    evolvePicker($, picker => ({
      ...picker,
      chosen: Option.some(contact),
      error: '',
    })),
  ClickedUnpickContact: ($: Step): Step =>
    evolvePicker($, picker => ({ ...picker, chosen: Option.none() })),
  ClickedSendContact: ($: Step): Step => {
    const { model } = $
    const picker = Option.getOrUndefined(model.places.contacts)
    if (picker === undefined || Option.isNone(picker.chosen)) {
      return $
    }
    const next = closePicker($)
    return model.fixturePreview
      ? next
      : next.run(
          SendContact.make({
            accountId:
              accountOfChat(model.accounts, picker.chatId)?.id ??
              model.selectedAccountId,
            chatId: picker.chatId,
            contact: picker.chosen.value,
          }),
        )
  },
  ClosedContactPicker: closePicker,
  ClickedMessageContact: (
    $: Step,
    { contact }: Of<'ClickedMessageContact'>,
  ): Step =>
    $.model.fixturePreview || $.model.selectedAccountId === ''
      ? $
      : $.run(
          FindContactChat.make({
            accountId: $.model.selectedAccountId,
            contact,
          }),
        ),
  FoundContactChat: (
    $: Step,
    { contact, accountId, face }: Of<'FoundContactChat'>,
  ): Step =>
    face === undefined
      ? $.evolve({
          notice: t('{contact} is not on {network}', {
            contact: contactName(contact),
            network:
              networkName[
                $.model.accounts.find(({ id }) => id === accountId)?.network ??
                  selectedNetwork($.model)
              ],
          }),
        })
      : openChat($, face, undefined),
  ClickedCopyContact: ($: Step, { contact }: Of<'ClickedCopyContact'>): Step =>
    $.run(CopyText.make({ text: contactText(contact) })),
  ClickedSaveContact: ($: Step, { contact }: Of<'ClickedSaveContact'>): Step =>
    $.run(SaveContact.make({ contact })),
})

/** What Android's Back closes: the chosen contact, then the list. */
export const contactsBack = (model: Model): Option.Option<Message> =>
  Option.map(
    Option.filter(model.places.contacts, picker =>
      Option.contains(model.maybeOpenChatId, picker.chatId),
    ),
    (picker): Message =>
      Option.isSome(picker.chosen)
        ? Message.ClickedUnpickContact()
        : Message.ClosedContactPicker(),
  )

// Views

const icon = (h: Html.H<Message>, d: string) =>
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
    .children(h.path.attr('d', d))

/** The attach menu's Contact. */
export const contactIcon = (h: Html.H<Message>) =>
  icon(
    h,
    'M12 12a4 4 0 1 0 0-8 4 4 0 0 0 0 8zM4.5 20.5c.6-4 3.6-6 7.5-6s6.9 2 7.5 6',
  )
const phoneIcon = (h: Html.H<Message>) =>
  icon(
    h,
    'M8 2.5h8a1.5 1.5 0 0 1 1.5 1.5v16a1.5 1.5 0 0 1-1.5 1.5H8A1.5 1.5 0 0 1 6.5 20V4A1.5 1.5 0 0 1 8 2.5zM11 18.5h2',
  )

const face = (contact: Contact, h: Html.H<Message>) =>
  h.span
    .class(
      `flex size-10 shrink-0 items-center justify-center rounded-tg-avatar text-[17px] font-semibold text-white ${tintFor('Dialog')}`,
    )
    .attr('aria-hidden', 'true')
    .children(...emojiText(markFor(contactName(contact)), h))

/** The numbers under the name: a contact without one goes by its first. */
const shownNumbers = (contact: Contact): ReadonlyArray<string> =>
  (contact.phones ?? []).filter(phone => phone !== contactName(contact))

const nameAndNumbers = (contact: Contact, muted: string, h: Html.H<Message>) =>
  h.span
    .class('min-w-0 flex-1')
    .children(
      h.span
        .class(
          'block text-[15px] font-semibold leading-[1.3] [overflow-wrap:anywhere]',
        )
        .children(...emojiText(contactName(contact), h)),
      ...shownNumbers(contact).map(phone =>
        h.span.key(phone).class(`block text-[14px] ${muted}`).children(phone),
      ),
    )

const cardAction = (
  label: string,
  name: string,
  message: Message,
  h: Html.H<Message>,
) =>
  h.button
    .key(label)
    .class(
      'min-w-0 flex-1 cursor-pointer rounded-tg-button border-0 bg-transparent px-1 py-1.5 text-[14px] font-semibold text-tg-primary group-[.bubble-out]/bubble:text-tg-bubble-meta hover:bg-tg-hover',
    )
    .attrs({ type: 'button', 'aria-label': `${label} ${name}` })
    .on('click', message)
    .children(label)

/** A message's contacts, inside its bubble. */
export const contactsView = (
  model: Model,
  contacts: ReadonlyArray<Contact>,
  h: Html.H<Message>,
): View.Input<Message> =>
  h.div
    .class('tg-contacts flex w-[min(16rem,66vw)] flex-col gap-2 pt-1')
    .children(
      ...contacts.map((contact, index) => {
        const name = contactName(contact)
        const reachable =
          canInChatHere(model) &&
          ((contact.phones ?? []).length > 0 || (contact.user ?? '') !== '')
        return h.div
          .key(String(index))
          .class('tg-contact')
          .attrs({
            role: 'group',
            'aria-label': t('Contact: {name}', { name }),
          })
          .children(
            whoButton(
              { id: contact.user ?? '', name },
              'flex w-full items-center gap-2.5 border-0 bg-transparent p-0 text-left text-inherit',
              h,
              true,
            ).children(
              face(contact, h),
              nameAndNumbers(
                contact,
                'text-tg-muted group-[.bubble-out]/bubble:text-tg-bubble-meta',
                h,
              ),
            ),
            h.div
              .class('mt-1 flex gap-1')
              .children(
                reachable
                  ? cardAction(
                      t('Message##write'),
                      name,
                      Message.ClickedMessageContact({ contact }),
                      h,
                    )
                  : null,
                cardAction(
                  t('Copy'),
                  name,
                  Message.ClickedCopyContact({ contact }),
                  h,
                ),
                savesContacts(model.inApp)
                  ? cardAction(
                      t('Save'),
                      name,
                      Message.ClickedSaveContact({ contact }),
                      h,
                    )
                  : null,
              ),
          )
      }),
    )

/** The open chat's network finds a contact's chat. */
const canInChatHere = (model: Model): boolean =>
  Option.exists(model.maybeOpenChatId, chatId =>
    canInChat(model, chatId, 'contacts'),
  )

const rowClass =
  'flex w-full cursor-pointer items-center gap-3 rounded-tg-item border-0 bg-transparent px-2 py-1.5 text-left text-tg-text hover:bg-tg-hover'

// More rows than this only slow the list down: a search finds the rest.
const ROWS_MAX = 200

/** The list to pick a contact from, then the one to send. */
export const contactPicker = (model: Model, h: Html.H<Message>) => {
  const picker = Option.getOrUndefined(model.places.contacts)
  if (
    picker === undefined ||
    !Option.contains(model.maybeOpenChatId, picker.chatId)
  ) {
    return null
  }
  const chosen = Option.getOrUndefined(picker.chosen)
  const own = canInChat(model, picker.chatId, 'contacts')
  const found = foundContacts(
    Option.getOrElse(picker.contacts, () => []),
    picker.query,
  )
  return h.div.class(DIALOG.backdrop).children(
    h.div
      .class(DIALOG.list)
      .attrs({
        role: 'dialog',
        'aria-modal': 'true',
        'aria-label': t('Send contact'),
      })
      .children(
        h.h2
          .class(`${DIALOG.listHead} m-0 text-[18px] font-semibold`)
          .children(t('Send contact')),
        picker.error === ''
          ? null
          : h.p
              .key('error')
              .class('m-0 px-4 pb-2 text-[14px] text-tg-danger')
              .attr('role', 'alert')
              .children(picker.error),
        chosen === undefined
          ? h.div
              .key('list')
              .class('flex min-h-0 flex-1 flex-col')
              .children(
                deviceHasContacts()
                  ? h.div
                      .key('device')
                      .class('px-2 pb-1')
                      .children(
                        h.button
                          .class(rowClass)
                          .attrs({ type: 'button' })
                          .on('click', Message.ClickedDeviceContacts())
                          .children(
                            h.span
                              .class(
                                'flex size-10 shrink-0 items-center justify-center rounded-tg-round bg-tg-hover text-tg-primary',
                              )
                              .children(phoneIcon(h)),
                            h.span
                              .class('text-[15px] font-semibold')
                              .children(t('From the phone…')),
                          ),
                      )
                  : null,
                own
                  ? h.input
                      .key('search')
                      .class(
                        'mx-4 mb-2 min-w-0 rounded-tg-field border-2 border-tg-border bg-transparent px-3 py-1.5 text-[16px] text-tg-text outline-none placeholder:text-tg-muted focus:border-tg-primary',
                      )
                      .attrs({
                        type: 'search',
                        placeholder: t('Search contacts'),
                        'aria-label': t('Search contacts'),
                      })
                      .value(picker.query)
                      .on('input', ({ value }) =>
                        Message.UpdatedContactQuery({ value }),
                      )
                  : null,
                own
                  ? h.div
                      .key('rows')
                      .class('min-h-0 flex-1 overflow-y-auto px-2')
                      .attrs({ role: 'list', 'aria-label': t('Contacts') })
                      .children(
                        Option.isNone(picker.contacts)
                          ? h.p
                              .key('loading')
                              .class('m-0 px-2 py-3 text-[14px] text-tg-muted')
                              .attr('role', 'status')
                              .children(t('Loading contacts…'))
                          : found.length === 0
                            ? h.p
                                .key('none')
                                .class(
                                  'm-0 px-2 py-3 text-[14px] text-tg-muted',
                                )
                                .children(
                                  picker.query.trim() === ''
                                    ? t('No contacts here.')
                                    : t('No contact found.'),
                                )
                            : null,
                        ...found.slice(0, ROWS_MAX).map((contact, index) =>
                          h.div
                            .key(`${index}:${contactName(contact)}`)
                            .attr('role', 'listitem')
                            .children(
                              h.button
                                .class(rowClass)
                                .attrs({ type: 'button' })
                                .on('click', Message.PickedContact({ contact }))
                                .children(
                                  face(contact, h),
                                  nameAndNumbers(contact, 'text-tg-muted', h),
                                ),
                            ),
                        ),
                      )
                  : null,
              )
          : h.div
              .key('chosen')
              .class('flex items-center gap-3 px-4 py-2')
              .attrs({
                role: 'group',
                'aria-label': t('Send {contact}?', {
                  contact: contactName(chosen),
                }),
              })
              .children(
                face(chosen, h),
                nameAndNumbers(chosen, 'text-tg-muted', h),
              ),
        h.div
          .key('buttons')
          .class(DIALOG.listActions)
          .children(
            h.button
              .class(DIALOG.button)
              .attrs({ type: 'button' })
              .on(
                'click',
                chosen === undefined
                  ? Message.ClosedContactPicker()
                  : Message.ClickedUnpickContact(),
              )
              .children(chosen === undefined ? t('Cancel') : t('Back')),
            chosen === undefined
              ? null
              : h.button
                  .class(DIALOG.button)
                  .attrs({ type: 'button' })
                  .on('click', Message.ClickedSendContact())
                  .children(t('Send')),
          ),
      ),
  )
}
