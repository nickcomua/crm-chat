/**
 * Joining chats, and Telegram's links to them, as Telegram's apps have
 * them (the client's side: `joinLink.ts`, crates/telegram's `join.rs`).
 *
 * - A group or channel opened without being in it (from search, a
 *   forward's "Forwarded from", a link) has Join in place of the composer
 *   ("Request to join" where its admins approve who joins). Joined, the
 *   composer (or a channel's "Replies are off") is back, and the chat is in
 *   the list.
 * - A Telegram link opens in the app: an invite link shows a dialog of what
 *   it leads to, with Join, Request to join, or Open when the account is in
 *   the chat already; a public username opens its chat; a post opens its
 *   chat at the post. A link that leads nowhere says why; any other link
 *   opens outside, as before.
 * - Message requests (networks with them): a stranger's chats wait apart
 *   from the list, under "Message requests" over it, until Accept moves
 *   one to the list.
 */
import * as Effect from 'effect/Effect'
import * as Equal from 'effect/Equal'
import * as Option from 'effect/Option'
import * as Schema from 'effect/Schema'
import { Command, type Component } from 'effect/ui'
import type { Html } from 'effect/ui/html'

import { accountsWith, forAccount } from './accountManager'
import { StoredFace, fileKey, markFor, shownText, tintFor } from './chatFace'
import { OpenLink } from './commands'
import { shownAccounts } from './duplicates'
import type { Chat } from './generated/core'
import {
  type InviteDialog,
  JoinResult,
  LinkTarget,
  type Membership,
  type Requests,
  chatMembership,
  joinByInvite,
  joinChat,
  messageRequests,
  openNetworkLink,
} from './joinLink'
import type { Model } from './main'
import { Message } from './message'
import { accountOfChat, networkOfLink, selectedNetwork } from './networks'
import { acceptRequest } from './people'
import { askingCount, askingList } from './peopleView'
import { emojiText } from './richText'
import { desktopFailure } from './telegram'
import { baseChatId, isTopic } from './topics'
import { NAME, whoButton } from './whoButton'
import type { Who } from './whoSchema'
import { english, t, tCount, told } from './words'

type Step = Component.Step<Model, Message, never>
type Of<T extends Message['_tag']> = Extract<Message, { readonly _tag: T }>

/** What opening a chat does, from main.ts. */
export type JoinSteps = {
  // Opens a chat not in the list (a public one as a preview), at the
  // message when there is one: main.ts's `openForwardTarget`.
  readonly openChat: (
    step: Step,
    face: StoredFace,
    messageId: string | undefined,
  ) => Step
  readonly openWho: (step: Step, who: Who) => Step
  readonly loadFiles: (
    step: Step,
    accountId: string,
    files: ReadonlyArray<{ readonly fileId: number; readonly mime: string }>,
  ) => Step
}

/** What Telegram's apps say once a join request has gone. */
export const REQUEST_SENT = english('Request sent')

/** What a Telegram link opens, as the client says. */
export const OpenNetworkLink = Command.make(
  'OpenNetworkLink',
  {
    args: {
      accountId: Schema.String,
      url: Schema.String,
      handle: Schema.optional(Schema.Boolean),
    },
  },
  ({ accountId, url, handle }) =>
    Effect.tryPromise(() => openNetworkLink(accountId, url)).pipe(
      Effect.match({
        onSuccess: target =>
          Message.FoundLinkTarget({
            accountId,
            url,
            target,
            ...(handle === true ? { handle } : {}),
          }),
        // The client could not say: the link opens outside, as before.
        onFailure: () =>
          Message.FoundLinkTarget({
            accountId,
            url,
            target: LinkTarget.External(),
          }),
      }),
    ),
)

/** Whether the account is in a chat it opened outside its list. */
export const LoadMembership = Command.make(
  'LoadMembership',
  { args: { accountId: Schema.String, chatId: Schema.String } },
  ({ accountId, chatId }) =>
    Effect.tryPromise(() => chatMembership(accountId, chatId)).pipe(
      Effect.match({
        onSuccess: membership =>
          Message.LoadedMembership({ accountId, chatId, membership }),
        onFailure: () => Message.CompletedQuietly(),
      }),
    ),
)

const failedJoin = (error: { readonly cause?: unknown }) =>
  JoinResult.Failed({ error: desktopFailure(error.cause) })

/** Join, in place of the composer (`joinChat`). */
export const JoinChat = Command.make(
  'JoinChat',
  { args: { accountId: Schema.String, chatId: Schema.String } },
  ({ accountId, chatId }) =>
    Effect.tryPromise(() => joinChat(accountId, chatId)).pipe(
      Effect.match({
        onSuccess: result => Message.JoinedChat({ accountId, chatId, result }),
        onFailure: error =>
          Message.JoinedChat({ accountId, chatId, result: failedJoin(error) }),
      }),
    ),
)

/** The invite link's Join (`joinChatByInviteLink`). */
export const JoinByInvite = Command.make(
  'JoinByInvite',
  { args: { accountId: Schema.String, link: Schema.String } },
  ({ accountId, link }) =>
    Effect.tryPromise(() => joinByInvite(accountId, link)).pipe(
      Effect.match({
        onSuccess: result => Message.JoinedChat({ accountId, result }),
        onFailure: error =>
          Message.JoinedChat({ accountId, result: failedJoin(error) }),
      }),
    ),
)

// How often the message requests are asked for again: the client tells
// nothing when one comes.
const REQUESTS_EVERY = 5_000

/** The account's message requests, after `wait` ms. */
export const LoadRequests = Command.make(
  'LoadRequests',
  { args: { accountId: Schema.String, wait: Schema.Number } },
  ({ accountId, wait }) =>
    Effect.sleep(wait).pipe(
      Effect.andThen(Effect.tryPromise(() => messageRequests(accountId))),
      Effect.match({
        onSuccess: faces => Message.LoadedRequests({ accountId, faces }),
        // Asked again later; what was known stays.
        onFailure: () => Message.LoadedRequests({ accountId }),
      }),
    ),
)

/**
 * A message request's Accept: the chat joins the list (`answer_request`,
 * or `joinChat` where the network answers requests so).
 */
export const AcceptRequest = Command.make(
  'AcceptRequest',
  {
    args: { accountId: Schema.String, chatId: Schema.String, face: StoredFace },
  },
  ({ accountId, chatId, face }) =>
    Effect.tryPromise(() => acceptRequest(accountId, chatId)).pipe(
      Effect.match({
        onSuccess: () =>
          Message.AcceptedRequest({
            accountId,
            chatId,
            result: JoinResult.Joined({ face }),
          }),
        onFailure: error =>
          Message.AcceptedRequest({
            accountId,
            chatId,
            result: failedJoin(error),
          }),
      }),
    ),
)

/** Whether the account is one of the signed-in accounts. */
const signedIn = (model: Step['model'], accountId: string) =>
  model.accounts.some(account => account.id === accountId)

/**
 * Every account's message requests begin to be asked for, where its network
 * has them; once per account.
 */
export const startRequests = (step: Step): Step => {
  const { model } = step
  const fresh = model.fixturePreview
    ? []
    : accountsWith(model, 'requests')
        .map(account => account.id)
        .filter(id => !model.requests.asked.includes(id))
  return fresh.length === 0
    ? step
    : step
        .evolve({
          requests: requests => ({
            ...requests,
            asked: [...requests.asked, ...fresh],
          }),
        })
        .run(
          ...fresh.map(accountId => LoadRequests.make({ accountId, wait: 0 })),
        )
}

/** Asks the account's client what a link of its network leads to. */
export const openLink = (step: Step, accountId: string, url: string): Step =>
  step.run(OpenNetworkLink.make({ accountId, url }))

/**
 * A tapped link: one of a network with an account here opens in the app
 * (its client says what it leads to), any other outside. In a chat of that
 * network the chat's account opens it; elsewhere the network's account, or
 * the one picked of several.
 */
export const clickedLink = ($: Step, url: string): Step => {
  const { model } = $
  const network = model.fixturePreview
    ? undefined
    : networkOfLink(url, model.reportedFeatures)
  const accounts = shownAccounts(model).filter(
    account => account.network === network,
  )
  return accounts.length === 0
    ? $.run(OpenLink.make({ url }))
    : selectedNetwork(model) === network && model.selectedAccountId !== ''
      ? openLink($, model.selectedAccountId, url)
      : forAccount($, { _tag: 'Link', url }, accounts, (step, accountId) =>
          openLink(step, accountId, url),
        )
}

/**
 * A chat opened from search or a forward: when it is in no list of the
 * account's, a group or channel the account may not be in, so the client
 * is asked.
 */
export const checkMembership = (step: Step, face: StoredFace): Step => {
  const { model } = step
  const listed = face.order !== undefined && face.order !== '0'
  return model.fixturePreview ||
    model.selectedAccountId === '' ||
    listed ||
    (face.kind !== 'Group' && face.kind !== 'Channel')
    ? step
    : step.run(
        LoadMembership.make({
          accountId: model.selectedAccountId,
          chatId: face.id,
        }),
      )
}

const withMembership = (
  step: Step,
  chatId: string,
  membership: Membership,
): Step =>
  step.evolve({ membership: known => ({ ...known, [chatId]: membership }) })

/** In the chat now. */
const joined = (before: Membership | undefined): Membership => ({
  member: true,
  canJoin: false,
  request: false,
  joinToSend: before?.joinToSend ?? true,
})

const ofOthers = (
  faces: ReadonlyArray<StoredFace>,
  accountId: string,
): ReadonlyArray<StoredFace> =>
  faces.filter(face => !face.id.startsWith(`${accountId}:`))

const ofAccount = (
  faces: ReadonlyArray<StoredFace>,
  accountId: string,
): ReadonlyArray<StoredFace> =>
  faces.filter(face => face.id.startsWith(`${accountId}:`))

/** The message requests without an account's: it is gone. */
export const withoutRequests = (
  requests: Requests,
  accountId: string,
): Requests => {
  const faces = ofOthers(requests.faces, accountId)
  return {
    asked: requests.asked.filter(id => id !== accountId),
    faces,
    open: requests.open && faces.length > 0,
  }
}

/** A forum's topic from a link opens under its name. */
const named = ($: Step, face: StoredFace): Step =>
  isTopic(face.id) && $.model.threads[face.id] === undefined
    ? $.evolve({
        threads: threads => ({
          ...threads,
          [face.id]: { chatId: baseChatId(face.id), title: face.title ?? '' },
        }),
      })
    : $

/** The update's handlers for joining and links, given main.ts's steps. */
export const joinHandlers = (steps: JoinSteps) => ({
  ClickedHandle: ($: Step, { url }: Of<'ClickedHandle'>): Step => {
    const { model } = $
    return model.fixturePreview ||
      model.selectedAccountId === '' ||
      networkOfLink(url, model.reportedFeatures) !== selectedNetwork(model)
      ? clickedLink($, url)
      : $.run(
          OpenNetworkLink.make({
            accountId: model.selectedAccountId,
            url,
            handle: true,
          }),
        )
  },
  FoundLinkTarget: (
    $: Step,
    { accountId, url, target, handle }: Of<'FoundLinkTarget'>,
  ): Step => {
    if (!signedIn($.model, accountId)) {
      return $
    }
    switch (target._tag) {
      case 'External':
        return $.run(OpenLink.make({ url }))
      case 'Notice':
        return $.evolve({ notice: told(target.reason) })
      case 'Invite':
        return steps.loadFiles(
          $.evolve({
            invite: Option.some({
              accountId,
              info: target.info,
              ...(target.face === undefined ? {} : { face: target.face }),
              busy: false,
            }),
          }),
          accountId,
          target.info.photo === undefined
            ? []
            : [{ fileId: target.info.photo, mime: 'image/jpeg' }],
        )
      case 'Chat':
        if (
          handle === true &&
          (target.face.kind === 'Dialog' || target.face.kind === 'Saved')
        ) {
          return steps.openWho($, {
            accountId,
            id: '',
            chatId: target.face.id,
            ...(target.face.kind === 'Saved'
              ? {
                  name: `@${url.slice(url.lastIndexOf('/') + 1)}`,
                  oneself: true,
                }
              : { name: target.face.title ?? '' }),
          })
        }
        return withMembership(
          steps.openChat(named($, target.face), target.face, undefined),
          target.face.id,
          target.membership,
        )
      // The page offers Start with the link's word (bots.ts).
      case 'Bot':
        return steps.openChat($, target.face, undefined).evolve({
          extras: extras => ({
            ...extras,
            starts: { ...extras.starts, [target.face.id]: target.start },
          }),
        })
      case 'Message':
        return withMembership(
          steps.openChat(named($, target.face), target.face, target.messageId),
          target.face.id,
          target.membership,
        )
    }
  },
  LoadedMembership: (
    $: Step,
    { accountId, chatId, membership }: Of<'LoadedMembership'>,
  ): Step =>
    accountId === $.model.selectedAccountId
      ? withMembership($, chatId, membership)
      : $,
  LoadedRequests: (
    $: Step,
    { accountId, faces }: Of<'LoadedRequests'>,
  ): Step => {
    // Logged out: asking ends.
    if (!signedIn($.model, accountId)) {
      return $.evolve({
        requests: requests => withoutRequests(requests, accountId),
      })
    }
    // Asked every few seconds, and nearly always answered the same: then
    // nothing changes, and nothing is drawn again.
    const known =
      faces === undefined ||
      Equal.equals(faces, ofAccount($.model.requests.faces, accountId))
        ? $
        : $.evolve({
            requests: requests => {
              const all = [...ofOthers(requests.faces, accountId), ...faces]
              return {
                ...requests,
                faces: all,
                // Friend requests may wait with none: it stays open.
                open: requests.open,
              }
            },
          })
    return known.run(LoadRequests.make({ accountId, wait: REQUESTS_EVERY }))
  },
  ClickedRequests: ($: Step): Step =>
    $.evolve({ requests: requests => ({ ...requests, open: !requests.open }) }),
  ClickedAcceptRequest: (
    $: Step,
    { chatId }: Of<'ClickedAcceptRequest'>,
  ): Step => {
    const account = accountOfChat($.model.accounts, chatId)
    const face = $.model.requests.faces.find(known => known.id === chatId)
    return $.model.fixturePreview || account === undefined || face === undefined
      ? $
      : $.run(AcceptRequest.make({ accountId: account.id, chatId, face }))
  },
  AcceptedRequest: (
    $: Step,
    { accountId, chatId, result }: Of<'AcceptedRequest'>,
  ): Step => {
    if (!signedIn($.model, accountId)) {
      return $
    }
    switch (result._tag) {
      case 'Joined': {
        // Out of the requests, into the list, and open.
        const left = $.evolve({
          requests: requests => {
            const faces = requests.faces.filter(face => face.id !== chatId)
            return { ...requests, faces, open: false }
          },
        })
        return steps.openChat(left, result.face, undefined)
      }
      case 'Requested':
        return $
      case 'Failed':
        return $.evolve({ notice: result.error })
    }
  },
  ClickedJoin: ($: Step, { chatId }: Of<'ClickedJoin'>): Step => {
    const { model } = $
    const current = model.membership[chatId]
    return model.fixturePreview ||
      model.selectedAccountId === '' ||
      current === undefined ||
      current.busy === true
      ? $
      : withMembership($, chatId, { ...current, busy: true }).run(
          JoinChat.make({ accountId: model.selectedAccountId, chatId }),
        )
  },
  JoinedChat: (
    $: Step,
    { accountId, chatId, result }: Of<'JoinedChat'>,
  ): Step => {
    // The invite link's account may not be the open chat's.
    if (
      chatId === undefined
        ? !signedIn($.model, accountId)
        : accountId !== $.model.selectedAccountId
    ) {
      return $
    }
    if (chatId === undefined) {
      // From the invite link's dialog, which closes.
      const closed = $.evolve({ invite: Option.none() })
      switch (result._tag) {
        case 'Joined':
          return withMembership(
            steps.openChat(closed, result.face, undefined),
            result.face.id,
            joined(undefined),
          )
        case 'Requested':
          return closed.evolve({ notice: t(REQUEST_SENT) })
        case 'Failed':
          return closed.evolve({ notice: result.error })
      }
    }
    const before = $.model.membership[chatId]
    const idle: Membership = {
      ...(before ?? joined(undefined)),
      busy: false,
    }
    switch (result._tag) {
      case 'Joined':
        // The chat joins the list (it is open already).
        return withMembership(
          steps.openChat($, result.face, undefined),
          chatId,
          joined(before),
        )
      case 'Requested':
        return withMembership($, chatId, idle).evolve({
          notice: t(REQUEST_SENT),
        })
      case 'Failed':
        return withMembership($, chatId, idle).evolve({ notice: result.error })
    }
  },
  ClickedInviteJoin: ($: Step): Step => {
    const { model } = $
    return Option.match(model.invite, {
      onNone: () => $,
      onSome: invite =>
        invite.busy || model.fixturePreview
          ? $
          : $.evolve({ invite: Option.some({ ...invite, busy: true }) }).run(
              JoinByInvite.make({
                accountId: invite.accountId,
                link: invite.info.link,
              }),
            ),
    })
  },
  ClickedInviteOpen: ($: Step): Step =>
    Option.match($.model.invite, {
      onNone: () => $,
      onSome: invite => {
        const closed = $.evolve({ invite: Option.none() })
        return invite.face === undefined
          ? closed
          : steps.openChat(closed, invite.face, undefined)
      },
    }),
  ClosedInvite: ($: Step): Step => $.evolve({ invite: Option.none() }),
})

/**
 * A group or channel the account is not in and may join, where only
 * members write: Join takes the composer's place. A chat with a place in
 * one of the account's lists is the account's (joined on another device,
 * say), whatever was known before.
 */
export const joinable = (model: Model, chatId: string): boolean => {
  const membership = model.membership[chatId]
  const order = model.faces.find(face => face.id === chatId)?.order
  return (
    membership !== undefined &&
    !membership.member &&
    membership.canJoin &&
    membership.joinToSend &&
    (order === undefined || order === '0')
  )
}

// The composer's row and its card (shellView.ts's).
const rowClass =
  'mx-auto flex w-full max-w-[calc(var(--tg-column)+2rem)] shrink-0 gap-2 px-3 pt-1 pb-3 md:px-4 md:pb-4'
const cardClass =
  'tg-composer min-h-[3.375rem] rounded-tg-bar bg-tg-panel text-tg-text shadow-tg-edge'

const joinLabel = (kind: string, request: boolean): string =>
  request
    ? t('Request to join')
    : kind === 'Channel'
      ? t('Join channel')
      : t('Join group')

/** Join in place of the composer, for a chat the account may join. */
export const joinBar = (model: Model, chat: Chat, h: Html.H<Message>) => {
  const membership = model.membership[chat.id]
  if (membership === undefined || !joinable(model, chat.id)) {
    return null
  }
  return h.div
    .key('join')
    .class(rowClass)
    .children(
      h.button
        .class(
          `${cardClass} tg-join flex flex-1 cursor-pointer items-center justify-center border-0 text-[15px] font-semibold case-tg-action text-tg-primary hover:bg-tg-hover disabled:cursor-default disabled:opacity-60`,
        )
        .attrs({ type: 'button' })
        .disabled(membership.busy === true)
        .on('click', Message.ClickedJoin({ chatId: chat.id }))
        .children(joinLabel(chat.kind, membership.request)),
    )
}

const requestsRow =
  'mx-2 flex w-[calc(100%-1rem)] cursor-pointer items-center gap-3 rounded-tg-row border-0 bg-transparent px-3 py-2 text-left text-tg-text hover:bg-tg-hover'

/** "Message requests" over the chat list, while any wait. */
export const requestsButton = (model: Model, h: Html.H<Message>) => {
  const count = model.requests.faces.length + askingCount(model)
  return count === 0 || model.requests.open
    ? null
    : h.button
        .class(`tg-requests ${requestsRow}`)
        .attrs({
          type: 'button',
          'aria-label': t('Message requests, {count}', {
            count: String(count),
          }),
        })
        .on('click', Message.ClickedRequests())
        .children(
          h.span
            .class('flex-1 text-[15px] font-medium')
            .children(t('Message requests')),
          h.span
            .class(
              'min-w-[1.4rem] rounded-tg-badge bg-tg-primary px-[0.4rem] text-center text-[12.5px] leading-[1.4rem] text-tg-primary-text',
            )
            .children(String(count)),
        )
}

/**
 * The message requests in place of the chat list: each chat's title and
 * last message, and Accept or Delete; then
 * those asking to be friends.
 */
export const requestsList = (model: Model, h: Html.H<Message>) =>
  h.div
    .class('tg-requests-list min-h-0 flex-1 overflow-y-auto px-2 py-2')
    .attrs({ role: 'region', 'aria-label': t('Message requests') })
    .children(
      h.div.class('flex items-center gap-2 px-1 pb-2').children(
        h.button
          .class(
            'flex size-10 shrink-0 cursor-pointer items-center justify-center rounded-tg-round border-0 bg-transparent text-[20px] text-tg-muted hover:bg-tg-hover',
          )
          .attrs({ type: 'button', 'aria-label': t('Back to chats') })
          .on('click', Message.ClickedRequests())
          .children('←'),
        h.h2
          .class('m-0 flex-1 text-[18px] font-semibold')
          .children(t('Message requests')),
      ),
      h.ul.class('m-0 list-none p-0').children(
        model.requests.faces.map(face => {
          const title = face.title ?? ''
          return h.li
            .key(face.id)
            .class('flex items-start gap-3 rounded-tg-row px-3 py-2')
            .children(
              h.div
                .attr('aria-hidden', 'true')
                .class(
                  `flex size-12 shrink-0 items-center justify-center rounded-tg-avatar text-[18px] font-medium text-white ${tintFor(face.kind ?? 'Dialog')}`,
                )
                .children(markFor(title)),
              h.div.class('min-w-0 flex-1').children(
                whoButton(
                  { id: '', chatId: face.id, name: title },
                  `block w-fit max-w-full truncate text-[15px] font-medium text-tg-text ${NAME}`,
                  h,
                ).children(...emojiText(title, h)),
                // What they wrote is all there is to choose by: the chat
                // opens once it is accepted.
                h.div
                  .class(
                    'line-clamp-8 text-[14px] wrap-anywhere whitespace-pre-line text-tg-muted',
                  )
                  .children(
                    ...emojiText(
                      shownText({ text: face.preview, label: face.label }),
                      h,
                    ),
                  ),
                h.div.class('-ml-3 flex').children(
                  h.button
                    .class(primaryButton)
                    .attrs({ type: 'button' })
                    .on(
                      'click',
                      Message.ClickedAcceptRequest({ chatId: face.id }),
                    )
                    .children(t('Accept')),
                  h.button
                    .class(dangerButton)
                    .attrs({ type: 'button' })
                    .on(
                      'click',
                      Message.AskedDeleteRequest({ chatId: face.id }),
                    )
                    .children(t('Delete')),
                ),
              ),
            )
        }),
      ),
      askingList(model, h),
      model.requests.faces.length === 0 && model.people.asking.length === 0
        ? h.p
            .key('none')
            .class('m-0 px-3 py-6 text-center text-[14px] text-tg-muted')
            .attr('role', 'status')
            .children(t('No message requests'))
        : null,
    )

const dialogBackdrop =
  'fixed inset-0 z-100 flex items-center justify-center bg-black/45 p-4'
const dialogClass =
  'animate-menu-in w-full max-w-[24rem] rounded-tg-panel bg-tg-panel p-4 text-tg-text shadow-tg-panel'
const primaryButton =
  'cursor-pointer rounded-tg-button border-0 bg-transparent px-3 py-2 text-[14px] font-semibold case-tg-action text-tg-primary hover:bg-tg-hover disabled:opacity-50'
// Whole, not `primaryButton` with a second colour: the stylesheet's order would
// pick which of the two is seen.
const dangerButton =
  'cursor-pointer rounded-tg-button border-0 bg-transparent px-3 py-2 text-[14px] font-semibold case-tg-action text-tg-danger hover:bg-tg-hover disabled:opacity-50'

/** "12 subscribers", "1 member". */
export const memberCount = (members: number, channel: boolean): string =>
  channel
    ? tCount(members, '{count} subscriber', '{count} subscribers')
    : tCount(members, '{count} member', '{count} members')

const photoOf = (model: Model, invite: InviteDialog): string | undefined => {
  const { photo, mini } = invite.info
  const url =
    photo === undefined
      ? undefined
      : model.files[fileKey(invite.accountId, photo)]
  return url !== undefined && url !== '' && url !== 'failed'
    ? url
    : mini === undefined
      ? undefined
      : `data:image/jpeg;base64,${mini}`
}

/**
 * What an invite link leads to, as Telegram's apps show it: the chat's
 * photo, title, kind and size, its description, and Join, Request to join,
 * or Open when the account is in it already.
 */
export const inviteDialog = (model: Model, h: Html.H<Message>) =>
  Option.match(model.invite, {
    onNone: () => null,
    onSome: invite => {
      const { info, busy } = invite
      const channel = info.kind === 'Channel'
      const image = photoOf(model, invite)
      return h.div.class(dialogBackdrop).children(
        h.div
          .class(`${dialogClass} flex flex-col items-center text-center`)
          .attrs({
            role: 'dialog',
            'aria-modal': 'true',
            'aria-label': t('Invite link'),
          })
          .children(
            h.div
              .class(
                `tg-avatar flex size-20 shrink-0 items-center justify-center overflow-hidden rounded-tg-avatar text-[2rem] font-medium text-white ${tintFor(info.kind)}`,
              )
              .children(
                image === undefined
                  ? markFor(info.title)
                  : h.img
                      .class('block size-full object-cover')
                      .attrs({ src: image, alt: '', draggable: 'false' }),
              ),
            h.h2
              .class('m-0 mt-3 text-[18px] font-semibold')
              .children(...emojiText(info.title, h)),
            h.p
              .class('m-0 mt-1 text-[14px] text-tg-muted')
              .children(
                `${channel ? t('Channel') : t('Group')} · ${memberCount(info.members, channel)}`,
              ),
            info.description === ''
              ? null
              : h.p
                  .class('m-0 mt-3 text-[15px] whitespace-pre-wrap')
                  .children(...emojiText(info.description, h)),
            info.request && !info.member
              ? h.p
                  .class('m-0 mt-3 text-[14px] text-tg-muted')
                  .children(
                    channel
                      ? t("The channel's admins must approve your request.")
                      : t("The group's admins must approve your request."),
                  )
              : null,
            h.div.class('mt-4 flex w-full justify-end gap-1').children(
              h.button
                .class(primaryButton)
                .attrs({ type: 'button' })
                .disabled(busy)
                .on('click', Message.ClosedInvite())
                .children(t('Cancel')),
              h.button
                .class(primaryButton)
                .attrs({ type: 'button' })
                .disabled(busy)
                .on(
                  'click',
                  info.member
                    ? Message.ClickedInviteOpen()
                    : Message.ClickedInviteJoin(),
                )
                .children(
                  info.member
                    ? t('Open')
                    : busy
                      ? t('Joining…')
                      : joinLabel(info.kind, info.request),
                ),
            ),
          ),
      )
    },
  })
