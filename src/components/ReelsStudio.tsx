import { convertFileSrc } from "@tauri-apps/api/core";
import { stopRangePlayers } from "./SilenceView";
import {
  memo,
  useCallback,
  useEffect,
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
  useSyncExternalStore,
  type CSSProperties,
  type KeyboardEvent as ReactKeyboardEvent,
  type PointerEvent as RPointerEvent,
} from "react";
import { createPortal } from "react-dom";
import { api, type Cue, type SilenceLevels, type Word } from "../api";
import { formatDuration, formatTimecode } from "../format";
import { useI18n } from "../i18n";
import { isMobile } from "../platform";
import { AUTO_SECS, keptLengthOf, mergeRanges, silenceKey, timeline, type Range, type SilenceEdits } from "../reels";
import {
  clipLines,
  clipMoved,
  clipStats,
  cueAt,
  edgeOrder,
  editLine,
  FRAME_GUESS,
  frameGap,
  editableWords,
  exportedClips,
  FAST_CPS,
  lineSpans,
  lineText,
  movePauseEdge,
  pauseState,
  pauseTooShort,
  pausesIn,
  readingSpeed,
  rulerStep,
  rulerTicks,
  sameEdits,
  silencesNear,
  snapTime,
  srcToOut,
  tenths,
  UNDO_MAX,
  withPause,
  zoomLimits,
  type PauseState,
  type StudioClip,
} from "../studio";
import { NUDGE } from "../topics";
import { Icon } from "./Icon";
import { LineWords } from "./LineWords";
import { Pick } from "./Pick";
import { Segmented } from "./Segmented";
import { StudioLines } from "./StudioLines";
import { StudioPauses } from "./StudioPauses";
import type { ExportOptions } from "./TopicPanel";

/** ارتفاع كل مسار على التايم لاين (بكسل) */
const TRACK = { ruler: 24, topics: 34, parts: 28, audio: 60, subs: 30 };
/** مسافة الالتصاق عند سحب حد المقطع (بكسل) */
const SNAP_PX = 8;
/** أضيق مقطع (بكسل) يبقى فيه لكل حد مقبضه: أضيق منه يتراكب المقبضان (16 بكسل لكل منهما) */
const TWO_HANDLES_PX = 24;
/** باللمس المقبضان أعرض (28 بكسل كما في styles.css)، فيتراكبان في مقطع أعرض */
const twoHandlesPx = () => (window.matchMedia("(hover: none) and (pointer: coarse)").matches ? 40 : TWO_HANDLES_PX);
/** النافذة الضيقة: الاستوديو عمود واحد يُمرَّر رأسيًا (كما في styles.css) */
const NARROW = "(max-width: 900px)";

export interface StudioProps {
  title: string;
  /** ما حُلِّل (الملف أو الرابط): مفتاح ما يتذكره الاستوديو، فرابطان بالعنوان نفسه لا يتشاركان موضعًا ومقطعًا */
  source?: string | null;
  /** الملف المحلي للتشغيل، أو لا شيء (رابط لم يُنزَّل) */
  path: string | null;
  /** طول الملف (ث) */
  duration: number;
  clips: StudioClip[];
  /** الصمت المكتشف، وما يُحذف منه بعد ترك الهامشين */
  silences: Range[];
  cuts: Range[];
  levels?: SilenceLevels;
  cues?: Cue[];
  words?: Word[];
  /** نص الترجمة عُدّل باليد، وحفظ تعديله (الكلمات الجديدة، أو null للنص الأصلي). بدونه لا يُعدَّل النص */
  edited?: boolean;
  onWords?: (words: Word[] | null) => void;
  /** وقفات عدّلها المستخدم، وحفظها (null = كلها بالهامشين)، والهامشان المعتادان [بعد الكلام، قبله]. بدون الحفظ لا تُعدَّل */
  silenceEdits?: SilenceEdits;
  onSilenceEdits?: (edits: SilenceEdits | null) => void;
  pads: [number, number];
  /** مدة الريل (بعد حذف الصمت) */
  reel: [number, number];
  picked: Set<string>;
  onToggle: (key: string) => void;
  onPickFitting: () => void;
  /** يضع حد المقطع (0 البداية، 1 النهاية) عند الوقت t */
  onEdge: (key: string, base: Range, edge: 0 | 1, t: number) => void;
  titleOf: (topic: number) => string;
  onTitle: (topic: number, title: string) => void;
  o: ExportOptions;
  setO: (o: ExportOptions) => void;
  hasCues: boolean;
  /** عدد ما سيُصدَّر الآن، وما تصدّره الباقة */
  exportCount: number;
  packCount: number;
  /** لماذا لا باقة (لا مقطع يصلح): في مشروع تبويب الريلز يشير إلى «طبّق … على هذا الفيديو» لا إلى تحليل جديد */
  packNone?: string;
  onExport: () => void;
  onPack: () => void;
  onTimeline?: () => void;
  onClose: () => void;
}

/** أول فترة محذوفة يقع فيها الوقت t (الفترات مرتبة) */
function cutAt(cuts: Range[], t: number): Range | undefined {
  let lo = 0;
  let hi = cuts.length;
  while (lo < hi) {
    const mid = (lo + hi) >> 1;
    if (cuts[mid][0] - 0.01 <= t) lo = mid + 1;
    else hi = mid;
  }
  const c = cuts[lo - 1];
  return c && t < c[1] - 0.02 ? c : undefined;
}

const clamp = (v: number, lo: number, hi: number) => Math.min(hi, Math.max(lo, v));

/** مدى وقتين معزولًا عن اتجاه ما حوله: في تلميح يبدأ بعنوان عربي كان «0:00–0:51» يظهر «0:51–0:00» */
const timeSpan = (a: number, b: number) => `⁦${formatTimecode(a)}–${formatTimecode(b)}⁩`;

/**
 * الحرف المكتوب لاختصار: من المفتاح نفسه إن كان حرفًا لاتينيًا، وإلا من موضعه (لوحة عربية تكتب حروفها).
 * بالموضع وحده كان Ctrl+Z على لوحة AZERTY (الشائعة في المغرب العربي) لا يتراجع، وCtrl+W يتراجع
 */
const letterOf = (e: KeyboardEvent) =>
  /^[a-z]$/i.test(e.key) ? e.key.toLowerCase() : e.code.startsWith("Key") ? e.code.slice(3).toLowerCase() : "";

type ClipAct = (c: StudioClip, play: boolean) => void;
type Side = "clips" | "text" | "pauses";

/** ما يُرجع الاستوديو إليه حين يُفتح للملف نفسه مرة أخرى (ما دام التطبيق مفتوحًا) */
interface StudioView {
  selKey: string | null;
  side: Side;
  pps: number | null;
  left: number;
  now: number;
}
const views = new Map<string, StudioView>();

/**
 * موضع التشغيل خارج حالة الاستوديو: يتغيّر 25 مرة في الثانية، وكان كل تغيير يعيد رسم الاستوديو كله.
 * يقرؤه رأس التشغيل والوقتان وحدهم، والاستوديو يُرسم حين يتغيّر السطر الظاهر فقط
 */
interface Clock {
  get: () => number;
  set: (at: number) => void;
  on: (fn: () => void) => () => void;
}
function makeClock(at: number): Clock {
  const subs = new Set<() => void>();
  return {
    get: () => at,
    set: (x) => {
      if (x === at) return;
      at = x;
      subs.forEach((fn) => fn());
    },
    on: (fn) => {
      subs.add(fn);
      return () => void subs.delete(fn);
    },
  };
}
const useClock = (c: Clock) => useSyncExternalStore(c.on, c.get);

/** رأس التشغيل: يتحرك بالإزاحة لا بـ left، فلا يعيد ترتيب التايم لاين */
function Playhead({ clock, pps }: { clock: Clock; pps: number }) {
  return <div className="st-head" style={{ left: 0, transform: `translateX(${useClock(clock) * pps}px)` }} aria-hidden="true" />;
}

function NowTime({ clock }: { clock: Clock }) {
  return formatTimecode(useClock(clock));
}

/** الموضع داخل الريل نفسه (بعد حذف الصمت إن اختير)، كما سيظهر في الملف المصدَّر */
function InClipTime({ clock, outAt, len }: { clock: Clock; outAt: (now: number) => number | null; len: number }) {
  const { t } = useI18n();
  const out = outAt(useClock(clock));
  if (out == null) return null;
  return (
    <span className="st-time faint" title={t.studioInClipHint}>
      {t.studioInClip} <span className="ltr-num">{`⁦${formatTimecode(out)} / ${formatTimecode(len)}⁩`}</span>
    </span>
  );
}

/** خطوة في «تراجع» و«إعادة»: ما كان عليه النص، أو الوقفات، أو حدّا مقطع */
type Step = { words: Word[] | null } | { pauses: SilenceEdits | null } | { edge: { key: string; base: Range; range: Range } };

function useNarrow() {
  const [narrow, setNarrow] = useState(() => window.matchMedia(NARROW).matches);
  useEffect(() => {
    const m = window.matchMedia(NARROW);
    const on = () => setNarrow(m.matches);
    m.addEventListener("change", on);
    return () => m.removeEventListener("change", on);
  }, []);
  return narrow;
}

/** المسطرة: نقرة أو سحب ينقل رأس التشغيل */
const Ruler = memo(function Ruler(p: { pps: number; dur: number; onSeek: (clientX: number) => void }) {
  const scrub = useRef(false);
  const step = rulerStep(p.pps);
  return (
    <div
      className="st-ruler"
      style={{ height: TRACK.ruler }}
      onPointerDown={(e) => {
        e.stopPropagation();
        e.currentTarget.setPointerCapture(e.pointerId);
        scrub.current = true;
        p.onSeek(e.clientX);
      }}
      onPointerMove={(e) => scrub.current && p.onSeek(e.clientX)}
      onPointerUp={() => (scrub.current = false)}
      onPointerCancel={() => (scrub.current = false)}
    >
      {rulerTicks(0, p.dur, step).map((x) => (
        <span key={x} className="st-tick" style={{ left: x * p.pps }}>
          {formatTimecode(x).replace(/\.0$/, "")}
        </span>
      ))}
    </div>
  );
});

/** مسار مقاطع (المواضيع أو الأجزاء) بألوان صلاحيتها: نقرة تختار، ونقرتان تشغّلان */
const ClipTrack = memo(function ClipTrack(p: {
  clips: StudioClip[];
  picked: Set<string>;
  selKey: string | null;
  pps: number;
  height: number;
  onClip: ClipAct;
  onSeek: (clientX: number) => void;
}) {
  const { t } = useI18n();
  return (
    <div className="st-track" style={{ height: p.height }} onPointerDown={(e) => p.onSeek(e.clientX)}>
      {p.clips.map((c) => {
        const [s, e] = c.range;
        const on = p.picked.has(c.key);
        return (
          <button
            key={c.key}
            type="button"
            className={`st-clip kind-${c.kind}${on ? " on" : ""}${c.key === p.selKey ? " sel" : ""}`}
            style={{ left: s * p.pps, width: Math.max(3, (e - s) * p.pps) }}
            title={`${c.name} · ${timeSpan(s, e)} · ${t.topicKind[c.kind]}`}
            onPointerDown={(ev) => ev.stopPropagation()}
            onClick={() => p.onClip(c, false)}
            onDoubleClick={() => p.onClip(c, true)}
          >
            {on && <Icon name="check" size={12} />}
            <span className="st-clip-name" dir="auto">
              {c.name}
            </span>
            <span className="st-clip-len">{formatDuration(e - s)}</span>
          </button>
        );
      })}
    </div>
  );
});

/** مقبضا ما يُحذف من الوقفة المختارة: السحب، والأسهم عليهما */
export interface PauseEdgeActs {
  down: (e: RPointerEvent<HTMLSpanElement>) => void;
  move: (e: RPointerEvent<HTMLSpanElement>) => void;
  up: () => void;
  key: (e: ReactKeyboardEvent<HTMLSpanElement>) => void;
}

/** الصوت: الموجة (مرآة حول المنتصف، من −80 dB إلى 0 dB)، والصمت المكتشف، وما يُحذف منه */
const AudioTrack = memo(
  function AudioTrack(p: {
    levels?: SilenceLevels;
    silences: Range[];
    cuts: Range[];
    edits?: SilenceEdits | null;
    pps: number;
    width: number;
    /** «بدون صمت» غير مختار: لا يُحذف شيء، فتُعرض الأجزاء المحذوفة باهتة */
    off?: boolean;
    /** الوقفة المختارة، ومقبضا ما يُحذف منها */
    pause?: PauseState | null;
    edgeActs?: PauseEdgeActs;
    labels?: { start: string; end: string; hint: string };
    onSeek: (clientX: number) => void;
    onDouble?: (clientX: number) => void;
  }) {
    const H = TRACK.audio;
    const mid = H / 2;
    const lv = p.levels;
    // الموجة لا تتغيّر مع اختيار وقفة أو سحب مقبضها
    const wave = useMemo(() => {
      if (!lv?.envelope?.length || !lv.envStep) return null;
      const x0 = lv.envStart ?? 0;
      const step = lv.envStep;
      const amp = (db: number) => ((clamp(db, -80, 0) + 80) / 80) * (mid - 2);
      const x = (i: number) => ((x0 + i * step) * p.pps).toFixed(1);
      const top = lv.envelope.map((db, i) => `${x(i)},${(mid - amp(db)).toFixed(1)}`);
      const bottom = lv.envelope.map((db, i) => `${x(i)},${(mid + amp(db)).toFixed(1)}`).reverse();
      return `M${top.join(" L")} L${bottom.join(" L")} Z`;
    }, [lv, p.pps, mid]);
    const pause = p.pause;
    const edge = (which: 0 | 1, at: number) =>
      p.edgeActs &&
      p.labels && (
        <span
          className={`st-pause-edge ${which ? "end" : "start"}`}
          style={{ left: at * p.pps }}
          role="slider"
          aria-label={which ? p.labels.end : p.labels.start}
          // حدّا المقبض الفعليان (Home وEnd): البداية تقف قبل النهاية بأقل قص والعكس، لا طرفا الوقفة كلها
          aria-valuemin={movePauseEdge(pause!.sil, pause!.cut!, which, -Infinity)[which]}
          aria-valuemax={movePauseEdge(pause!.sil, pause!.cut!, which, Infinity)[which]}
          aria-valuenow={at}
          aria-valuetext={formatTimecode(at)}
          title={p.labels.hint}
          data-edge={which}
          tabIndex={0}
          onKeyDown={p.edgeActs.key}
          onPointerDown={p.edgeActs.down}
          onPointerMove={p.edgeActs.move}
          onPointerUp={p.edgeActs.up}
          onPointerCancel={p.edgeActs.up}
          onDoubleClick={(e) => e.stopPropagation()}
        />
      );
    return (
      <div
        className={`st-track st-audio${p.off ? " off" : ""}`}
        style={{ height: H }}
        onPointerDown={(e) => p.onSeek(e.clientX)}
        onDoubleClick={p.onDouble && ((e) => p.onDouble!(e.clientX))}
      >
        <svg width={p.width} height={H} aria-hidden="true">
          {p.silences.map((sil, i) => (
            <rect
              key={`s${i}`}
              className={p.edits && p.edits[silenceKey(sil)] === null ? "st-sil kept" : "st-sil"}
              x={sil[0] * p.pps}
              width={Math.max(1, (sil[1] - sil[0]) * p.pps)}
              y={0}
              height={H}
            />
          ))}
          {wave && <path className="st-wave" d={wave} />}
          {p.cuts.map(([s, e], i) => (
            <rect
              key={`c${i}`}
              className="st-cut"
              x={s * p.pps}
              width={Math.max(1, (e - s) * p.pps)}
              y={H * 0.15}
              height={H * 0.7}
              rx={2}
            />
          ))}
        </svg>
        {pause && (
          <>
            <div
              className={`st-pause-sel ${pause.kind}`}
              style={{ left: pause.sil[0] * p.pps, width: Math.max(2, (pause.sil[1] - pause.sil[0]) * p.pps) }}
              aria-hidden="true"
            />
            {pause.cut && edge(0, pause.cut[0])}
            {pause.cut && edge(1, pause.cut[1])}
          </>
        )}
      </div>
    );
  },
  // الوقفة المختارة تُبنى من جديد مع كل رسم للاستوديو (ورأس التشغيل يتحرك 25 مرة في الثانية): تُقارن بقيمتها،
  // وإلا أعاد الشريط رسم آلاف مستطيلات الصمت مع كل خطوة
  (a, b) =>
    (Object.keys(a) as (keyof typeof a)[]).every((k) => k === "pause" || a[k] === b[k]) &&
    Object.keys(a).length === Object.keys(b).length &&
    samePause(a.pause, b.pause),
);

function samePause(a?: PauseState | null, b?: PauseState | null) {
  if (a === b) return true;
  if (!a || !b) return false;
  return a.kind === b.kind && a.sil[0] === b.sil[0] && a.sil[1] === b.sil[1] && a.cut?.[0] === b.cut?.[0] && a.cut?.[1] === b.cut?.[1];
}

/** أسطر ترجمة المقطع المختار على خط المصدر، كما ستُصدَّر. النقر المزدوج على سطر يفتحه للتعديل */
const SubTrack = memo(function SubTrack(p: {
  lines?: Cue[];
  spans?: (Range | null)[];
  /** السطر أسرع من القراءة (كما في تبويب النص)، وشرحه */
  fast?: boolean[];
  fastHint?: string;
  /** ترجمة SRT غير مختارة: الأسطر باهتة (لا تُصدَّر) */
  off?: boolean;
  pps: number;
  editHint?: string;
  onSeek: (clientX: number) => void;
  onLine?: (i: number) => void;
}) {
  return (
    <div className={`st-track st-subs${p.off ? " off" : ""}`} style={{ height: TRACK.subs }} onPointerDown={(e) => p.onSeek(e.clientX)}>
      {p.lines?.map((c, i) => {
        const span = p.spans?.[i];
        if (!span) return null;
        const fast = !!p.fast?.[i];
        return (
          <span
            key={i}
            className={`st-sub${fast ? " fast" : ""}`}
            style={{ left: span[0] * p.pps, width: Math.max(2, (span[1] - span[0]) * p.pps) }}
            dir="auto"
            title={[c.text, fast && p.fastHint, p.editHint].filter(Boolean).join("\n")}
            onDoubleClick={p.onLine && (() => p.onLine!(i))}
          >
            {c.text}
          </span>
        );
      })}
    </div>
  );
});

/**
 * استوديو الريلز: الفيديو، وتحته تايم لاين على طريقة برامج المونتاج: المواضيع وأجزاؤها بألوان صلاحيتها،
 * والصوت مع الصمت المكتشف وما يُحذف منه، وأسطر ترجمة المقطع المختار كما ستُصدَّر. حدّا المقطع يُسحبان
 * (ويلتصقان بحدود الصمت والجمل ورأس التشغيل)، وI وO تضعانهما عند رأس التشغيل.
 */
/** حقول الكتابة: فيها تبقى الحروف والمسافة والأسهم للكتابة. مربعات الاختيار ليست منها (المسافة فيها للتشغيل) */
const TYPING = "input:not([type=checkbox]):not([type=radio]), textarea, select, [contenteditable='true']";
/** نافذة أخرى مفتوحة (فوق الاستوديو أو داخله): الاستوديو نفسه نافذة، فكل ما سواه يعني أن المفاتيح ليست له */
/** نافذة تُغلق تبقى لحظة (inert) لحركة الخروج: لا تُحسب، وإلا ضاعت مفاتيح الاستوديو بعد إغلاقها */
const modalAbove = () =>
  [...document.querySelectorAll('[aria-modal="true"]')].some((m) => !m.classList.contains("studio") && !m.closest("[inert]"));

export function ReelsStudio(props: StudioProps) {
  const { t } = useI18n();
  const { clips, o, setO } = props;
  // ما كان عليه الاستوديو آخر مرة لهذا الملف: المقطع المختار، والتبويب، والزووم، والموضع
  const memKey = props.source ?? props.path ?? props.title;
  const [mem] = useState(() => views.get(memKey));
  // طول الفيديو نفسه حين يُعرف: طول التحليل (آخر ترجمة أو موضوع لرابط بلا موجة) قد يقصر عنه، فلا يُصل إلى آخره
  const [mediaDur, setMediaDur] = useState(0);
  const dur = Math.max(1, props.duration, mediaDur);
  // أبعد ما تصل إليه النهاية: TopicPanel يقيّدها بطول الملف المعروف (props.duration) حين يُقاس الصوت (edgeMax)
  const edgeEnd = props.levels?.envelope?.length ? props.duration : dur;
  const cuts = useMemo(() => [...props.cuts].sort((a, b) => a[0] - b[0]), [props.cuts]);
  // ما يبقى بعد الحذف لأي مدى، ببحث ثنائي على فترات الملف مرة واحدة
  const keptOf = useMemo(() => keptLengthOf(cuts), [cuts]);
  const narrow = useNarrow();

  // ===== المقطع المختار =====
  const [selKey, setSelKey] = useState<string | null>(() =>
    mem?.selKey && clips.some((c) => c.key === mem.selKey)
      ? mem.selKey
      : ((clips.find((c) => props.picked.has(c.key)) ?? clips.find((c) => c.kind === "reel") ?? clips[0])?.key ?? null),
  );
  // جزء اختفى (تعديل الوقفات أعاد تقسيم موضوعه): يبقى الاختيار على موضوعه، لا يسقط إلى قائمة المقاطع
  const sel = clips.find((c) => c.key === selKey) ?? (selKey ? clips.find((c) => c.key === selKey.split(".")[0]) : null) ?? null;
  const selNow = sel?.key ?? null;
  const selRange = sel?.range;
  // لا يُعاد حسابها مع كل خطوة لرأس التشغيل (25 مرة في الثانية أثناء التشغيل)
  const stats = useMemo(
    () => (selRange ? clipStats(selRange, props.silences, cuts, keptOf) : null),
    // المدى بقيمتيه: نسخة جديدة منه في كل رسم لا تعني تغيّره
    // eslint-disable-next-line react-hooks/exhaustive-deps
    [selRange?.[0], selRange?.[1], props.silences, cuts, keptOf],
  );
  // الطول الذي سيُصدَّر: بعد الحذف إن اختير «بدون صمت»، وإلا كما هو (كان يُحكم بعد الحذف دائمًا،
  // فيبدو مقطع 100 ث أخضر لريل 15–90 ث ويُصدَّر 100 ث)
  const outLen = stats ? (o.tight ? stats.after : stats.length) : 0;
  const fits = !!stats && outLen >= props.reel[0] && outLen <= props.reel[1];

  // أسطر ترجمة المقطع المختار كما ستُصدَّر (بعد حذف الصمت إن اختير)، وعلى خط المصدر لمسار الترجمة.
  // تُحسب ولو أُلغيت ترجمة SRT: يبقى مسارها (باهتًا) وتبويب النص، لا يختفيان وأنت فيهما
  // قطع المقطع المختار في الناتج: موضع رأس التشغيل داخل الريل، وأسطره
  const clipTl = useMemo(
    () => {
      if (!selRange) return null;
      const removed = o.tight ? silencesNear(cuts, selRange) : [];
      return { removed, tl: timeline([selRange], removed) };
    },
    // eslint-disable-next-line react-hooks/exhaustive-deps
    [selRange?.[0], selRange?.[1], cuts, o.tight],
  );
  const lines = useMemo(() => {
    if (!selRange || !clipTl || !props.cues?.length) return null;
    const { tl, removed } = clipTl;
    const out = clipLines(props.cues, selRange, removed, { maxWords: o.maxWords, maxSecs: o.maxSecs }, props.words, props.silences);
    return { tl, out, spans: lineSpans(out, tl) };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [clipTl, props.cues, props.words, props.silences, o.maxWords, o.maxSecs]);
  const fastLines = useMemo(() => lines?.out.map((c) => readingSpeed(c) > FAST_CPS), [lines]);

  // ===== المشغّل =====
  const video = useRef<HTMLVideoElement>(null);
  // كل حالة للملف الذي عُرفت له: تغيّر الملف (رابط نُزّل والاستوديو مفتوح) يبدأ من جديد بلا خطأ قديم
  const [media, setMedia] = useState<{ path: string; url: string } | null>(null);
  const [failedPath, setFailedPath] = useState<string | null>(null);
  const failed = !!props.path && failedPath === props.path;
  const src = media && media.path === props.path && !failed ? media.url : null;
  const [info, setInfo] = useState<{ src: string; video: boolean; ar: number | null } | null>(null);
  const shown = info?.src === src ? info : null;
  const hasVideo = shown?.video ?? true;
  const [readySrc, setReadySrc] = useState<string | null>(null);
  const ready = !!src && readySrc === src;
  const [clock] = useState(() => makeClock(mem?.now ?? sel?.range[0] ?? 0));
  const setNow = clock.set;
  const [playing, setPlaying] = useState(false);
  // raw: تشغيل ما يُحذف من وقفة وحده («اسمع المحذوف»)، فلا يُقفز عنه وإن كان «بدون صمت» مختارًا
  const live = useRef({ cuts, tight: o.tight, stopAt: null as number | null, raw: false });
  useEffect(() => {
    live.current.cuts = cuts;
    live.current.tight = o.tight;
  }, [cuts, o.tight]);
  const pending = useRef<{ at: number; play: boolean } | null>(null);
  // طول إطار الملف لخطوة , و.: أصغر فرق بين إطارين متتاليين عرضهما المشغّل (تشغيل أو خطوة)، وقبله 1/25
  const [frameLen, setFrameLen] = useState<{ src: string; len: number } | null>(null);
  const frameStep = frameLen?.src === src ? frameLen.len : FRAME_GUESS;
  useEffect(() => {
    const el = video.current;
    if (!ready || !src || !el || !("requestVideoFrameCallback" in el)) return;
    let last: VideoFrameCallbackMetadata | null = null;
    let id = 0;
    const onFrame = (_t: number, m: VideoFrameCallbackMetadata) => {
      const gap = last && frameGap(last, m);
      last = m;
      if (gap) setFrameLen((f) => (f?.src === src && f.len <= gap + 1e-6 ? f : { src, len: gap }));
      id = el.requestVideoFrameCallback(onFrame);
    };
    id = el.requestVideoFrameCallback(onFrame);
    return () => el.cancelVideoFrameCallback(id);
  }, [ready, src]);
  useEffect(() => {
    const path = props.path;
    if (!path) return;
    let alive = true;
    api
      .allowMedia(path)
      .then(() => alive && setMedia({ path, url: convertFileSrc(path) }))
      .catch(() => alive && setFailedPath(path));
    return () => {
      alive = false;
    };
  }, [props.path]);
  useEffect(() => {
    const el = video.current;
    if (!el) return;
    // timeupdate يصل كل ~250 ms: نراقب كل إطار حتى لا يُسمع طرف الصمت المحذوف ولا يتجاوز نهاية المقطع.
    // وtimeupdate نفسه احتياط: النافذة في الخلفية تبطئ الإطارات إلى نحو مرة في الثانية
    let raf = 0;
    let at = -1;
    const step = () => {
      const { cuts, tight, stopAt, raw } = live.current;
      if (tight && !raw) {
        const c = cutAt(cuts, el.currentTime);
        if (c) el.currentTime = c[1];
      }
      if (stopAt != null && el.currentTime >= stopAt - 0.01) {
        live.current.stopAt = null;
        live.current.raw = false;
        el.pause();
      }
      if (Math.abs(el.currentTime - at) >= 0.04) {
        at = el.currentTime;
        setNow(at);
      }
    };
    const tick = () => {
      step();
      raf = requestAnimationFrame(tick);
    };
    const onPlay = () => {
      setPlaying(true);
      cancelAnimationFrame(raf);
      raf = requestAnimationFrame(tick);
    };
    const onStop = () => {
      live.current.raw = false;
      setPlaying(false);
      cancelAnimationFrame(raf);
      setNow(el.currentTime);
    };
    const onTime = () => !el.paused && step();
    el.addEventListener("play", onPlay);
    el.addEventListener("pause", onStop);
    el.addEventListener("ended", onStop);
    el.addEventListener("timeupdate", onTime);
    return () => {
      cancelAnimationFrame(raf);
      el.removeEventListener("play", onPlay);
      el.removeEventListener("pause", onStop);
      el.removeEventListener("ended", onStop);
      el.removeEventListener("timeupdate", onTime);
    };
  }, [src, setNow]);

  /** ينقل رأس التشغيل، ويشغّل إن طُلب حتى `stopAt` (نهاية المقطع) أو بلا حد. raw: بلا قفز عن المحذوف */
  const seek = (at: number, play = false, stopAt: number | null = null, raw = false) => {
    const x = clamp(at, 0, dur);
    setNow(x);
    live.current.stopAt = stopAt;
    live.current.raw = raw && play;
    const el = video.current;
    if (!el || el.readyState < 1) {
      pending.current = { at: x, play };
      return;
    }
    el.currentTime = x;
    if (play) el.play().catch(() => {});
  };
  const togglePlay = () => {
    const el = video.current;
    if (!el) return;
    if (!el.paused) return el.pause();
    live.current.stopAt = null;
    live.current.raw = false;
    el.play().catch(() => {});
  };
  const playClip = (c: StudioClip) => seek(c.range[0], true, c.range[1]);

  // ===== الزووم والتمرير =====
  const scroller = useRef<HTMLDivElement>(null);
  // null حتى يُقاس: أول تكبير كان يجري بالعرض الافتراضي (800) قبل القياس، فطرف المقطع خارج الشاشة الضيقة
  const [measuredW, setViewW] = useState<number | null>(null);
  const viewW = measuredW ?? 800;
  useLayoutEffect(() => {
    const el = scroller.current;
    if (!el) return;
    const measure = () => setViewW(Math.max(200, el.clientWidth));
    measure();
    const ro = new ResizeObserver(measure);
    ro.observe(el);
    return () => ro.disconnect();
  }, []);
  const [fit, maxPps] = zoomLimits(dur, viewW);
  // null = الملف كله في العرض، ويبقى كذلك إن تغيّر حجم النافذة
  const [ppsWant, setPpsWant] = useState<number | null>(() => mem?.pps ?? null);
  const pps = clamp(ppsWant ?? fit, fit, maxPps);
  const W = Math.ceil(dur * pps);
  const scrollLeft = useRef(mem?.left ?? 0);
  // بعد تغيّر الزووم: الوقت `at` يبقى عند البكسل `x` من العرض
  const anchor = useRef<{ at: number; x: number } | null>(null);
  useLayoutEffect(() => {
    const a = anchor.current;
    const el = scroller.current;
    if (a && el) el.scrollLeft = a.at * pps - a.x;
    anchor.current = null;
  }, [pps]);
  const view = (next: number, at: number, x: number) => {
    const p = clamp(next, fit, maxPps);
    // «اعرض الملف كله» (أو تصغير إلى حده) يبقى الملف كله بعد تصغير النافذة: كان يبقى بزووم العرض القديم
    const want = p <= fit * (1 + 1e-9) ? null : p;
    if (Math.abs(p - pps) < 1e-9) {
      setPpsWant(want);
      if (scroller.current) scroller.current.scrollLeft = at * pps - x;
      return;
    }
    anchor.current = { at, x };
    setPpsWant(want);
  };
  const headX = () => clamp(clock.get() * pps - (scroller.current?.scrollLeft ?? 0), 0, viewW);
  const zoomBy = (k: number) => view(pps * k, clock.get(), headX());
  const canZoomIn = pps < maxPps * (1 - 1e-9);
  const canZoomOut = pps > fit * (1 + 1e-9);
  /** يكبّر على المقطع: يملأ 80% من العرض */
  const showClip = (c: StudioClip) => view((viewW * 0.8) / Math.max(0.5, c.range[1] - c.range[0]), c.range[0], viewW * 0.1);
  const zoomRef = useRef({ pps, view });
  useEffect(() => {
    zoomRef.current = { pps, view };
  });
  useEffect(() => {
    const el = scroller.current;
    if (!el) return;
    // Ctrl + العجلة: زووم حول المؤشر، والعجلة وحدها تمرّر أفقيًا كما في برامج المونتاج.
    // في النافذة الضيقة الاستوديو عمود يُمرَّر رأسيًا: العجلة له هناك، والتايم لاين بـ Shift أو بالسحب
    const narrowMq = window.matchMedia(NARROW);
    const onWheel = (e: WheelEvent) => {
      const { pps, view } = zoomRef.current;
      if (e.ctrlKey || e.metaKey) {
        e.preventDefault();
        const x = e.clientX - el.getBoundingClientRect().left;
        // بقدر الحركة: لوحة اللمس (القرص بإصبعين) ترسل حركات صغيرة كثيرة، وكل واحدة كانت تكبّر 1.25 مرة
        const dy = e.deltaY * (e.deltaMode === 1 ? 16 : e.deltaMode === 2 ? 400 : 1);
        view(pps * Math.exp(-clamp(dy, -400, 400) / 450), (el.scrollLeft + x) / pps, x);
      } else if (Math.abs(e.deltaY) > Math.abs(e.deltaX) && el.scrollWidth > el.clientWidth && !narrowMq.matches) {
        e.preventDefault();
        el.scrollLeft += e.deltaY;
      }
    };
    el.addEventListener("wheel", onWheel, { passive: false });
    return () => el.removeEventListener("wheel", onWheel);
  }, []);
  // أثناء التشغيل: التايم لاين يتبع رأس التشغيل
  useEffect(() => {
    const el = scroller.current;
    if (!playing || !el) return;
    const follow = () => {
      const x = clock.get() * pps;
      if (x < el.scrollLeft || x > el.scrollLeft + el.clientWidth - 30) el.scrollLeft = x - el.clientWidth * 0.15;
    };
    follow();
    return clock.on(follow);
  }, [clock, playing, pps]);
  // أول فتح: يرجع إلى موضعه آخر مرة، أو يكبّر على المقطع المختار
  const opened = useRef(false);
  useEffect(() => {
    if (opened.current || measuredW == null) return;
    // في الإطار التالي لا داخل المؤثر نفسه (لا رسم متسلسل)، ومرة واحدة بعد قياس العرض
    const id = requestAnimationFrame(() => {
      opened.current = true;
      if (mem) {
        if (scroller.current) scroller.current.scrollLeft = mem.left;
      } else if (sel) showClip(sel);
    });
    return () => cancelAnimationFrame(id);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [measuredW]);

  const timeAt = (clientX: number) => {
    const el = scroller.current;
    if (!el) return 0;
    return clamp((clientX - el.getBoundingClientRect().left + el.scrollLeft) / pps, 0, dur);
  };

  // الوقفة المختارة على التايم لاين (رقمها في silences)
  const [selPause, setSelPause] = useState<number | null>(null);
  /** يُظهر المدى على التايم لاين إن كان خارج ما يظهر منه، بلا تغيير الزووم */
  const reveal = ([s, e]: Range) => {
    const el = scroller.current;
    if (!el || (e * pps > el.scrollLeft && s * pps < el.scrollLeft + el.clientWidth)) return;
    el.scrollLeft = s * pps - el.clientWidth * 0.1;
  };
  const select = (c: StudioClip, zoom = false) => {
    setSelKey(c.key);
    seek(c.range[0]);
    if (zoom) showClip(c);
    // وقفة مختارة خارج المقطع الجديد تُترك: كان شريطها يبقى وK يغيّرها وهي خارج النظر
    const sil = selPause != null ? props.silences[selPause] : null;
    if (sil && (sil[1] <= c.range[0] || sil[0] >= c.range[1])) setSelPause(null);
  };

  // ===== تراجع وإعادة: النص والوقفات وحدود المقاطع في قائمة واحدة، ما دام الاستوديو مفتوحًا =====
  const undo = useRef<Step[]>([]);
  const redo = useRef<Step[]>([]);
  const [hist, setHist] = useState({ undo: 0, redo: 0 });
  const syncHist = () => setHist({ undo: undo.current.length, redo: redo.current.length });
  const pushUndo = (step: Step) => {
    undo.current.push(step);
    if (undo.current.length > UNDO_MAX) undo.current.shift();
    redo.current = [];
    syncHist();
  };
  /** يضع حدّي مقطع معًا، بالترتيب الذي لا يقصّه فيه قيد نصف الثانية */
  const setRange = (key: string, base: Range, want: Range) => {
    const cur = clips.find((c) => c.key === key)?.range ?? base;
    for (const edge of edgeOrder(cur, want)) props.onEdge(key, base, edge, want[edge]);
  };
  /** حال الشيء نفسه الآن، لعكس الخطوة */
  const stateOf = (step: Step): Step | null => {
    if ("words" in step) return { words: props.edited ? (props.words ?? null) : null };
    if ("pauses" in step) return { pauses: props.silenceEdits ?? null };
    const c = clips.find((x) => x.key === step.edge.key);
    return c ? { edge: { ...step.edge, range: c.range } } : null;
  };
  const applyStep = (step: Step) => {
    if ("words" in step) props.onWords?.(step.words);
    else if ("pauses" in step) props.onSilenceEdits?.(step.pauses);
    else {
      setRange(step.edge.key, step.edge.base, step.edge.range);
      // المقطع الذي رجع حدّاه يُختار ويُظهر على التايم لاين: كان التراجع يغيّر مقطعًا خارج النظر بلا أثر ظاهر
      setSelKey(step.edge.key);
      reveal(step.edge.range);
    }
  };
  /** ما رجع بالتراجع أو الإعادة، لقارئ الشاشة: Ctrl+Z كان يغيّر شيئًا قد يكون خارج النظر بلا أي إعلان */
  const stepName = (step: Step) =>
    "words" in step ? t.studioText : "pauses" in step ? t.studioPauses : (clips.find((c) => c.key === step.edge.key)?.name ?? "");
  const undoLast = () => {
    const step = undo.current.pop();
    if (!step) return;
    const back = stateOf(step);
    applyStep(step);
    if (back) redo.current.push(back);
    syncHist();
    say(`${t.undo}: ${stepName(step)}${"\u200b".repeat(undo.current.length % 2)}`);
  };
  const redoLast = () => {
    const step = redo.current.pop();
    if (!step) return;
    const back = stateOf(step);
    applyStep(step);
    if (back) undo.current.push(back);
    syncHist();
    say(`${t.studioRedo}: ${stepName(step)}${"\u200b".repeat(redo.current.length % 2)}`);
  };

  // ===== سحب حدّي المقطع =====
  const snaps = useMemo(() => {
    const pts: number[] = [];
    for (const [s, e] of props.silences) pts.push(s, e);
    for (const c of props.cues ?? []) pts.push(c.start, c.end);
    // وحدود الكلمات: بالتكبير يقع الحد بين كلمتين، لا في منتصف كلمة (الجمل وحدها بعيدة عن بعضها)
    for (const w of props.words ?? []) pts.push(w.start, w.end);
    return pts;
  }, [props.silences, props.cues, props.words]);
  // أين التصق الحد أثناء السحب (خط ظاهر على التايم لاين)، وما يُعلَن لقارئ الشاشة بعد وضع حد
  const [snapAt, setSnapAt] = useState<number | null>(null);
  const [said, say] = useState("");
  const edgeName = (edge: 0 | 1) => (edge ? t.studioEnd : t.studioStart);
  const sayEdge = useRef<0 | 1 | null>(null);
  useEffect(() => {
    const edge = sayEdge.current;
    sayEdge.current = null;
    if (edge != null && selRange) say(`${edgeName(edge)} ${formatTimecode(selRange[edge])}`);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [selRange?.[0], selRange?.[1]]);
  // سحب حد قرب طرف التايم لاين يمرّره (كما في برامج المونتاج): كان الحد لا يتجاوز ما يظهر من الملف
  const auto = useRef<{ x: number; raf: number; run: (x: number) => void } | null>(null);
  const stopAuto = () => {
    if (auto.current) cancelAnimationFrame(auto.current.raf);
    auto.current = null;
  };
  const autoScroll = (x: number, run: (x: number) => void) => {
    run(x);
    if (auto.current) {
      auto.current.x = x;
      auto.current.run = run;
      return;
    }
    const tick = () => {
      const a = auto.current;
      const el = scroller.current;
      if (!a || !el) return;
      const r = el.getBoundingClientRect();
      const zone = 32;
      const by = a.x < r.left + zone ? -(r.left + zone - a.x) : a.x > r.right - zone ? a.x - (r.right - zone) : 0;
      if (by) {
        const before = el.scrollLeft;
        el.scrollLeft += clamp(by, -zone, zone) * 0.6;
        if (el.scrollLeft !== before) a.run(a.x);
      }
      a.raf = requestAnimationFrame(tick);
    };
    auto.current = { x, run, raf: requestAnimationFrame(tick) };
  };
  useEffect(() => stopAuto, []);
  // السحب تعديل واحد في «تراجع»: المقطع وحدّاه عند بدئه
  const drag = useRef<{ edge: 0 | 1; key: string; base: Range; from: Range } | null>(null);
  // رأس التشغيل عند بدء السحب: يتبع الحد أثناءه، فالالتصاق به كان يعيد الحد إلى مكانه ويقفز 8 نقاط
  const dragNow = useRef(0);
  const edgeOf = (el: HTMLElement): 0 | 1 => (el.dataset.edge === "1" ? 1 : 0);
  /** أين يستقر الحد بعد قيود onEdge (edgeAt): البداية قبل النهاية بـNUDGE ولا تسبق 0، والنهاية لا تتجاوز آخر الملف */
  const edgeTarget = (c: StudioClip, edge: 0 | 1, at: number) =>
    edge ? Math.max(Math.min(at, Math.max(edgeEnd, c.base[1])), c.range[0] + NUDGE) : Math.min(Math.max(0, at), c.range[1] - NUDGE);
  const moveEdge = (edge: 0 | 1, want: number) => {
    if (!sel) return;
    // الصورة ورأس التشغيل حيث استقر الحد لا حيث طُلب: سحب البداية بعد النهاية كان يعرض إطارًا خارج المقطع
    const at = edgeTarget(sel, edge, want);
    props.onEdge(sel.key, sel.base, edge, at);
    // الصورة عند الحد الذي يتحرك: يُرى أين يبدأ المقطع أو ينتهي
    const el = video.current;
    // ورأس التشغيل معها: كان يبقى عند النقطة القديمة، فـI بعد السحب يعيد الحد إليها
    if (el && el.readyState >= 1 && el.paused) {
      el.currentTime = at;
      setNow(at);
    }
  };
  const edgeDown = (e: RPointerEvent<HTMLSpanElement>) => {
    if (!sel) return;
    e.stopPropagation();
    e.currentTarget.setPointerCapture(e.pointerId);
    let edge = edgeOf(e.currentTarget);
    // مقطع أضيق من المقبضين: يتراكبان والأعلى (النهاية) يُمسك دائمًا، فلا تتحرك البداية بالسحب. الأقرب إلى المؤشر
    const [s, en] = sel.range;
    if ((en - s) * pps < twoHandlesPx()) edge = timeAt(e.clientX) < (s + en) / 2 ? 0 : 1;
    drag.current = { edge, key: sel.key, base: sel.base, from: sel.range };
    dragNow.current = clock.get();
  };
  const edgeTo = (clientX: number) => {
    const d = drag.current;
    if (!d || d.key !== sel?.key) return;
    const raw = timeAt(clientX);
    const at = snapTime(raw, [...snaps, dragNow.current], SNAP_PX / pps);
    setSnapAt(at !== raw ? at : null);
    moveEdge(d.edge, at);
  };
  const edgeMove = (e: RPointerEvent<HTMLSpanElement>) => drag.current && autoScroll(e.clientX, (x) => act.current.edgeTo(x));
  const edgeUp = () => {
    stopAuto();
    setSnapAt(null);
    const d = drag.current;
    drag.current = null;
    const now = d && clips.find((c) => c.key === d.key)?.range;
    if (d && now && (now[0] !== d.from[0] || now[1] !== d.from[1])) {
      pushUndo({ edge: { key: d.key, base: d.base, range: d.from } });
      say(`${edgeName(d.edge)} ${formatTimecode(now[d.edge])}`);
    }
  };
  // ضغطات الأسهم المتتالية على حد واحد خطوة واحدة في «تراجع» (كل ضغطة خطوة كانت تملأ القائمة)
  const keyStep = useRef<{ step: Step; at: number } | null>(null);
  /** at: وقت ضغطة السهم (تُدمج مع سابقتها خلال ثانية)، أو null لخطوة مستقلة */
  const edgeUndo = (at: number | null) => {
    if (!sel) return;
    const k = keyStep.current;
    const top = undo.current[undo.current.length - 1];
    if (at !== null && k && k.step === top && "edge" in top && top.edge.key === sel.key && at - k.at < 1000) {
      k.at = at;
      return;
    }
    const step: Step = { edge: { key: sel.key, base: sel.base, range: sel.range } };
    pushUndo(step);
    keyStep.current = at === null ? null : { step, at };
  };
  // بلوحة المفاتيح على الحد نفسه: ← → عُشر ثانية، ومع Shift ثانية؛ وHome وEnd أدنى قيمة للحد وأقصاها كنمط
  // slider (البداية من 0 إلى ما قبل النهاية بـNUDGE، والنهاية مما بعد البداية إلى آخر الملف)، لا رأس التشغيل
  const edgeKey = (e: ReactKeyboardEvent<HTMLSpanElement>) => {
    const far = e.key === "Home" ? -1 : e.key === "End" ? 1 : 0;
    if (!sel || (!far && e.key !== "ArrowLeft" && e.key !== "ArrowRight")) return;
    e.preventDefault();
    e.stopPropagation();
    const edge = edgeOf(e.currentTarget);
    const want = far ? far * Infinity : sel.range[edge] + (e.key === "ArrowLeft" ? -1 : 1) * (e.shiftKey ? 1 : 0.1);
    // الحد عند قيده: لا خطوة «تراجع» بلا تغيير (كانت تمحو «إعادة» كلها بضغطة لا تفعل شيئًا)
    if (Math.abs(edgeTarget(sel, edge, want) - sel.range[edge]) < 1e-6) return;
    edgeUndo(far ? null : e.timeStamp);
    moveEdge(edge, want);
  };
  const setEdgeHere = (edge: 0 | 1) => {
    // I مرة ثانية والحد عند قيده: لا خطوة، ولا إعلان معلّق يقرأ حد مقطع آخر عند تغيّره التالي
    const now = clock.get();
    if (!sel || Math.abs(edgeTarget(sel, edge, now) - sel.range[edge]) < 1e-6) return;
    edgeUndo(null);
    props.onEdge(sel.key, sel.base, edge, now);
    // يُعلَن الحد حيث استقر بعد قيوده (النهاية لا تسبق البداية)، لا حيث طُلب
    sayEdge.current = edge;
  };
  const resetEdges = () => {
    if (!sel || !clipMoved(sel)) return;
    pushUndo({ edge: { key: sel.key, base: sel.base, range: sel.range } });
    keyStep.current = null;
    setRange(sel.key, sel.base, sel.base);
    seek(sel.base[0]);
  };
  const setIn = () => setEdgeHere(0);
  const setOut = () => setEdgeHere(1);

  // ===== تعديل نص الترجمة =====
  const canEdit = !!props.onWords && !!lines;
  const canPause = !!props.onSilenceEdits;
  const [side, setSide] = useState<Side>(() => mem?.side ?? "clips");
  // تبويب لم يعد موجودًا (لا ترجمة لهذا المقطع): القائمة، لا تبويب مختار بلا محتوى
  const sideNow: Side = (side === "text" && !canEdit) || (side === "pauses" && !canPause) ? "clips" : side;
  const textTab = sideNow === "text";
  const pausesTab = sideNow === "pauses";
  const [focusLine, setFocusLine] = useState<{ i: number; n: number } | null>(null);
  const saveWords = (next: Word[] | null) => {
    pushUndo({ words: props.edited ? (props.words ?? null) : null });
    props.onWords?.(next);
  };
  /** يحفظ نص السطر i كما كتبه المستخدم، مكان كلماته (old = نصه حين بدأ التعديل) */
  const editText = (i: number, text: string, old: string) => {
    const span = lines?.spans[i];
    if (!span || !props.onWords || lineText(text) === lineText(old)) return;
    saveWords(editLine(editableWords(props.cues, props.words), props.silences, span, text, old));
  };
  const resetText = () => props.edited && saveWords(null);
  const openLine = (i: number) => {
    if (!canEdit) return;
    setSide("text");
    setFocusLine((f) => ({ i, n: (f?.n ?? 0) + 1 }));
  };
  const playLine = (i: number) => {
    const span = lines?.spans[i];
    if (span) seek(span[0], true, span[1]);
  };

  // ===== تعديل وقفة بعينها: تبقى، أو يُحذف منها ما يُسحب =====
  const pause =
    canPause && selPause != null && props.silences[selPause] ? pauseState(props.silences[selPause], props.silenceEdits, props.pads) : null;
  const pauseShort = !!pause && pauseTooShort(pause);
  const savePauses = (next: SilenceEdits | null, push = true) => {
    if (push) pushUndo({ pauses: props.silenceEdits ?? null });
    props.onSilenceEdits?.(next);
  };
  const pauseAt = (t: number) => props.silences.findIndex(([s, e]) => t >= s && t < e);
  const toggleKeep = (i: number) => {
    const sil = props.silences[i];
    if (!sil) return;
    const st = pauseState(sil, props.silenceEdits, props.pads);
    // لا يُحذف منها شيء أصلًا: «أبقِها» لا تغيّر شيئًا (كانت تُحفظ تعديلًا بلا فرق)
    if (pauseTooShort(st)) return;
    savePauses(withPause(props.silenceEdits, sil, st.kind === "kept" ? undefined : null, props.pads));
  };
  const resetPause = (i: number) =>
    props.silences[i] && savePauses(withPause(props.silenceEdits, props.silences[i], undefined, props.pads));
  const resetPauses = () => props.silenceEdits && savePauses(null);
  /** يختار الوقفة ويشغّل ما حولها، فيُسمع ما يبقى منها */
  const playPause = (i: number) => {
    const sil = props.silences[i];
    if (!sil) return;
    setSelPause(i);
    seek(Math.max(0, sil[0] - 1.5), true, Math.min(dur, sil[1] + 1.5));
  };
  const audioDown = (clientX: number) => {
    const at = timeAt(clientX);
    if (canPause) {
      const i = pauseAt(at);
      setSelPause(i >= 0 ? i : null);
    }
    seek(at);
  };
  const audioDouble = (clientX: number) => {
    const i = pauseAt(timeAt(clientX));
    if (i >= 0) toggleKeep(i);
  };
  // السحب تعديل واحد في «تراجع»: ما كانت عليه الوقفات عند بدئه
  const pauseDrag = useRef<{ edge: 0 | 1; before: SilenceEdits | null } | null>(null);
  const pauseEdgeDown = (e: RPointerEvent<HTMLSpanElement>) => {
    e.stopPropagation();
    e.currentTarget.setPointerCapture(e.pointerId);
    pauseDrag.current = { edge: edgeOf(e.currentTarget), before: props.silenceEdits ?? null };
  };
  const pauseEdgeTo = (clientX: number) => {
    const d = pauseDrag.current;
    if (!d || !pause?.cut) return;
    const next = movePauseEdge(pause.sil, pause.cut, d.edge, timeAt(clientX));
    savePauses(withPause(props.silenceEdits, pause.sil, next, props.pads), false);
  };
  const pauseEdgeMove = (e: RPointerEvent<HTMLSpanElement>) =>
    pauseDrag.current && autoScroll(e.clientX, (x) => act.current.pauseEdgeTo(x));
  const pauseEdgeUp = () => {
    stopAuto();
    const d = pauseDrag.current;
    pauseDrag.current = null;
    // بالقيمة لا بالمرجع: سحب مقبض عند حد الوقفة إلى ما بعده يصنع نسخة جديدة بلا فرق، فكانت خطوة «تراجع» فارغة
    if (d && !sameEdits(d.before, props.silenceEdits)) {
      pushUndo({ pauses: d.before });
      if (pause?.cut) say(`${d.edge ? t.studioPauseCutEnd : t.studioPauseCutStart} ${formatTimecode(pause.cut[d.edge])}`);
    }
  };
  const pauseKeyStep = useRef<{ step: Step; sil: string; at: number } | null>(null);
  // ← → خمسة أجزاء من مئة، ومع Shift ربع ثانية؛ وHome وEnd أدنى قيمة للمقبض وأقصاها كنمط slider
  // (كانا يصلان إلى النافذة فيحرّكان رأس التشغيل إلى طرفي المقطع، كما كان في حدّي المقطع قبل ST-78)
  const pauseEdgeKey = (e: ReactKeyboardEvent<HTMLSpanElement>) => {
    const far = e.key === "Home" ? -1 : e.key === "End" ? 1 : 0;
    if (!pause?.cut || (!far && e.key !== "ArrowLeft" && e.key !== "ArrowRight")) return;
    e.preventDefault();
    e.stopPropagation();
    const edge = edgeOf(e.currentTarget);
    const want = far ? pause.sil[far < 0 ? 0 : 1] : pause.cut[edge] + (e.key === "ArrowLeft" ? -1 : 1) * (e.shiftKey ? 0.25 : 0.05);
    const cut = movePauseEdge(pause.sil, pause.cut, edge, want);
    // المقبض عند قيده: لا خطوة «تراجع» ولا حفظ بلا فرق
    if (Math.abs(cut[edge] - pause.cut[edge]) < 1e-6) return;
    // ضغطات متتالية على مقبض الوقفة نفسها خلال ثانية خطوة واحدة في «تراجع» (كما في حدّي المقطع)
    const k = pauseKeyStep.current;
    const top = undo.current[undo.current.length - 1];
    const merge = !!k && k.step === top && k.sil === pause.key && e.timeStamp - k.at < 1000;
    if (merge) k.at = e.timeStamp;
    else {
      const step: Step = { pauses: props.silenceEdits ?? null };
      pushUndo(step);
      pauseKeyStep.current = { step, sil: pause.key, at: e.timeStamp };
    }
    savePauses(withPause(props.silenceEdits, pause.sil, cut, props.pads), false);
  };
  /** Esc أثناء سحب حد (مقطع أو وقفة): يرجع إلى ما كان عليه عند بدء السحب، كما في برامج المونتاج */
  const cancelDrag = () => {
    stopAuto();
    setSnapAt(null);
    const d = drag.current;
    drag.current = null;
    if (d) setRange(d.key, d.base, d.from);
    const p = pauseDrag.current;
    pauseDrag.current = null;
    if (p) props.onSilenceEdits?.(p.before);
  };

  // ===== لوحة المفاتيح =====
  const onKey = (e: KeyboardEvent) => {
    // نافذة فوق الاستوديو (سؤال الإغلاق مثلًا): مفاتيحها لها، لا تشغيل ولا تعديل للمقطع خلفها
    if (modalAbove()) return;
    // Esc في حقل سطر يلغي مسودته (preventDefault هناك) ولا يغلق الاستوديو
    // وEsc مع وقفة مختارة يلغي اختيارها أولًا
    if (e.key === "Escape") {
      if (e.defaultPrevented) return;
      if (drag.current || pauseDrag.current) return cancelDrag();
      // وفي حقل كتابة (اسم المقطع): يخرج من الحقل، وEsc ثانية تغلق
      const field = (e.target as HTMLElement | null)?.closest?.(TYPING);
      // التركيز إلى الاستوديو لا إلى الصفحة خلفه (قارئ الشاشة وTab يبقيان فيه)
      if (field instanceof HTMLElement) return card.current?.focus();
      if (keys.current?.open) {
        keys.current.open = false;
        return keys.current.querySelector("summary")?.focus();
      }
      return void (selPause != null ? setSelPause(null) : props.onClose());
    }
    const el = e.target as HTMLElement | null;
    if (el?.closest?.(TYPING)) return;
    // مفتاح عالجه عنصره (الأسهم في مفتاح الأقسام أو على حد مقطع): لا يحرّك رأس التشغيل أو يغيّر المقطع أيضًا
    if (e.defaultPrevented) return;
    const letter = letterOf(e);
    if ((e.ctrlKey || e.metaKey) && !e.altKey && (letter === "z" || letter === "y")) {
      const again = letter === "y" || e.shiftKey;
      if (!(again ? redo : undo).current.length) return;
      e.preventDefault();
      return again ? redoLast() : undoLast();
    }
    // اختصارات الاستوديو حروف وحدها: Ctrl+Shift+I وCtrl+= للنظام والمتصفح لا لـ«ابدأ هنا» والتكبير
    if (e.ctrlKey || e.metaKey || e.altKey) return;
    // إبقاء المفتاح مضغوطًا يكرر الحدث: المسافة وK تبدّلان (تشغيل وإيقاف بسرعة)، وI وO مرة تكفي
    if ((e.code === "Space" || letter === "k" || letter === "i" || letter === "o") && e.repeat) {
      if (e.code === "Space") e.preventDefault();
      return;
    }
    if (letter === "k" && selPause != null && canPause) {
      e.preventDefault();
      return toggleKeep(selPause);
    }
    if (letter === "i") return setIn();
    if (letter === "o") return setOut();
    // التكبير بالرمز المكتوب: «−» في AZERTY ليس على مفتاح Minus
    if (e.key === "+" || e.key === "=" || e.code === "NumpadAdd") return zoomBy(1.5);
    if (e.key === "-" || e.code === "NumpadSubtract") return zoomBy(1 / 1.5);
    // , و. خطوة إطار (بمعدل إطارات الملف، frameStep) للخلف وللأمام، والتشغيل يتوقف: لوضع I وO على الكلمة بدقة.
    // بالرمز (AZERTY) وبالموضع (لوحة عربية تكتب «و» و«ز» عليهما)
    const frame = e.key === "," || e.code === "Comma" ? -1 : e.key === "." || e.code === "Period" ? 1 : 0;
    if (frame) {
      e.preventDefault();
      video.current?.pause();
      return seek(clock.get() + frame * frameStep);
    }
    const at = clips.findIndex((c) => c.key === selNow);
    switch (e.code) {
      case "Space":
        e.preventDefault();
        togglePlay();
        break;
      // Home وEnd: إلى بداية المقطع المختار ونهايته (لمراجعة طرفيه بعد سحبهما)
      case "Home":
      case "End":
        if (!sel) return;
        e.preventDefault();
        video.current?.pause();
        seek(sel.range[e.code === "Home" ? 0 : 1]);
        break;
      case "ArrowLeft":
      case "ArrowRight":
        e.preventDefault();
        seek(clock.get() + (e.code === "ArrowLeft" ? -1 : 1) * (e.shiftKey ? 5 : 1));
        break;
      case "ArrowUp":
      case "ArrowDown": {
        e.preventDefault();
        const next = clips[clamp(at + (e.code === "ArrowUp" ? -1 : 1), 0, clips.length - 1)];
        if (next) select(next, true);
        break;
      }
    }
  };

  // أحدث الدوال لمستمعي النافذة وللمسارات المحفوظة (memo): تبقى الدالة نفسها، وتنادي أحدث نسخة
  const acts = {
    onKey,
    select,
    playClip,
    seek,
    timeAt,
    openLine,
    playLine,
    editText,
    undoLast,
    redoLast,
    resetText,
    audioDown,
    audioDouble,
    playPause,
    toggleKeep,
    resetPauses,
    pauseEdgeDown,
    pauseEdgeMove,
    pauseEdgeTo,
    edgeTo,
    pauseEdgeUp,
    pauseEdgeKey,
    toggle: props.onToggle,
  };
  const act = useRef(acts);
  useEffect(() => {
    act.current = acts;
  });
  const onClip = useCallback<ClipAct>((c, play) => (play ? act.current.playClip(c) : act.current.select(c)), []);
  const onSeek = useCallback((clientX: number) => act.current.seek(act.current.timeAt(clientX)), []);
  const onLine = useCallback((i: number) => act.current.openLine(i), []);
  const onPlayLine = useCallback((i: number) => act.current.playLine(i), []);
  const onEditLine = useCallback((i: number, text: string, old: string) => act.current.editText(i, text, old), []);
  const onUndo = useCallback(() => act.current.undoLast(), []);
  const onResetText = useCallback(() => act.current.resetText(), []);
  const onAudioDown = useCallback((clientX: number) => act.current.audioDown(clientX), []);
  const onAudioDouble = useCallback((clientX: number) => act.current.audioDouble(clientX), []);
  const onPlayPause = useCallback((i: number) => act.current.playPause(i), []);
  const onKeepPause = useCallback((i: number) => act.current.toggleKeep(i), []);
  const onResetPauses = useCallback(() => act.current.resetPauses(), []);
  const onPickClip = useCallback((c: StudioClip) => act.current.select(c, true), []);
  const onToggleClip = useCallback((key: string) => act.current.toggle(key), []);
  const pauseLabels = useMemo(() => ({ start: t.studioPauseCutStart, end: t.studioPauseCutEnd, hint: t.studioPauseDragHint }), [t]);
  const pauseEdgeActs = useMemo<PauseEdgeActs>(
    () => ({
      down: (e) => act.current.pauseEdgeDown(e),
      move: (e) => act.current.pauseEdgeMove(e),
      up: () => act.current.pauseEdgeUp(),
      key: (e) => act.current.pauseEdgeKey(e),
    }),
    [],
  );

  const card = useRef<HTMLDivElement>(null);
  const keys = useRef<HTMLDetailsElement>(null);
  const sideBox = useRef<HTMLElement>(null);
  useEffect(() => {
    const opener = document.activeElement as HTMLElement | null;
    card.current?.focus();
    // معاينة مقطع من بطاقة أخرى تتوقف وتختفي: الاستوديو له مشغّله
    stopRangePlayers();
    const down = (e: KeyboardEvent) => act.current.onKey(e);
    // المسافة تنقر الزر المركَّز عند رفعها: نمنعها ما دامت للتشغيل
    // ومربعات الاختيار مثل الأزرار: المسافة تشغّل ولا تُلغي «ضمن التصدير» أو «أبقِ» بصمت
    const up = (e: KeyboardEvent) => {
      const el = e.target as HTMLElement | null;
      if (e.code === "Space" && !el?.closest?.(TYPING) && !modalAbove()) e.preventDefault();
    };
    window.addEventListener("keydown", down);
    window.addEventListener("keyup", up);
    document.body.classList.add("studio-open");
    return () => {
      window.removeEventListener("keydown", down);
      window.removeEventListener("keyup", up);
      document.body.classList.remove("studio-open");
      if (opener?.isConnected) opener.focus();
    };
  }, []);
  // زر مركَّز اختفى (إغلاق شريط الوقفة، «أرجع المعتاد»، «أرجع النص الأصلي»…): التركيز إلى الاستوديو،
  // لا إلى الصفحة خلفه حيث يبدأ قارئ الشاشة من أولها
  useEffect(() => {
    const a = document.activeElement;
    if ((!a || a === document.body) && !modalAbove()) card.current?.focus({ preventScroll: true });
  });
  // يُحفظ عند الإغلاق ليرجع إليه الاستوديو حين يُفتح للملف نفسه
  const latest = useRef<{ key: string; view: StudioView } | null>(null);
  useEffect(() => {
    latest.current = { key: memKey, view: { selKey: selNow, side, pps: ppsWant, left: scrollLeft.current, now: clock.get() } };
  });
  useEffect(
    () => () => {
      const l = latest.current;
      if (!l) return;
      views.delete(l.key);
      views.set(l.key, { ...l.view, left: scrollLeft.current, now: clock.get() });
      if (views.size > 20) views.delete(views.keys().next().value!);
    },
    [clock],
  );

  const topics = useMemo(() => clips.filter((c) => c.part == null), [clips]);
  // في فيديو واحد (أو تايم لاين) يُصدَّر التداخل بين مقطعين مرة واحدة (mergeRanges في التصدير): كان يُحسب مرتين
  const merged = o.join || o.as === "timeline";
  const exportLen = useMemo(() => {
    const ranges = exportedClips(clips, props.picked).map((c) => c.range);
    return (merged ? mergeRanges(ranges) : ranges).reduce((n, [s, e]) => n + (o.tight ? keptOf(s, e) : e - s), 0);
  }, [clips, props.picked, o.tight, keptOf, merged]);
  const parts = useMemo(() => clips.filter((c) => c.part != null), [clips]);
  // طول كل مقطع بعد الحذف للقائمة: بحث ثنائي لكل مقطع، لا نسخ فترات الملف وترتيبها لكل مقطع مع كل رسم
  const afterOf = useMemo(() => new Map(clips.map((c) => [c.key, keptOf(c.range[0], c.range[1])])), [clips, keptOf]);

  // وقفات المقطع المختار لتبويب «الوقفات»
  const pauseList = useMemo(
    () => (selRange ? pausesIn(selRange, props.silences) : []),
    // eslint-disable-next-line react-hooks/exhaustive-deps
    [selRange?.[0], selRange?.[1], props.silences],
  );

  // السطر الظاهر الآن على الفيديو (داخل المقطع المختار فقط)
  const outAt = (now: number) => (clipTl && sel && now >= sel.range[0] && now < sel.range[1] ? srcToOut(clipTl.tl, now) : null);
  const captionAt = useSyncExternalStore(clock.on, () => {
    const out = outAt(clock.get());
    const cue = lines && out != null ? cueAt(lines.out, out) : undefined;
    return cue && lines ? lines.out.indexOf(cue) : -1;
  });
  const caption = lines?.out[captionAt];
  const pausesInSel = stats?.pauses ?? 0;

  // المقطع المختار يبقى ظاهرًا في القائمة حين يُختار من التايم لاين أو بالأسهم (داخل اللوحة وحدها:
  // في النافذة الضيقة تُمرَّر الصفحة كلها، وكان ذلك يسحبها بعيدًا عن التايم لاين)
  useEffect(() => {
    const box = sideBox.current;
    const row = box?.querySelector<HTMLElement>(".st-list li.sel");
    if (!box || !row || box.scrollHeight <= box.clientHeight) return;
    const b = box.getBoundingClientRect();
    const r = row.getBoundingClientRect();
    if (r.top < b.top) box.scrollTop -= b.top - r.top + 4;
    else if (r.bottom > b.bottom) box.scrollTop += r.bottom - b.bottom + 4;
  }, [selNow, sideNow]);

  // القائمة لا تُرسم من جديد مع كل خطوة لرأس التشغيل (25 مرة في الثانية، ومئة مقطع في محاضرة طويلة)
  const clipList = useMemo(
    () => (
      <ol className="st-list" aria-label={t.studioClips}>
        {clips.map((c) => {
          const after = o.tight ? (afterOf.get(c.key) ?? 0) : c.range[1] - c.range[0];
          return (
            <li key={c.key} className={`kind-${c.kind}${c.key === selNow ? " sel" : ""}${c.part != null ? " part" : ""}`}>
              <input
                type="checkbox"
                checked={props.picked.has(c.key)}
                onChange={() => onToggleClip(c.key)}
                aria-label={`${t.studioInclude}: ${c.name}`}
              />
              <button type="button" className="st-list-btn" onClick={() => onPickClip(c)} aria-current={c.key === selNow}>
                <i className={`st-dot kind-${c.kind}`} aria-hidden="true" title={t.topicKind[c.kind]} />
                <span className="st-list-name" dir="auto">
                  {c.name}
                </span>
                <span className="faint ltr-num">{formatDuration(after)}</span>
                {/* يصلح أو لا: اللون وحده لا يقوله لقارئ الشاشة ولا لمن لا يميّز الأحمر من الأخضر */}
                <span className="sr-only">{t.topicKind[c.kind]}</span>
              </button>
            </li>
          );
        })}
      </ol>
    ),
    [clips, selNow, o.tight, afterOf, props.picked, t, onPickClip, onToggleClip],
  );

  const sidePanel = (
    <aside className="st-side" ref={sideBox} key="side">
      {sel && stats ? (
        <div className="st-info">
          <div className="st-info-head">
            <span className={`chip chip-kind chip-${sel.kind}`}>{t.topicKind[sel.kind]}</span>
            {sel.part != null && <span className="chip">{t.topicPart(sel.part + 1)}</span>}
            {/* حدّاه تحرّكا عن المقترح: يُقال ذلك، وزر يرجعهما (خطوة في «تراجع») */}
            {clipMoved(sel) && (
              <button type="button" className="btn btn-sm btn-ghost" onClick={resetEdges} title={t.studioEdgesResetHint}>
                <Icon name="rotateCcw" size={14} /> {t.studioEdgesReset}
              </button>
            )}
          </div>
          <input
            className="input topic-title-input"
            dir="auto"
            value={props.titleOf(sel.topic)}
            placeholder={t.markerTopic(sel.topic + 1)}
            aria-label={t.topicTitleLabel}
            title={t.topicTitleHint}
            onChange={(e) => props.onTitle(sel.topic, e.target.value)}
            // Enter ينهي الكتابة ويرجع إلى الاستوديو فتعود المسافة والحروف اختصارات (كان لا بد من Esc)
            onKeyDown={(e) => {
              if (e.key !== "Enter" || e.nativeEvent.isComposing) return;
              e.preventDefault();
              card.current?.focus();
            }}
          />
          {/* في تبويب النص تُخفى الأرقام فيبقى للأسطر مكان */}
          {!textTab && (
            <>
              <dl className="st-stats">
                <div>
                  <dt>
                    <Icon name="flagStart" size={14} /> {t.studioStart}
                  </dt>
                  <dd className="ltr-num">{formatTimecode(stats.start)}</dd>
                </div>
                <div>
                  <dt>
                    <Icon name="flagEnd" size={14} /> {t.studioEnd}
                  </dt>
                  <dd className="ltr-num">{formatTimecode(stats.end)}</dd>
                </div>
                <div>
                  <dt>
                    <Icon name="clock" size={14} /> {t.studioLength}
                  </dt>
                  <dd className="ltr-num">{formatDuration(stats.length)}</dd>
                </div>
                <div>
                  <dt>
                    <Icon name="wave" size={14} /> {t.studioPauses}
                  </dt>
                  <dd>
                    <span className="ltr-num">{pausesInSel}</span> · <span className="ltr-num">{formatDuration(stats.silent)}</span>
                  </dd>
                </div>
                {/* «بدون صمت» غير مختار: لا يُحذف شيء عند التصدير، فلا يُعرض ما «سيُحذف» */}
                <div className={o.tight ? "cut" : "cut off"}>
                  <dt>
                    <Icon name="scissors" size={14} /> {t.svRemoved}
                  </dt>
                  <dd className="ltr-num">{formatDuration(o.tight ? stats.removed : 0)}</dd>
                </div>
                <div className={fits ? "ok" : "warn"} title={t.topicReelHint(props.reel[0], props.reel[1])}>
                  <dt>
                    <Icon name="timeline" size={14} /> {o.tight ? t.studioAfter : t.studioOut}
                  </dt>
                  {/* يصلح أو لا: بأيقونة ونص لقارئ الشاشة، لا باللون وحده */}
                  <dd>
                    <span className="ltr-num">{formatDuration(outLen)}</span> <Icon name={fits ? "check" : "alert"} size={12} />
                    <span className="sr-only">{fits ? t.topicKind.reel : outLen < props.reel[0] ? t.topicNo.short : t.studioTooLong}</span>
                  </dd>
                </div>
              </dl>
              <div className="st-info-actions">
                <label className="st-check">
                  <input type="checkbox" checked={props.picked.has(sel.key)} onChange={() => props.onToggle(sel.key)} /> {t.studioInclude}
                </label>
                <button type="button" className="btn btn-sm btn-ghost" onClick={setIn} title={t.studioSetInHint}>
                  <Icon name="flagStart" size={14} /> {t.studioSetIn}
                </button>
                <button type="button" className="btn btn-sm btn-ghost" onClick={setOut} title={t.studioSetOutHint}>
                  <Icon name="flagEnd" size={14} /> {t.studioSetOut}
                </button>
              </div>
              {lines && o.subs && <div className="faint">{t.studioLines(lines.out.length)}</div>}
            </>
          )}
        </div>
      ) : (
        <div className="faint">{clips.length ? t.studioPick : t.studioNoTopics}</div>
      )}
      {(canEdit || canPause) && clips.length > 0 && (
        <Segmented<Side>
          label={t.studioSide}
          value={sideNow}
          onChange={setSide}
          options={[
            { value: "clips", label: t.studioClips },
            ...(canEdit ? [{ value: "text" as const, label: t.studioText }] : []),
            ...(canPause ? [{ value: "pauses" as const, label: t.studioPauses }] : []),
          ]}
        />
      )}
      {pausesTab && sel ? (
        <StudioPauses
          silences={props.silences}
          list={pauseList}
          edits={props.silenceEdits}
          pads={props.pads}
          selected={selPause}
          onPlay={onPlayPause}
          onKeep={onKeepPause}
          onResetAll={onResetPauses}
        />
      ) : textTab && lines ? (
        <StudioLines
          lines={lines.out}
          spans={lines.spans}
          current={captionAt}
          follow={playing}
          focus={focusLine}
          edited={!!props.edited}
          canUndo={hist.undo > 0}
          onPlay={onPlayLine}
          onEdit={onEditLine}
          onUndo={onUndo}
          onReset={onResetText}
        />
      ) : clips.length > 0 ? (
        <>
          <div className="st-list-head">
            <b>{t.studioClips}</b>
            <button type="button" className="btn btn-sm btn-ghost" onClick={props.onPickFitting}>
              <Icon name="check" size={14} /> {t.selectReels}
            </button>
          </div>
          {clipList}
        </>
      ) : null}
    </aside>
  );

  const timelinePanel = (
    <section className="st-timeline" aria-label={t.studioTimeline} key="timeline">
      <div className="st-zoom">
        <button
          type="button"
          className="icon-btn sm"
          aria-label={t.studioZoomOut}
          title={t.studioZoomOut}
          disabled={!canZoomOut}
          onClick={() => zoomBy(1 / 1.5)}
        >
          <Icon name="minus" size={16} />
        </button>
        <button
          type="button"
          className="icon-btn sm"
          aria-label={t.studioZoomIn}
          title={t.studioZoomIn}
          disabled={!canZoomIn}
          onClick={() => zoomBy(1.5)}
        >
          <Icon name="plus" size={16} />
        </button>
        <button type="button" className="btn btn-sm btn-ghost" onClick={() => view(fit, 0, 0)}>
          <Icon name="minimize" size={14} /> {t.studioFitAll}
        </button>
        {sel && (
          <button type="button" className="btn btn-sm btn-ghost" onClick={() => showClip(sel)}>
            <Icon name="maximize" size={14} /> {t.studioFitClip}
          </button>
        )}
        {/* تراجع وإعادة لكل تعديل (حدود المقاطع والوقفات والنص): كان زر التراجع في تبويب النص وحده */}
        <button
          type="button"
          className="icon-btn sm"
          aria-label={t.undo}
          title={t.studioTextUndoHint}
          disabled={!hist.undo}
          onClick={undoLast}
        >
          <Icon name="rotateCcw" size={16} />
        </button>
        <button
          type="button"
          className="icon-btn sm"
          aria-label={t.studioRedo}
          title={t.studioRedoHint}
          disabled={!hist.redo}
          onClick={redoLast}
        >
          <Icon name="rotateCw" size={16} />
        </button>
        {pause && selPause != null && (
          <span className={`st-pausebar ${pause.kind}`} role="group" aria-label={t.studioPause}>
            <Icon name="wave" size={14} />
            <span>
              {t.studioPauseInfo(
                formatTimecode(pause.sil[0]),
                t.secs(tenths(pause.sil[1] - pause.sil[0])),
                pause.cut ? t.secs(tenths(pause.removed)) : null,
              )}
            </span>
            <label className="st-check" title={pauseShort ? t.studioPauseShort : t.studioPauseKeepHint}>
              <input
                type="checkbox"
                checked={pause.kind === "kept" || pauseShort}
                disabled={pauseShort}
                onChange={() => toggleKeep(selPause)}
              />{" "}
              {t.studioPauseKeep}
            </label>
            {/* ما سيُحذف وحده، ولو كان التشغيل «بدون صمت»: هل فيه نفَس أو أول كلمة؟ */}
            {pause.cut && (
              <button
                type="button"
                className="btn btn-sm btn-ghost"
                disabled={!src}
                onClick={() => pause.cut && seek(pause.cut[0], true, pause.cut[1], true)}
                title={t.studioPauseHearHint}
              >
                <Icon name="play" size={14} /> {t.studioPauseHear}
              </button>
            )}
            {pause.kind !== "auto" && (
              <button type="button" className="btn btn-sm btn-ghost" onClick={() => resetPause(selPause)} title={t.studioPauseAutoHint}>
                {t.studioPauseAuto}
              </button>
            )}
            <button
              type="button"
              className="icon-btn sm"
              aria-label={t.studioPauseClose}
              title={t.studioPauseClose}
              onClick={() => setSelPause(null)}
            >
              <Icon name="x" size={14} />
            </button>
          </span>
        )}
        <span className="st-legend faint">
          <span>
            <i className="st-sw sil" /> {t.studioSilence}
          </span>
          <span className={o.tight ? undefined : "off"}>
            <i className="st-sw cut" /> {t.svCut}
          </span>
          {canPause && (
            <span>
              <i className="st-sw kept" /> {t.studioPauseKeptLegend}
            </span>
          )}
        </span>
      </div>
      <div className="st-tl" dir="ltr">
        <div className="st-labels" aria-hidden="true">
          <div style={{ height: TRACK.ruler }} />
          <div style={{ height: TRACK.topics }} title={t.studioTrackTopics}>
            <Icon name="list" size={14} /> <span>{t.studioTrackTopics}</span>
          </div>
          {parts.length > 0 && (
            <div style={{ height: TRACK.parts }} title={t.studioTrackParts}>
              <Icon name="scissors" size={14} /> <span>{t.studioTrackParts}</span>
            </div>
          )}
          <div style={{ height: TRACK.audio }} title={t.studioTrackAudio}>
            <Icon name="wave" size={14} /> <span>{t.studioTrackAudio}</span>
          </div>
          {props.hasCues && (
            <div style={{ height: TRACK.subs }} title={t.studioTrackSubs}>
              <Icon name="captions" size={14} /> <span>{t.studioTrackSubs}</span>
            </div>
          )}
        </div>
        <div className="st-scroll" ref={scroller} onScroll={(e) => (scrollLeft.current = e.currentTarget.scrollLeft)}>
          <div className="st-canvas" style={{ width: W }} onPointerDown={(e) => e.target === e.currentTarget && onSeek(e.clientX)}>
            <Ruler pps={pps} dur={dur} onSeek={onSeek} />
            <ClipTrack
              clips={topics}
              picked={props.picked}
              selKey={selNow}
              pps={pps}
              height={TRACK.topics}
              onClip={onClip}
              onSeek={onSeek}
            />
            {parts.length > 0 && (
              <ClipTrack
                clips={parts}
                picked={props.picked}
                selKey={selNow}
                pps={pps}
                height={TRACK.parts}
                onClip={onClip}
                onSeek={onSeek}
              />
            )}
            <AudioTrack
              levels={props.levels}
              silences={props.silences}
              cuts={cuts}
              edits={props.silenceEdits}
              pps={pps}
              width={W}
              off={!o.tight}
              pause={pause}
              edgeActs={pauseEdgeActs}
              labels={pauseLabels}
              onSeek={canPause ? onAudioDown : onSeek}
              onDouble={canPause ? onAudioDouble : undefined}
            />
            {props.hasCues && (
              <SubTrack
                lines={lines?.out}
                spans={lines?.spans}
                fast={fastLines}
                fastHint={t.studioFastHint(FAST_CPS)}
                off={!o.subs}
                pps={pps}
                editHint={canEdit ? t.studioLineEditHint : undefined}
                onSeek={onSeek}
                onLine={canEdit ? onLine : undefined}
              />
            )}
            {sel && (
              <div className="st-band" style={{ left: sel.range[0] * pps, width: Math.max(2, (sel.range[1] - sel.range[0]) * pps) }}>
                <span
                  className="st-edge start"
                  role="slider"
                  aria-label={t.studioStart}
                  aria-valuemin={0}
                  aria-valuemax={sel.range[1] - NUDGE}
                  aria-valuenow={sel.range[0]}
                  aria-valuetext={formatTimecode(sel.range[0])}
                  title={t.studioDragHint}
                  data-edge="0"
                  tabIndex={0}
                  onKeyDown={edgeKey}
                  onPointerDown={edgeDown}
                  onPointerMove={edgeMove}
                  onPointerUp={edgeUp}
                  onPointerCancel={edgeUp}
                />
                <span
                  className="st-edge end"
                  role="slider"
                  aria-label={t.studioEnd}
                  aria-valuemin={sel.range[0] + NUDGE}
                  aria-valuemax={Math.max(edgeEnd, sel.base[1])}
                  aria-valuenow={sel.range[1]}
                  aria-valuetext={formatTimecode(sel.range[1])}
                  title={t.studioDragHint}
                  data-edge="1"
                  tabIndex={0}
                  onKeyDown={edgeKey}
                  onPointerDown={edgeDown}
                  onPointerMove={edgeMove}
                  onPointerUp={edgeUp}
                  onPointerCancel={edgeUp}
                />
              </div>
            )}
            {snapAt != null && <div className="st-head st-snap" style={{ left: snapAt * pps }} aria-hidden="true" />}
            <Playhead clock={clock} pps={pps} />
          </div>
        </div>
      </div>
    </section>
  );

  // الصورة كما تظهر داخل الإطار (object-fit: contain): السطر فوق الصورة نفسها، لا فوق الحواف السوداء
  // لفيديو عمودي في مساحة عريضة
  const frame = shown?.ar ? ({ "--ar": shown.ar } as CSSProperties) : undefined;

  return createPortal(
    <div className="studio" ref={card} tabIndex={-1} role="dialog" aria-modal="true" aria-label={t.studioTitle}>
      {/* الحد بعد سحبه بالفأرة أو وضعه بـ I وO يُعلَن لقارئ الشاشة (الأسهم على المقبض يقرؤها هو) */}
      <span className="sr-only" role="status" aria-live="polite">
        {said}
      </span>
      <header className="st-top">
        <Icon name="film" size={18} />
        <h2 dir="auto" title={props.title || undefined}>
          {props.title || t.studioTitle}
        </h2>
        <span className="faint">{t.studioSummary(topics.length, props.packCount)}</span>
        {/* قائمة الاختصارات تُفتح بالنقر أو Enter، لا بالمرور وحده (يصلها لوح المفاتيح واللمس) */}
        <details
          className="st-keys"
          ref={keys}
          onBlur={(e) => {
            if (!e.currentTarget.contains(e.relatedTarget as Node | null)) e.currentTarget.open = false;
          }}
        >
          <summary className="faint" title={t.studioKeys}>
            <Icon name="help" size={14} /> <span>{t.studioKeys}</span>
          </summary>
          <ul className="st-keys-list more-menu-list">
            {t.studioKeysHint.split(" · ").map((k) => (
              <li key={k}>{k}</li>
            ))}
          </ul>
        </details>
        <button type="button" className="icon-btn" aria-label={t.studioClose} title={t.studioClose} onClick={props.onClose}>
          <Icon name="x" size={18} />
        </button>
      </header>

      <section className="st-stage" aria-label={t.previewLabel}>
        <div className={`st-video${hasVideo ? "" : " audio-only"}`}>
          <div className={`st-frame${frame ? " fitted" : ""}`} style={frame}>
            {src ? (
              <video
                key={src}
                ref={video}
                src={src}
                preload="auto"
                playsInline
                onClick={togglePlay}
                onLoadedMetadata={(e) => {
                  const el = e.currentTarget;
                  setInfo({
                    src,
                    video: el.videoWidth > 0,
                    ar: el.videoWidth > 0 && el.videoHeight > 0 ? el.videoWidth / el.videoHeight : null,
                  });
                  if (Number.isFinite(el.duration) && el.duration > 0) setMediaDur(el.duration);
                  const p = pending.current;
                  pending.current = null;
                  el.currentTime = p?.at ?? clock.get();
                  if (p?.play) el.play().catch(() => {});
                }}
                onLoadedData={() => setReadySrc(src)}
                onError={() => {
                  setPlaying(false);
                  setFailedPath(props.path);
                }}
              />
            ) : null}
            {caption && o.subs && (
              <div className="st-caption" dir="auto">
                <span>{caption.text}</span>
              </div>
            )}
          </div>
          {/* حتى أول إطار: «جارٍ فتح الفيديو» لا مساحة سوداء صامتة (ملف كبير على قرص بطيء) */}
          {(!src || !ready) && (
            <div className="st-novideo faint" role="status">
              <Icon name="film" size={28} />
              <span>{props.path ? (failed ? t.studioCantPlay : t.studioLoading) : t.studioNoFile}</span>
            </div>
          )}
          {!hasVideo && ready && (
            <div className="st-novideo faint">
              <Icon name="wave" size={28} />
            </div>
          )}
        </div>
        <div className="st-transport">
          <button type="button" className="btn btn-primary btn-sm" disabled={!src} onClick={togglePlay} title={t.studioPlayKey}>
            <Icon name={playing ? "pause" : "play"} size={16} /> {playing ? t.svPause : t.svPlay}
          </button>
          {sel && (
            <button type="button" className="btn btn-sm" disabled={!src} onClick={() => playClip(sel)}>
              <Icon name="play" size={16} /> {t.studioPlayClip}
            </button>
          )}
          <span className="st-time ltr-num">
            <NowTime clock={clock} /> <span className="faint">/ {formatTimecode(dur)}</span>
          </span>
          <InClipTime clock={clock} outAt={outAt} len={outLen} />
          <label className="st-check" title={t.studioTightHint}>
            <input type="checkbox" checked={o.tight} onChange={(e) => setO({ ...o, tight: e.target.checked })} /> {t.exportTight}
          </label>
        </div>
      </section>

      {/* في النافذة الضيقة التايم لاين تحت الفيديو مباشرة، فيأتي قبل اللوحة في ترتيب Tab أيضًا (كان بعدها
          في الترتيب وقبلها على الشاشة) */}
      {narrow ? [timelinePanel, sidePanel] : [sidePanel, timelinePanel]}

      {/* ===== التصدير ===== */}
      <footer className="st-export">
        <div className="st-opts">
          <Segmented<string>
            label={t.exportAs}
            value={o.join ? "join" : "split"}
            onChange={(v) => setO({ ...o, join: v === "join" })}
            options={[
              { value: "split", label: t.exportSeparate },
              { value: "join", label: t.exportJoin },
            ]}
          />
          {props.hasCues && (
            <>
              <label className="st-check">
                <input type="checkbox" checked={o.subs} onChange={(e) => setO({ ...o, subs: e.target.checked })} /> {t.exportSubs}
              </label>
              <LineWords value={o.maxWords} disabled={!o.subs} onChange={(maxWords) => setO({ ...o, maxWords })} />
              <Pick<number | null>
                label={t.lineSecs}
                value={o.maxSecs}
                disabled={!o.subs}
                onChange={(v) => setO({ ...o, maxSecs: v })}
                title={t.lineSecsHint}
                options={[{ value: AUTO_SECS, label: t.lineSecsAuto }, ...[2, 3, 3.5, 5].map((v) => ({ value: v, label: t.secs(v) }))]}
              />
            </>
          )}
          <label className="st-check" title={t.removeMusicHint}>
            <input type="checkbox" checked={!!o.removeMusic} onChange={(e) => setO({ ...o, removeMusic: e.target.checked })} />
            <Icon name="musicOff" size={14} /> {t.removeMusic}
          </label>
        </div>
        <div className="st-actions">
          {/* طول ما سيُصدَّر من المختار كله (بعد حذف الصمت إن اختير)، قبل الضغط على «صدّر» */}
          {exportLen > 0 && (
            <span className="faint" title={t.studioExportLenHint}>
              {t.studioExportLen} <span className="ltr-num">{formatDuration(exportLen)}</span>
            </span>
          )}
          {props.onTimeline && !isMobile && (
            <button
              type="button"
              className="btn btn-sm"
              disabled={!props.exportCount}
              title={t.timelineExportHint}
              onClick={props.onTimeline}
            >
              <Icon name="timeline" size={14} /> {t.timelineExport}
            </button>
          )}
          <button type="button" className="btn btn-sm" disabled={!props.exportCount} onClick={props.onExport}>
            <Icon name="scissors" size={14} /> {props.exportCount ? t.exportSelected(o.join ? 1 : props.exportCount) : t.exportNone}
          </button>
          <button
            type="button"
            className="btn btn-primary btn-sm"
            disabled={!props.packCount}
            title={props.packCount ? t.reelsPackHint : (props.packNone ?? t.reelsPackNone)}
            onClick={props.onPack}
          >
            <Icon name="layers" size={14} /> {t.reelsPack(props.packCount)}
          </button>
        </div>
      </footer>
    </div>,
    document.body,
  );
}
