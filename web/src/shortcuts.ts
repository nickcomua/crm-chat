/**
 * The keyboard shortcuts of the page, for every network: what each does and
 * its keys, which the person may change in Settings, Shortcuts. The table,
 * the keys and the rules only; what an action does is in
 * `shortcutActions.ts`, the settings page in `shortcutsView.ts`.
 *
 * Keys are kept as text, such as `ctrl+shift+ArrowDown`: the modifiers in
 * that order (Command counts as Ctrl), then the key. A letter is the one on
 * the keyboard's Latin layout, so a shortcut works in any alphabet.
 */
import * as Schema from 'effect/Schema'

import { english, t } from './words'

/** What the person changed of one shortcut. */
const Changed = Schema.Struct({
  // Its keys instead of the usual ones; none once cleared.
  keys: Schema.optional(Schema.Array(Schema.String)),
  // Turned off, its keys kept.
  off: Schema.optional(Schema.Boolean),
})
type Changed = typeof Changed.Type

/** By the action's id, only those changed. Kept in the page's Settings. */
export const ShortcutSettings = Schema.Record(Schema.String, Changed)
export type ShortcutSettings = typeof ShortcutSettings.Type

/** The shortcut waiting for its new keys. */
export const ShortcutCapture = Schema.Struct({
  action: Schema.String,
  // The keys the new ones take the place of; "" adds to them.
  instead: Schema.String,
  // Why the last press was not taken.
  note: Schema.String,
})
export type ShortcutCapture = typeof ShortcutCapture.Type

type Shortcut = {
  readonly title: string
  readonly keys: ReadonlyArray<string>
  // Where it works: the chats, or the photo viewer and stories.
  // or while a part of the message being written is chosen.
  readonly where?: 'viewer' | 'text'
  // The desktop app's only.
  readonly desktop?: true
  // Goes on while the key is held.
  readonly held?: true
}

const chats = {
  search: { title: english('Search all chats'), keys: ['ctrl+k'] },
  searchChat: { title: english('Search in the chat'), keys: ['ctrl+f'] },
  nextChat: {
    title: english('Next chat'),
    keys: ['alt+ArrowDown', 'ctrl+PageDown', 'ctrl+Tab'],
    held: true,
  },
  previousChat: {
    title: english('Previous chat'),
    keys: ['alt+ArrowUp', 'ctrl+PageUp', 'ctrl+shift+Tab'],
    held: true,
  },
  nextUnread: {
    title: english('Next chat with unread messages'),
    keys: ['alt+shift+ArrowDown'],
  },
  previousUnread: {
    title: english('Previous chat with unread messages'),
    keys: ['alt+shift+ArrowUp'],
  },
  closeChat: { title: english('Close the chat'), keys: ['ctrl+w', 'ctrl+F4'] },
  savedMessages: { title: english('Saved messages'), keys: ['ctrl+0'] },
  archive: { title: english('Archived chats'), keys: ['ctrl+9'] },
  contacts: { title: english('Contacts'), keys: ['ctrl+j'] },
  newChat: { title: english('New chat'), keys: [] },
  newGroup: { title: english('New group'), keys: [] },
} satisfies Record<string, Shortcut>

const folders = {
  folder1: { title: english('All chats'), keys: ['ctrl+1'] },
  folder2: { title: english('Folder 2'), keys: ['ctrl+2'] },
  folder3: { title: english('Folder 3'), keys: ['ctrl+3'] },
  folder4: { title: english('Folder 4'), keys: ['ctrl+4'] },
  folder5: { title: english('Folder 5'), keys: ['ctrl+5'] },
  folder6: { title: english('Folder 6'), keys: ['ctrl+6'] },
  folder7: { title: english('Folder 7'), keys: ['ctrl+7'] },
  folder8: { title: english('Folder 8'), keys: ['ctrl+8'] },
  nextFolder: { title: english('Next folder'), keys: ['ctrl+shift+ArrowDown'] },
  previousFolder: {
    title: english('Previous folder'),
    keys: ['ctrl+shift+ArrowUp'],
  },
} satisfies Record<string, Shortcut>

const chat = {
  markRead: { title: english('Mark the chat as read'), keys: ['ctrl+r'] },
  mute: { title: english('Mute or unmute the chat'), keys: [] },
  pin: { title: english('Pin or unpin the chat'), keys: [] },
  archiveChat: { title: english('Archive or unarchive the chat'), keys: [] },
  deleteChat: { title: english('Delete the chat (asks first)'), keys: [] },
  profile: { title: english('Chat info'), keys: [] },
  chatMenu: { title: english('Chat menu'), keys: ['ctrl+\\'] },
  scheduled: { title: english('Scheduled messages'), keys: ["ctrl+'"] },
} satisfies Record<string, Shortcut>

const messages = {
  editLast: {
    title: english('Edit your last message (in an empty message field)'),
    keys: ['ArrowUp'],
  },
  replyPrevious: {
    title: english('Reply to the message above'),
    keys: ['ctrl+ArrowUp'],
    held: true,
  },
  replyNext: {
    title: english('Reply to the message below'),
    keys: ['ctrl+ArrowDown'],
    held: true,
  },
  attach: { title: english('Attach a file'), keys: ['ctrl+o'] },
  emoji: { title: english('Emoji and stickers'), keys: [] },
  recordVoice: { title: english('Record a voice message'), keys: [] },
} satisfies Record<string, Shortcut>

const formatting = {
  bold: { title: english('Bold'), keys: ['ctrl+b'], where: 'text' },
  italic: { title: english('Italic'), keys: ['ctrl+i'], where: 'text' },
  underline: { title: english('Underline'), keys: ['ctrl+u'], where: 'text' },
  strike: {
    title: english('Strikethrough'),
    keys: ['ctrl+shift+x'],
    where: 'text',
  },
  code: { title: english('Monospace'), keys: ['ctrl+shift+m'], where: 'text' },
  spoiler: { title: english('Spoiler'), keys: ['ctrl+shift+p'], where: 'text' },
  quote: { title: english('Quote'), keys: ['ctrl+shift+.'], where: 'text' },
  link: { title: english('Link'), keys: ['ctrl+k'], where: 'text' },
} satisfies Record<string, Shortcut>

const player = {
  playPause: { title: english('Play or pause'), keys: [] },
  nextTrack: { title: english('Next track'), keys: [] },
  previousTrack: { title: english('Previous track'), keys: [] },
  stopPlayer: { title: english('Close the player'), keys: [] },
} satisfies Record<string, Shortcut>

const viewer = {
  viewerPrevious: {
    title: english('Previous photo, video or story'),
    keys: ['ArrowLeft'],
    where: 'viewer',
  },
  viewerNext: {
    title: english('Next photo, video or story'),
    keys: ['ArrowRight'],
    where: 'viewer',
  },
} satisfies Record<string, Shortcut>

const app = {
  close: { title: english('Close what is open on top'), keys: ['Escape'] },
  settings: { title: english('Settings'), keys: ['ctrl+,'] },
  shortcuts: { title: english('Keyboard shortcuts'), keys: ['ctrl+/'] },
  music: { title: english('Music'), keys: [] },
  theme: { title: english('Day or night mode'), keys: [] },
  ghost: { title: english('Ghost mode'), keys: [] },
  minimise: {
    title: english('Minimise the window'),
    keys: ['ctrl+m'],
    desktop: true,
  },
  hide: { title: english('Close the window'), keys: [], desktop: true },
  quit: { title: english('Quit'), keys: ['ctrl+q'], desktop: true },
} satisfies Record<string, Shortcut>

const GROUPS: ReadonlyArray<readonly [string, Record<string, Shortcut>]> = [
  [english('Chats'), chats],
  [english('Folders'), folders],
  [english('The open chat'), chat],
  [english('Messages'), messages],
  [english('Chosen text in the message field'), formatting],
  [english('Player'), player],
  [english('Viewer'), viewer],
  [english('App'), app],
]

const EVERY = {
  ...chats,
  ...folders,
  ...chat,
  ...messages,
  ...formatting,
  ...player,
  ...viewer,
  ...app,
}

export type ShortcutId = keyof typeof EVERY

export const isShortcut = (id: string): id is ShortcutId =>
  Object.hasOwn(EVERY, id)

type Listed = Shortcut & { readonly id: ShortcutId; readonly group: string }

/** Every shortcut, as the settings list them. */
export const SHORTCUTS: ReadonlyArray<Listed> = GROUPS.flatMap(([group, of]) =>
  Object.entries<Shortcut>(of).flatMap(([id, shortcut]) =>
    isShortcut(id) ? [{ ...shortcut, id, group }] : [],
  ),
)

const MODIFIERS = new Set([
  'Shift',
  'Control',
  'Alt',
  'Meta',
  'AltGraph',
  'CapsLock',
  'Dead',
  'Process',
  'Unidentified',
])

// The keys with a sign, by where they are: Shift and other alphabets
// change what they write.
const SIGNS: Readonly<Record<string, string>> = {
  Comma: ',',
  Period: '.',
  Slash: '/',
  Backslash: '\\',
  Quote: "'",
  Semicolon: ';',
  Minus: '-',
  Equal: '=',
  BracketLeft: '[',
  BracketRight: ']',
  Backquote: '`',
}

type Press = {
  readonly key: string
  readonly code?: string
  readonly ctrl?: boolean
  readonly meta?: boolean
  readonly alt?: boolean
  readonly shift?: boolean
}

const baseKey = ({ key, code = '' }: Press): string => {
  if (/^[a-z]$/i.test(key)) {
    return key.toLowerCase()
  }
  if (key === ' ') {
    return 'Space'
  }
  if (key.length > 1) {
    return key
  }
  const placed = /^(?:Key|Digit)([A-Z0-9])$/.exec(code)?.[1]
  return placed === undefined ? (SIGNS[code] ?? key) : placed.toLowerCase()
}

/** A press as its keys' text; "" for a modifier alone. */
export const keysOf = (press: Press): string =>
  MODIFIERS.has(press.key)
    ? ''
    : [
        ...(press.ctrl === true || press.meta === true ? ['ctrl'] : []),
        ...(press.alt === true ? ['alt'] : []),
        ...(press.shift === true ? ['shift'] : []),
        baseKey(press),
      ].join('+')

const NAMES: Readonly<Record<string, string>> = {
  ctrl: 'Ctrl',
  alt: 'Alt',
  shift: 'Shift',
  ArrowUp: '↑',
  ArrowDown: '↓',
  ArrowLeft: '←',
  ArrowRight: '→',
  PageUp: 'Page Up',
  PageDown: 'Page Down',
  Escape: 'Esc',
}

const partsOf = (keys: string): ReadonlyArray<string> =>
  // The plus key itself is the last part.
  keys.endsWith('++')
    ? [...keys.slice(0, -2).split('+'), '+']
    : keys === '+'
      ? ['+']
      : keys.split('+')

/** Keys as the person reads them: `Ctrl+Shift+↓`. */
export const keysLabel = (keys: string): string =>
  partsOf(keys)
    .map(part => NAMES[part] ?? (part.length === 1 ? part.toUpperCase() : part))
    .join('+')

// What a field needs for writing, and the page for going round it.
const WRITING = new Set(['Enter', 'Tab', 'Space', 'Backspace', 'Delete'])

/** Why these keys cannot be a shortcut; "" when they can. */
export const refusal = (keys: string): string => {
  const parts = partsOf(keys)
  const base = parts.at(-1) ?? ''
  const held = parts.includes('ctrl') || parts.includes('alt')
  return held || (base.length > 1 && !WRITING.has(base))
    ? ''
    : t('That key writes text: hold Ctrl or Alt with it')
}

/** A shortcut's keys now, also while it is off. */
export const keysNow = (
  settings: ShortcutSettings | undefined,
  id: ShortcutId,
): ReadonlyArray<string> =>
  settings?.[id]?.keys ??
  SHORTCUTS.find(shortcut => shortcut.id === id)?.keys ??
  []

export const isOff = (
  settings: ShortcutSettings | undefined,
  id: ShortcutId,
): boolean => settings?.[id]?.off === true

/** Whether the person changed anything of it. */
export const isChanged = (
  settings: ShortcutSettings | undefined,
  id: ShortcutId,
): boolean => settings?.[id] !== undefined

/** The shortcuts a press means, in the order of the list. */
export const shortcutsFor = (
  settings: ShortcutSettings | undefined,
  press: Press,
): ReadonlyArray<Listed> => {
  const keys = keysOf(press)
  return keys === ''
    ? []
    : SHORTCUTS.filter(
        ({ id }) =>
          !isOff(settings, id) && keysNow(settings, id).includes(keys),
      ).sort(
        // For chosen text first: elsewhere the same keys do something else.
        (a, b) => Number(b.where === 'text') - Number(a.where === 'text'),
      )
}

/** The other shortcuts, of those shown, that take one of its keys too. */
export const clashesOf = (
  settings: ShortcutSettings | undefined,
  id: ShortcutId,
  desktop: boolean,
): ReadonlyArray<{ readonly keys: string; readonly title: string }> => {
  const own = SHORTCUTS.find(shortcut => shortcut.id === id)
  return own === undefined || isOff(settings, id)
    ? []
    : SHORTCUTS.filter(
        other =>
          other.id !== id &&
          (other.desktop !== true || desktop) &&
          // The viewer covers the chats, so both may have a key; Esc and
          // the app's work over it too. What is for chosen text goes before
          // the others only while some is.
          (other.where === own.where ||
            (other.where !== 'text' &&
              own.where !== 'text' &&
              (other.group === 'App' || own.group === 'App'))) &&
          !isOff(settings, other.id),
      ).flatMap(other =>
        keysNow(settings, other.id)
          .filter(keys => keysNow(settings, id).includes(keys))
          .map(keys => ({ keys, title: other.title })),
      )
}

const sameKeys = (a: ReadonlyArray<string>, b: ReadonlyArray<string>) =>
  a.length === b.length && a.every((keys, index) => keys === b[index])

/** Changes a shortcut; what is as usual again is not kept. */
export const changeShortcut = (
  settings: ShortcutSettings | undefined,
  id: ShortcutId,
  change: Changed,
): ShortcutSettings => {
  const { [id]: before, ...others } = settings ?? {}
  const next = { ...before, ...change }
  const usual = SHORTCUTS.find(shortcut => shortcut.id === id)?.keys ?? []
  const kept: Changed = {
    ...(next.keys === undefined || sameKeys(next.keys, usual)
      ? {}
      : { keys: next.keys }),
    ...(next.off === true ? { off: true } : {}),
  }
  return Object.keys(kept).length === 0 ? others : { ...others, [id]: kept }
}

/** New keys in place of `instead`, or besides the others. */
export const withKeys = (
  before: ReadonlyArray<string>,
  instead: string,
  keys: string,
): ReadonlyArray<string> => {
  const next = before.includes(instead)
    ? before.map(known => (known === instead ? keys : known))
    : [...before, keys]
  return next.filter((known, index) => next.indexOf(known) === index)
}

const Action = { action: Schema.String }

/** The page's messages for the shortcuts. */
export const shortcutMessages = {
  // In Settings: wait for new keys, give them up, or take what was pressed.
  ClickedShortcutKeys: { ...Action, instead: Schema.String },
  CancelledShortcutKeys: {},
  PressedShortcutKeys: { keys: Schema.String },
  ClickedClearShortcut: Action,
  ToggledShortcut: Action,
  ClickedUsualShortcut: Action,
  ClickedUsualShortcuts: {},
  // The shortcuts that no button does.
  PressedSearchChats: {},
  PressedSearchChat: {},
  PressedEditLast: {},
  CheckedEditLast: {
    chatId: Schema.String,
    messageId: Schema.String,
    canEdit: Schema.Boolean,
  },
  PressedReplyStep: { step: Schema.Literals([-1, 1]) },
  PressedWindow: { what: Schema.Literals(['minimise', 'hide', 'quit']) },
} as const
