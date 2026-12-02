import { describe, expect, it } from "vitest";
import type { Job } from "./components/JobCard";
import { defaultOptions } from "./components/ConvertView";
import { removalLengths, removalView, topicsView } from "./jobView";
import { keptLength } from "./reels";

const job = (preset: string, extra: Partial<Job> = {}): Job =>
  ({
    id: 1,
    type: "convert",
    state: "done",
    title: "x",
    meta: "",
    convert: { inputs: ["C:/a.mp4"], preset, options: { ...defaultOptions(), silencePad: 0.2, silencePadBefore: 0.1 } },
    markers: [
      [1, 3],
      [10, 12],
    ],
    ...extra,
  }) as unknown as Job;
const info = { duration: 20, video: { codec: "h264" } } as unknown as Parameters<typeof removalView>[1];

describe("jobView", () => {
  it("keeps the same result object while the job and its file info are the same", () => {
    const j = job("detect_silence");
    // فترات جديدة في كل رسم كانت توقف قفز معاينة «بعد الحذف» فوق الصمت
    expect(removalView(j, info)).toBe(removalView(j, info));
    expect(removalView(j, info)).not.toBe(removalView(j, undefined));
    expect(removalView({ ...j }, info)).not.toBe(removalView(j, info));
  });

  it("removes silence with its margins, and the lengths agree with the cuts", () => {
    const j = job("detect_silence");
    const v = removalView(j, info)!;
    expect(v.range).toEqual([0, 20]);
    expect(v.video).toBe(true);
    const removed = v.cuts.reduce((n, [s, e]) => n + (e - s), 0);
    expect(removed).toBeGreaterThan(3);
    expect(removed).toBeLessThan(4);
    const [before, after] = removalLengths(j, info)!;
    expect(before).toBe(20);
    expect(after).toBeCloseTo(20 - removed, 6);
  });

  it("gives nothing to remove for scenes or downloads", () => {
    expect(removalView(job("detect_scenes"), info)).toBeNull();
    expect(removalLengths(job("detect_scenes"), info)).toBeNull();
    expect(topicsView(job("detect_silence"))).toBeNull();
  });

  it("topics: part length matches keptLength on the same cuts", () => {
    const j = job("topics", { topics: [{ start: 0, end: 18, title: "t" }] as unknown as Job["topics"], cues: [] });
    const v = topicsView(j)!;
    expect(v).toBe(topicsView(j));
    expect(v.rows).toHaveLength(1);
    expect(v.plans).toHaveLength(1);
    const cuts = removalView(job("detect_silence"), info)!.cuts;
    for (const r of [
      [0, 18],
      [2, 11],
      [4, 5],
    ] as [number, number][])
      expect(v.partLength(r)).toBeCloseTo(keptLength(r[0], r[1], cuts), 9);
  });
});
