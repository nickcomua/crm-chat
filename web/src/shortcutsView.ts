/**
 * Settings, Shortcuts: every keyboard shortcut (`shortcuts.ts`) with its
 * keys. A click on keys waits for new ones, "Add" for more, and each can be
 * cleared, turned off or put back. Two that take the same keys say so.
 */
import * as Option from 'effect/Option'
import type { Html } from 'effect/ui/html'

import type { Model } from './main'
import { Message } from './message'
import { isDesktop } from './shortcutActions'
import {
  SHORTCUTS,
  clashesOf,
  isChanged,
  isOff,
  keysLabel,
  keysNow,
} from './shortcuts'
import { t } from './words'

const smallButton =
  'cursor-pointer rounded-md border-0 bg-transparent px-1.5 py-0.5 text-[13px] text-tg-primary hover:bg-tg-hover'

const keysClass = (waiting: boolean, off: boolean) =>
  `cursor-pointer rounded-md border px-2 py-0.5 text-[13px] ${
    waiting
      ? 'border-tg-primary bg-transparent text-tg-primary'
      : `border-tg-border bg-tg-hover ${off ? 'text-tg-muted line-through' : 'text-tg-text'}`
  }`

const shortcutRow = (
  model: Model,
  { id, title }: (typeof SHORTCUTS)[number],
  h: Html.H<Message>,
) => {
  const { shortcuts } = model.settings
  const capture = Option.getOrUndefined(
    Option.filter(model.shortcutCapture, ({ action }) => action === id),
  )
  const off = isOff(shortcuts, id)
  const keys = keysNow(shortcuts, id)
  const clashes = clashesOf(shortcuts, id, isDesktop(model))
  const waiting = h.button
    .key('waiting')
    .class(keysClass(true, false))
    .attrs({
      type: 'button',
      'aria-label': t('Stop waiting for keys: {title}', { title: t(title) }),
    })
    .on('click', Message.CancelledShortcutKeys())
    .children(t('Press keys…'))
  return h.li
    .key(id)
    .class('px-3 py-1.5')
    .attrs({ 'aria-label': t(title) })
    .children(
      h.div.class('flex items-center gap-2').children(
        h.span
          .class(
            `min-w-0 flex-1 text-[14px] ${off ? 'text-tg-muted' : 'text-tg-text'}`,
          )
          .children(t(title)),
        h.button
          .class(
            `relative h-[1.1rem] w-[2rem] shrink-0 cursor-pointer rounded-full border-0 p-0 ${off ? 'bg-tg-badge-muted' : 'bg-tg-primary'}`,
          )
          .attrs({
            type: 'button',
            role: 'switch',
            'aria-checked': off ? 'false' : 'true',
            'aria-label': t('Use the shortcut: {title}', { title: t(title) }),
          })
          .on('click', Message.ToggledShortcut({ action: id }))
          .children(
            h.span.class(
              `absolute top-[2px] size-[0.85rem] rounded-full bg-white ${off ? 'left-[2px]' : 'left-[1rem]'}`,
            ),
          ),
      ),
      h.div.class('mt-1 flex flex-wrap items-center gap-1.5').children(
        ...keys.map(known =>
          capture?.instead === known
            ? waiting
            : h.button
                .key(known)
                .class(keysClass(false, off))
                .attrs({
                  type: 'button',
                  'aria-label': t('Change {keys}: {title}', {
                    keys: keysLabel(known),
                    title: t(title),
                  }),
                })
                .on(
                  'click',
                  Message.ClickedShortcutKeys({ action: id, instead: known }),
                )
                .children(keysLabel(known)),
        ),
        capture?.instead === ''
          ? waiting
          : h.button
              .key('add')
              .class(smallButton)
              .attrs({
                type: 'button',
                'aria-label': t('Add keys: {title}', { title: t(title) }),
              })
              .on(
                'click',
                Message.ClickedShortcutKeys({ action: id, instead: '' }),
              )
              .children(keys.length === 0 ? t('Set keys') : t('Add')),
        keys.length === 0
          ? null
          : h.button
              .key('clear')
              .class(smallButton)
              .attrs({
                type: 'button',
                'aria-label': t('Clear: {title}', { title: t(title) }),
              })
              .on('click', Message.ClickedClearShortcut({ action: id }))
              .children(t('Clear')),
        isChanged(shortcuts, id)
          ? h.button
              .key('usual')
              .class(smallButton)
              .attrs({
                type: 'button',
                'aria-label': t('Put back the usual keys: {title}', {
                  title: t(title),
                }),
              })
              .on('click', Message.ClickedUsualShortcut({ action: id }))
              .children(t('Reset'))
          : null,
      ),
      capture === undefined || capture.note === ''
        ? null
        : h.p
            .class('m-0 mt-1 text-[13px] text-tg-danger')
            .attr('role', 'alert')
            .children(capture.note),
      ...clashes.map(clash =>
        h.p
          .key(`${clash.keys} ${clash.title}`)
          .class('m-0 mt-1 text-[13px] text-tg-danger')
          .attr('role', 'status')
          .children(
            t('{keys} is also for “{title}”', {
              keys: keysLabel(clash.keys),
              title: t(clash.title),
            }),
          ),
      ),
    )
}

/** The tab of the settings. */
export const shortcutsSettings = (model: Model, h: Html.H<Message>) => {
  const shown = SHORTCUTS.filter(
    ({ desktop }) => desktop !== true || isDesktop(model),
  )
  const groups = [...new Set(shown.map(({ group }) => group))]
  return h.div.key('shortcuts').children(
    h.p
      .class('m-0 px-3 pb-2 text-[13px] text-tg-muted')
      .children(
        t(
          'Click keys and press new ones. While the page waits, Esc leaves them as they are.',
        ),
      ),
    ...groups.map(group =>
      h.section
        .key(group)
        .attr('aria-label', t(group))
        .children(
          h.h3
            .class(
              'm-0 px-3 pt-3 pb-1 text-[13px] font-semibold text-tg-primary',
            )
            .children(t(group)),
          h.ul
            .class('m-0 list-none p-0')
            .children(
              shown
                .filter(shortcut => shortcut.group === group)
                .map(shortcut => shortcutRow(model, shortcut, h)),
            ),
        ),
    ),
    Object.keys(model.settings.shortcuts ?? {}).length === 0
      ? null
      : h.button
          .class(`${smallButton} mx-1.5 mt-3 mb-1 text-[14px]`)
          .attrs({ type: 'button' })
          .on('click', Message.ClickedUsualShortcuts())
          .children(t('Put back all the usual keys')),
  )
}
