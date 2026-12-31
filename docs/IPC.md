# Interface ↔ Rust contract · العقد بين الواجهة وRust

The React interface only talks to Rust through `src/api.ts`. Every command below is a `#[tauri::command]` registered in `src-tauri/src/lib.rs`; arguments are camelCase in TypeScript and snake_case in Rust (Tauri converts them). A failing command rejects with an `AppError` (`{ code, param?, detail? }`, see [ERRORS.md](ERRORS.md)).

الواجهة لا تكلّم Rust إلا عبر `src/api.ts`. الأمر الفاشل يرجع `AppError` برمز تترجمه الواجهة.

## Commands · الأوامر

| Command | Arguments | Returns | Notes |
|---|---|---|---|
| `get_settings` | — | `Settings` | Runs migrations on first read. |
| `save_settings` | `settings` | — | Atomic write. |
| `export_settings` | `path`, `password?` | — | Backup file of settings and projects (no cookies), encrypted when a password is given (`backupPasswordShort` under 8 characters). |
| `read_settings_file` | `path`, `password?` | `Settings` | Reads a backup, migrated and sanitised; fails with `settingsFile` if it isn't one, `backupLocked` if it needs a password, `backupPassword` if the password doesn't open it. The interface then saves it. |
| `default_output_dir` | — | `string \| null` | The system Downloads folder. |
| `cookie_sites` | `content` | `CookieSite[]` | The sites in a pasted cookies file, before anything is saved. |
| `save_cookies` | `content`, `sites` | — | Keeps only the cookies of `sites`; encrypted on Windows (`cookiesEncrypt` if that fails). |
| `saved_cookies` / `remove_cookie_site` | — / `site` | `SavedCookies \| null` | Site names and counts only, never values. |
| `delete_cookies` | — | — | |
| `stored_data` | — | `StoredData` | Number of history entries, sizes of the log and of temporary files. |
| `protections` | — | `Protection[]` | Tries each protection now and returns its state: on, partial, off (by the user), missing (on this system), failed. |
| `connections` / `clear_connections` | — | `Contact[]` / — | Sites contacted in the last 30 days: host, count, last time, reason. |
| `note_update_check` | — | — | The interface checked for a Khama update: listed with the connections. |
| `erase_all_data` | — | — | See docs/DATA.md. Fails with `eraseBusy` while a job runs; the interface reloads after it. |
| `counter_next` / `reset_counter` | — | `number` | The `{n}` file-name counter. |
| `get_scheduled` / `save_scheduled` | `items` (save) | `ScheduledItem[]` / — | Survives restarts. |
| `tools_info` | — | `ToolsInfo` | Versions and paths of yt-dlp, FFmpeg, Deno. |
| `update_ytdlp` | — | `{ version?, updated }` | Downloads the official release into the data folder. |
| `probe` | `url`, `replace`, `private` | `ProbeInfo` | Reads title, formats, chapters, playlist entries. `localNetwork` for an address on the local network. `private` keeps the site out of the connections list. `replace` cancels a running probe. |
| `cancel_probe` | — | — | |
| `quick_info` | `url` | `QuickInfo \| null` | Title, thumbnail and uploader from the site's public oEmbed (YouTube, Vimeo, Dailymotion, TikTok, SoundCloud), shown while `probe` runs. `null` on any failure. On Android the request goes through `fetchText` in `ToolsPlugin.kt` (https only, 256 KB, 4 s). |
| `new_job_id` | — | `number` | Reserve an ID so the card exists before the first update. |
| `start_download` | `request`, `id?` | `number` (job ID) | Progress arrives as `job-update` events. |
| `start_convert` | `request`, `id?` | `number` (job ID) | Same events as downloads. |
| `start_now` | `id` | — | Skip the queue limit for one job. |
| `cancel_download` | `id` | — | Cancels a download or a conversion. |
| `remember_job` / `list_jobs` | `id`, `card` | — / cards | In memory only: lets the mini window show the same cards. |
| `import_files` | `paths` | `string[]` | Copies picked files into reach (Android content URIs). |
| `analyze_file` | `path` | `MediaInfo` | ffprobe summary for the converter. |
| `hw_encoders` | — | `string[]` | Working GPU encoders, cached. |
| `ai_ready` | — | `boolean` | Is the AI model downloaded? |
| `save_thumbnail` | `url`, `private` | `string` (path) | |
| `read_links_file` | `path` | `string` | A `.txt` of links for batch download. |
| `get_history` / `remove_history` / `clear_history` | `id` (remove) | `HistoryEntry[]` / — | |
| `reveal_file` / `open_file` / `open_output_dir` | `path` | — | Opens the system file manager or player. |
| `free_space` | `path` | `number \| null` | Bytes free on that drive. |
| `take_deep_link` | — | `string \| null` | A `khama://` link that started the app. |
| `clipboard_is_private` | — | `boolean` | Desktop: the clipboard holds a copy a password manager marked private (Windows); auto-paste skips it. |
| `set_compact` / `hide_main` / `quit_app` | `compact` | — | Window control (desktop). |

## Events · الأحداث (Rust → interface)

| Event | Payload | When |
|---|---|---|
| `job-update` | `JobUpdate` (id, state, progress, speed, ETA, file, error; for detections `markers`, `levels`; for topics `topics`, `cues`, `words`, `transcript`) | Every progress line, state change, finish or failure. Throttled in Rust. |
| `deep-link` | `string` | A `khama://` link opened while the app runs. |
| `clipboard-url` | `string` | A supported link was copied (when clipboard watching is on). |
| `watch-file` | `{ id, path, preset }` | A new file appeared in a watch folder. |
| `close-requested` | — | The window's close button was pressed; the interface decides between the tray and quitting. |

## Changing the contract · تغيير العقد

1. Change the Rust command and its registration in `lib.rs`.
2. Change the wrapper and types in `src/api.ts`.
3. Mirror it in `src/dev-mock.ts`, so the interface still runs in a plain browser.
4. Update this table.

**Shared types.** The structs that cross the boundary (`Settings`, `DownloadRequest`, `JobUpdate`, `MediaInfo`, `ConvertOptions`…) derive `ts_rs::TS` in test builds, and `cargo test` writes them to `src/bindings/` (do not edit those files). `src/api.ts` keeps its own hand-written types because they use exact unions where Rust has `String`, but `src/ipcTypes.check.ts` makes `tsc` fail when a field exists on one side only, and CI fails if `src/bindings/` is out of date. So after changing a struct: `cargo test`, then fix what `tsc` reports.

الهياكل المشتركة تولَّد إلى `src/bindings/` عند `cargo test`، و`tsc` يفشل إن اختلفت أسماء الحقول بينها وبين `api.ts`.

**Clip subtitles.** The interface computes each exported clip's SRT itself (`src/reels.ts`: sections joined, silences removed, lines limited) and sends it as `ConvertOptions.sidecarSrt`; Rust only writes it next to the finished file with the same name.

**Remove music.** `ConvertOptions.removeMusic` makes the converter separate the voice of [start, end] with Voc_FT first (`separate::separate_wav`) and use that wav as `replaceAudio`, so cuts, trims and the SRT stay on the same clock (`wants_voice_only`: one file with audio, not muted, no audio chosen by the user). `reelsPack` and `lineWords` are read by the interface only: when a "topics" job with `reelsPack` finishes, it exports the package itself.
