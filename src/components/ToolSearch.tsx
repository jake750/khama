import { useMemo, useState } from "react";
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
  const [q, setQ] = useState("");
  const found = useMemo(() => searchTools(props.entries, q), [props.entries, q]);
  const pick = (e: ToolEntry<C>) => {
    setQ("");
    props.onPick(e);
  };
  return (
    <div className="tool-search">
      <div className="tool-search-field">
        <Icon name="search" size={16} />
        <input
          className="input"
          type="search"
          value={q}
          placeholder={t.toolSearch}
          aria-label={t.toolSearch}
          onChange={(e) => setQ(e.target.value)}
          onKeyDown={(e) => {
            if (e.key === "Enter" && found[0]) {
              e.preventDefault();
              pick(found[0]);
            } else if (e.key === "Escape" && q) {
              e.preventDefault();
              setQ("");
            }
          }}
        />
      </div>
      {q.trim() && (
        <ul className="tool-results" role="list">
          {found.length ? (
            found.map((e) => (
              <li key={`${e.cat}:${e.id}`}>
                <button type="button" onClick={() => pick(e)}>
                  <Icon name={props.catIcon(e.cat)} size={16} />
                  <b dir="auto">{e.label}</b>
                  <span className="faint">{props.catLabel(e.cat)}</span>
                </button>
              </li>
            ))
          ) : (
            <li className="faint tool-none">{t.toolSearchNone}</li>
          )}
        </ul>
      )}
    </div>
  );
}
