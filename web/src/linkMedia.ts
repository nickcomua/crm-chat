/**
 * Link media: the play and download button on TikTok, Instagram, YouTube
 * Shorts and YouTube Music links (docs/plans/networks.md, "Link media"),
 * in the desktop and Android apps. The shell says which links have one
 * from the URL alone; nothing is fetched until the person presses it.
 * Then the shell downloads the media and keeps it with the message
 * (`linkMedia` on the line), where it shows and plays like Telegram's own.
 *
 * State, messages and pure rules; the view and handlers are in
 * `linkMediaView.ts`, the shell's side in desktop/src/linkmedia.rs.
 */
import * as Schema from 'effect/Schema'

import { ChatLine, type Entity } from './chatFace'

/** The sites with a downloader (crates/linkmedia `Site`). */
export const LinkSite = Schema.Literals([
  'tikTok',
  'instagram',
  'youTube',
  'youTubeMusic',
])
export type LinkSite = typeof LinkSite.Type

/** What the page knows of a link: its site, or 'none' (no downloader). */
export const LinkAnswer = Schema.Literals([
  'tikTok',
  'instagram',
  'youTube',
  'youTubeMusic',
  'none',
])
export type LinkAnswer = typeof LinkAnswer.Type

const Target = {
  chatId: Schema.String,
  messageId: Schema.String,
}

export const LinkMediaState = Schema.Struct({
  // Links the shell recognised, by URL: the site, 'none' for a link with
  // no downloader, '' while the shell is asked.
  sites: Schema.Record(
    Schema.String,
    Schema.Literals([...LinkAnswer.literals, '']),
  ),
  // Downloads in progress, by `chatId/messageId`: the first file's id,
  // whose progress the shell reports.
  loading: Schema.Record(Schema.String, Schema.Number),
  // Why a download failed, by `chatId/messageId`.
  failed: Schema.Record(Schema.String, Schema.String),
  // The link pressed last, as `chatId/messageId`: it plays once it is here.
  // Another download that ends meanwhile only shows; '' for none.
  plays: Schema.String,
})
export type LinkMediaState = typeof LinkMediaState.Type

export const initialLinkMedia: LinkMediaState = {
  sites: {},
  loading: {},
  failed: {},
  plays: '',
}

export const linkMediaMessages = {
  // The shell's answer for links: each one's site, or 'none'.
  RecognisedLinks: {
    urls: Schema.Array(Schema.String),
    sites: Schema.Array(LinkAnswer),
  },
  // Play or download on a link: download it and keep it with the message.
  ClickedLinkMedia: { ...Target, url: Schema.String },
  // Downloaded and kept: the message, now with `linkMedia`.
  LoadedLinkMedia: { chatId: Schema.String, line: ChatLine },
  FailedLinkMedia: { ...Target, error: Schema.String },
} as const

export const linkKey = (chatId: string, messageId: string): string =>
  `${chatId}/${messageId}`

/** The sites' names as a button says them. */
export const siteName: Record<LinkSite, string> = {
  tikTok: 'TikTok',
  instagram: 'Instagram',
  youTube: 'YouTube',
  youTubeMusic: 'YouTube Music',
}

const withScheme = (text: string): string =>
  /^[a-z][a-z0-9+.-]*:/i.test(text) ? text : `https://${text}`

const entityUrl = (entity: Entity, text: string): string | undefined =>
  entity.type === 'textUrl'
    ? entity.url
    : entity.type === 'url'
      ? withScheme(text.slice(entity.offset, entity.offset + entity.length))
      : undefined

/**
 * A text line's web links, in order, once each: its link entities, then
 * its preview's link. Telegram marks every link it found in the text.
 */
export const linksOf = (line: ChatLine): ReadonlyArray<string> => {
  if (line.media !== undefined || line.poll !== undefined) {
    return []
  }
  const found = [
    ...(line.entities ?? []).flatMap(entity => {
      const url = entityUrl(entity, line.text)
      return url === undefined ? [] : [url]
    }),
    ...(line.linkPreview === undefined ? [] : [line.linkPreview.url]),
  ].filter(url => /^https?:\/\//i.test(url))
  return [...new Set(found)]
}

/** The line's first link with a downloader, once the shell has said. */
export const downloadableLink = (
  state: LinkMediaState,
  line: ChatLine,
): { url: string; site: LinkSite } | undefined => {
  for (const url of linksOf(line)) {
    const site = state.sites[url]
    if (site !== undefined && site !== '' && site !== 'none') {
      return { url, site }
    }
  }
  return undefined
}

/** Links among `lines` the shell has not been asked about yet. */
export const unaskedLinks = (
  state: LinkMediaState,
  lines: ReadonlyArray<ChatLine>,
): ReadonlyArray<string> => [
  ...new Set(
    lines.flatMap(line => linksOf(line)).filter(url => !(url in state.sites)),
  ),
]

const ITEM = ':link'

/**
 * A message's downloaded items as lines of their own, one per file, so the
 * bubble, the viewer and the Player treat them as any media message: the
 * message's id and `:link<index>`, its media, no text.
 */
export const linkItems = (line: ChatLine): ReadonlyArray<ChatLine> =>
  line.id === undefined || line.linkMedia === undefined
    ? []
    : line.linkMedia.media.map((media, index) => ({
        id: `${line.id}${ITEM}${index}`,
        text: '',
        mine: line.mine,
        time: line.time,
        ...(line.date === undefined ? {} : { date: line.date }),
        ...(line.sender === undefined ? {} : { sender: line.sender }),
        media,
      }))

/** Lines with each downloaded item after its message, for lists of media. */
export const withLinkItems = (
  lines: ReadonlyArray<ChatLine>,
): ReadonlyArray<ChatLine> =>
  lines.some(line => line.linkMedia !== undefined)
    ? lines.flatMap(line => [line, ...linkItems(line)])
    : lines

/**
 * A profile tab's page with downloaded items in place of their messages:
 * the Media tab shows a link's photos and videos, the Music tab its
 * tracks (the client adds those messages to the two tabs' pages). Other
 * tabs, and messages without downloaded media, stay as they are.
 */
export const sharedItems = (
  tab: string,
  lines: ReadonlyArray<ChatLine>,
): ReadonlyArray<ChatLine> => {
  const shows =
    tab === 'media'
      ? (kind: string) => kind === 'photo' || kind === 'video'
      : tab === 'music'
        ? (kind: string) => kind === 'audio'
        : undefined
  return shows === undefined
    ? lines
    : lines.flatMap(line =>
        line.linkMedia === undefined || line.media !== undefined
          ? [line]
          : linkItems(line).filter(
              item => item.media !== undefined && shows(item.media.kind),
            ),
      )
}

/** The message a downloaded item's line belongs to. */
export const linkOwner = (id: string): string | undefined => {
  const at = id.indexOf(ITEM)
  return at < 0 ? undefined : id.slice(0, at)
}
