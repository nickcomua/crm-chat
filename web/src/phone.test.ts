import { describe, expect, test } from 'vitest'

import { guessCountry, searchCountries } from './countries'
import {
  type PhoneEntry,
  chooseCountry,
  lengthNote,
  pastedNumber,
  phonePlans,
  spelledNumber,
  typeCode,
  typeNumber,
  wholeNumber,
} from './phone'

const empty: PhoneEntry = { iso: '', dial: '', typed: '' }
const from = (iso: string) => chooseCountry(empty, iso)
const pasted = (iso: string, text: string) => typeNumber(from(iso), text)
/** Letter by letter, each after what the form made of those before. */
const typed = (iso: string, text: string) =>
  [...text].reduce(
    (entry, letter) => typeNumber(entry, `${entry.typed}${letter}`),
    from(iso),
  )

describe.each([
  ['pasted', pasted],
  ['typed', typed],
])('a number %s', (_, put) => {
  test.each([
    // Vietnam: the 0 before a number goes.
    ['NL', '+84 912 345 678', 'VN', '+84 912 345 678'],
    ['NL', '0084912345678', 'VN', '+84 912 345 678'],
    ['NL', '(+84) 912-345-678', 'VN', '+84 912 345 678'],
    ['VN', '0912 345 678', 'VN', '+84 912 345 678'],
    ['VN', '912345678', 'VN', '+84 912 345 678'],
    ['VN', '84 912 345 678', 'VN', '+84 912 345 678'],
    ['VN', '841 234 567', 'VN', '+84 841 234 567'],
    ['VN', '+84 (0)912.345.678', 'VN', '+84 912 345 678'],
    ['US', '011 84 912 345 678', 'VN', '+84 912 345 678'],
    ['AU', '0011 84 912 345 678', 'VN', '+84 912 345 678'],
    ['NL', '＋８４ ９１２ ３４５ ６７８', 'VN', '+84 912 345 678'],
    // The United States, and the others with +1.
    ['VN', '+1 (212) 555-0100', 'US', '+1 212 555 0100'],
    ['US', '1 212 555 0100', 'US', '+1 212 555 0100'],
    ['US', '416 555 0100', 'CA', '+1 416 555 0100'],
    ['CA', '212 555 0100', 'US', '+1 212 555 0100'],
    ['US', '+1 876 555 0100', 'JM', '+1 876 555 0100'],
    ['US', '+1 829 555 0100', 'DO', '+1 829 555 0100'],
    // Italy: the 0 belongs to the number.
    ['IT', '06 1234 5678', 'IT', '+39 061 234 5678'],
    ['VN', '+39 06 1234 5678', 'IT', '+39 061 234 5678'],
    ['IT', '347 123 4567', 'IT', '+39 347 123 4567'],
    ['IT', '06 6982 1234', 'VA', '+39 066 982 1234'],
    // Ukraine.
    ['UA', '067 123 45 67', 'UA', '+380 67 123 4567'],
    ['UA', '380671234567', 'UA', '+380 67 123 4567'],
    ['VN', '+38 (067) 123-45-67', 'UA', '+380 67 123 4567'],
    // Kazakhstan shares +7 with Russia.
    ['UA', '+7 701 234 5678', 'KZ', '+7 701 234 5678'],
    ['KZ', '8 701 234 5678', 'KZ', '+7 701 234 5678'],
    ['RU', '8 701 234 5678', 'KZ', '+7 701 234 5678'],
    ['KZ', '8 912 345 67 89', 'RU', '+7 912 345 67 89'],
    ['RU', '79123456789', 'RU', '+7 912 345 67 89'],
    ['RU', '800 123 45 67', 'RU', '+7 800 123 45 67'],
    // The United Kingdom, and the islands.
    ['US', '+44 (0)7400 123456', 'GB', '+44 7400 123456'],
    ['GB', '07400 123456', 'GB', '+44 7400 123456'],
    ['GB', '+44 7781 123456', 'GG', '+44 7781 123456'],
    // Others with something of their own.
    ['HU', '06 20 123 4567', 'HU', '+36 20 123 4567'],
    ['ES', '612 345 678', 'ES', '+34 612 34 56 78'],
    ['BY', '8 029 123 45 67', 'BY', '+375 29 123 45 67'],
    ['NL', '31612345678', 'NL', '+31 6 12345678'],
    ['ID', '62 812 345 678', 'ID', '+62 812 345 678'],
    ['GP', '+47 79 12 34 56', 'SJ', '+47 79 12 34 56'],
    ['NL', '+888 0123 4567', '', '+888 012 345 67'],
    ['NL', '+888 0012 3456', '', '+888 001 234 56'],
  ])('%s: %s', (iso, text, becomes, read) => {
    const entry = put(iso, text)
    expect(entry.iso).toBe(becomes)
    expect(spelledNumber(entry)).toBe(read)
    expect(wholeNumber(entry)).toBe(read.replaceAll(' ', ''))
  })
})

test('the code leaves the number’s field as soon as it is whole', () => {
  const half = typeNumber(typeNumber(from('NL'), '+'), '+8')
  expect(half).toEqual({ iso: 'NL', dial: '31', typed: '+8' })
  // Nothing is sent of a code by itself, least of all after another's.
  expect(wholeNumber(half)).toBe('')
  expect(typeNumber(half, '+84')).toEqual({ iso: 'VN', dial: '84', typed: '' })
})

test('the code can be typed over', () => {
  const vietnam = pasted('VN', '912345678')
  const half = typeCode(vietnam, '+8')
  expect(half).toEqual({ iso: '', dial: '8', typed: '912345678' })
  expect(typeCode(half, '+81').iso).toBe('JP')
  expect(typeCode(vietnam, '')).toEqual({
    iso: '',
    dial: '',
    typed: '912345678',
  })
  expect(wholeNumber(typeCode(vietnam, ''))).toBe('')
  // What does not belong to the code goes on in the number.
  expect(typeCode(from('VN'), '+849')).toEqual({
    iso: 'VN',
    dial: '84',
    typed: '9',
  })
  expect(typeCode(vietnam, '+380 67 123 45 67')).toEqual({
    iso: 'UA',
    dial: '380',
    typed: '67 123 45 67',
  })
  expect(typeCode(from('GP'), '+590').iso).toBe('GP')
})

test('another country keeps the number typed', () => {
  const entry = chooseCountry(pasted('NL', '0912345678'), 'VN')
  expect(wholeNumber(entry)).toBe('+84912345678')
})

test('an unusual length is said and sent all the same', () => {
  expect(lengthNote(from('VN'))).toBeUndefined()
  expect(lengthNote(pasted('VN', '0912345678'))).toBeUndefined()
  expect(lengthNote(pasted('VN', '0912345'))).toEqual({ count: 6, usual: '9' })
  expect(lengthNote(pasted('DE', '1512'))).toEqual({
    count: 4,
    usual: '10–11',
  })
  expect(wholeNumber(pasted('VN', '0912345'))).toBe('+84912345')
})

test('a whole number is read out of what is pasted elsewhere', () => {
  expect(pastedNumber('0084 (0)912-345-678')).toBe('+84912345678')
  expect(pastedNumber('+84 912 345 678')).toBe('+84912345678')
  expect(pastedNumber('0912 345 678')).toBeUndefined()
  expect(pastedNumber('+84 Minh')).toBeUndefined()
  expect(pastedNumber('Minh 0084')).toBeUndefined()
})

test('every country is there, each with its code', () => {
  expect(phonePlans).toHaveLength(245)
  expect(new Set(phonePlans.map(({ iso }) => iso)).size).toBe(245)
  const code = (iso: string) => from(iso).dial
  expect(
    ['VN', 'UA', 'CA', 'KZ', 'GG', 'SJ', 'GP', 'BL', 'MF', 'XK'].map(code),
  ).toEqual(['84', '380', '1', '7', '44', '47', '590', '590', '590', '383'])
})

describe('the search in the countries', () => {
  const first = (query: string) => searchCountries(query)[0]?.iso
  test.each([
    ['viet', 'VN'],
    ['VN', 'VN'],
    ['84', 'VN'],
    ['+84', 'VN'],
    ['+ 380', 'UA'],
    ['turkey', 'TR'],
    ['turkiye', 'TR'],
    ['uk', 'GB'],
    ['usa', 'US'],
    ['cote d’ivoire', 'CI'],
    ['korea south', 'KR'],
  ])('%s', (query, iso) => {
    expect(first(query)).toBe(iso)
  })

  test('a shared code finds all its countries', () => {
    expect(
      searchCountries('+7')
        .slice(0, 2)
        .map(({ iso }) => iso)
        .toSorted(),
    ).toEqual(['KZ', 'RU'])
    expect(searchCountries('zzz')).toEqual([])
    expect(searchCountries('')).toHaveLength(245)
  })
})

test.each([
  [{ sim: 'vn', zone: 'Europe/Kyiv', languages: ['uk'] }, 'VN'],
  [{ sim: '', zone: 'Asia/Saigon', languages: ['en-US'] }, 'VN'],
  [{ sim: '', zone: 'Asia/Ho_Chi_Minh', languages: ['en-US'] }, 'VN'],
  [{ sim: '', zone: 'Europe/Kyiv', languages: ['en-US'] }, 'UA'],
  [{ sim: '', zone: 'America/Argentina/Salta', languages: [] }, 'AR'],
  [{ sim: '', zone: 'UTC', languages: ['uk', 'en-GB'] }, 'GB'],
  [{ sim: '', zone: 'Etc/UTC', languages: ['uk'] }, 'UA'],
  [{ sim: '', zone: '', languages: [] }, ''],
])('the country to begin with: %j', (device, iso) => {
  expect(guessCountry(device)).toBe(iso)
})
