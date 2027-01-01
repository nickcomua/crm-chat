/**
 * New messages as the desktop's own notifications, and how many wait on the
 * app's icon, in the Linux app and for every network
 * (desktop/src/notifying.rs). A click opens the chat.
 *
 * None for a muted or snoozed chat, for the chat that is open in the window
 * the person is at, for a second account in the same chat (each message once,
 * whichever of them has it first: ones.ts), for what one of one's own
 * accounts wrote, or for what came
 * while the app was not running: those the chat list shows. The shell shows
 * none once it is quitting.
 */
import * as Effect from 'effect/Effect'
import * as Option from 'effect/Option'
import * as Schema from 'effect/Schema'
import * as Stream from 'effect/Stream'
import { Command, type Component, Subscription } from 'effect/ui'

import { type ChatLine, type StoredFace, fileKey } from './chatFace'
import { contactNameOf, photoChatOf, senderIn } from './contactBook'
import { isExtra } from './duplicates'
import type { ChatKind } from './generated/core'
import { type Model, storeSettings } from './main'
import { Message } from './message'
import { accountOfChat } from './networks'
import { chatsOfOne, ownSide } from './oneIndex'
import { ownWriter } from './oneIndex'
import {
  chosenChat,
  forAllOf,
  isRowSnoozed,
  isSameChat,
  nameOfOne,
  oneRowForAll,
  rowOf,
} from './ones'
import { previewText } from './overlays'
import { roundLetter, roundPicture } from './shareIn'
import { askTalk, mayNotify } from './shownChat'
import { invoke } from './telegram'
import { t } from './words'

type Step = Component.Step<Model, Message, never>

/** A message older than this was sent while the app was away. */
const FRESH_MS = 60_000

/** The longest text a notification gets; the desktop shows less. */
const TEXT_MOST = 300

/** Whether the app shows its own notifications: the desktop's, unless the
 *  person turned them off. */
const notifies = (model: Model): boolean =>
  Option.isSome(model.later.desktop) &&
  !model.fixturePreview &&
  model.settings.notices !== false

type Told = {
  readonly date: number
  readonly text: string
  /** The accounts it came to. */
  readonly by: ReadonlyArray<string>
}

/**
 * Whether a message was told of already, as another own account had it: the
 * same words of the same second, once for each time this account has them.
 * And what is known after it.
 */
export const toldBefore = (
  told: ReadonlyArray<Told>,
  { date, text }: Pick<Told, 'date' | 'text'>,
  accountId: string,
): { readonly before: boolean; readonly told: ReadonlyArray<Told> } => {
  const at = told.findIndex(
    one =>
      one.date === date && one.text === text && !one.by.includes(accountId),
  )
  return at < 0
    ? { before: false, told: [...told, { date, text, by: [accountId] }] }
    : {
        before: true,
        told: told.map((one, index) =>
          index === at ? { ...one, by: [...one.by, accountId] } : one,
        ),
      }
}

/** As many of a chat's last messages as another account may lag behind. */
const TOLD_MOST = 50

// By a chat's name for all the accounts in it.
const toldOf = new Map<string, ReadonlyArray<Told>>()

/** Whether another own account's notification says it already. */
const isTold = (
  one: string,
  accountId: string,
  date: number,
  text: string,
): boolean => {
  const { before, told } = toldBefore(
    toldOf.get(one) ?? [],
    { date, text },
    accountId,
  )
  toldOf.set(one, told.slice(-TOLD_MOST))
  return before
}

type Face = { readonly photo: string; readonly kind: ChatKind }

/** The round picture of a notification; "" for none. */
const pictureOf = async (
  title: string,
  face: Face | undefined,
): Promise<string> =>
  face === undefined
    ? ''
    : (await roundPicture(face.photo)) || roundLetter(title, face.kind)

/** What the chat list shows for the chat, as far as it is loaded. */
export const faceOf = (model: Model, chatId: string): Face | undefined => {
  const account = accountOfChat(model.accounts, chatId)
  const chat = account?.chats.find(({ id }) => id === chatId)
  if (chat === undefined || model.settings.streamer) {
    return undefined
  }
  const photoOf = photoChatOf(model, chatId)
  const face = model.faces.find(({ id }) => id === photoOf)
  const owner = accountOfChat(model.accounts, photoOf)?.id
  const loaded =
    owner === undefined || face?.photo === undefined
      ? undefined
      : model.files[fileKey(owner, face.photo)]
  return {
    kind: chat.kind,
    photo:
      loaded === undefined || loaded === '' || loaded === 'failed'
        ? face?.mini === undefined
          ? ''
          : `data:image/jpeg;base64,${face.mini}`
        : loaded,
  }
}

export const NotifyNew = Command.make(
  'NotifyNew',
  {
    args: {
      chatId: Schema.String,
      title: Schema.String,
      text: Schema.String,
      // Unix seconds; 0 when the network does not say.
      date: Schema.Number,
      // The chat is open on the page.
      open: Schema.Boolean,
      // Its photo, "" for its letter; none where the page hides who it is.
      face: Schema.optional(
        Schema.Struct({
          photo: Schema.String,
          kind: Schema.Literals(['Dialog', 'Group', 'Channel', 'Saved']),
        }),
      ),
      // Several own accounts are in the chat: its name for all of them, and
      // the one it came to.
      one: Schema.optional(
        Schema.Struct({ name: Schema.String, accountId: Schema.String }),
      ),
      // Of somebody who may never have been answered: the network whose
      // history says so first (shownChat.ts).
      ask: Schema.optional(
        Schema.Struct({ network: Schema.String, account: Schema.String }),
      ),
    },
  },
  ({ chatId, title, text, date, open, face, one, ask }) =>
    Effect.suspend(() =>
      (one !== undefined && isTold(one.name, one.accountId, date, text)) ||
      (open && document.visibilityState === 'visible' && document.hasFocus()) ||
      (date > 0 && Date.now() - date * 1_000 > FRESH_MS)
        ? Effect.void
        : (ask === undefined
            ? Effect.succeed(undefined)
            : askTalk({ ...ask, chat: chatId, date }).pipe(
                Effect.timeoutOption('8 seconds'),
                Effect.map(Option.getOrUndefined),
              )
          ).pipe(
            // Not known: better one too many than one lost.
            Effect.flatMap(found =>
              found?.talk === 'unanswered' || found?.talk === 'service'
                ? Effect.void
                : Effect.ignore(
                    Effect.tryPromise(async () =>
                      invoke('desktop_notify', {
                        chatId,
                        title,
                        line: text,
                        picture: await pictureOf(title, face),
                      }),
                    ),
                  ),
            ),
          ),
    ).pipe(Effect.as(Message.CompletedQuietly())),
)

/** A chat read or opened: its notification comes down. */
export const CloseNotice = Command.make(
  'CloseNotice',
  { args: { chatId: Schema.String } },
  ({ chatId }) =>
    Effect.tryPromise(() => invoke('desktop_close_notice', { chatId })).pipe(
      Effect.ignore,
      Effect.as(Message.CompletedQuietly()),
    ),
)

const quiet = (model: Model, face: StoredFace | undefined): boolean =>
  face?.muted === true || (face !== undefined && isRowSnoozed(model, face.id))

const chatIn = (model: Model, accountId: string, chatId: string) =>
  model.accounts
    .find(account => account.id === accountId)
    ?.chats.find(chat => chat.id === chatId)

/** What the notification of a message says; undefined for none. */
export const noticeOf = (
  model: Model,
  accountId: string,
  chatId: string,
  line: ChatLine,
):
  | { readonly title: string; readonly text: string; readonly date: number }
  | undefined => {
  const chat = chatIn(model, accountId, chatId)
  const face = model.faces.find(known => known.id === chatId)
  if (
    !notifies(model) ||
    line.mine ||
    line.scheduled !== undefined ||
    chat === undefined ||
    chat.kind === 'Saved' ||
    // One's own accounts, writing to each other or in a group.
    ownSide(model, chatId) !== undefined ||
    ownWriter(model, chatId, line.sender?.id) !== undefined ||
    quiet(model, face) ||
    mayNotify(model, chatId, line) === false ||
    isExtra(model, accountId)
  ) {
    return undefined
  }
  const said = previewText(line)
  const by = chat.kind === 'Group' ? senderIn(model, chatId, line.sender) : ''
  return {
    title: contactNameOf(model, chatId) ?? chat.title,
    // Hidden from screen captures, it does not say itself beside the app.
    text: model.settings.streamer
      ? t('New message')
      : `${by === '' ? '' : `${by}: `}${said}`.slice(0, TEXT_MOST),
    date: line.date ?? 0,
  }
}

/** A message arrived. */
export const arrived = (
  $: Step,
  accountId: string,
  chatId: string,
  line: ChatLine,
): Step => {
  const { model } = $
  const notice = noticeOf(model, accountId, chatId, line)
  const name =
    chatsOfOne(model, chatId).length > 1 ? nameOfOne(model, chatId) : undefined
  const chosen = chosenChat(model, chatId)
  const shown = faceOf(model, chosen)
  return notice === undefined
    ? $
    : $.run(
        NotifyNew.make({
          // One notification, which opens the account the chat is written as.
          chatId: chosen,
          ...notice,
          ...(shown === undefined ? {} : { face: shown }),
          ...(name === undefined ? {} : { one: { name, accountId } }),
          // Behind the lock nobody sees it.
          open:
            !model.appLock.locked &&
            Option.exists(model.maybeOpenChatId, open =>
              isSameChat(model, chatId, open),
            ),
          ...(mayNotify(model, chatId, line) === 'ask'
            ? {
                ask: {
                  network: accountOfChat(model.accounts, chatId)?.network ?? '',
                  account: accountId,
                },
              }
            : {}),
        }),
      )
}

/** A chat has nothing unread any more, here or on another device. */
export const seen = ($: Step, chatId: string): Step =>
  notifies($.model)
    ? forAllOf($, chatId, (step, id) =>
        step.run(CloseNotice.make({ chatId: id })),
      )
    : $

/** The handler of the setting. */
export const noticeUpdates = {
  ToggledNotices: ($: Step): Step =>
    storeSettings($, {
      ...$.model.settings,
      notices: $.model.settings.notices === false,
    }),
}

/** How many messages wait in the chats that notify, for the icon. */
export const waiting = (model: Model): number => {
  // The same chat of several own accounts counts once.
  const shown = oneRowForAll(
    model,
    model.accounts.flatMap(account =>
      isExtra(model, account.id) ? [] : account.chats,
    ),
  )
  return shown.reduce((sum, { id }) => {
    const { unread, markedUnread, muted } = rowOf(model, id)
    return muted === true || isRowSnoozed(model, id)
      ? sum
      : sum + (unread > 0 ? unread : markedUnread === true ? 1 : 0)
  }, 0)
}

/** Tells the shell the count, each time it changes. */
export const noticeSubscriptions = (model: Model) => {
  if (Option.isNone(model.later.desktop) || model.fixturePreview) {
    return []
  }
  const count = waiting(model)
  return [
    Subscription.make('waiting-count', String(count), () =>
      Stream.fromEffect(
        Effect.tryPromise(() => invoke('desktop_waiting', { count })).pipe(
          Effect.ignore,
          Effect.as(Message.CompletedQuietly()),
        ),
      ),
    ),
  ]
}
