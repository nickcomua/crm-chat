/**
 * The page's state and messages for the Send button's menu ("Send without
 * sound", "Schedule message", "Send when online"), the date and time
 * picker, and a chat's scheduled messages. Schemas only: `message.ts`
 * merges these messages, so this module imports none of the page's
 * Components. The views, Commands and updates are in `schedule.ts`.
 */
import * as Option from 'effect/Option'
import * as Schema from 'effect/Schema'

import { ChatLine } from './chatFace'

export const ScheduleState = Schema.Struct({
  // The Send button's menu: where it opened, for which chat.
  menu: Schema.Option(
    Schema.Struct({
      chatId: Schema.String,
      x: Schema.Number,
      y: Schema.Number,
    }),
  ),
  // The date and time picker: for the composer's text, or to move a
  // scheduled message (`messageId`).
  picker: Schema.Option(
    Schema.Struct({
      chatId: Schema.String,
      messageId: Schema.optional(Schema.String),
      date: Schema.String,
      time: Schema.String,
      error: Schema.String,
    }),
  ),
  // The open chat's scheduled messages, in the order they go out.
  list: Schema.Option(
    Schema.Struct({
      chatId: Schema.String,
      status: Schema.Literals(['Loading', 'Loaded', 'Failed']),
      lines: Schema.Array(ChatLine),
    }),
  ),
})
export type ScheduleState = typeof ScheduleState.Type

export const initialSchedule: ScheduleState = {
  menu: Option.none(),
  picker: Option.none(),
  list: Option.none(),
}

const Target = { chatId: Schema.String, messageId: Schema.String }

/** The page's messages for sending options and scheduled messages. */
export const scheduleMessages = {
  // A right click or a long press on Send.
  OpenedSendMenu: { x: Schema.Number, y: Schema.Number },
  ClosedSendMenu: {},
  ClickedSendSilently: {},
  ClickedScheduleMessage: {},
  ClickedSendWhenOnline: {},
  // The picker.
  UpdatedScheduleDate: { value: Schema.String },
  UpdatedScheduleTime: { value: Schema.String },
  ConfirmedSchedule: {},
  ClosedSchedulePicker: {},
  // The header's Scheduled messages and its list.
  ClickedScheduledMessages: {},
  ClosedScheduledMessages: {},
  LoadedScheduled: { chatId: Schema.String, lines: Schema.Array(ChatLine) },
  FailedScheduled: { chatId: Schema.String },
  ClickedSendScheduledNow: Target,
  ClickedRescheduleScheduled: Target,
  ClickedDeleteScheduled: Target,
  // A change Telegram refused: the list loads again.
  FailedScheduledChange: { chatId: Schema.String, error: Schema.String },
} as const
