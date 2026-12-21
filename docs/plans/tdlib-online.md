# TDLib: offline after a message sent while offline

`nix/tdlib-offline-after-send.patch`, applied to every TDLib build in
`nix/tdlib.nix`.

## What Telegram does

Measured on 2026-12-21 between two test accounts, B watching A
(`updateUserStatus`). A had been offline for minutes:

| A does, with the option `online` false | B sees |
|---|---|
| connects, loads the history, reacts, deletes a message | offline |
| sends a message | online, expiring 300 s later |
| sets `online` to false again | online: TDLib sends nothing for an unchanged value |
| sets `online` to true, then false | offline within a second |
| the same while already offline | online, two times of three |

So the server marks a sender online by itself. In ghost mode A showed online
for five minutes after each message, and closing the app did not end it.

The last row is why the client does not switch the option on and off instead:
the two requests can arrive in the other order, which leaves the account
online for five minutes.

## What the patch does

- Setting `online` to false always sends `account.updateStatus(offline)`.
  This also covers ghost mode turned on by a run that starts after one that
  ended while online.
- After each message sent while `online` is false, TDLib says offline again.

B still sees A online for the moment between the two. Only the server could
avoid that.
