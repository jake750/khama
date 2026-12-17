# Lightness · الخفّة (LGT)

Round 1, 2026-12-17. **3 items done** (stopped early at the user's request to wrap up and release; the unfinished ideas are listed under "Next").

Baseline (0.3.72, `npx vite build && npm run size`): JS 778 KB (startup chunk `index-*.js` 714 KB), CSS 138 KB, woff2 306 KB. Release assets: Windows setup 111 MB, APK 63 MB, macOS dmg 133/148 MB, AppImage 231 MB, deb/rpm 330 MB.

| ID | Problem and evidence | Fix | Before → after | Checked |
|---|---|---|---|---|
| LGT-1 | About 200 CSS rules never apply. The merge 8c3c36d (2026-11-16) brought `src/redesign.css` back after e579086 had folded it into `styles.css`, so `styles.css` kept a second, older copy (lines 2172–2979) that `redesign.css`, loaded after it, overrides rule by rule. Other sections also redeclared the same selector later (the motion section, `.empty-state` twice in `redesign.css`, `:root --ease-back`…) | Deleted every declaration that a later rule with the *same selector* redeclares (same `@media`, or an unconditional rule), and rules left empty: 202 whole rules and parts of 31, then headers left with nothing under them and empty `@media` blocks. Selector lists split on top-level commas only, so `:is(a, b)` rules are kept | Source CSS 206.6 → 181.5 KB (−25.1 KB); built CSS 141.4 → 132.2 KB, gzip 33.2 → 31.9 KB; `npm run size` css 138 → **129 KB** (9 KB of headroom under the 140 KB budget for DSN/UXP) | Computed style of every element and `::before/::after` captured with Playwright on the dev mock before and after: 60 states (1400/1000/380 px × light/dark × ar/en × 5 tabs, all `<details>` open), ~15,700 elements. A first pass with a naive comma split changed `text-align` on the settings nav and menus (caught by the capture, fixed). Final run: no difference that repeats in twin states (light vs dark at the same width and language); the few left (one state's `line-height`, tab-pill colour mid-animation, `opacity` of entering history groups) move between runs, so they are load timing. Prettier clean |
| LGT-2 | `public/logo.png` is 1024×1024, 186 KB, copied into `dist/` and so embedded in every installer and the APK, but the app only draws it as a 64×64 drag icon (`App.tsx` `getDragIcon`). The 1024 file is the source art for `scripts/android-adaptive-icon.py`, which samples fixed pixel positions | Source art moved to `src-tauri/icons/logo-1024.png` (not in the bundle's icon list) and the script's usage line points there; `public/logo.png` is now 128×128 (2× the drawn size) | `dist/logo.png` 186 → 14 KB (−172 KB per installer and APK) | Same file name and path for the app, so the drag code is unchanged; PIL resize with LANCZOS, transparent edges kept |
| LGT-3 | With no watch folder enabled (the default), the watcher (`convert/watcher.rs`) still woke every 4 s forever, took the settings lock, and every 60 s wrote `watch-scans.json` atomically (temp file + rename) even though nothing was watched | With no enabled folder it clears the saved scan times once (what the periodic save did anyway) and sleeps on a `tokio::sync::Notify` until `save_settings` stores new settings | Idle: 15 wake-ups and 1 disk write per minute → 0 | `cargo clippy --all-targets --features bench -D warnings` clean, `cargo test` (see below). Not run in a built app: no local build under this load |

## For the parent

**Next (found and measured, not done):**
- Startup chunk (714 KB, all read before first paint), by source bytes in the bundle: `i18n.ts` 140 KB holds both languages; loading only the active one saves ~70 KB at startup (P14 in `REVIEW-2026-12.md`; touches the shared `i18n.ts`, so do it when the other areas are idle). `ReelsStudio.tsx` 35 KB can be `lazy()` from `TopicPanel.tsx`, with a prefetch when the panel mounts so the auto-open after analysis doesn't wait. `changelog.ts` 24 KB + `WhatsNewDialog`: only needed after an update (`whatsNew.ts` can `import()` it after the version check). `Tour`/`Welcome` + `GuideArt` ~21 KB: only on first run or when the tour is opened. `TopicPanel`/`SilenceView` ~22 KB from `JobCard`.
- Idle: the scheduled-download tick in `App.tsx` (every 15 s) runs with no scheduled job; start it only when one exists.
- Rust: the only duplicate crate of ours is `base64` 0.22, which comes from `tauri-plugin-drag` (we and tauri use 0.23): nothing to do on our side.
- `scripts/size-budget.mjs` sums all chunks, so moving code into lazy chunks won't show there; add a separate line for the startup chunk when the splits above land.

**For DSN, not a user decision:** the dead copy deleted in LGT-1 was the tokenized version (`var(--s-3)`, `1px` borders); the live `redesign.css` rules still use raw values (`gap: 12px`, `height: 58px`, `1.5px solid`). The look did not change; moving those rules to the scale is design work.

**Test-log rows:** none for media. CSS: Playwright computed-style comparison, 60 states, before/after LGT-1.

**Changelog:**
- ar: «أخف: حُذف نحو 200 قاعدة تنسيق مكرّرة لا أثر لها (حجم التنسيق من 138 إلى 129 KB)، وصورة شعار بحجم 186 KB صارت 14 KB في كل نسخة، والمجلدات المراقَبة لم تعد توقظ التطبيق كل 4 ثوانٍ ولا تكتب على القرص كل دقيقة حين لا يوجد مجلد مفعّل.»
- en: "Lighter: about 200 duplicate CSS rules that never applied are gone (styles 138 → 129 KB), a 186 KB logo image shipped in every build is now 14 KB, and folder watching no longer wakes the app every 4 seconds or writes to disk every minute when no folder is enabled."

**`args.rs` / `run.rs`:** not changed.
