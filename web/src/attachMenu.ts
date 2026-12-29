/**
 * The attach menu: what the composer's paper clip opens. A photo or video, a
 * file, a poll and so on, each only where the open chat can take it.
 *
 * TO ADD AN ENTRY, add its key to `ENTRIES` below, at its place (the order
 * shown is `ATTACH_KEYS` in `attach.ts`, which lists every key already).
 * Nothing else changes: the button, the menu, closing it and Android's Back
 * are the same for all.
 *
 *   music: {
 *     label: 'Music',
 *     // An arrow function, not `icon: musicIcon`: the page's modules import
 *     // each other, and the icon may not be loaded yet when this file is.
 *     icon: h => musicIcon(h),
 *     // Hide it where the chat cannot take it and there is no fallback.
 *     shows: model => canHere(model, 'music'),
 *     // Either `run`: the menu is closed, and this is the page's next step,
 *     run: $ => openMusicPicker($),
 *     // or `files`: the entry is a file input, and what is picked is sent
 *     // by `ChoseAttachment` (main.ts), each file as its type says.
 *     files: { accept: 'audio/*' },
 *   },
 */
import * as Option from 'effect/Option'
import type { Component, View } from 'effect/ui'
import type { Html } from 'effect/ui/html'

import { ATTACH_KEYS, type AttachKey } from './attach'
import { openCamera } from './cameraView'
import { contactIcon, hasContacts, openContactPicker } from './contactsView'
import type { Chat } from './generated/core'
import { attachIcon, cameraIcon, fileIcon, musicIcon, photoIcon } from './icons'
import { openLibrary } from './libraryUpdates'
import type { Model } from './main'
import { MENU, MENU_ITEM, menuLabel } from './menuParts'
import { Message } from './message'
import { canHere } from './networks'
import { photoAppItems } from './photoApps'
import { locationIcon, openLocationPicker } from './placesView'
import { canCreatePoll, pollIcon, pollUpdates } from './pollView'
import { english, t } from './words'
import { takes, waitIn } from './writing'

type Step = Component.Step<Model, Message, never>

type AttachEntry = {
  readonly label: string
  readonly icon: (h: Html.H<Message>) => View.Input<Message>
  /** Whether the open chat takes it; left out, every chat does. */
  readonly shows?: (model: Model, chat: Chat) => boolean
} & (
  | { readonly run: ($: Step) => Step }
  | {
      readonly files: {
        /** The input's `accept`; left out, any file. */
        readonly accept?: string
        /** The input's `capture`: straight to the camera, on a phone. */
        readonly capture?: 'user' | 'environment'
      }
    }
)

const ENTRIES: Partial<Record<AttachKey, AttachEntry>> = {
  photo: {
    label: english('Photo or video'),
    icon: h => photoIcon(h),
    files: { accept: 'image/*,video/*' },
    shows: (model, chat) =>
      canHere(model, 'photos') &&
      (takes(model, chat.id, 'Photos') || takes(model, chat.id, 'Videos')),
  },

  // A photo or video taken on the spot (cameraView.ts).
  camera: {
    label: english('Camera'),
    icon: h => cameraIcon(h),
    shows: (model, chat) =>
      canHere(model, 'photos') &&
      (takes(model, chat.id, 'Photos') || takes(model, chat.id, 'Videos')),
    run: $ => openCamera($),
  },

  file: {
    label: english('File'),
    icon: h => fileIcon(h),
    files: {},
    shows: (model, chat) =>
      canHere(model, 'files') && takes(model, chat.id, 'Files'),
  },

  // The music library, to choose a song from (libraryView.ts); music files
  // on the device are chosen there too.
  music: {
    label: english('Music'),
    icon: h => musicIcon(h),
    shows: (model, chat) =>
      canHere(model, 'files') && takes(model, chat.id, 'Music'),
    run: $ => openLibrary($, Option.getOrUndefined($.model.maybeOpenChatId)),
  },

  poll: {
    label: english('Poll'),
    icon: h => pollIcon(h),
    shows: (model, chat) =>
      canCreatePoll(model, chat) && takes(model, chat.id, 'Polls'),
    run: $ => pollUpdates.ClickedCreatePoll($),
  },

  // Every network: one without locations of its own gets a map link, and
  // one without contacts the name and number, as text (desktop/src/dispatch.rs).
  location: {
    label: english('Location'),
    icon: h => locationIcon(h),
    shows: (model, chat) => takes(model, chat.id, 'Text'),
    run: $ => openLocationPicker($),
  },

  contact: {
    label: english('Contact'),
    icon: h => contactIcon(h),
    // Hidden where there is no list to pick from.
    shows: (model, chat) =>
      hasContacts(model, chat.id) && takes(model, chat.id, 'Text'),
    run: $ => openContactPicker($),
  },

  // sticker
}

/** The entries the open chat takes, in the menu's order. */
export const attachEntries = (
  model: Model,
  chat: Chat,
): ReadonlyArray<{ readonly key: AttachKey; readonly entry: AttachEntry }> =>
  ATTACH_KEYS.flatMap(key => {
    const entry = ENTRIES[key]
    return entry === undefined || entry.shows?.(model, chat) === false
      ? []
      : [{ key, entry }]
  })

const isOpen = (model: Model): boolean =>
  Option.isSome(model.attachMenu) &&
  Option.contains(model.maybeOpenChatId, model.attachMenu.value)

const closed = ($: Step): Step => $.evolve({ attachMenu: Option.none() })

/** The page's updates for the menu (merged into `main.ts`). */
export const attachUpdates = {
  ClickedAttach: ($: Step): Step =>
    $.evolve({
      attachMenu: isOpen($.model) ? Option.none() : $.model.maybeOpenChatId,
    }),
  ClosedAttachMenu: closed,
  ClickedAttachEntry: ($: Step, { key }: { readonly key: AttachKey }): Step => {
    const entry = ENTRIES[key]
    return entry !== undefined && 'run' in entry
      ? entry.run(closed($))
      : closed($)
  },
}

/** What Android's Back closes: the menu. */
export const attachBack = (model: Model): Option.Option<Message> =>
  isOpen(model) ? Option.some(Message.ClosedAttachMenu()) : Option.none()

const itemClass = `${MENU_ITEM} focus-within:bg-tg-hover`

const itemLabel = (entry: AttachEntry, h: Html.H<Message>) =>
  menuLabel(entry.icon(h), t(entry.label), h)

const menuEntry = (key: AttachKey, entry: AttachEntry, h: Html.H<Message>) =>
  'run' in entry
    ? h.button
        .key(key)
        .class(itemClass)
        .attrs({ type: 'button', role: 'menuitem' })
        .on('click', Message.ClickedAttachEntry({ key }))
        .children(...itemLabel(entry, h))
    : // A label around a hidden file input opens the shell's own picker.
      h.label
        .key(key)
        .class(itemClass)
        .children(
          ...itemLabel(entry, h),
          h.input
            .class('sr-only')
            .attrs({
              type: 'file',
              multiple: '',
              'aria-label': t(entry.label),
              'data-attach': key,
              ...(entry.files.accept === undefined
                ? {}
                : { accept: entry.files.accept }),
              ...(entry.files.capture === undefined
                ? {}
                : { capture: entry.files.capture }),
            })
            .on('change', ({ files }) => Message.ChoseAttachment({ files })),
        )

/** The paper clip, and the menu above it while it is open. */
export const attachButton = (model: Model, chat: Chat, h: Html.H<Message>) => {
  const open = isOpen(model)
  return h.div.class('relative flex shrink-0').children(
    h.button
      .class(
        'tg-attach flex size-9 shrink-0 cursor-pointer items-center justify-center rounded-tg-round border-0 bg-transparent p-0 text-tg-muted hover:bg-tg-hover',
      )
      .attrs({
        type: 'button',
        title: t('Attach'),
        'aria-label': t('Attach'),
        'aria-haspopup': 'menu',
        'aria-expanded': open ? 'true' : 'false',
      })
      // Slow mode: nothing goes until the wait is over (writing.ts).
      .disabled(waitIn(model, chat.id) > 0)
      .on('click', Message.ClickedAttach())
      .children(attachIcon(h)),
    open
      ? h.button
          .key('attach-backdrop')
          .class(
            'fixed inset-0 z-90 cursor-default border-0 bg-transparent p-0',
          )
          .attrs({
            type: 'button',
            'aria-label': t('Close menu'),
            tabindex: '-1',
          })
          .on('click', Message.ClosedAttachMenu())
      : null,
    open
      ? h.div
          .key('attach-menu')
          .class(
            `${MENU} tg-attach-menu animate-menu-in absolute bottom-[calc(100%+0.75rem)] left-0 z-100 w-[13rem]`,
          )
          .attrs({ role: 'menu', 'aria-label': t('Attach menu') })
          .children(
            ...attachEntries(model, chat).flatMap(({ key, entry }) =>
              key === 'photo'
                ? [
                    menuEntry(key, entry, h),
                    ...photoAppItems(
                      model,
                      { _tag: 'Message', chatId: chat.id },
                      h,
                    ),
                  ]
                : [menuEntry(key, entry, h)],
            ),
          )
      : null,
  )
}
