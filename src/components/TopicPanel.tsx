import { writeText } from "@tauri-apps/plugin-clipboard-manager";
import { useEffect, useRef, useState } from "react";
import type { Cue, SilenceLevels, TimelineMarker, Word } from "../api";
import { formatDuration, formatTimecode } from "../format";
import { useI18n } from "../i18n";
import { AUTO_SECS, type Range, type SilenceEdits, type TopicPlan } from "../reels";
import { isMobile } from "../platform";
import { REELS_PACK, fittingKeys, studioClips } from "../studio";
import {
  adjusted,
  edgeAt,
  judgeClips,
  NUDGE,
  nudged,
  pruneParts,
  rangeText,
  restoreParts,
  selectedClips,
  summaryOf,
  topicMarkers,
  type PartEdits,
} from "../topics";
import { Icon } from "./Icon";
import type { TopicRow } from "./JobCard";
import { LineWords } from "./LineWords";
import { Pick } from "./Pick";
import { ReelsStudio } from "./ReelsStudio";
import { useRangePlayer } from "./SilenceView";

export interface ExportOptions {
  /** true = فيديو واحد، false = ملف لكل مقطع */
  join: boolean;
  /** بلا صمت */
  tight: boolean;
  /** ملف SRT بجانب كل مقطع */
  subs: boolean;
  maxWords: number | null;
  maxSecs: number | null;
  /**
   * "timeline" = XML وEDL (وSRT) تشير إلى الأصل بلا تحويل (R3-F10)، و"markers" = المواضيع علاماتٍ
   * على الملف كله (R3-F11). فارغ = ملفات فيديو
   */
  as?: "video" | "timeline" | "markers";
  /** علامات المواضيع بثواني المصدر: تُكتب على التايم لاين وفي ملفات العلامات */
  marks?: TimelineMarker[];
  /** اسم ملف كل مقطع بترتيب المقاطع (R3-U5): عنوان الموضوع، و«عنوانه · جزء n» للجزء. فارغ = الاسم المعتاد */
  names?: string[];
  /** إزالة الموسيقى من صوت كل مقطع قبل قصه */
  removeMusic?: boolean;
}

/**
 * تعديلات المقاطع: الحدود بعد السحب، والعناوين، وما اختير، وخيارات التصدير. تُحفظ على المهمة لا في البطاقة:
 * البطاقة تُبنى من جديد مع كل زيارة للتبويب، فكانت تضيع ويُصدَّر بالحدود والأسماء الأولى
 */
export interface ClipEdits {
  shift: Record<string, Range>;
  titles: Record<number, string>;
  picked: string[];
  o: ExportOptions;
  /** أجزاء كل موضوع حين حُفظت التعديلات: إن تغيّرت (مدة ريل أخرى) لا تُطبَّق تعديلات الأجزاء القديمة عليها */
  parts?: Range[][];
}

/** طلبات فتح الاستوديو التي فُتح لها: البطاقة المبنية من جديد بعدها لا تفتحه مرة ثانية */
const usedAsks = new Set<number>();

/** الخيارات الأولى للتصدير: كخيارات باقة الريلز (4 كلمات في السطر) */
export const exportDefaults = (): ExportOptions => ({ ...REELS_PACK, removeMusic: false });

/** حدّا المقطع، وحولهما أزرار التقديم والتأخير بنصف ثانية (R3-U5).
 * `canNudge` يعطّل الزر الذي لا يحرّك شيئًا (البداية عند صفر، النهاية عند آخر الملف، أو المقطع في أقصره) */
function RangeChip(props: {
  range: Range;
  /** اسم المقطع لقارئ الشاشة: أربعة أزرار في كل صف كانت تُقرأ «ابدأ قبل نصف ثانية» بلا ذكر لأي مقطع */
  name?: string;
  onNudge?: (edge: 0 | 1, by: number) => void;
  canNudge?: (edge: 0 | 1, by: number) => boolean;
  /** يعيد الحدّين المقترحين (يظهر بعد تحريكهما فقط): الرجوع كان بالنقر على الأسهم نصف ثانية في كل مرة */
  onReset?: () => void;
}) {
  const { t } = useI18n();
  const [s, e] = props.range;
  const nudge = props.onNudge;
  if (!nudge) {
    return (
      <span className="chip ltr">
        {formatTimecode(s)}–{formatTimecode(e)}
      </span>
    );
  }
  const button = (edge: 0 | 1, by: number, label: string, text: string) => (
    <button
      type="button"
      className="topic-nudge"
      aria-label={props.name ? `${label} · ${props.name}` : label}
      title={label}
      disabled={props.canNudge?.(edge, by) === false}
      onClick={() => nudge(edge, by)}
    >
      {text}
    </button>
  );
  return (
    <span className="chip ltr topic-range">
      {button(0, -NUDGE, t.nudgeStart(false), "‹")}
      {formatTimecode(s)}
      {button(0, NUDGE, t.nudgeStart(true), "›")}–{button(1, -NUDGE, t.nudgeEnd(false), "‹")}
      {formatTimecode(e)}
      {button(1, NUDGE, t.nudgeEnd(true), "›")}
      {props.onReset && (
        <button
          type="button"
          className="topic-nudge"
          aria-label={props.name ? `${t.topicEdgesReset} · ${props.name}` : t.topicEdgesReset}
          title={t.topicEdgesReset}
          onClick={props.onReset}
        >
          <Icon name="rotateCcw" size={12} />
        </button>
      )}
    </span>
  );
}

/** مستويات الصمت المقيسة، ليعرف المستخدم أين يضع المستوى اليدوي */
export function LevelsLine({ levels }: { levels: SilenceLevels }) {
  const { t } = useI18n();
  const f = (v: number) => v.toFixed(1);
  return (
    <div className="faint levels-line" title={t.silenceLevelsHint}>
      <Icon name="wave" size={14} />{" "}
      <span dir="auto">
        {t.silenceLevels(f(levels.speech), f(levels.noise), levels.threshold == null ? null : f(levels.threshold), levels.manual)}
      </span>
    </div>
  );
}

/**
 * المواضيع بأنواعها الثلاثة: «يصلح ريلًا»، و«يصلح بعد تقسيمه» بأجزائه المقترحة، و«لا يصلح».
 * مربع اختيار لكل موضوع ولكل جزء، ثم تصديرها فيديو واحدًا أو ملفات منفصلة، مع ترجمة لكل مقطع.
 */
export function TopicPanel(props: {
  /** يتغيّر حين يُطلب فتح الاستوديو من خارج البطاقة (شاشة الريلز) */
  openStudio?: number;
  clipEdits?: ClipEdits;
  onClipEdits?: (edits: ClipEdits) => void;
  rows: TopicRow[];
  plans: TopicPlan[];
  summary: string;
  levels?: SilenceLevels;
  /** طول الجزء بعد حذف الصمت */
  partLength: (r: Range) => number;
  hasCues: boolean;
  /** النص كله بأوقاته: يُعرض منه كلام الموضوع كاملًا عند الطلب */
  cues?: Cue[];
  onExport?: (sections: Range[], o: ExportOptions) => void;
  /** المواضيع بعناوينها وحدودها بعد التعديل */
  onCopyTopics?: (rows: TopicRow[]) => void;
  /** الملف المحلي للتشغيل (R3-U5)، أو لا شيء (رابط لم يُنزَّل) */
  path?: string | null;
  /** الصمت الذي يُحذف: يُقفز فوقه في التشغيل إن اختير «بلا صمت» */
  cuts?: Range[];
  /** الصمت المكتشف كما هو، ووقت كل كلمة، ومدة الريل: للاستوديو */
  silences?: Range[];
  words?: Word[];
  reel?: [number, number];
  /** المهمة مشروع تبويب الريلز وهو ظاهر: «لا مقطع يصلح» يشير إلى «طبّق … على هذا الفيديو» (RV-47) */
  reelsProject?: boolean;
  /** عنوان الملف (رأس الاستوديو) */
  title?: string;
  /** ما حُلِّل (ملف أو رابط): مفتاح ما يتذكره الاستوديو عنه */
  source?: string | null;
  /** نص الترجمة عُدّل باليد، وحفظ التعديل (الكلمات الجديدة، أو null للنص الأصلي) */
  edited?: boolean;
  onWords?: (words: Word[] | null) => void;
  /** وقفات عدّلها المستخدم، وحفظها، وهامشا الكلام المعتادان [بعده، قبله] */
  silenceEdits?: SilenceEdits;
  onSilenceEdits?: (edits: SilenceEdits | null) => void;
  pads?: [number, number];
}) {
  const { t } = useI18n();
  // المواضيع التي فُتح نصها كاملًا
  const [open, setOpen] = useState<Set<number>>(new Set());
  const toggleOpen = (i: number) =>
    setOpen((cur) => {
      const next = new Set(cur);
      if (!next.delete(i)) next.add(i);
      return next;
    });
  /** كلام المدى كله من الترجمة: بالحدود الآن لا المقترحة (بعد تحريك الحدّين كان يُعرض ويُنسخ كلام المدى الأول) */
  const fullText = (r: Range) => rangeText(props.cues ?? [], r);
  // «انسخ النص» بلا أي أثر كان لا يُعرف أنسخ أم لا: يصير «نُسخ» لحظة
  // والفشل يُقال (RV-63): كان يُبلع، فيظن المستخدم أنه نسخ ويلصق ما كان في الحافظة قبله
  const [copied, setCopied] = useState<{ i: number; ok: boolean } | null>(null);
  useEffect(() => {
    if (copied == null) return;
    const id = window.setTimeout(() => setCopied(null), copied.ok ? 1600 : 4000);
    return () => window.clearTimeout(id);
  }, [copied]);
  const copyText = (i: number, text: string) =>
    writeText(text)
      .then(() => setCopied({ i, ok: true }))
      .catch(() => setCopied({ i, ok: false }));
  // تعديلات أجزاء تغيّرت منذ حُفظت (مدة ريل أخرى) لا تُطبَّق على الأجزاء الجديدة (RV-60)
  const [init] = useState(() => props.clipEdits && pruneParts(props.clipEdits, props.clipEdits.parts, props.plans));
  const [picked, setPicked] = useState<Set<string>>(() => new Set(init?.picked));
  const [o, setO] = useState<ExportOptions>(() => init?.o ?? exportDefaults());
  const [studio, setStudio] = useState(false);
  // طلب حديث لم يُستعمل بعد: البطاقة تُبنى من جديد حين يعود المستخدم إلى التبويب، والطلب باقٍ على المهمة
  useEffect(() => {
    const ask = props.openStudio;
    if (!ask || usedAsks.has(ask) || Date.now() - ask >= 5000) return;
    usedAsks.add(ask);
    setStudio(true);
  }, [props.openStudio]);
  // R3-U5: حدود كل موضوع وجزء بعد التعديل (فرقها عن المقترح)، وعنوان كل موضوع (اسم ملفه عند التصدير)
  const [shift, setShift] = useState<Record<string, Range>>(() => init?.shift ?? {});
  const [titles, setTitles] = useState<Record<number, string>>(() => init?.titles ?? {});
  // إلى المهمة بعد توقف قصير (سحب الحد يغيّره مع كل حركة)، وفورًا حين تُزال البطاقة
  const onClipEdits = useRef(props.onClipEdits);
  useEffect(() => {
    onClipEdits.current = props.onClipEdits;
  });
  const pendingEdits = useRef<ClipEdits | null>(null);
  const firstEdits = useRef(true);
  useEffect(() => {
    if (firstEdits.current) {
      firstEdits.current = false;
      return;
    }
    pendingEdits.current = { shift, titles, picked: [...picked], o, parts: props.plans.map((p) => p.parts) };
    const id = window.setTimeout(() => {
      if (pendingEdits.current) onClipEdits.current?.(pendingEdits.current);
      pendingEdits.current = null;
    }, 400);
    return () => window.clearTimeout(id);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [shift, titles, picked, o]);
  // أجزاء تغيّرت والبطاقة مفتوحة («طبّق مدة أخرى» من شاشة الريلز): تسقط حدودها المعدّلة واختيارها
  const partsSeen = useRef(props.plans.map((p) => p.parts));
  // ما سقط من أجزاء موضوع بأجزائها يومها: إبقاء وقفة يغيّر الأجزاء، و«تراجع» يعيدها، فتعود حدودها واختيارها معها
  // (كانت تضيع ولا يرجعها تراجع ولا إعادة، ويتغيّر ما يُصدَّر بلا كلمة)
  const stash = useRef(new Map<string, PartEdits>());
  useEffect(() => {
    const before = partsSeen.current;
    partsSeen.current = props.plans.map((p) => p.parts);
    const cur = { shift, picked: [...picked] };
    const next = restoreParts(pruneParts(cur, before, props.plans), cur, before, props.plans, stash.current);
    if (next.shift !== shift) setShift(next.shift);
    if (next.picked.join() !== [...picked].join()) setPicked(new Set(next.picked));
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [props.plans]);
  useEffect(
    () => () => {
      if (pendingEdits.current) onClipEdits.current?.(pendingEdits.current);
    },
    [],
  );
  const player = useRangePlayer(props.path, props.cuts ?? []);
  const stopPlayer = useRef(player.stop);
  useEffect(() => {
    stopPlayer.current = player.stop;
  });
  // الاستوديو له مشغّله: معاينة القائمة تتوقف حين يُفتح، من الزر أو وحده
  useEffect(() => {
    if (studio) stopPlayer.current();
  }, [studio]);
  const at = (key: string, base: Range) => adjusted(base, shift[key]);
  const nudge = (key: string, base: Range) => (edge: 0 | 1, by: number) =>
    setShift((cur) => ({ ...cur, [key]: nudged(base, cur[key], edge, by, edgeMax()) }));
  const canNudge = (key: string, base: Range) => (edge: 0 | 1, by: number) =>
    Math.abs(adjusted(base, nudged(base, shift[key], edge, by, edgeMax()))[edge] - at(key, base)[edge]) > 1e-6;
  const titleOf = (i: number) => titles[i] ?? props.rows[i]?.title ?? "";
  // نوع كل موضوع وما يصلح بالحدود الآن لا المقترحة (RV-55، RV-56): القائمة والباقة و«حدّد ما يصلح» والعلامات والاستوديو
  const judged = props.reel ? judgeClips(props.rows, props.plans, shift, props.partLength, props.reel) : null;
  const plans = judged?.plans ?? props.plans;
  const moved = (key: string) => !!shift[key] && (shift[key][0] !== 0 || shift[key][1] !== 0);
  const reset = (key: string) => () =>
    setShift((cur) => {
      const next = { ...cur };
      delete next[key];
      return next;
    });
  /** ملخص الموضوع: بعد تحريك حدّيه من كلام المدى الجديد (RV-58)، وكان يبقى أول كلام المدى المقترح */
  const textOf = (i: number, r: Range) => (moved(`${i}`) && props.cues?.length ? summaryOf(fullText(r)) : (props.rows[i]?.text ?? ""));
  /** اسم الموضوع لقارئ الشاشة: عنوانه، أو «الموضوع n» إن كان بلا عنوان (كان مربع الاختيار يُسمّى بالأوقات وحدها) */
  const nameOf = (i: number) => titleOf(i).trim() || t.markerTopic(i + 1);
  const clips = selectedClips(props.rows, plans, picked, at, titleOf, t.topicPart);
  const sections = clips.map((c) => c.range);
  const names = clips.map((c) => c.name);
  /** المواضيع بحدودها وعناوينها بعد التعديل */
  const rowsNow = () =>
    props.rows.map((r, i) => {
      const [start, end] = at(`${i}`, [r.start, r.end]);
      return { ...r, start, end, title: titleOf(i), text: textOf(i, [start, end]) };
    });
  const plansNow = () => plans.map((p, i) => ({ ...p, parts: p.parts.map((q, k) => at(`${i}.${k}`, q)) }));
  const marks = () => topicMarkers(rowsNow(), plansNow(), { topic: t.markerTopic, part: t.topicPart, kind: t.topicKind });
  /** المواضيع كلها بالترتيب: مدى ما يُنزَّل لتحليل رابط */
  const allTopics = () =>
    rowsNow()
      .map((r) => [r.start, r.end] as Range)
      .sort((a, b) => a[0] - b[0]);
  /** زر التشغيل لمقطع: يشغّله بحدوده الآن، ويقفز فوق الصمت إن اختير «بلا صمت».
   * اسمه لقارئ الشاشة باسم المقطع لا بأوقاته وحدها (كانت الأزرار كلها «تشغيل 00:01–00:30») */
  const playButton = (key: string, range: Range, name: string) =>
    player.available && (
      <button
        type="button"
        className="btn btn-sm btn-ghost topic-play"
        aria-label={`${player.playing === key ? t.svPause : t.svPlay} ${name} · ${formatTimecode(range[0])}–${formatTimecode(range[1])}`}
        title={player.playing === key ? t.svPause : t.svPlay}
        onClick={() => player.toggle(key, range, o.tight)}
      >
        <Icon name={player.playing === key ? "pause" : "play"} size={14} />
      </button>
    );

  const toggle = (key: string) =>
    setPicked((prev) => {
      const next = new Set(prev);
      const [i] = key.split(".");
      if (next.has(key)) next.delete(key);
      else {
        next.add(key);
        // الموضوع كاملًا أو أجزاؤه، لا الاثنان
        for (const k of [...next]) if (k !== key && k.split(".")[0] === i && (k === i || key === i)) next.delete(k);
      }
      return next;
    });
  // باقة الريلز: كل ما يصلح، ملف لكل مقطع، بدون صمت، مع الترجمة، بكلمات السطر المختارة (4 إن لم تُغيَّر)
  const fitting = judged?.fitting ?? fittingKeys(props.plans);
  const packNone = props.reelsProject ? t.reelsPackNoneProject : t.reelsPackNone;
  const pickFitting = () => setPicked(new Set(fitting));
  // كل ما يصلح محدَّد وحده: الزر يقول ذلك (RV-65) بدل أن يبدو كأنه لم يُضغط
  const allFitting = fitting.size > 0 && picked.size === fitting.size && [...fitting].every((k) => picked.has(k));
  const packClips = selectedClips(props.rows, plans, fitting, at, titleOf, t.topicPart);
  const exportPack = () => {
    if (!props.onExport || !packClips.length) return;
    setPicked(fitting);
    // كلمات السطر كما اختارها: الحقل فارغًا = الجملة كلها (كانت تصير 4 وتُحفظ فوق اختياره)
    const pack: ExportOptions = { ...o, join: false, tight: true, subs: props.hasCues };
    setO(pack);
    props.onExport(
      packClips.map((c) => c.range),
      { ...pack, names: packClips.map((c) => c.name) },
    );
  };
  const clipsAll = () => studioClips(props.rows, plans, at, (i) => titleOf(i).trim() || t.markerTopic(i + 1), t.topicPart, fitting);
  // طول الملف للتايم لاين: آخر ما يُعرف من المواضيع والترجمة والصوت المقيس
  const duration = () => {
    const lv = props.levels;
    const env = lv?.envelope?.length ? (lv.envStart ?? 0) + lv.envelope.length * (lv.envStep ?? 0) : 0;
    const lastCue = props.cues?.length ? props.cues[props.cues.length - 1].end : 0;
    return Math.max(env, lastCue, ...props.rows.map((r) => r.end));
  };
  /** حدّ تحريك الحواف: طول الملف حين يُعرف من الصوت المقيس (يغطي الملف كله). بلا قياس (تحليل رابط مثلًا)
   * فآخر ترجمة ليست آخر الملف، والحدّ بها كان يمنع ضمّ خاتمة بعد آخر كلام */
  const edgeMax = () => (props.levels?.envelope?.length ? duration() : Infinity);

  return (
    <div className="markers topics">
      <div className="faint">{props.summary}</div>
      {props.levels && <LevelsLine levels={props.levels} />}
      {props.onExport && (
        <div className="topic-tools">
          <button className="btn btn-primary btn-sm" title={t.studioOpenHint} onClick={() => setStudio(true)}>
            <Icon name="film" size={14} /> {t.studioOpen}
          </button>
          <button
            className="btn btn-sm"
            disabled={!packClips.length}
            title={packClips.length ? t.reelsPackHint : packNone}
            onClick={exportPack}
          >
            <Icon name="layers" size={14} /> {t.reelsPack(packClips.length)}
          </button>
          <button
            className="btn btn-sm"
            disabled={!fitting.size}
            aria-pressed={allFitting}
            title={!fitting.size ? packNone : allFitting ? t.selectReelsDone : undefined}
            onClick={pickFitting}
          >
            <Icon name="check" size={14} /> {allFitting ? t.selectReelsDone : t.selectReels}
          </button>
          {picked.size > 0 && (
            <button className="btn btn-sm btn-ghost" onClick={() => setPicked(new Set())}>
              {t.selectNone}
            </button>
          )}
        </div>
      )}
      <ol className="topic-list">
        {props.rows.map((r, i) => {
          const plan = plans[i] ?? { kind: r.reel ? "reel" : "no", parts: [] };
          const base: Range = [r.start, r.end];
          const rng = at(`${i}`, base);
          const wasMoved = moved(`${i}`);
          const text = textOf(i, rng);
          return (
            <li key={i} className={`topic kind-${plan.kind}${(judged ? plan.kind === "reel" : r.reel) ? " is-reel" : ""}`}>
              <div className="topic-head">
                {props.onExport && (
                  <input
                    type="checkbox"
                    className="topic-check"
                    checked={picked.has(`${i}`)}
                    onChange={() => toggle(`${i}`)}
                    aria-label={`${nameOf(i)} · ${formatTimecode(rng[0])}–${formatTimecode(rng[1])}`}
                  />
                )}
                {playButton(`${i}`, rng, nameOf(i))}
                <RangeChip
                  range={rng}
                  name={nameOf(i)}
                  onNudge={props.onExport && nudge(`${i}`, base)}
                  canNudge={canNudge(`${i}`, base)}
                  onReset={props.onExport && wasMoved ? reset(`${i}`) : undefined}
                />
                <span
                  className={`chip chip-kind chip-${plan.kind}`}
                  title={plan.kind === "no" && plan.reason ? t.topicNo[plan.reason] : plan.kind === "split" ? t.topicSplitHint : undefined}
                >
                  {t.topicKind[plan.kind]}
                  {/* التلميح كان title وحده، وقارئ الشاشة لا يقرؤه (RV-64). سبب «لا يصلح» ظاهر تحته */}
                  {plan.kind === "split" && <span className="sr-only">: {t.topicSplitHint}</span>}
                </span>
                <span className="faint">
                  {wasMoved
                    ? t.topicLength(formatDuration(rng[1] - rng[0]), formatDuration(props.partLength(rng)))
                    : t.topicLength(formatDuration(r.before), formatDuration(r.after))}
                </span>
              </div>
              {/* العنوان قابل للتعديل، ويصير اسم الملف عند التصدير (R3-U5) */}
              {props.onExport ? (
                <input
                  className="input topic-title-input"
                  dir="auto"
                  value={titleOf(i)}
                  placeholder={t.markerTopic(i + 1)}
                  aria-label={`${t.topicTitleLabel} · ${t.markerTopic(i + 1)}`}
                  title={t.topicTitleHint}
                  onChange={(e) => setTitles((cur) => ({ ...cur, [i]: e.target.value }))}
                  // Esc يعيد العنوان المقترح (RV-62): بعد مسحه كان لا يعود إلا بكتابته من الذاكرة
                  onKeyDown={(e) => {
                    if (e.key !== "Escape" || titles[i] === undefined) return;
                    e.preventDefault();
                    e.stopPropagation();
                    setTitles((cur) => {
                      const next = { ...cur };
                      delete next[i];
                      return next;
                    });
                  }}
                />
              ) : (
                r.title && (
                  <div className="topic-title" dir="auto">
                    {r.title}
                  </div>
                )
              )}
              <div className="faint topic-text" dir="auto">
                {open.has(i) ? fullText(rng) : text}
              </div>
              {/* الملخص أول 160 حرفًا فقط: النص كاملًا من الترجمة نفسها، ليعرف ما في الموضوع قبل تصديره */}
              {(props.cues?.length ?? 0) > 0 && (text.endsWith("…") || open.has(i)) && (
                <div className="topic-more">
                  <button className="btn btn-sm btn-ghost" aria-expanded={open.has(i)} onClick={() => toggleOpen(i)}>
                    <Icon name="captions" size={16} /> {open.has(i) ? t.topicTextLess : t.topicTextAll}
                  </button>
                  {open.has(i) && (
                    <button className="btn btn-sm btn-ghost" onClick={() => copyText(i, fullText(rng))}>
                      <Icon name={copied?.i === i && copied.ok ? "check" : "copy"} size={16} />{" "}
                      {copied?.i === i && copied.ok ? t.topicTextCopied : t.topicTextCopy}
                    </button>
                  )}
                  {copied?.i === i && !copied.ok && (
                    <span className="danger-text" role="alert">
                      {t.topicTextCopyFailed}
                    </span>
                  )}
                </div>
              )}
              {plan.kind === "no" && plan.reason && <div className="faint topic-why">{t.topicNo[plan.reason]}</div>}
              {plan.parts.length > 0 && (
                <ul className="topic-parts">
                  {plan.parts.map((p, k) => {
                    const key = `${i}.${k}`;
                    const pr = at(key, p);
                    return (
                      <li key={k}>
                        <label>
                          {props.onExport && (
                            <input
                              type="checkbox"
                              checked={picked.has(key)}
                              onChange={() => toggle(key)}
                              aria-label={`${nameOf(i)} · ${t.topicPart(k + 1)}`}
                            />
                          )}
                          <span>{t.topicPart(k + 1)}</span>
                        </label>
                        {playButton(key, pr, `${nameOf(i)} · ${t.topicPart(k + 1)}`)}
                        <RangeChip
                          range={pr}
                          name={`${nameOf(i)} · ${t.topicPart(k + 1)}`}
                          onNudge={props.onExport && nudge(key, p)}
                          canNudge={canNudge(key, p)}
                          onReset={props.onExport && moved(key) ? reset(key) : undefined}
                        />
                        <span className="faint">{formatDuration(props.partLength(pr))}</span>
                      </li>
                    );
                  })}
                </ul>
              )}
            </li>
          );
        })}
      </ol>

      {props.onExport && sections.length === 0 && props.rows.length > 0 && <div className="faint topic-pick-hint">{t.topicsPickHint}</div>}
      {props.onExport && sections.length > 0 && (
        <div className="topic-export">
          <div className="pick-grid">
            <Pick<string>
              label={t.exportAs}
              value={o.join ? "join" : "split"}
              onChange={(v) => setO({ ...o, join: v === "join" })}
              options={[
                { value: "split", label: t.exportSeparate },
                { value: "join", label: t.exportJoin },
              ]}
            />
            {props.hasCues && (
              // بلا ترجمة لا أسطر: «ثوانٍ لكل سطر» كانت تبقى فعّالة وحدها بجانب عدد الكلمات المعطّل
              <>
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
          </div>
          <div className="topic-toggles">
            <label>
              <input type="checkbox" checked={o.tight} onChange={(e) => setO({ ...o, tight: e.target.checked })} /> {t.exportTight}
            </label>
            <label title={t.removeMusicHint}>
              <input type="checkbox" checked={!!o.removeMusic} onChange={(e) => setO({ ...o, removeMusic: e.target.checked })} />{" "}
              {t.removeMusic}
            </label>
            {props.hasCues && (
              <label>
                <input type="checkbox" checked={o.subs} onChange={(e) => setO({ ...o, subs: e.target.checked })} /> {t.exportSubs}
              </label>
            )}
          </div>
          {props.hasCues && o.subs && <div className="faint">{t.exportHint}</div>}
          <div className="topic-export-actions">
            <button className="btn btn-primary btn-sm mt-2" onClick={() => props.onExport!(sections, { ...o, names })}>
              <Icon name="scissors" size={14} /> {t.exportSelected(o.join ? 1 : sections.length)}
            </button>
            {/* تايم لاين للمونتاج: المقاطع متتالية بقطعها على الأصل، بلا تحويل (R3-F10) */}
            {!isMobile && (
              <button
                className="btn btn-sm mt-2"
                title={t.timelineExportHint}
                onClick={() => props.onExport!(sections, { ...o, join: true, as: "timeline", marks: marks(), names })}
              >
                <Icon name="timeline" size={14} /> {t.timelineExport}
              </button>
            )}
          </div>
        </div>
      )}

      <div className="topic-export-actions">
        {props.onCopyTopics && (
          <button
            className="btn btn-sm mt-2"
            onClick={() =>
              // العناوين والحدود كما عُدّلت، كالعلامات والتصدير (كان ينسخ الأصلية)
              // وصلاحيته ريلًا من طوله الجديد: موضوع مُدّ فوق حدّ الريل كان يُنسخ «ريل» كما كان
              // وأجزاء «يصلح بعد تقسيمه» صفوفًا تحت موضوعها (RV-59): هي المقاطع التي تُصدَّر، وكانت لا تظهر في القائمة
              props.onCopyTopics?.(
                rowsNow().flatMap((r, i) => {
                  const row = (start: number, end: number, title: string, text: string, fits: boolean) => {
                    const after = props.partLength([start, end]);
                    const reel = props.reel ? after >= props.reel[0] && after <= props.reel[1] : fits;
                    return { ...r, start, end, title, text, before: end - start, after, reel };
                  };
                  const parts = plans[i]?.kind === "split" ? plans[i].parts : [];
                  return [
                    row(r.start, r.end, r.title, r.text, r.reel),
                    ...parts.map((p, k) => {
                      const [s, e] = at(`${i}.${k}`, p);
                      const text = props.cues?.length ? summaryOf(fullText([s, e])) : "";
                      return row(s, e, `${nameOf(i)} · ${t.topicPart(k + 1)}`, text, true);
                    }),
                  ];
                }),
              )
            }
          >
            <Icon name="copy" size={16} /> {t.copyTopics}
          </button>
        )}
        {/* علامات للمونتاج (R3-F11): كل موضوع باسمه ولون صلاحيته ريلًا، على الملف كله */}
        {props.onExport && !isMobile && props.rows.length > 0 && (
          <button
            className="btn btn-sm mt-2"
            title={t.topicMarkersHint}
            onClick={() => props.onExport!(allTopics(), { ...o, join: true, as: "markers", marks: marks() })}
          >
            <Icon name="list" size={16} /> {t.markersExport}
          </button>
        )}
      </div>
      {player.element}
      {studio && props.onExport && (
        <ReelsStudio
          title={props.title ?? ""}
          path={props.path ?? null}
          source={props.source ?? null}
          duration={duration()}
          clips={clipsAll()}
          silences={props.silences ?? []}
          cuts={props.cuts ?? []}
          levels={props.levels}
          cues={props.cues}
          words={props.words}
          edited={props.edited}
          onWords={props.onWords}
          silenceEdits={props.silenceEdits}
          onSilenceEdits={props.onSilenceEdits}
          pads={props.pads ?? [0.15, 0.15]}
          reel={props.reel ?? [15, 90]}
          picked={picked}
          onToggle={toggle}
          onPickFitting={pickFitting}
          onEdge={(key, base, edge, time) => setShift((cur) => ({ ...cur, [key]: edgeAt(base, cur[key], edge, time, edgeMax()) }))}
          titleOf={titleOf}
          onTitle={(i, v) => setTitles((cur) => ({ ...cur, [i]: v }))}
          o={o}
          setO={setO}
          hasCues={props.hasCues}
          exportCount={sections.length}
          packCount={packClips.length}
          packNone={packNone}
          onExport={() => props.onExport!(sections, { ...o, names })}
          onPack={exportPack}
          onTimeline={() => props.onExport!(sections, { ...o, join: true, as: "timeline", marks: marks(), names })}
          onClose={() => setStudio(false)}
        />
      )}
    </div>
  );
}
