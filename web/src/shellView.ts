import * as Array from 'effect/Array'
import * as Option from 'effect/Option'
import { Mount, type View } from 'effect/ui'
import { Html } from 'effect/ui/html'
import { VirtualList } from 'effect/ui/kit'

import { accountName, accountsWith } from './accountManager'
import { accountTroubles, chatOffline, emptyListText } from './accountTrouble'
import { activityLabel } from './activity'
import { oneRowEach, rowFace, sameRow } from './addressBookState'
import { mergedPeople, networkSwitch } from './addressBookView'
import { foundFrom } from './aside'
import { attachButton } from './attachMenu'
import {
  botKeyboard,
  commandList,
  composerBotButtons,
  keyboardHint,
  startBar,
} from './bots'
import { buildLabel } from './build'
import {
  carriageMark,
  carriageStatus,
  composerHint,
  goesEncrypted,
} from './carriage'
import {
  type StoredFace,
  durationLabel,
  faceFor,
  facesById,
  kindStatus,
  shownText,
} from './chatFace'
import { timerLabel } from './dates'
import { canDeleteChat, deleteChatLabel } from './deleteChat'
import { deletedMenuItem } from './deletedView'
import { shownAccounts } from './duplicates'
import { EmojiField } from './emojiField'
import { formattingBar } from './formatting'
import { foundIn } from './foundText'
import type { Chat } from './generated/core'
import { type SwipeEvent, SwipeGestures } from './gestures'
import { ghostWhy, ghostWith } from './ghost'
import { ghostChoiceLabel, ghostMenuEntries, hasGhostPerson } from './ghostView'
import {
  archiveIcon,
  backIcon,
  bellIcon,
  bellOffIcon,
  bookmarkIcon,
  channelIcon,
  checkIcon,
  checksIcon,
  editIcon,
  emojiIcon,
  folderIcon,
  ghostIcon,
  hamburgerIcon,
  lockIcon,
  moonIcon,
  moreIcon,
  musicIcon,
  networkIcon,
  pinIcon,
  plusIcon,
  quoteIcon,
  refreshIcon,
  searchIcon,
  sendIcon,
  settingsIcon,
  spamIcon,
  starIcon,
  storyIcon,
  sunIcon,
  switchCameraIcon,
  timerIcon,
  trashIcon,
  upIcon,
  userPlusIcon,
  usersIcon,
  videoMessageIcon,
  voiceIcon,
} from './icons'
import { joinBar, joinable, requestsButton, requestsList } from './join'
import { dueRow, isSnoozed } from './later'
import { linkCardBar } from './linkCard'
import type { Model } from './main'
import { avatar } from './mediaView'
import { Message } from './message'
import { namesakeAccount } from './namesakes'
import {
  type Feature,
  type Network,
  accountOfChat,
  autoDeleteTimes,
  can,
  canHere,
  canInChat,
  folderTab,
  networkName,
  networkOfChat,
  networkTab,
  networksOf,
  selectedNetwork,
  showsBadges,
  tabFolder,
  tabNetwork,
} from './networks'
import {
  byOrder,
  chatRowKeys,
  chatSearchBar,
  composerBar,
  composerPanel,
  connectionStatus,
  previewText,
  selectionHeader,
} from './overlays'
import { storyAccounts } from './ownStories'
import { groupAccounts } from './people'
import { networkSearch } from './peopleView'
import { pinnedBar } from './pins'
import { sharingBar, sharingList } from './placesView'
import { playerSlot } from './player'
import { canCreatePoll, pollIcon } from './pollView'
import { personStatus, statusOffAt } from './presence'
import { profilePanel } from './profileView'
import { swiped } from './reactions'
import { faceHere, isUnread, shownFace } from './readHere'
import { RecordButton, type RecordGesture, recordHint } from './recordButton'
import { remembered } from './remembered'
import { emojiText } from './richText'
import {
  canBeChosen,
  channelAccounts,
  folderAccounts,
  forumAccounts,
  headcount,
  replyAccounts,
  unreadChats,
} from './rooms'
import { chosenBar, nameBadge } from './roomsView'
import { scheduledIcon } from './schedule'
import { SIDE_SCROLL } from './sideScroll'
import { simBar } from './sims'
import { canReportSpam, reportSpamLabel } from './spam'
import { storyRow } from './storiesView'
import { ownAuthors, ringedAvatar, storiesOfChat } from './storyPlaces'
import { offered, suggestionList, written } from './suggest'
import { threadView } from './threadView'
import {
  baseChatId,
  isThread,
  isTopic,
  isTopicList,
  openChatOf,
  threadStatus,
} from './topics'
import { rowPreview, topicListPane } from './topicsView'
import { unreadDot, unreadLabel, unreadSaid } from './unreadBadge'
import { RecordVideo, VIDEO_NOTE_LIMIT_S } from './videoRecorder'
import { type RecordEvent, RecordVoice } from './voiceRecorder'
import { silent } from './webKitGtk'
import { personPanel } from './whoView'
import { english, locale, t } from './words'
import {
  closedBar,
  closedChat,
  refusal,
  takes,
  waitBadge,
  waitIn,
} from './writing'

const kindFolders = [
  english('All'),
  english('Personal'),
  english('Groups'),
  english('Channels'),
] as const

/**
 * The folder tabs: All, then a tab per network once the accounts are on more
 * than one, then every account's Telegram folders, as Telegram's apps show
 * them, with the account's name once two accounts have some. Accounts with
 * no folders get tabs by chat kind, and so does a list of several accounts'
 * chats (a folder holds one account's chats only).
 */
type FolderTab = {
  readonly key: string
  readonly title: string
  // The app's own word, said in its language; a folder's name is the person's.
  readonly ours?: true
  readonly network?: Network
}

/** A folder tab as it is shown. */
export const tabTitle = ({ title, ours }: FolderTab): string =>
  ours === true ? t(title) : title

export const folderTabs = remembered(
  ['accounts', 'connection', 'folders'],
  (model): ReadonlyArray<FolderTab> => {
    const accounts = shownAccounts(model)
    const withFolders = accounts.filter(
      account => (model.folders[account.id] ?? []).length > 0,
    )
    const networks = networksOf(model.accounts)
    return [
      { key: 'All', title: 'All', ours: true },
      ...(networks.length > 1
        ? networks.map(network => ({
            key: networkTab(network),
            title: networkName[network],
            network,
          }))
        : []),
      ...(withFolders.length === 0 || accounts.length > 1
        ? kindFolders
            .slice(1)
            .map(key => ({ key, title: key, ours: true as const }))
        : []),
      ...withFolders.flatMap(account =>
        (model.folders[account.id] ?? []).map(folder => ({
          key: folderTab(account.id, folder.id),
          title:
            withFolders.length > 1
              ? `${folder.title || t('Folder')} · ${account.title}`
              : folder.title || english('Folder'),
          // A folder without a name.
          ...(folder.title === '' && withFolders.length === 1
            ? { ours: true as const }
            : {}),
        })),
      ),
    ]
  },
)

/** The folder tab shown: the chosen one, or All once it is gone. */
export const activeFolder = (
  model: Pick<Model, 'accounts' | 'connection' | 'folders' | 'folder'>,
): string =>
  folderTabs(model).some(tab => tab.key === model.folder) ? model.folder : 'All'

/** Whether a chat is in a folder tab. */
const inFolder = (
  model: Pick<Model, 'accounts' | 'faces'>,
  chat: Chat,
  folder: string,
): boolean => {
  if (folder === 'All') {
    return true
  }
  const network = tabNetwork(folder)
  if (network !== undefined) {
    return accountOfChat(model.accounts, chat.id)?.network === network
  }
  const telegram = tabFolder(folder)
  if (telegram !== undefined) {
    return (
      accountOfChat(model.accounts, chat.id)?.id === telegram.accountId &&
      faceFor(model.faces, chat.id).folders?.includes(telegram.folderId) ===
        true
    )
  }
  return folderFor(chat.kind) === folder
}

/**
 * Chats in each folder with unread messages, not muted, as its tab counts; a
 * person joined across networks once, with "One row per person".
 */
const unreadByFolder = remembered(
  [
    'accounts',
    'connection',
    'folders',
    'faces',
    'later',
    'settings',
    'addressBook',
    'readHere',
  ],
  (model): ReadonlyMap<string, number> => {
    const unread = listedChats(model).filter(chat => {
      const face = shownFace(model, chat.id)
      return isUnread(face) && !isSnoozed(model, chat.id) && face.muted !== true
    })
    return new Map(
      folderTabs(model).map(({ key }) => [
        key,
        oneRowEach(
          mergedPeople(model),
          unread.filter(
            chat =>
              inFolder(model, chat, key) &&
              (tabFolder(key) !== undefined || !isArchived(model, chat.id)),
          ),
        ).length,
      ]),
    )
  },
)

const folderFor = (kind: Chat['kind']): 'Personal' | 'Groups' | 'Channels' =>
  kind === 'Group' ? 'Groups' : kind === 'Channel' ? 'Channels' : 'Personal'

const listHidden = (open: boolean): string => (open ? 'hidden md:flex' : 'flex')

const paneHidden = (open: boolean): string => (open ? 'flex' : 'hidden md:flex')

// Thin scrollbars in the theme's muted colour. `tg-scroll` marks scroll
// areas for tests. Overscroll stays inside, so pulling at the top of a list
// on a phone scrolls it instead of reloading the page.
const scrollClass =
  'tg-scroll overscroll-contain [scrollbar-color:color-mix(in_srgb,var(--tg-muted)_45%,transparent)_transparent] [scrollbar-width:thin] [&::-webkit-scrollbar]:w-1.5 [&::-webkit-scrollbar-thumb]:rounded-[3px] [&::-webkit-scrollbar-thumb]:bg-[color-mix(in_srgb,var(--tg-muted)_45%,transparent)]'

const iconButtonClass =
  'flex size-9 shrink-0 items-center justify-center rounded-tg-round text-tg-muted hover:bg-tg-hover'

const menuClass =
  'rounded-tg-menu bg-tg-menu text-tg-text shadow-tg-menu backdrop-blur-[12px]'

const menuItemClass =
  'mx-[0.3rem] flex w-[calc(100%-0.6rem)] items-center gap-[1.1rem] rounded-tg-item px-3 py-[0.45rem] text-left text-[14px] font-medium hover:bg-tg-hover disabled:opacity-50'

const menuDividerClass = 'my-[0.3rem] border-t border-tg-border'

const emptyPillClass =
  'rounded-tg-pill bg-tg-state px-[0.9rem] py-[0.45rem] text-[14px] text-tg-state-text'

// Header, messages and composer share one centred column, as in Telegram
// Web; on a desktop the chat list floats as a card over the wallpaper. The
// height is the visible one (`dvh`): on a phone `100vh` reaches under the
// browser's address bar and hides the composer.
const shellClass =
  'flex h-dvh text-tg-text md:py-(--tg-shell-pad) md:pl-(--tg-shell-pad)'

// No overflow clipping on the card: the menus open past its edge. The
// list's scroll area carries the bottom corners instead.
const listClass =
  'tg-list min-h-0 bg-tg-panel text-tg-text md:rounded-tg-list md:shadow-tg-list'

// Below `md` a submenu opens under its item, as wide as the menu, instead
// of beside the menu, which a phone's width has no room for.
const subMenuBelow =
  'max-md:left-0 max-md:right-0 max-md:top-full max-md:ml-0 max-md:mr-0 max-md:mt-1 max-md:w-auto'

// Text inputs are 16px on a touch screen, whatever its width: iOS zooms the
// page into smaller ones when they take focus.
const inputTextClass = 'text-[15px] pointer-coarse:text-[16px]'

// The composer's row, also the bar that says why nothing can be written.
const composerRowClass =
  'mx-auto flex w-full max-w-[calc(var(--tg-column)+2rem)] shrink-0 gap-2 px-3 pt-1 pb-3 md:px-4 md:pb-4'

const composerClass =
  'tg-composer min-h-[3.375rem] rounded-tg-bar bg-tg-panel text-tg-text shadow-tg-edge'

const sendButtonClass =
  'tg-send flex size-[3.375rem] shrink-0 items-center justify-center rounded-tg-round bg-tg-primary text-tg-primary-text shadow-tg-edge hover:bg-[color-mix(in_srgb,var(--tg-primary)_88%,#000000)]'

// A soft band sweeps across the placeholders while the saved session loads.
const skeletonClass =
  'animate-skeleton-sweep bg-[linear-gradient(90deg,var(--tg-hover)_0%,color-mix(in_srgb,var(--tg-muted)_22%,transparent)_50%,var(--tg-hover)_100%)] bg-size-[200%_100%] motion-reduce:animate-none'

// A chat row. `chat-row` and `chat-row-selected` mark rows for tests and
// for the `group/row` variants of what is inside.
const chatRowBase =
  'chat-row group/row flex items-center gap-(--tg-row-gap) rounded-tg-row px-(--tg-row-x) py-(--tg-row-y) focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-tg-primary pointer-coarse:select-none pointer-coarse:[-webkit-touch-callout:none]'

// A search result row: laid out as a chat row, but not one (no `chat-row`).
const resultRowBase =
  'group/row flex items-center gap-(--tg-row-gap) rounded-tg-row px-(--tg-row-x) py-(--tg-row-y)'

// A dark emoji (a contact's silhouette) is all but lost on the selected
// row's colour: a thin light edge sets each apart.
const DARK_EMOJI =
  '[&_.tg-emoji]:[filter:drop-shadow(0_0_1px_var(--tg-selected-text))_drop-shadow(0_0_1px_var(--tg-selected-text))]'

// What a story ring (storyPlaces.ts) is drawn on there, and its colours.
const RING_ON_CHOSEN =
  '[--tg-ring-ground:var(--tg-selected)] [--tg-ring-seen:var(--tg-ring-chosen-seen)] [--tg-ring-unseen:var(--tg-ring-chosen)]'

const chatRowClass = (selected: boolean, unread: boolean): string =>
  selected
    ? `${chatRowBase} ${RING_ON_CHOSEN} chat-row-selected cursor-pointer bg-tg-selected text-tg-selected-text ${DARK_EMOJI}`
    : `${chatRowBase}${unread ? ' chat-row-unread' : ''} cursor-pointer hover:bg-tg-hover hover:[--tg-ring-ground:var(--tg-hover)]`

const rowMetaClass =
  'chat-row-meta text-tg-muted group-[.chat-row-selected]/row:text-tg-selected-meta'

/**
 * Every account's chats, on every network: they share the one chat list.
 * Chat ids are namespaced by account, so they do not collide.
 */
const listedChats = remembered(
  ['accounts', 'connection'],
  (model): ReadonlyArray<Chat> =>
    shownAccounts(model).flatMap(account => account.chats),
)

/** Also those of an account added twice: one may be open. */
const allChats = (model: Model): ReadonlyArray<Chat> =>
  model.accounts.flatMap(account => account.chats)

/** Whether a chat is in the Archive, as its preview says. */
const isArchived = (model: Pick<Model, 'faces'>, chatId: string): boolean =>
  faceFor(model.faces, chatId).archived === true

/** Saved Messages with nothing in them: known since a list of chats to
 *  forward to asked for them, and a row with no words here. */
const isUnusedSaved = (model: Pick<Model, 'faces'>, chat: Chat): boolean => {
  const face = faceFor(model.faces, chat.id)
  return (
    chat.kind === 'Saved' &&
    face.time === '' &&
    face.preview === '' &&
    (face.draft ?? '') === '' &&
    face.pinned !== true
  )
}

export const shownChats = remembered(
  [
    'accounts',
    'connection',
    'folders',
    'folder',
    'faces',
    'query',
    'archiveOpen',
    'later',
    'settings',
    'addressBook',
  ],
  (model): ReadonlyArray<Chat> => {
    const needle = model.query.trim().toLowerCase()
    const folder = activeFolder(model)
    // Telegram's order: pinned first, then its sort key (newest activity).
    // A search looks in both lists; otherwise one list shows. With "One row
    // per person" a joined person's newest chat stands for their others.
    return oneRowEach(
      mergedPeople(model),
      [
        ...Array.filter(listedChats(model), chat =>
          // In no list of Telegram's (order 0: left, or a channel only looked
          // at from its link): no row, though it may be open.
          faceFor(model.faces, chat.id).order === '0' ||
          (needle === '' && isUnusedSaved(model, chat))
            ? false
            : needle === ''
              ? model.archiveOpen
                ? isArchived(model, chat.id)
                : // Snoozed (later.ts): off the list for now; a search finds it.
                  !isSnoozed(model, chat.id) &&
                  // A Telegram folder holds what it holds, archived or not.
                  (tabFolder(folder) !== undefined
                    ? inFolder(model, chat, folder)
                    : !isArchived(model, chat.id) &&
                      inFolder(model, chat, folder))
              : chat.title.toLowerCase().includes(needle),
        ),
      ].sort(byOrder(model)),
    )
  },
)

// A forum's topic list, a topic or a post's comments too (topics.ts).
export const openChat = (model: Model): Option.Option<Chat> =>
  Option.flatMap(model.maybeOpenChatId, id =>
    openChatOf(model, allChats(model), id),
  )

/** A found message's text with the words looked for marked. */
const foundLine = (text: string, query: string, h: Html.H<Message>) => {
  const [before, match, after] = foundIn(text, query)
  return match === ''
    ? emojiText(before, h)
    : [
        ...emojiText(before, h),
        h.mark
          .class('bg-transparent font-medium text-tg-primary')
          .children(match),
        ...emojiText(after, h),
      ]
}

/**
 * What waits or was refused in a chat, seen from the list: a message that
 * did not go must not look sent there.
 */
const unsent = (face: Pick<StoredFace, 'lines'>, h: Html.H<Message>) => {
  return face.lines.some(line => line.failed !== undefined)
    ? h.span
        .class(
          'flex size-5 shrink-0 items-center justify-center rounded-tg-badge bg-tg-danger text-[12px] font-bold text-tg-danger-text',
        )
        .attrs({ role: 'img', 'aria-label': t('Not sent') })
        .children('!')
    : face.lines.at(-1)?.sending === true
      ? h.span
          .class(
            // The message's own mark; it does not turn here.
            'size-[11px] shrink-0 rounded-full border-[1.5px] border-current border-t-transparent text-tg-muted group-[.chat-row-selected]/row:text-tg-selected-text',
          )
          .attrs({ role: 'img', 'aria-label': t('Sending') })
      : undefined
}

const receipt = (
  unread: number,
  atLeast: boolean | undefined,
  mark: 'none' | 'sent' | 'delivered' | 'read',
  muted: boolean,
  h: Html.H<Message>,
) => {
  if (unread > 0) {
    const label = unreadLabel(unread, atLeast)
    if (label === '') {
      return unreadDot(unreadSaid(unread, atLeast), muted, h)
    }
    // Muted chats count in grey, as Telegram does.
    return h.div
      .class(
        `flex h-5 min-w-5 shrink-0 items-center justify-center rounded-tg-badge px-1.5 text-[11px] font-medium group-[.chat-row-selected]/row:bg-tg-selected-badge group-[.chat-row-selected]/row:text-tg-selected-badge-text ${muted ? 'bg-tg-badge-muted text-tg-badge-text' : 'bg-tg-primary text-tg-primary-text'}`,
      )
      .attrs(
        atLeast === true
          ? { role: 'img', 'aria-label': unreadSaid(unread, atLeast) }
          : {},
      )
      .children(label)
  }
  if (mark === 'read') {
    return h.span
      .class(
        '-mr-0.5 flex shrink-0 text-tg-primary group-[.chat-row-selected]/row:text-tg-selected-text',
      )
      .attrs({ role: 'img', 'aria-label': t('Read') })
      .children(checksIcon(h))
  }
  // Delivered to the other side's device, not read yet: two grey checks.
  if (mark === 'delivered') {
    return h.span
      .class(
        '-mr-0.5 flex shrink-0 text-tg-muted group-[.chat-row-selected]/row:text-tg-selected-text',
      )
      .attrs({ role: 'img', 'aria-label': t('Delivered') })
      .children(checksIcon(h))
  }
  if (mark === 'sent') {
    return h.span
      .class(
        '-mr-0.5 flex shrink-0 text-tg-muted group-[.chat-row-selected]/row:text-tg-selected-text',
      )
      .attrs({ role: 'img', 'aria-label': t('Sent') })
      .children(checkIcon(h))
  }
  return null
}

/** Whether the open chat's menu has anything in it: some networks have none
 *  of what it lists. */
const hasChatMenu = (model: Model, chat: Chat): boolean =>
  (['autoDelete', 'mute', 'firstMessage', 'kept', 'ghost'] as const).some(
    feature => canHere(model, feature),
  ) ||
  canCreatePoll(model, chat) ||
  canReportSpam(model, chat) ||
  canDeleteChat(model, chat)

const menuLabel = (
  icon: View.Input<Message>,
  label: string,
  h: Html.H<Message>,
  danger = false,
) => [
  h.span
    .class(
      `flex w-5 shrink-0 justify-center ${danger ? 'text-tg-danger' : 'text-tg-muted'}`,
    )
    .children(icon),
  h.span.children(label),
]

const menuButton = (
  icon: View.Input<Message>,
  label: string,
  message: Message,
  h: Html.H<Message>,
) =>
  h.button
    .class(menuItemClass)
    .on('click', message)
    .children(...menuLabel(icon, label, h))

// Live level bars while recording, newest on the right.
const RECORDING_BARS = 40

type Recording = {
  readonly kind: 'Voice' | 'Video'
  readonly send: boolean
  readonly elapsed: number
  readonly levels: ReadonlyArray<number>
  readonly held: boolean
  readonly cancelling: boolean
}

/**
 * The composer while a voice or round video message records, as in
 * Telegram: a pulsing red dot and the time; for a voice message the
 * microphone's level as bars. While the button is held: "Slide to cancel"
 * (let go far to the left, it is cancelled); once locked: Cancel. A voice
 * message's recorder runs on this element (a round video's on its circle,
 * `roundRecorder`): removing it (Cancel, another chat) discards the
 * recording; Send asks it for the file.
 */
const recordingBar = (recording: Recording, h: Html.H<Message>) => {
  const voice = recording.kind === 'Voice'
  const levels = [
    ...Array.makeBy(
      Math.max(0, RECORDING_BARS - recording.levels.length),
      () => 0,
    ),
    ...recording.levels,
  ]
  const tenths = Math.floor((recording.elapsed * 10) % 10)
  const bar = h.div
    .key(voice ? 'recording' : 'recording-video')
    .class(`${composerClass} flex h-12 min-w-0 flex-1 items-center gap-3 px-3`)
    .attrs({
      role: 'status',
      'aria-label': voice
        ? t('Recording voice message')
        : t('Recording video message'),
    })
    .children(
      h.span
        .class(
          'size-2.5 shrink-0 animate-recording-pulse rounded-full bg-tg-danger',
        )
        .attr('aria-hidden', 'true'),
      h.span
        .class('min-w-14 text-[15px] tabular-nums')
        .children(`${durationLabel(Math.floor(recording.elapsed))},${tenths}`),
      voice
        ? h.div
            .class(
              'flex h-6 min-w-0 flex-1 items-center gap-0.5 overflow-hidden',
            )
            .attr('aria-hidden', 'true')
            .children(
              ...levels.map(level =>
                h.span
                  .class(
                    'tg-recording-level w-[3px] shrink-0 rounded-[2px] bg-tg-primary transition-[height] duration-100 ease-[ease]',
                  )
                  .style({
                    height: `${Math.round(3 + Math.min(1, level * 2.5) * 19)}px`,
                  }),
              ),
            )
        : h.span.class('min-w-0 flex-1'),
      recording.held
        ? h.span
            .class(
              `tg-recording-hint shrink-0 text-[14px] ${recording.cancelling ? 'font-semibold text-tg-danger' : 'text-tg-muted'}`,
            )
            .children(
              recording.cancelling
                ? t('Release to cancel')
                : t('‹ Slide to cancel'),
            )
        : h.button
            .class(
              'cursor-pointer border-0 bg-transparent text-[15px] font-semibold text-tg-primary',
            )
            .attrs({ type: 'button' })
            .on('click', Message.ClickedCancelRecording())
            .children(t('Cancel')),
    )
  return voice
    ? bar.onMount(
        RecordVoice({ send: recording.send }).pipe(
          Mount.map((event: RecordEvent) =>
            event.kind === 'level'
              ? Message.RecordingTicked({
                  elapsed: event.elapsed,
                  level: event.level,
                })
              : event.kind === 'done'
                ? Message.RecordedVoice({
                    file: event.file,
                    duration: event.duration,
                    waveform: event.waveform,
                  })
                : Message.RecordingFailed({ error: event.error }),
          ),
        ),
      )
    : bar
}

// The ring round the camera's circle: a 48-unit radius in a 100-unit box.
const ROUND_RING = 2 * Math.PI * 48

/**
 * The circle a round video message records in, over the thread, as in
 * Telegram: the camera (mirrored, as a mirror shows a face) and a ring
 * that fills to the minute. Its recorder runs on it (`RecordVideo`):
 * removing it discards the recording; Send asks it for the file.
 */
const roundRecorder = (model: Model, h: Html.H<Message>) => {
  const recording = Option.getOrUndefined(model.recording)
  if (recording === undefined || recording.kind !== 'Video') {
    return null
  }
  const filled = Math.min(1, recording.elapsed / VIDEO_NOTE_LIMIT_S)
  // The circle and, at its foot, Telegram's camera flip, outside its clip.
  return h.div.class('relative z-20 h-0').children(
    h.div
      .class(
        'absolute bottom-3 left-1/2 size-[min(72vw,46dvh,22rem)] -translate-x-1/2',
      )
      .children(
        h.div
          .class(
            'tg-round-recorder relative size-full rounded-full bg-black shadow-[0_2px_16px_rgba(0,0,0,0.35)] [clip-path:circle(50%)]',
          )
          .attrs({ role: 'img', 'aria-label': t('Camera') })
          .onMount(
            RecordVideo({ send: recording.send, front: recording.front }).pipe(
              Mount.map(event =>
                event.kind === 'tick'
                  ? Message.VideoTicked({ elapsed: event.elapsed })
                  : event.kind === 'done'
                    ? Message.RecordedVideo({
                        file: event.file,
                        duration: event.duration,
                        side: event.side,
                        ...(event.still === undefined
                          ? {}
                          : { still: event.still }),
                      })
                    : event.kind === 'cameras'
                      ? Message.FoundCameras({ count: event.count })
                      : event.kind === 'facing'
                        ? Message.FacedCamera({ front: event.front })
                        : Message.RecordingFailed({ error: event.error }),
              ),
            ),
          )
          .children(
            h.video
              // The front camera as a mirror shows a face; the back one as
              // it is.
              .class(
                `size-full object-cover ${recording.front ? '-scale-x-100' : ''}`,
              )
              .attrs({ playsinline: '', autoplay: '' })
              .prop('muted', silent().muted)
              .prop('volume', silent().volume),
            h.svg
              .attrs({
                class:
                  'pointer-events-none absolute inset-0 size-full -rotate-90',
                viewBox: '0 0 100 100',
                'aria-hidden': 'true',
              })
              .children(
                h.circle.attrs({
                  cx: '50',
                  cy: '50',
                  r: '48',
                  class:
                    'fill-none stroke-white stroke-[1.5] [transition:stroke-dashoffset_0.1s_linear]',
                  'stroke-dasharray': ROUND_RING.toFixed(1),
                  'stroke-dashoffset': (ROUND_RING * (1 - filled)).toFixed(1),
                }),
              ),
          ),
        recording.cameras > 1
          ? h.button
              .key('flip')
              .class(
                'absolute bottom-1 left-1 flex size-11 cursor-pointer items-center justify-center rounded-tg-round border-0 bg-[rgba(0,0,0,0.55)] text-white backdrop-blur-[6px] hover:bg-[rgba(0,0,0,0.7)]',
              )
              .attrs({
                type: 'button',
                'aria-label': t('Switch camera'),
                title: t('Switch camera'),
                // A tap here is not the chat's swipe.
                'data-no-swipe': '',
              })
              .on('click', Message.ClickedFlipCamera())
              .children(switchCameraIcon(h))
          : null,
      ),
  )
}

/**
 * The record button, as Telegram's: a microphone or a camera (a click
 * switches), held to record; while a recording goes on, Send. Its gestures
 * (`RecordButton`) stay on it while a recording is held, so it hears the
 * button let go, and they alone judge a click: the one that ends a hold or
 * a lock does not send. While held, a lock above it shows where to drag.
 */
const recordButton = (model: Model, h: Html.H<Message>) => {
  const recording = Option.getOrUndefined(model.recording)
  const mode = recording?.kind ?? model.recordMode
  const label =
    recording === undefined
      ? mode === 'Voice'
        ? t('Record voice message')
        : t('Record video message')
      : recording.kind === 'Voice'
        ? t('Send voice message')
        : t('Send video message')
  const button = h.button
    .class(`${sendButtonClass} touch-none select-none`)
    .attrs({
      type: 'button',
      'aria-label': label,
      // A hold drags: not the chat's swipe back or reply.
      'data-no-swipe': '',
      ...(recording === undefined ? { title: recordHint(mode) } : {}),
    })
    .onMount(
      RecordButton({}).pipe(
        Mount.map((gesture: RecordGesture) =>
          gesture.kind === 'tap'
            ? Message.TappedRecordButton()
            : gesture.kind === 'start'
              ? Message.HeldRecord()
              : gesture.kind === 'lock'
                ? Message.LockedRecording()
                : gesture.kind === 'release'
                  ? Message.ReleasedRecording({ cancel: gesture.cancel })
                  : gesture.kind === 'drag'
                    ? Message.DraggedRecording({
                        cancelling: gesture.cancelling,
                      })
                    : Message.PressedRecordKey(),
        ),
      ),
    )
    .children(
      recording !== undefined && !recording.held
        ? sendIcon(h)
        : mode === 'Voice'
          ? voiceIcon(h)
          : videoMessageIcon(h),
    )
  return h.span
    .class('relative flex shrink-0')
    .children(
      recording?.held === true
        ? h.span
            .class(
              'tg-record-lock pointer-events-none absolute bottom-[calc(100%+0.75rem)] left-1/2 flex -translate-x-1/2 flex-col items-center gap-1 rounded-tg-pill bg-tg-panel px-2 py-2 text-tg-muted shadow-tg-edge',
            )
            .attr('aria-hidden', 'true')
            .children(lockIcon(h), h.span.class('text-[11px]').children('▲'))
        : null,
      button,
    )
}

const iconButton = (
  label: string,
  pressed: boolean,
  message: Message,
  icon: View.Input<Message>,
  h: Html.H<Message>,
) =>
  h.button
    .class(iconButtonClass)
    .attrs({
      'aria-label': label,
      'aria-pressed': pressed ? 'true' : 'false',
    })
    .on('click', message)
    .children(icon)

/** Who is doing what in a chat ("typing…"), '' when nobody is (activity.ts). */
const doingIn = (model: Model, chat: Chat): string =>
  activityLabel(model.activity, chat.id, chat.kind === 'Group')

/**
 * An avatar with its chat's network's mark on its corner, once the accounts
 * are on more than one network (`showsBadges`), as Telegram marks a user
 * online. Monochrome: the list's text colour on a ring of the row's.
 */
const withBadge = (
  model: Model,
  chat: Chat,
  face: View.Input<Message>,
  h: Html.H<Message>,
) => {
  const network = accountOfChat(model.accounts, chat.id)?.network
  if (network === undefined || !showsBadges(model.accounts)) {
    return face
  }
  return h.span.class('relative flex shrink-0').children(
    face,
    h.span
      .class(
        'tg-network-badge absolute -right-0.5 -bottom-0.5 flex size-[1.35rem] items-center justify-center rounded-tg-badge bg-tg-text text-tg-panel ring-2 ring-tg-panel group-hover/row:ring-tg-hover group-[.chat-row-selected]/row:bg-tg-selected-text group-[.chat-row-selected]/row:text-tg-selected group-[.chat-row-selected]/row:ring-tg-selected',
      )
      .attrs({ role: 'img', 'aria-label': networkName[network] })
      .children(networkIcon(h, network, 'size-[0.8rem]')),
  )
}

/** A row pressed: opened, or ticked while several are being chosen. */
const pressedRow = (model: Model, chatId: string): Message =>
  Option.isSome(model.rooms.chosen)
    ? Message.ToggledChosenChat({ chatId })
    : Message.ClickedChat({ id: chatId })

/** A row's own state: ticked while choosing, and dragged where pinned. */
const chosenAttrs = (
  model: Model,
  chatId: string,
): Readonly<Record<string, string>> => ({
  ...Option.match(model.rooms.chosen, {
    onNone: () => ({}),
    onSome: chosen => ({
      'aria-selected': chosen.includes(chatId) ? 'true' : 'false',
    }),
  }),
  ...(facesById(model.faces).get(chatId)?.pinned === true &&
  canInChat(model, chatId, 'orderPins')
    ? { draggable: 'true' }
    : {}),
})

/**
 * What a row says where the words of its last message are not known. Not every
 * network tells them after a start: a chat is called empty only where nothing
 * hints at a message in it.
 */
export const wordless = (face: Omit<StoredFace, 'id'>): string => {
  if (face.unread > 0 || (face.mentions ?? 0) > 0) {
    return t('New messages')
  }
  const hinted =
    face.markedUnread === true ||
    face.unreadAtLeast === true ||
    face.time !== '' ||
    (face.date ?? 0) > 0 ||
    face.lines.length > 0 ||
    (face.readInbox ?? '') !== '' ||
    (face.readOutbox ?? '') !== ''
  return hinted ? '' : t('No messages yet')
}

const chatRowContent = (model: Model, chat: Chat, h: Html.H<Message>) => {
  // A joined person's row: every chat's unread added up (addressBookState.ts).
  const joined = rowFace(mergedPeople(model), chat.id, id => {
    const one = facesById(model.faces).get(id)
    return one === undefined ? undefined : faceHere(model.readHere, one)
  })
  const face = Option.getOrElse(joined, () => shownFace(model, chat.id))
  const account = Option.isSome(joined)
    ? undefined
    : namesakeAccount(model.accounts, () => shownAccounts(model), chat.id)
  const preview =
    face.preview === ''
      ? chat.kind === 'Saved'
        ? ''
        : wordless(face)
      : shownText({ text: face.preview, label: face.label })
  // Like Telegram, an unsent draft replaces the preview, except in the open chat.
  const draft =
    face.draft === undefined ||
    face.draft === '' ||
    Option.contains(model.maybeOpenChatId, chat.id)
      ? undefined
      : face.draft
  // "typing…" replaces both while it lasts, in the accent colour.
  const doing = doingIn(model, chat)
  const { unread } = face
  return [
    // While several are being chosen each has its tick.
    Option.match(model.rooms.chosen, {
      onNone: () => null,
      onSome: chosen =>
        h.span
          .key('tick')
          .class(
            `flex size-5 shrink-0 items-center justify-center rounded-tg-tick border-2 ${chosen.includes(chat.id) ? 'border-tg-primary bg-tg-primary text-tg-primary-text' : 'border-tg-muted text-transparent'}`,
          )
          .attr('aria-hidden', 'true')
          .children('✓'),
    }),
    withBadge(
      model,
      chat,
      ringedAvatar(
        model,
        chat,
        'size-(--tg-row-avatar) text-[1.25rem]',
        h,
        Option.isSome(model.rooms.chosen),
      ),
      h,
    ),
    h.div.class('min-w-0 flex-1').children(
      h.div
        .class('flex items-baseline justify-between gap-3')
        .children(
          h.div
            .class('tg-row-title truncate text-[16px] font-medium')
            .children(...emojiText(chat.title, h), nameBadge(face.badge, h)),
          h.div
            .class(`${rowMetaClass} shrink-0 text-xs`)
            .children(
              account === undefined
                ? null
                : h.span
                    .class(
                      'tg-row-account mr-1.5 inline-block max-w-[7rem] truncate align-bottom',
                    )
                    .children(...emojiText(account, h)),
              carriageMark(face.carriage) === ''
                ? null
                : h.span
                    .class('tg-carriage mr-1.5 font-medium')
                    .children(carriageMark(face.carriage)),
              face.muted === true ? t('Muted') : face.time,
            ),
        ),
      h.div.class('flex items-center justify-between gap-3').children(
        h.div
          .class(`${rowMetaClass} truncate text-[15px]`)
          .children(
            ...(doing !== ''
              ? [
                  h.span
                    .class(
                      'tg-activity text-tg-primary group-[.chat-row-selected]/row:text-tg-selected-text',
                    )
                    .children(doing),
                ]
              : draft === undefined
                ? rowPreview(model, chat.id, face, preview, h)
                : [
                    h.span
                      .class('font-medium text-tg-danger')
                      .children(t('Draft: ')),
                    ...emojiText(draft, h),
                  ]),
          ),
        h.span.class('flex shrink-0 items-center gap-1').children(
          // Telegram's "@" beside the count: somebody named this account.
          unread > 0 && (face.mentions ?? 0) > 0
            ? h.span
                .class(
                  'flex size-5 shrink-0 items-center justify-center rounded-tg-badge bg-tg-primary text-[12px] font-semibold text-tg-primary-text group-[.chat-row-selected]/row:bg-tg-selected-badge group-[.chat-row-selected]/row:text-tg-selected-badge-text',
                )
                .attrs({ role: 'img', 'aria-label': t('Mentioned') })
                .children('@')
            : null,
          face.unread === 0 && face.markedUnread === true
            ? // Marked unread by hand.
              unreadDot(t('Marked unread'), face.muted === true, h)
            : ((unread > 0 ? undefined : unsent(face, h)) ??
                receipt(
                  unread,
                  face.unreadAtLeast,
                  face.receipt,
                  face.muted === true,
                  h,
                )),
          face.unread === 0 && face.pinned === true
            ? h.span
                .class(`${rowMetaClass} flex shrink-0`)
                .attrs({ role: 'img', 'aria-label': t('Pinned') })
                .children(pinIcon(h))
            : null,
        ),
      ),
    ),
  ] as const
}

/**
 * What the list's search left out: the networks whose clients do not search
 * their messages, those asked only on Enter, those of which only this
 * device's messages are searched, and the accounts that could not be asked.
 * Without it a word that is in a chat there reads as in none.
 */
const searchNote = (model: Model): string => {
  const has = (feature: Feature) => (network: Network) =>
    can(network, feature, model.reportedFeatures)
  const unsearched = networksOf(model.accounts).filter(
    network => !has('search')(network),
  )
  const searched = networksOf(model.accounts).filter(has('search'))
  const partly = searched.filter(network => !has('wholeSearch')(network))
  const onEnter = searched.filter(has('searchOnEnter'))
  const entered =
    model.search.entered === true && model.search.query === model.query.trim()
  // Its forums are searched from inside only.
  const outside = onEnter.filter(network =>
    model.faces.some(
      face => face.forum === true && networkOfChat(model, face.id) === network,
    ),
  )
  const failed = networksOf(
    model.accounts.filter(account => model.search.failed.includes(account.id)),
  )
  const names = (networks: ReadonlyArray<Network>): string =>
    new Intl.ListFormat(locale()).format(
      networks.map(network => networkName[network]),
    )
  return [
    onEnter.length === 0 || entered
      ? ''
      : t('Press Enter to search {names}.', { names: names(onEnter) }),
    failed.length === 0
      ? ''
      : t('Could not search {names}.', { names: names(failed) }),
    partly.length === 0
      ? ''
      : t('On {names}, only the messages on this device are searched.', {
          names: names(partly),
        }),
    outside.length === 0 || !entered
      ? ''
      : t('To search a server on {names}, open it.', { names: names(outside) }),
    unsearched.length === 0
      ? ''
      : t('Messages on {names} cannot be searched here yet.', {
          names: names(unsearched),
        }),
  ]
    .filter(note => note !== '')
    .join(' ')
}

/** The networks' search results under the list's own: chats, then messages. */
const searchResults = (
  model: Model,
  listed: ReadonlyArray<Chat>,
  h: Html.H<Message>,
) => {
  const query = model.query.trim()
  if (query === '') {
    return null
  }
  const { search } = model
  const current = search.query === query
  const known = new Set(listed.map(chat => chat.id))
  const chats = current
    ? search.chats.filter(found => !known.has(found.face.id))
    : []
  const sectionTitle = (title: string) =>
    h.div
      .class('px-4 pt-3 pb-1 text-[14px] font-semibold text-tg-muted')
      .children(title)
  return h.div
    .class('tg-search-results')
    .attrs({ role: 'region', 'aria-label': t('Search results') })
    .children(
      !current || search.status === 'Loading'
        ? h.p
            .class('m-0 px-4 py-2 text-[14px] text-tg-muted')
            .attr('role', 'status')
            .children(t('Searching…'))
        : null,
      chats.length === 0
        ? null
        : h.div.children(
            sectionTitle(t('Global search')),
            ...chats.map(found =>
              h.button
                .key(found.face.id)
                .class(
                  `${resultRowBase} tg-found-chat mx-2 w-[calc(100%-1rem)] cursor-pointer border-0 bg-transparent text-left text-tg-text hover:bg-tg-hover`,
                )
                .attrs({
                  type: 'button',
                  'aria-label': t('Open {chat}', {
                    chat: found.face.title ?? t('chat'),
                  }),
                })
                .on('click', Message.ClickedFoundChat({ face: found.face }))
                .children(
                  avatar(
                    model,
                    {
                      id: found.face.id,
                      title: found.face.title ?? t('Chat'),
                      kind: found.face.kind ?? 'Dialog',
                    },
                    'size-[3rem] text-[1.1rem]',
                    h,
                  ),
                  h.div
                    .class('min-w-0 flex-1')
                    .children(
                      h.div
                        .class('truncate text-[15px] font-medium')
                        .children(found.face.title ?? t('Chat')),
                      h.div
                        .class(`${rowMetaClass} truncate text-[14px]`)
                        .children(
                          found.global
                            ? t('Public chat')
                            : t(kindStatus[found.face.kind ?? 'Dialog']) ||
                                t('Chat'),
                        ),
                    ),
                ),
            ),
          ),
      current && search.messages.length > 0
        ? h.div.children(
            sectionTitle(t('Messages')),
            ...search.messages.map(found => {
              const chat = listedChats(model).find(
                known => known.id === found.chatId,
              )
              const title = chat?.title ?? t('Chat')
              return h.button
                .key(`${found.chatId}/${found.line.id ?? ''}`)
                .class(
                  `${resultRowBase} tg-found-message mx-2 w-[calc(100%-1rem)] cursor-pointer border-0 bg-transparent text-left text-tg-text hover:bg-tg-hover`,
                )
                .attrs({
                  type: 'button',
                  'aria-label': t('Message in {chat}: {text}', {
                    chat: title,
                    text: previewText(found.line),
                  }),
                })
                .on(
                  'click',
                  Message.ClickedFoundMessage({
                    chatId: found.chatId,
                    messageId: found.line.id ?? '',
                  }),
                )
                .children(
                  chat === undefined
                    ? h.div.class(
                        'size-[3rem] shrink-0 rounded-tg-avatar bg-tg-hover',
                      )
                    : avatar(model, chat, 'size-[3rem] text-[1.1rem]', h),
                  h.div
                    .class('min-w-0 flex-1')
                    .children(
                      h.div
                        .class('flex items-baseline justify-between gap-3')
                        .children(
                          h.div
                            .class('truncate text-[15px] font-medium')
                            .children(...emojiText(title, h)),
                          h.div
                            .class(`${rowMetaClass} shrink-0 text-xs`)
                            .children(found.line.time),
                        ),
                      h.div
                        .class(`${rowMetaClass} truncate text-[14px]`)
                        .children(
                          found.line.mine
                            ? t('You: ')
                            : found.line.sender === undefined ||
                                chat?.kind === 'Dialog'
                              ? ''
                              : `${found.line.sender.name}: `,
                          ...foundLine(previewText(found.line), model.query, h),
                        ),
                    ),
                )
            }),
          )
        : null,
      current &&
        search.status === 'Done' &&
        chats.length === 0 &&
        search.messages.length === 0 &&
        listed.length === 0
        ? h.p
            .class('m-0 px-4 py-6 text-center text-sm text-tg-muted')
            .children(t('Nothing found'))
        : null,
      current && search.status === 'Done' && searchNote(model) !== ''
        ? h.p
            .class(
              'tg-search-note m-0 px-4 py-2 text-center text-[13px] text-tg-muted',
            )
            .children(searchNote(model))
        : null,
      // The same words by kind and day, to the last message (finder.ts).
      ...(current && search.status === 'Done'
        ? accountsWith(model, 'searchFilters').map((account, _, all) =>
            h.button
              .key(`finder${account.id}`)
              .class(
                'tg-more-search block w-full cursor-pointer border-0 bg-transparent px-4 py-2 text-left text-[14px] font-medium text-tg-primary hover:bg-tg-hover',
              )
              .attrs({ type: 'button' })
              .on(
                'click',
                Message.ClickedFinder({ chatId: '', accountId: account.id }),
              )
              .children(
                all.length === 1
                  ? t('All messages, by kind and day')
                  : t('All messages in {account}, by kind and day', {
                      account: accountName(model, account),
                    }),
              ),
          )
        : []),
      // Then the networks themselves, once asked (peopleView.ts).
      networkSearch(model, h),
    )
}

/** Where the list goes for a chat chosen with the keyboard. */
const scrolledRow = (model: Model, chats: ReadonlyArray<Chat>) => {
  const { id, nonce } = model.listScroll
  const index = chats.findIndex(chat => chat.id === id)
  return index < 0
    ? {}
    : {
        scrollTo: {
          target: { _tag: 'Index' as const, index },
          align: 'nearest' as const,
          id: String(nonce),
        },
      }
}

/** The field that searches every chat. */
export const ListSearchField = Html.ref('ListSearchField', 'input')

export const chatShell = (model: Model, h: Html.H<Message>) => {
  const opened = openChat(model)
  const isOpen = Option.isSome(opened)
  const chats = shownChats(model)
  const found = foundFrom(model)

  return h.section
    .class(shellClass)
    .attr('aria-label', t('Chats'))
    .children(
      h.aside
        .class(
          `${listHidden(isOpen)} ${listClass} w-full shrink-0 flex-col md:w-[24.375rem]`,
        )
        .children(
          // The player bar, over the list while no chat is open.
          isOpen ? null : playerSlot(model, h),
          model.archiveOpen
            ? h.div
                .class('flex items-center gap-2 px-3 pb-1 pt-3')
                .children(
                  h.button
                    .class(
                      'flex size-10 shrink-0 items-center justify-center rounded-tg-round text-tg-muted hover:bg-tg-hover',
                    )
                    .attr('aria-label', t('Back to chats'))
                    .on('click', Message.ClickedArchive())
                    .children(backIcon(h)),
                  h.h2
                    .class('m-0 flex-1 text-[18px] font-semibold')
                    .children(t('Archived chats')),
                )
            : null,
          h.div
            .class(
              `flex items-center gap-2 px-3 pb-1 pt-3${model.archiveOpen ? ' hidden' : ''}`,
            )
            .children(
              h.div.class('relative').children(
                h.button
                  .class(
                    'flex size-10 shrink-0 items-center justify-center rounded-tg-round text-tg-muted hover:bg-tg-hover',
                  )
                  .attr('aria-label', t('Menu'))
                  .on('click', Message.ClickedMenu())
                  .children(hamburgerIcon(h)),
                model.menuOpen
                  ? h.div
                      .class(
                        `${menuClass} absolute left-0 top-12 z-40 w-64 py-2`,
                      )
                      .attrs({ role: 'menu', 'aria-label': t('Menu') })
                      .children(
                        accountsWith(model, 'savedMessages').length > 0
                          ? menuButton(
                              bookmarkIcon(h),
                              t('Saved messages'),
                              Message.ClickedSavedMessages(),
                              h,
                            )
                          : null,
                        accountsWith(model, 'starMessages').length > 0
                          ? menuButton(
                              starIcon(h),
                              t('Starred messages'),
                              Message.ClickedStarred(),
                              h,
                            )
                          : null,
                        model.archiveOpen ||
                          networksOf(model.accounts).some(network =>
                            can(network, 'archive', model.reportedFeatures),
                          )
                          ? menuButton(
                              archiveIcon(h),
                              model.archiveOpen
                                ? t('All chats')
                                : t('Archived chats'),
                              Message.ClickedArchive(),
                              h,
                            )
                          : null,
                        // The music library (libraryView.ts).
                        menuButton(
                          musicIcon(h),
                          t('Music'),
                          Message.ClickedLibrary(),
                          h,
                        ),
                        found === undefined
                          ? null
                          : menuButton(
                              bookmarkIcon(h),
                              t('Mentions and kept messages'),
                              Message.OpenedFound(found),
                              h,
                            ),
                        menuButton(
                          timerIcon(h),
                          t('Reminders and snoozed'),
                          Message.ClickedLaterList(),
                          h,
                        ),
                        // Contacts and joined people (addressBookView.ts).
                        menuButton(
                          userPlusIcon(h),
                          t('Contacts'),
                          Message.ClickedContacts(),
                          h,
                        ),
                        groupAccounts(model).length > 0
                          ? menuButton(
                              usersIcon(h),
                              t('New group'),
                              Message.ClickedNewGroup(),
                              h,
                            )
                          : null,
                        ...ownAuthors(model).map(author =>
                          menuButton(
                            storyIcon(h),
                            ownAuthors(model).length === 1
                              ? t('Your stories')
                              : t('Your stories: {account}', {
                                  account: author.person.name,
                                }),
                            Message.ClickedStoriesOf({
                              accountId: author.accountId,
                              user: author.person.user,
                            }),
                            h,
                          ),
                        ),
                        storyAccounts(model).length > 0
                          ? menuButton(
                              plusIcon(h),
                              t('Add a story'),
                              Message.ClickedAddStory(),
                              h,
                            )
                          : null,
                        channelAccounts(model).length > 0
                          ? menuButton(
                              channelIcon(h),
                              t('New channel'),
                              Message.OpenedRoom({
                                view: 'channel',
                                chatId: '',
                                accountId: channelAccounts(model)[0]?.id,
                              }),
                              h,
                            )
                          : null,
                        forumAccounts(model).length > 0
                          ? menuButton(
                              usersIcon(h),
                              t('New server'),
                              Message.OpenedRoom({
                                view: 'forum',
                                chatId: '',
                                accountId: forumAccounts(model)[0]?.id,
                              }),
                              h,
                            )
                          : null,
                        replyAccounts(model).length > 0
                          ? menuButton(
                              quoteIcon(h),
                              t('Quick replies'),
                              Message.OpenedRoom({
                                view: 'replies',
                                chatId: '',
                                accountId: replyAccounts(model)[0]?.id,
                              }),
                              h,
                            )
                          : null,
                        folderAccounts(model).length > 0
                          ? menuButton(
                              folderIcon(h),
                              t('Folders'),
                              Message.OpenedRoom({
                                view: 'folders',
                                chatId: '',
                                accountId: folderAccounts(model)[0]?.id,
                              }),
                              h,
                            )
                          : null,
                        model.faces.some(face => canBeChosen(model, face.id))
                          ? menuButton(
                              checkIcon(h),
                              t('Choose chats'),
                              Message.ClickedChooseChats({}),
                              h,
                            )
                          : null,
                        unreadChats(model).length > 0
                          ? menuButton(
                              checksIcon(h),
                              t('Mark all as read'),
                              Message.ClickedReadAll(),
                              h,
                            )
                          : null,
                        menuButton(
                          usersIcon(h),
                          t('Accounts'),
                          Message.ClickedAccounts(),
                          h,
                        ),
                        menuButton(
                          settingsIcon(h),
                          t('Settings'),
                          Message.ClickedSettings(),
                          h,
                        ),
                        menuButton(
                          model.theme === 'Night' ? sunIcon(h) : moonIcon(h),
                          model.theme === 'Night'
                            ? t('Day mode')
                            : t('Night mode'),
                          Message.ClickedTheme(),
                          h,
                        ),
                        h.div.class(menuDividerClass),
                        h.button
                          .class(menuItemClass)
                          .attr('aria-label', t('Refresh chats'))
                          .disabled(
                            model.status === 'Busy' ||
                              model.accounts.length === 0,
                          )
                          .on('click', Message.ClickedRefresh())
                          .children(
                            ...menuLabel(refreshIcon(h), t('Refresh chats'), h),
                          ),
                        // Which build this is, as the menu's last line.
                        h.div
                          .class(
                            'tg-build mt-1 border-t border-tg-border px-4 pt-2 pb-1 text-[12.5px] text-tg-muted select-text',
                          )
                          .attr('aria-label', t('Build'))
                          .children(`crm-chat ${buildLabel()}`),
                      )
                  : null,
              ),
              h.label
                .class('relative flex min-w-0 flex-1 items-center')
                .children(
                  h.span
                    .class(
                      'pointer-events-none absolute left-[0.8rem] flex text-tg-muted',
                    )
                    .children(searchIcon(h)),
                  h.input
                    .class(
                      `w-full rounded-tg-search border-2 border-transparent bg-tg-hover py-[0.45rem] pr-4 pl-[2.6rem] ${inputTextClass} text-tg-text outline-none placeholder:text-tg-muted focus:border-tg-primary focus:bg-transparent`,
                    )
                    .attrs({
                      type: 'search',
                      placeholder: t('Search'),
                      'aria-label': t('Search chats'),
                    })
                    .ref(ListSearchField)
                    .value(model.query)
                    .on('input', ({ value }) => Message.UpdatedQuery({ value }))
                    .on('keydown', ({ key }) =>
                      key === 'Enter'
                        ? Message.SearchPaused({
                            query: model.query,
                            entered: true,
                          })
                        : undefined,
                    ),
                ),
            ),
          connectionStatus(model, h),
          accountTroubles(model, tabNetwork(activeFolder(model)), h),
          sharingList(model, h),
          // People with stories, every account's (storiesView.ts).
          model.archiveOpen ? null : storyRow(model, h),
          h.div
            .class(
              `flex gap-[0.4rem] overflow-x-auto px-3 pt-[0.15rem] pb-[0.55rem] ${SIDE_SCROLL}${model.archiveOpen ? ' hidden' : ''}`,
            )
            .attrs({ role: 'tablist', 'aria-label': t('Chat folders') })
            .children(
              folderTabs(model).map(tab => {
                const { key, network } = tab
                const title = tabTitle(tab)
                const unread = unreadByFolder(model).get(key) ?? 0
                const shown = activeFolder(model) === key
                return h.button
                  .key(key)
                  .class(
                    `tg-tab flex shrink-0 items-center gap-1.5 rounded-tg-pill px-[0.8rem] py-[0.3rem] text-[14px] font-medium ${
                      shown
                        ? 'bg-tg-primary text-tg-primary-text'
                        : 'text-tg-muted'
                    }`,
                  )
                  .attrs({
                    role: 'tab',
                    'aria-label': title,
                    'aria-selected': shown ? 'true' : 'false',
                    ...(unread === 0
                      ? {}
                      : {
                          title: t('{folder}: {count} unread', {
                            folder: title,
                            count: unread,
                          }),
                        }),
                  })
                  .on('click', Message.ClickedFolder({ folder: key }))
                  .children(
                    network === undefined
                      ? null
                      : networkIcon(h, network, 'size-4 shrink-0'),
                    title,
                    unread === 0 || key === 'All'
                      ? null
                      : h.span
                          .class(
                            `min-w-[1.1rem] rounded-tg-badge px-1 text-center text-[11px] leading-[1.1rem] ${
                              shown
                                ? 'bg-tg-primary-text text-tg-primary'
                                : 'bg-tg-badge-muted text-tg-badge-text'
                            }`,
                          )
                          .attr('aria-hidden', 'true')
                          .children(String(unread)),
                  )
              }),
            ),
          model.status === 'Busy'
            ? h.p
                .attr('role', 'status')
                .class('px-4 py-2 text-sm text-tg-faint')
                .children(t('Loading chats…'))
            : null,
          chosenBar(model, h),
          model.archiveOpen ? null : dueRow(model, h),
          model.archiveOpen ? null : requestsButton(model, h),
          model.requests.open && !model.archiveOpen
            ? requestsList(model, h)
            : Array.match(chats, {
                onEmpty: () =>
                  model.query.trim() !== ''
                    ? h.div
                        .class(`${scrollClass} min-h-0 flex-1 overflow-y-auto`)
                        .children(searchResults(model, chats, h))
                    : h.p
                        .class('px-4 py-6 text-sm text-tg-faint')
                        .attr('role', 'status')
                        .children(
                          emptyListText(model, tabNetwork(activeFolder(model))),
                        ),
                onNonEmpty: items =>
                  VirtualList(h, {
                    key: 'chat-list',
                    props: {
                      itemSize: 72,
                      keys: chatRowKeys(model.faces, items),
                      initialCount: 16,
                      ...scrolledRow(model, items),
                    },
                    onEmit: {
                      Scrolled: ({ atEnd }) =>
                        atEnd ? Message.ScrolledChatListEnd() : undefined,
                    },
                    view: virtualList =>
                      virtualList
                        .viewport(
                          h.div.class(
                            `${scrollClass} min-h-0 flex-1 overflow-y-auto px-2 py-2 md:rounded-b-tg-list`,
                          ),
                        )
                        .children(
                          virtualList
                            .list(h.ul.class('m-0 list-none p-0'))
                            .children(
                              virtualList.items.map(index => {
                                const chat = items[index]!
                                const selected = Option.match(
                                  model.maybeOpenChatId,
                                  {
                                    onNone: () => false,
                                    // A forum's topics and topics too, and
                                    // a joined person's other chats.
                                    onSome: id =>
                                      sameRow(
                                        mergedPeople(model),
                                        chat.id,
                                        baseChatId(id),
                                      ),
                                  },
                                )
                                return (
                                  virtualList
                                    .item({ element: h.li.key(chat.id), index })
                                    .class(
                                      chatRowClass(
                                        selected,
                                        isUnread(shownFace(model, chat.id)),
                                      ),
                                    )
                                    .attrs({
                                      tabindex: '0',
                                      ...chosenAttrs(model, chat.id),
                                      ...(selected
                                        ? { 'aria-current': 'true' }
                                        : {}),
                                    })
                                    .on(
                                      'keydown',
                                      ({ key }) =>
                                        key === 'Enter'
                                          ? pressedRow(model, chat.id)
                                          : undefined,
                                      { preventDefault: true },
                                    )
                                    .on('click', pressedRow(model, chat.id))
                                    // A pinned chat dragged on another takes
                                    // its place.
                                    .on(
                                      'dragstart',
                                      Message.DraggedPinned({
                                        chatId: chat.id,
                                      }),
                                    )
                                    .on('dragover', () => undefined, {
                                      preventDefault:
                                        model.rooms.dragged !== '',
                                    })
                                    .on(
                                      'drop',
                                      () =>
                                        model.rooms.dragged === ''
                                          ? undefined
                                          : Message.DroppedPinned({
                                              chatId: chat.id,
                                            }),
                                      {
                                        preventDefault:
                                          model.rooms.dragged !== '',
                                      },
                                    )
                                    // A right click or a long press: pin, archive,
                                    // mute, read.
                                    .on(
                                      'contextmenu',
                                      ({ x, y }) =>
                                        Message.OpenedChatMenu({
                                          chatId: chat.id,
                                          x,
                                          y,
                                        }),
                                      { preventDefault: true },
                                    )
                                    .children(...chatRowContent(model, chat, h))
                                )
                              }),
                            ),
                          // Telegram's own results follow the list's matches.
                          searchResults(model, items, h),
                        ),
                  }),
              }),
        ),
      h.section
        .class(
          `${paneHidden(isOpen)} relative min-w-0 flex-1 flex-col md:-my-(--tg-shell-pad)`,
        )
        .attr('aria-label', t('Open chat'))
        .children(
          Option.match(opened, {
            onNone: () =>
              h.div
                .class('flex flex-1 items-center justify-center')
                .children(
                  h.p
                    .class(emptyPillClass)
                    .children(t('Select a chat to start messaging')),
                ),
            onSome: chat => {
              if (isTopicList(chat.id)) {
                return topicListPane(model, chat, h)
              }
              const face = faceFor(model.faces, chat.id)
              const muted = face.muted === true
              // Nothing can be written there (writing.ts). What is being
              // recorded stays in hand until it is sent or thrown away.
              const closed =
                closedChat(model, chat.id) !== undefined &&
                Option.isNone(model.recording)
              const wait = waitIn(model, chat.id)
              const selecting = selectionHeader(model, chat, h)
              // The way a chat goes, and of a group how many are in it.
              const count =
                chat.kind === 'Dialog' ? '' : headcount(model, chat.id)
              const besideCount = (words: string): string =>
                count === '' ? words : `${words} · ${count}`
              // Its header says that the account's own online status is off.
              const offAt =
                chat.kind === 'Dialog' &&
                !muted &&
                doingIn(model, chat) === '' &&
                carriageStatus(face.carriage) === ''
                  ? statusOffAt(model, chat.id)
                  : undefined
              return (
                h.div
                  .class('tg-open-chat flex h-full w-full touch-pan-y flex-col')
                  // Swipe right for the chat list, a message left to reply.
                  .onMount(
                    SwipeGestures({
                      back: true,
                      reply: closedChat(model, chat.id) === undefined,
                    }).pipe(
                      Mount.map((event: SwipeEvent) => swiped(chat.id, event)),
                    ),
                  )
                  // Each child keeps its key: unkeyed siblings pair up by
                  // place, so a bar that came or went (a reply, search, the
                  // older-page pill) rebuilt the ones after it, the message
                  // field with its focus (the phone's keyboard closed) and
                  // the thread with its scroll.
                  .children(
                    slot('selecting', selecting),
                    // A full-width bar on a phone, as in Telegram's apps; a
                    // floating card over the wallpaper from `md` up.
                    selecting !== null
                      ? null
                      : h.header
                          .key('header')
                          .class(
                            'tg-header relative z-30 flex h-14 w-full shrink-0 items-center gap-2 bg-tg-panel px-2 text-tg-text shadow-tg-edge md:mx-auto md:mt-(--tg-bar-gap) md:w-[calc(100%-2*var(--tg-bar-side))] md:max-w-(--tg-bar-width) md:rounded-tg-header',
                          )
                          .children(
                            // In a topic or comments Back goes to the topic
                            // list or the post, on a wide screen too.
                            h.button
                              .class(
                                isThread(chat.id)
                                  ? iconButtonClass
                                  : `${iconButtonClass} md:hidden`,
                              )
                              .attr('aria-label', t('Back'))
                              .on('click', Message.ClickedBack())
                              .children(backIcon(h)),
                            // The avatar and name open the chat's profile,
                            // as in Telegram.
                            h.div
                              .class(
                                'relative flex min-w-0 flex-1 items-center',
                              )
                              .children(
                                // Round it, their stories; the name beside it
                                // still opens the profile.
                                storiesOfChat(model, chat.id) === undefined
                                  ? null
                                  : h.span
                                      .key('stories')
                                      .class('mr-2 flex shrink-0')
                                      .children(
                                        ringedAvatar(
                                          model,
                                          chat,
                                          'size-10 text-sm',
                                          h,
                                        ),
                                      ),
                                h.button
                                  .key('info')
                                  .class(
                                    'tg-chat-info flex min-w-0 flex-1 cursor-pointer items-center gap-2 border-0 bg-transparent p-0 text-left text-inherit',
                                  )
                                  .attrs({
                                    type: 'button',
                                    'aria-label': t('Chat info'),
                                    'data-who': '',
                                  })
                                  .on(
                                    'click',
                                    // A topic's or comments' chat's profile.
                                    Message.ClickedChatInfo({
                                      chatId: baseChatId(chat.id),
                                    }),
                                  )
                                  .children(
                                    storiesOfChat(model, chat.id) === undefined
                                      ? avatar(
                                          model,
                                          chat,
                                          'size-10 text-sm',
                                          h,
                                        )
                                      : null,
                                    h.div.class('min-w-0 flex-1').children(
                                      h.div
                                        .class(
                                          'truncate text-[15px] font-semibold',
                                        )
                                        .children(
                                          ...emojiText(chat.title, h),
                                          nameBadge(face.badge, h),
                                        ),
                                      // Saved Messages has no status line, as in Telegram.
                                      chat.kind === 'Saved' && !muted
                                        ? null
                                        : h.div
                                            .class(
                                              offAt !== undefined
                                                ? 'invisible truncate text-[13px]'
                                                : doingIn(model, chat) === ''
                                                  ? 'truncate text-[13px] text-[var(--tg-muted)]'
                                                  : 'tg-activity truncate text-[13px] text-tg-primary',
                                            )
                                            .children(
                                              // "typing…" while someone is, as in Telegram.
                                              doingIn(model, chat) !== ''
                                                ? doingIn(model, chat)
                                                : chatOffline(
                                                      model,
                                                      chat.id,
                                                    ) !== ''
                                                  ? chatOffline(model, chat.id)
                                                  : muted
                                                    ? t('muted')
                                                    : carriageStatus(
                                                          face.carriage,
                                                        ) !== ''
                                                      ? goesEncrypted(face)
                                                        ? h.span
                                                            .class(
                                                              'tg-encrypted inline-flex items-center gap-1',
                                                            )
                                                            .children(
                                                              lockIcon(h),
                                                              besideCount(
                                                                t(
                                                                  '{way}, end-to-end encrypted now',
                                                                  {
                                                                    way: carriageStatus(
                                                                      face.carriage,
                                                                    ),
                                                                  },
                                                                ),
                                                              ),
                                                            )
                                                        : besideCount(
                                                            carriageStatus(
                                                              face.carriage,
                                                            ),
                                                          )
                                                      : chat.kind === 'Dialog'
                                                        ? personStatus(
                                                            model,
                                                            chat.id,
                                                          )
                                                        : // A topic's forum, or how many comments.
                                                          threadStatus(
                                                            model,
                                                            allChats(model),
                                                            chat.id,
                                                          ) ||
                                                          headcount(
                                                            model,
                                                            chat.id,
                                                          ) ||
                                                          t(
                                                            kindStatus[
                                                              chat.kind
                                                            ],
                                                          ),
                                            ),
                                    ),
                                  ),
                                // Why nothing is told of them, over the same
                                // words above: it leads to the setting.
                                offAt === undefined
                                  ? null
                                  : h.button
                                      .key('status-off')
                                      .class(
                                        'absolute bottom-0 left-12 max-w-[calc(100%-3rem)] cursor-pointer truncate border-0 bg-transparent p-0 text-left text-[13px] text-tg-muted hover:underline',
                                      )
                                      .attrs({ type: 'button' })
                                      .on(
                                        'click',
                                        Message.ClickedAccountSettings({
                                          accountId: offAt,
                                          page: 'Privacy',
                                        }),
                                      )
                                      .children(personStatus(model, chat.id)),
                              ),
                            // A joined person's networks (peopleView.ts).
                            networkSwitch(model, chat.id, h),
                            h.span
                              .class('flex shrink-0 items-center gap-0.5')
                              .children(
                                // Where the network's client searches
                                // its messages.
                                canHere(model, 'search')
                                  ? iconButton(
                                      t('Search'),
                                      model.headerTool === 'Search',
                                      Message.ClickedHeaderSearch(),
                                      searchIcon(h),
                                      h,
                                    )
                                  : null,
                                // Last, so it coming and going moves no
                                // other button.
                                face.scheduled === true &&
                                  canHere(model, 'scheduled')
                                  ? iconButton(
                                      t('Scheduled messages'),
                                      Option.isSome(model.schedule.list),
                                      Message.ClickedScheduledMessages(),
                                      scheduledIcon(h),
                                      h,
                                    )
                                  : null,
                              ),
                            hasChatMenu(model, chat)
                              ? h.button
                                  .class(`${iconButtonClass} relative`)
                                  .attr('aria-label', t('Chat menu'))
                                  .on('click', Message.ClickedHeaderMenu())
                                  .children(moreIcon(h))
                              : null,
                            model.headerMenuOpen
                              ? h.div
                                  .class(
                                    `${menuClass} absolute right-2 top-12 z-40 w-max min-w-56 max-w-72 py-1.5`,
                                  )
                                  .attrs({
                                    role: 'menu',
                                    'aria-label': t('Chat menu'),
                                  })
                                  .children(
                                    !canHere(model, 'autoDelete')
                                      ? null
                                      : h.div.class('relative').children(
                                          h.button
                                            .class(
                                              `${menuItemClass} justify-between`,
                                            )
                                            .attr(
                                              'aria-label',
                                              t('Auto-delete'),
                                            )
                                            .on(
                                              'click',
                                              Message.ClickedAutoDelete(),
                                            )
                                            .children(
                                              ...menuLabel(
                                                timerIcon(h),
                                                t('Auto-delete'),
                                                h,
                                              ),
                                              h.span
                                                .class(
                                                  'ml-auto text-[13px] text-tg-faint',
                                                )
                                                .children(
                                                  timerLabel(
                                                    face.autoDelete ?? 0,
                                                  ),
                                                ),
                                            ),
                                          model.autoDeleteOpen
                                            ? h.div
                                                .class(
                                                  `${menuClass} absolute right-full -top-1.5 z-40 mr-1 w-40 py-1.5 ${subMenuBelow}`,
                                                )
                                                .attrs({
                                                  role: 'menu',
                                                  'aria-label':
                                                    t('Auto-delete menu'),
                                                })
                                                .children(
                                                  autoDeleteTimes(
                                                    selectedNetwork(model),
                                                    model.reportedFeatures,
                                                  ).map(seconds =>
                                                    h.button
                                                      .key(String(seconds))
                                                      .class(menuItemClass)
                                                      .attrs({
                                                        role: 'menuitemradio',
                                                        'aria-checked':
                                                          (face.autoDelete ??
                                                            0) === seconds
                                                            ? 'true'
                                                            : 'false',
                                                      })
                                                      .on(
                                                        'click',
                                                        Message.ClickedAutoDeleteChoice(
                                                          { seconds },
                                                        ),
                                                      )
                                                      .children(
                                                        timerLabel(seconds),
                                                      ),
                                                  ),
                                                )
                                            : null,
                                        ),
                                    !canHere(model, 'mute')
                                      ? null
                                      : h.button
                                          .class(menuItemClass)
                                          .on('click', Message.ClickedMute())
                                          .children(
                                            ...menuLabel(
                                              muted
                                                ? bellIcon(h)
                                                : bellOffIcon(h),
                                              muted ? t('Unmute') : t('Mute'),
                                              h,
                                            ),
                                          ),
                                    canHere(model, 'noticeLevels') ||
                                      canHere(model, 'muteFor')
                                      ? h.button
                                          .class(menuItemClass)
                                          .on(
                                            'click',
                                            Message.OpenedNotices({
                                              chatId: chat.id,
                                            }),
                                          )
                                          .children(
                                            ...menuLabel(
                                              bellIcon(h),
                                              t('Notifications…'),
                                              h,
                                            ),
                                          )
                                      : null,
                                    canHere(model, 'startThreads') &&
                                      isTopic(chat.id)
                                      ? h.button
                                          .class(menuItemClass)
                                          .on(
                                            'click',
                                            Message.OpenedNewThread({
                                              chatId: chat.id,
                                              post: false,
                                            }),
                                          )
                                          .children(
                                            ...menuLabel(
                                              editIcon(h),
                                              t('New thread'),
                                              h,
                                            ),
                                          )
                                      : null,
                                    !canHere(model, 'firstMessage')
                                      ? null
                                      : h.button
                                          .class(menuItemClass)
                                          .on(
                                            'click',
                                            Message.ClickedFirstMessage(),
                                          )
                                          .children(
                                            ...menuLabel(
                                              upIcon(h),
                                              t('Go to first message'),
                                              h,
                                            ),
                                          ),
                                    // What others deleted, where the
                                    // network's client keeps it here
                                    // (deletedView.ts).
                                    canHere(model, 'kept')
                                      ? deletedMenuItem(
                                          chat.id,
                                          menuItemClass,
                                          h,
                                        )
                                      : null,
                                    // Where the network takes one
                                    // (pollView.ts).
                                    canCreatePoll(model, chat)
                                      ? h.button
                                          .key('create-poll')
                                          .class(menuItemClass)
                                          .on(
                                            'click',
                                            Message.ClickedCreatePoll(),
                                          )
                                          .children(
                                            ...menuLabel(
                                              pollIcon(h),
                                              t('Create poll'),
                                              h,
                                            ),
                                          )
                                      : null,
                                    !canHere(model, 'ghost')
                                      ? null
                                      : h.button
                                          .class(menuItemClass)
                                          .attrs({
                                            role: 'switch',
                                            'aria-checked':
                                              model.settings.ghostChats.includes(
                                                chat.id,
                                              )
                                                ? 'true'
                                                : 'false',
                                          })
                                          .disabled(
                                            ghostWhy(model, chat.id) ===
                                              'everywhere',
                                          )
                                          .on(
                                            'click',
                                            Message.ToggledGhostChat({
                                              chatId: chat.id,
                                            }),
                                          )
                                          .children(
                                            ...menuLabel(
                                              ghostIcon(h),
                                              ghostWhy(model, chat.id) ===
                                                'everywhere'
                                                ? t(
                                                    'Ghost mode is on everywhere',
                                                  )
                                                : model.settings.ghostChats.includes(
                                                      chat.id,
                                                    )
                                                  ? t('Ghost mode: on here')
                                                  : t('Ghost mode here'),
                                              h,
                                            ),
                                          ),
                                    !canHere(model, 'ghost') ||
                                      !hasGhostPerson(chat)
                                      ? null
                                      : h.div.class('relative').children(
                                          h.button
                                            .class(
                                              `${menuItemClass} justify-between`,
                                            )
                                            .attrs({
                                              'aria-label': t(
                                                'Ghost mode with them',
                                              ),
                                              'aria-haspopup': 'menu',
                                              'aria-expanded':
                                                model.ghostMenuOpen
                                                  ? 'true'
                                                  : 'false',
                                            })
                                            .on(
                                              'click',
                                              Message.ClickedGhostWith(),
                                            )
                                            .children(
                                              ...menuLabel(
                                                ghostIcon(h),
                                                t('With them'),
                                                h,
                                              ),
                                              h.span
                                                .class(
                                                  'ml-auto text-[13px] text-tg-faint',
                                                )
                                                .children(
                                                  ghostChoiceLabel(
                                                    ghostWith(model, chat.id),
                                                  ),
                                                ),
                                            ),
                                          model.ghostMenuOpen
                                            ? h.div
                                                .class(
                                                  `${menuClass} absolute right-full -top-1.5 z-40 mr-1 w-40 py-1.5 ${subMenuBelow}`,
                                                )
                                                .attrs({
                                                  role: 'menu',
                                                  'aria-label': t(
                                                    'Ghost mode with them',
                                                  ),
                                                })
                                                .children(
                                                  ghostMenuEntries(
                                                    model,
                                                    chat,
                                                    menuItemClass,
                                                    h,
                                                  ),
                                                )
                                            : null,
                                        ),
                                    !canReportSpam(model, chat)
                                      ? null
                                      : h.button
                                          .class(
                                            `${menuItemClass} text-tg-danger`,
                                          )
                                          .on(
                                            'click',
                                            Message.ClickedReportSpam({
                                              chatId: chat.id,
                                            }),
                                          )
                                          .children(
                                            ...menuLabel(
                                              spamIcon(h),
                                              reportSpamLabel(chat.kind),
                                              h,
                                              true,
                                            ),
                                          ),
                                    !canDeleteChat(model, chat)
                                      ? null
                                      : h.button
                                          .class(
                                            `${menuItemClass} text-tg-danger`,
                                          )
                                          .on(
                                            'click',
                                            Message.ClickedDeleteChat(),
                                          )
                                          .children(
                                            ...menuLabel(
                                              trashIcon(h),
                                              deleteChatLabel(chat.kind),
                                              h,
                                              true,
                                            ),
                                          ),
                                  )
                              : null,
                          ),
                    face.older === 'Loading'
                      ? h.div
                          .key('older')
                          .class(
                            'pointer-events-none absolute top-[4.25rem] left-1/2 z-5 -translate-x-1/2 rounded-tg-pill bg-black/45 px-3 py-1 text-[0.8125rem] text-white',
                          )
                          .attr('role', 'status')
                          .children(t('Loading older messages…'))
                      : null,
                    slot('player', playerSlot(model, h)),
                    slot('sharing', sharingBar(model, chat, h)),
                    slot('pinned', pinnedBar(model, chat, h)),
                    slot('search', chatSearchBar(model, chat, h)),
                    slot('thread', threadView(model, chat, face, h)),
                    slot('round-recorder', roundRecorder(model, h)),
                    closed || joinable(model, chat.id)
                      ? null
                      : slot(
                          'suggestions',
                          suggestionList(model, h) ?? formattingBar(model, h),
                        ),
                    closed || joinable(model, chat.id)
                      ? null
                      : slot('commands', commandList(model, chat, h)),
                    closed || joinable(model, chat.id)
                      ? null
                      : slot('composer-bar', composerBar(model, chat, h)),
                    slot('sim', simBar(model, chat.id, h)),
                    closed || joinable(model, chat.id)
                      ? null
                      : slot('link-card', linkCardBar(model, chat, h)),
                    // A group or channel the account is not in: Join takes
                    // the composer's place (join.ts).
                    joinBar(model, chat, h) ??
                      // A bot not started yet: Start (bots.ts).
                      startBar(
                        model,
                        chat,
                        composerRowClass,
                        composerClass,
                        h,
                      ) ??
                      (closed
                        ? h.div
                            .key('composer')
                            .class(composerRowClass)
                            .children(
                              h.div
                                .class(`${composerClass} flex min-w-0 flex-1`)
                                .children(closedBar(model, chat.id, h)),
                            )
                        : h.div
                            .key('composer')
                            .class(
                              `${composerRowClass} items-end justify-center`,
                            )
                            .children(
                              Option.match(model.recording, {
                                onNone: () =>
                                  h.div
                                    .class(
                                      `${composerClass} flex min-w-0 flex-1 items-center gap-0.5 px-1.5`,
                                    )
                                    .children(
                                      // Photos, files, polls and the rest
                                      // (attachMenu.ts).
                                      attachButton(model, chat, h),
                                      // Editable rather than a text input,
                                      // so emoji show as Apple's images
                                      // while they are typed (emojiField.ts).
                                      !takes(model, chat.id, 'Text')
                                        ? h.div
                                            .class(
                                              'min-w-0 flex-1 px-2 py-[0.6rem] text-tg-muted',
                                            )
                                            .attr('role', 'note')
                                            .children(refusal('Text'))
                                        : h.div
                                            .class(
                                              `tg-composer-field max-h-[9rem] min-w-0 flex-1 cursor-text overflow-y-auto bg-transparent px-2 py-[0.6rem] whitespace-pre-wrap ${inputTextClass} text-tg-text outline-none [overflow-wrap:anywhere] empty:before:pointer-events-none empty:before:text-tg-muted empty:before:content-[attr(data-placeholder)]`,
                                            )
                                            .attrs({
                                              role: 'textbox',
                                              contenteditable: 'plaintext-only',
                                              tabindex: '0',
                                              'aria-label': t('Message'),
                                              'aria-multiline': 'true',
                                              'data-placeholder':
                                                keyboardHint(model, chat) ??
                                                composerHint(face.carriage),
                                              enterkeyhint: 'send',
                                            })
                                            .onMount(
                                              EmojiField({
                                                text: model.draft,
                                                ...(model.draftTaken === 0
                                                  ? {}
                                                  : {
                                                      taken: model.draftTaken,
                                                      took: model.draftTook,
                                                    }),
                                                ...(model.draftHeard === 0
                                                  ? {}
                                                  : {
                                                      heard: model.draftHeard,
                                                    }),
                                                ...(model.composerFocus === 0
                                                  ? {}
                                                  : {
                                                      focus:
                                                        model.composerFocus,
                                                    }),
                                                ...(offered(model) === undefined
                                                  ? {}
                                                  : { suggesting: true }),
                                                ...Option.match(
                                                  model.chooseInField,
                                                  {
                                                    onNone: () => ({}),
                                                    onSome: choose => ({
                                                      choose,
                                                    }),
                                                  },
                                                ),
                                              }).pipe(Mount.map(written)),
                                            ),
                                      ...composerBotButtons(model, chat, h),
                                      iconButton(
                                        t('Emoji'),
                                        model.composerTool === 'Emoji',
                                        Message.ClickedEmoji(),
                                        emojiIcon(h),
                                        h,
                                      ),
                                    ),
                                onSome: recording => recordingBar(recording, h),
                              }),
                              wait > 0 && Option.isNone(model.recording)
                                ? waitBadge(wait, h)
                                : Option.isSome(model.recording) ||
                                    (model.draft.trim() === '' &&
                                      canHere(model, 'voice'))
                                  ? recordButton(model, h)
                                  : h.span.class('flex shrink-0').children(
                                      h.button
                                        .class(sendButtonClass)
                                        .attrs({
                                          type: 'button',
                                          'aria-label': t('Send'),
                                        })
                                        // The message field keeps the focus,
                                        // so a phone's keyboard stays open
                                        // from one message to the next, as in
                                        // Telegram (the press would move the
                                        // focus to this button).
                                        .on(
                                          'mousedown',
                                          Message.CompletedQuietly(),
                                          { preventDefault: true },
                                        )
                                        .on('click', Message.ClickedSend())
                                        // A right click or a long press: send
                                        // without sound, schedule (schedule.ts).
                                        .on(
                                          'contextmenu',
                                          ({ x, y }) =>
                                            Message.OpenedSendMenu({ x, y }),
                                          { preventDefault: true },
                                        )
                                        .children(sendIcon(h)),
                                    ),
                            )),
                    closed || joinable(model, chat.id)
                      ? null
                      : slot('composer-panel', composerPanel(model, h)),
                    slot('bot-keyboard', botKeyboard(model, chat, h)),
                  )
              )
            },
          }),
        ),
      // A profile, beside the open chat (over it on a phone): the chat's, or
      // whoever's name was pressed (who.ts).
      personPanel(model, h) ?? profilePanel(model, h),
    )
}

/** A child that keeps its node by key, or nothing. */
const slot = <T extends { key: (key: string) => T } | null>(
  key: string,
  child: T,
): T => (child === null ? child : child.key(key))

// Placeholder rows while the saved session loads: varying title and preview
// widths so the list does not read as one repeated bar.
const skeletonRows = [
  [46, 72],
  [62, 54],
  [38, 80],
  [55, 64],
  [70, 48],
  [42, 76],
  [58, 60],
  [50, 70],
  [66, 52],
  [40, 68],
] as const

/** The chat shell's layout with shimmering placeholders, shown while the
 *  Telegram client starts and restores a saved session. */
export const loadingShell = (h: Html.H<Message>) =>
  h.section
    .class(shellClass)
    .attrs({ 'aria-label': t('Loading chats'), 'aria-busy': 'true' })
    .children(
      h.aside
        .class(`${listClass} flex w-full shrink-0 flex-col md:w-[24.375rem]`)
        .children(
          h.div
            .class('flex items-center gap-2 px-3 pb-1 pt-3')
            .children(
              h.div.class(`${skeletonClass} size-10 rounded-tg-avatar`),
              h.div.class(`${skeletonClass} h-10 flex-1 rounded-tg-pill`),
            ),
          h.div
            .class('flex gap-2 px-3 pb-2 pt-2')
            .children(
              ...[44, 64, 52, 68].map(width =>
                h.div
                  .class(`${skeletonClass} h-7 rounded-tg-pill`)
                  .style({ width: `${width}px` }),
              ),
            ),
          h.p
            .attr('role', 'status')
            .class('sr-only')
            .children(t('Loading chats…')),
          h.ul
            .class('m-0 min-h-0 flex-1 list-none overflow-hidden p-0 px-2 py-2')
            .children(
              ...skeletonRows.map(([title, preview], index) =>
                h.li
                  .class(
                    `${chatRowBase} cursor-default animate-skeleton-in motion-reduce:animate-none`,
                  )
                  .style({
                    animationDelay: `${index * 60}ms`,
                  })
                  .children(
                    h.div.class(
                      `${skeletonClass} size-(--tg-row-avatar) shrink-0 rounded-tg-avatar`,
                    ),
                    h.div
                      .class('flex min-w-0 flex-1 flex-col gap-2')
                      .children(
                        h.div
                          .class('flex items-center justify-between gap-3')
                          .children(
                            h.div
                              .class(`${skeletonClass} h-3.5 rounded-full`)
                              .style({ width: `${title}%` }),
                            h.div.class(
                              `${skeletonClass} h-3 w-8 rounded-full`,
                            ),
                          ),
                        h.div
                          .class(`${skeletonClass} h-3 rounded-full`)
                          .style({ width: `${preview}%` }),
                      ),
                  ),
              ),
            ),
        ),
      h.section
        .class('relative hidden min-w-0 flex-1 flex-col md:flex')
        .children(
          h.div
            .class('flex flex-1 items-center justify-center')
            .children(
              h.p
                .class(
                  `${emptyPillClass} animate-skeleton-pulse motion-reduce:animate-none`,
                )
                .children(t('Connecting…')),
            ),
        ),
    )
