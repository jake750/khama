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

## Second round (2026-12-14): EX-16..EX-35

The user asked for exactly 100 more items across the five logs, 20 here. Commit E2 holds the export and cut plan (`run.rs`, `args.rs`), E3 holds music removal (`separate.rs`).

### Package export and cut plan (`run.rs`, `args.rs`)

| ID | Area | Problem | Fix | Checked | Commit |
|---|---|---|---|---|---|
| EX-16 | Errors | The save folder was created after the voice separation and the loudness pass: a folder that can't be created (unplugged drive, no permission) failed only after minutes of AI work | The folder, the hidden part folder and the space check come first, before any work | code | E2 |
| EX-17 | Subtitles | The clip's SRT was written after delivery, beside the delivered path; a failed write was only logged, so the Reel arrived without subtitles and with no error. On the phone it was written beside the in-app path, not in the public folder | The SRT is written in the part folder before the encode (a write error stops the export), then moved with the clip, and delivered with it on the phone; a cancel or error removes it | code | E2 |
| EX-18 | Names | A long source name (YouTube titles) plus « [suffix].ext (n)» could pass 255 (UTF-16 units on Windows, bytes on Android/Linux, where Arabic is 2 bytes per letter): the move failed after the whole encode | `short_stem`: the stem is cut on a whole character so the full name stays under 255 bytes, without a trailing space or dot (also in the Stems preset) | unit | E2 |
| EX-19 | Disk | A full disk showed up as FFmpeg's «No space left» after the encode (and after the separation in Reels) | `check_space`: before starting, the source's share of the asked range (×1 for edit presets, ×¼ for compressed ones) plus the voice WAV in the work folder must fit; else `diskFull` with free/needed MB. Errs only when the output surely can't fit | code | E2 |
| EX-20 | Length (music removal) | With the replacement audio, `-shortest` cut the picture at the last sample of the stem: a stem a few samples short dropped the last frame (2.48 s instead of 2.52 s, TS 2.44 instead of 2.48), and a range past the file's end lost one more | The replacement audio gets `apad` when the clip has an end, so the picture (capped by `-t`) is always the shortest stream and sets the end | real, unit | E2 |
| EX-21 | Errors | An end at or before the start was dropped silently: the clip went from the start to the end of the file | `badRange` error (en/ar text, `docs/ERRORS.md`) | unit | E2 |
| EX-22 | Stems | A trimmed WebM was re-encoded to H.264 inside WebM: FFmpeg wrote nothing and the job failed after the whole separation | A trimmed WebM comes out as MP4 (an untrimmed one is still copied into WebM) | real | E2 |
| EX-30 | Stems | When the final move failed, the part file (the whole video) and its music companion stayed in the hidden folder for a day | Removed on that error too | code | E2 |
| EX-31 | Progress | An end past the file's end (topic «to the end», rounded up) was used for the job's duration: the percentage stopped below 100% and the ETA never reached 0 | The duration for the progress stops at the file's end; `-t` is unchanged (a joined TS/VOB reports a short container duration) | real, unit | E2 |
| EX-34 | Progress | Same in silence and scene detection (`detect_span`) | Same clamp | unit | E2 |

### Music removal (`separate.rs`)

| ID | Area | Problem | Fix | Checked | Commit |
|---|---|---|---|---|---|
| EX-23 | Stems | The picture was copied even when the output container was not the source's: an AVI/WMV/FLV comes out as MP4, which can't hold wmv2, VP6 or MJPEG, and the job failed at the very end | Copy only into the source's own container, otherwise re-encode | real, unit | E3 |
| EX-24 | Sync (Stems, TS) | A trimmed TS/MPEG-PS started at the keyframe after the seek point (no index in TS): with a keyframe every 10 s the picture began 0.68 s late (first flash lost) and 40 ms behind the sound | Seek 15 s earlier (as the converter's `seek_lead`), trim the picture after decoding; times written with 6 decimals as in `decode_args` | real, unit | E3 |
| EX-25 | Errors | Decoder and encoder failures were always «no audio» / «encode failed», whatever the cause | `errors::ffmpeg_error` picks the real cause (disk full, permission, damaged file…) in the separation and in the final step, which also removes its half-written file | code | E3 |
| EX-26 | Model download | curl had no connect timeout and no stall limit: a network that dropped mid-download left «preparing» at the same percent forever and the mirrors were never tried | `--connect-timeout 30`, `--speed-limit 1024 --speed-time 60` | code | E3 |
| EX-27 | Model download | A failed download or a failed unzip left the partial file (up to 140 MB) in the models folder | Removed on both failures | code | E3 |
| EX-28 | Model download | `ai_ready` checked only that the runtime file exists, while `ensure_assets` also needs its `.ok` marker: the UI said «ready», then a download started that the user wasn't asked about | `ai_ready` checks the marker too | code | E3 |
| EX-29 | Progress | The separation's percentage used an end past the file's end, so it stopped below 100% | The end stops at the duration | code | E3 |
| EX-32 | Progress | The final step (copy or re-encode of the whole video, minutes for a long file after EX-23) showed «processing» with no percentage | `-progress` read through `run_streaming` (cancel and stall timeout included), with percent and ETA | code | E3 |
| EX-33 | Disk | A full disk during the model download showed as a generic «model download failed» | Free space checked before downloading (archive plus its extracted file) → `diskFull` | code | E3 |
| EX-35 | Model | A damaged `onnxruntime` library (its `.ok` marker saying it was fine) failed with `aiLoad` on every run and the app could never repair it | On a load failure the marker is removed, so the next start downloads it again (after asking) | code | E3 |

### Measurements (second round)

`khama-bench clip` on the real clip and the marked copies; «before» is the 0.3.69 bench, «after» this round's.

| Case | Measure | Before | After |
|---|---|---|---|
| `real_voice_short`: clip1 10–12.5 s, music removed | Video / audio length | 2.48 / 2.50 (one frame lost) | **2.52** / 2.517 (as the plain export, 2.52) |
| `realts_voice_short`: same range on the TS copy | Video / audio length | 2.44 / 2.479 | **2.48** / 2.475 |
| `real_voice_pastend`: clip1 40–60 s (file ends at 48 s), music removed | Video / audio length; progress duration | 7.96 / 7.98; 20.0 s | **8.04** / 8.02 (plain export: 8.04); **8.0 s** |
| `real_voice`: 2.1–30 s, 15 cuts, music removed | Voice vs plain export (lag), lengths | −7 ms; 21.6 / 21.6 | −7 ms; 21.6 / 21.6 (unchanged) |
| `pack30_mp4` (marked, 30 cuts) | Sync; drift vs SRT; lengths | 0 ms (−10…+5); −40…−2 ms; 30.12 / 30.117 | same |
| `pack30_ts` | Sync; drift | | −5 ms (−10…0); −21…+17 ms |
| `pack10_before_first_frame`, `vertical_trim` | Sync | | 0 ms (0…+5), 0 ms |
| Stems on TS (`c1mk.ts` 10–20 s, the `final_args` command) | First flash; sync | 1.36 s (0.32 lost); −40 ms | **0.32 s; 0 ms**; 10.0 s both streams |
| Stems on `clip1.wmv` (untrimmed) and trimmed `clip1.webm` | Result | FFmpeg «Nothing was written» (both) | MP4 with H.264 + AAC, full length |
| Voice stem peaks, six «قرة أعين» recordings | Peak level | −0.24…−0.71 dBFS, one sample at the peak: no clipping, so float WAV (old Next 9) is not needed | |

## Third round (2026-12-14): EX-36..EX-39

Four items from «Next», one commit (E4). Real-file runs: the ignored tests `ort_load_failure_is_not_kept` and `real_final_step_rate_and_hw` in `separate.rs` (`KHAMA_AI`, `KHAMA_RATE_SRC`, `KHAMA_MARKED`, `KHAMA_HW`, `KHAMA_OUT`), sync measured with the QA `sync.py` (flash/beep onsets).

| ID | Area | Problem | Fix | Checked | Commit |
|---|---|---|---|---|---|
| EX-36 | Model | `ORT_READY` (a OnceLock) kept a load failure for the whole session: after EX-35 dropped the marker, the new download was loaded only after a restart. Simply forgetting the failure was not safe: in ort rc.13 a failed `init_from` marks its own OnceLock as done with no library in it, so a second call returned Ok over an unloaded library (measured) | `check_ort_lib` runs ort's own checks first (load the file with `libloading`, `OrtGetApiBase`, version ≥ 1.`MINOR_VERSION`) and closes it again; a failure there is not kept, so a fresh download loads in the same session. Only a failure inside `ort::init_from` after a passing check is kept (`Ort::Broken`), because ort itself can't retry it. New dependency `libloading = "0.9"` (already in the lock through ort) | real, unit | E4 |
| EX-37 | Stems (audio only) | The stem stayed 44.1 kHz (the model's rate) even when the source was 48 kHz | `final_args_with` writes it at the source's rate (ffprobe of `a:0`): above 48 kHz, 48 or 44.1 by family; Opus left as is (always 48 kHz); a 44.1 kHz source gets no `-ar` | real, unit | E4 |
| EX-38 | Stems (video) | A trimmed or re-boxed video (EX-23: a whole WMV) was re-encoded with `libx264` on the CPU, ignoring the «use the graphics card» setting | Same choice as the other exports: the setting `convert_hw`, the first `h264_*` encoder from `hw_list`, `edit_video_args` (the edit H.264 preset). If it fails or writes no video packets (`video_packets`), it runs again on the CPU from the same stem, without separating again. Copy (untrimmed, same container) is unchanged | real, unit | E4 |
| EX-39 | Disk | `check_space` estimated a PNG sequence as ¼ of the source share: 4 s of clip1 came to 0.65 MB, while the real frames are 189 MB | `sequence_bytes`: frames (span ÷ speed × fps, chosen or source) × output pixels (`output_dims`: rotate, aspect, size) × 0.45 bytes per pixel, half the 0.91 measured on clip1, so the error still appears only when the frames surely can't fit | real, unit | E4 |

### Measurements (third round)

| Case | Measure | Before | After |
|---|---|---|---|
| Damaged `onnxruntime.dll` (13 bytes) loaded twice, then replaced by the real one, same process | Results | 1st Err, 2nd **Ok over no library** (ort's spent OnceLock); old code: Err until restart | Err, Err, then **loaded** (`Session::builder` Ok) |
| Stems, audio only: clip1's audio (AAC 48 kHz, 47.98 s) → wav, m4a, mp3, flac | Rate / length | 44.1 kHz | **48 kHz** / 47.98 s (all four) |
| Stems, video: marked clip1 10–20 s, QSV vs CPU | Codec, length, frames | libx264 only | h264 (QSV) 10.0 s v + a, 250 frames, same as CPU |
| | A/V sync, 10 flashes (source audio through the same final command; the model removes the beeps) | | **0 ms** (0…0) with QSV and with CPU |
| | Final step time (machine busy with other builds) | 8.5 s (CPU) | 3.2 s (QSV) |
| Whole `clip1.wmv` (48 s) re-encoded, same encoder options | Time | 13.9 s (libx264) | **5.4 s** (h264_qsv) |
| PNG sequence, clip1 10–14 s (1080p, 100 frames) | Estimate vs real 189 MB | 0.65 MB | 93 MB (+ 32 MB slack) |

## Next

Ideas found but not done, to resume from:

1. The `real_voice` baseline (28 s range) failed once with `aiRun` «bad allocation» while other sessions were running; worth re-running alone to see if ONNX needs smaller chunks on low memory. (It passed in this round, with other sessions compiling.)
2. Re-measure the full `reels.py` suite (only the cases above were re-run) and the round-3 general converter suite: `args.rs` changed again (`apad`, `badRange`, progress duration).
3. `rename_export` (`timeline.rs`, SW's file) renames the Reel to the topic title without the 255-byte limit of EX-18.
4. EX-38 was run with QSV only (this machine's GPU); NVENC, AMF and Android MediaCodec take the same `edit_video_args` and CPU retry as the converter, but were not run on the stems path.
