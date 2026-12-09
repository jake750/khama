import { silenceKey, type Range, type SilenceEdits, type Word } from "./reels";

/**
 * تعديلات الاستوديو محفوظة لكل ملف بعد إغلاق التطبيق: تحليل المواضيع للملف نفسه مرة أخرى يرجعها.
 * المفتاح مسار الملف (أو الرابط). الوقفات: تعديل كل وقفة ببدايتها، ووقفة لم تعد موجودة (تغيّر الملف
 * أو حد الصمت) لا يُرجع تعديلها. النص: الفرق عن كلمات التحليل فقط، ولا يُرجع إن تغيّرت هذه الكلمات
 */
export interface SavedFile {
  at: number;
  /** تعديلات الوقفات (الاسم من 0.3.55 حين لم يُحفظ غيرها) */
  edits?: SilenceEdits;
  text?: TextDiff;
}
export type SavedEdits = Record<string, SavedFile>;

/**
 * نص الترجمة المعدَّل فرقًا عن كلمات التحليل: `base` بصمة تلك الكلمات، وكل خطوة [من، إلى، كلمات]
 * تضع الكلمات مكان الكلمات الأصلية من «من» إلى ما قبل «إلى»
 */
export interface TextDiff {
  base: string;
  ops: [number, number, Word[]][];
}

// المفتاح من 0.3.55 (كان للوقفات وحدها)، فتبقى المحفوظة منذئذ
const KEY = "khama-pause-edits";
/** أقصى عدد ملفات محفوظة: الأقدم استعمالًا يُحذف أولًا */
export const SAVED_MAX = 50;

const wordKey = (w: Word) => `${w.w}|${w.start}|${w.end}|${w.last ? 1 : 0}`;

/** بصمة كلمات التحليل: عددها وFNV-1a لنصها وأوقاتها */
export function wordsPrint(words: Word[]): string {
  let h = 0x811c9dc5;
  for (const w of words) {
    const k = wordKey(w);
    for (let i = 0; i < k.length; i++) h = Math.imul(h ^ k.charCodeAt(i), 0x01000193);
    h = Math.imul(h ^ 10, 0x01000193);
  }
  return `${words.length}:${(h >>> 0).toString(36)}`;
}

/** الفرق بين كلمات التحليل والمعدّلة، أو null إن لم يتغيّر شيء */
export function textDiff(base: Word[], edited: Word[]): TextDiff | null {
  const at = new Map<string, number>();
  base.forEach((w, i) => at.has(wordKey(w)) || at.set(wordKey(w), i));
  const ops: TextDiff["ops"] = [];
  let i = 0;
  let pending: Word[] = [];
  for (const w of edited) {
    let j = at.get(wordKey(w));
    // كلمة مكررة قبل موضعنا: نبحث عن نسختها التالية
    if (j !== undefined && j < i) {
      const k = wordKey(w);
      j = base.findIndex((b, n) => n >= i && wordKey(b) === k);
      if (j < 0) j = undefined;
    }
    if (j === undefined) {
      pending.push(w);
      continue;
    }
    if (j > i || pending.length) ops.push([i, j, pending]);
    pending = [];
    i = j + 1;
  }
  if (i < base.length || pending.length) ops.push([i, base.length, pending]);
  return ops.length ? { base: wordsPrint(base), ops } : null;
}

/** يطبّق الفرق على كلمات التحليل، أو undefined إن لم تكن الكلمات التي حُفظ منها */
export function applyTextDiff(base: Word[], diff: TextDiff | undefined): Word[] | undefined {
  if (!diff || !Array.isArray(diff.ops) || diff.base !== wordsPrint(base)) return undefined;
  const out: Word[] = [];
  let cursor = 0;
  for (const op of diff.ops) {
    // خطوة تالفة (null مثلًا) كانت ترمي خطأ عند فك [من، إلى، كلمات]، فيتوقف إرجاع المهام كلها عند فتح التطبيق
    if (!Array.isArray(op) || op.length !== 3 || !Number.isInteger(op[0]) || !Number.isInteger(op[1])) return undefined;
    const [from, to, words] = op;
    if (!(from >= cursor && to >= from && to <= base.length) || !Array.isArray(words)) return undefined;
    if (!words.every((w) => typeof w?.w === "string" && Number.isFinite(w.start) && Number.isFinite(w.end))) return undefined;
    out.push(...base.slice(cursor, from), ...words);
    cursor = to;
  }
  out.push(...base.slice(cursor));
  return out;
}

/** يحفظ ما تغيّر لملف (null أو فارغ يحذفه)، ويبقي أحدث SAVED_MAX ملفًا */
export function rememberEdits(
  saved: SavedEdits,
  file: string,
  patch: { pauses?: SilenceEdits | null; text?: TextDiff | null },
  now = Date.now(),
): SavedEdits {
  const next: SavedEdits = { ...saved };
  const entry: SavedFile = { ...next[file], at: now };
  if ("pauses" in patch) {
    if (patch.pauses && Object.keys(patch.pauses).length) entry.edits = patch.pauses;
    else delete entry.edits;
  }
  if ("text" in patch) {
    if (patch.text) entry.text = patch.text;
    else delete entry.text;
  }
  if (entry.edits || entry.text) next[file] = entry;
  else delete next[file];
  const files = Object.keys(next);
  if (files.length <= SAVED_MAX) return next;
  files
    .sort((a, b) => next[b].at - next[a].at)
    .slice(SAVED_MAX)
    .forEach((f) => delete next[f]);
  return next;
}

/** تعديلات الوقفات المحفوظة التي تطابق وقفات الملف الآن، أو undefined */
export function pausesFor(saved: SavedEdits, file: string, silences: Range[]): SilenceEdits | undefined {
  const edits = saved[file]?.edits;
  if (!edits) return undefined;
  const out: SilenceEdits = {};
  for (const sil of silences) {
    const key = silenceKey(sil);
    if (!(key in edits)) continue;
    const v = edits[key];
    if (v === null || (Array.isArray(v) && v.length === 2 && v.every(Number.isFinite))) out[key] = v;
  }
  return Object.keys(out).length ? out : undefined;
}

/** نص الترجمة المعدَّل المحفوظ للملف، إن كانت كلمات التحليل هي نفسها */
export const textFor = (saved: SavedEdits, file: string, base: Word[]) => applyTextDiff(base, saved[file]?.text);

/**
 * المخزن كما قُرئ، بلا ما ليس ملفًا محفوظًا: قيمة ليست كائنًا (null مثلًا) كانت ترمي خطأ في ترتيب الملفات
 * بعد الخمسين، فيُلتقط ويسقط كل حفظ بعده بصمت
 */
export function cleanStore(v: unknown): SavedEdits {
  if (!v || typeof v !== "object" || Array.isArray(v)) return {};
  const out: SavedEdits = {};
  for (const [file, entry] of Object.entries(v as Record<string, unknown>)) {
    if (!entry || typeof entry !== "object" || Array.isArray(entry)) continue;
    const e = entry as SavedFile;
    out[file] = { ...e, at: Number.isFinite(e.at) ? e.at : 0 };
  }
  return out;
}

function readStore(): SavedEdits {
  try {
    return cleanStore(JSON.parse(localStorage.getItem(KEY) || "null"));
  } catch {
    return {};
  }
}

/** حين يمتلئ التخزين: تبقى أحدث الملفات حتى يتسع (ملف المستخدم الحالي أحدثها) */
export function newestFiles(store: SavedEdits, n: number): SavedEdits {
  const keep = Object.keys(store)
    .sort((a, b) => store[b].at - store[a].at)
    .slice(0, n);
  return Object.fromEntries(keep.map((f) => [f, store[f]]));
}

export function readSavedEdits(): SavedEdits {
  flushEdits();
  return readStore();
}

type Patch = { pauses?: SilenceEdits | null; text?: TextDiff | null };
// الكتابة بعد توقف قصير: سحب حد وقفة يعدّلها مع كل حركة، وكل كتابة تقرأ المخزن كله (50 ملفًا) وتكتبه
let pending = new Map<string, Patch>();
let timer = 0;

/** يكتب ما ينتظر الآن (قبل القراءة، وعند إغلاق النافذة) */
export function flushEdits() {
  if (timer) window.clearTimeout(timer);
  timer = 0;
  if (!pending.size) return;
  const list = pending;
  pending = new Map();
  let store: SavedEdits;
  try {
    store = readStore();
    for (const [file, patch] of list) store = rememberEdits(store, file, patch);
  } catch {
    return;
  }
  // التخزين ممتلئ (مفاتيح أخرى في التطبيق): تبقى أحدث الملفات بدل أن يضيع تعديل الملف الحالي كله
  const total = Object.keys(store).length;
  for (let n = total; ; n = Math.floor(n / 2)) {
    try {
      localStorage.setItem(KEY, JSON.stringify(n < total ? newestFiles(store, n) : store));
      return;
    } catch {
      // معطّل أو ممتلئ: نجرّب بنصف الملفات، ثم نتوقف (تبقى التعديلات حتى الإغلاق فقط)
      if (n === 0) return;
    }
  }
}

export function saveEdits(file: string, patch: Patch) {
  pending.set(file, { ...pending.get(file), ...patch });
  if (!timer) timer = window.setTimeout(flushEdits, 500);
}

if (typeof window !== "undefined") {
  window.addEventListener("pagehide", flushEdits);
  // إغلاق نافذة Tauri لا يضمن pagehide: تعديل قبل الإغلاق بأقل من نصف ثانية كان يضيع
  window.addEventListener("beforeunload", flushEdits);
  document.addEventListener("visibilitychange", () => document.visibilityState === "hidden" && flushEdits());
}
