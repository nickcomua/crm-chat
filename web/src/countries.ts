/**
 * The countries a phone number can be of: their names, which come with the
 * browser, the search in their list, and the one to begin with.
 */
import { phonePlans, planOf } from './phone'
import { locale } from './words'

export type Country = {
  readonly iso: string
  /** "+84". */
  readonly dial: string
}

export const countries: ReadonlyArray<Country> = phonePlans.map(
  ({ iso, dial }) => ({ iso, dial: `+${dial}` }),
)

const namesIn = new Map<string, ReadonlyMap<string, string>>()

/** Every country's name in a language, asked for once. */
const names = (language: string): ReadonlyMap<string, string> => {
  const known = namesIn.get(language)
  if (known !== undefined) {
    return known
  }
  const display = new Intl.DisplayNames(language, { type: 'region' })
  const found = new Map(
    countries.map(({ iso }) => [iso, display.of(iso) ?? iso]),
  )
  namesIn.set(language, found)
  return found
}

/** A country's name in the app's language. */
export const countryName = (iso: string): string =>
  names(locale()).get(iso) ?? iso

/** The flag, as an emoji: the letters' regional indicators. */
export const flagEmoji = (iso: string): string =>
  String.fromCodePoint(
    ...[...iso].map(letter => (letter.codePointAt(0) ?? 0) + 0x1_f1_a5),
  )

/** What people call a country that `Intl` calls something else. */
const OTHER_NAMES: Readonly<Record<string, string>> = {
  AE: 'UAE ОАЕ Емірати',
  CD: 'Zaire',
  CI: 'Ivory Coast',
  CZ: 'Czech Republic Чеська Республіка',
  GB: 'UK Great Britain England Scotland Wales Англія Шотландія',
  KR: 'Republic of Korea',
  MK: 'Macedonia',
  MM: 'Burma Бірма',
  NL: 'Holland Голландія',
  SZ: 'Swaziland Свазіленд',
  TL: 'East Timor',
  TR: 'Turkey',
  US: 'USA America США Америка',
  VA: 'Holy See',
}

/** Small letters without their marks: "Türkiye" is found by "turkiye". */
const simple = (text: string): string =>
  text
    .toLowerCase()
    // Only Latin's: й and ї are letters of their own.
    .replace(/[\u00C0-\u024F\u1E00-\u1EFF]/gu, letter =>
      letter.normalize('NFD').replace(/\p{M}/gu, ''),
    )
    .replace(/['’ʼ]/gu, '')
    .replace(/[^\p{L}\p{N}]+/gu, ' ')
    .trim()

const byName = (): ReadonlyArray<Country> => {
  const { compare } = new Intl.Collator(locale())
  return countries.toSorted((one, other) =>
    compare(countryName(one.iso), countryName(other.iso)),
  )
}

/** Whether each word begins one of the name's: "korea s", "south k". */
const ofEachWord = (name: string, words: string): boolean =>
  words.split(' ').every(word => ` ${name}`.includes(` ${word}`))

/** How well a country answers to the words: 0 best, undefined not at all. */
const rank = (country: Country, words: string): number | undefined => {
  const { iso } = country
  if (iso.toLowerCase() === words) {
    return 0
  }
  const called = [
    countryName(iso),
    names('en').get(iso) ?? '',
    OTHER_NAMES[iso] ?? '',
  ].map(simple)
  const some = (fits: (name: string) => boolean) => called.some(fits)
  // "UK" is a whole name before it is Ukraine's beginning.
  return some(name => ` ${name} `.includes(` ${words} `))
    ? 1
    : some(name => name.startsWith(words))
      ? 2
      : some(name => ofEachWord(name, words))
        ? 3
        : words.length > 2 && some(name => name.includes(words))
          ? 4
          : undefined
}

/**
 * The countries a search finds, the best first: by the name in the app's
 * language or in English, by the code with or without "+", by "VN".
 */
export const searchCountries = (query: string): ReadonlyArray<Country> => {
  const all = byName()
  const digits = query.replace(/[^0-9]/g, '').replace(/^00/, '')
  const words = simple(query)
  if (digits !== '') {
    const code = `+${digits}`
    // "+1" is before "+1…"; a whole number finds its country too.
    return [
      ...all.filter(({ dial }) => dial === code),
      ...all.filter(({ dial }) => dial !== code && dial.startsWith(code)),
      ...all.filter(({ dial }) => dial !== code && code.startsWith(dial)),
    ]
  }
  if (words === '') {
    return all
  }
  return all
    .flatMap(country => {
      const at = rank(country, words)
      return at === undefined ? [] : [{ country, at }]
    })
    .toSorted((one, other) => one.at - other.at)
    .map(({ country }) => country)
}

const regionOf = (language: string): string => {
  try {
    const { region } = new Intl.Locale(language)
    return region !== undefined && planOf(region) !== undefined ? region : ''
  } catch {
    return ''
  }
}

const likelyRegionOf = (language: string): string => {
  try {
    return regionOf(new Intl.Locale(language).maximize().toString())
  } catch {
    return ''
  }
}

/**
 * The country the device is most likely in: its SIM's or network's, then its
 * time zone's, then its languages'. '' where nothing says.
 */
export const guessCountry = ({
  sim,
  zone,
  languages,
}: {
  readonly sim: string
  readonly zone: string
  readonly languages: ReadonlyArray<string>
}): string => {
  const card = sim.toUpperCase()
  if (planOf(card) !== undefined) {
    return card
  }
  const city = zone.includes('/') ? zone.split('/').at(-1) : undefined
  const there = phonePlans.find(
    ({ cities }) => city !== undefined && cities.includes(city),
  )
  return (
    there?.iso ??
    (languages.map(regionOf).find(iso => iso !== '') ||
      languages.map(likelyRegionOf).find(iso => iso !== '') ||
      '')
  )
}
