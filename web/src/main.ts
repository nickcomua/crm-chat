import * as Array from 'effect/Array'
import * as Effect from 'effect/Effect'
import * as Option from 'effect/Option'
import * as Redacted from 'effect/Redacted'
import * as Schedule from 'effect/Schedule'
import * as Schema from 'effect/Schema'
import * as Stream from 'effect/Stream'
import { SecureRandom } from 'effect/crypto'
import {
  Command,
  type Component,
  Mount,
  Subscription,
  UiStruct,
} from 'effect/ui'
import { Html, HtmlFiles, HtmlSubscription } from 'effect/ui/html'

import * as BrowserCrypto from '@effect/platform-browser/BrowserCrypto'

import {
  type ChatLine,
  type LiveEvent,
  type Media,
  MediaKind,
  Presence,
  StoredFace,
  clockTime,
  countdownKey,
  fileKey,
} from './chatFace'

export { fileKey }
import { PlayAudio } from './audioPlayer'
import { countryByIso, defaultCountryIso, dialFor } from './countries'
import { Login } from './login'
import { loginScreen } from './loginView'
import { mediaViewer, viewerItems } from './mediaView'
import { AudioTrack, Message, Secret } from './message'
import { chatShell, loadingShell } from './shellView'
import {
  Account,
  accountFaces,
  beginLogin,
  desktopFailure,
  fileUrl,
  kindForFile,
  lineFrom,
  liveUpdates,
  loadAccount,
  loadMessages,
  loadPresence,
  deleteMessages,
  keepSecret,
  markRead,
  resendMessages,
  openSecret,
  pollAccount,
  removeConnection,
  restoreAccounts,
  saveDraft,
  sendMedia,
  sendMessage,
  showable,
  submitCode,
  submitPassword,
  savedMessages,
} from './telegram'
import { telegramApp } from './telegramApp'

export { Message }

/** A track in a player: what plays, whether it plays, and where. */
const Player = Schema.Struct({
  track: AudioTrack,
  playing: Schema.Boolean,
  time: Schema.Number,
  duration: Schema.Number,
  seekAt: Schema.Number,
  seekNonce: Schema.Number,
})
type Player = typeof Player.Type

export const Model = Schema.Struct({
  login: Login,
  phone: Secret,
  countryIso: Schema.String,
  countryOpen: Schema.Boolean,
  authEntry: Schema.Literals(['Qr', 'Phone']),
  theme: Schema.Literals(['Day', 'Night']),
  folder: Schema.Literals(['All', 'Personal', 'Groups', 'Channels']),
  passkeyNote: Schema.Boolean,
  answer: Secret,
  status: Schema.Literals(['Ready', 'Busy']),
  error: Schema.String,
  accounts: Schema.Array(Account),
  selectedAccountId: Schema.String,
  query: Schema.String,
  draft: Schema.String,
  maybeOpenChatId: Schema.Option(Schema.String),
  menuOpen: Schema.Boolean,
  moreOpen: Schema.Boolean,
  headerMenuOpen: Schema.Boolean,
  composerTool: Schema.Literals(['Closed', 'Emoji']),
  // A voice message being recorded: how long, the microphone's recent
  // levels for the live bars, and whether Send was pressed.
  recording: Schema.Option(
    Schema.Struct({
      send: Schema.Boolean,
      elapsed: Schema.Number,
      levels: Schema.Array(Schema.Number),
    }),
  ),
  headerTool: Schema.Literals(['Closed', 'Search', 'Call']),
  autoDeleteOpen: Schema.Boolean,
  autoDelete: Schema.String,
  hiddenChatIds: Schema.Array(Schema.String),
  mutedChatIds: Schema.Array(Schema.String),
  faces: Schema.Array(StoredFace),
  fixturePreview: Schema.Boolean,
  // From page load until the saved session is restored (or there is none):
  // the view shows a loading chat list instead of the login card.
  starting: Schema.Boolean,
  // Object URLs of downloaded files, by `account:fileId`; '' while loading,
  // 'failed' when the download failed.
  files: Schema.Record(Schema.String, Schema.String),
  // Running self-destruct timers: when each ends, ms since the epoch.
  countdowns: Schema.Record(Schema.String, Schema.Number),
  // The clock for those timers, advanced each second while one runs.
  now: Schema.Number,
  // The fullscreen media viewer: the message it shows.
  viewer: Schema.Option(
    Schema.Struct({ chatId: Schema.String, messageId: Schema.String }),
  ),
  // The round video message playing (or paused) in its circle.
  roundVideo: Schema.Option(Player),
  // The voice note or audio file in the player, and where it is.
  audio: Schema.Option(Player),
  // Big files moving, by `account:fileId`: bytes done of total.
  transfers: Schema.Record(
    Schema.String,
    Schema.Struct({
      done: Schema.Number,
      total: Schema.Number,
      upload: Schema.Boolean,
    }),
  ),
  // Last seen, by private chat id.
  presence: Schema.Record(Schema.String, Presence),
  // Temporary ids of sent messages that already got their server id.
  replacedIds: Schema.Array(Schema.String),
})
export type Model = typeof Model.Type

/** Opens a chat: its history (loaded if new), presence for a person. */
const openChatStep = (
  $: Component.Step<Model, Message, never>,
  id: string,
): Component.Step<Model, Message, never> => {
  const { model } = $
  const face = model.faces.find(item => item.id === id)
  const known = face !== undefined && face.lines.length > 0
  if (Option.contains(model.maybeOpenChatId, id)) {
    return $.evolve(closedMenus)
  }
  const opened = storeDraft($).evolve({
    maybeOpenChatId: Option.some(id),
    draft: draftFor(model, id),
    // A recording belongs to the chat it was started in.
    recording: Option.none(),
    ...closedMenus,
  })
  if (model.fixturePreview || model.selectedAccountId === '') {
    return opened
  }
  const accountId = model.selectedAccountId
  const dialog = model.accounts.some(account =>
    account.chats.some(chat => chat.id === id && chat.kind === 'Dialog'),
  )
  const next = dialog
    ? opened.run(LoadPresence.make({ accountId, chatId: id }))
    : opened
  return known
    ? markOpenRead(next, id, face.lines)
    : next.run(LoadHistory.make({ accountId, chatId: id }))
}

const loginError = desktopFailure
// Rows from the top of a thread at which the next older page loads.
const OLDER_THRESHOLD = 5
export const BeginLogin = Command.make(
  'BeginLogin',
  {
    args: {
      phone: Secret,
      qr: Schema.Boolean,
    },
  },
  ({ phone, qr }) =>
    Effect.gen(function* () {
      const random = yield* SecureRandom.SecureRandom
      const id = yield* random.uuidV4()
      return yield* Effect.tryPromise(() =>
        beginLogin(
          id,
          telegramApp.apiId,
          telegramApp.apiHash,
          Redacted.value(phone),
          qr,
        ),
      )
    }).pipe(
      Effect.provide(BrowserCrypto.layerSecureRandom),
      Effect.map(result =>
        Message.SucceededAuthenticate({ result, sourceId: '' }),
      ),
      Effect.catch(error =>
        Effect.succeed(
          Message.FailedAuthenticate({
            error: loginError(error.cause),
            sourceId: '',
          }),
        ),
      ),
    ),
)
export const SubmitAnswer = Command.make(
  'SubmitAnswer',
  {
    args: { id: Schema.String, answer: Secret, password: Schema.Boolean },
  },
  ({ id, answer, password }) =>
    Effect.tryPromise(() =>
      password
        ? submitPassword(id, Redacted.value(answer))
        : submitCode(id, Redacted.value(answer)),
    ).pipe(
      Effect.map(result =>
        Message.SucceededAuthenticate({ result, sourceId: id }),
      ),
      Effect.catch(error =>
        Effect.succeed(
          Message.FailedAuthenticate({
            error: loginError(error.cause),
            sourceId: id,
          }),
        ),
      ),
    ),
)
export const Restore = Command.make('Restore', {}, () =>
  Effect.tryPromise(async () => {
    const accounts = await restoreAccounts(
      telegramApp.apiId,
      telegramApp.apiHash,
    )
    const faces = await Promise.all(
      accounts.map(account => accountFaces(account.id)),
    )
    return { accounts, faces: faces.flat() }
  }).pipe(
    Effect.map(({ accounts, faces }) =>
      Message.CompletedRestore({ accounts, faces }),
    ),
    Effect.catch(() =>
      Effect.succeed(Message.CompletedRestore({ accounts: [] })),
    ),
  ),
)
export const Refresh = Command.make(
  'Refresh',
  {
    args: { id: Schema.String },
  },
  ({ id }) =>
    Effect.tryPromise(() =>
      loadAccount(id).then(async account => ({
        account,
        faces: await accountFaces(id),
      })),
    ).pipe(
      Effect.map(({ account, faces }) =>
        Message.SucceededRefresh({ account, faces }),
      ),
      Effect.catch(() => Effect.succeed(Message.FailedRefresh())),
    ),
)
export const LoadHistory = Command.make(
  'LoadHistory',
  {
    args: {
      accountId: Schema.String,
      chatId: Schema.String,
      before: Schema.optional(Schema.String),
    },
  },
  ({ accountId, chatId, before }) =>
    Effect.tryPromise(() => loadMessages(accountId, chatId, before)).pipe(
      Effect.map(messages =>
        Message.LoadedHistory({
          id: chatId,
          older: before !== undefined,
          // Service messages are not shown, but still move the cursor.
          oldestId: messages[0]?.id,
          complete: messages.length === 0,
          lines: messages.map(lineFrom).filter(showable),
        }),
      ),
      Effect.catch(() =>
        Effect.succeed(
          before === undefined
            ? Message.LoadedHistory({ id: chatId, lines: [] })
            : Message.FailedOlderHistory({ id: chatId }),
        ),
      ),
    ),
)
export const SendMessage = Command.make(
  'SendMessage',
  {
    args: {
      accountId: Schema.String,
      chatId: Schema.String,
      text: Schema.String,
      fixture: Schema.Boolean,
    },
  },
  ({ accountId, chatId, text, fixture }) =>
    Effect.tryPromise(async (): Promise<ChatLine> => {
      if (!fixture) {
        return {
          ...lineFrom(await sendMessage(accountId, chatId, text)),
          sending: true,
        }
      }
      // The fixture preview has no Telegram; the line only stays in this tab.
      const date = Math.floor(Date.now() / 1000)
      return { text, date, mine: true, time: clockTime(date) }
    }).pipe(
      Effect.map(line => Message.SentMessage({ id: chatId, line })),
      Effect.catch(error =>
        Effect.succeed(
          Message.FailedSend({
            id: chatId,
            text,
            error: desktopFailure(error.cause),
          }),
        ),
      ),
    ),
)
export const SaveDraft = Command.make(
  'SaveDraft',
  {
    args: {
      accountId: Schema.String,
      chatId: Schema.String,
      text: Schema.String,
    },
  },
  ({ accountId, chatId, text }) =>
    Effect.tryPromise(() => saveDraft(accountId, chatId, text)).pipe(
      // A draft that failed to save stays in this tab and is retried on the
      // next pause or chat switch.
      Effect.match({
        onSuccess: () => Message.CompletedSaveDraft(),
        onFailure: () => Message.CompletedSaveDraft(),
      }),
    ),
)
export const SendMedia = Command.make(
  'SendMedia',
  {
    args: {
      accountId: Schema.String,
      chatId: Schema.String,
      kind: MediaKind,
      file: Schema.instanceOf(File),
      caption: Schema.String,
    },
  },
  ({ accountId, chatId, kind, file, caption }) =>
    Effect.tryPromise(() =>
      sendMedia(accountId, chatId, kind, file, caption),
    ).pipe(
      Effect.map(message =>
        Message.SentMessage({
          id: chatId,
          line: { ...lineFrom(message), sending: true },
          // What the user picked shows at once, as in Telegram, instead of an
          // empty box until the upload ends.
          ...(kind === 'photo' ||
          kind === 'video' ||
          kind === 'animation' ||
          kind === 'sticker' ||
          kind === 'videoNote'
            ? { localUrl: URL.createObjectURL(file) }
            : {}),
        }),
      ),
      Effect.catch(error =>
        Effect.succeed(
          Message.FailedSend({
            id: chatId,
            text: caption,
            error: desktopFailure(error.cause),
          }),
        ),
      ),
    ),
)
/** Downloads a file and makes an object URL for it; `key` names it in the Model. */
export const LoadFile = Command.make(
  'LoadFile',
  {
    args: {
      accountId: Schema.String,
      fileId: Schema.Number,
      mime: Schema.String,
      key: Schema.String,
    },
  },
  ({ accountId, fileId, mime, key }) =>
    Effect.tryPromise(() => fileUrl(accountId, fileId, mime)).pipe(
      Effect.match({
        onSuccess: url => Message.LoadedFile({ key, url }),
        onFailure: () => Message.FailedFile({ key }),
      }),
    ),
)
/** Saves a loaded file to the user's downloads. */
export const SaveFile = Command.make(
  'SaveFile',
  { args: { url: Schema.String, name: Schema.String } },
  ({ url, name }) =>
    Effect.tryPromise(() => fetch(url).then(response => response.blob())).pipe(
      Effect.flatMap(blob =>
        HtmlFiles.download(new File([blob], name, { type: blob.type })),
      ),
      Effect.match({
        onSuccess: () => Message.CompletedQuietly(),
        onFailure: () => Message.CompletedQuietly(),
      }),
    ),
)
export const KeepSecret = Command.make(
  'KeepSecret',
  {
    args: {
      accountId: Schema.String,
      chatId: Schema.String,
      messageId: Schema.String,
    },
  },
  ({ accountId, chatId, messageId }) =>
    Effect.tryPromise(() => keepSecret(accountId, chatId, messageId)).pipe(
      Effect.match({
        onSuccess: message =>
          Message.KeptSecret({ chatId, line: lineFrom(message) }),
        onFailure: () => Message.CompletedQuietly(),
      }),
    ),
)
export const OpenSecret = Command.make(
  'OpenSecret',
  {
    args: {
      accountId: Schema.String,
      chatId: Schema.String,
      messageId: Schema.String,
    },
  },
  ({ accountId, chatId, messageId }) =>
    Effect.tryPromise(() => openSecret(accountId, chatId, messageId)).pipe(
      Effect.match({
        onSuccess: message =>
          Message.OpenedSecret({
            chatId,
            line: lineFrom(message),
            at: Date.now(),
          }),
        onFailure: error =>
          Message.FailedOpenSecret({ error: desktopFailure(error.cause) }),
      }),
    ),
)
/** Starts a countdown for secret media opened on another device. */
export const StartCountdown = Command.make(
  'StartCountdown',
  { args: { key: Schema.String, seconds: Schema.Number } },
  ({ key, seconds }) =>
    Effect.sync(() =>
      Message.StartedCountdown({ key, endsAt: Date.now() + seconds * 1000 }),
    ),
)
export const ResendMessage = Command.make(
  'ResendMessage',
  {
    args: {
      accountId: Schema.String,
      chatId: Schema.String,
      messageId: Schema.String,
    },
  },
  ({ accountId, chatId, messageId }) =>
    Effect.tryPromise(() =>
      resendMessages(accountId, chatId, [messageId]),
    ).pipe(
      Effect.match({
        onSuccess: () => Message.CompletedQuietly(),
        onFailure: error =>
          Message.FailedOpenSecret({ error: desktopFailure(error.cause) }),
      }),
    ),
)
export const DeleteMessages = Command.make(
  'DeleteMessages',
  {
    args: {
      accountId: Schema.String,
      chatId: Schema.String,
      messageId: Schema.String,
    },
  },
  ({ accountId, chatId, messageId }) =>
    Effect.tryPromise(() =>
      deleteMessages(accountId, chatId, [messageId]),
    ).pipe(
      Effect.match({
        onSuccess: () => Message.CompletedQuietly(),
        onFailure: () => Message.CompletedQuietly(),
      }),
    ),
)
export const MarkRead = Command.make(
  'MarkRead',
  {
    args: {
      accountId: Schema.String,
      chatId: Schema.String,
      messageIds: Schema.Array(Schema.String),
    },
  },
  ({ accountId, chatId, messageIds }) =>
    Effect.tryPromise(() => markRead(accountId, chatId, messageIds)).pipe(
      Effect.match({
        onSuccess: () => Message.CompletedQuietly(),
        onFailure: () => Message.CompletedQuietly(),
      }),
    ),
)
/** Saved Messages for an account, which may not be in its chat list yet. */
export const LoadSavedMessages = Command.make(
  'LoadSavedMessages',
  { args: { accountId: Schema.String } },
  ({ accountId }) =>
    Effect.tryPromise(() => savedMessages(accountId)).pipe(
      Effect.match({
        onSuccess: chat => Message.GotSavedMessages({ accountId, chat }),
        onFailure: () => Message.CompletedQuietly(),
      }),
    ),
)
export const LoadPresence = Command.make(
  'LoadPresence',
  { args: { accountId: Schema.String, chatId: Schema.String } },
  ({ accountId, chatId }) =>
    Effect.tryPromise(() => loadPresence(accountId, chatId)).pipe(
      Effect.match({
        onSuccess: presence => Message.LoadedPresence({ chatId, presence }),
        onFailure: () => Message.CompletedQuietly(),
      }),
    ),
)
export const Disconnect = Command.make(
  'Disconnect',
  {
    args: { id: Schema.String },
  },
  ({ id }) =>
    Effect.tryPromise(() => removeConnection(id)).pipe(
      Effect.match({
        onSuccess: () => Message.CompletedDisconnect(),
        onFailure: () => Message.CompletedDisconnect(),
      }),
    ),
)
const mergeFaces = (
  current: ReadonlyArray<StoredFace>,
  incoming: ReadonlyArray<StoredFace>,
): Array<StoredFace> => {
  const next = [...current]
  for (const face of incoming) {
    const index = next.findIndex(item => item.id === face.id)
    const previous = index < 0 ? undefined : next[index]
    if (previous === undefined) {
      next.push(face)
      continue
    }
    // Previews never carry history; keep the loaded lines and their cursor.
    next[index] =
      face.lines.length > 0
        ? face
        : {
            ...face,
            lines: previous.lines,
            oldestId: previous.oldestId,
            older: previous.older,
          }
  }
  return next
}
/**
 * Keeps the open chat's composer text as that chat's draft: in the model, and
 * with Telegram when it changed. Call before the composer is cleared or moves
 * to another chat.
 */
const storeDraft = (
  $: Component.Step<Model, Message, never>,
): Component.Step<Model, Message, never> => {
  const { model } = $
  if (Option.isNone(model.maybeOpenChatId)) {
    return $
  }
  const chatId = model.maybeOpenChatId.value
  const text = model.draft.trim() === '' ? '' : model.draft
  const face = model.faces.find(item => item.id === chatId)
  if ((face?.draft ?? '') === text) {
    return $
  }
  const next = $.evolve({
    faces: current =>
      face === undefined
        ? [
            ...current,
            {
              id: chatId,
              time: '',
              preview: '',
              unread: 0,
              receipt: 'none' as const,
              lines: [],
              draft: text,
            },
          ]
        : current.map(item =>
            item.id === chatId ? { ...item, draft: text } : item,
          ),
  })
  return model.fixturePreview || model.selectedAccountId === ''
    ? next
    : next.run(
        SaveDraft.make({
          accountId: model.selectedAccountId,
          chatId,
          text,
        }),
      )
}
// Live level bars shown while recording.
export const RECORDING_BARS = 40
// Shorter than this is a slip of the finger, as in Telegram.
const MIN_VOICE_SECONDS = 0.5
/** The composer text for a chat: its saved draft, or empty. */
const draftFor = (model: Model, chatId: string): string =>
  model.faces.find(item => item.id === chatId)?.draft ?? ''
/** The chat-list words for a media message without a caption. */
export const mediaLabel = (line: ChatLine): string => {
  switch (line.media?.kind) {
    case 'photo':
      return 'Photo'
    case 'video':
      return 'Video'
    case 'animation':
      return 'GIF'
    case 'sticker':
      return line.media.name === '' ? 'Sticker' : `${line.media.name} Sticker`
    case 'voice':
      return 'Voice message'
    case 'videoNote':
      return 'Video message'
    case 'audio':
      return line.media.name === '' ? 'Audio file' : line.media.name
    case 'document':
      return line.media.name === '' ? 'File' : line.media.name
    case undefined:
      return ''
  }
}
type WantedFile = { readonly fileId: number; readonly mime: string }
// Larger files wait for a tap.
const AUTO_PHOTO_BYTES = 6 * 1024 * 1024
const AUTO_ANIMATION_BYTES = 8 * 1024 * 1024
/** The file a bubble loads by itself: the image it shows before any tap. */
export const autoFile = (media: Media): WantedFile | undefined => {
  const thumb =
    media.thumbFileId === undefined
      ? undefined
      : { fileId: media.thumbFileId, mime: 'image/jpeg' }
  switch (media.kind) {
    case 'photo':
      return media.size <= AUTO_PHOTO_BYTES
        ? { fileId: media.fileId, mime: 'image/jpeg' }
        : thumb
    case 'animation':
      return media.size <= AUTO_ANIMATION_BYTES
        ? { fileId: media.fileId, mime: media.mime }
        : thumb
    case 'sticker':
      // Animated (Lottie) stickers show their still thumbnail.
      return media.mime === 'application/x-tgsticker'
        ? thumb && { ...thumb, mime: 'image/webp' }
        : { fileId: media.fileId, mime: media.mime }
    case 'voice':
      return undefined
    default:
      return thumb
  }
}
/** Starts downloads for files not loaded or loading yet. */
const loadFiles = (
  $: Component.Step<Model, Message, never>,
  accountId: string,
  wanted: ReadonlyArray<WantedFile | undefined>,
): Component.Step<Model, Message, never> => {
  const { model } = $
  if (model.fixturePreview || accountId === '') {
    return $
  }
  const fresh = new Map<string, WantedFile>()
  for (const file of wanted) {
    if (file === undefined) {
      continue
    }
    const key = fileKey(accountId, file.fileId)
    if (!(key in model.files) && !fresh.has(key)) {
      fresh.set(key, file)
    }
  }
  if (fresh.size === 0) {
    return $
  }
  return $.evolve({
    files: files => ({
      ...files,
      ...Object.fromEntries([...fresh.keys()].map(key => [key, ''])),
    }),
  }).run(
    ...[...fresh].map(([key, file]) =>
      LoadFile.make({ accountId, fileId: file.fileId, mime: file.mime, key }),
    ),
  )
}
const lineFiles = (lines: ReadonlyArray<ChatLine>) =>
  lines.map(line =>
    line.media === undefined ? undefined : autoFile(line.media),
  )
const avatarFiles = (faces: ReadonlyArray<StoredFace>) =>
  faces.map(face =>
    face.photo === undefined
      ? undefined
      : { fileId: face.photo, mime: 'image/jpeg' },
  )
/** Marks the newest incoming messages read while their chat is open. */
const markOpenRead = (
  $: Component.Step<Model, Message, never>,
  chatId: string,
  lines: ReadonlyArray<ChatLine>,
): Component.Step<Model, Message, never> => {
  const { model } = $
  const ids = lines.flatMap(line =>
    !line.mine && line.id !== undefined ? [line.id] : [],
  )
  return model.fixturePreview ||
    model.selectedAccountId === '' ||
    ids.length === 0 ||
    !Option.contains(model.maybeOpenChatId, chatId)
    ? $
    : $.run(
        MarkRead.make({
          accountId: model.selectedAccountId,
          chatId,
          messageIds: ids.slice(-100),
        }),
      )
}
/** Adds a line at a thread's end, unless the thread already has it. */
const appendLine = (
  faces: ReadonlyArray<StoredFace>,
  chatId: string,
  line: ChatLine,
): Array<StoredFace> =>
  faces.map(face =>
    face.id !== chatId ||
    (line.id !== undefined && face.lines.some(known => known.id === line.id))
      ? face
      : { ...face, lines: [...face.lines, line] },
  )
const mapLines = (
  faces: ReadonlyArray<StoredFace>,
  chatId: string,
  f: (lines: ReadonlyArray<ChatLine>) => ReadonlyArray<ChatLine>,
): Array<StoredFace> =>
  faces.map(face =>
    face.id === chatId ? { ...face, lines: [...f(face.lines)] } : face,
  )
/** A loaded file's URL, or '' while it loads or after it failed. */
const playableUrl = (url: string | undefined): string =>
  url === undefined || url === 'failed' ? '' : url
const sameTrack = (a: AudioTrack, b: AudioTrack): boolean =>
  a.chatId === b.chatId && a.messageId === b.messageId
/** Puts a track in the player and loads its file; `fraction` is where to start. */
/** A player at `fraction` of `track`, playing. */
const newPlayer = (track: AudioTrack, fraction: number): Player => ({
  track,
  playing: true,
  time: fraction * track.duration,
  duration: track.duration,
  seekAt: fraction * track.duration,
  seekNonce: fraction > 0 ? 1 : 0,
})
/** A player moved to `fraction` of its length, playing from there. */
const seekPlayer = (current: Player, fraction: number): Player => {
  const length =
    current.duration > 0 ? current.duration : current.track.duration
  return {
    ...current,
    playing: true,
    time: fraction * length,
    seekAt: fraction * length,
    seekNonce: current.seekNonce + 1,
  }
}
/** What a player reported; a finished track goes back to its start, paused. */
const reported = (
  current: Player,
  time: number,
  duration: number,
  playing: boolean,
  ended: boolean,
): Player => ({
  ...current,
  time: ended ? 0 : time,
  duration: duration > 0 ? duration : current.duration,
  playing: ended ? false : playing,
})
const pauseAudio = (
  $: Component.Step<Model, Message, never>,
): Component.Step<Model, Message, never> =>
  Option.match($.model.audio, {
    onNone: () => $,
    onSome: current =>
      current.playing
        ? $.evolve({ audio: Option.some({ ...current, playing: false }) })
        : $,
  })
const pauseRoundVideo = (
  $: Component.Step<Model, Message, never>,
): Component.Step<Model, Message, never> =>
  Option.match($.model.roundVideo, {
    onNone: () => $,
    onSome: current =>
      current.playing
        ? $.evolve({ roundVideo: Option.some({ ...current, playing: false }) })
        : $,
  })
/** Puts a track in the player and loads its file; `fraction` is where to start. */
const startTrack = (
  $: Component.Step<Model, Message, never>,
  track: AudioTrack,
  fraction: number,
): Component.Step<Model, Message, never> =>
  loadFiles(
    $.evolve({ audio: Option.some(newPlayer(track, fraction)) }),
    $.model.selectedAccountId,
    [{ fileId: track.fileId, mime: track.mime }],
  )
/** Opens the viewer on a message and loads its full photo or video. */
const viewMedia = (
  $: Component.Step<Model, Message, never>,
  chatId: string,
  messageId: string,
): Component.Step<Model, Message, never> => {
  const media = viewerItems($.model, chatId).find(
    line => line.id === messageId,
  )?.media
  if (media === undefined) {
    return $
  }
  return loadFiles(
    $.evolve({ viewer: Option.some({ chatId, messageId }) }),
    $.model.selectedAccountId,
    [
      {
        fileId: media.fileId,
        mime: media.kind === 'photo' ? 'image/jpeg' : media.mime,
      },
    ],
  )
}
/** Replaces a line by id (a kept or opened secret message). */
const replaceLine = (
  faces: ReadonlyArray<StoredFace>,
  chatId: string,
  line: ChatLine,
): Array<StoredFace> =>
  mapLines(faces, chatId, lines =>
    lines.map(known => (known.id === line.id ? line : known)),
  )
// An ended countdown shows "Destroying…" this long before it stops ticking.
const COUNTDOWN_LINGER_MS = 5_000
/** Applies one real-time change to the faces and presence. */
const applyLive = (
  $: Component.Step<Model, Message, never>,
  accountId: string,
  event: LiveEvent,
): Component.Step<Model, Message, never> => {
  const loaded = (chatId: string) =>
    $.model.faces.some(face => face.id === chatId && face.lines.length > 0)
  switch (event._tag) {
    case 'NewLine': {
      const { chatId, line } = event
      // A thread not opened yet loads its history when opened. The open
      // chat takes the message even while its history is still loading.
      const open = Option.contains($.model.maybeOpenChatId, chatId)
      if ((!loaded(chatId) && !open) || !showable(line)) {
        return $
      }
      const known = $.model.faces.some(
        face =>
          face.id === chatId &&
          face.lines.some(existing => existing.id === line.id),
      )
      if (
        known ||
        (line.id !== undefined && $.model.replacedIds.includes(line.id))
      ) {
        return $
      }
      const next = $.evolve({
        faces: faces =>
          faces.some(face => face.id === chatId)
            ? appendLine(faces, chatId, line)
            : [
                ...faces,
                {
                  id: chatId,
                  time: line.time,
                  preview: line.text,
                  unread: 0,
                  receipt: 'none' as const,
                  lines: [line],
                },
              ],
      })
      // New secret media: save our copy before Telegram can destroy it.
      const keeping =
        line.media?.secret === true &&
        line.media.kept !== true &&
        line.id !== undefined &&
        accountId === $.model.selectedAccountId &&
        !$.model.fixturePreview
          ? next.run(
              KeepSecret.make({ accountId, chatId, messageId: line.id ?? '' }),
            )
          : next
      return markOpenRead(
        accountId === $.model.selectedAccountId
          ? loadFiles(keeping, accountId, lineFiles([line]))
          : keeping,
        chatId,
        [line],
      )
    }
    case 'SendFailed': {
      const { chatId, oldId, line } = event
      return $.evolve({
        error: `Could not send a message: ${line.failed?.error ?? 'Telegram refused it'}.`,
        faces: faces =>
          mapLines(faces, chatId, lines => {
            const index = lines.findIndex(known => known.id === oldId)
            return index < 0
              ? [...lines, line]
              : lines.map((known, at) => (at === index ? line : known))
          }),
      })
    }
    case 'Sent': {
      const { chatId, oldId, line } = event
      // The server's copy is a new file (a GIF becomes an MP4): load it.
      const withFile = (step: Component.Step<Model, Message, never>) =>
        accountId === $.model.selectedAccountId
          ? loadFiles(step, accountId, lineFiles([line]))
          : step
      // A player on the message follows it to its new id.
      const follow = (player: Option.Option<Player>) =>
        Option.map(player, current =>
          current.track.chatId === chatId && current.track.messageId === oldId
            ? {
                ...current,
                track: { ...current.track, messageId: line.id ?? oldId },
              }
            : current,
        )
      return withFile($).evolve({
        audio: follow,
        roundVideo: follow,
        replacedIds: ids => [...ids, oldId].slice(-200),
        faces: faces =>
          mapLines(faces, chatId, lines => {
            const index = lines.findIndex(known => known.id === oldId)
            if (index >= 0) {
              return lines.map((known, at) => (at === index ? line : known))
            }
            return lines.some(known => known.id === line.id) ||
              lines.length === 0
              ? lines
              : [...lines, line]
          }),
      })
    }
    case 'Edited': {
      const { chatId, messageId, text, media } = event
      return $.evolve({
        faces: faces =>
          mapLines(faces, chatId, lines =>
            lines.map(line => {
              if (line.id !== messageId) {
                return line
              }
              // Telegram destroyed secret media we kept: show our copy.
              if (line.media?.kept === true) {
                return media?.secret === true
                  ? {
                      ...line,
                      media: { ...line.media, destruct: media.destruct },
                    }
                  : { ...line, media: { ...line.media, destroyed: true } }
              }
              return {
                ...line,
                text,
                ...(media === undefined ? {} : { media }),
              }
            }),
          ),
      })
    }
    case 'Deleted': {
      const { chatId, messageIds } = event
      return $.evolve({
        faces: faces =>
          mapLines(faces, chatId, lines =>
            lines.flatMap(line => {
              if (line.id === undefined || !messageIds.includes(line.id)) {
                return [line]
              }
              // Kept secret media outlives its deletion in Telegram.
              return line.media?.kept === true
                ? [{ ...line, media: { ...line.media, destroyed: true } }]
                : []
            }),
          ),
      })
    }
    case 'Preview': {
      const next = $.evolve({
        faces: faces => mergeFaces(faces, [event.face]),
      })
      return accountId === $.model.selectedAccountId
        ? loadFiles(next, accountId, avatarFiles([event.face]))
        : next
    }
    case 'Opened': {
      const key = countdownKey(event.chatId, event.messageId)
      const line = $.model.faces
        .find(face => face.id === event.chatId)
        ?.lines.find(known => known.id === event.messageId)
      const seconds = line?.media?.destruct?.after ?? 0
      return key in $.model.countdowns || line === undefined
        ? $
        : $.run(StartCountdown.make({ key, seconds }))
    }
    case 'Progress': {
      const key = fileKey(accountId, event.fileId)
      return $.evolve({
        transfers: transfers => {
          if (event.complete) {
            if (!(key in transfers)) {
              return transfers
            }
            const { [key]: _done, ...rest } = transfers
            return rest
          }
          return {
            ...transfers,
            [key]: {
              done: event.done,
              total: event.total,
              upload: event.upload,
            },
          }
        },
      })
    }
    case 'Status':
      return $.evolve({
        presence: presence => ({
          ...presence,
          [event.chatId]: event.presence,
        }),
      })
  }
}
const closedMenus = {
  menuOpen: false,
  moreOpen: false,
  headerMenuOpen: false,
  autoDeleteOpen: false,
} as const
const phoneForLogin = (model: Model) => {
  const typed = Redacted.value(model.phone).trim()
  if (typed === '' || typed.startsWith('+')) {
    return model.phone
  }
  return Redacted.make(`${dialFor(model.countryIso)}${typed}`)
}
const startLogin = (
  $: Component.Step<Model, Message, never>,
  qr: boolean,
): Component.Step<Model, Message, never> => {
  const { model } = $
  if (
    model.fixturePreview ||
    model.status === 'Busy' ||
    model.login._tag !== 'Editing'
  ) {
    return $
  }
  return $.evolve({ status: 'Busy', error: '' }).run(
    BeginLogin.make({ phone: phoneForLogin(model), qr }),
  )
}
export const AppDef = Html.component({
  name: 'App',
  model: Model,
  message: Message,
})
export const update = AppDef.update({
  UpdatedPhone: ($, { value }) => $.evolve({ phone: value }),
  ClickedCountry: $ => $.evolve({ countryOpen: open => !open }),
  SelectedCountry: ($, { iso }) =>
    Option.isNone(countryByIso(iso))
      ? $
      : $.evolve({
          countryIso: iso,
          countryOpen: false,
        }),
  ClickedPhoneForm: $ => {
    const { model } = $
    if (model.status === 'Busy') {
      return $
    }
    const next = $.evolve({
      authEntry: 'Phone',
      passkeyNote: false,
      error: '',
      login: model.login._tag === 'Qr' ? Login.Editing() : model.login,
    })
    if (!model.fixturePreview && model.login._tag === 'Qr') {
      return next.run(Disconnect.make({ id: model.login.id }))
    }
    return next
  },
  ClickedPasskey: $ => $.evolve({ passkeyNote: true }),
  ClickedTheme: $ => {
    const theme = $.model.theme === 'Day' ? 'Night' : 'Day'
    try {
      localStorage.setItem(
        'crm-chat.theme',
        theme === 'Night' ? 'Dark' : 'Light',
      )
    } catch {
      // The toggle still applies to this view when storage is blocked.
    }
    return $.evolve({ theme })
  },
  ClickedFolder: ($, { folder }) =>
    storeDraft($).evolve({
      folder,
      draft: '',
      maybeOpenChatId: Option.none(),
    }),
  UpdatedAnswer: ($, { value }) => $.evolve({ answer: value }),
  UpdatedQuery: ($, { value }) => $.evolve({ query: value }),
  UpdatedDraft: ($, { value }) => $.evolve({ draft: value }),
  ClickedPhoneLogin: $ => startLogin($, false),
  ClickedQrLogin: $ =>
    startLogin(
      $.evolve({
        authEntry: 'Qr',
        passkeyNote: false,
      }),
      true,
    ),
  SubmittedAnswer: $ => {
    const { model } = $
    if (
      model.fixturePreview ||
      model.status === 'Busy' ||
      (model.login._tag !== 'Code' && model.login._tag !== 'Password')
    ) {
      return $
    }
    return $.evolve({
      status: 'Busy',
      error: '',
      answer: Redacted.make(''),
    }).run(
      SubmitAnswer.make({
        id: model.login.id,
        answer: model.answer,
        password: model.login._tag === 'Password',
      }),
    )
  },
  ClickedAddAccount: $ => {
    const { model } = $
    if (model.status === 'Busy') {
      return $
    }
    const next = $.evolve({
      login: Login.Editing(),
      authEntry: 'Qr',
      passkeyNote: false,
      error: '',
      ...closedMenus,
    })
    if (model.fixturePreview) {
      return next
    }
    return startLogin(next, true)
  },
  ClickedCancel: $ => {
    const { model } = $
    if (model.status === 'Busy') {
      return $
    }
    const next = $.evolve({
      login: Array.isReadonlyArrayEmpty(model.accounts)
        ? Login.Editing()
        : Login.Closed(),
      answer: Redacted.make(''),
      error: '',
      ...closedMenus,
    })
    if (
      !model.fixturePreview &&
      (model.login._tag === 'Code' ||
        model.login._tag === 'Password' ||
        model.login._tag === 'Qr')
    ) {
      return next.run(Disconnect.make({ id: model.login.id }))
    }
    return next
  },
  SelectedAccount: ($, { id }) =>
    storeDraft($).evolve({
      selectedAccountId: id,
      query: '',
      draft: '',
      maybeOpenChatId: Option.none(),
      ...closedMenus,
    }),
  ClickedRefresh: $ => {
    const { model } = $
    return model.fixturePreview ||
      model.status === 'Busy' ||
      model.selectedAccountId === ''
      ? $
      : $.evolve({
          status: 'Busy',
          error: '',
        }).run(Refresh.make({ id: model.selectedAccountId }))
  },
  ClickedChat: ($, { id }) => openChatStep($, id),
  ClickedSavedMessages: $ => {
    const { model } = $
    const saved = Option.flatMap(
      Array.findFirst(
        model.accounts,
        account => account.id === model.selectedAccountId,
      ),
      account => Array.findFirst(account.chats, chat => chat.kind === 'Saved'),
    )
    if (Option.isSome(saved)) {
      return openChatStep($, saved.value.id)
    }
    if (model.fixturePreview || model.selectedAccountId === '') {
      return $.evolve(closedMenus)
    }
    return $.evolve(closedMenus).run(
      LoadSavedMessages.make({ accountId: model.selectedAccountId }),
    )
  },
  GotSavedMessages: ($, { accountId, chat }) => {
    if (accountId !== $.model.selectedAccountId) {
      return $
    }
    // Not in the chat list until something is saved: add it at the top.
    const listed = $.evolve({
      accounts: accounts =>
        accounts.map(account =>
          account.id !== accountId ||
          account.chats.some(known => known.id === chat.id)
            ? account
            : { ...account, chats: [chat, ...account.chats] },
        ),
    })
    return openChatStep(listed, chat.id)
  },
  ClickedBack: $ =>
    storeDraft($).evolve({
      draft: '',
      recording: Option.none(),
      maybeOpenChatId: Option.none(),
      ...closedMenus,
    }),
  ClickedMenu: $ =>
    $.evolve({
      menuOpen: open => !open,
      moreOpen: false,
      headerMenuOpen: false,
      autoDeleteOpen: false,
    }),
  ClickedMore: $ => $.evolve({ moreOpen: open => !open }),
  ClickedHeaderMenu: $ =>
    $.evolve({
      headerMenuOpen: open => !open,
      autoDeleteOpen: false,
      menuOpen: false,
      moreOpen: false,
    }),
  ClickedHeaderSearch: $ =>
    $.evolve({
      headerTool: tool => (tool === 'Search' ? 'Closed' : 'Search'),
      headerMenuOpen: false,
      autoDeleteOpen: false,
    }),
  ClickedCall: $ =>
    $.evolve({
      headerTool: tool => (tool === 'Call' ? 'Closed' : 'Call'),
      headerMenuOpen: false,
      autoDeleteOpen: false,
    }),
  ClickedEmoji: $ =>
    $.evolve({
      composerTool: tool => (tool === 'Emoji' ? 'Closed' : 'Emoji'),
    }),
  // The microphone starts recording; the recorder lives on the recording bar.
  ClickedRecordVoice: $ =>
    $.model.fixturePreview || Option.isNone($.model.maybeOpenChatId)
      ? $
      : pauseAudio(pauseRoundVideo($)).evolve({
          recording: Option.some({ send: false, elapsed: 0, levels: [] }),
          error: '',
        }),
  // Removing the bar discards the recording.
  ClickedCancelRecording: $ => $.evolve({ recording: Option.none() }),
  ClickedSendRecording: $ =>
    Option.match($.model.recording, {
      onNone: () => $,
      onSome: recording =>
        $.evolve({ recording: Option.some({ ...recording, send: true }) }),
    }),
  RecordingTicked: ($, { elapsed, level }) =>
    Option.match($.model.recording, {
      onNone: () => $,
      onSome: recording =>
        $.evolve({
          recording: Option.some({
            ...recording,
            elapsed,
            levels: [...recording.levels, level].slice(-RECORDING_BARS),
          }),
        }),
    }),
  RecordedVoice: ($, { file, duration }) => {
    const { model } = $
    const next = $.evolve({ recording: Option.none() })
    // A tap rather than a message: too short to send.
    if (
      duration < MIN_VOICE_SECONDS ||
      Option.isNone(model.maybeOpenChatId) ||
      model.selectedAccountId === ''
    ) {
      return next
    }
    return next.run(
      SendMedia.make({
        accountId: model.selectedAccountId,
        chatId: model.maybeOpenChatId.value,
        kind: 'voice',
        file,
        caption: '',
      }),
    )
  },
  RecordingFailed: ($, { error }) =>
    $.evolve({ recording: Option.none(), error }),
  ClickedSend: $ => {
    const { model } = $
    const text = model.draft.trim()
    if (
      text === '' ||
      Option.isNone(model.maybeOpenChatId) ||
      (!model.fixturePreview && model.selectedAccountId === '')
    ) {
      return $
    }
    const chatId = model.maybeOpenChatId.value
    // sendMessage clears the Telegram draft (clear_draft), so only this tab's
    // copy needs clearing.
    return $.evolve({
      draft: '',
      composerTool: 'Closed',
      error: '',
      faces: current =>
        current.map(item =>
          item.id === chatId && item.draft !== undefined
            ? { ...item, draft: '' }
            : item,
        ),
    }).run(
      SendMessage.make({
        accountId: model.selectedAccountId,
        chatId,
        text,
        fixture: model.fixturePreview,
      }),
    )
  },
  PausedTyping: $ => storeDraft($),
  CompletedSaveDraft: $ => $,
  // The sent message joins the thread's end and becomes the chat's preview.
  SentMessage: ($, { id, line, localUrl }) => {
    // The live update already swapped this temporary id for the server's.
    if (line.id !== undefined && $.model.replacedIds.includes(line.id)) {
      return $
    }
    const local =
      line.media === undefined || localUrl === undefined
        ? {}
        : { [fileKey($.model.selectedAccountId, line.media.fileId)]: localUrl }
    const next = $.evolve({
      files: files => ({ ...files, ...local }),
      faces: current => {
        const sent = {
          time: line.time,
          date: line.date,
          preview: line.text === '' ? mediaLabel(line) : line.text,
          unread: 0,
          receipt: 'sent' as const,
        }
        const index = current.findIndex(face => face.id === id)
        if (index < 0) {
          return [...current, { id, ...sent, lines: [line] }]
        }
        return current.map(face =>
          face.id !== id
            ? face
            : {
                ...face,
                ...sent,
                // The live update may have added it first: mark that one.
                lines:
                  line.id !== undefined &&
                  face.lines.some(known => known.id === line.id)
                    ? face.lines.map(known =>
                        known.id === line.id
                          ? { ...known, sending: line.sending }
                          : known,
                      )
                    : [...face.lines, line],
              },
        )
      },
    })
    return loadFiles(next, $.model.selectedAccountId, lineFiles([line]))
  },
  ReceivedLive: ($, { accountId, events }) =>
    events.reduce<Component.Step<Model, Message, never>>(
      (step, event) => applyLive(step, accountId, event),
      $,
    ),
  LoadedFile: ($, { key, url }) =>
    $.evolve({ files: files => ({ ...files, [key]: url }) }),
  FailedFile: ($, { key }) =>
    $.evolve({ files: files => ({ ...files, [key]: 'failed' }) }),
  // A tap loads the full file: a video, a voice note, a document. A failed
  // download is tried again.
  ClickedMedia: ($, { fileId, mime }) => {
    const { model } = $
    const key = fileKey(model.selectedAccountId, fileId)
    return loadFiles(
      model.files[key] === 'failed'
        ? $.evolve({
            files: files =>
              Object.fromEntries(
                Object.entries(files).filter(([name]) => name !== key),
              ),
          })
        : $,
      model.selectedAccountId,
      [{ fileId, mime }],
    )
  },
  // Telegram replaces a resent message with a new one (a NewLine) and
  // deletes the failed one; until then it shows as sending.
  ClickedRetrySend: ($, { chatId, messageId }) =>
    $.model.selectedAccountId === ''
      ? $
      : $.evolve({
          faces: faces =>
            mapLines(faces, chatId, lines =>
              lines.map(line => {
                if (line.id !== messageId) {
                  return line
                }
                const { failed: _failed, ...rest } = line
                return { ...rest, sending: true }
              }),
            ),
        }).run(
          ResendMessage.make({
            accountId: $.model.selectedAccountId,
            chatId,
            messageId,
          }),
        ),
  ClickedDeleteFailed: ($, { chatId, messageId }) =>
    $.model.selectedAccountId === ''
      ? $
      : $.evolve({
          faces: faces =>
            mapLines(faces, chatId, lines =>
              lines.filter(line => line.id !== messageId),
            ),
        }).run(
          DeleteMessages.make({
            accountId: $.model.selectedAccountId,
            chatId,
            messageId,
          }),
        ),
  ClickedOpenSecret: ($, { chatId, messageId }) => {
    const { model } = $
    return model.fixturePreview || model.selectedAccountId === ''
      ? $
      : $.run(
          OpenSecret.make({
            accountId: model.selectedAccountId,
            chatId,
            messageId,
          }),
        )
  },
  // Play or pause; another track replaces the one playing, as in Telegram.
  // Play or pause; another track replaces the one playing, as in Telegram.
  // One thing plays at a time: audio pauses a round video.
  ClickedPlayAudio: ($, { track }) => {
    const current = Option.getOrUndefined($.model.audio)
    const paused = pauseRoundVideo($)
    if (current !== undefined && sameTrack(current.track, track)) {
      return paused.evolve({
        audio: Option.some({ ...current, playing: !current.playing }),
      })
    }
    return startTrack(paused, track, 0)
  },
  ClickedSeekAudio: ($, { track, fraction }) => {
    const current = Option.getOrUndefined($.model.audio)
    const paused = pauseRoundVideo($)
    return current === undefined || !sameTrack(current.track, track)
      ? startTrack(paused, track, fraction)
      : paused.evolve({ audio: Option.some(seekPlayer(current, fraction)) })
  },
  ReportedAudio: ($, { time, duration, playing, ended }) =>
    Option.match($.model.audio, {
      onNone: () => $,
      onSome: current =>
        $.evolve({
          audio: Option.some(reported(current, time, duration, playing, ended)),
        }),
    }),
  ClickedViewMedia: ($, { chatId, messageId }) =>
    viewMedia($.evolve(closedMenus), chatId, messageId),
  ClosedViewer: $ => $.evolve({ viewer: Option.none() }),
  SteppedViewer: ($, { step }) => {
    const { model } = $
    if (Option.isNone(model.viewer)) {
      return $
    }
    const { chatId, messageId } = model.viewer.value
    const items = viewerItems(model, chatId)
    const next = items[items.findIndex(line => line.id === messageId) + step]
    return next?.id === undefined ? $ : viewMedia($, chatId, next.id)
  },
  // One thing plays at a time: a round video pauses the audio player.
  TappedRoundVideo: ($, { track }) => {
    const current = Option.getOrUndefined($.model.roundVideo)
    const paused = pauseAudio($)
    if (current !== undefined && sameTrack(current.track, track)) {
      return paused.evolve({
        roundVideo: Option.some({ ...current, playing: !current.playing }),
      })
    }
    return loadFiles(
      paused.evolve({ roundVideo: Option.some(newPlayer(track, 0)) }),
      $.model.selectedAccountId,
      [{ fileId: track.fileId, mime: track.mime }],
    )
  },
  SeekedRoundVideo: ($, { track, fraction }) =>
    Option.match($.model.roundVideo, {
      onNone: () => $,
      onSome: current =>
        sameTrack(current.track, track)
          ? pauseAudio($).evolve({
              roundVideo: Option.some(seekPlayer(current, fraction)),
            })
          : $,
    }),
  ReportedRoundVideo: ($, { track, time, duration, playing, ended }) =>
    Option.match($.model.roundVideo, {
      onNone: () => $,
      onSome: current =>
        sameTrack(current.track, track)
          ? $.evolve({
              roundVideo: Option.some(
                reported(current, time, duration, playing, ended),
              ),
            })
          : $,
    }),
  KeptSecret: ($, { chatId, line }) =>
    loadFiles(
      $.evolve({ faces: faces => replaceLine(faces, chatId, line) }),
      $.model.selectedAccountId,
      lineFiles([line]),
    ),
  OpenedSecret: ($, { chatId, line, at }) => {
    const seconds =
      line.media?.destruct?.left || line.media?.destruct?.after || 0
    const next = loadFiles(
      $.evolve({ faces: faces => replaceLine(faces, chatId, line) }),
      $.model.selectedAccountId,
      lineFiles([line]),
    )
    return line.id === undefined
      ? next
      : next.evolve({
          now: at,
          countdowns: countdowns => ({
            ...countdowns,
            [countdownKey(chatId, line.id ?? '')]: at + seconds * 1000,
          }),
        })
  },
  StartedCountdown: ($, { key, endsAt }) =>
    $.evolve({
      countdowns: countdowns =>
        key in countdowns ? countdowns : { ...countdowns, [key]: endsAt },
    }),
  // Timers that ended a while ago stop ticking; the line keeps its state.
  Ticked: ($, { now }) =>
    $.evolve({
      now,
      countdowns: countdowns =>
        Object.fromEntries(
          Object.entries(countdowns).filter(
            ([, endsAt]) => endsAt > now - COUNTDOWN_LINGER_MS,
          ),
        ),
    }),
  FailedOpenSecret: ($, { error }) => $.evolve({ error }),
  ClickedSaveFile: ($, { fileId, name }) => {
    const url = $.model.files[fileKey($.model.selectedAccountId, fileId)]
    return url === undefined || url === '' || url === 'failed'
      ? $
      : $.run(SaveFile.make({ url, name }))
  },
  // Each picked file is sent as its type says; the composer's text goes along
  // as the first one's caption, as in Telegram.
  ChoseAttachment: ($, { files }) => {
    const { model } = $
    if (
      files.length === 0 ||
      model.fixturePreview ||
      model.selectedAccountId === '' ||
      Option.isNone(model.maybeOpenChatId)
    ) {
      return $
    }
    const chatId = model.maybeOpenChatId.value
    const caption = model.draft.trim()
    return $.evolve({ draft: '', error: '' }).run(
      ...files.map((file, index) =>
        SendMedia.make({
          accountId: model.selectedAccountId,
          chatId,
          kind: kindForFile(file),
          file,
          caption: index === 0 ? caption : '',
        }),
      ),
    )
  },
  LoadedPresence: ($, { chatId, presence }) =>
    $.evolve({
      presence: current => ({ ...current, [chatId]: presence }),
    }),
  CompletedQuietly: $ => $,
  // Put the text back so it is not lost, unless something new was typed.
  FailedSend: ($, { id, text, error }) =>
    $.evolve({
      error,
      draft: draft =>
        draft === '' && Option.getOrUndefined($.model.maybeOpenChatId) === id
          ? text
          : draft,
    }),
  ClickedAutoDelete: $ => $.evolve({ autoDeleteOpen: open => !open }),
  ClickedAutoDeleteChoice: ($, { value }) =>
    $.evolve({
      autoDelete: value,
      autoDeleteOpen: false,
      headerMenuOpen: false,
    }),
  // NOTE: Mute, delete, and auto-delete stay in this tab. They do not call Telegram.
  ClickedMute: $ => {
    const { model } = $
    return $.evolve({
      mutedChatIds: Option.match(model.maybeOpenChatId, {
        onNone: () => model.mutedChatIds,
        onSome: id =>
          model.mutedChatIds.includes(id)
            ? Array.filter(model.mutedChatIds, mutedId => mutedId !== id)
            : Array.append(model.mutedChatIds, id),
      }),
      headerMenuOpen: false,
    })
  },
  ClickedDeleteChat: $ => {
    const { model } = $
    return $.evolve({
      hiddenChatIds: Option.match(model.maybeOpenChatId, {
        onNone: () => model.hiddenChatIds,
        onSome: id =>
          model.hiddenChatIds.includes(id)
            ? model.hiddenChatIds
            : Array.append(model.hiddenChatIds, id),
      }),
      maybeOpenChatId: Option.none(),
      headerMenuOpen: false,
      autoDeleteOpen: false,
    })
  },
  ClickedDismissMenu: $ => $.evolve(closedMenus),
  CompletedRestore: ($, { accounts, faces }) => {
    const { model } = $
    const first = accounts[0]
    if (first !== undefined && model.login._tag === 'Editing') {
      return $.evolve({
        starting: false,
        login: Login.Closed(),
        // readAccount already filled these previews. Leaving status Busy
        // until a second Refresh kept the list on "Loading chats…" and
        // kind labels whenever that refresh never finished.
        status: 'Ready',
        error: '',
        accounts,
        selectedAccountId: first.id,
        faces: current =>
          faces === undefined ? current : mergeFaces(current, faces),
      }).pipe(next =>
        loadFiles(
          next,
          first.id,
          avatarFiles(
            (faces ?? []).filter(face => face.id.startsWith(`${first.id}:`)),
          ),
        ),
      )
    }
    if (
      first === undefined &&
      model.login._tag === 'Editing' &&
      model.authEntry === 'Qr' &&
      !model.fixturePreview
    ) {
      return $.evolve({ starting: false, status: 'Busy', error: '' }).run(
        BeginLogin.make({ phone: phoneForLogin(model), qr: true }),
      )
    }
    return $.evolve({ starting: false, status: 'Ready' })
  },
  SucceededAuthenticate: ($, { result, sourceId }) => {
    const { model } = $
    if (
      sourceId !== '' &&
      (!('id' in model.login) || model.login.id !== sourceId)
    ) {
      return $
    }
    if (result._tag === 'Authorized') {
      return $.evolve({
        login: Login.Closed(),
        status: 'Busy',
        error: '',
        answer: Redacted.make(''),
        phone: Redacted.make(''),
        accounts: accounts => Array.append(accounts, result.account),
        selectedAccountId: result.account.id,
        faces: current =>
          result.faces === undefined
            ? current
            : mergeFaces(current, result.faces),
        query: '',
        draft: '',
        maybeOpenChatId: Option.none(),
        ...closedMenus,
      }).run(Refresh.make({ id: result.account.id }))
    }
    if (result._tag === 'Qr') {
      if (model.login._tag === 'Closed') {
        return $
      }
      return $.evolve({
        login: Login.Qr(result),
        status: 'Ready',
        error: '',
      })
    }
    return $.evolve({
      login:
        result._tag === 'Code' ? Login.Code(result) : Login.Password(result),
      status: 'Ready',
      error: '',
    })
  },
  FailedAuthenticate: ($, { error, sourceId }) => {
    const { model } = $
    return sourceId !== '' &&
      (!('id' in model.login) || model.login.id !== sourceId)
      ? $
      : $.evolve({
          status: 'Ready',
          error,
        })
  },
  SucceededRefresh: ($, { account, faces }) =>
    loadFiles(
      $.evolve({
        accounts: Array.map(current =>
          current.id === account.id ? account : current,
        ),
        status: 'Ready',
        faces: current =>
          faces === undefined ? current : mergeFaces(current, faces),
      }),
      account.id,
      avatarFiles(faces ?? []),
    ),
  LoadedHistory: ($, { id, lines, older, oldestId, complete }) => {
    const next = $.evolve({
      faces: current => {
        const paging = {
          older: complete === true ? ('Complete' as const) : ('Idle' as const),
        }
        const index = current.findIndex(face => face.id === id)
        if (index < 0) {
          return [
            ...current,
            {
              id,
              time: '',
              preview: '',
              unread: 0,
              receipt: 'none' as const,
              lines,
              oldestId,
              ...paging,
            },
          ]
        }
        return current.map(face => {
          if (face.id !== id) {
            return face
          }
          if (older !== true) {
            // Live messages that arrived while this page loaded, and are
            // newer than it, stay after it.
            const newest = Number(lines.at(-1)?.id ?? 0)
            const pageIds = new Set(lines.map(line => line.id))
            const arrived = face.lines.filter(
              line =>
                line.id !== undefined &&
                !pageIds.has(line.id) &&
                Number(line.id) > newest,
            )
            return {
              ...face,
              lines: [...lines, ...arrived],
              oldestId,
              ...paging,
            }
          }
          // An older page must move the cursor back. One that doesn't (an
          // empty page, or the same messages again) ends paging, so a client
          // that ignores `before` cannot make the thread request forever.
          const moved =
            oldestId !== undefined &&
            face.oldestId !== undefined &&
            Number(oldestId) < Number(face.oldestId)
          const known = new Set(face.lines.map(line => line.id))
          return {
            ...face,
            lines: moved
              ? [...lines.filter(line => !known.has(line.id)), ...face.lines]
              : face.lines,
            oldestId: moved ? oldestId : face.oldestId,
            older: moved && complete !== true ? 'Idle' : 'Complete',
          }
        })
      },
    })
    const withFiles = loadFiles(
      next,
      $.model.selectedAccountId,
      lineFiles(lines),
    )
    // Timers already running in Telegram (opened elsewhere) count down here.
    const running = lines.flatMap(line =>
      line.id !== undefined &&
      line.media?.destroyed !== true &&
      (line.media?.destruct?.left ?? 0) > 0 &&
      !(countdownKey(id, line.id) in $.model.countdowns)
        ? [
            StartCountdown.make({
              key: countdownKey(id, line.id),
              seconds: line.media?.destruct?.left ?? 0,
            }),
          ]
        : [],
    )
    const counting =
      running.length === 0 ? withFiles : withFiles.run(...running)
    return older === true ? counting : markOpenRead(counting, id, lines)
  },
  FailedOlderHistory: ($, { id }) =>
    $.evolve({
      faces: current =>
        current.map(face =>
          face.id === id ? { ...face, older: 'Idle' as const } : face,
        ),
    }),
  // Load the page before the oldest message once the top rows are on screen.
  ScrolledThread: ($, { id, first }) => {
    const { model } = $
    const face = model.faces.find(item => item.id === id)
    if (
      first > OLDER_THRESHOLD ||
      model.fixturePreview ||
      model.selectedAccountId === '' ||
      face === undefined ||
      face.oldestId === undefined ||
      (face.older ?? 'Idle') !== 'Idle'
    ) {
      return $
    }
    return $.evolve({
      faces: current =>
        current.map(item =>
          item.id === id ? { ...item, older: 'Loading' as const } : item,
        ),
    }).run(
      LoadHistory.make({
        accountId: model.selectedAccountId,
        chatId: id,
        before: face.oldestId,
      }),
    )
  },
  FailedRefresh: $ =>
    $.evolve({
      status: 'Ready',
      error: 'Could not load chats. Try refreshing again.',
    }),
  CompletedDisconnect: $ => $,
})
export const initialModel: Model = {
  login: Login.Editing(),
  phone: Redacted.make(''),
  countryIso: defaultCountryIso,
  countryOpen: false,
  authEntry: 'Qr',
  theme: 'Day',
  folder: 'All',
  passkeyNote: false,
  answer: Redacted.make(''),
  status: 'Ready',
  error: '',
  accounts: [],
  selectedAccountId: '',
  query: '',
  draft: '',
  maybeOpenChatId: Option.none(),
  menuOpen: false,
  moreOpen: false,
  headerMenuOpen: false,
  composerTool: 'Closed',
  recording: Option.none(),
  headerTool: 'Closed',
  autoDeleteOpen: false,
  autoDelete: 'Never',
  hiddenChatIds: [],
  mutedChatIds: [],
  faces: [],
  fixturePreview: false,
  starting: false,
  files: {},
  countdowns: {},
  now: 0,
  viewer: Option.none(),
  roundVideo: Option.none(),
  audio: Option.none(),
  transfers: {},
  presence: {},
  replacedIds: [],
}
const storedTheme = (): Model['theme'] => {
  try {
    return localStorage.getItem('crm-chat.theme') === 'Dark' ? 'Night' : 'Day'
  } catch {
    return 'Day'
  }
}

const showLogin = (model: Model): boolean =>
  model.login._tag !== 'Closed' || Array.isReadonlyArrayEmpty(model.accounts)

/**
 * The document event a shell's Back button sends (the Android app's,
 * MainActivity.kt). It is cancelable: the page cancels it when it closes
 * something, and otherwise the shell does its own Back.
 */
export const BACK_EVENT = 'crm:back'

/**
 * What Back does here: the message of the control that closes the topmost
 * thing open, as a tap on it would, or none when nothing is open.
 */
export const backMessage = (model: Model): Option.Option<Message> => {
  if (model.starting) {
    return Option.none()
  }
  if (showLogin(model)) {
    if (model.countryOpen) {
      return Option.some(Message.ClickedCountry())
    }
    // Back is the login card's Cancel, while the card shows it.
    return model.status !== 'Busy' &&
      (model.login._tag !== 'Editing' ||
        Array.isReadonlyArrayNonEmpty(model.accounts))
      ? Option.some(Message.ClickedCancel())
      : Option.none()
  }
  if (Option.isSome(model.viewer)) {
    return Option.some(Message.ClosedViewer())
  }
  if (model.autoDeleteOpen) {
    return Option.some(Message.ClickedAutoDelete())
  }
  if (model.headerMenuOpen) {
    return Option.some(Message.ClickedHeaderMenu())
  }
  if (model.moreOpen) {
    return Option.some(Message.ClickedMore())
  }
  if (model.menuOpen) {
    return Option.some(Message.ClickedMenu())
  }
  if (Option.isSome(model.recording)) {
    return Option.some(Message.ClickedCancelRecording())
  }
  if (model.composerTool === 'Emoji') {
    return Option.some(Message.ClickedEmoji())
  }
  if (model.headerTool === 'Search') {
    return Option.some(Message.ClickedHeaderSearch())
  }
  if (model.headerTool === 'Call') {
    return Option.some(Message.ClickedCall())
  }
  if (Option.isSome(model.maybeOpenChatId)) {
    return Option.some(Message.ClickedBack())
  }
  if (model.query !== '') {
    return Option.some(Message.UpdatedQuery({ value: '' }))
  }
  return Option.none()
}

const themeToggle = (model: Model, h: Html.H<Message>) =>
  h.button
    .class(
      'fixed right-4 top-4 z-70 flex h-10 w-10 items-center justify-center rounded-[999px] bg-tg-card text-[18px] text-tg-primary shadow-[0_1px_4px_rgba(0,0,0,0.18)]',
    )
    .attr(
      'aria-label',
      model.theme === 'Night' ? 'Switch to day theme' : 'Switch to night theme',
    )
    .on('click', Message.ClickedTheme())
    .children(model.theme === 'Night' ? '☀' : '☾')

export const view = (h: Html.H<Message>, model: Model) =>
  h.div
    .class(
      `app-wallpaper relative min-h-dvh ${model.theme === 'Night' ? 'theme-night' : 'theme-day'}`,
    )
    .children(
      !model.starting && showLogin(model) ? themeToggle(model, h) : null,
      model.error === ''
        ? null
        : h.p
            .attr('role', 'alert')
            .class(
              'absolute left-1/2 top-3 z-50 w-max max-w-[calc(100%-2rem)] -translate-x-1/2 rounded-xl bg-[#3a2428] px-4 py-2 text-center text-sm text-[#ffb4b4]',
            )
            .children(model.error),
      model.starting
        ? loadingShell(h)
        : showLogin(model)
          ? loginScreen(model, h)
          : chatShell(model, h),
      model.starting || showLogin(model) ? null : mediaViewer(model, h),
      // The player sits outside the thread, so playback survives scrolling.
      Option.match(model.audio, {
        onNone: () => null,
        onSome: audio =>
          h.div
            .key(`player:${audio.track.chatId}/${audio.track.messageId}`)
            .attr('hidden', '')
            .onMount(
              PlayAudio({
                src: playableUrl(
                  model.files[
                    fileKey(model.selectedAccountId, audio.track.fileId)
                  ],
                ),
                playing: audio.playing,
                seekAt: audio.seekAt,
                seekNonce: audio.seekNonce,
              }).pipe(Mount.map(state => Message.ReportedAudio(state))),
            ),
      }),
    )

// Save the draft once typing pauses this long, as Telegram does.
const DRAFT_PAUSE = '1500 millis'
// Restarts on every keystroke (its key is the text), so it fires only after
// a pause, and only while the composer differs from the saved draft.
const typingSubscription = (model: Model) =>
  model.fixturePreview ||
  model.selectedAccountId === '' ||
  Option.isNone(model.maybeOpenChatId) ||
  (model.draft.trim() === '' ? '' : model.draft) ===
    draftFor(model, model.maybeOpenChatId.value)
    ? []
    : [
        Subscription.make(
          'draft',
          `${model.maybeOpenChatId.value}\u0000${model.draft}`,
          () =>
            Stream.fromEffect(
              Effect.sleep(DRAFT_PAUSE).pipe(Effect.as(Message.PausedTyping())),
            ),
        ),
      ]

// After a failed poll (the account logged out, TDLib restarting), wait this
// long before polling again.
const LIVE_RETRY = '3 seconds'
/**
 * One long poll per logged-in account. Each poll waits in Rust until
 * Telegram has news, so a new message shows up as soon as it arrives.
 */
const liveSubscriptions = (model: Model) =>
  model.fixturePreview
    ? []
    : model.accounts.map(account =>
        Subscription.make('live', account.id, accountId =>
          Stream.fromEffectRepeat(
            Effect.tryPromise(() => liveUpdates(accountId)).pipe(
              Effect.map(events => Message.ReceivedLive({ accountId, events })),
              Effect.catch(() =>
                Effect.sleep(LIVE_RETRY).pipe(
                  Effect.as(Message.ReceivedLive({ accountId, events: [] })),
                ),
              ),
            ),
          ),
        ),
      )

/** A clock tick each second while a self-destruct countdown runs. */
const tickSubscription = (model: Model) =>
  Object.keys(model.countdowns).length === 0
    ? []
    : [
        Subscription.make('tick', 'countdown', () =>
          Stream.fromEffectSchedule(
            Effect.sync(() => Message.Ticked({ now: Date.now() })),
            Schedule.spaced('1 second'),
          ),
        ),
      ]

export const subscriptions = ({ model }: { readonly model: Model }) => {
  const id =
    model.fixturePreview ||
    (model.login._tag !== 'Qr' &&
      model.login._tag !== 'Code' &&
      model.login._tag !== 'Password')
      ? ''
      : model.login.id
  const typing = [
    ...typingSubscription(model),
    ...liveSubscriptions(model),
    ...tickSubscription(model),
    // Only while something can close: otherwise the event stays
    // uncancelled and the shell does its own Back.
    ...Option.match(backMessage(model), {
      onNone: () => [],
      onSome: message => [
        HtmlSubscription.onCustomEvent(BACK_EVENT, message, {
          preventDefault: true,
        }),
      ],
    }),
    ...(Option.isSome(model.viewer)
      ? [
          HtmlSubscription.shortcuts([
            {
              key: 'Escape',
              message: Message.ClosedViewer(),
              whileTyping: true,
            },
            { key: 'ArrowLeft', message: Message.SteppedViewer({ step: -1 }) },
            { key: 'ArrowRight', message: Message.SteppedViewer({ step: 1 }) },
          ]),
        ]
      : []),
  ]
  if (id === '') {
    return typing
  }
  return [
    ...typing,
    Subscription.make('qr', id, loginId =>
      Stream.fromEffectSchedule(
        Effect.sleep('200 millis').pipe(
          Effect.andThen(Effect.tryPromise(() => pollAccount(loginId))),
          Effect.map(result =>
            Message.SucceededAuthenticate({ result, sourceId: loginId }),
          ),
          Effect.catch(error =>
            Effect.succeed(
              Message.FailedAuthenticate({
                error: loginError(error.cause),
                sourceId: loginId,
              }),
            ),
          ),
        ),
        Schedule.spaced('200 millis'),
      ),
    ),
  ]
}

export const App = AppDef.make({
  init: $ =>
    $.set(
      UiStruct.evolve(initialModel, {
        theme: () => storedTheme(),
        starting: () => true,
        status: () => 'Busy' as const,
      }),
    ).run(Restore.make()),
  update,
  view,
  subscriptions,
})
