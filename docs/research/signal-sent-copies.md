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
that change alone; one more is on top, below. The workspace's `Cargo.toml` puts it in the place of the
library with a `[patch]`, so presage has it too and there is one copy. Nothing
of its code is in this repository. Tested offline; that a phone now makes no
wrong person is not proven.

**No sending with another library.** `crates/signal/src/sending.rs` refuses to
send, with a sentence, in a build without the feature `library-mended`.
`agpl-signal` brings that feature, and `crates/signal/build.rs` stops a build
that has it when `Cargo.lock` names any other libsignal-service than the
fork's commit it knows, or two of them. Whoever moves presage or the library to another version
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

## Proving it on a phone

Agreed on 2026-12-27; not run yet. A stranger found by phone number is reached
by the number's id, which the fault never concerned: a text by number alone
proves nothing. So, from a test account B to someone who agreed to it:

1. A read-only look at B's shared list (counts and rule names only). Is the
   person in it twice already, they cannot serve.
2. One search by their number, one text. They answer as they would anybody.
3. The app moves the number's chat to the account's. Does its id still begin
   with `PNI:`, stop: the second text would prove nothing.
4. A second look, one text into the account's chat, a third look. Never a
   third text; a security check, a limit or a refusal ends it.

The count of "an account's id as that of a number" is the same in the second
and third look: the mend holds. Higher: the fault is there. Either counts only
if the list's version rose in between with device 1, the phone, as its last
writer. The number of people says nothing: the person themself is a new one.

**What it does to the contacts**, read in Signal for Android's source (main,
December 2026), not tried. The first text makes a row for the number's id on
B's phone and saves its key, as the official app's own copies do. The answer
carries a signed word that both ids are one person; the phone checks it with
that key and makes one row of the two. Until then B may see somebody twice
whose number is in B's address book, where the copy does not name the number.

## The number in the copies, and the signed word

The fork's second commit, 087eba485f6d98513bc5b2fb6fc9ad2c96409cf3, asks the
key store two things (`SessionStoreExt`), which `crates/signal/src/store.rs`
answers; a store that says nothing changes nothing, so presage is as it was.

- **A recipient's number**, for the copy, as the official app has it.
- **Whether somebody wrote to this account's number.** They do not know whose
  account it is. What is sent to them, presage's own delivery receipts too,
  then carries the signed word, until they received something with it. The
  official app does the same; a linked device has the key.

Tested offline, not tried on Signal.
