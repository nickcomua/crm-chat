/** The menu over the chat list: places to go to, things to begin, what is
 *  done to the list, and the app itself, with a line between them. */
import type { Html } from 'effect/ui/html'

import { accountsWith } from './accountManager'
import { foundFrom } from './aside'
import { buildLabel } from './build'
import {
  archiveIcon,
  bookmarkIcon,
  channelIcon,
  checkIcon,
  checksIcon,
  mentionIcon,
  moonIcon,
  musicIcon,
  pencilIcon,
  plusIcon,
  refreshIcon,
  settingsIcon,
  starIcon,
  storyIcon,
  sunIcon,
  timerIcon,
  userIcon,
  userPlusIcon,
  usersIcon,
} from './icons'
import type { Model } from './main'
import { MENU, MENU_ITEM, menuLabel, menuLine } from './menuParts'
import { Message } from './message'
import { can, networksOf } from './networks'
import { storyAccounts } from './ownStories'
import { groupAccounts, peopleAccounts } from './people'
import {
  canBeChosen,
  channelAccounts,
  forumAccounts,
  unreadChats,
} from './rooms'
import { ownAuthors } from './storyPlaces'
import { t } from './words'

type H = Html.H<Message>
type Entry = ReturnType<typeof entry> | null

const entry = (
  icon: Parameters<typeof menuLabel>[0],
  label: string,
  message: Message,
  h: H,
  disabled = false,
) =>
  h.button
    .key(label)
    .class(MENU_ITEM)
    .attr('type', 'button')
    .disabled(disabled)
    .on('click', message)
    .children(menuLabel(icon, label, h))

const places = (model: Model, h: H): ReadonlyArray<Entry> => {
  const found = foundFrom(model)
  const archives = networksOf(model.accounts).some(network =>
    can(network, 'archive', model.reportedFeatures),
  )
  return [
    accountsWith(model, 'savedMessages').length > 0
      ? entry(
          bookmarkIcon(h),
          t('Saved messages'),
          Message.ClickedSavedMessages(),
          h,
        )
      : null,
    accountsWith(model, 'starMessages').length > 0
      ? entry(starIcon(h), t('Starred messages'), Message.ClickedStarred(), h)
      : null,
    model.archiveOpen || archives
      ? entry(
          archiveIcon(h),
          model.archiveOpen ? t('All chats') : t('Archived chats'),
          Message.ClickedArchive(),
          h,
        )
      : null,
    // Contacts and joined people (addressBookView.ts).
    entry(userIcon(h), t('Contacts'), Message.ClickedContacts(), h),
    // The music library (libraryView.ts).
    entry(musicIcon(h), t('Music'), Message.ClickedLibrary(), h),
    found === undefined
      ? null
      : entry(
          mentionIcon(h),
          t('Mentions and kept messages'),
          Message.OpenedFound(found),
          h,
        ),
    entry(
      timerIcon(h),
      t('Reminders and snoozed'),
      Message.ClickedLaterList(),
      h,
    ),
  ]
}

const beginnings = (model: Model, h: H): ReadonlyArray<Entry> => {
  const [channel] = channelAccounts(model)
  const [forum] = forumAccounts(model)
  return [
    // Someone by name, username or number (peopleView.ts).
    peopleAccounts(model).length > 0
      ? entry(pencilIcon(h), t('New chat'), Message.ClickedNewChat(), h)
      : null,
    groupAccounts(model).length > 0
      ? entry(usersIcon(h), t('New group'), Message.ClickedNewGroup(), h)
      : null,
    channel === undefined
      ? null
      : entry(
          channelIcon(h),
          t('New channel'),
          Message.OpenedRoom({
            view: 'channel',
            chatId: '',
            accountId: channel.id,
          }),
          h,
        ),
    forum === undefined
      ? null
      : entry(
          usersIcon(h),
          t('New server'),
          Message.OpenedRoom({
            view: 'forum',
            chatId: '',
            accountId: forum.id,
          }),
          h,
        ),
    ...ownAuthors(model).map(({ accountId, person }) =>
      entry(
        storyIcon(h),
        ownAuthors(model).length === 1
          ? t('Your stories')
          : t('Your stories: {account}', { account: person.name }),
        Message.ClickedStoriesOf({ accountId, user: person.user }),
        h,
      ),
    ),
    storyAccounts(model).length > 0
      ? entry(plusIcon(h), t('Add a story'), Message.ClickedAddStory(), h)
      : null,
  ]
}

const listEntries = (model: Model, h: H): ReadonlyArray<Entry> => [
  model.faces.some(face => canBeChosen(model, face.id))
    ? entry(checkIcon(h), t('Choose chats'), Message.ClickedChooseChats({}), h)
    : null,
  unreadChats(model).length > 0
    ? entry(checksIcon(h), t('Mark all as read'), Message.ClickedReadAll(), h)
    : null,
  entry(
    refreshIcon(h),
    t('Refresh chats'),
    Message.ClickedRefresh(),
    h,
    model.status === 'Busy' || model.accounts.length === 0,
  ),
]

const appEntries = (model: Model, h: H): ReadonlyArray<Entry> => [
  entry(userPlusIcon(h), t('Accounts'), Message.ClickedAccounts(), h),
  entry(settingsIcon(h), t('Settings'), Message.ClickedSettings(), h),
  model.theme === 'Night'
    ? entry(sunIcon(h), t('Day mode'), Message.ClickedTheme(), h)
    : entry(moonIcon(h), t('Night mode'), Message.ClickedTheme(), h),
]

export const mainMenu = (model: Model, h: H) => {
  const groups = [places, beginnings, listEntries, appEntries]
    .map(entries => entries(model, h).filter(one => one !== null))
    .filter(entries => entries.length > 0)
  return h.div
    .class(
      `${MENU} absolute top-12 left-0 z-40 max-h-[calc(100dvh-4.5rem)] w-64 overflow-y-auto overscroll-contain`,
    )
    .attrs({ role: 'menu', 'aria-label': t('Menu') })
    .children(
      groups.flatMap((entries, at) => [
        at === 0 ? null : menuLine(`line-${at}`, h),
        ...entries,
      ]),
      // Which build this is, as the menu's last line.
      h.div
        .key('build')
        .class(
          'tg-build mt-1 border-t border-tg-border px-4 pt-2 pb-1 text-[12.5px] text-tg-muted select-text',
        )
        .attr('aria-label', t('Build'))
        .children(`crm-chat ${buildLabel()}`),
    )
}
