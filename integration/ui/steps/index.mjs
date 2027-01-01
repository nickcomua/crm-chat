// The UI half's bindings: every sentence of the shared scenarios
// (shared.mjs, the network half's sentences word for word) and of the
// UI-only suite (ui-only.mjs, later.mjs). A step matches by its sentence, its
// `within {s} seconds` ending taken off; it must match exactly one binding
// (coverage.mjs checks that offline).
import { compile, parseChat, parseKind, parseMsg, within } from '../sentence.mjs'
import { DEFAULT } from '../world.mjs'
import { bioSteps, bioUiSteps } from './bio.mjs'
import { ownAccountSteps } from './own-accounts.mjs'
import { ownAppSteps } from './own-app.mjs'
import { settingsSteps, settingsUiSteps } from './settings.mjs'
import { carrier } from './carrier.mjs'
import { sims } from './sims.mjs'
import { chatListSteps } from './chat-list.mjs'
import { chatViewSteps, chatViewUi } from './chat-view.mjs'
import { choiceSteps } from './choices.mjs'
import { contactPageSteps } from './contact-page.mjs'
import { meSteps } from './me.mjs'
import { contactSteps } from './contacts.mjs'
import { edgeSteps } from './edge.mjs'
import { olderSteps } from './older.mjs'
import { extrasSteps } from './extras.mjs'
import { firstLogin, pairCodeSteps } from './first-login.mjs'
import { googleMessages } from './google-messages.mjs'
import { communitySteps } from './communities.mjs'
import { quietChatSteps } from './quiet-chats.mjs'
import { quickReplySteps } from './quick-replies.mjs'
import { foundSteps } from './found.mjs'
import { heavySteps } from './heavy.mjs'
import { laterSteps } from './later.mjs'
import { editorSteps } from './media-editor.mjs'
import { mistakeSteps } from './mistakes.mjs'
import { pictureSteps } from './pictures.mjs'
import { offersSteps } from './offers.mjs'
import { ownPhotoSteps } from './own-photos.mjs'
import { pasting } from './paste.mjs'
import { rightsSteps } from './rights.mjs'
import { roomSteps, roomUiSteps } from './rooms.mjs'
import { runForumSteps, runForumUiSteps } from './run-forums.mjs'
import { sendingSteps } from './sending.mjs'
import { serviceLineSteps, serviceLineUiSteps } from './service-lines.mjs'
import { shared } from './shared.mjs'
import { shareInSteps } from './share-in.mjs'
import { sharing } from './sharing.mjs'
import { noticeSteps } from './notices.mjs'
import { shortcutSteps } from './shortcuts.mjs'
import { ghostReadSteps } from './ghost-read.mjs'
import { forumReadSteps } from './forum-read.mjs'
import { unreadCountSteps } from './unread-count.mjs'
import { speechSteps, speechUi } from './speech.mjs'
import { ownStories, ownStoriesUi } from './own-stories.mjs'
import { stories } from './stories.mjs'
import { storyPlaceSteps } from './story-places.mjs'
import { uiOnly } from './ui-only.mjs'
import { whoSteps } from './who.mjs'

/** What a step gives its binding. */
export class Args {
  constructor(caps, step, bound) {
    this.caps = caps
    this.step = step
    this.within = bound
  }

  text(at) {
    return this.caps[at] ?? ''
  }

  n(at) {
    const value = Number(this.text(at))
    if (!Number.isFinite(value)) throw new Error(`not a number: ${this.text(at)}`)
    return value
  }

  chat(at) {
    return parseChat(this.text(at))
  }

  msg(at) {
    return parseMsg(this.text(at))
  }

  kind(at) {
    return parseKind(this.text(at))
  }

  /** The check's bound: its own, else `fallback`, else 15 s. */
  bound(fallback = DEFAULT) {
    return this.within ?? fallback
  }

  /** A `from` / `text` table's rows, as `[from, text]`. */
  rows() {
    const [header, ...rows] = this.step.table ?? []
    if (header === undefined) throw new Error('the step has no table')
    const from = header.indexOf('from')
    const text = header.indexOf('text')
    if (from < 0 || text < 0) throw new Error('the table has no from and text columns')
    return rows.map(row => [row[from], row[text]])
  }
}

const make = (sentence, run, origin) => ({
  pending: run.pending,
  sentence,
  regex: typeof sentence === 'string' ? compile(sentence) : sentence,
  run,
  origin,
})

/** Every binding, shared first. */
export const bindings = [
  ...[...shared, ...stories, ...ownStories, ...ownPhotoSteps, ...bioSteps, ...settingsSteps, ...rightsSteps, ...chatViewSteps, ...foundSteps, ...communitySteps, ...quickReplySteps, ...roomSteps, ...runForumSteps, ...sendingSteps, ...serviceLineSteps, ...speechSteps, ...pairCodeSteps].map(([sentence, run]) => make(sentence, run, 'shared')),
  ...[...uiOnly, ...chatViewUi, ...ownStoriesUi, ...bioUiSteps, ...serviceLineUiSteps, ...roomUiSteps, ...runForumUiSteps, ...settingsUiSteps, ...ownAppSteps, ...ownAccountSteps, ...laterSteps, ...extrasSteps, ...edgeSteps, ...olderSteps, ...mistakeSteps, ...pictureSteps, ...offersSteps, ...contactSteps, ...contactPageSteps, ...meSteps, ...choiceSteps, ...sharing, ...shareInSteps, ...googleMessages, ...carrier, ...sims, ...firstLogin, ...pasting, ...heavySteps, ...chatListSteps, ...shortcutSteps, ...unreadCountSteps, ...ghostReadSteps, ...forumReadSteps, ...noticeSteps, ...quietChatSteps, ...speechUi, ...editorSteps, ...whoSteps, ...storyPlaceSteps].map(([sentence, run]) => make(sentence, run, 'ui-only')),
]

/** The bindings a step's text matches. */
export const matching = text => {
  const [sentence] = within(text)
  return bindings.filter(binding => binding.regex.test(sentence) || binding.regex.test(text))
}

/** The one binding of a step and its arguments; throws when not one. */
export const bind = step => {
  const found = matching(step.text)
  if (found.length !== 1) {
    throw new Error(
      found.length === 0
        ? `no UI binding for the step ${JSON.stringify(step.text)}`
        : `the step ${JSON.stringify(step.text)} matches ${found.length} bindings: ${found.map(b => String(b.sentence)).join(' | ')}`,
    )
  }
  const [binding] = found
  const [sentence, bound] = within(step.text)
  const caps = binding.regex.exec(sentence) ?? binding.regex.exec(step.text)
  return { binding, args: new Args(caps.slice(1), step, bound) }
}
