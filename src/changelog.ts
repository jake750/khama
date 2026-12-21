/**
 * «ما الجديد» داخل التطبيق بلغة الواجهة (R3-U36)، بدل صفحة الإصدار على GitHub.
 * الأحدث أولًا. أضف سطورًا للإصدار القادم قبل `npm run release` (docs/RELEASING.md):
 * ما يلاحظه المستخدم بكلماته، لا أسماء الملفات ولا رموز المراجعة.
 */
export type ReleaseNotes = { version: string; en: string[]; ar: string[] };

export const CHANGELOG: ReleaseNotes[] = [
  {
    version: "0.3.75",
    en: [
      "Pasting a link shows its title and picture in under a second (YouTube, Vimeo, Dailymotion, TikTok and SoundCloud), and you can choose options and press Download without waiting for the rest.",
      "Reading a link takes about 2 seconds less, and a download after the preview starts almost at once instead of reading the site again. Subtitles, picture and source info are fetched during the download.",
      "Analyzing a link in Reels works again. It was refused with «This file couldn't be read» since 0.3.73. It also reads the site once instead of up to three times.",
      "The studio is much lighter while playing, a copied link is noticed sooner, and the app starts with less work.",
    ],
    ar: [
      "لصق رابط يعرض عنوانه وصورته في أقل من ثانية (يوتيوب وVimeo وDailymotion وتيك توك وساوند كلاود)، ويمكنك اختيار الخيارات وضغط «تنزيل» بدون انتظار الباقي.",
      "قراءة الرابط أقصر بنحو ثانيتين، والتنزيل بعد المعاينة يبدأ فورًا تقريبًا بدل قراءة الموقع مرة ثانية. الترجمة والصورة ومعلومات المصدر تُجلب أثناء التنزيل.",
      "تحليل رابط في قسم الريلز يعمل من جديد. كان يُرفض برسالة «تعذّرت قراءة هذا الملف» منذ 0.3.73. وصار يقرأ الموقع مرة واحدة بدل ثلاث.",
      "الاستوديو أخف كثيرًا أثناء التشغيل، والرابط المنسوخ يُلاحظ أسرع، والتطبيق يفتح بعمل أقل.",
    ],
  },
  {
    version: "0.3.74",
    en: ["On the phone, the start and end times of a trim show in full in Convert. The last digits were cut off."],
    ar: ["على الهاتف، وقتا البداية والنهاية عند القص في المحوّل يظهران كاملين. كانت آخر الأرقام مقطوعة."],
  },
  {
    version: "0.3.73",
    en: [
      "Links are read better: links without https://, links wrapped by Google, Messenger or Outlook, and links with text glued to their end. The same video pasted twice becomes one, and «Already downloaded» knows that twitter.com is x.com.",
      "Channel links list the channel's videos, Shorts and live streams instead of an empty list. Scheduled streams are left out, 24-hour streams are marked «Live now» and not ticked, and Spotify artist and spotify.link links open their songs.",
      "Exact durations for WebM screen recordings and variable-bitrate AAC and MP3. Audio covers show as the thumbnail, files with several audio tracks say so, a file still being copied says it is incomplete, and ten more file types are accepted.",
      "Web pages with a single video and HLS links show length, qualities and sizes. «Ready for editing» no longer re-encodes a file because of its cover picture, and watch folders skip downloads that are still being merged.",
      "A pasted link is read at once, and the same link in Download then Reels is read only once. History opens faster, and the first before/after frames and size estimate in Convert appear right away.",
      "Trimming in Convert shows the file and works with I, O, Space and the arrow keys; trim times show tenths of a second. In the studio, undo brings back part edges after keeping a pause, and keys that change nothing no longer add undo steps.",
      "Quran pause marks are no longer counted as subtitle words, and overlapping clips are downloaded once when joined.",
      "Removing a single job card can be undone. Clearer messages when a link check fails, a links file is over 1 MB, notifications are blocked or the clipboard is busy. Deleting saved cookies and cancelling a Reels analysis ask first.",
      "History offers «Show everything» when nothing matches, studio export says how many clips were added, and keyboard focus and screen-reader labels are better in the tour, playlists and lists.",
      "Design: the studio caption line is centred as in the exported Reel, the page no longer shifts sideways when a scrollbar appears, the studio player fits short windows, and on the phone the theme cards fit one line and the Download button no longer covers content.",
      "Lighter: about 200 unused style rules are gone, a 186 KB logo image in every build is now 14 KB, folder watching sleeps when no folder is on, and progress bars use much less CPU in a long job list.",
      "Privacy and safety: items a password manager marks as private are never auto-pasted, and the «Link copied» notice shows only the site. Copied error reports hide passwords in links and your user folder, «Delete cookies» also removes leftover copies, and a settings backup never overwrites another file.",
    ],
    ar: [
      "الروابط تُقرأ أفضل: الروابط بدون https://، والروابط الملفوفة من جوجل وماسنجر وأوتلوك، والروابط الملتصق بآخرها نص. الفيديو الملصوق مرتين يصير رابطًا واحدًا، و«نُزّل من قبل» يعرف أن twitter.com هو x.com.",
      "روابط القنوات تعرض فيديوهات القناة والـShorts والبث بدل قائمة فارغة. البث المجدول لا يظهر، والبث المستمر 24 ساعة يُعلَّم «بث مباشر الآن» ولا يُحدَّد، وروابط الفنانين في سبوتيفاي وspotify.link تفتح أغانيها.",
      "مدة دقيقة لتسجيلات الشاشة بصيغة WebM ولملفات AAC وMP3 متغيرة المعدل. غلاف الملف الصوتي يظهر صورةً مصغرة، والملف ذو مسارات الصوت المتعددة يذكر ذلك، والملف الذي ما زال يُنسخ يقال إنه غير مكتمل، وعشر صيغ جديدة مقبولة.",
      "صفحات الويب ذات الفيديو الواحد وروابط HLS تعرض المدة والجودات والأحجام. «جاهز للتعديل» لم يعد يعيد ترميز الملف بسبب صورة غلافه، ومجلدات المراقبة تتجاهل التنزيلات التي لم يكتمل دمجها.",
      "الرابط الملصوق يُقرأ فورًا، والرابط نفسه في التنزيل ثم الريلز يُقرأ مرة واحدة. السجلّ يفتح أسرع، وأول معاينة قبل/بعد وأول تقدير للحجم في المحوّل يظهران فورًا.",
      "القص في المحوّل يعرض الملف ويعمل بـ I وO والمسافة والأسهم، وأوقات القص بأعشار الثانية. في الاستوديو: التراجع بعد إبقاء وقفة يرجع حدود الأجزاء، والمفاتيح التي لا تغيّر شيئًا لم تعد تضيف خطوات تراجع.",
      "علامات الوقف في الآيات لا تُحسب كلمات في الترجمة، والمقاطع المتداخلة تُنزَّل مرة واحدة حين تُدمج.",
      "يمكن التراجع عن إزالة بطاقة واحدة. رسائل أوضح حين يفشل فحص رابط، أو يتجاوز ملف الروابط 1 MB، أو تُحظر الإشعارات، أو تكون الحافظة مشغولة. حذف الكوكيز المحفوظة وإلغاء تحليل الريلز يطلبان تأكيدًا.",
      "السجلّ يعرض «اعرض الكل» حين لا تطابق النتائج، والتصدير من الاستوديو يقول كم مقطعًا أُضيف، والتنقل بلوحة المفاتيح وقارئ الشاشة أفضل في الجولة وقوائم التشغيل والقوائم.",
      "التصميم: سطر الترجمة في الاستوديو في الوسط كما في الريل المصدَّر، والصفحة لا تقفز جانبًا حين يظهر شريط التمرير، ومشغّل الاستوديو يناسب النوافذ القصيرة، وعلى الهاتف بطاقات المظهر في سطر واحد وزر التنزيل لا يغطي ما تحته.",
      "أخف: حُذفت نحو 200 قاعدة تنسيق لا أثر لها، وصورة الشعار في كل نسخة صارت 14 KB بدل 186، والمراقبة تنام حين لا يوجد مجلد مفعّل، وأشرطة التقدم أخف كثيرًا على المعالج في قائمة عمليات طويلة.",
      "الخصوصية والأمان: ما يعلّمه مدير كلمات السر خاصًا لا يُلصق تلقائيًا أبدًا، وإشعار «رابط منسوخ» يذكر الموقع فقط. «انسخ للتقرير» يخفي كلمات السر في الروابط ومجلد المستخدم، و«احذف الكوكيز» يحذف النسخ المتبقية، والنسخة الاحتياطية للإعدادات لا تُكتب فوق ملف آخر.",
    ],
  },
  {
    version: "0.3.72",
    en: [
      "Videos found on ordinary web pages can be trimmed: their length is now read from the file itself, and the trim panel shows a preview.",
      "A page that shows the same video twice lists it once.",
    ],
    ar: [
      "فيديوهات الصفحات العادية أصبحت قابلة للقص: مدتها تُقرأ الآن من الملف نفسه، ولوحة القص تعرض معاينة.",
      "الصفحة التي تعرض الفيديو نفسه مرتين يظهر فيها مرة واحدة.",
    ],
  },
  {
    version: "0.3.71",
    en: [
      "The Reels project panel says which stage the analysis is in: reading captions, extracting the audio, transcribing or finding topics.",
      "Transcription picks the language from speech across the whole file, so noise or a music intro no longer makes it write another language.",
      "Music removal uses the graphics card when it is turned on (a 48 s WMV took 5 s instead of 14), keeps the source's sample rate for audio-only output, and can retry its AI files without restarting the app.",
      "Clip parts stretched past the longest Reel no longer show as Reels in the studio, and the job card counts clips with your edited edges.",
      "Long Reel names are shortened to fit Windows, and EDL exports with many markers split correctly.",
      "In the studio, Home and End on a clip edge move that edge, and , and . step by the video's real frame rate.",
    ],
    ar: [
      "لوحة مشروع الريلز تذكر مرحلة التحليل الجارية: قراءة الترجمة، أو استخراج الصوت، أو التفريغ، أو البحث عن المواضيع.",
      "التفريغ يختار اللغة من الكلام في أنحاء الملف، فلم يعد الضجيج أو مقدمة الموسيقى يجعلانه يكتب بلغة أخرى.",
      "إزالة الموسيقى تستعمل كرت الشاشة حين يكون مفعّلًا (ملف WMV مدته 48 ث أخذ 5 ث بدل 14)، وتحافظ على معدل عيّنات الأصل في الصوت وحده، وتعيد محاولة ملفات الذكاء الاصطناعي دون إعادة تشغيل التطبيق.",
      "أجزاء المقاطع التي مُدّت فوق أطول ريل لم تعد تظهر ريلًا في الاستوديو، وبطاقة المهمة تعدّ المقاطع بحدودك المعدّلة.",
      "أسماء الريلز الطويلة تُقصَّر لتناسب Windows، وملفات EDL ذات العلامات الكثيرة تُقسم صحيحًا.",
      "في الاستوديو: Home وEnd على حد المقطع يحرّكان ذلك الحد، والمفتاحان , و. يتنقلان بمعدل إطارات الفيديو الحقيقي.",
    ],
  },
  {
    version: "0.3.70",
    en: [
      "Reels with the music removed keep their last frame, and TS clips with the music removed no longer start their picture late.",
      "WMV files and trimmed WebM clips now export instead of failing at the last step, and a free-space check runs before a package export.",
      "Subtitle lines no longer appear a second before their first word is said, and whisper's repeated lines in noisy parts are dropped.",
      "Topic titles drop more set phrases and dialect filler, and show word pairs such as «أبو بكر» together.",
      "Silence detection hears long recordings with little speech, and filters out low hum before measuring. A silence level you set by hand earlier may need a small adjustment, as stereo files now read about 3 dB louder.",
      "Moving a clip's edges re-judges whether it fits a Reel, everywhere: the list, the studio and the package.",
      "In the studio: listen to the part of a pause that will be removed, step frame by frame with , and ., Home and End jump to the clip's edges, and edges snap to word boundaries.",
      "Exports for editing split EDL files over 999 events and handle network paths and timecodes past midnight.",
      "More screen-reader and keyboard fixes in the Reels tab and the studio.",
    ],
    ar: [
      "الريلز التي أُزيلت موسيقاها تحتفظ بآخر إطار، ومقاطع TS التي أُزيلت موسيقاها لم تعد تبدأ صورتها متأخرة.",
      "ملفات WMV ومقاطع WebM المقصوصة تُصدَّر الآن بدل أن تفشل في آخر خطوة، ويُفحص المكان الفارغ قبل تصدير الباقة.",
      "أسطر الترجمة لم تعد تظهر قبل نطق أول كلماتها بثانية، والأسطر التي يكررها whisper في المقاطع المزعجة تُحذف.",
      "عناوين المواضيع تحذف عبارات ثابتة وحشوًا عاميًا أكثر، وتعرض الكلمتين المتلازمتين مثل «أبو بكر» معًا.",
      "كشف الصمت يجد الوقفات في التسجيلات الطويلة قليلة الكلام، ويحذف الطنين المنخفض قبل القياس. مستوى الصمت الذي ضبطته يدويًا قد يحتاج تعديلًا بسيطًا، لأن الملفات الستيريو صارت تُقرأ أعلى بنحو 3 dB.",
      "تحريك حدود المقطع يعيد الحكم على صلاحيته للريل في كل مكان: القائمة والاستوديو والباقة.",
      "في الاستوديو: اسمع الجزء الذي سيُحذف من الوقفة، وتنقّل إطارًا إطارًا بـ , و.، وHome وEnd إلى حدّي المقطع، والحدود تلتصق بحدود الكلمات.",
      "التصدير للمونتاج يقسم ملفات EDL التي تتجاوز 999 حدثًا، ويقبل مسارات الشبكة والتايم كود بعد منتصف الليل.",
      "إصلاحات أخرى لقارئ الشاشة ولوحة المفاتيح في تبويب الريلز والاستوديو.",
    ],
  },
  {
    version: "0.3.69",
    en: [
      "Reels clips and trims start on a real frame of the video, so sound, picture and subtitles stay together, and clips with the music removed line up with the picture.",
      "Very long lectures with many cuts export instead of failing, and an export with nothing left to keep, or from a file with no sound, gives a clear message.",
      "Subtitle words are timed closer to the speech: captions are matched to what is heard, sound notes such as [Music] are dropped, and words no longer overlap.",
      "Topic titles skip greetings, filler words and attached letters, and topic edges move to a measured pause in the speech.",
      "Silence detection copes better with digital silence and short clicks, and a stuck analysis can be cancelled or stops by itself.",
      "In the studio, Undo and Redo also cover dragging clip edges and In/Out marks, the subtitle list follows playback, and reopening the studio on the same file brings back the clip, tab and zoom you left.",
      "The studio stays fast on long lectures, its shortcuts work with an Arabic keyboard, and edits made just before closing the app are kept.",
      "The Reels tab takes a pasted file path, a video opened from a playlist and Ctrl+V anywhere on the tab, and warns before analysing a live stream, a file with no sound or a video shorter than a Reel.",
      "The Reels project panel has Cancel and Retry and shows the time left, and changing the Reel length re-sorts the topics without a new analysis.",
      "Subtitle files in UTF-16 open correctly, Arabic lines keep their direction in video players, and timelines exported for editing keep subtitles on the right frames.",
      "Many screen-reader, keyboard, narrow-window and wording fixes in the Reels tab and the studio.",
    ],
    ar: [
      "مقاطع الريلز والقصّ تبدأ على إطار حقيقي من الفيديو، فيبقى الصوت والصورة والترجمة معًا، والمقاطع التي أُزيلت موسيقاها تطابق الصورة.",
      "المحاضرات الطويلة جدًا ذات القصّات الكثيرة تُصدَّر بدل أن تفشل، والتصدير الذي لا يبقى منه شيء أو من ملف بلا صوت يعطي رسالة واضحة.",
      "كلمات الترجمة أقرب إلى وقت نطقها: النص يُطابَق على المسموع، وأوصاف الصوت مثل [موسيقى] تُحذف، والكلمات لم تعد تتداخل.",
      "عناوين المواضيع تتخطى عبارات التحية والحشو والحروف الملتصقة، وحدود المواضيع تنتقل إلى وقفة مقيسة في الكلام.",
      "كشف الصمت أدق مع الصمت الرقمي والطقطقات القصيرة، والتحليل العالق يُلغى أو يتوقف وحده.",
      "في الاستوديو: التراجع والإعادة يشملان سحب حدود المقاطع وعلامتي البداية والنهاية، وقائمة الترجمة تتبع التشغيل، وإعادة فتح الاستوديو على الملف نفسه ترجع المقطع والتبويب والتكبير كما تركتها.",
      "الاستوديو سريع مع المحاضرات الطويلة، واختصاراته تعمل بلوحة المفاتيح العربية، والتعديلات التي تسبق إغلاق التطبيق مباشرة تُحفظ.",
      "تبويب الريلز يقبل مسار ملف ملصوقًا، وفيديو مفتوحًا من قائمة تشغيل، وCtrl+V في أي مكان من التبويب، وينبّه قبل تحليل بث مباشر أو ملف بلا صوت أو فيديو أقصر من الريل.",
      "لوحة مشروع الريلز فيها «إلغاء» و«إعادة المحاولة» والوقت المتبقي، وتغيير طول الريل يعيد ترتيب المواضيع بلا تحليل جديد.",
      "ملفات الترجمة بترميز UTF-16 تُفتح سليمة، والأسطر العربية تحافظ على اتجاهها في مشغلات الفيديو، والتايم لاين المصدَّر للمونتاج يُبقي الترجمة على إطاراتها.",
      "إصلاحات كثيرة لقارئ الشاشة ولوحة المفاتيح والنافذة الضيقة والنصوص في تبويب الريلز والاستوديو.",
    ],
  },
  {
    version: "0.3.68",
    en: ["Topic titles in the Reels list and in the studio show in full instead of stopping after a word or two."],
    ar: ["عناوين المواضيع في قائمة الريلز وفي الاستوديو تظهر كاملة بدل أن تتوقف بعد كلمة أو اثنتين."],
  },
  {
    version: "0.3.67",
    en: [
      "The studio marks subtitle lines that go by faster than 20 characters per second, too fast for most viewers to read, and counts them above the list.",
      "A long clip name no longer pushes the studio's side panel sideways.",
    ],
    ar: [
      "الاستوديو يعلّم أسطر الترجمة التي تمر أسرع من 20 حرفًا في الثانية، وهي أسرع من قدرة أغلب المشاهدين على القراءة، ويعدّها فوق القائمة.",
      "اسم المقطع الطويل لم يعد يزيح اللوحة الجانبية في الاستوديو.",
    ],
  },
  {
    version: "0.3.66",
    en: [
      "Removing silences or parts of a video stays in sync however many cuts there are (each cut used to shift the sound a little).",
      "Trimming a phone or camera TS/MTS file keeps the picture moving from the first second.",
      "Trimmed videos with burned subtitles or a timecode keep sound and picture together, and speeding a video up no longer puts the picture behind.",
      "The Vertical format now crops to 9:16.",
      "Double-clicking Export starts each clip once, and Retry after Cancel keeps the clip's cut, subtitles and name.",
      "Closing the window asks first when downloads are scheduled, and auto-paste ignores router and local-network links.",
      "Importing a settings file keeps your cookie choice, a subtitle file next to a conversion never replaces an older one, and Undo after removing a project or watch folder keeps your other changes.",
      "“Copy for report” hides your user folder and private link keys.",
      "Studio keyboard, trimming and shortcut fixes.",
    ],
    ar: [
      "حذف الفراغات أو أجزاء من فيديو يبقى متزامنًا مهما كثرت المقاطع المحذوفة (كان كل حذف يزيح الصوت قليلًا).",
      "قص ملف TS/MTS من الهاتف أو الكاميرا يُبقي الصورة متحركة من أول ثانية.",
      "الفيديو المقصوص مع ترجمة محروقة أو تايم كود يُبقي الصوت والصورة معًا، وتسريع الفيديو لم يعد يؤخّر الصورة.",
      "صيغة «عمودي» تقتص الآن إلى 9:16.",
      "النقر المزدوج على «تصدير» يبدأ كل مقطع مرة واحدة، و«إعادة المحاولة» بعد الإلغاء تُبقي قص المقطع وترجمته واسمه.",
      "إغلاق النافذة يسأل أولًا إن كانت هناك تنزيلات مجدولة، واللصق التلقائي يتجاهل روابط الراوتر والشبكة المحلية.",
      "استيراد ملف إعدادات يُبقي اختيارك للكوكيز، وملف الترجمة بجانب التحويل لا يحل محل ملف أقدم، و«تراجع» بعد حذف مشروع أو مجلد مراقبة يُبقي تعديلاتك الأخرى.",
      "«انسخ للتقرير» يخفي مجلد المستخدم ومفاتيح الروابط الخاصة.",
      "تصحيحات في لوحة مفاتيح الاستوديو والقص والاختصارات.",
    ],
  },
  {
    version: "0.3.65",
    en: [
      "Cutting parts out of a video keeps sound and picture in sync (the picture ran early on phone recordings).",
      "Downloading a long part of a video no longer stops after 15 minutes, and shows its real progress.",
      "“Processing” now shows while a download is merged or turned into MP3.",
      "“Sync the subtitles to the audio” on a link times the site's captions to the speech, and Cancel stops a link analysis right away.",
      "Links copied from chats with hidden direction marks work, and scene markers on camera TS/MTS files are no longer late.",
      "The update window waits until you stop typing, and choosing “Later” never installs by itself afterwards.",
      "Waiting cards show their real place in their own queue; History finds conversions by the format name shown.",
      "Picking a second subtitle language keeps the first, and Opus exports of 5.1 audio work.",
      "Wording, phone layout, keyboard and screen-reader fixes.",
    ],
    ar: [
      "حذف أجزاء من فيديو يُبقي الصوت والصورة متزامنين (كانت الصورة تسبق الصوت في تسجيلات الهاتف).",
      "تنزيل جزء طويل من فيديو لا يتوقف بعد 15 دقيقة، ويُظهر تقدّمه الحقيقي.",
      "«معالجة» تظهر الآن أثناء دمج التنزيل أو تحويله إلى MP3.",
      "«موازنة الترجمة مع الصوت» على رابط تضبط ترجمة الموقع على الكلام، و«إلغاء» يوقف تحليل الرابط فورًا.",
      "الروابط المنسوخة من المحادثات بعلامات اتجاه مخفية تعمل، وعلامات المشاهد في ملفات الكاميرا TS/MTS لم تعد متأخرة.",
      "نافذة التحديث تنتظر حتى تنتهي من الكتابة، واختيار «لاحقًا» لا يثبّت شيئًا وحده بعدها.",
      "البطاقة المنتظرة تُظهر مكانها الحقيقي في طابورها، والسجل يجد التحويلات باسم الصيغة الظاهر عليها.",
      "اختيار لغة ترجمة ثانية يُبقي الأولى، وتصدير Opus لصوت 5.1 يعمل.",
      "تصحيحات في النصوص وفي شكل الهاتف ولوحة المفاتيح وقارئ الشاشة.",
    ],
  },
  {
    version: "0.3.64",
    en: [
      "Enter after pasting a new link downloads that link, not the previous one.",
      "Link previews use your cookies, so private posts preview like they download.",
      "Retrying a download split into clips keeps the clips that were already done.",
      "A history or settings file that was locked at startup is kept, not replaced.",
      "Undo after importing settings, and only one preview plays at a time.",
    ],
    ar: [
      "Enter بعد لصق رابط جديد تنزّل هذا الرابط لا الذي قبله.",
      "معاينة الرابط تستعمل الكوكيز، فالمنشور الخاص يُعاين كما يُنزَّل.",
      "إعادة تنزيل مقطّع إلى مقاطع تُبقي ما اكتمل منها.",
      "ملف السجلّ أو الإعدادات المقفل عند الفتح يُحفظ ولا يُستبدل.",
      "«تراجع» بعد استيراد الإعدادات، ومعاينة واحدة تعمل في كل مرة.",
    ],
  },
  {
    version: "0.3.62",
    en: [
      "The Reels tab shows your analysis as a project, and the studio opens by itself when it ends.",
      "“Check now” and the automatic update check are in Settings → About.",
    ],
    ar: ["تبويب الريلز يعرض التحليل كمشروع، والاستوديو يُفتح وحده حين ينتهي.", "«ابحث الآن» والبحث التلقائي عن تحديثات في الإعدادات ← حول."],
  },
  {
    version: "0.3.58",
    en: [
      "Reels has its own tab: paste a link or pick a video, then open the topics in the studio.",
      "A link you copied is pasted into the empty field when you open Khama.",
      "One job list for everything, with buttons to show one section.",
      "Search for any tool in Convert.",
    ],
    ar: [
      "للريلز تبويب خاص: الصق رابطًا أو اختر فيديو، ثم افتح المواضيع في الاستوديو.",
      "الرابط الذي نسخته يُلصق في الحقل الفارغ حين تفتح خامة.",
      "قائمة عمليات واحدة لكل شيء، وأزرار تعرض قسمًا واحدًا.",
      "ابحث عن أي أداة في التحويل.",
    ],
  },
  {
    version: "0.3.56",
    en: [
      "Reels studio: edit subtitle text and single pauses; your edits stay after you close Khama.",
      "Subtitle lines end when the speaker stops (Auto length).",
    ],
    ar: [
      "استوديو الريلز: عدّل نص الترجمة ووقفة بعينها، وتبقى تعديلاتك بعد إغلاق خامة.",
      "سطر الترجمة ينتهي حين يسكت المتكلم (الطول التلقائي).",
    ],
  },
  {
    version: "0.3.52",
    en: [
      "Reels studio: a timeline over the video with topics, parts, the waveform and subtitle lines; drag the edges.",
      "Reels package in one click: every fitting clip as its own file, without silences, with synced subtitles.",
    ],
    ar: [
      "استوديو الريلز: تايم لاين فوق الفيديو بالمواضيع والأجزاء وموجة الصوت وأسطر الترجمة، وحرّك الحدود بالسحب.",
      "باقة الريلز بنقرة: كل مقطع يصلح في ملف وحده، بدون صمت، مع ترجمة متزامنة.",
    ],
  },
  {
    version: "0.3.51",
    en: ["One name for splitting voice and music, everywhere it appears."],
    ar: ["كلمة واحدة لكل شيء: «المظهر»، و«بدون»، و«فصل الصوت عن الموسيقى» أينما ظهرت."],
  },
  {
    version: "0.3.50",
    en: ["Long download lists: the window stays light while downloads run, even with hundreds of cards."],
    ar: ["قوائم التنزيل الطويلة: النافذة تبقى خفيفة أثناء التنزيل ولو كانت فيها مئات البطاقات."],
  },
  {
    version: "0.3.49",
    en: [
      "The silence preview keeps skipping silences while other downloads run.",
      "Long lectures: topics no longer freeze the window, and matching subtitles to speech uses far less memory.",
      "Smoother with many downloads at once, and waiting cards stay still until their turn.",
      "Trim shortcuts act on the clip you touched last, not on every clip.",
      "Switched-off toggles are visible in the light theme, and keyboard focus is clear everywhere.",
      "Screen readers announce notifications, the chosen value of a menu, and which item a button removes.",
      "Selecting text inside a window and releasing outside no longer closes it.",
      "Arabic wording corrected, one name per thing, and file names, sizes and dates read in the right order.",
    ],
    ar: [
      "معاينة «بعد حذف الصمت» تظل تقفز فوق الصمت وبقية التنزيلات تعمل.",
      "المحاضرات الطويلة: المواضيع لا تجمّد النافذة، ومطابقة الترجمة مع الكلام بذاكرة أقل بكثير.",
      "أسلس مع تنزيلات كثيرة معًا، والبطاقة المنتظرة ساكنة حتى يأتي دورها.",
      "اختصارات القص للمقطع الذي لمسته آخر مرة، لا لكل المقاطع.",
      "المفتاح المطفأ ظاهر في المظهر الفاتح، ومكان التركيز بلوحة المفاتيح واضح في كل مكان.",
      "قارئ الشاشة يعلن التنبيهات، والقيمة المختارة في القائمة، وأي عنصر يحذفه الزر.",
      "تحديد نص داخل نافذة ثم رفع الزر خارجها لا يغلقها.",
      "تصحيح النصوص العربية، واسم واحد لكل شيء، وأسماء الملفات والأحجام والتواريخ بترتيبها الصحيح.",
    ],
  },
  {
    version: "0.3.48",
    en: [
      "Export a timeline or markers for Premiere and DaVinci Resolve from silence removal, topics and scene detection, with no conversion.",
      "Watch and adjust topics before exporting: ▶ on each topic, nudge its start and end, and a title that becomes the file name.",
      "Analysing the same file again is instant: the transcript and silences are remembered.",
      "Unfinished work comes back after a restart, and so does the converter's file list.",
      "Add a whole folder to the converter, and burn each video's own subtitles in a batch.",
      "A link you downloaded before says when, and in which format.",
      "Editing shortcuts in the trim bar: Space/K, I/O, J/L and the arrow keys.",
      "Use your browser's cookies in one click from the error message, then it tries again.",
      "One notification when a batch ends, the Convert button stays in view, and theme preview cards.",
      "Downloads try again on their own after a dropped connection, get past more sites that refuse, and no longer arrive with silent gaps.",
      "With weekly yt-dlp checks on, a site that stops working updates yt-dlp and retries that download.",
      "Voice and music apart in one pass: a video with two audio tracks, or two WAV files.",
      "HDR videos no longer look washed out, a second microphone track is kept, and edit-ready files use your graphics card.",
      "Quick conversions no longer wait behind a long ProRes job, and the speed limit is shared by all downloads.",
    ],
    ar: [
      "«صدّر تايم لاين» و«صدّر العلامات» لـ Premiere وDaVinci Resolve من حذف الصمت والمواضيع والمشاهد، بدون تحويل.",
      "المواضيع تُشاهَد وتُضبط قبل التصدير: ▶ لكل موضوع، وتقديم البداية والنهاية وتأخيرهما، وعنوان يصير اسم الملف.",
      "تحليل الملف نفسه مرة ثانية فوري: النص والصمت محفوظان.",
      "ما لم يكتمل يعود بعد إعادة التشغيل، ومعه قائمة ملفات المحوّل.",
      "زر «مجلد» في المحوّل، وحرق ترجمة كل فيديو باسمه في الدفعة.",
      "رابط نزّلته من قبل يقول متى وبأي صيغة.",
      "اختصارات المونتاج في شريط القص: المسافة/K، وI/O، وJ/L، والأسهم.",
      "كوكيز متصفحك بنقرة من رسالة الخطأ، ثم يعيد المحاولة.",
      "إشعار واحد في آخر الدفعة، وزر «حوّل» يبقى ظاهرًا، والمظهر ببطاقات معاينة.",
      "التنزيل يعيد المحاولة وحده بعد انقطاع الاتصال، ويتجاوز مواقع أكثر كانت ترفض، ولا يصل بفجوات صامتة.",
      "مع «افحص تحديثات yt-dlp أسبوعيًا»، الموقع الذي يتعطّل يحدّث yt-dlp ويعيد ذلك التنزيل.",
      "فصل الصوت عن الموسيقى من مرور واحد: فيديو بمسارين صوتيين، أو ملفّا WAV.",
      "فيديو HDR لم يعد باهتًا، ومسار الميكروفون الثاني يبقى، و«جاهز للمونتاج» يستعمل كرت الشاشة.",
      "التحويلات الخفيفة لا تنتظر خلف ترميز ProRes طويل، وحدّ السرعة صار لكل التنزيلات معًا.",
    ],
  },
];

/** -1 أو 0 أو 1 بمقارنة أرقام النسخة (0.3.10 بعد 0.3.9) */
export function compareVersions(a: string, b: string): number {
  const pa = a.split(".").map(Number);
  const pb = b.split(".").map(Number);
  for (let i = 0; i < Math.max(pa.length, pb.length); i++) {
    const d = (pa[i] ?? 0) - (pb[i] ?? 0);
    if (d) return Math.sign(d);
  }
  return 0;
}

/** ما صدر بعد النسخة السابقة حتى الحالية (قفزة عدة إصدارات تجمعها كلها)، الأحدث أولًا */
export function notesSince(prev: string, current: string, list: ReleaseNotes[] = CHANGELOG): ReleaseNotes[] {
  return list.filter((n) => compareVersions(n.version, prev) > 0 && compareVersions(n.version, current) <= 0);
}
