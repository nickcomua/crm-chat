import * as Effect from 'effect/Effect'
import * as Option from 'effect/Option'
import { UiStruct } from 'effect/ui'
import { HtmlLocator, HtmlScene } from 'effect/ui/html/testing'
import { Story } from 'effect/ui/testing'
import { expect, test } from 'vitest'

import { LoadBots } from './botCalls'
import type { ChatLine, Media, StoredFace } from './chatFace'
import { LoadAround, OpenLink } from './commands'
import { EmojiField } from './emojiField'
import { SwipeGestures } from './gestures'
import {
  initialLinkMedia,
  linkItems,
  linkOwner,
  linksOf,
  sharedItems,
  unaskedLinks,
  withLinkItems,
} from './linkMedia'
import {
  DownloadLinkMedia,
  RecogniseLinks,
  progressIdFor,
} from './linkMediaUpdates'
import {
  App,
  LoadFile,
  LoadPresence,
  MarkRead,
  Message,
  type Model,
  initialModel,
  lineIn,
} from './main'
import { viewerItems } from './mediaView'
import { RecordButton } from './recordButton'
import { showable } from './telegram'
import { WatchThread } from './threadWatch'
import { LoadVideoSizes, StreamFile } from './videoSizes'

const SHORT = 'https://youtube.com/shorts/BGQWPY4IigY'
const SITE = 'https://example.com/a'

const line = (id: string, extra: Partial<ChatLine> = {}): ChatLine => ({
  id,
  text: `look ${SHORT}`,
  entities: [{ offset: 5, length: SHORT.length, type: 'url' }],
  mine: false,
  time: '12:00',
  date: 1_700_000_000,
  ...extra,
})

const video = (fileId: number, extra: Partial<Media> = {}): Media => ({
  kind: 'video',
  fileId,
  width: 720,
  height: 1280,
  duration: 12,
  name: 'short.mp4',
  mime: 'video/mp4',
  size: 1000,
  caption: '',
  secret: false,
  spoiler: false,
  kept: true,
  ...extra,
})

const face = (id: string, extra: Partial<StoredFace> = {}): StoredFace => ({
  id,
  time: '12:00',
  preview: 'hi',
  unread: 0,
  receipt: 'none',
  lines: [],
  ...extra,
})

const account = {
  id: 'a',
  title: 'Me',
  network: 'telegram',
  chats: [{ id: 'a:1', title: 'Ann', kind: 'Dialog' }],
} satisfies typeof import('./telegram').Account.Type

/** Ann's chat open with one line, in the app or the browser. */
const withLine = (shown: ChatLine, inApp = true): Model =>
  UiStruct.evolve(initialModel, {
    login: { _tag: 'Closed' },
    accounts: [account],
    selectedAccountId: 'a',
    connection: { a: 'Ready' },
    inApp,
    maybeOpenChatId: Option.some('a:1'),
    linkMedia: {
      ...initialLinkMedia,
      sites: { [SHORT]: 'youTube', [SITE]: 'none' },
    },
    faces: [face('a:1', { history: 'Loaded', lines: [shown] })],
  })

const pendingArgs = (
  s: {
    readonly pending: ReadonlyArray<{
      readonly command: { readonly name: string; readonly args: unknown }
    }>
  },
  name: string,
) =>
  s.pending
    .filter(item => item.command.name === name)
    .map(item => Object(item.command.args))

test("a line's links are its link entities and its preview's, once each", () => {
  expect(linksOf(line('1'))).toEqual([SHORT])
  expect(
    linksOf(
      line('1', {
        text: 'here and youtu.be/dQw4w9WgXcQ',
        entities: [
          { offset: 0, length: 4, type: 'textUrl', url: SITE },
          { offset: 9, length: 20, type: 'url' },
          { offset: 0, length: 4, type: 'bold' },
        ],
        linkPreview: { url: SITE },
      }),
    ),
  ).toEqual([SITE, 'https://youtu.be/dQw4w9WgXcQ'])
  // Not mail or Telegram's own links, nor media captions.
  expect(
    linksOf(
      line('1', {
        text: 'a@b.c',
        entities: [{ offset: 0, length: 5, type: 'email' }],
      }),
    ),
  ).toEqual([])
  expect(linksOf(line('1', { media: video(5) }))).toEqual([])
  expect(
    unaskedLinks({ ...initialLinkMedia, sites: { [SHORT]: '' } }, [line('1')]),
  ).toEqual([])
})

test('downloaded items are lines of their own after their message', () => {
  const kept = line('1048576', {
    linkMedia: {
      url: SHORT,
      site: 'youTube',
      media: [video(-5), video(-6, { kind: 'photo', mime: 'image/jpeg' })],
    },
  })
  const items = linkItems(kept)
  expect(items.map(item => item.id)).toEqual(['1048576:link0', '1048576:link1'])
  expect(items.map(item => item.media?.fileId)).toEqual([-5, -6])
  expect(linkOwner('1048576:link1')).toBe('1048576')
  expect(linkOwner('1048576')).toBeUndefined()
  expect(withLinkItems([kept]).map(item => item.id)).toEqual([
    '1048576',
    '1048576:link0',
    '1048576:link1',
  ])
  // The viewer steps through them as through any photo or video.
  const model = withLine(kept)
  expect(viewerItems(model, 'a:1').map(item => item.id)).toEqual([
    '1048576:link0',
    '1048576:link1',
  ])
})

test('the apps ask which links have a button; the browser does not', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    const fresh = UiStruct.evolve(withLine(line('1')), {
      linkMedia: initialLinkMedia,
    })
    s.given(fresh).send(
      Message.KeptSecret({ chatId: 'a:1', line: line('1048576') }),
    )
    expect(pendingArgs(s, 'RecogniseLinks')).toEqual([{ urls: [SHORT] }])
    expect(s.model.linkMedia.sites[SHORT]).toBe('')
    s.resolve(
      RecogniseLinks,
      Message.RecognisedLinks({ urls: [SHORT], sites: ['youTube'] }),
    )
    expect(s.model.linkMedia.sites[SHORT]).toBe('youTube')
    // Recognising is the URL alone: nothing downloads until a press.
    expect(pendingArgs(s, 'DownloadLinkMedia')).toEqual([])
  }).pipe(Effect.scoped, Effect.runSync)
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    const browser = UiStruct.evolve(withLine(line('1'), false), {
      linkMedia: initialLinkMedia,
    })
    s.given(browser).send(
      Message.KeptSecret({ chatId: 'a:1', line: line('1048576') }),
    )
    expect(pendingArgs(s, 'RecogniseLinks')).toEqual([])
  }).pipe(Effect.scoped, Effect.runSync)
})

test('a reel shared without text shows as its card', () => {
  const shared = line('1', {
    text: '',
    entities: [],
    linkPreview: { url: SHORT, title: 'bob' },
  })
  expect(showable(shared)).toBe(true)
  expect(linksOf(shared)).toEqual([SHORT])
  expect(showable(line('1', { text: '', entities: [] }))).toBe(false)
})

test('a link that came for another account gets its button on opening', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    const other = UiStruct.evolve(withLine(line('1')), {
      accounts: [
        account,
        {
          id: 'b',
          title: 'Work',
          network: 'telegram',
          chats: [{ id: 'b:1', title: 'Bob', kind: 'Dialog' as const }],
        },
      ],
      linkMedia: initialLinkMedia,
      faces: [face('b:1', { history: 'Loaded', lines: [line('1')] })],
    })
    s.given(other).send(
      Message.ReceivedLive({
        accountId: 'b',
        events: [{ _tag: 'NewLine', chatId: 'b:1', line: line('2') }],
      }),
    )
    expect(pendingArgs(s, 'RecogniseLinks')).toEqual([])
    s.send(Message.ClickedChat({ id: 'b:1' }))
    expect(pendingArgs(s, 'RecogniseLinks')).toEqual([{ urls: [SHORT] }])
    s.resolve(
      RecogniseLinks,
      Message.RecognisedLinks({ urls: [SHORT], sites: ['youTube'] }),
    )
    s.resolve(LoadPresence, Message.CompletedQuietly())
      .resolve(LoadBots, Message.CompletedQuietly())
      .resolve(MarkRead, Message.CompletedQuietly())
  }).pipe(Effect.scoped, Effect.runSync)
})

test('a link or preview that an edit brings gets its button', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    const plain = UiStruct.evolve(
      withLine(line('1', { text: 'look', entities: [] })),
      { linkMedia: initialLinkMedia },
    )
    s.given(plain).send(
      Message.ReceivedLive({
        accountId: 'a',
        events: [
          {
            _tag: 'Edited',
            chatId: 'a:1',
            messageId: '1',
            text: 'look',
            linkPreview: { url: SHORT },
          },
        ],
      }),
    )
    expect(pendingArgs(s, 'RecogniseLinks')).toEqual([{ urls: [SHORT] }])
    s.resolve(
      RecogniseLinks,
      Message.RecognisedLinks({ urls: [SHORT], sites: ['youTube'] }),
    )
  }).pipe(Effect.scoped, Effect.runSync)
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    const plain = UiStruct.evolve(
      withLine(line('1', { text: 'look', entities: [] })),
      { linkMedia: initialLinkMedia },
    )
    s.given(plain).send(
      Message.EditedMessage({ chatId: 'a:1', line: line('1') }),
    )
    expect(pendingArgs(s, 'RecogniseLinks')).toEqual([{ urls: [SHORT] }])
    s.resolve(
      RecogniseLinks,
      Message.RecognisedLinks({ urls: [SHORT], sites: ['youTube'] }),
    )
  }).pipe(Effect.scoped, Effect.runSync)
})

test('play downloads the link once and shows the kept media', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    const click = Message.ClickedLinkMedia({
      chatId: 'a:1',
      messageId: '1048576',
      url: SHORT,
    })
    s.given(withLine(line('1048576'))).send(click)
    const progressId = progressIdFor('a:1', '1048576')
    expect(progressId).toBeLessThan(0)
    // Pressed again while it downloads: nothing more.
    expect(s.model.linkMedia.loading).toEqual({ 'a:1/1048576': progressId })
    expect(pendingArgs(s, 'DownloadLinkMedia')).toEqual([
      {
        accountId: 'a',
        chatId: 'a:1',
        messageId: '1048576',
        url: SHORT,
        progressId,
      },
    ])
    s.resolve(
      DownloadLinkMedia,
      Message.LoadedLinkMedia({
        chatId: 'a:1',
        line: line('1048576', {
          linkMedia: { url: SHORT, site: 'youTube', media: [video(-9)] },
        }),
      }),
    )
    expect(lineIn(s.model, 'a:1', '1048576')?.linkMedia?.media).toHaveLength(1)
    expect(s.model.linkMedia.loading).toEqual({})
    // One press: it is downloaded, and plays.
    expect(Option.getOrUndefined(s.model.viewer)).toEqual({
      chatId: 'a:1',
      messageId: '1048576:link0',
    })
    expect(pendingArgs(s, 'StreamFile')).toEqual([
      { accountId: 'a', fileId: -9, mime: 'video/mp4', key: 'a:-9' },
    ])
    s.resolve(
      StreamFile,
      Message.LoadedFile({ key: 'a:-9', url: 'http://127.0.0.1:1/x' }),
    )
    s.resolve(
      LoadVideoSizes,
      Message.LoadedVideoSizes({ messageId: '1048576:link0', sizes: [] }),
    )
  }).pipe(Effect.scoped, Effect.runSync)
})

/** The link pressed in Ann's chat is here; `meanwhile` happened as it downloaded. */
const pressed = (media: Media, meanwhile: (model: Model) => Model) =>
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    const shown = withLine(line('1048576'))
    s.given(
      meanwhile({
        ...shown,
        linkMedia: { ...shown.linkMedia, plays: 'a:1/1048576' },
      }),
    ).send(
      Message.LoadedLinkMedia({
        chatId: 'a:1',
        line: line('1048576', {
          linkMedia: { url: SHORT, site: 'youTube', media: [media] },
        }),
      }),
    )
    if (pendingArgs(s, 'LoadFile').length > 0) {
      s.resolve(LoadFile, Message.LoadedFile({ key: 'a:-9', url: 'blob:x' }))
    }
    return s.model
  }).pipe(Effect.scoped, Effect.runSync)

test('a pressed song plays once it is here', () => {
  const model = pressed(
    video(-9, { kind: 'audio', name: 'A song', mime: 'audio/mp4' }),
    same => same,
  )
  expect(Option.getOrUndefined(model.audio)).toMatchObject({
    playing: true,
    track: { messageId: '1048576:link0', fileId: -9, title: 'A song' },
  })
})

test('what is here after the person went on does not start by itself', () => {
  const elsewhere = pressed(video(-9), model => ({
    ...model,
    maybeOpenChatId: Option.none(),
  }))
  expect(Option.isNone(elsewhere.viewer)).toBe(true)
  const photo = pressed(video(-9, { kind: 'photo' }), model => model)
  expect(Option.isNone(photo.viewer)).toBe(true)
  // Another link was pressed since: that one plays.
  const later = pressed(video(-9), model => ({
    ...model,
    linkMedia: { ...model.linkMedia, plays: 'a:1/2097152' },
  }))
  expect(Option.isNone(later.viewer)).toBe(true)
  expect(later.linkMedia.plays).toBe('a:1/2097152')
})

test('a failed download says why and can be tried again', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    const click = Message.ClickedLinkMedia({
      chatId: 'a:1',
      messageId: '1048576',
      url: SHORT,
    })
    s.given(withLine(line('1048576'))).send(click)
    s.resolve(
      DownloadLinkMedia,
      Message.FailedLinkMedia({
        chatId: 'a:1',
        messageId: '1048576',
        error: 'The video is private',
      }),
    )
    expect(s.model.linkMedia.failed['a:1/1048576']).toBe('The video is private')
    s.send(click)
    expect(pendingArgs(s, 'DownloadLinkMedia')).toHaveLength(1)
    expect(s.model.linkMedia.failed).toEqual({})
    s.resolve(
      DownloadLinkMedia,
      Message.FailedLinkMedia({
        chatId: 'a:1',
        messageId: '1048576',
        error: 'again',
      }),
    )
  }).pipe(Effect.scoped, Effect.runSync)
})

test('a link nobody marked is a link in the bubble, and opens', () => {
  Effect.gen(function* () {
    const s = yield* HtmlScene.make(App, {})
    // What WhatsApp, Discord, Instagram and Messenger send: text alone.
    const plain: ChatLine = {
      id: '1048576',
      text: 'see example.com/a.',
      mine: false,
      time: '12:00',
      date: 1_700_000_000,
    }
    s.given(withLine(plain))
      .expectMount(SwipeGestures({ back: true, reply: true }))
      .expectMount(WatchThread({ first: '1048576' }))
      .expectMount(EmojiField({ text: '' }))
      .expectMount(RecordButton({}))
      .click(HtmlLocator.role('link', { name: 'example.com/a' }))
    expect(pendingArgs(s, 'OpenLink')).toEqual([
      { url: 'https://example.com/a' },
    ])
    s.resolve(OpenLink, Message.CompletedQuietly())
  }).pipe(Effect.scoped, Effect.runSync)
})

test('the bubble has the button in the app, and the media once kept', () => {
  Effect.gen(function* () {
    const s = yield* HtmlScene.make(App, {})
    s.given(withLine(line('1048576')))
      .expectMount(SwipeGestures({ back: true, reply: true }))
      .expectMount(WatchThread({ first: '1048576' }))
      .expectMount(EmojiField({ text: '' }))
      .expectMount(RecordButton({}))
      .expect(
        HtmlLocator.role('button', { name: 'Play or download from YouTube' }),
      )
      .toExist()
  }).pipe(Effect.scoped, Effect.runSync)
  Effect.gen(function* () {
    const s = yield* HtmlScene.make(App, {})
    s.given(withLine(line('1048576'), false))
      .expectMount(SwipeGestures({ back: true, reply: true }))
      .expectMount(WatchThread({ first: '1048576' }))
      .expectMount(EmojiField({ text: '' }))
      .expectMount(RecordButton({}))
      .expect(
        HtmlLocator.role('button', { name: 'Play or download from YouTube' }),
      )
      .toBeAbsent()
  }).pipe(Effect.scoped, Effect.runSync)
  Effect.gen(function* () {
    const s = yield* HtmlScene.make(App, {})
    s.given(
      withLine(
        line('1048576', {
          linkMedia: { url: SHORT, site: 'youTube', media: [video(-9)] },
        }),
      ),
    )
      .expectMount(SwipeGestures({ back: true, reply: true }))
      .expectMount(WatchThread({ first: '1048576' }))
      .expectMount(EmojiField({ text: '' }))
      .expectMount(RecordButton({}))
      .expect(HtmlLocator.role('group', { name: 'Downloaded media' }))
      .toExist()
      .expect(HtmlLocator.role('button', { name: 'Play video' }))
      .toExist()
  }).pipe(Effect.scoped, Effect.runSync)
})

// A TikTok slideshow: two photos and its music.
const slideshow = line('1048576', {
  linkMedia: {
    url: SHORT,
    site: 'tikTok',
    title: 'Song',
    media: [
      video(-11, { kind: 'photo', mime: 'image/jpeg' }),
      video(-12, { kind: 'photo', mime: 'image/jpeg' }),
      video(-13, {
        kind: 'audio',
        mime: 'audio/mp4',
        name: 'Artist – Song',
        width: 0,
        height: 0,
      }),
    ],
  },
})

test('a collection shows as an album, its music with a play button', () => {
  Effect.gen(function* () {
    const s = yield* HtmlScene.make(App, {})
    s.given(withLine(slideshow))
      .expectMount(SwipeGestures({ back: true, reply: true }))
      .expectMount(WatchThread({ first: '1048576' }))
      .expectMount(EmojiField({ text: '' }))
      .expectMount(RecordButton({}))
      .expect(HtmlLocator.role('group', { name: 'Album of 2' }))
      .toExist()
      .expect(HtmlLocator.role('button', { name: 'Play audio' }))
      .toExist()
      .expect(
        HtmlLocator.role('button', { name: 'Play or download from YouTube' }),
      )
      .toBeAbsent()
  }).pipe(Effect.scoped, Effect.runSync)
})

test('the music plays in the Player as a track of its own', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    const track = {
      chatId: 'a:1',
      messageId: '1048576:link2',
      fileId: -13,
      mime: 'audio/mp4',
      duration: 12,
      kind: 'audio' as const,
    }
    s.given(withLine(slideshow)).send(Message.ClickedPlayAudio({ track }))
    expect(Option.getOrUndefined(s.model.audio)?.track.messageId).toBe(
      '1048576:link2',
    )
    // Its file loads; Telegram is not told a message was played.
    expect(pendingArgs(s, 'LoadFile').map(args => args.fileId)).toEqual([-13])
    expect(pendingArgs(s, 'OpenContent')).toEqual([])
    s.resolve(LoadFile, Message.LoadedFile({ key: 'a:-13', url: 'blob:13' }))
  }).pipe(Effect.scoped, Effect.runSync)
})

test("the profile's media and music tabs list downloaded items", () => {
  const photo = line('2097152', {
    text: '',
    entities: [],
    media: video(7, { kind: 'photo', mime: 'image/jpeg' }),
  })
  const ids = (lines: ReadonlyArray<ChatLine>) => lines.map(item => item.id)
  expect(ids(sharedItems('media', [photo, slideshow]))).toEqual([
    '2097152',
    '1048576:link0',
    '1048576:link1',
  ])
  expect(ids(sharedItems('music', [slideshow]))).toEqual(['1048576:link2'])
  // The Links tab keeps the message itself.
  expect(ids(sharedItems('links', [slideshow]))).toEqual(['1048576'])
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    const profile = {
      chatId: 'a:1',
      tab: 'media' as const,
      counts: {},
      topics: [],
      items: [],
      status: 'Loading' as const,
    }
    s.given(
      UiStruct.evolve(withLine(line('1')), {
        profile: Option.some(profile),
      }),
    ).send(
      Message.LoadedSharedMedia({
        chatId: 'a:1',
        tab: 'media',
        lines: [photo, slideshow],
        more: false,
      }),
    )
    const shown = Option.getOrUndefined(s.model.profile)?.items ?? []
    expect(ids(shown)).toEqual(['2097152', '1048576:link0', '1048576:link1'])
    // Their stills load.
    expect(pendingArgs(s, 'LoadFile').map(args => args.fileId)).toEqual([
      7, -11, -12,
    ])
    // "Show in chat" goes to the item's message.
    for (const fileId of [7, -11, -12]) {
      s.resolve(
        LoadFile,
        Message.LoadedFile({ key: `a:${fileId}`, url: `blob:${fileId}` }),
      )
    }
    s.send(
      Message.ClickedFoundMessage({
        chatId: 'a:1',
        messageId: '1048576:link1',
      }),
    )
    expect(pendingArgs(s, 'LoadAround')).toEqual([
      { accountId: 'a', chatId: 'a:1', messageId: '1048576' },
    ])
    s.resolve(
      LoadAround,
      Message.LoadedAround({
        id: 'a:1',
        messageId: '1048576',
        lines: [slideshow],
        oldestId: '1048576',
        newest: true,
      }),
    ).resolve(MarkRead, Message.CompletedQuietly())
  }).pipe(Effect.scoped, Effect.runSync)
})

test('a link preview card shows its site, title and description', () => {
  Effect.gen(function* () {
    const s = yield* HtmlScene.make(App, {})
    s.given(
      withLine(
        line('1048576', {
          text: SITE,
          entities: [{ offset: 0, length: SITE.length, type: 'url' }],
          linkPreview: {
            url: SITE,
            site: 'Example',
            title: 'A page',
            description: 'About it',
          },
        }),
        false,
      ),
    )
      .expectMount(SwipeGestures({ back: true, reply: true }))
      .expectMount(WatchThread({ first: '1048576' }))
      .expectMount(EmojiField({ text: '' }))
      .expectMount(RecordButton({}))
      .expect(HtmlLocator.role('link', { name: /Example\s*A page\s*About it/ }))
      .toExist()
  }).pipe(Effect.scoped, Effect.runSync)
})

const preview = {
  url: SHORT,
  site: 'YouTube',
  title: 'A short',
  large: true,
  media: [video(21, { kind: 'photo', mime: 'image/jpeg' })],
}

test("a playable link's card plays it here, and opens it elsewhere", () => {
  const card = HtmlLocator.role('button', { name: 'Play YouTube link here' })
  Effect.gen(function* () {
    const s = yield* HtmlScene.make(App, {})
    s.given(withLine(line('1048576', { linkPreview: preview })))
      .expectMount(SwipeGestures({ back: true, reply: true }))
      .expectMount(WatchThread({ first: '1048576' }))
      .expectMount(EmojiField({ text: '' }))
      .expectMount(RecordButton({}))
      .click(card)
    expect(pendingArgs(s, 'DownloadLinkMedia')).toEqual([
      {
        accountId: 'a',
        chatId: 'a:1',
        messageId: '1048576',
        url: SHORT,
        progressId: progressIdFor('a:1', '1048576'),
      },
    ])
    s.resolve(
      DownloadLinkMedia,
      Message.FailedLinkMedia({
        chatId: 'a:1',
        messageId: '1048576',
        error: 'no',
      }),
    )
  }).pipe(Effect.scoped, Effect.runSync)
  // The browser has no downloader: the card is a link there.
  Effect.gen(function* () {
    const s = yield* HtmlScene.make(App, {})
    s.given(withLine(line('1048576', { linkPreview: preview }), false))
      .expectMount(SwipeGestures({ back: true, reply: true }))
      .expectMount(WatchThread({ first: '1048576' }))
      .expectMount(EmojiField({ text: '' }))
      .expectMount(RecordButton({}))
      .expect(card)
      .toBeAbsent()
      .expect(HtmlLocator.role('link', { name: /YouTube\s*A short/ }))
      .toExist()
  }).pipe(Effect.scoped, Effect.runSync)
})
