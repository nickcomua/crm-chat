import * as Option from 'effect/Option'
import { UiStruct } from 'effect/ui'
import { HtmlLocator, HtmlScene } from 'effect/ui/html/testing'
import { Story } from 'effect/ui/testing'
import ts from 'typescript'
import { afterEach, beforeEach, describe, expect, it } from 'vitest'

import { Language } from './languageSchema'
import { words as ukrainian } from './languages/uk'
// main.ts first: the page's modules import each other.
import { App, Message, type Model, initialModel } from './main'
import { keptLanguage, loadLanguage, speak, t, tCount } from './words'

const languages = { uk: ukrainian }

/** The files whose texts all go through `t`; the others follow. */
const MOVED = [
  'accountPanel',
  'appLock',
  'autoLoad',
  'dates',
  'detailsPage',
  'devicesPage',
  'export',
  'forumView',
  'languages',
  'look',
  'newChatsPage',
  'panelParts',
  'passwordPage',
  'privacyPage',
  'proxy',
  'spamPage',
  'storagePage',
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
      .given({ ...signedIn, settings: model.settings })
      .expect(HtmlLocator.role('combobox', { name: 'Language' }))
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
      .expect(HtmlLocator.role('combobox', { name: 'Мова (Language)' }))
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

/** Whether what stands here is shown: a child, or a label by its name. */
const shown = (node: ts.Node): boolean => {
  const { parent } = node
  return ts.isConditionalExpression(parent) && parent.condition !== node
    ? shown(parent)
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

const holes = (text: string): string =>
  [...new Set(text.match(/\{\w+\}/gu) ?? [])].sort().join(' ')

describe('the texts in the code', () => {
  const { uses, wrong } = read()

  it('can be translated', () => {
    expect(uses.length).toBeGreaterThan(100)
    expect(wrong).toEqual([])
  })

  it('are all said through t in the files moved over', () => {
    // A colour of its own language: CSS, and what the shell calls things.
    expect(
      MOVED.flatMap(bare).filter(
        line => !/gradient|safe-area|rgba/u.test(line),
      ),
    ).toEqual([])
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
