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
  type KeyboardEvent as ReactKeyboardEvent,
  type PointerEvent as RPointerEvent,
} from "react";
import { createPortal } from "react-dom";
import { api, type Cue, type SilenceLevels, type Word } from "../api";
import { formatDuration, formatTimecode } from "../format";
import { useI18n } from "../i18n";
import { isMobile } from "../platform";
import { AUTO_SECS, exportCues, silenceKey, timeline, type Range, type SilenceEdits } from "../reels";
import {
  clipStats,
  cueAt,
  editLine,
  editableWords,
  lineSpans,
  lineText,
  movePauseEdge,
  pauseState,
  pausesIn,
  rulerStep,
  rulerTicks,
  snapTime,
  srcToOut,
  tenths,
  withPause,
  zoomLimits,
  type PauseState,
  type StudioClip,
} from "../studio";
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

export interface StudioProps {
  title: string;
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

type ClipAct = (c: StudioClip, play: boolean) => void;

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
            title={`${c.name} · ${formatTimecode(s)}–${formatTimecode(e)} · ${t.topicKind[c.kind]}`}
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

/** الصوت: الموجة (مرآة حول المنتصف، من −80 dB إلى 0 dB)، والصمت المكتشف، وما يُحذف منه */
/** مقبضا ما يُحذف من الوقفة المختارة: السحب، والأسهم عليهما */
export interface PauseEdgeActs {
  down: (e: RPointerEvent<HTMLSpanElement>) => void;
  move: (e: RPointerEvent<HTMLSpanElement>) => void;
  up: () => void;
  key: (e: ReactKeyboardEvent<HTMLSpanElement>) => void;
}

const AudioTrack = memo(
  function AudioTrack(p: {
    levels?: SilenceLevels;
    silences: Range[];
    cuts: Range[];
    edits?: SilenceEdits | null;
    pps: number;
    width: number;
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
          aria-valuemin={pause!.sil[0]}
          aria-valuemax={pause!.sil[1]}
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
        className="st-track st-audio"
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
  pps: number;
  editHint?: string;
  onSeek: (clientX: number) => void;
  onLine?: (i: number) => void;
}) {
  return (
    <div className="st-track st-subs" style={{ height: TRACK.subs }} onPointerDown={(e) => p.onSeek(e.clientX)}>
      {p.lines?.map((c, i) => {
        const span = p.spans?.[i];
        if (!span) return null;
        return (
          <span
            key={i}
            className="st-sub"
            style={{ left: span[0] * p.pps, width: Math.max(2, (span[1] - span[0]) * p.pps) }}
            dir="auto"
            title={p.editHint ? `${c.text}\n${p.editHint}` : c.text}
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
  const dur = Math.max(1, props.duration);
  const cuts = useMemo(() => [...props.cuts].sort((a, b) => a[0] - b[0]), [props.cuts]);

  // ===== المقطع المختار =====
  const [selKey, setSelKey] = useState<string | null>(
    () => (clips.find((c) => props.picked.has(c.key)) ?? clips.find((c) => c.kind === "reel") ?? clips[0])?.key ?? null,
  );
  // جزء اختفى (تعديل الوقفات أعاد تقسيم موضوعه): يبقى الاختيار على موضوعه، لا يسقط إلى قائمة المقاطع
  const sel = clips.find((c) => c.key === selKey) ?? (selKey ? clips.find((c) => c.key === selKey.split(".")[0]) : null) ?? null;
  const selNow = sel?.key ?? null;
  const stats = sel ? clipStats(sel.range, props.silences, cuts) : null;
  // الطول الذي سيُصدَّر: بعد الحذف إن اختير «بدون صمت»، وإلا كما هو (كان يُحكم بعد الحذف دائمًا،
  // فيبدو مقطع 100 ث أخضر لريل 15–90 ث ويُصدَّر 100 ث)
  const outLen = stats ? (o.tight ? stats.after : stats.length) : 0;
  const fits = !!stats && outLen >= props.reel[0] && outLen <= props.reel[1];

  // أسطر ترجمة المقطع المختار كما ستُصدَّر (بعد حذف الصمت إن اختير)، وعلى خط المصدر لمسار الترجمة
  const selRange = sel?.range;
  const lines = useMemo(() => {
    if (!selRange || !props.cues?.length || !o.subs) return null;
    const removed = o.tight ? cuts : [];
    const tl = timeline([selRange], removed);
    const out = exportCues(props.cues, [selRange], removed, { maxWords: o.maxWords, maxSecs: o.maxSecs }, props.words, props.silences);
    return { tl, out, spans: lineSpans(out, tl) };
    // المدى بقيمتيه: نسخة جديدة منه في كل رسم لا تعني تغيّره
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [selRange?.[0], selRange?.[1], props.cues, props.words, props.silences, cuts, o.subs, o.tight, o.maxWords, o.maxSecs]);

  // ===== المشغّل =====
  const media = useRef<HTMLVideoElement>(null);
  const [src, setSrc] = useState<string | null>(null);
  const [failed, setFailed] = useState(false);
  const [hasVideo, setHasVideo] = useState(true);
  const [now, setNow] = useState(() => sel?.range[0] ?? 0);
  const [playing, setPlaying] = useState(false);
  const live = useRef({ cuts, tight: o.tight, stopAt: null as number | null });
  useEffect(() => {
    live.current.cuts = cuts;
    live.current.tight = o.tight;
  }, [cuts, o.tight]);
  const pending = useRef<{ at: number; play: boolean } | null>(null);
  useEffect(() => {
    if (!props.path) return;
    let alive = true;
    api
      .allowMedia(props.path)
      .then(() => alive && setSrc(convertFileSrc(props.path!)))
      .catch(() => alive && setFailed(true));
    return () => {
      alive = false;
    };
  }, [props.path]);
  useEffect(() => {
    const el = media.current;
    if (!el) return;
    // timeupdate يصل كل ~250 ms: نراقب كل إطار حتى لا يُسمع طرف الصمت المحذوف ولا يتجاوز نهاية المقطع.
    // وtimeupdate نفسه احتياط: النافذة في الخلفية تبطئ الإطارات إلى نحو مرة في الثانية
    let raf = 0;
    let shown = -1;
    const step = () => {
      const { cuts, tight, stopAt } = live.current;
      if (tight) {
        const c = cutAt(cuts, el.currentTime);
        if (c) el.currentTime = c[1];
      }
      if (stopAt != null && el.currentTime >= stopAt - 0.01) {
        live.current.stopAt = null;
        el.pause();
      }
      if (Math.abs(el.currentTime - shown) >= 0.04) {
        shown = el.currentTime;
        setNow(shown);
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
  }, [src]);

  /** ينقل رأس التشغيل، ويشغّل إن طُلب حتى `stopAt` (نهاية المقطع) أو بلا حد */
  const seek = (at: number, play = false, stopAt: number | null = null) => {
    const x = clamp(at, 0, dur);
    setNow(x);
    live.current.stopAt = stopAt;
    const el = media.current;
    if (!el || el.readyState < 1) {
      pending.current = { at: x, play };
      return;
    }
    el.currentTime = x;
    if (play) el.play().catch(() => {});
  };
  const togglePlay = () => {
    const el = media.current;
    if (!el) return;
    if (!el.paused) return el.pause();
    live.current.stopAt = null;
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
  const [ppsWant, setPpsWant] = useState<number | null>(null);
  const pps = clamp(ppsWant ?? fit, fit, maxPps);
  const W = Math.ceil(dur * pps);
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
    if (Math.abs(p - pps) < 1e-9) {
      if (scroller.current) scroller.current.scrollLeft = at * pps - x;
      return;
    }
    anchor.current = { at, x };
    setPpsWant(p);
  };
  const headX = () => clamp(now * pps - (scroller.current?.scrollLeft ?? 0), 0, viewW);
  const zoomBy = (k: number) => view(pps * k, now, headX());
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
    const narrow = window.matchMedia("(max-width: 900px)");
    const onWheel = (e: WheelEvent) => {
      const { pps, view } = zoomRef.current;
      if (e.ctrlKey || e.metaKey) {
        e.preventDefault();
        const x = e.clientX - el.getBoundingClientRect().left;
        view(pps * (e.deltaY < 0 ? 1.25 : 0.8), (el.scrollLeft + x) / pps, x);
      } else if (Math.abs(e.deltaY) > Math.abs(e.deltaX) && el.scrollWidth > el.clientWidth && !narrow.matches) {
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
    const x = now * pps;
    if (x < el.scrollLeft || x > el.scrollLeft + el.clientWidth - 30) el.scrollLeft = x - el.clientWidth * 0.15;
  }, [now, playing, pps]);
  // أول فتح: يكبّر على المقطع المختار
  const opened = useRef(false);
  useEffect(() => {
    if (opened.current || !sel || measuredW == null) return;
    opened.current = true;
    showClip(sel);
    // مرة واحدة بعد قياس العرض
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [measuredW]);

  const timeAt = (clientX: number) => {
    const el = scroller.current;
    if (!el) return 0;
    return clamp((clientX - el.getBoundingClientRect().left + el.scrollLeft) / pps, 0, dur);
  };

  const select = (c: StudioClip, zoom = false) => {
    setSelKey(c.key);
    seek(c.range[0]);
    if (zoom) showClip(c);
  };

  // ===== سحب حدّي المقطع =====
  const snaps = useMemo(() => {
    const pts: number[] = [];
    for (const [s, e] of props.silences) pts.push(s, e);
    for (const c of props.cues ?? []) pts.push(c.start, c.end);
    return pts;
  }, [props.silences, props.cues]);
  const drag = useRef<0 | 1 | null>(null);
  // رأس التشغيل عند بدء السحب: يتبع الحد أثناءه، فالالتصاق به كان يعيد الحد إلى مكانه ويقفز 8 نقاط
  const dragNow = useRef(0);
  const edgeOf = (el: HTMLElement): 0 | 1 => (el.dataset.edge === "1" ? 1 : 0);
  const moveEdge = (edge: 0 | 1, at: number) => {
    if (!sel) return;
    props.onEdge(sel.key, sel.base, edge, at);
    // الصورة عند الحد الذي يتحرك: يُرى أين يبدأ المقطع أو ينتهي
    const el = media.current;
    // ورأس التشغيل معها: كان يبقى عند النقطة القديمة، فـI بعد السحب يعيد الحد إليها
    if (el && el.readyState >= 1 && el.paused) {
      el.currentTime = at;
      setNow(at);
    }
  };
  const edgeDown = (e: RPointerEvent<HTMLSpanElement>) => {
    e.stopPropagation();
    e.currentTarget.setPointerCapture(e.pointerId);
    drag.current = edgeOf(e.currentTarget);
    dragNow.current = now;
  };
  const edgeMove = (e: RPointerEvent<HTMLSpanElement>) => {
    if (drag.current == null) return;
    moveEdge(drag.current, snapTime(timeAt(e.clientX), [...snaps, dragNow.current], SNAP_PX / pps));
  };
  const edgeUp = () => {
    drag.current = null;
  };
  // بلوحة المفاتيح على الحد نفسه: ← → عُشر ثانية، ومع Shift ثانية
  const edgeKey = (e: ReactKeyboardEvent<HTMLSpanElement>) => {
    if (!sel || (e.key !== "ArrowLeft" && e.key !== "ArrowRight")) return;
    e.preventDefault();
    e.stopPropagation();
    const edge = edgeOf(e.currentTarget);
    moveEdge(edge, sel.range[edge] + (e.key === "ArrowLeft" ? -1 : 1) * (e.shiftKey ? 1 : 0.1));
  };
  const setIn = () => sel && props.onEdge(sel.key, sel.base, 0, now);
  const setOut = () => sel && props.onEdge(sel.key, sel.base, 1, now);

  // ===== لوحة المفاتيح =====
  const onKey = (e: KeyboardEvent) => {
    // نافذة فوق الاستوديو (سؤال الإغلاق مثلًا): مفاتيحها لها، لا تشغيل ولا تعديل للمقطع خلفها
    if (modalAbove()) return;
    // Esc في حقل سطر يلغي مسودته (preventDefault هناك) ولا يغلق الاستوديو
    // وEsc مع وقفة مختارة يلغي اختيارها أولًا
    if (e.key === "Escape") {
      if (e.defaultPrevented) return;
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
    if ((e.ctrlKey || e.metaKey) && e.code === "KeyZ" && !e.shiftKey && undo.current.length) {
      e.preventDefault();
      return undoLast();
    }
    // اختصارات الاستوديو حروف وحدها: Ctrl+Shift+I وCtrl+= للنظام والمتصفح لا لـ«ابدأ هنا» والتكبير
    if (e.ctrlKey || e.metaKey || e.altKey) return;
    if (e.code === "KeyK" && selPause != null && canPause) {
      e.preventDefault();
      return toggleKeep(selPause);
    }
    const at = clips.findIndex((c) => c.key === selNow);
    switch (e.code) {
      case "Space":
        e.preventDefault();
        togglePlay();
        break;
      case "KeyI":
        setIn();
        break;
      case "KeyO":
        setOut();
        break;
      case "ArrowLeft":
      case "ArrowRight":
        e.preventDefault();
        seek(now + (e.code === "ArrowLeft" ? -1 : 1) * (e.shiftKey ? 5 : 1));
        break;
      case "ArrowUp":
      case "ArrowDown": {
        e.preventDefault();
        const next = clips[clamp(at + (e.code === "ArrowUp" ? -1 : 1), 0, clips.length - 1)];
        if (next) select(next, true);
        break;
      }
      case "Equal":
      case "NumpadAdd":
        zoomBy(1.5);
        break;
      case "Minus":
      case "NumpadSubtract":
        zoomBy(1 / 1.5);
        break;
    }
  };

  // ===== تعديل نص الترجمة =====
  const canEdit = !!props.onWords && !!lines;
  const canPause = !!props.onSilenceEdits;
  const [side, setSide] = useState<"clips" | "text" | "pauses">("clips");
  const textTab = canEdit && side === "text";
  const pausesTab = canPause && side === "pauses";
  const [focusLine, setFocusLine] = useState<{ i: number; n: number } | null>(null);
  // ما كان عليه النص أو الوقفات قبل كل تعديل (null = الأصل)، لـ«تراجع» وCtrl+Z ما دام الاستوديو مفتوحًا
  const undo = useRef<({ words: Word[] | null } | { pauses: SilenceEdits | null })[]>([]);
  const [undoCount, setUndoCount] = useState(0);
  const pushUndo = (step: { words: Word[] | null } | { pauses: SilenceEdits | null }) => {
    undo.current.push(step);
    setUndoCount(undo.current.length);
  };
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
  const undoLast = () => {
    const step = undo.current.pop();
    if (!step) return;
    setUndoCount(undo.current.length);
    if ("words" in step) props.onWords?.(step.words);
    else props.onSilenceEdits?.(step.pauses);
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
  const [selPause, setSelPause] = useState<number | null>(null);
  const pause =
    canPause && selPause != null && props.silences[selPause] ? pauseState(props.silences[selPause], props.silenceEdits, props.pads) : null;
  const savePauses = (next: SilenceEdits | null, push = true) => {
    if (push) pushUndo({ pauses: props.silenceEdits ?? null });
    props.onSilenceEdits?.(next);
  };
  const pauseAt = (t: number) => props.silences.findIndex(([s, e]) => t >= s && t < e);
  const toggleKeep = (i: number) => {
    const sil = props.silences[i];
    if (!sil) return;
    const kept = pauseState(sil, props.silenceEdits, props.pads).kind === "kept";
    savePauses(withPause(props.silenceEdits, sil, kept ? undefined : null, props.pads));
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
  const pauseEdgeMove = (e: RPointerEvent<HTMLSpanElement>) => {
    const d = pauseDrag.current;
    if (!d || !pause?.cut) return;
    const next = movePauseEdge(pause.sil, pause.cut, d.edge, timeAt(e.clientX));
    savePauses(withPause(props.silenceEdits, pause.sil, next, props.pads), false);
  };
  const pauseEdgeUp = () => {
    const d = pauseDrag.current;
    pauseDrag.current = null;
    if (d && d.before !== (props.silenceEdits ?? null)) pushUndo({ pauses: d.before });
  };
  // ← → خمسة أجزاء من مئة، ومع Shift ربع ثانية
  const pauseEdgeKey = (e: ReactKeyboardEvent<HTMLSpanElement>) => {
    if (!pause?.cut || (e.key !== "ArrowLeft" && e.key !== "ArrowRight")) return;
    e.preventDefault();
    e.stopPropagation();
    const edge = edgeOf(e.currentTarget);
    const by = (e.key === "ArrowLeft" ? -1 : 1) * (e.shiftKey ? 0.25 : 0.05);
    savePauses(withPause(props.silenceEdits, pause.sil, movePauseEdge(pause.sil, pause.cut, edge, pause.cut[edge] + by), props.pads));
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
    resetText,
    audioDown,
    audioDouble,
    playPause,
    toggleKeep,
    resetPauses,
    pauseEdgeDown,
    pauseEdgeMove,
    pauseEdgeUp,
    pauseEdgeKey,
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

  const topics = useMemo(() => clips.filter((c) => c.part == null), [clips]);
  const parts = useMemo(() => clips.filter((c) => c.part != null), [clips]);
  // طول كل مقطع بعد الحذف للقائمة: لا يُعاد حسابه مع كل خطوة لرأس التشغيل
  const afterOf = useMemo(
    () => new Map(clips.map((c) => [c.key, clipStats(c.range, props.silences, cuts).after])),
    [clips, props.silences, cuts],
  );

  // وقفات المقطع المختار لتبويب «الوقفات»
  const pauseList = useMemo(
    () => (selRange ? pausesIn(selRange, props.silences) : []),
    // eslint-disable-next-line react-hooks/exhaustive-deps
    [selRange?.[0], selRange?.[1], props.silences],
  );

  // السطر الظاهر الآن على الفيديو (داخل المقطع المختار فقط)
  const outNow = lines && sel && now >= sel.range[0] && now < sel.range[1] ? srcToOut(lines.tl, now) : null;
  const caption = lines && outNow != null ? cueAt(lines.out, outNow) : undefined;
  const captionAt = caption && lines ? lines.out.indexOf(caption) : -1;
  const pausesInSel = stats?.pauses ?? 0;

  const clipList = (
    <ol className="st-list" aria-label={t.studioClips}>
      {clips.map((c) => {
        const after = o.tight ? (afterOf.get(c.key) ?? 0) : c.range[1] - c.range[0];
        return (
          <li key={c.key} className={`kind-${c.kind}${c.key === selNow ? " sel" : ""}${c.part != null ? " part" : ""}`}>
            <input type="checkbox" checked={props.picked.has(c.key)} onChange={() => props.onToggle(c.key)} aria-label={c.name} />
            <button type="button" className="st-list-btn" onClick={() => select(c, true)} aria-current={c.key === selNow}>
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
  );

  return createPortal(
    <div className="studio" ref={card} tabIndex={-1} role="dialog" aria-modal="true" aria-label={t.studioTitle}>
      <header className="st-top">
        <Icon name="film" size={18} />
        <h2 dir="auto">{props.title}</h2>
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

      <div className="st-main">
        <section className="st-stage" aria-label={t.previewLabel}>
          <div className={`st-video${hasVideo ? "" : " audio-only"}`}>
            {src && !failed ? (
              <video
                ref={media}
                src={src}
                preload="auto"
                playsInline
                onClick={togglePlay}
                onLoadedMetadata={(e) => {
                  const el = e.currentTarget;
                  setHasVideo(el.videoWidth > 0);
                  const p = pending.current;
                  pending.current = null;
                  el.currentTime = p?.at ?? now;
                  if (p?.play) el.play().catch(() => {});
                }}
                onError={() => setFailed(true)}
              />
            ) : (
              <div className="st-novideo faint">
                <Icon name="film" size={28} />
                <span>{props.path ? (failed ? t.studioCantPlay : t.studioLoading) : t.studioNoFile}</span>
              </div>
            )}
            {!hasVideo && src && (
              <div className="st-novideo faint">
                <Icon name="wave" size={28} />
              </div>
            )}
            {caption && (
              <div className="st-caption" dir="auto">
                <span>{caption.text}</span>
              </div>
            )}
          </div>
          <div className="st-transport">
            <button type="button" className="btn btn-primary btn-sm" disabled={!src || failed} onClick={togglePlay} title={t.studioPlayKey}>
              <Icon name={playing ? "pause" : "play"} size={16} /> {playing ? t.svPause : t.svPlay}
            </button>
            {sel && (
              <button type="button" className="btn btn-sm" disabled={!src || failed} onClick={() => playClip(sel)}>
                <Icon name="play" size={16} /> {t.studioPlayClip}
              </button>
            )}
            <span className="st-time ltr-num">
              {formatTimecode(now)} <span className="faint">/ {formatTimecode(dur)}</span>
            </span>
            <label className="st-check" title={t.studioTightHint}>
              <input type="checkbox" checked={o.tight} onChange={(e) => setO({ ...o, tight: e.target.checked })} /> {t.exportTight}
            </label>
          </div>
        </section>

        <aside className="st-side">
          {sel && stats ? (
            <div className="st-info">
              <div className="st-info-head">
                <span className={`chip chip-kind chip-${sel.kind}`}>{t.topicKind[sel.kind]}</span>
                {sel.part != null && <span className="chip">{t.topicPart(sel.part + 1)}</span>}
              </div>
              <input
                className="input topic-title-input"
                dir="auto"
                value={props.titleOf(sel.topic)}
                placeholder={t.markerTopic(sel.topic + 1)}
                aria-label={t.topicTitleLabel}
                title={t.topicTitleHint}
                onChange={(e) => props.onTitle(sel.topic, e.target.value)}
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
                    <div className="cut">
                      <dt>
                        <Icon name="scissors" size={14} /> {t.svRemoved}
                      </dt>
                      <dd className="ltr-num">{formatDuration(stats.removed)}</dd>
                    </div>
                    <div className={fits ? "ok" : "warn"} title={t.topicReelHint(props.reel[0], props.reel[1])}>
                      <dt>
                        <Icon name="timeline" size={14} /> {o.tight ? t.studioAfter : t.studioOut}
                      </dt>
                      <dd className="ltr-num">{formatDuration(outLen)}</dd>
                    </div>
                  </dl>
                  <div className="st-info-actions">
                    <label className="st-check">
                      <input type="checkbox" checked={props.picked.has(sel.key)} onChange={() => props.onToggle(sel.key)} />{" "}
                      {t.studioInclude}
                    </label>
                    <button type="button" className="btn btn-sm btn-ghost" onClick={setIn} title={t.studioSetInHint}>
                      <Icon name="flagStart" size={14} /> {t.studioSetIn}
                    </button>
                    <button type="button" className="btn btn-sm btn-ghost" onClick={setOut} title={t.studioSetOutHint}>
                      <Icon name="flagEnd" size={14} /> {t.studioSetOut}
                    </button>
                  </div>
                  {lines && <div className="faint">{t.studioLines(lines.out.length)}</div>}
                </>
              )}
            </div>
          ) : (
            <div className="faint">{t.studioPick}</div>
          )}
          {(canEdit || canPause) && (
            <Segmented<"clips" | "text" | "pauses">
              label={t.studioSide}
              value={side}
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
              focus={focusLine}
              edited={!!props.edited}
              canUndo={undoCount > 0}
              onPlay={onPlayLine}
              onEdit={onEditLine}
              onUndo={onUndo}
              onReset={onResetText}
            />
          ) : (
            <>
              <div className="st-list-head">
                <b>{t.studioClips}</b>
                <button type="button" className="btn btn-sm btn-ghost" onClick={props.onPickFitting}>
                  <Icon name="check" size={14} /> {t.selectReels}
                </button>
              </div>
              {clipList}
            </>
          )}
        </aside>
      </div>

      {/* ===== التايم لاين ===== */}
      <section className="st-timeline" aria-label={t.studioTimeline}>
        <div className="st-zoom">
          <button
            type="button"
            className="icon-btn sm"
            aria-label={t.studioZoomOut}
            title={t.studioZoomOut}
            onClick={() => zoomBy(1 / 1.5)}
          >
            <Icon name="minus" size={16} />
          </button>
          <button type="button" className="icon-btn sm" aria-label={t.studioZoomIn} title={t.studioZoomIn} onClick={() => zoomBy(1.5)}>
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
              <label className="st-check" title={t.studioPauseKeepHint}>
                <input type="checkbox" checked={pause.kind === "kept"} onChange={() => toggleKeep(selPause)} /> {t.studioPauseKeep}
              </label>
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
            <span>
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
            <div style={{ height: TRACK.topics }}>
              <Icon name="list" size={14} /> {t.studioTrackTopics}
            </div>
            {parts.length > 0 && (
              <div style={{ height: TRACK.parts }}>
                <Icon name="scissors" size={14} /> {t.studioTrackParts}
              </div>
            )}
            <div style={{ height: TRACK.audio }}>
              <Icon name="wave" size={14} /> {t.studioTrackAudio}
            </div>
            {props.hasCues && (
              <div style={{ height: TRACK.subs }}>
                <Icon name="captions" size={14} /> {t.studioTrackSubs}
              </div>
            )}
          </div>
          <div className="st-scroll" ref={scroller}>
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
                    aria-valuemax={dur}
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
                    aria-valuemin={0}
                    aria-valuemax={dur}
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
              <div className="st-head" style={{ left: now * pps }} aria-hidden="true" />
            </div>
          </div>
        </div>
      </section>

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
            title={props.packCount ? t.reelsPackHint : t.reelsPackNone}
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
