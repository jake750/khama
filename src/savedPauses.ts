import { silenceKey, type Range, type SilenceEdits } from "./reels";

/**
 * تعديلات الوقفات محفوظة لكل ملف بعد إغلاق التطبيق: تحليل المواضيع للملف نفسه مرة أخرى يرجعها.
 * المفتاح مسار الملف (أو الرابط)، وتعديل كل وقفة ببدايتها؛ وقفة لم تعد موجودة (تغيّر الملف أو حد الصمت)
 * لا يُرجع تعديلها
 */
export type SavedPauses = Record<string, { at: number; edits: SilenceEdits }>;

const KEY = "khama-pause-edits";
/** أقصى عدد ملفات محفوظة: الأقدم استعمالًا يُحذف أولًا */
export const SAVED_PAUSES_MAX = 50;

/** يحفظ تعديلات ملف (null أو فارغة تحذفه)، ويبقي أحدث SAVED_PAUSES_MAX ملفًا */
export function rememberPauses(saved: SavedPauses, file: string, edits: SilenceEdits | null | undefined, now = Date.now()): SavedPauses {
  const next: SavedPauses = { ...saved };
  if (edits && Object.keys(edits).length) next[file] = { at: now, edits };
  else delete next[file];
  const files = Object.keys(next);
  if (files.length <= SAVED_PAUSES_MAX) return next;
  files
    .sort((a, b) => next[b].at - next[a].at)
    .slice(SAVED_PAUSES_MAX)
    .forEach((f) => delete next[f]);
  return next;
}

/** تعديلات الملف التي تطابق وقفاته الآن، أو undefined */
export function pausesFor(saved: SavedPauses, file: string, silences: Range[]): SilenceEdits | undefined {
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

export function readSavedPauses(): SavedPauses {
  try {
    const v = JSON.parse(localStorage.getItem(KEY) || "null");
    return v && typeof v === "object" && !Array.isArray(v) ? v : {};
  } catch {
    return {};
  }
}

export function savePauses(file: string, edits: SilenceEdits | null | undefined) {
  try {
    localStorage.setItem(KEY, JSON.stringify(rememberPauses(readSavedPauses(), file, edits)));
  } catch {
    /* التخزين معطّل أو ممتلئ: تبقى التعديلات حتى الإغلاق فقط */
  }
}
