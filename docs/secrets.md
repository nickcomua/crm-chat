# SecretSpec

Enter the development environment with `nix develop`. It includes SecretSpec
from the pinned nixpkgs input. The official `bws` CLI must be available locally;
it is already installed on this workstation.

## Profiles

`secretspec.toml` declares one set of secrets on `[profiles.default]`.
`[profiles.nixos]` inherits that set and adds nothing of its own.

The user-local config `~/.config/secretspec/config.toml` selects profile
`nixos` when a command omits `--profile`. That name did not used to exist in
this repo, so a bare `secretspec run` looked for a profile the manifest did
not declare. Declaring `nixos` settles that. `--profile default` still
resolves the same declarations, because `nixos` inherits `default` and the BWS
provider stores flat key names rather than profile-prefixed ones.

The same user config defines a provider alias `bws` and does not set
`[defaults] provider`. SecretSpec therefore does not select BWS unless the
command passes `--provider bws`. The project does not commit a provider URI,
a project ID, or an access token. Do not add them to close this gap.

## What is declared

Application credentials, the same key names the legacy worker read:

- `TG_ID` — Telegram application API ID. Required.
- `TG_HASH` — Telegram application API hash. Required.

These two are not secret. The website and the desktop shell are built with the
same values from `web/src/telegramApp.ts` (see "The application credentials"
below). The BWS copies serve only the integration tools: `integration/run.sh`,
the QR approver, and `login-test-account`. If you change the application,
update both.

Integration-test account material, optional so a missing test secret does not
block the app:

- `TG_API_ID_1`, `TG_API_HASH_1`, `TG_USER_ID_1`
- `TG_API_ID_2`, `TG_API_HASH_2`
- `TG_USER_NUMERIC_ID_1`, `TG_USER_NUMERIC_ID_2`

Those names are leftovers already stored in BWS. The TDLib login command and
the integration test do not read or write them. Do not delete or change the
BWS entries.

`TG_SESSION_FILE_1`, `TG_SESSION_FILE_2`, `TG_SESSION_GRAMMERS_1`, and
`TG_SESSION_GRAMMERS_2` are not declared. Nothing in this repo reads them.
If those names still exist in BWS, leave them. Do not delete or change them.
The authenticated check copies the desktop TDLib directory. It does not read
a session file or a grammers session.

`ATTIC_TOKEN` is optional build-tooling material: push access to the
`nickcomua` Attic cache on alta (`https://cache.kaminazuma.com/nickcomua`).
GitHub Actions reads its own copy from GitHub's secret store and pushes what
it builds with `.github/attic-push.sh`. Local BWS configuration is not copied
to a runner. Pulling from the cache needs no token, and Nix checks and package
builds do not need vault access.

No Clerk, Convex, or other legacy credentials are declared.

## Scopes

`secretspec run` without `--scope` injects every secret in the active profile.
Use a scope so a shell does not receive test-account material.

The web and desktop shells need no secrets.

Integration tests:

    nix run .#integration-test --accept-flake-config

That command is documented below. It runs the checks under:

    secretspec run --provider bws --scope app -- COMMAND
    secretspec run --provider bws --scope integration -- COMMAND

Run the command from this repository so SecretSpec finds `secretspec.toml`.
`--profile nixos` is optional on this workstation because the user config
already selects it. Pass `--profile default` on a machine whose user config
selects `default`.

## The application credentials

A Telegram application ID and hash name the client, not a user. Every Telegram
client ships its own, so they are not secret. `web/src/telegramApp.ts` holds
them, and the page passes them to the Telegram client for login and restore.
They are part of every website build, including the GitHub Pages copy, and of
the desktop shell, which opens the same page. A static host has no other way
to give them to the page. Without them, a reload could not restore the session
saved in the browser.

The page never asks for an API ID or hash. Nothing reads them from the
environment at run time.

## Serving the web shell

Serve the Nix-built website with `vite preview`:

    nix run .#website-serve --accept-flake-config            # http://127.0.0.1:4173/
    nix run .#website-serve --accept-flake-config -- ROOT PORT

Or run the dev server from this repo:

    npm run dev --prefix web -- --host 127.0.0.1 --port 4173 --strictPort

The dev server serves the Telegram client wasm from `CRM_CHAT_TELEGRAM_WEB`,
which the dev shell sets to the Nix build (`telegramWeb`). Run it from
`nix develop` (or direnv) so that variable is present. On aarch64-linux the
default shell leaves that build out (it takes ~13 minutes after any Rust
change); use `nix develop .#web` there.

## GitHub Pages

The `check` workflow publishes `nix build .#website-pages` to
https://nickcomua.github.io/crm-chat/ on every push to `main`. That package is
the website built with the base path `/crm-chat/` (`CRM_CHAT_BASE` in
`web/vite.config.ts`), with the same built-in application credentials.
`nix run .#integration-test-login` logs in to that build too, served under
`/crm-chat/` by a static server (`integration/static-serve.mjs`).

## The Android signing key

The `release` job signs the APK it publishes from `main` with the release
environment's `ANDROID_SIGNING_P12` secret, the keystore that
`nix run .#android-install` keeps at
`~/.local/share/crm-chat/android-signing.p12`, in base64. Only `main` may
deploy to that environment. Anyone holding the key can sign an update that
replaces the app and reads its Telegram sessions. See `docs/plans/android.md`.

## Providing values

Store values in the BWS project selected by the user-local `bws` alias. From
this repo:

    secretspec set TG_ID --provider bws

SecretSpec prompts for the value. Do not pass the value as an argument: the
BWS CLI can place it on a process command line. Do not paste a secret value
into chat, tickets, pull requests, or commits. `TG_ID` and `TG_HASH` are the
exception: they are committed in `web/src/telegramApp.ts`. To switch the
application, change that file and set both keys here to the same values.

Do not delete or change an existing BWS entry. `secretspec set` is how you
rotate `TG_ID` and `TG_HASH`. Do not use it to overwrite leftover test-account
names. The TDLib login command does not write `TG_USER_NUMERIC_ID_<slot>`,
and it does not write session files or grammers sessions, because those
session names are not declared.

Check resolution without printing values:

    secretspec check --provider bws --json --no-prompt

A required secret that is missing makes that command fail. Optional test
secrets may be missing. The access token comes from the user-local provider
credential or from `BWS_ACCESS_TOKEN` in the invoking environment. Configure
that locally; never paste the token into chat or put it on a command line.

## Login a test account

Mykola runs this once per integration-test account, in his own terminal,
from this repository. It is impure: it needs the network, a TTY, `bws` and
`secretspec` on `PATH`, and the user-local BWS config. It is not part of
`nix flake check`.

    nix run .#login-test-account --accept-flake-config -- 1
    nix run .#login-test-account --accept-flake-config -- 2

The command loads `TG_ID` and `TG_HASH` with
`secretspec run --provider bws --scope app`, prompts for the phone number
and the login code, and prompts for the 2FA password with hidden input only
when Telegram asks for it. It logs in with TDLib and writes the account
database under the desktop data directory documented in `docs/plans/tdlib.md`.
Account `1` or `2` is the directory name. It does not write a session to BWS.
It does not overwrite, change, or delete an existing BWS entry. It does not
print the session, a user id, the phone number, the code, the password, the
API hash, or vault identifiers.

`TG_USER_NUMERIC_ID_1` and `TG_USER_NUMERIC_ID_2` stay optional declarations.
The login command does not read or write them. Session-file and grammers
session names are not declared. Do not delete or change those BWS entries.

Do not create Telegram accounts with this command. A phone that is not
already registered is rejected.

## Integration test

`nix flake check` does not call Telegram or BWS. Its sandbox has neither
network nor vault access. The check `integration-offline` runs the integration
binary's `shape` command, which asserts the desktop `Authorized` JSON and does
not open a database. `integration-desktop-skip` runs the shell gate with
`TG_ID` and `TG_HASH` unset and checks that it skips. `credentials` and
`account` stay in the app below.

From this repository, with `bws` on `PATH` and the
user-local SecretSpec config in place. Use the workstation `secretspec` on
`PATH` (the one that can reach BWS), not a bare Nix package that has no
vault token:

    nix run .#integration-test --accept-flake-config

The command needs network and the BWS vault. It is not part of `nix flake check`.

When `TG_ID` and `TG_HASH` are both absent, the command prints
`integration-test: skip (TG_ID and TG_HASH are absent)` and exits 0, so a run
without those secrets does not fail. A value that is present but not in the
shape the apps accept still fails. The app scope must inject only those two
Telegram keys.

The same values are then used for a real TDLib connection, the client behind
the Tauri commands `telegram_restore`, `telegram_begin_login`, and
`telegram_load_account`. The check opens a throwaway database, requests QR
login, and requires Telegram to accept the application credentials. It does
not print the login link. It then copies the desktop TDLib directory and
restores logged-in accounts from the copy. Each account must match the
desktop `Authorized` shape and must include at least one chat. One saved
account then approves a fresh QR login in that same copy, and the new session
must list chats too. The probe session is logged out. The saved accounts are
not. The saved directory is not modified. If it has no account, the command
prints `NEEDS TEST ACCOUNTS:` and exits 2. It does not read BWS session
entries. Phone, code, and 2FA login stay on the interactive
`login-test-account` command.

Tokens and secret values are not printed. Output is pass, or a TDLib error
code.

Do not paste command output that contains secret values.
