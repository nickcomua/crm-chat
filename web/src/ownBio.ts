/**
 * The account's own bio (`ownBio`, docs/plans/people.md): the calls, the
 * Commands, the handlers `main.ts` spreads into its update, and the panel.
 * Schemas are in `ownBioSchema.ts`.
 *
 * The network says how long one may be and whether it has lines. One that is
 * too long cannot be saved, and is never cut. What the network refuses it
 * says: the panel stays, with what was written.
 */
import * as Effect from 'effect/Effect'
import * as Option from 'effect/Option'
import * as Schema from 'effect/Schema'
import { Command, type Component } from 'effect/ui'
import type { Html } from 'effect/ui/html'

import { closeIcon } from './icons'
import type { Model } from './main'
import { Message } from './message'
import { can } from './networks'
import { BioText, type OwnBioPanel } from './ownBioSchema'
import { accountCall, desktopFailure } from './telegram'
import { t } from './words'

type Step = Component.Step<Model, Message, never>
type Of<T extends Message['_tag']> = Extract<Message, { readonly _tag: T }>

// The client's calls.

const bioText = (value: unknown): BioText =>
  Option.getOrThrowWith(Schema.decodeUnknownOption(BioText)(value), () =>
    Error(t('The network answered something unexpected.')),
  )

const failure =
  (accountId: string) =>
  (error: { readonly cause?: unknown }): Message =>
    Message.FailedOwnBio({ accountId, error: desktopFailure(error.cause) })

// Commands.

export const LoadOwnBio = Command.make(
  'LoadOwnBio',
  { args: { accountId: Schema.String } },
  ({ accountId }) =>
    Effect.tryPromise(async () =>
      bioText(await accountCall(accountId, 'own_bio')),
    ).pipe(
      Effect.match({
        onSuccess: bio => Message.LoadedOwnBio({ accountId, bio }),
        onFailure: failure(accountId),
      }),
    ),
)

// Offline, or when the network is slow, the stored one just stays.
export const RefreshOwnBio = Command.make(
  'RefreshOwnBio',
  { args: { accountId: Schema.String } },
  ({ accountId }) =>
    Effect.tryPromise(async () =>
      bioText(await accountCall(accountId, 'own_bio_now')),
    ).pipe(
      Effect.match({
        onSuccess: bio => Message.RefreshedOwnBio({ accountId, bio }),
        onFailure: () => Message.CompletedQuietly(),
      }),
    ),
)

export const SaveOwnBio = Command.make(
  'SaveOwnBio',
  { args: { accountId: Schema.String, text: Schema.String } },
  ({ accountId, text }) =>
    Effect.tryPromise(async () =>
      bioText(await accountCall(accountId, 'set_own_bio', { text })),
    ).pipe(
      Effect.match({
        onSuccess: bio => Message.SavedOwnBio({ accountId, bio }),
        onFailure: failure(accountId),
      }),
    ),
)

// The rule.

/** How many characters of the limit a text takes, as crates/core counts. */
export const bioLength = (text: string): number => [...text.trim()].length

/** What stops the text from being saved, if anything. */
const tooLong = (panel: OwnBioPanel): boolean =>
  panel.saved.limit !== undefined && bioLength(panel.text) > panel.saved.limit

/** Whether Save does something: a text that fits and is not saved yet. */
const canSave = (panel: OwnBioPanel): boolean =>
  panel.status === 'Loaded' &&
  !tooLong(panel) &&
  panel.text.trim() !== panel.saved.text.trim()

// The handlers.

/** Changes the panel, when it is open for this account. */
const withPanel = (
  $: Step,
  accountId: string,
  change: (panel: OwnBioPanel) => Option.Option<OwnBioPanel>,
): Step =>
  $.evolve({
    ownBio: Option.flatMap($.model.ownBio, panel =>
      panel.accountId === accountId ? change(panel) : Option.some(panel),
    ),
  })

export const ownBioUpdates = {
  ClickedOwnBio: ($: Step, { accountId }: Of<'ClickedOwnBio'>): Step => {
    const account = $.model.accounts.find(known => known.id === accountId)
    return account === undefined || $.model.fixturePreview
      ? $
      : $.evolve({
          ownBio: Option.some({
            accountId,
            title: account.title,
            status: 'Loading' as const,
            saved: { text: '', oneLine: false },
            text: '',
            note: '',
          }),
        }).run(LoadOwnBio.make({ accountId }))
  },
  LoadedOwnBio: ($: Step, { accountId, bio }: Of<'LoadedOwnBio'>): Step => {
    const next = withPanel($, accountId, panel =>
      Option.some(
        // An answer to an earlier opening does not undo what is written.
        panel.status === 'Loading'
          ? { ...panel, status: 'Loaded', saved: bio, text: bio.text }
          : panel,
      ),
    )
    return bio.stored === true
      ? next.run(RefreshOwnBio.make({ accountId }))
      : next
  },
  RefreshedOwnBio: ($: Step, { accountId, bio }: Of<'RefreshedOwnBio'>): Step =>
    withPanel($, accountId, panel =>
      Option.some(
        panel.status === 'Loaded'
          ? {
              ...panel,
              saved: bio,
              // What was written meanwhile stays.
              text: panel.text === panel.saved.text ? bio.text : panel.text,
            }
          : panel,
      ),
    ),
  UpdatedOwnBio: ($: Step, { value }: Of<'UpdatedOwnBio'>): Step =>
    $.evolve({
      ownBio: Option.map($.model.ownBio, panel => ({
        ...panel,
        text: panel.saved.oneLine ? value.replace(/\r?\n/g, ' ') : value,
        note: '',
      })),
    }),
  ClickedSaveOwnBio: ($: Step): Step => {
    const panel = Option.getOrUndefined($.model.ownBio)
    return panel === undefined || !canSave(panel)
      ? $
      : $.evolve({
          ownBio: Option.some({ ...panel, status: 'Busy' as const, note: '' }),
        }).run(
          SaveOwnBio.make({
            accountId: panel.accountId,
            text: panel.text.trim(),
          }),
        )
  },
  SavedOwnBio: ($: Step, { accountId }: Of<'SavedOwnBio'>): Step =>
    withPanel($, accountId, panel =>
      panel.status === 'Busy' ? Option.none() : Option.some(panel),
    ),
  FailedOwnBio: ($: Step, { accountId, error }: Of<'FailedOwnBio'>): Step =>
    withPanel($, accountId, panel =>
      Option.some({
        ...panel,
        status:
          panel.status === 'Loading'
            ? ('Failed' as const)
            : ('Loaded' as const),
        note: error,
      }),
    ),
  ClosedOwnBio: ($: Step): Step => $.evolve({ ownBio: Option.none() }),
}

/** Back closes the panel. */
export const ownBioBack = (model: Model): Option.Option<Message> =>
  Option.map(model.ownBio, () => Message.ClosedOwnBio())

// The view.

/** Whether an account's own bio can be changed here. */
export const ownBioOn = (
  model: Model,
  account: { readonly network: Model['accounts'][number]['network'] },
): boolean => can(account.network, 'ownBio', model.reportedFeatures)

const buttonClass =
  'cursor-pointer rounded-lg border-0 bg-transparent px-3 py-2 text-[15px] font-semibold text-tg-primary hover:bg-tg-hover disabled:cursor-default disabled:opacity-50'

/** The panel with the account's own bio, over everything, while open. */
export const ownBioDialog = (model: Model, h: Html.H<Message>) => {
  const panel = Option.getOrUndefined(model.ownBio)
  if (panel === undefined) {
    return null
  }
  const { limit } = panel.saved
  const long = tooLong(panel)
  const known = panel.status === 'Loaded' || panel.status === 'Busy'
  const length = bioLength(panel.text)
  return h.div
    .class(
      'fixed inset-0 z-100 flex items-center justify-center bg-black/45 p-4',
    )
    .children(
      h.div
        .class(
          'tg-own-bio animate-menu-in flex max-h-[calc(100dvh-2rem)] w-full max-w-[26rem] flex-col gap-3 overflow-y-auto rounded-2xl bg-tg-panel p-4 text-tg-text shadow-[0_0.25rem_1.5rem_rgba(0,0,0,0.4)]',
        )
        .attrs({
          role: 'dialog',
          'aria-modal': 'true',
          'aria-label': t('Bio'),
          'aria-busy':
            panel.status === 'Loading' || panel.status === 'Busy'
              ? 'true'
              : 'false',
        })
        .children(
          h.div.class('flex items-center gap-2').children(
            h.h2
              .class('m-0 min-w-0 flex-1 truncate text-[18px] font-semibold')
              .children(t('Bio of {panel}', { panel: panel.title })),
            h.button
              .class(
                'flex size-9 cursor-pointer items-center justify-center rounded-full border-0 bg-transparent text-tg-muted hover:bg-tg-hover',
              )
              .attrs({ type: 'button', 'aria-label': t('Close bio') })
              .on('click', Message.ClosedOwnBio())
              .children(closeIcon(h)),
          ),
          panel.status === 'Loading'
            ? h.p.class('m-0 text-[14px] text-tg-muted').children(t('Loading…'))
            : null,
          known
            ? h.div.key('field').children(
                h.textarea
                  .class(
                    `block max-h-[40dvh] w-full resize-none rounded-lg border-2 bg-transparent px-3 py-2 text-[16px] text-tg-text outline-none [field-sizing:content] placeholder:text-tg-muted ${long ? 'border-tg-danger' : 'border-tg-border focus:border-tg-primary'} ${panel.saved.oneLine ? 'min-h-[4.5rem]' : 'min-h-[7rem]'}`,
                  )
                  .attrs({
                    placeholder: t('A few words about you'),
                    'aria-label': t('Bio'),
                    'aria-invalid': long ? 'true' : 'false',
                    'aria-describedby': 'own-bio-length',
                  })
                  .disabled(panel.status === 'Busy')
                  .value(panel.text)
                  .on('input', ({ value }) => Message.UpdatedOwnBio({ value })),
                h.div
                  .class(
                    `mt-1 flex justify-end gap-2 text-[13px] ${long ? 'text-tg-danger' : 'text-tg-muted'}`,
                  )
                  .attrs({ id: 'own-bio-length' })
                  .children(
                    long && limit !== undefined
                      ? h.span
                          .class('flex-1')
                          .children(
                            t('Too long by {value}', { value: length - limit }),
                          )
                      : null,
                    h.span
                      .class('tg-bio-length tabular-nums')
                      .children(
                        limit === undefined
                          ? `${length}`
                          : `${length} / ${limit}`,
                      ),
                  ),
              )
            : null,
          panel.note === ''
            ? null
            : h.p
                .class('m-0 text-[14px] break-words text-tg-danger')
                .attr('role', 'alert')
                .children(panel.note),
          h.div.class('flex justify-end gap-1').children(
            h.button
              .class(buttonClass)
              .attrs({ type: 'button' })
              .on('click', Message.ClosedOwnBio())
              .children(known ? t('Cancel') : t('Close')),
            known
              ? h.button
                  .class(buttonClass)
                  .attrs({ type: 'button' })
                  .disabled(!canSave(panel))
                  .on('click', Message.ClickedSaveOwnBio())
                  .children(panel.status === 'Busy' ? t('Saving…') : t('Save'))
              : null,
          ),
        ),
    )
}
