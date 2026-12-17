import { describe, expect, it } from "vitest";
import { notifyText } from "./notifyText";

describe("notifyText (SEC-20)", () => {
  it("escapes markup from a site's title on Linux", () => {
    const title = `<a href="https://evil.example/update">تحديث خامة</a> <img src="https://evil.example/t.png"> R&B`;
    const out = notifyText(title, true);
    expect(out).not.toMatch(/[<>]/);
    expect(out).toBe(
      '&lt;a href="https://evil.example/update"&gt;تحديث خامة&lt;/a&gt; &lt;img src="https://evil.example/t.png"&gt; R&amp;B',
    );
  });
  it("leaves text alone elsewhere", () => {
    expect(notifyText("Tom & Jerry <live>", false)).toBe("Tom & Jerry <live>");
  });
});
