import { describe, expect, it } from "vitest";
import { createStable } from "./stable";

describe("createStable", () => {
  it("keeps one identity per name and always calls the latest function", () => {
    const s = createStable();
    const save = s.wrap("save");
    s.set({ save: (n: number) => n + 1 });
    expect(save(1)).toBe(2);
    s.set({ save: (n: number) => n * 10 });
    expect(s.wrap("save")).toBe(save);
    expect(save(1)).toBe(10);
  });

  it("does nothing when the action is no longer available", () => {
    const s = createStable();
    const run = s.wrap("run");
    s.set({ run: undefined });
    expect(run()).toBeUndefined();
  });
});
