# WebKitGTK: a page freezes when it closes a `blob:` video that still opens

A report for WebKitGTK. It has not been sent. The owner decides that.

## What happens

A page closes a video while it is still opening. Now and then the page stops
for good. Its main thread and a thread of the player wait for each other.

Seen with WebKitGTK 2.54.1, GStreamer 1.28.7, Linux on aarch64, X11 (Xvfb),
no sound server.

## How to show it

The files are in `docs/research/webkitgtk-video-close-freeze/`. No part of our
app is needed.

1. `node server.mjs 8080 film.mp4 log.txt`. Any MP4 of some megabytes will do.
   Ours had 15.6 MB.
2. `MiniBrowser "http://127.0.0.1:8080/#open"`.

The page has three lanes. Each makes a `<video>` with a `blob:` address, waits
0 to 1.5 s, then takes the `src` away and calls `load()`. The server writes
`STILL for 20 s` into the log when the page no longer answers.

We held the browser on one processor core, and other work ran on the machine.

| Run | Videos closed before the page stopped | Stacks |
|---|---|---|
| 1 | about 60 | yes, this fault |
| 2 | about 40 | yes, this fault |
| 3 | about 320 | yes, this fault |
| 4, earlier | about 240 | none (gdb was not allowed) |
| 5 and 6, earlier, 90 s each | 480 and 240, no freeze | |

## Why

The stacks are in `stacks.txt` there. The lines are of
`MediaPlayerPrivateGStreamer.cpp` in 2.54.1.

1. A player thread posts the file's list of streams. It runs
   `handleStreamCollectionMessage`, which calls `callOnMainThreadAndWait`
   (line 1975). The thread now waits for the main thread. It is a streaming
   thread, so it holds the stream lock of a pad.
2. The main thread is in `tearDown`, at
   `gst_element_set_state(..., GST_STATE_NULL)` (line 273). To stop the pads it
   needs that lock.
3. Neither goes on.

`tearDown` turns off the bus's sync messages only after this call (line 276).
`m_isPlayerShuttingDown` is already true by then, but
`handleStreamCollectionMessage` does not look at it.

Only playbin3 does this: with the old playbin the function returns at once.
WebKit always takes playbin3 for `blob:`, media source and media stream.

Every way to close a player leads to `tearDown`: `load()`, another `src`, and
the garbage collector. So a page cannot avoid it, except by not closing a
video before its first data.

## What could mend it

Not built and not tried by us.

- Wait through `m_sinkTaskQueue.enqueueTaskAndWait`, as line 3991 does.
  `tearDown` calls `m_sinkTaskQueue.startAborting()` first (line 227), which
  ends such a wait. A message sent on the main thread itself needs a branch
  of its own.
- To look at `m_isPlayerShuttingDown` before the wait makes the fault rarer,
  but a thread that already waits stays stuck.

## What our app does

See "A freeze closing a video" in `docs/plans/messaging-features.md`.
