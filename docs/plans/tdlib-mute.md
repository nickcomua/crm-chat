# TDLib: an own mute is not undone by an older answer

`nix/tdlib-mute-not-undone.patch`, applied to every TDLib build in
`nix/tdlib.nix`.

## What happened

Measured on 2026-12-28 with a test account. A muted the chat with B and
unmuted it at once, and opened B's profile between the two
(`integration/networks/examples/telegram_unmute.rs`). In 2 of 6 rounds the
chat was shown muted here from then on, while Telegram, asked by A's second
session, had it unmuted. In the round that was timed, the row turned 83 ms
after the unmute was done.

With the patch, the same day and the same way: 0 of 12 rounds.

Telegram's profile of a person, group or channel, and its list of chats, say
whether the chat is muted. The answer is as the chat was when the server wrote
it. TDLib believes it whenever it comes, also when the setting was changed
here in between, and nothing puts it right until the next change.

The client cannot tell it from a change made on another device: TDLib reports
both as `updateChatNotificationSettings`.

## What the patch does

While an own change of a chat's settings is on its way, and for 10 seconds
after the server took it, the settings in profiles and chat lists are left
aside. These still count at any time:

- `updateNotifySettings`, by which Telegram tells of a change in another
  session;
- the settings themselves (`account.getNotifySettings`), which TDLib asks for
  after a change was refused.

Not covered: an older answer that comes more than 10 seconds after the change,
and the settings of a forum's topics, which TDLib keeps elsewhere.
