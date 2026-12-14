// منطق الريلز: أنواع المواضيع ونقاط تقسيمها، وترجمة كل مقطع يُصدَّر بتوقيت يبدأ من صفره
// (ويُعاد حسابه بعد حذف الصمت)، وأسطر ترجمة جاهزة للمونتاج. كله حساب في الواجهة بلا Rust،
// فتغيير «ما يبقى من الصمت» أو مدة الريل لا يحتاج تحليلًا جديدًا (D14).

export interface Cue {
  start: number;
  end: number;
  text: string;
}

/** كلمة بوقتها (من ترجمة يوتيوب json3 أو whisper، أو مقدّرة من طول الكلمة داخل الجملة) */
export interface Word {
  w: string;
  start: number;
  end: number;
  /** true = آخر كلمة في جملتها الأصلية */
  last?: boolean;
}

export type Range = [number, number];

// ======================= الصمت =======================

/**
 * فترات الصمت التي تُحذف، مقصوصة على [start, end]. يبقى `after` بعد الكلام (أول الصمت)
 * و`before` قبل الكلام التالي (آخر الصمت).
 */
export function silenceCuts(silences: Range[], after: number, start = 0, end = Infinity, before = after): Range[] {
  return silences.map(([s, e]) => [Math.max(s + after, start), Math.min(e - before, end)] as Range).filter(([s, e]) => e - s > 0.01);
}

/**
 * تعديلات المستخدم على وقفات بعينها (الاستوديو)، بمفتاح بدايتها (silenceKey): null = تبقى كاملة،
 * و[بداية، نهاية] = ما يُحذف منها بدل الهامشين المعتادين
 */
export type SilenceEdits = Record<string, Range | null>;

/** مفتاح الوقفة في SilenceEdits: بدايتها لأقرب جزء من ألف */
export const silenceKey = (s: Range) => s[0].toFixed(3);

/** ما يُحذف من الملف كله: كل وقفة بهامشيها، إلا ما عدّله المستخدم (يبقى، أو يُحذف منه ما اختاره داخلها) */
export function editedCuts(silences: Range[], after: number, before: number, edits?: SilenceEdits | null): Range[] {
  if (!edits || !Object.keys(edits).length) return silenceCuts(silences, after, 0, Infinity, before);
  const out: Range[] = [];
  for (const sil of silences) {
    const key = silenceKey(sil);
    if (!(key in edits)) {
      out.push(...silenceCuts([sil], after, 0, Infinity, before));
      continue;
    }
    const cut = edits[key];
    if (!cut) continue;
    const a = Math.min(Math.max(cut[0], sil[0]), sil[1]);
    const b = Math.min(Math.max(cut[1], sil[0]), sil[1]);
    if (b - a > 0.01) out.push([a, b]);
  }
  return out;
}

/**
 * تعديلات الوقفات بعد إزاحة الأوقات بـ by (ما نُزّل من رابط يبدأ من أول المدى): مفتاح كل وقفة
 * من بدايتها بعد الإزاحة، كما تُبنى الوقفات المزاحة، فلا يضيع التعديل بفرق التقريب
 */
export function shiftEdits(edits: SilenceEdits | null | undefined, silences: Range[], by: number): SilenceEdits | undefined {
  if (!edits) return undefined;
  const out: SilenceEdits = {};
  for (const sil of silences) {
    const key = silenceKey(sil);
    if (!(key in edits)) continue;
    const cut = edits[key];
    out[silenceKey([sil[0] + by, sil[1] + by])] = cut && [cut[0] + by, cut[1] + by];
  }
  return Object.keys(out).length ? out : undefined;
}

/** ما يبقى من [start, end] بعد حذف `cuts` (مرتبة أو لا) */
export function keptPieces(start: number, end: number, cuts: Range[]): Range[] {
  const out: Range[] = [];
  let at = start;
  for (const [s, e] of [...cuts].sort((a, b) => a[0] - b[0])) {
    if (e <= at || s >= end) continue;
    if (s > at) out.push([at, s]);
    at = Math.max(at, e);
  }
  if (end > at) out.push([at, end]);
  return out.filter(([s, e]) => e - s > 1e-6);
}

/** طول ما يبقى من [start, end] بعد الحذف */
export function keptLength(start: number, end: number, cuts: Range[]): number {
  return keptPieces(start, end, cuts).reduce((sum, [s, e]) => sum + (e - s), 0);
}

/**
 * keptLength لمدى كثيرة على الفترات نفسها: ترتيب ودمج مرة واحدة، ثم كل سؤال ببحث ثنائي.
 * planTopic يسأل عن كل زوج من نقاط التقسيم، فكان ينسخ الفترات ويرتبها آلاف المرات.
 */
export function keptLengthOf(cuts: Range[]): (start: number, end: number) => number {
  const merged: Range[] = [];
  for (const [s, e] of cuts.filter(([s, e]) => e > s).sort((a, b) => a[0] - b[0])) {
    const last = merged[merged.length - 1];
    if (last && s <= last[1]) last[1] = Math.max(last[1], e);
    else merged.push([s, e]);
  }
  const pre = [0];
  for (const [s, e] of merged) pre.push(pre[pre.length - 1] + (e - s));
  // مجموع المحذوف قبل x
  const covered = (x: number) => {
    let lo = 0;
    let hi = merged.length;
    while (lo < hi) {
      const mid = (lo + hi) >> 1;
      if (merged[mid][0] <= x) lo = mid + 1;
      else hi = mid;
    }
    if (lo === 0) return 0;
    const [s, e] = merged[lo - 1];
    return pre[lo - 1] + Math.min(x, e) - s;
  };
  return (start, end) => (end > start ? Math.max(0, end - start - (covered(end) - covered(start))) : 0);
}

/**
 * الخط الزمني للناتج: قطع المصدر المحفوظة بالترتيب، وكل قطعة بموضعها في الناتج.
 * `sections` = المقاطع المختارة (تُوصل متتالية)، و`cuts` = ما يُحذف داخلها.
 */
export function timeline(sections: Range[], cuts: Range[]): { src: Range; at: number }[] {
  const out: { src: Range; at: number }[] = [];
  let at = 0;
  for (const [s, e] of sections) {
    for (const p of keptPieces(s, e, cuts)) {
      out.push({ src: p, at });
      at += p[1] - p[0];
    }
  }
  return out;
}

/**
 * مقاطع متداخلة أو متلاصقة تصير واحدًا، بالترتيب. سحب حد مقطع فوق جاره ثم وصلهما في فيديو واحد كان يُشغَّل
 * التداخل مرة ويُحسب في الترجمة مرتين (فتتأخر كل سطورها بعده)، ومقطع أسبق ينتهي بعد الأخير كان يُقص ذيله
 */
export function mergeRanges(ranges: Range[]): Range[] {
  const out: Range[] = [];
  for (const [a, b] of [...ranges].sort((x, y) => x[0] - y[0])) {
    const last = out[out.length - 1];
    if (last && a <= last[1]) last[1] = Math.max(last[1], b);
    else out.push([a, b]);
  }
  return out;
}

/** قطع المصدر التي تبقى بترتيبها على الناتج: ما يُرسل لـ«تايم لاين للمونتاج» (R3-F10) */
export function keptSource(sections: Range[], cuts: Range[]): Range[] {
  return timeline(sections, cuts).map((p) => p.src);
}

/**
 * المدى [start, end] مقطوعًا عند كل تغيّر مشهد: قطع حاد عند وقته، وانتقال تدريجي عند منتصفه،
 * فيصير كل مشهد قطعة على التايم لاين (R3-F10)
 */
export function scenePieces(changes: Range[], start: number, end: number): Range[] {
  const at = changes
    .map(([s, e]) => (s === e ? s : (s + e) / 2))
    .filter((x) => x > start + 1e-3 && x < end - 1e-3)
    .sort((a, b) => a - b);
  const points = [start, ...at, end];
  return points
    .slice(1)
    .map((b, i) => [points[i], b] as Range)
    .filter(([a, b]) => b - a > 1e-3);
}

/** اسم الملف بلا مجلد ولا امتداد */
export function fileStem(path: string): string {
  const name = path.split(/[\\/]/).pop() ?? path;
  return name.includes(".") ? name.slice(0, name.lastIndexOf(".")) || name : name;
}

/** للإشعار بعد حفظ التايم لاين: اسم أول ملف وأنواع الملفات كلها («درس timeline.xml» و«XML، EDL، SRT») */
export function savedSummary(paths: string[], sep = ", "): [string, string] {
  const name = paths[0]?.split(/[\\/]/).pop() ?? "";
  const kinds = [...new Set(paths.map((p) => p.split(".").pop()?.toUpperCase() ?? ""))].filter(Boolean).join(sep);
  return [name, kinds];
}

// ======================= الترجمة لكل مقطع =======================

const SENTENCE_END = /[.!?؟…۔]["»”')\]]*$/;
const CLAUSE_END = /[,،;؛:]["»”')\]]*$/;

/** كلمات الجملة بأوقات مقدّرة: مدة الجملة تُوزَّع على كلماتها بطول حروفها */
export function estimateWords(cue: Cue): Word[] {
  const parts = cue.text.split(/\s+/).filter(Boolean);
  if (!parts.length) return [];
  const weights = parts.map((p) => p.length + 1);
  const total = weights.reduce((a, b) => a + b, 0);
  const dur = Math.max(0, cue.end - cue.start);
  let t = cue.start;
  return parts.map((w, i) => {
    const d = (dur * weights[i]) / total;
    const word: Word = { w, start: t, end: t + d, last: i === parts.length - 1 };
    t += d;
    return word;
  });
}

/** أبعد مسافة تُسحب فيها بداية كلمة إلى نهاية الصمت قبلها (ث): للخلف، وللأمام */
const SNAP_BACK = 0.35;
const SNAP_FWD = 0.25;

/**
 * يصحّح الكلمات بالصمت المكتشف:
 * - النهاية: نهاية الكلمة من whisper هي بداية التالية، فلا تظهر الوقفات بينهما. كلمة يبدأ داخلها صمت تنتهي عند بدايته.
 * - البداية: الكلمة بعد وقفة تُعطى متأخرة (قيس على محاضرة: +0.06 ث من يوتيوب و+0.10 من whisper عن بدء الصوت)،
 *   فتُسحب إلى نهاية الصمت إن كانت قريبة، فيظهر أول سطر بعد الوقفة مع أول صوت. خطأ البداية بعد الوقفات
 *   نزل بذلك من 0.15–0.16 ث إلى 0.11، وتحركت 38 كلمة من 244 فقط (D17 في DECISIONS.md).
 */
export function trimToSilences(words: Word[], silences: Range[]): Word[] {
  if (!silences.length) return words;
  // بحث ثنائي لا مرور على كل الوقفات لكل كلمة: محاضرة ساعة (9000 كلمة × 1500 وقفة) كانت ~100 ms
  // في كل حركة لحد المقطع وكل تعديل في الاستوديو، ومرة لكل مقطع عند التصدير
  const starts = silences.map((s) => s[0]).sort((a, b) => a - b);
  const ends = silences.map((s) => s[1]).sort((a, b) => a - b);
  const out: Word[] = [];
  for (const w of words) {
    const ci = firstIndex(starts, (a) => a > w.start + 0.05);
    const cut = ci < starts.length && starts[ci] < w.end ? starts[ci] : null;
    let start = w.start;
    const end = cut ?? w.end;
    const prevEnd = out.length ? out[out.length - 1].end : -Infinity;
    const ri = firstIndex(ends, (b) => b - start >= -SNAP_BACK);
    const resume = ri < ends.length && ends[ri] - start <= SNAP_FWD ? ends[ri] : null;
    if (resume != null && resume >= prevEnd && resume < end - 0.05) start = resume;
    out.push(start === w.start && end === w.end ? w : { ...w, start, end });
  }
  return out;
}

/** أول موضع في مصفوفة مرتبة يتحقق فيه الشرط (والشرط يبقى صحيحًا بعده)، أو طولها */
function firstIndex(xs: number[], ok: (x: number) => boolean): number {
  let lo = 0;
  let hi = xs.length;
  while (lo < hi) {
    const mid = (lo + hi) >> 1;
    if (ok(xs[mid])) hi = mid;
    else lo = mid + 1;
  }
  return lo;
}

/** يضع كلمات المصدر على الخط الزمني للناتج. كلمة تقع كلها في جزء محذوف تسقط */
export function mapWords(words: Word[], tl: { src: Range; at: number }[]): Word[] {
  const out: Word[] = [];
  for (const w of words) {
    // أول قطعة تتقاطع مع الكلمة وآخر قطعة
    const hits = tl.filter(({ src }) => w.end > src[0] && w.start < src[1]);
    if (!hits.length) continue;
    const a = hits[0];
    const b = hits[hits.length - 1];
    const start = a.at + Math.max(w.start, a.src[0]) - a.src[0];
    const end = b.at + Math.min(w.end, b.src[1]) - b.src[0];
    if (end - start < 0.01) continue;
    out.push({ ...w, start, end });
  }
  return out;
}

export interface LineOptions {
  /** أقصى عدد كلمات في السطر. فارغ = الجملة كما هي */
  maxWords?: number | null;
  /** أقصى مدة للسطر (ث). AUTO_SECS = تلقائي، وفارغ = بلا حد */
  maxSecs?: number | null;
}

/**
 * «مدة السطر: تلقائي»: لا مدة ثابتة، فيُكسر السطر عند وقفات المتكلم ونهايات جمله (وحد الكلمات)،
 * وينتهي حين يسكت المتكلم بلا إبقاء بعد آخر كلمة
 */
export const AUTO_SECS = 0;

/** وقفة بين كلمتين تكفي لكسر السطر */
const PAUSE = 0.35;
/** فجوة أقصر من هذه بين سطرين تُسدّ (لا ومضة فراغ بين سطرين متتاليين) */
/** أقصر فراغ مسموح بين سطرين بعد HOLD (ث): أقصر منه يومض */
const MIN_GAP = 0.12;
const SMALL_GAP = 0.3;
/** يبقى السطر بعد آخر كلمة قليلًا ليُقرأ، ما لم يبدأ التالي */
const HOLD = 0.25;

/**
 * يجمع الكلمات في أسطر: ينكسر السطر عند نهاية جملة، أو عند وقفة، أو عند فاصلة إن امتلأ نصفه،
 * أو عند بلوغ الحد. يبدأ كل سطر مع أول كلمة فيه (لا يظهر قبل أن تُنطق)، ولا يتداخل سطران،
 * والفجوة الصغيرة بينهما تُسدّ.
 */
export function wordsToLines(words: Word[], opt: LineOptions, total = Infinity): Cue[] {
  const maxWords = opt.maxWords && opt.maxWords > 0 ? opt.maxWords : Infinity;
  const maxSecs = opt.maxSecs && opt.maxSecs > 0 ? opt.maxSecs : Infinity;
  // تلقائي: السطر ينتهي مع آخر كلمة (نهايتها عند بداية الصمت بعد trimToSilences)، أي حين يسكت المتكلم
  const hold = opt.maxSecs === AUTO_SECS ? 0 : HOLD;
  const lines: Word[][] = [];
  let cur: Word[] = [];
  for (let i = 0; i < words.length; i++) {
    const w = words[i];
    // while لا if: ما يبقى بعد الكسر عند وقفة قد يبلغ الحد هو أيضًا مع الكلمة الجديدة
    while (cur.length && (cur.length >= maxWords || w.end - cur[0].start > maxSecs)) {
      // بلغ الحد: يُكسر عند أطول وقفة في نصفه الثاني إن وُجدت، لا عند الكلمة التي صادفت الحد
      let at = cur.length;
      let gap = 0.12;
      for (let k = Math.ceil(cur.length / 2); k < cur.length; k++) {
        const g = cur[k].start - cur[k - 1].end;
        if (g > gap) [at, gap] = [k, g];
      }
      lines.push(cur.slice(0, at));
      cur = cur.slice(at);
    }
    cur.push(w);
    const next = words[i + 1];
    const pause = next ? next.start - w.end >= PAUSE : true;
    const sentence = SENTENCE_END.test(w.w) || (w.last && opt.maxWords == null);
    const clause = CLAUSE_END.test(w.w) && maxWords !== Infinity && cur.length >= Math.ceil(maxWords / 2);
    if (sentence || pause || clause) {
      lines.push(cur);
      cur = [];
    }
  }
  if (cur.length) lines.push(cur);
  // سطر من كلمة واحدة بعد سطر ممتلئ في الجملة نفسها: تؤخذ له كلمة من السابق (أسطر متوازنة)
  for (let i = 1; i < lines.length; i++) {
    const prev = lines[i - 1];
    const line = lines[i];
    const joined = !SENTENCE_END.test(prev[prev.length - 1].w) && line[0].start - prev[prev.length - 1].end < PAUSE;
    if (line.length === 1 && prev.length >= 3 && joined && line[0].end - prev[prev.length - 1].start <= maxSecs) {
      line.unshift(prev.pop()!);
    }
  }
  const kept = lines.filter((l) => l.length);
  // يبقى السطر بعد آخر كلمة HOLD ثانية، دون أن تتجاوز مدة عرضه الحد (إلا إن كان كلامه نفسه أطول)
  const out: Cue[] = kept.map((l) => {
    const spoken = l[l.length - 1].end;
    return { start: l[0].start, end: Math.max(spoken, Math.min(spoken + hold, l[0].start + maxSecs)), text: l.map((w) => w.w).join(" ") };
  });
  for (let i = 0; i < out.length - 1; i++) {
    const next = out[i + 1];
    const spoken = kept[i][kept[i].length - 1].end;
    // فجوة صغيرة بين سطرين (من الكلام، أو مما يبقى بعد HOLD) تُغلق: ومضة فارغة أقصر من MIN_GAP تزعج العين.
    // الإغلاق لا يمدّ السطر فوق الحد الذي اختاره المستخدم، ولا يتداخل مع التالي
    const gap = next.start - out[i].end;
    // (هامش الدقة: وقفة مختصرة إلى 0.3 ث بالضبط تبقى وقفة في كل مرة، لا مرة تُسدّ ومرة لا)
    if (next.start - spoken < SMALL_GAP - 1e-6 || gap < MIN_GAP - 1e-6) {
      out[i].end = Math.max(spoken, Math.min(next.start, out[i].start + maxSecs));
    }
  }
  // لا يتجاوز آخر سطر نهاية المقطع
  return out.map((c) => ({ ...c, start: round3(c.start), end: round3(Math.min(total, Math.max(c.end, c.start + 0.05))) }));
}

function round3(v: number): number {
  return Math.round(v * 1000) / 1000;
}

/**
 * ترجمة مقطع يُصدَّر: الجمل الواقعة في `sections` (تُوصل متتالية) بعد حذف `cuts`، بتوقيت يبدأ من صفر الناتج.
 * بلا حدود للأسطر تبقى كل جملة سطرًا كما هي (مقصوصة على المقطع).
 */
export function exportCues(
  cues: Cue[],
  sections: Range[],
  cuts: Range[],
  opt: LineOptions = {},
  words?: Word[],
  silences: Range[] = [],
): Cue[] {
  const tl = timeline(sections, cuts);
  if (!tl.length) return [];
  // «تلقائي» يحتاج وقت الكلمات حتى بلا حد للكلمات: نهاية السطر من نهاية الكلام لا من نهاية الجملة المكتوبة
  const limited = !!(opt.maxWords || opt.maxSecs) || opt.maxSecs === AUTO_SECS;
  if (!limited && !words?.length) {
    // كل جملة: من أول ما يبقى منها إلى آخره على الخط الزمني للناتج
    const out: Cue[] = [];
    for (const c of cues) {
      const hits = tl.filter(({ src }) => c.end > src[0] && c.start < src[1]);
      if (!hits.length) continue;
      const a = hits[0];
      const b = hits[hits.length - 1];
      const start = a.at + Math.max(c.start, a.src[0]) - a.src[0];
      const end = b.at + Math.min(c.end, b.src[1]) - b.src[0];
      if (end - start >= 0.05) out.push({ start: round3(start), end: round3(end), text: c.text });
    }
    return out;
  }
  // لا تبدأ كلمة قبل أن تنتهي التي قبلها (مصادر الوقت قد تتداخل قليلًا)، فلا يتداخل سطران
  const all: Word[] = [];
  for (const w of trimToSilences(words?.length ? words : cues.flatMap(estimateWords), silences)) {
    const prev = all[all.length - 1];
    if (prev && w.start < prev.end) all.push({ ...w, start: prev.end, end: Math.max(w.end, prev.end + 0.02) });
    else all.push(w);
  }
  const last = tl[tl.length - 1];
  return wordsToLines(mapWords(all, tl), limited ? opt : { maxWords: null }, last.at + last.src[1] - last.src[0]);
}

function srtTime(sec: number): string {
  const ms = Math.max(0, Math.round(sec * 1000));
  const h = Math.floor(ms / 3_600_000);
  const m = Math.floor(ms / 60_000) % 60;
  const s = Math.floor(ms / 1000) % 60;
  const pad = (n: number, l = 2) => String(n).padStart(l, "0");
  return `${pad(h)}:${pad(m)}:${pad(s)},${pad(ms % 1000, 3)}`;
}

/** نص السطر في SRT: السطر الفارغ ينهي الجملة عند كل برنامج، فنص فيه سطر فارغ (من تعديل يدوي) كان يقطع الملف */
const srtText = (text: string) =>
  text
    .replace(/\r\n?/g, "\n")
    .split("\n")
    .map((l) => l.trim())
    .filter(Boolean)
    .join("\n");

/** حرف اتجاهه من اليمين (العربية والعبرية وما يشبههما)، لا الفاصلة العربية والأرقام */
const rtlChar = (c: string) => /[\u0590-\u08FF\uFB1D-\uFDFF\uFE70-\uFEFC]/.test(c) && !/[\u060C\u0660-\u066C\u06F0-\u06F9]/.test(c);
const BIDI_MARK = /^[\u200E\u200F\u061C\u202A-\u202E\u2066-\u2069]/;

/**
 * سطر عربي يبدأ بكلمة لاتينية أو رقم، أو ينتهي بنقطة أو قوس: المشغلات تأخذ اتجاه السطر من أول حرف قوي فيه،
 * فتنقلب الكلمات أو تقفز النقطة إلى أوله. RLM في طرفه يثبّته من اليمين، كما يكتبه srt.rs (RV-71)؛ والسطر الذي
 * أغلبه لاتيني يبقى كما هو
 */
export function rtlLine(line: string): string {
  const letters = [...line].filter((c) => /\p{L}/u.test(c));
  const rtl = letters.filter(rtlChar).length;
  const t = line.trim();
  if (!rtl || rtl < letters.length - rtl || BIDI_MARK.test(t)) return line;
  const edge = (c: string | undefined) => c !== undefined && !rtlChar(c);
  const chars = [...t];
  const end = chars[chars.length - 1];
  return `${edge(chars[0]) ? "\u200F" : ""}${t}${edge(end) && !BIDI_MARK.test(end) ? "\u200F" : ""}`;
}

export function toSrt(cues: Cue[]): string {
  return cues
    .map((c, i) => `${i + 1}\n${srtTime(c.start)} --> ${srtTime(c.end)}\n${srtText(c.text).split("\n").map(rtlLine).join("\n")}\n`)
    .join("\n");
}

// ======================= أنواع المواضيع =======================

export type TopicKind = "reel" | "split" | "no";

export interface TopicPlan {
  kind: TopicKind;
  /** أجزاء مقترحة لموضوع «يصلح بعد تقسيمه» (بثواني المصدر)، وإلا فارغة */
  parts: Range[];
  /** لموضوع «لا يصلح»: قصير، أو طويل بلا حدود نظيفة يُقسَّم عندها */
  reason?: "short" | "long";
}

/** للمقارنة بالكلمات: بلا تشكيل ولا تطويل ولا ألف خنجرية، والهمزة على الألف ألفًا، والألف المقصورة ياءً */
const normWord = (w: string) =>
  w
    .normalize("NFC")
    .replace(/[\u064B-\u065F\u0670\u0640]/g, "")
    .replace(/[أإآٱ]/g, "ا")
    .replace(/ى/g, "ي")
    .toLowerCase();

// كلمات لا يبدأ بها كلام يقف وحده (يعود على ما قبله)
const CONNECTIVES = new Set(
  [
    "ثم",
    "لكن",
    "ولكن",
    "لكنه",
    "بل",
    "لأن",
    "لأنه",
    "فلذلك",
    "ولذلك",
    "لذلك",
    "وهذا",
    "فهذا",
    "وهذه",
    "فهذه",
    "وكذلك",
    "أيضا",
    "يعني",
    "and",
    "but",
    "so",
    "because",
    "then",
    "which",
    "also",
  ].map(normWord),
);

/**
 * يبدأ الكلام بكلمة وصل؟ بعد التطبيع (RV-72): «أيضاً» و«لِأَنَّ» و«لٰكن» كما تكتبها الترجمات، وبواو أو فاء ملتصقة
 * («وأيضا»، «فلأن»، «فيعني»): كانت لا تُعرف إلا بالرسم الذي في القائمة حرفًا بحرف
 */
export function startsWithConnective(text: string): boolean {
  const w = normWord((text.trim().split(/\s+/)[0] ?? "").replace(/^[^\p{L}]+|[^\p{L}]+$/gu, ""));
  return CONNECTIVES.has(w) || (/^[وف]\p{Script=Arabic}{2}/u.test(w) && CONNECTIVES.has(w.slice(1)));
}

/** ثمن كل جزء إضافي: أكبر من أي فرق في قوة الحدود، فيفوز التقسيم الأقل أجزاءً دائمًا */
const PART_COST = 100;

/**
 * ما يُبنى مرة لكل نص وكل قائمة وقفات وكل قائمة حذف، لا لكل موضوع (RV-74): planTopic لكل موضوع كان يرتب الحذف
 * ويمر على الجمل كلها لكل وقفة ولكل حد، فتصنيف محاضرة ساعة (30 موضوعًا) كان ~22 ms، ويُعاد مع كل تعديل يُحفظ على
 * المهمة (وقفة في الاستوديو، سحب حد، مدة ريل). المفتاح المصفوفة نفسها: قائمة جديدة = حساب جديد
 */
const indexCache = new WeakMap<object, unknown>();
function cachedBy<T>(key: object, make: () => T): T {
  if (!indexCache.has(key)) indexCache.set(key, make());
  return indexCache.get(key) as T;
}
const cueIndex = (cues: Cue[]) =>
  cachedBy(cues, () => {
    const byStart = [...cues].sort((a, b) => a.start - b.start);
    return {
      byStart,
      starts: byStart.map((c) => c.start),
      /** نهايات الجمل التامة، مرتبة */
      sentenceEnds: cues
        .filter((c) => SENTENCE_END.test(c.text.trim()))
        .map((c) => c.end)
        .sort((a, b) => a - b),
    };
  });
const sortedSilences = (silences: Range[]) =>
  cachedBy(silences, () => {
    const list = [...silences].sort((a, b) => a[0] - b[0]);
    return { list, starts: list.map((x) => x[0]) };
  });
const keptOf = (cuts: Range[]) => cachedBy(cuts, () => keptLengthOf(cuts));

/** حدود ممكنة داخل موضوع: الوقفات (منتصفها) ونهايات الجمل، مع قوتها */
export function splitPoints(start: number, end: number, cues: Cue[], silences: Range[]): { t: number; strength: number }[] {
  const pts: { t: number; strength: number }[] = [];
  const { sentenceEnds } = cueIndex(cues);
  // نهاية جملة على بعد أقل من 0.6 ث
  const endsSentence = (t: number) => {
    const i = firstIndex(sentenceEnds, (x) => x > t - 0.6);
    return i < sentenceEnds.length && sentenceEnds[i] < t + 0.6;
  };
  const { list: sil, starts } = sortedSilences(silences);
  for (let i = firstIndex(starts, (x) => x > start + 1); i < sil.length && sil[i][0] < end - 1; i++) {
    const [s, e] = sil[i];
    const len = e - s;
    if (len < 0.3 || e >= end - 1) continue;
    pts.push({ t: (s + e) / 2, strength: Math.min(len, 2) + (endsSentence(s) ? 1 : 0) });
  }
  for (let i = firstIndex(sentenceEnds, (x) => x > start + 1); i < sentenceEnds.length && sentenceEnds[i] < end - 1; i++) {
    const t = sentenceEnds[i];
    if (pts.some((p) => Math.abs(p.t - t) < 0.8)) continue;
    pts.push({ t, strength: 0.6 });
  }
  return pts.sort((a, b) => a.t - b.t);
}

/**
 * يصنّف الموضوع: «يصلح ريلًا» إن كانت مدته (بعد حذف الصمت) في المدى، و«يصلح بعد تقسيمه» إن كان أطول
 * وأمكن تقسيمه عند وقفات أو نهايات جمل إلى أجزاء كلها في المدى ولا يبدأ أحدها بكلمة وصل، وإلا «لا يصلح».
 */
export function planTopic(start: number, end: number, cues: Cue[], silences: Range[], cuts: Range[], reel: [number, number]): TopicPlan {
  const kept = keptOf(cuts);
  const len = kept(start, end);
  if (len < reel[0]) return { kind: "no", parts: [], reason: "short" };
  if (len <= reel[1]) return { kind: "reel", parts: [] };
  const pts = [{ t: start, strength: 0 }, ...splitPoints(start, end, cues, silences), { t: end, strength: 0 }];
  const { byStart, starts } = cueIndex(cues);
  // يبدأ الجزء بعد الحد بكلمة وصل؟ (مرة لكل نقطة، لا لكل زوج)
  const dangles = pts.map(({ t }) => {
    const c = byStart[firstIndex(starts, (x) => x >= t - 0.3)];
    return !!c && startsWithConnective(c.text);
  });
  // أفضل تقسيم: أقل عدد من الأجزاء أولًا (موضوع يصلح بعد تقسيمه لا يُفتَّت)، ثم أقوى الحدود،
  // وعقوبة على كل جزء يبدأ بكلمة وصل
  const best: { score: number; prev: number }[] = pts.map(() => ({ score: -Infinity, prev: -1 }));
  best[0].score = 0;
  for (let i = 1; i < pts.length; i++) {
    for (let j = 0; j < i; j++) {
      if (best[j].score === -Infinity) continue;
      const l = kept(pts[j].t, pts[i].t);
      if (l < reel[0] || l > reel[1]) continue;
      const score = best[j].score + pts[i].strength - (j > 0 && dangles[j] ? 3 : 0) - PART_COST;
      if (score > best[i].score) best[i] = { score, prev: j };
    }
  }
  const last = pts.length - 1;
  if (best[last].score === -Infinity) return { kind: "no", parts: [], reason: "long" };
  const parts: Range[] = [];
  for (let i = last; i > 0; i = best[i].prev) parts.unshift([pts[best[i].prev].t, pts[i].t]);
  return { kind: "split", parts };
}

/** خيارات أقصر وأطول ريل (ث)، في شاشة الريلز والمحوّل */
export const REEL_MIN = [5, 10, 15, 20, 30, 45, 60];
export const REEL_MAX = [30, 45, 60, 90, 120, 180];
/** اختير أقصر ريل: الأطول يرتفع إن لم يعد أطول منه (وإلا صار كل موضوع «لا يصلح» ولا ريل يخرج) */
export const maxAbove = (min: number, max: number) => (min >= max ? (REEL_MAX.find((x) => x > min) ?? min * 2) : max);
/** اختير أطول ريل: الأقصر ينزل إن لم يعد أقصر منه */
export const minBelow = (max: number, min: number) => (max <= min ? ([...REEL_MIN].reverse().find((x) => x < max) ?? 5) : min);

// ======================= خيارات قسم الريلز ومدخله =======================

/** خيارات «الوقفات والتوقيت» في قسم الريلز */
export const SILENCE_DB = [-25, -30, -35, -40, -50, -60];
export const SILENCE_MIN = [0.3, 0.4, 0.5, 0.6, 0.8, 1, 1.5, 2, 3];
export const SILENCE_PAD = [0, 0.05, 0.1, 0.15, 0.2, 0.3, 0.5];
export const SILENCE_PAD_BEFORE = [0, 0.05, 0.1, 0.2, 0.3, 0.5];

/** خيارات التقسيم، محفوظة بين التشغيلات */
export interface ReelsOptions {
  reelMin: number;
  reelMax: number;
  /** كلمات سطر الترجمة في الباقة: null = الجملة كاملة */
  lineWords: number | null;
  pack: boolean;
  removeMusic: boolean;
  alignSpeech: boolean;
  silenceDb: number | null;
  silenceMin: number;
  silencePad: number;
  silencePadBefore: number | null;
}

/**
 * الخيارات المحفوظة بعد فحصها: كل قيمة من خياراتها أو الافتراضية. قيمة ليست في القائمة كانت تُعرض بلا خيار مختار،
 * وأقصر ريل فوق الأطول (من نسخة قديمة أو تخزين معطوب) كان يجعل كل موضوع «لا يصلح» بلا سبب ظاهر
 */
export function cleanReelsOptions(raw: unknown, d: ReelsOptions): ReelsOptions {
  const o = raw && typeof raw === "object" && !Array.isArray(raw) ? (raw as Record<string, unknown>) : {};
  const pick = <T>(v: unknown, list: readonly T[], def: T): T => (list.includes(v as T) ? (v as T) : def);
  const bool = (v: unknown, def: boolean) => (typeof v === "boolean" ? v : def);
  const words = o.lineWords;
  const reelMin = pick(o.reelMin, REEL_MIN, d.reelMin);
  return {
    reelMin,
    reelMax: maxAbove(reelMin, pick(o.reelMax, REEL_MAX, d.reelMax)),
    lineWords:
      words === null || (Number.isInteger(words) && (words as number) >= 1 && (words as number) <= 30)
        ? (words as number | null)
        : d.lineWords,
    pack: bool(o.pack, d.pack),
    removeMusic: bool(o.removeMusic, d.removeMusic),
    alignSpeech: bool(o.alignSpeech, d.alignSpeech),
    silenceDb: pick<number | null>(o.silenceDb, [null, ...SILENCE_DB], d.silenceDb),
    silenceMin: pick(o.silenceMin, SILENCE_MIN, d.silenceMin),
    silencePad: pick(o.silencePad, SILENCE_PAD, d.silencePad),
    silencePadBefore: pick<number | null>(o.silencePadBefore, [null, ...SILENCE_PAD_BEFORE], d.silencePadBefore),
  };
}

/**
 * مسار ملف وسائط كُتب أو لُصق في حقل الرابط: «نسخ كمسار» في ويندوز (بين علامتي تنصيص)، وfile:///…
 * (حروف عربية مرمَّزة %D9…)، ومسار ويندوز أو شبكة أو يونكس. ما ليس ملف وسائط = null
 */
export function localMediaPath(text: string, exts: readonly string[]): string | null {
  const line = text.split(/\r?\n/).find((l) => l.trim()) ?? "";
  let p = line.trim().replace(/^["'“”«]+|["'“”»]+$/g, "");
  if (/^file:\/\//i.test(p)) {
    try {
      const u = new URL(p);
      const path = decodeURIComponent(u.pathname);
      // file://localhost/C:/… هو الملف المحلي نفسه (RV-70)، وكان يصير مسار شبكة \\localhost\C:\… لا يُفتح
      const host = u.hostname.toLowerCase() === "localhost" ? "" : u.hostname;
      p = host ? `\\\\${host}${path.replace(/\//g, "\\")}` : /^\/[A-Za-z]:\//.test(path) ? path.slice(1).replace(/\//g, "\\") : path;
    } catch {
      return null;
    }
  }
  if (!/^(?:[A-Za-z]:[\\/]|\\\\[^\\/]+[\\/]|\/)/.test(p)) return null;
  const ext = p.split(/[\\/]/).pop()?.split(".");
  return ext && ext.length > 1 && exts.includes(ext[ext.length - 1].toLowerCase()) ? p : null;
}

/**
 * رابط فيديو داخل قائمة تشغيل (watch?v=…&list=…، أو من «الراديو» في YouTube Music): الفيديو وحده.
 * القسم يقسّم فيديو واحدًا، وكان الرابط يُعامَل قائمةً كاملة فيُمنع البدء
 */
export function singleVideoUrl(url: string): string {
  try {
    const u = new URL(url);
    const host = u.hostname.toLowerCase().replace(/^(www\.|m\.|music\.)/, "");
    const video =
      host === "youtu.be" || (host === "youtube.com" && (u.searchParams.has("v") || /^\/(shorts|live)\/[\w-]/.test(u.pathname)));
    if (!video || !u.searchParams.has("list")) return url;
    for (const k of ["list", "index", "start_radio", "pp"]) u.searchParams.delete(k);
    return u.toString();
  } catch {
    return url;
  }
}
