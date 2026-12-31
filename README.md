<div align="center">

# Khama · خامة

**Raw footage, timeline-ready.** A desktop media downloader built for video editors.
Paste a link, pick a format, and get a file that drops straight into Premiere, DaVinci Resolve or CapCut.
*Khama* (خامة) is Arabic for "raw material", the footage you start an edit with.

[English](#english) · [العربية](#العربية)

<img src="docs/screenshots/download-ready-en-light.png" alt="Khama main window" width="760">

</div>

---

## English

### Downloading

- **Paste a link, download at the best quality**: YouTube and 1,000+ sites supported by [yt-dlp](https://github.com/yt-dlp/yt-dlp). Instagram, TikTok and X often need cookies (Settings → Cookies) and break more often when they change.
- **Copied a link? It is already there**: when Khama opens, or when you come back to it, a link you copied is pasted into the empty link field on its own, with **Remove** next to it (Settings: "Look for a link when I come back to Khama"). The same link is never pasted twice.
- **Video or audio**: MP4 / MOV, or MP3 / AAC (M4A) / Fast M4A (the site's own audio, not converted) / WAV.
- **Quality**: Best, 4K, 1440p, 1080p, 720p, 480p. Options above what the video offers are disabled after the link preview loads.
- **Edit-ready** (on by default): the output is always **H.264 + AAC at a constant frame rate**. Khama picks native H.264 streams when available, and only re-encodes when it has to (for example 4K VP9/AV1).
- **Progress, speed and time left** for every download, plus **cancel**. Unfinished files never land in your folder.
- **Save folder** of your choice, remembered between sessions.
- **English or Arabic UI** (full RTL), dark or light theme. Errors are explained in plain language, with the raw technical details one click away.
- **Cookies** (optional): read from your browser, or paste/import a `cookies.txt` and pick the sites to keep. Useful for age-restricted videos or YouTube's "are you a bot?" check. They are used only when a site asks for them, and saved ones are encrypted on Windows.
- **Privacy & security** page: remove the filming location (GPS) from converted videos, choose how long History is kept, see what is stored and which sites Khama contacted, check which protections work on this device, and erase it all. Links to devices on your own network are refused unless you allow them, a program sent in place of a video is deleted, and a settings backup can have a password. **Private** next to the download button keeps a download out of History.
- **Download only a part**: pick a start and end, and only that section is downloaded. Cuts are frame-accurate: the few seconds around each cut are re-encoded, which adds a little time.
- **AI clean-up (remove music or voice)**: keep only the dialogue (or only the music) of a download or any local file. The model (~140 MB) is downloaded once, on first use, and runs fully offline. **Remove noise from speech** (RNNoise, a 300 KB model) cleans room noise, hum and hiss, about a minute of audio per second. **Lead voice only** (KARA_2, 53 MB) keeps the main singer of a nasheed or song and drops the chorus and backing voices with the music.
- **Update yt-dlp in one click**. Sites change often, and this is the usual fix when downloads start failing.
- **Private by design**: no analytics, no telemetry. Khama only contacts the sites you download from, plus GitHub (api.github.com) to check for Khama updates once per launch and when you press "Update yt-dlp". That check shows GitHub your IP address; you can turn it off in Settings → About, where **Check now** looks for a new version by hand. A version found while something is downloading or converting is offered when the last job ends.
- **Not supported**: DRM-protected services (Netflix, Disney+, Shahid, paid courses, Spotify's own audio). Spotify links are matched to the same song on YouTube Music instead. Big shared Google Drive files can hit Google's "download quota exceeded" limit.

### Reels (new in 0.3.57)

Its own tab, between Download and Convert: paste a link (or choose or drop a video), set the Reel length, and press **Extract the clips**. Khama finds the topics that fit a Reel, opens them in the Reels studio, and exports them with subtitles; with "Export the Reels package" on, every clip that fits is exported by itself as soon as the analysis ends. A link isn't downloaded: its captions (or its audio) are enough, and exporting a clip downloads only its part. While the analysis runs, the video and its progress stay at the top of the tab; when it ends, the studio opens by itself (if you're on the Reels tab), and **Open the studio** stays there. **Reels clips** next to the Download button sends the pasted link here, and the Convert screen points here for a single video (topics for several files stay in Convert → Analysis).

The job list under Download, Reels and Convert is one list: each tab shows its own jobs first, and the chips above it show **All** or another section, with counts.

### Converter

A built-in encoder for files already on your computer. Drag files in, pick what you want to *do* (not a codec), and go. Sizes, speed and which editor reads each preset: [docs/PRESETS.md](docs/PRESETS.md).

- **For editing**: H.264 for editing (always re-encodes; fixes phone VFR sync), ProRes Proxy/LT/422/HQ/4444, DNxHR LB/SQ/HQ/HQX (best for free DaVinci Resolve), light 540p proxies.
- **For publishing**: YouTube, Reels/TikTok/Shorts (auto 9:16 crop), small files for WhatsApp, H.265, AV1, WebM, GIF.
- **Audio**: WAV, MP3, AAC, FLAC, Opus, and AI music/voice removal.
- **Enhance the picture** (no AI model): Light, Strong or Sharpen only, with the before/after preview and a measured time estimate.
- **Tools**: rewrap without re-encoding, grab a frame, PNG sequence, find scene cuts / black frames / silences, then split at those points. **Find topics**: splits the speech (subtitles, or transcribed on the computer) into topics with their times, sorts them into "fits a Reel", "fits once split" (with split points at pauses after full sentences) and "doesn't fit", shows each one's length before and after removing silences, and exports the topics and parts you tick as one video or separate files. Each clip gets its own SRT, timed from the clip's start and recalculated when silences are removed, with a maximum number of words and seconds per line; word times come from YouTube's captions or from whisper.cpp ("Sync the subtitles to the audio"). Finding silences shows the measured speech level, noise level and chosen threshold, and the margin kept before speech is separate from the one kept after it. Also in the ⋯ menu of a finished download, and before downloading: **Analyze the video** next to the Download button reads the site's captions (or downloads the audio only and transcribes it), and exporting a clip downloads only its part.
- **Reels studio**: the topics found open over the video on an editing-style timeline (topics, parts, the audio waveform with the detected and removed silences, and the subtitle lines). Each clip shows its start, end, length, pauses and length after removing them; drag its edges (they snap to pauses and line edges), use I/O at the playhead, and play it with the silences skipped and the 4-word captions on the picture. **Subtitle text** tab: every line of the clip, editable by hand (double-click a line on the timeline to jump to it, Ctrl+Z to undo); the change goes into the SRT and is kept after the app closes, like the pause edits. **Pauses**: click a pause on the audio track to keep it whole (K, or double-click) or drag the edges of the part that is removed; the Pauses tab lists the clip's pauses, and each edit goes into the export and is kept after the app closes (analyzing the same file again brings it back). Line length is **Auto** by default: a line ends when the speaker stops, so it never stays on screen through a pause. **Reels package**, one click (or by itself when the analysis ends): every clip that fits, exported on its own without silences, in H.264 for editing (constant frame rate), with an SRT that stays in sync after the cuts, 4 words per line by default (any number, typed or with − and +), and an option to **remove the music** (Voc_FT on the clip only).
- **Search the tools**: type what you want ("remove music", "speed", "subtitles") above the sections, and the section opens on it. On a wide window Convert is two columns: files and tools, then the preview, the recipe and the jobs.
- **Options**: trim, resize, crop to aspect, frame rate, speed, rotate/flip, deinterlace, denoise, HDR→SDR, 3D LUTs, burned-in subtitles (Arabic shaping supported), logo watermark, timecode, two-pass loudness normalization (−14/−16/−23 LUFS), replace or remove audio, merge several files.
- **Smart checks**: each file is inspected and flagged (variable frame rate, HDR, interlaced, 10-bit, heavy codecs), with a suggested preset.
- **Graphics card encoding** (NVIDIA NVENC, Intel QSV, AMD AMF, Apple VideoToolbox), detected by actually testing the hardware.
- **Queue, size estimate, time left, cancel**, and **watch folders** that convert new files automatically.

### For editors (new in 0.2)

- **Drag a finished download straight into Premiere, DaVinci Resolve or CapCut**, from the downloads list or the history.
- **Subtitles as SRT**, cut to match the part you download. **Thumbnail as JPG** at full resolution. **Source info** (`.txt`) with the link, uploader and dates, for credits.
- **Several links at once**: paste a whole list and each one is queued. **Google Drive folders** download file by file, in their original format.
- **Preview the video while trimming**, with "set start here / set end here" buttons.
- **Stills** every 5 or 10 seconds, or at scene cuts, for moodboards. **Timeline XML** for clips saved separately, so they open laid out in Premiere or Resolve.
- **History** that survives restarts, with search, "show in folder" and "download again".
- **Projects**: a save folder plus download options per project, one click to switch. **File name templates** (`{n}_{site}_{title}`…) and a sub-folder per site.
- **Runs in the background** from the tray, with a **notification** when a download finishes. **Copied links are suggested** automatically (optional).
- **Speed limit**, **scheduled downloads** ("start at 2:00"), and a **mini window** that stays on top next to your editor.

### Install

Grab the installer for your system from the [Releases](../../releases) page:

| System | File |
|---|---|
| Windows 10/11 | `Khama_x.y.z_x64-setup.exe` |
| macOS (Apple Silicon) | `Khama_x.y.z_aarch64.dmg` |
| macOS (Intel) | `Khama_x.y.z_x64.dmg` |
| Linux | `.AppImage`, `.deb` or `.rpm` |
| Android (phone) | `Khama_x.y.z_android-arm64.apk` |

Everything Khama needs (yt-dlp, FFmpeg, Deno) is bundled. There is nothing else to install.

**Minimum systems**: Windows 10 (64-bit) or 11, macOS 10.13 or newer, a 64-bit Linux with WebKitGTK 4.1 (Ubuntu 22.04, Debian 12, Fedora 36 or newer), Android 7 (arm64). Khama draws its window with Microsoft Edge WebView2, which Windows 11 and updated Windows 10 already have. If it's missing, the installer downloads it from Microsoft (needs the internet once).

**Uninstalling**: on Windows, tick "Delete the application data" in the uninstaller to remove settings, history, the updated yt-dlp and the AI model (~140 MB) too. On other systems, delete the folders listed in [docs/DATA.md](docs/DATA.md).

**Linux**: the `.deb` is for Ubuntu, Debian and Mint, the `.rpm` for Fedora and openSUSE. The `.AppImage` runs anywhere without installing: make it executable (`chmod +x`) and open it.

**Android**: open the `.apk` on the phone. Android asks once to allow installs from your browser or file manager ("Install unknown apps"); allow it, then install. The phone version downloads, trims, converts and runs AI clean-up (slower than a computer). Desktop-only: choosing the save folder (files go to `Download/Khama`), dragging files out, the tray, watch folders and the mini window.

**Portable use**: Khama keeps its settings and history in your user folder (AppData on Windows, Application Support on macOS), not next to the app, so it doesn't run as a portable app from a USB stick.

**Updating yt-dlp** (Settings → Tools) is safe and takes seconds: it fetches the official release from GitHub. Do it whenever downloads from a site start failing, or about once a month.

#### macOS: opening an unsigned app

Khama isn't signed with an Apple Developer certificate yet, so macOS will warn you the first time:

1. Drag **Khama** into **Applications**, then try to open it once. macOS blocks it.
2. Open **System Settings → Privacy & Security**, scroll down, and click **Open Anyway** next to the Khama message.
3. Confirm with **Open**. You only need to do this once.

If macOS says the app "is damaged", run this once in Terminal. It removes the "downloaded from the internet" flag macOS put on Khama, and changes nothing else:

```bash
xattr -dr com.apple.quarantine /Applications/Khama.app
```

### Build from source

Requirements: [Node.js](https://nodejs.org) 22+, [Rust](https://rustup.rs) 1.88+, and the [Tauri prerequisites](https://tauri.app/start/prerequisites/) for your OS.
The toolchain is recent on purpose (TypeScript 6, Vite 8, React 19, Rust edition 2024); these minimums are the oldest versions CI builds with, and they are enforced: `engines` in `package.json`, `rust-version` in `Cargo.toml`, and `npm run dev` checks Node and missing packages first.
`@tauri-apps/api` and the Rust `tauri` crate are kept on the same minor version (`~2.12`) because the bridge between them must match.

```bash
npm ci
npm run fetch-binaries      # downloads yt-dlp, FFmpeg, Deno and verifies their SHA-256
npm run tauri dev           # run in development
npm run tauri build         # build an installer for your system
```

Run the Rust unit tests:

```bash
cargo test --manifest-path src-tauri/Cargo.toml
```

Installers for all three platforms are built automatically by GitHub Actions (`.github/workflows/build.yml`). A release is published by `npm run release` (see [docs/RELEASING.md](docs/RELEASING.md)); never push a tag by hand, because a tag publishes a real release that every installed copy is offered. Running the workflow manually from the **Actions** tab only builds the files as artifacts.

### How it works

```
React UI (src/)  ──invoke──▶  Rust (src-tauri/src/)  ──spawns──▶  yt-dlp ──▶ FFmpeg
      ▲                              │
      └──── "job-update" events ─────┘   (progress, done, error)
```

| File | Role |
|---|---|
| `src-tauri/src/download.rs` | Builds the yt-dlp command, parses progress lines, cancels, checks codecs with ffprobe, converts for editing, moves the finished file |
| `src-tauri/src/tools.rs` | Locates bundled tools. Copies yt-dlp to a writable folder so it can self-update |
| `src-tauri/src/errors.rs` | Maps raw yt-dlp errors to error codes |
| `src-tauri/src/settings.rs` | Settings and cookies storage (local JSON) |
| `src-tauri/src/history.rs` | Download history (local JSON) |
| `src-tauri/src/srt.rs` | Cuts subtitles to the downloaded part |
| `src-tauri/src/background.rs` | Tray icon, close-to-tray, clipboard watching, mini window |
| `src/i18n.ts` | English and Arabic dictionaries, including every error message |
| `src/components/` | UI components |
| `scripts/fetch-binaries.mjs` | Downloads and verifies the bundled tools per platform |

### Responsible use

Khama is for **public content you have the right to use**. It does not bypass DRM, paywalls or logins. You are responsible for respecting copyright and each site's terms.

### License

MIT, see [LICENSE](LICENSE). The bundled yt-dlp and FFmpeg executables are GPL-licensed separate programs. See [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).

### Mini mode

The **Mini** button in the top bar turns Khama into a small always-on-top window (420×640) that sits beside your editor: paste links and drop files without switching apps.

- **Kept**: the link field, the download button, the file and quality summary, the save folder, the Downloads list and the tab icons.
- **Hidden**: the app name, tab labels, descriptions, extra options, notices, the project picker and the guide button.
- Mini opens on Download; **Full** brings back the tab you were on.

<img src="docs/screenshots/compact-ready-en-light.png" alt="Khama mini mode" width="280">

---

<div dir="rtl">

## العربية

<div align="center">
<img src="docs/screenshots/download-ready-ar-dark.png" alt="واجهة خامة بالعربية" width="760">
</div>

**خامة** أداة تنزيل وسائط على سطح المكتب، مصمّمة لمحرّري الفيديو: الصق رابطًا، واختر الصيغة، فيصلك ملف جاهز للسحب مباشرة إلى Premiere أو DaVinci Resolve أو CapCut.

### التنزيل

- **الصق رابطًا ونزّله بأعلى جودة متاحة**، من يوتيوب وأكثر من ألف موقع يدعمها yt-dlp. إنستغرام وتيك توك وX تحتاج الكوكيز غالبًا، وتتعطّل أكثر حين تتغيّر.
- **نسخت رابطًا؟ تجده في مكانه**: حين تفتح خامة أو ترجع إليها، يُلصق الرابط المنسوخ وحده في حقل الرابط الفارغ، وبجانبه **إزالة** (الإعدادات: «ابحث عن رابط حين أرجع إلى خامة»). ولا يُلصق الرابط نفسه مرتين.
- **فيديو أو صوت**: MP4 / MOV، أو MP3 / AAC (M4A) / «M4A سريع» (صوت الموقع كما هو بدون تحويل) / WAV.
- **اختيار الجودة**: الأفضل، 4K، 1440p، 1080p، 720p، 480p. تُعطَّل الدقات غير المتوفرة بعد ظهور معاينة الرابط.
- **«جاهز للمونتاج»** (مفعّل افتراضيًا): الناتج دائمًا **H.264 + AAC بمعدل إطارات ثابت**. تختار خامة ترميز H.264 الأصلي حين يتوفر، ولا تحوّل إلا عند الضرورة (مثل 4K بترميز VP9 أو AV1).
- **شريط تقدّم وسرعة ووقت متبقٍّ** لكل تنزيل، مع زر **إلغاء**. لا يصل إلى مجلدك أي ملف ناقص.
- **مجلد حفظ** تختاره أنت، ويُحفظ اختيارك.
- **واجهة بالإنجليزية أو العربية** (RTL كاملة)، بمظهر داكن أو فاتح. رسائل الخطأ مفهومة، والتفاصيل التقنية متاحة بنقرة.
- **الكوكيز** (اختيارية): من متصفحك مباشرة، أو بلصق ملف `cookies.txt` أو استيراده واختيار المواقع التي تبقى. تفيد مع الفيديوهات المقيّدة بالعمر، أو حين يسأل يوتيوب «هل أنت روبوت؟». تُستعمل فقط حين يطلبها الموقع، والمحفوظة مشفّرة على Windows.
- **صفحة الخصوصية والأمان**: حذف مكان التصوير (GPS) من الفيديوهات المحوّلة، ومدة بقاء السجلّ، وما يُحفظ على جهازك، والمواقع التي اتصلت بها خامة، وأيّ الحمايات تعمل على جهازك، ومسح كل ذلك. وروابط الأجهزة في شبكتك ممنوعة ما لم تسمح بها، والبرنامج الذي يصل بدل فيديو يُحذف، ونسخة الإعدادات تقبل كلمة سر. وزر **خاص** بجانب زر التنزيل يُبقي التنزيل خارج السجلّ.
- **تنزيل جزء فقط**: حدّد البداية والنهاية، ويُنزَّل هذا الجزء وحده. القص دقيق بالإطار: الثواني القليلة حول كل قطع يُعاد ترميزها، فيأخذ وقتًا أطول قليلًا.
- **التنظيف بالذكاء الاصطناعي (إزالة الموسيقى أو الصوت البشري)**: أبقِ الكلام وحده (أو الموسيقى وحدها) لأي تنزيل أو ملف على جهازك. النموذج (حوالي 140MB) يُنزَّل مرة واحدة عند أول استخدام، ويعمل بدون إنترنت بعدها. و**إزالة الضجيج من الكلام** (RNNoise، نموذج 300KB) تزيل ضجيج الغرفة والطنين والهسهسة، بنحو دقيقة صوت في الثانية. و**الصوت الأساسي وحده** (KARA_2، نموذج 53MB) يُبقي المنشد الأساسي ويُسقط المرددين والأصوات الخلفية مع الموسيقى.
- **تحديث yt-dlp بنقرة واحدة**: المواقع تتغيّر كثيرًا، وهذا غالبًا هو الحل حين يبدأ التنزيل بالفشل.
- **الخصوصية**: لا تحليلات ولا تتبّع. تتصل خامة فقط بالمواقع التي تنزّل منها، وبـ GitHub (api.github.com) للبحث عن تحديثات خامة مرة عند كل فتح، وحين تضغط «تحديث yt-dlp». هذا الفحص يُري GitHub عنوان IP الخاص بك، ويمكنك إطفاؤه من الإعدادات ← حول، وفيها زر **ابحث الآن** للبحث بنفسك. ونسخة وُجدت أثناء تنزيل أو تحويل تُعرض حين ينتهي آخرها.
- **غير مدعوم**: الخدمات المحمية بـ DRM (نتفليكس وديزني+ وشاهد والدورات المدفوعة وصوت سبوتيفاي نفسه). روابط سبوتيفاي تُطابَق مع الأغنية نفسها على YouTube Music بدلًا من ذلك. وملفات Google Drive الكبيرة المشتركة قد تصطدم بحدّ Google «تجاوز حصة التنزيل».

### الريلز (جديد في 0.3.57)

تبويب خاص بين التنزيل والتحويل: الصق رابطًا (أو اختر فيديو أو أفلته)، واختر مدة الريل، واضغط **استخرج المقاطع**. تجد خامة المواضيع التي تصلح ريلًا، وتفتحها في استوديو الريلز، وتصدّرها بترجمة؛ ومع «صدّر باقة الريلز» يُصدَّر كل مقطع يصلح وحده حين ينتهي التحليل. الرابط لا يُنزَّل: تكفي ترجمته (أو صوته)، وتصدير مقطع ينزّل جزءه فقط. وأثناء التحليل يبقى الفيديو وتقدّمه أعلى التبويب، وحين ينتهي يُفتح الاستوديو وحده (إن كنت في تبويب الريلز)، ويبقى زر **افتح الاستوديو** هناك. وزر **مقاطع ريلز** بجانب زر التنزيل يرسل الرابط الملصوق إلى هنا، والمحوّل يدلّ على هذا التبويب لفيديو واحد (المواضيع لعدة ملفات تبقى في التحويل ← التحليل والاستخراج).

وقائمة العمليات تحت التنزيل والريلز والتحويل قائمة واحدة: كل تبويب يعرض عملياته أولًا، والأزرار فوقها تعرض **الكل** أو قسمًا آخر مع العدد.

### المحوّل

محوّل مدمج للملفات الموجودة على جهازك: اسحب الملفات، واختر **ماذا تريد أن تفعل** (لا الكودك)، وابدأ. الأحجام والسرعة وأي برنامج يقرأ كل صيغة: [docs/PRESETS.md](docs/PRESETS.md). يقبل أيضًا ‎.ts و‎.vob و‎.m2v و‎.ogv و‎.f4v و‎.3g2 و‎.wma و‎.mka و‎.ac3 و‎.caf و‎.mp2 و‎.amr (القائمة نفسها في الاختيار والسحب والمجلدات المراقَبة).

- **للمونتاج**: H.264 للمونتاج (يعيد الترميز دائمًا؛ يصلح تزامن فيديو الجوال)، وProRes بكل درجاته، وDNxHR (الأفضل لـ DaVinci Resolve المجاني)، وبروكسي خفيف.
- **للنشر**: يوتيوب، ريلز/تيك توك/شورتس (قص 9:16 تلقائي)، حجم صغير لواتساب، H.265، AV1، WebM، GIF.
- **صوت**: WAV وMP3 وAAC وFLAC وOpus، وإزالة الموسيقى أو الصوت بالذكاء الاصطناعي.
- **تحسين الصورة** (بدون نموذج): خفيف أو قوي أو توضيح فقط، مع معاينة «قبل وبعد» وتقدير مقيس للوقت.
- **أدوات**: تغيير الحاوية بدون إعادة ترميز، التقاط إطار، سلسلة صور، كشف المشاهد والشاشات السوداء والصمت ثم التقسيم عندها. **استخراج المواضيع**: يقسّم الكلام (من الترجمة، أو بتفريغه على الجهاز) إلى مواضيع بأوقاتها، ويصنّفها: «يصلح ريلًا»، و«يصلح بعد تقسيمه» (مع نقاط تقسيم عند الوقفات بعد جمل كاملة)، و«لا يصلح»، ويعرض مدة كل موضوع قبل حذف الصمت وبعده، ويصدّر ما تحدّده من مواضيع وأجزاء فيديو واحدًا أو ملفات منفصلة. لكل مقطع ملف SRT توقيته يبدأ من أوله ويُعاد حسابه بعد حذف الصمت، بحد أقصى لكلمات السطر ومدته؛ ووقت كل كلمة من ترجمة يوتيوب أو من whisper.cpp («موازنة الترجمة مع الصوت»). وكشف الصمت يعرض مستوى الكلام والضجيج والعتبة المختارة، وما يبقى قبل الكلام منفصل عمّا يبقى بعده. وموجود أيضًا في قائمة ⋯ لأي تنزيل مكتمل، وقبل التنزيل: زر **حلّل الفيديو** بجانب زر التنزيل يقرأ ترجمة الموقع (أو ينزّل الصوت وحده ويفرّغه)، وتصدير مقطع ينزّل جزءه فقط.
- **استوديو الريلز**: المواضيع المكتشفة تُفتح فوق الفيديو على تايم لاين مثل برامج المونتاج (المواضيع، والأجزاء، وموجة الصوت مع الصمت المكتشف والمحذوف، وأسطر الترجمة). لكل مقطع بدايته ونهايته وطوله ووقفاته وطوله بعد حذفها؛ اسحب حدّيه (يلتصقان بالوقفات وحدود الأسطر)، أو I/O عند رأس التشغيل، وشغّله بدون صمت مع ترجمة 4 كلمات على الصورة. وتبويب **نص الترجمة** يعرض كل أسطر المقطع لتعدّلها باليد (نقر مزدوج على سطر في التايم لاين يفتحه، وCtrl+Z يتراجع)، والتعديل يدخل ملف SRT ويبقى بعد إغلاق التطبيق مثل تعديلات الوقفات. و**الوقفات**: انقر وقفة في مسار الصوت لتبقيها كلها (K أو نقر مزدوج) أو اسحب حدّي الجزء المحذوف منها؛ وتبويب «الوقفات» يعرض وقفات المقطع، وكل تعديل يدخل التصدير ويبقى بعد إغلاق التطبيق (تحليل الملف نفسه مرة أخرى يرجعه). ومدة السطر **تلقائية** افتراضيًا: ينتهي السطر حين يسكت المتكلم، فلا يبقى على الشاشة أثناء الوقفة. و**باقة الريلز** بنقرة (أو وحدها حين ينتهي التحليل): كل مقطع يصلح ريلًا يُصدَّر وحده بدون صمت، H.264 للمونتاج (معدل إطارات ثابت)، مع SRT متزامن بعد القص، 4 كلمات في السطر افتراضيًا (أي عدد يُكتب أو بـ − و+)، وخيار **إزالة الموسيقى** (Voc_FT على المقطع وحده).
- **ابحث في الأدوات**: اكتب ما تريد («إزالة الموسيقى»، «سرعة»، «ترجمة») فوق الأقسام، فيُفتح القسم عليه. وفي النافذة العريضة صار المحوّل عمودين: الملفات والأدوات، ثم المعاينة والوصفة والعمليات.
- **خيارات**: قص، مقاس، قص لنسبة، معدل إطارات، سرعة، تدوير، إزالة التداخل، تقليل التشويش، HDR ← SDR، ملفات LUT، ترجمة مطبوعة (تدعم العربية)، شعار، تايم كود، توحيد مستوى الصوت، استبدال الصوت أو حذفه، ودمج عدة ملفات.
- **فحص ذكي** لكل ملف مع اقتراح الصيغة المناسبة، و**تسريع بكرت الشاشة**، وطابور وتقدير للحجم والوقت، و**مجلدات مراقَبة** تحوّل كل ملف جديد تلقائيًا.

### لمحرّر الفيديو (جديد في 0.2)

- **اسحب التنزيل المكتمل مباشرة إلى Premiere أو DaVinci Resolve أو CapCut**، من قائمة التنزيلات أو من السجلّ.
- **الترجمة بصيغة SRT** مقصوصة على الجزء الذي تنزّله، و**الصورة المصغّرة JPG** بأعلى دقة، و**ملف معلومات المصدر** (‎.txt) فيه الرابط وصاحب المحتوى والتواريخ لذكر المصدر.
- **عدة روابط مرة واحدة**: الصق قائمة كاملة فيُنزَّل كل رابط بالترتيب. و**مجلدات Google Drive** تُنزَّل ملفًا ملفًا بصيغتها الأصلية.
- **معاينة الفيديو أثناء القص**، مع زرّي «البداية من هنا / النهاية هنا».
- **لقطات ثابتة** كل 5 أو 10 ثوانٍ أو عند تغيّر المشهد (للوحات المراجع)، و**ملف تايم لاين XML** للمقاطع المنفصلة يفتح مرتّبًا في Premiere أو Resolve.
- **سجلّ تنزيلات** يبقى بعد إغلاق التطبيق، فيه بحث و«أظهر في المجلد» و«نزّله مرة أخرى».
- **مشاريع**: لكل مشروع مجلد حفظ وخيارات تنزيل، والتبديل بنقرة. و**قوالب لأسماء الملفات** (`{n}_{site}_{title}`…) ومجلد فرعي لكل موقع.
- **العمل في الخلفية** من شريط المهام، مع **إشعار** عند انتهاء التنزيل، و**اقتراح الروابط المنسوخة** تلقائيًا (اختياري).
- **حدّ للسرعة**، و**تنزيل مجدول** («ابدأ الساعة 2:00»)، و**نافذة مصغّرة** تبقى فوق برنامج المونتاج.

### الوضع المصغّر

زر **مصغّر** في الشريط العلوي يحوّل خامة إلى نافذة صغيرة (420×640) تبقى فوق برنامج المونتاج: تلصق الروابط وتسحب الملفات دون التنقّل بين البرامج.

- **يبقى**: حقل الرابط وزر التنزيل وملخص الملف والجودة ومجلد الحفظ وقائمة التنزيلات وأيقونات التبويبات.
- **يختفي**: اسم التطبيق ونصوص التبويبات والأوصاف والخيارات الإضافية والإشعارات ومنتقي المشروع وزر الدليل.
- يفتح على التنزيل، و«كامل» يعيدك للتبويب الذي كنت فيه.

<div align="center"><img src="docs/screenshots/compact-ready-ar-dark.png" alt="الوضع المصغّر" width="280"></div>

### التثبيت

نزّل ملف التثبيت المناسب لنظامك من صفحة [الإصدارات](../../releases) (الجدول في القسم الإنجليزي أعلاه). كل الأدوات التي تحتاجها خامة (yt-dlp وFFmpeg وDeno) مضمّنة داخلها، فلا داعي لتثبيت أي شيء آخر.

**الحد الأدنى للأنظمة**: Windows 10 (64 بت) أو 11، وmacOS 10.13 أو أحدث، وLinux 64 بت فيه WebKitGTK 4.1 (Ubuntu 22.04 وDebian 12 وFedora 36 أو أحدث)، وأندرويد 7 (arm64). ترسم خامة نافذتها بـ Microsoft Edge WebView2، وهو موجود في Windows 11 وWindows 10 المحدّث. إن لم يكن موجودًا ينزّله المثبّت من Microsoft (يحتاج الإنترنت مرة واحدة).

**الإزالة**: على Windows، فعّل «حذف بيانات التطبيق» في برنامج الإزالة ليحذف الإعدادات والسجلّ وyt-dlp المحدَّث ونموذج الذكاء الاصطناعي (نحو 140 MB) أيضًا. وعلى الأنظمة الأخرى احذف المجلدات المذكورة في [docs/DATA.md](docs/DATA.md).

**Linux**: ملف `.deb` لـ Ubuntu وDebian وMint، و`.rpm` لـ Fedora وopenSUSE. أما `.AppImage` فيعمل في أي توزيعة بدون تثبيت: اجعله قابلًا للتشغيل (`chmod +x`) ثم افتحه.

**أندرويد**: افتح ملف `Khama_x.y.z_android-arm64.apk` على الهاتف. سيطلب أندرويد مرة واحدة السماح بالتثبيت من المتصفح أو مدير الملفات («تثبيت التطبيقات غير المعروفة»)؛ اسمح ثم ثبّت. نسخة الهاتف تنزّل وتقص وتحوّل وتنظّف بالذكاء الاصطناعي (أبطأ من الكمبيوتر). على الكمبيوتر فقط: اختيار مجلد الحفظ (الملفات تذهب إلى `Download/Khama`)، وسحب الملفات للخارج، وشريط المهام، والمجلدات المراقَبة، والنافذة المصغّرة.

**الاستخدام المحمول**: تحفظ خامة إعداداتها وسجلّها في مجلد المستخدم (AppData على Windows وApplication Support على macOS) لا بجانب التطبيق، فلا تعمل كتطبيق محمول من ذاكرة USB.

**تحديث yt-dlp** (الإعدادات ← الأدوات) آمن ويأخذ ثوانٍ: يجلب الإصدار الرسمي من GitHub. افعله كلما بدأ التنزيل من موقع ما يفشل، أو مرة في الشهر تقريبًا.

#### macOS: فتح تطبيق غير موقّع

خامة ليست موقّعة بشهادة Apple بعد، لذلك سيحذّرك macOS في أول مرة:

1. اسحب **Khama** إلى مجلد **Applications**، ثم حاول فتحه مرة واحدة. سيمنعه النظام.
2. افتح **إعدادات النظام ← الخصوصية والأمان**، وانزل للأسفل، واضغط **افتح على أي حال** (Open Anyway) بجانب رسالة Khama.
3. أكّد بالضغط على **فتح**. تحتاج هذا مرة واحدة فقط.

إن قال macOS إن التطبيق «تالف»، شغّل هذا الأمر مرة واحدة في Terminal. هو يزيل علامة «نُزّل من الإنترنت» التي وضعها macOS على خامة، ولا يغيّر شيئًا آخر:

</div>

```bash
xattr -dr com.apple.quarantine /Applications/Khama.app
```

<div dir="rtl">

### البناء من الكود المصدري

المتطلبات: Node.js 22 أو أحدث، وRust 1.88 أو أحدث، و[متطلبات Tauri](https://tauri.app/start/prerequisites/) لنظامك. هذه أقدم نسخ يُبنى بها المشروع، ويفرضها `engines` و`rust-version`، و`npm run dev` يفحص نسخة Node والحزم الناقصة قبل التشغيل.

</div>

```bash
npm ci
npm run fetch-binaries      # ينزّل yt-dlp و FFmpeg و Deno ويتحقق من بصماتها
npm run tauri dev           # تشغيل للتطوير
npm run tauri build         # بناء ملف تثبيت لنظامك
```

<div dir="rtl">

ملفات التثبيت للأنظمة الثلاثة تُبنى تلقائيًا عبر GitHub Actions. الإصدار يُنشر بالأمر `npm run release` (التفاصيل في [docs/RELEASING.md](docs/RELEASING.md))، ولا يُرفع وسم يدويًا: الوسم ينشر إصدارًا حقيقيًا يُعرض على كل نسخة مثبّتة. تشغيل البناء يدويًا من تبويب **Actions** يبني الملفات فقط دون نشر.

### كيف تعمل؟

الواجهة (React) تطلب من المحرّك (Rust) بدء التنزيل. المحرّك يشغّل yt-dlp، ويقرأ أسطر التقدّم ويرسلها للواجهة كأحداث. بعد انتهاء التنزيل يفحص ffprobe الترميز، ويحوّله ffmpeg عند الحاجة، ثم يُنقل الملف إلى مجلدك. شرح كل ملف في جدول القسم الإنجليزي، والتعليقات داخل الكود مكتوبة بالعربية.

### الاستخدام المسؤول

خامة مخصّصة **للمحتوى العام الذي يحق لك استخدامه**. لا تتجاوز حماية DRM، ولا تتحايل على تسجيل الدخول أو المحتوى المدفوع. أنت مسؤول عن احترام حقوق النشر وشروط كل موقع.

### الرخصة

MIT، انظر [LICENSE](LICENSE). أداتا yt-dlp وFFmpeg المضمّنتان برنامجان مستقلان برخصة GPL، والتفاصيل في [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).

</div>
