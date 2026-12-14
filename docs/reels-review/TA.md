# TA — topic analysis and silence detection (Rust)

Files: `src-tauri/src/convert/topics.rs`, `src-tauri/src/convert/silence.rs`, `src-tauri/src/analysis_cache.rs`.
Review of 2026-12-09 («1000 improvements», session 3 of 5). Every item is one real problem; checks marked
**real** ran on the user's files through `khama-bench` (the app's own code), **unit** are tests in the file,
**ignored** are `#[ignore]` tests that run the real FFmpeg (`KHAMA_FFMPEG=…`).

## Real-file baseline (before any change, 0.3.68)

Material: `clip1.mp4`, `clip2.mp4`, `شفرنطح.mp4` (شروط الصلاة), the six «سلسلة الأبناء» voice notes
(`Documents/مقاطع ai/مقاطع قرة أعين/*.wav`), «مقاصد الحج» (`hajj.wav` + whisper SRT), a YouTube lecture
(`lo.webm` + its `ar-orig` json3), three lessons of an Egyptian-Arabic motion course (YouTube rolling SRT +
mp4), the same course cut into 5 lessons of 90/150/240 s with known boundaries, and an English tutorial
(Ben Marriott 1.1, SRT + mp4).

Before = 0.3.68 (`base-bench.exe`), after = this branch, same files, same `khama-bench` commands.

**Silence** (`khama-bench silence`, auto threshold):

| File | noise dB | threshold dB | pauses | silent s |
|---|---|---|---|---|
| شفرنطح.mp4 (muted intro) | −90.0 → −53.1 | −75.0 → −41.6 | 1 → 5 | 22.7 → 26.7 |
| clip1 / clip2 | same | same | 8 → 8 / 8 → 10 | 12.6 → 12.9 / 9.8 → 11.3 |
| hajj.wav | same | same | 12 → 12 | 9.8 → 9.9 |
| YouTube lecture (lo.webm) | same | same | 212 → 306 | 221.5 → 332.0 |
| 6 voice notes q1–q6 | same | same | 102 → 103 in all | 97.9 → 99.8 in all |

Only شفرنطح changes threshold (TA6). The other changes are TA8 (blips bridged). The lecture gains 94 pauses:
pauses that a short click had cut below 0.6 s. These were not checked by ear.

**Topics** (`khama-bench topics`):

| Material | topics | starts inside a measured pause |
|---|---|---|
| YouTube lecture (json3 + audio) | 17 → 17 | 3/16 → 7/16 |
| English tutorial ben_1_1 (SRT + audio) | 25 → 24 | 2/24 → 4/23 |
| hajj (whisper SRT + audio) | 3 → 4 | 1/2 → 1/3 |

Boundary error on the cut course, text only (nearest cut to each true boundary, seconds):
- c90: [2.1, 13.6, 6.4, 12.2] → [8.1, 13.6, 2.6, 12.2], 1 extra cut → 1.
- c150: [2.1, 1.8, 2.6, 12.2] → [2.1, 7.8, 2.6, 7.0], 5 extra → 4.
- c240: [12.8, 1.8, 2.6, 12.2] → [2.1, 1.8, 2.6, 12.2], 12 extra → 12.

These move because the word bags changed (stop words, merged conjunctions). The result is mixed, not a gain:
2 boundaries better, 2 worse, the others the same.

**Titles**, all 110 titles of the 9 files: filler or function words used as title words went from 59 to 3.
Examples: «بقى» «وانت» «تمام» «فأنا» «وبعد» «وده» «الله» «صلى», and the Vietnamese «chúng» «tôi» «của».
The word list was taken from the baseline titles. The 3 left are «عندنا» and «كله» ×2.
Example, ben_1_1 first topic: «chúng · tạo · thư» → «thư · mục · chiều» (folder).

## Second round (2026-12-14, TA39–TA58)

Same material and `bench.py` as above, plus `delayed.mp4` (clip1 with its audio moved 1.0 s later, `-itsoffset`).
Before = `main` at 3344e89 (0.3.69), after = this round.

**TA21 checked on a real file.** In `delayed.mp4` the video starts at 0.64 s and the audio at 0.986 s. All 8 pauses
come out exactly 0.36 s later than in clip1 (expected 0.346 s, rounded to the 20 ms frame), so the measured pauses
follow the picture. Whisper uses the same filter; it was not run on this file.

**Silence after TA48** (`highpass=f=80`):

| File | noise dB | speech dB | threshold dB | pauses | silent s |
|---|---|---|---|---|---|
| 6 voice notes q1–q6 | −37.1…−38.0 → −41.0…−43.0 | −15.4…−16.6 → −12.6…−13.8 | −30.6…−31.5 → −32.5…−34.1 | 103 → 93 | 99.9 → 88.9 |
| clip1 / clip2 / شفرنطح | −52.4 / −51.2 / −53.1 → −51.3 / −49.3 / −51.6 | +3 dB | +1.7 to +2.2 | 8 / 10 / 5, same | same ±0.1 |
| hajj.wav (mono) | −63.8 → −64.0 | −18.3 → −18.4 | −50.1 → −50.3 | 12, same | 9.9, same |
| YouTube lecture (lo.webm) | −37.9 → −36.7 | −16.7 → −13.8 | −31.5 → −29.8 | 306 → 358 | 332.0 → 375.1 |

The floor of the voice notes drops 4–5 dB: it was the DC offset. Speech reads about 3 dB higher in stereo files:
with any filter in the chain FFmpeg downmixes to the true average, the old chain read stereo 3 dB low (astats on q1:
true mono −16.7 dB, old path −19.7 dB). Auto thresholds follow, but **a manual threshold chosen before 0.3.70 sits
3 dB lower against stereo files**. The voice notes lose 10 short pauses (0.60–0.68 s, at the minimum) and the
lecture gains 52; neither was checked by ear.

**Topics** (`khama-bench topics`), before → after this round:

| Material | topics | starts inside a measured pause |
|---|---|---|
| YouTube lecture (json3 + audio) | 17 → 18 | 7/16 → 10/17 |
| ben_1_1 (SRT + audio) | 24 → 24 | 4/23, same |
| hajj | 4 → 4 | 1/3, same |
| course lessons 1 / 3 / 5 | 6 / 11 / 8 → 6 / 12 / 9 | 0/5, 6/10, 3/7 → 0/5, 6/11, 4/8 |

Boundary error on the cut course (nearest cut to each true boundary, s): c90 [8.1, 13.6, 2.6, 12.2] →
[8.1, 1.8, 6.4, 12.2]; c150 [2.1, 7.8, 2.6, 7.0] → [2.1, 1.8, 2.6, 12.2]; c240 the same. Extra cuts: 1 / 4 / 12, the
same. Sum of errors 74.7 → 65.9 s; the cuts move because the word bags changed (stop words, merged forms), not
because of a segmentation change. Topics that overlap the next one: 2 → 0 (TA51).

**Titles:** 306 → 315 slots, of which 36 are now two-word phrases (TA55). Gone from titles: «شاء» «جزيتم · خيرًا»
«عندنا» «كله» «كلها» «كلهم» «هنعمل» «هتعمل» «تانية» «أكتر» «بقت» «أبدًا» «بتاعتك» «والـ» «قلنا» «تقدر» «أقدر» «تحس»
«تمامًا», and the double «يعرفونه · يعرفون».

**Whisper on noise** (TA45): 40 s of pink noise at −50 dB, whisper-cli small `-l auto` as the app runs it: two cues of
looping Welsh; after `drop_loops`, none («no speech»). Note: that run took 52 min with other sessions' whisper and
cargo jobs on the same CPU, because the loop runs to the token limit.

## Items

| ID | Area | Problem | Fix | Checked | Commit |
|---|---|---|---|---|---|
| TA1 | silence | Cancel did nothing while FFmpeg was blocked on input (a stalled network file or a pipe): the read loop only checked the flag between reads | A watcher thread checks the cancel flag every 50 ms and kills the child | ignored (`blocked_ffmpeg_is_canceled_and_timed_out`, real FFmpeg on a `tcp://…?listen=1` input: cancelled in < 3 s) | 2225da7 |
| TA2 | silence | An FFmpeg that hangs without output made the analysis wait forever | Stall timeout: 15 min with no output kills it and gives `processStalled` | ignored (same test, 400 ms timeout) + unit (`failures_get_the_right_error`) | 2225da7 |
| TA3 | silence | On a read error the child was left running (an orphan FFmpeg per failed analysis) | Kill and wait on cancel, stall and read errors | ignored | 2225da7 |
| TA4 | silence | Every FFmpeg failure became `encodeFailed` («turn off GPU»), and a missing FFmpeg was a plain I/O error | `levels_error`: missing → `toolMissing` (FFmpeg), stall → `processStalled`, known FFmpeg messages through `ffmpeg_error` (badInput / fileCorrupt / permission) | unit | 2225da7 |
| TA5 | silence | An end of 0, an end before the start, or NaN went to FFmpeg as `-to` and gave empty audio (no silences) | `span()` keeps a finite positive start, and an end only if finite and after the start | unit (`bad_ranges_mean_the_whole_file`) | 2225da7 |
| TA6 | silence | Digital silence (exact zero samples, as in a muted intro) pulled the noise floor to −90 dB and the threshold to −75 dB, so real pauses were missed | Frames at the floor are left out of the floor/speech percentiles | **real** (شفرنطح.mp4: see numbers) | 2225da7 |
| TA7 | silence | A file whose only gaps are digital zeros, with little contrast left after TA6, would get no silences at all | Under 10 dB of contrast, if both digital-zero and live frames exist, the threshold sits just above the floor | unit (`start_offset_and_levels`) | 2225da7 |
| TA8 | silence | A click or breath of 20–40 ms inside a pause split it in two, each half could fall under the 0.6 s minimum and vanish | Loud runs of ≤ 2 frames with quiet on both sides are bridged | **real** (counts below; not checked by ear) | 2225da7 |
| TA9 | cache | An interrupted write left `*.json.tmp` files that the size and count caps never saw and nothing ever deleted | `prune()` removes `.tmp` files older than 1 h and leaves fresh ones and foreign files alone | unit (`prune_removes_leftover_temp_files`) | 21a28e6 |
| TA10 | cache | A file with no speech (music only) ran whisper again on every analysis, because an empty transcript was not cached | Empty transcripts are cached too | code review | 21a28e6 |
| TA11 | sources | A translation track (e.g. auto-translated `en` on an Arabic video) was taken as the transcript even when whisper could transcribe the real language | `pick_caption(info, other_language)`: a track in another language is used only when whisper is missing | unit (`picks_the_right_site_caption`) | 21a28e6 |
| TA12 | sources | A playlist URL (`…&list=`) gives yt-dlp a playlist JSON with `entries`: the first video's captions were never seen | `video_info()` uses `entries[0]` | unit (`playlist_info_uses_its_first_video`) | 21a28e6 |
| TA13 | sources | The same URL downloaded the audio of every playlist item for transcription | `--playlist-items 1` | code review (same flag yt-dlp documents) | 21a28e6 |
| TA14 | sources | A sidecar or embedded track was judged «usable» on the whole file and then cut to the range: a track covering only the other part made zero topics instead of falling through | Each source is filtered to the range before it is accepted | code review | 21a28e6 |
| TA15 | sources | A sidecar running past the end of the file (subtitles of a longer cut) produced topics after the video ended | The range end is capped at duration + 1 s | code review | 21a28e6 |
| TA16 | sources | Only the first embedded subtitle stream was tried: a PGS (picture) first stream hid a text stream after it, and failures were silent | Streams 0..3 are tried in order, each failure logged | code review + log line | 21a28e6 |
| TA17 | URL path | A NaN `silence_min` from the UI reached the detector | Non-finite values fall back to the default | code review | 21a28e6 |
| TA18 | URL path | The analysed length was the last cue's end; rolling captions are not sorted by end, so the last topic could be cut short | `end_max` is the largest cue end | code review | 21a28e6 |
| TA19 | whisper | An end before the start sent `-to` with a negative length to FFmpeg (empty audio → «no speech») | `range_of()` shared by every path: an end ≤ start means «to the end» | unit (`ranges_ignore_bad_values`) | 21a28e6 |
| TA20 | whisper | The progress bar used the requested range, so «to the end» on a short file stayed at a few percent | The length is capped at the file duration | code review | 21a28e6 |
| TA21 | whisper | Audio that starts later than the video (common in screen recordings) was extracted from its first sample, so every word time was early by the offset | `aresample=async=1:first_pts=0`, as the silence pass already did | code review (same filter as silence, which is verified on real files) | 21a28e6 |
| TA22 | whisper | whisper exiting 0 without writing the SRT was reported as «no speech» | `transcribeFailed` with the stderr tail | code review | 21a28e6 |
| TA23 | cleaning | ASS override tags (`{\an8}`, `{\i1}`) stayed in the text and became keywords | Skipped while cleaning | unit (`markup_entities_and_sound_notes_are_cleaned`) | 21a28e6 |
| TA24 | cleaning | Only four HTML entities were decoded, in sequence, so `&amp;lt;` became `<` and `&#39;` stayed raw | One pass, named + numeric (`&#N;` `&#xH;`), `&lrm;`/`&rlm;` dropped, unknown ones left as they are | unit | 21a28e6 |
| TA25 | cleaning | Sound notes such as «(موسيقى)», «(Applause)», «♪» were counted as words | Short parenthesised notes with a note word and music signs are removed; «(صلى الله عليه وسلم)» and «(البقرة: 255)» stay | unit | 21a28e6 |
| TA26 | keywords | Small Quran marks (U+06DF, U+06E5…) are not letters in Unicode, so «أُو۟لَـٰٓئِكَ» split into two nonsense words | Words split only on characters that are neither letters nor marks; marks are dropped in normalisation | unit (`quran_marks_do_not_split_words`) | 21a28e6 |
| TA27 | keywords | Persian ی / ک / ۀ (common in pasted text) made «الکتاب» and «الكتاب» two words | Mapped to ي / ك / ه | unit | 21a28e6 |
| TA28 | keywords | Honorifics, du'a and greetings repeat in every topic, so «صلى» «وسلم» «رضي» «الحمد» became titles | `FORMULAS` sequences are skipped, also after a joined و («ورضي الله عنه») | unit + **real** (hajj, yt_json3 titles) | 21a28e6 |
| TA29 | keywords | MSA function words were missing: «بعد» «حيث» «أولئك» «إليه» counted as topic words | `STOP_AR_MSA` (nouns like النحو / الحول kept) | unit + **real** | 21a28e6 |
| TA30 | keywords | Dialect fillers («بقى» «دلوقتي» «عايز» «تمام» «وده») were titles of the Egyptian course | `STOP_DIALECT` (words like «الدول» «النبي» kept) | unit + **real** (course titles) | 21a28e6 |
| TA31 | keywords | English contractions split at the apostrophe («didn» «won») and fillers («basically» «stuff») were keywords | Added to `STOP_EN` | unit | 21a28e6 |
| TA32 | keywords | French lectures had «les» «pour» «dans» «est» as titles | `STOP_FR` | unit | 21a28e6 |
| TA33 | keywords | A function word with a joined و/ف («وبعد» «فأنا» «وانت» «فقال») was a title | Dropped when the rest (≥ 3 letters) is a stop word, so «فهم» «فلم» stay | unit + **real** (course: «وبعد» «فأنا» «وانت») | 21a28e6 |
| TA34 | keywords | «وصلاة» and «فالصلاة» counted apart from «الصلاة», splitting one topic word in three | A key starting with و/ف joins the rest when the rest is said on its own in the file | unit (`conjunctions_merge_only_with_words_the_file_uses`) | 21a28e6 |
| TA35 | titles | Titles showed the most frequent surface form with its particle: «والصلاة» «للصلاة» «بالوضوء» | `display_form()` drops a leading و/ف/ب/ك before «ال», turns «لل» into «ال» (not «لله») | unit (`titles_show_words_without_attached_particles`) | 21a28e6 |
| TA36 | titles | A word said everywhere in the file (Vietnamese «chúng» «tôi», «الله») led most titles, since topic-level idf has only a few topics | Score is weighted by block-level idf (≈ 10 s blocks), language-independent | unit (`words_spread_over_the_whole_file_come_after_topic_words`) + **real** (ben_1_1) | 21a28e6 |
| TA37 | segmentation | The clearest boundary of all, a long break with no speech, was dropped because no cue started within ±6 s of it | Without a cue near the cut, the cut stays at the first cue after the break | unit (`a_break_without_speech_splits_topics`) | 21a28e6 |
| TA38 | segmentation | Cuts snapped only to gaps between cues; rolling captions have none, so cuts fell mid-sentence | The snap also uses the measured audio pauses (`SegParams.pauses`), in the app, the URL path and the bench | unit (`boundary_moves_to_a_measured_pause`) + **real** («starts in a pause» below) | 21a28e6 |
| TA39 | keywords | Formula variants were titles: «جزيتم · خيرًا» (course lesson 5), «شاء» from «إن شاء» cut at a line end (lesson 1), «و سلم» written apart, «قال تعالى» | More `FORMULAS` (spaced و, جزيتم/جزاك خيرا, انشاء الله, قال (الله) تعالى); «شاء» «انشالله» stop words | unit + **real** (course1 «شاء», course5 «جزيتم · خيرًا» gone) | b8da884 |
| TA40 | keywords | Dialect «عندنا» «كله» «كلها» «كلهم» and future verbs «هنعمل» «هنعمله» «هتحس» were titles of the motion course | Added to `STOP_DIALECT` | unit + **real** (course1/3/5, c150, c240 titles) | b8da884 |
| TA41 | keywords | و/ف + ب/ك/ل + «ال» («وبالصلاة» «فللوضوء») kept the particles in the key, so one word counted under two keys; the title showed «وبالصلاة» | `ARTICLES` gains وبال فبال وكال فكال ولل فلل; `display_form` drops the conjunction first, then the article rule | unit | b8da884 |
| TA42 | titles | A word heard in almost every 10 s block filled the third title slot when a topic had only two words of its own | With 2 topics or more, words in more than ¾ of the blocks leave the title (kept when nothing else is left) | unit (`words_spread_over_the_whole_file_come_after_topic_words`) | b8da884 |
| TA43 | URL path | Pauses from caption gaps used only the previous line's end: in rolling captions a short line inside a longer one gave a «pause» while the long line was still being said | Gap after the furthest end so far | unit (`caption_gaps_become_pauses`) | b8da884 |
| TA44 | segmentation | The same in `pause_before`: the boundary snap saw a gap before a line while an earlier, longer line was still running | Gap after the furthest end of all earlier lines | unit + **real** (YouTube json3: starts in a pause 7/16 → 10/16) | b8da884 |
| TA45 | whisper | On audio with no speech whisper loops: 40 s of pink noise at −50 dB gave two lines of repeated Welsh («…wedi'i gweld i'r bwysig sydd…»), which became cues, keywords and titles (and, since TA10, are cached) | `drop_loops`: a line of ≥ 10 words with < 40% distinct is dropped with its words; applied when the transcript is read (fresh or cached), so cached transcripts are cleaned too | **real** (whisper-cli small on the noise file: 2 lines → 0, «no speech») + unit with that exact output | b8da884 |
| TA46 | cache | The fingerprint (2 MB read) and cache JSON read/write ran on the async runtime thread: a slow network or sleeping disk froze progress events and other jobs | `Memo::open/get/put` run in `spawn_blocking` | build + unit (`cached_speech_round_trips`) | b8da884 |
| TA47 | sources | Sidecar names compared byte for byte: macOS writes decomposed names (NFD: ا + U+0654 for «أ», e + U+0301), so «درس أول.srt» did not match «درس أول.mp4» | `name_key`: lowercase, Arabic hamza/madda pairs composed, Latin accents dropped on both sides | unit (`finds_sidecar_subtitles`, real NFD file name on disk) | b8da884 |
| TA48 | silence | The voice-note «room noise» floor (−37 dB) was a DC offset (0.012–0.018 of full scale, measured with astats), not hum: every quiet frame read the offset | `highpass=f=80` after `aresample` | **real** (see «Second round» below) | b8da884 |
| TA49 | silence | A long recording with under 10% speech (a recorder left running) had its 90th percentile on the noise too, so «no contrast» and no silence at all | When 80% of frames sit within 3 dB of the floor, the speech level is the 99th percentile; steady music is unchanged | unit + **real** (4 min: 3 s of clip1 speech + 57 s quiet ×4: 0 pauses → 5, 194.9 s) | b8da884 |
| TA50 | tests | TA15, TA17, TA18 were checked by code review only, and the range clamp was written twice (file and URL paths) | `fit_topics` and `min_pause` shared by both paths, with a unit test | unit (`topics_fit_the_range_and_pauses_keep_their_default`) | b8da884 |
| TA51 | segmentation | A topic ended at its longest line's end, which with overlapping captions ran past the next topic's start (ben_1_1: 1087–1326 and the next from 1322), so the same speech was in two reels | A topic ends no later than the next one starts | unit (`names_stay_together_and_topics_do_not_overlap`) + **real** (overlaps in the 9 files: 2 → 0) | 8f034ad |
| TA52 | keywords | A bare article cut at a line end by rolling captions («والـ») was a title word (YouTube lecture) | `BARE_ARTICLES` are stop words | unit + **real** (yt_json3 «والـ · تبدأ · يهذبون» → «تبدأ · يهذبون · الناس») | 8f034ad |
| TA53 | keywords | Generic verbs and particles were titles: «قلنا» «تقدر» «أقدر» «تحس» (lecture), «أكتر» «بقت» «التانية» «أبدًا» «بتاعتك» (course) | Added to `STOP_DIALECT` | unit + **real** (titles below) | 8f034ad |
| TA54 | keywords | English plural rule: «boxes» «patches» «classes» kept «e» («boxe» ≠ «box»), «status» «analysis» «focus» lost their last letter | -sses/-xes/-ches/-shes/-zzes drop «es»; words in -ss/-us/-is are left alone | unit | 8f034ad |
| TA55 | titles | Two words said together showed as two slots, often reversed: «بكر · أبو», «الجنة · أهل», «thư · mục» (Vietnamese syllables of one word), «الكي · ماسك · فريمز» | Two of the top six words adjacent in ≥ 60% of both words' uses (and ≥ 2 times) take one slot, in spoken order | unit + **real** (0 → 36 two-word slots in 315: «أبو بكر», «أهل الجنة», «مادة حافظة», «السوشيال ميديا», «thư mục», «hiệu ứng», «الكي فريمز») | 8f034ad |
| TA56 | keywords | Tanween alif made a second key: «ظلمًا» ≠ «ظلم», «كتاباً» ≠ «كتاب»; «تمامًا» escaped the stop word «تمام» | With fathatan in the word, a final ا is dropped (after formula matching) | unit + **real** (c90 «تمامًا» left the title) | 8f034ad |
| TA57 | keywords | Attached pronouns split a word: title «يعرفونه · يعرفون» | -هما -كم -هم -ها -نا -ك, and -ه after و/ن/ت, join the word when the file says it alone; ة written as ه («الصوتيه», «مدرسه») is left alone | unit + **real** (yt_json3 448 s) | 8f034ad |
| TA58 | whisper | whisper writes lines from its training data in silence and music: «ترجمة نانسي قنقر», «اشتركوا في القناة», «Thanks for watching» | A cue that is exactly one of these is dropped with its words (`WHISPER_FILLERS`, with TA45) | unit (known whisper output; not reproduced here: the noise test gave Welsh loops, TA45) | 8f034ad |
| TA59 | progress | The project panel showed one line («Finding the topics») from reading captions to the last pause; a one-hour transcription looked the same as reading an SRT | The `analyzing` event carries `stage`: `captions`, `extract`, `transcribe`, `topics` (an extra field; older UIs ignore it). App passes it as the project state, i18n has a line for each | build + tsc; the panel line itself not seen in the preview (mock stages last 300 ms) | 0dbfda0 |
| TA60 | whisper | `-l auto` reads the first 30 s only: a noise or music intro chose Welsh and the whole lecture came out as Welsh loops | `detect_language`: `-dl` on three 30 s windows at ⅕, ½, ⅘ of the range (one window for 45–90 s), the language with the highest summed probability is passed to `-l`; `auto` if detection fails. `SPEECH_FORMAT` 3 → 4 so transcripts cached in the wrong language are made again | **real** (below) + unit (`whisper_language_comes_from_windows_across_the_file`, real whisper output) | 0dbfda0 |
| TA61 | titles | TA55 joined keywords that were adjacent only after stop words were removed: «بتلف إتجاه» (from «بتلف في إتجاه»), «الالوان هيشتغل» | Pairs count only keys next to each other in the spoken words (`keywords_at` keeps each key's position) | unit + **real** (`khama-bench topics`, 9 files, 105 topics: 5 titles change: «بتلف إتجاه» and «الالوان هيشتغل» split, «الحتة فارغة» and «عزلتنا أنفسنا» split, «نمت ريش · النعام» → «ريش النعام»; two-word slots 36 → 31) | 0dbfda0 |
| TA62 | cache | Two writers of the same cache entry shared one `.tmp` (`persist::write_atomic`): one truncated the other's file mid-write, so a write failed or a half file was renamed | A temp name per write (`name.<pid>-<n>.tmp`); the extension stays `tmp`, so the cache still removes stale ones | unit (`concurrent_writers_of_one_file_do_not_share_a_temp_file`: 6 threads × 20 writes, file always whole, no temp left) | 0dbfda0 |

**Third round (2026-12-14, TA59–TA62).** TA60 on real files, whisper-cli small as the app runs it (16 kHz mono):

| File | before (`-l auto`) | windows (language, p) | after |
|---|---|---|---|
| 40 s pink noise (−50 dB) + ep01 voice note (93 s) | `cy` 0.71: 4 lines of Welsh loops, no Arabic at all | cy 0.69, ar 0.98, ar 0.95 → `ar` | 5 lines, the voice note in Arabic |
| 40 s noise + clip1 (88 s) | `cy` 0.67 | ar 0.99 (one window) → `ar` | clip1 in Arabic; the noise still gives repeated Arabic lines (not caught by TA45/SW-48: each line differs) |
| 40 s music + clip1 (88 s) | `ar` 0.93 | ar 0.99 → `ar` | same as before |

Detection costs 9–22 s for one to three windows on this machine (with other sessions compiling).

## Next (not done)

- Listen to a sample of the pauses that changed: the 94 lecture pauses of TA8, the 52 more after TA48, and the 10
  short voice-note pauses (0.60–0.68 s) that TA48 dropped. If some new ones are breaths, use 1 blip frame instead of 2.
- TA48 reads stereo files 3 dB louder (true downmix). Auto thresholds follow; a manual threshold saved by the user
  does not. Decide whether the release notes say so or the UI shifts saved manual values once.
- Whisper path of TA21: run whisper on `delayed.mp4` and clip1 and compare word times (the silence path is checked).
- Boundary accuracy on the cut course: c240 still has 12 extra cuts (topics of 40–80 s inside 4-minute lessons).
  Try depth cutoff and `min_len` scaled to file length, measured on c90/c150/c240.
- Vietnamese and other syllable-spaced languages: TA55 joins the most common two-syllable words; a stop list for them
  («mới» «đưa» «bước») is not there.
- TA60: with Arabic chosen, 40 s of noise before clip1 gives near-identical Arabic lines («وكيف يمكن أن يكون أمامك…»,
  each slightly different), which neither TA45 nor SW-48 drops. A similarity test between consecutive lines could.
- Needs from other sessions: none.
