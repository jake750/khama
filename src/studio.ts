// استوديو الريلز: حساب الخط الزمني للعرض والمشغّل، بلا React، ليُختبر وحده.
// المقاطع والصمت والترجمة كلها بثواني المصدر؛ «الناتج» = المقطع بعد حذف الصمت منه (كما يُصدَّر).

import type { TopicRow } from "./components/JobCard";
import { keptLength, type Cue, type Range, type TopicKind, type TopicPlan } from "./reels";

/** قطع المصدر المحفوظة بموضعها في الناتج (من reels.timeline) */
export type Piece = { src: Range; at: number };

/** موضع وقت المصدر في الناتج، أو null إن كان في جزء محذوف أو خارج المقطع */
export function srcToOut(tl: Piece[], t: number): number | null {
  for (const p of tl) if (t >= p.src[0] && t < p.src[1]) return p.at + t - p.src[0];
  return null;
}

/** العكس: وقت في الناتج إلى وقته في المصدر. عند حد بين قطعتين يعود أول القطعة التالية، وآخر الناتج آخر قطعة */
export function outToSrc(tl: Piece[], t: number): number | null {
  for (const p of tl) if (t >= p.at - 1e-6 && t < p.at + p.src[1] - p.src[0]) return p.src[0] + Math.max(0, t - p.at);
  const last = tl[tl.length - 1];
  return last && Math.abs(t - (last.at + last.src[1] - last.src[0])) < 1e-6 ? last.src[1] : null;
}

/** السطر الظاهر في وقت ما (الأسطر مرتبة ولا تتداخل) */
export function cueAt(cues: Cue[], t: number): Cue | undefined {
  let lo = 0;
  let hi = cues.length;
  while (lo < hi) {
    const mid = (lo + hi) >> 1;
    if (cues[mid].start <= t) lo = mid + 1;
    else hi = mid;
  }
  const c = cues[lo - 1];
  return c && t < c.end ? c : undefined;
}

/** أسطر الناتج على خط المصدر (لمسار الترجمة تحت الفيديو): سطر يقع كله في المحذوف يسقط */
export function cuesOnSource(cues: Cue[], tl: Piece[]): Cue[] {
  const out: Cue[] = [];
  for (const c of cues) {
    const s = outToSrc(tl, c.start);
    const e = outToSrc(tl, Math.max(c.start, c.end - 1e-3));
    if (s != null && e != null && e > s) out.push({ ...c, start: s, end: e });
  }
  return out;
}

/** ما يُعرض عن المقطع المختار: حدّاه، وطوله، ووقفاته، وما يُحذف منه، وطوله بعد الحذف */
export interface ClipStats {
  start: number;
  end: number;
  length: number;
  /** عدد فترات الصمت المكتشفة داخله (ولو جزئيًا) */
  pauses: number;
  /** مجموع الصمت المكتشف داخله */
  silent: number;
  /** ما يُحذف فعلًا (الصمت بعد ترك الهامشين) */
  removed: number;
  after: number;
}

export function clipStats([start, end]: Range, silences: Range[], cuts: Range[]): ClipStats {
  const inside = silences.filter(([a, b]) => b > start && a < end);
  const silent = inside.reduce((n, [a, b]) => n + Math.max(0, Math.min(b, end) - Math.max(a, start)), 0);
  const after = keptLength(start, end, cuts);
  const length = Math.max(0, end - start);
  return { start, end, length, pauses: inside.length, silent, removed: Math.max(0, length - after), after };
}

/** خطوة المسطرة: أصغر خطوة «مستديرة» تترك بين علامتين `minPx` بكسل على الأقل */
const STEPS = [0.1, 0.2, 0.5, 1, 2, 5, 10, 15, 30, 60, 120, 300, 600, 900, 1800, 3600];
export function rulerStep(pxPerSec: number, minPx = 90): number {
  return STEPS.find((s) => s * pxPerSec >= minPx) ?? STEPS[STEPS.length - 1];
}

/** علامات المسطرة في [from, to] بخطوة `step` */
export function rulerTicks(from: number, to: number, step: number): number[] {
  const out: number[] = [];
  for (let t = Math.ceil(from / step - 1e-9) * step; t <= to + 1e-9; t += step) out.push(Math.round(t * 1000) / 1000 || 0);
  return out;
}

/** يلتصق الوقت بأقرب نقطة (حد صمت، رأس التشغيل…) خلال `tol` ثانية، وإلا يبقى كما هو */
export function snapTime(t: number, points: number[], tol: number): number {
  let best = t;
  let gap = tol;
  for (const p of points) {
    const d = Math.abs(p - t);
    if (d <= gap) [best, gap] = [p, d];
  }
  return best;
}

/** حدود الزووم (بكسل لكل ثانية): من الملف كله في العرض إلى نحو كلمة لكل 40 بكسل، بلا لوحة أعرض من 200 ألف بكسل */
export function zoomLimits(duration: number, view: number): [number, number] {
  const fit = view / Math.max(1, duration);
  const max = Math.max(fit, Math.min(120, 200_000 / Math.max(1, duration)));
  return [fit, max];
}

/** مقطع في الاستوديو: موضوع كامل («3») أو جزء منه («3.1») */
export interface StudioClip {
  key: string;
  /** المدى المقترح، والمدى الآن بعد التعديل */
  base: Range;
  range: Range;
  name: string;
  kind: TopicKind;
  /** رقم الموضوع (من 0) */
  topic: number;
  /** رقم الجزء (من 0)، أو لا شيء لموضوع كامل */
  part?: number;
}

/**
 * كل المواضيع وأجزاؤها مقاطعَ بالترتيب. الجزء «يصلح ريلًا» دائمًا (هكذا اقتُرح)، والموضوع بنوعه.
 * `at` = المدى بعد التعديل، و`title` = عنوان الموضوع (الافتراضي إن كان فارغًا)
 */
export function studioClips(
  rows: TopicRow[],
  plans: TopicPlan[],
  at: (key: string, base: Range) => Range,
  title: (i: number) => string,
  part: (n: number) => string,
): StudioClip[] {
  const out: StudioClip[] = [];
  rows.forEach((r, i) => {
    const plan = plans[i] ?? { kind: r.reel ? "reel" : "no", parts: [] };
    const name = title(i);
    const base: Range = [r.start, r.end];
    out.push({ key: `${i}`, base, range: at(`${i}`, base), name, kind: plan.kind, topic: i });
    plan.parts.forEach((p, k) =>
      out.push({ key: `${i}.${k}`, base: p, range: at(`${i}.${k}`, p), name: `${name} · ${part(k + 1)}`, kind: "reel", topic: i, part: k }),
    );
  });
  return out;
}

/** مفاتيح ما يصلح ريلًا: الموضوع الذي يصلح كما هو، وأجزاء ما يصلح بعد تقسيمه */
export function fittingKeys(plans: TopicPlan[]): Set<string> {
  const keys = new Set<string>();
  plans.forEach((p, i) => {
    if (p.kind === "reel") keys.add(`${i}`);
    if (p.kind === "split") p.parts.forEach((_, k) => keys.add(`${i}.${k}`));
  });
  return keys;
}

/** أقصى عدد كلمات في سطر الترجمة (يُكتب باليد): عدد صحيح من 1 إلى 30، وفارغ أو صفر = بلا حد */
export function parseLineWords(text: string): number | null {
  const n = Math.round(Number(text.replace(/[٠-٩]/g, (d) => String("٠١٢٣٤٥٦٧٨٩".indexOf(d)))));
  return Number.isFinite(n) && n > 0 ? Math.min(30, n) : null;
}

/** باقة الريلز: ما يصلح كله، ملف لكل مقطع، بدون صمت، مع SRT بـ 4 كلمات في السطر، بصيغة المونتاج */
export const REELS_PACK = { join: false, tight: true, subs: true, maxWords: 4, maxSecs: 3.5 } as const;
