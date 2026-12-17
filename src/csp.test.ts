import { describe, expect, it } from "vitest";
import conf from "../src-tauri/tauri.conf.json";

// SEC-8: ما لا يرثه من default-src يُقفل صراحة. base-uri وform-action لا يرجعان إليه أبدًا، فوسم <base> أو
// <form> محقون كان يغيّر وجهة الروابط النسبية أو يرسل الحقول إلى أي موقع حتى بلا سكربت
describe("content security policy", () => {
  const csp = (conf as { app: { security: { csp: string } } }).app.security.csp;
  const rule = (name: string) =>
    csp
      .split(";")
      .map((r) => r.trim())
      .find((r) => r.startsWith(`${name} `));

  it("closes what default-src does not cover", () => {
    expect(rule("base-uri")).toBe("base-uri 'none'");
    expect(rule("form-action")).toBe("form-action 'none'");
    expect(rule("object-src")).toBe("object-src 'none'");
  });

  it("keeps scripts and connections to the app and GitHub only", () => {
    expect(rule("script-src")).toBeUndefined();
    expect(rule("default-src")).toBe("default-src 'self' ipc: http://ipc.localhost");
    expect(rule("connect-src")).toBe("connect-src 'self' ipc: http://ipc.localhost https://api.github.com");
  });
});
