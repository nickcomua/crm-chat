/**
 * The Members tab of a group's profile (`groupMembers`), as Telegram's apps
 * have it: who is in the group, the owner and admins first where the network
 * says who they are. A tap opens the private chat with them.
 */
import * as Option from 'effect/Option'
import type { Html } from 'effect/ui/html'

import { markFor, tintFor } from './chatFace'
import { type Model, loadedFile } from './main'
import { Message } from './message'
import { accountOfChat, can } from './networks'
import { type GroupMember, isBusy, relationLabel } from './people'
import { emojiText } from './richText'
import { english, t } from './words'

const NOTE = 'm-0 px-4 py-8 text-center text-[14px] text-tg-muted'
const BUTTON =
  'mx-auto my-3 block cursor-pointer rounded-tg-pill border-0 bg-tg-hover px-4 py-1.5 text-[14px] text-tg-primary'

const roleLabel = {
  owner: english('Owner'),
  admin: english('Admin'),
} as const

const memberRow = (
  model: Model,
  accountId: string,
  opens: boolean,
  member: GroupMember,
  h: Html.H<Message>,
) => {
  const photo =
    member.photo === undefined ? undefined : loadedFile(model, member.photo)
  const about = [
    member.username === undefined || member.username === ''
      ? ''
      : `@${member.username}`,
    t(relationLabel[member.relation]),
  ].filter(part => part !== '')
  const row = [
    photo === undefined
      ? h.span
          .key('mark')
          .class(
            `flex size-11 shrink-0 items-center justify-center rounded-tg-avatar text-[17px] font-medium text-white ${tintFor('Dialog')}`,
          )
          .children(...emojiText(markFor(member.name), h))
      : h.img
          .key('photo')
          .class('size-11 shrink-0 rounded-tg-avatar object-cover')
          .attrs({ src: photo, alt: '' }),
    h.span
      .key('name')
      .class('flex min-w-0 flex-1 flex-col')
      .children(
        h.span
          .class('truncate text-[15px] font-medium')
          .children(...emojiText(member.name, h)),
        about.length === 0
          ? null
          : h.span
              .class('truncate text-[13px] text-tg-muted')
              .children(about.join(' · ')),
      ),
    member.role === undefined
      ? null
      : h.span
          .key('role')
          .class('shrink-0 text-[13px] text-tg-primary')
          .children(t(roleLabel[member.role])),
  ]
  const shape =
    'flex w-full items-center gap-3 border-0 bg-transparent px-4 py-2 text-left text-tg-text'
  return h.li
    .key(member.user)
    .class('tg-member')
    .children(
      opens && member.relation !== 'me'
        ? h.button
            .class(`${shape} cursor-pointer hover:bg-tg-hover`)
            .attrs({ type: 'button' })
            .disabled(isBusy(model, accountId, member.user))
            .on(
              'click',
              Message.ClickedPersonMessage({ accountId, user: member.user }),
            )
            .children(...row)
        : h.div.class(shape).children(...row),
    )
}

export const membersTab = (
  model: Model,
  chatId: string,
  h: Html.H<Message>,
) => {
  const members = Option.getOrUndefined(model.people.members)
  const account = accountOfChat(model.accounts, chatId)
  if (members?.chatId !== chatId || account === undefined) {
    return null
  }
  const { list, status, next, error } = members
  const opens = can(account.network, 'people', model.reportedFeatures)
  return h.div.children(
    list.length === 0
      ? null
      : h.ul
          .key('members')
          .class('m-0 list-none p-0 py-1')
          .attrs({ 'aria-label': t('Members') })
          .children(
            ...list.map(member =>
              memberRow(model, account.id, opens, member, h),
            ),
          ),
    status === 'Failed'
      ? h.div.key('failed').children(
          h.p
            .class(`${NOTE} wrap-anywhere`)
            .children(error ?? t('Could not load the members')),
          h.button
            .class(BUTTON)
            .attrs({ type: 'button' })
            .on(
              'click',
              next === undefined
                ? Message.ClickedProfileTab({ tab: 'members' })
                : Message.ClickedMoreMembers(),
            )
            .children(t('Try again')),
        )
      : list.length === 0
        ? h.p
            .key('none')
            .class(NOTE)
            .attr('role', 'status')
            .children(status === 'Loading' ? t('Loading…') : t('No members'))
        : next === undefined
          ? null
          : h.button
              .key('more')
              .class(BUTTON)
              .attrs({ type: 'button' })
              .on('click', Message.ClickedMoreMembers())
              .children(status === 'Loading' ? t('Loading…') : t('Show more')),
  )
}
