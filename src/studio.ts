// استوديو الريلز: حساب الخط الزمني للعرض والمشغّل، بلا React، ليُختبر وحده.
// المقاطع والصمت والترجمة كلها بثواني المصدر؛ «الناتج» = المقطع بعد حذف الصمت منه (كما يُصدَّر).

import type { TopicRow } from "./components/JobCard";
import {
  AUTO_SECS,
  estimateWords,
  exportCues,
  keptLength,
  silenceCuts,
  silenceKey,
  trimToSilences,
  type Cue,
  type LineOptions,
  type Range,
  type SilenceEdits,
  type TopicKind,
  type TopicPlan,
  type Word,
} from "./reels";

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

/** مدى كل سطر من أسطر الناتج على خط المصدر (لمسار الترجمة تحت الفيديو ولتعديله)، وnull لسطر يقع كله في المحذوف */
export function lineSpans(cues: Cue[], tl: Piece[]): (Range | null)[] {
  return cues.map((c) => {
    const s = outToSrc(tl, c.start);
    const e = outToSrc(tl, Math.max(c.start, c.end - 1e-3));
    return s != null && e != null && e > s ? [s, e] : null;
  });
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

/**
 * `kept` يحسب ما يبقى بعد الحذف: keptLengthOf(cuts) مرة للملف كله. بدونه تُنسخ الفترات وتُرتَّب في كل سؤال،
 * وكان ذلك ~2 ms لكل مقطع في محاضرة ساعة، تتكرر لكل مقاطع القائمة مع كل حركة لحد مقطع
 */
export function clipStats(
  [start, end]: Range,
  silences: Range[],
  cuts: Range[],
  kept: (s: number, e: number) => number = (s, e) => keptLength(s, e, cuts),
): ClipStats {
  const inside = silences.filter(([a, b]) => b > start && a < end);
  const silent = inside.reduce((n, [a, b]) => n + Math.max(0, Math.min(b, end) - Math.max(a, start)), 0);
  const after = kept(start, end);
  const length = Math.max(0, end - start);
  return { start, end, length, pauses: inside.length, silent, removed: Math.max(0, length - after), after };
}

/** هامش ما يُؤخذ حول المقطع (ث): كلمة تبدأ قبله بقليل أو وقفة على حده تغيّر أول سطر فيه */
const NEAR = 5;

/**
 * ما يقع قرب المدى من كلمات أو جمل أو وقفات (مرتبة أو لا): حساب أسطر مقطع واحد لا يحتاج غيره.
 * exportCues على كلمات محاضرة ساعة كلها كان 10–40 ms مع كل حركة لحد المقطع، وعلى ما حوله ~1 ms، بالنتيجة نفسها
 */
export function nearRange<T extends { start: number; end: number }>(items: T[], [start, end]: Range, margin = NEAR): T[] {
  return items.filter((x) => x.end > start - margin && x.start < end + margin);
}
export function silencesNear(silences: Range[], [start, end]: Range, margin = NEAR): Range[] {
  return silences.filter(([s, e]) => e > start - margin && s < end + margin);
}

/**
 * أسطر ترجمة مقطع واحد كما يصدّرها exportCues، من الكلمات والجمل والوقفات القريبة منه وحدها.
 * بلا كلمة قربه وفي الملف كلمات: لا أسطر (كما في exportCues)، لا أسطر مقدّرة من الجمل
 */
export function clipLines(cues: Cue[], range: Range, cuts: Range[], opt: LineOptions, words: Word[] | undefined, silences: Range[]): Cue[] {
  const near = words?.length ? nearRange(words, range) : words;
  if (words?.length && !near?.length) return [];
  return exportCues(nearRange(cues, range), [range], silencesNear(cuts, range), opt, near, silencesNear(silences, range));
}

/** خطوة المسطرة: أصغر خطوة «مستديرة» تترك بين علامتين `minPx` بكسل على الأقل.
 * حتى 6 ساعات: بث من 10 ساعات في نافذة ضيقة كانت تتراكب أرقامه بخطوة ساعة */
const STEPS = [0.1, 0.2, 0.5, 1, 2, 5, 10, 15, 30, 60, 120, 300, 600, 900, 1800, 3600, 7200, 14400, 21600];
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
 * كل المواضيع وأجزاؤها مقاطعَ بالترتيب، والموضوع بنوعه. جزء موضوع يُقسم «يصلح ريلًا» إن كان في `fitting`
 * (`judgeClips(...).fitting`، بالحدود بعد السحب)، وإلا «لا يصلح»: جزء مُدّ فوق أطول ريل كان يبقى «ريل».
 * بلا `fitting` (أو جزء موضوع غير مقسوم) يبقى «يصلح» كما اقتُرح.
 * `at` = المدى بعد التعديل، و`title` = عنوان الموضوع (الافتراضي إن كان فارغًا)
 */
export function studioClips(
  rows: TopicRow[],
  plans: TopicPlan[],
  at: (key: string, base: Range) => Range,
  title: (i: number) => string,
  part: (n: number) => string,
  fitting?: Set<string>,
): StudioClip[] {
  const out: StudioClip[] = [];
  rows.forEach((r, i) => {
    const plan = plans[i] ?? { kind: r.reel ? "reel" : "no", parts: [] };
    const name = title(i);
    const base: Range = [r.start, r.end];
    out.push({ key: `${i}`, base, range: at(`${i}`, base), name, kind: plan.kind, topic: i });
    plan.parts.forEach((p, k) => {
      const key = `${i}.${k}`;
      const kind = fitting && plan.kind === "split" && !fitting.has(key) ? "no" : "reel";
      out.push({ key, base: p, range: at(key, p), name: `${name} · ${part(k + 1)}`, kind, topic: i, part: k });
    });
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

/**
 * أقصى عدد كلمات في سطر الترجمة (يُكتب باليد): عدد صحيح من 1 إلى 30، وفارغ أو صفر = بلا حد.
 * الأرقام العربية (٠–٩) والفارسية (۰–۹، من لوحة المفاتيح الفارسية والأردية) تُقرأ كالغربية
 */
export function parseLineWords(text: string): number | null {
  const western = text.replace(/[٠-٩۰-۹]/g, (d) => String((d.charCodeAt(0) - (d >= "۰" ? 0x06f0 : 0x0660)) % 10));
  const n = Math.round(Number(western));
  return Number.isFinite(n) && n > 0 ? Math.min(30, n) : null;
}

/**
 * باقة الريلز: ما يصلح كله، ملف لكل مقطع، بدون صمت، مع SRT بـ 4 كلمات في السطر ومدة تلقائية
 * (السطر ينتهي حين يسكت المتكلم)، بصيغة المونتاج
 */
export const REELS_PACK = { join: false, tight: true, subs: true, maxWords: 4, maxSecs: AUTO_SECS } as const;

// ======================= تعديل وقفة بعينها =======================

/** حال وقفة: ما يُحذف منها الآن، ومن أين جاء (الهامشان المعتادان، أو تبقى، أو ما اختاره المستخدم) */
export interface PauseState {
  key: string;
  sil: Range;
  /** ما يُحذف منها، أو null إن بقيت كلها */
  cut: Range | null;
  /** ما يُحذف بالهامشين المعتادين (للرجوع إليه) */
  auto: Range | null;
  kind: "auto" | "kept" | "custom";
  removed: number;
}

/**
 * القص داخل الوقفة كما يقصّه التصدير (editedCuts): الطرفان داخلها، وما لا يزيد على 0.01 ث لا يُحذف.
 * كان الطرف الأول يُحدّ من جهة واحدة، فقص محفوظ لوقفة قصرت (حد صمت آخر) يظهر بطول سالب ومقبضين خارجها
 */
function cutInside(raw: Range | null | undefined, [s, e]: Range): Range | null {
  if (!raw) return null;
  const a = Math.min(Math.max(raw[0], s), e);
  const b = Math.min(Math.max(raw[1], s), e);
  return b - a > 0.01 ? [a, b] : null;
}

export function pauseState(sil: Range, edits: SilenceEdits | null | undefined, [after, before]: [number, number]): PauseState {
  const key = silenceKey(sil);
  const auto = silenceCuts([sil], after, 0, Infinity, before)[0] ?? null;
  const edited = !!edits && key in edits;
  const cut = cutInside(edited ? edits![key] : auto, sil);
  const kind = !edited ? "auto" : cut ? "custom" : "kept";
  return { key, sil, cut, auto, kind, removed: cut ? cut[1] - cut[0] : 0 };
}

/** وقفة أقصر من الهامشين: لا يُحذف منها شيء أصلًا، فـ«أبقِها» لا تغيّر فيها شيئًا */
export const pauseTooShort = (p: PauseState) => !p.auto && p.kind !== "custom";

/** ثوانٍ بكسر واحد للعرض («1.6 ث») */
export const tenths = (v: number) => Math.round(v * 10) / 10;

/** الوقفات التي تتقاطع مع المدى (بأرقامها في القائمة) */
export function pausesIn([start, end]: Range, silences: Range[]): number[] {
  const out: number[] = [];
  silences.forEach(([s, e], i) => e > start && s < end && out.push(i));
  return out;
}

/** أقصر ما يُحذف من وقفة بالسحب (ث) */
const MIN_PAUSE_CUT = 0.05;

/** يحرّك حد ما يُحذف من وقفة (0 البداية، 1 النهاية) إلى t، داخل الوقفة وبطول أدنى */
export function movePauseEdge(sil: Range, cut: Range, edge: 0 | 1, t: number): Range {
  // والحد لا يخرج من الوقفة ولو كان القص أقصر من الحد الأدنى (قص محفوظ لوقفة قصرت)
  const inside = (v: number) => Math.min(Math.max(v, sil[0]), sil[1]);
  if (edge === 0) return [inside(Math.min(Math.max(t, sil[0]), cut[1] - MIN_PAUSE_CUT)), cut[1]];
  return [cut[0], inside(Math.max(Math.min(t, sil[1]), cut[0] + MIN_PAUSE_CUT))];
}

/** تعديلات وقفات متساوية بالقيمة (null وقائمة فارغة سواء): السحب يصنع نسخة جديدة ولو لم يتغيّر شيء */
export function sameEdits(a: SilenceEdits | null | undefined, b: SilenceEdits | null | undefined): boolean {
  const ka = Object.keys(a ?? {});
  if (ka.length !== Object.keys(b ?? {}).length) return false;
  return ka.every((k) => {
    const x = a![k];
    const y = b?.[k];
    if (x === null || y === null || y === undefined) return x === y;
    return Math.abs(x[0] - y[0]) < 1e-6 && Math.abs(x[1] - y[1]) < 1e-6;
  });
}

/**
 * تعديلات الوقفات بعد تغيير وقفة: `cut` ما يُحذف منها، وnull = تبقى، وundefined = الهامشان المعتادان.
 * ما يساوي المعتاد لا يُحفظ تعديلًا، والقائمة الفارغة null
 */
export function withPause(
  edits: SilenceEdits | null | undefined,
  sil: Range,
  cut: Range | null | undefined,
  pads: [number, number],
): SilenceEdits | null {
  const key = silenceKey(sil);
  const next: SilenceEdits = { ...edits };
  const auto = pauseState(sil, null, pads).auto;
  // «أبقِها» لوقفة لا يُحذف منها شيء بالهامشين ليست تعديلًا: كانت تُحفظ وتُظهر «أرجع كل الوقفات» بلا فرق
  const same = cut === null ? !auto : !!cut && !!auto && Math.abs(cut[0] - auto[0]) < 1e-3 && Math.abs(cut[1] - auto[1]) < 1e-3;
  if (cut === undefined || same) delete next[key];
  else next[key] = cut;
  return Object.keys(next).length ? next : null;
}

// ======================= تعديل نص الترجمة =======================

/** الكلمات التي يُعدَّل نصها: وقت كل كلمة إن وُجد، وإلا مقدّرة من الجمل (كما يبني التصدير أسطره) */
export function editableWords(cues: Cue[] | undefined, words: Word[] | undefined): Word[] {
  return words?.length ? words : (cues ?? []).flatMap(estimateWords);
}

/** نص السطر كما يُقارن: المسافات الزائدة لا تُعدّ تعديلًا */
export const lineText = (text: string) => text.split(/\s+/).filter(Boolean).join(" ");

/**
 * حد سرعة القراءة بالحروف في الثانية: 20 أعلى سرعة جرّبها Szarkowska وGerber-Morón (2018) وتابعها
 * أغلب المشاهدين في تجربة تتبّع العين. فوقها يُنبَّه السطر ولا يُغيَّر.
 */
export const FAST_CPS = 20;

// التشكيل والتطويل (كما كان)، وعلامات المصحف الصغيرة فوق الحروف وتحتها (ۖ ۗ ۚ…، كلها Mn)،
// وعلامات الاتجاه والوصل غير المرئية (Cf): لا تُقرأ حرفًا، وكانت ترفع سرعة سطر فيه آية مشكولة فوق الحد
const UNREAD = /[\p{Mn}\p{Cf}\u0640]/gu;

/**
 * سرعة قراءة السطر: الحروف مع المسافات (كما في أدلة الترجمة)، بلا تشكيل ولا تطويل ولا علامات المصحف لأنها لا تُقرأ حرفًا،
 * على مدة ظهوره. سطر بلا مدة يُعدّ سريعًا جدًا.
 */
export function readingSpeed(c: Cue): number {
  // قبل جمع المسافات: علامة وقف وحدها بين مسافتين (ۛ) لا تترك مسافة زائدة
  const chars = lineText(c.text.replace(UNREAD, "")).length;
  const secs = c.end - c.start;
  return secs > 0 ? chars / secs : chars ? Infinity : 0;
}

/**
 * يضع نص سطر عدّله المستخدم مكان كلماته، فيبقى التعديل حين تتغيّر حدود الأسطر (عدد الكلمات أو المدة)
 * ويصل إلى ملف SRT. كلمات السطر: أقرب سلسلة كلمات نصها نص السطر القديم `old` وتتقاطع مع مداه [start, end]
 * على خط المصدر، وإلا ما يقع منتصفه في المدى (بعد تصحيح الكلمات بالصمت كما في التصدير). بعدد الكلمات
 * نفسه تبقى أوقاتها، وإلا تُوزَّع مدتها على الجديدة بطول حروفها. نص فارغ يحذف السطر.
 */
export function editLine(words: Word[], silences: Range[], [start, end]: Range, text: string, old = ""): Word[] {
  const parts = lineText(text).split(" ").filter(Boolean);
  const trimmed = trimToSilences(words, silences);
  let first = -1;
  let last = -1;
  // بالنص أولًا: جملة تتجاوز حد المقطع يظهر نصها كاملًا في سطره، ومنتصف بعض كلماتها خارج المدى
  const want = lineText(old).split(" ").filter(Boolean);
  if (want.length) {
    let best = Infinity;
    for (let i = 0; i + want.length <= words.length; i++) {
      if (!want.every((w, k) => words[i + k].w === w)) continue;
      const a = trimmed[i].start;
      const b = trimmed[i + want.length - 1].end;
      if (b < start - 0.5 || a > end + 0.5) continue;
      const d = Math.abs(a + b - start - end);
      if (d < best) [best, first, last] = [d, i, i + want.length - 1];
    }
  }
  if (first < 0)
    trimmed.forEach((w, i) => {
      const mid = (w.start + w.end) / 2;
      if (mid >= start && mid < end) {
        if (first < 0) first = i;
        last = i;
      }
    });
  if (first < 0) {
    // سطر بلا كلمات (لا يحدث عادة): يُدرج النص في مكانه
    if (!parts.length) return words;
    const at = words.findIndex((w) => w.start >= start);
    const fresh = estimateWords({ start, end, text: parts.join(" ") });
    return at < 0 ? [...words, ...fresh] : [...words.slice(0, at), ...fresh, ...words.slice(at)];
  }
  const was = words.slice(first, last + 1);
  let fresh: Word[];
  if (parts.length === was.length) fresh = was.map((w, k) => (w.w === parts[k] ? w : { ...w, w: parts[k] }));
  else {
    const endsSentence = was[was.length - 1].last;
    fresh = estimateWords({ start: was[0].start, end: was[was.length - 1].end, text: parts.join(" ") }).map((w, k, a) =>
      k === a.length - 1 ? { ...w, last: endsSentence } : { ...w, last: undefined },
    );
  }
  return [...words.slice(0, first), ...fresh, ...words.slice(last + 1)];
}

// ======================= التراجع والإعادة =======================

/** أقصى عدد خطوات في «تراجع» (ولكل خطوة نص نسخة من قائمة الكلمات): الأقدم يسقط أولًا */
export const UNDO_MAX = 200;

/**
 * أي حد يوضع أولًا لإرجاع مقطع من `cur` إلى `want`: كل وضع لحد يبقي البداية قبل النهاية بنصف ثانية
 * (قيد edgeAt)، فإرجاع مقطع إلى مكان بعيد بالبداية أولًا كان يقصّه عند النهاية القديمة.
 * النهاية أولًا إن كانت تتأخر، وإلا البداية
 */
export const edgeOrder = (cur: Range, want: Range): [0 | 1, 0 | 1] => (want[1] >= cur[1] ? [1, 0] : [0, 1]);

/**
 * المقاطع التي سيصدّرها «صدّر المختار» كما يبنيها selectedClips: الموضوع المختار كاملًا، وإلا أجزاؤه المختارة
 * (جزء مختار من موضوع مختار لا يُصدَّر مرتين)
 */
export function exportedClips(clips: StudioClip[], picked: Set<string>): StudioClip[] {
  return clips.filter((c) => picked.has(c.key) && (c.part == null || !picked.has(`${c.topic}`)));
}

/** المقطع تحرّك أحد حدّيه عن المقترح (بأكثر من جزء من ألف) */
export const clipMoved = (c: StudioClip) => Math.abs(c.range[0] - c.base[0]) > 1e-3 || Math.abs(c.range[1] - c.base[1]) > 1e-3;

// ======================= خطوة الإطار =======================

/** طول الإطار قبل أن يعرض المشغّل إطارين متتاليين (أو بلا requestVideoFrameCallback) */
export const FRAME_GUESS = 1 / 25;

/**
 * طول إطار الملف من إطارين عرضهما المشغّل واحدًا بعد الآخر (`requestVideoFrameCallback`): الفرق بين وقتيهما في
 * الملف، أو null إن لم يكونا متتاليين (تخطّى المشغّل إطارًا) أو كان الفرق خارج 240–2 إطار في الثانية.
 * بعد قفزة يكون الفرق مضاعفًا للإطار، فأصغر فرق رآه المشغّل هو طول الإطار
 */
export function frameGap(
  a: { mediaTime: number; presentedFrames: number },
  b: { mediaTime: number; presentedFrames: number },
): number | null {
  if (b.presentedFrames - a.presentedFrames !== 1) return null;
  const d = b.mediaTime - a.mediaTime;
  return d >= 1 / 240 && d <= 0.5 ? d : null;
}
