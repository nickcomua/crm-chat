/**
 * "Me" on top of Contacts (docs/plans/own-accounts.md): the person's own
 * name, photo and note, and every number and username of the accounts logged
 * in here, each a tap to copy. The card can be copied or shared as text, and
 * sent as a contact, with a choice of what goes in it. What it has is in
 * `myCard.ts`.
 */
import * as Effect from 'effect/Effect'
import * as Option from 'effect/Option'
import * as Schema from 'effect/Schema'
import { Command, type Component, type View } from 'effect/ui'
import type { Html } from 'effect/ui/html'

import { accountAvatar, photoOf } from './accountManager'
import {
  type ContactDraft,
  DraftEdit,
  type Giving,
  ME,
  MineEvent,
  SharedEvent,
} from './addressBookState'
import { markFor } from './chatFace'
import * as Commands from './commands'
import { cutLabel } from './contactParts'
import { DIALOG, closeButton } from './dialogParts'
import { shownAccounts } from './duplicates'
import { checkIcon, copyIcon, networkIcon } from './icons'
import type { Model } from './main'
import { Message } from './message'
import {
  type MyAccount,
  type MyValue,
  NAME,
  cardFile,
  cardMessage,
  cardText,
  chosenAccount,
  givesAnything,
  myAccounts,
  myName,
  myOthers,
  ownPhotoKey,
} from './myCard'
import { networkName } from './networks'
import { emojiText } from './richText'
import { SHAPE, TYPE, settingsGroup } from './settingsParts'
import { sendCard } from './shareIn'
import { ShareText, sharesOut } from './shareOut'
import { desktopFailure, saveText } from './telegram'
import { PRESS_WHOLE } from './whoButton'
import { english, t, tCount } from './words'

type H = Html.H<Message>
type Step = Component.Step<Model, Message, never>

const mine = (event: MineEvent): Message =>
  Message.ContactShared({ event: SharedEvent.Mine({ event }) })

export const SaveCardFile = Command.make(
  'SaveCardFile',
  { args: { text: Schema.String, name: Schema.String } },
  ({ text, name }) =>
    Effect.tryPromise(() => saveText(text, name, 'text/vcard')).pipe(
      Effect.match({
        onSuccess: where => Message.SavedToDevice({ where }),
        onFailure: error =>
          Message.FailedAction({ error: desktopFailure(error.cause) }),
      }),
    ),
)

const evolveGiving = ($: Step, giving: Option.Option<Giving>): Step =>
  $.evolve({ addressBook: people => ({ ...people, giving }) })

/** What is done with the card. */
export const mineUpdate = ($: Step, event: MineEvent): Step => {
  const { model } = $
  if (event._tag === 'Opened') {
    return evolveGiving($, Option.some({ as: event.as, off: [] }))
  }
  const giving = Option.getOrUndefined(model.addressBook.giving)
  if (giving === undefined) {
    return $
  }
  const { off } = giving
  if (event._tag === 'Toggled') {
    return evolveGiving(
      $,
      Option.some({
        ...giving,
        off: off.includes(event.key)
          ? off.filter(key => key !== event.key)
          : [...off, event.key],
      }),
    )
  }
  const closed = evolveGiving($, Option.none())
  if (event._tag === 'Closed' || !givesAnything(model, off)) {
    return event._tag === 'Closed' ? closed : $
  }
  switch (event._tag) {
    case 'Copied':
      return closed.run(Commands.CopyText.make({ text: cardText(model, off) }))
    case 'Shared':
      return closed.run(ShareText.make({ text: cardText(model, off) }))
    case 'Saved':
      return closed.run(
        SaveCardFile.make({
          text: cardFile(model, off),
          name: `${(off.includes(NAME) ? '' : myName(model)).replace(/[\\/:*?"<>|]/gu, '_') || 'contact'}.vcf`,
        }),
      )
    case 'Sent':
      return sendCard(closed, cardMessage(model, off), cardText(model, off))
  }
}

// Views

/** Whose photo stands for them: the chosen account's, else the first. */
const myFace = (model: Model, size: string, h: H) => {
  const accounts = shownAccounts(model)
  const photo = [chosenAccount(model), ...accounts]
    .flatMap(account => (account === undefined ? [] : photoOf(model, account)))
    .find(url => url !== undefined)
  return h.span
    .class(
      `flex ${size} shrink-0 items-center justify-center overflow-hidden rounded-tg-avatar bg-tg-primary font-medium text-tg-primary-text`,
    )
    .attr('aria-hidden', 'true')
    .children(
      photo === undefined
        ? markFor(myName(model))
        : h.img
            .class('block size-full object-cover')
            .attrs({ src: photo, alt: '', draggable: 'false' }),
    )
}

/** The first row of Contacts. */
export const myRow = (model: Model, chosen: boolean, h: H) => {
  const count = shownAccounts(model).length
  return h.button
    .class(
      `contact-row tg-me flex min-h-[4.5rem] w-full cursor-pointer items-center gap-3 rounded-tg-row border-0 px-3 py-2 text-left focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-tg-primary ${PRESS_WHOLE} ${
        chosen
          ? 'bg-transparent text-tg-text hover:bg-tg-hover md:bg-tg-selected md:text-tg-selected-text md:hover:bg-tg-selected'
          : 'bg-transparent text-tg-text hover:bg-tg-hover'
      }`,
    )
    .attrs({
      type: 'button',
      'aria-label': t('Me, {name}', { name: myName(model) }),
      ...(chosen ? { 'aria-current': 'true' } : {}),
    })
    .on('click', Message.OpenedContact({ who: ME }))
    .children(
      myFace(
        model,
        // Its own colour is the chosen row's.
        `size-13 text-[1.25rem] ${chosen ? 'md:bg-tg-selected-badge md:text-tg-selected-badge-text' : ''}`,
        h,
      ),
      h.span
        .class('min-w-0 flex-1')
        .children(
          h.span
            .class('block truncate text-[16px] leading-6 font-medium')
            .children(...emojiText(myName(model), h)),
          h.span
            .class('block truncate text-[14px] leading-5 opacity-70')
            .children(
              `${t('Me')} · ${tCount(count, '{count} account', '{count} accounts')}`,
            ),
        ),
    )
}

const KINDS = {
  username: english('Username'),
  number: english('Phone number'),
  address: english('Address'),
} as const satisfies Readonly<Record<MyValue['kind'], string>>

const valueRow = ({ key, kind, value }: MyValue, h: H) =>
  h.button
    .key(key)
    .class(
      `flex min-h-12 w-full cursor-pointer items-center gap-3 border-0 bg-transparent py-1.5 pr-4 pl-[4.25rem] text-left text-tg-text hover:bg-tg-hover ${PRESS_WHOLE}`,
    )
    .attrs({ type: 'button', 'aria-label': t('Copy {value}', { value }) })
    .on('click', Message.ClickedCopyValue({ value }))
    .children(
      h.span
        .class('min-w-0 flex-1')
        .children(
          h.span
            .class(`block ${TYPE.row} [overflow-wrap:anywhere]`)
            .children(value),
          h.span.class(`block ${TYPE.detail}`).children(t(KINDS[kind])),
        ),
      h.span
        .class(`flex shrink-0 ${TYPE.accent}`)
        .attr('aria-hidden', 'true')
        .children(copyIcon(h)),
    )

const accountPart = (
  model: Model,
  { account, label, values }: MyAccount,
  h: H,
) => {
  const network = networkName[account.network]
  // Without a value under it only the label says which one it is.
  const title = values.length === 0 && label !== network ? label : account.title
  return h.li
    .key(account.id)
    .class('flex flex-col py-1.5')
    .attr('aria-label', label === network ? network : `${network} ${label}`)
    .children(
      h.div.class('flex min-h-12 items-center gap-3 px-4').children(
        h.span.class('relative flex shrink-0').children(
          accountAvatar(model, account, h, 'size-10 text-[16px]'),
          h.span
            .class(
              'absolute -right-1 -bottom-1 flex size-5 items-center justify-center rounded-tg-round bg-tg-panel text-tg-text',
            )
            .attr('aria-hidden', 'true')
            .children(networkIcon(h, account.network, 'size-3.5')),
        ),
        h.span
          .class('min-w-0 flex-1')
          .children(
            h.span
              .class('block truncate text-[16px] leading-6 font-medium')
              .children(...emojiText(title, h)),
            h.span.class(`block truncate ${TYPE.detail}`).children(network),
          ),
      ),
      ...(values.length === 0
        ? [
            h.p
              .key('none')
              .class(`m-0 py-1 pr-4 pl-[4.25rem] ${TYPE.hint}`)
              .children(
                t('{network} tells no username and no number.', { network }),
              ),
          ]
        : values.map(value => valueRow(value, h))),
    )
}

/** What the page of "Me" has under its name. */
export const myDetails = (model: Model, h: H) => {
  const others = myOthers(model)
  return [
    settingsGroup(
      {
        key: 'my-accounts',
        title: t('My accounts'),
        plain: true,
        list: t('My accounts'),
        hint: t('Tap a username or a number to copy it.'),
      },
      myAccounts(model).map(one => accountPart(model, one, h)),
      h,
    ),
    others.length === 0
      ? null
      : settingsGroup(
          {
            key: 'my-others',
            title: t('Kept from your own contact'),
            plain: true,
          },
          others.map(value => valueRow(value, h)),
          h,
        ),
  ]
}

export { myFace }

/** The two ways to give the card away. */
export const askGiving = (as: Giving['as']): Message =>
  mine(MineEvent.Opened({ as }))

/** Whose photo stands for "Me", where there is a choice. */
export const myPhotoChoice = (model: Model, draft: ContactDraft, h: H) => {
  const withPhoto = myAccounts(model).filter(
    ({ account }) => photoOf(model, account) !== undefined,
  )
  const first = withPhoto[0]
  if (first === undefined || withPhoto.length < 2) {
    return null
  }
  const chosen =
    withPhoto.find(({ account }) => ownPhotoKey(account.id) === draft.photo) ??
    (draft.photo === ''
      ? first
      : (withPhoto.find(
          ({ account }) => account.id === chosenAccount(model)?.id,
        ) ?? first))
  return h.div
    .key('photo')
    .class('flex flex-wrap justify-center gap-2')
    .attrs({ role: 'radiogroup', 'aria-label': t('Photo') })
    .children(
      ...withPhoto.map(({ account, label }) => {
        const on = account.id === chosen.account.id
        const network = networkName[account.network]
        return photoPick(
          {
            key: ownPhotoKey(account.id),
            on,
            label,
            said: label === network ? network : `${network} ${label}`,
            face: accountAvatar(model, account, h, 'size-14 text-[1.3rem]'),
            sign: networkIcon(h, account.network, 'size-4 shrink-0'),
          },
          h,
        )
      }),
    )
}

/** One photo to choose, with the name of the account it is from under it. */
export const photoPick = (
  pick: {
    readonly key: string
    readonly on: boolean
    readonly label: string
    readonly said: string
    readonly face: View.Input<Message>
    readonly sign: View.Input<Message>
  },
  h: H,
) =>
  h.button
    .key(pick.key)
    .class(
      `flex w-28 cursor-pointer flex-col items-center gap-1 rounded-tg-well border-0 bg-transparent p-1 ${TYPE.detail} ${PRESS_WHOLE}`,
    )
    .attrs({
      type: 'button',
      role: 'radio',
      'aria-checked': pick.on ? 'true' : 'false',
      'aria-label': t('Photo from {network}', { network: pick.said }),
    })
    .on(
      'click',
      Message.EditedContact({ edit: DraftEdit.Photo({ photo: pick.key }) }),
    )
    .children(
      h.span
        .class(
          `flex rounded-tg-avatar outline-offset-2 ${pick.on ? 'outline-2 outline-tg-primary' : ''}`,
        )
        .children(pick.face),
      h.span
        .class('flex max-w-full items-center gap-1')
        .children(pick.sign, cutLabel(pick.label, h)),
    )

const tick = (
  row: {
    readonly key: string
    readonly value: string
    readonly detail: string
    readonly on: boolean
  },
  h: H,
) =>
  h.button
    .key(row.key)
    .class(
      `flex min-h-12 w-full cursor-pointer items-center gap-3 border-0 bg-transparent px-4 py-1.5 text-left text-tg-text hover:bg-tg-hover ${PRESS_WHOLE}`,
    )
    .attrs({
      type: 'button',
      role: 'checkbox',
      'aria-checked': row.on ? 'true' : 'false',
      'aria-label': `${row.value}, ${row.detail}`,
    })
    .on('click', mine(MineEvent.Toggled({ key: row.key })))
    .children(
      h.span
        .class(
          `flex size-[1.35rem] shrink-0 items-center justify-center rounded-tg-tick border-2 ${
            row.on
              ? 'border-tg-primary bg-tg-primary text-tg-primary-text'
              : 'border-tg-muted text-transparent'
          }`,
        )
        .children(checkIcon(h)),
      h.span
        .class('min-w-0 flex-1')
        .children(
          h.span
            .class(`block ${TYPE.row} [overflow-wrap:anywhere]`)
            .children(...emojiText(row.value, h)),
          h.span
            .class(`block truncate ${TYPE.detail}`)
            .children(...emojiText(row.detail, h)),
        ),
    )

/** What goes in the card, and where it goes. */
export const givingDialog = (model: Model, h: H) => {
  const giving = Option.getOrUndefined(model.addressBook.giving)
  if (giving === undefined) {
    return null
  }
  const { as, off } = giving
  const title = as === 'Text' ? t('Copy or share') : t('Send as contact card')
  const name = myName(model)
  const none = !givesAnything(model, off)
  const row = (value: MyValue, detail: string) =>
    tick(
      {
        key: value.key,
        value: value.value,
        detail,
        on: !off.includes(value.key),
      },
      h,
    )
  const action = (label: string, event: MineEvent) =>
    h.button
      .key(label)
      .class(DIALOG.button)
      .attrs({ type: 'button' })
      .disabled(none)
      .on('click', mine(event))
      .children(label)
  return h.div
    .key('giving')
    .class(DIALOG.backdrop)
    .children(
      h.div
        .class(`${DIALOG.form} gap-3`)
        .attrs({ role: 'dialog', 'aria-modal': 'true', 'aria-label': title })
        .children(
          h.div
            .class(DIALOG.head)
            .children(
              h.h2.class(DIALOG.title).children(title),
              closeButton(t('Close'), mine(MineEvent.Closed()), h),
            ),
          h.p
            .class(`m-0 ${TYPE.hint}`)
            .children(
              as === 'Text'
                ? t('Only what is ticked goes in.')
                : t(
                    'Only what is ticked goes in. Usernames go as text beside the contact.',
                  ),
            ),
          h.div
            .class(`-mx-4 flex flex-col ${SHAPE.ground}`)
            .attrs({ role: 'group', 'aria-label': t('What goes in') })
            .children(
              name === ''
                ? null
                : tick(
                    {
                      key: NAME,
                      value: name,
                      detail: t('Name'),
                      on: !off.includes(NAME),
                    },
                    h,
                  ),
              ...myAccounts(model).flatMap(({ account, values }) => {
                const network = networkName[account.network]
                return values.map(value =>
                  row(
                    value,
                    account.title === name || account.title === value.value
                      ? network
                      : `${network} · ${account.title}`,
                  ),
                )
              }),
              ...myOthers(model).map(value => row(value, t(KINDS[value.kind]))),
            ),
          h.div
            .class(DIALOG.actions)
            .children(
              as === 'Text' && !sharesOut()
                ? null
                : as === 'Text'
                  ? action(t('Share…'), MineEvent.Shared())
                  : action(t('Save as a file'), MineEvent.Saved()),
              as === 'Text'
                ? action(t('Copy'), MineEvent.Copied())
                : action(t('Send in a chat…'), MineEvent.Sent()),
            ),
        ),
    )
}
