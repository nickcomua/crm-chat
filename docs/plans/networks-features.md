# What each network can do

One row per network and capability (the names of `crates/network/src/vocabulary.rs`
and `web/src/networks.ts`): `yes`, `no: reason`, or `later: reason`. Each
network's worker keeps its own rows; keep the others' as they are.

| Network | Capability | State |
|---|---|---|
| Messenger | deleteChat | yes: the web client's task 146 (`remove_type` 0) deletes the chat for this account, both for normal (`m:`) and encrypted (`e:`) chats; an encrypted chat's kept history goes too. For everyone: no, Messenger has no such thing |
| Messenger | archive | yes: task 146 (`remove_type` 1) and task 242 to take it back, for both kinds of chat |
| Messenger | mute | yes: task 144, muted for good or unmuted, for both kinds of chat |
| Messenger | markUnread | yes: task 49 sets the read mark before the newest message; task 21 marks read |
| Messenger | typing | yes for normal chats: fire-and-forget task 3. In encrypted chats it is a no-op: there typing goes over the encrypted protocol, which this client does not send yet |
| Messenger | edit | yes for normal chats: task 742, the account's own messages, at most 5 edits within 15 minutes. later for encrypted chats: the edit goes over the encrypted protocol |
| Messenger | delete | yes for normal chats: unsend (task 33), for everyone only, as the web client offers. later for encrypted chats, for the same reason as edit |
| Messenger | requests | yes: the pending and "other" folders; accepting is task 66, turning down is task 146 (`remove_type` 2) |
| Messenger | pinChats | no: facebook.com/messages has no pinned chats |
| Messenger | groupAdmin | later: making a group is task 130 with a first message, and a group needs two other people; there are only two spare accounts to try it with. Leaving (task 140) is written and waits for it |
| Messenger | people | yes: through facebook.com's own GraphQL. Finding is the search page's people tab (`SearchCometResultsInitialResultsQuery`); someone's card is their profile header (`ProfileCometHeaderQuery`), where the deferred action bar says what this account is to them; friend requests are the requests page and its "sent requests" dialog. The friend buttons (add, cancel, confirm, delete, unfriend: `FriendingComet*Mutation`, the web page's inputs) are sent once, on a tap only. Reading was checked live from the spare account; the buttons were checked offline only, since the only other spare account is already a friend and the main one is a real account. A person's chat is their existing dialog: Messenger makes one with the first message |
| Messenger | profilePhotos | yes: the current photo, large, from the profile header. Older photos: later, they are in the profile's photo albums (another set of queries) |
| Messenger | stories | later: `StoriesTrayRectangularRootQuery` loads them; whether viewing marks one seen is not checked yet, so it stays off |
| Messenger | posts | later: a profile's posts are `ProfileCometTimelineFeedQuery`, a Comet feed of many story kinds (shares, check-ins, life events) that needs its own reader |
| Instagram | deleteChat | yes: "Delete chat" hides it for this account (`IGDInboxInfoDeleteThreadDialogOffMsysMutation`); a new message brings it back. For everyone: no, Instagram has no such thing |
| Instagram | archive | no: Instagram has no Archive |
| Instagram | mute | yes: `useIGDMuteThreadMutation`, muted for good or unmuted |
| Instagram | pinChats | yes: `useIGDPinThreadMutation` / `useIGDUnpinThreadMutation` |
| Instagram | markUnread | yes: `IGDThreadListActionsMarkUnreadOptionOffMsysMutation`; marking read also marks the newest message seen |
| Instagram | typing | later: the web client sends it over MQTT (`/ig_send_message`, `indicate_activity`), which this crate does not speak |
| Instagram | edit | yes: `IGDirectEditMessageMutation`, the account's own texts, within 15 minutes |
| Instagram | delete | yes: unsend for everyone (`IGDMessageUnsendDialogOffMsysMutation`); no deleting for this account alone |
| Instagram | requests | yes: the `PENDING` folder; accept (`useIGDirectAcceptMessageRequestMutation`) or delete (`IGDBulkDeleteMessageRequestsDialogOffMsysMutation`, the sender is not told) |
| Instagram | groupAdmin | yes: make a group of three or more, and leave it; Instagram deletes no group |
| Instagram | people | yes: search, the profile card, follow, unfollow or take a request back, and answer follow requests. A chat with someone is the dialog there is: Instagram makes one with the first message only. Blocking is not offered |
| Instagram | profilePhotos | yes: the current photo, large; Instagram keeps no older ones |
| Instagram | stories | yes, seen unseen: the tray and someone's stories, without the viewer's seen calls (`PolarisAPIReelSeenMutation`, `PolarisAPIForceStorySeenMutation`), and the CDN tells nobody. Replying and reacting: yes, a DM to the author (`IGDirectStoryShareReplyMutation`, words or an emoji), checked offline only so far: the spare b has no story |
| Instagram | posts | yes: a profile's posts, 12 at a time, an album as one message per photo or video |
| Instagram | matchContacts | no: Instagram's web client does not match contacts |
