/**
 * What another app shares into this one goes to a chat the person picks, and
 * stays unsent there until they send it; or to several they tick, with the
 * button that says so. Shared from Android's share sheet (ShareIn.kt), or
 * given to the desktop app as files. Also a chat's own icon on the phone's
 * home screen (Shortcuts.kt).
 */
import * as Effect from 'effect/Effect'
import * as Option from 'effect/Option'
import * as Schema from 'effect/Schema'
import * as Stream from 'effect/Stream'
import { Command, type Component, Subscription } from 'effect/ui'
import type { Html } from 'effect/ui/html'

import { withoutPage } from './addressBookState'
import { fileKey, markFor, tintFor } from './chatFace'
import { pickList, pickSearch, pickable } from './chatPick'
import { contactNameOf } from './contactBook'
import { SendContact, chosenContact } from './contactsView'
import { DIALOG, closeButton } from './dialogParts'
import type { Chat } from './generated/core'
import { plusIcon } from './icons'
import {
  app,
  failedCount,
  filesLine,
  filesRead,
  incomingOf,
  incomingProgress,
  isReading,
  readAgain,
  readOn,
} from './incoming'
import type { Incoming } from './incomingSchema'
import type { Model } from './main'
import { Message } from './message'
import {
  accountOfChat,
  canInChat,
  featureOfFile,
  markupOf,
  networkOfChat,
} from './networks'
import { panelHint } from './panelParts'
import type { Contact } from './places'
import { SendLocation, pickedLocation } from './placesView'
import { navRow } from './settingsParts'
import { ShareAbout, type Shared } from './shareInSchema'
import { contactOf, placeOf, wordsOf } from './sharedText'
import { inApp, invoke } from './telegram'
import { inAndroidApp } from './telegramApp'
import { opensTopics } from './topics'
import { t, tCount } from './words'
import { closedChat, rightOfFile, takes } from './writing'

type H = Html.H<Message>
type Step = Component.Step<Model, Message, never>
type Of<T extends Message['_tag']> = Extract<Message, { readonly _tag: T }>

/** As many files as one share brings, as in ShareRules.kt and opened.rs. */
const MOST_FILES = 30

/** The app has something shared for the page (MainActivity.kt). */
export const SHARED_EVENT = 'crm:shared'

const takeAndroid = (done: string | undefined): Option.Option<ShareAbout> => {
  if (done !== undefined) {
    app('doneIncoming', done)
  }
  return Schema.decodeUnknownOption(Schema.fromJsonString(ShareAbout))(
    app('takeShared'),
  )
}

/** The files the desktop app was started with; a browser has none. */
const takeOpened = async (
  done: string | undefined,
): Promise<Option.Option<ShareAbout>> =>
  inApp()
    ? Schema.decodeUnknownOption(ShareAbout)(
        await invoke('opened_files', { done: done ?? null }).catch(
          () => undefined,
        ),
      )
    : Option.none()

/** Takes what is shared; `done`: the share the page is done with. */
export const TakeShared = Command.make(
  'TakeShared',
  { args: { done: Schema.optional(Schema.String) } },
  ({ done }) =>
    Effect.promise(async () =>
      Option.match(
        inAndroidApp() ? takeAndroid(done) : await takeOpened(done),
        {
          onNone: () => Message.CompletedQuietly(),
          onSome: about => Message.GotShared({ about }),
        },
      ),
    ),
)

/** Reads the contact a shared .vcf file is. */
export const ReadSharedCard = Command.make(
  'ReadSharedCard',
  { args: { id: Schema.String, file: Schema.instanceOf(File) } },
  ({ id, file }) =>
    Effect.promise(async () =>
      Message.ReadSharedCard({
        id,
        contact: Option.fromNullishOr(
          contactOf(await file.text().catch(() => '')),
        ),
      }),
    ),
)

const ICON = 192

/** A round PNG with what `draw` puts there; "" when it cannot be drawn. */
const rounded = async (
  draw: (pen: CanvasRenderingContext2D) => void | Promise<void>,
): Promise<string> => {
  try {
    const canvas = document.createElement('canvas')
    canvas.width = ICON
    canvas.height = ICON
    const pen = canvas.getContext('2d')
    if (pen === null) {
      return ''
    }
    pen.arc(ICON / 2, ICON / 2, ICON / 2, 0, 2 * Math.PI)
    pen.clip()
    await draw(pen)
    return canvas.toDataURL('image/png')
  } catch {
    return ''
  }
}

/** A chat's photo as a round PNG; "" when it cannot be drawn. */
export const roundPicture = async (url: string): Promise<string> =>
  url === ''
    ? ''
    : rounded(async pen => {
        const picture = new Image()
        picture.src = url
        await picture.decode()
        pen.drawImage(picture, 0, 0, ICON, ICON)
      })

/** What the chat list shows of a chat without a photo, as a round PNG. */
export const roundLetter = (title: string, kind: Chat['kind']) =>
  rounded(pen => {
    // The colour is the style's (styles.css), by its name there.
    pen.fillStyle = getComputedStyle(document.documentElement)
      .getPropertyValue(`--${tintFor(kind).replace('bg-', '')}`)
      .trim()
    pen.fillRect(0, 0, ICON, ICON)
    pen.fillStyle = 'white'
    pen.font = `500 ${ICON * 0.42}px sans-serif`
    pen.textAlign = 'center'
    pen.textBaseline = 'middle'
    pen.fillText(markFor(title), ICON / 2, ICON / 2)
  })

const AddShortcut = Command.make(
  'AddShortcut',
  {
    args: {
      chatId: Schema.String,
      title: Schema.String,
      photo: Schema.String,
    },
  },
  ({ chatId, title, photo }) =>
    Effect.promise(async () => {
      return app('addShortcut', chatId, title, await roundPicture(photo)) ===
        true
        ? Message.CompletedQuietly()
        : Message.FailedAction({
            error: t('This home screen takes no icons from apps'),
          })
    }),
)

/** What sharing needs of main.ts. */
export type ShareSteps = {
  readonly openChat: ($: Step, chatId: string) => Step
  readonly previewFiles: ($: Step, files: ReadonlyArray<File>) => Step
  readonly sendText: ($: Step, chatId: string, text: string) => Step
  readonly sendFiles: (
    $: Step,
    chatId: string,
    files: ReadonlyArray<File>,
    caption: string,
  ) => Step
}

const evolveShared = ($: Step, change: (shared: Shared) => Shared): Step =>
  $.evolve({ shared: shared => Option.map(shared, change) })

/** The page is done with this share; one that waited behind it comes. */
const finish = ($: Step, { about }: Shared): Step =>
  $.evolve({ shared: Option.none() }).run(TakeShared.make({ done: about.id }))

/** The one file that may be a contact. */
const cardOf = ({ about, incoming }: Shared): File | undefined => {
  const [only] = filesRead(incoming)
  return about.files.length === 1 &&
    only !== undefined &&
    // A file of many contacts is no card, whatever is in it.
    only.size < 1_000_000 &&
    (/vcard/iu.test(only.type) || /\.vcf$/iu.test(only.name))
    ? only
    : undefined
}

/** What goes: the files read, without a link's picture nobody wants. */
const filesGoing = ({
  about,
  incoming,
  withPicture,
  contact,
}: Shared): ReadonlyArray<File> => {
  if (Option.isSome(contact)) {
    return []
  }
  const wanted =
    about.picture && !withPicture ? incoming.files.slice(0, -1) : incoming.files
  return wanted.filter(file => file instanceof File)
}

/** Whether a file that matters could not be read. */
const failures = (shared: Shared): number =>
  shared.about.refused +
  // A link's picture that does not come is not missed.
  (shared.about.picture ? 0 : failedCount(shared.incoming))

const isEmpty = (shared: Shared): boolean =>
  !isReading(shared.incoming) &&
  filesGoing(shared).length === 0 &&
  Option.isNone(shared.contact) &&
  shared.about.text === '' &&
  shared.about.html === ''

const wordsFor = (model: Model, { about }: Shared, chatId: string): string =>
  wordsOf(about, markupOf(networkOfChat(model, chatId), model.reportedFeatures))

/** The contact as a message of its own; none where the chat's network has no
 *  such message and the share says it as text too. */
const goesAsContact = (
  model: Model,
  { contact, plain }: Shared,
  chatId: string,
): Contact | undefined =>
  plain === undefined || canInChat(model, chatId, 'contacts')
    ? Option.getOrUndefined(contact)
    : undefined

/** The words of the share: all of it where the contact cannot go. */
const plainOr = (model: Model, shared: Shared, chatId: string): string =>
  shared.plain !== undefined &&
  goesAsContact(model, shared, chatId) === undefined
    ? shared.plain
    : wordsFor(model, shared, chatId)

/** Opens the chat with the share in it, unsent. */
const open = ($: Step, shared: Shared, chatId: string, steps: ShareSteps) => {
  const opened = steps.openChat(
    finish(
      $.evolve({
        settingsOpen: false,
        accountPanel: Option.none(),
        addressBook: withoutPage,
      }),
      shared,
    ),
    chatId,
  )
  const asContact = goesAsContact(opened.model, shared, chatId)
  if (asContact !== undefined && shared.about.text === '') {
    return chosenContact(opened, chatId, asContact)
  }
  const place = placeOf(shared.about.text)
  if (place !== undefined) {
    return pickedLocation(opened, chatId, place)
  }
  const words = plainOr(opened.model, shared, chatId)
  // What was being written there stays, above what was shared.
  const written =
    words === ''
      ? opened
      : opened.evolve({
          draft: draft => (draft.trim() === '' ? words : `${draft}\n${words}`),
        })
  return asContact === undefined
    ? steps.previewFiles(written, filesGoing(shared))
    : chosenContact(written, chatId, asContact)
}

/** Whether the chat takes these files, as far as is known before it is open. */
const takesFiles = (
  model: Model,
  chatId: string,
  files: ReadonlyArray<File>,
): boolean =>
  files.every(
    file =>
      takes(model, chatId, rightOfFile(file)) &&
      canInChat(model, chatId, featureOfFile(file)),
  )

/** Sends it to each chat picked, the comment with it. */
const sendTo = (
  $: Step,
  shared: Shared,
  chatIds: ReadonlyArray<string>,
  steps: ShareSteps,
): Step => {
  const files = filesGoing(shared)
  const comment = shared.comment.trim()
  const place = placeOf(shared.about.text)
  const [able, unable] = [true, false].map(want =>
    chatIds.filter(chatId => takesFiles($.model, chatId, files) === want),
  )
  const sent = (able ?? []).reduce(
    (step, chatId) => {
      const args = {
        accountId:
          accountOfChat(step.model.accounts, chatId)?.id ??
          step.model.selectedAccountId,
        chatId,
      }
      const contact = goesAsContact(step.model, shared, chatId)
      if (contact !== undefined || place !== undefined) {
        const beside = [comment, contact === undefined ? '' : shared.about.text]
          .filter(text => text !== '')
          .join('\n')
        const said = beside === '' ? step : steps.sendText(step, chatId, beside)
        return step.model.fixturePreview
          ? said
          : contact !== undefined
            ? said.run(SendContact.make({ ...args, contact }))
            : place === undefined
              ? said
              : said.run(SendLocation.make({ ...args, ...place }))
      }
      const words = [comment, plainOr(step.model, shared, chatId)]
        .filter(text => text !== '')
        .join('\n')
      return files.length > 0
        ? steps.sendFiles(step, chatId, files, words)
        : steps.sendText(step, chatId, words)
    },
    finish($, shared),
  )
  const titles = (unable ?? []).map(
    chatId =>
      accountOfChat($.model.accounts, chatId)?.chats.find(
        ({ id }) => id === chatId,
      )?.title ?? '',
  )
  return sent.evolve({
    notice:
      titles.length === 0
        ? t('Sending to {chats}', { chats: chatsLine(able?.length ?? 0) })
        : t('Not sent to {chats}: such files are not taken there', {
            chats: titles.join(', '),
          }),
  })
}

const chatsLine = (count: number) =>
  tCount(count, '{count} chat', '{count} chats')

/** Goes on with a share: reads on in its files, or, when all are there, does
 *  with it what the person chose meanwhile. */
const goOn = ($: Step, steps: ShareSteps): Step => {
  const shared = Option.getOrUndefined($.model.shared)
  if (shared === undefined) {
    return $
  }
  const going = Option.getOrUndefined(shared.going)
  const waits =
    isReading(shared.incoming) &&
    // Nobody waits for a picture that does not go.
    !(shared.about.picture && !shared.withPicture)
  if (going === undefined || waits) {
    return $
  }
  // What is missing is said first; the next choice sends the rest.
  if (failedCount(shared.incoming) > 0 && failures(shared) > 0) {
    return evolveShared($, current => ({ ...current, going: Option.none() }))
  }
  return take($, shared, going, steps)
}

const take = (
  $: Step,
  shared: Shared,
  going: { readonly chatIds: ReadonlyArray<string>; readonly send: boolean },
  steps: ShareSteps,
): Step => {
  const [first] = going.chatIds
  return going.send
    ? sendTo($, shared, going.chatIds, steps)
    : first === undefined
      ? $
      : open($, shared, first, steps)
}

/** The person chose where it goes: now, or once its files are read. */
const choose = (
  $: Step,
  going: { readonly chatIds: ReadonlyArray<string>; readonly send: boolean },
  steps: ShareSteps,
): Step => {
  const shared = Option.getOrUndefined($.model.shared)
  if (shared === undefined || going.chatIds.length === 0 || isEmpty(shared)) {
    return $
  }
  return isReading(shared.incoming)
    ? goOn(
        evolveShared($, current => ({ ...current, going: Option.some(going) })),
        steps,
      )
    : take($, shared, going, steps)
}

/** Another look at a file of the share brought something. */
export const sharedCameIn = (
  $: Step,
  incoming: Incoming,
  steps: ShareSteps,
): Step => {
  const next = evolveShared($, shared => ({ ...shared, incoming }))
  if (isReading(incoming)) {
    return next.run(...readOn(incoming))
  }
  const shared = Option.getOrUndefined(next.model.shared)
  const card = shared === undefined ? undefined : cardOf(shared)
  return card === undefined
    ? goOn(next, steps)
    : next.run(ReadSharedCard.make({ id: incoming.id, file: card }))
}

/** A contact card of the person's own goes to a chat, picked like any share;
 *  `plain` is all of it as text. */
export const sendCard = (
  $: Step,
  card: { readonly contact?: Contact; readonly text: string },
  plain: string,
): Step => {
  const id = 'my-card'
  return $.evolve({
    shared: Option.some({
      about: {
        id,
        text: card.text,
        html: '',
        title: '',
        chat: '',
        picture: false,
        over: 0,
        refused: 0,
        files: [],
      },
      incoming: incomingOf(id, []),
      contact: Option.fromNullishOr(card.contact),
      plain,
      query: '',
      picked: [],
      comment: '',
      withPicture: false,
      going: Option.none(),
    }),
  })
}

export const shareInUpdates = (steps: ShareSteps) => ({
  SharedIn: ($: Step): Step => $.run(TakeShared.make({})),
  GotShared: ($: Step, { about }: Of<'GotShared'>): Step => {
    // The one on the page already; a newer one goes before it, and the app
    // gives this one again after that.
    if (Option.exists($.model.shared, shared => shared.about.id === about.id)) {
      return $
    }
    const incoming = incomingOf(about.id, about.files)
    const direct = sharedChats($.model, '').some(
      ({ chat }) => chat.id === about.chat,
    )
    return goOn(
      $.evolve({
        shared: Option.some({
          about,
          incoming,
          contact: Option.none(),
          query: '',
          picked: [],
          comment: '',
          withPicture: false,
          going: direct
            ? Option.some({ chatIds: [about.chat], send: false })
            : Option.none(),
        }),
      }).run(...readOn(incoming)),
      steps,
    )
  },
  // Files dropped or pasted with no chat open: they are here already.
  DroppedFiles: ($: Step, { files }: Of<'DroppedFiles'>): Step => {
    const taken = files.slice(0, MOST_FILES)
    const id = 'dropped'
    const about = taken.map(({ name, type, size }) => ({
      name,
      mime: type,
      size,
    }))
    return taken.length === 0 || Option.isSome($.model.shared)
      ? $
      : sharedCameIn(
          $.evolve({
            shared: Option.some({
              about: {
                id,
                text: '',
                html: '',
                title: '',
                chat: '',
                picture: false,
                over: files.length - taken.length,
                refused: 0,
                files: about,
              },
              incoming: { ...incomingOf(id, about), files: taken },
              contact: Option.none(),
              query: '',
              picked: [],
              comment: '',
              withPicture: false,
              going: Option.none(),
            }),
          }),
          { ...incomingOf(id, about), files: taken },
          steps,
        )
  },
  ReadSharedCard: ($: Step, { id, contact }: Of<'ReadSharedCard'>): Step =>
    Option.exists($.model.shared, ({ about }) => about.id === id)
      ? goOn(
          evolveShared($, shared => ({ ...shared, contact })),
          steps,
        )
      : $,
  UpdatedSharedQuery: ($: Step, { value }: Of<'UpdatedSharedQuery'>): Step =>
    evolveShared($, shared => ({ ...shared, query: value })),
  UpdatedSharedComment: (
    $: Step,
    { value }: Of<'UpdatedSharedComment'>,
  ): Step => evolveShared($, shared => ({ ...shared, comment: value })),
  ToggledSharedPicture: ($: Step): Step =>
    evolveShared($, shared => ({
      ...shared,
      withPicture: !shared.withPicture,
    })),
  ToggledSharedChat: ($: Step, { chatId }: Of<'ToggledSharedChat'>): Step =>
    evolveShared($, shared => ({
      ...shared,
      picked: shared.picked.includes(chatId)
        ? shared.picked.filter(id => id !== chatId)
        : [...shared.picked, chatId],
    })),
  ChoseSharedChat: ($: Step, { chatId }: Of<'ChoseSharedChat'>): Step =>
    choose($, { chatIds: [chatId], send: false }, steps),
  ClickedSendShared: ($: Step): Step =>
    choose(
      $,
      {
        chatIds: Option.match($.model.shared, {
          onNone: () => [],
          onSome: ({ picked }) => picked,
        }),
        send: true,
      },
      steps,
    ),
  ClickedReadSharedAgain: ($: Step): Step => {
    const next = evolveShared($, shared => ({
      ...shared,
      incoming: readAgain(shared.incoming),
    }))
    return next.run(
      ...Option.match(next.model.shared, {
        onNone: () => [],
        onSome: ({ incoming }) => readOn(incoming),
      }),
    )
  },
  ClosedShared: ($: Step): Step =>
    Option.match($.model.shared, {
      onNone: () => $,
      onSome: shared => finish($, shared),
    }),
  ClickedAddShortcut: ($: Step, { chatId }: Of<'ClickedAddShortcut'>): Step => {
    const account = accountOfChat($.model.accounts, chatId)
    const chat = account?.chats.find(({ id }) => id === chatId)
    if (account === undefined || chat === undefined) {
      return $
    }
    const photo = $.model.faces.find(({ id }) => id === chatId)?.photo
    const file =
      photo === undefined
        ? undefined
        : $.model.files[fileKey(account.id, photo)]
    return $.run(
      AddShortcut.make({
        chatId,
        title: contactNameOf($.model, chatId) ?? chat.title,
        photo: file ?? '',
      }),
    )
  },
})

/** Whether a share can go to the chat: it can be written to, and is not a
 *  forum, which takes messages only in one of its topics. */
export const takesShare = (model: Model, chat: Chat): boolean =>
  !opensTopics(model, chat.id) && closedChat(model, chat.id) === undefined

export const sharedChats = (model: Model, query: string) =>
  pickable(model, query, chat => takesShare(model, chat))

/** Asks the app for what was shared once there are chats to share to: at the
 *  start, and after the first login. */
export const shareInSubscriptions = (ready: boolean, model: Model) =>
  ready && model.inApp && !model.fixturePreview
    ? [
        Subscription.make('share-waits', 'start', () =>
          Stream.succeed(Message.SharedIn()),
        ),
      ]
    : []

const said = (contact: Contact): string =>
  [contact.name, ...(contact.phones ?? [])].filter(one => one !== '').join(', ')

/** What is shared, in short, over the list. */
const sharedLines = (shared: Shared, h: H) => {
  const { about, incoming } = shared
  const picture = about.picture ? incoming.files.at(-1) : undefined
  const words = wordsOf(about, 'plain')
  const line = Option.match(shared.contact, {
    onNone: () => words,
    onSome: contact =>
      [said(contact), words].filter(text => text !== '').join('\n'),
  })
  const failed = failures(shared)
  const wanted = Math.max(0, about.files.length - Number(about.picture))
  return h.div
    .key('what')
    .class('flex shrink-0 flex-col gap-1 px-4 text-[14px]')
    .children(
      line === ''
        ? null
        : h.p
            .key('words')
            .class(
              'tg-shared-words m-0 line-clamp-3 break-words whitespace-pre-line text-tg-muted',
            )
            .children(line),
      wanted > 0 || shared.withPicture
        ? h.div.key('progress').children(incomingProgress(incoming, h))
        : null,
      picture instanceof File
        ? h.label
            .key('picture')
            .class('flex cursor-pointer items-center gap-2 py-0.5')
            .children(
              h.input
                .attrs({ type: 'checkbox' })
                .class('size-[1.1rem] accent-[var(--tg-primary)]')
                .prop('checked', shared.withPicture)
                .on('change', Message.ToggledSharedPicture()),
              t('Send its picture too'),
            )
        : null,
      about.over > 0
        ? panelHint(
            t('Only the first {files} are taken; {over} more were shared.', {
              files: filesLine(wanted),
              over: about.over,
            }),
            h,
          )
        : null,
      failed > 0 && !isReading(incoming)
        ? h.div
            .key('failed')
            .class('flex items-center gap-2 text-tg-danger')
            .attr('role', 'alert')
            .children(
              h.span
                .class('min-w-0 flex-1')
                .children(
                  t('{files} could not be read.', { files: filesLine(failed) }),
                ),
              failedCount(incoming) > 0
                ? h.button
                    .class(`${DIALOG.button} shrink-0`)
                    .attrs({ type: 'button' })
                    .on('click', Message.ClickedReadSharedAgain())
                    .children(t('Try again'))
                : null,
            )
        : null,
    )
}

export const sharedDialog = (model: Model, h: H) => {
  const shared = Option.getOrUndefined(model.shared)
  if (shared === undefined) {
    return null
  }
  const { about, picked } = shared
  const files = about.files.length - Number(about.picture)
  const going = Option.isSome(shared.going)
  return h.div.class(DIALOG.backdrop).children(
    h.div
      .class(DIALOG.list)
      .attrs({
        role: 'dialog',
        'aria-modal': 'true',
        'aria-label': t('Send what was shared to'),
      })
      .children(
        h.div
          .class(DIALOG.listHead)
          .children(
            h.h2
              .class(DIALOG.title)
              .children(
                Option.isSome(shared.contact)
                  ? t('Send a contact to…')
                  : files > 0
                    ? t('Send {files} to…', { files: filesLine(files) })
                    : t('Send to…'),
              ),
            closeButton(t('Close'), Message.ClosedShared(), h),
          ),
        sharedLines(shared, h),
        ...(going || isEmpty(shared)
          ? [h.div.key('end').class('h-4 shrink-0')]
          : [
              pickSearch(
                shared.query,
                t('Search chats to send to'),
                value => Message.UpdatedSharedQuery({ value }),
                h,
              ),
              pickList(
                model,
                sharedChats(model, shared.query),
                {
                  picked,
                  choose: {
                    label: chat => t('Send to {chat}', { chat }),
                    message: chatId => Message.ChoseSharedChat({ chatId }),
                  },
                  toggle: chatId => Message.ToggledSharedChat({ chatId }),
                },
                h,
              ),
              picked.length === 0
                ? null
                : h.div
                    .key('send')
                    .class(
                      'flex shrink-0 flex-col gap-2 border-t border-tg-border p-2',
                    )
                    .children(
                      h.input
                        .class(
                          'rounded-tg-field-lg border-2 border-transparent bg-tg-hover px-3 py-[0.4rem] text-[15px] text-tg-text outline-none placeholder:text-tg-muted focus:border-tg-primary pointer-coarse:text-[16px]',
                        )
                        .attrs({
                          type: 'text',
                          placeholder: t('Add a comment'),
                          'aria-label': t('Comment'),
                        })
                        .value(shared.comment)
                        .on('input', ({ value }) =>
                          Message.UpdatedSharedComment({ value }),
                        ),
                      h.button
                        .class(
                          'w-full cursor-pointer rounded-tg-button-lg border-0 bg-tg-primary px-4 py-2.5 text-[15px] font-semibold text-tg-primary-text',
                        )
                        .attrs({ type: 'button' })
                        .on('click', Message.ClickedSendShared())
                        .children(
                          t('Send to {chats}', {
                            chats: chatsLine(picked.length),
                          }),
                        ),
                    ),
            ]),
      ),
  )
}

/** The profile's way to a home-screen icon, in the Android app. */
export const shortcutButton = (model: Model, chatId: string, h: H) =>
  model.androidApp
    ? navRow(
        {
          icon: plusIcon(h),
          title: t('Add to home screen'),
          message: Message.ClickedAddShortcut({ chatId }),
        },
        h,
      )
    : null
