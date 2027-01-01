/**
 * Every name and picture of somebody is one button that opens their profile
 * (docs/plans/usability.md): the button, somebody's round picture, and a
 * line of words with people in it. Light, as every view uses it; the pages
 * it leads to are whoView.ts and profileView.ts.
 */
import type { View } from 'effect/ui'
import type { Html } from 'effect/ui/html'

import { fileKey, markFor, tintFor } from './chatFace'
import type { Model } from './main'
import { Message } from './message'
import { emojiText } from './richText'
import type { Who } from './whoSchema'
import { t } from './words'

/**
 * For a button with a picture that comes in once loaded: a press stays the
 * button's own. The browser sends no click when what was pressed is replaced
 * before the pointer lifts.
 */
export const PRESS_WHOLE = '*:pointer-events-none'

/**
 * A name or a picture that opens its profile: a button, so the keyboard
 * reaches it, that says so. `rest` is what else a row holds, which then
 * stays its name for a screen reader.
 */
export const whoButton = (
  who: Who,
  classes: string,
  h: Html.H<Message>,
  rest = false,
) => {
  const label = t('Profile of {name}', { name: who.name || t('Someone') })
  return h.button
    .class(`tg-who cursor-pointer ${classes} ${PRESS_WHOLE}`)
    .attrs({
      type: 'button',
      title: label,
      'data-who': who.id,
      ...(rest ? {} : { 'aria-label': label }),
    })
    .on('click', Message.OpenedWho({ who }))
}

/** A name in a line of text: as the text around it, underlined on hover. */
export const NAME =
  'border-0 bg-transparent p-0 text-left [font:inherit] text-inherit hover:underline focus-visible:underline'

/** A whole row that is somebody. */
export const WHO_ROW =
  'flex w-full items-center gap-3 border-0 bg-transparent text-left [font:inherit] text-inherit hover:bg-tg-hover'

/** Somebody's picture, round: their photo, its blur, or their letter. */
export const whoFace = (
  model: Model,
  accountId: string,
  of: {
    readonly name: string
    readonly photo?: number | undefined
    readonly mini?: string | undefined
  },
  sizeClass: string,
  h: Html.H<Message>,
) => {
  const url =
    of.photo === undefined
      ? undefined
      : model.files[fileKey(accountId, of.photo)]
  const image =
    url === undefined || url === '' || url === 'failed'
      ? of.mini === undefined
        ? undefined
        : `data:image/jpeg;base64,${of.mini}`
      : url
  return h.span
    .class(
      `flex ${sizeClass} shrink-0 items-center justify-center overflow-hidden rounded-tg-avatar font-medium text-white ${tintFor('Dialog')}`,
    )
    .children(
      ...(image === undefined
        ? emojiText(markFor(of.name), h)
        : [
            h.img
              .class('block size-full object-cover')
              .attrs({ src: image, alt: '', draggable: 'false' }),
          ]),
    )
}

/**
 * A line of the app's own words with people in it ("Ann added Bob"): each
 * name a button to its profile. `around` draws the words between them, and
 * `called` is shown for the name the words have.
 */
export const whoIn = (
  text: string,
  people: ReadonlyArray<{
    readonly id: string
    readonly name: string
    readonly called?: string
  }>,
  h: Html.H<Message>,
  around: (words: string) => ReadonlyArray<View.Input<Message>> = words =>
    emojiText(words, h),
  accountId?: string,
): Array<View.Input<Message>> => {
  const parts: Array<View.Input<Message>> = []
  // The longer name first: "Ann Lee" is not "Ann" with a word after.
  const left = people
    .filter(person => person.name !== '' && person.id !== '')
    .sort((one, other) => other.name.length - one.name.length)
  let rest = text
  while (rest !== '') {
    const next = left
      .map(person => ({ person, at: rest.indexOf(person.name) }))
      .filter(({ at }) => at >= 0)
      .reduce<{ person: (typeof left)[number]; at: number } | undefined>(
        (first, found) =>
          first === undefined || found.at < first.at ? found : first,
        undefined,
      )
    if (next === undefined) {
      parts.push(...around(rest))
      break
    }
    const { person, at } = next
    const called = person.called ?? person.name
    if (at > 0) {
      parts.push(...around(rest.slice(0, at)))
    }
    parts.push(
      whoButton(
        {
          id: person.id,
          name: called,
          ...(accountId === undefined ? {} : { accountId }),
        },
        `${NAME} inline font-semibold`,
        h,
      ).children(...emojiText(called, h)),
    )
    rest = rest.slice(at + person.name.length)
    // Each is named once.
    left.splice(left.indexOf(person), 1)
  }
  return parts
}
