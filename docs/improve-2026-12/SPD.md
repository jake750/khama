# SPD · Speed · السرعة

Time the user waits for one action. Area rules: [README.md](README.md).

## How it was measured

- **Interface**: the dev mock on port 1433 (`KHAMA_PORT=1433 npm run dev`), Chromium in the app's browser pane. `window.__TAURI_INTERNALS__.invoke` is wrapped to record `performance.now()` for every IPC call, then the action is scripted (a `paste` event and an `input` event with `insertFromPaste`, a tab click) and timed to the IPC call or to the element that shows the result. Before = the same files from `HEAD` swapped in, same page, same script. The mock answers every call after 120 ms (probe 820 ms), so absolute numbers are the interface's own wait plus that.
- **Rust and media**: a local debug build (`tauri build --debug --no-bundle` with its own identifier `com.jake750.khama.spdtest` and no `khama://` scheme, so the installed app is untouched), ignored `cargo test`s that run the real code on real tools and files, and yt-dlp with the app's own flags on ted.com, archive.org and dailymotion (YouTube asks this machine to sign in).
- **The machine** (2026-12-17): 8 logical CPUs at 100 % and ~0.3 GB of 16 GB RAM free while eight sessions build, so wall times are long and noisy (`yt-dlp --version` took 14–70 s). Rust items are measured before and after in alternating pairs, and the count of processes or files touched is given where it is the cleaner number.

## Round 1

| ID | Problem (evidence) | Fix | Before → after | Checked |
|---|---|---|---|---|
| SPD-1 | A pasted link waited 500 ms before its preview was even asked for: the debounce for typing applied to a paste too (`DownloadView.tsx:186`) | A link that arrives whole (paste, clipboard, History «download again», the paste button, the clipboard banner, «try again») is read at once; typing keeps the 500 ms | paste → `probe` call: 528–533 ms → 19–27 ms (median 24) | mock, 5 runs each |
| SPD-2 | Same in Reels: 400 ms for a pasted or dropped link (`ReelsView.tsx:273`) | Pasted, dropped, auto-pasted and injected links are read at once | 425–436 ms → 44–91 ms (median 57) | mock, 4 runs each |
| SPD-3 | The same link pasted in Download and then in Reels (the usual way into the studio) ran yt-dlp a second time; each tab kept only its own last preview | `src/probeCache.ts`: previews shared by both tabs for 10 minutes (20 links), a running probe of the same link is joined instead of cancelled; «try again» and new browser cookies read again | Reels preview of a link just read in Download: 1268–1279 ms and 1 probe → 4–59 ms and 0 probes (on the real app: one yt-dlp run fewer, 75–196 s each on this machine today) | mock, 3–4 runs |
| SPD-4 | Opening History waited 300 ms before asking for the list (a delay meant to group finished downloads) | The first read and «try again» go at once; only version bumps are grouped | click → rows shown: 473–527 ms → 278–348 ms | mock, 5–6 runs |
| SPD-5 | The before/after frames in Convert → Enhance waited 600 ms before the first request (`ConvertView.tsx:205`) | First frames for a file at once; slider and option changes keep 600 ms | click Enhance → `preview_frame`: 651 ms → 95 ms | mock |
| SPD-6 | The size estimate from samples waited 800 ms after a file was added (`ConvertView.tsx:693`) | First measurement of a file at once (also after clearing and re-adding); option changes keep 800 ms | `analyze_file` → `sample_estimate`: 963–1003 ms → 179–418 ms | mock, 4 runs |

Round 1 stopped at the user's request (wrap up and release) after **6 finished items**, all in the interface. The Rust items below were written but not measured or built in time on this machine (a debug build took 70 minutes), so they were taken out of the commit and kept as a patch for the next round.

## For the parent

**Count:** 6 of 20 (SPD-1 … SPD-6). `args.rs` and `run.rs`: not changed. No Rust file changed, so `cargo test` and clippy are as on `main`.

**Decision for the user:** every yt-dlp call here starts the one-file PyInstaller build, which unpacks Python before it runs (14–70 s per `--version` on this machine today, under load). yt-dlp also ships an unpacked Windows build (`yt-dlp_win.zip`) that starts much faster, but it can't update itself with `-U`, so the in-app «Update yt-dlp» would have to download the zip instead. Worth measuring on a quiet machine before deciding.

**Next** (code in `SPD-rust-wip.patch`, in the shared notes folder of this round; each still needs a build and a measurement):
- Startup: `ensure_managed_ytdlp` runs both yt-dlp copies with `--version` at every start (two Python unpacks next to the first preview); remember the bundled file's size and date instead.
- Startup: `clean_stale_jobs` deletes leftover job folders before the window exists; move them aside (rename) in `setup` and delete them in a thread.
- Download start: subtitles, thumbnail and source info are a full yt-dlp read before the download starts; run them alongside the download.
- Download start and «Save thumbnail»: reuse the preview's `-J` JSON for 10 minutes (`--load-info-json`), with a fallback to reading the site if it fails before the first progress line.
- Link analysis: `site_captions` reads the site twice (`-J`, then the subtitles), and the audio download reads it a third time; reuse the first JSON.
- Convert: cache `probe_file` per path, size and date (it ran on file add, every preview frame, every estimate and again at «Convert»).
- First Convert open after each update: the six GPU encoder tests run one after another; run each vendor in parallel.
- Clipboard watch on Windows: poll every 250 ms instead of 1 s (the check is only the sequence number).
- Not started: the Reels tab chunk isn't in the 1.5 s preload; a link analysed again after a restart (no captions) downloads and transcribes again, because the analysis cache only keys local files.

**Test log row:**

| 2026-12-17 | main (after 0.3.72) | Windows 11 | dev mock on port 1433, IPC calls timed with `performance.now()`; vitest | Paste a link in Download and in Reels; the same link in Download then Reels; open History; Convert → Enhance frames; size estimate after adding a file | paste → probe 530 → 24 ms (Download), 430 → 57 ms (Reels); second tab 1.27 s and one yt-dlp run → ~60 ms and none; History rows 510 → 310 ms; first frames 651 → 95 ms; estimate 980 → ~200 ms | As expected | Not run in the built app (the machine was too loaded for a build) |

**Changelog:**
- AR: الرابط الملصوق يُقرأ فورًا بدل انتظار نصف ثانية، والرابط نفسه في التنزيل ثم الريلز لا يُقرأ مرتين. السجلّ يفتح أسرع، وأول معاينة قبل/بعد وأول تقدير للحجم في المحوّل يبدآن فورًا.
- EN: A pasted link is read at once instead of after half a second, and the same link in Download and then Reels is read only once. History opens faster, and the first before/after frames and size estimate in Convert start right away.
