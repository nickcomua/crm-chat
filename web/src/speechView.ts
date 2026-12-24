/**
 * Voice messages as text (speech.ts): the button beside a voice or round
 * video message, what it says under it, and Settings' Transcription tab.
 */
import type { View } from 'effect/ui'
import type { Html } from 'effect/ui/html'

import { type ChatLine, sizeLabel } from './chatFace'
import { speechIcon } from './icons'
import type { Model } from './main'
import { Message } from './message'
import { accountIdOf, canInChat, networkName } from './networks'
import {
  type SpeechEntry,
  type SpeechLanguage,
  type SpeechSettings,
  allowanceLabel,
  isSpoken,
  languageName,
  listedLanguages,
  otherLanguages,
  recogniserFor,
  speechKey,
  variantName,
} from './speech'
import { switchRow } from './switchRow'
import { locale, t, tCount, told } from './words'

const entryOf = (
  model: Model,
  chatId: string,
  line: ChatLine,
): SpeechEntry | undefined =>
  line.id === undefined
    ? undefined
    : model.speech.entries[
        speechKey({
          account: accountIdOf(model, chatId),
          chatId,
          messageId: line.id,
        })
      ]

const running = (entry: SpeechEntry | undefined): boolean =>
  entry?.status.kind === 'asked' ||
  entry?.status.kind === 'waiting' ||
  entry?.status.kind === 'working'

/** The button beside a recording; none where nobody could read it. */
export const speechButton = (
  model: Model,
  chatId: string,
  line: ChatLine,
  place: 'voice' | 'round',
  h: Html.H<Message>,
): View.Input<Message> => {
  const messageId = line.id
  const fileId = line.media?.fileId
  if (!isSpoken(line) || messageId === undefined || fileId === undefined) {
    return null
  }
  const entry = entryOf(model, chatId, line)
  const source = recogniserFor(
    model.speech.settings,
    canInChat(model, chatId, 'speechToText'),
  )
  if (source === undefined && entry === undefined) {
    return null
  }
  const open = entry?.shown === true
  return h.button
    .class(
      `tg-speech-button flex size-[30px] shrink-0 cursor-pointer items-center justify-center rounded-[8px] border-0 [&_svg]:size-[18px] ${
        place === 'voice'
          ? 'bg-(--listen-bar) text-(--listen-accent)'
          : 'absolute bottom-0 left-0 z-2 bg-[rgba(0,0,0,0.42)] text-white'
      } ${running(entry) ? 'animate-pulse' : ''}`,
    )
    .attrs({
      type: 'button',
      'aria-label': open ? t('Hide text') : t('Show as text'),
      'aria-expanded': open ? 'true' : 'false',
      ...(running(entry) ? { 'aria-busy': 'true' } : {}),
    })
    .on('click', Message.ClickedTranscribe({ chatId, messageId, fileId }))
    .children(speechIcon(h))
}

const LINK =
  'cursor-pointer border-0 bg-transparent p-0 text-[14px] font-medium text-tg-primary group-[.bubble-out]/bubble:text-tg-bubble-meta'

const askedFor = (
  model: Model,
  entry: SpeechEntry,
  h: Html.H<Message>,
): ReadonlyArray<View.Input<Message>> => {
  const { status } = entry
  if (status.kind !== 'needs') {
    return []
  }
  const { language } = status
  if (language === null) {
    return [
      h.p
        .class('m-0')
        .children(
          t(
            'To read voice messages on this device, download the languages you need.',
          ),
        ),
      h.button
        .class(LINK)
        .attr('type', 'button')
        .on('click', Message.OpenedSpeechSettings())
        .children(t('Choose languages')),
    ]
  }
  const row = model.speech.settings?.languages.find(
    each => each.language === language,
  )
  const name = languageName(language)
  return [
    h.p
      .class('m-0')
      .children(t('This is in {name}, which is not downloaded yet.', { name })),
    row !== undefined && row.downloading !== null
      ? h.span
          .class('text-[14px]')
          .attr('role', 'status')
          .children(progressLabel(row))
      : h.button
          .class(LINK)
          .attr('type', 'button')
          .on('click', Message.ClickedSpeechDownload({ language }))
          .children(
            t('Download {name} ({size})', {
              name,
              size: sizeLabel(status.bytes),
            }),
          ),
  ]
}

/** "Transcribe again as…": for a message whose language was heard wrongly. */
const readAgain = (
  model: Model,
  entry: SpeechEntry,
  h: Html.H<Message>,
): View.Input<Message> => {
  const languages = otherLanguages(model.speech.settings, entry)
  if (languages.length === 0) {
    return null
  }
  const key = speechKey(entry.place)
  return h.select
    .key('again')
    .class(
      'mt-1 block max-w-full cursor-pointer appearance-none border-0 bg-transparent p-0 text-[12px] text-tg-muted outline-offset-2 group-[.bubble-out]/bubble:text-tg-bubble-meta',
    )
    .attr('aria-label', t('Transcribe again as'))
    .value('')
    .on('change', ({ value }) =>
      Message.ChoseSpokenLanguage({ key, language: value }),
    )
    .children(
      h.option.attr('value', '').children(t('Transcribe again as…')),
      ...languages.map(language =>
        h.option
          .key(language)
          .attr('value', language)
          .children(languageName(language)),
      ),
    )
}

/** What a recording says, or how far that is, under it. */
export const speechText = (
  model: Model,
  chatId: string,
  line: ChatLine,
  h: Html.H<Message>,
): View.Input<Message> => {
  const entry = entryOf(model, chatId, line)
  if (entry === undefined || !entry.shown) {
    return null
  }
  const { status } = entry
  const stop = h.button
    .class(LINK)
    .attrs({ type: 'button', 'aria-label': t('Stop reading') })
    .on(
      'click',
      Message.ClickedStopTranscribing({ key: speechKey(entry.place) }),
    )
    .children(t('Stop'))
  const waiting = (label: string) => [
    h.span.class('opacity-70').attr('role', 'status').children(label),
    ' ',
    stop,
  ]
  return h.div
    .class(
      'tg-speech-text mt-1 max-w-[22rem] text-[15px] whitespace-pre-wrap select-text [overflow-wrap:anywhere] group-[.tg-bare]/bubble:rounded-[12px] group-[.tg-bare]/bubble:bg-tg-panel group-[.tg-bare]/bubble:px-[10px] group-[.tg-bare]/bubble:py-[6px]',
    )
    .attrs({ role: 'note', 'aria-label': t('Voice message as text') })
    .children(
      ...(status.kind === 'done'
        ? [status.transcript.text]
        : status.kind === 'asked'
          ? waiting(t('Reading…'))
          : status.kind === 'waiting'
            ? waiting(t('Waiting for the one before…'))
            : status.kind === 'working'
              ? [
                  status.text === '' ? null : `${status.text} `,
                  ...waiting(
                    t('Reading… {percent}%', {
                      percent: Math.round(status.done * 100),
                    }),
                  ),
                ]
              : status.kind === 'needs'
                ? askedFor(model, entry, h)
                : status.kind === 'noWords'
                  ? [
                      h.span
                        .class('italic opacity-70')
                        .children(t('No words recognized.')),
                    ]
                  : status.kind === 'failed'
                    ? [
                        h.span
                          .class('text-tg-danger')
                          .attr('role', 'alert')
                          .children(told(status.why)),
                      ]
                    : []),
      readAgain(model, entry, h),
    )
}

// Settings

/** "Telegram and WhatsApp". */
const together = (names: ReadonlyArray<string>): string =>
  new Intl.ListFormat(locale(), { type: 'conjunction' }).format(names)

const NOTE = 'm-0 px-3 pb-2 text-[13px] text-tg-muted'
const HEAD = 'm-0 px-3 pt-3 pb-1 text-[14px] font-semibold text-tg-primary'

const progressLabel = (row: SpeechLanguage): string =>
  t('Downloading… {done} of {size}', {
    done: sizeLabel(row.downloading ?? 0),
    size: sizeLabel(row.bytes),
  })

const languageRow = (
  settings: SpeechSettings,
  row: SpeechLanguage,
  h: Html.H<Message>,
): View.Input<Message> => {
  const name = languageName(row.language)
  const others = row.together
    .filter(each => each !== row.language)
    .map(languageName)
  const size = sizeLabel(row.bytes + (row.here ? 0 : settings.helpers))
  const detail =
    row.downloading !== null
      ? progressLabel(row)
      : row.here
        ? row.update
          ? t('A newer model is there, {size}', { size })
          : t('On this device')
        : others.length === 0
          ? size
          : t('{size}, with {others}', { size, others: others.join(', ') })
  const action = (label: string, message: Message) =>
    h.button
      .class(`${LINK} shrink-0`)
      .attrs({ type: 'button', 'aria-label': `${label} ${name}` })
      .on('click', message)
      .children(label)
  const { language } = row
  return h.div
    .key(language)
    .class('rounded-xl px-3 py-2 hover:bg-tg-hover')
    .attrs({ role: 'listitem', 'data-language': language })
    .children(
      h.div.class('flex items-center gap-3').children(
        row.here
          ? h.input
              .class('size-4 shrink-0 cursor-pointer accent-(--tg-primary)')
              .attrs({
                type: 'checkbox',
                'aria-label': t('Only {name}', { name }),
              })
              .prop('checked', row.picked)
              .on(
                'change',
                Message.ChoseSpeech({ choice: { kind: 'pick', language } }),
              )
          : null,
        h.div.class('min-w-0 flex-1').children(
          h.span.class('block text-[15px]').children(name),
          h.span
            .class('block text-[13px] text-tg-muted')
            .attrs(row.downloading === null ? {} : { role: 'status' })
            .children(detail),
        ),
        row.downloading !== null
          ? action(t('Stop'), Message.ClickedStopSpeechDownload({ language }))
          : row.here && !row.update
            ? null
            : action(
                row.here ? t('Update') : t('Download'),
                Message.ClickedSpeechDownload({ language }),
              ),
      ),
      row.here && row.variants.length > 1
        ? h.div
            .class('mt-1 flex flex-wrap gap-1')
            .attrs({
              role: 'radiogroup',
              'aria-label': t('{name} is written', { name }),
            })
            .children(
              ...row.variants.map(code =>
                h.button
                  .key(code)
                  .class(
                    `cursor-pointer rounded-full border-0 px-2.5 py-1 text-[13px] ${code === row.variant ? 'bg-tg-primary text-white' : 'bg-tg-hover text-tg-text'}`,
                  )
                  .attrs({
                    type: 'button',
                    role: 'radio',
                    'aria-checked': code === row.variant ? 'true' : 'false',
                  })
                  .on(
                    'click',
                    Message.ChoseSpeech({
                      choice: { kind: 'variant', language, code },
                    }),
                  )
                  .children(variantName(code)),
              ),
            )
        : null,
    )
}

/** The networks among the accounts that recognise speech themselves. */
const recognisers = (model: Model): ReadonlyArray<string> => [
  ...new Set(
    model.accounts
      .filter(account => canInChat(model, `${account.id}:`, 'speechToText'))
      .map(account => networkName[account.network]),
  ),
]

const sourceRow = (
  settings: SpeechSettings,
  source: 'device' | 'network',
  label: string,
  detail: string,
  h: Html.H<Message>,
) =>
  h.button
    .class(
      'flex w-full cursor-pointer items-center gap-3 rounded-xl border-0 bg-transparent px-3 py-2 text-left text-tg-text hover:bg-tg-hover',
    )
    .attrs({
      type: 'button',
      role: 'radio',
      'aria-checked': settings.source === source ? 'true' : 'false',
      'aria-label': label,
    })
    .on('click', Message.ChoseSpeech({ choice: { kind: 'source', source } }))
    .children(
      h.span
        .class(
          `size-4 shrink-0 rounded-full border-2 ${settings.source === source ? 'border-[5px] border-tg-primary' : 'border-tg-muted'}`,
        )
        .attr('aria-hidden', 'true'),
      h.span
        .class('min-w-0 flex-1')
        .children(
          h.span.class('block text-[15px]').children(label),
          h.span.class('block text-[13px] text-tg-muted').children(detail),
        ),
    )

const deleteRow = (
  model: Model,
  settings: SpeechSettings,
  h: Html.H<Message>,
) => {
  const danger =
    'cursor-pointer border-0 bg-transparent px-3 py-2 text-left text-[15px] text-tg-danger'
  return h.div.class('flex flex-col items-start').children(
    settings.used === 0
      ? null
      : model.speech.deleting
        ? h.div.class('flex items-center').children(
            h.button
              .class(danger)
              .attr('type', 'button')
              .on('click', Message.ConfirmedDeleteSpeech())
              .children(t('Delete {size}', { size: sizeLabel(settings.used) })),
            h.button
              .class(`${LINK} px-3 py-2`)
              .attr('type', 'button')
              .on('click', Message.CancelledDeleteSpeech())
              .children(t('Cancel')),
          )
        : h.button
            .class(danger)
            .attr('type', 'button')
            .on('click', Message.ClickedDeleteSpeech())
            .children(t('Delete all languages')),
    settings.kept === 0
      ? null
      : h.button
          .class(danger)
          .attr('type', 'button')
          .on('click', Message.ClickedForgetTexts())
          .children(
            settings.kept === 1
              ? t('Forget the text kept')
              : tCount(
                  settings.kept,
                  'Forget the {count} text kept',
                  'Forget the {count} texts kept',
                ),
          ),
  )
}

/** Settings' Transcription tab. */
export const speechSettings = (model: Model, h: Html.H<Message>) => {
  const { settings, query } = model.speech
  if (settings === null) {
    return h.p
      .class(`${NOTE} pt-3`)
      .children(
        t('Voice messages are read as text in the apps, not in a browser.'),
      )
  }
  const networks = recognisers(model)
  const source =
    networks.length === 0
      ? []
      : [
          h.h3.class(HEAD).children(t('Voice messages are read by')),
          h.div
            .attrs({ role: 'radiogroup', 'aria-label': t('Who reads them') })
            .children(
              sourceRow(
                settings,
                'device',
                t('This device'),
                settings.available
                  ? t('The recordings stay here. Works offline.')
                  : t('This build has no recognizer of its own.'),
                h,
              ),
              sourceRow(
                settings,
                'network',
                t("{networks}'s servers", { networks: together(networks) }),
                [
                  t(
                    'In {networks} chats only; other chats are read on this device.',
                    { networks: networks.join(' and ') },
                  ),
                  ...model.accounts.flatMap(account => {
                    const known = model.speech.allowances[account.id]
                    return known === undefined ? [] : [allowanceLabel(known)]
                  }),
                ]
                  .filter(part => part !== '')
                  .join(' '),
                h,
              ),
            ),
        ]
  if (!settings.available) {
    return h.div
      .key('speech')
      .children(
        ...source,
        h.p
          .class(`${NOTE} pt-3`)
          .children(t('This build cannot read voice messages on the device.')),
      )
  }
  const rows = listedLanguages(settings, query)
  return h.div.key('speech').children(
    ...source,
    h.h3.class(HEAD).children(t('Languages')),
    h.p
      .class(NOTE)
      .children(
        t(
          'Downloaded from Telegram on Hugging Face when you press Download, and used on this device only.',
        ),
      ),
    switchRow(
      speechIcon(h),
      t('Auto-Detect'),
      t('Hears which language it is. Off: only the languages ticked below.'),
      settings.autoDetect,
      Message.ChoseSpeech({ choice: autoChoice(settings) }),
      h,
    ),
    settings.failed === null
      ? null
      : h.p
          .class('m-0 px-3 pb-2 text-[13px] text-tg-danger')
          .attr('role', 'alert')
          .children(settings.failed),
    h.input
      .class(
        'mx-3 mb-1 w-[calc(100%-1.5rem)] rounded-lg border border-tg-border bg-transparent px-3 py-1.5 text-[15px] text-tg-text',
      )
      .attrs({
        type: 'search',
        placeholder: t('Search languages'),
        'aria-label': t('Search languages'),
      })
      .value(query)
      .on('input', ({ value }) => Message.ChangedSpeechQuery({ query: value })),
    h.div
      .attrs({ role: 'list', 'aria-label': t('Languages') })
      .children(...rows.map(row => languageRow(settings, row, h))),
    deleteRow(model, settings, h),
  )
}

/** The switch turned: off picks a language that is here, the first. */
const autoChoice = (settings: SpeechSettings) => {
  const here = settings.languages.find(each => each.here)
  return settings.autoDetect && here !== undefined
    ? { kind: 'pick' as const, language: here.language }
    : { kind: 'detect' as const }
}
