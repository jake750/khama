import { useId, useMemo, useState } from "react";
import { useI18n } from "../i18n";
import { Icon, type IconName } from "./Icon";

/** أداة يُبحث عنها: اسمها، والقسم الذي فيه، ونص إضافي يُطابَق (وصف الصيغة مثلًا) */
export interface ToolEntry<C extends string> {
  id: string;
  cat: C;
  label: string;
  extra?: string;
}

/** حروف عربية بأكثر من شكل، وتشكيل، وحالة الأحرف: «إزالة» و«ازاله» سواء */
export function normalizeSearch(text: string): string {
  return text
    .toLowerCase()
    .replace(/[ً-ْـ]/g, "")
    .replace(/[أإآٱ]/g, "ا")
    .replace(/ة/g, "ه")
    .replace(/ى/g, "ي")
    .replace(/\s+/g, " ")
    .trim();
}

/** الأدوات التي تطابق كل كلمات البحث، الاسم أولًا ثم الوصف */
export function searchTools<C extends string>(entries: ToolEntry<C>[], query: string, max = 8): ToolEntry<C>[] {
  const words = normalizeSearch(query).split(" ").filter(Boolean);
  if (!words.length) return [];
  const scored: { e: ToolEntry<C>; score: number }[] = [];
  for (const e of entries) {
    const name = normalizeSearch(e.label);
    const all = `${name} ${normalizeSearch(e.extra ?? "")}`;
    if (!words.every((w) => all.includes(w))) continue;
    const score = (name.startsWith(words[0]) ? 0 : 1) + (words.every((w) => name.includes(w)) ? 0 : 2);
    scored.push({ e, score });
  }
  return scored
    .sort((a, b) => a.score - b.score)
    .slice(0, max)
    .map((x) => x.e);
}

/**
 * بحث في أدوات المحوّل: يُكتب ما يريده المستخدم («إزالة الموسيقى»، «سرعة»، «ترجمة»)،
 * ويُفتح قسمه بالنقر. الأقسام كثيرة وما فيها لا يظهر إلا بعد فتحها
 */
export function ToolSearch<C extends string>(props: {
  entries: ToolEntry<C>[];
  catLabel: (c: C) => string;
  catIcon: (c: C) => IconName;
  onPick: (e: ToolEntry<C>) => void;
}) {
  const { t } = useI18n();
  const listId = useId();
  const [q, setQ] = useState("");
  // القائمة تُغلق حين يخرج التركيز من البحث أو بـEsc، وتعود بالكتابة أو التركيز
  const [open, setOpen] = useState(false);
  // النتيجة المحدّدة بالأسهم (Enter يختارها)، والأولى افتراضيًا
  const [hi, setHi] = useState(0);
  const found = useMemo(() => searchTools(props.entries, q), [props.entries, q]);
  const shown = open && !!q.trim();
  const active = shown && found.length ? Math.min(hi, found.length - 1) : -1;
  const pick = (e: ToolEntry<C>) => {
    setQ("");
    setOpen(false);
    props.onPick(e);
  };
  return (
    <div
      className="tool-search"
      onBlur={(e) => {
        if (!e.currentTarget.contains(e.relatedTarget as Node | null)) setOpen(false);
      }}
    >
      <div className="tool-search-field">
        <Icon name="search" size={16} />
        <input
          className="input"
          type="search"
          role="combobox"
          aria-expanded={shown}
          aria-controls={listId}
          aria-autocomplete="list"
          aria-activedescendant={active >= 0 ? `${listId}-${active}` : undefined}
          value={q}
          placeholder={t.toolSearch}
          aria-label={t.toolSearch}
          onFocus={() => setOpen(true)}
          onChange={(e) => {
            setQ(e.target.value);
            setHi(0);
            setOpen(true);
          }}
          onKeyDown={(e) => {
            if ((e.key === "ArrowDown" || e.key === "ArrowUp") && found.length) {
              e.preventDefault();
              const n = found.length;
              // القائمة مغلقة: السهم يفتحها على الأولى ولا يتخطّاها
              if (!shown) {
                setOpen(true);
                setHi(0);
              } else setHi((h) => (Math.min(h, n - 1) + (e.key === "ArrowDown" ? 1 : n - 1)) % n);
            } else if (e.key === "Enter" && active >= 0) {
              e.preventDefault();
              pick(found[active]);
            } else if (e.key === "Escape" && (shown || q)) {
              // Esc الأولى تغلق القائمة، والثانية تمسح البحث (ولا تصل إلى ما تحته)
              e.preventDefault();
              e.stopPropagation();
              if (shown) setOpen(false);
              else setQ("");
            }
          }}
        />
      </div>
      {/* عدد النتائج لقارئ الشاشة: المنطقة الحيّة ثابتة ونصها يتبدّل */}
      <span className="sr-only" role="status">
        {shown ? (found.length ? t.toolSearchCount(found.length) : t.toolSearchNone) : ""}
      </span>
      {shown && (
        <ul className="tool-results" id={listId} role="listbox" aria-label={t.toolSearch}>
          {found.length ? (
            found.map((e, i) => (
              <li
                key={`${e.cat}:${e.id}`}
                id={`${listId}-${i}`}
                role="option"
                aria-selected={i === active}
                className={i === active ? "active" : undefined}
                // الفأرة لا تأخذ التركيز من الحقل، وإلا أغلقت القائمة قبل النقر
                onMouseDown={(ev) => ev.preventDefault()}
                onMouseEnter={() => setHi(i)}
                onClick={() => pick(e)}
              >
                <Icon name={props.catIcon(e.cat)} size={16} />
                <b dir="auto">{e.label}</b>
                <span className="faint">{props.catLabel(e.cat)}</span>
              </li>
            ))
          ) : (
            <li className="faint tool-none" role="option" aria-selected={false} aria-disabled="true">
              {t.toolSearchNone}
            </li>
          )}
        </ul>
      )}
    </div>
  );
}
