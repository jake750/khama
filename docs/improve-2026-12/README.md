# Eight-area improvements · تحسينات المجالات الثمانية (December 2026)

On 2026-12-17 the user asked for 20 fixes in each of eight areas, each area in its own chat, and for another 20 every time a round ends, as long as usage allows. Each area runs as its own session (fresh context, own worktree, high effort). This file is the shared rulebook; each session keeps only its own log.

| Log | Area · المجال | What it covers | Not this (belongs to) | Dev port |
|---|---|---|---|---|
| [DSN](DSN.md) | Design · التصميم | How it looks: layout, spacing, type, colour, icons, visual consistency with `docs/DESIGN-SYSTEM.md`, light/dark, RTL, narrow window and phone | Flows, wording, errors (UXP) | 1431 |
| [LGT](LGT.md) | Lightness · الخفّة | Weight: JS/CSS bundle, dead code and CSS, unused dependencies, fonts, installer and APK size, Rust binary and crate features, idle RAM and idle background work | Speed of actions (SPD) | 1432 |
| [SPD](SPD.md) | Speed · السرعة | Time the user waits for one action: cold start, first paint, tab switch, link probe, start of a download or conversion, opening the studio, first progress | Throughput and resource use under load (PRF) | 1433 |
| [PRF](PRF.md) | Performance · الأداء | Efficiency under load: React re-renders, long lists, progress and event rates, CPU/RAM/disk while jobs run, ffmpeg and yt-dlp settings, Rust hot paths, smooth animation and playback | Latency of single actions (SPD) | 1434 |
| [EDT](EDT.md) | Editing · التعديل | The editing tools in the app (the user's choice): trimming and clips, the Reels studio, the editor timeline, subtitle text and word timing, the silence editor, undo, saved edits and what reaches the exported file | Items in the reels logs' "Next" sections | 1435 |
| [RDG](RDG.md) | Reading · القراءة | How the app reads links and media files (the user's choice): link recognition and normalisation, the yt-dlp probe and its JSON, local file info (durations, containers, tracks, rotation, names), errors when something cannot be read | Probe speed (SPD), hostile input (SEC) | 1436 |
| [UXP](UXP.md) | User experience · تجربة المستعمل | How it behaves: flows, errors, empty and loading states, feedback, confirmations, keyboard and focus, accessibility, wording per `docs/STYLE.md`, onboarding, touch on Android | Visual styling (DSN) | 1437 |
| [SEC](SEC.md) | Security · الحماية | Tauri capabilities and CSP, IPC input checks, paths, process arguments, updater, cookies and secrets in logs, dependency audit, Android manifest, network | | 1438 |

## Rules for every session

**What counts.** A real problem found in the code or by measuring, fixed and checked. No padding, no churn for its own sake, no item already done or rejected: check `docs/DECISIONS.md`, `docs/REMAINING.md`, `docs/REVIEW-*.md` and `docs/reels-review/*.md` first. Items in the reels logs' "Next" sections belong to that review. When real items run out, stop and report the true count.

**Rounds.** 20 items per round. After a round, push, then start the next 20 while usage lasts. Commit and push after every 10 items at most: usage limits stop all eight sessions at once.

**Log.** Your log (`docs/improve-2026-12/<ID>.md`) is yours alone. One row per item: ID (`DSN-1`, `LGT-1`, …), the problem with evidence (`file:line`, a measurement), the fix, how it was checked. Speed, performance and lightness items give numbers before and after. End the log with "For the parent": decisions the user must make, test-log rows, changelog lines, and whether `args.rs`/`run.rs` changed.

**Git.** Own worktree. Commits grouped by theme, IDs in brackets (`التصميم: … [DSN-3, DSN-4]`). Before each push: `git fetch -q && git rebase origin/main`, re-run the checks if the rebase brought changes to files you touched, then `git push -q origin HEAD:main`.

**Never.** `npm run release`, tags or local release builds (this overrides the release rule in `CLAUDE.md` for these sessions; the parent session releases once). Edits to `docs/DECISIONS.md`, `docs/TESTING.md`, `src/changelog.ts` or this README. Mass reformatting, renames or file moves: seven other sessions edit the same tree, so edits to shared files (`src/i18n.ts`, the CSS files, `src/dev-mock.ts`, `src/App.tsx`, `src-tauri/src/lib.rs`, `src-tauri/src/errors.rs`) stay small and local.

**Checks before each push.** `npx tsc --noEmit`, `npx eslint src`, `npx vitest run`, `cargo test -q --manifest-path src-tauri/Cargo.toml`, `cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets --features bench -- -D warnings` (plus Android clippy per `docs/ANDROID_RELEASE.md` if you touch `cfg` or Android code), `npx vite build && npm run size`, prettier on the files you changed. Size budget: JS 800 KB, CSS 140 KB, at 776 and 138 before this round, so CSS you add is paid back in the same commit.

**Trying it.** Interface changes: the dev mock on your own port, `KHAMA_PORT=<port> npm run dev`, and `KHAMA_PORT=<port> npm run e2e` (both read `KHAMA_PORT`). Port 1420 may belong to the user's other project: never stop a process you did not start. Media changes (conversion, cutting, silence, topics, words) are done only after a run on real files through the app's code (`khama-bench`, see `docs/TESTING.md`), not from unit tests alone. Every visible text in Arabic and English per `docs/STYLE.md`; right-to-left, light and dark, narrow window.

**Decided by the user, not to reopen.** A19 (field borders stay as they are); «المظهر» not «الثيم», «بدون» not «بلا». The rest is in `docs/DECISIONS.md`.

## Rounds

| Round | Released in | DSN | LGT | SPD | PRF | EDT | RDG | UXP | SEC |
|---|---|---|---|---|---|---|---|---|---|
| 1 | | | | | | | | | |
