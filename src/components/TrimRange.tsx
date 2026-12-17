import { useEffect, useId, useState } from "react";
import { formatDuration, formatTimecode, parseTime, timeTicks } from "../format";
import { useI18n } from "../i18n";
import { Icon } from "./Icon";

export interface Range {
  start: number;
  end: number;
}

/** ربط الشريط بمشغّل المعاينة: تحريك مقبض يقفز بالفيديو إليه، وأزرار «من هنا» تقرأ وقته */
export interface PreviewLink {
  now: () => number | null;
  seek: (t: number) => void;
  /** تشغيل/إيقاف (للمسافة وK) */
  toggle?: () => void;
}

/** R3-U24: اختصارات المونتاج المعتادة ما دام شريط القص بمعاينته ظاهرًا. لا تعمل داخل حقل كتابة
 * ولا على زر مركَّز (المسافة تضغطه)، وe.code لا e.key فتعمل مع لوحة المفاتيح العربية */
function useTrimKeys(link: PreviewLink | null | undefined, frame: number, d: number, mark: (which: "start" | "end") => void) {
  useEffect(() => {
    if (!link) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.ctrlKey || e.metaKey || e.altKey || document.querySelector('[aria-modal="true"]')) return;
      const target = e.target as HTMLElement | null;
      // مقبض الشريط بعد سحبه يبقى مركَّزًا: الحروف والمسافة تعمل عليه (كانت تتوقّف حتى نقرة في مكان آخر)،
      // والأسهم تبقى له يحرّك بها نفسه
      const onRange = target instanceof HTMLInputElement && target.type === "range";
      if (!onRange && target?.closest("input, textarea, select, button, a, [contenteditable], [role='button']")) return;
      const now = link.now();
      if (now == null) return;
      const jump = (by: number) => link.seek(Math.max(0, Math.min(d, now + by)));
      const acts: Record<string, () => void> = {
        Space: () => link.toggle?.(),
        KeyK: () => link.toggle?.(),
        KeyI: () => mark("start"),
        KeyO: () => mark("end"),
        KeyJ: () => jump(-1),
        KeyL: () => jump(1),
        // خط الزمن من اليسار لليمين دائمًا، حتى في الواجهة العربية
        ArrowLeft: () => jump(e.shiftKey ? -1 : -frame),
        ArrowRight: () => jump(e.shiftKey ? 1 : frame),
      };
      const act = acts[e.code];
      if (!act || (onRange && e.code.startsWith("Arrow"))) return;
      e.preventDefault();
      act();
    };
    document.addEventListener("keydown", onKey);
    return () => document.removeEventListener("keydown", onKey);
  }, [link, frame, d, mark]);
}

/** حقل وقت: يقبل الكتابة الحرة ويطبّق القيمة عند الخروج أو Enter */
function TimeField(props: { label: string; value: number; fps?: number | null; onCommit: (v: number) => void }) {
  const { t } = useI18n();
  const [text, setText] = useState(formatTimecode(props.value, props.fps));
  // نص لا يُفهم وقتًا: يبقى في الحقل معلَّمًا بسطر يقول الصيغة، بدل أن يعود بصمت (R2-21)
  const [bad, setBad] = useState(false);
  const hintId = useId();
  // قيمة جديدة من الشريط: النص يتبعها ويزول تنبيه الصيغة عن نص لم يعد في الحقل
  useEffect(() => {
    setText(formatTimecode(props.value, props.fps));
    setBad(false);
  }, [props.value, props.fps]);
  const commit = () => {
    // خروج من الحقل بلا تعديل: لا شيء. كان يعيد تطبيق القيمة المقرّبة فينقل المعاينة إلى نهاية المقطع
    if (text === formatTimecode(props.value, props.fps)) return setBad(false);
    const v = parseTime(text, props.fps);
    if (v == null) return setBad(true);
    setBad(false);
    props.onCommit(v);
    // نعيد عرض القيمة الفعلية: إن عُدّلت (حدود المدة)، لا يبقى في الحقل رقم لا يطابق الشريط
    setText(formatTimecode(props.value, props.fps));
  };
  return (
    <label className="time-field">
      <span className="field-label">{props.label}</span>
      {/* لا inputMode="numeric": لوحة أندرويد الرقمية بلا «:» فلا يُكتب 1:15 (R2-7) */}
      <input
        className="input ltr"
        value={text}
        spellCheck={false}
        autoComplete="off"
        aria-invalid={bad || undefined}
        aria-describedby={bad ? hintId : undefined}
        onChange={(e) => {
          setText(e.target.value);
          if (bad) setBad(false);
        }}
        onBlur={commit}
        onKeyDown={(e) => {
          if (e.key === "Enter") commit();
          // Esc يرجع النص إلى الحد الحالي كما في حقول برامج المونتاج: كان يبقى، فيُطبَّق رقم خاطئ عند ترك الحقل
          else if (e.key === "Escape" && text !== formatTimecode(props.value, props.fps)) {
            e.preventDefault();
            e.stopPropagation();
            setText(formatTimecode(props.value, props.fps));
            setBad(false);
          }
        }}
      />
      {bad && (
        <span id={hintId} className="field-error" role="alert">
          {props.fps ? t.timeFormatFps : t.timeFormat}
        </span>
      )}
    </label>
  );
}

/**
 * شريط اختيار جزء من المدة بمقبضين.
 * الشريط دائمًا من اليسار لليمين (خط الزمن)، حتى في الواجهة العربية.
 */
export function TrimRange(props: {
  duration: number;
  value: Range;
  onChange: (r: Range) => void;
  preview?: PreviewLink | null;
  /** تعمل الاختصارات (مسافة، I، O، الأسهم…) على هذا الشريط. مع عدة مقاطع واحد فقط، وإلا نفّذها كل شريط */
  keys?: boolean;
  /** معدل الإطارات إن عُرف: الحقول بكود زمني HH:MM:SS:FF والخطوة إطار واحد (U-16) */
  fps?: number | null;
}) {
  const { t } = useI18n();
  const { duration: d, value: r } = props;
  const step = props.fps ? 1 / props.fps : d > 600 ? 1 : 0.1;
  const minGap = Math.min(1, d / 10);
  // هامش لخطأ الكسور: 2.3 − 1.3 = 0.9999999999999998، فمدى ثانية بالضبط كان يُرفض
  const EPS = 1e-6;
  const set = (start: number, end: number) => {
    start = Math.max(0, Math.min(start, d));
    end = Math.max(0, Math.min(end, d));
    if (end - start < minGap - EPS || (start === r.start && end === r.end)) return;
    // نعرض في المعاينة الطرف الذي تحرّك
    if (props.preview) props.preview.seek(start !== r.start ? start : end);
    props.onChange({ start, end });
  };
  const here = (which: "start" | "end") => {
    const now = props.preview?.now();
    if (now == null) return;
    if (which === "start") typeStart(now);
    else typeEnd(now);
  };
  const pct = (v: number) => `${(v / d) * 100}%`;
  // من الحقول: بداية بعد النهاية تحرّك النهاية معها (بنفس المدة)، ونهاية قبل البداية تحرّك البداية
  const len = r.end - r.start;
  const typeStart = (v: number) => {
    v = Math.max(0, Math.min(v, d - minGap));
    set(v, v + minGap > r.end + EPS ? Math.min(v + len, d) : r.end);
  };
  const typeEnd = (v: number) => {
    v = Math.max(minGap, Math.min(v, d));
    set(v - minGap < r.start - EPS ? Math.max(v - len, 0) : r.start, v);
  };
  useTrimKeys(props.keys === false ? null : props.preview, props.fps ? 1 / props.fps : 0.1, d, here);

  return (
    <div className="trim">
      <div className="trim-track" dir="ltr">
        <div className="trim-fill" style={{ left: pct(r.start), width: `calc(${pct(r.end)} - ${pct(r.start)})` }} />
        <input
          type="range"
          min={0}
          max={d}
          step={step}
          value={r.start}
          aria-label={t.trimStart}
          // قارئ الشاشة يقرأ «1:15.5» لا «75.5» (R2-20)
          aria-valuetext={formatTimecode(r.start, props.fps)}
          // سحب سريع فوق المقبض الآخر: يقف عنده بأقل مدة. كان يُرفض فيبقى المقبض حيث كان آخر حدث مقبول، بعيدًا عن الآخر
          onChange={(e) => set(Math.min(Number(e.target.value), r.end - minGap), r.end)}
        />
        <input
          type="range"
          min={0}
          max={d}
          step={step}
          value={r.end}
          aria-label={t.trimEnd}
          aria-valuetext={formatTimecode(r.end, props.fps)}
          onChange={(e) => set(r.start, Math.max(Number(e.target.value), r.start + minGap))}
        />
      </div>
      {/* تدريج زمني تحت الشريط (D-102) */}
      <div className="trim-ticks" dir="ltr" aria-hidden="true">
        {timeTicks(d).map((v) => (
          <span key={v} className={v > 0 && v / d > 0.9 ? "end" : undefined} style={{ left: pct(v) }}>
            {formatDuration(v)}
          </span>
        ))}
      </div>
      <div className="trim-fields">
        <TimeField label={t.trimStart} value={r.start} fps={props.fps} onCommit={typeStart} />
        <div className="trim-length">
          <span className="field-label">{t.trimLength}</span>
          {/* بالإطارات حين تُكتب الحدود بالإطارات (R2-57) */}
          <span className="ltr">{props.fps ? formatTimecode(r.end - r.start, props.fps) : formatDuration(r.end - r.start)}</span>
        </div>
        <TimeField label={t.trimEnd} value={r.end} fps={props.fps} onCommit={typeEnd} />
      </div>
      {props.preview && (
        <div className="trim-here">
          <button type="button" className="btn btn-sm btn-ghost" onClick={() => here("start")}>
            <Icon name="flagStart" size={16} /> {t.setStartHere}
          </button>
          <button type="button" className="btn btn-sm btn-ghost" onClick={() => here("end")}>
            {t.setEndHere} <Icon name="flagEnd" size={16} />
          </button>
        </div>
      )}
    </div>
  );
}
