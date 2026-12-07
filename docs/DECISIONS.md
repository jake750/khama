# Decisions · القرارات

Short records of choices that shape Khama: what was decided, why, and what would change it. A new decision that matters (a dependency, a format, a default, something hard to undo) gets an entry here before it ships.

سجلّ مختصر للقرارات المؤثرة: ماذا قُرِّر، ولماذا، ومتى نعيد النظر. أي قرار جديد مهم (اعتمادية، صيغة، قيمة افتراضية، شيء يصعب التراجع عنه) يُكتب هنا قبل أن يُنشر.

Format: **Decision** · Why · Instead of · Revisit when

---

### D1. Tauri, not Electron
- **Why**: an installer of tens of MB instead of 150+; the system WebView; Rust for running and parsing yt-dlp and FFmpeg safely.
- **Instead of**: Electron (size, memory), a native app per system (four codebases).
- **Revisit when**: WebView differences between systems cost more than they save.

### D2. React, not Svelte or plain JS
- **Why**: the most known way to build an interface, so help, examples and contributors are easy to find; React 19 with the compiler lint rules keeps re-renders in check without hand-tuning.
- **Instead of**: Svelte (smaller, but fewer people know it), plain DOM (the job cards and previews have too much state).
- **Revisit when**: bundle size or speed becomes a real complaint ([PERFORMANCE.md](PERFORMANCE.md) tracks it).

### D3. Bundle yt-dlp, FFmpeg and Deno instead of downloading them on first run
- **Why**: works offline and on the first click; every binary is pinned and checked by SHA-256 at build time (`scripts/binaries.lock.json`); no "downloading components…" screen that fails behind a firewall.
- **Instead of**: a small installer that fetches tools on first run (smaller download, but a second failure point and an unchecked network step).
- **Cost**: the installer is bigger. yt-dlp can still be updated in place (Settings → Tools) because sites change faster than releases.
- **Revisit when**: installer size becomes a reason people don't install.

### D4. Deno as yt-dlp's JavaScript runtime
- **Why**: YouTube now needs a JavaScript runtime to unlock formats; yt-dlp supports Deno first, and Deno is one self-contained binary with no install step.
- **Instead of**: Node (bigger, needs its own install), no runtime (YouTube downloads fail or fall back to low quality).

### D5. MDX-Net (UVR-MDX-NET-Voc_FT) through ONNX for AI clean-up, not Demucs
- **Why**: one ~140 MB ONNX model that runs on the CPU through ONNX Runtime with no Python; good voice/music separation for speech, which is what editors clean.
- **Instead of**: Demucs (better on music, but PyTorch, larger, slower on CPU), a cloud service (privacy, cost, needs internet).
- **Downloaded on first use**, not bundled: most people never use it, and it would double the installer. Checked by SHA-256, with mirrors.
- **Revisit when**: a smaller model of the same quality exists in ONNX.

### D6. English on first run, Arabic one click away
- **Why**: the brief asked for a fully Arabic interface, and Khama is fully Arabic. But it is open source and also used by people who don't read Arabic, so the language is a setting, not a fork. Since 2026-11-19 (ff6a117) the first run is always English whatever the system language, by the author's choice; the welcome card has an English / العربية switch (each name in its own language) so Arabic is one click away before anything else, and Settings keeps it. The layout direction is a separate setting (right-to-left by default).
- **Instead of**: following the system language (0.3.16 to 0.3.2x: unpredictable on machines set to English by Arabic speakers), Arabic always (confusing for non-Arabic users who find it on GitHub).

### D7. Code comments in Arabic, public documents in both languages
- **Why**: the project is also a learning project, and the author reads Arabic first. Comments explain *why* in the language the maintainer thinks in.
- **Contributors**: README, CONTRIBUTING, SECURITY and everything in `docs/` are in English (Arabic alongside where users read it), so someone who doesn't read Arabic can still contribute. Identifiers, commit item IDs and error codes are English.
- **Revisit when**: regular contributors who don't read Arabic appear; then new comments switch to English.

### D8. Errors travel as codes, not sentences
- **Why**: two languages, and the interface owns the wording. Rust only says *what kind* of failure; the raw output goes along as `detail`. See [ERRORS.md](ERRORS.md).

### D9. No global state library; settings passed as props
- **Why**: one window, a handful of views, and settings change rarely. Props make every view's inputs visible and testable; a context or store would hide which view reads what. Language is the one context (`I18n`), because every component needs it.
- **Revisit when**: a prop passes through more than two components that don't use it, or a second window needs the same live state.

### D10. CSS in layers (`styles.css` → `redesign.css` → `guide.css` → `bubbly.css`)
- **Why**: the redesign landed in steps without breaking the working app, so each layer overrides the one before. Tokens (colors, radii, shadows) are variables on `:root`, so theme changes stay in one place.
- **Known cost**: some rules are overridden instead of replaced. When a component is touched, its rules move into one place and the overridden ones are deleted. A full merge is not worth a big-bang rewrite.

### D11. No feature flags
- **Why**: a desktop app with automatic updates ships a fix in hours ([RELEASING.md](RELEASING.md)), and a remote flag service would mean Khama calls home, which it doesn't do. The newer features do nothing until someone uses them: AI clean-up needs choosing and a model download, watch folders start empty, and Spotify handling only runs on a Spotify link (with a hint saying how it works). A broken one hurts only the people who use it, and it's turned off by not using it.
- **Revisit when**: a feature needs to be turned off for users who already enabled it, faster than a release.

### D12. Design: one hero per screen
- **Why**: each screen has one main action that is visibly the biggest thing on it (the link field, the file drop, the download button). Everything else is smaller and quieter. It keeps a feature-heavy app usable on the first visit. See [DESIGN-SYSTEM.md](DESIGN-SYSTEM.md).

### D13. Push to `main`, releases built only by CI
- **Why**: one maintainer. Every push runs the checks; every release is built from a clean machine with the same steps, not from a laptop's state. See [RELEASING.md](RELEASING.md).

### D14. Topics: subtitles first, whisper.cpp only as a fallback, splitting without a model
- **Text**: a subtitle file next to the video, then subtitles inside it, then the site's captions (yt-dlp, only for a download of the whole video), and only then transcription with whisper.cpp (`ggml-small-q5_1`, 190 MB, downloaded once and checked by SHA-256 like the AI clean-up model). Subtitles are instant and usually better than a CPU transcription; the small model is the smallest one that handles Arabic acceptably. Prebuilt whisper.cpp exists for Windows and Linux only, so macOS and Android need a subtitle file (error `transcribeUnsupported`).
- **Splitting**: TextTiling (word overlap between the 30 s before and after each 10 s boundary; a topic starts where it drops deepest, moved to the longest pause nearby). It works offline in milliseconds, in any language, with no second model to download. The title is the topic's most distinctive words, not a sentence: writing real titles needs a language model, which Khama doesn't ship.
- **Reel fit and lengths** are computed in the interface from the topic times and the detected silences, so changing "keep at each edge" doesn't need a new analysis.
- **Revisit when**: an offline language model is bundled anyway (then it can write titles and judge which topics stand alone), or whisper.cpp ships macOS/Android builds.

### D15. First run: the welcome comes before the legal notice
- **Why**: the 2026-11 review suggested showing the notice before the welcome. The owner declined: the current order stays.

### D16. History may open any delivered file, executables included
- **Why**: the 2026-11 review suggested blocking `open_file` on executables. The owner declined: the app only opens files it downloaded or converted itself and that are in the history (`history::contains_file`), and blocking by extension would also stop legitimate files.

### D17. Reel subtitles: word times without a new model, line rules in the interface
- **Word times**: YouTube's automatic captions in json3 (every word has its offset), otherwise whisper.cpp with DTW (`-nfa -dtw small -ojf`, the model Khama already downloads). "Sync the subtitles to the audio" aligns a subtitle file's own text to the words whisper heard (longest common sequence on normalised spelling, unmatched words spread between their neighbours), as the arabic-word-timing tool does. A word's end is cut at a detected silence, because whisper puts it at the next word's start and hides the pause. A word's start within 0.35 s after (or 0.25 s before) the end of a silence is pulled to it: measured against the audio on a YouTube lecture, words after a pause were given +0.06 s late by YouTube and +0.10 s by whisper; snapping took the mean error from 0.15–0.16 s to 0.11 s and moved 38 of 244 words. Sound notes such as «[موسيقى]» or «[Music]» are dropped from json3, since YouTube times them over the words around them.
- **Lines**: built in `src/reels.ts`, so changing the words or seconds per line, or the margins kept around silences, needs no new analysis. A line starts on its first word, breaks at a sentence end, a pause or a comma once half full, and when the limit is reached it breaks at the longest pause in its second half; small gaps (under 0.3 s of speech, or under 0.12 s after the hold) are closed unless that would take the line past the user's limit, the 0.25 s hold never does, and lines never overlap or run past the clip. On the 17 topics of that lecture at 7/3.5, 4/2 and 10/5 (about 2600 lines): overlaps 4 → 0, lines over the limit 37 → 0, gaps under 0.12 s 96 → 14.
- **Instead of**: WhisperX or ctc-forced-aligner (Python, 1+ GB models, the MMS aligner is non-commercial), stable-ts (Python; its silence-snapping idea is used here).
- **Topic kinds**: "fits", "fits once split" (split points at pauses and sentence ends, chosen so every part is within the Reel length and none starts with a connective such as «لكن» or «لأن»), "doesn't fit". A heuristic, not a language model: see [PLAN-REELS.md](PLAN-REELS.md) for the embeddings step.
- **A link before downloading**: the "topics" preset accepts a URL. Captions in json3 when the site has them (nothing is downloaded; pauses come from the gaps between words), otherwise the audio alone (the best track up to 70 kbps without DRC: half the size of the best one, with the same silences) is downloaded to the job's work folder and goes through the same transcription and silence detection. Exporting downloads only each clip's range (or the span from the first to the last for one video), then cuts it like a local file.
- **Revisit when**: a small offline language model is bundled (then it can judge whether a part stands alone).

### D18. Noise removal: RNNoise through FFmpeg's arnndn
- **Why**: the bundled FFmpeg already has the filter, so the only download is the model (`std.rnnn`, the one shipped with Xiph's RNNoise, BSD-3, 300 KB, SHA-256 checked). About 70× real time on the CPU. On a real voice recording it took the level between words from −39 to −69 dB and kept the speech level (+2 dB after the filter makes up what it removes).
- **Instead of**: `afftdn` / `anlmdn` without a model (on the same recording they left the level between words unchanged: room reverb and breathing aren't steady noise), DeepFilterNet (better on hard noise, but three ONNX models and its own STFT pipeline; planned as the "higher quality" setting in [PLAN-REELS.md](PLAN-REELS.md)).
- The model is copied into the job's work folder and named there, because a Windows path (`C:`) breaks the filter's option syntax.

### D19. Lead voice only: KARA_2 through the same MDX pipeline
- **Why**: UVR_MDXNET_KARA_2 is an MDX-Net ONNX model (53 MB, SHA-256 checked, two mirrors) that runs in `separate.rs` unchanged: only its STFT size (5120, 2048 bins) and level make-up (1.065) differ, so models are now a small table (`SepModel`). It predicts the accompaniment (music, chorus, backing voices), so the lead is the mix minus the prediction. On a real nasheed it removed, on top of Voc_FT, a part 5–8 dB under the voice in the chorus sections, about 90% of it voices, and ran at 0.6× real time against 0.94×.
- **Instead of**: Mel-Roformer karaoke (better, but PyTorch only, 400+ MB). Reverb_HQ_By_FoxJoy was tried for echo removal with the same table and dropped: it did not separate room echo from speech (numbers in [PLAN-REELS.md](PLAN-REELS.md)).

### D20. Enhance filters chosen by measurement
- **How**: two clean clips (nature and meeting b-roll, 1280 px, 4 s) degraded on purpose (x264 CRF 36 for compression; `noise=alls=14:allf=t` then CRF 20 for camera noise), each filter run on the degraded copy, and SSIM taken against the clean original. Also timed.
- **Light = `fftdnoiz=sigma=8`** (was `hqdn3d=1.5:1.5:6:6`): camera noise SSIM 0.85 / 0.85 against 0.70 / 0.63, compressed clips −0.002 / −0.004, about 0.6–0.85× real time at 720p on the CPU.
- **Strong = `nlmeans=s=4:p=5:r=7`** (was `s=2.5`): camera noise SSIM 0.91 / 0.94 against 0.78 / 0.74, the same time, compressed clips −0.001 / −0.003.
- **Instead of**: `nlmeans_vulkan` (in the bundled FFmpeg and works on the GPU, but no faster than the CPU on an MX350 and some settings wrecked a compressed clip: SSIM 0.95 → 0.63), `atadenoise` and `vaguedenoiser` (almost no effect on the noise), `cas` for sharpening (lower SSIM than the current `unsharp` after a 2× upscale). No filter repairs heavy compression; that would need a model (Real-ESRGAN, tried and not merged: [PLAN-REELS.md](PLAN-REELS.md)).

### D21. Reels studio and one-click package
- **Defaults** (`REELS_PACK` in `src/studio.ts`): separate files, silences removed, SRT, 4 words per line and Auto line length (3.5 s until 0.3.54), H.264 for editing. 4 words was the user's choice (was 7); it fits a vertical frame in two short lines. Any number can be typed; empty means whole sentences.
- **What goes in the package**: topics that fit whole, and the parts of topics that fit once split (`fittingKeys`), never both for one topic.
- **Remove music in the converter, before the cut**: the voice of the clip's range is separated first, then replaces the audio, and the same `aselect` cuts it, offset by the trim start. Separating only [start, end] keeps the cost to the clip (about 1.2× its length on the CPU), and cutting after separation keeps the model's context across the cuts. On a real lecture clip (60 s, 3 cuts) the output audio was 0 ms off the cut original; on a reel with speech over music the level between words went from −26.9 to −48.0 dB with speech unchanged (−13.1 → −13.4 dB).
- **Studio timeline**: always left to right (as in editing programs), even in Arabic; edges snap to pauses, line edges and the playhead within 8 px. Playback skips the removed silences with both requestAnimationFrame and `timeupdate`, since a hidden window throttles the first.
- **Instead of**: a separate "separate, then convert" pass (two encodes and a second file), or separating the whole file (minutes for a lecture when only a few clips are kept).
- **Editing the subtitle text** (0.3.53): an edit replaces the line's words in the job's word list (`editedWords`, used by the studio and every export through `wordsOf`), not the line itself, so it survives a change of words per line, line length or clip edges. The line's words are the run whose text is the old line text and that overlaps its range (a sentence crossing the clip edge shows whole), otherwise those whose middle falls in the range after the same silence correction as the export. The same number of words keeps every word's time; another number spreads the line's time over the new words by length; an empty line deletes it. More words than the limit split into the next line, as any line would. Saved per file since 0.3.56 (below). With no word times, the words are first estimated from the sentences (`estimateWords`), as the export already does when lines are limited.
- **Auto line length** (0.3.54, the user's request): `maxSecs = AUTO_SECS` (0) sets no time cap and no hold after the last word, so a line ends where its last word ends, which `trimToSilences` already moved to the start of the pause: the line goes off when the speaker stops. Only gaps too short to read as a blink are still closed. On a real lecture (6 topics, 4 words per line) lines that stayed on screen after the speech fell from 89 of 246 (3.5 s, up to 0.36 s) to 9 of 244 (up to 0.24 s, the closed gaps).
- **Editing one pause** (0.3.54): an edit is stored per pause, keyed by its start (`silenceEdits` on the job: null keeps it whole, a range is what to remove), and `removedSilences` applies it on top of the usual margins, so the studio, the stats, the topic list and every export use the same cut list. Drag edges stay inside the pause and at least 0.05 s apart; an edit equal to the usual cut is dropped. Ctrl+Z undoes text and pause edits in one list.
- **Pause edits outlive the app** (0.3.55, the user's request): a finished topics job isn't restored at startup, so the edits are saved per file instead (`src/savedEdits.ts`, localStorage `khama-pause-edits`: the input path or link, then each pause's start), the 50 most recently edited files. When a topics result arrives, the saved edits whose pause still exists are put back; the analysis cache returns the same silences for an unchanged file, and a pause that moved (the file or the silence settings changed) is skipped rather than guessed. "Default for all" deletes the file's entry. A link export moves the edits with the times (`shiftEdits`), as it does the pauses.
- **Text edits outlive the app too** (0.3.56, the user's request): saved in the same per-file entry, as a diff from the analysis words, not the whole list: each step replaces a run of the original words with the edited ones (unchanged words match by text, times and sentence end). On a real lecture (3,270 words) 20 edited lines took 5.5 KB against 160 KB for the full list, and rebuilt it exactly. A fingerprint of the analysis words (count and FNV-1a of their text and times) is kept with the diff: if a new analysis gives other words (another model, a changed file), the diff is not applied rather than landing on the wrong words. "Original text" deletes it.

### D22. A Reels tab, auto-paste and one job list (0.3.57)
- **Reels gets its own tab** (the user's choice among: its own tab, merging Download and Convert into one input, or keeping two tabs with a link to the studio): topics and the studio were reachable only from Convert → Analysis or from "Analyze the video" on Download, and the user didn't find them. The tab takes one link or one file (`ReelsView`), keeps its options in localStorage `khama-reels-opts`, and starts the same `topics` job as Convert. Topics for several files stay in Convert, which points to the tab for a single video. Hidden on the phone, where topics aren't offered.
- **A copied link is pasted, not offered** (the user's request; replaces U-5/U-8 of the design proposal, which made it a suggestion with a "Use" button): when the app opens or the window gets focus and the link field is empty, the link is put in the field with "Remove" (`src/clipboardLink.ts`). The last pasted link is kept once for all tabs, so a link removed in one tab isn't pasted again in another. A field that already holds a link is never replaced: the background watcher still shows its suggestion there.
- **One job list with chips**: a job has a section (`section`, or from the job: topics → Reels, a download → Download, otherwise Convert), each tab shows its own section first, and the chips show All or another section with counts. Exports from the studio and the package carry the Reels section, so they stay with the topics job that made them.
- **Convert**: a tool search above the sections (Arabic letter forms and tashkeel ignored), and two columns instead of three on a wide window: the third column was narrow enough to wrap the recipe and the Convert button.
- **The studio comes to the Reels tab** (0.3.60, the user asked "where is the display?" after starting an analysis and seeing only a job card): the analysis started from the tab shows above it with its progress, and when it ends the studio opens by itself if the Reels tab is the one showing (also when the window is in the background: it is there when the user comes back), with "Open the studio" kept on the panel. The request is a time on the job (`studioAsk`) that the card's topic panel acts on only while it is fresh (5 s), since the card mounts again when the user comes back to the tab.
- **Updates in Settings → About** (0.3.60, the user couldn't find the option and saw no update): the check was on by default all along, but its window was skipped when a job was running at launch, leaving only a dot on Settings, and there was no way to check by hand. Now "Check now" (works even with the automatic check off: pressing it is the consent) shows checking / latest / failed, the "check at launch" switch moved next to it from Background, and an update found during a job is offered once when the last job ends.
- **Six tabs in the top bar**: with their names they need about 870 px in English, so below that the theme button left the window. The "Mini" label hides under 1000 px and the tab names under 900 px (the icons keep their names as tooltips).
- **Header motif** (0.3.60, "small and too basic"): two ribbons of 9 and 6 lines that twist and spread (a sine plus a cosine offset per line), one cycle about the width of the header, over its whole height, instead of three thin waves 560 px wide behind the link field.
- **Night review of 0.3.57–0.3.60** (0.3.61, the user asked for two checks before morning): two review agents (code; UI, text and RTL), every finding checked against the code before fixing. Kept: on the phone, topic analysis stays in Convert (there is no Reels tab there); the studio does not open by itself over another open studio; "Update now" during a job warns that installing stops it, and "Later" then brings the window back when the last job ends; a failed check on Android (GitHub 403/5xx) says failed, not "latest"; a link that was started or cleared in Reels is not pasted again from the clipboard; clips downloaded from a Reels project keep their section from the start (it survives a reload and a retry). Tool search is a combobox (arrows, Enter, Esc closes then clears, closes on blur, focus moves to the chosen tool, count announced). Tabs get an explicit name so a hidden label does not leave only "(jobs running)". Not taken: undefined marker classes (`clip-note`, `reels-drop`) stay as hooks; the RTL test is not widened to gradients (one case, fixed by hand). A second pass on the fixes (0.3.62) caught: "Remove" on an auto-pasted link from a clipboard with several links pasted it again (the whole clipboard value is the memory, so only links the user brought are marked); turning the automatic check off now stops the 12-hour check at once, as its hint says; `aria-disabled` buttons look disabled; an arrow that reopens tool search starts at the first result.
- **Theme switch when the transition is skipped** (0.3.61, found while writing the smooth-theme-switch skill): a hidden window or a second click can skip the view transition, and removing `data-theme-switch` before the new colours were computed let each element fade on its own. The new styles are now read (`getComputedStyle`) before the flag goes, and the instant path (first paint, reduced motion, no API) sets the flag for one frame too.
