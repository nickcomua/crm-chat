/**
 * The app lock's PIN and recovery code as this device keeps them: hashed
 * with PBKDF2 and a salt of their own (Web Crypto). A PIN is short, so the
 * hash slows down someone who copied it, and no more than that; the wait
 * after wrong tries is what guards the lock screen.
 */
const ROUNDS = 600_000
const encoder = new TextEncoder()

/** No letters and digits that look alike. */
const LETTERS = 'ABCDEFGHJKMNPQRSTVWXYZ23456789'
const CODE_LETTERS = 20

const hex = (bytes: Uint8Array): string =>
  Array.from(bytes, byte => byte.toString(16).padStart(2, '0')).join('')

export const hashOf = async (
  secret: string,
  salt: string,
  rounds: number,
): Promise<string> => {
  const key = await crypto.subtle.importKey(
    'raw',
    encoder.encode(secret),
    'PBKDF2',
    false,
    ['deriveBits'],
  )
  const bits = await crypto.subtle.deriveBits(
    {
      name: 'PBKDF2',
      hash: 'SHA-256',
      salt: encoder.encode(salt),
      iterations: rounds,
    },
    key,
    256,
  )
  return hex(new Uint8Array(bits))
}

/** A code as it is compared: without its dashes, in capitals. */
export const plainCode = (code: string): string =>
  code.toUpperCase().replace(/[^A-Z0-9]/gu, '')

/** A new recovery code, in groups of four. */
export const newCode = (): string => {
  const letters: Array<string> = []
  while (letters.length < CODE_LETTERS) {
    const [byte = 255] = crypto.getRandomValues(new Uint8Array(1))
    // Past the last whole round the first letters would come more often.
    if (byte < 256 - (256 % LETTERS.length)) {
      letters.push(LETTERS[byte % LETTERS.length] ?? '')
    }
  }
  return (letters.join('').match(/.{4}/gu) ?? []).join('-')
}

/** What is kept for a new PIN and code. */
export const newHashes = async (pin: string, code: string) => {
  const salt = hex(crypto.getRandomValues(new Uint8Array(16)))
  const [hash, recovery] = await Promise.all([
    hashOf(pin, salt, ROUNDS),
    hashOf(plainCode(code), salt, ROUNDS),
  ])
  return { salt, hash, recovery, rounds: ROUNDS }
}

const FREE_TRIES = 5
const FIRST_WAIT = 30_000
const LONGEST_WAIT = 60 * 60 * 1000

/** How long no try is taken after this many wrong ones in a row (ms). */
export const waitAfter = (wrong: number): number =>
  wrong < FREE_TRIES
    ? 0
    : Math.min(FIRST_WAIT * 2 ** (wrong - FREE_TRIES), LONGEST_WAIT)
