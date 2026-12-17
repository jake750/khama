import { describe, expect, it } from "vitest";
import { dictionaries } from "./i18n";
import {
  mediaKey,
  chapterStarts,
  timeTicks,
  extractUrls,
  isPublicUrl,
  formatBytes,
  ltrRun,
  formatDuration,
  formatEta,
  formatTimecode,
  isHttpUrl,
  parseTime,
  youtubeChapters,
} from "./format";

describe("formatTimecode", () => {
  it("يعرض أجزاء الثانية", () => {
    expect(formatTimecode(75.5)).toBe("1:15.5");
    expect(formatTimecode(75)).toBe("1:15");
  });
  it("لا يُنتج .10 عند التقريب إلى الثانية التالية (T-2)", () => {
    expect(formatTimecode(59.96)).toBe("1:00");
    expect(formatTimecode(12.98)).toBe("0:13");
  });
  it("لا يقبل القيم السالبة", () => {
    expect(formatTimecode(-3)).toBe("0:00");
  });
});

describe("formatDuration", () => {
  it("دقائق وساعات", () => {
    expect(formatDuration(75)).toBe("1:15");
    expect(formatDuration(3725)).toBe("1:02:05");
    expect(formatDuration(null)).toBe("");
  });
});

describe("frame timecode (U-16)", () => {
  it("formats HH:MM:SS:FF when fps is known", () => {
    expect(formatTimecode(75.5, 24)).toBe("00:01:15:12");
    expect(formatTimecode(3661, 25)).toBe("01:01:01:00");
    expect(formatTimecode(1.999, 30)).toBe("00:00:02:00");
  });
  it("parses HH:MM:SS:FF and rejects frames past the rate", () => {
    expect(parseTime("00:01:15:12", 24)).toBe(75.5);
    expect(parseTime("١:١٥٫٥")).toBe(75.5);
    expect(parseTime("00:00:01:25", 25)).toBeNull();
    expect(parseTime("00:00:01:12")).toBeNull();
    expect(parseTime("1:15", 24)).toBe(75);
  });
});

describe("parseTime", () => {
  it("الصيغ الصالحة", () => {
    expect(parseTime("75")).toBe(75);
    expect(parseTime("1:15")).toBe(75);
    expect(parseTime("1:02:05")).toBe(3725);
    expect(parseTime("1:15.5")).toBe(75.5);
    expect(parseTime("١:١٥")).toBe(75);
    expect(parseTime("۱:۱۵")).toBe(75);
  });
  it("يرفض الدقائق والثواني فوق 59 (T-71)", () => {
    expect(parseTime("1:99")).toBeNull();
    expect(parseTime("1:60:00")).toBeNull();
  });
  it("يرفض الكسر في غير الجزء الأخير", () => {
    expect(parseTime("1.5:10")).toBeNull();
  });
  it("يرفض النص الفارغ وغير الصالح", () => {
    expect(parseTime("")).toBeNull();
    expect(parseTime("abc")).toBeNull();
    expect(parseTime("1::2")).toBeNull();
  });
});

describe("extractUrls", () => {
  it("يحذف علامات الترقيم في آخر الرابط (T-50)", () => {
    expect(extractUrls("شوف https://youtu.be/abc.")).toEqual(["https://youtu.be/abc"]);
    expect(extractUrls("(https://youtu.be/abc)")).toEqual(["https://youtu.be/abc"]);
    expect(extractUrls("https://a.com/x، https://b.com/y؟")).toEqual(["https://a.com/x", "https://b.com/y"]);
    // علامات الاتجاه من محادثة عربية، ونص ملتصق بعد فاصلة عربية
    expect(extractUrls("https://youtu.be/abc‏")).toEqual(["https://youtu.be/abc"]);
    expect(extractUrls("⁧https://youtu.be/abc⁩ شوفه")).toEqual(["https://youtu.be/abc"]);
    expect(extractUrls("https://youtu.be/abc،وشاركه")).toEqual(["https://youtu.be/abc"]);
  });
  it("tells internet links from local-network ones (auto-paste)", () => {
    for (const u of ["https://youtu.be/abc", "https://8.8.8.8/v", "https://www.instagram.com/reel/x/", "https://[2001:db8::1]/"])
      expect(isPublicUrl(u), u).toBe(true);
    for (const u of [
      "http://192.168.1.1/goform/reboot",
      "http://10.0.0.5/",
      "http://172.20.1.1/",
      "http://127.0.0.1:8080/",
      "http://0x7f.1/",
      "http://2130706433/",
      "http://localhost/",
      "http://router/",
      "http://fritz.box/",
      "http://nas.local/",
      "http://100.101.1.2/",
      "http://169.254.1.1/",
      "http://[::1]/",
      "http://[fe80::1]/",
      "http://[::ffff:192.168.1.1]/",
      "http://[fec0::1]/",
      "http://[64:ff9b::c0a8:101]/",
      "http://lvh.me:3000/",
      "http://127.0.0.1.traefik.me/",
      "not a url",
    ])
      expect(isPublicUrl(u), u).toBe(false);
  });
  it("يبقي الأقواس المتوازنة داخل الرابط", () => {
    expect(extractUrls("https://en.wikipedia.org/wiki/Foo_(bar)")).toEqual(["https://en.wikipedia.org/wiki/Foo_(bar)"]);
  });
  it("يقبل www. و youtu.be/ بلا https:// (R2-39)", () => {
    expect(extractUrls("شوف www.youtube.com/watch?v=abc")).toEqual(["https://www.youtube.com/watch?v=abc"]);
    expect(extractUrls("youtu.be/abc.")).toEqual(["https://youtu.be/abc"]);
    expect(extractUrls("https://www.a.com/x")).toEqual(["https://www.a.com/x"]);
    expect(extractUrls("me@www.a.com")).toEqual([]);
  });
  it("يزيل التكرار", () => {
    expect(extractUrls("https://a.com https://a.com")).toEqual(["https://a.com"]);
  });
  it("reads known video sites written without https:// or www (RDG-5)", () => {
    expect(extractUrls("شوف youtube.com/watch?v=dQw4w9WgXcQ")).toEqual(["https://youtube.com/watch?v=dQw4w9WgXcQ"]);
    expect(extractUrls("instagram.com/reel/C1a2B3c4D5e/ و vm.tiktok.com/ZMabc123/")).toEqual([
      "https://instagram.com/reel/C1a2B3c4D5e/",
      "https://vm.tiktok.com/ZMabc123/",
    ]);
    expect(extractUrls("m.youtube.com/shorts/abc")).toEqual(["https://m.youtube.com/shorts/abc"]);
    // ليس رابطًا: اسم ملف، بريد، أو اسم الموقع في كلمة أطول
    expect(extractUrls("video.mp4 me@instagram.com/x notyoutube.com/a youtube.com")).toEqual([]);
  });
  it("keeps one of the same video pasted in two forms (RDG-7)", () => {
    expect(extractUrls("https://youtu.be/dQw4w9WgXcQ?si=a\nhttps://www.youtube.com/watch?v=dQw4w9WgXcQ")).toEqual([
      "https://youtu.be/dQw4w9WgXcQ?si=a",
    ]);
    expect(extractUrls("https://youtu.be/aaaaaaaaaaa https://youtu.be/bbbbbbbbbbb")).toHaveLength(2);
  });
  it("takes the real link out of redirect pages (RDG-12)", () => {
    expect(extractUrls("https://www.google.com/url?q=https://www.youtube.com/watch?v%3DjNQXAC9IVRw&sa=D&source=editors")).toEqual([
      "https://www.youtube.com/watch?v=jNQXAC9IVRw",
    ]);
    expect(extractUrls("https://l.facebook.com/l.php?u=https%3A%2F%2Fyoutu.be%2FjNQXAC9IVRw%3Fsi%3Dx&h=AT0abc")).toEqual([
      "https://youtu.be/jNQXAC9IVRw?si=x",
    ]);
    expect(
      extractUrls("https://eur01.safelinks.protection.outlook.com/?url=https%3A%2F%2Fvimeo.com%2F76979871&data=05%7C01&reserved=0"),
    ).toEqual(["https://vimeo.com/76979871"]);
    expect(extractUrls("https://www.youtube.com/redirect?event=video_description&q=https%3A%2F%2Fsoundcloud.com%2Fa%2Fb")).toEqual([
      "https://soundcloud.com/a/b",
    ]);
    // صفحات Google الأخرى، ومعامل ليس رابطًا، تبقى كما هي
    expect(extractUrls("https://www.google.com/search?q=https://x.com")).toEqual(["https://www.google.com/search?q=https://x.com"]);
    expect(extractUrls("https://l.facebook.com/l.php?u=javascript:alert(1)")).toEqual([
      "https://l.facebook.com/l.php?u=javascript:alert(1)",
    ]);
  });
  it("cuts Arabic text glued to a video link (RDG-8)", () => {
    expect(extractUrls("https://youtu.be/dQw4w9WgXcQشاهد هذا")).toEqual(["https://youtu.be/dQw4w9WgXcQ"]);
    expect(extractUrls("x.com/user/status/123456789،رائع")).toEqual(["https://x.com/user/status/123456789"]);
    expect(extractUrls("https://www.tiktok.com/@user/video/7300000000000000000مقطع")).toEqual([
      "https://www.tiktok.com/@user/video/7300000000000000000",
    ]);
    // علامتا التنصيص المنحنيتان حول الرابط (نص منسوخ من مستند أو من الهاتف)
    expect(extractUrls("شاهد “https://vimeo.com/76979871” الآن")).toEqual(["https://vimeo.com/76979871"]);
    // روابط عربية مشروعة تبقى: وسم، بحث، أو موقع آخر
    expect(extractUrls("https://www.youtube.com/hashtag/رمضان")).toEqual(["https://www.youtube.com/hashtag/رمضان"]);
    expect(extractUrls("https://ar.wikipedia.org/wiki/مصر")).toEqual(["https://ar.wikipedia.org/wiki/مصر"]);
  });
  it("يُسقط روابط الحسابات حين يوجد معها فيديو (U-66)", () => {
    expect(extractUrls("by https://x.com/someone https://x.com/someone/status/123 on https://www.youtube.com/@chan")).toEqual([
      "https://x.com/someone/status/123",
    ]);
    expect(extractUrls("https://www.youtube.com/@chan")).toEqual(["https://www.youtube.com/@chan"]);
    expect(extractUrls("https://www.instagram.com/me https://www.instagram.com/reel/abc")).toEqual(["https://www.instagram.com/reel/abc"]);
  });
});

describe("isHttpUrl (T-70)", () => {
  it("يقبل روابط http/https كاملة", () => {
    expect(isHttpUrl(" https://youtu.be/abc ")).toBe(true);
    expect(isHttpUrl("http://example.com/a?b=c")).toBe(true);
  });
  it("يرفض غيرها", () => {
    for (const bad of ["https://", "ftp://x.com", "youtu.be/abc", "javascript:alert(1)", "https://a.com b", ""]) {
      expect(isHttpUrl(bad)).toBe(false);
    }
  });
});

describe("formatBytes (T-69)", () => {
  const t = dictionaries.en;
  it("وحدات 1024 مثل مستكشف Windows", () => {
    expect(formatBytes(t, 1024)).toBe(ltrRun(`1 ${t.bytes[1]}`));
    expect(formatBytes(t, 1536 * 1024)).toBe(ltrRun(`1.5 ${t.bytes[2]}`));
    expect(formatBytes(t, null)).toBe("");
  });
});

describe("youtubeChapters (U-60)", () => {
  it("starts at 0:00 and uses h:mm:ss past an hour", () => {
    expect(youtubeChapters([65, 3725], (n) => `Part ${n}`)).toBe("0:00 Part 1\n1:05 Part 2\n1:02:05 Part 3");
  });
  it("drops chapters shorter than 10 s, which make YouTube ignore all of them (R2-4)", () => {
    expect(chapterStarts([3, 9.5, 12, 15, 21.9, 22, 80])).toEqual([0, 12, 22, 80]);
    expect(chapterStarts([])).toEqual([0]);
  });
});

describe("formatBytes / formatEta at unit edges (R2-61, R2-62)", () => {
  const t = dictionaries.en;
  it("rolls 1023.7 KB over to MB", () => {
    expect(formatBytes(t, 1023.7 * 1024)).toBe(ltrRun(`1.0 ${t.bytes[2]}`));
    expect(formatBytes(t, 1023.4 * 1024)).toBe(ltrRun(`1023 ${t.bytes[1]}`));
  });
  it("never says 60 seconds or 60 minutes", () => {
    expect(formatEta(t, 59.6)).toBe(t.minLeft(1));
    expect(formatEta(t, 3590)).toBe(t.left(formatDuration(3590)));
    expect(formatEta(t, 30)).toBe(t.secLeft(30));
  });
});

describe("timeTicks (D-102)", () => {
  it("يختار خطوة مألوفة وعددًا معقولًا", () => {
    expect(timeTicks(0)).toEqual([]);
    expect(timeTicks(10)).toEqual([0, 2, 4, 6, 8, 10]);
    expect(timeTicks(212)).toEqual([0, 60, 120, 180]);
    expect(timeTicks(3600).length).toBeLessThanOrEqual(7);
  });
});

describe("mediaKey (R3-U11)", () => {
  it("treats the forms of one YouTube video as the same", () => {
    const k = mediaKey("https://www.youtube.com/watch?v=abc123XYZ_-&t=40s");
    expect(mediaKey("https://youtu.be/abc123XYZ_-?si=track")).toBe(k);
    expect(mediaKey("https://m.youtube.com/shorts/abc123XYZ_-")).toBe(k);
    expect(mediaKey("https://youtube.com/watch?v=other")).not.toBe(k);
  });
  it("drops www, the trailing slash and tracking parameters", () => {
    expect(mediaKey("https://www.instagram.com/reel/XYZ/?igsh=aaa")).toBe(mediaKey("https://instagram.com/reel/XYZ"));
    expect(mediaKey("https://vimeo.com/123?utm_source=x")).toBe("vimeo.com/123");
  });
  it("knows share-sheet links of X, TikTok and Facebook (RDG-6)", () => {
    expect(mediaKey("https://x.com/nasa/status/1867?s=46&t=AbCd")).toBe(mediaKey("https://twitter.com/nasa/status/1867"));
    expect(mediaKey("https://mobile.twitter.com/nasa/status/1867")).toBe(mediaKey("https://x.com/nasa/status/1867"));
    expect(mediaKey("https://www.tiktok.com/@u/video/73?_r=1&_t=8abc&is_from_webapp=1&sender_device=pc")).toBe(
      mediaKey("https://www.tiktok.com/@u/video/73"),
    );
    expect(mediaKey("https://www.facebook.com/watch?v=99&mibextid=Nif5oz")).toBe(mediaKey("https://m.facebook.com/watch?v=99"));
    expect(mediaKey("https://www.youtube-nocookie.com/embed/abc123XYZ_-")).toBe(mediaKey("https://youtu.be/abc123XYZ_-"));
    // t= يبقى خارج X: في مواقع أخرى قد يكون جزءًا من العنوان
    expect(mediaKey("https://vimeo.com/123?t=1")).not.toBe(mediaKey("https://vimeo.com/123"));
  });
});
