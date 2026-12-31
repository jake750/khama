# Testing · الاختبار

## What runs by itself · ما يعمل آليًا

| When | What | Where |
|---|---|---|
| Every commit (pre-commit hook) | Prettier on staged files, `tsc`, `cargo fmt --check` | `.githooks/pre-commit` |
| Every push (`check.yml`) | Types, ESLint, Prettier, Vitest (interface logic, RTL rules, translations, dev-mock coverage), end-to-end tests (`npm run e2e`: Playwright + Chromium on the dev server with `dev-mock.ts`, files in `e2e/`), interface size budget, Rust tests and Clippy on Linux, Android compile | GitHub Actions |
| Every release (`build.yml`) | Rust tests on Windows, macOS ×2 and Linux; bundled FFmpeg checked for its encoders; every installer built from clean; APK signature verified | GitHub Actions |
| Every Monday (`canary.yml`) | The pinned yt-dlp still reads popular sites (`--simulate`: formats are chosen, nothing is downloaded; YouTube may fail because it blocks CI runners), the Spotify embed page still parses, and FFmpeg handles an Arabic file name | GitHub Actions |

```bash
npx vitest run
```

```bash
cargo test -q --manifest-path src-tauri/Cargo.toml
```

## Test files · ملفات الاختبار

```bash
sh scripts/make-samples.sh
```

Builds `samples/` (git ignores it) with FFmpeg: no downloads, the same files on every machine.

| File | Checks |
|---|---|
| `01-cfr-1080p-h264.mp4` | Every preset on a plain source |
| `02-vfr-phone.mp4` | Variable frame rate: the suggestion is "H.264 for editing", and the output is constant frame rate |
| `03-hdr-10bit-hevc.mkv` | HDR is detected; the HDR hint shows; SDR output isn't washed out |
| `04-prores4444-alpha.mov` | ProRes 4444 keeps the transparent half transparent |
| `05-cuts-black-silence.mp4` | Scene cuts near 3 s and 6 s, black frames 3–4 s, silence 6–8 s |
| `06-quiet.wav`, `06-loud.wav` | Loudness normalisation brings both near the target |
| `07-rotated-phone.mp4` | A 90° rotation flag: output is upright |
| `08-اسم عربي … 🎬 ….mp4` | Arabic, emoji, `&` and brackets in the name survive every preset and the history |

**AI clean-up** needs real speech over music, which can't be generated. Use the same three clips every time, kept outside the repository: a voice over loud music, a voice over quiet background music, and music with no voice (should come out nearly silent). Listen to all three after any change to `separate.rs`.

`separate.rs` has two guards: `stft_roundtrip` (always runs) checks that STFT then inverse STFT gives back the same signal, and `separates_voice_from_music` (manual) mixes a voice file with a music file, separates them with the real model, and fails if the result isn't much closer to the original voice than the mix was. Run it after any change to the STFT, chunking or model settings:

```bash
KHAMA_AI=<folder with onnxruntime and the .onnx model> KHAMA_VOICE=voice.wav KHAMA_MUSIC=music.wav cargo test --manifest-path src-tauri/Cargo.toml separates_voice_from_music -- --ignored --nocapture
```

The model folder is Khama's own `ai/` folder ([DATA.md](DATA.md)) once AI clean-up has been used.

## Before every minor release · قبل كل إصدار minor

Patch releases rely on the automatic checks plus a quick try of what changed. Minor releases also go through this list on at least Windows and one other system. Record the result in the table below.

**Download**
- [ ] YouTube video, 1080p MP4: file opens in a player and in an editor
- [ ] Audio only, MP3 and WAV
- [ ] Trim 0:10–0:20: the file is ~10 s
- [ ] Two clips from one video, then "merge"
- [ ] A playlist of 10+: all queued, the queue limit respected
- [ ] Subtitles as SRT
- [ ] A link that fails (private video): clear message and the right button
- [ ] Cancel mid-download: no leftover `.part` files
- [ ] Schedule a download for 2 minutes later, close and reopen the app: it still runs

**Converter**
- [ ] Every sample above with its check
- [ ] Graphics-card option on a machine that has one
- [ ] Watch folder: drop a file in, it converts once

**App**
- [ ] Both languages, right-to-left layout correct, light and dark
- [ ] Settings survive a restart
- [ ] "Update yt-dlp"
- [ ] Tray, notification, mini window (desktop)

**Install and upgrade**
- [ ] Fresh install on a machine without Khama: opens, first download works
- [ ] Install over the previous release with its settings and history: both survive, nothing asks again
- [ ] The in-app updater offers and installs the new version
- [ ] Uninstall (Windows with "Delete the application data"): the folders in [DATA.md](DATA.md) are gone

**Hard conditions**
- [ ] **Network cut**: unplug mid-download. Expect a `network` error with "Try again", and the retry resumes. Same during the AI model download: no half model is used (SHA-256 check).
- [ ] **Disk full**: save to a nearly full USB stick. Expect `diskFull`, no broken file left, and the free-space warning before starting.
- [ ] **Load**: paste 100 links at once, and a 1000-item playlist. Expect the interface to stay responsive, the queue limit to hold, and memory to stay under ~500 MB.
- [ ] **Bad names**: a video titled with `<>:"/\|?*` and emoji saves on Windows.

## Systems · الأنظمة

What was tested by hand, on which release. Fill one row per run.

| System | Version tested | Release | Date | Result | Notes |
|---|---|---|---|---|---|
| Windows 11 x64 | | | | | |
| Windows 10 x64 | | | | | |
| macOS Apple Silicon | | | | | |
| macOS Intel | | | | | |
| Ubuntu 22.04+ (deb / AppImage) | | | | | |
| Fedora (rpm) | | | | | |
| Android (phone model, Android version) | | | | | |

### Android

Phones differ more than computers. For each release that changes Android code or youtubedl-android, try at least one phone running Android 9–11 and one running 13+:

- [ ] Install over the previous APK (same signing key): data stays
- [ ] YouTube download to `Download/Khama`, audio only, a trim
- [ ] "Update yt-dlp"
- [ ] Share a link from the YouTube app into Khama
- [ ] AI clean-up on a short clip (slow is fine; a crash is not)
- [ ] Rotate the phone, switch to another app and back during a download

## Test log · محضر الاختبار

For anything tested by hand that isn't in the lists above, keep one line per check so it can be repeated:

| Date | Release | System | Link or file | Steps | Expected | Result | Screenshot |
|---|---|---|---|---|---|---|---|
| 2026-11-21 | 0.3.24 | Windows 11 | YouTube 43XWDK6-BbI (8:41, English talk) and rHokT2KpVB0 (Arabic talk, auto-captions) | `khama-bench topics <video> <captions.srt>`; UI with the dev mock: ⋯ → Find topics on a download, then «Clip without silences» | 9 topics close to the 7 tips; 17 topics of 40–180 s for the Arabic talk; the clip request keeps 0.15 s of each silence | As expected. whisper.cpp transcription not run here (first real run is in the released app) | — |
| 2026-11-21 | 0.3.26 | Windows 11 | 6 voice recordings (WAV, 41–73 s, room noise around −37 dB) and a 9 s tone with digital silence from 6 s | `khama-bench silence <file>`; UI with the dev mock: Tools → Find silences shows «Auto» selected | Before: 0 silences in all 6 at the fixed −40 dB. After: auto level −30.6 to −31.5 dB, 13–23 pauses per file (13–20 s); the tone file gives 6.0–9.0 s at −75 dB. About 0.1 s per file | As expected. Pauses not checked by ear | — |
| 2026-11-26 | 0.3.35 (main) | Windows 11 | «مقاصد الحج ومعانيه» (Downloads, 4:03, Arabic lecture) | whisper.cpp small with `-nfa -dtw small -ojf` (1316 tokens timed); `khama-bench silence`; `khama-bench topics <video> <srt> --words <json>`, then `planTopic` and `exportCues` on the output; UI with the dev mock: ⋯ → Find topics → Select what fits → Export | Levels shown; topics classified; SRT per clip from 0, no overlaps, within limits | Speech −18.3 dB, noise −63.8 dB, threshold −50.1 dB. 3 topics: 2 fit (69 s, 57 s after silences), 1 of 112 s split at pauses into 20 + 16 + 78 s (no pause found after 2:46). Topic 2 tight: 20 lines, ≤ 7 words, ≤ 3.46 s, 0 overlaps, last line ends at the clip's 57.3 s. Export started 6 jobs with their own SRT. Not yet run inside the released app | — |
| 2026-11-26 | 0.3.36 (main) | Windows 11 | YouTube rHokT2KpVB0 (26:53, Arabic talk, auto-captions) | bundled yt-dlp `--write-auto-subs --sub-format json3/vtt/srt/best --skip-download`; `khama-bench topics - cap.ar-orig.json3`; `planTopic`/`exportCues` on the output; UI with the dev mock: paste link → Analyze the video → tick a topic → Export | json3 read with word times; topics as with VTT; long topics split into few parts; export downloads only the range, then cuts it with its SRT | 690 lines, 3402 timed words, 73 pauses from word gaps, 17 topics (same as the VTT run of 0.3.24). 9 fit, 8 split, each into 2 parts (before the fix: up to 8 parts). Topic 3 tight: 42 lines, ≤ 7 words, ≤ 3.33 s, 0 overlaps; `>>` speaker marks removed. Mock: download 0.2–51 s, then convert 0–50.8 s with SRT. Audio-only path (no captions) not run on a real link | — |
| 2026-11-26 | 0.3.36 (main) | Windows 11 | Telegram voice note «12-06-2026 12.26.m4a» (first 60 s) and «مقاصد الحج» (first 30 s, video) | bundled FFmpeg with the exact arguments of `denoise.rs`; levels with `khama-bench silence` | Lower level between words, speech kept, video copied | Noise −39.1 → −69.2 dB, speech −18.7 → −18.4 dB; 60 s in 0.8 s. Video: h264 copied, AAC audio, 30.07 s. afftdn (nr 12–30) and anlmdn: no change in the level between words. Not run inside the released app | — |
| 2026-11-26 | 0.3.36 (main) | Windows 11 | «Polish cow meme #Shorts» (Downloads, 1080×1440, heavily compressed) | first 5 s through the enhance filters of `args.rs` + libx264 veryfast; crop of the same frame side by side | Filters run; speed per mode; visible but modest change | Off 1.0 s, Light 2.0 s, Sharpen 1.8 s, Strong 57 s with nlmeans p7 r9 → 35 s with p5 r7 (kept). Light/Strong sharpen edges and soften blocks slightly; no detail is invented (that needs Real-ESRGAN). Time estimate shown from the measured slices | — |
| 2026-11-26 | 0.3.36 (main) | Windows 11 | Telegram voice note «12-06-2026 12.26.m4a», «مقاصد الحج» (with and without added reverb), «We are making a feature film!», five Arabic course lessons joined | `khama-bench separate --model lead/dereverb --model-file`, Silero VAD v5 and multilingual-e5-small in Python with onnxruntime; levels in 20 ms frames | Each candidate beats what ships | None did: FoxJoy left added reverb untouched and lowered contrast on the voice note; KARA_2 ≈ Voc_FT; Silero VAD missed 40 s of real speech; TextTiling already hit 4/4 known topic boundaries. Details in docs/PLAN-REELS.md | Not merged (KARA_2 later merged, next row) |
| 2026-11-26 | 0.3.37 (main) | Windows 11 | Nasheed with a chorus (Telegram «jxjTU7B1….m4a», 3:24) | `khama-bench separate` with Voc_FT and with `--model lead` (KARA_2) on the whole file; the difference run through Voc_FT again | KARA_2 drops the chorus that Voc_FT keeps | Extra removal 5–8 dB under the voice in the chorus parts (75, 80, 175 s), voice share of it −0.6 to −1 dB; −13 to −22 dB elsewhere. 0.6× real time. The app downloads the same file (SHA matches) but the preset was not run inside the released app | — |
| 2026-11-26 | 0.3.37 (main) | Windows 11 | «nature broll» and «meeting broll» (clean, degraded on purpose) and «wawa.mp4» (dark phone video) | FFmpeg with each denoise candidate, SSIM against the clean original, timing; crops of a real dark frame | The new Light and Strong clean more camera noise without harming compressed video | SSIM numbers in DECISIONS.md D20. On wawa.mp4 no visible damage; text unchanged | — |
| 2026-11-26 | 0.3.37 (main) | Windows 11 | YouTube rHokT2KpVB0 (Arabic talk, 25 min) | the bundled yt-dlp with format 251 (best audio) and with `AUDIO_FOR_ANALYSIS`; `khama-bench silence` on both | Same silences from the lighter track | The lighter track was 250 (64k, no DRC): 12.8 MB against 24.8 MB. Levels identical (−16.7 / −37.9 / −31.5 dB), 212 silences each, 195 within 50 ms | — |
| 2026-11-26 | 0.3.37 (main) | Windows 11 | YouTube rHokT2KpVB0 (json3 words, 64k audio, whisper small on 3 min) | whisper.cpp `-nfa -dtw small -ojf` against json3 and against audio onsets after pauses; `khama-bench topics` then `exportCues` on all 17 topics at 7/3.5, 4/2 and 10/5 | Lines start with the voice, never overlap or pass the limit | Start error after pauses 0.154 → 0.106 s (YouTube), 0.164 → 0.111 s (whisper). 2600 lines: overlaps 4 → 0, over the limit 37 → 0, gaps < 0.12 s 96 → 14; «[موسيقى]» no longer in the lines | — |
| 2026-12-06 | 0.3.51 (main) | Windows 11 | «مقاصد الحج ومعانيه» (2680–2996, 1080p) and «Charles Liu» reel (speech over music, 26 s) | `khama-bench clip <video> <out> --opts '{"start":60,"end":120,"removeMusic":true}' --auto-cuts`; the reel with 2–24 s and no cuts; output audio cross-correlated with the original cut the same way; levels in 100 ms windows | Length = range − cuts; audio in sync; music gone between words, speech kept | Lecture: 60 s − 1.64 s (3 cuts) = 58.36 s expected, 58.40 s out (one frame at 30 fps); lag 0 ms; separation 70 s, encode 49 s. Reel: between words −26.9 → −48.0 dB, speech −13.1 → −13.4 dB; separation 26 s for 22 s. Not run inside the released app | — |
| 2026-12-06 | 0.3.51 (main) | Windows 11 | dev mock in the browser preview (320 s test video) | Topics with "Export the Reels package" on → 6 export jobs; Open the studio: drag an edge, I, ↓, zoom, fit, play with silences skipped; 1440×900 and 820×900, dark and light | Package exports what fits; the studio's numbers follow the edits; narrow window stacks video, timeline, clip, export | As expected after two fixes (the narrow layout overlapped; the remove-music switch was squeezed next to the words field) | — |
| 2026-12-06 | 0.3.52 (main) | Windows 11 | dev mock in the browser preview | Studio → Subtitle text: edit line 2 (same words), line 3 (5 words at 4 per line), type then Esc on line 5, Ctrl+Z, double-click a line on the timeline, edit it, Reels package; 1440×900 and 820×900 | Same count keeps times; extra words move to the next line; Esc keeps the studio open; Ctrl+Z restores; the SRT has the edit | As expected: «let's find it all» + «together out.»; SRT line 6 «all about ENERGY,» at 00:00:12,262 | — |
| 2026-12-06 | 0.3.53 (main) | Windows 11 | dev mock in the browser preview; real lecture words + silences in vitest | Studio: click a pause on the audio track, drag the start of its red part, Ctrl+Z, K, Ctrl+Z, keep one from the Pauses tab, export the clip, Esc twice; line length Auto against 3.5 s on 6 real topics | The bar shows the pause and what is removed; the drag and K change the stats; undo restores; the kept pause is not in the cut list; Esc drops the pick, then closes; Auto ends lines with the speech | As expected: 2.9 → 1.9 s removed, clip 0:35 → 0:36; cut list without 9.2–10.4 s and the SRT shifted; lines shown after speech 89/246 → 9/244 (max 0.24 s), 820 px layout fine | — |
| 2026-12-06 | 0.3.54 (main) | Windows 11 | dev mock in the browser preview | Studio → Pauses: keep the 0:09 pause, shorten the 0:24 cut with Shift+→ twice; reload the page; extract the topics of the same file again and open the studio; Default for all, then Ctrl+Z | The edits come back after the reload; the reset clears the saved copy and undo writes it back | As expected: 0:09 kept, 0:24 "0.1 s removed · edited", 0:02 → 0:01 removed; storage `{}` after the reset and both edits after Ctrl+Z | — |
| 2026-12-06 | 0.3.55 (main) | Windows 11 | dev mock in the browser preview (typed with the real keyboard); real lecture words in vitest | Studio → Subtitle text: line 5 «about energy,» → «about REAL POWER,»; reload the page; extract the topics of the same file again, open the studio, export the clip. On 3,270 real words: 20 edited lines, diff size and rebuild | The edited line comes back with the pause edits and reaches the SRT; only the changed words are stored | As expected: storage holds the 3 new words; after the reload the line, its timeline box and "Original text" are back, SRT line 5 «about REAL POWER,» at 00:00:13,162, cut list keeps both kept pauses; real lecture 5.5 KB against 160 KB, rebuilt exactly | Synthetic focus/blur in a hidden pane leaves the edit as a draft: type for real |
| 2026-12-06 | 0.3.56 (main) | Windows 11 | dev mock in the browser preview (clipboard mocked) | Copy a link and focus the window on Download, then on Reels; Remove; focus again; a new link; "Reels clips" on Download; Extract the clips (package on and off) from a link and from a file; Studio → Reels package; Convert: search «موسيقى», pick the Analysis result, "Open Reels"; 1280×820 and 760×820 | The link is pasted with Remove; removed links don't come back; the link and its preview carry over; jobs and exports show under the Reels chip; search opens the section; Convert is two columns | As expected: package from a link → 1 topics job + 6 part downloads + 6 clips, all under Reels; file → topics job, studio package → 6 more; line words shown only with the package (fixed) | A mocked read can finish after the test switched tabs and land in the old tab: wait for it |
| 2026-12-07 | 0.3.59 (main) | Windows 11 | dev mock in the browser preview (updater mocked: none, failure, 0.3.60) | Reels: Extract the clips, wait for the end, Open the studio; Settings → About: Check now three ways; top bar at 808, 905 and 1005 px in Arabic and English; header motif at 1216 px (scaled), dark and light | The panel shows the video, progress, then the summary and the button; the studio opens; the update row shows checking → latest, the failure text, or the dialog + alert + dot; no sideways scroll | As expected after fixes: the studio didn't open with the window unfocused (condition dropped), the old "started" note repeated the panel (hidden), the theme button left the window under ~870 px (labels hide earlier) | A cached module kept old code after a reload: touch the file |
| 2026-12-07 | 0.3.60 (main) | Windows 11 | dev mock in the browser preview (updater and a running job mocked) | Convert: tool search with arrows, Enter, Esc twice, Tab away; Reels: auto-paste, Remove, type a link, Extract the clips, focus the window with the same link copied; Settings → About: Check now during a job, Later, then the job ends; Reels hero glow in RTL and LTR; theme button three times and twice within 120 ms | The list highlights and picks, closes, clears, closes on blur, focus lands on the tool; focus returns to the link field; the started link is not pasted again; the dialog warns, comes back after the job without the warning; the glow follows the reading direction; no leftover `data-theme-switch`, no console errors | As expected after fixes: the busy warning first used the red error style (now yellow) | `__mockEmit` in dev-mock sends a job event by hand |
| 2026-12-07 | 0.3.64 (main) | Windows 11 | dev mock in the browser preview; Rust unit tests; Android clippy with the local NDK | Download: preview link A, change to link B and check at once; Reels length Shortest above Longest; reload with no console errors; vitest 186, cargo 191 (new: late subtitles, retry keeps clip folders, unread file kept before first save) | B shows no part of A's preview; the other length follows; all pass | Pass in the mock. Not run on real files: cookies preview, clip retry, scene stills, locked history | |
| 2026-12-07 | 0.3.65 (main) | Windows 11 | real files with khama-bench, the installed app's yt-dlp and ffmpeg against a local server with Range support; dev mock in the browser preview; Rust and vitest unit tests; Android clippy with the local NDK | Cut with one removed range on a phone recording (clip1.mp4); Opus from 5.1(side); section 2–12 s with the new flags; full download + MP3; scenes on a TS that starts at 1.4 s. Mock: job card at 360 px, Convert with an audio format, Save choices at 360 px, dialog exit, History delete and empty state, Guide single result, subtitle chips; vitest 186, cargo 197 | Sync within one frame (video was 0.64 s early); Opus file plays; `out_time_us` every ~0.5 s and `KHAMA_PP` on stdout; first scene at 0.0 (was 1.4); focus moves to the next row; the single result collapses; picking English keeps Arabic | As expected after fixes: the Save choices spilled off the 360 px screen (two-option groups now equal columns) | Not run on real: the update dialog flows (need a real release), caption alignment on a real YouTube link, cancel killing the yt-dlp tree, the part-folder race |
| 2026-12-07 | 0.3.66 (main) | Windows 11 | real files with khama-bench (the full 90-case suite twice, plus targeted re-runs), flash/beep sync probe and ffprobe; dev mock with Playwright and the browser preview; Rust and vitest unit tests; Android clippy with the local NDK | Cuts (1, 2, 10, silence auto-cuts), trims with subtitles/timecode on MP4 and TS, a real phone TS trim, speed 0.5/1.5/2, Vertical, replacement audio on TS, a joined TS with no end, GIF from TS, a 15 fps source. Mock: double-click export, dialog over the studio, edge drag, Ctrl+Enter after a tab switch, Vertical aspect picker; vitest 191, cargo 203 | Sync within one frame everywhere (10 cuts: −0.015 against the −0.02 baseline, was +0.35); real TS trim 11.0 s video and audio, no frozen picture (was frozen 8.7 s); Vertical 9:16; beep stays at 2.0 s; 92 s output; GIF 2.0 s; 15 fps kept; export starts once; Esc closes only the dialog; edge moves in 2 px steps | As expected after fixes. Pass two found four regressions of pass one (replacement audio on TS, `-t` on wrong container durations, rate changes, GIF from TS) and fixed them | Not run on real: the scheduled-close prompt and watch-folder retry (need the desktop app), auto-paste on a real clipboard, the CPU retry for split parts (needs a failing GPU encoder) |
| 2026-12-08 | 0.3.67 (main) | Windows 11 | debug build with a separate profile driven over CDP (Playwright); real files: MIT lecture extract 0:00–4:00 transcribed with whisper, an Arabic phone clip of 48 s; vitest | Reels analysis then the studio's *Subtitle text* for every clip at 4 and 7 words per line, Auto and 3.5 s; badge and header count; a long clip name in the studio's clip list; vitest 194 | 148/332, 134/332, 95/215, 79/215 lines above 20 chars/s on the lecture; Arabic 2/23, 2/24, 1/15, 1/17; badges show on the right lines; the clip list no longer scrolls sideways | As expected after the fix: a long clip name stretched the list's grid column and the side panel scrolled sideways (`.st-list` now `minmax(0, 1fr)`) | Not run: Android layout of the badge (mock only) |
| 2026-12-08 | 0.3.68 (main) | Windows 11 | dev mock in the browser preview; debug build screenshot of a real lecture | Topic title field in a Reels card and in the studio's side panel | Card field 740 px with the whole title (was cut at 140 px, "lectures · first · N"); studio field fills the 305 px panel; no console errors | As expected after the fix: `.input` caps width at 140 px and both title fields inherited it | Not run on Android |
| 2026-12-10 | 0.3.69 (main) | Windows 11 | the five Reels sessions' own checks (khama-bench on real files for TA, SW and EX; dev mock in the browser preview for ST and RV); on the combined main: the round-3 converter suite (84 khama-bench cases from 0.3.66 on real inputs, flash/beep sync probe, ffprobe), Rust and vitest unit tests, clippy | Every video, audio, TS, VFR, rotation, subtitle, timecode, speed, split and replacement-audio case of round 3, after EX changed the cut plan shared by every video preset; vitest 214, cargo 231 | 82 of 84 unchanged against 0.3.66; `x_subs_trim03_cut` (0.3 s trim + cut + subtitles, 7.2 s asked) is now one frame short instead of one frame long (7.16 s, was 7.24) with sync −0.02 s (was −0.06); `e_replace_audio` sync reads 0.14 s as before (the replacement audio has its own beeps) | As expected | Not run end to end: the full Reels flow (find topics → studio → package) on the real recordings; the voice-only stem baseline after other sessions' memory load (EX log) |
| 2026-12-14 | 0.3.70 (main) | Windows 11 | the five sessions' own checks (khama-bench on real files for TA, SW, EX; dev mock preview for ST, RV); on the combined main: the round-3 converter suite (84 cases), Rust and vitest unit tests, clippy, size budget | 91 Reels items; the converter suite again because EX changed `args.rs` for every video preset (`badRange`, `apad` on replacement audio) | Rust 257, vitest 222, eslint 23, JS 771 KB, CSS 138 KB; the converter suite matches 0.3.69 on all 84 cases (82 unchanged from 0.3.66, `x_subs_trim03_cut` one frame short as in 0.3.69, `e_replace_audio` as always) | As expected | Not run: the full Reels flow on the real recordings; the changed pauses by ear (TA48/TA49) |
| 2026-12-14 | 0.3.71 (main) | Windows 11 | the three sessions' own checks (real files for TA60, TA61, EX-36..39; dev mock preview for ST/RV); on the combined main: the round-3 converter suite, Rust and vitest unit tests, clippy, Android clippy with the local NDK, size budget | The 16 code changes from the Next lists; the suite again because `run.rs` and `separate.rs` changed | Rust 263, vitest 225, eslint 23, JS 776 KB, CSS 138 KB; the converter suite matches 0.3.70 on all 84 cases; Android clippy clean with the new `libloading` dependency | As expected | Not run: the analysis stage line in the panel (mock stages last 300 ms); the Stems GPU path on NVENC, AMF and MediaCodec (QSV only) |
| 2026-12-18 | 0.3.73 (main) | Windows 11 | the eight sessions' own checks (dev mock on ports 1431–1438; real yt-dlp JSON, ffprobe output and `khama-bench info` for RDG; Playwright computed-style comparison for LGT-1); on the combined main: Rust and vitest unit tests, clippy on desktop and Android (local NDK), size budget, `npm audit` | Round 1 of the eight-area improvements, 102 items (`docs/improve-2026-12`); the converter suite not re-run: `run.rs` only checks paths before queueing, no ffmpeg argument changed | Rust 285, vitest 241, eslint 24, JS 793 KB, CSS 130 KB; Android clippy clean | As expected | Not run: the built app as a whole (SPD-1..6 and LGT-3 only in the dev mock or tests); EDT-15 in a real download; EDT-16 and the APK link check (SEC-9) on Android |
| 2026-12-19 | 0.3.74 (main) | Windows 11 | trim fields in Convert measured in Chromium at 320, 360, 390, 430, 560, 760 and 1120 px, Arabic and English; e2e suite with a new phone-width trim test that fails without the fix (19 px cut) | Start and end times were cut off on the phone | vitest, 9 e2e, eslint 24, JS 794 KB, CSS 130 KB | As expected | Not run: on a real Android phone; Rust tests (no Rust change) |
| 2026-12-21 | 0.3.75 (main) | Windows 11 | a debug build of the real app driven over CDP against YouTube (timings in docs/PERFORMANCE.md); Rust and vitest unit tests, clippy on desktop and Android (local NDK), e2e suite, size budget | Paste a link, download video, audio with subtitles and picture, two clips and a cancelled download after a preview; the same video without a preview; save thumbnail; link analysis with captions; a real yt-dlp update with a copy on standby; quit; studio playback in the dev mock | cargo 293, vitest 243, 9 e2e, eslint 24, JS 797 KB, CSS 130 KB; same codecs and length from the preview and from the link; no yt-dlp left after cancel or quit; link analysis was refused in 0.3.73 and 0.3.74 (the SEC-1 file check), now fixed with a test | As expected | Not run: the 5-minute expiry of the waiting copy, GPU detection on a PC with a separate card, macOS and Linux, a real Android phone |
| 2026-12-21 | 0.3.77 (main) | Windows 11 | a debug build of the real app driven over CDP; Rust and vitest unit tests, clippy on desktop and Android (local NDK), e2e suite, size budget; dev mock in Chromium at 360 and 1100 px, Arabic and English | "Fast M4A" from a 10:35 YouTube video; tool versions twice; ProRes 422 and 4444 of a 1080p60 clip; History with 300 and 1000 rows (search, scroll, remove, undo); every sliding indicator against its button in all five sections | cargo 294, vitest 243, 9 e2e, eslint 24, CSS 130 KB; the audio is the site's AAC at 128 kbps, full length; versions 12 s on the first read, then 10 ms; both files read as ProRes with the right profile | As expected | Not run: a site without separate audio in Fast M4A (only the unit test), macOS, Linux and a real Android phone. The first try, 0.3.76, was never published: Check found two stale comments in `src/bindings`. To catch it here, run `cargo test` with `TS_RS_EXPORT_DIR` set to `src/bindings`, as `check.yml` does |
| 2026-12-31 | 0.3.79 (main) | Windows 11; Android 14 emulator (x86_64) | a debug build of the real app under a test identifier driven over CDP against a local server; the debug APK on an emulator driven over CDP against YouTube; khama-bench on Android- and iPhone-style videos; Rust and vitest unit tests, clippy on desktop and Android (local NDK), e2e suite, size budget; dev mock in Chromium at 360 px | Desktop: picking cookie sites, encryption on disk, a public link without the account, a members link retried with it, a private download, converting a private file, erase all data; location and filming date after conversion. Phone: the bundled yt-dlp replacing the library's, seven links pasted at once, two links that had failed for the user read and downloaded at 360p | Cookies reached only the link that asked and never another site; private name absent from History and the log; location gone and date kept. Phone: all seven titles within 10 s on a busy emulator, list inside the 360 px screen, first link saved in 23 s, a 71-minute video saved too; reading a link 4 s with the quick client against 32 s in full (same qualities up to 2160p) | As expected after the fixes. The phone-width test fails without the fix (remove button 408 px off-screen) | Not run: on a real phone; the 84-case converter suite (only metadata arguments changed); macOS and Linux |
| 2026-11-27 | 0.3.46 (main) | Windows 11 | dev mock in the browser preview | schedule with Select (minutes every 1), the download button with the weekday; history: Arabic search without hamza, "remove missing" then Undo; converter: remove a file then Undo | Each works with the mouse and the keyboard | As expected. Window title, taskbar progress and Ctrl+Enter not yet run in the released app | — |
| | | | | | | | |
