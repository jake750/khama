import { api, type ProbeInfo, type QuickInfo } from "./api";

/**
 * معاينات الروابط الأخيرة، مشتركة بين التنزيل والريلز (SPD): كل معاينة تشغّل yt-dlp (ثوانٍ)، والرابط نفسه
 * يُلصق كثيرًا في التبويبين أو يُمسح ثم يعود. نتيجة عمرها أقل من عشر دقائق تُعرض فورًا، ومعاينة جارية للرابط
 * نفسه تُنتظر بدل أن تُلغى بأخرى (`replace` في Rust يلغي السابقة). «أعد المحاولة» وتغيير الكوكيز يطلبان قراءة جديدة.
 */
const TTL_MS = 10 * 60_000;
const MAX = 20;
const done = new Map<string, { at: number; info: ProbeInfo }>();
const running = new Map<string, Promise<ProbeInfo>>();

/** معاينة حديثة للرابط إن وُجدت */
export function cachedProbe(url: string, now = Date.now()): ProbeInfo | null {
  const hit = done.get(url);
  if (!hit) return null;
  if (now - hit.at > TTL_MS) {
    done.delete(url);
    return null;
  }
  return hit.info;
}

/** المعاينة من الذاكرة، أو الجارية للرابط نفسه، أو قراءة جديدة (fresh: تتخطى الذاكرة) */
export function probeShared(url: string, opts: { replace?: boolean; fresh?: boolean } = {}): Promise<ProbeInfo> {
  if (!opts.fresh) {
    const hit = cachedProbe(url);
    if (hit) return Promise.resolve(hit);
    const live = running.get(url);
    if (live) return live;
  }
  const p = api.probe(url, { replace: opts.replace }).then((info) => {
    done.delete(url);
    done.set(url, { at: Date.now(), info });
    while (done.size > MAX) done.delete(done.keys().next().value!);
    return info;
  });
  running.set(url, p);
  const clear = () => {
    if (running.get(url) === p) running.delete(url);
  };
  p.then(clear, clear);
  return p;
}

const quick = new Map<string, Promise<QuickInfo | null>>();

/** العنوان والصورة في أقل من ثانية بينما تكتمل المعاينة (SPD). لا يفشل: بلا نتيجة = null وننتظر المعاينة */
export function quickInfo(url: string): Promise<QuickInfo | null> {
  let p = quick.get(url);
  if (!p) {
    p = api.quickInfo(url).then(
      (q) => q ?? null,
      () => null,
    );
    quick.set(url, p);
    while (quick.size > MAX) quick.delete(quick.keys().next().value!);
    // بلا نتيجة (شبكة مقطوعة مثلًا): المرة القادمة تسأل من جديد
    void p.then((q) => q || quick.delete(url));
  }
  return p;
}

/** للاختبارات */
export function clearProbeCache() {
  done.clear();
  running.clear();
  quick.clear();
}
