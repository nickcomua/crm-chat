import * as Array from 'effect/Array'
import * as Effect from 'effect/Effect'
import * as Option from 'effect/Option'
import * as Redacted from 'effect/Redacted'
import * as Schedule from 'effect/Schedule'
import * as Schema from 'effect/Schema'
import * as Stream from 'effect/Stream'
import { SecureRandom } from 'effect/crypto'
import { Command, type Component, Subscription, UiStruct } from 'effect/ui'
import { Html } from 'effect/ui/html'

import * as BrowserCrypto from '@effect/platform-browser/BrowserCrypto'

import { readAppCredentials } from './appCredentials'
import { StoredFace, clockTime } from './chatFace'
import { countryByIso, defaultCountryIso, dialFor } from './countries'
import { Login } from './login'
import { loginScreen } from './loginView'
import { Message, RuntimeCredentials, Secret } from './message'
import { chatShell, loadingShell } from './shellView'
import {
  Account,
  accountFaces,
  beginLogin,
  desktopFailure,
  loadAccount,
  loadMessages,
  pollAccount,
  removeConnection,
  restoreAccounts,
  submitCode,
  submitPassword,
} from './telegram'

export { Message }

export const Model = Schema.Struct({
  login: Login,
  appCredentials: Schema.Literals(['Manual', 'Supplied']),
  apiId: Schema.String,
  apiHash: Secret,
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
  composerTool: Schema.Literals(['Closed', 'Emoji', 'Attach', 'Voice', 'Send']),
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
})
export type Model = typeof Model.Type

const loginError = desktopFailure
// Rows from the top of a thread at which the next older page loads.
const OLDER_THRESHOLD = 5
export const LoadAppCredentials = Command.make('LoadAppCredentials', {}, () =>
  Effect.tryPromise(() => readAppCredentials()).pipe(
    Effect.map(credentials =>
      Message.CompletedLoadAppCredentials({
        credentials:
          credentials === undefined
            ? RuntimeCredentials.Absent()
            : RuntimeCredentials.Present({
                apiId: credentials.apiId,
                apiHash: Redacted.make(credentials.apiHash),
              }),
      }),
    ),
    Effect.catch(() =>
      Effect.succeed(
        Message.CompletedLoadAppCredentials({
          credentials: RuntimeCredentials.Absent(),
        }),
      ),
    ),
  ),
)
export const BeginLogin = Command.make(
  'BeginLogin',
  {
    args: {
      apiId: Schema.String,
      apiHash: Secret,
      phone: Secret,
      qr: Schema.Boolean,
    },
  },
  ({ apiId, apiHash, phone, qr }) =>
    Effect.gen(function* () {
      const random = yield* SecureRandom.SecureRandom
      const id = yield* random.uuidV4()
      return yield* Effect.tryPromise(() =>
        beginLogin(
          id,
          Number(apiId),
          Redacted.value(apiHash),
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
export const Restore = Command.make(
  'Restore',
  {
    args: { apiId: Schema.String, apiHash: Secret },
  },
  ({ apiId, apiHash }) =>
    Effect.tryPromise(async () => {
      const accounts = await restoreAccounts(
        Number(apiId),
        Redacted.value(apiHash),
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
          // Messages without text are not shown, but still move the cursor.
          oldestId: messages[0]?.id,
          complete: messages.length === 0,
          lines: messages.flatMap(message =>
            message.text === ''
              ? []
              : [
                  {
                    id: message.id,
                    date: message.date,
                    text: message.text,
                    mine: message.outgoing,
                    time: clockTime(message.date),
                  },
                ],
          ),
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
  if (
    !/^[1-9]\d*$/.test(model.apiId) ||
    !/^[a-f\d]{32}$/i.test(Redacted.value(model.apiHash))
  ) {
    return $.evolve({
      error: 'Enter a valid Telegram API ID and 32 character API hash.',
    })
  }
  return $.evolve({ status: 'Busy', error: '' }).run(
    BeginLogin.make({
      apiId: model.apiId,
      apiHash: model.apiHash,
      phone: phoneForLogin(model),
      qr,
    }),
  )
}
export const AppDef = Html.component({
  name: 'App',
  model: Model,
  message: Message,
})
export const update = AppDef.update({
  UpdatedApiId: ($, { value }) => $.evolve({ apiId: value }),
  UpdatedApiHash: ($, { value }) => $.evolve({ apiHash: value }),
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
    $.evolve({
      folder,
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
    if (model.fixturePreview || model.appCredentials !== 'Supplied') {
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
    $.evolve({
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
  ClickedChat: ($, { id }) => {
    const { model } = $
    const face = model.faces.find(item => item.id === id)
    const known = face !== undefined && face.lines.length > 0
    const next = $.evolve({
      maybeOpenChatId: Option.some(id),
      draft: '',
      ...closedMenus,
    })
    return model.fixturePreview || model.selectedAccountId === '' || known
      ? next
      : next.run(
          LoadHistory.make({
            accountId: model.selectedAccountId,
            chatId: id,
          }),
        )
  },
  ClickedBack: $ =>
    $.evolve({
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
  ClickedAttach: $ =>
    $.evolve({
      composerTool: tool => (tool === 'Attach' ? 'Closed' : 'Attach'),
    }),
  ClickedVoice: $ =>
    $.evolve({
      composerTool: tool => (tool === 'Voice' ? 'Closed' : 'Voice'),
    }),
  ClickedSend: $ =>
    $.evolve({
      composerTool: tool => (tool === 'Send' ? 'Closed' : 'Send'),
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
  CompletedLoadAppCredentials: ($, { credentials }) =>
    $.model.status === 'Busy' || credentials._tag === 'Absent'
      ? $.evolve({ starting: false })
      : $.evolve({
          appCredentials: 'Supplied',
          apiId: credentials.apiId,
          apiHash: credentials.apiHash,
          status: 'Busy',
        }).run(
          Restore.make({
            apiId: credentials.apiId,
            apiHash: credentials.apiHash,
          }),
        ),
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
      })
    }
    if (
      first === undefined &&
      model.login._tag === 'Editing' &&
      model.authEntry === 'Qr' &&
      !model.fixturePreview &&
      model.appCredentials === 'Supplied' &&
      /^[1-9]\d*$/.test(model.apiId) &&
      /^[a-f\d]{32}$/i.test(Redacted.value(model.apiHash))
    ) {
      return $.evolve({ starting: false, status: 'Busy', error: '' }).run(
        BeginLogin.make({
          apiId: model.apiId,
          apiHash: model.apiHash,
          phone: phoneForLogin(model),
          qr: true,
        }),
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
    $.evolve({
      accounts: Array.map(current =>
        current.id === account.id ? account : current,
      ),
      status: 'Ready',
      faces: current =>
        faces === undefined ? current : mergeFaces(current, faces),
    }),
  LoadedHistory: ($, { id, lines, older, oldestId, complete }) =>
    $.evolve({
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
            return { ...face, lines, oldestId, ...paging }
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
    }),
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
  appCredentials: 'Manual',
  apiId: '',
  apiHash: Redacted.make(''),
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
  headerTool: 'Closed',
  autoDeleteOpen: false,
  autoDelete: 'Never',
  hiddenChatIds: [],
  mutedChatIds: [],
  faces: [],
  fixturePreview: false,
  starting: false,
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

const themeToggle = (model: Model, h: Html.H<Message>) =>
  h.button
    .class('tg-theme-toggle')
    .attr(
      'aria-label',
      model.theme === 'Night' ? 'Switch to day theme' : 'Switch to night theme',
    )
    .on('click', Message.ClickedTheme())
    .children(model.theme === 'Night' ? '☀' : '☾')

export const view = (h: Html.H<Message>, model: Model) =>
  h.div
    .class(
      `app-wallpaper relative min-h-screen ${model.theme === 'Night' ? 'theme-night' : 'theme-day'}`,
    )
    .children(
      !model.starting && showLogin(model) ? themeToggle(model, h) : null,
      model.error === ''
        ? null
        : h.p
            .attr('role', 'alert')
            .class(
              'absolute left-1/2 top-3 z-50 -translate-x-1/2 rounded-xl bg-[#3a2428] px-4 py-2 text-sm text-[#ffb4b4]',
            )
            .children(model.error),
      model.starting
        ? loadingShell(h)
        : showLogin(model)
          ? loginScreen(model, h)
          : chatShell(model, h),
    )

export const subscriptions = ({ model }: { readonly model: Model }) => {
  const id =
    model.fixturePreview ||
    (model.login._tag !== 'Qr' &&
      model.login._tag !== 'Code' &&
      model.login._tag !== 'Password')
      ? ''
      : model.login.id
  if (id === '') {
    return []
  }
  return [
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
      }),
    ).run(LoadAppCredentials.make()),
  update,
  view,
  subscriptions,
})
