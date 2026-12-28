/*
 * The shapes of opening a person's, group's or channel's profile from
 * wherever their name or picture is (who.ts, docs/plans/usability.md): who
 * it is, the page of someone this account has no chat with, and the places
 * Back returns to. Schemas only, for `main.ts` and `message.ts`.
 */
import * as Option from 'effect/Option'
import * as Schema from 'effect/Schema'

import { AccountPanel } from './accountPanelSchema'
import { Aside } from './asideSchema'
import { ProfileState } from './chatFace'
import { DetailsState } from './messageInfo'
import { Members, Person } from './peopleSchema'
import { ReactorList } from './reactionsSchema'
import { RoomPanel } from './roomsSchema'
import { Roster } from './rosterSchema'
import { PostsState, ShownStories, StoryViewer } from './storySchema'

/** Someone or something with a name, as the place that shows it knows it. */
export const Who = Schema.Struct({
  // The account that sees them; left out, the open chat's.
  accountId: Schema.optional(Schema.String),
  // A `Sender::id` or a `Person::user`; '' where the network does not say.
  id: Schema.String,
  name: Schema.String,
  // Their chat, where the place knows it.
  chatId: Schema.optional(Schema.String),
  // Oneself, by one's own @name: a page about oneself, not `chatId`'s,
  // which is the chat of saved messages.
  oneself: Schema.optional(Schema.Boolean),
  photo: Schema.optional(Schema.Number),
  mini: Schema.optional(Schema.String),
})
export type Who = typeof Who.Type

/** The page of someone who has no chat here: a chat's own is `profile`. */
export const PersonPage = Schema.Struct({
  accountId: Schema.String,
  // As it was asked for, and what the network said.
  who: Who,
  status: Schema.Literals(['Loading', 'Loaded', 'Failed']),
  error: Schema.String,
  person: Schema.optional(Person),
  wholeBio: Schema.Boolean,
})
export type PersonPage = typeof PersonPage.Type

/**
 * What was on the screen when a profile opened over it, put back by Back: a
 * profile, or the dialog the name was in. What each had loaded stays.
 */
export const LeftPlace = Schema.Struct({
  // Where it had been scrolled to is kept under this number (whoPlace.ts).
  id: Schema.Number,
  profile: Schema.Option(ProfileState),
  page: Schema.Option(PersonPage),
  members: Schema.Option(Members),
  posts: Schema.Option(PostsState),
  shown: Schema.Option(ShownStories),
  viewer: Schema.Option(StoryViewer),
  roster: Schema.Option(Roster),
  reactors: Schema.Option(ReactorList),
  details: Schema.Option(DetailsState),
  aside: Schema.Option(Aside),
  room: Schema.Option(RoomPanel),
  accountPanel: Schema.Option(AccountPanel),
  settingsOpen: Schema.Boolean,
  contactsOpen: Schema.Boolean,
})
export type LeftPlace = typeof LeftPlace.Type

export const WhoState = Schema.Struct({
  page: Schema.Option(PersonPage),
  // The places Back goes to, the last one last.
  left: Schema.Array(LeftPlace),
  // Numbers them.
  count: Schema.Number,
})
export type WhoState = typeof WhoState.Type

export const noWho: WhoState = { page: Option.none(), left: [], count: 0 }

export const whoMessages = {
  // A name or a picture, wherever it is.
  OpenedWho: { who: Who },
  // Somebody named in a text of the open chat.
  ClickedNamed: { user: Schema.String, name: Schema.String },
  LoadedWho: { accountId: Schema.String, id: Schema.String, person: Person },
  FailedWho: {
    accountId: Schema.String,
    id: Schema.String,
    error: Schema.String,
  },
  ClickedWhoAgain: {},
  // The profile's cross, where Back would lead to another place.
  ClosedProfiles: {},
}
