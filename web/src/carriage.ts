/**
 * Messages through a phone's carrier (`carrierTexts`, Google Messages): the
 * account's switch "Allow SMS and MMS", which is off until the person turns
 * it on, what stands in the composer's place in a chat nothing can be
 * written in, and the words for a chat's and a message's way.
 *
 * The client keeps the switch and refuses by it (crates/gmessages); the page
 * only does not offer what would be refused.
 */
import * as Effect from 'effect/Effect'
import * as Schema from 'effect/Schema'
import { Command, type Component } from 'effect/ui'
import type { Html } from 'effect/ui/html'

import type { Carriage, CarrierState, Closed } from './carriageSchema'
import { type ChatLine, type StoredFace, faceFor } from './chatFace'
import type { Model } from './main'
import { Message } from './message'
import { accountIdOf, can } from './networks'
import { TYPE, settingsGroup } from './settingsParts'
import { switchRow } from './switchRow'
import { accountCall, desktopFailure } from './telegram'
import { t } from './words'

type Step = Component.Step<Model, Message, never>
type Of<T extends Message['_tag']> = Extract<Message, { readonly _tag: T }>

// Commands.

export const LoadCarrierTexts = Command.make(
  'LoadCarrierTexts',
  { args: { accountId: Schema.String } },
  ({ accountId }) =>
    Effect.tryPromise(() => accountCall(accountId, 'carrier_texts')).pipe(
      Effect.match({
        onSuccess: on =>
          Message.LoadedCarrierTexts({ accountId, on: on === true }),
        // The account is not there yet: the switch waits.
        onFailure: () => Message.CompletedQuietly(),
      }),
    ),
)

export const SetCarrierTexts = Command.make(
  'SetCarrierTexts',
  { args: { accountId: Schema.String, on: Schema.Boolean } },
  ({ accountId, on }) =>
    Effect.tryPromise(() =>
      accountCall(accountId, 'set_carrier_texts', { on }),
    ).pipe(
      Effect.match({
        onSuccess: () => Message.ChangedCarrierTexts({ accountId, on }),
        onFailure: error =>
          Message.FailedCarrierTexts({
            accountId,
            error: desktopFailure(error.cause),
          }),
      }),
    ),
)

// The rule.

/** Whether an account's messages may go through a carrier at all. */
export const carrierTextsOn = (
  model: Model,
  account: { readonly network: Model['accounts'][number]['network'] },
): boolean => can(account.network, 'carrierTexts', model.reportedFeatures)

const byCarrier = (way: Carriage | undefined): boolean =>
  way === 'Sms' || way === 'Mms'

/** Why nothing can be written in the chat; undefined: it can. */
export const closedChat = (model: Model, chatId: string): Closed | undefined =>
  faceFor(model.faces, chatId).closed

/** The chat with the account's word on SMS and MMS put to it. */
const faceWith = (face: StoredFace, on: boolean): StoredFace => {
  if (face.closed === 'NoReplies' || !byCarrier(face.carriage)) {
    return face
  }
  const { closed: _was, ...rest } = face
  return on ? rest : { ...rest, closed: 'CarrierOff' }
}

/**
 * How a message went, where that is not how the one before it went: by the
 * internet, or by the carrier. '' where it is, or is not known.
 */
export const turnOf = (line: ChatLine, before: Carriage | undefined): string =>
  line.carriage === undefined ||
  before === undefined ||
  byCarrier(line.carriage) === byCarrier(before)
    ? ''
    : byCarrier(line.carriage)
      ? t('Sent as text message (SMS/MMS)')
      : t('Sent by RCS')

/** The chat list's mark of a chat that goes by the carrier. */
export const carriageMark = (way: Carriage | undefined): string =>
  byCarrier(way) ? 'SMS' : ''

/** The chat's way, for its header; '' where the network has only one. */
export const carriageStatus = (way: Carriage | undefined): string =>
  way === undefined ? '' : byCarrier(way) ? t('Text message (SMS/MMS)') : 'RCS'

/**
 * Whether the chat's next messages go end-to-end encrypted, as the network
 * says. Nothing through the carrier does, and nothing is said of the
 * messages already there.
 */
export const goesEncrypted = (face: {
  readonly carriage?: Carriage | undefined
  readonly encrypted?: boolean | undefined
}): boolean => face.encrypted === true && !byCarrier(face.carriage)

/** The composer's placeholder: what is about to be sent. */
export const composerHint = (way: Carriage | undefined): string =>
  way === undefined
    ? t('Message')
    : byCarrier(way)
      ? t('Text message')
      : t('RCS message')

// The handlers.

const changed = (
  $: Step,
  accountId: string,
  change: (state: CarrierState) => CarrierState,
): Step =>
  $.evolve({
    carrierTexts: states => ({
      ...states,
      [accountId]: change(states[accountId] ?? { busy: false, note: '' }),
    }),
  })

/** Asks every account that has the switch how it stands. */
export const askCarrierTexts = ($: Step): Step =>
  $.model.fixturePreview
    ? $
    : $.run(
        ...$.model.accounts
          .filter(account => carrierTextsOn($.model, account))
          .map(account => LoadCarrierTexts.make({ accountId: account.id })),
      )

export const carriageUpdates = {
  LoadedCarrierTexts: (
    $: Step,
    { accountId, on }: Of<'LoadedCarrierTexts'>,
  ): Step =>
    changed($, accountId, state => (state.busy ? state : { ...state, on })),
  ClickedCarrierTexts: (
    $: Step,
    { accountId, on }: Of<'ClickedCarrierTexts'>,
  ): Step =>
    $.model.carrierTexts[accountId]?.busy === true || $.model.fixturePreview
      ? $
      : changed($, accountId, state => ({
          ...state,
          busy: true,
          note: '',
        })).run(SetCarrierTexts.make({ accountId, on })),
  ChangedCarrierTexts: (
    $: Step,
    { accountId, on }: Of<'ChangedCarrierTexts'>,
  ): Step =>
    changed($, accountId, () => ({ on, busy: false, note: '' })).evolve({
      // The client tells of the chats in its list; this is for the rest.
      faces: faces =>
        faces.map(face =>
          face.id.startsWith(`${accountId}:`) ? faceWith(face, on) : face,
        ),
    }),
  FailedCarrierTexts: (
    $: Step,
    { accountId, error }: Of<'FailedCarrierTexts'>,
  ): Step =>
    changed($, accountId, state => ({ ...state, busy: false, note: error })),
}

// The views.

const noteLine = (note: string, h: Html.H<Message>) =>
  note === ''
    ? null
    : h.p
        .class(`m-0 px-4 py-2 text-[13px] break-words ${TYPE.danger}`)
        .attr('role', 'alert')
        .children(note)

/** The account's switch, on its page of the settings. */
export const carrierSwitch = (
  model: Model,
  account: Model['accounts'][number],
  h: Html.H<Message>,
) => {
  if (!carrierTextsOn(model, account)) {
    return null
  }
  const state = model.carrierTexts[account.id]
  const on = state?.on === true
  const rcsOff = model.faces.some(
    face => face.closed === 'RcsOff' && face.id.startsWith(`${account.id}:`),
  )
  return settingsGroup(
    {
      key: 'carrier',
      hint: on
        ? t(
            'Your carrier may charge for each one. Turned off, no new one is sent from here; one that already waits for your phone still goes.',
          )
        : rcsOff
          ? t(
              'Off, and RCS is off on your phone or not connected yet: this app sends nothing for now. Turn RCS on in Google Messages on the phone. Your carrier may charge for SMS and MMS.',
            )
          : t(
              'Off: this app sends by RCS only. Your carrier may charge for SMS and MMS. If your phone is set to resend failed RCS messages as text, turn that off there too.',
            ),
    },
    [
      switchRow(
        null,
        t('Allow SMS and MMS'),
        '',
        on,
        Message.ClickedCarrierTexts({ accountId: account.id, on: !on }),
        h,
      ),
      noteLine(state?.note ?? '', h),
    ],
    h,
  )
}

/**
 * What stands in the composer's place in a chat nothing can be written in:
 * why, and where the person can change that, the button that does.
 */
export const closedBar = (model: Model, chatId: string, h: Html.H<Message>) => {
  const closed = closedChat(model, chatId)
  if (closed === undefined) {
    return null
  }
  const accountId = accountIdOf(model, chatId)
  const state = model.carrierTexts[accountId]
  return h.div
    .class(
      'tg-closed-chat flex min-w-0 flex-1 flex-wrap items-center justify-center gap-x-3 gap-y-1 px-4 py-2 text-center text-[14px] text-tg-muted',
    )
    .attrs({ role: 'note' })
    .children(
      closed === 'NoReplies'
        ? t('This sender takes no answers')
        : h.span.children(
            closed === 'RcsOff'
              ? t(
                  'RCS is off on your phone or not connected yet, so this chat would go by SMS or MMS. Your carrier may charge for each message. Turn RCS on in Google Messages on the phone, or allow SMS and MMS here.',
                )
              : t(
                  'This chat goes by SMS or MMS, which is off. Your carrier may charge for each message.',
                ),
          ),
      closed === 'NoReplies'
        ? null
        : h.button
            .class(
              'cursor-pointer rounded-tg-button border-0 bg-transparent px-2 py-1 text-[15px] font-semibold text-tg-primary hover:bg-tg-hover disabled:opacity-50',
            )
            .attrs({ type: 'button' })
            .disabled(state?.busy === true)
            .on('click', Message.ClickedCarrierTexts({ accountId, on: true }))
            .children(t('Allow SMS and MMS')),
      closed === 'NoReplies' ? null : noteLine(state?.note ?? '', h),
    )
}
