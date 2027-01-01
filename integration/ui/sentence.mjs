// Step sentences as scenarios/STEPS.md writes them, with placeholders
// (`A sends {text} to {chat}`), made into regexes the same way as the
// network half's (integration/networks/src/sentence.rs), and what the
// placeholders name: chats, messages, kinds of media, a chat's state.

export const KIND =
  'photo|video|voice message|round video message|document|music file|GIF|sticker|view-once photo'
export const CHAT =
  'the chat with B|the chat with A|the group "[^"]*"|the channel "[^"]*"|the topic "[^"]*" of the forum "[^"]*"|A\'s own notes'
export const STATE =
  'not pinned|pinned|archived|in the main list|not marked unread|marked unread|not muted|muted|read'
export const CONN = 'connecting|ready|waiting for the network|logged out'

const escape = text => text.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')

/** A sentence's regex: each placeholder one capture group. */
export const compile = sentence => {
  const msg = `(?:"[^"]*"|(?:A|B)'s last (?:${KIND}))(?: in (?:${CHAT}))?`
  let out = '^'
  let rest = sentence
  for (;;) {
    const start = rest.indexOf('{')
    if (start < 0) break
    out += escape(rest.slice(0, start))
    const end = rest.indexOf('}', start)
    const name = rest.slice(start + 1, end)
    const group = {
      text: '"([^"]*)"',
      emoji: '"([^"]*)"',
      n: '(\\d+)',
      s: '(\\d+)',
      chat: `(${CHAT})`,
      msg: `(${msg})`,
      kind: `(${KIND})`,
      state: `(${STATE})`,
      conn: `(${CONN})`,
    }[name]
    if (group === undefined) throw new Error(`no placeholder {${name}} in ${JSON.stringify(sentence)}`)
    out += group
    rest = rest.slice(end + 1)
  }
  out += `${escape(rest)}$`
  // "1 vote" and "2 votes": the noun after a number may take an s.
  for (const noun of ['vote', 'notification', 'message', 'comment', 'scheduled message', 'pages']) {
    const plain = noun === 'pages' ? 'page' : noun
    out = out.replaceAll(`(\\d+) ${escape(noun)}`, `(\\d+) ${escape(plain)}s?`)
  }
  return new RegExp(out, 'u')
}

/** A check's own bound, `… within {s} seconds`, taken off the sentence. */
export const within = step => {
  const found = /^(.*) within (\d+) seconds?$/u.exec(step)
  return found === null ? [step, undefined] : [found[1], Number(found[2]) * 1000]
}

const quoted = text => [...text.matchAll(/"([^"]*)"/gu)].map(match => match[1])

/**
 * A chat of A's, as a scenario names it:
 * `{ kind: 'direct' | 'group' | 'channel' | 'topic' | 'notes', name?, forum? }`.
 */
export const parseChat = text => {
  if (text === 'the chat with B' || text === 'the chat with A') return { kind: 'direct' }
  if (text === "A's own notes") return { kind: 'notes' }
  if (text.startsWith('the group ')) return { kind: 'group', name: quoted(text)[0] }
  if (text.startsWith('the forum ')) return { kind: 'group', name: quoted(text)[0], forum: true }
  if (text.startsWith('the channel ')) return { kind: 'channel', name: quoted(text)[0] }
  if (text.startsWith('the topic ')) {
    const [topic, forum] = quoted(text)
    return { kind: 'topic', name: topic, forum }
  }
  throw new Error(`not a chat: ${JSON.stringify(text)}`)
}

/** A chat as the mock's control port names it. */
export const mockChat = chat => {
  switch (chat.kind) {
    case 'direct':
      return 'direct'
    case 'notes':
      return 'notes'
    case 'group':
      return { group: chat.name }
    case 'channel':
      return { channel: chat.name }
    case 'topic':
      return { topic: { forum: chat.forum, topic: chat.name } }
    default:
      throw new Error(`no such chat kind ${chat.kind}`)
  }
}

export const showChat = chat =>
  ({
    direct: 'the chat with B',
    notes: "A's own notes",
    group: `the group "${chat.name}"`,
    channel: `the channel "${chat.name}"`,
    topic: `the topic "${chat.name}" of the forum "${chat.forum}"`,
  })[chat.kind]

/** The kind names of the scenarios, as the mock's media kinds. */
export const KINDS = {
  photo: 'photo',
  photos: 'photo',
  'view-once photo': 'photo',
  video: 'video',
  'voice message': 'voice',
  'voice messages': 'voice',
  'round video message': 'videoNote',
  document: 'document',
  'music file': 'audio',
  GIF: 'animation',
  sticker: 'sticker',
}

export const parseKind = text => {
  const kind = KINDS[text]
  if (kind === undefined) throw new Error(`not a kind of message: ${JSON.stringify(text)}`)
  return { name: text, media: kind, viewOnce: text === 'view-once photo' }
}

/**
 * A message as a scenario names it: `{ text }` or `{ last: 'A' | 'B',
 * kind }`, and `chat` when it says which chat's copy.
 */
export const parseMsg = text => {
  let what = text
  let rest = ''
  if (text.startsWith('"')) {
    const close = text.indexOf('"', 1)
    what = text.slice(0, close + 1)
    rest = text.slice(close + 1)
  } else {
    const at = text.indexOf(' in ')
    if (at >= 0) {
      what = text.slice(0, at)
      rest = text.slice(at)
    }
  }
  const chat = rest.startsWith(' in ') ? parseChat(rest.slice(4)) : undefined
  if (rest !== '' && chat === undefined) throw new Error(`not a message: ${JSON.stringify(text)}`)
  if (what.startsWith('"')) return { text: what.slice(1, -1), chat }
  const last = /^(A|B)'s last (.+)$/u.exec(what)
  if (last === null) throw new Error(`not a message: ${JSON.stringify(text)}`)
  return { last: last[1], kind: parseKind(last[2]), chat }
}

export const showMsg = msg =>
  msg.text !== undefined ? `"${msg.text}"` : `${msg.last}'s last ${msg.kind.name}`
