/**
 * The page of someone this account has no chat with (who.ts). A chat's own
 * profile is `profileView.ts`; both have the same bar on top.
 */
import * as Option from 'effect/Option'
import type { Html } from 'effect/ui/html'

import type { Model } from './main'
import { Message } from './message'
import { networkName, networkOfChat } from './networks'
import { isBusy, relationLabel } from './people'
import { personButtons } from './peopleView'
import { bioOf, bioRow } from './profileBio'
import { profileFrame } from './profileFrame'
import { phoneLabel } from './profileView'
import { emojiText, richText } from './richText'
import { postsGrid } from './storiesView'
import { profileStories } from './storyPlaces'
import { withLinks } from './textLinks'
import { hasPosts } from './who'
import { PRESS_WHOLE, whoFace } from './whoButton'
import type { PersonPage } from './whoSchema'
import { t } from './words'

const wideButton =
  'cursor-pointer rounded-tg-pill border-0 bg-tg-primary px-4 py-1.5 text-[14px] font-medium text-tg-primary-text disabled:opacity-50'

const infoRow = (label: string, value: string, h: Html.H<Message>) =>
  value === ''
    ? null
    : h.div
        .key(label)
        .class('px-4 py-1.5')
        .children(
          h.div
            .class('text-[15px] break-words whitespace-pre-wrap text-tg-text')
            .children(
              ...richText(
                value,
                withLinks(value, undefined),
                () => undefined,
                h,
              ),
            ),
          h.div.class('text-[13px] text-tg-muted').children(label),
        )

const content = (model: Model, page: PersonPage, h: Html.H<Message>) => {
  const { accountId, person, who, status, error } = page
  const shown = person ?? who
  const face = whoFace(
    model,
    accountId,
    { ...who, ...(person ?? {}), name: shown.name },
    'size-[6.5rem] text-[2.25rem]',
    h,
  )
  const relation = person === undefined ? '' : relationLabel[person.relation]
  const network = networkName[networkOfChat(model, `${accountId}:`)]
  return h.div.class('min-h-0 flex-1 overflow-y-auto').children(
    h.div
      .key('head')
      .class('flex flex-col items-center gap-1 px-4 pt-2 pb-3 text-center')
      .children(
        person?.photo === undefined
          ? face
          : h.button
              .class(
                `tg-profile-photo cursor-pointer rounded-tg-avatar border-0 bg-transparent p-0 ${PRESS_WHOLE}`,
              )
              .attrs({ type: 'button', 'aria-label': t('Profile photos') })
              .on('click', Message.ClickedProfilePhotos())
              .children(face),
        h.div
          .class('tg-profile-name mt-2 text-[20px] font-semibold wrap-anywhere')
          .children(...emojiText(shown.name || t('Someone'), h)),
        h.div
          .class('text-[14px] text-tg-muted')
          .children(
            [network, relation === '' ? '' : t(relation)]
              .filter(part => part !== '')
              .join(' · '),
          ),
      ),
    status === 'Loading'
      ? h.p
          .key('loading')
          .class('m-0 px-4 py-3 text-center text-[14px] text-tg-muted')
          .attr('role', 'status')
          .children(t('Loading…'))
      : status === 'Failed'
        ? h.div
            .key('failed')
            .class('px-4 py-3 text-center')
            .children(
              h.p
                .class('m-0 text-[14px] wrap-anywhere text-tg-muted')
                .attr('role', 'status')
                .children(error),
              h.button
                .class(
                  'mt-2 cursor-pointer rounded-tg-pill border-0 bg-tg-hover px-4 py-1.5 text-[14px] text-tg-primary',
                )
                .attrs({ type: 'button' })
                .on('click', Message.ClickedWhoAgain())
                .children(t('Try again')),
            )
        : null,
    person === undefined
      ? null
      : h.div
          .key('info')
          .class('tg-profile-info pb-2')
          .children(
            person.relation === 'me'
              ? null
              : h.div
                  .class('flex flex-wrap justify-center gap-2 px-4 pb-3')
                  .children(
                    h.button
                      .class(wideButton)
                      .attrs({ type: 'button' })
                      .disabled(isBusy(model, accountId, person.user))
                      .on(
                        'click',
                        Message.ClickedPersonMessage({
                          accountId,
                          user: person.user,
                        }),
                      )
                      .children(t('Message##write')),
                    ...personButtons(model, accountId, person, h),
                  ),
            bioRow(bioOf(undefined, person), page.wholeBio, true, h),
            infoRow(
              t('Username'),
              (person.username ?? '') === '' ? '' : `@${person.username}`,
              h,
            ),
            infoRow(
              t('Phone'),
              (person.phones ?? []).map(phoneLabel).join('\n'),
              h,
            ),
            infoRow(t('Link'), person.link ?? '', h),
          ),
    profileStories(model, h),
    person !== undefined && hasPosts(model, accountId)
      ? h.div
          .key('posts')
          .class('tg-profile-tab border-t border-tg-border pb-4')
          .attrs({ role: 'region', 'aria-label': t('Posts') })
          .children(
            h.h3
              .class('m-0 px-4 py-2.5 text-[14px] font-medium')
              .children(t('Posts')),
            postsGrid(model, accountId, h),
          )
      : null,
  )
}

/** The page of someone with no chat here, while it is open. */
export const personPanel = (model: Model, h: Html.H<Message>) =>
  Option.match(model.who.page, {
    onNone: () => null,
    onSome: page => {
      const { panel, bar } = profileFrame(model, h)
      return panel
        .key(`person ${page.accountId} ${page.who.id}`)
        .children(bar, content(model, page, h))
    },
  })
