import * as Effect from 'effect/Effect'
import * as Option from 'effect/Option'
import * as Schema from 'effect/Schema'
import * as Struct from 'effect/Struct'
import { Command, type Component } from 'effect/ui'
import type { Html } from 'effect/ui/html'

import { accountName, accountsWith } from './accountManager'
/**
 * Putting up a story of one's own (`postStories`, docs/plans/people.md): the
 * calls, the Commands, the handlers `main.ts` spreads into its update, and
 * the dialog. Watching one's own stories, who saw them and taking one down
 * are the story viewer's (stories.ts, storiesView.ts).
 *
 * Who sees it is always said in the dialog. Where the network does not tell
 * what the account has chosen, nothing is chosen and nothing is sent until
 * the person picks.
 */
import { DIALOG } from './dialogParts'
import type { Model } from './main'
import { Message } from './message'
import { photoAppButtons } from './photoApps'
import { emojiText } from './richText'
import { LoadStoryAuthors } from './stories'
import { StoryAudience, type StoryDraft } from './storySchema'
import { accountCall, desktopFailure, storyUpload } from './telegram'
import { t, told } from './words'

type Step = Component.Step<Model, Message, never>
type Of<T extends Message['_tag']> = Extract<Message, { readonly _tag: T }>

/** The accounts a story can be put up on. */
export const storyAccounts = (model: Model) =>
  model.fixturePreview ? [] : accountsWith(model, 'postStories')

// Commands.

export const LoadStoryAudience = Command.make(
  'LoadStoryAudience',
  { args: { accountId: Schema.String } },
  ({ accountId }) =>
    Effect.tryPromise(async () =>
      Option.getOrThrowWith(
        Schema.decodeUnknownOption(StoryAudience)(
          await accountCall(accountId, 'story_audience'),
        ),
        () =>
          new Error(t('The network answered something the page cannot read.')),
      ),
    ).pipe(
      Effect.match({
        onSuccess: audience =>
          Message.LoadedStoryAudience({ accountId, audience }),
        onFailure: error =>
          Message.FailedStoryDraft({
            accountId,
            error: desktopFailure(error.cause),
          }),
      }),
    ),
)

export const PostStory = Command.make(
  'PostStory',
  {
    args: {
      accountId: Schema.String,
      text: Schema.String,
      file: Schema.optional(Schema.instanceOf(File)),
      audience: Schema.String,
      people: Schema.Array(Schema.String),
    },
  },
  ({ accountId, text, file, audience, people }) =>
    Effect.tryPromise(async () => {
      const upload =
        file === undefined ? {} : { upload: await storyUpload(accountId, file) }
      await accountCall(accountId, 'post_story', {
        new: { text, audience, people, ...upload },
      })
    }).pipe(
      Effect.match({
        onSuccess: () => Message.PostedStory({ accountId }),
        onFailure: error =>
          Message.FailedStoryDraft({
            accountId,
            error: desktopFailure(error.cause),
          }),
      }),
    ),
)

// Rules.

const draftOf = (model: Model): StoryDraft | undefined =>
  Option.getOrUndefined(model.stories.draft)

const withDraft = ($: Step, change: (draft: StoryDraft) => StoryDraft): Step =>
  $.evolve({
    stories: stories => ({
      ...stories,
      draft: Option.map(stories.draft, change),
    }),
  })

/** Whether the choice made is one that takes people. */
const picks = (draft: StoryDraft): boolean =>
  draft.audience.choices.some(
    choice => choice.id === draft.chosen && choice.picks,
  )

/** Whether there is something to put up, and somebody to see it. */
export const canPost = (draft: StoryDraft): boolean =>
  draft.status === 'Ready' &&
  (draft.text.trim() !== '' || draft.file !== undefined) &&
  draft.chosen !== '' &&
  (!picks(draft) || draft.picked.length > 0)

const open = ($: Step, accountId: string, before?: StoryDraft): Step =>
  $.evolve({
    menuOpen: false,
    stories: stories => ({
      ...stories,
      draft: Option.some<StoryDraft>({
        accountId,
        status: 'Loading',
        text: before?.text ?? '',
        ...(before?.file === undefined ? {} : { file: before.file }),
        audience: { choices: [], people: [] },
        chosen: '',
        picked: [],
        note: '',
      }),
    }),
  }).run(LoadStoryAudience.make({ accountId }))

export const ownStoryUpdates = {
  ClickedAddStory: ($: Step): Step => {
    const accounts = storyAccounts($.model)
    const account =
      accounts.find(known => known.id === $.model.selectedAccountId) ??
      accounts[0]
    return account === undefined ? $ : open($, account.id)
  },
  // The words and the file stay; who sees it is the other account's.
  ChangedStoryAccount: (
    $: Step,
    { accountId }: Of<'ChangedStoryAccount'>,
  ): Step => {
    const draft = draftOf($.model)
    return draft === undefined || draft.status === 'Posting'
      ? $
      : open($, accountId, draft)
  },
  LoadedStoryAudience: (
    $: Step,
    { accountId, audience }: Of<'LoadedStoryAudience'>,
  ): Step =>
    withDraft($, draft =>
      draft.accountId !== accountId
        ? draft
        : {
            ...draft,
            status: 'Ready' as const,
            audience,
            chosen: audience.chosen ?? '',
          },
    ),
  FailedStoryDraft: (
    $: Step,
    { accountId, error }: Of<'FailedStoryDraft'>,
  ): Step =>
    withDraft($, draft =>
      draft.accountId !== accountId
        ? draft
        : { ...draft, status: 'Ready' as const, note: error },
    ),
  UpdatedStoryText: ($: Step, { value }: Of<'UpdatedStoryText'>): Step =>
    withDraft($, draft => ({ ...draft, text: value })),
  ChoseStoryFile: ($: Step, { files }: Of<'ChoseStoryFile'>): Step => {
    const file = files[0]
    return file === undefined
      ? $
      : withDraft($, draft => ({ ...draft, file, note: '' }))
  },
  RemovedStoryFile: ($: Step): Step =>
    withDraft($, draft => Struct.omit(draft, ['file'])),
  ChoseStoryAudience: ($: Step, { id }: Of<'ChoseStoryAudience'>): Step =>
    withDraft($, draft => ({ ...draft, chosen: id, note: '' })),
  ToggledStoryPerson: ($: Step, { user }: Of<'ToggledStoryPerson'>): Step =>
    withDraft($, draft => ({
      ...draft,
      picked: draft.picked.includes(user)
        ? draft.picked.filter(id => id !== user)
        : [...draft.picked, user],
    })),
  SubmittedStory: ($: Step): Step => {
    const draft = draftOf($.model)
    if (draft === undefined || !canPost(draft)) {
      return $
    }
    return withDraft($, current => ({
      ...current,
      status: 'Posting' as const,
      note: '',
    })).run(
      PostStory.make({
        accountId: draft.accountId,
        text: draft.text.trim(),
        ...(draft.file === undefined ? {} : { file: draft.file }),
        audience: draft.chosen,
        people: picks(draft) ? draft.picked : [],
      }),
    )
  },
  PostedStory: ($: Step, { accountId }: Of<'PostedStory'>): Step =>
    $.evolve({
      stories: stories => ({
        ...stories,
        draft: Option.filter(
          stories.draft,
          draft => draft.accountId !== accountId,
        ),
      }),
    }).run(LoadStoryAuthors.make({ accountId })),
  ClosedStoryDraft: ($: Step): Step =>
    $.evolve({ stories: stories => ({ ...stories, draft: Option.none() }) }),
}

// The view.

const rowClass =
  'flex cursor-pointer items-center gap-3 rounded-tg-item px-2 py-2 text-[15px] hover:bg-tg-hover'

const fileRow = (draft: StoryDraft, busy: boolean, h: Html.H<Message>) =>
  draft.file === undefined
    ? // A label around a hidden file input opens the shell's picker.
      h.label
        .key('pick')
        .class(
          `${DIALOG.button} mb-3 self-start ${busy ? 'pointer-events-none opacity-50' : ''}`,
        )
        .children(
          t('Add a photo or video'),
          h.input
            .class('sr-only')
            .attrs({
              type: 'file',
              accept: 'image/*,video/*',
              'aria-label': t('Photo or video of the story'),
            })
            .disabled(busy)
            .on('change', ({ files }) => Message.ChoseStoryFile({ files })),
        )
    : h.div
        .key('picked')
        .class('mb-3 flex items-center gap-2 text-[14px]')
        .children(
          h.span
            .class('tg-story-file min-w-0 flex-1 truncate')
            .children(draft.file.name),
          h.button
            .class(DIALOG.button)
            .attrs({ type: 'button', 'aria-label': t('Remove the file') })
            .disabled(busy)
            .on('click', Message.RemovedStoryFile())
            .children(t('Remove')),
        )

/** "Add a story", over everything, while open. */
export const storyDraftDialog = (model: Model, h: Html.H<Message>) => {
  const draft = draftOf(model)
  if (draft === undefined) {
    return null
  }
  const accounts = storyAccounts(model)
  const busy = draft.status !== 'Ready'
  return h.div.class(DIALOG.backdrop).children(
    h.div
      .class(DIALOG.ask)
      .attrs({
        role: 'dialog',
        'aria-modal': 'true',
        'aria-label': t('Add a story'),
        'aria-busy': busy ? 'true' : 'false',
      })
      .children(
        h.h2.class(DIALOG.titleAlone).children(t('Add a story')),
        accounts.length < 2
          ? null
          : h.select
              .class(
                'mb-3 rounded-tg-field border border-tg-border bg-tg-panel px-2 py-2 text-[14px] text-tg-text',
              )
              .attrs({ 'aria-label': t('Account') })
              .disabled(draft.status === 'Posting')
              .on('change', ({ value }) =>
                Message.ChangedStoryAccount({ accountId: value }),
              )
              .children(
                ...accounts.map(known =>
                  h.option
                    .key(known.id)
                    .attrs({ value: known.id })
                    .prop('selected', known.id === draft.accountId)
                    .children(accountName(model, known)),
                ),
              ),
        h.textarea
          .class(
            'mb-3 min-h-20 resize-none rounded-tg-field border border-tg-border bg-transparent px-3 py-2 text-[15px] text-tg-text outline-none focus:border-tg-primary',
          )
          .attrs({
            placeholder: t('What is new?'),
            'aria-label': t('Words of the story'),
          })
          .value(draft.text)
          .disabled(draft.status === 'Posting')
          .on('input', ({ value }) => Message.UpdatedStoryText({ value })),
        fileRow(draft, draft.status === 'Posting', h),
        draft.file === undefined
          ? photoAppButtons(
              model,
              { _tag: 'Story' },
              h,
              draft.status === 'Posting',
            )
          : null,
        h.div
          .class('mb-1 text-[14px] font-semibold text-tg-muted')
          .children(t('Who sees it')),
        draft.status === 'Loading'
          ? h.p
              .class('m-0 py-2 text-[14px] text-tg-muted')
              .children(t('Loading…'))
          : h.div
              .attrs({ role: 'radiogroup', 'aria-label': t('Who sees it') })
              .children(
                ...draft.audience.choices.map(choice =>
                  h.label
                    .key(choice.id)
                    .class(rowClass)
                    .children(
                      h.input
                        .class('size-[1.1rem] accent-[var(--tg-primary)]')
                        .attrs({ type: 'radio', name: 'story-audience' })
                        .prop('checked', draft.chosen === choice.id)
                        .disabled(busy)
                        .on(
                          'change',
                          Message.ChoseStoryAudience({ id: choice.id }),
                        ),
                      told(choice.label),
                    ),
                ),
              ),
        !picks(draft)
          ? null
          : draft.audience.people.length === 0
            ? h.p
                .class('m-0 py-2 text-[14px] text-tg-muted')
                .children(t('No contacts on this account yet'))
            : h.ul
                .class('m-0 min-h-0 flex-1 list-none overflow-y-auto p-0 pl-4')
                .attr('aria-label', t('People who see it'))
                .children(
                  ...draft.audience.people.map(person =>
                    h.li.key(person.id).children(
                      h.label.class(rowClass).children(
                        h.input
                          .class('size-[1.1rem] accent-[var(--tg-primary)]')
                          .attrs({ type: 'checkbox' })
                          .prop('checked', draft.picked.includes(person.id))
                          .disabled(busy)
                          .on(
                            'change',
                            Message.ToggledStoryPerson({ user: person.id }),
                          ),
                        ...emojiText(person.name, h),
                      ),
                    ),
                  ),
                ),
        draft.note === ''
          ? null
          : h.p
              .class('m-0 mt-2 text-[14px] text-tg-danger')
              .attr('role', 'alert')
              .children(draft.note),
        h.div.class(DIALOG.actions).children(
          h.button
            .class(DIALOG.button)
            .attrs({ type: 'button' })
            .on('click', Message.ClosedStoryDraft())
            .children(t('Cancel')),
          h.button
            .class(DIALOG.button)
            .attrs({ type: 'button' })
            .disabled(!canPost(draft))
            .on('click', Message.SubmittedStory())
            .children(draft.status === 'Posting' ? t('Sending…') : t('Put up')),
        ),
      ),
  )
}
