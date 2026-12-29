/**
 * What a share's words are (shareIn.ts): formatted text in the marks of the
 * chat's network, a contact's card, a place. Pure, but for the browser's own
 * reader of HTML, which runs and loads nothing.
 */
import { MARKS } from './marks'
import type { Markup } from './networks'
import type { Contact } from './places'

const KIND_OF: Readonly<
  Record<string, 'bold' | 'italic' | 'underline' | 'strike' | 'code'>
> = {
  B: 'bold',
  STRONG: 'bold',
  I: 'italic',
  EM: 'italic',
  U: 'underline',
  INS: 'underline',
  S: 'strike',
  STRIKE: 'strike',
  DEL: 'strike',
  CODE: 'code',
}

const BLOCKS = new Set(
  'P DIV LI UL OL H1 H2 H3 H4 H5 H6 PRE TR TABLE BLOCKQUOTE SECTION ARTICLE'.split(
    ' ',
  ),
)

const LEFT_OUT = new Set(['SCRIPT', 'STYLE', 'HEAD', 'TITLE', 'TEMPLATE'])

/** Marks stand at the words, not at the spaces around them, and per line. */
const around = (text: string, [open, close]: readonly [string, string]) =>
  text
    .split('\n')
    .map(line => {
      const word = line.trim()
      return word === ''
        ? line
        : line.replace(word, () => `${open}${word}${close}`)
    })
    .join('\n')

/** HTML as this network's marks, and whether it had any looks at all. */
export const fromHtml = (
  html: string,
  markup: Markup,
): { readonly text: string; readonly styled: boolean } => {
  const marks = MARKS[markup]
  let styled = false
  const read = (node: Node, pre: boolean): string => {
    if (node.nodeType === Node.TEXT_NODE) {
      const text = node.nodeValue ?? ''
      return pre ? text : text.replace(/[ \t\r\n]+/gu, ' ')
    }
    if (!(node instanceof Element) || LEFT_OUT.has(node.tagName)) {
      return ''
    }
    if (node.tagName === 'BR') {
      return '\n'
    }
    const inner = [...node.childNodes]
      .map(child => read(child, pre || node.tagName === 'PRE'))
      .join('')
    if (node.tagName === 'A') {
      const url = node.getAttribute('href') ?? ''
      const text = inner.trim()
      if (!/^(https?|tg|mailto|tel):/iu.test(url) || text === '') {
        return inner
      }
      if (url.replace(/^(mailto|tel):/iu, '') === text) {
        return inner
      }
      styled = true
      return marks.link === undefined || /[\s()]/u.test(url)
        ? `${inner} (${url})`
        : `[${text}](${url})`
    }
    if (node.tagName === 'BLOCKQUOTE') {
      styled = true
      const quoted = inner.trim()
      return `\n${
        marks.quote === undefined ? quoted : quoted.replace(/^/gmu, '> ')
      }\n`
    }
    if (BLOCKS.has(node.tagName)) {
      return `\n${node.tagName === 'LI' ? '• ' : ''}${inner}\n`
    }
    const kind = KIND_OF[node.tagName]
    if (kind === undefined || inner.trim() === '') {
      return inner
    }
    styled = true
    const pair = marks[kind]
    return pair === undefined ? inner : around(inner, pair)
  }
  const page = new DOMParser().parseFromString(html, 'text/html')
  const text = read(page.body, false)
    .replace(/[ \t]*\n[ \t]*/gu, '\n')
    .replace(/\n{3,}/gu, '\n\n')
    .trim()
  return { text, styled }
}

/** The words of a share for a chat of a network with these marks. */
export const wordsOf = (
  shared: {
    readonly text: string
    readonly html: string
    readonly title: string
  },
  markup: Markup,
): string => {
  const rich = shared.html === '' ? undefined : fromHtml(shared.html, markup)
  const text =
    rich !== undefined && (rich.styled || shared.text === '')
      ? rich.text
      : shared.text.trim()
  // A title alone is a file's name or the other app's.
  return text === '' || shared.title === '' || text.includes(shared.title)
    ? text
    : `${shared.title}\n${text}`
}

const point = (text: string) => {
  const found = /^\s*(-?\d{1,2}(?:\.\d+)?)\s*,\s*(-?\d{1,3}(?:\.\d+)?)/u.exec(
    text,
  )
  const latitude = Number(found?.[1])
  const longitude = Number(found?.[2])
  return found !== null &&
    Math.abs(latitude) <= 90 &&
    Math.abs(longitude) <= 180
    ? { latitude, longitude, rest: text.slice(found[0].length) }
    : undefined
}

const decoded = (text: string): string => {
  try {
    return decodeURIComponent(text.replace(/\+/gu, ' '))
  } catch {
    return text
  }
}

/**
 * The place a share is: a `geo:` address, alone or below its name. A link to
 * a maps site stays the link it is, which has more to it than a point.
 */
export const placeOf = (
  text: string,
):
  | {
      readonly latitude: number
      readonly longitude: number
      readonly title: string
    }
  | undefined => {
  const found = /(?:^|\s)geo:(\S+)\s*$/iu.exec(text)
  if (found === null) {
    return undefined
  }
  const [at = '', asked = ''] = decoded(found[1] ?? '').split('?')
  const said = text.slice(0, found.index).trim()
  // `geo:0,0?q=…`: the point is in the question, with a name behind it.
  const query = /(?:^|&)q=([^&]*)/u.exec(asked)?.[1] ?? ''
  const named = point(query)
  const plain = point(at)
  const place = named ?? plain
  if (
    place === undefined ||
    said.length > 200 ||
    // Only words to look for: an address is no point.
    (named === undefined &&
      query !== '' &&
      place.latitude === 0 &&
      place.longitude === 0)
  ) {
    return undefined
  }
  const label = /^\((.*)\)\s*$/u.exec(named?.rest ?? '')?.[1] ?? ''
  return {
    latitude: place.latitude,
    longitude: place.longitude,
    title: (label === '' ? said : label).trim(),
  }
}

/** `=C3=A9` as é: phones write the names of old cards so. */
const unquoted = (value: string): string =>
  value.replace(/(?:=[0-9a-f]{2})+/giu, codes =>
    new TextDecoder().decode(
      Uint8Array.from(codes.slice(1).split('='), code =>
        Number.parseInt(code, 16),
      ),
    ),
  )

/** The one contact of a .vcf file with a number; none for a file of several,
 *  which goes as the file it is. */
export const contactOf = (card: string): Contact | undefined => {
  if ((card.match(/^BEGIN:VCARD\s*$/gimu) ?? []).length !== 1) {
    return undefined
  }
  const lines = card
    // A long name in that writing goes on in the next line after a `=`.
    .replace(/^[^:\r\n]*QUOTED-PRINTABLE[^:\r\n]*:(?:.*=\r?\n)+/gimu, line =>
      line.replace(/=\r?\n/gu, ''),
    )
    .replace(/\r?\n[ \t]/gu, '')
    .split(/\r?\n/u)
  let name = ''
  let parts = ''
  const phones: Array<string> = []
  for (const line of lines) {
    const colon = line.indexOf(':')
    const [key = '', ...how] = line.slice(0, colon).toUpperCase().split(';')
    const about = how.join(';')
    if (colon < 0 || /CHARSET=(?!UTF-8)/u.test(about)) {
      continue
    }
    const raw = line.slice(colon + 1)
    const value = (about.includes('QUOTED-PRINTABLE') ? unquoted(raw) : raw)
      .replace(/\\n/giu, ' ')
      .trim()
    const field = key.replace(/^.*\./u, '')
    if (field === 'FN') {
      name = value.replace(/\\(.)/gu, '$1')
    } else if (field === 'N') {
      const [last = '', first = '', middle = ''] = value.split(/(?<!\\);/u)
      parts = [first, middle, last]
        .filter(part => part !== '')
        .join(' ')
        .replace(/\\(.)/gu, '$1')
    } else if (field === 'TEL' && value !== '') {
      const phone = value.replace(/^tel:/iu, '')
      if (!phones.includes(phone)) {
        phones.push(phone)
      }
    }
  }
  return phones.length === 0
    ? undefined
    : { name: name === '' ? parts : name, phones }
}
