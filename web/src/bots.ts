/**
 * Bots in a chat (`bots`, crates/core `extras.rs`): the buttons under their
 * messages, their keyboard under the composer, their commands, and Start for
 * a bot not talked to yet.
 *
 * - A button that pays says it is not possible here. One that opens a page
 *   shows its whole address and asks, as the page leaves the app; a link to
 *   a chat opens in the app and needs no question.
 * - The phone number goes only after a yes; a place through the location
 *   picker, where it is confirmed on the map.
 */
import * as Effect from 'effect/Effect'
import * as Option from 'effect/Option'
import * as Schema from 'effect/Schema'
import { Command, type Component, type View } from 'effect/ui'
import type { Html } from 'effect/ui/html'

import { LoadBots } from './botCalls'
import type { ChatLine } from './chatFace'
import { CopyText, OpenLink } from './commands'
import type { ChatKeyboard, ExtrasState, MessageButton } from './extrasSchema'
import { type BotMenu, ButtonAnswer } from './extrasSchema'
import type { Chat } from './generated/core'
import { closeIcon } from './icons'
import * as Join from './join'
import type { Model } from './main'
import { Message } from './message'
import {
  accountIdOf,
  accountOfChat,
  canInChat,
  networkOfLink,
} from './networks'
import { OpenPersonChat } from './people'
import { sendContact } from './placesCalls'
import { openLocationPicker } from './placesView'
import { emojiText } from './richText'
import {
  accountCall,
  chatProfile,
  desktopFailure,
  lineFrom,
  messageOrFail,
  savedMessages,
} from './telegram'
import { english, t, told } from './words'

type Step = Component.Step<Model, Message, never>
type Of<T extends Message['_tag']> = Extract<Message, { readonly _tag: T }>

export const evolveExtras = (
  $: Step,
  change: (state: ExtrasState) => ExtrasState,
): Step => $.evolve({ extras: change })

const without = <T>(
  record: Readonly<Record<string, T>>,
  key: string,
): Readonly<Record<string, T>> =>
  Object.fromEntries(Object.entries(record).filter(([known]) => known !== key))

// Commands.

const inChat = { accountId: Schema.String, chatId: Schema.String }

export const PressBotButton = Command.make(
  'PressBotButton',
  { args: { ...inChat, messageId: Schema.String, button: Schema.String } },
  ({ accountId, chatId, messageId, button }) =>
    Effect.tryPromise(async () =>
      Option.getOrThrowWith(
        Schema.decodeUnknownOption(ButtonAnswer)(
          await accountCall(accountId, 'press_button', {
            chatId,
            messageId,
            button,
          }),
        ),
        () => Error(t('The bot answered something unexpected.')),
      ),
    ).pipe(
      Effect.match({
        onSuccess: answer =>
          Message.AnsweredBotButton({ chatId, messageId, button, answer }),
        onFailure: error =>
          Message.AnsweredBotButton({
            chatId,
            messageId,
            button,
            error: desktopFailure(error.cause),
          }),
      }),
    ),
)

export const StartBot = Command.make(
  'StartBot',
  { args: { ...inChat, start: Schema.String } },
  ({ accountId, chatId, start }) =>
    Effect.tryPromise(async () =>
      messageOrFail(
        await accountCall(accountId, 'start_bot', { chatId, start }),
      ),
    ).pipe(
      Effect.match({
        onSuccess: message =>
          Message.SentMessage({ id: chatId, line: lineFrom(message) }),
        onFailure: error =>
          Message.FailedStartBot({
            chatId,
            error: desktopFailure(error.cause),
          }),
      }),
    ),
)

/** Sends this account's own phone number to the bot, as a contact. */
export const SendOwnPhone = Command.make(
  'SendOwnPhone',
  { args: { ...inChat, name: Schema.String } },
  ({ accountId, chatId, name }) =>
    Effect.tryPromise(async () => {
      // The chat with oneself has one's own profile.
      const own = await savedMessages(accountId)
      const { phone } = await chatProfile(accountId, own.id)
      if (phone === '') {
        throw Error(t('The network does not say your phone number.'))
      }
      return sendContact(accountId, chatId, { name, phones: [phone] })
    }).pipe(
      Effect.match({
        onSuccess: message =>
          Message.SentMessage({ id: chatId, line: lineFrom(message) }),
        onFailure: error =>
          Message.FailedAction({ error: desktopFailure(error.cause) }),
      }),
    ),
)

/** Has a bot do what a command says (`runCommands`): no message goes. */
export const RunBotCommand = Command.make(
  'RunBotCommand',
  { args: { ...inChat, text: Schema.String } },
  ({ accountId, chatId, text }) =>
    Effect.tryPromise(async () =>
      Option.getOrThrowWith(
        Schema.decodeUnknownOption(ButtonAnswer)(
          await accountCall(accountId, 'run_command', { chatId, text }),
        ),
        () => Error(t('The bot answered something unexpected.')),
      ),
    ).pipe(
      Effect.match({
        onSuccess: answer =>
          Message.AnsweredBotButton({
            chatId,
            messageId: '',
            button: text,
            answer,
          }),
        // The command is back in the field, to be put right.
        onFailure: error =>
          Message.FailedSend({
            id: chatId,
            text,
            error: desktopFailure(error.cause),
          }),
      }),
    ),
)

// Opening a chat, and what arrives.

/** A chat opened: what its bots offer, and the keyboard they show. */
export const openedBotChat = ($: Step, chatId: string): Step => {
  const { model } = $
  const account = accountOfChat(model.accounts, chatId)
  const kind = account?.chats.find(chat => chat.id === chatId)?.kind
  if (
    model.fixturePreview ||
    account === undefined ||
    (kind !== 'Dialog' && kind !== 'Group') ||
    // Where commands are run, they are asked for once one is begun.
    !canInChat(model, chatId, 'startBots')
  ) {
    return $
  }
  return $.run(LoadBots.make({ accountId: account.id, chatId }))
}

const NO_MENU: BotMenu = { commands: [], about: '', start: false }

/** A command is being typed: which there are, where they are run. */
export const typedCommand = ($: Step): Step => {
  const { model } = $
  const chatId = Option.getOrUndefined(model.maybeOpenChatId)
  if (
    chatId === undefined ||
    model.fixturePreview ||
    !model.draft.startsWith('/') ||
    !canInChat(model, chatId, 'runCommands')
  ) {
    return $
  }
  const menu = model.extras.menus[chatId]
  // Each command begun asks again: there may be new ones, or the last
  // question failed.
  return menu !== undefined && model.draft !== '/'
    ? $
    : evolveExtras($, state => ({
        ...state,
        menus: { ...state.menus, [chatId]: menu ?? NO_MENU },
      })).run(LoadBots.make({ accountId: accountIdOf(model, chatId), chatId }))
}

type BotCommand = BotMenu['commands'][number]

/** The command a text has a bot run: the longest that fits. */
export const commandIn = (
  menu: BotMenu | undefined,
  text: string,
): BotCommand | undefined =>
  menu?.commands
    .filter(({ command }) => text === command || text.startsWith(`${command} `))
    .sort((one, other) => other.command.length - one.command.length)[0]

/** Runs what is in the field if it is a command that is run, not sent. */
export const runDraft = (
  $: Step,
  chatId: string,
  text: string,
): Step | undefined =>
  $.model.fixturePreview ||
  !canInChat($.model, chatId, 'runCommands') ||
  commandIn($.model.extras.menus[chatId], text) === undefined
    ? undefined
    : $.evolve({
        draft: '',
        draftTaken: taken => taken + 1,
        error: '',
        jump: Option.none(),
      }).run(
        RunBotCommand.make({
          accountId: accountIdOf($.model, chatId),
          chatId,
          text,
        }),
      )

/** A bot showed a keyboard, or took it away. */
export const gotKeyboard = (
  $: Step,
  chatId: string,
  keyboard: ChatKeyboard | undefined,
): Step =>
  evolveExtras($, state => ({
    ...state,
    keyboards:
      keyboard === undefined
        ? without(state.keyboards, chatId)
        : { ...state.keyboards, [chatId]: keyboard },
    // A new one shows, whatever became of the one before.
    hidden:
      keyboard?.messageId === state.keyboards[chatId]?.messageId
        ? state.hidden
        : state.hidden.filter(id => id !== chatId),
  }))

const pressKey = (chatId: string, messageId: string, button: string): string =>
  `${chatId}/${messageId}/${button}`

/** Opens a page a bot names: a link to a chat in the app, any other after
 *  a yes. */
const openPage = ($: Step, url: string, app: boolean): Step =>
  networkOfLink(url, $.model.reportedFeatures) !== undefined && !app
    ? Join.clickedLink($, url)
    : /^https?:\/\//i.test(url)
      ? evolveExtras($, state => ({
          ...state,
          leaving: Option.some({ url, app }),
        }))
      : $.evolve({ notice: t('This button opens nothing this app can open') })

const NOT_PAID = english('Paying is not possible in this app')

export type BotSteps = {
  // Sends a text, as main.ts's composer does.
  readonly send: (
    step: Step,
    chatId: string,
    text: string,
    replyTo: string | undefined,
  ) => Step
}

const isGroup = (model: Model, chatId: string): boolean =>
  accountOfChat(model.accounts, chatId)?.chats.find(chat => chat.id === chatId)
    ?.kind === 'Group'

const writeDraft = ($: Step, draft: string): Step =>
  $.evolve({
    draft,
    draftTaken: taken => taken + 1,
    composerFocus: focus => focus + 1,
  })

/** The handlers, spread into `main.ts`'s update. */
export const botUpdates = (steps: BotSteps) => ({
  LoadedBots: ($: Step, { chatId, menu, keyboard }: Of<'LoadedBots'>): Step =>
    gotKeyboard(
      evolveExtras($, state => ({
        ...state,
        menus: { ...state.menus, [chatId]: menu },
      })),
      chatId,
      keyboard,
    ),
  ClickedBotButton: (
    $: Step,
    { chatId, messageId, button }: Of<'ClickedBotButton'>,
  ): Step => {
    const { does } = button
    const accountId = accountIdOf($.model, chatId)
    switch (does._tag) {
      case 'Answer': {
        const key = pressKey(chatId, messageId, button.id)
        return $.model.fixturePreview || $.model.extras.pressed.includes(key)
          ? $
          : evolveExtras($, state => ({
              ...state,
              pressed: [...state.pressed, key],
            })).run(
              PressBotButton.make({
                accountId,
                chatId,
                messageId,
                button: button.id,
              }),
            )
      }
      case 'Link':
        return openPage($, does.url, false)
      case 'App':
        return openPage($, does.url, true)
      case 'Copy':
        return $.run(CopyText.make({ text: does.text }))
      case 'Person':
        return $.model.fixturePreview
          ? $
          : $.run(OpenPersonChat.make({ accountId, user: does.user }))
      case 'Pay':
        return $.evolve({ notice: t(NOT_PAID) })
      case 'Unavailable':
        return $.evolve({ notice: told(does.reason) })
    }
  },
  AnsweredBotButton: (
    $: Step,
    { chatId, messageId, button, answer, error }: Of<'AnsweredBotButton'>,
  ): Step => {
    const key = pressKey(chatId, messageId, button)
    const next = evolveExtras($, state => ({
      ...state,
      pressed: state.pressed.filter(known => known !== key),
      alert: answer?.alert === true ? answer.text : state.alert,
    }))
    const said = error ?? (answer?.alert === true ? '' : (answer?.text ?? ''))
    const told = said === '' ? next : next.evolve({ notice: said })
    return answer === undefined || answer.url === ''
      ? told
      : openPage(told, answer.url, false)
  },
  ConfirmedLeaving: ($: Step): Step =>
    Option.match($.model.extras.leaving, {
      onNone: () => $,
      onSome: ({ url }) =>
        evolveExtras($, state => ({ ...state, leaving: Option.none() })).run(
          OpenLink.make({ url }),
        ),
    }),
  ClosedLeaving: ($: Step): Step =>
    evolveExtras($, state => ({ ...state, leaving: Option.none() })),
  ClosedBotAlert: ($: Step): Step =>
    evolveExtras($, state => ({ ...state, alert: '' })),
  ClickedKey: ($: Step, { chatId, row, place }: Of<'ClickedKey'>): Step => {
    const keyboard = $.model.extras.keyboards[chatId]
    const key = keyboard?.rows[row]?.[place]
    if (keyboard === undefined || key === undefined) {
      return $
    }
    // Used once, it goes out of the way; its button brings it back.
    const used = keyboard.oneTime
      ? evolveExtras($, state => ({
          ...state,
          hidden: [...state.hidden.filter(id => id !== chatId), chatId],
        }))
      : $
    switch (key.does._tag) {
      case 'Send':
        return steps.send(
          used,
          chatId,
          key.text,
          // In a group the bot knows its answer by what it replies to.
          keyboard.reply || isGroup($.model, chatId)
            ? keyboard.messageId
            : undefined,
        )
      case 'SendPhone':
        return evolveExtras($, state => ({
          ...state,
          phoneFor: Option.some({
            chatId,
            title:
              accountOfChat($.model.accounts, chatId)?.chats.find(
                chat => chat.id === chatId,
              )?.title ?? t('the bot'),
          }),
        }))
      case 'SendLocation':
        return openLocationPicker($)
      case 'App':
        return openPage($, key.does.url, true)
      case 'Unavailable':
        return $.evolve({ notice: told(key.does.reason) })
    }
  },
  ToggledKeyboard: ($: Step, { chatId }: Of<'ToggledKeyboard'>): Step =>
    evolveExtras($, state => ({
      ...state,
      hidden: state.hidden.includes(chatId)
        ? state.hidden.filter(id => id !== chatId)
        : [...state.hidden, chatId],
    })),
  ConfirmedPhone: ($: Step): Step =>
    Option.match($.model.extras.phoneFor, {
      onNone: () => $,
      onSome: ({ chatId }) => {
        const account = accountOfChat($.model.accounts, chatId)
        const closed = evolveExtras($, state => ({
          ...state,
          phoneFor: Option.none(),
        }))
        return account === undefined
          ? closed
          : closed.run(
              SendOwnPhone.make({
                accountId: account.id,
                chatId,
                name: account.title,
              }),
            )
      },
    }),
  ClosedPhone: ($: Step): Step =>
    evolveExtras($, state => ({ ...state, phoneFor: Option.none() })),
  ClickedCommands: ($: Step): Step =>
    $.evolve({
      draft: $.model.draft.startsWith('/') ? '' : '/',
      draftTaken: taken => taken + 1,
      composerFocus: focus => focus + 1,
    }),
  ClickedCommand: ($: Step, { command }: Of<'ClickedCommand'>): Step =>
    Option.match($.model.maybeOpenChatId, {
      onNone: () => $,
      onSome: chatId => {
        const takes =
          $.model.extras.menus[chatId]?.commands.find(
            known => known.command === command,
          )?.options ?? []
        // One that takes something is filled in first.
        return takes.length > 0
          ? writeDraft(
              $,
              `${command} ${takes[0]?.required === true ? `${takes[0].name}:` : ''}`,
            )
          : (runDraft($, chatId, command) ??
              steps.send(
                $.evolve({ draft: '', draftTaken: taken => taken + 1 }),
                chatId,
                command,
                undefined,
              ))
      },
    }),
  ClickedCommandOption: ($: Step, { name }: Of<'ClickedCommandOption'>): Step =>
    writeDraft($, `${$.model.draft.trimEnd()} ${name}:`),
  ClickedStartBot: ($: Step, { chatId }: Of<'ClickedStartBot'>): Step => {
    const start = $.model.extras.starts[chatId] ?? ''
    const menu = $.model.extras.menus[chatId]
    const next = evolveExtras($, state => ({
      ...state,
      starts: without(state.starts, chatId),
      menus:
        menu === undefined
          ? state.menus
          : { ...state.menus, [chatId]: { ...menu, start: false } },
    }))
    return $.model.fixturePreview
      ? next
      : next.run(
          StartBot.make({
            accountId: accountIdOf($.model, chatId),
            chatId,
            start,
          }),
        )
  },
  // Start is there again.
  FailedStartBot: ($: Step, { chatId, error }: Of<'FailedStartBot'>): Step => {
    const menu = $.model.extras.menus[chatId]
    return evolveExtras($.evolve({ error }), state => ({
      ...state,
      menus:
        menu === undefined
          ? state.menus
          : { ...state.menus, [chatId]: { ...menu, start: true } },
    }))
  },
})

/** Back closes the question that is open. */
export const botsBack = (model: Model): Option.Option<Message> =>
  Option.isSome(model.extras.leaving)
    ? Option.some(Message.ClosedLeaving())
    : Option.isSome(model.extras.phoneFor)
      ? Option.some(Message.ClosedPhone())
      : model.extras.alert !== ''
        ? Option.some(Message.ClosedBotAlert())
        : Option.none()

// The views.

/** The mark of a button that goes out of the app, or cannot be used. */
const markOf = (button: MessageButton): string => {
  switch (button.does._tag) {
    case 'Link':
    case 'App':
      return '↗'
    case 'Copy':
      return '⧉'
    case 'Pay':
    case 'Unavailable':
      return '⊘'
    default:
      return ''
  }
}

/** What a button says: a bot's own words, but for an event's answers and a
 *  menu without a name. */
const wordsOn = (line: ChatLine, { text, does }: MessageButton): string => {
  if (line.extras?.card?.kind === 'Event') {
    const mark = text.startsWith('✓ ') ? '✓ ' : ''
    return `${mark}${told(text.slice(mark.length))}`
  }
  return text === 'Choose…' && does._tag === 'Unavailable' ? told(text) : text
}

/** The buttons under a message. */
export const buttonsUnder = (
  model: Model,
  chatId: string,
  line: ChatLine,
  h: Html.H<Message>,
): View.Input<Message> => {
  const rows = line.extras?.buttons ?? []
  const messageId = line.id
  if (rows.length === 0 || messageId === undefined) {
    return null
  }
  return h.div
    .key('buttons')
    .class('tg-bot-buttons clear-both flex w-full flex-col gap-1 pt-2')
    .attrs({ role: 'group', 'aria-label': t('Buttons') })
    .children(
      ...rows.map((row, at) =>
        h.div
          .key(`row${at}`)
          .class('flex gap-1')
          .children(
            ...row.map((button, place) => {
              const waits = model.extras.pressed.includes(
                pressKey(chatId, messageId, button.id),
              )
              const mark = markOf(button)
              return h.button
                .key(`${place}`)
                .class(
                  `relative min-w-0 flex-1 cursor-pointer rounded-tg-button border-0 bg-[color-mix(in_srgb,var(--tg-primary)_14%,transparent)] px-3 py-2 text-[14px] font-medium text-inherit hover:bg-[color-mix(in_srgb,var(--tg-primary)_24%,transparent)]${waits ? ' animate-pulse' : ''}`,
                )
                .attrs({
                  type: 'button',
                  'aria-busy': waits ? 'true' : 'false',
                })
                .on(
                  'click',
                  Message.ClickedBotButton({ chatId, messageId, button }),
                )
                .children(
                  h.span
                    .class('block truncate')
                    .children(...emojiText(wordsOn(line, button), h)),
                  mark === ''
                    ? null
                    : h.span
                        .class(
                          'absolute top-0.5 right-1.5 text-[11px] opacity-60',
                        )
                        .attr('aria-hidden', 'true')
                        .children(mark),
                )
            }),
          ),
      ),
    )
}

const barClass =
  'mx-auto mb-1 w-[calc(100%-1.5rem)] max-w-[calc(var(--tg-column)+1rem)] rounded-tg-bar bg-tg-panel text-tg-text shadow-tg-edge md:w-[calc(100%-2rem)]'

/** The commands that fit what is typed: `/` for all of them. */
export const fittingCommands = (
  menu: BotMenu | undefined,
  draft: string,
): BotMenu['commands'] =>
  menu === undefined || !/^\/.*$/.test(draft)
    ? []
    : menu.commands.filter(({ command }) =>
        command.toLowerCase().startsWith(draft.toLowerCase()),
      )

/** What the command in the field takes and does not have yet. */
const commandOptions = (
  command: BotCommand | undefined,
  draft: string,
  h: Html.H<Message>,
) => {
  const open = (command?.options ?? []).filter(
    ({ name }) => !draft.includes(` ${name}:`),
  )
  return command === undefined || open.length === 0
    ? null
    : h.div
        .class(`tg-commands ${barClass} max-h-[14rem] overflow-y-auto py-1`)
        .attrs({
          role: 'group',
          'aria-label': t('What {command} takes', { command: command.command }),
        })
        .children(
          ...open.map(({ name, about, required, choices }) =>
            h.button
              .key(name)
              .class(
                'flex w-full cursor-pointer items-baseline gap-3 border-0 bg-transparent px-4 py-1.5 text-left text-[15px] text-inherit hover:bg-tg-hover',
              )
              .attrs({ type: 'button' })
              .on('click', Message.ClickedCommandOption({ name }))
              .children(
                h.span
                  .class('shrink-0 font-semibold')
                  .children(required ? t('{name} (needed)', { name }) : name),
                h.span
                  .class('min-w-0 truncate text-tg-muted')
                  .children(
                    ...emojiText(
                      choices === undefined || choices.length === 0
                        ? about
                        : `${about}: ${choices.join(', ')}`,
                      h,
                    ),
                  ),
              ),
          ),
        )
}

/** The bot's commands, over the composer while one is being typed. */
export const commandList = (model: Model, chat: Chat, h: Html.H<Message>) => {
  const menu = model.extras.menus[chat.id]
  const found = fittingCommands(menu, model.draft)
  return found.length === 0
    ? commandOptions(commandIn(menu, model.draft), model.draft, h)
    : h.div
        .class(`tg-commands ${barClass} max-h-[14rem] overflow-y-auto py-1`)
        .attrs({ role: 'listbox', 'aria-label': t('Commands') })
        .children(
          ...found.map(({ command, about }) =>
            h.button
              .key(command)
              .class(
                'flex w-full cursor-pointer items-baseline gap-3 border-0 bg-transparent px-4 py-1.5 text-left text-[15px] text-inherit hover:bg-tg-hover',
              )
              .attrs({ type: 'button', role: 'option' })
              .on('click', Message.ClickedCommand({ command }))
              .children(
                h.span.class('shrink-0 font-semibold').children(command),
                h.span
                  .class('min-w-0 truncate text-tg-muted')
                  .children(...emojiText(about, h)),
              ),
          ),
        )
}

const smallButton =
  'flex h-9 shrink-0 cursor-pointer items-center justify-center rounded-tg-round border-0 bg-transparent px-2.5 text-[15px] font-semibold text-tg-muted hover:bg-tg-hover'

/** The composer's buttons in a bot's chat: its commands, its keyboard. */
export const composerBotButtons = (
  model: Model,
  chat: Chat,
  h: Html.H<Message>,
): ReadonlyArray<View.Input<Message>> => [
  (model.extras.menus[chat.id]?.commands.length ?? 0) === 0
    ? null
    : h.button
        .key('commands')
        .class(smallButton)
        .attrs({ type: 'button', 'aria-label': t('Commands') })
        .on('click', Message.ClickedCommands())
        .children('/'),
  (model.extras.keyboards[chat.id]?.rows.length ?? 0) === 0
    ? null
    : h.button
        .key('keyboard')
        .class(smallButton)
        .attrs({
          type: 'button',
          'aria-label': t('Bot keyboard'),
          'aria-pressed': model.extras.hidden.includes(chat.id)
            ? 'false'
            : 'true',
        })
        .on('click', Message.ToggledKeyboard({ chatId: chat.id }))
        .children('⌨'),
]

/** The hint of a bot's keyboard, for the empty composer. */
export const keyboardHint = (model: Model, chat: Chat): string | undefined => {
  const hint = model.extras.keyboards[chat.id]?.placeholder
  return hint === undefined || hint === '' ? undefined : hint
}

/** The keyboard a bot shows, under the composer. */
export const botKeyboard = (model: Model, chat: Chat, h: Html.H<Message>) => {
  const keyboard = model.extras.keyboards[chat.id]
  return keyboard === undefined ||
    keyboard.rows.length === 0 ||
    model.extras.hidden.includes(chat.id) ||
    model.composerTool !== 'Closed'
    ? null
    : h.div
        .class(
          `tg-bot-keyboard ${barClass} mb-2 flex max-h-[40dvh] flex-col gap-1.5 overflow-y-auto p-2`,
        )
        .attrs({ role: 'group', 'aria-label': t('Bot keyboard keys') })
        .children(
          ...keyboard.rows.map((keys, row) =>
            h.div
              .key(`row${row}`)
              .class('flex gap-1.5')
              .children(
                ...keys.map((key, place) =>
                  h.button
                    .key(`${place}`)
                    .class(
                      'min-h-10 min-w-0 flex-1 cursor-pointer rounded-tg-button border-0 bg-tg-hover px-2 py-2 text-[15px] text-tg-text [overflow-wrap:anywhere] hover:brightness-95',
                    )
                    .attrs({ type: 'button' })
                    .on(
                      'click',
                      Message.ClickedKey({ chatId: chat.id, row, place }),
                    )
                    .children(...emojiText(key.text, h)),
                ),
              ),
          ),
        )
}

/** Whether Start stands where the composer would. */
export const awaitsStart = (model: Model, chatId: string): boolean =>
  model.extras.menus[chatId]?.start === true ||
  model.extras.starts[chatId] !== undefined

/** Start, in place of the composer. */
export const startBar = (
  model: Model,
  chat: Chat,
  rowClass: string,
  cardClass: string,
  h: Html.H<Message>,
) =>
  awaitsStart(model, chat.id)
    ? h.div
        .key('start-bot')
        .class(rowClass)
        .children(
          h.button
            .class(
              `${cardClass} tg-start-bot flex flex-1 cursor-pointer items-center justify-center border-0 text-[15px] font-semibold case-tg-action text-tg-primary hover:bg-tg-hover`,
            )
            .attrs({ type: 'button' })
            .on('click', Message.ClickedStartBot({ chatId: chat.id }))
            .children(t('Start')),
        )
    : null

/** What the bot says it does, in its empty chat. */
export const aboutBot = (model: Model, chatId: string, h: Html.H<Message>) => {
  const about = model.extras.menus[chatId]?.about ?? ''
  return about === ''
    ? null
    : h.div
        .class(
          'tg-about-bot mb-3 max-w-[26rem] rounded-tg-bar bg-tg-panel px-4 py-3 text-[15px] whitespace-pre-wrap text-tg-text shadow-tg-edge',
        )
        .children(
          h.p
            .class('m-0 mb-1 font-semibold')
            .children(t('What can this bot do?')),
          h.p.class('m-0 whitespace-pre-wrap').children(...emojiText(about, h)),
        )
}

const answerClass =
  'cursor-pointer rounded-tg-button border-0 bg-transparent px-3 py-2 text-[15px] font-semibold text-tg-primary hover:bg-tg-hover'

const question = (
  title: string,
  body: ReadonlyArray<View.Input<Message>>,
  buttons: ReadonlyArray<readonly [string, Message]>,
  close: Message,
  h: Html.H<Message>,
) =>
  h.div
    .class(
      'fixed inset-0 z-100 flex items-center justify-center bg-black/45 p-4',
    )
    .children(
      h.div
        .class(
          'tg-bot-question animate-menu-in flex max-h-[calc(100dvh-2rem)] w-full max-w-[24rem] flex-col gap-3 overflow-y-auto rounded-tg-panel bg-tg-panel p-4 text-tg-text shadow-tg-panel',
        )
        .attrs({ role: 'dialog', 'aria-modal': 'true', 'aria-label': title })
        .children(
          h.div.class('flex items-center gap-2').children(
            h.h2
              .class('m-0 min-w-0 flex-1 text-[18px] font-semibold')
              .children(title),
            h.button
              .class(
                'flex size-9 cursor-pointer items-center justify-center rounded-tg-round border-0 bg-transparent text-tg-muted hover:bg-tg-hover',
              )
              .attrs({ type: 'button', 'aria-label': t('Close question') })
              .on('click', close)
              .children(closeIcon(h)),
          ),
          ...body,
          h.div
            .class('flex justify-end gap-1')
            .children(
              ...buttons.map(([label, message]) =>
                h.button
                  .key(label)
                  .class(answerClass)
                  .attrs({ type: 'button' })
                  .on('click', message)
                  .children(label),
              ),
            ),
        ),
    )

/** "Open this page?", "Send your phone number?", or what the bot said. */
export const botDialogs = (model: Model, h: Html.H<Message>) => {
  const { leaving, phoneFor, alert } = model.extras
  if (Option.isSome(leaving)) {
    const { url, app } = leaving.value
    return question(
      app ? t('Open this bot’s app?') : t('Open this page?'),
      [
        h.p
          .class('m-0 text-[15px] text-tg-muted')
          .children(
            app
              ? t(
                  'It is a web page and opens in your browser, outside this app. It may not work there: it is made for Telegram’s own apps.',
                )
              : t('It opens in your browser, outside this app.'),
          ),
        h.p
          .class('tg-leaving-url m-0 text-[15px] [overflow-wrap:anywhere]')
          .children(url),
      ],
      [
        [t('Cancel'), Message.ClosedLeaving()],
        [t('Open'), Message.ConfirmedLeaving()],
      ],
      Message.ClosedLeaving(),
      h,
    )
  }
  if (Option.isSome(phoneFor)) {
    return question(
      t('Send your phone number?'),
      [
        h.p.class('m-0 text-[15px]').children(
          t('{title} will see your phone number.', {
            title: phoneFor.value.title,
          }),
        ),
      ],
      [
        [t('Cancel'), Message.ClosedPhone()],
        [t('Send'), Message.ConfirmedPhone()],
      ],
      Message.ClosedPhone(),
      h,
    )
  }
  return alert === ''
    ? null
    : question(
        t('The bot says'),
        [
          h.p
            .class('m-0 text-[15px] whitespace-pre-wrap')
            .children(...emojiText(alert, h)),
        ],
        [['OK', Message.ClosedBotAlert()]],
        Message.ClosedBotAlert(),
        h,
      )
}
