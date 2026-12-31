# Where Khama keeps its files · أين تحفظ خامة ملفاتها

Khama's ID is `com.jake750.khama`. Downloads and converted files go to the folder you pick; everything below is Khama's own data.

معرّف خامة `com.jake750.khama`. الملفات المنزّلة والمحوّلة تذهب إلى المجلد الذي تختاره، وما يلي بيانات خامة نفسها.

## Folders · المجلدات

| | Windows | macOS | Linux |
|---|---|---|---|
| Config | `%APPDATA%\com.jake750.khama` | `~/Library/Application Support/com.jake750.khama` | `~/.config/com.jake750.khama` |
| Data | `%LOCALAPPDATA%\com.jake750.khama` | `~/Library/Application Support/com.jake750.khama` | `~/.local/share/com.jake750.khama` |
| Cache | `%LOCALAPPDATA%\com.jake750.khama` | `~/Library/Caches/com.jake750.khama` | `~/.cache/com.jake750.khama` |

On Android all of it lives inside the app and goes away with it.

## Files · الملفات

| File | Folder | What it holds | Written by |
|---|---|---|---|
| `settings.json` | Config | All settings. `schemaVersion` says which migrations already ran. | `settings.rs` |
| `history.json` | Config | Finished downloads and conversions (newest first, up to 1000; older than the "Keep History for" setting are removed). Private downloads are never written here. Encrypted with your Windows account; plain text on other systems. | `history.rs` |
| `scheduled.json` | Config | Downloads waiting for their scheduled time. A private one is here, with its link, until it starts. Encrypted like the history. | `history.rs` |
| `connections.json` | Config | Names of the sites Khama contacted, how many times and why, for 30 days (or less, if History is kept for less). Never links, and nothing opened with Private on. Encrypted like the history. | `netlog.rs` |
| `counters.json` | Config | The last number used by `{n}` in file names, per folder. Replaced the old `counter.txt`, which is migrated once and deleted. | `settings.rs` |
| `cookies.txt` | Config | Cookies of the sites you chose to keep. On Windows it is encrypted with your Windows account (DPAPI), so it can't be read on another computer or account. On macOS, Linux and Android it is plain text that only your user account (or the app) can read. Remove one site or all of them from Settings → Cookies, or let Khama delete them after a chosen time. | `cookies.rs`, `vault.rs` |
| `watch-scans.json` | Config | Which files a watch folder already converted, so they aren't redone. | `convert/watcher.rs` |
| `bin/` | Data | yt-dlp downloaded by "Update yt-dlp". Used instead of the bundled one when present. Installed only if signed by its developers; on Windows `yt-dlp.sha256` beside it holds its sealed fingerprint. | `tools.rs` |
| `ai/` | Data | The AI clean-up model (`UVR-MDX-NET-Voc_FT.onnx`, ~140 MB) and its runtime. | `separate.rs` |
| `ytdlp/` | Cache | yt-dlp's temporary files and its cache of site players (Windows and Linux): the only folder besides the job's own that it may write in. The temporary part is emptied when Khama starts. Safe to delete. | `tools.rs` |
| `hw-encoders.json` | Cache | Which graphics-card encoders work on this machine. Safe to delete. | `convert/info.rs` |

Every JSON file is written atomically (`persist.rs`: write to `.tmp`, then rename), so a crash never leaves half a file. A file that can't be read falls back to defaults and the problem is logged.

كل ملف JSON يُكتب دفعة واحدة (إلى `.tmp` ثم إعادة تسمية)، فلا يبقى ملف نصف مكتوب بعد انهيار. والملف الذي لا يُقرأ يُستبدل بالقيم الافتراضية ويُسجَّل الخطأ.

**Erase all my data** (Settings → Privacy & security) deletes the history, the connections list, scheduled downloads, cookies, settings, projects, counters, watch scans, unfinished downloads, saved analyses, the error log and the web view's storage. It keeps downloaded and converted files, `bin/`, `ai/`, the language, the theme and the layout direction. It refuses while a job is running (`eraseBusy`).

**امسح كل شيء** يحذف كل ما سبق ويُبقي ملفاتك والأدوات ونماذج الذكاء الاصطناعي واللغة والمظهر.

## Settings schema · مخطط الإعدادات

`settings.json` carries `schemaVersion` (`SETTINGS_VERSION` in `settings.rs`). When a release renames or reshapes a setting:

1. Bump `SETTINGS_VERSION`.
2. Add the migration in `migrate()`, gated on `schema_version < NEW`.
3. Add a test with an old file and one with a current file (see `current_files_skip_old_migrations`).

Unknown fields are ignored and missing ones take their defaults (`#[serde(default)]`), so older and newer versions can read each other's file.

## Moving to another computer · النقل إلى جهاز آخر

Settings → General → Back up settings exports settings and projects to one JSON file and imports it on the other machine. Saved cookies, history and the AI model are not included. On Android, Google's backup copies the settings only: no cookies, history, scheduled downloads or connections list. A direct transfer between two phones (Android 12 and later) carries everything except the cookies. The file can be protected with a password (Argon2id, then AES-256-GCM); without the password nobody can open it, Khama included.

## Clean uninstall · إزالة نظيفة

- **Windows**: the uninstaller has a "Delete the application data" box. Ticked, it removes the Config and Data folders.
- **macOS / Linux**: removing the app leaves the folders above. Delete them by hand to remove everything.
