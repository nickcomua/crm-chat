import * as Effect from 'effect/Effect'
import * as Option from 'effect/Option'
import * as Schema from 'effect/Schema'
import { Command, type Component } from 'effect/ui'
import type { Html } from 'effect/ui/html'

/**
 * "Mute", the one entry about a chat's notifications in every menu. Where
 * the network only turns them off and on, there or anywhere, it does that.
 * Where a mute can end by itself (`muteFor`), or the network keeps which messages a chat tells of
 * (`noticeLevels`), it opens what there is to choose: in place in a row's
 * menu, which scrolls, and beside the header's menu.
 */
import { faceFor } from './chatFace'
import { bellIcon, bellOffIcon } from './icons'
import type { Model } from './main'
import { MENU, MENU_ITEM, SUBMENU, menuLabel, menuValue } from './menuParts'
import { Message } from './message'
import { accountOfChat, canInChat } from './networks'
import { forAllOf, rowOf } from './ones'
import { shownFace } from './readHere'
import { accountCall, desktopFailure } from './telegram'
import { t } from './words'

type Step = Component.Step<Model, Message, never>

const HOUR = 3600

/** Turns a chat's notifications off for so many seconds. */
export const MuteFor = Command.make(
  'MuteFor',
  {
    args: {
      accountId: Schema.String,
      chatId: Schema.String,
      seconds: Schema.Number,
      /** It was muted before: refused, it stays so. */
      was: Schema.Boolean,
    },
  },
  ({ accountId, chatId, seconds, was }) =>
    Effect.tryPromise(() =>
      accountCall(accountId, 'mute_for', { chatId, seconds }),
    ).pipe(
      Effect.match({
        onSuccess: () => Message.CompletedQuietly(),
        onFailure: failure => {
          const error = desktopFailure(failure.cause)
          return was
            ? Message.FailedAction({ error })
            : Message.FailedChangeChat({ chatId, change: 'Mute', error })
        },
      }),
    ),
)

/** Shown muted at once, for each own account in the chat; the network says
 *  when it is over. */
export const mutedFor = ($: Step, chatId: string, seconds: number): Step =>
  forAllOf($, chatId, (step, id) => muteOne(step, id, seconds))

const muteOne = ($: Step, chatId: string, seconds: number): Step => {
  const { model } = $
  const was = shownFace(model, chatId).muted === true
  const next = $.evolve({
    chatMenu: Option.none(),
    headerMenuOpen: false,
    muteMenuOpen: false,
    faces: faces =>
      faces.map(face => (face.id === chatId ? { ...face, muted: true } : face)),
  })
  const accountId = accountOfChat(model.accounts, chatId)?.id
  return model.fixturePreview || accountId === undefined
    ? next
    : next.run(MuteFor.make({ accountId, chatId, seconds, was }))
}

/** The menus' entry; `beside`: what it opens stands beside the menu. */
export const muteItem = (
  model: Model,
  chatId: string,
  beside: boolean,
  h: Html.H<Message>,
) => {
  if (!canInChat(model, chatId, 'mute')) {
    return null
  }
  const muted = rowOf(model, chatId).muted === true
  const forTime =
    canInChat(model, chatId, 'muteFor') &&
    faceFor(model.faces, chatId).muteForGood !== true
  const levels = canInChat(model, chatId, 'noticeLevels')
  const item = (label: string, message: Message) =>
    h.button
      .key(label)
      .class(MENU_ITEM)
      .attrs({ type: 'button', role: 'menuitem' })
      .on('click', message)
  if (!forTime && !levels) {
    const label = muted ? t('Unmute') : t('Mute')
    return item(
      label,
      Message.ClickedMuteChat({ chatId, muted: !muted }),
    ).children(...menuLabel(muted ? bellIcon(h) : bellOffIcon(h), label, h))
  }
  const entry = (label: string, message: Message) =>
    item(label, message).children(label)
  const open = model.muteMenuOpen
  return h.div
    .key('mute')
    .class('relative')
    .children(
      h.button
        .key('open')
        .class(MENU_ITEM)
        .attrs({
          type: 'button',
          role: 'menuitem',
          'aria-label': t('Mute'),
          'aria-haspopup': 'menu',
          'aria-expanded': open ? 'true' : 'false',
          ...(muted ? { 'aria-description': t('Muted') } : {}),
        })
        .on('click', Message.ClickedMuteMenu())
        .children(
          ...menuLabel(bellOffIcon(h), t('Mute'), h),
          muted ? menuValue(t('Muted'), h) : null,
        ),
      open
        ? h.div
            // In place, the words stand under the entry's own.
            .class(beside ? `${MENU} ${SUBMENU}` : 'pl-[2.35rem]')
            .attrs({ role: beside ? 'menu' : 'group', 'aria-label': t('Mute') })
            .children(
              muted
                ? entry(
                    t('Unmute'),
                    Message.ClickedMuteChat({ chatId, muted: false }),
                  )
                : null,
              forTime
                ? entry(
                    t('For an hour'),
                    Message.ChoseMuteFor({ chatId, seconds: HOUR }),
                  )
                : null,
              forTime
                ? entry(t('Until…'), Message.ClickedMuteUntil({ chatId }))
                : null,
              entry(
                t('Until unmuted'),
                Message.ClickedMuteChat({ chatId, muted: true }),
              ),
              levels
                ? entry(t('Sounds'), Message.OpenedNotices({ chatId }))
                : null,
            )
        : null,
    )
}
