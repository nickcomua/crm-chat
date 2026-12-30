import * as Option from 'effect/Option'
import { UiStruct } from 'effect/ui'
import { HtmlLocator, HtmlScene } from 'effect/ui/html/testing'
import { Story } from 'effect/ui/testing'
import ts from 'typescript'
import { afterEach, beforeEach, describe, expect, it } from 'vitest'

import { shownText } from './chatFace'
import { Language } from './languageSchema'
import { fromRust, patterns, words as ukrainian } from './languages/uk'
// main.ts first: the page's modules import each other.
import { App, Message, type Model, initialModel } from './main'
import { decodeFace } from './telegram'
import { keptLanguage, loadLanguage, speak, t, tCount, told } from './words'

const languages = { uk: ukrainian }

/** The files whose texts all go through `t`; the others follow. */
const MOVED = [
  'accountManager',
  'accountPanel',
  'accountPushes',
  'accountTrouble',
  'activity',
  'addressBookState',
  'addressBookView',
  'appLock',
  'articleView',
  'aside',
  'asideView',
  'attachMenu',
  'autoLoad',
  'backup',
  'bots',
  'cameraView',
  'cardsView',
  'carriage',
  'chatFace',
  'chatKey',
  'chatPick',
  'cloneLogin',
  'commands',
  'contactConnect',
  'contactParts',
  'contactShared',
  'contactsPage',
  'contactsView',
  'crash',
  'dates',
  'deleted',
  'deletedView',
  'details',
  'detailsPage',
  'devicesPage',
  'duplicates',
  'effects',
  'export',
  'finder',
  'formatting',
  'forumView',
  'forward',
  'ghostView',
  'gifs',
  'historyFailure',
  'incoming',
  'join',
  'languages',
  'later',
  'libraryUpdates',
  'libraryView',
  'linkCard',
  'linkMediaView',
  'linkPreviewView',
  'loginFields',
  'loginView',
  'look',
  'lookPage',
  'mainMenu',
  'looks',
  'mediaEditor',
  'mediaEditorView',
  'mediaView',
  'membersView',
  'messageInfo',
  'mp4Trim',
  'myCardView',
  'networkLogin',
  'newChatsPage',
  'notices',
  'overlays',
  'ownBio',
  'ownPhotos',
  'ownStories',
  'panelParts',
  'passwordPage',
  'pasteLogin',
  'people',
  'peopleView',
  'photoApps',
  'pictureLog',
  'pins',
  'places',
  'placesCalls',
  'placesView',
  'player',
  'poll',
  'pollView',
  'privacyPage',
  'profileBio',
  'profileView',
  'proxy',
  'push',
  'reactions',
  'recordButton',
  'replying',
  'richText',
  'rooms',
  'roomsView',
  'roster',
  'schedule',
  'sendHow',
  'sendOptions',
  'sendPreviewView',
  'senderSearch',
  'shareIn',
  'shareOut',
  'shareTargets',
  'shellView',
  'settingsParts',
  'settingsView',
  'shortcuts',
  'shortcutsView',
  'shownChat',
  'shownChatView',
  'sims',
  'slackLogin',
  'spam',
  'spamPage',
  'speech',
  'speechView',
  'stars',
  'stickerShelf',
  'storagePage',
  'stories',
  'storiesView',
  'stylePicker',
  'suggest',
  'telegram',
  'threadView',
  'topics',
  'topicsView',
  'unreadBadge',
  'unseen',
  'unsentTexts',
  'videoRecorder',
  'videoSizes',
  'viewerVideo',
  'voiceRecorder',
  'writing',
]

beforeEach(async () => {
  localStorage.clear()
  await Promise.all(Language.literals.map(loadLanguage))
})
afterEach(() => speak())

describe('a text', () => {
  it('is in the language that is spoken, with its values', () => {
    expect(t('Proxy for {network}', { network: 'Telegram' })).toBe(
      'Proxy for Telegram',
    )
    speak('uk')
    expect(t('Proxy for {network}', { network: 'Telegram' })).toBe(
      'Проксі для Telegram',
    )
  })

  it('a language does not have is in English', () => {
    speak('uk')
    const unknown: string = 'Nobody wrote {what}'
    expect(t(unknown)).toBe('Nobody wrote {what}')
    expect(tCount(2, '{count} oddity', '{count} oddities')).toBe('2 oddities')
    // Names every object has are no translations.
    const inherited: string = 'constructor'
    expect(t(inherited)).toBe('constructor')
  })

  it('shows no mark that tells it from its like', () => {
    expect(t('Usual##colours')).toBe('Usual')
    const unknown: string = 'Usual##nowhere'
    speak('uk')
    expect(t(unknown)).toBe('Usual')
  })

  it('leaves braces in a value as they are', () => {
    expect(t('Proxy for {network}', { network: '{network}' })).toBe(
      'Proxy for {network}',
    )
  })

  it('from Rust is looked up by what it says, else shown as it came', () => {
    const sentence = 'The account is not logged in'
    expect(told(sentence)).toBe(sentence)
    speak('uk')
    expect(told(sentence)).toBe(fromRust['Every network'][sentence])
    expect(told('PEER_FLOOD: {wait}##x')).toBe('PEER_FLOOD: {wait}##x')
    expect(told('constructor')).toBe('constructor')
  })

  it('of a row is translated only where the core says it is its own', () => {
    const row = { id: 'a:1', text: 'Photo', date: 1, unread: 0 }
    const preview = (extra: object) =>
      decodeFace({ ...row, ...extra }).map(face =>
        shownText({ text: face.preview, label: face.label }),
      )
    expect(preview({ label: true })).toEqual(['Photo'])
    speak('uk')
    expect(preview({ label: true })).toEqual(['Фото'])
    // Somebody wrote "Photo".
    expect(preview({})).toEqual(['Photo'])
  })

  it('follows its number', () => {
    const files = (count: number) =>
      tCount(count, '{count} file', '{count} files')
    expect([1, 2, 1234].map(files)).toEqual([
      '1 file',
      '2 files',
      '1,234 files',
    ])
    speak('uk')
    expect([1, 2, 5, 11, 21, 22].map(files)).toEqual([
      '1 файл',
      '2 файли',
      '5 файлів',
      '11 файлів',
      '21 файл',
      '22 файли',
    ])
  })
})

describe('the choice', () => {
  const story = (model: Model, steps: (s: Story.Steps<typeof App>) => void) =>
    steps(Story.start(App, {}).given(model))
  const signedIn: Model = UiStruct.evolve(initialModel, {
    login: { _tag: 'Closed' },
    settingsOpen: true,
    accounts: [{ id: 'a', title: 'Me', network: 'telegram', chats: [] }],
  })

  it('is kept once its words are here, and read before the page starts', () => {
    story(signedIn, s => {
      s.send(Message.LoadedLanguage({ language: 'uk' }))
      expect(s.model.settings.language).toBe('uk')
    })
    expect(keptLanguage()).toBe('en')
    localStorage.setItem('crm-chat.settings', '{"language":"uk"}')
    expect(keptLanguage()).toBe('uk')
    localStorage.setItem('crm-chat.settings', '{"language":"xx"}')
    expect(keptLanguage()).toBe('en')
    localStorage.setItem('crm-chat.settings', 'broken')
    expect(keptLanguage()).toBe('en')
  })

  // Russian was a choice once: who made it keeps everything else.
  it('is English when the kept one is no longer there', () => {
    localStorage.setItem(
      'crm-chat.settings',
      JSON.stringify({
        ghost: true,
        ghostChats: ['a:1'],
        streamer: true,
        language: 'ru',
      }),
    )
    expect(keptLanguage()).toBe('en')
    const { model } = Story.start(App, {})
    expect(model.settings.language).toBeUndefined()
    expect(model.settings).toMatchObject({
      ghost: true,
      ghostChats: ['a:1'],
      streamer: true,
    })
    expect(model.notice).toBe('')
    HtmlScene.start(App, {})
      .given({
        ...signedIn,
        settings: model.settings,
        settingsTab: 'Language',
      })
      .expect(HtmlLocator.role('radiogroup', { name: 'Language' }))
      .toExist()
  })

  it('changes nothing when its words do not come', () => {
    story(signedIn, s => {
      s.send(Message.FailedLanguage())
      expect(s.model.settings.language).toBeUndefined()
      expect(s.model.notice).toBe('This language could not be loaded.')
    })
  })

  it('redraws the page in it, and the lock too', () => {
    const settings = { ...signedIn.settings, language: 'uk' as const }
    HtmlScene.start(App, {})
      .given({ ...signedIn, settings })
      .expect(HtmlLocator.role('region', { name: 'Блокування програми' }))
      .toExist()
    HtmlScene.start(App, {})
      .given({ ...signedIn, settings, settingsTab: 'Language' })
      .expect(HtmlLocator.role('radiogroup', { name: 'Мова (Language)' }))
      .toExist()
    HtmlScene.start(App, {})
      .given({
        ...signedIn,
        settings,
        appLock: { ...signedIn.appLock, stored: Option.none(), locked: true },
      })
      .expect(HtmlLocator.role('dialog', { name: 'Програму заблоковано' }))
      .toExist()
  })
})

type Use = {
  readonly at: string
  readonly text: string
  readonly counts: boolean
}

const sources = import.meta.glob<string>(['./*.ts', '!./*.test.ts'], {
  query: '?raw',
  import: 'default',
  eager: true,
})

const nameOf = (node: ts.Node): string =>
  ts.isIdentifier(node)
    ? node.text
    : ts.isPropertyAccessExpression(node)
      ? node.name.text
      : ''

/** Every call of `t`, `tCount` and `english`, and what is wrong with it. */
const read = () => {
  const uses: Array<Use> = []
  const wrong: Array<string> = []
  for (const [path, source] of Object.entries(sources)) {
    const file = path.slice(2, -3)
    if (file === 'words' || !source.includes("from './words'")) {
      continue
    }
    const tree = ts.createSourceFile(path, source, ts.ScriptTarget.Latest, true)
    const visit = (node: ts.Node, later: boolean): void => {
      if (ts.isCallExpression(node)) {
        const name = nameOf(node.expression)
        const at = `${file}:${tree.getLineAndCharacterOfPosition(node.getStart()).line + 1}`
        if (name === 't' || name === 'tCount' || name === 'english') {
          const text = node.arguments[name === 'tCount' ? 2 : 0]
          if (text !== undefined && ts.isStringLiteralLike(text)) {
            uses.push({ at, text: text.text, counts: name === 'tCount' })
          } else if (
            name !== 't' ||
            text === undefined ||
            ts.isTemplateExpression(text) ||
            ts.isBinaryExpression(text)
          ) {
            wrong.push(`${at}: the text is put together, so no language has it`)
          }
          if (name !== 'english' && !later) {
            wrong.push(`${at}: said before the language is known`)
          }
        }
      }
      const inside = later || ts.isFunctionLike(node)
      ts.forEachChild(node, child => visit(child, inside))
    }
    visit(tree, false)
  }
  return { uses, wrong }
}

/** A table of labels, by its name: `TAB_LABELS`. */
const namesLabels = (table: ts.Node): boolean =>
  ts.isAsExpression(table.parent)
    ? namesLabels(table.parent)
    : ts.isVariableDeclaration(table.parent) &&
      /label/iu.test(table.parent.name.getText())

/** Whether what stands here is shown: a child, or a label by its name. */
const shown = (node: ts.Node): boolean => {
  const { parent } = node
  return (ts.isConditionalExpression(parent) && parent.condition !== node) ||
    (ts.isBinaryExpression(parent) &&
      parent.right === node &&
      ['||', '??'].includes(parent.operatorToken.getText())) ||
    (ts.isPropertyAssignment(parent) && namesLabels(parent.parent))
    ? ts.isPropertyAssignment(parent) || shown(parent)
    : ts.isCallExpression(parent)
      ? nameOf(parent.expression) === 'children'
      : ts.isPropertyAssignment(parent) &&
        /^['"]?(act|alt|aria-label|label|placeholder|title)['"]?$/u.test(
          parent.name.getText(),
        )
}

/** A text for people that `t` does not know of. */
const bare = (file: string): ReadonlyArray<string> => {
  const source = sources[`./${file}.ts`] ?? ''
  const tree = ts.createSourceFile(file, source, ts.ScriptTarget.Latest, true)
  const found: Array<string> = []
  const visit = (node: ts.Node): void => {
    if (ts.isImportDeclaration(node) || ts.isTypeNode(node)) {
      return
    }
    if (
      ts.isCallExpression(node) &&
      ['t', 'tCount', 'english', 'class', 'error', 'make'].includes(
        nameOf(node.expression),
      )
    ) {
      // `make` names a command or a subscription; its body is looked at.
      if (nameOf(node.expression) === 'make') {
        node.arguments.slice(1).forEach(visit)
      }
      return
    }
    const text = ts.isStringLiteralLike(node)
      ? node.text
      : ts.isTemplateExpression(node)
        ? node.head.text + node.templateSpans.map(s => s.literal.text).join('')
        : ''
    if (
      /^[A-Z][a-z’']*[ .…?]|[a-z,] [a-z]+ [a-z]/u.test(text) ||
      (/^[A-Z][a-z]+$/u.test(text) && shown(node))
    ) {
      found.push(`${file}: ${text}`)
    }
    ts.forEachChild(node, visit)
  }
  visit(tree)
  return found
}

/** The screens of the reader's list; a file not named here has its own name. */
const SCREENS: Readonly<Record<string, string>> = {
  accountManager: 'Settings: the accounts and the page of each',
  accountPanel: 'Account settings: the names of the pages',
  accountTrouble: 'When an account is not connected',
  activity: 'Who is typing',
  addressBookState: 'Contacts: notices',
  addressBookView: 'Contacts: importing, notices',
  appLock: 'App lock',
  articleView: 'Reading a page in the app',
  aside: 'Sounds of a chat, notes, events, communities: notices',
  asideView: 'Sounds of a chat, notes, events, communities',
  attachMenu: 'The paper clip menu',
  autoLoad: 'Settings: what loads by itself',
  backup: 'Messenger: earlier messages from the backup',
  bots: 'Bots',
  cameraView: 'Camera',
  cardsView: 'Special messages: gifts, invites, checklists',
  carriage: 'Google Messages: SMS and RCS',
  chatFace: 'Connection, last seen, sizes, days',
  chatKey: 'Secret chats and encryption',
  cloneLogin: 'Telegram: logging in again for notifications',
  commands: 'Notices of what failed',
  contactConnect: 'Contacts: connecting an account',
  contactParts: 'Contacts: where an account is',
  contactShared: 'Contacts: what all chats of somebody have, and the file',
  contactsPage: 'Contacts: the list and the page of each',
  contactsView: 'Sending a contact',
  myCardView: 'Contacts: "Me", one\'s own card',
  shareOut: 'Sharing text with another app',
  dates: 'Dates and timers',
  deleted: 'Deleted messages: notices',
  deletedView: 'Deleted messages',
  details: 'Message details: the window',
  detailsPage: 'Account settings: name, username, birthday',
  devicesPage: 'Account settings: devices',
  duplicates: 'An account added twice',
  effects: 'Dice and effects',
  export: 'Saving a chat to files',
  finder: 'Find messages',
  formatting: 'Formatting of text',
  forward: 'Forwarding',
  ghostView: 'Ghost mode in one chat',
  gifs: 'GIFs',
  join: 'Joining a chat, message requests',
  joinLink: 'Links to chats',
  languages: 'Settings: the language',
  later: 'Reminders, snoozing, sending later',
  libraryStore: 'Music library: the stored songs',
  libraryUpdates: 'Music library: notices',
  libraryView: 'Music library',
  linkCard: 'Link preview when writing',
  linkMediaView: 'Media behind a link',
  linkPreviewView: 'Link previews',
  loginFields: 'Login: the phone number',
  loginView: 'Login: Telegram',
  look: 'The look: a picture as the background',
  lookPage: 'Settings: appearance',
  main: 'The app as a whole: notices',
  mediaEditor: 'Editing: shapes and colours',
  mediaEditorView: 'Editing a photo or video',
  mediaView: 'Photos, videos, voice and files in a chat',
  membersView: 'Members of a group',
  messageInfo: 'Message details: the rows',
  mp4Trim: 'Trimming a video',
  networkLogin: 'Login: the other networks',
  newChatsPage: 'Account settings: timer of new chats',
  notices: 'Notifications of the page',
  overlays: 'Menus, questions, search in a chat',
  ownBio: 'My bio',
  ownPhotos: 'My photos',
  ownStories: 'Adding a story',
  passwordPage: 'Account settings: password, e-mail, passkeys',
  pasteLogin: 'Login: pasting a session',
  people: 'What a person is to you, and the buttons',
  peopleView: 'People on networks, friend requests, new group',
  pictureEdit: 'Editing a photo: what fails',
  pins: 'Pinned messages',
  places: 'Locations: lines',
  placesCalls: 'Locations: what fails',
  placesView: 'Locations and the map',
  player: 'Player',
  poll: 'Polls: lines and what is wrong',
  pollView: 'Polls',
  privacyPage: 'Account settings: privacy',
  profileBio: 'Profile: the bio',
  profileView: 'Profile',
  proxy: 'Proxies',
  push: 'Notifications in the browser',
  reactions: 'Reactions',
  recordButton: 'The record button',
  replying: 'Replying in another chat, quoting',
  richText: 'Text of a message',
  rooms: 'Groups, folders, topics: rights, times, titles',
  roomsView: 'Groups, folders, topics: the windows',
  roster: 'Who reacted, read or voted',
  schedule: 'Scheduled messages',
  sendHow: 'Media that goes after a look',
  sendOptions: 'Times to send at',
  sendPreviewView: 'The window before sending files',
  senderSearch: 'Search by member',
  shareIn: 'Sharing into the app',
  shellView: 'The chat list, the head and menu of a chat',
  settingsParts: 'Settings: the parts of every page',
  settingsView: 'Settings: the list, privacy, notifications, data',
  shortcuts: 'Keyboard shortcuts',
  shortcutsView: 'Settings: keyboard shortcuts',
  sims: 'Google Messages: SIM cards',
  slackLogin: 'Login: Slack',
  songLinks: 'Music library: links',
  spam: 'Reporting spam',
  spamPage: 'Account settings: spam',
  speech: 'Voice to text',
  speechView: 'Voice messages as text',
  stars: 'Starred messages',
  stickerShelf: 'Stickers',
  storagePage: 'Account settings: storage',
  stories: 'Stories: notices',
  storiesView: 'Stories and posts',
  suggest: 'What the field suggests',
  telegram: 'What Telegram says no to',
  telegramWorker: 'Telegram in the browser',
  threadView: 'Messages in a chat',
  topics: 'Topics and comments: lines',
  topicsView: 'Topics of a group',
  unreadBadge: 'Unread counts',
  unseen: 'Buttons to the next mention or reaction',
  unsentTexts: 'Messages the app closed on',
  upload: 'Files on their way',
  videoRecorder: 'Recording a video message',
  videoSizes: 'Video player: quality',
  viewerVideo: 'Video player',
  voiceRecorder: 'Recording voice',
  writing: 'Why nothing can be written',
}

/** A text as a cell of a Markdown table. */
const cell = (text: string) => text.replaceAll('|', '\\|').replaceAll('\n', ' ')

/** Every text and its words, by the screen that first says it. */
const readersList = (
  uses: ReadonlyArray<Use>,
  words: Readonly<Record<string, string | object>>,
  rust: Readonly<Record<string, Readonly<Record<string, string>>>>,
): string => {
  const seen = new Set<string>()
  const screens = new Map<string, Array<string>>()
  for (const { at, text } of uses) {
    const said = words[text]
    if (seen.has(text) || said === undefined) {
      continue
    }
    seen.add(text)
    const file = at.split(':')[0] ?? ''
    const screen = SCREENS[file] ?? file
    const forms =
      typeof said === 'string'
        ? said
        : [...new Set(Object.values(said))].join(' / ')
    const [shown = '', apart] = text.split('##')
    screens.set(screen, [
      ...(screens.get(screen) ?? []),
      `| ${cell(shown)}${apart === undefined ? '' : ` *(${apart})*`} | ${cell(forms)} |`,
    ])
  }
  return [
    '# The Ukrainian words, for a reader',
    '',
    'Written by a machine; a speaker has to read them. Made by the page tests',
    '(`npx vitest run src/words.test.ts -u`): correct `uk.ts`, not this file.',
    'A word in brackets says where a text is used. Forms for one, few, many and',
    'part of a thing are divided by a slash. Last, by network, what the core',
    'says when something fails: that is in `fromRust.uk.json`, and in',
    '`patterns.uk.json` where it has values.',
    ...[...screens]
      .sort(([a], [b]) => (a < b ? -1 : 1))
      .flatMap(([screen, rows]) => [
        '',
        `## ${screen}`,
        '',
        '| English | Ukrainian |',
        '| --- | --- |',
        ...rows,
      ]),
    ...Object.entries(rust).flatMap(([who, sentences]) => [
      '',
      `## Said by the core: ${who}`,
      '',
      '| English | Ukrainian |',
      '| --- | --- |',
      ...Object.entries(sentences).map(
        ([english, said]) => `| ${cell(english)} | ${cell(said)} |`,
      ),
    ]),
    ...withValues(),
    '',
  ].join('\n')
}

/** The sentences with values, for the same reader. */
const withValues = (): ReadonlyArray<string> => {
  const rows = (
    title: string,
    said: ReadonlyArray<readonly [string, string]>,
  ) => [
    '',
    `## ${title}`,
    '',
    '| English | Ukrainian |',
    '| --- | --- |',
    ...said.map(([english, words]) => `| ${cell(english)} | ${cell(words)} |`),
  ]
  return [
    '',
    'Below, `{…}` stands for a value. What follows a stroke in it says how the',
    'value is written: `time` as "2 год", `people` as "вас" for "you".',
    ...Object.entries(patterns.sentences).flatMap(([who, said]) =>
      rows(`With values: ${who}`, Object.entries(said)),
    ),
    ...Object.entries(patterns.lines).flatMap(([who, said]) =>
      rows(
        `Grey lines, after "Ви" / after a name: ${who}`,
        Object.entries(said).map(([english, { you, they }]) => [
          english,
          `${you} / ${they}`,
        ]),
      ),
    ),
    ...Object.entries(patterns.log).flatMap(([who, said]) =>
      rows(`What admins did: ${who}`, Object.entries(said)),
    ),
    ...rows('Parts of those sentences', [
      ...Object.entries(patterns.parts),
      ...Object.entries(patterns.counts).map(
        ([one, forms]) =>
          [one, [...new Set(Object.values(forms))].join(' / ')] as const,
      ),
      ...Object.entries(patterns.names),
    ]),
  ]
}

const holes = (text: string): string =>
  [...new Set(text.match(/\{\w+\}/gu) ?? [])].sort().join(' ')

describe('the texts in the code', () => {
  const { uses, wrong } = read()

  it('can be translated', () => {
    expect(uses.length).toBeGreaterThan(100)
    expect(wrong).toEqual([])
  })

  it('are all said through t in the files moved over', () => {
    // CSS, what the shell calls things, keys, a name, the log, and the core's
    // own English that a text is compared with, and a report to be copied.
    const kept =
      /gradient|safe-area|rgba|\b[a-z]+-(?:\d|\[|full|none|tg-)|: (?:All|Alt|Page (?:Up|Down)|Choose…|Somebody who stays unnamed|Can't go|Google Chat|voice: .*|send : .*|: mark read .*|the app closed first)$/u
    expect(MOVED.flatMap(bare).filter(line => !kept.test(line))).toEqual([])
  })

  it('are all in the list for a reader', async () => {
    await expect(readersList(uses, ukrainian, fromRust)).toMatchFileSnapshot(
      './languages/uk.md',
    )
  })

  // That each is still said in Rust: scripts/rust-sentences.mjs.
  it('and the sentences from Rust do not contradict each other', () => {
    const page: Readonly<Record<string, string | object>> = ukrainian
    const said = new Map<string, string>()
    for (const [english, words] of Object.values(fromRust).flatMap(group =>
      Object.entries<string>(group),
    )) {
      expect(words.trim()).not.toBe('')
      expect([english, words]).toEqual([
        english,
        page[english] ?? said.get(english) ?? words,
      ])
      said.set(english, words)
    }
  })

  for (const [language, words] of Object.entries(languages)) {
    it(`have each its ${language} words, and nothing else does`, () => {
      const known = new Set(uses.map(({ text }) => text))
      expect(uses.filter(({ text }) => !Object.hasOwn(words, text))).toEqual([])
      expect(Object.keys(words).filter(key => !known.has(key))).toEqual([])
    })

    it(`have the same values in ${language}, and every form of a number`, () => {
      const { pluralCategories } = new Intl.PluralRules(
        language,
      ).resolvedOptions()
      const counts = new Map(uses.map(({ text, counts }) => [text, counts]))
      for (const [key, value] of Object.entries(words)) {
        const forms = typeof value === 'string' ? { other: value } : value
        expect([key, typeof value === 'object']).toEqual([key, counts.get(key)])
        if (typeof value === 'object') {
          expect([key, ...Object.keys(value).sort()]).toEqual([
            key,
            ...[...pluralCategories].sort(),
          ])
        }
        for (const text of Object.values(forms)) {
          expect([key, holes(text)]).toEqual([key, holes(key)])
          expect(text).not.toContain('##')
          expect(text.trim()).not.toBe('')
        }
      }
    })
  }
})
