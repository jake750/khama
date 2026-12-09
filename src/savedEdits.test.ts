import { describe, expect, test } from "vitest";
import {
  applyTextDiff,
  cleanStore,
  newestFiles,
  pausesFor,
  rememberEdits,
  SAVED_MAX,
  textDiff,
  textFor,
  wordsPrint,
  type SavedEdits,
  type TextDiff,
} from "./savedEdits";
import { editLine } from "./studio";
import type { Range, Word } from "./reels";

const sil: Range[] = [
  [1.25, 2.5],
  [5, 6.2],
];
const w = (text: string, start: number, end: number, last?: boolean): Word => ({ w: text, start, end, ...(last ? { last } : {}) });
const words: Word[] = [
  w("what", 0, 0.4),
  w("are", 0.4, 0.6),
  w("seven", 0.6, 1),
  w("tips", 1, 1.25, true),
  w("let's", 2.5, 2.8),
  w("find", 2.8, 3.1),
  w("out", 3.1, 3.6, true),
  w("the", 6.2, 6.4),
  w("first", 6.4, 6.8),
  w("tip", 6.8, 7.2, true),
];

describe("saved pause edits", () => {
  test("come back for the same file and pauses", () => {
    const saved = rememberEdits({}, "C:/v/a.mp4", { pauses: { "1.250": null, "5.000": [5.2, 5.9] } }, 1);
    expect(pausesFor(saved, "C:/v/a.mp4", sil)).toEqual({ "1.250": null, "5.000": [5.2, 5.9] });
    expect(pausesFor(saved, "C:/v/b.mp4", sil)).toBeUndefined();
  });

  test("a pause that is gone (the file changed) is dropped", () => {
    const saved = rememberEdits({}, "a", { pauses: { "1.250": null, "9.000": null } }, 1);
    expect(pausesFor(saved, "a", sil)).toEqual({ "1.250": null });
    expect(pausesFor(saved, "a", [[3, 4]])).toBeUndefined();
  });

  test("empty edits remove the file, and bad values are ignored", () => {
    let saved = rememberEdits({}, "a", { pauses: { "1.250": null } }, 1);
    saved = rememberEdits(saved, "a", { pauses: null }, 2);
    expect(saved).toEqual({});
    const bad = { a: { at: 1, edits: { "1.250": "x", "5.000": [5.1, Number.NaN] } } } as unknown as SavedEdits;
    expect(pausesFor(bad, "a", sil)).toBeUndefined();
  });

  test("only the most recently used files are kept", () => {
    let saved: SavedEdits = {};
    for (let i = 0; i <= SAVED_MAX; i++) saved = rememberEdits(saved, `f${i}`, { pauses: { "1.250": null } }, i);
    expect(Object.keys(saved)).toHaveLength(SAVED_MAX);
    expect(saved.f0).toBeUndefined();
    expect(saved[`f${SAVED_MAX}`]).toBeDefined();
  });

  test("the 0.3.55 shape (pauses only) still reads", () => {
    const old = { a: { at: 1, edits: { "1.250": null } } } as SavedEdits;
    expect(pausesFor(old, "a", sil)).toEqual({ "1.250": null });
    expect(textFor(old, "a", words)).toBeUndefined();
  });
});

describe("saved text edits", () => {
  test("a diff holds only what changed and rebuilds the edited words", () => {
    let edited = editLine(words, sil, [0, 1.25], "what are SEVEN tips", "what are seven tips");
    edited = editLine(edited, sil, [2.5, 3.6], "let's find it all out", "let's find out");
    const diff = textDiff(words, edited)!;
    const stored = diff.ops.flatMap((o) => o[2]).map((x) => x.w);
    expect(stored).toContain("SEVEN");
    expect(stored).toEqual(expect.arrayContaining(["it", "all", "out"]));
    // ما لم يتغيّر لا يُحفظ
    for (const kept of ["what", "are", "tips", "the", "first", "tip"]) expect(stored).not.toContain(kept);
    expect(applyTextDiff(words, diff)).toEqual(edited);
    expect(textDiff(words, words)).toBeNull();
  });

  test("deleted lines and lines at the edges come back", () => {
    for (const edited of [
      editLine(words, sil, [0, 1.25], "", "what are seven tips"),
      editLine(words, sil, [6.2, 7.2], "the last tip", "the first tip"),
      [...words.slice(0, 3), ...words.slice(5)],
      [w("so", 0, 0.1), ...words],
    ]) {
      const diff = textDiff(words, edited)!;
      expect(applyTextDiff(words, diff)).toEqual(edited);
    }
  });

  test("repeated words keep their order", () => {
    const base = [w("no", 0, 0.2), w("no", 0, 0.2), w("yes", 0.2, 0.5)];
    const edited = [w("no", 0, 0.2), w("yes", 0.2, 0.5), w("no", 0, 0.2)];
    expect(applyTextDiff(base, textDiff(base, edited)!)).toEqual(edited);
  });

  test("not applied when the analysis words changed", () => {
    const edited = editLine(words, sil, [6.2, 7.2], "the best tip", "the first tip");
    const saved = rememberEdits({}, "a", { text: textDiff(words, edited) }, 1);
    expect(textFor(saved, "a", words)).toEqual(edited);
    const moved = words.map((x, i) => (i === 2 ? { ...x, end: 1.01 } : x));
    expect(wordsPrint(moved)).not.toBe(wordsPrint(words));
    expect(textFor(saved, "a", moved)).toBeUndefined();
    expect(textFor(saved, "a", words.slice(1))).toBeUndefined();
  });

  test("text and pauses are kept side by side, and bad data is ignored", () => {
    const edited = editLine(words, sil, [6.2, 7.2], "the best tip", "the first tip");
    let saved = rememberEdits({}, "a", { text: textDiff(words, edited) }, 1);
    saved = rememberEdits(saved, "a", { pauses: { "1.250": null } }, 2);
    expect(saved.a.text && saved.a.edits).toBeTruthy();
    saved = rememberEdits(saved, "a", { text: null }, 3);
    expect(saved.a.text).toBeUndefined();
    expect(saved.a.edits).toEqual({ "1.250": null });
    const base = wordsPrint(words);
    expect(applyTextDiff(words, { base, ops: [[5, 2, []]] })).toBeUndefined();
    expect(applyTextDiff(words, { base, ops: [[0, 1, [{ w: 3 } as unknown as Word]]] })).toBeUndefined();
    expect(applyTextDiff(words, { base, ops: [[0, 99, []]] })).toBeUndefined();
  });
});

describe("damaged or full storage", () => {
  test("entries that are not saved files are dropped on read, so later saves still work", () => {
    const raw: Record<string, unknown> = { bad: null, list: [1, 2], old: { edits: { "1.250": null } } };
    for (let i = 0; i < SAVED_MAX; i++) raw[`f${i}`] = { at: i + 1, edits: { "1.250": null } };
    const clean = cleanStore(raw);
    expect(clean.bad).toBeUndefined();
    expect(clean.list).toBeUndefined();
    expect(clean.old.at).toBe(0);
    // كان ترتيب الملفات بعد الخمسين يرمي خطأ على null
    const next = rememberEdits(clean, "new", { pauses: { "5.000": null } }, 1e9);
    expect(Object.keys(next)).toHaveLength(SAVED_MAX);
    expect(next.new).toBeDefined();
    expect(next.old).toBeUndefined();
    expect(cleanStore("x")).toEqual({});
    expect(cleanStore([{}])).toEqual({});
  });

  test("a damaged step in a saved text edit is ignored instead of throwing", () => {
    const base = wordsPrint(words);
    for (const ops of [[null], [[0, 1]], [[0.5, 1, []]], ["abc"]] as unknown as TextDiff["ops"][])
      expect(applyTextDiff(words, { base, ops })).toBeUndefined();
  });

  test("when storage is full the newest files are kept", () => {
    const store = { a: { at: 1 }, b: { at: 3 }, c: { at: 2 } } as SavedEdits;
    expect(Object.keys(newestFiles(store, 2)).sort()).toEqual(["b", "c"]);
    expect(newestFiles(store, 0)).toEqual({});
  });
});
