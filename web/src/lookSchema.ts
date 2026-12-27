/** The shapes of how the app looks (look.ts): its settings and messages. */
import * as Schema from 'effect/Schema'

/** When night comes: by hand, as the device has it, or by the clock. */
export const NightWhen = Schema.Literals(['hand', 'device', 'hours'])
export type NightWhen = typeof NightWhen.Type

export const Look = Schema.Struct({
  night: NightWhen,
  // Hours of the day, `22:00`.
  from: Schema.String,
  until: Schema.String,
  // One of `COLOURS` in look.ts; empty for the usual ones.
  colour: Schema.String,
  // One of `WALLPAPERS`, `picture` for the person's own, empty for plain.
  wallpaper: Schema.String,
  // One of `STYLES` in looks.ts; none kept: the usual one.
  style: Schema.optionalKey(Schema.String),
  // The size of a message's text, in pixels.
  text: Schema.Number,
})
export type Look = typeof Look.Type

const ThemeColours = Schema.Struct({
  accent: Schema.String,
  mine: Schema.Array(Schema.String),
  background: Schema.Array(Schema.String),
})
export type ThemeColours = typeof ThemeColours.Type

/** A look a network keeps for a chat, for both people in it. */
export const ChatTheme = Schema.Struct({
  id: Schema.String,
  name: Schema.String,
  day: ThemeColours,
  night: ThemeColours,
})
export type ChatTheme = typeof ChatTheme.Type

export const ChatLooks = Schema.Struct({
  // Those an account can choose from, by account.
  themes: Schema.Record(Schema.String, Schema.Array(ChatTheme)),
  // The one a chat has, by chat.
  ofChat: Schema.Record(Schema.String, Schema.String),
})
export type ChatLooks = typeof ChatLooks.Type

export const lookMessages = {
  ChoseLook: {
    what: Schema.Literals([
      'night',
      'from',
      'until',
      'colour',
      'wallpaper',
      'style',
    ]),
    value: Schema.String,
  },
  ChoseTextSize: { size: Schema.Number },
  // Night came or went by itself.
  TurnedNight: { night: Schema.Boolean },
  ChoseWallpaperPicture: { files: Schema.Array(Schema.instanceOf(File)) },
  LoadedWallpaperPicture: { picture: Schema.String },
  FailedWallpaperPicture: { error: Schema.String },
  LoadedChatLook: {
    chatId: Schema.String,
    themes: Schema.Array(ChatTheme),
    theme: Schema.String,
  },
  // For both people of the chat; empty: the usual look.
  ChoseChatTheme: { chatId: Schema.String, theme: Schema.String },
  FailedChatTheme: { chatId: Schema.String, error: Schema.String },
}
