/**
 * Ghost mode: no read marks others see, no played marks, typing or online status. Three
 * switches say where, the nearer before the farther:
 *
 * 1. the chat's own ("Only in this chat"), on in that chat whatever the rest;
 * 2. the person's ("On with …", "Off with …"): always or never, in every chat
 *    with them, on every network they are joined from (addressBookState.ts);
 * 3. Settings ("As in Settings"), for everything else.
 *
 * The chat's menu and the profile offer them as one choice (`GhostMode`).
 *
 * The person's is kept by private chat, one entry for each of theirs. So a
 * joined person who is split keeps it in every part, and people who are
 * joined share it: "always" wins over "never", as the quieter.
 *
 * The page asks no network for marks others see, or typing, in a ghost chat,
 * so this holds on every network. For the person themselves it is read
 * (`readHow`). What the shells do without the page (answering
 * from a notification) follows `ghostRules`, which `ghostSubscriptions` hands
 * them (crates/share's `ghost`).
 *
 * The online status is one for everybody, but a network may keep a list of
 * people who never see it (`hideOnline`: Telegram's Last seen & online). A
 * person ghost mode is always on with goes on it, and comes off it again
 * when this app put them there (`ghostHidden`).
 */
import * as Effect from 'effect/Effect'
import * as Schema from 'effect/Schema'
import * as Stream from 'effect/Stream'
import { Command, Subscription } from 'effect/ui'

import { type Joined, chatsOf, personOfChat } from './addressBookState'
import { Message } from './message'
import { type Network, type ReportedFeatures, canInChat } from './networks'
import { accountCall, invoke } from './telegram'
import { t } from './words'

export const PersonGhost = Schema.Literals(['Always', 'Never'])
export type PersonGhost = typeof PersonGhost.Type

/** A person's switch: always, never, or as Settings say. */
export type GhostChoice = PersonGhost | 'General'

/** The one choice a chat has: its person's, or on in this chat alone. */
export type GhostMode = GhostChoice | 'Chat'

/** The settings ghost mode is in (`Settings` in main.ts). */
type GhostSettings = {
  readonly ghost: boolean
  readonly ghostChats: ReadonlyArray<string>
  readonly ghostPeople?: Readonly<Record<string, PersonGhost>> | undefined
  /** Private chats whose person the network shows no online status, and
   *  whether this app asked for it (else the person had, themselves). */
  readonly ghostHidden?: Readonly<Record<string, boolean>> | undefined
}

/** The part of the page's model ghost mode is read from. */
export type GhostModel = {
  readonly settings: GhostSettings
  readonly threads: Readonly<Record<string, { readonly chatId?: string }>>
  readonly addressBook: {
    readonly book: { readonly people: ReadonlyArray<Joined> }
    /** The book was read once since the page started. */
    readonly loaded?: boolean
  }
}

// A thread's id is its chat's with `~` and the thread's (topics.ts).
const SEPARATOR = '~'
const baseOf = (chatId: string): string => chatId.split(SEPARATOR)[0] ?? chatId

/** Every private chat with the person a chat is with, that one included. */
export const chatsWith = (
  model: Pick<GhostModel, 'addressBook'>,
  chatId: string,
): ReadonlyArray<string> => {
  const person = personOfChat(model.addressBook.book.people, chatId)
  return person === undefined ? [chatId] : chatsOf(person)
}

/** The switch of the person a chat is with. */
export const ghostWith = (
  model: Pick<GhostModel, 'addressBook' | 'settings'>,
  chatId: string,
): GhostChoice => {
  const kept = model.settings.ghostPeople
  if (kept === undefined) {
    return 'General'
  }
  const said = chatsWith(model, chatId).map(id => kept[id])
  return said.includes('Always')
    ? 'Always'
    : said.includes('Never')
      ? 'Never'
      : 'General'
}

/**
 * Whether a chat may be with a person ghost mode is always on with: the book,
 * which says who is joined with whom, is not read yet since the page started.
 * Until it is, nobody is told anything; the open chat is read then
 * (addressBookView.ts).
 */
const mayBeAlways = (model: GhostModel): boolean =>
  model.addressBook.loaded === false &&
  Object.values(model.settings.ghostPeople ?? {}).includes('Always')

/** Which switch has ghost mode on for a chat; `undefined`: it is off. */
export const ghostWhy = (
  model: GhostModel,
  chatId: string,
): 'chat' | 'thread' | 'person' | 'everywhere' | undefined => {
  const { ghost, ghostChats } = model.settings
  if (ghostChats.includes(chatId)) {
    return 'chat'
  }
  if (chatId.includes(SEPARATOR)) {
    // The forum, the discussion group, or the channel whose post it is.
    const parent = model.threads[chatId]?.chatId
    if (
      ghostChats.includes(baseOf(chatId)) ||
      (parent !== undefined && ghostChats.includes(parent))
    ) {
      return 'thread'
    }
  }
  const choice = ghostWith(model, chatId)
  return choice === 'Always'
    ? 'person'
    : choice === 'General' && ghost
      ? 'everywhere'
      : choice === 'General' && mayBeAlways(model)
        ? 'person'
        : undefined
}

/** Whether ghost mode is on for a chat. */
export const isGhost = (model: GhostModel, chatId: string): boolean =>
  ghostWhy(model, chatId) !== undefined

/**
 * What reading a chat does. Ghost mode hides the person from the others, and
 * the chat is read for themselves all the same:
 *
 * - `told`: no ghost mode, the network is told (`mark_read`);
 * - `quiet`: its client reads it for this account alone (`read_privately`);
 * - `here`: it cannot without telling the others, so this page keeps what
 *   was read (readHere.ts).
 */
export const readHow = (
  model: GhostModel & Parameters<typeof canInChat>[0],
  chatId: string,
): 'told' | 'quiet' | 'here' =>
  !isGhost(model, chatId)
    ? 'told'
    : canInChat(model, baseOf(chatId), 'privateReading')
      ? 'quiet'
      : 'here'

/** The person's switches with one for the person `chatId` is with. */
export const chooseGhostWith = (
  model: Pick<GhostModel, 'addressBook' | 'settings'>,
  chatId: string,
  choice: GhostChoice,
): Readonly<Record<string, PersonGhost>> => {
  const theirs = chatsWith(model, chatId)
  const others = Object.entries(model.settings.ghostPeople ?? {}).filter(
    ([id]) => !theirs.includes(id),
  )
  return Object.fromEntries([
    ...others,
    ...(choice === 'General'
      ? []
      : theirs.map(id => [id, choice] satisfies [string, PersonGhost])),
  ])
}

/** What a chat's choice is now. On with the person is on here as well. */
export const ghostMode = (
  model: Pick<GhostModel, 'addressBook' | 'settings'>,
  chatId: string,
): GhostMode => {
  const person = ghostWith(model, chatId)
  return person !== 'Always' && model.settings.ghostChats.includes(chatId)
    ? 'Chat'
    : person
}

/**
 * The settings with a chat's choice. "Only in this chat" ends "On with …",
 * which is on elsewhere too, and leaves "Off with …" for the person's other
 * chats. The others are about the person, so none of their chats keeps one
 * of its own.
 */
export const chooseGhost = <S extends GhostSettings>(
  model: Pick<GhostModel, 'addressBook'> & { readonly settings: S },
  chatId: string,
  mode: GhostMode,
): S => {
  const { settings } = model
  const theirs = chatsWith(model, chatId)
  const only = mode === 'Chat'
  return {
    ...settings,
    ghostChats: [
      ...settings.ghostChats.filter(id =>
        only ? id !== chatId : !theirs.includes(id),
      ),
      ...(only ? [chatId] : []),
    ],
    ...(only && ghostWith(model, chatId) !== 'Always'
      ? {}
      : {
          ghostPeople: chooseGhostWith(model, chatId, only ? 'General' : mode),
        }),
  }
}

/** The settings with every chat id put through `moved`; `undefined` goes. */
export const mapGhostChats = <S extends GhostSettings>(
  settings: S,
  moved: (chatId: string) => string | undefined,
): S => ({
  ...settings,
  ghostChats: settings.ghostChats.flatMap(id => moved(id) ?? []),
  ...(settings.ghostPeople === undefined
    ? {}
    : {
        ghostPeople: Object.fromEntries(
          Object.entries(settings.ghostPeople).flatMap(([id, choice]) => {
            const now = moved(id)
            return now === undefined ? [] : [[now, choice]]
          }),
        ),
      }),
  ...(settings.ghostHidden === undefined
    ? {}
    : {
        ghostHidden: Object.fromEntries(
          Object.entries(settings.ghostHidden).flatMap(([id, ours]) => {
            const now = moved(id)
            return now === undefined ? [] : [[now, ours]]
          }),
        ),
      }),
})

/** Where ghost mode is on, for a shell that has no page to ask. */
export type GhostRules = {
  readonly everywhere: boolean
  /** On in these chats, whatever `everywhere` says. */
  readonly on: ReadonlyArray<string>
  /** Off in these. */
  readonly off: ReadonlyArray<string>
}

export const ghostRules = (
  model: Pick<GhostModel, 'addressBook' | 'settings'>,
): GhostRules => {
  const { ghost, ghostChats, ghostPeople } = model.settings
  const theirs = [
    ...new Set(
      Object.keys(ghostPeople ?? {}).flatMap(id => chatsWith(model, id)),
    ),
  ]
  const of = (choice: GhostChoice) =>
    theirs.filter(
      id => !ghostChats.includes(id) && ghostWith(model, id) === choice,
    )
  return {
    everywhere: ghost,
    on: [...ghostChats, ...of('Always')],
    off: of('Never'),
  }
}

type Online = Pick<GhostModel, 'addressBook' | 'settings'> & {
  readonly accounts: ReadonlyArray<{
    readonly id: string
    readonly network: Network
    readonly chats: ReadonlyArray<{
      readonly id: string
      readonly kind: string
    }>
  }>
  readonly selectedAccountId: string
  readonly reportedFeatures?: ReadonlyArray<ReportedFeatures>
  readonly connection: Readonly<Record<string, string>>
}

/** Who is still to go on a network's list, or to come off it. */
export const onlineChanges = (
  model: Online,
): ReadonlyArray<{
  readonly accountId: string
  readonly chatId: string
  readonly hidden: boolean
}> => {
  const hiddenNow = model.settings.ghostHidden ?? {}
  return model.accounts
    .filter(account => model.connection[account.id] === 'Ready')
    .flatMap(account =>
      account.chats
        .filter(
          chat =>
            chat.kind === 'Dialog' &&
            canInChat(model, chat.id, 'hideOnline') &&
            (ghostWith(model, chat.id) === 'Always') !==
              (hiddenNow[chat.id] !== undefined),
        )
        .map(chat => ({
          accountId: account.id,
          chatId: chat.id,
          hidden: hiddenNow[chat.id] === undefined,
        })),
    )
}

/** Has a network hide the online status from a person, or show it again. */
export const HideOnline = Command.make(
  'HideOnline',
  {
    args: {
      accountId: Schema.String,
      chatId: Schema.String,
      hidden: Schema.Boolean,
      /** Nothing to undo: the person was on the list before. */
      kept: Schema.Boolean,
    },
  },
  ({ accountId, chatId, hidden, kept }) =>
    Effect.tryPromise(async () =>
      kept
        ? false
        : (await accountCall(accountId, 'hide_online', { chatId, hidden })) ===
          true,
    ).pipe(
      Effect.match({
        onSuccess: changed => Message.HidOnline({ chatId, hidden, changed }),
        // Asked again once the account connects anew, or the switch moves.
        onFailure: () => Message.CompletedQuietly(),
      }),
    ),
)

/** The settings once the network has answered. */
export const withHidden = <S extends GhostSettings>(
  settings: S,
  chatId: string,
  hidden: boolean,
  changed: boolean,
): S => {
  const { [chatId]: _, ...others } = settings.ghostHidden ?? {}
  return {
    ...settings,
    ghostHidden: hidden ? { ...others, [chatId]: changed } : others,
  }
}

/**
 * The error to show once the shell heard the rules: they hold in the running
 * app also when it could not keep them, but the next start would not know
 * them. Nobody needs to hear that while ghost mode is off everywhere.
 */
export const ghostNotice = (
  model: Pick<GhostModel, 'addressBook' | 'settings'> & {
    readonly error: string
  },
  kept: boolean,
): string => {
  const notice = t(
    'Ghost mode could not be saved. It works now, but may be off when the app starts again.',
  )
  const { everywhere, on } = ghostRules(model)
  if (!kept && (everywhere || on.length > 0)) return notice
  // Kept since, or not wanted any more.
  return model.error === notice ? '' : model.error
}

/** How many changes this page told the shell. */
let ghostTold = 0

/**
 * Tells the shell the rules, as they are and each time they change: it
 * keeps them, and a network whose connection itself shows the account
 * online stops that while ghost mode is on in Settings.
 */
export const ghostSubscriptions = (
  model: Online & { readonly fixturePreview: boolean },
) => {
  if (
    model.fixturePreview ||
    model.accounts.length === 0 ||
    // Whose chats a person's switch is for is not known yet: the shell has
    // the rules it kept until then.
    (model.addressBook.loaded === false &&
      Object.keys(model.settings.ghostPeople ?? {}).length > 0)
  ) {
    return []
  }
  const args = {
    ...ghostRules(model),
    accounts: model.accounts.map(account => ({
      network: account.network,
      account: account.id,
    })),
  }
  return [
    Subscription.make('ghost-rules', JSON.stringify(args), () =>
      Stream.fromEffect(
        Effect.tryPromise(() =>
          invoke('across', {
            command: 'ghost_rules',
            args: {
              ...args,
              // Two changes on their way to the shell may overtake each other.
              page: String(performance.timeOrigin),
              nth: ++ghostTold,
            },
          }),
        ).pipe(
          Effect.match({
            onSuccess: () => Message.ToldGhost({ kept: true }),
            onFailure: () => Message.ToldGhost({ kept: false }),
          }),
        ),
      ),
    ),
    ...onlineChanges(model).map(change =>
      Subscription.make(
        `ghost-online-${change.chatId}`,
        String(change.hidden),
        () => Stream.make(Message.FoundOnlineChange(change)),
      ),
    ),
  ]
}
