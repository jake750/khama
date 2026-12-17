# Khama

Talk to the user in Arabic.

## Releases
- No PRs: commit finished work and push straight to `main` (from a worktree, rebase on `origin/main` first, then `git push -q origin HEAD:main`). Don't wait for the user to merge.
- Any change to the app itself (source, native/config, icons, assets, dependencies) ships in a new release without asking: `npm run release` (default `patch`; or `minor`/`major`/`X.Y.Z`). It bumps the 5 version files, commits and pushes to `main`. CI, scripts, tests and docs ride in the next release.
- `build.yml` sees the new version on `main`, builds every platform plus the signed APK, publishes the release and creates the `vX.Y.Z` tag. Never tag, build release files locally or upload by hand (local test builds for the user are fine).
- To wait for CI: `gh run watch <id> --exit-status` in the background, never polling.
- After a release, don't send the installer or the APK: the app updates itself. Send them only if the user asks or the in-app update is broken for that release.
- How the project is run (definition of done, commits, testing, releases): `docs/PROCESS.md`, `docs/TESTING.md`, `docs/RELEASING.md`.

## Keep output short
- Tests: `cargo test -q --manifest-path src-tauri/Cargo.toml`; `npx tsc --noEmit`; `git push -q`; `npm ci --silent`.
- Grep or read line ranges instead of whole files. Android signing and local builds: `docs/ANDROID_RELEASE.md`.

## Reels review in progress («1000 تحسين»)
- Paused after 209 of ~1000 items (0.3.69). To continue: read `docs/reels-review/README.md`, then each log's "Next" section (`ST`, `RV`, `TA`, `SW`, `EX`).
- Run it as five parallel sessions (`fresh` context, own worktree), one per log, each owning only that log's files (table in the README). New IDs continue each log's numbering.
- Each session: commit and push to `main` after every 10–20 items (usage limits stop all five at once), never `npm run release`, no edits to `docs/DECISIONS.md`, `docs/TESTING.md`, `src/changelog.ts`.
- The parent session checks the combined `main` (tests, clippy, CSS budget 140 KB, and the converter suite if `args.rs`/`run.rs` changed), writes the release notes and docs, then releases once.

## Eight-area improvements (December 2026)
- Round 1 stopped early at the user's request: 102 items in 0.3.73 (design, lightness, speed, performance, editing tools, reading links and files, UX, security). To continue: `docs/improve-2026-12/README.md` (rules, ports 1431–1438, decisions waiting for the user), then each log's "Next".
- Same set-up as the Reels review: one fresh session per area in its own worktree, `KHAMA_PORT=<port>` for the dev server and e2e, the parent checks and releases once.
