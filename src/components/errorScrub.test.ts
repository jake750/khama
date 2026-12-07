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
  it("matches the home folder in any case and only at a path boundary", () => {
    const out = scrub("c:\\users\\ali\\a.mp4 C:\\Users\\alice\\b.mp4 C:/Users/Ali", "C:\\Users\\ali");
    expect(out).toBe("~\\a.mp4 C:\\Users\\alice\\b.mp4 ~");
  });
  it("keeps the video id and stops at quotes", () => {
    expect(scrub("'https://www.youtube.com/watch?v=abc&pp=SIG':", "")).toBe("'https://www.youtube.com/watch?v=abc&…':");
    expect(scrub("HTTPS://X.COM/a?sig=1", "")).toBe("HTTPS://X.COM/a?…");
  });
  it("leaves text alone without a usable home", () => {
    expect(scrub("plain error", "")).toBe("plain error");
    expect(scrub("C:\\x", "C:\\")).toBe("C:\\x");
  });
});
