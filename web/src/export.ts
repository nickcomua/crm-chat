/**
 * "Save chat to files": the open chat, with or without its photos, videos
 * and files, to a folder the person picks (desktop/src/export.rs). For
 * every network, in the apps only: a browser page may not write a folder.
 */
import * as Effect from 'effect/Effect'
import * as Option from 'effect/Option'
import * as Schedule from 'effect/Schedule'
import * as Schema from 'effect/Schema'
import * as Stream from 'effect/Stream'
import { Command, type Component, Subscription, type View } from 'effect/ui'
import type { Html } from 'effect/ui/html'

import { type ExportPanel, ExportProgress } from './exportSchema'
import { closeIcon } from './icons'
import type { Model } from './main'
import { Message } from './message'
import { Network, accountOfChat } from './networks'
import { panelButton, panelHint, panelNote } from './panelParts'
import { desktopFailure, invoke } from './telegram'
import { t, tCount } from './words'

type H = Html.H<Message>
type Step = Component.Step<Model, Message, never>

const Exported = Schema.Struct({
  ...ExportProgress.fields,
  folder: Schema.String,
})

const noProgress: ExportProgress = { messages: 0, files: 0, missing: 0 }

/** The Android app, which moves the files to the folder (FolderSave.kt). */
const android = (): object | undefined => {
  const bridge: unknown = Reflect.get(globalThis, 'CrmAndroid')
  return typeof bridge === 'object' &&
    bridge !== null &&
    typeof Reflect.get(bridge, 'pickFolder') === 'function'
    ? bridge
    : undefined
}

/** Calls the app and waits for its yes or no, which comes as an event. */
const asked = (
  bridge: object,
  name: string,
  event: string,
  ...args: ReadonlyArray<string>
): Promise<boolean> =>
  new Promise(resolve => {
    document.addEventListener(
      event,
      answer =>
        resolve(answer instanceof CustomEvent && answer.detail === true),
      { once: true },
    )
    const call: unknown = Reflect.get(bridge, name)
    if (typeof call === 'function') {
      Reflect.apply(call, bridge, args)
    }
  })

export const SaveChat = Command.make(
  'SaveChat',
  {
    args: {
      network: Network,
      id: Schema.String,
      chatId: Schema.String,
      title: Schema.String,
      media: Schema.Boolean,
    },
  },
  args =>
    Effect.tryPromise(async () => {
      const none = Message.FinishedExport({
        folder: '',
        progress: Option.none(),
      })
      const phone = android()
      if (
        phone !== undefined &&
        !(await asked(phone, 'pickFolder', 'crm:folder'))
      ) {
        return none
      }
      const done = Schema.decodeUnknownOption(Exported)(
        await invoke('export_chat', args),
      )
      if (Option.isNone(done)) {
        return none
      }
      if (
        phone !== undefined &&
        !(await asked(
          phone,
          'saveFolder',
          'crm:folder-saved',
          done.value.folder,
        ))
      ) {
        return Message.FailedExport({
          error: t('The files could not be written to that folder.'),
        })
      }
      return Message.FinishedExport({
        // A phone does not say where the picked folder is.
        folder: phone === undefined ? done.value.folder : '',
        progress: Option.some(done.value),
      })
    }).pipe(
      Effect.match({
        onSuccess: message => message,
        onFailure: ({ cause }) =>
          Message.FailedExport({ error: desktopFailure(cause) }),
      }),
    ),
)

export const StopExport = Command.make('StopExport', {}, () =>
  Effect.promise(async () => {
    await invoke('stop_export', {}).catch(() => undefined)
    return Message.CompletedQuietly()
  }),
)

// The handlers.

const withPanel = (
  $: Step,
  change: (panel: ExportPanel) => ExportPanel,
): Step => $.evolve({ exporting: Option.map($.model.exporting, change) })

export const exportUpdates = {
  ClickedExport: ($: Step, { chatId }: { readonly chatId: string }): Step => {
    const account = accountOfChat($.model.accounts, chatId)
    const chat = account?.chats.find(({ id }) => id === chatId)
    return account === undefined || chat === undefined || $.model.fixturePreview
      ? $
      : $.evolve({
          exporting: Option.some({
            accountId: account.id,
            network: account.network,
            chatId,
            title: chat.title,
            media: true,
            status: 'Asking' as const,
            progress: noProgress,
            folder: '',
            note: '',
          }),
        })
  },
  ToggledExportMedia: ($: Step): Step =>
    withPanel($, panel => ({ ...panel, media: !panel.media })),
  StartedExport: ($: Step): Step => {
    const panel = Option.getOrUndefined($.model.exporting)
    return panel === undefined || panel.status === 'Running'
      ? $
      : withPanel($, known => ({
          ...known,
          status: 'Running',
          progress: noProgress,
          note: '',
        })).run(
          SaveChat.make({
            network: panel.network,
            id: panel.accountId,
            chatId: panel.chatId,
            title: panel.title,
            media: panel.media,
          }),
        )
  },
  ProgressedExport: (
    $: Step,
    { progress }: { readonly progress: ExportProgress },
  ): Step =>
    withPanel($, panel =>
      panel.status === 'Running' ? { ...panel, progress } : panel,
    ),
  FinishedExport: (
    $: Step,
    {
      folder,
      progress,
    }: {
      readonly folder: string
      readonly progress: Option.Option<ExportProgress>
    },
  ): Step =>
    withPanel($, panel =>
      Option.match(progress, {
        onNone: () => ({ ...panel, status: 'Asking' }),
        onSome: known => ({
          ...panel,
          status: 'Done',
          folder,
          progress: known,
        }),
      }),
    ),
  FailedExport: ($: Step, { error }: { readonly error: string }): Step =>
    withPanel($, panel => ({ ...panel, status: 'Asking', note: error })),
  ClosedExport: ($: Step): Step =>
    Option.exists($.model.exporting, ({ status }) => status === 'Running')
      ? $.run(StopExport.make())
      : $.evolve({ exporting: Option.none() }),
}

export const exportSubscriptions = (model: Model) =>
  Option.exists(model.exporting, ({ status }) => status === 'Running')
    ? [
        Subscription.make('export-progress', 'running', () =>
          Stream.fromEffectSchedule(
            Effect.tryPromise(() => invoke('export_progress', {})).pipe(
              Effect.map(value =>
                Message.ProgressedExport({
                  progress: Option.getOrElse(
                    Schema.decodeUnknownOption(ExportProgress)(value),
                    () => noProgress,
                  ),
                }),
              ),
              Effect.catch(() => Effect.succeed(Message.CompletedQuietly())),
            ),
            Schedule.spaced('1 second'),
          ),
        ),
      ]
    : []

// The view.

const whatOf = ({ messages, files }: ExportProgress): string =>
  `${tCount(messages, '{count} message', '{count} messages')}, ${tCount(files, '{count} file', '{count} files')}`

const body = (panel: ExportPanel, h: H): ReadonlyArray<View.Input<Message>> => {
  switch (panel.status) {
    case 'Asking':
      return [
        h.p
          .class('m-0 text-[15px]')
          .children(
            t(
              'All messages of “{title}” go to a new folder in the one you pick. No other chat is saved.',
              { title: panel.title },
            ),
          ),
        h.label
          .class('flex cursor-pointer items-center gap-3 text-[15px]')
          .children(
            h.input
              .class('size-[1.1rem] shrink-0 accent-[var(--tg-primary)]')
              .attrs({ type: 'checkbox' })
              .prop('checked', panel.media)
              .on('change', Message.ToggledExportMedia()),
            t('With photos, videos and files'),
          ),
        panelHint(
          t(
            'The files are not encrypted: anyone who opens the folder can read them. A long chat takes a while, as it is loaded page by page. Self-destructing media you did not open is left out.',
          ),
          h,
        ),
        h.div
          .class('flex justify-end gap-1')
          .children(
            panelButton(t('Cancel'), Message.ClosedExport(), false, h),
            panelButton(
              t('Choose a folder'),
              Message.StartedExport(),
              false,
              h,
            ),
          ),
      ]
    case 'Running':
      return [
        h.p
          .class('m-0 text-[15px]')
          .attr('role', 'status')
          .children(t('Saving: {what}…', { what: whatOf(panel.progress) })),
        panelButton(t('Stop'), Message.ClosedExport(), false, h),
      ]
    case 'Done':
      return [
        h.p
          .class('m-0 text-[15px] break-words select-text')
          .attr('role', 'status')
          .children(
            panel.folder === ''
              ? t('Saved {what} to the folder you picked.', {
                  what: whatOf(panel.progress),
                })
              : t('Saved {what} to {folder}.', {
                  what: whatOf(panel.progress),
                  folder: panel.folder,
                }),
          ),
        panel.progress.missing > 0
          ? panelHint(
              tCount(
                panel.progress.missing,
                '{count} file could not be loaded; its message says so.',
                '{count} files could not be loaded; the messages say which.',
              ),
              h,
            )
          : null,
        panelButton(t('Close'), Message.ClosedExport(), false, h),
      ]
  }
}

export const exportDialog = (model: Model, h: H): View.Input<Message> => {
  const panel = Option.getOrUndefined(model.exporting)
  return panel === undefined
    ? null
    : h.div
        .class(
          'fixed inset-0 z-100 flex items-center justify-center bg-black/45 p-4',
        )
        .children(
          h.div
            .class(
              'tg-export animate-menu-in flex max-h-[calc(100dvh-2rem)] w-full max-w-[26rem] flex-col gap-3 overflow-y-auto rounded-2xl bg-tg-panel p-4 text-tg-text shadow-[0_0.25rem_1.5rem_rgba(0,0,0,0.4)]',
            )
            .attrs({
              role: 'dialog',
              'aria-modal': 'true',
              'aria-label': t('Save chat to files'),
            })
            .children(
              h.div.class('flex items-center gap-2').children(
                h.h2
                  .class('m-0 min-w-0 flex-1 text-[18px] font-semibold')
                  .children(t('Save chat to files')),
                h.button
                  .class(
                    'flex size-9 cursor-pointer items-center justify-center rounded-full border-0 bg-transparent text-tg-muted hover:bg-tg-hover',
                  )
                  .attrs({
                    type: 'button',
                    'aria-label':
                      panel.status === 'Running'
                        ? t('Stop saving')
                        : t('Close saving'),
                  })
                  .on('click', Message.ClosedExport())
                  .children(closeIcon(h)),
              ),
              panelNote(panel.note, h),
              ...body(panel, h),
            ),
        )
}

/** The profile's way in, in the apps. */
export const exportButton = (model: Model, chatId: string, h: H) =>
  model.inApp
    ? h.div
        .key('export')
        .class('border-t border-tg-border px-2 py-2')
        .children(
          panelButton(
            t('Save chat to files'),
            Message.ClickedExport({ chatId }),
            false,
            h,
          ),
        )
    : null
