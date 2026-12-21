import { beforeEach, describe, expect, it, vi } from "vitest";

const probe = vi.fn();
const quick = vi.fn();
vi.mock("./api", () => ({ api: { probe: (...a: unknown[]) => probe(...a), quickInfo: (...a: unknown[]) => quick(...a) } }));

const { cachedProbe, clearProbeCache, probeShared, quickInfo } = await import("./probeCache");

const info = (title: string) => ({ title }) as never;

describe("probeCache", () => {
  beforeEach(() => {
    clearProbeCache();
    probe.mockReset();
    quick.mockReset();
  });

  it("reads a link once and shares the result", async () => {
    probe.mockResolvedValue(info("a"));
    const [x, y] = await Promise.all([probeShared("u1", { replace: true }), probeShared("u1", { replace: true })]);
    expect(x).toBe(y);
    expect(await probeShared("u1")).toBe(x);
    expect(probe).toHaveBeenCalledTimes(1);
    expect(cachedProbe("u1")).toBe(x);
  });

  it("reads again when asked fresh, and forgets after ten minutes", async () => {
    probe.mockResolvedValueOnce(info("old")).mockResolvedValueOnce(info("new"));
    await probeShared("u2");
    expect((await probeShared("u2", { fresh: true })) as unknown).toEqual({ title: "new" });
    expect(cachedProbe("u2", Date.now() + 11 * 60_000)).toBeNull();
  });

  it("does not keep a failed read", async () => {
    probe.mockRejectedValueOnce({ code: "network" }).mockResolvedValueOnce(info("ok"));
    await expect(probeShared("u3")).rejects.toEqual({ code: "network" });
    expect(cachedProbe("u3")).toBeNull();
    expect((await probeShared("u3")) as unknown).toEqual({ title: "ok" });
  });

  it("asks for the quick title once, never fails, and asks again after no answer", async () => {
    quick.mockResolvedValue({ title: "q" });
    expect(await quickInfo("u4")).toEqual({ title: "q" });
    await quickInfo("u4");
    expect(quick).toHaveBeenCalledTimes(1);
    quick.mockReset();
    quick.mockRejectedValueOnce(new Error("offline")).mockResolvedValueOnce({ title: "back" });
    expect(await quickInfo("u5")).toBeNull();
    await Promise.resolve();
    expect(await quickInfo("u5")).toEqual({ title: "back" });
  });
});
