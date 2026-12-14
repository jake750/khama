# Reels review · «1000 improvements» (December 2026)

On 2026-12-09 the user asked for 1000 improvements and fixes to the Reels and Shorts section. The work was split into five parallel sessions, each owning its own files, with a target of about 200 real items each (no padding: a session stops and reports the true count when real items run out).

The user then asked for a checkpoint at one third, and to stop as soon as possible: **209 items** shipped in **0.3.69**. On 2026-12-14 the user asked for 100 more (20 per log): **91** shipped in **0.3.70** (SW stopped at 11 when no more real problems were found in its files). **300 in all.** Then the 16 code changes left in the "Next" lists shipped in **0.3.71** (ST-78..80, RV-75..77, TA59..62, SW-57..58, EX-36..39): **316**. Work resumes from the "Next" section at the end of each log.

| Log | Area | Files owned | 0.3.69 | 0.3.70 |
|---|---|---|---|---|
| [ST](ST.md) | Studio | `src/components/ReelsStudio.tsx`, `src/studio.ts`, `src/components/StudioLines.tsx`, `src/components/StudioPauses.tsx`, `src/components/LineWords.tsx`, `src/savedEdits.ts` | 57 | 20 |
| [RV](RV.md) | Reels tab, project panel, topics list | `src/components/ReelsView.tsx`, `src/reels.ts`, `src/topics.ts`, `src/projects.ts`, `src/components/TopicPanel.tsx` | 54 | 20 |
| [TA](TA.md) | Topic analysis and silence (Rust) | `src-tauri/src/convert/topics.rs`, `src-tauri/src/convert/silence.rs`, `src-tauri/src/analysis_cache.rs` | 38 | 20 |
| [SW](SW.md) | Word timing, subtitle files, editor timeline (Rust) | `src-tauri/src/convert/words.rs`, `src-tauri/src/srt.rs`, `src-tauri/src/timeline.rs` | 45 | 11 |
| [EX](EX.md) | Package export, cutting, music removal (Rust) | `src-tauri/src/convert/run.rs`, `src-tauri/src/convert/args.rs`, `src-tauri/src/convert/request.rs`, `src-tauri/src/separate.rs` | 15 | 20 |
| | | **Total** | **209** | **91** |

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
- TA48: stereo files read about 3 dB louder after the fix, so a silence level the user saved by hand before 0.3.70 does not follow; decide whether to shift saved levels. The changed pauses were not checked by ear.
- `SPEECH_FORMAT` is 4 (TA60, 0.3.71: whisper picks its language from three windows across the file).
- The hardware encoder in the Stems last step (EX-38) was run with Intel QSV only; NVENC, AMF and MediaCodec were not.
