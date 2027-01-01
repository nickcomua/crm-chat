/**
 * A phone number as it is typed or pasted, and what goes to the network for
 * it (docs of the table: phonePlans.ts). Pure; the form is phoneForm.ts.
 *
 * A number is only ever read, never refused: the lengths are a hint, for
 * numbering plans change.
 */
import { PHONE_PLANS } from './phonePlans'

/** How the numbers of a country look. */
export type PhonePlan = {
  readonly iso: string
  /** The calling code, without "+". */
  readonly dial: string
  /** Whether no mobile number begins with the digits of the code. */
  readonly dialIsClear: boolean
  /**
   * What is written before a number inside the country only. `maybe`: a
   * number can begin with the same digit, so the length has to tell.
   */
  readonly trunks: ReadonlyArray<{
    readonly digits: string
    readonly maybe: boolean
  }>
  readonly possible: ReadonlyArray<number>
  /** The lengths of mobile numbers. */
  readonly usual: ReadonlyArray<number>
  readonly groups: ReadonlyArray<number>
  /** First digits that are this country's among those with its code. */
  readonly starts: ReadonlyArray<string>
  /** "Ho_Chi_Minh" of the time zone Asia/Ho_Chi_Minh. */
  readonly cities: ReadonlyArray<string>
}

const listed = (text: string | undefined): ReadonlyArray<string> =>
  text === undefined || text === '-' ? [] : text.split(',')

/** Every country, the main one of a shared code before the others. */
export const phonePlans: ReadonlyArray<PhonePlan> = PHONE_PLANS.trim()
  .split('\n')
  .map(line => {
    const [iso = '', code = '', trunks, possible, usual, groups, ...rest] =
      line.split(' ')
    const lengths = listed(possible).map(Number)
    return {
      iso,
      dial: code.replace('!', ''),
      dialIsClear: code.endsWith('!'),
      trunks: listed(trunks).map(trunk => ({
        digits: trunk.replace('?', ''),
        maybe: trunk.endsWith('?'),
      })),
      possible: lengths,
      usual: usual === '-' ? lengths : listed(usual).map(Number),
      groups: groups === '-' ? [] : [...(groups ?? '')].map(Number),
      starts: listed(rest[0]),
      cities: listed(rest[1]),
    }
  })

const byIso = new Map(phonePlans.map(plan => [plan.iso, plan]))
const byDial = new Map<string, ReadonlyArray<PhonePlan>>()
for (const plan of phonePlans) {
  byDial.set(plan.dial, [...(byDial.get(plan.dial) ?? []), plan])
}

export const planOf = (iso: string): PhonePlan | undefined => byIso.get(iso)

/** What the form holds. */
export type PhoneEntry = {
  /** The country; '' where the code is none's, or not whole yet. */
  readonly iso: string
  /** The calling code as it is typed, digits only. */
  readonly dial: string
  /** The number field, as it is typed. */
  readonly typed: string
}

// No calling code is the beginning of another, and none is longer.
const LONGEST_CODE = 3

/** Zero in the digits of other scripts, which some keyboards write. */
const ZEROS = [0x06_60, 0x06_f0, 0x09_66, 0x09_e6, 0x0e_50, 0x10_40, 0x17_e0]

const plain = (text: string): string =>
  text.normalize('NFKC').replace(/\p{Nd}/gu, digit => {
    const point = digit.codePointAt(0) ?? 0
    const zero = ZEROS.find(start => point >= start && point < start + 10)
    return zero === undefined ? digit : `${point - zero}`
  })

const digitsOf = (text: string): string => plain(text).replace(/[^0-9]/g, '')

/** The text after its first `count` digits, and the marks right after them. */
const afterDigits = (text: string, count: number): string => {
  let left = count
  let at = 0
  while (left > 0 && at < text.length) {
    left -= /[0-9]/.test(text[at] ?? '') ? 1 : 0
    at += 1
  }
  return text.slice(at).replace(/^[^0-9(]+/, '')
}

/** What is dialled before a number abroad; "00" nearly everywhere. */
const exits: Readonly<Record<string, string>> = {
  '1': '011',
  '7': '810',
  '61': '0011',
  '81': '010',
}

/**
 * The text of a whole number from its calling code on, for "+84…" and
 * "0084…"; undefined for a number without its code.
 */
const fromCode = (text: string, dial: string): string | undefined => {
  if (/^[^0-9]*\+/.test(text)) {
    return text.slice(text.indexOf('+') + 1)
  }
  // Telegram's own +888 numbers can begin with 00.
  if (dial.length === LONGEST_CODE && !byDial.has(dial)) {
    return undefined
  }
  const digits = digitsOf(text)
  const exit = exits[dial] ?? '00'
  if (digits.startsWith(exit)) {
    return afterDigits(text, exit.length)
  }
  // "00" on the way to "0011" says nothing yet.
  return digits.startsWith('00') && !exit.startsWith(digits)
    ? afterDigits(text, 2)
    : undefined
}

/**
 * The calling code at the beginning, once it is whole. Three digits that are
 * no country's are taken for one too: +888 is Telegram's own.
 */
const codeAt = (digits: string): string | undefined => {
  for (let size = 1; size <= LONGEST_CODE; size += 1) {
    if (byDial.has(digits.slice(0, size))) {
      return digits.slice(0, size)
    }
  }
  return digits.length < LONGEST_CODE
    ? undefined
    : digits.slice(0, LONGEST_CODE)
}

const isUsual = (plan: PhonePlan, digits: string): boolean =>
  plan.usual.includes(digits.length)

/** The number without what is written before it inside the country only. */
const withoutTrunk = (plan: PhonePlan, digits: string): string => {
  const trunk = plan.trunks.find(
    ({ digits: before, maybe }) =>
      digits.startsWith(before) &&
      (!maybe ||
        (!isUsual(plan, digits) && isUsual(plan, digits.slice(before.length)))),
  )
  return trunk === undefined ? digits : digits.slice(trunk.digits.length)
}

/** The number after its code, as it is sent. */
export const nationalDigits = ({ iso, dial, typed }: PhoneEntry): string => {
  const text = plain(typed)
  // "+8": the code is not whole, so there is no number yet.
  if (fromCode(text, dial) !== undefined) {
    return ''
  }
  const digits = digitsOf(text)
  const plan = planOf(iso)
  return plan === undefined ? digits : withoutTrunk(plan, digits)
}

/**
 * The country the first digits say, among those with the same code: 204 is
 * Canada's, 77 Kazakhstan's. Where they say nothing it stays as it was.
 */
const placed = (entry: PhoneEntry): PhoneEntry => {
  const sharing = byDial.get(entry.dial) ?? []
  const main = sharing[0]
  if (main === undefined) {
    return { ...entry, iso: '' }
  }
  const chosen = sharing.find(({ iso }) => iso === entry.iso) ?? main
  const digits = nationalDigits({ ...entry, iso: chosen.iso })
  const said = sharing.find(({ starts }) =>
    starts.some(start => digits.startsWith(start)),
  )
  if (said !== undefined) {
    return { ...entry, iso: said.iso }
  }
  const another =
    chosen.starts.length > 0 &&
    chosen.starts.every(start => digits.length >= start.length)
  return { ...entry, iso: another ? main.iso : chosen.iso }
}

/**
 * The number field was typed or pasted in. A whole number, with "+", "00" or
 * its country's code alone, moves its code to the code's field.
 */
export const typeNumber = (entry: PhoneEntry, typed: string): PhoneEntry => {
  const text = plain(typed)
  const whole = fromCode(text, entry.dial)
  if (whole !== undefined) {
    const code = codeAt(digitsOf(whole))
    return code === undefined
      ? { ...entry, typed }
      : placed({
          iso: code === entry.dial ? entry.iso : '',
          dial: code,
          typed: afterDigits(whole, code.length),
        })
  }
  const next = placed({ ...entry, typed })
  const plan = planOf(next.iso)
  const digits = digitsOf(text)
  if (plan === undefined || !digits.startsWith(plan.dial)) {
    return next
  }
  // "84 912 345 678" in Vietnam: too long as it is, right without the 84.
  // "62 812 345 678" in Indonesia is not too long, but no mobile number is so.
  const rest = afterDigits(text, plan.dial.length)
  return (plan.dialIsClear || !isUsual(plan, withoutTrunk(plan, digits))) &&
    isUsual(plan, withoutTrunk(plan, digitsOf(rest)))
    ? placed({ ...entry, typed: rest })
    : next
}

/**
 * The code's field was typed or pasted in. Digits after a whole code belong
 * to the number: a whole number may be pasted here too.
 */
export const typeCode = (entry: PhoneEntry, typed: string): PhoneEntry => {
  const text = plain(typed)
  const written = fromCode(text, '') ?? text
  const digits = digitsOf(written)
  const code = codeAt(digits)
  if (code === undefined) {
    return { ...entry, iso: '', dial: digits }
  }
  const rest = afterDigits(written, code.length)
  const extra = digitsOf(rest)
  return placed({
    iso: code === entry.dial ? entry.iso : '',
    dial: code,
    typed:
      extra === ''
        ? entry.typed
        : extra.length > LONGEST_CODE
          ? rest
          : `${rest}${entry.typed}`,
  })
}

/** The country was chosen: its code, and the number as it was typed. */
export const chooseCountry = (entry: PhoneEntry, iso: string): PhoneEntry => {
  const plan = planOf(iso)
  return plan === undefined ? entry : { ...entry, iso, dial: plan.dial }
}

/** "+84912345678", as it goes to the network; '' without a code or number. */
export const wholeNumber = (entry: PhoneEntry): string => {
  const national = nationalDigits(entry)
  return entry.dial === '' || national === '' ? '' : `+${entry.dial}${national}`
}

/** "912 345 678": in the country's groups, what is over in the last. */
const grouped = (
  digits: string,
  groups: ReadonlyArray<number>,
): ReadonlyArray<string> => {
  const parts: Array<string> = []
  let at = 0
  groups.forEach((size, index) => {
    const end = index === groups.length - 1 ? digits.length : at + size
    parts.push(digits.slice(at, end))
    at = end
  })
  return groups.length === 0
    ? (digits.match(/\d{1,3}/g) ?? [])
    : parts.filter(part => part !== '')
}

/** "+84 912 345 678": what is sent, to read it over; '' for none. */
export const spelledNumber = (entry: PhoneEntry): string =>
  wholeNumber(entry) === ''
    ? ''
    : [
        `+${entry.dial}`,
        ...grouped(nationalDigits(entry), planOf(entry.iso)?.groups ?? []),
      ].join(' ')

/**
 * How many digits there are after the code and how many are usual, where
 * they are not that many; undefined where nothing is to be said.
 */
export const lengthNote = (
  entry: PhoneEntry,
): { readonly count: number; readonly usual: string } | undefined => {
  const plan = planOf(entry.iso)
  const { length: count } = nationalDigits(entry)
  if (plan === undefined || count === 0 || plan.usual.includes(count)) {
    return undefined
  }
  const [first = 0] = plan.usual
  const last = plan.usual.at(-1) ?? first
  return { count, usual: first === last ? `${first}` : `${first}–${last}` }
}

/**
 * A whole number written in any way ("0084 (0)912-345-678") as the networks
 * take it; undefined for anything else: a name, or a number without its code.
 */
export const pastedNumber = (text: string): string | undefined => {
  if (!/^[\s\p{Nd}+＋().\-‐-―/]+$/u.test(text)) {
    return undefined
  }
  const written = fromCode(plain(text), '')
  return written === undefined
    ? undefined
    : wholeNumber(
        typeNumber({ iso: '', dial: '', typed: '' }, `+${written}`),
      ) || undefined
}
