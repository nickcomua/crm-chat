// Writes src/phonePlans.ts: how the phone numbers of every country look.
//
//   npm pack libphonenumber-js && tar xf libphonenumber-js-*.tgz
//   node scripts/phone-plans.mjs package > src/phonePlans.ts
//   node_modules/.bin/oxfmt src/phonePlans.ts
//
// The source is the metadata of Google's libphonenumber (Apache-2.0) as
// libphonenumber-js (MIT) packs it. Only the few facts the form needs are
// taken, so the library itself, 80 to 145 kB, is not in the app.
import { createRequire } from 'node:module'
import { resolve } from 'node:path'

const folder = resolve(process.argv[2] ?? 'package')
const require = createRequire(`${folder}/package.json`)
const { version } = require('./package.json')
const metadata = require('./metadata.max.json')
const mobileExamples = require('./examples.mobile.json')
const { parsePhoneNumberFromString } = require('./core/index.cjs')

// The metadata's fields, by place (libphonenumber-js source/metadata.js).
const CODE = 0
const PATTERN = 2
const LENGTHS = 3
const TRUNK = 5
const TYPES = 11
const [FIXED, MOBILE] = [0, 1]

/** A pattern as a tree: digits, sequences, choices and repeats. */
const parse = source => {
  let at = 0
  const choice = () => {
    const options = [sequence()]
    while (source[at] === '|') {
      at += 1
      options.push(sequence())
    }
    return { options }
  }
  const sequence = () => {
    const items = []
    while (at < source.length && source[at] !== '|' && source[at] !== ')') {
      items.push(repeated(atom()))
    }
    return { items }
  }
  const atom = () => {
    if (source[at] === '(') {
      at += source.startsWith('(?:', at) ? 3 : 1
      const inner = choice()
      at += 1
      return inner
    }
    if (source[at] === '[') {
      const end = source.indexOf(']', at)
      const inside = source.slice(at + 1, end)
      at = end + 1
      const digits = []
      for (let index = 0; index < inside.length; index += 1) {
        if (inside[index + 1] === '-') {
          for (let d = +inside[index]; d <= +inside[index + 2]; d += 1) {
            digits.push(`${d}`)
          }
          index += 2
        } else {
          digits.push(inside[index])
        }
      }
      return { digits }
    }
    if (source.startsWith('\\d', at)) {
      at += 2
      return { digits: [...'0123456789'] }
    }
    if (!/\d/.test(source[at])) {
      throw new Error(`unknown pattern: ${source.slice(at)}`)
    }
    at += 1
    return { digits: [source[at - 1]] }
  }
  const repeated = item => {
    if (source[at] === '?') {
      at += 1
      return { item, least: 0, most: 1 }
    }
    const counts = /^\{(\d+)(?:,(\d+))?\}/.exec(source.slice(at))
    if (counts === null) {
      return item
    }
    at += counts[0].length
    return { item, least: +counts[1], most: +(counts[2] ?? counts[1]) }
  }
  return choice()
}

/** What the first `size` digits of such a number can be. */
const starts = (node, before, size) => {
  const open = [...before].filter(text => text.length < size)
  const full = [...before].filter(text => text.length >= size)
  if (open.length === 0) {
    return before
  }
  const next = new Set(full)
  const add = found => found.forEach(text => next.add(text))
  if (node.digits !== undefined) {
    open.forEach(text => node.digits.forEach(digit => next.add(text + digit)))
  } else if (node.options !== undefined) {
    node.options.forEach(option => add(starts(option, new Set(open), size)))
  } else if (node.items !== undefined) {
    add(node.items.reduce((so, item) => starts(item, so, size), new Set(open)))
  } else {
    let so = new Set(open)
    for (let count = 0; count <= node.most; count += 1) {
      if (count >= node.least) {
        add(so)
      }
      so = starts(node.item, so, size)
    }
  }
  return next
}

const allTypes = [FIXED, MOBILE]
const typeOf = (country, type) => country[TYPES]?.[type] || undefined
const patternsOf = country => {
  const patterns = allTypes.flatMap(type => typeOf(country, type)?.[0] || [])
  return patterns.length === 0 ? [country[PATTERN]] : patterns
}
const startsOf = (country, size) =>
  new Set(
    patternsOf(country).flatMap(pattern => [
      ...starts(parse(pattern), new Set(['']), size),
    ]),
  )
const lengthsOf = (country, type) => {
  const found = typeOf(country, type)
  return found === undefined ? [] : (found[1] ?? country[LENGTHS])
}
const sorted = numbers => [...new Set(numbers)].toSorted((a, b) => a - b)

/** "3 3 3" for +84 912 345 678: how a mobile number is written. */
const groupsOf = (iso, country) => {
  const example = mobileExamples[iso]
  const parsed =
    example === undefined
      ? undefined
      : parsePhoneNumberFromString(`+${country[CODE]}${example}`, metadata)
  const groups = parsed
    ?.formatInternational()
    .split(/[\s-]+/)
    .slice(1)
  return groups === undefined || groups.some(group => group.length > 9)
    ? ''
    : groups.map(group => group.length).join('')
}

/** The digits that tell a country from the others that share its code. */
const ownStarts = isos => {
  const [main] = isos
  const found = Object.fromEntries(isos.map(iso => [iso, []]))
  const settled = new Set()
  for (let size = 1; size <= 5; size += 1) {
    const by = new Map()
    for (const iso of isos) {
      for (const start of startsOf(metadata.countries[iso], size)) {
        const known = Array.from({ length: size }, (_, cut) =>
          start.slice(0, cut),
        ).some(cut => settled.has(cut))
        if (!known && start.length === size) {
          by.set(start, [...(by.get(start) ?? []), iso])
        }
      }
    }
    for (const [start, owners] of by) {
      if (owners.length === 1) {
        settled.add(start)
        if (owners[0] !== main) {
          found[owners[0]].push(start)
        }
      }
    }
  }
  return found
}

/**
 * The cities of a country's time zones, "Saigon" of Asia/Saigon: ICU's list,
 * with the newer names, which some browsers say.
 */
const renamed = {
  Asmera: 'Asmara',
  Calcutta: 'Kolkata',
  Enderbury: 'Kanton',
  Faeroe: 'Faroe',
  Godthab: 'Nuuk',
  Katmandu: 'Kathmandu',
  Kiev: 'Kyiv',
  Ponape: 'Pohnpei',
  Rangoon: 'Yangon',
  Saigon: 'Ho_Chi_Minh',
  Truk: 'Chuuk',
}
const citiesOf = iso =>
  (new Intl.Locale('und', { region: iso }).getTimeZones() ?? [])
    .map(zone => zone.split('/').at(-1))
    .flatMap(city => (city in renamed ? [city, renamed[city]] : [city]))

// Where the metadata has more than people write or have: the lengths include
// the SIMs of machines, or the digits before a number have changed.
const usualLengths = { NL: [9], ZA: [9] }
const trunks = {
  // "8 029 123-45-67", and as often "029 123-45-67".
  BY: ['80', '8', '0'],
  // 0 since 2023, 8 before.
  LT: ['0', '8?'],
}

const own = Object.assign(
  {},
  ...Object.values(metadata.country_calling_codes)
    .filter(isos => isos.length > 1)
    .map(ownStarts),
)

const lines = Object.entries(metadata.country_calling_codes)
  .flatMap(([, isos]) => isos)
  .map(iso => {
    const country = metadata.countries[iso]
    const mobile = usualLengths[iso] ?? lengthsOf(country, MOBILE)
    const possible = sorted([...lengthsOf(country, FIXED), ...mobile])
    // Raw: the metadata's 0 is "none", its '0' the digit.
    const trunk = country[TRUNK] || ''
    const inside =
      trunk !== '' && startsOf(country, trunk.length).has(trunk) ? '?' : ''
    // Whether a mobile number without its code can look as if it had it.
    const pattern = typeOf(country, MOBILE)?.[0] || country[PATTERN]
    const code = country[CODE]
    const clear = !starts(parse(pattern), new Set(['']), code.length).has(code)
    return [
      iso,
      `${code}${clear ? '!' : ''}`,
      (trunks[iso] ?? [`${trunk}${inside}`]).join(),
      (possible.length === 0 ? country[LENGTHS] : possible).join(),
      sorted(mobile).join(),
      groupsOf(iso, country),
      (own[iso] ?? []).toSorted().join(),
      citiesOf(iso).join(),
    ]
      .join(' ')
      .replaceAll(/ (?= |$)/g, ' -')
  })

process.stdout
  .write(`// Written by scripts/phone-plans.mjs, not by hand: the phone numbers of every
// country, from the metadata of Google's libphonenumber (Apache License 2.0,
// Copyright The Libphonenumber Authors) as libphonenumber-js ${version} (MIT) packs
// it. The licence is in public/phone-licence.txt.

/**
 * A line for each: the country, its calling code ("!" where no mobile number
 * begins with the same digits), the digit written before a
 * number inside the country only ("?" where a number can begin with it too),
 * the lengths a number can have, those of mobile numbers, how a mobile number
 * is grouped, the first digits that are this country's alone among those with
 * its code, and the cities of its time zones. "-" is none. The main country of a shared code comes first.
 */
export const PHONE_PLANS = \`
${lines.join('\n')}
\`
`)
