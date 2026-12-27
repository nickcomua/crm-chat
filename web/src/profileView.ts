/**
 * A chat's profile, as Telegram's apps show it (telegram-tt's Profile):
 * opened from the open chat's avatar or name, beside the chat on a wide
 * screen and over it on a phone. Who or what the chat is, and its shared
 * media by tab: Media (photos and videos), Files, Links, Music, Voice
 * (voice and round video messages) and GIFs, each with Telegram's count.
 * Saved Messages has a Chats tab first: the chats its messages were saved
 * from, each of which filters it.
 */
import * as Option from 'effect/Option'
import type { View } from 'effect/ui'
import type { Html } from 'effect/ui/html'

import { alsoOn } from './addressBookView'
import { profileAside, statusFact } from './asideView'
import {
  type ChatLine,
  type Entity,
  type SharedTab,
  durationLabel,
  faceFor,
} from './chatFace'
import { chatKeyButton } from './chatKey'
import { exportButton } from './export'
import type { Chat } from './generated/core'
import { ghostSection } from './ghostView'
import { closeIcon, showInChatIcon } from './icons'
import { chatThemeRow } from './look'
import { type Model, loadedFile } from './main'
import { avatar, file, gridPicture, listen, stillOf } from './mediaView'
import { membersTab } from './membersView'
import { Message } from './message'
import { accountOfChat, canInChat } from './networks'
import { previewText } from './overlays'
import { chatPhotosOn } from './ownPhotos'
import { profilePerson, profileRelation } from './peopleView'
import { personStatus } from './presence'
import { bioOf, bioRow } from './profileBio'
import { factRow, headButton, profileGroup } from './profileParts'
import { emojiText, richText, veiled } from './richText'
import { headcount } from './rooms'
import { nameBadge, personFacts, profileRooms } from './roomsView'
import { SHAPE, TYPE } from './settingsParts'
import { shortcutButton } from './shareIn'
import { SIDE_SCROLL } from './sideScroll'
import { PRESS_WHOLE, postsGrid } from './storiesView'
import { withLinks } from './textLinks'
import { english, t } from './words'

/** Each tab's name, as Telegram's profile says it. */
const TAB_LABELS: Readonly<Record<SharedTab, string>> = {
  members: english('Members'),
  chats: english('Chats'),
  messages: english('Messages'),
  media: english('Media'),
  files: english('Files'),
  links: english('Links'),
  music: english('Music'),
  voice: english('Voice'),
  gifs: 'GIFs',
  posts: english('Posts'),
}

const SHARED_TABS: ReadonlyArray<SharedTab> = [
  'media',
  'files',
  'links',
  'music',
  'voice',
  'gifs',
]

/** What a tab says when it has nothing. */
const EMPTY: Readonly<Record<SharedTab, string>> = {
  members: english('No members'),
  chats: english('No saved messages from other chats'),
  messages: english('No messages saved from here'),
  media: english('No photos or videos here yet'),
  files: english('No files here yet'),
  links: english('No links here yet'),
  music: english('No music here yet'),
  voice: english('No voice messages here yet'),
  gifs: english('No GIFs here yet'),
  posts: english('No posts yet'),
}

/** The tabs a chat's profile has: Chats in Saved Messages, a group's
 *  Members, then the shared media tabs the network counts something in (and the one open), where it
 *  lists them at all. */
export const profileTabs = (
  model: Model,
  chat: Chat,
): ReadonlyArray<SharedTab> => {
  const profile = Option.getOrUndefined(model.profile)
  const shared = SHARED_TABS.filter(
    tab =>
      canInChat(model, chat.id, 'profile') &&
      (tab === profile?.tab ||
        profile?.counts[tab] === undefined ||
        (profile.counts[tab] ?? 0) > 0),
  )
  // A person's posts, where the network shows them (stories.ts).
  const posts: ReadonlyArray<SharedTab> =
    chat.kind === 'Dialog' && canInChat(model, chat.id, 'posts')
      ? ['posts']
      : []
  const members: ReadonlyArray<SharedTab> =
    chat.kind === 'Group' && canInChat(model, chat.id, 'groupMembers')
      ? ['members']
      : []
  return chat.kind !== 'Saved'
    ? [...members, ...shared, ...posts]
    : profile?.topic === undefined
      ? canInChat(model, chat.id, 'savedTopics')
        ? ['chats', ...shared]
        : shared
      : ['messages', ...shared]
}

/** A link a message has: its first link, as its text shows it. */
const linkOf = (
  line: ChatLine,
): { readonly url: string; readonly label: string } | undefined => {
  const entity = (line.entities ?? []).find(
    (candidate: Entity) =>
      candidate.type === 'url' || candidate.type === 'textUrl',
  )
  if (entity === undefined) {
    return undefined
  }
  const text = line.text.slice(entity.offset, entity.offset + entity.length)
  const url =
    entity.type === 'textUrl' && entity.url !== undefined
      ? entity.url
      : /^[a-z][a-z0-9+.-]*:/i.test(text)
        ? text
        : `https://${text}`
  return { url, label: entity.type === 'textUrl' ? url : text }
}

const ROW =
  'flex w-full cursor-pointer items-center gap-3 border-0 bg-transparent px-4 py-2 text-left text-tg-text hover:bg-tg-hover'

/** A cell of the Media or GIFs grid: the still, a video's length on it. */
const gridCell = (model: Model, line: ChatLine, h: Html.H<Message>) => {
  const media = line.media
  if (media === undefined || line.id === undefined) {
    return null
  }
  return h.button
    .key(line.id)
    .class(
      'tg-shared-cell relative aspect-square cursor-pointer overflow-hidden border-0 bg-tg-hover p-0',
    )
    .attrs({
      type: 'button',
      'aria-label':
        media.kind === 'photo'
          ? t('Photo')
          : media.kind === 'animation'
            ? t('GIF')
            : t('Video {duration}', {
                duration: durationLabel(media.duration),
              }),
    })
    .on('click', Message.ClickedProfileMedia({ messageId: line.id }))
    .children(
      gridPicture(model, media, h),
      media.kind === 'video'
        ? h.span
            .class(
              'absolute right-1 bottom-1 rounded-tg-pill bg-black/50 px-1.5 text-[11px] text-white',
            )
            .children(durationLabel(media.duration))
        : null,
    )
}

/** A Saved Messages topic: the chat its messages were saved from. */
const topicRow = (
  model: Model,
  topic: {
    readonly id: string
    readonly title: string
    readonly photo?: number | undefined
    readonly text: string
  },
  h: Html.H<Message>,
) => {
  const photo =
    topic.photo === undefined ? undefined : loadedFile(model, topic.photo)
  return h.button
    .key(topic.id)
    .class(`tg-saved-topic ${ROW}`)
    .attrs({
      type: 'button',
      'aria-label': t('Saved from {topic}', { topic: topic.title }),
    })
    .on('click', Message.ClickedSavedTopic({ topic: topic.id }))
    .children(
      photo === undefined
        ? h.span
            .class(
              'flex size-11 shrink-0 items-center justify-center rounded-tg-avatar bg-tg-primary text-[1.1rem] font-semibold text-tg-primary-text',
            )
            .children(...emojiText([...topic.title][0] ?? '?', h))
        : h.img
            .class('size-11 shrink-0 rounded-tg-avatar object-cover')
            .attrs({ src: photo, alt: '' }),
      h.span
        .class('flex min-w-0 flex-1 flex-col')
        .children(
          h.span
            .class('truncate text-[15px] font-medium')
            .children(...emojiText(topic.title, h)),
          h.span
            .class('truncate text-[14px] text-tg-muted')
            .children(...emojiText(topic.text, h)),
        ),
    )
}

/** What the open tab lists. */
const tabContent = (model: Model, h: Html.H<Message>) => {
  const profile = Option.getOrUndefined(model.profile)
  if (profile === undefined) {
    return null
  }
  if (profile.tab === 'members') {
    return membersTab(model, profile.chatId, h)
  }
  if (profile.tab === 'posts') {
    return postsGrid(
      model,
      accountOfChat(model.accounts, profile.chatId)?.id ?? '',
      h,
    )
  }
  if (profile.tab === 'chats') {
    return profile.topics.length === 0
      ? h.p
          .class('m-0 px-4 py-8 text-center text-[14px] text-tg-muted')
          .children(
            profile.status === 'Loading' ? t('Loading…') : t(EMPTY.chats),
          )
      : h.div
          .class('flex flex-col py-1')
          .attrs({ role: 'list', 'aria-label': t('Saved from') })
          .children(...profile.topics.map(topic => topicRow(model, topic, h)))
  }
  if (profile.tab === 'messages') {
    return h.div
      .class('flex flex-col py-1')
      .attrs({ role: 'list', 'aria-label': t('Saved messages') })
      .children(
        ...(profile.items.length === 0
          ? [
              h.p
                .class('m-0 px-4 py-8 text-center text-[14px] text-tg-muted')
                .children(
                  profile.status === 'Loading'
                    ? t('Loading…')
                    : t(EMPTY.messages),
                ),
            ]
          : profile.items.map(line =>
              line.id === undefined
                ? null
                : h.button
                    .key(line.id)
                    .class(`tg-saved-message ${ROW} items-start`)
                    .attrs({ type: 'button', role: 'listitem' })
                    .on(
                      'click',
                      Message.ClickedFoundMessage({
                        chatId: profile.chatId,
                        messageId: line.id,
                      }),
                    )
                    .children(
                      h.span
                        .class('line-clamp-2 min-w-0 flex-1 text-[15px]')
                        .children(...emojiText(previewText(line), h)),
                      h.span
                        .class('shrink-0 text-[12px] text-tg-muted')
                        .children(line.time),
                    ),
            )),
        profile.next === undefined || profile.items.length === 0
          ? null
          : moreButton(profile.status === 'Loading', h),
      )
  }
  const items = profile.items.filter(
    line => line.media !== undefined || profile.tab === 'links',
  )
  const list =
    profile.tab === 'media' || profile.tab === 'gifs'
      ? h.div
          .class('grid grid-cols-3 gap-[2px]')
          .children(...items.map(line => gridCell(model, line, h)))
      : h.div.class('flex flex-col').children(
          ...items.map(line => {
            const media = line.media
            if (profile.tab === 'links') {
              const link = linkOf(line)
              return link === undefined
                ? null
                : withShowInChat(
                    line.id ?? link.url,
                    profile.chatId,
                    line.id,
                    h.button
                      .class(`tg-shared-link ${ROW} min-w-0 flex-1 items-start`)
                      .attrs({
                        type: 'button',
                        'aria-label': t('Link {link}', { link: link.label }),
                      })
                      .on('click', Message.ClickedLink({ url: link.url }))
                      .children(
                        h.span
                          .class(
                            'flex size-11 shrink-0 items-center justify-center rounded-tg-thumb bg-tg-primary text-[1.1rem] font-semibold text-tg-primary-text uppercase',
                          )
                          .children(
                            link.label
                              .replace(/^[a-z]+:\/\/(www\.)?/i, '')
                              .slice(0, 1) || '#',
                          ),
                        h.span
                          .class('flex min-w-0 flex-1 flex-col')
                          .children(
                            h.span
                              .class('truncate text-[15px] text-tg-primary')
                              .children(link.label),
                            h.span
                              .class('line-clamp-2 text-[13.5px] text-tg-muted')
                              .children(
                                ...emojiText(
                                  veiled(line.text, line.entities),
                                  h,
                                ),
                              ),
                          ),
                      ),
                    h,
                  )
            }
            if (media === undefined || line.id === undefined) {
              return null
            }
            if (media.kind === 'videoNote') {
              const { image } = stillOf(model, media)
              return withShowInChat(
                line.id,
                profile.chatId,
                line.id,
                h.button
                  .class(`tg-shared-round ${ROW} min-w-0 flex-1`)
                  .attrs({ type: 'button', 'aria-label': t('Video message') })
                  .on(
                    'click',
                    Message.ClickedProfileMedia({ messageId: line.id }),
                  )
                  .children(
                    image === undefined
                      ? h.span.class(
                          'size-11 shrink-0 rounded-tg-avatar bg-tg-hover',
                        )
                      : h.img
                          .class(
                            'size-11 shrink-0 rounded-tg-avatar object-cover',
                          )
                          .attrs({ src: image, alt: '' }),
                    h.span.class('text-[15px]').children(
                      t('Video message · {duration}', {
                        duration: durationLabel(media.duration),
                      }),
                    ),
                  ),
                h,
              )
            }
            return withShowInChat(
              line.id,
              profile.chatId,
              line.id,
              h.div
                .class('tg-shared-row min-w-0 flex-1 py-1.5 pl-3')
                .children(
                  media.kind === 'document'
                    ? file(model, media, false, h)
                    : listen(model, profile.chatId, line, media, h),
                ),
              h,
            )
          }),
        )
  return h.div.children(
    items.length === 0
      ? h.p
          .class('m-0 px-4 py-8 text-center text-[14px] text-tg-muted')
          .children(
            profile.status === 'Loading'
              ? t('Loading…')
              : profile.status === 'Failed'
                ? t('Could not load these')
                : t(EMPTY[profile.tab]),
          )
      : list,
    profile.next !== undefined && items.length > 0
      ? moreButton(profile.status === 'Loading', h)
      : null,
  )
}

/**
 * A shared item's row with a way to its message: a button at its end that
 * opens the chat there, as Telegram's "Show in chat".
 */
const withShowInChat = (
  key: string,
  chatId: string,
  messageId: string | undefined,
  row: View.Input<Message>,
  h: Html.H<Message>,
) =>
  h.div
    .key(key)
    .class('flex items-center pr-2')
    .children(
      row,
      messageId === undefined
        ? null
        : h.button
            .class(
              'flex size-9 shrink-0 cursor-pointer items-center justify-center rounded-tg-round border-0 bg-transparent text-tg-muted hover:bg-tg-hover hover:text-tg-primary',
            )
            .attrs({
              type: 'button',
              'aria-label': t('Show in chat'),
              title: t('Show in chat'),
            })
            .on('click', Message.ClickedFoundMessage({ chatId, messageId }))
            .children(showInChatIcon(h)),
    )

/** A tab's next page, when Telegram has more. */
const moreButton = (loading: boolean, h: Html.H<Message>) =>
  h.button
    .class(
      'mx-auto my-3 block cursor-pointer rounded-tg-pill border-0 bg-tg-hover px-4 py-1.5 text-[14px] text-tg-primary',
    )
    .attrs({ type: 'button' })
    .on('click', Message.ClickedMoreShared())
    .children(loading ? t('Loading…') : t('Show more'))

/**
 * A profile's phone number as it is read out: Telegram gives the digits
 * alone, WhatsApp and the others with their "+". A short one has none (a
 * bank's five digits, by SMS).
 */
export const phoneLabel = (phone: string): string =>
  /^\d{7,}$/.test(phone) ? `+${phone}` : phone

/** The profile panel, while one is open for the open chat. */
export const profilePanel = (model: Model, h: Html.H<Message>) => {
  const profile = Option.getOrUndefined(model.profile)
  if (profile === undefined) {
    return null
  }
  const chat = model.accounts
    .flatMap(account => account.chats)
    .find(known => known.id === profile.chatId)
  if (chat === undefined) {
    return null
  }
  const info = profile.info
  const subtitle =
    chat.kind === 'Dialog'
      ? personStatus(model, chat.id)
      : chat.kind === 'Saved'
        ? ''
        : headcount(model, chat.id)
  // The person's card has one too, where a private chat's profile has none.
  const bio = bioOf(
    info,
    chat.kind === 'Dialog' ? model.people.ofChat[chat.id] : undefined,
  )
  const topic = profile.topics.find(known => known.id === profile.topic)
  const tabs = profileTabs(model, chat)
  const infoRow = (label: string, value: string) =>
    value === ''
      ? null
      : factRow(
          label,
          richText(value, withLinks(value, undefined), () => undefined, h),
          h,
        )
  const rooms = profileRooms(model, chat, h)
  const relation = chat.kind === 'Dialog' ? profileRelation(model, chat.id) : ''
  return h.aside
    .class(
      `tg-profile fixed inset-0 z-40 flex flex-col overflow-hidden md:left-auto md:w-[22.5rem] md:shadow-tg-panel lg:static lg:z-auto lg:my-4 lg:mr-4 lg:shrink-0 lg:rounded-tg-panel lg:shadow-tg-list ${SHAPE.ground}`,
    )
    .attrs({
      role: 'complementary',
      'aria-label': t('Profile'),
      'data-no-swipe': '',
    })
    .children(
      h.div.class('flex shrink-0 items-center gap-1 px-2 py-1').children(
        h.button
          .class(SHAPE.round)
          .attrs({ type: 'button', 'aria-label': t('Close profile') })
          .on('click', Message.ClosedProfile())
          .children(closeIcon(h)),
        h.h2.class(`m-0 px-2 ${TYPE.title}`).children(t('Profile')),
      ),
      // Its parts are keyed: the info and a topic come in once loaded, and
      // unkeyed the tabs would take the info's node as it comes, under a
      // press on a tab.
      h.div
        .class(
          'flex min-h-0 flex-1 flex-col gap-4 overflow-y-auto [&>*]:shrink-0',
        )
        .children(
          h.div
            .key('head')
            .class('flex flex-col items-center gap-1 px-4 pt-2 text-center')
            .children(
              // Its photos, large, where the network has them.
              canInChat(model, chat.id, 'profilePhotos') &&
                chat.kind !== 'Saved'
                ? h.button
                    .class(
                      `tg-profile-photo cursor-pointer rounded-tg-avatar border-0 bg-transparent p-0 ${PRESS_WHOLE}`,
                    )
                    .attrs({
                      type: 'button',
                      'aria-label': t('Profile photos'),
                    })
                    .on('click', Message.ClickedProfilePhotos())
                    .children(
                      avatar(model, chat, 'size-[6.5rem] text-[2.25rem]', h),
                    )
                : avatar(model, chat, 'size-[6.5rem] text-[2.25rem]', h),
              h.div
                .class('mt-2 text-[20px] font-semibold')
                .children(
                  ...emojiText(chat.title, h),
                  nameBadge(
                    info?.badge ?? faceFor(model.faces, chat.id).badge,
                    h,
                  ),
                ),
              subtitle === ''
                ? null
                : h.div.class(TYPE.hint).children(subtitle),
              relation === ''
                ? null
                : h.div.class(TYPE.hint).children(relation),
              // A group's or channel's photo, where the network changes it
              // (ownPhotos.ts); the network says when the account may not.
              chatPhotosOn(model, chat)
                ? h.button
                    .class(`mt-3 ${headButton}`)
                    .attrs({ type: 'button', 'aria-label': t('Change photo') })
                    .on('click', Message.ClickedChatOwnPhotos())
                    .children(t('Change photo'))
                : null,
              chat.kind === 'Dialog' ? profilePerson(model, chat.id, h) : null,
            ),
          profileGroup(
            { key: 'info', class: 'tg-profile-info' },
            [
              bioRow(bio, profile.wholeBio === true, chat.kind === 'Dialog', h),
              infoRow(
                t('Username'),
                (info?.username ?? '') === '' ? '' : `@${info?.username}`,
              ),
              infoRow(t('Phone'), phoneLabel(info?.phone ?? '')),
              ...personFacts(model, chat.id).map(([label, value]) =>
                infoRow(label, value),
              ),
              // What they say about now.
              statusFact(model, chat, h),
            ],
            h,
          ),
          // What the account may look at and change here (roomsView.ts), a
          // note on a person, a group's events (asideView.ts).
          profileGroup(
            { key: 'rooms', class: 'tg-profile-rooms' },
            [...rooms.rows, ...profileAside(model, chat, h)],
            h,
          ),
          // Their other accounts, once joined (addressBookView.ts).
          alsoOn(model, chat.id, h),
          ghostSection(model, chat, h),
          profileGroup(
            { key: 'chat' },
            [
              chat.kind === 'Dialog' ? chatThemeRow(model, chat.id, h) : null,
              chat.kind === 'Dialog' ? chatKeyButton(model, chat.id, h) : null,
              exportButton(model, chat.id, h),
              shortcutButton(model, chat.id, h),
            ],
            h,
          ),
          profileGroup(
            { key: 'losses', class: 'tg-profile-rooms' },
            rooms.losses,
            h,
          ),
          topic === undefined
            ? null
            : h.div
                .key('topic')
                .class(
                  'mx-3 flex items-center gap-2 rounded-tg-card bg-tg-panel px-4 py-1',
                )
                .children(
                  h.span
                    .class('min-w-0 flex-1 truncate text-[14px] text-tg-text')
                    .children(
                      ...emojiText(
                        t('Saved from {topic}', { topic: topic.title }),
                        h,
                      ),
                    ),
                  h.button
                    .class(SHAPE.round)
                    .attrs({
                      type: 'button',
                      'aria-label': t('Show all saved messages'),
                    })
                    .on('click', Message.ClickedSavedTopic({}))
                    .children(closeIcon(h)),
                ),
          // The tabs stay at the top while their list scrolls.
          ...(tabs.length === 0
            ? []
            : [
                h.div
                  .key('tabs')
                  .class(
                    `sticky top-0 z-1 flex gap-1 overflow-x-auto border-b border-tg-border bg-tg-panel px-2 ${SIDE_SCROLL}`,
                  )
                  .attrs({ role: 'tablist', 'aria-label': t('Shared media') })
                  .children(
                    ...tabs.map(tab => {
                      const members = profile.info?.members ?? 0
                      const count =
                        tab === 'members'
                          ? members > 0
                            ? members
                            : undefined
                          : profile.counts[tab]
                      return h.button
                        .key(tab)
                        .class(
                          `shrink-0 cursor-pointer border-0 border-b-2 bg-transparent px-2.5 py-2.5 text-[14px] font-medium ${
                            tab === profile.tab
                              ? 'border-tg-primary text-tg-primary'
                              : 'border-transparent text-tg-muted'
                          }`,
                        )
                        .attrs({
                          type: 'button',
                          role: 'tab',
                          'aria-selected':
                            tab === profile.tab ? 'true' : 'false',
                          'aria-label': t(TAB_LABELS[tab]),
                        })
                        .on('click', Message.ClickedProfileTab({ tab }))
                        .children(
                          t(TAB_LABELS[tab]),
                          count === undefined || tab === 'chats'
                            ? null
                            : h.span
                                .class('ml-1 text-[12px] opacity-70')
                                .children(String(count)),
                        )
                    }),
                  ),
                h.div
                  .key('panel')
                  .class('tg-profile-tab -mt-4 grow bg-tg-panel pb-4')
                  .attrs({
                    role: 'tabpanel',
                    'aria-label': t(TAB_LABELS[profile.tab]),
                  })
                  .children(tabContent(model, h)),
              ]),
        ),
    )
}
