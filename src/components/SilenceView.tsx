import { convertFileSrc } from "@tauri-apps/api/core";
import { useEffect, useMemo, useRef, useState } from "react";
import { createPortal } from "react-dom";
import { api, asAppError, type SilenceLevels, type TimelineMarker, type TimelineRequest } from "../api";
import { formatDuration, formatTimecode } from "../format";
import { errorText, useI18n } from "../i18n";
import { isMobile } from "../platform";
import { fileStem, keptPieces, savedSummary, scenePieces } from "../reels";
import { Announce } from "./Announce";
import { Icon, type IconName } from "./Icon";
import { Segmented } from "./Segmented";

type Range = [number, number];

/** ملف على الجهاز (لا رابط): التايم لاين يشير إليه */
const isLocal = (p: string) => !/^https?:\/\//.test(p);

/** طلب تايم لاين بلا ترجمة ولا علامات */
const timelineRequest = (input: string, pieces: Range[], name: string, keepCuts = false): TimelineRequest => ({
  input,
  pieces,
  cues: [],
  name,
  keepCuts,
  markers: [],
  markersOnly: false,
});

/** علامات وحدها على الملف كله (R3-F11): XML لـ Premiere، وEDL علامات لـ Resolve، وجدول CSV */
const markersRequest = (input: string, markers: TimelineMarker[], name: string): TimelineRequest => ({
  ...timelineRequest(input, [], name),
  markers,
  markersOnly: true,
});

/** الفترات علاماتٍ مرقّمة بلون واحد، ومدة كل منها في تعليقها */
export function rangeMarkers(ranges: Range[], name: (n: number) => string, color: string): TimelineMarker[] {
  return ranges.map(([s, e], i) => ({ start: s, end: e, name: name(i + 1), note: e > s ? formatDuration(e - s) : "", color }));
}

export interface EditorAction {
  label: string;
  hint: string;
  icon: IconName;
  request: () => TimelineRequest;
}

/**
 * أزرار التصدير لبرامج المونتاج (R3-F10): تكتب الملفات بجانب التحويلات بلا تحويل، ثم تقول أين.
 * لا تظهر على الهاتف (لا برنامج مونتاج يفتحها هناك)
 */
export function EditorExport({ actions }: { actions: EditorAction[] }) {
  const { t } = useI18n();
  const [saved, setSaved] = useState<{ paths: string[] } | { error: string } | null>(null);
  const [busy, setBusy] = useState(false);
  if (isMobile || !actions.length) return null;
  const run = (a: EditorAction) => {
    setBusy(true);
    api
      .exportTimeline(a.request())
      .then((paths) => setSaved({ paths }))
      .catch((e) => setSaved({ error: errorText(t, asAppError(e)) }))
      .finally(() => setBusy(false));
  };
  return (
    <div className="sv-export">
      {actions.map((a) => (
        <button key={a.label} className="btn btn-sm" disabled={busy} title={a.hint} onClick={() => run(a)}>
          <Icon name={a.icon} size={16} /> {a.label}
        </button>
      ))}
      {/* «حُفظ…» يظهر جديدًا فلا يُقرأ: منطقة إعلان ثابتة تقوله */}
      <Announce text={saved && "paths" in saved && t.timelineSaved(...savedSummary(saved.paths, t.listSep))} />
      {saved && "paths" in saved && (
        <span className="faint" dir="auto">
          {t.timelineSaved(...savedSummary(saved.paths, t.listSep))}{" "}
          <button className="btn btn-sm btn-ghost" onClick={() => api.revealFile(saved.paths[0]).catch(() => {})}>
            {t.showInFolder}
          </button>
        </span>
      )}
      {saved && "error" in saved && (
        <span className="faint" role="alert">
          {saved.error}
        </span>
      )}
    </div>
  );
}

/**
 * نتيجة كشف المشاهد: تايم لاين على الأصل مقطوع عند كل تغيّر مشهد، فيصير كل مشهد قطعة (R3-F10)،
 * أو علامة عند كل تغيّر (R3-F11؛ الانتقال التدريجي علامة بمداه)
 */
export function SceneExport(props: { path: string; changes: Range[]; range: Range }) {
  const { t } = useI18n();
  const stem = fileStem(props.path);
  const actions: EditorAction[] = isLocal(props.path)
    ? [
        {
          label: t.timelineExport,
          hint: t.sceneTimelineHint,
          icon: "timeline",
          request: () => timelineRequest(props.path, scenePieces(props.changes, ...props.range), `${stem} scenes`, true),
        },
        {
          label: t.markersExport,
          hint: t.sceneMarkersHint,
          icon: "list",
          // المشهد الأول يبدأ من أول الملف: أول تغيّر بداية المشهد الثاني
          request: () =>
            markersRequest(
              props.path,
              rangeMarkers(props.changes, (n) => t.markerScene(n + 1), "Cyan"),
              `${stem} scene markers`,
            ),
        },
      ]
    : [];
  return <EditorExport actions={actions} />;
}

/** كل مشغّلات المدى المركّبة: يُشغَّل واحد في كل مرة، وفتح الاستوديو يوقفها كلها (لا صوتان، ولا مشغّل فوقه) */
const rangePlayers = new Set<{ stop: () => void }>();
export const stopRangePlayers = (except?: object) => rangePlayers.forEach((p) => p !== except && p.stop());

/** مقطع يُشغَّل: مداه، وهل يقفز فوق الصمت المحذوف */
interface RangeClip {
  range: Range;
  skip: boolean;
}

/**
 * مشغّل مدًى من الملف (R3-U5)، بطريقة مشغّل الصمت نفسها: يُحمَّل الملف عند أول تشغيل فقط، ويقفز فوق
 * `cuts` كل إطار (إن طُلب)، ويقف عند نهاية المدى. الصورة في مشغّل صغير ثابت أسفل النافذة، والصوت وحده بلا عنصر ظاهر
 */
export function useRangePlayer(path: string | null | undefined, cuts: Range[]) {
  const { t } = useI18n();
  const media = useRef<HTMLVideoElement>(null);
  const raf = useRef(0);
  const want = useRef<RangeClip | null>(null);
  const cur = useRef<RangeClip | null>(null);
  const cutsRef = useRef(cuts);
  useEffect(() => {
    cutsRef.current = cuts;
  }, [cuts]);
  useEffect(() => () => cancelAnimationFrame(raf.current), []);
  const [src, setSrc] = useState<string | null>(null);
  const [failed, setFailed] = useState(false);
  const [key, setKey] = useState<string | null>(null);
  const self = useRef({ stop: () => {} });
  useEffect(() => {
    const me = self.current;
    me.stop = () => {
      media.current?.pause();
      want.current = null;
      setKey(null);
    };
    rangePlayers.add(me);
    return () => void rangePlayers.delete(me);
  }, []);
  const [playing, setPlaying] = useState(false);
  const [hasVideo, setHasVideo] = useState(false);

  const begin = (el: HTMLMediaElement, c: RangeClip) => {
    el.currentTime = c.range[0];
    el.play().catch(() => {});
  };
  const tick = () => {
    const el = media.current;
    const c = cur.current;
    if (!el || !c) return;
    if (c.skip) {
      const cut = cutsRef.current.find(([s, e]) => el.currentTime >= s - 0.01 && el.currentTime < e - 0.02);
      if (cut) el.currentTime = cut[1];
    }
    if (el.currentTime >= c.range[1] - 0.01) {
      el.pause();
      return;
    }
    raf.current = requestAnimationFrame(tick);
  };
  /** يشغّل المدى، أو يوقفه إن كان هو ما يُشغَّل الآن */
  const toggle = (k: string, range: Range, skip: boolean) => {
    const el = media.current;
    if (k === key && el && !el.paused) {
      el.pause();
      return;
    }
    stopRangePlayers(self.current);
    const c = { range, skip };
    cur.current = c;
    setKey(k);
    if (el && el.readyState > 0) return begin(el, c);
    want.current = c;
    if (!src && path)
      api
        .allowMedia(path)
        .then(() => setSrc(convertFileSrc(path)))
        .catch(() => setFailed(true));
  };
  const stopped = () => {
    setPlaying(false);
    cancelAnimationFrame(raf.current);
  };
  /** يوقف التشغيل ويخفي المشغّل (فتح الاستوديو: لا صوتان معًا، ولا مشغّل لا يُصل إلى زر إغلاقه تحته) */
  const stop = () => self.current.stop();
  const element =
    src && !failed
      ? createPortal(
          <div className={`range-player${hasVideo && key ? " show" : ""}`}>
            <video
              ref={media}
              src={src}
              preload="metadata"
              playsInline
              onLoadedMetadata={(e) => {
                setHasVideo(e.currentTarget.videoWidth > 0);
                const c = want.current;
                want.current = null;
                if (c) begin(e.currentTarget, c);
              }}
              onPlay={() => {
                setPlaying(true);
                cancelAnimationFrame(raf.current);
                raf.current = requestAnimationFrame(tick);
              }}
              onPause={stopped}
              onEnded={stopped}
              onError={() => setFailed(true)}
            />
            <button
              className="btn btn-sm btn-ghost range-player-close"
              aria-label={t.playerClose}
              onClick={() => {
                media.current?.pause();
                setKey(null);
              }}
            >
              <Icon name="x" size={16} />
            </button>
          </div>,
          document.body,
        )
      : null;
  return { toggle, stop, element, playing: playing ? key : null, available: !!path && !failed };
}

/** مجموع أطوال الفترات (ث) */
const total = (rs: Range[]) => rs.reduce((n, [s, e]) => n + Math.max(0, e - s), 0);

/**
 * نتيجة كشف الصمت (أو السواد) مرئية: ما قيس من الصوت، والعتبة، وأين الصمت على خط الزمن،
 * وما سيُحذف منه وما يبقى هامشًا، ومشغّل يعرض الأصل أو النتيجة بعد الحذف دون انتظار تحويل.
 */
export function SilenceView(props: {
  /** الصمت (أو السواد) المكتشف بثواني الملف */
  found: Range[];
  /** ما سيُحذف فعلًا (الصمت بعد ترك الهامش من طرفيه) */
  cuts: Range[];
  /** المدى المحلَّل من الملف */
  range: Range;
  levels?: SilenceLevels | null;
  /** الملف المحلي (للمشغّل)، أو لا شيء */
  path?: string | null;
  video: boolean;
  black?: boolean;
}) {
  const { t } = useI18n();
  const [lo, hi] = props.range;
  const span = Math.max(0.001, hi - lo);
  const lv = props.levels;

  // ===== المشغّل: الأصل، أو «بعد الحذف» بالقفز فوق كل فترة محذوفة أثناء التشغيل =====
  const media = useRef<HTMLVideoElement & HTMLAudioElement>(null);
  const [src, setSrc] = useState<string | null>(null);
  const [failed, setFailed] = useState(false);
  const [mode, setMode] = useState<"before" | "after">("after");
  const [now, setNow] = useState(lo);
  const [playing, setPlaying] = useState(false);
  const load = () => {
    if (!props.path || src) return;
    api
      .allowMedia(props.path)
      .then(() => setSrc(convertFileSrc(props.path!)))
      .catch(() => setFailed(true));
  };
  // أحدث القيم في ref: لو كانت في اعتماديات التأثير لهدمته كل إعادة رسم أثناء التشغيل (تقدّم تنزيل آخر يكفي)،
  // فيتوقف القفز فوق الصمت ومؤشر التشغيل ولا يتجدد لأن «play» لا يصل والملف يعمل
  const live = useRef({ cuts: props.cuts, mode, lo, hi });
  useEffect(() => {
    live.current = { cuts: props.cuts, mode, lo, hi };
  });
  // مشغّل واحد في كل مرة مع مشغّلات المدى (بطاقتا صمت، أو معاينة موضوع على الهاتف): كان خارج السجلّ فيعملان معًا
  const self = useRef({ stop: () => media.current?.pause() });
  useEffect(() => {
    const me = self.current;
    rangePlayers.add(me);
    return () => void rangePlayers.delete(me);
  }, []);
  useEffect(() => {
    const el = media.current;
    if (!el) return;
    // timeupdate يصل كل ~250 ms فقط: نراقب كل إطار أثناء التشغيل حتى لا يُسمع طرف الصمت المحذوف
    let raf = 0;
    let shown = -1;
    const tick = () => {
      const { cuts, mode, hi } = live.current;
      if (mode === "after") {
        const c = cuts.find(([s, e]) => el.currentTime >= s - 0.01 && el.currentTime < e - 0.02);
        if (c) el.currentTime = c[1];
      }
      if (el.currentTime >= hi) el.pause();
      // المؤشر والوقت بخطوة 1/20 ث: إعادة رسم كل إطار ترسم مئات الفترات بلا داعٍ
      if (Math.abs(el.currentTime - shown) >= 0.05) {
        shown = el.currentTime;
        setNow(shown);
      }
      raf = requestAnimationFrame(tick);
    };
    const play = () => {
      const { lo, hi } = live.current;
      stopRangePlayers(self.current);
      setPlaying(true);
      if (el.currentTime < lo || el.currentTime >= hi) el.currentTime = lo;
      cancelAnimationFrame(raf);
      raf = requestAnimationFrame(tick);
    };
    const stop = () => {
      setPlaying(false);
      cancelAnimationFrame(raf);
    };
    el.addEventListener("play", play);
    el.addEventListener("pause", stop);
    el.addEventListener("ended", stop);
    return () => {
      cancelAnimationFrame(raf);
      el.removeEventListener("play", play);
      el.removeEventListener("pause", stop);
      el.removeEventListener("ended", stop);
    };
  }, [src]);
  // قفزة طُلبت قبل أن يُحمَّل الملف: تنفَّذ حين تُعرف مدته، لا بعد مهلة ثابتة قد تسبق الإذن بالملف فيضيع أول «شغّل»
  const pending = useRef<{ sec: number; play: boolean } | null>(null);
  const seek = (sec: number, andPlay = true) => {
    load();
    setNow(sec);
    const el = media.current;
    if (el?.readyState) {
      el.currentTime = sec;
      if (andPlay) el.play().catch(() => {});
    } else pending.current = { sec, play: andPlay };
  };
  const onLoaded = (e: { currentTarget: HTMLMediaElement }) => {
    const p = pending.current;
    pending.current = null;
    if (!p) return;
    e.currentTarget.currentTime = p.sec;
    if (p.play) e.currentTarget.play().catch(() => {});
  };

  // ===== خط الزمن =====
  const W = 1000;
  const H = 64;
  const yOf = (db: number) => H - ((Math.max(-80, Math.min(0, db)) + 80) / 80) * H;
  const area = useMemo(() => {
    const env = lv?.envelope;
    if (!env?.length || lv?.envStep == null) return null;
    const x0 = lv.envStart ?? lo;
    const pts = env.map((db, i) => `${((x0 + i * lv.envStep! - lo) / span) * W},${yOf(db)}`);
    return `M0,${H} L${pts.join(" L")} L${W},${H} Z`;
  }, [lv, lo, span]);
  const x = (sec: number) => ((sec - lo) / span) * W;
  // الفترات لا تتغيّر أثناء التشغيل: تُبنى مرة، فلا يعيد مؤشر التشغيل رسم مئات المستطيلات
  const bands = useMemo(
    () => (
      <>
        {props.found.map(([s, e], i) => (
          <rect key={`f${i}`} className="sv-kept" x={x(s)} width={Math.max(1, x(e) - x(s))} y={0} height={H} />
        ))}
        {props.cuts.map(([s, e], i) => (
          <rect key={`c${i}`} className="sv-cut" x={x(s)} width={Math.max(1, x(e) - x(s))} y={0} height={H} />
        ))}
      </>
    ),
    // x يُشتق من lo وspan
    // eslint-disable-next-line react-hooks/exhaustive-deps
    [props.found, props.cuts, lo, span],
  );
  const removed = total(props.cuts);
  const silent = total(props.found);
  const kept = Math.max(0, silent - removed);
  const [showList, setShowList] = useState(false);

  // ===== تايم لاين للمونتاج (R3-F10): ما يبقى بعد الحذف قطعًا على الأصل، بلا تحويل =====
  const path = props.path && isLocal(props.path) ? props.path : null;
  const actions: EditorAction[] = [];
  if (path && props.cuts.length > 0)
    actions.push({
      label: t.timelineExport,
      hint: t.timelineExportHint,
      icon: "timeline",
      request: () => timelineRequest(path, keptPieces(lo, hi, props.cuts), `${fileStem(path)} timeline`),
    });
  // العلامات (R3-F11): كل صمت (أو سواد) علامة بمداه على الملف كله، بلا قطع
  if (path && props.found.length > 0)
    actions.push({
      label: t.markersExport,
      hint: t.silenceMarkersHint,
      icon: "list",
      request: () =>
        markersRequest(
          path,
          rangeMarkers(props.found, props.black ? t.markerBlack : t.markerSilence, props.black ? "Purple" : "Red"),
          `${fileStem(path)} ${props.black ? "black" : "silence"} markers`,
        ),
    });

  return (
    <div className="silence-view">
      {/* ما قيس: الخلفية والكلام والحد بينهما على مقياس الديسيبل */}
      {lv && !props.black && (
        <div className="sv-meter" title={t.silenceLevelsHint}>
          <div className="sv-meter-bar" dir="ltr">
            <span className="sv-mark noise" style={{ insetInlineStart: `${((lv.noise + 80) / 80) * 100}%` }} />
            {lv.threshold != null && (
              <span className="sv-mark threshold" style={{ insetInlineStart: `${((lv.threshold + 80) / 80) * 100}%` }} />
            )}
            <span className="sv-mark speech" style={{ insetInlineStart: `${((lv.speech + 80) / 80) * 100}%` }} />
          </div>
          <div className="sv-meter-legend">
            <span>
              <i className="sv-dot noise" /> {t.svNoise} <b className="ltr-num">{lv.noise.toFixed(0)} dB</b>
            </span>
            {lv.threshold != null && (
              <span>
                <i className="sv-dot threshold" /> {lv.manual ? t.svLimitManual : t.svLimitAuto}{" "}
                <b className="ltr-num">{lv.threshold.toFixed(0)} dB</b>
              </span>
            )}
            <span>
              <i className="sv-dot speech" /> {t.svSpeech} <b className="ltr-num">{lv.speech.toFixed(0)} dB</b>
            </span>
          </div>
        </div>
      )}

      {/* أرقام سريعة بأيقونات */}
      <div className="sv-stats">
        <div>
          <Icon name="list" size={16} />
          <b className="ltr-num">{props.found.length}</b>
          <span>{props.black ? t.svBlackCount : t.svPauses}</span>
        </div>
        <div>
          <Icon name="clock" size={16} />
          <b className="ltr-num">{formatDuration(silent)}</b>
          <span>{props.black ? t.svBlackTotal : t.svSilenceTotal}</span>
        </div>
        <div className="cut">
          <Icon name="scissors" size={16} />
          <b className="ltr-num">{formatDuration(removed)}</b>
          <span>{t.svRemoved}</span>
        </div>
        <div>
          <Icon name="timeline" size={16} />
          <b className="ltr-num">
            {formatDuration(span)} → {formatDuration(Math.max(0, span - removed))}
          </b>
          <span>{t.svLength}</span>
        </div>
      </div>

      {/* خط الزمن: الصوت، والحد، والصمت (الهامش الباقي والمحذوف)، ومكان التشغيل */}
      <div className="sv-timeline" dir="ltr">
        <svg
          viewBox={`0 0 ${W} ${H}`}
          preserveAspectRatio="none"
          role="img"
          aria-label={t.svTimeline}
          onClick={(e) => {
            const r = e.currentTarget.getBoundingClientRect();
            seek(lo + ((e.clientX - r.left) / r.width) * span);
          }}
        >
          {bands}
          {area && <path className="sv-wave" d={area} />}
          {lv?.threshold != null && !props.black && (
            <line className="sv-limit" x1={0} x2={W} y1={yOf(lv.threshold)} y2={yOf(lv.threshold)} />
          )}
          {src && <line className="sv-head" x1={x(now)} x2={x(now)} y1={0} y2={H} />}
        </svg>
        <div className="sv-axis faint ltr-num">
          <span>{formatTimecode(lo)}</span>
          <span>{formatTimecode(lo + span / 2)}</span>
          <span>{formatTimecode(hi)}</span>
        </div>
      </div>
      <div className="sv-legend faint">
        {area && (
          <span>
            <i className="sv-swatch wave" /> {t.svWave}
          </span>
        )}
        <span>
          <i className="sv-swatch kept" /> {t.svKept(formatDuration(kept))}
        </span>
        <span>
          <i className="sv-swatch cut" /> {t.svCut}
        </span>
      </div>

      {/* المشغّل: يُحمَّل عند أول طلب فقط، فلا يُقرأ الملف إن لم يُشغَّل */}
      {props.path && !failed && (
        <div className="sv-player">
          {src &&
            (props.video ? (
              <video ref={media} src={src} preload="metadata" playsInline className="sv-video" onLoadedMetadata={onLoaded} />
            ) : (
              <audio ref={media} src={src} preload="metadata" onLoadedMetadata={onLoaded} />
            ))}
          <div className="sv-controls">
            <button
              className="btn btn-sm btn-primary"
              onClick={() => {
                if (!src) return seek(lo);
                const el = media.current;
                if (el) {
                  if (el.paused) el.play().catch(() => {});
                  else el.pause();
                }
              }}
            >
              <Icon name={playing ? "pause" : "play"} size={16} /> {playing ? t.svPause : t.svPlay}
            </button>
            <Segmented<"before" | "after">
              label={t.svMode}
              value={mode}
              onChange={setMode}
              options={[
                { value: "before", label: t.svBefore },
                { value: "after", label: t.svAfter },
              ]}
            />
            {src && <span className="faint ltr-num">{formatTimecode(now)}</span>}
          </div>
        </div>
      )}

      <EditorExport actions={actions} />

      {/* كل فترة: نقرة تشغّل من قبلها بثانيتين لتسمع ما حولها */}
      {props.found.length > 0 && (
        <div>
          <button className="btn btn-sm btn-ghost" aria-expanded={showList} onClick={() => setShowList((v) => !v)}>
            <span className={showList ? "flip-y" : undefined}>
              <Icon name="chevron" size={16} />
            </span>{" "}
            {t.svAll(props.found.length)}
          </button>
          {showList && (
            <div className="marker-list ltr">
              {props.found.map(([s, e], i) => (
                <button
                  key={i}
                  className="chip chip-btn"
                  onClick={() => seek(Math.max(lo, s - 2))}
                  title={t.svPlayHere}
                  disabled={!props.path}
                >
                  {s === e ? formatTimecode(s) : `${formatTimecode(s)}–${formatTimecode(e)}`}
                </button>
              ))}
            </div>
          )}
        </div>
      )}
    </div>
  );
}
