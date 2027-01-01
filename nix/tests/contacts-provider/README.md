# What the app writes to the phone's contacts, against Android itself

`PhoneContactWriterTest.kt` runs the app's `PhoneContactWriter` against
Android's own contacts provider, `ContactsProvider2`, with its real SQLite
database, on the JVM: no phone, no emulator, no network. The check is
`android-tests` (`nix/android-tests.nix`), which runs the app's other Kotlin
tests too:

    nix build .#checks.x86_64-linux.android-tests --accept-flake-config -L

`NoticeFacesTest.kt` is here for the same Android: it reads the pictures back
out of the notification and out of the app's shortcuts. Whether Android's own
screens then draw them it cannot say: Robolectric has no such screens.

The contacts' test is here because two faults reached the phone that neither the compiler nor
a reading of the app could show: a column the provider does not give out, and
a new contact without a single value, on which the provider fails.

## What is Android's

- The provider, its vCard library and its common library: the sources of
  `android17-release`, fetched by hash and compiled unchanged but for the
  answers below.
- Android 17's framework, as Robolectric packs it (`jars.json`), and the same
  as it is built, to compile against. Both are big: some 515 MB are fetched the
  first time, and nothing while the tests run.

## What is not

Answered here, because Robolectric has no such part of the system:

1. **Which apps bring a company directory?** None
   (`ContactDirectoryManager.getDirectoryProviderInfos`).
2. **Does this user take the contacts of a parent profile?** No
   (`UserUtils.shouldUseParentsContacts`): a phone with one user.
3. **Which accounts' apps sync contacts, and which take changes?** The test
   says it (`syncAdapters` in the test): a cloud account that does and a
   messenger that does not.

Also stand-ins: AndroidX's activity and permission check (`stand-ins/`, the
app's code compiles against them unchanged), the provider's usage counters,
and its build-time switches. The switches that are on, are on because the
phone's later version of the provider has them on or has dropped them.

## What it does not show

- Android's question for the permission, and GrapheneOS's Contact Scopes.
- The page and the bridge between it and the app.
- A provider other than Android 17's first release. Phones get newer ones,
  and makers change it.

## Licence

The provider and its libraries are Copyright The Android Open Source Project,
Apache License 2.0 (<https://www.apache.org/licenses/LICENSE-2.0>); each source
file has the notice. The two changes above are made while building. Robolectric
is under the MIT licence. None of it is in the app or in anything given out.

## A newer Android

Take the three revisions in `nix/android-tests.nix` from the new release's
branch, the matching `android-all` there and `android-all-instrumented` in `jars.json` (Robolectric's
`DefaultSdkProvider` names the one it takes), and the number in the test's
`@Config` and in `AndroidManifest.xml`.
