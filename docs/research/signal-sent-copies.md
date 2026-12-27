# Signal: wrong people made by the library's copies of sent messages

Found on 2026-12-24. Read in the public sources of the library and of Signal
for Android, and it fits what two test accounts' shared lists hold. Not proven
by an experiment.

**The fault.** After each message or edit, to a person or a group,
libsignal-service (e4b545d, its newest on that day) sends the account's other
devices a copy. `create_multi_device_sent_transcript_content` in
`src/sender.rs` fills `destinationPniIdentityKey` there for every recipient.
Signal's protocol file says "Only set for PNI destinations", a recipient known
by the phone number's id. Signal for Android then takes the account's id
beside it for a number's id, saves the key, and so makes a new person of it,
which goes into the list all devices share. It happens once for each person
written to and for each member of a group written to. What the owner sees of
such a person on the phone is not known. We know no safe way to take one away:
the phone would write it back.

**Other places.** That function is the only one that fills the field, and
messages, edits, reactions, deletions, polls, timers and group messages all
pass through it. Stories, read marks, typing, receipts and what the devices
tell each other do not. Our own code never fills it.

**The mend** is one condition in the library: the key only for a PNI. It is in
the owner's public fork, https://github.com/nickcomua/libsignal-service-rs,
branch `sent-transcript-pni-key`, commit
8214f3e6a6cfb1328132415a9ec7cbfa8b944231, which is the library's e4b545d and
that change alone. The workspace's `Cargo.toml` puts it in the place of the
library with a `[patch]`, so presage has it too and there is one copy. Nothing
of its code is in this repository. Tested offline; that a phone now makes no
wrong person is not proven.

**No sending with another library.** `crates/signal/src/sending.rs` refuses to
send, with a sentence, in a build without the feature `library-mended`.
`agpl-signal` brings that feature, and `crates/signal/build.rs` stops a build
that has it when `Cargo.lock` names any other libsignal-service than that
commit, or two of them. Whoever moves presage or the library to another version
moves the fork, the `[patch]` and that check with it. The `[patch]` goes when
the authors have the change.

## The owner's choice

The owner took the first on 2026-12-27, and the fork is public since then. The
change has not been offered to the authors yet: no issue, no pull request.

1. **A public fork** of libsignal-service under the owner's account, with
   `Cargo.toml` pointing to it (a `[patch]`), and the same change offered to the
   authors. Sending works again as soon as it is pushed. The fork has to be kept
   up with the library until the authors have the change. Licence: the fork is
   AGPL-3.0-only as the library is, and public, so its source is offered. For
   our app nothing changes: a build with Signal could be given away only under
   the AGPL before, and still.
2. **Only offer the change to the authors** (an issue or a pull request), and
   keep sending off until they and presage, which names the library's exact
   version, have it. Nothing of ours to keep up and no change for the licence;
   how long it takes is not in our hands.

A third way, a copy of the library or a patch file in this repository, would put
AGPL code into it, which is not wanted.

**Is it known?** On 2026-12-24 a search of the issues and pull requests of
whisperfish/libsignal-service-rs and whisperfish/presage for the field's name,
"duplicate contact PNI" and "sent transcript PNI" found no report of it.
