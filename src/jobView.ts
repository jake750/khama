import type { SourceFile } from "./components/ConvertView";
import type { Job, TopicRow } from "./components/JobCard";
import { keptLengthOf, planTopic, type Range, type TopicPlan } from "./reels";
import { fittingKeys } from "./studio";
import { REEL_MAX, REEL_MIN, removedSilences, selectedClips, topicRows } from "./topics";
import { PRESETS } from "./presets";

/** ما تعرضه البطاقة محسوبًا من مهمتها: فترات الحذف والمدد، وصفوف المواضيع وأجزاؤها */

export type RemovalView = { cuts: [number, number][]; range: [number, number]; video: boolean; black: boolean } | null;

/**
 * نتيجة مشتقة من مهمة تُحسب مرة لكل نسخة منها: المهمة المنتهية لا تتغيّر نسختها (mergeUpdate يبدّل المهمة المعنية وحدها).
 * تقسيم مواضيع محاضرة ساعة كان يأخذ نحو ثانية في كل رسم، وفترات الحذف الجديدة في كل رسم كانت توقف قفز معاينة «بعد الحذف».
 */
function perJob<V>(make: (j: Job, info: SourceFile["info"]) => V) {
  const cache = new WeakMap<Job, { info: SourceFile["info"]; v: V }>();
  return (j: Job, info?: SourceFile["info"]): V => {
    const hit = cache.get(j);
    if (hit && hit.info === info) return hit.v;
    const v = make(j, info);
    cache.set(j, { info, v });
    return v;
  };
}

/** قسم العملية في القائمة: تحليل المواضيع في الريلز، والتنزيل وما بدأ منه في التنزيل، والباقي في التحويل */
export type JobKind = "download" | "reels" | "convert";

/** الطابور الذي تنتظر فيه كما في Rust (is_light_for): التنزيلات، والتحويل الخفيف (اثنان معًا)، والثقيل (واحد) */
export type Lane = "download" | "light" | "heavy";
export function laneOf(j: Job): Lane {
  if (j.type !== "convert" || !j.convert) return "download";
  const id = j.convert.preset;
  const kind = PRESETS.find((p) => p.id === id)?.kind;
  const light = kind === "copy" || kind === "audio" || kind === "frame" || (kind === "detect" && id !== "topics");
  return light && !(kind === "audio" && j.convert.options.removeMusic) ? "light" : "heavy";
}

/** ترتيب كل منتظر في طابوره، من كل المهام لا من المعروضة في القسم (U-55): الأقدم أولًا.
 * كان يُعدّ من القائمة المصفّاة ويخلط الطوابير («1 من 2» لتنزيل هو الخامس، و«2 من 3» لأول تنزيل خلف تحويل) */
export function queueTurns(jobs: Job[], now = Date.now()): Map<number, [number, number, Lane]> {
  const lanes = new Map<Lane, number[]>();
  for (const j of jobs) {
    if (j.state !== "queued") continue;
    // في عدّ تنازلي لإعادة (لا يأخذ مكانًا) أو يحدّث yt-dlp (يأخذ مكانه فعلًا): ليس في الصف، وكان يؤخّر رقم من خلفه
    const r = j.retry;
    if (r && (r.at != null ? r.at > now : r.reason === "update")) continue;
    const lane = laneOf(j);
    lanes.set(lane, [...(lanes.get(lane) ?? []), j.id]);
  }
  const out = new Map<number, [number, number, Lane]>();
  for (const [lane, ids] of lanes) ids.sort((a, b) => a - b).forEach((id, i) => out.set(id, [i + 1, ids.length, lane]));
  return out;
}
export const jobKind = (j: Job): JobKind =>
  j.section ??
  (j.type === "convert" && j.convert?.preset === "topics" ? "reels" : j.type === "download" || j.inDownloads ? "download" : "convert");

/** وقت كل كلمة كما تُبنى منه الأسطر وتُصدَّر: بعد تعديل النص في الاستوديو إن عُدّل */
export const wordsOf = (j: Job) => j.editedWords ?? j.words;

/** ما يبقى بعد الكلام وقبله عند حذف الصمت */
const silencePad = (j: Job) => Math.max(0, j.convert?.options.silencePad ?? 0.15);
const silencePadBefore = (j: Job) => Math.max(0, j.convert?.options.silencePadBefore ?? silencePad(j));

/** كل فترات الصمت التي تُحذف في الملف (بالهامشين، وبتعديلات المستخدم على وقفات بعينها) */
export const allCuts = (j: Job) => removedSilences(j.markers, j.convert?.options, j.silenceEdits);

/** الفترات التي ستُحذف: الصمت يُبقي من طرفيه ما اختير حتى لا يلتصق الكلام */
export const removalCuts = (j: Job): [number, number][] =>
  j.convert?.preset === "detect_silence" ? allCuts(j) : (j.markers ?? []).filter(([s, e]) => e - s > 0.01);

/** كشف صمت أو سواد: نتيجته فترات تُحذف */
export const isRemoval = (j: Job) => ["detect_silence", "detect_black"].includes(j.convert?.preset ?? "");

/** المدة قبل الحذف وبعده (للصمت والسواد) */
export const removalLengths = perJob((j, info): [number, number] | null => {
  if (!j.convert || !isRemoval(j) || !info?.duration) return null;
  const lo = j.convert.options.start ?? 0;
  const hi = j.convert.options.end ?? info.duration;
  const removed = removalCuts(j).reduce((sum, [s, e]) => sum + Math.max(0, Math.min(e, hi) - Math.max(s, lo)), 0);
  return [hi - lo, Math.max(0, hi - lo - removed)];
});

/** للعرض المرئي لنتيجة كشف الصمت أو السواد: ما سيُحذف والمدى المحلَّل */
export const removalView = perJob((j, info): RemovalView => {
  if (!j.convert || !isRemoval(j) || !j.markers) return null;
  const lo = j.convert.options.start ?? 0;
  const lastMarker = j.markers.reduce((m, [, e]) => Math.max(m, e), 0);
  const envEnd = j.levels?.envelope?.length ? (j.levels.envStart ?? 0) + j.levels.envelope.length * (j.levels.envStep ?? 0) : 0;
  const hi = j.convert.options.end ?? info?.duration ?? Math.max(lastMarker, envEnd);
  if (!(hi > lo)) return null;
  return {
    cuts: removalCuts(j),
    range: [lo, hi],
    video: info ? !!info.video : !/\.(mp3|m4a|aac|wav|flac|ogg|opus)$/i.test(j.convert.inputs[0]),
    black: j.convert.preset === "detect_black",
  };
});

/** تحليل المواضيع: مدة الريل المختارة، والصفوف بمدتها بعد حذف الصمت، والأجزاء المقترحة، وطول أي جزء */
export interface TopicsView {
  range: [number, number];
  rows: TopicRow[];
  plans: TopicPlan[];
  partLength: (r: Range) => number;
}
export const topicsView = perJob((j): TopicsView | null => {
  if (!j.topics) return null;
  const range: [number, number] = [j.convert?.options.reelMin ?? REEL_MIN, j.convert?.options.reelMax ?? REEL_MAX];
  const cuts = allCuts(j);
  const kept = keptLengthOf(cuts);
  return {
    range,
    rows: topicRows(j.topics, j.markers ?? [], silencePad(j), range, silencePadBefore(j), cuts),
    plans: j.topics.map((tp) => planTopic(tp.start, tp.end, j.cues ?? [], j.markers ?? [], cuts, range)),
    partLength: (r) => kept(r[0], r[1]),
  };
});

/** مقاطع «باقة الريلز» لمهمة تحليل: كل ما يصلح ريلًا (موضوعًا كاملًا أو أجزاءه) بأسمائه، بالترتيب */
export function packClips(j: Job, part: (n: number) => string): { range: Range; name: string }[] {
  const view = topicsView(j);
  if (!view) return [];
  return selectedClips(view.rows, view.plans, fittingKeys(view.plans), undefined, (i) => view.rows[i]?.title ?? "", part);
}
