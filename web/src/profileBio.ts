/**
 * What a person says about themself, or a group or channel about itself, in
 * the chat's profile: once, whichever of the two answers has it (the chat's
 * profile, or the person's card).
 */
import type { View } from 'effect/ui'
import type { Html } from 'effect/ui/html'

import type { ProfileInfo } from './chatFace'
import { Message } from './message'
import type { Person } from './people'
import { richText } from './richText'
import { withLinks } from './textLinks'
import { t } from './words'

// More than this shows its first lines, and the rest on a tap.
const LONG = 320
const LINES = 8

/** Whether a bio is long enough to show in part. */
export const isLongBio = (text: string): boolean =>
  text.length > LONG || text.split('\n').length > LINES

/** The bio to show; "" for none. */
export const bioOf = (
  info: ProfileInfo | undefined,
  person: Person | undefined,
): string => {
  const own = info?.bio.trim() ?? ''
  return own === '' ? (person?.bio?.trim() ?? '') : own
}

export const bioRow = (
  text: string,
  // Whether all of a long one is shown.
  whole: boolean,
  ofPerson: boolean,
  h: Html.H<Message>,
): View.Input<Message> => {
  if (text === '') {
    return null
  }
  const long = isLongBio(text)
  return h.div
    .key('bio')
    .class('tg-profile-bio px-4 py-1.5')
    .children(
      h.div
        .class(
          `tg-bio-text text-[15px] whitespace-pre-wrap text-tg-text [overflow-wrap:anywhere] ${long && !whole ? 'line-clamp-6' : ''}`,
        )
        .children(
          ...richText(text, withLinks(text, undefined), () => undefined, h),
        ),
      long
        ? h.button
            .class(
              'cursor-pointer border-0 bg-transparent p-0 text-[14px] font-semibold text-tg-primary hover:underline',
            )
            .attrs({
              type: 'button',
              'aria-expanded': whole ? 'true' : 'false',
            })
            .on('click', Message.ToggledProfileBio())
            .children(whole ? t('Show less') : t('Show more'))
        : null,
      h.div
        .class('text-[13px] text-tg-muted')
        .children(ofPerson ? t('Bio') : t('Description')),
    )
}
