import type { Html } from 'effect/ui/html'

import type { Network } from './networks'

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

// Two people: the accounts.
export const usersIcon = <Message>(h: Html.H<Message>) =>
  strokeIcon(
    h,
    'M16 19.5V18a4 4 0 0 0-4-4H6a4 4 0 0 0-4 4v1.5M9 10.5a3.5 3.5 0 1 0 0-7 3.5 3.5 0 0 0 0 7zM22 19.5V18a4 4 0 0 0-3-3.9M15.5 3.6a3.5 3.5 0 0 1 0 6.8',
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

/** The attach menu's Photo or video: a picture with a hill and a sun. */
export const photoIcon = <Message>(h: Html.H<Message>) =>
  strokeIcon(
    h,
    'M4 6a2 2 0 0 1 2-2h12a2 2 0 0 1 2 2v12a2 2 0 0 1-2 2H6a2 2 0 0 1-2-2zM4.5 17l4.5-5 4 4.5 2.5-2.5 4 4M15.5 8.7h.01',
  )

/** The attach menu's File: a sheet with a folded corner. */
export const fileIcon = <Message>(h: Html.H<Message>) =>
  strokeIcon(
    h,
    'M13.5 3.5H7a2 2 0 0 0-2 2v13a2 2 0 0 0 2 2h10a2 2 0 0 0 2-2V9zM13.5 3.5V9H19',
  )

export const voiceIcon = <Message>(h: Html.H<Message>) =>
  strokeIcon(
    h,
    'M12 3.5a3 3 0 0 1 3 3v5a3 3 0 0 1-6 0v-5a3 3 0 0 1 3-3zM6 11.5a6 6 0 0 0 12 0M12 17.5v3',
  )

/** The record button in video mode: a round video message (a camera). */
export const videoMessageIcon = <Message>(h: Html.H<Message>) =>
  strokeIcon(
    h,
    'M4.5 7.5A2 2 0 0 1 6.5 5.5h7a2 2 0 0 1 2 2v9a2 2 0 0 1-2 2h-7a2 2 0 0 1-2-2zM15.5 10.5l4-2.5v8l-4-2.5',
  )

/** The other camera: Telegram's flip while a round video records. */
/** The attach menu's Camera. */
export const cameraIcon = <Message>(h: Html.H<Message>) =>
  strokeIcon(
    h,
    'M4 8.5A2 2 0 0 1 6 6.5h2l1.5-2h5l1.5 2h2a2 2 0 0 1 2 2v9a2 2 0 0 1-2 2H6a2 2 0 0 1-2-2zM15.2 13a3.2 3.2 0 1 1-6.4 0 3.2 3.2 0 0 1 6.4 0z',
  )

export const videoIcon = <Message>(h: Html.H<Message>) =>
  strokeIcon(
    h,
    'M3.5 8a2 2 0 0 1 2-2H14a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H5.5a2 2 0 0 1-2-2zM16 10.5l4.5-2.5v8L16 13.5z',
  )

/** Music: a pair of joined notes. */
export const musicIcon = <Message>(h: Html.H<Message>) =>
  strokeIcon(
    h,
    'M9 17.5V5.5l10-2v12M9 17.5a2.5 2.5 0 1 1-5 0 2.5 2.5 0 0 1 5 0zM19 15.5a2.5 2.5 0 1 1-5 0 2.5 2.5 0 0 1 5 0z',
  )

export const plusIcon = <Message>(h: Html.H<Message>) =>
  strokeIcon(h, 'M12 5.5v13M5.5 12h13', 'size-4')

export const linkIcon = <Message>(h: Html.H<Message>) =>
  strokeIcon(
    h,
    'M10 14a4 4 0 0 0 5.7 0l3-3A4 4 0 0 0 13 5.3l-1 1M14 10a4 4 0 0 0-5.7 0l-3 3A4 4 0 0 0 11 18.7l1-1',
  )

export const shuffleIcon = <Message>(h: Html.H<Message>) =>
  strokeIcon(
    h,
    'M4 7h2.5c1.5 0 2.8.7 3.7 2l3.6 6c.9 1.3 2.2 2 3.7 2H20M4 17h2.5c1.5 0 2.8-.7 3.7-2M13.8 9c.9-1.3 2.2-2 3.7-2H20M17.5 4.5 20 7l-2.5 2.5M17.5 14.5 20 17l-2.5 2.5',
  )

export const repeatIcon = <Message>(h: Html.H<Message>) =>
  strokeIcon(
    h,
    'M4.5 12V10a3 3 0 0 1 3-3h12M17 4.5 19.5 7 17 9.5M19.5 12v2a3 3 0 0 1-3 3h-12M7 19.5 4.5 17 7 14.5',
  )

/** What plays next, and playlists: lines and a note. */
export const queueIcon = <Message>(h: Html.H<Message>) =>
  strokeIcon(
    h,
    'M4 6.5h16M4 11.5h9M4 16.5h6M20 10.5v7M20 17.5a2 2 0 1 1-4 0 2 2 0 0 1 4 0z',
  )

export const switchCameraIcon = <Message>(h: Html.H<Message>) =>
  strokeIcon(
    h,
    'M4 8.5A2 2 0 0 1 6 6.5h2l1.5-2h5l1.5 2h2a2 2 0 0 1 2 2v9a2 2 0 0 1-2 2H6a2 2 0 0 1-2-2zM9 13.5a3 3 0 0 0 5.2 2M15 12.5a3 3 0 0 0-5.2-2M14.2 15.5V17M9.8 10.5V9',
  )

/** A recording that goes on hands-free once dragged up to this. */
export const lockIcon = <Message>(h: Html.H<Message>) =>
  strokeIcon(
    h,
    'M7.5 11V8a4.5 4.5 0 0 1 9 0v3M6.5 11h11a1 1 0 0 1 1 1v7a1 1 0 0 1-1 1h-11a1 1 0 0 1-1-1v-7a1 1 0 0 1 1-1z',
    'size-4',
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

/** A channel: a megaphone. */
export const channelIcon = <Message>(h: Html.H<Message>) =>
  strokeIcon(
    h,
    'M4 10v4h3l8 4.5v-13L7 10H4zM18 9.5a3.5 3.5 0 0 1 0 5M8 14l1.5 5',
  )

export const folderIcon = <Message>(h: Html.H<Message>) =>
  strokeIcon(h, 'M3.5 6.5h6l2 2.5h9v10h-17z')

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

/** A report: a warning in an octagon. */
export const spamIcon = <Message>(h: Html.H<Message>) =>
  strokeIcon(
    h,
    'M8.3 3.5h7.4l5.2 5.2v7.4l-5.2 5.2H8.3l-5.2-5.2V8.7zM12 8v5M12 16.2v.1',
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

export const replyIcon = <Message>(h: Html.H<Message>) =>
  strokeIcon(
    h,
    'M10 8.5V5L3.5 11l6.5 6v-3.6c5 0 8.2 1.4 10.5 4.6-.9-4.8-3.8-9-10.5-9.5z',
  )

export const quoteIcon = <Message>(h: Html.H<Message>) =>
  strokeIcon(h, 'M4 5v14M8.5 7H20M8.5 12H20M8.5 17h7')

export const forwardIcon = <Message>(h: Html.H<Message>) =>
  strokeIcon(
    h,
    'M14 8.5V5l6.5 6-6.5 6v-3.6c-5 0-8.2 1.4-10.5 4.6.9-4.8 3.8-9 10.5-9.5z',
  )

export const copyIcon = <Message>(h: Html.H<Message>) =>
  strokeIcon(
    h,
    'M9 9.5h10v11H9zM15 9.5V5.5a1 1 0 0 0-1-1H5a1 1 0 0 0-1 1v10a1 1 0 0 0 1 1h4',
  )

export const editIcon = <Message>(h: Html.H<Message>) =>
  strokeIcon(h, 'M4 20h4L19 9l-4-4L4 16v4zM13.5 6.5l4 4')

export const selectIcon = <Message>(h: Html.H<Message>) =>
  strokeIcon(h, 'M12 21a9 9 0 1 0 0-18 9 9 0 0 0 0 18zM8 12.5l2.7 2.7L16 9.8')

export const downloadIcon = <Message>(h: Html.H<Message>) =>
  strokeIcon(h, 'M12 4v11M7 10.5l5 5 5-5M5 20h14')

export const translateIcon = <Message>(h: Html.H<Message>) =>
  strokeIcon(
    h,
    'M4 5.5h9M8.5 4v1.5c0 4-2 7-5 8.5M6 9c1 2.4 3 4.2 5.5 5M13 20l3.8-9 3.7 9M14.3 17h5',
  )

/** A voice message as text: an arrow into a letter. */
export const speechIcon = <Message>(h: Html.H<Message>) =>
  strokeIcon(h, 'M3 12h7M7.5 9l3 3-3 3M12.5 18.5l4.2-13 4.3 13M14 14.5h5.5')

export const pinIcon = <Message>(h: Html.H<Message>) =>
  strokeIcon(h, 'M9 4h6l-1 5 3.5 3.5H6.5L10 9 9 4zM12 12.5V20')

export const starIcon = <Message>(h: Html.H<Message>) =>
  strokeIcon(
    h,
    'M12 4l2.5 5.1 5.6.8-4.1 4 1 5.6-5-2.7-5 2.7 1-5.6-4.1-4 5.6-.8z',
  )

export const unpinIcon = <Message>(h: Html.H<Message>) =>
  strokeIcon(h, 'M9 4h6l-1 5 3.5 3.5H6.5L10 9 9 4zM12 12.5V20M3 3l18 18')

export const unreadIcon = <Message>(h: Html.H<Message>) =>
  strokeIcon(h, 'M4 6.5h16v11H4zM4 7l8 6 8-6')

export const readIcon = <Message>(h: Html.H<Message>) =>
  strokeIcon(h, 'M3 12.5l4 4 8.5-9M11 15.5l1 1 8.5-9')

export const dayIcon = <Message>(h: Html.H<Message>) =>
  strokeIcon(h, 'M5 6h14v14H5zM5 10h14M9 3.5V7M15 3.5V7M9 14h2v2H9z')

export const filterIcon = <Message>(h: Html.H<Message>) =>
  strokeIcon(h, 'M4 7h16M7 12h10M10 17h4')

export const closeIcon = <Message>(h: Html.H<Message>) =>
  strokeIcon(h, 'M6 6l12 12M18 6 6 18')

/** How many saw a post. */
export const eyeIcon = <Message>(h: Html.H<Message>) =>
  strokeIcon(
    h,
    'M2.5 12S6 5.5 12 5.5 21.5 12 21.5 12 18 18.5 12 18.5 2.5 12 2.5 12zM12 9.2a2.8 2.8 0 1 0 0 5.6 2.8 2.8 0 0 0 0-5.6z',
  )

export const previousIcon = <Message>(
  h: Html.H<Message>,
  className = 'size-9',
) => strokeIcon(h, 'M15 5l-7 7 7 7', className)

export const nextIcon = <Message>(h: Html.H<Message>, className = 'size-9') =>
  strokeIcon(h, 'M9 5l7 7-7 7', className)

/** A message's place in its chat: a speech bubble with an arrow in it. */
export const showInChatIcon = <Message>(h: Html.H<Message>) =>
  strokeIcon(h, 'M4 5h16v11H9l-5 4V5zM9 10.5h6M13 8.5l2 2-2 2')

export const upIcon = <Message>(h: Html.H<Message>) =>
  strokeIcon(h, 'M6 15l6-6 6 6')

/** To the very first message: a double chevron up, as to the top. */
export const firstIcon = <Message>(h: Html.H<Message>) =>
  strokeIcon(h, 'M6 12l6-6 6 6M6 18l6-6 6 6')

export const downIcon = <Message>(h: Html.H<Message>) =>
  strokeIcon(h, 'M6 9l6 6 6-6')

export const heartIcon = <Message>(h: Html.H<Message>) =>
  strokeIcon(
    h,
    'M12 20C5.5 15.4 3.5 12 3.5 9A4.4 4.4 0 0 1 12 7.4 4.4 4.4 0 0 1 20.5 9c0 3-2 6.4-8.5 11z',
  )

export const ghostIcon = <Message>(h: Html.H<Message>) =>
  strokeIcon(
    h,
    'M5 20V10a7 7 0 0 1 14 0v10l-2.3-1.7L14.3 20 12 18.3 9.7 20l-2.4-1.7zM9.5 10.5h.01M14.5 10.5h.01',
  )

export const streamIcon = <Message>(h: Html.H<Message>) =>
  strokeIcon(h, 'M3 6.5h18v11H3zM8 21h8M12 17.5V21M8.5 10l7 4M15.5 10l-7 4')

export const stickerIcon = <Message>(h: Html.H<Message>) =>
  strokeIcon(
    h,
    'M20.5 12.5a8.5 8.5 0 1 1-8.5-8.5h1.5l7 7v1.5zM13.5 4v4a3 3 0 0 0 3 3h4M9 13.5s1 1.5 3 1.5',
  )

const fillIcon = <Message>(
  h: Html.H<Message>,
  d: string,
  className = 'size-5',
) =>
  h.svg
    .class(className)
    .attrs({
      viewBox: '0 0 24 24',
      fill: 'currentColor',
      'aria-hidden': 'true',
    })
    .children(h.path.attr('d', d))

export const playIcon = <Message>(h: Html.H<Message>) =>
  fillIcon(
    h,
    'M8 5.5v13a1 1 0 0 0 1.5.86l10.5-6.5a1 1 0 0 0 0-1.72L9.5 4.64A1 1 0 0 0 8 5.5z',
  )

export const pauseIcon = <Message>(h: Html.H<Message>) =>
  fillIcon(h, 'M7 5h3.5v14H7zM13.5 5H17v14h-3.5z')

export const nextTrackIcon = <Message>(h: Html.H<Message>) =>
  fillIcon(
    h,
    'M5 6.2v11.6a.8.8 0 0 0 1.2.7l8.6-5.8a.8.8 0 0 0 0-1.4L6.2 5.5a.8.8 0 0 0-1.2.7zM16.5 5.5H19v13h-2.5z',
  )

export const previousTrackIcon = <Message>(h: Html.H<Message>) =>
  fillIcon(
    h,
    'M19 6.2v11.6a.8.8 0 0 1-1.2.7l-8.6-5.8a.8.8 0 0 1 0-1.4l8.6-5.8a.8.8 0 0 1 1.2.7zM5 5.5h2.5v13H5z',
  )

type Glyph = {
  readonly viewBox: string
  readonly parts: ReadonlyArray<{ readonly d: string; readonly ring?: true }>
}

/**
 * Each network's mark: a plain one-colour shape drawn for this page, not the
 * network's own artwork. Parts are filled; a part with `ring` is a stroke.
 */
const networkGlyphs: Readonly<Record<Network, Glyph>> = {
  // A paper plane.
  telegram: {
    viewBox: '14.5 15.5 36 36',
    parts: [
      {
        d: 'M16.8 32.4 46.2 19.4c1.3-.6 2.6.7 2.1 2.1L41.2 46c-.3 1.3-1.8 1.8-2.8 1l-7.6-4.8-4 3.8c-.5.4-1.2.2-1.3-.4l-.5-6.4 15-13.4-18.6 11.6-6.4-2.2c-1.4-.5-1.4-2.4.2-2.8z',
      },
    ],
  },
  // A round speech bubble with a handset in it.
  whatsapp: {
    viewBox: '0 0 24 24',
    parts: [
      {
        d: 'M12 3.2a8.8 8.8 0 0 0-7.6 13.2L3.3 20.7l4.4-1.1A8.8 8.8 0 1 0 12 3.2z',
        ring: true,
      },
      {
        d: 'M9.2 7.6c.3-.3.8-.3 1 .1l.9 1.9c.1.3 0 .6-.2.8l-.6.6c.6 1.3 1.6 2.3 2.9 2.9l.6-.6c.2-.2.5-.3.8-.2l1.9.9c.4.2.5.7.1 1-.9.9-2.2 1.2-3.3.7-2.2-1-3.9-2.7-4.9-4.9-.5-1.1-.2-2.4.8-3.2z',
      },
    ],
  },
  // A camera: a rounded square, its lens and a dot.
  instagram: {
    viewBox: '0 0 24 24',
    parts: [
      {
        d: 'M7.5 3.5h9a4 4 0 0 1 4 4v9a4 4 0 0 1-4 4h-9a4 4 0 0 1-4-4v-9a4 4 0 0 1 4-4z',
        ring: true,
      },
      { d: 'M12 8.2a3.8 3.8 0 1 1 0 7.6 3.8 3.8 0 0 1 0-7.6z', ring: true },
      { d: 'M16.9 5.9a1.2 1.2 0 1 1 0 2.4 1.2 1.2 0 0 1 0-2.4z' },
    ],
  },
  // A speech bubble with a zigzag cut through it.
  messenger: {
    viewBox: '0 0 24 24',
    parts: [
      {
        d: 'M12 2.6c-5.4 0-9.4 3.9-9.4 9 0 2.8 1.2 5.1 3.2 6.7v3.2l3-1.6c1 .3 2.1.4 3.2.4 5.4 0 9.4-3.9 9.4-9s-4-8.7-9.4-8.7zM6.6 14.6l4-4.3 2.3 2.1 4.5-2.6-4 4.3-2.3-2.1z',
      },
    ],
  },
  // A round-eared face with two eyes, like a game controller.
  discord: {
    viewBox: '0 0 24 24',
    parts: [
      {
        d: 'M18.9 5.6a16 16 0 0 0-4-1.3l-.5 1a14.7 14.7 0 0 0-4.8 0l-.5-1a16 16 0 0 0-4 1.3C2.6 9.3 1.9 12.9 2.2 16.5a16 16 0 0 0 4.9 2.5l1-1.6a10 10 0 0 1-1.6-.8l.4-.3a11.4 11.4 0 0 0 10.2 0l.4.3a10 10 0 0 1-1.6.8l1 1.6a16 16 0 0 0 4.9-2.5c.4-4.2-.7-7.8-2.9-10.9zM9.1 11.6a1.7 1.8 0 1 1 0 3.6 1.7 1.8 0 0 1 0-3.6zM14.9 11.6a1.7 1.8 0 1 1 0 3.6 1.7 1.8 0 0 1 0-3.6z',
      },
    ],
  },
  // A round speech bubble with a padlock in it.
  signal: {
    viewBox: '0 0 24 24',
    parts: [
      {
        d: 'M12 3.2a8.8 8.8 0 0 0-7.6 13.2L3.3 20.7l4.4-1.1A8.8 8.8 0 1 0 12 3.2z',
        ring: true,
      },
      { d: 'M9.9 11V9.6a2.1 2.1 0 0 1 4.2 0V11', ring: true },
      {
        d: 'M8.9 10.8h6.2a.7.7 0 0 1 .7.7v3.7a.7.7 0 0 1-.7.7H8.9a.7.7 0 0 1-.7-.7v-3.7a.7.7 0 0 1 .7-.7z',
      },
    ],
  },
  // A phone's text: a square speech bubble with three lines.
  googlemessages: {
    viewBox: '0 0 24 24',
    parts: [
      {
        d: 'M5.5 3h13A2.5 2.5 0 0 1 21 5.5v9a2.5 2.5 0 0 1-2.5 2.5H8l-5 4.5v-16A2.5 2.5 0 0 1 5.5 3zM7 6.2v1.6h10V6.2zM7 9.2v1.6h10V9.2zM7 12.2v1.6h6V12.2z',
      },
    ],
  },
  // Two people talking: a bubble in front of another.
  googlechat: {
    viewBox: '0 0 24 24',
    parts: [
      {
        d: 'M4.5 3h10A2 2 0 0 1 16.5 5v1H9a3.5 3.5 0 0 0-3.5 3.5V13L2.5 15.5V5a2 2 0 0 1 2-2z',
      },
      {
        d: 'M9 7.5h10.5a2 2 0 0 1 2 2V21l-3.5-3H9a2 2 0 0 1-2-2V9.5a2 2 0 0 1 2-2z',
      },
    ],
  },
  // A channel's sign.
  slack: {
    viewBox: '0 0 24 24',
    parts: [
      {
        d: 'M9.8 3.8 7.4 20.2M16.6 3.8l-2.4 16.4M4.2 9h16.4M3.4 15h16.4',
        ring: true,
      },
    ],
  },
  // A briefcase.
  linkedin: {
    viewBox: '0 0 24 24',
    parts: [
      {
        d: 'M9 6V4.5A1.5 1.5 0 0 1 10.5 3h3A1.5 1.5 0 0 1 15 4.5V6h4a2 2 0 0 1 2 2v3.5l-7 2V12h-4v1.5l-7-2V8a2 2 0 0 1 2-2zm1.8 0h2.4V4.8h-2.4zM3 13.4l7 2V17h4v-1.6l7-2V18a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z',
      },
    ],
  },
  // Two crossed strokes.
  x: {
    viewBox: '0 0 24 24',
    parts: [{ d: 'M5 4.5 19 19.5M19 4.5 5 19.5', ring: true }],
  },
  // A music note.
  tiktok: {
    viewBox: '0 0 24 24',
    parts: [
      {
        d: 'M13.6 3h3a4.6 4.6 0 0 0 4 4v3a7.6 7.6 0 0 1-4-1.2v6.3a6 6 0 1 1-6-6v3.1a2.9 2.9 0 1 0 3 2.9z',
      },
    ],
  },
}

/**
 * A network's mark in the current colour: on a chat's avatar (its badge),
 * on the network's chat-list tab and in Add account.
 */
export const networkIcon = <Message>(
  h: Html.H<Message>,
  network: Network,
  className = 'size-5',
) => {
  const glyph = networkGlyphs[network]
  return h.svg
    .class(className)
    .attrs({
      viewBox: glyph.viewBox,
      fill: 'currentColor',
      'fill-rule': 'evenodd',
      'aria-hidden': 'true',
    })
    .children(
      ...glyph.parts.map(part =>
        part.ring === true
          ? h.path.attrs({
              d: part.d,
              fill: 'none',
              stroke: 'currentColor',
              'stroke-width': '2',
              'stroke-linejoin': 'round',
            })
          : h.path.attr('d', part.d),
      ),
    )
}

export const pencilIcon = <Message>(h: Html.H<Message>) =>
  strokeIcon(h, 'M4 20l1-4.5L16 4.5l3.5 3.5L8.5 19 4 20zM13.5 7l3.5 3.5')

/** A quarter turn clockwise. */
export const turnIcon = <Message>(h: Html.H<Message>) =>
  strokeIcon(h, 'M19.5 12a7.5 7.5 0 1 1-2.2-5.3L19.5 9M19.5 4v5h-5')

export const mirrorIcon = <Message>(h: Html.H<Message>) =>
  strokeIcon(h, 'M12 3v18M9 7v10H3.5zM15 7v10h5.5z')

export const undoIcon = <Message>(h: Html.H<Message>) =>
  strokeIcon(h, 'M8.5 5L4 9.5 8.5 14M4 9.5h10a5.5 5.5 0 0 1 0 11h-3')

/** A loudspeaker: people talk here. */
export const speakerIcon = <Message>(h: Html.H<Message>) =>
  strokeIcon(
    h,
    'M4 9.5v5h3.5L12 18.5v-13L7.5 9.5zM15.5 9a4.5 4.5 0 0 1 0 6M18 6.5a8 8 0 0 1 0 11',
    'size-4',
  )

/** A person. */
export const userIcon = <Message>(h: Html.H<Message>) =>
  strokeIcon(
    h,
    'M12 11.5a4 4 0 1 0 0-8 4 4 0 0 0 0 8zM4.5 20.5c.6-4 3.6-6 7.5-6s6.9 2 7.5 6',
  )

/** What is kept from others. */
export const shieldIcon = <Message>(h: Html.H<Message>) =>
  strokeIcon(
    h,
    'M12 3l7.5 2.8v5.4c0 4.6-3 8-7.5 9.8-4.5-1.8-7.5-5.2-7.5-9.8V5.8z',
  )

/** A drop of paint, half of it full. */
export const paintIcon = <Message>(h: Html.H<Message>) =>
  strokeIcon(
    h,
    'M12 3.5c3.6 4 6 7 6 10.2a6 6 0 0 1-12 0C6 10.5 8.4 7.5 12 3.5zM9 14a3 3 0 0 0 3 3',
  )

export const chatIcon = <Message>(h: Html.H<Message>) =>
  strokeIcon(h, 'M4 5h16v11H9l-5 4V5zM8 9.2h8M8 12.3h5')

/** What is kept on this device. */
export const storeIcon = <Message>(h: Html.H<Message>) =>
  strokeIcon(
    h,
    'M4.5 6.5c0-1.7 3.4-3 7.5-3s7.5 1.3 7.5 3-3.4 3-7.5 3-7.5-1.3-7.5-3zM4.5 6.5v11c0 1.7 3.4 3 7.5 3s7.5-1.3 7.5-3v-11M4.5 12c0 1.7 3.4 3 7.5 3s7.5-1.3 7.5-3',
  )

export const keyboardIcon = <Message>(h: Html.H<Message>) =>
  strokeIcon(
    h,
    'M3.5 6.5h17v11h-17zM7 10h.01M10.3 10h.01M13.7 10h.01M17 10h.01M8 14h8',
  )

/** A QR code: its three corners, and some of its dots. */
export const qrIcon = <Message>(h: Html.H<Message>) =>
  strokeIcon(
    h,
    'M4 4h6v6H4zM14 4h6v6h-6zM4 14h6v6H4zM14 14h2.5v2.5H14zM20 14v2.5M17.5 20H20M14 20h.01',
  )

export const globeIcon = <Message>(h: Html.H<Message>) =>
  strokeIcon(
    h,
    'M12 20.5a8.5 8.5 0 1 0 0-17 8.5 8.5 0 0 0 0 17zM3.5 12h17M12 3.5c5 5 5 12 0 17M12 3.5c-5 5-5 12 0 17',
  )

export const devicesIcon = <Message>(h: Html.H<Message>) =>
  strokeIcon(h, 'M3.5 5h13v9.5h-13zM8 18.5h5M10 14.5v4M16.5 9.5h4v10h-4z')

export const keyIcon = <Message>(h: Html.H<Message>) =>
  strokeIcon(
    h,
    'M8 19.5a4 4 0 1 0 0-8 4 4 0 0 0 0 8zM10.8 12.7l8.7-8.7M16 7.5l2.5 2.5M13 10.5l1.5 1.5',
  )

export const passwordIcon = <Message>(h: Html.H<Message>) =>
  strokeIcon(h, 'M3.5 7.5h17v9h-17zM7.5 12h.01M12 12h.01M16.5 12h.01')

export const blockedIcon = <Message>(h: Html.H<Message>) =>
  strokeIcon(h, 'M12 20.5a8.5 8.5 0 1 0 0-17 8.5 8.5 0 0 0 0 17zM6 6l12 12')

export const logOutIcon = <Message>(h: Html.H<Message>) =>
  strokeIcon(h, 'M13.5 4.5h-8v15h8M10 12h10.5M16.5 8l4 4-4 4')

/** Where one is named: an @. */
export const mentionIcon = <Message>(h: Html.H<Message>) =>
  strokeIcon(
    h,
    'M15.8 12a3.8 3.8 0 1 1-7.6 0 3.8 3.8 0 0 1 7.6 0zM15.8 8.2v5a2.6 2.6 0 0 0 5.2 0V12a9 9 0 1 0-3.6 7.2',
  )

/** One person: a profile. */
export const personIcon = <Message>(h: Html.H<Message>) =>
  strokeIcon(h, 'M12 12a4 4 0 1 0 0-8 4 4 0 0 0 0 8M4.5 20a7.5 7.5 0 0 1 15 0')

/** Stories: a picture with a ring round it. */
export const storyIcon = <Message>(h: Html.H<Message>) =>
  strokeIcon(
    h,
    'M12 16.2a4.2 4.2 0 1 0 0-8.4 4.2 4.2 0 0 0 0 8.4M12 3a9 9 0 0 1 8.6 6.4M20.9 13.2a9 9 0 0 1-6.2 7.4M11 21A9 9 0 0 1 9 3.5',
  )
