# RV · Reels tab, project panel and topics UI (2026-12-09)

Part of the «1000 improvements» round for the Reels section. Area: `src/components/ReelsView.tsx`, `src/components/TopicPanel.tsx`, `src/reels.ts`, `src/topics.ts`, `src/projects.ts` and their CSS, plus small Reels-only wiring in `src/App.tsx`.

How each item was checked:
- **unit**: a Vitest test in `src/reels.test.ts` or `src/topics.test.ts`.
- **preview**: run in the browser preview with the dev mock (`__mockEmit`, `__mockClipboard`, or a wrapped `__TAURI_INTERNALS__.invoke` returning a live stream, a 12 s video or a file with no audio).
- **code**: read and type-checked only (the case can't be driven from the mock, such as a file dropped from Explorer).

## Input and validation

| ID | Area | Problem | Fix | Checked | Commit |
|---|---|---|---|---|---|
| RV-01 | Options | Saved options were spread into the defaults unchecked: a value outside its list (old version, broken storage) showed no option selected, and a shortest Reel above the longest marked every topic «Doesn't fit» | `cleanReelsOptions`: each value from its list or the default, and the longest raised above the shortest | unit | B1 |
| RV-02 | Link field | A file path pasted in the link field did nothing: Explorer's «Copy as path» (in quotes), `file:///` links with Arabic names (`%D9…`), network and Unix paths | `localMediaPath`; a pasted or dropped path becomes the file chip, a typed one is analysed as a file | unit, preview | B1 |
| RV-03 | Link field | A video opened from a playlist (`watch?v=…&list=…`, YouTube Music radio) was treated as the whole playlist and blocked | `singleVideoUrl` keeps the video alone | unit, preview | B1 |
| RV-04 | Paste | «Paste» with no link in the clipboard did nothing, and a clipboard error was silent | Pastes the clipboard text (a path works, other text gets the «not a link» note), or shows the clipboard error | preview | B1 |
| RV-05 | Paste | Ctrl+V outside the field did nothing on this tab, unlike Download | Ctrl+V anywhere on the tab (not in a field, not behind a dialog or the studio) pastes into the link field | preview | B1 |
| RV-06 | Paste | With a link in the field there was no way to replace it with the copied one in one click | «Replace with the copied link» button, as on Download | preview | B1 |
| RV-07 | Link field | Text that isn't a link left a disabled button with no reason | Note «That isn't a video link…», with `aria-invalid` and `aria-describedby`; the start of a link being typed isn't flagged | preview | B1 |
| RV-08 | Link field | Several links pasted: only the first was used, silently | Note «Only the first link is split» | preview | B1 |
| RV-09 | Errors | A start error stayed on screen after the link or file was changed | Every new source (typing, paste, file, clipboard, drop) clears it | code | B1 |
| RV-10 | Preview | A live stream could be sent for analysis, which has no end to reach | Warning and the button disabled | preview | B1 |
| RV-11 | Preview | A file with no audio track could be sent and failed after a wait | Warning «no sound, no speech» and the button disabled | preview | B1 |
| RV-12 | Preview | A video (or range) shorter than the shortest Reel gave only «Doesn't fit» topics, with no warning | Warning with its length and the shortest Reel, before starting | preview | B1 |
| RV-13 | Hand-off | «Reels clips» with trimming on but untouched sent `0:00–end` as a range, shown as «only 0:00–12:34»; with no length known the range line started with « · » | A range covering the whole video counts as no range; no leading separator | preview | B1 |
| RV-14 | Start | Enter while the preview was still loading started the analysis named after the raw link | Enter waits for the preview, as on Download (the button still works) | code | B1 |
| RV-15 | Performance | Every return to the tab re-read the link (yt-dlp call) and flashed «Reading the video…» | The last good preview is kept in the tab session per source | preview (0 probes after return) | B1 |
| RV-16 | Tabs | Leaving the tab during «Starting…» left the link in the field after its analysis had begun | The session is cleared directly when the start succeeds | code | B1 |
| RV-17 | Feedback | «Started: … Follow it in the list below» appeared after the analysis was cancelled or its card removed (it was hidden only while the project panel showed) | Removed: the project panel and its live region say the same and follow the job | code | B1 |
| RV-18 | Preview | An expired or blocked thumbnail URL showed a broken-image icon (preview and project) | `Thumb` falls back to the empty placeholder | preview | B1 |
| RV-19 | Tabs | «Pauses and timing» closed on every tab switch | Its open state is kept in the session | code | B1 |

## Accessibility

| ID | Area | Problem | Fix | Checked | Commit |
|---|---|---|---|---|---|
| RV-20 | Steps | Each step's number was read twice (list number + badge) | Badge and icon `aria-hidden` | preview (DOM) | B1 |
| RV-21 | Preview | «Reading the video…» wasn't announced | `role="status"` | preview (DOM) | B1 |
| RV-22 | Link field | The field was named by its placeholder, ellipsis included | Named «Video link», as on Download | preview (DOM) | B1 |
| RV-23 | File chip | The remove button was only «Clear» | «Remove ⁨file name⁩» | preview | B1 |
| RV-24 | Titles | Long titles were cut with an ellipsis and no way to read them | `title` with the full text on the preview and project titles | preview (DOM) | B1 |

## Project panel

| ID | Area | Problem | Fix | Checked | Commit |
|---|---|---|---|---|---|
| RV-25 | Status | A queued analysis said «Finding the topics» while waiting behind another job; the screen-reader status didn't name the video | «Waiting for its turn…» with an idle bar; the status starts with the title | preview | B1 |
| RV-26 | Cancel | Cancelling meant scrolling to the card in the list | Cancel button on the panel | preview | B1 |
| RV-27 | Failure | A failure said only «details in the list below», with no retry | The job's own error text and «Try again» (the retried job stays the project) | preview | B1 |
| RV-28 | Progress | No remaining time | ETA next to the status when known | preview | B1 |
| RV-29 | Result | With topics but no clip fitting, nothing said what to do next | Hint: open the studio to pick by hand, or analyze again with another length | preview | B1 |
| RV-30 | Result | «Open the studio» could show next to a failure | Only on a finished analysis | preview | B1 |
| RV-31 | Layout | Narrow window: buttons squeezed beside the text | Actions take their own full-width row under 560 px; red border on failure | preview (DOM) | B1 |
| RV-32 | Hand-off | «Find topics» on a download card opened the Reels tab, but the analysis wasn't its project: no panel, no studio when it ended, no thumbnail | It becomes the project like a start from the tab, with the video's thumbnail | preview | B1 |
| RV-33 | Drop | Several files dropped on the tab: the first was taken and the rest vanished silently | Toast «Only the first of the n files is split» | code | B1 |

## Topics list

| ID | Area | Problem | Fix | Checked | Commit |
|---|---|---|---|---|---|
| RV-34 | Full text | «Read the full text» and «Copy the text» used the suggested range after the edges were moved | The range as it is now | preview | B1 |
| RV-35 | Copy | «Copy the text» gave no sign it worked, and used `navigator.clipboard` (unreliable in some webviews) | Tauri clipboard like the rest of the app; the button reads «Copied» for a moment | preview | B1 |
| RV-36 | Labels | A topic with no title had a checkbox named by its times only | «Topic n» when the title is empty, parts too | code | B1 |
| RV-37 | Labels | Every title field was named «Title» | «Title · Topic n» | preview (DOM) | B1 |
| RV-38 | Select | «Select what fits» did nothing when nothing fits | Disabled, with the reason as its tooltip | preview | B1 |
| RV-39 | Export | «Seconds per line» stayed active with subtitles off while the word count was disabled | Both disabled together (`fieldset`, grid unchanged) | preview | B1 |
| RV-40 | Export | With nothing ticked, no hint how to export | Hint: tick topics or parts, or open the studio | preview | B1 |
| RV-41 | Copy | «Found 0 topics» / «وُجد 0 موضوع» | «No topics found» / «لم تُوجد مواضيع» | code | B1 |
| RV-42 | SRT | A blank line inside a subtitle text (hand edit) ended the cue early in every player | Blank lines and `\r` removed from the cue text | unit | B1 |
| RV-43 | Copy list | A tab or line break inside a title or summary shifted the spreadsheet columns or split a topic over two rows | Replaced by spaces in each cell | unit | B1 |
| RV-44 | Lengths | `topicRows` subtracted overlapping cuts twice, so a row could say «fits» while `planTopic` said «Doesn't fit» | Both use `keptLengthOf` (merged cuts) | unit | B1 |
| RV-45 | Copy | The disabled package button read «Reels package: 0 clips» / «باقة الريلز: 0 مقطع» | «Reels package» alone at zero (the tooltip says why) | preview | B1 |
| RV-46 | Counts | The card said «4 fit a Reel» (whole topics) while the project panel and the package said «6 clips» (topics and parts) for the same analysis | The card counts fitting clips like the rest; text says «clips» in both languages, and «no clip» at zero | preview | B1 |
| RV-47 | Reel length | Changing the Reel length on the tab only affected the next analysis, and «no clip fits» asked for a new analysis, though topics are sorted in the UI (D14) | When the tab's length differs from the finished project's, «Apply 30–90 s to this video» re-sorts its topics, parts, package and studio at once | preview | B1 |

## Last batch before the checkpoint

| ID | Area | Problem | Fix | Checked | Commit |
|---|---|---|---|---|---|
| RV-48 | Topics list | A nudge button that can't move (start at 0:00, end at the file's end, clip already at its shortest) still looked clickable and did nothing | Disabled and faded | preview | B2 |
| RV-49 | Preview error | A failed link preview (network, outdated yt-dlp, sign-in needed) showed only the message, while the Download screen offers a fix | Same fix button: «Try again» reads the link again, update yt-dlp, browser cookies or Settings | preview (network → Try again) | B2 |
| RV-50 | Advanced options | Changed pause settings stayed hidden in the closed section and quietly changed every analysis | «Own options» in the section title when any value differs from the default | preview | B2 |
| RV-51 | Advanced options | No way back to the default pause settings except remembering each value | «Reset» inside the section, shown only when something changed | preview | B2 |
| RV-52 | Accessibility | Every play button in the topics list read «Play 0:01–0:30», with no topic name | The label carries the topic name (and the part) | preview | B2 |
| RV-53 | Accessibility | The four nudge buttons per row read «Start half a second earlier» with no clip name | The label carries the clip name | preview | B2 |
| RV-54 | Project panel | A finished or failed project stayed above the tab until the next analysis | «Hide» button (the job itself stays in the list) | preview | B2 |

## Second round (2026-12-14)

| ID | Area | Problem | Fix | Checked | Commit |
|---|---|---|---|---|---|
| RV-55 | Topics list | A topic's kind was judged once from the suggested edges: a topic cut to 40 s stayed «Doesn't fit», one stretched to 2 min stayed «Fits a Reel» and went into the package | `judgeClips` in `topics.ts`: the kind from the edges now, in the list, the markers, the studio and the package (asked for by the studio log) | unit, preview | C1 |
| RV-56 | Package | A part stretched past the longest Reel still went into the package and «Select what fits» | Parts checked by their own edges now | unit, preview | C1 |
| RV-57 | Project panel | «n clips fit» counted the suggested edges while the package under it counted the moved ones | Counted from the job's saved edits with `judgeClips` | preview | C1 |
| RV-58 | Topics list | After moving a clip's edges, its summary, marker note and copied row kept the old range's first words; «Read the full text» dropped the sentence the clip now starts in the middle of | `rangeText` (a sentence that starts in the range or has its middle in it) and `summaryOf` | unit, preview | C1 |
| RV-59 | Copy list | The parts of «Fits after a split» topics, the clips that get exported, were missing from the copied list | A row for each part under its topic | preview | C1 |
| RV-60 | Edits | After «Apply … to this video» split a topic again, the old part 2's edge shift and tick were applied to the new part 2 (another range) | The parts are saved with the edits; edits of parts that changed are dropped (`pruneParts`), on load and while the card is open | unit, preview | C1 |
| RV-61 | Topics list | The only way back to the suggested edges was the arrows, half a second a click | ↺ button once an edge moved, named with the clip | preview | C1 |
| RV-62 | Title | A cleared title came back only by typing it again | Esc restores the suggested title (said in the tooltip) | preview | C1 |
| RV-63 | Full text | A failed «Copy the text» was silent, so the old clipboard got pasted | «Couldn't copy» note for a few seconds | preview | C1 |
| RV-64 | Accessibility | The split hint was only a tooltip | Also screen-reader text in the kind chip | preview (DOM) | C1 |
| RV-65 | Select | «Select what fits» looked the same once everything that fits was ticked | Reads «Everything that fits is ticked», with `aria-pressed` | preview | C1 |
| RV-66 | File chip | Esc cleared a link but not a chosen file | Esc on the chip removes the file and focuses the field | preview | C1 |
| RV-67 | Start error | A failed start showed only the message | The preview error's fix button: try again, update yt-dlp then start, browser cookies then start | preview (network → Try again starts) | C1 |
| RV-68 | Project panel | One line «Finding the topics» for every stage, including the speech-model and audio downloads | The stage running: speech model, audio, music removal, then finding topics | preview | C1 |
| RV-69 | Start | A link or file pasted during «Starting…» was wiped when the start finished | Only the source that started is cleared | preview | C1 |
| RV-70 | Link field | `file://localhost/C:/…` became the network path `\\localhost\C:\…` | localhost is the local file | unit | C1 |
| RV-71 | SRT | Clip SRTs from the topics list had no RLM marks: an Arabic line starting with a Latin word or a number, or ending with a full stop, flipped in players (`srt.rs` already marks them) | `rtlLine`, the `srt.rs` rule | unit | C1 |
| RV-72 | Split points | Connectives were known only in the list's exact spelling: «أيضاً», «لِأَنَّ», «لٰكن» and words with و/ف attached («وأيضا», «فلأن») were missed | `startsWithConnective`: no tashkeel or dagger alef, hamza forms, alef maqsura, one و/ف prefix | unit; real files (whisper small + `khama-bench topics`): 2 «قرة أعين» wavs and clip1, 9 plans at 10–20, 15–30 and 15–45 s: no plan changed, no new word flagged at any cue start | C2 |
| RV-73 | Drop | A .txt of links dropped on the Reels tab jumped to Download with the links there | On the Reels tab the first link goes to its field, with a toast if there were more | preview (mock drop) | C2 |
| RV-74 | Performance | `planTopic` sorted the cuts again and scanned every cue for each pause and boundary: 13–21 ms for a one-hour lecture (30 topics), on every edit saved to the job | Cue, pause and cut indexes built once per array, binary search | bench: 13–21 → 4.6–5.7 ms, same plans as before on 240 cases | C2 |
| RV-75 | Studio | `studioClips` marked every part «Fits a Reel», even after it was stretched past the longest Reel (it was then dropped from the package) | Parts of a split topic take their kind from `judgeClips(...).fitting`, which TopicPanel passes in | unit, preview (part 1 stretched to the file end: «Doesn't fit», package 6 → 4) | D1 |
| RV-76 | Reels package | With no clip fitting, the hints on «Reels package» and «Select what fits» (card and studio) asked for a new analysis, though the Reels tab re-sorts the topics in place (RV-47) | For the tab's project while the Reels tab is shown, `reelsPackNoneProject` points at «Apply … to this video»; other jobs keep the old hint. `JobList` gets the project id from App | preview (60–90 s applied: the project card has the new hint, the other job the old one) | D1 |
| RV-77 | Topics list | The card's summary line («n clips fit») counted the suggested edges while the project panel counted the moved ones | `judgeClips` on the job's saved edits, as `reelsFit` in App | preview (after stretching: card 4, panel 4; the unedited job 6) | D1 |

Commits: C1 = `e188d80`, C2 = `7e066aa`, D1 = the commit that adds RV-75..RV-77 (with ST-78..ST-80).

## Next

Stopped at 74 items (20 in the second round, as asked). Not done yet:

- «Copy list» in a spreadsheet: cells starting with `=`, `+`, `-` or `@` become formulas, and times such as `0:51` are read as 51 minutes while `1:29.8` is read as minutes and seconds. Both need a paste check in Excel and Google Sheets before choosing a fix.
- Project panel: the «analyzing» stage covers reading captions, extracting audio and transcribing; telling them apart needs a stage field from `topics.rs` (TA).
- RV-72 on more speech: 4 of the 6 «قرة أعين» wavs were not transcribed (whisper took ~30 min a file while other sessions were building), and whisper writes no punctuation, so sentence ends were not part of that run.
- The full Reels flow (find topics → studio → package) on the real recordings is still to be run.
