import { describe, expect, it } from "vitest";
import type { TopicRow } from "./components/JobCard";
import { exportCues, timeline, type Cue, type TopicPlan } from "./reels";
import {
  clipStats,
  cueAt,
  cuesOnSource,
  fittingKeys,
  outToSrc,
  parseLineWords,
  rulerStep,
  rulerTicks,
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
    const back = cuesOnSource(out, tl);
    expect(back[0].start).toBe(10);
    expect(back[1].start).toBe(14);
    expect(back[1].end).toBeCloseTo(18, 2);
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
    expect(rulerStep(0.01)).toBe(3600);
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
  it("uses the edited range", () => {
    const clips = studioClips(rows, plans, (k, r) => (k === "0" ? [r[0] + 1, r[1]] : r), String, String);
    expect(clips[0].range).toEqual([1, 40]);
    expect(clips[0].base).toEqual([0, 40]);
  });
  it("picks what fits: whole reels and the parts of split topics", () => {
    expect([...fittingKeys(plans)]).toEqual(["0", "1.0", "1.1"]);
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
