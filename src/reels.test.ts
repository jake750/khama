import { describe, expect, it } from "vitest";
import {
  AUTO_SECS,
  cleanReelsOptions,
  editedCuts,
  localMediaPath,
  rtlLine,
  startsWithConnective,
  singleVideoUrl,
  silenceKey,
  exportCues,
  fileStem,
  keptLength,
  keptLengthOf,
  keptPieces,
  keptSource,
  mergeRanges,
  planTopic,
  savedSummary,
  scenePieces,
  shiftEdits,
  silenceCuts,
  timeline,
  toSrt,
  trimToSilences,
  wordsToLines,
  type Cue,
  type Range,
  type Word,
} from "./reels";

const cue = (start: number, end: number, text: string): Cue => ({ start, end, text });

describe("silenceCuts", () => {
  it("keeps a different margin before and after speech", () => {
    // صمت 10–12: يبقى 0.1 بعد الكلام و0.4 قبل التالي
    expect(silenceCuts([[10, 12]], 0.1, 0, Infinity, 0.4)).toEqual([[10.1, 11.6]]);
    expect(silenceCuts([[10, 12]], 0.2)).toEqual([[10.2, 11.8]]);
    expect(silenceCuts([[10, 10.3]], 0.2)).toEqual([]);
  });
});

describe("timeline", () => {
  it("joins sections and drops the cuts", () => {
    expect(
      keptPieces(0, 10, [
        [2, 3],
        [5, 6],
      ]),
    ).toEqual([
      [0, 2],
      [3, 5],
      [6, 10],
    ]);
    const tl = timeline(
      [
        [0, 4],
        [10, 12],
      ],
      [[1, 2]],
    );
    expect(tl).toEqual([
      { src: [0, 1], at: 0 },
      { src: [2, 4], at: 1 },
      { src: [10, 12], at: 3 },
    ]);
  });
});

describe("exportCues", () => {
  const cues = [cue(1, 3, "السلام عليكم."), cue(5, 8, "اليوم نتكلم عن الصبر."), cue(20, 22, "شيء آخر.")];

  it("starts at the clip's zero", () => {
    const out = exportCues(cues, [[4, 9]], []);
    expect(out).toEqual([cue(1, 4, "اليوم نتكلم عن الصبر.")]);
    expect(toSrt(out)).toBe("1\n00:00:01,000 --> 00:00:04,000\nاليوم نتكلم عن الصبر.\u200F\n");
  });

  it("moves the times back by the removed silence", () => {
    // الصمت 3–5 حُذف: الجملة الثانية تبدأ عند 3 بدل 5
    const out = exportCues(cues, [[0, 9]], [[3, 5]]);
    expect(out.map((c) => [c.start, c.end])).toEqual([
      [1, 3],
      [3, 6],
    ]);
  });

  it("joins several sections into one timeline", () => {
    const out = exportCues(
      cues,
      [
        [0, 4],
        [19, 23],
      ],
      [],
    );
    expect(out.map((c) => [c.start, c.end, c.text])).toEqual([
      [1, 3, "السلام عليكم."],
      [5, 7, "شيء آخر."],
    ]);
  });

  it("breaks long sentences into short lines that never overlap", () => {
    const long = [cue(0, 6, "هذا كلام طويل جدا عن موضوع مهم نريد أن نقسمه إلى أسطر قصيرة.")];
    const out = exportCues(long, [[0, 6]], [], { maxWords: 4, maxSecs: 3 });
    expect(out.length).toBeGreaterThanOrEqual(3);
    for (const c of out) expect(c.text.split(" ").length).toBeLessThanOrEqual(4);
    for (let i = 1; i < out.length; i++) expect(out[i].start).toBeGreaterThanOrEqual(out[i - 1].end);
  });
});

describe("wordsToLines", () => {
  const w = (word: string, start: number, end: number): Word => ({ w: word, start, end });

  it("breaks at a pause and at the end of a sentence, and lines start on their first word", () => {
    const words = [w("أهلا", 0, 0.4), w("بكم.", 0.45, 0.9), w("اليوم", 0.95, 1.3), w("نبدأ", 2.2, 2.6), w("الدرس", 2.65, 3)];
    const out = wordsToLines(words, { maxWords: 7 });
    expect(out.map((c) => c.text)).toEqual(["أهلا بكم.", "اليوم", "نبدأ الدرس"]);
    expect(out[2].start).toBe(2.2);
    // فجوة صغيرة تُسدّ، والكبيرة تبقى
    expect(out[0].end).toBe(0.95);
    expect(out[1].end).toBeLessThan(2.2);
  });

  it("breaks a full line at its longest pause", () => {
    const words = [w("أ", 0, 0.2), w("ب", 0.25, 0.4), w("ج", 0.45, 0.6), w("د", 0.9, 1.1), w("هـ", 1.15, 1.3), w("و", 1.35, 1.5)];
    // الحد 5: الوقفة الطويلة بين «ج» و«د» أولى بالكسر من الكلمة الخامسة
    expect(wordsToLines(words, { maxWords: 5 }).map((c) => c.text)).toEqual(["أ ب ج", "د هـ و"]);
  });

  it("finds the pauses that whisper word ends hide", () => {
    const words = [w("أ", 0, 0.5), w("ب", 0.5, 1.0), w("ج", 1.0, 2.0), w("د", 2.0, 2.4)];
    expect(exportCues([], [[0, 3]], [], { maxWords: 10 }, words).map((c) => c.text)).toEqual(["أ ب ج د"]);
    // صمت 1.3–1.9 داخل «ج»: السطر ينكسر بعدها
    expect(exportCues([], [[0, 3]], [], { maxWords: 10 }, words, [[1.3, 1.9]]).map((c) => c.text)).toEqual(["أ ب ج", "د"]);
  });

  it("never runs past the end of the clip", () => {
    const out = exportCues([cue(0, 2, "كلمة أخيرة")], [[0, 2]], [], { maxWords: 5 });
    expect(out[out.length - 1].end).toBeLessThanOrEqual(2);
  });

  it("respects the maximum duration", () => {
    const words = Array.from({ length: 10 }, (_, i) => w(`ك${i}`, i * 0.5, i * 0.5 + 0.45));
    const out = wordsToLines(words, { maxSecs: 2 });
    for (const c of out) expect(c.end - c.start).toBeLessThanOrEqual(2.3);
  });

  it("does not leave a single word alone at the end of a full line", () => {
    const words = [w("واحد", 0, 0.3), w("اثنان", 0.35, 0.6), w("ثلاثة", 0.65, 0.9), w("أربعة.", 0.95, 1.2)];
    const out = wordsToLines(words, { maxWords: 3 });
    expect(out.map((c) => c.text.split(" ").length)).toEqual([2, 2]);
  });
});

describe("keptLengthOf", () => {
  it("matches keptLength on overlapping and unsorted cuts", () => {
    let seed = 7;
    const rnd = () => ((seed = (seed * 16807) % 2147483647) / 2147483647) * 100;
    const cuts = Array.from({ length: 40 }, () => {
      const s = rnd();
      return [s, s + rnd() / 10] as [number, number];
    });
    const kept = keptLengthOf(cuts);
    for (let k = 0; k < 300; k++) {
      const [a, b] = [rnd(), rnd()].sort((x, y) => x - y);
      expect(kept(a, b)).toBeCloseTo(keptLength(a, b, cuts), 6);
    }
    expect(kept(5, 5)).toBe(0);
    expect(kept(9, 3)).toBe(0);
  });
});

describe("planTopic", () => {
  const reel: [number, number] = [15, 60];

  it("classifies short, fitting and long topics", () => {
    expect(planTopic(0, 10, [], [], [], reel).kind).toBe("no");
    expect(planTopic(0, 40, [], [], [], reel).kind).toBe("reel");
    // 100 ث بلا وقفات: لا يُقسَّم
    expect(planTopic(0, 100, [], [], [], reel)).toEqual({ kind: "no", parts: [], reason: "long" });
  });

  it("splits a long topic at a pause after a full sentence", () => {
    const cues = [cue(0, 49, "الفكرة الأولى انتهت."), cue(51, 100, "الفكرة الثانية تبدأ هنا.")];
    const plan = planTopic(0, 100, cues, [[49, 51]], [], reel);
    expect(plan.kind).toBe("split");
    expect(plan.parts).toEqual([
      [0, 50],
      [50, 100],
    ]);
  });

  it("avoids a part that starts with a connective", () => {
    const cues = [cue(0, 30, "أول."), cue(31, 60, "لكن هذا يكمل ما قبله."), cue(61, 100, "موضوع جديد.")];
    const plan = planTopic(
      0,
      100,
      cues,
      [
        [30, 31],
        [60, 61],
      ],
      [],
      [15, 70],
    );
    expect(plan.kind).toBe("split");
    expect(plan.parts).toEqual([
      [0, 60.5],
      [60.5, 100],
    ]);
  });

  it("splits into as few parts as the Reel length allows", () => {
    // 100 ث بوقفات كل 20 ث: جزءان يكفيان (حتى 60 ث)، لا خمسة
    const sil: [number, number][] = [20, 40, 50, 60, 80].map((t) => [t - 0.5, t + 0.5]);
    const plan = planTopic(0, 100, [], sil, [], [15, 60]);
    expect(plan.kind).toBe("split");
    expect(plan.parts.length).toBe(2);
  });

  it("counts the length after removing silence", () => {
    // 80 ث فيها 30 ث صمت محذوف: 50 ث تصلح ريلًا
    expect(planTopic(0, 80, [], [[10, 40]], [[10, 40]], reel).kind).toBe("reel");
  });
});

describe("trimToSilences", () => {
  const w = (word: string, start: number, end: number) => ({ w: word, start, end, last: false });
  it("ends a word where a silence starts and pulls the next one back to where speech resumes", () => {
    const out = trimToSilences([w("a", 0, 1.5), w("b", 1.5, 2)], [[1.0, 1.4]]);
    expect(out[0].end).toBe(1.0);
    expect(out[1].start).toBe(1.4);
  });
  it("moves a word that starts inside a silence to its end", () => {
    const out = trimToSilences([w("a", 0, 0.8), w("b", 1.2, 1.8)], [[0.9, 1.35]]);
    expect(out[1].start).toBe(1.35);
  });
  it("leaves words far from a silence alone", () => {
    const words = [w("a", 0, 0.5), w("b", 0.5, 1), w("c", 3, 3.5)];
    const out = trimToSilences(words, [[1.0, 2.0]]);
    expect(out[1]).toBe(words[1]);
    expect(out[2]).toBe(words[2]);
  });
  it("never starts a word before the previous one ends", () => {
    const out = trimToSilences([w("a", 0, 1.3), w("b", 1.3, 2)], [[1.0, 1.2]]);
    expect(out[1].start).toBeGreaterThanOrEqual(out[0].end);
  });
});

describe("timeline export (R3-F10)", () => {
  it("sends the kept source pieces in timeline order, matching the subtitles", () => {
    const sections: [number, number][] = [
      [10, 20],
      [40, 50],
    ];
    const cuts: [number, number][] = [
      [12, 13],
      [45, 46],
    ];
    expect(keptSource(sections, cuts)).toEqual([
      [10, 12],
      [13, 20],
      [40, 45],
      [46, 50],
    ]);
    // الترجمة على الناتج نفسه: سطر بعد القطع الأول يبدأ من 2 ث
    const out = exportCues([cue(13, 14, "x")], sections, cuts);
    expect(out[0].start).toBe(2);
  });
  it("names files from the original", () => {
    expect(fileStem("C:\\a b\\درس.مع.نقاط.mp4")).toBe("درس.مع.نقاط");
    expect(fileStem("/x/.hidden")).toBe(".hidden");
    expect(fileStem("noext")).toBe("noext");
    expect(savedSummary(["C:\\o\\a timeline.xml", "C:\\o\\a timeline.edl", "C:\\o\\a timeline.srt"])).toEqual([
      "a timeline.xml",
      "XML, EDL, SRT",
    ]);
  });
  it("cuts the analysed range at every scene change", () => {
    // قطع حاد عند 5، وانتقال من 9 إلى 11 يُقطع عند منتصفه، وما خارج المدى يُهمل
    const changes: [number, number][] = [
      [5, 5],
      [9, 11],
      [0.5, 0.5],
      [30, 30],
    ];
    expect(scenePieces(changes, 1, 20)).toEqual([
      [1, 5],
      [5, 10],
      [10, 20],
    ]);
    expect(scenePieces([], 0, 8)).toEqual([[0, 8]]);
  });
});

describe("line length: auto", () => {
  // جملتان بينهما وقفة 0.8 ث، والثانية كلام متصل طويل بلا وقفة
  const w = (t: string, start: number, end: number, last?: boolean) => ({ w: t, start, end, last });
  const words = [
    w("قال", 0, 0.4),
    w("النبي", 0.4, 1),
    w("صلى", 1, 1.3),
    w("الله", 1.3, 1.6, true),
    w("عليه", 2.4, 2.8),
    w("وسلم", 2.8, 3.4),
    w("إنما", 3.4, 3.9),
    w("الأعمال", 3.9, 4.6),
    w("بالنيات", 4.6, 5.4),
    w("وإنما", 5.4, 5.9),
    w("لكل", 5.9, 6.2),
    w("امرئ", 6.2, 6.8, true),
  ];
  it("ends a line when the speaker stops, with nothing kept after", () => {
    const out = wordsToLines(words, { maxWords: 4, maxSecs: AUTO_SECS });
    expect(out[0]).toMatchObject({ start: 0, end: 1.6, text: "قال النبي صلى الله" });
    // بلا «تلقائي» يبقى السطر 0.25 ث بعد الكلام
    expect(wordsToLines(words, { maxWords: 4, maxSecs: null })[0].end).toBe(1.85);
  });
  it("has no time cap: continuous speech breaks only by words, and lines touch", () => {
    const out = wordsToLines(words, { maxWords: 4, maxSecs: AUTO_SECS });
    expect(out.map((c) => c.text)).toEqual(["قال النبي صلى الله", "عليه وسلم إنما الأعمال", "بالنيات وإنما لكل امرئ"]);
    expect(out[1].end).toBe(out[2].start);
    // بحد 3 ث كان الكلام نفسه يُقسَّم بالوقت
    expect(wordsToLines(words, { maxWords: 4, maxSecs: 2 }).length).toBeGreaterThan(3);
  });
  it("uses the speech, not the written sentence, even with no word limit", () => {
    const cues = [{ start: 0, end: 3, text: "أهلا بكم جميعا" }];
    const out = exportCues(cues, [[0, 10]], [], { maxWords: null, maxSecs: AUTO_SECS }, [
      w("أهلا", 0, 0.5),
      w("بكم", 0.5, 0.9),
      w("جميعا", 0.9, 1.5, true),
    ]);
    expect(out).toEqual([{ start: 0, end: 1.5, text: "أهلا بكم جميعا" }]);
  });
});

describe("edited cuts", () => {
  const silences: [number, number][] = [
    [10, 12],
    [20, 21],
    [30, 33],
  ];
  it("keeps a pause, cuts what the user chose in another, and the rest by the margins", () => {
    const cuts = editedCuts(silences, 0.15, 0.15, { [silenceKey([20, 21])]: null, [silenceKey([30, 33])]: [30.5, 32] });
    expect(cuts).toEqual([
      [10.15, 11.85],
      [30.5, 32],
    ]);
  });
  it("keeps the user's cut inside its pause, and is the plain cuts with no edits", () => {
    expect(editedCuts([[10, 12]], 0.15, 0.15, { [silenceKey([10, 12])]: [9, 13] })).toEqual([[10, 12]]);
    expect(editedCuts(silences, 0.15, 0.15, {})).toEqual(editedCuts(silences, 0.15, 0.15, null));
  });
});

it("shifted pause edits keep their pauses", () => {
  const sil: Range[] = [
    [100.123, 101.5],
    [104.7, 106],
  ];
  const shifted = shiftEdits({ "100.123": null, "104.700": [104.9, 105.6] }, sil, -100.1);
  const moved = sil.map(([s, e]) => [s - 100.1, e - 100.1] as Range);
  expect(editedCuts(moved, 0.15, 0.15, shifted)).toEqual([[expect.closeTo(4.8, 6), expect.closeTo(5.5, 6)]]);
  expect(shiftEdits(undefined, sil, 1)).toBeUndefined();
});

describe("mergeRanges", () => {
  it("joins overlapping and touching clips in time order, without touching the input", () => {
    const input: [number, number][] = [
      [60.5, 120],
      [0, 61],
      [130, 140],
      [140, 150],
      [10, 20],
    ];
    expect(mergeRanges(input)).toEqual([
      [0, 120],
      [130, 150],
    ]);
    expect(input[1]).toEqual([0, 61]);
  });
});

describe("Reels tab input (RV)", () => {
  const d = {
    reelMin: 15,
    reelMax: 90,
    lineWords: 4,
    pack: false,
    removeMusic: false,
    alignSpeech: false,
    silenceDb: null,
    silenceMin: 0.6,
    silencePad: 0.15,
    silencePadBefore: null,
  };
  it("keeps saved options that are valid and drops the rest", () => {
    expect(cleanReelsOptions({ ...d, reelMin: 30, silenceDb: -40, pack: true, lineWords: null }, d)).toEqual({
      ...d,
      reelMin: 30,
      silenceDb: -40,
      pack: true,
      lineWords: null,
    });
    const bad = { reelMin: 25, reelMax: "60", lineWords: 0, pack: "yes", silenceDb: -45, silenceMin: -1, silencePad: NaN };
    expect(cleanReelsOptions(bad, d)).toEqual(d);
    for (const raw of [null, 5, "x", [1, 2]]) expect(cleanReelsOptions(raw, d)).toEqual(d);
  });
  it("never leaves the shortest Reel at or above the longest", () => {
    const o = cleanReelsOptions({ reelMin: 60, reelMax: 30 }, d);
    expect(o.reelMax).toBeGreaterThan(o.reelMin);
  });
  it("reads a pasted file path: Copy as path, file URLs with Arabic, UNC and Unix", () => {
    const exts = ["mp4", "wav", "mkv"];
    expect(localMediaPath('"C:\\Users\\me\\Videos\\يقين\\clip1.mp4"', exts)).toBe("C:\\Users\\me\\Videos\\يقين\\clip1.mp4");
    expect(localMediaPath("file:///C:/Users/me/%D9%8A%D9%82%D9%8A%D9%86/a%20b.MP4", exts)).toBe("C:\\Users\\me\\يقين\\a b.MP4");
    expect(localMediaPath("file://nas/share/talk.mkv", exts)).toBe("\\\\nas\\share\\talk.mkv");
    expect(localMediaPath("\\\\nas\\share\\talk.wav", exts)).toBe("\\\\nas\\share\\talk.wav");
    expect(localMediaPath("/home/me/talk.mp4\n/home/me/other.mp4", exts)).toBe("/home/me/talk.mp4");
    expect(localMediaPath("C:\\notes.txt", exts)).toBeNull();
    expect(localMediaPath("https://youtu.be/abc", exts)).toBeNull();
    expect(localMediaPath("clip1.mp4", exts)).toBeNull();
    expect(localMediaPath("", exts)).toBeNull();
  });
  it("takes the video out of a playlist link, and leaves other links alone", () => {
    expect(singleVideoUrl("https://www.youtube.com/watch?v=abc&list=PL1&index=3")).toBe("https://www.youtube.com/watch?v=abc");
    expect(singleVideoUrl("https://youtu.be/abc?list=PL1&t=30")).toBe("https://youtu.be/abc?t=30");
    expect(singleVideoUrl("https://music.youtube.com/watch?v=abc&list=RDAMVMabc&start_radio=1")).toBe(
      "https://music.youtube.com/watch?v=abc",
    );
    expect(singleVideoUrl("https://www.youtube.com/playlist?list=PL1")).toBe("https://www.youtube.com/playlist?list=PL1");
    expect(singleVideoUrl("https://vimeo.com/1?list=2")).toBe("https://vimeo.com/1?list=2");
    expect(singleVideoUrl("not a url")).toBe("not a url");
  });
  it("keeps every SRT entry in one block when the text has blank lines", () => {
    const srt = toSrt([cue(0, 1, "one\r\n\r\n two "), cue(1, 2, "three")]);
    expect(srt).toBe("1\n00:00:00,000 --> 00:00:01,000\none\ntwo\n\n2\n00:00:01,000 --> 00:00:02,000\nthree\n");
  });

  it("marks Arabic SRT lines that start or end with a neutral or Latin character, as srt.rs does (RV-71)", () => {
    expect(rtlLine("Khama برنامج جميل")).toBe("\u200FKhama برنامج جميل");
    expect(rtlLine("3 نصائح للصبر.")).toBe("\u200F3 نصائح للصبر.\u200F");
    expect(rtlLine("صبر جميل")).toBe("صبر جميل");
    // أغلبه لاتيني، أو معلَّم من قبل: كما هو
    expect(rtlLine("Hello world يا")).toBe("Hello world يا");
    expect(rtlLine("\u200Fنص.")).toBe("\u200Fنص.");
    expect(rtlLine("Hello.")).toBe("Hello.");
  });

  it("reads file://localhost/ as a local path (RV-70)", () => {
    expect(localMediaPath("file://localhost/C:/Videos/a.mp4", ["mp4"])).toBe("C:\\Videos\\a.mp4");
    expect(localMediaPath("file://server/share/a.mp4", ["mp4"])).toBe("\\\\server\\share\\a.mp4");
  });

  it("knows a connective under any spelling or with و/ف stuck to it (RV-72)", () => {
    for (const t of ["أيضاً نقول", "وأيضا", "فلأن الله", "لِأَنَّ", "لٰكن الأمر", "ثمّ قال", "«ولكن»", "فيعني", "But then"])
      expect(startsWithConnective(t), t).toBe(true);
    // كلمات تبدأ بالحروف نفسها وليست وصلًا
    for (const t of ["ثمرة الصبر", "هذا في وصية", "وصى الآباء", "فهم الدرس", "وبناتهم", "و"])
      expect(startsWithConnective(t), t).toBe(false);
  });
});
