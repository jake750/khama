import { describe, expect, it } from "vitest";
import { scrub } from "./ErrorBox";

describe("scrub (copied error details)", () => {
  it("hides the home folder and link parameters", () => {
    const raw =
      "ERROR: unable to open C:\\Users\\foura\\Videos\\a.mp4 and C:/Users/foura/x\n" +
      "ERROR: https://drive.google.com/uc?id=1&resourcekey=SECRET failed";
    const out = scrub(raw, "C:\\Users\\foura\\");
    expect(out).not.toContain("foura");
    expect(out).not.toContain("SECRET");
    expect(out).toContain("~\\Videos\\a.mp4");
    expect(out).toContain("~/x");
    expect(out).toContain("https://drive.google.com/uc?…");
  });
  it("leaves text alone without a usable home", () => {
    expect(scrub("plain error", "")).toBe("plain error");
    expect(scrub("C:\\x", "C:\\")).toBe("C:\\x");
  });
});
