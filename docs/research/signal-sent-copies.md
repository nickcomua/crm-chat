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

**Until it is mended** nothing is sent on Signal: `crates/signal/src/sending.rs`
refuses it with a sentence, and so also changes to groups, which end in a
message. Reading, read marks, mute, pins of chats and folders stay. The feature
`library-mended` of `crm-chat-signal` takes the refusal away and is only for a
build whose library is changed.

**The mend** is one condition: the key only for a PNI. It is made and tested in
a clone on the build machine; nothing of it is in this repository or published.

## The owner's choice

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
