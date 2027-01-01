// Makes the fixed Web Push test vectors in vectors.json with Node's own
// crypto: an implementation of the sender's side apart from the Rust one,
// so the Rust decryption is checked against something it did not make.
//
//   node crates/webpush/tests/vectors.mjs > crates/webpush/tests/vectors.json
//
// The keys, auth secret, salt and text are RFC 8291's example (section 5).
// The script first seals that example as aes128gcm and checks it gives the
// RFC's own message byte for byte, which checks this script. It then seals
// the same text, and a longer one, as aesgcm (draft-ietf-webpush-encryption-04,
// as Telegram and Meta send it) and as aes128gcm in several small records.
import crypto from 'node:crypto'

const b64 = (buffer) => Buffer.from(buffer).toString('base64url')
const unb64 = (text) => Buffer.from(text, 'base64url')

const rfc = {
  uaPrivate: 'q1dXpw3UpT5VOmu_cf_v6ih07Aems3njxI-JWgLcM94',
  uaPublic:
    'BCVxsr7N_eNgVRqvHtD0zTZsEc6-VV-JvLexhqUzORcxaOzi6-AYWXvTBHm4bjyPjs7Vd8pZGH6SRpkNtoIAiw4',
  auth: 'BTBZMqHH6r4Tts7J_aSIgg',
  asPrivate: 'yfWPiYE-n46HLnH0KqZOF1fJJU3MYrct3AELtAQ-oRw',
  salt: 'DGv6ra1nlYgDCS1FRnbzlw',
  plaintext: 'When I grow up, I want to be a watermelon',
  message:
    'DGv6ra1nlYgDCS1FRnbzlwAAEABBBP4z9KsN6nGRTbVYI_c7VJSPQTBtkgcy27mlmlMoZIIgDll6e3vCYLocInmYWAmS6TlzAC8wEqKK6PBru3jl7A_yl95bQpu6cVPTpK4Mqgkf1CXztLVBSt2Ks3oZwbuwXPXLWyouBWLVWGNWQexSgSxsj_Qulcy4a-fN',
}

const hkdf = (salt, ikm, info, length) =>
  Buffer.from(crypto.hkdfSync('sha256', ikm, salt, info, length))

const ecdh = (privateKey) => {
  const key = crypto.createECDH('prime256v1')
  key.setPrivateKey(privateKey)
  return key
}

const nonceFor = (nonce, index) => {
  const out = Buffer.from(nonce)
  const counter = Buffer.alloc(8)
  counter.writeBigUInt64BE(BigInt(index))
  for (let i = 0; i < 8; i++) out[4 + i] ^= counter[i]
  return out
}

const gcm = (key, nonce, plain) => {
  const cipher = crypto.createCipheriv('aes-128-gcm', key, nonce)
  return Buffer.concat([cipher.update(plain), cipher.final(), cipher.getAuthTag()])
}

// RFC 8291: records of `rs` bytes with their tags; each plain record is the
// data and a delimiter, 2 for the last record and 1 before it.
const aes128gcm = ({ uaPublic, auth, asPrivate, salt, plaintext, rs }) => {
  const sender = ecdh(asPrivate)
  const shared = sender.computeSecret(uaPublic)
  const senderPublic = sender.getPublicKey()
  const ikm = hkdf(
    auth,
    shared,
    Buffer.concat([Buffer.from('WebPush: info\0'), uaPublic, senderPublic]),
    32,
  )
  const key = hkdf(salt, ikm, Buffer.from('Content-Encoding: aes128gcm\0'), 16)
  const nonce = hkdf(salt, ikm, Buffer.from('Content-Encoding: nonce\0'), 12)
  const size = rs - 17
  const chunks = []
  for (let at = 0; at < plaintext.length; at += size) chunks.push(plaintext.subarray(at, at + size))
  if (chunks.length === 0) chunks.push(Buffer.alloc(0))
  const header = Buffer.alloc(21)
  salt.copy(header, 0)
  header.writeUInt32BE(rs, 16)
  header[20] = senderPublic.length
  const records = chunks.map((chunk, index) =>
    gcm(key, nonceFor(nonce, index), Buffer.concat([chunk, Buffer.from([index === chunks.length - 1 ? 2 : 1])])),
  )
  return Buffer.concat([header, senderPublic, ...records])
}

// draft-04 aesgcm: the salt and sender key go in headers; each plain record
// is a two-byte padding length, the padding and the data, `rs` bytes at
// most; a full last record is followed by an empty one.
const aesgcm = ({ uaPublic, auth, asPrivate, salt, plaintext, rs, padding = 0 }) => {
  const sender = ecdh(asPrivate)
  const shared = sender.computeSecret(uaPublic)
  const senderPublic = sender.getPublicKey()
  const ikm = hkdf(auth, shared, Buffer.from('Content-Encoding: auth\0'), 32)
  const length = (key) => {
    const out = Buffer.alloc(2)
    out.writeUInt16BE(key.length)
    return out
  }
  const context = Buffer.concat([
    Buffer.from('P-256\0'),
    length(uaPublic),
    uaPublic,
    length(senderPublic),
    senderPublic,
  ])
  const key = hkdf(salt, ikm, Buffer.concat([Buffer.from('Content-Encoding: aesgcm\0'), context]), 16)
  const nonce = hkdf(salt, ikm, Buffer.concat([Buffer.from('Content-Encoding: nonce\0'), context]), 12)
  // The first record carries `padding` zero bytes; the rest none.
  const records = []
  let at = 0
  let index = 0
  for (;;) {
    const pad = index === 0 ? padding : 0
    const take = Math.min(rs - 2 - pad, plaintext.length - at)
    const head = Buffer.alloc(2 + pad)
    head.writeUInt16BE(pad)
    const plain = Buffer.concat([head, plaintext.subarray(at, at + take)])
    records.push(gcm(key, nonceFor(nonce, index), plain))
    at += take
    index++
    if (plain.length < rs) break
  }
  return {
    encryption: `salt=${b64(salt)};rs=${rs}`,
    cryptoKey: `dh=${b64(senderPublic)}`,
    body: b64(Buffer.concat(records)),
  }
}

const base = {
  uaPublic: unb64(rfc.uaPublic),
  auth: unb64(rfc.auth),
  asPrivate: unb64(rfc.asPrivate),
  salt: unb64(rfc.salt),
}

if (b64(ecdh(unb64(rfc.uaPrivate)).getPublicKey()) !== rfc.uaPublic) {
  throw new Error('the RFC receiver key does not match its private key')
}
const example = aes128gcm({ ...base, plaintext: Buffer.from(rfc.plaintext), rs: 4096 })
if (b64(example) !== rfc.message) {
  throw new Error('aes128gcm does not give RFC 8291 section 5 message')
}

const long = Buffer.from(
  'Привіт 👋🏽 — a push long enough to take several records: ' + 'watermelon '.repeat(12),
)
const vectors = {
  how: 'node crates/webpush/tests/vectors.mjs (RFC 8291 section 5 keys, salt and text)',
  receiver: { private: rfc.uaPrivate, public: rfc.uaPublic, auth: rfc.auth },
  aes128gcm: [
    { plaintext: rfc.plaintext, sealed: rfc.message },
    { plaintext: long.toString(), sealed: b64(aes128gcm({ ...base, plaintext: long, rs: 40 })) },
  ],
  aesgcm: [
    { plaintext: rfc.plaintext, ...aesgcm({ ...base, plaintext: Buffer.from(rfc.plaintext), rs: 4096 }) },
    { plaintext: rfc.plaintext, ...aesgcm({ ...base, plaintext: Buffer.from(rfc.plaintext), rs: 4096, padding: 5 }) },
    { plaintext: long.toString(), ...aesgcm({ ...base, plaintext: long, rs: 25 }) },
    // Telegram's pushes name no record size: the default, 4096.
    (() => {
      const sealed = aesgcm({ ...base, plaintext: Buffer.from(rfc.plaintext), rs: 4096 })
      return { plaintext: rfc.plaintext, ...sealed, encryption: `salt=${rfc.salt}` }
    })(),
  ],
}
console.log(JSON.stringify(vectors, null, 2))
