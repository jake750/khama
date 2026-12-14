import { memo, useCallback, useEffect, useMemo, useRef, useState } from "react";
import { formatTimecode } from "../format";
import { useI18n } from "../i18n";
import type { Cue, Range } from "../reels";
import { FAST_CPS, lineText, readingSpeed } from "../studio";
import { Icon } from "./Icon";

/**
 * نص ترجمة المقطع المختار سطرًا سطرًا، يُعدَّل باليد: Enter يحفظ وينتقل إلى السطر التالي، وترك الحقل يحفظ،
 * وEsc يتراجع. الوقت بجانب كل سطر يشغّله (من أول المقطع بعد حذف الصمت، كما في ملف SRT)
 */
export const StudioLines = memo(function StudioLines(p: {
  /** الأسطر كما تُصدَّر (توقيتها من أول المقطع)، ومدى كل منها على خط المصدر */
  lines: Cue[];
  spans: (Range | null)[];
  /** السطر الظاهر الآن على الفيديو، أو -1 */
  current: number;
  /** أثناء التشغيل: السطر الظاهر يبقى في النظر داخل القائمة */
  follow?: boolean;
  /** طلب تركيز سطر (نقر مزدوج على التايم لاين): n يتغيّر مع كل طلب */
  focus: { i: number; n: number } | null;
  edited: boolean;
  canUndo: boolean;
  onPlay: (i: number) => void;
  onEdit: (i: number, text: string, old: string) => void;
  onUndo: () => void;
  onReset: () => void;
}) {
  const { t } = useI18n();
  const list = useRef<HTMLOListElement>(null);
  // السرعة لا تتغيّر مع السطر الظاهر: كانت تُحسب لكل الأسطر مع كل سطر جديد أثناء التشغيل
  const cps = useMemo(() => p.lines.map(readingSpeed), [p.lines]);
  const fast = cps.filter((v) => v > FAST_CPS).length;
  useEffect(() => {
    if (!p.focus) return;
    const el = list.current?.querySelectorAll<HTMLTextAreaElement>("textarea")[p.focus.i];
    if (!el) return;
    el.scrollIntoView({ block: "nearest" });
    el.focus();
  }, [p.focus]);
  // بعد Enter أو Esc: الحقل يُبنى من جديد إن تغيّر سطره، فيُركَّز بموضعه بعد الرسم (لا يسقط التركيز إلى الصفحة).
  // Enter على السطر الأخير وEsc يبقيان عند زر وقت السطر؛ زر معطّل (سطر بلا مدى) يُرجع إلى الحقل نفسه
  const focusAfter = useCallback(
    (i: number, next: boolean) =>
      requestAnimationFrame(() => {
        const rows = list.current?.children;
        if (!rows?.length) return;
        const field = next && i + 1 < rows.length;
        const row = rows[Math.min(field ? i + 1 : i, rows.length - 1)];
        const btn = row.querySelector<HTMLButtonElement>(".st-line-time");
        (field || !btn || btn.disabled ? row.querySelector("textarea") : btn)?.focus();
      }),
    [],
  );
  // السطر الظاهر أثناء التشغيل يبقى في النظر (في القائمة وحدها، لا يحرّك الصفحة)، ما لم يكن المستخدم يكتب فيها
  const { current, follow } = p;
  useEffect(() => {
    const box = list.current?.closest<HTMLElement>(".st-side");
    const row = list.current?.children[current] as HTMLElement | undefined;
    if (!follow || !box || !row || list.current?.contains(document.activeElement)) return;
    if (box.scrollHeight <= box.clientHeight) return;
    const b = box.getBoundingClientRect();
    const r = row.getBoundingClientRect();
    if (r.top < b.top || r.bottom > b.bottom) box.scrollTop += r.top - b.top - box.clientHeight / 3;
  }, [current, follow]);
  return (
    <div className="st-lines">
      <div className="st-list-head">
        <span className="faint">
          {t.studioLines(p.lines.length)}
          {fast > 0 && (
            <span className="st-cps-sum" title={t.studioFastHint(FAST_CPS)}>
              {" · "}
              {t.studioFastLines(fast)}
            </span>
          )}
        </span>
        <div className="st-lines-actions">
          <button type="button" className="btn btn-sm btn-ghost" disabled={!p.canUndo} onClick={p.onUndo} title={t.studioTextUndoHint}>
            <Icon name="rotateCcw" size={14} /> {t.undo}
          </button>
          {p.edited && (
            <button type="button" className="btn btn-sm btn-ghost" onClick={p.onReset} title={t.studioTextResetHint}>
              {t.studioTextReset}
            </button>
          )}
        </div>
      </div>
      <p className="faint st-lines-hint">{t.studioTextHint}</p>
      <ol ref={list} className="st-lines-list" aria-label={t.studioText}>
        {p.lines.map((c, i) => (
          // سطر تغيّر وقته أو نصه (بعد تعديل يعيد توزيع الكلمات) حقل جديد، فلا تُحفظ مسودة سطر في سطر آخر.
          // كل صف محفوظ: مع كل سطر جديد أثناء التشغيل يُرسم صفّان (السابق والحالي) لا مئات الحقول
          <LineRow
            key={`${c.start}|${c.text}`}
            i={i}
            cue={c}
            now={i === p.current}
            playable={!!p.spans[i]}
            cps={cps[i]}
            onPlay={p.onPlay}
            onEdit={p.onEdit}
            onDone={focusAfter}
          />
        ))}
      </ol>
    </div>
  );
});

const LineRow = memo(function LineRow(p: {
  i: number;
  cue: Cue;
  now: boolean;
  playable: boolean;
  cps: number;
  onPlay: (i: number) => void;
  onEdit: (i: number, text: string, old: string) => void;
  onDone: (i: number, next: boolean) => void;
}) {
  const { t } = useI18n();
  const { i, cue: c } = p;
  return (
    // السطر الظاهر الآن على الفيديو يُعلَن لقارئ الشاشة، لا باللون وحده
    <li className={p.now ? "now" : undefined} aria-current={p.now || undefined}>
      <button
        type="button"
        className="st-line-time"
        disabled={!p.playable}
        onClick={() => p.onPlay(i)}
        title={t.studioLinePlay}
        aria-label={`${t.studioLinePlay} ${formatTimecode(c.start)}`}
      >
        <Icon name="play" size={10} />
        <span className="ltr-num">{formatTimecode(c.start)}</span>
      </button>
      {/* سطر بلا مدى في الكلمات لا يُحفظ تعديله: للقراءة فقط بدل نص يُكتب ثم يعود كما كان بصمت */}
      <LineField
        text={c.text}
        label={t.studioLineLabel(i + 1)}
        readOnly={!p.playable}
        onCommit={(v) => p.onEdit(i, v, c.text)}
        onDone={(next) => p.onDone(i, next)}
      />
      {p.cps > FAST_CPS && (
        <span className="st-cps" title={t.studioFastHint(FAST_CPS)}>
          <span className="ltr-num">{Number.isFinite(p.cps) ? Math.round(p.cps) : "∞"}</span> {t.studioCps}
        </span>
      )}
    </li>
  );
});

/** حقل سطر واحد: المسودة محلية حتى الحفظ، فلا يُعاد توزيع الأسطر مع كل حرف */
function LineField(props: {
  text: string;
  label: string;
  readOnly?: boolean;
  onCommit: (text: string) => void;
  /** خرج بلوحة المفاتيح: Enter (next = إلى السطر التالي) أو Esc (يبقى عند السطر) */
  onDone: (next: boolean) => void;
}) {
  const [draft, setDraft] = useState<string | null>(null);
  const cancel = useRef(false);
  return (
    <textarea
      className="input st-line-text"
      dir="auto"
      rows={1}
      spellCheck={false}
      aria-label={props.label}
      readOnly={props.readOnly}
      value={draft ?? props.text}
      onFocus={() => {
        cancel.current = false;
        setDraft(props.text);
      }}
      // السطر لا يحمل فاصل أسطر إلى SRT (الكلمات تُوزَّع بحد السطر): لصق نص من عدة أسطر يصير مسافات
      onChange={(e) => setDraft(e.target.value.replace(/\r?\n/g, " "))}
      onBlur={(e) => {
        const v = e.currentTarget.value;
        setDraft(null);
        if (!cancel.current && lineText(v) !== lineText(props.text)) props.onCommit(v);
      }}
      onKeyDown={(e) => {
        // Shift+Enter كان يضع فاصل أسطر في الحقل يسقط عند الحفظ: Enter بأي شكل يحفظ
        if (e.key === "Enter" && !e.nativeEvent.isComposing) {
          e.preventDefault();
          props.onDone(true);
          e.currentTarget.blur();
        } else if (e.key === "Escape") {
          // Esc هنا يلغي المسودة ولا يغلق الاستوديو، والتركيز يبقى عند السطر لا على الصفحة
          e.preventDefault();
          cancel.current = true;
          props.onDone(false);
          e.currentTarget.blur();
        }
      }}
    />
  );
}
