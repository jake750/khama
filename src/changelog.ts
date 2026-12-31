/**
 * «ما الجديد» داخل التطبيق بلغة الواجهة (R3-U36)، بدل صفحة الإصدار على GitHub.
 * الأحدث أولًا. أضف سطورًا للإصدار القادم قبل `npm run release` (docs/RELEASING.md):
 * ما يلاحظه المستخدم بكلماته، لا أسماء الملفات ولا رموز المراجعة.
 */
export type ReleaseNotes = { version: string; en: string[]; ar: string[] };

export const CHANGELOG: ReleaseNotes[] = [
  {
    version: "0.3.81",
    en: [
      "New report in Settings → Privacy & security: which protections work on this device. Khama tries each one when you open it.",
      "On Windows and Linux, FFmpeg (the tool that opens videos) was updated. The new version fixes 144 security holes published this year.",
      "On Windows and Linux, yt-dlp and everything it starts can write only in Khama's work folders.",
      "A site that redirects to a device on your network is now refused too, with no effect on download speed.",
      "On Android, History, scheduled downloads and the list of contacted sites are no longer copied to Google's backup. To move them to a new phone (Android 12 or later), connect the two phones when setting it up.",
    ],
    ar: [
      "تقرير جديد في الإعدادات ← الخصوصية والأمان: أيّ الحمايات تعمل على هذا الجهاز. تجرّبها خامة واحدة واحدة حين تفتحه.",
      "على Windows وLinux حُدّثت أداة فتح الفيديو FFmpeg، والنسخة الجديدة تصلح 144 ثغرة نُشرت هذا العام.",
      "على Windows وLinux لا يكتب yt-dlp وما يشغّله إلا في مجلدات عمل خامة.",
      "موقع يحوّلك إلى جهاز في شبكتك يُرفض أيضًا، بدون أثر على سرعة التنزيل.",
      "على أندرويد لم يعد السجلّ والتنزيلات المجدولة وقائمة المواقع تُنسخ إلى نسخة Google الاحتياطية. لنقلها إلى هاتف جديد (أندرويد 12 أو أحدث) وصّل الهاتفين عند إعداده.",
    ],
  },
  {
    version: "0.3.80",
    en: [
      "Links that lead to a device on your own network (a router, a camera) are refused. You can allow them in Settings → Privacy & security.",
      "If a site sends a program in place of a video, Khama deletes it and tells you.",
      "Exporting settings and projects can be protected with a password.",
      "On Windows, History, scheduled downloads and the list of contacted sites are encrypted with your account.",
      "New list in Privacy & security: the sites Khama contacted in the last 30 days, how often and why.",
      "Saved cookies can be deleted by themselves after a time you choose.",
      "On Windows, the tool that opens videos (FFmpeg) runs isolated: a harmful video can't change your files or start another program.",
      "Khama checks that its tools are the ones it came with, and that a yt-dlp update is signed by its developers, before running them.",
      "Subtitle files with hidden direction marks in the time line no longer merge two lines into one.",
    ],
    ar: [
      "الروابط التي تؤدي إلى جهاز في شبكتك (الراوتر أو الكاميرا) لا تُفتح. ويمكنك السماح بها من الإعدادات ← الخصوصية والأمان.",
      "إن أرسل موقع برنامجًا بدل الفيديو حذفته خامة وأخبرتك.",
      "تصدير الإعدادات والمشاريع يمكن حمايته بكلمة سر.",
      "على Windows يُحفظ السجلّ والتنزيلات المجدولة وقائمة المواقع مشفّرة بحسابك.",
      "قائمة جديدة في الخصوصية والأمان: المواقع التي اتصلت بها خامة في آخر 30 يومًا، وعدد المرات والسبب.",
      "الكوكيز المحفوظة يمكن أن تُحذف وحدها بعد مدة تختارها.",
      "على Windows تعمل أداة فتح الفيديو (FFmpeg) معزولة: فيديو ضار لا يغيّر ملفاتك ولا يشغّل برنامجًا آخر.",
      "تتأكد خامة أن أدواتها هي التي جاءت معها، وأن تحديث yt-dlp موقّع من مطوّريه، قبل أن تشغّلها.",
      "ملفات الترجمة التي فيها علامات اتجاه خفية في سطر التوقيت لم تعد تدمج جملتين في واحدة.",
    ],
  },
  {
    version: "0.3.79",
    en: [
      "Converted videos no longer carry the place they were filmed (the GPS position phones write inside the file). The filming date is now kept, and you can turn this off.",
      "New «Private» button next to Download: the download stays out of History, notifications and the error log.",
      "Pasting a cookies file shows the sites in it, and only the ones you pick are saved. On Windows they are encrypted with your account.",
      "Your account is used only when a site asks for it. If signed-in downloads gave you higher quality on some site, turn this off in Settings → Cookies.",
      "A link sent by a web page or another app waits for your approval, with the site's name, before Khama contacts it.",
      "Phone: a list of links stays inside the screen with its remove buttons, and all the titles appear in seconds instead of one by one after a long wait (YouTube, Vimeo, Dailymotion, TikTok and SoundCloud).",
      "Phone: YouTube links are read about eight times faster (4 seconds instead of 32 in our test), so they rarely run out of time before the download starts.",
      "Phone: Khama now comes with a current yt-dlp, checked by its fingerprint. The old one inside the app was over a year old and missed some of a video's formats. Weekly updates can be turned on in Settings → Tools.",
      "New page in Settings: Privacy & security. How long History is kept, what is stored on your device, who Khama connects to, and a button that erases all your data.",
    ],
    ar: [
      "الفيديوهات المحوّلة لم تعد تحمل مكان تصويرها (موقع GPS الذي يكتبه الهاتف داخل الملف). وتاريخ التصوير صار يبقى بعد التحويل، ويمكنك إطفاء ذلك.",
      "زر «خاص» جديد بجانب زر التنزيل: التنزيل لا يظهر في السجلّ ولا في الإشعارات ولا في ملف الأخطاء.",
      "لصق ملف كوكيز يعرض المواقع التي فيه، ولا يُحفظ إلا ما تختاره منها. وعلى Windows تُحفظ مشفّرة بحسابك.",
      "حسابك يُستعمل فقط حين يطلبه الموقع. إن كان موقع يعطيك جودة أعلى وأنت مسجّل الدخول، فأطفئ ذلك من الإعدادات ← الكوكيز.",
      "رابط ترسله صفحة ويب أو تطبيق آخر ينتظر موافقتك، ومعه اسم الموقع، قبل أن تتصل به خامة.",
      "الهاتف: قائمة الروابط تبقى داخل الشاشة ومعها أزرار الحذف، وعناوينها كلها تظهر خلال ثوانٍ بدل انتظار طويل لكل رابط (يوتيوب وVimeo وDailymotion وتيك توك وSoundCloud).",
      "الهاتف: قراءة روابط يوتيوب أسرع نحو ثماني مرات (4 ثوانٍ بدل 32 في تجربتنا)، فيقلّ أن تنتهي المهلة قبل أن يبدأ التنزيل.",
      "الهاتف: خامة تأتي الآن بنسخة yt-dlp حديثة تُفحص بصمتها. القديمة داخل التطبيق كان عمرها أكثر من سنة، وكانت تفوّت بعض صيغ الفيديو. ويمكنك تفعيل التحديث الأسبوعي من الإعدادات ← الأدوات.",
      "صفحة جديدة في الإعدادات: الخصوصية والأمان. مدة بقاء السجلّ، وما يُحفظ على جهازك، وبمن تتصل خامة، وزر يمسح كل بياناتك.",
    ],
  },
  {
    version: "0.3.77",
    en: [
      "New audio format in Download: «Fast M4A». It takes the site's own M4A audio without converting, so long recordings are ready much sooner. The usual AAC (M4A) stays the default.",
      "Download, Convert, Reels and most of all a long History open faster, and moving between sections is quicker.",
      "The window responds sooner after the app opens.",
      "Converting to ProRes Proxy, LT, 422 and 422 HQ takes less than half the time.",
      "Settings no longer runs yt-dlp, FFmpeg and Deno every time you open it just to show their versions.",
    ],
    ar: [
      "صيغة صوت جديدة في التنزيل: «M4A سريع». تأخذ صوت M4A الموجود في الموقع بدون تحويل، فتجهز التسجيلات الطويلة أسرع بكثير. وتبقى AAC (M4A) المعتادة هي الافتراضية.",
      "التنزيل والتحويل والريلز تفتح أسرع، وأوضحها السجلّ الطويل، والتنقل بين الأقسام أسرع.",
      "النافذة تستجيب أبكر بعد فتح التطبيق.",
      "التحويل إلى ProRes بأنواعه Proxy وLT و422 و422 HQ يأخذ أقل من نصف الوقت.",
      "الإعدادات لم تعد تشغّل yt-dlp وFFmpeg وDeno في كل فتح لتعرض أرقام نسخها فقط.",
    ],
  },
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
