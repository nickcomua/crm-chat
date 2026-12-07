import type { Html } from 'effect/ui/html'

const strokeIcon = <Message>(
  h: Html.H<Message>,
  d: string,
  className = 'size-5',
) =>
  h.svg
    .class(className)
    .attrs({
      viewBox: '0 0 24 24',
      fill: 'none',
      stroke: 'currentColor',
      'stroke-width': '1.8',
      'stroke-linecap': 'round',
      'stroke-linejoin': 'round',
      'aria-hidden': 'true',
    })
    .children(h.path.attr('d', d))

export const checkIcon = <Message>(h: Html.H<Message>) =>
  strokeIcon(h, 'M5 12.5 9.5 17 19 7.5', 'size-4')

export const checksIcon = <Message>(h: Html.H<Message>) =>
  strokeIcon(h, 'M1.5 12.5 6 17l9.5-9.5M11.5 16l1 1L22 7.5', 'size-4')

export const moonIcon = <Message>(h: Html.H<Message>) =>
  strokeIcon(h, 'M20.5 14.5A8.5 8.5 0 1 1 9.5 3.5a6.8 6.8 0 0 0 11 11z')

export const sunIcon = <Message>(h: Html.H<Message>) =>
  strokeIcon(
    h,
    'M12 16.5a4.5 4.5 0 1 0 0-9 4.5 4.5 0 0 0 0 9zM12 2v2M12 20v2M4.9 4.9l1.4 1.4M17.7 17.7l1.4 1.4M2 12h2M20 12h2M4.9 19.1l1.4-1.4M17.7 6.3l1.4-1.4',
  )

export const bookmarkIcon = <Message>(h: Html.H<Message>) =>
  strokeIcon(h, 'M6.5 3.5h11v17l-5.5-3.8-5.5 3.8z')

/** Saved Messages' avatar: a filled bookmark, sized by the avatar. */
export const savedIcon = <Message>(h: Html.H<Message>) =>
  h.svg
    .class('size-[52%]')
    .attrs({
      viewBox: '0 0 24 24',
      fill: 'currentColor',
      'aria-hidden': 'true',
    })
    .children(
      h.path.attr(
        'd',
        'M6.5 2.5h11A1.5 1.5 0 0 1 19 4v17.2a.6.6 0 0 1-.94.5L12 17.4l-6.06 4.3A.6.6 0 0 1 5 21.2V4a1.5 1.5 0 0 1 1.5-1.5z',
      ),
    )

export const archiveIcon = <Message>(h: Html.H<Message>) =>
  strokeIcon(h, 'M3.5 4.5h17v4h-17zM5 8.5v11h14v-11M10 12.5h4')

export const settingsIcon = <Message>(h: Html.H<Message>) =>
  strokeIcon(
    h,
    'M12 15a3 3 0 1 0 0-6 3 3 0 0 0 0 6zM19.4 15a1.7 1.7 0 0 0 .3 1.8l.1.1a2 2 0 1 1-2.8 2.8l-.1-.1a1.7 1.7 0 0 0-1.8-.3 1.7 1.7 0 0 0-1 1.5V21a2 2 0 1 1-4 0v-.1a1.7 1.7 0 0 0-1.1-1.5 1.7 1.7 0 0 0-1.8.3l-.1.1a2 2 0 1 1-2.8-2.8l.1-.1a1.7 1.7 0 0 0 .3-1.8 1.7 1.7 0 0 0-1.5-1H3a2 2 0 1 1 0-4h.1a1.7 1.7 0 0 0 1.5-1.1 1.7 1.7 0 0 0-.3-1.8l-.1-.1a2 2 0 1 1 2.8-2.8l.1.1a1.7 1.7 0 0 0 1.8.3H9a1.7 1.7 0 0 0 1-1.5V3a2 2 0 1 1 4 0v.1a1.7 1.7 0 0 0 1 1.5 1.7 1.7 0 0 0 1.8-.3l.1-.1a2 2 0 1 1 2.8 2.8l-.1.1a1.7 1.7 0 0 0-.3 1.8V9a1.7 1.7 0 0 0 1.5 1H21a2 2 0 1 1 0 4h-.1a1.7 1.7 0 0 0-1.5 1z',
  )

export const userPlusIcon = <Message>(h: Html.H<Message>) =>
  strokeIcon(
    h,
    'M15 19.5V18a4 4 0 0 0-4-4H6a4 4 0 0 0-4 4v1.5M8.5 10.5a3.5 3.5 0 1 0 0-7 3.5 3.5 0 0 0 0 7zM19 8v6M22 11h-6',
  )

export const refreshIcon = <Message>(h: Html.H<Message>) =>
  strokeIcon(
    h,
    'M20 11a8 8 0 0 0-14.3-4.9L4 8M4 4v4h4M4 13a8 8 0 0 0 14.3 4.9L20 16M20 20v-4h-4',
  )

export const searchIcon = <Message>(h: Html.H<Message>) =>
  strokeIcon(
    h,
    'M10.5 18a7.5 7.5 0 1 1 0-15 7.5 7.5 0 0 1 0 15zM16.2 16.2 21 21',
  )

export const phoneIcon = <Message>(h: Html.H<Message>) =>
  strokeIcon(
    h,
    'M7.5 3.8h2.2l1.1 2.8-1.5 1a11 11 0 0 0 5.1 5.1l1-1.5 2.8 1.1v2.2a1.7 1.7 0 0 1-1.8 1.7A14.2 14.2 0 0 1 5.8 5.6a1.7 1.7 0 0 1 1.7-1.8z',
  )

export const emojiIcon = <Message>(h: Html.H<Message>) =>
  strokeIcon(
    h,
    'M12 21a9 9 0 1 0 0-18 9 9 0 0 0 0 18zM8.5 10.2h.01M15.5 10.2h.01M8.2 14.2a4.2 4.2 0 0 0 7.6 0',
  )

export const attachIcon = <Message>(h: Html.H<Message>) =>
  strokeIcon(
    h,
    'M15.5 7.2 9.2 13.5a2.6 2.6 0 0 1-3.7-3.7l6.4-6.4a4 4 0 0 1 5.7 5.7l-6.6 6.6a5.4 5.4 0 0 1-7.6-7.6L10 1.5',
  )

export const voiceIcon = <Message>(h: Html.H<Message>) =>
  strokeIcon(
    h,
    'M12 3.5a3 3 0 0 1 3 3v5a3 3 0 0 1-6 0v-5a3 3 0 0 1 3-3zM6 11.5a6 6 0 0 0 12 0M12 17.5v3',
  )

export const sendIcon = <Message>(h: Html.H<Message>) =>
  h.svg
    .class('size-5')
    .attrs({
      viewBox: '0 0 24 24',
      fill: 'currentColor',
      'aria-hidden': 'true',
    })
    .children(
      h.path.attr(
        'd',
        'M3.2 11.2 20.4 3.6c.8-.4 1.6.5 1.2 1.3l-3.2 14.2c-.3 1.1-1.6 1.5-2.5.8l-4.4-3.2-2.4 2.3c-.5.5-1.4.2-1.5-.5l-.4-3.4 8.6-7.8-10.6 6.6-3.6-1.2c-1-.4-1-1.8.1-2.1z',
      ),
    )

export const moreIcon = <Message>(h: Html.H<Message>) =>
  h.svg
    .class('size-5')
    .attrs({
      viewBox: '0 0 24 24',
      fill: 'currentColor',
      'aria-hidden': 'true',
    })
    .children(
      h.circle.attrs({ cx: '12', cy: '5.5', r: '1.4' }),
      h.circle.attrs({ cx: '12', cy: '12', r: '1.4' }),
      h.circle.attrs({ cx: '12', cy: '18.5', r: '1.4' }),
    )

export const timerIcon = <Message>(h: Html.H<Message>) =>
  strokeIcon(
    h,
    'M12 21a8 8 0 1 0 0-16 8 8 0 0 0 0 16zM12 9v4l2.5 1.5M9.5 2.5h5',
  )

export const bellIcon = <Message>(h: Html.H<Message>) =>
  strokeIcon(
    h,
    'M6 9.5a6 6 0 0 1 12 0c0 6 2.5 7.5 2.5 7.5h-17S6 15.5 6 9.5zM10.2 20a2 2 0 0 0 3.6 0',
  )

export const bellOffIcon = <Message>(h: Html.H<Message>) =>
  strokeIcon(
    h,
    'M8.6 4.6A6 6 0 0 1 18 9.5c0 3 .6 4.9 1.3 6M17 17H3.5S6 15.5 6 9.5c0-.8.1-1.5.4-2.2M10.2 20a2 2 0 0 0 3.6 0M3 3l18 18',
  )

export const trashIcon = <Message>(h: Html.H<Message>) =>
  strokeIcon(
    h,
    'M4 6.5h16M9.5 6.5V4.5h5v2M6 6.5l1 13.5h10l1-13.5M10 10.5v6M14 10.5v6',
  )

export const infoIcon = <Message>(h: Html.H<Message>) =>
  strokeIcon(h, 'M12 21a9 9 0 1 0 0-18 9 9 0 0 0 0 18zM12 11v5.5M12 7.8h.01')

export const hamburgerIcon = <Message>(h: Html.H<Message>) =>
  strokeIcon(h, 'M4 7h16M4 12h16M4 17h16', 'size-6')

export const backIcon = <Message>(h: Html.H<Message>) =>
  strokeIcon(h, 'M19 12H5M11 6l-6 6 6 6', 'size-6')
