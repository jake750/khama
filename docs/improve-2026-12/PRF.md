# PRF · الأداء (Performance)

Round 1 stopped early at the user's request (2026-12-17): **1 item done**. The machine ran at 100 % CPU with eight sessions building, so a production build took over 10 minutes and most of the time went into building a reliable way to measure.

## How it was measured

A production build of the dev mock (`define import.meta.env.DEV=true`, unminified) served by `vite preview` on 1434 and driven by Playwright (headless shell `chromium_headless_shell-1259`, URL `http://[::1]:1434`). Numbers come from CDP `Performance.getMetrics` over 6 seconds (layout and style counts and milliseconds per second) and render counts from a fake React DevTools hook. Scenario: 195 job cards (restored from `khama-unfinished`), 5 of them downloading with an update every 200 ms each (the Rust throttle). Under this load counts are reliable; milliseconds are noisy but the gap was large.

## Items

| ID | Problem and evidence | Fix | Before → after |
|---|---|---|---|
| PRF-1 | Progress bars (job card, Reels project, app update) moved by `width` with `transition: width 0.6s linear` (`styles.css` `.progress > div`, `JobCard.tsx`, `ReelsView.tsx`, `UpdateDialog.tsx`): every frame of every transition re-laid out the page. P6 (0.3.49) left the card bar on `width` because `scaleX` squashed its rounded end | The bar is full width and slides with `transform: translateX(...)` from a `--p` variable (mirrored in RTL); its rounded end keeps its shape. The indeterminate and reduced-motion bars are unchanged (`transform: none` added to the reduced-motion rule) | Production build, 195 cards, 5 downloading: layouts 60.5 → 5.0 per second, layout 73 → 5 ms/s, style 52 → 14 ms/s, main-thread task time 549 → 151 ms/s. Checked: tsc, eslint, vitest, build and size |

## Tried and dropped (no gain worth the risk)

- `--progress-delta` for yt-dlp: at 15 MB/s from a local Range server yt-dlp printed only 0.7 progress lines per second, and CPU was the same (4.1 vs 4.0 s for 400 MB). No gain.
- `content-visibility: auto` on job-list items: task time 151 → 111 ms/s more, but paint containment clips the cards' shadows and estimated heights make scrolling jump. Not kept.

## For the parent

**Next (not started or reverted):**
- Studio playback: the playhead time is React state in `ReelsStudio`, so the whole studio re-renders about 25 times a second while playing (measured in the dev mock with a real webm: ReelsStudio 19 renders/s, Icon 600/s), and the playhead moves by `left`. Plan: a small clock store read with `useSyncExternalStore` by the playhead (moved by `transform`), the timecode, the in-clip time and the caption index only. Written, then reverted unchecked at the stop.
- `Icon` is not memoized: about 100 renders/s in the job list and 600/s in the studio.
- `AnimatedList` re-renders every `ListItem` wrapper on each update (195 per commit); cheap in production but avoidable.
- ONNX separation uses `with_intra_threads(available_parallelism())`, i.e. logical cores; ONNX Runtime's default is physical cores. Measure CPU time on a quiet machine before changing.
- History: `history.json` (up to 1000 entries with base64 thumbnails, about 4–5 MB) is rewritten with fsync twice per finished download, under the lock, on an async worker (RD12/F23). F23 is the user's call.

**Decisions for the user:** none.

**Test-log rows:** 2026-12-17 · PRF-1 · production mock build, 195 cards with 5 downloading · layouts 60.5 → 5.0/s, layout 73 → 5 ms/s.

**Changelog lines:**
- AR: شريط التقدّم يتحرك دون أن يعيد ترتيب الصفحة كلها في كل إطار: قائمة طويلة من العمليات أخفّ على المعالج أثناء التنزيل.
- EN: Progress bars no longer re-lay out the whole page on every frame, so a long job list uses much less CPU while downloads run.

**`args.rs` / `run.rs` changed:** no.
