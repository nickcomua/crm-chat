---
name: merge
description: >-
  Merge requested changes into main for nickcomua/crm-chat through a verified
  GitHub pull request after passing the full local Nix CI suite and required
  remote check workflow. Only invoke when the user explicitly requests merging
  or landing changes, not for review, preparation, running checks alone, or
  skill setup.
disable-model-invocation: true
---

# Merge workflow for `crm-chat`

This skill merges changes in `nickcomua/crm-chat` into `main`.

Once invoked for an explicit merge request (including `/merge`), proceed directly through the workflow below. Do not stop to ask whether the user wants to merge or respond to `/merge` by waiting for another merge confirmation. Only stop for genuine blockers, unresolved scope, ambiguous conflicts, or failing/unmet gates.

## Repository policy and constraints

- `main` moves only by pull-request merge; a GitHub ruleset blocks direct pushes even for admins (`docs/project-context.md`, `docs/adr/0001-repo-cutover.md`). Never push directly to `main`. Publish only to the GitHub remote (`<remote>`, below); never push to any other remote, such as a local mirror.
- Do not open or update a pull request until the full local CI pass succeeds on this machine (`AGENTS.md`, `docs/project-context.md`, `.github/workflows/check.yml`). A partial test, lint, or build run is not a substitute.
- Do not commit secrets, dotenv files, BWS tokens, or Telegram credentials (`docs/secrets.md`, `docs/project-context.md`).
- Keep all terminal commands non-interactive: prefix Git commands that can open an editor (`commit`, `merge`, `rebase`) with `GIT_EDITOR=true`, use `git --no-optional-locks status`, and never start an interactive rebase.
- The feature branch is kept rebased on `main`, never merged with it. After a rebase, publish the feature branch with `git push --force-with-lease`; never force-push `main`.

## Find the GitHub remote

Do not assume the GitHub remote is named `origin`. Before any fetch or push, find the remote whose URL is `github.com/nickcomua/crm-chat` (HTTPS or SSH, with or without `.git`):

```sh
git remote -v | awk '$2 ~ /github\.com[:\/]nickcomua\/crm-chat(\.git)?$/ && $3 == "(push)" { print $1; exit }'
```

Throughout this skill, `<remote>` stands for that name. Substitute it literally in every command; shell variables do not carry over between separate tool calls. If no remote matches, stop and report that nothing has merged.

## 0. Rebase onto `main` first

Before anything else (preflight, committing, CI), rebase the current branch onto the latest `main`:

1. `git fetch <remote> main`
2. If `HEAD` is on `main` or detached, create the feature branch first (`git checkout -b nick/<short-slug>`) so the rebase never moves `main`.
3. `GIT_EDITOR=true git rebase --autostash <remote>/main` (`--autostash` carries uncommitted work across the rebase and restores it afterwards).
4. Resolve conflicts as described in Step 3's conflict rules, then `GIT_EDITOR=true git rebase --continue`. If the intended result is ambiguous, `git rebase --abort`, report that nothing has merged, and stop.

Continue with Step 1 only once the branch contains `<remote>/main` (`git merge-base --is-ancestor <remote>/main HEAD`).

## 1. Preflight checks

Run read-only checks to confirm the environment and target rules before changing Git state:

1. Verify required tools and authentication:
   - `git --version`
   - `nix --version`
   - `gh auth status` (must be authenticated to `github.com` with repo access)
2. Verify the remote and the target ruleset:
   - `git remote get-url <remote>` — confirm it points to `nickcomua/crm-chat` on `github.com`.
   - `gh api repos/nickcomua/crm-chat --jq '{default_branch, allow_merge_commit, allow_squash_merge, allow_rebase_merge, delete_branch_on_merge}'`
   - `gh api repos/nickcomua/crm-chat/rules/branches/main` — verify current required status checks (currently `check`), strict up-to-date policy, allowed merge methods, and review/thread-resolution requirements.
3. Inspect current working tree and branch state:
   - `git --no-optional-locks status`
   - `git rev-parse --abbrev-ref HEAD`

Stop and report that changes have not merged if required tools or `gh` authentication are missing, no remote points to `github.com/nickcomua/crm-chat`, or there are no changes to merge relative to `<remote>/main`.

## 2. Prepare branch and commits

1. Never work or commit directly on `main`.
   - If `HEAD` is detached or on `main`, create a descriptive feature branch from `HEAD` (for example, `git checkout -b nick/<short-slug>` or matching the ticket/topic naming convention).
   - If already on a dedicated feature branch, stay on it.
2. Inspect uncommitted and untracked files with `git --no-optional-locks status` and `git diff`.
   - Exclude unrelated changes, build artifacts, and any secret/dotenv material.
   - Stage and commit the requested changes with `GIT_EDITOR=true git commit -m "<clear subject>"`.
   - Nix flakes evaluate Git-tracked files only (`flake.nix`), so every added file that belongs to the change must be tracked and committed before running local CI.

## 3. Sync with `<remote>/main` and handle conflicts

1. Fetch the latest `main`:
   - `git fetch <remote> main`
2. Check whether the feature branch contains `<remote>/main`:
   - `git merge-base --is-ancestor <remote>/main HEAD`
   - Because `main` enforces a strict up-to-date required status-check policy, update the branch whenever it is behind `<remote>/main` (Step 0 normally did this already; `main` may have moved since):
     - `GIT_EDITOR=true git rebase --autostash <remote>/main`, never a merge of `main` into the branch. A branch already pushed is then published with `git push --force-with-lease` (Step 5).
3. **Conflict resolution preference — automatic when intent is clear**:
   - If conflicts occur, inspect every conflicted file and resolve them automatically when the intended result is clear, preserving unrelated changes from `<remote>/main`.
   - If the intended result is ambiguous, resolving requires choosing between competing behaviors, resolution would be unsafe, or checks fail after resolution, abort/leave a clean report and stop—report that changes have not merged, describe the conflicting files and ambiguity, and wait for the user's decision.
   - After resolving clear conflicts, continue the rebase (`GIT_EDITOR=true git rebase --continue`).

## 4. Run required local CI verification

Run all three exact commands on the final branch tip before pushing or updating any pull request:

```sh
nix flake check --accept-flake-config --print-build-logs
nix build .#website .#desktop --accept-flake-config --print-build-logs
nix develop --accept-flake-config -c true
```

Sources establishing these exact invocations:
- `AGENTS.md` (local CI requirement before opening or updating a PR)
- `.github/workflows/check.yml` (`jobs.check`, step `Build and check`)
- `flake.nix` (`checks`, `packages.website`, `packages.desktop`, `devShells.default`)

Verification rules and fallbacks:
- Do not substitute faster partial commands (such as `npm test` or `cargo clippy` alone) for the three commands above (`AGENTS.md`).
- If a check fails:
  - Inspect the failing check (`nix-fmt` uses `alejandra`, `nix-lint` uses `statix`, `clippy` runs `cargo clippy --all-targets -- --deny warnings`, `coreTypes` runs `cargo test -p crm-chat-core --locked` against `web/src/generated/core.ts`, `typescript` runs `npm run typecheck`, `npm run lint`, `npm run lint:eslint`, and `npm test` from `web/package.json`, and `desktop-starts` checks runtime libraries and startup under `xvfb-run` per `flake.nix`).
  - Fix the underlying issue, commit the fix, and re-run all three local CI commands from scratch until all three exit `0`.
  - If a failure cannot be safely resolved within the requested scope (or an external Nix/network failure blocks local verification), stop and report that changes have not merged along with the exact failure.
- Ensure `git --no-optional-locks status` is clean before pushing (`result` / `result-*` symlinks from `nix build` are ignored by `.gitignore`).

## 5. Publish branch and open or update the pull request

1. Record the exact commit being verified and merged:
   - `head_sha=$(git rev-parse HEAD)`
2. Push the feature branch to `<remote>`:
   - `git push -u <remote> HEAD`, or `git push --force-with-lease -u <remote> HEAD` when the branch was already pushed and has since been rebased.
3. Find an existing open pull request for this branch targeting `main`, or create one:
   - `gh pr list --head "$(git rev-parse --abbrev-ref HEAD)" --base main --state open --json number,url,headRefOid`
   - If none exists, create one non-interactively:
     - `gh pr create --base main --head "$(git rev-parse --abbrev-ref HEAD)" --title "<concise PR title>" --body "<body>"`, where the body summarizes the changes and the local CI verification and ends with this exact final line:
       `🤖 Generated with [Claude Code](https://claude.com/claude-code)`
   - Confirm the PR's `headRefOid` matches `$head_sha`.

## 6. Verify all required remote checks and PR gates

Never assume checks will pass or merge while required checks are pending, failing, missing, or stale.

1. Watch and verify checks for the current head commit:
   - `gh pr checks <pr-number> --watch`
2. Inspect full PR readiness on the exact `$head_sha`:
   - `gh pr view <pr-number> --json headRefOid,state,isDraft,mergeStateStatus,reviewDecision,statusCheckRollup`
   - Also check for unresolved review threads via GitHub GraphQL if `mergeStateStatus` is not `CLEAN`.
3. Confirm ALL of the following before merging:
   - `headRefOid` equals `$head_sha` (no unexpected new commits).
   - `isDraft` is `false`.
   - Every required status check from the active `main` ruleset (including `check`) has completed with success on `$head_sha`—none are pending, failing, cancelled, or missing.
   - All review threads are resolved and any required approvals (including any extra approval required by ruleset rules) are satisfied.
   - `mergeStateStatus` is `CLEAN` (not `BEHIND`, `DIRTY`, `BLOCKED`, or `UNSTABLE`).
4. If `mergeStateStatus` is `BEHIND` because `main` advanced while checks ran:
   - Return to Step 3 to update with `<remote>/main`, re-run the full Step 4 local CI pass, push the updated tip, and re-verify Step 6 on the new `$head_sha`.
5. If a remote check fails, an unresolved review thread exists, or an approval gate blocks merging:
   - If it is a fixable code/CI failure within scope, fix it locally, re-run Step 4, push, and re-verify Step 6.
   - Otherwise, stop and report clearly that the changes have **not** been merged and state the exact blocker.

## 7. Merge the pull request and confirm completion

1. Merge the pull request into `main` matching the exact verified commit SHA and the repository's merge-commit practice (confirming `allow_merge_commit` is still enabled from Step 1; use an allowed method if repo settings changed):
   - `gh pr merge <pr-number> --merge --match-head-commit "$head_sha"`
   - Never pass `--admin` to bypass failing, pending, or missing checks or branch rules.
   - Remote head branch deletion is handled automatically by the repository's `delete_branch_on_merge` setting; do not fail the workflow if the remote branch is already gone after merge.
2. Verify the merged state at the destination:
   - `gh pr view <pr-number> --json state,mergedAt,mergeCommit,baseRefName,url` — confirm `state` is `"MERGED"`, `baseRefName` is `"main"`, and `mergeCommit.oid` is present.
   - `git fetch <remote> main`
   - `git merge-base --is-ancestor "<merge-commit-oid>" <remote>/main` — confirm the merge commit is on `<remote>/main`.
3. Report the merged PR URL, target branch (`main`), merge commit SHA, and verified local and remote checks. If any step failed before reaching verified `MERGED` state on `<remote>/main`, report explicitly that the changes have **not** been merged and explain why.
