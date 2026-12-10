# EX · Reels package export, clip cutting and music removal (2026-12-09)

Part of the «1000 improvements» round for the Reels section. Area: `src-tauri/src/convert/args.rs` (cut and trim plan), `src-tauri/src/convert/run.rs`, `src-tauri/src/convert/request.rs`, `src-tauri/src/separate.rs` (voice-only stem). `args.rs` and `run.rs` also serve the general converter: every change is limited to video presets, or is a no-op for them.

The work was stopped early at the user's request (checkpoint, then «stop as soon as possible»): **15 items**, all in one commit.

How each item was checked:
- **real**: run with `khama-bench clip` on a real lecture clip (`clip1.mp4`, 1080p25, first frame at 0.64 s) or on a copy of it with markers. The marked copy (`c1mk.mp4`) has a white flash and a 40 ms beep on the same instant every second. That gives the sync, the subtitle drift (where the UI's SRT expects the flash vs where it is) and the lengths.
- **unit**: a test in `args.rs` (`frame_tests`) or `separate.rs` (`tests`).
- **code**: read and compiled only.

## Cut and trim plan (`args.rs`)

| ID | Area | Problem | Fix | Checked | Commit |
|---|---|---|---|---|---|
| EX-01 | Sync | A clip whose start falls between two source frames (almost every topic start) had its frames numbered from the audio start: the picture was up to half a frame late (−20 ms at 25 fps, measured on every packaged clip) | `on_frames`: the start moves to the next source frame (source grid = first frame time + n/fps, from the new `VideoInfo.start`); `-ss` is floored to the millisecond so it never passes that frame | real, unit | E1 |
| EX-02 | Length, subtitles | Each cut boundary was rounded to the frame grid on its own, so the removed time drifted: after 15–30 cuts the clip was up to 139 ms too long, and the picture was up to 246 ms off the SRT times the UI computes from the unrounded cuts | `snapped_cuts`: the start of a cut on the nearest frame, its end chosen so the total removed so far stays within half a frame of what was asked, never into the next cut | real, unit | E1 |
| EX-03 | Length | The end was a raw time, so the last frame was cut at an arbitrary point | The end is a whole number of frames after the (moved) start | real, unit | E1 |
| EX-04 | Sync | With burned subtitles or timecode (`-copyts`) the cut grid started at 0 of the file while `fps:start_time` started the frames at the clip start: a start off the frame grid put cut boundaries on the frames themselves | The grid starts at the clip start in both modes | unit | E1 |
| EX-05 | Sync | The `-copyts` shift was rounded on a grid from 0 of the file; in TS the first frame sits mid-grid, so the shift fell between two frames | The shift is rounded on the source's own frames | code | E1 |
| EX-06 | Sync (TS) | The TS/MPG early seek was a raw 15 s, and a start under 15 s read from 0 of the file, whose grid is not the frames' grid | The lead is a whole number of frames, and below 15 s it seeks to the first grid point after 0 | unit | E1 |
| EX-07 | Frame rate | With cuts, a non-standard constant rate was forced to the nearest standard one: a 15 fps screen recording came out 23.976 with doubled frames, a 120 fps clip came out 60 | `cut_rate` keeps the source's own rate; only VFR files go to a standard rate | unit | E1 |
| EX-08 | Music removal | The voice-only stem comes from the model at 44.1 kHz, so a Reel with music removed was 44.1 kHz next to 48 kHz clips in the same package | The replacement audio is resampled to the source's own rate (video presets only) | real | E1 |
| EX-09 | Music removal | After EX-01 moved the start forward, the separated voice (cut from the asked start) would start a few ms early | The gap between the asked start and the first frame is removed from the replacement audio too | real | E1 |
| EX-10 | Errors | Cuts covering the whole clip started the encode and failed with FFmpeg's «Output file is empty» | Clear error `nothingLeft` before FFmpeg starts (en/ar text, `docs/ERRORS.md`) | code | E1 |
| EX-11 | Long lectures | Each cut adds ≈66 characters to the command; around 450+ cuts (silence removal on a long lecture) passed Windows' 32 767-character limit and the export failed before FFmpeg ran | `graph_to_file`: a graph over 16 000 characters is written to the work folder and read with `-/filter_complex` (desktop FFmpeg; mobile keeps it inline) | unit | E1 |

## Music removal (`separate.rs`)

| ID | Area | Problem | Fix | Checked | Commit |
|---|---|---|---|---|---|
| EX-12 | Quality | The model sees half an FFT window of context on each side of every chunk, but the clip's first and last chunk saw silence (zeros) instead of the speech around them, so the clip's edges were separated worse | `decode_args` reads up to one margin before the start and after the end; only the range is written | real, unit | E1 |
| EX-13 | Sync | The decode start had 3 decimals, shifting the stem up to 0.5 ms from the picture start | 6 decimals | unit | E1 |
| EX-14 | Sync (TS) | In TS/MPEG-PS an input `-ss` lands where it finds a video keyframe: the voice of a TS clip started 10 ms early (measured against the plain export) | Seek 5 s before, then trim sample-accurately after decoding | unit | E1 |
| EX-15 | Errors | A range with no audio (start after the last sample) wrote an empty WAV, so the clip came out silent or failed later | Clear `noAudioStream` error with the reason in the details | code | E1 |

## Measurements

Baseline: before any change (debug `khama-bench`, same machine). After: this commit.

| Case | Measure | Before | After |
|---|---|---|---|
| `pack30_mp4`: marked clip1, 2.1–44.9 s, 30 cuts | A/V sync, median (min…max) | −20 ms (−25…−15) | **0 ms** (−10…+5) |
| | Picture vs the UI's SRT times, 43 flashes | −246…+81 ms | **−40…−2 ms** (last −2) |
| | Length: expected 30.102 | 30.121 (v 30.12, a 30.121) | 30.12 (v 30.12, a 30.117) |
| `real_short_plain`: clip1 10–12.5 s | Video / audio length | 2.52 / 2.50 | 2.52 / 2.52 |
| `real_voice_short`: same, music removed | Audio rate | 44.1 kHz | **48 kHz** (as the source) |
| | Voice vs plain export (lag) | 0 ms | 0 ms |

The frame rate stays 25/1 and the size 1920×1080. The rest of the baseline (TS, VFR, vertical, 20-cut whole file, long voice) was not re-run because the session was stopped; see Next.

## Notes for the parent

- `VideoInfo` got an internal `start` field (`#[serde(skip)]`, not in the bindings); the five places that build a `VideoInfo` (`info.rs`, `preview.rs` uses the probe, `editready.rs`, both test helpers) set it.
- The SRT the UI writes is timed from the unrounded cuts. After EX-02 the picture stays within half a frame of those times, so no change is needed in `timeline.rs` or `srt.rs`.

## Next

Ideas found but not done, to resume from:

1. `run.rs`: create the output folder and part folder before the voice separation, so a bad folder fails in a second instead of after minutes of AI work.
2. `run.rs`: write the sidecar SRT next to the part file and move it with `deliver`; today a failed SRT write is only logged, so the user gets a Reel without subtitles and no error.
3. `run.rs` / `run_stems`: shorten long output names (a long topic title can pass Windows' 255-character name limit).
4. `run.rs`: free-space check before a package export (`disk_free` exists in `download/commands.rs`).
5. Voice-only stem with an end: `apad` + `-t` instead of `-shortest`, so a stem a few samples short never cuts the last frame.
6. `separate.rs` `final_args` (Stems preset): a trimmed WebM gets H.264 in WebM and fails; an untrimmed copy of codecs MP4 can't hold (wmv2, VP6) fails; a TS trim starts the picture late (needs the same lead).
7. `separate.rs`: classify decoder/encoder failures with `errors::ffmpeg_error` (disk full, permission…) instead of always `noAudioStream` / `encodeFailed`.
8. `separate.rs` model download: `--connect-timeout` and `--speed-limit/--speed-time` for curl; remove the partial `.download` file after a failed fetch; `ai_ready` should also check the runtime's `.ok` marker.
9. `separate.rs`: write the stem as float WAV to avoid clipping on loud voices (measure first); separation progress when the end is past the duration.
10. The `real_voice` baseline (28 s range) failed once with `aiRun` «bad allocation» while other sessions were running; worth re-running alone to see if ONNX needs smaller chunks on low memory.
11. Re-measure the full `reels.py` suite (only the cases below were re-run after the change) and the round-3 general converter suite.
