import { describe, expect, test } from "vitest";
import { pausesFor, rememberPauses, SAVED_PAUSES_MAX, type SavedPauses } from "./savedPauses";
import type { Range } from "./reels";

const sil: Range[] = [
  [1.25, 2.5],
  [5, 6.2],
];

describe("saved pause edits", () => {
  test("come back for the same file and pauses", () => {
    const saved = rememberPauses({}, "C:/v/a.mp4", { "1.250": null, "5.000": [5.2, 5.9] }, 1);
    expect(pausesFor(saved, "C:/v/a.mp4", sil)).toEqual({ "1.250": null, "5.000": [5.2, 5.9] });
    expect(pausesFor(saved, "C:/v/b.mp4", sil)).toBeUndefined();
  });

  test("a pause that is gone (the file changed) is dropped", () => {
    const saved = rememberPauses({}, "a", { "1.250": null, "9.000": null }, 1);
    expect(pausesFor(saved, "a", sil)).toEqual({ "1.250": null });
    expect(pausesFor(saved, "a", [[3, 4]])).toBeUndefined();
  });

  test("empty edits remove the file, and bad values are ignored", () => {
    let saved = rememberPauses({}, "a", { "1.250": null }, 1);
    saved = rememberPauses(saved, "a", null, 2);
    expect(saved).toEqual({});
    const bad = { a: { at: 1, edits: { "1.250": "x", "5.000": [5.1, Number.NaN] } } } as unknown as SavedPauses;
    expect(pausesFor(bad, "a", sil)).toBeUndefined();
  });

  test("only the most recently used files are kept", () => {
    let saved: SavedPauses = {};
    for (let i = 0; i <= SAVED_PAUSES_MAX; i++) saved = rememberPauses(saved, `f${i}`, { "1.250": null }, i);
    expect(Object.keys(saved)).toHaveLength(SAVED_PAUSES_MAX);
    expect(saved.f0).toBeUndefined();
    expect(saved[`f${SAVED_PAUSES_MAX}`]).toBeDefined();
  });
});
