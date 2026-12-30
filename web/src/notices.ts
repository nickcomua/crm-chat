/**
 * New messages as the desktop's own notifications, and how many wait on the
 * app's icon, in the Linux app and for every network
 * (desktop/src/notifying.rs). A click opens the chat.
 *
 * None for a muted or snoozed chat, for the chat that is open in the window
 * the person is at, for a second account in the same chat, or for what came
 * while the app was not running: those the chat list shows. The shell shows
 * none once it is quitting.
 */
import * as Effect from 'effect/Effect'
import * as Option from 'effect/Option'
import * as Schema from 'effect/Schema'
import * as Stream from 'effect/Stream'
import { Command, type Component, Subscription } from 'effect/ui'

import type { ChatLine, StoredFace } from './chatFace'
import { contactNameOf, senderIn } from './contactBook'
import { isExtra } from './duplicates'
import { isSnoozed } from './later'
import { type Model, storeSettings } from './main'
import { Message } from './message'
import { accountOfChat } from './networks'
import { previewText } from './overlays'
import { askTalk, countedFace, mayNotify } from './shownChat'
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
      // Of somebody who may never have been answered: the network whose
      // history says so first (shownChat.ts).
      ask: Schema.optional(
        Schema.Struct({ network: Schema.String, account: Schema.String }),
      ),
    },
  },
  ({ chatId, title, text, date, open, ask }) =>
    Effect.suspend(() =>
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
                    Effect.tryPromise(() =>
                      invoke('desktop_notify', { chatId, title, line: text }),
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
  face?.muted === true || (face !== undefined && isSnoozed(model, face.id))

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
  const notice = noticeOf($.model, accountId, chatId, line)
  return notice === undefined
    ? $
    : $.run(
        NotifyNew.make({
          chatId,
          ...notice,
          // Behind the lock nobody sees it.
          open:
            !$.model.appLock.locked &&
            Option.contains($.model.maybeOpenChatId, chatId),
          ...(mayNotify($.model, chatId, line) === 'ask'
            ? {
                ask: {
                  network:
                    accountOfChat($.model.accounts, chatId)?.network ?? '',
                  account: accountId,
                },
              }
            : {}),
        }),
      )
}

/** A chat has nothing unread any more, here or on another device. */
export const seen = ($: Step, chatId: string): Step =>
  notifies($.model) ? $.run(CloseNotice.make({ chatId })) : $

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
  const shown = new Set(
    model.accounts.flatMap(account =>
      isExtra(model, account.id) ? [] : account.chats.map(chat => chat.id),
    ),
  )
  return model.faces.reduce((sum, face) => {
    const { unread, markedUnread } = countedFace(model, face)
    return !shown.has(face.id) || quiet(model, face)
      ? sum
      : sum + (unread > 0 ? unread : markedUnread ? 1 : 0)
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
