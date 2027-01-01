/**
 * Android only: chats in the phone's own share menu, for sharing to one in a
 * single tap (ShareTargets.kt), and the setting for which: the recent ones,
 * the pinned, chosen ones, or none.
 *
 * Android then has their names and pictures. So none are there while streamer
 * mode is on, or an app lock that hides names; and one that is archived, put
 * off, closed or gone is taken away at once.
 */
import * as Effect from 'effect/Effect'
import * as Option from 'effect/Option'
import * as Schema from 'effect/Schema'
import * as Stream from 'effect/Stream'
import { type Component, Subscription } from 'effect/ui'
import type { Html } from 'effect/ui/html'

import { lockStateOf } from './appLock'
import { type StoredFace, fileKey } from './chatFace'
import { chatFace, pickList, pickSearch, pickable } from './chatPick'
import { contactNameOf } from './contactBook'
import { DIALOG, closeButton } from './dialogParts'
import type { Chat } from './generated/core'
import { closeIcon, upIcon } from './icons'
import { app } from './incoming'
import { isSnoozed } from './later'
import type { Model, Settings } from './main'
import { Message } from './message'
import { chosenChat } from './ones'
import { byOrder } from './overlays'
import { SHAPE, TYPE, pickRow, settingsGroup } from './settingsParts'
import { roundPicture, takesShare } from './shareIn'
import { type ShareChats, ShareMode } from './shareTargetsSchema'
import { english, t } from './words'

type H = Html.H<Message>
type Step = Component.Step<Model, Message, never>
type Of<T extends Message['_tag']> = Extract<Message, { readonly _tag: T }>
type Account = Model['accounts'][number]

/** As many as a share menu has any use for; the phone may take fewer. */
const MOST = 10

const settingOf = (model: Model): ShareChats =>
  model.settings.shareChats ?? { mode: 'Recent', chosen: [] }

/** Whether names of chats may be given to Android now. */
const mayTell = (model: Model): boolean =>
  !model.settings.streamer && !lockStateOf(model.appLock).hides

const mayShow = (
  model: Model,
  chat: Chat,
  face: StoredFace | undefined,
): boolean =>
  face !== undefined &&
  face.archived !== true &&
  !isSnoozed(model, chat.id) &&
  takesShare(model, chat)

/** The chats to be there, first to last. */
export const shareTargets = (
  model: Model,
): ReadonlyArray<{
  readonly account: Account
  readonly chat: Chat
  readonly face: StoredFace
}> => {
  const { mode, chosen } = settingOf(model)
  if (mode === 'Off' || !mayTell(model)) {
    return []
  }
  const faces = new Map(model.faces.map(face => [face.id, face]))
  const all = model.accounts.flatMap(account =>
    account.chats.flatMap(chat => {
      const face = faces.get(chat.id)
      // Once, as the account it is written as (ones.ts).
      return face !== undefined &&
        chosenChat(model, chat.id) === chat.id &&
        mayShow(model, chat, face)
        ? [{ account, chat, face }]
        : []
    }),
  )
  if (mode === 'Chosen') {
    return chosen
      .map(id => chosenChat(model, id))
      .filter((id, at, ids) => ids.indexOf(id) === at)
      .flatMap(id => all.filter(({ chat }) => chat.id === id))
      .slice(0, MOST)
  }
  const order = byOrder(model)
  return (
    mode === 'Pinned'
      ? all
          .filter(({ face }) => face.pinned === true)
          .sort((a, b) => order(a.chat, b.chat))
      : all
          .filter(({ face }) => (face.date ?? 0) > 0)
          .sort((a, b) => (b.face.date ?? 0) - (a.face.date ?? 0))
  ).slice(0, MOST)
}

const Target = Schema.Struct({
  chat: Schema.String,
  title: Schema.String,
  photo: Schema.String,
  // Without a photo it is a letter on a group's colour (ChatFace.kt).
  isGroup: Schema.Boolean,
})

// The order of the recent ones changes with every message: once it is still.
const STILL_MS = 5_000
// Accounts whose chats have not come yet may still bring them.
const LOADING_MS = 30_000
const AGAIN_MS = 60_000

const decodeKey = Schema.decodeEffect(
  Schema.fromJsonString(
    Schema.Struct({
      targets: Schema.Array(Target),
      loading: Schema.Boolean,
    }),
  ),
)

const publish = (key: string) =>
  Effect.gen(function* () {
    // The key is the one made below: another cannot come.
    const { targets, loading } = yield* Effect.orDie(decodeKey(key))
    // What must go goes now.
    if (!loading || targets.length === 0) {
      app('keepShareTargets', JSON.stringify(targets.map(({ chat }) => chat)))
    }
    yield* Effect.sleep(loading ? LOADING_MS : STILL_MS)
    const chats = yield* Effect.promise(() =>
      Promise.all(
        targets.map(async ({ chat, title, photo, isGroup }) => ({
          chat,
          title,
          isGroup,
          picture: await roundPicture(photo),
        })),
      ),
    )
    // Android may take none for a while from an app that is not on screen.
    while (app('setShareTargets', JSON.stringify(chats)) === false) {
      yield* Effect.sleep(AGAIN_MS)
    }
    return Message.CompletedQuietly()
  })

export const shareTargetSubscriptions = (model: Model) => {
  if (!model.androidApp || model.starting || model.fixturePreview) {
    return []
  }
  const targets = shareTargets(model)
  const photoOf = ({ account, face }: (typeof targets)[number]) =>
    face.photo === undefined
      ? undefined
      : { accountId: account.id, fileId: face.photo }
  // A picture nothing has drawn yet is not loaded.
  const unseen = targets.flatMap(target => {
    const photo = photoOf(target)
    return photo === undefined ||
      fileKey(photo.accountId, photo.fileId) in model.files
      ? []
      : [photo]
  })
  const key = JSON.stringify({
    targets: targets.map(target => {
      const photo = photoOf(target)
      const url =
        photo === undefined
          ? undefined
          : model.files[fileKey(photo.accountId, photo.fileId)]
      return {
        chat: target.chat.id,
        title: contactNameOf(model, target.chat.id) ?? target.chat.title,
        photo: url === undefined || url === 'failed' ? '' : url,
        isGroup: target.chat.kind === 'Group' || target.chat.kind === 'Channel',
      }
    }),
    loading:
      targets.length > 0 &&
      model.accounts.some(account => account.chats.length === 0),
  })
  return [
    Subscription.make('share-targets', key, () =>
      Stream.fromEffect(publish(key)),
    ),
    ...(unseen.length === 0
      ? []
      : [
          Subscription.make('share-target-photos', JSON.stringify(unseen), () =>
            Stream.fromIterable(
              unseen.map(photo => Message.ShownAvatar(photo)),
            ),
          ),
        ]),
  ]
}

const change = (
  $: Step,
  storeSettings: ($: Step, settings: Settings) => Step,
  next: Partial<ShareChats>,
): Step =>
  storeSettings($, {
    ...$.model.settings,
    shareChats: { ...settingOf($.model), ...next },
  })

export const shareTargetUpdates = ({
  storeSettings,
}: {
  readonly storeSettings: ($: Step, settings: Settings) => Step
}) => ({
  ChoseShareMode: ($: Step, { mode }: Of<'ChoseShareMode'>): Step => {
    const next = change($, storeSettings, { mode })
    // Nothing is chosen yet: straight to choosing.
    return mode === 'Chosen' && settingOf($.model).chosen.length === 0
      ? next.evolve({ shareChatsQuery: Option.some('') })
      : next
  },
  ToggledShareChat: ($: Step, { chatId }: Of<'ToggledShareChat'>): Step => {
    const { chosen } = settingOf($.model)
    return change($, storeSettings, {
      chosen: chosen.includes(chatId)
        ? chosen.filter(id => id !== chatId)
        : [...chosen, chatId],
    })
  },
  MovedShareChatUp: ($: Step, { chatId }: Of<'MovedShareChatUp'>): Step => {
    // Past the one shown before it: ids of chats that are gone are passed.
    const shown = chosenChats($.model).map(({ chat }) => chat.id)
    const before = shown[shown.indexOf(chatId) - 1]
    return before === undefined
      ? $
      : change($, storeSettings, {
          chosen: settingOf($.model).chosen.flatMap(id =>
            id === chatId ? [] : id === before ? [chatId, before] : [id],
          ),
        })
  },
  OpenedShareChats: ($: Step): Step =>
    $.evolve({ shareChatsQuery: Option.some('') }),
  UpdatedShareChatsQuery: (
    $: Step,
    { value }: Of<'UpdatedShareChatsQuery'>,
  ): Step => $.evolve({ shareChatsQuery: Option.some(value) }),
  ClosedShareChats: ($: Step): Step =>
    $.evolve({ shareChatsQuery: Option.none() }),
})

const MODES: Readonly<Record<ShareMode, string>> = {
  Off: english('Off'),
  Recent: english('Recent'),
  Pinned: english('Pinned'),
  Chosen: english('Chosen'),
}

const isMode = Schema.is(ShareMode)

const chosenChats = (model: Model) => {
  const all = model.accounts.flatMap(account =>
    account.chats.map(chat => ({ account, chat })),
  )
  return settingOf(model).chosen.flatMap(id =>
    all.filter(({ chat }) => chat.id === id),
  )
}

const roundButton =
  'flex size-9 shrink-0 cursor-pointer items-center justify-center rounded-tg-round border-0 bg-transparent p-0 text-tg-muted hover:bg-tg-hover disabled:cursor-default disabled:opacity-30 pointer-coarse:size-11'

/** Settings' rows for it, in the Android app. */
export const shareChatsSetting = (model: Model, h: H) => {
  if (!model.androidApp) {
    return null
  }
  const { mode } = settingOf(model)
  const chosen = mode === 'Chosen' ? chosenChats(model) : []
  return settingsGroup(
    {
      key: 'share-chats',
      hint:
        mode !== 'Off' && !mayTell(model)
          ? t(
              'None are there now: streamer mode or the app lock hides the names of chats.',
            )
          : t(
              'Android and its home screen then have the names and pictures of these chats.',
            ),
    },
    [
      pickRow(
        {
          label: t('Chats in the share menu'),
          value: mode,
          options: ShareMode.literals.map(value => [value, t(MODES[value])]),
        },
        value =>
          Message.ChoseShareMode({ mode: isMode(value) ? value : 'Off' }),
        h,
      ),
      ...chosen.map(({ account, chat }, at) =>
        h.div
          .key(chat.id)
          .class('tg-share-chat flex items-center gap-3 py-1.5 pr-1 pl-4')
          .children(
            ...chatFace(model, account, chat, h),
            h.button
              .class(`${roundButton} ml-auto`)
              .attrs({
                type: 'button',
                'aria-label': t('Move {chat} up', { chat: chat.title }),
              })
              .disabled(at === 0)
              .on('click', Message.MovedShareChatUp({ chatId: chat.id }))
              .children(upIcon(h)),
            h.button
              .class(roundButton)
              .attrs({
                type: 'button',
                'aria-label': t('Remove {chat}', { chat: chat.title }),
              })
              .on('click', Message.ToggledShareChat({ chatId: chat.id }))
              .children(closeIcon(h)),
          ),
      ),
      mode === 'Chosen'
        ? h.button
            .key('choose')
            .class(
              `${SHAPE.row} ${TYPE.row} ${TYPE.accent} w-full cursor-pointer border-0 bg-transparent text-left hover:bg-tg-hover`,
            )
            .attrs({ type: 'button' })
            .on('click', Message.OpenedShareChats())
            .children(t('Choose chats'))
        : null,
    ],
    h,
  )
}

/** Chooses the chats, over the settings. */
export const shareChatsDialog = (model: Model, h: H) => {
  const query = Option.getOrUndefined(model.shareChatsQuery)
  if (query === undefined) {
    return null
  }
  const faces = new Map(model.faces.map(face => [face.id, face]))
  return h.div.class(DIALOG.backdrop).children(
    h.div
      .class(DIALOG.list)
      .attrs({
        role: 'dialog',
        'aria-modal': 'true',
        'aria-label': t('Chats in the share menu'),
      })
      .children(
        h.div
          .class(DIALOG.listHead)
          .children(
            h.h2.class(DIALOG.title).children(t('Chats in the share menu')),
            closeButton(t('Close'), Message.ClosedShareChats(), h),
          ),
        pickSearch(
          query,
          t('Search chats'),
          value => Message.UpdatedShareChatsQuery({ value }),
          h,
        ),
        pickList(
          model,
          pickable(model, query, chat =>
            mayShow(model, chat, faces.get(chat.id)),
          ),
          {
            picked: settingOf(model).chosen,
            toggle: chatId => Message.ToggledShareChat({ chatId }),
          },
          h,
        ),
        h.div
          .class(DIALOG.listActions)
          .children(
            h.button
              .class(DIALOG.button)
              .attrs({ type: 'button' })
              .on('click', Message.ClosedShareChats())
              .children(t('Done')),
          ),
      ),
  )
}
