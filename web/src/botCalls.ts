/** Asking what the bots of a chat offer (bots.ts). */
import * as Effect from 'effect/Effect'
import * as Option from 'effect/Option'
import * as Schema from 'effect/Schema'
import { Command } from 'effect/ui'

import { BotMenu, ChatKeyboard as Keyboard } from './extrasSchema'
import { Message } from './message'
import { accountCall } from './telegram'

/** What the chat's bots offer, and the keyboard they show. Not known,
 *  nothing shows. */
export const LoadBots = Command.make(
  'LoadBots',
  { args: { accountId: Schema.String, chatId: Schema.String } },
  ({ accountId, chatId }) =>
    Effect.tryPromise(() =>
      Promise.all([
        accountCall(accountId, 'bot_menu', { chatId }),
        accountCall(accountId, 'chat_keyboard', { chatId }),
      ]),
    ).pipe(
      Effect.match({
        onSuccess: ([menu, keyboard]) =>
          Option.match(Schema.decodeUnknownOption(BotMenu)(menu), {
            onNone: () => Message.CompletedQuietly(),
            onSome: known =>
              Message.LoadedBots({
                chatId,
                menu: known,
                ...Option.match(
                  Schema.decodeUnknownOption(Keyboard)(keyboard),
                  {
                    onNone: () => ({}),
                    onSome: shown => ({ keyboard: shown }),
                  },
                ),
              }),
          }),
        onFailure: () => Message.CompletedQuietly(),
      }),
    ),
)
