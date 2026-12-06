import { useState } from "react";
import { useI18n } from "../i18n";
import { parseLineWords } from "../studio";
import { Icon } from "./Icon";

/**
 * أقصى عدد كلمات في سطر الترجمة، يُكتب باليد (أي عدد من 1 إلى 30) أو بزرّي − و+.
 * فارغ = بلا حد (الجملة كاملة). النص يبقى كما كُتب حتى يُترك الحقل
 */
export function LineWords(props: { value: number | null; onChange: (n: number | null) => void; disabled?: boolean; label?: string }) {
  const { t } = useI18n();
  const shown = props.value == null ? "" : String(props.value);
  const [text, setText] = useState(shown);
  const [editing, setEditing] = useState(false);
  const step = (by: number) => {
    const n = Math.min(30, Math.max(1, (props.value ?? (by > 0 ? 3 : 5)) + by));
    setText(String(n));
    props.onChange(n);
  };
  return (
    <div className="pick line-words" title={t.lineWordsHint}>
      <span className="field-label">{props.label ?? t.lineWords}</span>
      <div className="line-words-row">
        <button
          type="button"
          className="icon-btn sm"
          aria-label={t.lineWordsLess}
          disabled={props.disabled || (props.value ?? 0) === 1}
          onClick={() => step(-1)}
        >
          <Icon name="minus" size={14} />
        </button>
        <input
          className="input ltr-num"
          inputMode="numeric"
          value={editing ? text : shown}
          placeholder={t.noLimit}
          disabled={props.disabled}
          aria-label={props.label ?? t.lineWords}
          onFocus={() => {
            setText(shown);
            setEditing(true);
          }}
          onChange={(e) => {
            setText(e.target.value);
            props.onChange(parseLineWords(e.target.value));
          }}
          onBlur={() => setEditing(false)}
        />
        <button type="button" className="icon-btn sm" aria-label={t.lineWordsMore} disabled={props.disabled} onClick={() => step(1)}>
          <Icon name="plus" size={14} />
        </button>
      </div>
    </div>
  );
}
