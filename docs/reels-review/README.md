# Reels review · «1000 improvements» (December 2026)

On 2026-12-09 the user asked for 1000 improvements and fixes to the Reels and Shorts section. The work was split into five parallel sessions, each owning its own files, with a target of about 200 real items each (no padding: a session stops and reports the true count when real items run out).

The user then asked for a checkpoint at one third, and to stop as soon as possible: **209 items** shipped in **0.3.69**. Work resumes from the "Next" section at the end of each log.

| Log | Area | Files owned | Items (0.3.69) |
|---|---|---|---|
| [ST](ST.md) | Studio | `src/components/ReelsStudio.tsx`, `src/studio.ts`, `src/components/StudioLines.tsx`, `src/components/StudioPauses.tsx`, `src/components/LineWords.tsx`, `src/savedEdits.ts` | 57 |
| [RV](RV.md) | Reels tab, project panel, topics list | `src/components/ReelsView.tsx`, `src/reels.ts`, `src/topics.ts`, `src/projects.ts`, `src/components/TopicPanel.tsx` | 54 |
| [TA](TA.md) | Topic analysis and silence (Rust) | `src-tauri/src/convert/topics.rs`, `src-tauri/src/convert/silence.rs`, `src-tauri/src/analysis_cache.rs` | 38 |
| [SW](SW.md) | Word timing, subtitle files, editor timeline (Rust) | `src-tauri/src/convert/words.rs`, `src-tauri/src/srt.rs`, `src-tauri/src/timeline.rs` | 45 |
| [EX](EX.md) | Package export, cutting, music removal (Rust) | `src-tauri/src/convert/run.rs`, `src-tauri/src/convert/args.rs`, `src-tauri/src/convert/request.rs`, `src-tauri/src/separate.rs` | 15 |
| | | **Total** | **209** |

## Rules each session followed

- Edits to shared files (`src/i18n.ts`, the CSS files, `src/dev-mock.ts`, `src-tauri/src/lib.rs`, `src-tauri/src/errors.rs`) small and local; new Rust tests inside the session's own file, not `convert/tests.rs`.
- Commits grouped by theme with the item IDs in brackets, pushed to `main` after a rebase; no release from a session. The parent session checks the combined `main`, writes the release notes and runs `npm run release` once.
- Media changes count as done only after a run on real files (`khama-bench`).

## Added by the parent session at the checkpoint

- `SPEECH_FORMAT` in `topics.rs` raised to 2: SW-29..SW-35 changed how whisper output is read, so transcripts cached before 0.3.69 are made again instead of keeping the old word times.
- The round-3 converter suite (84 cases from 0.3.66) re-run on the combined `main`, because EX changed the cut plan that every video preset uses; see the 0.3.69 row in [TESTING.md](../TESTING.md).

## Open across areas

- The full Reels flow (find topics → studio → package) has not been run end to end on the real recordings since these changes; each session checked its own part.
- CSS is at 138 of its 140 KB budget after this round: the next UI items need to remove as much CSS as they add, or the budget needs a decision.
- Left in the studio log for files it did not own: judge a clip's kind again after its edges move (`topics.ts`), and `disabled` in `Pick`.
