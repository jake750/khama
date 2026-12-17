import { describe, expect, it } from "vitest";
import {
  adjusted,
  edgeAt,
  judgeClips,
  nudged,
  pruneParts,
  restoreParts,
  rangeText,
  removedSilences,
  selectedClips,
  silenceCuts,
  summaryOf,
  topicMarkers,
  topicRows,
  topicsText,
} from "./topics";

const topics = [
  { start: 0, end: 40, title: "a · b", text: "first" },
  { start: 40, end: 200, title: "c", text: "second" },
];
const silences: [number, number][] = [
  [10, 20],
  [38, 42],
  [100, 100.2],
];

describe("تحليل المواضيع", () => {
  it("يقص الصمت على حدود الموضوع ويبقي الحافة", () => {
    expect(silenceCuts(silences, 0.5, 0, 40)).toEqual([
      [10.5, 19.5],
      [38.5, 40],
    ]);
    // صمت أقصر من الحافتين لا يُحذف
    expect(silenceCuts([[100, 100.2]], 0.15)).toEqual([]);
  });

  it("المدة بعد حذف الصمت تحدد الريل", () => {
    const rows = topicRows(topics, silences, 0.5, [15, 90]);
    expect(rows[0].before).toBe(40);
    expect(rows[0].after).toBeCloseTo(40 - 9 - 1.5);
    expect(rows[0].reel).toBe(true);
    expect(rows[1].after).toBeCloseTo(160 - 1.5);
    expect(rows[1].reel).toBe(false);
  });

  it("ينسخ سطرًا لكل موضوع بأعمدة", () => {
    const text = topicsText(topicRows(topics, [], 0, [15, 90]), "Reel");
    const lines = text.split("\n");
    expect(lines).toHaveLength(2);
    expect(lines[0].split("\t")).toEqual(["0:00", "0:40", "0:40", "0:40", "Reel", "a · b", "first"]);
    expect(lines[1].split("\t")[4]).toBe("");
  });

  it("يجعل المواضيع علامات بأسمائها وألوان صلاحيتها (R3-F11)", () => {
    const rows = topicRows([...topics, { start: 200, end: 210, title: " ", text: "" }], [], 0, [15, 90]);
    const marks = topicMarkers(
      rows,
      [
        { kind: "reel", parts: [] },
        {
          kind: "split",
          parts: [
            [40, 100],
            [100, 160],
          ],
        },
      ],
      { topic: (n) => `Topic ${n}`, part: (n) => `Part ${n}`, kind: { reel: "Reel", split: "Split", no: "No" } },
    );
    expect(marks.map((m) => [m.name, m.start, m.end, m.color])).toEqual([
      ["a · b", 0, 40, "Green"],
      ["c", 40, 200, "Yellow"],
      ["c · Part 1", 40, 100, "Green"],
      ["c · Part 2", 100, 160, "Green"],
      // بلا عنوان ولا خطة: برقمه، ولا يصلح (أقصر من الريل)
      ["Topic 3", 200, 210, "Red"],
    ]);
    expect(marks[0].note).toBe("Reel · 0:40 · first");
    expect(marks[4].note).toBe("No · 0:10");
  });

  it("يقدّم حدّي المقطع ويؤخرهما بنصف ثانية دون أن ينقلبا (R3-U5)", () => {
    const base: [number, number] = [0.2, 2];
    let d = nudged(base, undefined, 0, -0.5);
    // البداية لا تقل عن صفر
    expect(adjusted(base, d)).toEqual([0, 2]);
    d = nudged(base, d, 1, 0.5);
    expect(adjusted(base, d)).toEqual([0, 2.5]);
    // البداية لا تتجاوز النهاية ناقص نصف ثانية
    for (let n = 0; n < 10; n++) d = nudged(base, d, 0, 0.5);
    expect(adjusted(base, d)).toEqual([2, 2.5]);
    for (let n = 0; n < 10; n++) d = nudged(base, d, 1, -0.5);
    expect(adjusted(base, d)).toEqual([2, 2.5]);
  });

  it("يضع الحد حيث سُحب على التايم لاين، بالقيود نفسها", () => {
    const base: [number, number] = [10, 40];
    let d = edgeAt(base, undefined, 0, 12.3);
    expect(adjusted(base, d)).toEqual([12.3, 40]);
    d = edgeAt(base, d, 1, 35);
    expect(adjusted(base, d)).toEqual([12.3, 35]);
    // لا يتجاوز الحد الآخر، ولا يقل عن صفر
    expect(adjusted(base, edgeAt(base, d, 0, 50))).toEqual([34.5, 35]);
    expect(adjusted(base, edgeAt(base, d, 0, -3))).toEqual([0, 35]);
  });

  it("يسمّي المقاطع المختارة بعناوينها بعد التعديل (R3-U5)", () => {
    const rows = topicRows(topics, [], 0, [15, 90]);
    const plans = [
      { kind: "reel" as const, parts: [] },
      {
        kind: "split" as const,
        parts: [
          [40, 100],
          [100, 160],
        ] as [number, number][],
      },
    ];
    const clips = selectedClips(
      rows,
      plans,
      new Set(["1.1", "0"]),
      (key, r) => (key === "0" ? [r[0], r[1] + 0.5] : r),
      (i) => (i === 0 ? " الصبر " : "c"),
      (n) => `جزء ${n}`,
    );
    expect(clips).toEqual([
      { range: [0, 40.5], name: "الصبر" },
      { range: [100, 160], name: "c · جزء 2" },
    ]);
  });

  it("يحذف الصمت بهامشي الكلام من خيارات التحليل", () => {
    expect(removedSilences(silences, null)).toEqual(silenceCuts(silences, 0.15, 0, Infinity, 0.15));
    expect(removedSilences([[10, 20]], { silencePad: 1, silencePadBefore: null })).toEqual([[11, 19]]);
    expect(removedSilences([[10, 20]], { silencePad: 1, silencePadBefore: 2 })).toEqual([[11, 18]]);
    expect(removedSilences(undefined)).toEqual([]);
  });
});

describe("قائمة المواضيع (RV)", () => {
  it("يحسب الطول بعد الحذف كما يصنّف التقسيم، ولو تداخلت فترات الحذف", () => {
    // فترتان متداخلتان (5 ث فعلية): كانتا تُطرحان 8 ث فيصير الموضوع أقصر من الريل
    const rows = topicRows([{ start: 0, end: 20, title: "", text: "" }], [], 0, [15, 90], 0, [
      [2, 6],
      [3, 7],
    ]);
    expect(rows[0].after).toBeCloseTo(15);
    expect(rows[0].reel).toBe(true);
  });
  it("لا يكسر أعمدة الجدول بـ Tab أو سطر جديد داخل العنوان والنص", () => {
    const rows = topicRows([{ start: 0, end: 40, title: "a\tb", text: "line 1\r\nline 2" }], [], 0, [15, 90]);
    const line = topicsText(rows, "Reel");
    expect(line.split("\n")).toHaveLength(1);
    expect(line.split("\t").slice(5)).toEqual(["a b", "line 1 line 2"]);
  });

  it("judges a clip's kind by its edges now (RV-55, RV-56)", () => {
    const rows = [
      { start: 0, end: 30 },
      { start: 100, end: 250 },
      { start: 400, end: 410 },
    ];
    const plans = [
      { kind: "reel" as const, parts: [] },
      {
        kind: "split" as const,
        parts: [
          [100, 180],
          [180, 250],
        ] as [number, number][],
      },
      { kind: "no" as const, parts: [], reason: "short" as const },
    ];
    const len = ([s, e]: [number, number]) => e - s;
    const reel: [number, number] = [15, 90];
    // بلا تعديل: كما صنّفه planTopic
    expect([...judgeClips(rows, plans, {}, len, reel).fitting]).toEqual(["0", "1.0", "1.1"]);
    const j = judgeClips(rows, plans, { "0": [0, 100], "1": [0, -80], "2": [0, 20], "1.1": [0, 50] }, len, reel);
    // مُدّ إلى 130 ث: لا يصلح (طويل)، وقُصّ إلى 70 ث: يصلح كاملًا، ومُدّ إلى 30 ث: يصلح
    expect(j.plans.map((p) => p.kind)).toEqual(["no", "reel", "reel"]);
    expect(j.plans[0].reason).toBe("long");
    // الموضوع يصلح كاملًا فلا تدخل أجزاؤه، ولا جزء مُدّ فوق الحد
    expect([...j.fitting]).toEqual(["1", "2"]);
    const k = judgeClips(rows, plans, { "1.1": [0, 50] }, len, reel);
    expect([...k.fitting]).toEqual(["0", "1.0"]);
  });

  it("drops edits of parts that changed since they were made (RV-60)", () => {
    const plans = [
      { kind: "split" as const, parts: [[0, 50] as [number, number], [50, 100] as [number, number]] },
      { kind: "split" as const, parts: [[200, 260] as [number, number]] },
    ];
    const edits = {
      shift: { "0": [1, 0] as [number, number], "0.1": [0, 5] as [number, number], "1.0": [2, 0] as [number, number] },
      picked: ["0.1", "1.0"],
    };
    // أجزاء الموضوع الأول تغيّرت (مدة ريل أخرى)، والثاني كما هو
    const saved = [
      [
        [0, 40],
        [40, 100],
      ] as [number, number][],
      [[200, 260]] as [number, number][],
    ];
    const out = pruneParts(edits, saved, plans);
    expect(out.shift).toEqual({ "0": [1, 0], "1.0": [2, 0] });
    expect(out.picked).toEqual(["1.0"]);
    // نفس الأجزاء أو تعديلات قديمة بلا أجزاء محفوظة: كما هي
    expect(
      pruneParts(
        edits,
        plans.map((p) => p.parts),
        plans,
      ),
    ).toBe(edits);
    expect(pruneParts(edits, undefined, plans)).toBe(edits);
  });

  it("brings back part edits when the parts come back (undo of a kept pause)", () => {
    type R = [number, number];
    const first = [{ kind: "split" as const, parts: [[0, 50] as R, [50, 100] as R] }];
    const other = [{ kind: "split" as const, parts: [[0, 36] as R, [36, 66] as R, [66, 100] as R] }];
    const stash = new Map();
    const edits = { shift: { "0.1": [0, 5] as R }, picked: ["0.1"] };
    // إبقاء وقفة: أجزاء أخرى، فتسقط حدود 0.1 واختياره
    const a = restoreParts(
      pruneParts(
        edits,
        first.map((p) => p.parts),
        other,
      ),
      edits,
      first.map((p) => p.parts),
      other,
      stash,
    );
    expect(a).toEqual({ shift: {}, picked: [] });
    // تراجع: الأجزاء الأولى ترجع ومعها ما سقط
    const b = restoreParts(
      pruneParts(
        a,
        other.map((p) => p.parts),
        first,
      ),
      a,
      other.map((p) => p.parts),
      first,
      stash,
    );
    expect(b).toEqual(edits);
    // بلا تغيير في الأجزاء: كما هي
    expect(
      restoreParts(
        edits,
        edits,
        first.map((p) => p.parts),
        first,
        stash,
      ),
    ).toBe(edits);
  });

  it("takes a moved clip's text from its range now (RV-58)", () => {
    const cues = [
      { start: 0, end: 4, text: "one" },
      { start: 4, end: 10, text: "two" },
      { start: 10, end: 12, text: "three" },
    ];
    // البداية في وسط الجملة الثانية بعد منتصفها: لا تُحسب، وقبل منتصفها: تُحسب
    expect(rangeText(cues, [8, 12])).toBe("three");
    expect(rangeText(cues, [6, 12])).toBe("two three");
    expect(summaryOf("short")).toBe("short");
    expect(summaryOf("aaa bbb ccc", 9)).toBe("aaa bbb…");
  });
});
