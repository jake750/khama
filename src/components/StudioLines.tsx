import { memo, useEffect, useRef, useState } from "react";
import { formatTimecode } from "../format";
import { useI18n } from "../i18n";
import type { Cue, Range } from "../reels";
import { FAST_CPS, lineText, readingSpeed } from "../studio";
import { Icon } from "./Icon";

/**
 * نص ترجمة المقطع المختار سطرًا سطرًا، يُعدَّل باليد: Enter أو ترك الحقل يحفظ، وEsc يتراجع.
 * الوقت بجانب كل سطر يشغّله (من أول المقطع بعد حذف الصمت، كما في ملف SRT)
 */
export const StudioLines = memo(function StudioLines(p: {
  /** الأسطر كما تُصدَّر (توقيتها من أول المقطع)، ومدى كل منها على خط المصدر */
  lines: Cue[];
  spans: (Range | null)[];
  /** السطر الظاهر الآن على الفيديو، أو -1 */
  current: number;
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
  const cps = p.lines.map(readingSpeed);
  const fast = cps.filter((v) => v > FAST_CPS).length;
  useEffect(() => {
    if (!p.focus) return;
    const el = list.current?.querySelectorAll<HTMLTextAreaElement>("textarea")[p.focus.i];
    if (!el) return;
    el.scrollIntoView({ block: "nearest" });
    el.focus();
  }, [p.focus]);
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
          // سطر تغيّر وقته أو نصه (بعد تعديل يعيد توزيع الكلمات) حقل جديد، فلا تُحفظ مسودة سطر في سطر آخر
          <li key={`${c.start}|${c.text}`} className={i === p.current ? "now" : undefined}>
            <button
              type="button"
              className="st-line-time"
              disabled={!p.spans[i]}
              onClick={() => p.onPlay(i)}
              title={t.studioLinePlay}
              aria-label={`${t.studioLinePlay} ${formatTimecode(c.start)}`}
            >
              <Icon name="play" size={10} />
              <span className="ltr-num">{formatTimecode(c.start)}</span>
            </button>
            {/* سطر بلا مدى في الكلمات لا يُحفظ تعديله: للقراءة فقط بدل نص يُكتب ثم يعود كما كان بصمت */}
            <LineField text={c.text} label={t.studioLineLabel(i + 1)} readOnly={!p.spans[i]} onCommit={(v) => p.onEdit(i, v, c.text)} />
            {cps[i] > FAST_CPS && (
              <span className="st-cps" title={t.studioFastHint(FAST_CPS)}>
                <span className="ltr-num">{Number.isFinite(cps[i]) ? Math.round(cps[i]) : "∞"}</span> {t.studioCps}
              </span>
            )}
          </li>
        ))}
      </ol>
    </div>
  );
});

/** حقل سطر واحد: المسودة محلية حتى الحفظ، فلا يُعاد توزيع الأسطر مع كل حرف */
function LineField(props: { text: string; label: string; readOnly?: boolean; onCommit: (text: string) => void }) {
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
      onChange={(e) => setDraft(e.target.value)}
      onBlur={(e) => {
        const v = e.currentTarget.value;
        setDraft(null);
        if (!cancel.current && lineText(v) !== lineText(props.text)) props.onCommit(v);
      }}
      onKeyDown={(e) => {
        if (e.key === "Enter" && !e.shiftKey && !e.nativeEvent.isComposing) {
          e.preventDefault();
          e.currentTarget.blur();
        } else if (e.key === "Escape") {
          // Esc هنا يلغي المسودة ولا يغلق الاستوديو
          e.preventDefault();
          cancel.current = true;
          e.currentTarget.blur();
        }
      }}
    />
  );
}
