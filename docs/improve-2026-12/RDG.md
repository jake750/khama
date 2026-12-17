# Reading links and files · القراءة (RDG)

How the app reads pasted links (recognising, cleaning, playlists, Spotify), what yt-dlp returns for them, how it reads local media files, and the error shown when something can't be read. Rules: [README](README.md).

Real inputs used in this round: yt-dlp 2026.10.26 (the bundled one) on live sites (a YouTube channel root, NASA's streams tab, a big public playlist, a YouTube Music search, Spotify embed pages, redirect wrappers) and on local pages served by a Range-capable server; files generated with the bundled FFmpeg (N-128911) and read through `khama-bench info` (the app's `read_file`) and `khama-bench entries` (the app's `entries_from_ytdlp`).

## Round 1

| ID | Problem (evidence) | Fix | Checked |
|---|---|---|---|
| RDG-1 | A channel link (`youtube.com/@3blue1brown`) said "This playlist is empty". yt-dlp returns the channel as 3 playlists (Videos 156, Live 10, Shorts 89) with their videos inside; `entries_from_ytdlp` dropped every nested playlist (`playlist.rs`). | Nested playlists that carry their entries are flattened in order, duplicates dropped. | Unit test on the real output (trimmed); `khama-bench entries` on the full real JSON: 255 entries (was 0) |
| RDG-2 | A WebM with no length in its header (browser or screen recordings, written to a pipe) had no duration: ffprobe gives `N/A` for the format and every stream, so trim, progress and size estimate had nothing. | `parse_probe` falls back to stream durations and Matroska `DURATION` tags; `probe_file` then reads the packets (no decoding, 60 s cap) when the length is still missing. | `khama-bench info piped.webm` (real 20 s recording): 20.001 s (was none) |
| RDG-3 | Raw AAC (`.aac`, ADTS) lengths were guessed from the bitrate: a real 60.02 s VBR file read as 58.53 s (ffprobe warns "Estimating duration from bitrate"), so an hour-long file is off by minutes. Same for MP3 without a Xing header. | ffprobe runs at `-v warning`; that warning triggers the exact packet read of RDG-2. | `khama-bench info vbr.aac`: 60.02 s (was 58.53) |
| RDG-4 | A live stream that ended without a saved recording gave "Something unexpected went wrong … update yt-dlp" (`unknown`): yt-dlp's real message is "This live stream recording is not available." | Mapped to `unavailable` (`errors.rs`), with that message as the test. | Unit test with the exact stderr line |
| RDG-5 | Links typed or copied without `https://` and without `www.` were not seen at all: `youtube.com/watch?v=…`, `instagram.com/reel/…`, `vm.tiktok.com/…` (only `www.` and `youtu.be/` were accepted, R2-39). | `extractUrls` also accepts a short list of known video sites written bare; a site name inside a longer word or after `@` is still ignored. | Vitest |
| RDG-6 | "Already downloaded" missed the same post shared again: `x.com` vs `twitter.com`, X's `?s=46&t=…`, TikTok's `?_r=1&_t=…&is_from_webapp=1`, Facebook's `mibextid`, YouTube's `pp`, `youtube-nocookie.com/embed/ID`, `/v/ID`. | `mediaKey` treats twitter.com as x.com, drops those share parameters (X's `t` only on X), and knows the other YouTube forms. | Vitest |
| RDG-7 | The same video pasted twice in one message (`youtu.be/ID?si=…` and `watch?v=ID`) became two links: two previews and two downloads of one file. | `extractUrls` removes duplicates by `mediaKey`, not by exact text. | Vitest |
| RDG-8 | Arabic text glued to a link (`https://youtu.be/ID شاهد` without the space, common in chats) became part of the video ID, and curly quotes around a link stayed on it. | On sites whose IDs are Latin (YouTube, TikTok, Instagram, X, Vimeo, Spotify) the link ends at the first non-Latin letter, except hashtag and search pages; `“”‘’` end a link. | Vitest (Arabic Wikipedia and YouTube hashtag links stay whole) |
| RDG-9 | The converter, Reels and watch folders refused files FFmpeg reads: `.weba` (YouTube audio saved from a browser), `.m4b` (audiobooks), `.3ga` (Android call recordings), `.wv`, `.oga`, `.asf`, `.rm`/`.rmvb`, `.dv`, `.divx`. | Added to `MEDIA_EXTENSIONS` and `MEDIA_EXT` (kept equal by `mediaExt.test.ts`). | A real sample of each made with the bundled FFmpeg; the bundled ffprobe reads all 11 with the right length |
| RDG-10 | A channel's streams tab (real: NASA) listed a scheduled stream (`live_status: is_upcoming`) and two 24-hour live streams, all ticked: the first fails, the others never finish. | Scheduled entries are dropped; live entries carry `live`, show "Live now" instead of a length, and start unticked. | Unit test on the real NASA output (trimmed); `khama-bench entries` on the full output: 14 entries, the scheduled one gone, the two 24-hour streams marked `live` |
| RDG-11 | Spotify's short share links (`spotify.link/…`) went to yt-dlp, which follows the redirect to open.spotify.com and stops with a "DRM" error, so a playlist shared from the phone app could not be read. | When the probe fails after a redirect to a Spotify playlist, album, track or artist, the list is read from the embed page like a full link. | Unit test on the real stderr of yt-dlp for a spotify.link; a live spotify.link to a playlist was not available to try |
| RDG-12 | Links copied from Google results, Messenger, Instagram, Outlook mail or a YouTube description are wrapped (`google.com/url?q=…`, `l.facebook.com/l.php?u=…`, `…safelinks.protection.outlook.com/?url=…`, `youtube.com/redirect?q=…`). yt-dlp gets to the video only after loading the wrapper page (seen with the real yt-dlp), and "already downloaded", the per-site 403 memory and the field all used the wrapper. | `extractUrls` takes the real link out of these wrappers when it is an http(s) link. | Vitest; real yt-dlp runs on two wrappers show the extra `[redirect]` hop |
| RDG-13 | A file with two or more audio tracks (OBS, two-language films) looked like it had one: the specs showed only the first track. | Specs add "2 audio tracks" (Arabic plural forms). | Vitest + types; `khama-bench info` on a real two-track MP4 (also under a 338-character Arabic path) reads both tracks |
| RDG-14 | A web page with one `<video>` (real yt-dlp: `HTML5MediaEmbed`, `direct` unset) got no duration, so no trim panel; 0.3.72's ffprobe length only covered `direct` links. | `direct_file_url` also takes the single format of an `HTML5MediaEmbed` result. | Unit test on the real yt-dlp output of a local page; the live `direct_duration_real` run was not repeated (machine under load) |
| RDG-15 | MP3, M4A and FLAC files with cover art showed no picture in the converter: the thumbnail was only made for video. | For audio-only files the cover (attached picture) becomes the thumbnail; files without one fail at once and stay without. | `khama-bench info cover.mp3 cover.m4a`: a 13 KB thumbnail for each (was none); `vbr.aac` and `x.weba`, with no cover, stay without |
| RDG-16 | A watched Downloads folder could convert yt-dlp's intermediate parts (`x.f137.mp4` video only, `x.temp.mp4`) when merging took longer than two scans. | Files named like yt-dlp's format parts or `.temp`/`.part` before the extension are not picked up. | Unit test (`my.file.mp4`, `a.fps30.mp4` and Arabic names still picked up) |
| RDG-17 | An MP4 still being copied or recorded (no `moov` yet) said "may be damaged or not a media file". | That case returns `fileCorrupt` ("damaged or incomplete, maybe still being copied"). | `khama-bench info` on a real MP4 cut in half: `fileCorrupt` (was `badInput`) |
| RDG-18 | After a download, "ready for editing" read a cover picture (MJPEG `attached_pic`) after the H.264 video as the video, and a second audio track as the audio, so a file that was already H.264/AAC was re-encoded whole. | `check_from_probe` judges the first real video and the first audio, the ones `editready_args` maps. | Unit test on the real ffprobe JSON of such a file |
| RDG-19 | Spotify artist links (`open.spotify.com/artist/…`) ended in yt-dlp's "DRM" error, though the artist's embed page lists their top 10 songs (real page for Adele: 10 tracks with titles and lengths). | `spotify_embed_url` accepts artists; the list is titled "Adele · Top tracks". | Unit test on the real page's data (trimmed) |
| RDG-20 | HLS links whose master playlist has no `CODECS` (real: a local HLS stream read by yt-dlp gives `vcodec: null` with heights 360/720 and `tbr` 800/2500) offered no quality list and no sizes: `heights` took `vcodec == null` as "no video", and sizes needed `filesize`. | `has_video` counts a format with a height as video when `vcodec` is missing; `format_sizes` estimates from `tbr × duration`. | Unit test on the real yt-dlp formats (720p 1.9 MB, 360p 0.6 MB for 6 s) |

## For the parent

20 items in round 1, all with a test that failed before the fix; 14 also checked on real input (live yt-dlp output, real ffprobe output, or files read through `khama-bench`). RDG-5…8 and RDG-12 are link parsing, checked by Vitest (RDG-12's extra hop seen with the real yt-dlp); RDG-16 by a unit test on file names.

- Decisions for the user: none.
- `args.rs`/`run.rs` (converter) unchanged; the converter suite is not needed for this round.
- New bench commands: `khama-bench info <file>…` (the app's `read_file`, prints the info and thumbnail size) and `khama-bench entries <yt-dlp.json>`.
- Next (not started): a live run of a `spotify.link` that points to a playlist (RDG-11 was checked on a track link's stderr only); rotation and odd sample-aspect files in `read_file`; Instagram/Facebook "story" and "share/r" links in `mediaKey`; reading `.cue` sheets next to FLAC/APE albums.
- Test log rows:
  - Channel root link (`youtube.com/@name`) lists every tab's videos | RDG-1 | real yt-dlp JSON through `khama-bench entries`
  - WebM screen recording without a length shows its duration | RDG-2 | `khama-bench info`
  - VBR `.aac` length is exact | RDG-3 | `khama-bench info`
  - `instagram.com/reel/…` pasted without https is seen | RDG-5 | Vitest
  - Same video pasted twice in one message gives one link | RDG-7 | Vitest
  - A channel's streams tab: scheduled stream gone, 24-hour streams unticked and marked "Live now" | RDG-10 | real yt-dlp JSON
  - MP3 with cover art shows the cover in the converter | RDG-15 | `khama-bench info`
  - Half-copied MP4 says "damaged or incomplete" | RDG-17 | `khama-bench info`
- Changelog (English):
  - Channel links now list the channel's videos, shorts and live tabs instead of saying the list is empty.
  - Links without https:// (youtube.com/…, instagram.com/reel/…), links wrapped by Google, Messenger, Outlook or YouTube descriptions, and links with Arabic text glued to the end are read correctly; the same video pasted twice becomes one.
  - "Already downloaded" also recognises twitter.com/x.com and links with share codes.
  - Scheduled streams are left out of a channel's streams tab, and 24-hour live streams are marked "Live now" and not ticked.
  - Spotify artist links and spotify.link short links open their song list.
  - Web pages with a single video and HLS links without codec info now show the length, qualities and sizes.
  - Screen recordings and WebM files without a stored length, and VBR AAC/MP3 files, now show their exact duration.
  - MP3/M4A covers appear as the thumbnail; files with several audio tracks say so; a file still being copied says it is incomplete.
  - The converter and watch folders accept .weba, .m4b, .3ga, .wv, .oga, .asf, .rm, .rmvb, .dv and .divx, and a watched folder no longer converts yt-dlp's half-merged parts.
  - "Ready for editing" no longer re-encodes a file because of its cover picture or second audio track.
- Changelog (Arabic):
  - روابط القنوات تعرض الآن فيديوهات القناة والـShorts والبث بدل «القائمة فارغة».
  - تُقرأ الروابط بلا https:// (youtube.com/… وinstagram.com/reel/…)، والروابط الملفوفة من جوجل وماسنجر وأوتلوك ووصف يوتيوب، والروابط الملتصق بآخرها نص عربي؛ والفيديو الملصوق مرتين يصير رابطًا واحدًا.
  - «نُزّل من قبل» يعرف twitter.com وx.com والروابط التي فيها رموز المشاركة.
  - البث المجدول لا يظهر في تبويب بث القناة، والبث المستمر 24 ساعة يُعلَّم «بث مباشر الآن» ولا يُحدَّد.
  - روابط الفنانين في سبوتيفاي وروابط spotify.link المختصرة تفتح قائمة أغانيها.
  - صفحات الويب ذات الفيديو الواحد وروابط HLS بلا معلومات الترميز تعرض المدة والجودات والأحجام.
  - تسجيلات الشاشة وملفات WebM بلا مدة مخزّنة، وملفات AAC/MP3 متغيرة المعدل، تُظهر مدتها الدقيقة.
  - غلاف MP3/M4A يظهر صورةً مصغرة، والملف ذو مسارات الصوت المتعددة يذكر عددها، والملف الذي ما زال يُنسخ يقال إنه غير مكتمل.
  - المحوّل ومجلدات المراقبة يقبلان .weba و.m4b و.3ga و.wv و.oga و.asf و.rm و.rmvb و.dv و.divx، ومجلد المراقبة لا يحوّل أجزاء yt-dlp التي لم تُدمج بعد.
  - «جاهز للتعديل» لا يعيد ترميز ملف بسبب صورة غلافه أو مسار صوته الثاني.
