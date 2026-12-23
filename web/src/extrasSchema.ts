/**
 * What some messages carry besides text and media (crates/core `Extras`): a
 * bot's buttons, a card, a checklist, a die, an effect, a long post. Schemas
 * and the page's messages only: `chatFace.ts` and `message.ts` import this
 * module. What draws them: `bots.ts`, `cardsView.ts`, `effects.ts`,
 * `articleView.ts`.
 */
import * as Option from 'effect/Option'
import * as Schema from 'effect/Schema'

import { Article } from './articleSchema'
import { BigEmoji, Media, Sender } from './chatFace'

// `chatFace.ts` imports this module while it still makes these.
const media = Schema.suspend((): typeof Media => Media)
const bigEmoji = Schema.suspend((): typeof BigEmoji => BigEmoji)
const sender = Schema.suspend((): typeof Sender => Sender)

/** What a button under a message does (crates/core `ButtonDoes`). */
export const ButtonDoes = Schema.Union([
  // Tells the bot.
  Schema.TaggedStruct('Answer', {}),
  Schema.TaggedStruct('Link', { url: Schema.String }),
  // A bot's own small app: a web page.
  Schema.TaggedStruct('App', { url: Schema.String }),
  Schema.TaggedStruct('Copy', { text: Schema.String }),
  Schema.TaggedStruct('Person', { user: Schema.String }),
  Schema.TaggedStruct('Pay', {}),
  Schema.TaggedStruct('Unavailable', { reason: Schema.String }),
])
export type ButtonDoes = typeof ButtonDoes.Type

export const MessageButton = Schema.Struct({
  id: Schema.String,
  text: Schema.String,
  does: ButtonDoes,
})
export type MessageButton = typeof MessageButton.Type

/** What a tapped key of a bot's keyboard sends (`KeyDoes`). */
export const KeyDoes = Schema.Union([
  Schema.TaggedStruct('Send', {}),
  Schema.TaggedStruct('SendPhone', {}),
  Schema.TaggedStruct('SendLocation', {}),
  Schema.TaggedStruct('App', { url: Schema.String }),
  Schema.TaggedStruct('Unavailable', { reason: Schema.String }),
])
export type KeyDoes = typeof KeyDoes.Type

/** The keyboard a bot shows in a chat (`ChatKeyboard`). */
export const ChatKeyboard = Schema.Struct({
  messageId: Schema.String,
  rows: Schema.Array(
    Schema.Array(Schema.Struct({ text: Schema.String, does: KeyDoes })),
  ),
  placeholder: Schema.String,
  oneTime: Schema.Boolean,
  reply: Schema.Boolean,
})
export type ChatKeyboard = typeof ChatKeyboard.Type

/** What a chat's bots offer (`BotMenu`). */
export const BotMenu = Schema.Struct({
  commands: Schema.Array(
    Schema.Struct({
      command: Schema.String,
      about: Schema.String,
      // What is written after it (`runCommands`): `/ban user:… reason:…`.
      options: Schema.optional(
        Schema.Array(
          Schema.Struct({
            name: Schema.String,
            about: Schema.String,
            required: Schema.Boolean,
            choices: Schema.optional(Schema.Array(Schema.String)),
          }),
        ),
      ),
    }),
  ),
  about: Schema.String,
  // Not started yet: Start in place of the composer.
  start: Schema.Boolean,
})
export type BotMenu = typeof BotMenu.Type

export const ButtonAnswer = Schema.Struct({
  text: Schema.String,
  alert: Schema.Boolean,
  url: Schema.String,
})
export type ButtonAnswer = typeof ButtonAnswer.Type

export const Card = Schema.Struct({
  kind: Schema.Literals([
    'Story',
    'Gift',
    'Giveaway',
    'Bill',
    'PaidMedia',
    'Game',
    'Event',
    'Invite',
    'Other',
  ]),
  title: Schema.String,
  text: Schema.optional(Schema.String),
  facts: Schema.optional(
    Schema.Array(
      Schema.Struct({
        label: Schema.String,
        value: Schema.String,
        // `value` is a moment in Unix seconds.
        date: Schema.optional(Schema.Boolean),
      }),
    ),
  ),
  media: Schema.optional(Schema.Array(media)),
  // Why what is behind it does not open here.
  locked: Schema.optional(Schema.String),
  opens: Schema.optional(
    Schema.Union([
      Schema.TaggedStruct('Story', {
        user: Schema.String,
        story: Schema.String,
      }),
      Schema.TaggedStruct('Message', { messageId: Schema.String }),
      Schema.TaggedStruct('Link', { url: Schema.String }),
    ]),
  ),
})
export type Card = typeof Card.Type

export const Checklist = Schema.Struct({
  title: Schema.String,
  tasks: Schema.Array(
    Schema.Struct({
      id: Schema.Number,
      text: Schema.String,
      done: Schema.Boolean,
      by: Schema.optional(sender),
    }),
  ),
  canMark: Schema.Boolean,
  canAdd: Schema.Boolean,
})
export type Checklist = typeof Checklist.Type

export const Dice = Schema.Struct({
  emoji: Schema.String,
  // 0 while it still rolls.
  value: Schema.Number,
  rolling: Schema.optional(Schema.Array(bigEmoji)),
  stops: Schema.optional(Schema.Array(bigEmoji)),
})
export type Dice = typeof Dice.Type

/** An animation a message can be sent with (`MessageEffect`). */
export const MessageEffect = Schema.Struct({
  id: Schema.String,
  emoji: Schema.String,
  premium: Schema.Boolean,
  animation: Schema.optional(bigEmoji),
})
export type MessageEffect = typeof MessageEffect.Type

export const Extras = Schema.Struct({
  buttons: Schema.optional(Schema.Array(Schema.Array(MessageButton))),
  card: Schema.optional(Card),
  checklist: Schema.optional(Checklist),
  dice: Schema.optional(Dice),
  // The effect it was sent with, by its id.
  effect: Schema.optional(Schema.String),
  article: Schema.optional(Article),
  // This account starred it (stars.ts).
  starred: Schema.optional(Schema.Boolean),
})
export type Extras = typeof Extras.Type

/** Whether the extras are the message: its text only names them. */
export const extrasAreIt = (extras: Extras | undefined): boolean =>
  extras !== undefined &&
  (extras.card !== undefined ||
    extras.checklist !== undefined ||
    extras.dice !== undefined ||
    extras.article !== undefined)

const Place = { chatId: Schema.String, messageId: Schema.String }

/** The page's own state for bots, checklists and effects. */
export const ExtrasState = Schema.Struct({
  // What each chat's bots offer, and the keyboards they show, by chat id.
  menus: Schema.Record(Schema.String, BotMenu),
  keyboards: Schema.Record(Schema.String, ChatKeyboard),
  // Chats whose keyboard was put away, for its button to bring back.
  hidden: Schema.Array(Schema.String),
  // The word a link starts a chat's bot with.
  starts: Schema.Record(Schema.String, Schema.String),
  // Buttons whose bot has not answered yet: chat/message/button.
  pressed: Schema.Array(Schema.String),
  // A page a button opens, asked about before it leaves the app.
  leaving: Schema.Option(
    Schema.Struct({ url: Schema.String, app: Schema.Boolean }),
  ),
  // The bot asks for this account's phone number.
  phoneFor: Schema.Option(
    Schema.Struct({ chatId: Schema.String, title: Schema.String }),
  ),
  // What a bot said that is to be read, not to pass by.
  alert: Schema.String,
  // A new task being written, by chat/message.
  task: Schema.Option(Schema.Struct({ ...Place, text: Schema.String })),
  // Tasks on their way: chat/message/task.
  marking: Schema.Array(Schema.String),
  // Known effects of each account, by account/effect id, and the account's
  // list once asked for.
  effects: Schema.Record(Schema.String, MessageEffect),
  offered: Schema.Record(Schema.String, Schema.Array(Schema.String)),
  // The animation playing over the chat.
  playing: Schema.Option(
    Schema.Struct({
      nonce: Schema.Number,
      accountId: Schema.String,
      emoji: Schema.String,
      animation: Schema.optional(bigEmoji),
    }),
  ),
  // The open article: a web page's, or a message's.
  reading: Schema.Option(
    Schema.Struct({
      accountId: Schema.String,
      url: Schema.String,
      // Of a message that is one.
      message: Schema.optional(Schema.Struct(Place)),
      status: Schema.Literals(['Loading', 'Loaded', 'Failed']),
      article: Schema.optional(Article),
      // Parts opened or closed by hand, by their place in it.
      toggled: Schema.Array(Schema.String),
    }),
  ),
})
export type ExtrasState = typeof ExtrasState.Type

export const initialExtras: ExtrasState = {
  menus: {},
  keyboards: {},
  hidden: [],
  starts: {},
  pressed: [],
  leaving: Option.none(),
  phoneFor: Option.none(),
  alert: '',
  task: Option.none(),
  marking: [],
  effects: {},
  offered: {},
  playing: Option.none(),
  reading: Option.none(),
}

/** The page's messages for them (merged into `message.ts`). */
export const extrasMessages = {
  // What a chat's bots offer, asked when it opens.
  LoadedBots: {
    chatId: Schema.String,
    menu: BotMenu,
    keyboard: Schema.optional(ChatKeyboard),
  },
  ClickedBotButton: { ...Place, button: MessageButton },
  AnsweredBotButton: {
    ...Place,
    button: Schema.String,
    answer: Schema.optional(ButtonAnswer),
    error: Schema.optional(Schema.String),
  },
  // "Open this page?": yes, or no.
  ConfirmedLeaving: {},
  ClosedLeaving: {},
  ClosedBotAlert: {},
  // A key of the bot's keyboard, by its row and place.
  ClickedKey: {
    chatId: Schema.String,
    row: Schema.Number,
    place: Schema.Number,
  },
  ToggledKeyboard: { chatId: Schema.String },
  ConfirmedPhone: {},
  ClosedPhone: {},
  ClickedCommands: {},
  ClickedCommand: { command: Schema.String },
  ClickedCommandOption: { name: Schema.String },
  ClickedStartBot: { chatId: Schema.String },
  FailedStartBot: { chatId: Schema.String, error: Schema.String },
  // A card's or an article's picture, for the viewer.
  ClickedCardMedia: { ...Place, index: Schema.Number },
  ClickedArticleMedia: { fileId: Schema.Number },
  // Checklists.
  ClickedTask: { ...Place, task: Schema.Number, done: Schema.Boolean },
  SettledTask: {
    ...Place,
    task: Schema.Number,
    error: Schema.optional(Schema.String),
  },
  ClickedAddTask: Place,
  UpdatedTask: { value: Schema.String },
  SubmittedTask: {},
  ClosedTask: {},
  // Effects: those a message can be sent with, one of them, a reaction's.
  LoadedEffects: {
    accountId: Schema.String,
    effects: Schema.Array(MessageEffect),
  },
  FoundEffect: { accountId: Schema.String, effect: MessageEffect },
  FoundReactionEffect: {
    accountId: Schema.String,
    emoji: Schema.String,
    animation: bigEmoji,
  },
  ClickedSendWithEffect: { effect: Schema.String },
  ClickedEffect: { chatId: Schema.String, effect: Schema.String },
  FinishedEffect: { nonce: Schema.Number },
  // Articles.
  ClickedArticle: { url: Schema.String },
  ClickedWholeMessage: Place,
  LoadedArticle: { url: Schema.String, article: Schema.optional(Article) },
  FailedArticle: { url: Schema.String, error: Schema.String },
  ToggledArticlePart: { part: Schema.String },
  ClosedArticle: {},
} as const
