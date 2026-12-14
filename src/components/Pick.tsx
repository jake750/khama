import { Segmented } from "./Segmented";
import { Select } from "./Select";

/** أطول نص لخيار يبقى زرًّا مجزّأً */
const LONG = 14;

/** اختيار واحد: حتى 5 خيارات أزرار مجزّأة، وأكثر قائمة منسدلة (D-23) */
export function Pick<T extends string | number | null>(props: {
  label: string;
  value: T;
  options: { value: T; label: string }[];
  onChange: (v: T) => void;
  /** شرح يظهر عند الوقوف على الاختيار */
  title?: string;
  /** لا يُغيَّر الآن (خيار لا يُطبَّق، كثواني السطر والترجمة مطفأة): أزراره معطّلة وهو باهت */
  disabled?: boolean;
}) {
  const cls = props.disabled ? "pick off" : "pick";
  const idx = props.options.findIndex((o) => o.value === props.value);
  // أزرار مجزّأة لخيارات قصيرة فقط: نصوص طويلة (مثل «−14 LUFS · YouTube») تلتفّ في عمود ضيق وتصير كومة
  if (props.options.length <= 5 && props.options.every((o) => o.label.length <= LONG)) {
    return (
      <div className={cls} title={props.title}>
        <span className="field-label">{props.label}</span>
        <Segmented<string>
          label={props.label}
          value={String(idx)}
          onChange={(v) => props.onChange(props.options[Number(v)].value)}
          options={props.options.map((o, i) => ({ value: String(i), label: o.label, disabled: props.disabled }))}
        />
      </div>
    );
  }
  return (
    <div className={cls} title={props.title}>
      <span className="field-label">{props.label}</span>
      <Select
        disabled={props.disabled}
        label={props.label}
        value={String(idx)}
        onChange={(v) => props.onChange(props.options[Number(v)].value)}
        options={props.options.map((o, i) => ({ value: String(i), label: o.label, text: o.label }))}
      />
    </div>
  );
}
