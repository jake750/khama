import { memo, useEffect, useRef } from "react";
import { formatTimecode } from "../format";
import { useI18n } from "../i18n";
import type { Range, SilenceEdits } from "../reels";
import { pauseState, pauseTooShort, tenths } from "../studio";
import { Icon } from "./Icon";

/**
 * وقفات المقطع المختار: طول كل منها وما يُحذف منها، و«أبقِها» لكل وقفة. الوقت يشغّل ما حولها
 * (بدون الجزء المحذوف إن كان التشغيل «بدون صمت») فتُسمع النتيجة
 */
export const StudioPauses = memo(function StudioPauses(p: {
  silences: Range[];
  /** أرقام وقفات المقطع في silences */
  list: number[];
  edits?: SilenceEdits | null;
  pads: [number, number];
  selected: number | null;
  onPlay: (i: number) => void;
  onKeep: (i: number) => void;
  onResetAll: () => void;
}) {
  const { t } = useI18n();
  const edited = !!p.edits && Object.keys(p.edits).length > 0;
  const list = useRef<HTMLOListElement>(null);
  // وقفة اختيرت من التايم لاين (نقرة على الموجة) تظهر في القائمة، داخل اللوحة وحدها: كانت خارج النظر في مقطع طويل
  const at = p.selected == null ? -1 : p.list.indexOf(p.selected);
  useEffect(() => {
    const box = list.current?.closest<HTMLElement>(".st-side");
    const row = list.current?.children[at] as HTMLElement | undefined;
    if (!box || !row || box.scrollHeight <= box.clientHeight) return;
    const b = box.getBoundingClientRect();
    const r = row.getBoundingClientRect();
    if (r.top < b.top) box.scrollTop -= b.top - r.top + 4;
    else if (r.bottom > b.bottom) box.scrollTop += r.bottom - b.bottom + 4;
  }, [at]);
  return (
    <div className="st-lines">
      <div className="st-list-head">
        <span className="faint">{p.list.length ? t.studioPausesCount(p.list.length) : t.studioPausesNone}</span>
        {edited && (
          <button type="button" className="btn btn-sm btn-ghost" onClick={p.onResetAll} title={t.studioPausesResetHint}>
            {t.studioPausesReset}
          </button>
        )}
      </div>
      <p className="faint st-lines-hint">{t.studioPausesHint}</p>
      <ol ref={list} className="st-lines-list st-pauses" aria-label={t.studioPauses}>
        {p.list.map((i) => {
          const st = pauseState(p.silences[i], p.edits, p.pads);
          // وقفة أقصر من الهامشين لا يُحذف منها شيء: «تبقى كلها» لا «يُحذف 0 ث»، و«أبقِها» لا عمل لها
          const short = pauseTooShort(st);
          const kept = st.kind === "kept" || short;
          return (
            <li key={st.key} className={`${kept ? "kept" : st.kind}${i === p.selected ? " now" : ""}`}>
              <button
                type="button"
                className="st-line-time"
                aria-current={i === p.selected || undefined}
                onClick={() => p.onPlay(i)}
                title={t.studioPausePlay}
                aria-label={`${t.studioPausePlay} ${formatTimecode(st.sil[0])}`}
              >
                <Icon name="play" size={10} />
                <span className="ltr-num">{formatTimecode(st.sil[0])}</span>
              </button>
              <span className="st-pause-row">
                <span>
                  <b className="ltr-num">{t.secs(tenths(st.sil[1] - st.sil[0]))}</b>
                  <span className="faint">
                    {" · "}
                    {kept ? t.studioPauseKept : t.studioPauseCut(t.secs(tenths(st.removed)))}
                    {st.kind === "custom" && ` · ${t.studioPauseCustom}`}
                  </span>
                </span>
                <label className="st-check" title={short ? t.studioPauseShort : t.studioPauseKeepHint}>
                  <input
                    type="checkbox"
                    checked={kept}
                    disabled={short}
                    onChange={() => p.onKeep(i)}
                    aria-label={`${t.studioPauseKeep} ${formatTimecode(st.sil[0])}`}
                  />{" "}
                  {t.studioPauseKeep}
                </label>
              </span>
            </li>
          );
        })}
      </ol>
    </div>
  );
});
