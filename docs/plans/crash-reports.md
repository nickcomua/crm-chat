# Crashes: what one leaves, and the one of 29 December 2026

## The report

`desktop/src/crash.rs`, on Linux and Android. Each run opens a file in
`crashes/` beside the app's data and holds a lock on it. The next start removes
the files of runs that ended well (they are empty) and keeps the others, the
newest five of each kind:

- `crash-<time>.txt`: a signal ended the app (an abort, a bad address, a stack
  that got too deep).
- `panic-<time>.txt`: only panics that were caught, so the app went on. Five
  per run at most.

A report looks like this:

```
crm-chat 0.1.0 android aarch64, 2026-12-28 23:09:18 UTC
signal 6 (SIGABRT), code -1, on thread tokio-rt-worker (6122)
#00 libcrm_chat_desktop_lib.so+0x1a2b3c
#01 …
```

Where it applies there is a line more: `TDLib ends the app: check … at
Scheduler.cpp:125`, `at the end of the stack: most likely too deep`, `at
address 0x10: a null pointer`, or `panic on thread … at <file>:<line>: …`.

The offsets are for `llvm-symbolizer` or `addr2line`, on a library of the same
commit built with symbols; a return address is one instruction past its call.
On Android the lines are in the log as well, with the tag `crm-chat-crash`.

Nothing is sent anywhere. A report names places in the code only: a panic's
message is kept where it is fixed words, and left out where it was made at run
time (it may quote a chat); of TDLib's last message only the check that failed
and its place are kept. What the default panic hook prints to the error output
is as before.

After a crash the settings have it for two weeks, on "Data and downloads": "The
app closed unexpectedly", with a button that copies the newest report. No
window opens for it.

Not covered: a crash in Java or Kotlin (Android's log has those), the web view's
own processes, a kill by the system for memory, and anything before the app's
setup has run.

## 29 December 2026: SIGABRT on `tokio-rt-worker`

Seen: Back closed the app, it was opened again a second later, and about two
seconds after that the old process aborted, without a message. The person saw
an empty window, then a new start.

1. Android finishes the activity on Back unless the app was started from the
   launcher. Started by a notification, a shortcut, or `am start -n`, Back
   destroyed the only window, and with it the Rust side ended by `exit()`. That
   start was one by `am start -n`, from a test round.
2. `exit()` destroys C++'s statics. TDLib was closed in an `atexit` hook, but
   TDLib makes some statics only when a client first needs them, and those are
   destroyed *before* the hook runs. So the clients ran on without them while
   they were being closed.
3. TDLib then aborts, on a thread of its own. Such a thread has the name of the
   thread that made it.

Proven here on Linux (`crates/telegram/examples/exit_check.rs`, `300 late`):
with a client that still has work at exit, about half the runs or more end by
SIGABRT, and the stacks show points 2 and 3. That the phone's crash was this
one is likely, not proven: it left no stack. The state, the moment, the signal
and the missing message fit.

Mended: Back only moves the app to the background; the app closes TDLib before
`exit()`; no request reaches TDLib after that; and Android's process, or one
whose TDLib did not close in time, ends by `_exit`, which destroys nothing.
