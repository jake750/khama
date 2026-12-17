import type { TimelineMarker, Topic } from "./api";
import type { TopicRow } from "./components/JobCard";
import { formatDuration, formatTimecode } from "./format";
import { editedCuts, keptLengthOf, silenceCuts, type Range, type SilenceEdits, type TopicKind, type TopicPlan } from "./reels";

export { silenceCuts };

export const REEL_MIN = 15;
export const REEL_MAX = 90;

/**
 * مدة كل موضوع قبل حذف الصمت وبعده، وهل يصلح ريلًا (بمدته بعد الحذف). `cuts`: ما يُحذف من الملف كله
 * بتعديلات المستخدم (editedCuts)، وإلا الوقفات بهامشيها
 */
export function topicRows(
  topics: Topic[],
  silences: [number, number][],
  pad: number,
  reel: [number, number],
  padBefore = pad,
  cuts?: Range[],
): TopicRow[] {
  // الطول بعد الحذف بالحساب نفسه الذي يصنّف به planTopic (فترات مدموجة): فترتان متداخلتان كانتا تُطرحان
  // مرتين هنا، فيقول الصف «يصلح ريلًا» والنوع «لا يصلح» للموضوع نفسه
  const kept = keptLengthOf(cuts ?? silenceCuts(silences, pad, 0, Infinity, padBefore));
  return topics.map((tp) => {
    const before = Math.max(0, tp.end - tp.start);
    const after = kept(tp.start, tp.end);
    return { ...tp, before, after, reel: after >= reel[0] && after <= reel[1] };
  });
}

/** خانة في نص يُلصق في جدول: Tab أو سطر جديد داخلها كان يزيح الأعمدة أو يقسم الموضوع على صفّين */
const cell = (s: string) => s.replace(/[\t\r\n]+/g, " ").trim();

/** القائمة نصًا: سطر لكل موضوع، بأعمدة يفصلها Tab (تُلصق في جدول بيانات) */
export function topicsText(rows: TopicRow[], reelLabel: string): string {
  return rows
    .map((r) =>
      [
        formatTimecode(r.start),
        formatTimecode(r.end),
        formatDuration(r.before),
        formatDuration(r.after),
        r.reel ? reelLabel : "",
        cell(r.title),
        cell(r.text),
      ].join("\t"),
    )
    .join("\n");
}

/** ما يبقى بعد الكلام وقبله عند حذف الصمت (ث)، إن لم يختر المستخدم غيره */
export const SILENCE_PAD = 0.15;

type PadOptions = { silencePad?: number | null; silencePadBefore?: number | null } | null | undefined;

/** ما يبقى بعد الكلام وقبله عند حذف الصمت، من خيارات التحليل */
export function silencePads(o?: PadOptions): [after: number, before: number] {
  const pad = Math.max(0, o?.silencePad ?? SILENCE_PAD);
  return [pad, Math.max(0, o?.silencePadBefore ?? pad)];
}

/**
 * فترات الصمت التي تُحذف في الملف كله، بهامشي الكلام من خيارات التحليل وتعديلات المستخدم على وقفات بعينها
 * (للتصدير والتشغيل «بلا صمت»)
 */
export function removedSilences(
  silences: [number, number][] | null | undefined,
  o?: PadOptions,
  edits?: SilenceEdits | null,
): [number, number][] {
  const [after, before] = silencePads(o);
  return editedCuts(silences ?? [], after, before, edits);
}

/** ألوان العلامات (أسماء ألوان Resolve): الأخضر يصلح ريلًا، والأصفر بعد تقسيمه، والأحمر لا يصلح */
export const MARKER_COLORS: Record<TopicKind, string> = { reel: "Green", split: "Yellow", no: "Red" };

/**
 * المواضيع علاماتٍ لبرنامج المونتاج (R3-F11): علامة بمدى كل موضوع، باسمه ولون نوعه، وفي تعليقها
 * نوعه ومدته بعد حذف الصمت وأول كلامه. وأجزاء «يصلح بعد تقسيمه» علامات خضراء بأسمائها
 */
export function topicMarkers(
  rows: TopicRow[],
  plans: TopicPlan[],
  names: { topic: (n: number) => string; part: (n: number) => string; kind: Record<TopicKind, string> },
): TimelineMarker[] {
  const out: TimelineMarker[] = [];
  rows.forEach((r, i) => {
    const plan = plans[i] ?? { kind: r.reel ? "reel" : "no", parts: [] };
    const name = r.title.trim() || names.topic(i + 1);
    const note = [names.kind[plan.kind], formatDuration(r.after), r.text.trim()].filter(Boolean).join(" · ");
    out.push({ start: r.start, end: r.end, name, note, color: MARKER_COLORS[plan.kind] });
    plan.parts.forEach(([s, e], k) =>
      out.push({ start: s, end: e, name: `${name} · ${names.part(k + 1)}`, note: names.kind.reel, color: MARKER_COLORS.reel }),
    );
  });
  return out;
}

// ======================= تعديل المواضيع (R3-U5) =======================

/** خطوة تعديل الحدّين (ث) */
export const NUDGE = 0.5;

/** حدّا المقطع بعد التعديل `d` (فرق البداية والنهاية): البداية لا تقل عن صفر، والمقطع نصف ثانية على الأقل */
export function adjusted([s, e]: Range, d: Range = [0, 0]): Range {
  const start = Math.max(0, s + d[0]);
  return [start, Math.max(start + NUDGE, e + d[1])];
}

/** يحرّك حدًّا واحدًا (0 البداية، 1 النهاية) بـ `by` ث، ويعيد الفرق الجديد عن الأصل.
 * `max` طول الملف: النهاية لا تتجاوزه (كانت الأسهم و«›» تمدّها بعده فتُحسب ثوانٍ لن تكون في المقطع) */
export function nudged(base: Range, d: Range | undefined, edge: 0 | 1, by: number, max = Infinity): Range {
  let [s, e] = adjusted(base, d);
  if (edge === 0) s = Math.min(Math.max(0, s + by), e - NUDGE);
  else e = Math.max(Math.min(e + by, Math.max(max, base[1])), s + NUDGE);
  return [s - base[0], e - base[1]];
}

/** يضع حدًّا واحدًا (0 البداية، 1 النهاية) عند الوقت `t` (سحب الحد على التايم لاين)، بقيود nudged نفسها */
export function edgeAt(base: Range, d: Range | undefined, edge: 0 | 1, t: number, max = Infinity): Range {
  return nudged(base, d, edge, t - adjusted(base, d)[edge], max);
}

/**
 * المقاطع المختارة بالترتيب: موضوع كامل أو أجزاء منه (لا يجتمعان في موضوع واحد)، بحدودها بعد التعديل
 * `at`، واسم كل منها: عنوان الموضوع، و«عنوانه · جزء n» للجزء (R3-U5)
 */
export function selectedClips(
  rows: TopicRow[],
  plans: TopicPlan[],
  picked: Set<string>,
  at: (key: string, base: Range) => Range = (_k, r) => r,
  title: (i: number) => string = (i) => rows[i]?.title ?? "",
  part: (n: number) => string = (n) => `${n}`,
): { range: Range; name: string }[] {
  const out: { range: Range; name: string }[] = [];
  rows.forEach((r, i) => {
    const name = title(i).trim();
    if (picked.has(`${i}`)) out.push({ range: at(`${i}`, [r.start, r.end]), name });
    else
      plans[i]?.parts.forEach(
        (p, k) => picked.has(`${i}.${k}`) && out.push({ range: at(`${i}.${k}`, p), name: name && `${name} · ${part(k + 1)}` }),
      );
  });
  return out.sort((a, b) => a.range[0] - b.range[0]);
}

// ======================= الحكم على المقاطع بحدودها الآن =======================

/** المدة في مدى الريل (بهامش تقريب صغير) */
const inReel = (len: number, reel: [number, number]) => len >= reel[0] - 1e-6 && len <= reel[1] + 1e-6;

/**
 * نوع كل موضوع وما يصلح ريلًا بالحدود بعد السحب (RV-55، RV-56). النوع كان يُحسب مرة من الحدود المقترحة:
 * موضوع قُصّ إلى 40 ث بقي «لا يصلح»، وموضوع مُدّ إلى دقيقتين بقي «يصلح ريلًا» ودخل الباقة، وجزء مُدّ فوق الحد كذلك.
 * موضوع لم يُحرَّك يبقى كما صنّفه planTopic. `kept` طول المدى بعد حذف الصمت
 */
export function judgeClips(
  rows: { start: number; end: number }[],
  plans: TopicPlan[],
  shift: Record<string, Range>,
  kept: (r: Range) => number,
  reel: [number, number],
): { plans: TopicPlan[]; fitting: Set<string> } {
  const fitting = new Set<string>();
  const out = rows.map((r, i): TopicPlan => {
    const plan = plans[i] ?? { kind: "no", parts: [] };
    let judged = plan;
    const d = shift[`${i}`];
    if (d && (d[0] || d[1])) {
      const len = kept(adjusted([r.start, r.end], d));
      judged = inReel(len, reel)
        ? { kind: "reel", parts: plan.parts }
        : plan.parts.length
          ? { kind: "split", parts: plan.parts }
          : { kind: "no", parts: [], reason: len < reel[0] ? "short" : "long" };
    }
    if (judged.kind === "reel") fitting.add(`${i}`);
    if (judged.kind === "split")
      judged.parts.forEach((p, k) => inReel(kept(adjusted(p, shift[`${i}.${k}`])), reel) && fitting.add(`${i}.${k}`));
    return judged;
  });
  return { plans: out, fitting };
}

/**
 * تعديلات الأجزاء بعد تغيّر الأجزاء نفسها (RV-60): «طبّق مدة أخرى» يعيد التقسيم، فكان فرق «جزء 2» القديم يُطبَّق
 * على «جزء 2» الجديد (مدى آخر) ويبقى اختياره. أجزاء موضوع تغيّرت تفقد حدودها المعدّلة واختيارها، والباقي كما هو.
 * `saved` الأجزاء التي عُدّلت عليها (فارغ = تعديلات من نسخة أقدم، تبقى)
 */
export function pruneParts<T extends { shift: Record<string, Range>; picked: string[] }>(
  edits: T,
  saved: Range[][] | undefined,
  plans: TopicPlan[],
): T {
  if (!saved) return edits;
  const same = (a: Range[] = [], b: Range[] = []) =>
    a.length === b.length && a.every((p, k) => Math.abs(p[0] - b[k][0]) < 1e-6 && Math.abs(p[1] - b[k][1]) < 1e-6);
  const changed = new Set(plans.map((p, i) => (same(p.parts, saved[i]) ? -1 : i)).filter((i) => i >= 0));
  if (!changed.size) return edits;
  const stale = (key: string) => key.includes(".") && changed.has(Number(key.split(".")[0]));
  return {
    ...edits,
    shift: Object.fromEntries(Object.entries(edits.shift).filter(([k]) => !stale(k))),
    picked: edits.picked.filter((k) => !stale(k)),
  };
}

/** حدود الأجزاء المعدّلة واختيارها لموضوع واحد */
export type PartEdits = { shift: Record<string, Range>; picked: string[] };

const partsSig = (i: number, parts: Range[] = []) => `${i}|${parts.map(([a, b]) => `${a.toFixed(3)}-${b.toFixed(3)}`).join(",")}`;

/**
 * بعد pruneParts: ما سقط من أجزاء كل موضوع تغيّرت أجزاؤه يُحفظ في `stash` بأجزائه القديمة، وإن رجعت أجزاء
 * موضوع إلى ما كانت عليه («تراجع» عن وقفة) رجعت حدودها المعدّلة واختيارها. `before` = التعديلات قبل الحذف
 */
export function restoreParts<T extends PartEdits>(
  pruned: T,
  before: PartEdits,
  saved: Range[][] | undefined,
  plans: TopicPlan[],
  stash: Map<string, PartEdits>,
): T {
  if (!saved) return pruned;
  let out = pruned;
  plans.forEach((p, i) => {
    const was = partsSig(i, saved[i]);
    const now = partsSig(i, p.parts);
    if (was === now) return;
    const mine = (k: string) => k.startsWith(`${i}.`);
    const lost: PartEdits = {
      shift: Object.fromEntries(Object.entries(before.shift).filter(([k]) => mine(k))),
      picked: before.picked.filter(mine),
    };
    if (Object.keys(lost.shift).length || lost.picked.length) stash.set(was, lost);
    const back = stash.get(now);
    if (!back) return;
    stash.delete(now);
    // الموضوع كاملًا اختير بعدها: لا يجتمع مع أجزائه
    const picks = out.picked.includes(`${i}`) ? [] : back.picked.filter((k) => !out.picked.includes(k));
    out = { ...out, shift: { ...out.shift, ...back.shift }, picked: [...out.picked, ...picks] };
  });
  return out;
}

/** أول الكلام كما يكتبه التحليل: حتى ~160 حرفًا، مقطوعًا عند كلمة بـ«…» */
export function summaryOf(text: string, max = 160): string {
  if ([...text].length <= max) return text;
  const cut = [...text].slice(0, max).join("");
  const sp = cut.lastIndexOf(" ");
  return `${sp > 0 ? cut.slice(0, sp) : cut}…`;
}

/**
 * كلام المدى من الترجمة (RV-58): جملة تبدأ فيه، أو يقع منتصفها فيه. بعد تأخير البداية إلى وسط جملة كانت
 * تلك الجملة لا تظهر في النص الكامل ولا في نسخه
 */
export function rangeText(cues: { start: number; end: number; text: string }[], [start, end]: Range): string {
  return cues
    .filter((c) => {
      const mid = (c.start + c.end) / 2;
      return (c.start >= start - 0.05 && c.start < end) || (mid >= start && mid < end);
    })
    .map((c) => c.text)
    .join(" ");
}
