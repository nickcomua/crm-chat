// The networks an account can be on, and what the page offers on each.
//
// Every account belongs to one network (crates/core's `Network`). The shells
// route an account's commands by it: `telegram_messages` for a Telegram
// account, `whatsapp_messages` for a WhatsApp one (telegram.ts,
// desktop/src/networks.rs). The page draws the same chat list, thread and
// composer for every network; this table says which of the page's actions a
// network has, and the views hide the rest.

import * as Schema from 'effect/Schema'

import type { Network as CoreNetwork } from './generated/core'

export const NETWORKS = [
  'telegram',
  'whatsapp',
  'instagram',
  'messenger',
  'discord',
  'signal',
  'googlemessages',
  'googlechat',
  'slack',
  'linkedin',
  'x',
  'tiktok',
] as const satisfies ReadonlyArray<CoreNetwork>

/** The networks the Android app can stay connected to (StayConnected.kt). */
export const StaysConnected = Schema.Literals(['whatsapp', 'messenger'])

export const Network = Schema.Literals(NETWORKS)
export type Network = typeof Network.Type

/** Every network of the core is listed above: a missing one fails here. */
export const listsEveryNetwork: [Exclude<CoreNetwork, Network>] extends [never]
  ? true
  : never = true

/** Each network's name, as the network writes it. */
export const networkName: Readonly<Record<Network, string>> = {
  telegram: 'Telegram',
  whatsapp: 'WhatsApp',
  instagram: 'Instagram',
  messenger: 'Messenger',
  discord: 'Discord',
  signal: 'Signal',
  googlemessages: 'Google Messages',
  googlechat: 'Google Chat',
  slack: 'Slack',
  linkedin: 'LinkedIn',
  x: 'X',
  tiktok: 'TikTok',
}

/**
 * Networks built without an account to try them on: Add account says so
 * (docs/plans/new-networks.md). A network leaves the list once a real
 * account has used it. Only a shell that has the client lists them: Signal
 * is left out of ordinary builds.
 */
const EXPERIMENTAL: ReadonlyArray<Network> = [
  'signal',
  'googlemessages',
  'googlechat',
  'slack',
  'linkedin',
  'x',
]

/** Whether a network's client is not yet tried with a real account. */
export const isExperimental = (network: Network): boolean =>
  EXPERIMENTAL.includes(network)

/**
 * The networks that pause between their own tries, so that the person can
 * say "try again" (`tryAgain`).
 */
export const triesAgain = (network: Network): boolean =>
  network === 'instagram' ||
  network === 'messenger' ||
  network === 'discord' ||
  network === 'linkedin' ||
  network === 'x'

/**
 * The networks that read their older chats slowly, behind the connection:
 * the page says when the person wants them (`moreChats`).
 */
export const listsSlowly = (network: Network): boolean =>
  network === 'instagram'

/**
 * The page's actions a network may not have. What every network has (the
 * chat list, history, text, photos, videos, files, replies, reactions, and
 * what a message's own actions allow, `MessageActions`) is not listed.
 */
export const FEATURES = [
  // Create poll.
  'polls',
  // Several photos and videos as one message.
  'albums',
  // Locations as the network's own; elsewhere a map link is sent as text.
  'locations',
  // Sharing where this device is, live, for a time.
  'liveLocations',
  // The network's contact list, and contacts as its own; elsewhere the
  // name and number are sent as text.
  'contacts',
  // The composer's Stickers tab.
  'stickers',
  // Schedule message, and a chat's scheduled messages.
  'scheduled',
  // Send without sound.
  'silent',
  // The Archive, and Archive in a chat's menu.
  'archive',
  // Pin in a chat's menu: a pinned chat.
  'pinChats',
  // Mute and Unmute.
  'mute',
  // Mark as unread.
  'markUnread',
  // Reading that others are not told of: in ghost mode too, the network's
  // client keeps what was read. Elsewhere the page does (`readHere.ts`).
  'privateReading',
  // ... and the account's other devices show it read as well.
  'privateReadingSync',
  // Saved Messages.
  'savedMessages',
  // Sending photos and videos, and any other file.
  'photos',
  'files',
  // A photo or a video as a file, which is not shown as a picture.
  'pictureFiles',
  // Recording a voice message.
  'voice',
  // Recording a round video message.
  'roundVideo',
  // Auto-delete.
  'autoDelete',
  // Go to first message: the chat's whole history comes to this device.
  'firstMessage',
  // Ghost mode here: no read receipts, typing or online status.
  'ghost',
  // One person at a time sees no online status of this account.
  'hideOnline',
  // Whether the other side is online, or when it last was.
  'presence',
  // Deleted messages: what others deleted, kept on this device.
  'kept',
  // Searching the messages: a chat's, and every chat's from the list's search.
  'search',
  // That search asks the network itself. Without it only the messages this
  // device has are searched, and the page says so.
  'wholeSearch',
  // The network is asked only as the person presses Enter, not as they type;
  // a forum's messages only from inside it.
  'searchOnEnter',
  // What a chat's profile lists of it: media, files, links, music, voice.
  'profile',
  // Saved Messages by the chat they came from.
  'savedTopics',
  // Message requests: a stranger's chats apart from the list.
  'requests',
  // Whether a private chat was ever answered can be found out.
  'talk',
  // Delete chat (and Leave group, with groupAdmin).
  'deleteChat',
  // New group with chosen people, and leaving one.
  'groupAdmin',
  // Finding people, friend and follow requests, and a chat with anyone.
  'people',
  // Which of the person's contacts are on the network.
  'matchContacts',
  // Profile photos, large.
  'profilePhotos',
  // Setting, adding and deleting this account's own photos, and a group's.
  'ownPhotos',
  // Seeing and changing this account's own bio.
  'ownBio',
  // Joining by an invite link, which the app opens itself.
  'invites',
  // An invite of one's own for someone who may not be added to a group.
  'inviteMembers',
  // Who is in a group, for its profile.
  'groupMembers',
  // Messages through the phone's carrier (SMS, MMS), allowed by the person.
  'carrierTexts',
  // Which of the phone's SIM cards a chat goes by.
  'simCards',
  // The contacts of the phone the account is on, for the app's own.
  'phoneBook',
  // Whom one writes to most, as the network counts it.
  'topPeople',
  // The network's own speech recogniser; the app's own works everywhere.
  'speechToText',
  // What may be written in a chat: only admins, no photos, slow mode.
  'writeRules',
  // Running a group or channel: who is an admin and who is in it.
  'moderation',
  // Its admins say what plain members may do.
  'groupRules',
  // New channel.
  'newChannel',
  // Who is in a group or channel, with each one's part in it.
  'members',
  // The name, description and address of a group or channel.
  'editChat',
  // A chat's invite links, and the people asking to come in.
  'inviteLinks',
  // Emptying a chat: all of it, or a range of days.
  'clearHistory',
  // Making folders and changing them; whole kinds of chat in one, and a link
  // that gives it to others.
  'editFolders',
  'folderKinds',
  'shareFolders',
  // Groups in common, and similar channels.
  'related',
  // The order of the pinned chats.
  'orderPins',
  // A forum's topics: making them, and changing each.
  'manageTopics',
  // Stories, always seen unseen.
  'stories',
  // Putting up a story of one's own, and who saw it.
  'postStories',
  // Taking back a reaction to someone's story.
  'undoStoryReaction',
  // The posts on someone's profile.
  'posts',
  // Sending a refused message again.
  'resend',
  // Going to the mentions of the account, and to the reactions to its
  // messages, that it has not seen: the buttons over the chat.
  'unseenMentions',
  'unseenReactions',
  // Names while "@" is typed, and hashtags written before.
  'suggestMentions',
  'hashtags',
  // Who reacted to a message, one by one.
  'whoReacted',
  // The double tap's reaction, kept with the account.
  'quickReaction',
  // Any emoji as a reaction, not only those the message's menu lists.
  'anyReaction',
  // Videos that play while they are coming.
  'streaming',
  // Searching for GIFs, and GIFs saved with the account.
  'gifs',
  'saveGifs',
  // Answering a part of a message, and answering in another chat.
  'quoteReplies',
  'replyElsewhere',
  // A mute that ends by itself, and which messages a chat tells of.
  'muteFor',
  'noticeLevels',
  // Custom emoji to write with, by the server they are from.
  'emojiPacks',
  // Being shown as away, busy or not there, with a few words.
  'ownStatus',
  // A few words only, for a day.
  'ownNote',
  // Threads anyone may start in a forum's topic.
  'startThreads',
  // What the account finds again: mentions of it, messages it kept, its
  // notes on people, and what a group plans.
  'mentionsInbox',
  'keepMessages',
  'personNotes',
  'groupEvents',
  'makeEvents',
  // Groups kept together under one name.
  'communities',
  // Words kept to be sent again, put in after a "/".
  'quickReplies',
  // Another name for oneself in one group.
  'ownNames',
  // Letting a new device in by the QR code it shows.
  'approveLogin',
  // Where the account is logged in, and ending those logins.
  'devices',
  // The account's own name, username, birthday and colour.
  'ownDetails',
  // Who may see and reach the account.
  'privacy',
  // The blocked people, as a list.
  'blockedList',
  // Reporting a chat as spam, and those held as spam.
  'reportSpam',
  // The timer new chats start with.
  'newChatTimer',
  // What the network's files take on this device, and clearing them.
  'storage',
  // Starting and ending an end-to-end encrypted chat beside the usual one.
  'secretChats',
  // An encrypted chat's key, to compare with the other person's.
  'chatKeys',
  // Connecting through a proxy.
  'proxy',
  // The password asked beside the login code, and the login's e-mail.
  'accountPassword',
  // The passkeys that log in to the account.
  'passkeys',
  // A look both people of a chat see.
  'chatThemes',
  // Putting another picture or file in a sent message.
  'replaceMedia',
  // Forwarding without the name of who wrote it.
  'hideForwardSender',
  // And without the words under a picture.
  'hideForwardCaption',
  // Several pinned messages in a chat, and all of them in a list.
  'manyPins',
  // Pinning with a notification to everyone.
  'pinNotice',
  // Searching by kind, sender and date, to the last message.
  'searchFilters',
  // Posts of public channels the account is not in.
  'publicPosts',
  // A chat's calendar: jump to a day.
  'jumpToDate',
  // Polls that take options from those who vote.
  'openPolls',
  // Pictures in polls.
  'pollPhotos',
  // Bots' buttons, keyboards and commands.
  'bots',
  // A bot is started, has commands in a menu and may show a keyboard.
  'startBots',
  // Their commands are run, not sent, and take named things.
  'runCommands',
  // Who has read a message, and when.
  'readBy',
  // A star on a message, and the list of those that have one.
  'starMessages',
  // The card of a link before sending, and sending without it.
  'linkCard',
  // That card big or small, over the text or under it.
  'linkCardLayout',
  // Ticking and adding to checklists.
  'checklists',
  // Messages with an effect.
  'messageEffects',
  // Long posts and pages read in the app.
  'articles',
  // A covered photo or video.
  'mediaCover',
  // A photo or video to be seen once.
  'viewOnce',
  // One that goes some seconds after it is opened.
  'mediaTimer',
  // A die, dart or ball thrown by sending its emoji.
  'dice',
  // A wait between two messages of a group's plain member.
  'slowMode',
  // One member limited, or kept out for good.
  'limitMembers',
  // What each admin may do, chosen one by one.
  'adminRights',
  // Words beside a member's name.
  'memberTags',
  // What a chat's admins did lately.
  'adminLog',
  // Several invite links, each with a name, an end and a limit.
  'manyLinks',
  // They, and slow mode, are each topic's and not the forum's.
  'topicRules',
  // Forums made in the app, with topics of several kinds, in groups.
  'runForums',
  // An invite link with a name, or only for whom an admin accepts, that can
  // be changed after it was made.
  'changeLinks',
] as const
export const Feature = Schema.Literals(FEATURES)
export type Feature = typeof Feature.Type

const every: ReadonlyArray<Feature> = FEATURES

/** The marks a network's texts are formatted with, as `Markup` in
 *  crates/network. */
export const Markup = Schema.Literals([
  'plain',
  'telegram',
  'whatsapp',
  'discord',
  'signal',
])
export type Markup = typeof Markup.Type

/**
 * A network's row as the desktop or Android shell reads it off the network's
 * Rust trait (`network_capabilities`, desktop/src/dispatch.rs): only networks
 * already on the trait have one. The page prefers it to its own table below.
 */
export const ReportedFeatures = Schema.Struct({
  network: Network,
  features: Schema.Array(Feature),
  /** The times Auto-delete offers, in seconds, besides "off". */
  autoDeleteTimes: Schema.optional(Schema.Array(Schema.Number)),
  markup: Schema.optional(Markup),
  /** Where its own links lead: hosts, and schemes with their colon. */
  linkHosts: Schema.optional(Schema.Array(Schema.String)),
})
export type ReportedFeatures = typeof ReportedFeatures.Type

/**
 * What each network has, until the shell reports it from the network's trait.
 * Telegram has everything the page does. The others start with nothing past
 * the basics; each network's worker turns on what its client does as it
 * lands.
 */
const ownFeatures: Readonly<Record<Network, ReadonlyArray<Feature>>> = {
  // Telegram has no message requests, no stars and no carrier, and is searched as one types. Its people, stories and posts (the
  // stories kept on a profile) go through its trait (crates/telegram/src/people.rs).
  telegram: every.filter(
    feature =>
      ![
        'requests',
        // Reading always tells the sender.
        'privateReading',
        'privateReadingSync',
        'carrierTexts',
        'simCards',
        // Saved Messages are its stars.
        'starMessages',
        'phoneBook',
        'searchOnEnter',
        // What only Discord has here so far.
        'topicRules',
        'runForums',
        'noticeLevels',
        'emojiPacks',
        'ownStatus',
        // And only Instagram.
        'ownNote',
        'startThreads',
        'mentionsInbox',
        'keepMessages',
        'ownNames',
        'groupEvents',
        'runCommands',
        'makeEvents',
        'communities',
        'quickReplies',
        'inviteMembers',
        // And only Google Messages.
        'topPeople',
        'reportSpam',
        // Its reactions are a list of its own.
        'anyReaction',
      ].includes(feature),
  ),
  // WhatsApp: voice messages (Opus in Ogg, as the page records them),
  // "Message yourself" as Saved Messages, muting, pinning, archiving and
  // marking chats unread, its sticker lists, deleting chats, groups, people by
  // number, pictures and abouts (its own too) and status updates (crates/whatsapp/src/people.rs).
  whatsapp: [
    'autoDelete',
    'photos',
    'files',
    'pictureFiles',
    'polls',
    'albums',
    'locations',
    'contacts',
    'stickers',
    'voice',
    'roundVideo',
    'savedMessages',
    'mute',
    'archive',
    'pinChats',
    'markUnread',
    'privateReading',
    'kept',
    'ghost',
    'presence',
    'search',
    'profile',
    'deleteChat',
    'groupAdmin',
    'people',
    'matchContacts',
    'profilePhotos',
    'ownPhotos',
    'ownBio',
    'invites',
    'inviteMembers',
    'groupMembers',
    'writeRules',
    'moderation',
    'newChannel',
    'groupRules',
    'members',
    'editChat',
    'inviteLinks',
    'clearHistory',
    'editFolders',
    'stories',
    'postStories',
    'undoStoryReaction',
    'suggestMentions',
    'anyReaction',
    'muteFor',
    'groupEvents',
    'makeEvents',
    'communities',
    'quickReplies',
    'ownDetails',
    'privacy',
    'blockedList',
    'newChatTimer',
    'manyPins',
    'bots',
    'readBy',
    'starMessages',
    'linkCard',
    'viewOnce',
  ],
  // Instagram: voice messages, pinning, muting, marking chats unread, message
  // requests, deleting (hiding) chats, its groups, people and follows, profile
  // photos, stories (seen unseen), posts, up to three pinned messages,
  // Instagram's own stickers, its groups' names, people and admins, its chat
  // themes' colours, and notes.
  instagram: [
    'talk',
    'photos',
    'files',
    'pictureFiles',
    'stickers',
    'pinChats',
    'mute',
    'markUnread',
    'voice',
    'ghost',
    'presence',
    'search',
    'requests',
    'deleteChat',
    'groupAdmin',
    'people',
    'profilePhotos',
    'groupMembers',
    'moderation',
    'members',
    'editChat',
    'stories',
    'posts',
    'suggestMentions',
    'anyReaction',
    'gifs',
    'ownNote',
    'privacy',
    'chatThemes',
    'manyPins',
  ],
  // Messenger: voice messages, archiving, muting, marking chats unread,
  // message requests, deleting chats, people (search, cards, friend
  // requests) and their current photos. Next: polls, stickers.
  messenger: [
    'talk',
    'photos',
    'files',
    'pictureFiles',
    'archive',
    'mute',
    'markUnread',
    'voice',
    'ghost',
    'search',
    'requests',
    'deleteChat',
    'people',
    'profilePhotos',
    'groupMembers',
    'anyReaction',
  ],
  // Discord: voice messages (the page's Opus in Ogg, sent as Discord's
  // voice message), its servers' stickers, muting, closing a DM, marking
  // unread, friends and profile photos; GIFs, its servers' emoji, names while
  // "@" is typed, a quiet server, threads, mentions, kept messages, notes
  // on people and its servers' events. Next: pinChats.
  discord: [
    'talk',
    'photos',
    'files',
    'polls',
    'albums',
    'stickers',
    'mute',
    'markUnread',
    'privateReading',
    'privateReadingSync',
    'voice',
    'ghost',
    'presence',
    'search',
    'wholeSearch',
    'searchOnEnter',
    'deleteChat',
    'groupAdmin',
    'people',
    'profilePhotos',
    'ownPhotos',
    'ownBio',
    'invites',
    'groupMembers',
    'writeRules',
    'moderation',
    'slowMode',
    'limitMembers',
    'groupRules',
    'topicRules',
    'members',
    'editChat',
    'inviteLinks',
    'manyLinks',
    'runForums',
    'adminLog',
    'silent',
    'requests',
    'suggestMentions',
    'whoReacted',
    'anyReaction',
    'gifs',
    'saveGifs',
    'muteFor',
    'noticeLevels',
    'emojiPacks',
    'ownStatus',
    'startThreads',
    'mentionsInbox',
    'keepMessages',
    'personNotes',
    'groupEvents',
    'makeEvents',
    'ownNames',
    'devices',
    'ownDetails',
    'blockedList',
    'bots',
    'runCommands',
  ],
  // Signal: voice messages, and this account's own bio (its "about").
  // Muting, pinning and archiving stay on the phone.
  signal: [
    'photos',
    'files',
    'pictureFiles',
    'voice',
    'privateReading',
    'privateReadingSync',
    'ghost',
    'search',
    'profile',
    'ownBio',
    'groupMembers',
    'anyReaction',
    'resend',
  ],
  // Google Messages: SMS, MMS and RCS through the phone.
  googlemessages: [
    'talk',
    'contacts',
    'archive',
    'mute',
    'markUnread',
    'privateReading',
    'photos',
    'files',
    'pictureFiles',
    'voice',
    'ghost',
    'search',
    'profile',
    'deleteChat',
    'groupAdmin',
    'people',
    'profilePhotos',
    'groupMembers',
    'carrierTexts',
    'simCards',
    'phoneBook',
    'topPeople',
    'moderation',
    'members',
    'editChat',
    'resend',
    'whoReacted',
    'blockedList',
    'reportSpam',
    'bots',
    'readBy',
  ],
  // Google Chat: text, files, reactions, edits and deletes.
  googlechat: [
    'photos',
    'files',
    'pictureFiles',
    'privateReading',
    'ghost',
    'search',
    'profile',
    'resend',
  ],
  // Slack: files and voice messages; muting is this device's own.
  // Its bio is the title in the profile.
  slack: [
    'photos',
    'files',
    'pictureFiles',
    'anyReaction',
    'voice',
    'mute',
    'privateReading',
    'privateReadingSync',
    'ghost',
    'search',
    'profile',
    'ownBio',
    'groupMembers',
    'resend',
  ],
  // LinkedIn: text, files, reactions, edits, deletes, typing. It takes voice
  // messages in one format only, which the page does not record.
  linkedin: [
    'talk',
    'photos',
    'files',
    'pictureFiles',
    'mute',
    'privateReading',
    'ghost',
    'search',
    'profile',
    'groupMembers',
    'resend',
  ],
  // X: text, photos, videos, reactions. Its encrypted chats (X Chat) are
  // listed, and to be read in X.
  x: [
    'photos',
    'privateReading',
    'ghost',
    'search',
    'profile',
    'ownBio',
    'groupMembers',
    'resend',
  ],
  // TikTok: text, replies and reactions. The client cannot send photos,
  // videos, files or voice messages yet: the shell says so
  // (crates/tiktok/src/page.rs). Groups, who the people in the chats are,
  // and their pictures. Next: those, then mute, pinChats, stickers.
  tiktok: [
    'ghost',
    'search',
    'groupAdmin',
    'people',
    'profilePhotos',
    'groupMembers',
    'resend',
  ],
}

/**
 * Whether a sticker can be sent there: as the network's own, or as a
 * picture (crates/share). TikTok takes no files from here yet.
 */
export const takesStickers = (network: Network): boolean => network !== 'tiktok'

/** The feature sending a file needs. */
export const featureOfFile = (file: { readonly type: string }): Feature =>
  /^(image|video)\//.test(file.type) ? 'photos' : 'files'

/**
 * What a network has: the shell's report when it gives one, else the
 * page's own table.
 */
const featuresOf = (
  network: Network,
  reported: ReadonlyArray<ReportedFeatures>,
): ReadonlyArray<Feature> =>
  reported.find(row => row.network === network)?.features ??
  ownFeatures[network]

const ownMarkup: Partial<Record<Network, Markup>> = {
  telegram: 'telegram',
  whatsapp: 'whatsapp',
  discord: 'discord',
  signal: 'signal',
}

/** The marks a network's texts are formatted with. */
export const markupOf = (
  network: Network,
  reported: ReadonlyArray<ReportedFeatures> = [],
): Markup =>
  reported.find(row => row.network === network)?.markup ??
  ownMarkup[network] ??
  'plain'

const ownLinkHosts: Partial<Record<Network, ReadonlyArray<string>>> = {
  telegram: ['t.me', 'telegram.me', 'telegram.dog', 'tg:'],
  whatsapp: ['chat.whatsapp.com', 'wa.me', 'api.whatsapp.com', 'whatsapp:'],
  discord: [
    'discord.gg',
    ...[
      'discord.com',
      'discordapp.com',
      'ptb.discord.com',
      'canary.discord.com',
    ].flatMap(host => [`${host}/invite`, `${host}/channels`]),
  ],
}

const isWithin = (path: string, start: string): boolean =>
  path === start || path.startsWith(`${start}/`)

/**
 * The network whose link this is, which its client opens in the app: a link
 * to a chat, a person or a post. The client decides what one leads to; the
 * page opens every other link outside. A host with a path stands for what is
 * under that path alone.
 */
export const networkOfLink = (
  url: string,
  reported: ReadonlyArray<ReportedFeatures> = [],
): Network | undefined => {
  const [, scheme, host, path] =
    /^\s*(?:([a-z][a-z\d+.-]*:)(?:\/\/)?)?(?:www\.)?([^/?#\s]*)([^?#\s]*)/i.exec(
      url,
    ) ?? []
  const at = (scheme ?? 'https:').toLowerCase()
  const leads = /^https?:$/.test(at)
    ? `${(host ?? '').toLowerCase()}${path ?? ''}`
    : at
  return NETWORKS.find(network =>
    (
      reported.find(row => row.network === network)?.linkHosts ??
      ownLinkHosts[network] ??
      []
    ).some(start => isWithin(leads, start)),
  )
}

/** Whether a network has one of the page's actions. */
export const can = (
  network: Network,
  feature: Feature,
  reported: ReadonlyArray<ReportedFeatures> = [],
): boolean => featuresOf(network, reported).includes(feature)

/** What Auto-delete offers without the shell's word: Telegram's times. */
const AUTO_DELETE_TIMES = [86_400, 604_800, 2_678_400]

/** The timers a network's Auto-delete offers, in seconds; 0 is off. */
export const autoDeleteTimes = (
  network: Network,
  reported: ReadonlyArray<ReportedFeatures> = [],
): ReadonlyArray<number> => [
  0,
  ...(reported.find(row => row.network === network)?.autoDeleteTimes ??
    AUTO_DELETE_TIMES),
]

type Listed = {
  readonly id: string
  readonly network: Network
  readonly chats: ReadonlyArray<{ readonly id: string }>
}

type Accounts = {
  readonly accounts: ReadonlyArray<Listed>
  readonly selectedAccountId: string
  // What the shell reported its networks have (`ReportedFeatures`).
  readonly reportedFeatures?: ReadonlyArray<ReportedFeatures>
}

/**
 * The selected account's network. The person selects no account: it is the
 * open chat's (`openChatStep` in main.ts), so these two are for what shows
 * with an open chat. Anything else asks every account.
 */
export const selectedNetwork = (model: Accounts): Network =>
  model.accounts.find(account => account.id === model.selectedAccountId)
    ?.network ?? 'telegram'

/** A chat's network. */
export const networkOfChat = (model: Accounts, chatId: string): Network =>
  accountOfChat(model.accounts, chatId)?.network ?? selectedNetwork(model)

/** Whether the selected account's network has one of the page's actions. */
export const canHere = (model: Accounts, feature: Feature): boolean =>
  can(selectedNetwork(model), feature, model.reportedFeatures)

/** Whether a chat's network has one of the page's actions. */
export const canInChat = (
  model: Accounts,
  chatId: string,
  feature: Feature,
): boolean => can(networkOfChat(model, chatId), feature, model.reportedFeatures)

/**
 * The account a chat belongs to. Chat ids are namespaced by their account
 * (`account:chat`), on every network.
 */
export const accountOfChat = <A extends Listed>(
  accounts: ReadonlyArray<A>,
  chatId: string,
): A | undefined =>
  accounts.find(account => chatId.startsWith(`${account.id}:`)) ??
  accounts.find(account => account.chats.some(chat => chat.id === chatId))

/** That account's id; the selected one's for a chat of no account. */
export const accountIdOf = (model: Accounts, chatId: string): string =>
  accountOfChat(model.accounts, chatId)?.id ?? model.selectedAccountId

/**
 * The Model as what is a chat's own is drawn with: files and media are the
 * selected account's (the open chat's), and a profile or a photo opened from
 * elsewhere may be another's.
 */
export const ofAccount = <M extends Accounts>(model: M, chatId: string): M => {
  const id = accountIdOf(model, chatId)
  return id === model.selectedAccountId
    ? model
    : { ...model, selectedAccountId: id }
}

/** The networks the accounts are on, in `NETWORKS` order. */
export const networksOf = (
  accounts: ReadonlyArray<{ readonly network: Network }>,
): ReadonlyArray<Network> =>
  NETWORKS.filter(network =>
    accounts.some(account => account.network === network),
  )

/**
 * Whether chat rows carry their network's badge: once the accounts are on
 * more than one network. A list of one network's chats has nothing to tell
 * apart, and looks as that network's own app does.
 */
export const showsBadges = (
  accounts: ReadonlyArray<{ readonly network: Network }>,
): boolean => networksOf(accounts).length > 1

/** A chat-list tab for a network's chats: `n:whatsapp`. */
export const networkTab = (network: Network): string => `n:${network}`

/** The network a chat-list tab is for, if it is a network's tab. */
export const tabNetwork = (tab: string): Network | undefined =>
  NETWORKS.find(network => networkTab(network) === tab)

/** A chat-list tab for one of an account's Telegram folders. */
export const folderTab = (accountId: string, folderId: number | ''): string =>
  `f:${accountId}/${folderId}`

/** The account and folder a tab is for, if it is a Telegram folder's. */
export const tabFolder = (
  tab: string,
): { readonly accountId: string; readonly folderId: number } | undefined => {
  const slash = tab.lastIndexOf('/')
  return tab.startsWith('f:') && slash > 0
    ? {
        accountId: tab.slice(2, slash),
        folderId: Number(tab.slice(slash + 1)),
      }
    : undefined
}

/** The networks whose message ids are numbers in sending order (Discord's
 *  are the time they were given out). */
export const IDS_IN_ORDER: ReadonlySet<Network> = new Set<Network>([
  'telegram',
  'discord',
])
