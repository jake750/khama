import { describe, expect, it } from "vitest";
import type { TopicRow } from "./components/JobCard";
import { exportCues, keptLengthOf, timeline, type Cue, type TopicPlan, type Word } from "./reels";
import { adjusted, edgeAt } from "./topics";
import {
  clipMoved,
  clipStats,
  cueAt,
  exportedClips,
  editLine,
  clipLines,
  editableWords,
  edgeOrder,
  FAST_CPS,
  frameGap,
  pauseTooShort,
  readingSpeed,
  fittingKeys,
  lineSpans,
  movePauseEdge,
  pauseState,
  pausesIn,
  withPause,
  outToSrc,
  parseLineWords,
  rulerStep,
  rulerTicks,
  sameEdits,
  snapTime,
  srcToOut,
  studioClips,
  zoomLimits,
} from "./studio";

describe("source ↔ output time", () => {
  // المقطع 10–20، والصمت 12–14 محذوف: الناتج 8 ث
  const tl = timeline([[10, 20]], [[12, 14]]);
  it("maps a source time onto the cut clip", () => {
    expect(srcToOut(tl, 10)).toBe(0);
    expect(srcToOut(tl, 11.5)).toBe(1.5);
    expect(srcToOut(tl, 13)).toBeNull(); // داخل المحذوف
    expect(srcToOut(tl, 15)).toBe(3);
    expect(srcToOut(tl, 25)).toBeNull(); // خارج المقطع
  });
  it("maps back from the output", () => {
    expect(outToSrc(tl, 0)).toBe(10);
    expect(outToSrc(tl, 1.5)).toBe(11.5);
    expect(outToSrc(tl, 3)).toBe(14 + 1);
    expect(outToSrc(tl, 9)).toBeNull();
  });
  it("puts the exported lines back on the source timeline", () => {
    const cues: Cue[] = [
      { start: 10, end: 12, text: "أول جملة." },
      { start: 14, end: 18, text: "ثاني جملة." },
    ];
    const out = exportCues(cues, [[10, 20]], [[12, 14]]);
    expect(out.map((c) => [c.start, c.end])).toEqual([
      [0, 2],
      [2, 6],
    ]);
    const back = lineSpans(out, tl);
    expect(back[0]?.[0]).toBe(10);
    expect(back[1]?.[0]).toBe(14);
    expect(back[1]?.[1]).toBeCloseTo(18, 2);
  });
});

describe("cueAt", () => {
  const cues: Cue[] = [
    { start: 0, end: 1, text: "a" },
    { start: 1.5, end: 2, text: "b" },
  ];
  it("finds the line on screen, or none between lines", () => {
    expect(cueAt(cues, 0.5)?.text).toBe("a");
    expect(cueAt(cues, 1.2)).toBeUndefined();
    expect(cueAt(cues, 1.5)?.text).toBe("b");
    expect(cueAt(cues, 3)).toBeUndefined();
    expect(cueAt([], 1)).toBeUndefined();
  });
});

describe("clipStats", () => {
  it("counts the pauses inside and the length after removing them", () => {
    // صمت 12–14 (يُحذف منه 12.15–13.85) وصمت 30–31 خارج المقطع
    const s = clipStats(
      [10, 20],
      [
        [12, 14],
        [30, 31],
      ],
      [
        [12.15, 13.85],
        [30.15, 30.85],
      ],
    );
    expect(s.length).toBe(10);
    expect(s.pauses).toBe(1);
    expect(s.silent).toBe(2);
    expect(s.removed).toBeCloseTo(1.7, 5);
    expect(s.after).toBeCloseTo(8.3, 5);
  });
  it("counts a pause that crosses an edge only inside the clip", () => {
    const s = clipStats([10, 20], [[9, 11]], [[9.15, 10.85]]);
    expect(s.pauses).toBe(1);
    expect(s.silent).toBe(1);
    expect(s.after).toBeCloseTo(9.15, 5);
  });
});

describe("ruler and zoom", () => {
  it("picks a round step that leaves room for the labels", () => {
    expect(rulerStep(1)).toBe(120);
    expect(rulerStep(10)).toBe(10);
    expect(rulerStep(100)).toBe(1);
    expect(rulerStep(0.01)).toBe(14400); // 4 ساعات: بخطوة ساعة كانت العلامات على 36 بكسل
  });
  it("lists the ticks in a window", () => {
    expect(rulerTicks(3, 21, 5)).toEqual([5, 10, 15, 20]);
    expect(rulerTicks(0, 1, 0.5)).toEqual([0, 0.5, 1]);
  });
  it("fits the whole file and caps the canvas width", () => {
    const [fit, max] = zoomLimits(3600, 900);
    expect(fit).toBe(0.25);
    expect(max * 3600).toBeLessThanOrEqual(200_000);
    expect(zoomLimits(60, 900)[1]).toBe(120);
  });
  it("snaps to the nearest point within the tolerance", () => {
    expect(snapTime(10.1, [9, 10, 12], 0.3)).toBe(10);
    expect(snapTime(10.5, [9, 10, 12], 0.3)).toBe(10.5);
  });
});

describe("studio clips", () => {
  const row = (start: number, end: number, title = ""): TopicRow => ({
    start,
    end,
    title,
    text: "",
    before: end - start,
    after: end - start,
    reel: false,
  });
  const rows = [row(0, 40, "مقدمة"), row(40, 200, "الدرس"), row(200, 205)];
  const plans: TopicPlan[] = [
    { kind: "reel", parts: [] },
    {
      kind: "split",
      parts: [
        [40, 110],
        [110, 200],
      ],
    },
    { kind: "no", parts: [], reason: "short" },
  ];
  it("lists every topic and its parts in order, with names", () => {
    const clips = studioClips(
      rows,
      plans,
      (_k, r) => r,
      (i) => rows[i].title || `موضوع ${i + 1}`,
      (n) => `جزء ${n}`,
    );
    expect(clips.map((c) => c.key)).toEqual(["0", "1", "1.0", "1.1", "2"]);
    expect(clips[2]).toMatchObject({ name: "الدرس · جزء 1", kind: "reel", topic: 1, part: 0, range: [40, 110] });
    expect(clips[4].kind).toBe("no");
  });
  it("marks a part stretched past the longest Reel as not fitting (judgeClips().fitting)", () => {
    const clips = studioClips(rows, plans, (_k, r) => r, String, String, new Set(["0", "1.0"]));
    expect(clips.find((c) => c.key === "1.0")?.kind).toBe("reel");
    expect(clips.find((c) => c.key === "1.1")?.kind).toBe("no");
    // بلا fitting: كما اقتُرح
    expect(studioClips(rows, plans, (_k, r) => r, String, String).find((c) => c.key === "1.1")?.kind).toBe("reel");
  });
  it("uses the edited range", () => {
    const clips = studioClips(rows, plans, (k, r) => (k === "0" ? [r[0] + 1, r[1]] : r), String, String);
    expect(clips[0].range).toEqual([1, 40]);
    expect(clips[0].base).toEqual([0, 40]);
  });
  it("picks what fits: whole reels and the parts of split topics", () => {
    expect([...fittingKeys(plans)]).toEqual(["0", "1.0", "1.1"]);
  });
  it("counts what the export sends, like selectedClips: a picked topic hides its picked parts", () => {
    const clips = studioClips(rows, plans, (_k, r) => r, String, String);
    const keys = (picked: string[]) => exportedClips(clips, new Set(picked)).map((c) => c.key);
    expect(keys(["0", "1.0", "1.1"])).toEqual(["0", "1.0", "1.1"]);
    expect(keys(["1", "1.0", "2"])).toEqual(["1", "2"]);
    expect(keys([])).toEqual([]);
  });
  it("tells a clip whose edges moved from the suggested ones", () => {
    const clips = studioClips(rows, plans, (k, r) => (k === "0" ? [r[0], r[1] + 2] : k === "2" ? [r[0] + 1e-4, r[1]] : r), String, String);
    expect(clips.map(clipMoved)).toEqual([true, false, false, false, false]);
  });
});

describe("parseLineWords", () => {
  it("reads a typed number, Arabic digits too, and treats empty as no limit", () => {
    expect(parseLineWords("4")).toBe(4);
    expect(parseLineWords("٦")).toBe(6);
    expect(parseLineWords("")).toBeNull();
    expect(parseLineWords("0")).toBeNull();
    expect(parseLineWords("99")).toBe(30);
    expect(parseLineWords("abc")).toBeNull();
  });
});

describe("editing a subtitle line", () => {
  const words: Word[] = [
    { w: "قال", start: 10, end: 10.4 },
    { w: "النبي", start: 10.4, end: 11 },
    { w: "صلى", start: 11, end: 11.3 },
    { w: "الله", start: 11.3, end: 11.6 },
    { w: "عليه", start: 12, end: 12.4 },
    { w: "وسلم.", start: 12.4, end: 13, last: true },
  ];
  it("keeps the times when the number of words stays the same", () => {
    const out = editLine(words, [], [10, 11.6], "قال النبيّ صلّى الله");
    expect(out.map((w) => w.w)).toEqual(["قال", "النبيّ", "صلّى", "الله", "عليه", "وسلم."]);
    expect(out.map((w) => w.start)).toEqual(words.map((w) => w.start));
    expect(out[0]).toBe(words[0]); // ما لم يتغيّر يبقى كما هو
  });
  it("spreads the line's time over a different number of words, keeping the sentence end", () => {
    const out = editLine(words, [], [12, 13.25], "عليه الصلاة والسلام.");
    expect(out.map((w) => w.w).slice(4)).toEqual(["عليه", "الصلاة", "والسلام."]);
    expect(out[4].start).toBe(12);
    expect(out[6].end).toBeCloseTo(13, 5);
    expect(out[6].last).toBe(true);
    expect(out[4].last).toBeUndefined();
  });
  it("deletes the line when emptied, and the export follows", () => {
    const out = editLine(words, [], [12, 13.25], "  ");
    expect(out.map((w) => w.w)).toEqual(["قال", "النبي", "صلى", "الله"]);
    const lines = exportCues([], [[10, 14]], [], { maxWords: 4 }, out);
    expect(lines.map((c) => c.text)).toEqual(["قال النبي صلى الله"]);
  });
  it("finds a word cut short by a silence, as the export sees it", () => {
    // whisper يمدّ «الله» إلى بداية التالية، والصمت 11.6–12 يقصّها: السطر يرى نهايتها عند 11.6
    const long: Word[] = [...words.slice(0, 3), { w: "الله", start: 11.3, end: 12 }, ...words.slice(4)];
    const out = editLine(long, [[11.6, 12]], [10, 11.85], "قال النبي صلى الله تعالى");
    expect(out.map((w) => w.w).slice(0, 5)).toEqual(["قال", "النبي", "صلى", "الله", "تعالى"]);
    expect(out[5].w).toBe("عليه");
  });
  it("matches by the old text when a sentence crosses the clip edge", () => {
    // بلا وقت للكلمات ولا حد للسطر: السطر نص الجملة كاملًا، والمقطع يبدأ في وسطها (11)
    const cues: Cue[] = [{ start: 10, end: 12, text: "أهلا وسهلا بكم جميعا" }];
    const base = editableWords(cues, []);
    const [line] = exportCues(cues, [[11, 14]], []);
    expect(line.text).toBe("أهلا وسهلا بكم جميعا");
    const out = editLine(base, [], [11, 12], "أهلًا وسهلًا بكم جميعًا", line.text);
    expect(out.map((w) => w.w)).toEqual(["أهلًا", "وسهلًا", "بكم", "جميعًا"]);
    expect(out.map((w) => w.start)).toEqual(base.map((w) => w.start));
  });
  it("makes words from the sentences when there are no word times", () => {
    const cues: Cue[] = [{ start: 0, end: 2, text: "أهلا بكم" }];
    expect(editableWords(cues, []).map((w) => w.w)).toEqual(["أهلا", "بكم"]);
    expect(editableWords(cues, words)).toBe(words);
  });
});

describe("editing one pause", () => {
  const pads: [number, number] = [0.15, 0.15];
  const sil: [number, number] = [10, 12];
  it("tells the state of a pause: by the margins, kept, or the user's cut", () => {
    expect(pauseState(sil, null, pads)).toMatchObject({ kind: "auto", cut: [10.15, 11.85], key: "10.000" });
    expect(pauseState(sil, { "10.000": null }, pads)).toMatchObject({ kind: "kept", cut: null, removed: 0 });
    const custom = pauseState(sil, { "10.000": [10.5, 11] }, pads);
    expect(custom).toMatchObject({ kind: "custom", cut: [10.5, 11], auto: [10.15, 11.85] });
    expect(custom.removed).toBeCloseTo(0.5, 5);
  });
  it("moves an edge inside the pause and keeps a minimum length", () => {
    expect(movePauseEdge(sil, [10.15, 11.85], 0, 9)).toEqual([10, 11.85]);
    const short = movePauseEdge(sil, [10.15, 11.85], 1, 10.1);
    expect(short[0]).toBe(10.15);
    expect(short[1]).toBeCloseTo(10.2, 6);
    expect(movePauseEdge(sil, [10.15, 11.85], 1, 11.5)).toEqual([10.15, 11.5]);
  });
  it("stores only what differs from the margins, and clears to null", () => {
    expect(withPause(null, sil, null, pads)).toEqual({ "10.000": null });
    expect(withPause({ "10.000": null }, sil, undefined, pads)).toBeNull();
    expect(withPause({ "20.000": null }, sil, [10.15, 11.85], pads)).toEqual({ "20.000": null });
    expect(withPause(null, sil, [10.4, 11.85], pads)).toEqual({ "10.000": [10.4, 11.85] });
  });
  it("lists the pauses that touch a clip", () => {
    expect(
      pausesIn(
        [10, 20],
        [
          [5, 9],
          [9, 10.5],
          [15, 16],
          [20, 21],
        ],
      ),
    ).toEqual([1, 2]);
  });
});

describe("readingSpeed", () => {
  it("counts letters and spaces over the line's time", () => {
    expect(readingSpeed({ start: 1, end: 2, text: "hello  world" })).toBe(11);
  });
  it("ignores tashkeel and tatweel, which are not read as letters", () => {
    expect(readingSpeed({ start: 0, end: 1, text: "كَتَبَ" })).toBe(readingSpeed({ start: 0, end: 1, text: "كتب" }));
    expect(readingSpeed({ start: 0, end: 1, text: "كـتـب" })).toBe(3);
  });
  it("treats a line with no time as too fast, and an empty one as zero", () => {
    expect(readingSpeed({ start: 2, end: 2, text: "a" })).toBe(Infinity);
    expect(readingSpeed({ start: 2, end: 2, text: "" })).toBe(0);
    expect(readingSpeed({ start: 0, end: 1, text: "x".repeat(21) })).toBeGreaterThan(FAST_CPS);
  });
});

describe("pause edits that no longer fit their pause", () => {
  const pads: [number, number] = [0.15, 0.15];
  it("clamps a saved cut on both ends, as the export does", () => {
    // الوقفة قصرت إلى 10–11: القص المحفوظ 10.5–11.8 يصير 10.5–11، وقص بعدها كله لا يحذف شيئًا
    expect(pauseState([10, 11], { "10.000": [10.5, 11.8] }, pads)).toMatchObject({ kind: "custom", cut: [10.5, 11] });
    const gone = pauseState([10, 11], { "10.000": [11.5, 12] }, pads);
    expect(gone).toMatchObject({ kind: "kept", cut: null, removed: 0 });
    expect(gone.removed).toBeGreaterThanOrEqual(0);
  });
  it("keeps a dragged edge inside the pause even when the cut is shorter than the minimum", () => {
    const [a] = movePauseEdge([10, 12], [10, 10.03], 0, 9);
    expect(a).toBeGreaterThanOrEqual(10);
    const [, b] = movePauseEdge([10, 12], [11.98, 12], 1, 13);
    expect(b).toBeLessThanOrEqual(12);
  });
  it("does not store Keep on a pause too short to lose anything", () => {
    // 0.25 ث بهامشين 0.15: لا يُحذف منها شيء أصلًا
    expect(withPause(null, [10, 10.25], null, pads)).toBeNull();
    expect(pauseTooShort(pauseState([10, 10.25], null, pads))).toBe(true);
    expect(pauseTooShort(pauseState([10, 12], null, pads))).toBe(false);
  });
});

describe("reading speed of Quran text", () => {
  it("does not count the small Quran marks or invisible direction marks", () => {
    // رسم المصحف: «ٱلْكِتَٰبُ» بألف خنجرية تُسقط، وعلامتا الوقف وحدهما بين مسافتين
    const plain = readingSpeed({ start: 0, end: 1, text: "ذلك ٱلكتب لا ريب فيه" });
    expect(readingSpeed({ start: 0, end: 1, text: "ذَٰلِكَ ٱلْكِتَٰبُ لَا رَيْبَ ۛ فِيهِ ۛ" })).toBe(plain);
    expect(plain).toBe(20);
    expect(readingSpeed({ start: 0, end: 1, text: "\u200fسلام\u200c" })).toBe(4);
  });
  it("still counts Arabic digits", () => {
    expect(readingSpeed({ start: 0, end: 1, text: "١٤٤٥" })).toBe(4);
  });
});

describe("small parsing and layout cases", () => {
  it("reads Persian digits in the words-per-line field", () => {
    expect(parseLineWords("۴")).toBe(4);
    expect(parseLineWords("۱۲")).toBe(12);
  });
  it("keeps ruler labels apart on a 10-hour stream in a narrow window", () => {
    const pps = 200 / 36000;
    expect(rulerStep(pps) * pps).toBeGreaterThanOrEqual(90);
  });
});

describe("long lecture speed", () => {
  // محاضرة 20 دقيقة مصطنعة: كلمة كل 0.3 ث تقريبًا، ووقفة بعد كل 6 كلمات، وجملة كل 12 كلمة
  const words: Word[] = [];
  const silences: [number, number][] = [];
  const cues: Cue[] = [];
  let t = 0;
  let sentence: Word[] = [];
  while (t < 1200) {
    const d = 0.2 + ((words.length * 7919) % 30) / 100;
    const w: Word = { w: `w${words.length % 97}`, start: t, end: t + d + 0.05 };
    words.push(w);
    sentence.push(w);
    t += d;
    if (words.length % 12 === 0) {
      w.w += ".";
      w.last = true;
      cues.push({ start: sentence[0].start, end: w.end, text: sentence.map((x) => x.w).join(" ") });
      sentence = [];
    }
    if (words.length % 6 === 0) {
      silences.push([t, t + 0.7]);
      t += 0.7;
    }
  }
  const cuts = silences.map(([s, e]) => [s + 0.15, e - 0.15] as [number, number]);
  it("builds a clip's lines from the words near it, with the same result", () => {
    const ranges: [number, number][] = [
      [0, 40],
      [600.13, 659.9],
      [1150, 1300],
      [1250, 1300], // بعد آخر كلمة: لا أسطر، لا أسطر مقدّرة من الجمل
    ];
    for (const range of ranges)
      for (const opt of [
        { maxWords: 4, maxSecs: 0 },
        { maxWords: null, maxSecs: null },
      ])
        for (const removed of [cuts, []]) {
          expect(clipLines(cues, range, removed, opt, words, silences)).toEqual(exportCues(cues, [range], removed, opt, words, silences));
          expect(clipLines(cues, range, removed, opt, [], silences)).toEqual(exportCues(cues, [range], removed, opt, [], silences));
        }
  }, 20_000);
  it("gives the same clip stats with the file's kept-length index", () => {
    const kept = keptLengthOf(cuts);
    for (const range of [
      [0, 40],
      [634.5, 700],
      [1190, 1200],
    ] as [number, number][]) {
      const a = clipStats(range, silences, cuts);
      const b = clipStats(range, silences, cuts, kept);
      expect(b.after).toBeCloseTo(a.after, 6);
      expect(b.removed).toBeCloseTo(a.removed, 6);
    }
  });
});

describe("undoing an edge move", () => {
  // كما يفعل TopicPanel: الفرق عن المدى المقترح، وكل وضع لحد عبر edgeAt
  const base: [number, number] = [100, 160];
  const restore = (d: [number, number], want: [number, number]) => {
    const cur = adjusted(base, d);
    for (const edge of edgeOrder(cur, want)) d = edgeAt(base, d, edge, want[edge]);
    return adjusted(base, d);
  };
  it("puts both edges back even when the clip moved past its old place", () => {
    const later = edgeAt(base, edgeAt(base, undefined, 1, 400), 0, 380); // 380–400
    const back = restore(later, [100, 160]);
    expect(back[0]).toBeCloseTo(100, 9);
    expect(back[1]).toBeCloseTo(160, 9);
    const earlier = edgeAt(base, edgeAt(base, undefined, 0, 10), 1, 20); // 10–20
    const fwd = restore(earlier, [300, 330]);
    expect(fwd[0]).toBeCloseTo(300, 9);
    expect(fwd[1]).toBeCloseTo(330, 9);
  });
});

describe("frame step from the player's frames", () => {
  const f = (mediaTime: number, presentedFrames: number) => ({ mediaTime, presentedFrames });
  it("reads one frame's length from two frames in a row", () => {
    expect(frameGap(f(1, 10), f(1 + 1 / 30, 11))).toBeCloseTo(1 / 30, 9);
  });
  it("ignores skipped frames, seeks back, the same frame and gaps outside 2–240 fps", () => {
    expect(frameGap(f(1, 10), f(1.1, 12))).toBeNull();
    expect(frameGap(f(5, 10), f(1, 11))).toBeNull();
    expect(frameGap(f(1, 10), f(1, 11))).toBeNull();
    expect(frameGap(f(1, 10), f(2, 11))).toBeNull();
  });
});

describe("sameEdits", () => {
  it("compares pause edits by value, null and empty alike", () => {
    expect(sameEdits(null, undefined)).toBe(true);
    expect(sameEdits(null, {})).toBe(true);
    expect(sameEdits({ "1.000": [1.2, 2] }, { "1.000": [1.2, 2] })).toBe(true);
    expect(sameEdits({ "1.000": [1.2, 2] }, { "1.000": [1.25, 2] })).toBe(false);
    expect(sameEdits({ "1.000": null }, { "1.000": [1.2, 2] })).toBe(false);
    expect(sameEdits({ "1.000": null }, { "2.000": null })).toBe(false);
    expect(sameEdits({ "1.000": null }, null)).toBe(false);
  });
});
