import { useState } from "react";
import { entryText, GUIDE, type GuideEntry, type GuideGroup, type GuideTab } from "../guide";
import { useI18n } from "../i18n";
import { isMobile } from "../platform";
import { GuideArt } from "./GuideArt";
import { Icon } from "./Icon";
import { matches } from "../search";
import { memoView } from "../stable";

/** الدليل: مدخل قصير لكل خاصية، يُفتح ليعرض رسمًا توضيحيًا وخطوات وزر «أرني» */
export const GuideView = memoView(function GuideView(props: { onGo: (tab: GuideTab, section?: string) => void; onTour: () => void }) {
  const { t, lang } = useI18n();
  const [open, setOpen] = useState<string | null>(null);
  // بحث في العنوان والشرح والخطوات، بالتطبيع العربي نفسه الذي في السجل (R2-46)
  const [q, setQ] = useState("");
  /** النتيجة الوحيدة تُفتح وحدها، وتُطوى إن طواها المستخدم (كانت لا تُطوى) */
  const [closed, setClosed] = useState<string | null>(null);
  const entries = GUIDE.filter((e) => !e.only || e.only === (isMobile ? "mobile" : "desktop")).filter((e) => {
    const x = entryText(e, lang, isMobile);
    return matches(q, [x.title, x.what, x.when, ...x.steps]);
  });
  const groups: { id: GuideGroup; label: string }[] = [
    { id: "download", label: t.guideGroupDownload },
    { id: "convert", label: t.guideGroupConvert },
    { id: "organize", label: t.guideGroupOrganize },
    { id: "fix", label: t.guideGroupFix },
  ];

  return (
    <div className="guide">
      <div className="card guide-hero motif">
        <div className="guide-hero-text">
          <h2>{t.guideTitle}</h2>
          <p className="muted">{t.guideSub}</p>
          <button className="btn btn-primary" onClick={props.onTour}>
            <Icon name="compass" size={16} /> {t.tourStart}
          </button>
        </div>
        <GuideArt name="guide" className="guide-hero-art" />
      </div>

      <label className="search guide-search">
        <Icon name="search" size={16} />
        <input
          autoComplete="off"
          enterKeyHint="search"
          value={q}
          onChange={(e) => {
            setQ(e.target.value);
            setClosed(null);
          }}
          onKeyDown={(e) => {
            if (e.key === "Escape" && q) {
              e.stopPropagation();
              setQ("");
            }
          }}
          aria-label={t.guideSearch}
          placeholder={t.guideSearch}
          spellCheck={false}
        />
      </label>
      {q.trim() && entries.length === 0 && <p className="faint text-center">{t.guideNoMatch}</p>}

      {groups
        .filter((g) => entries.some((e) => e.group === g.id))
        .map((g) => (
          <section key={g.id} className="guide-group" aria-labelledby={`guide-${g.id}`}>
            <h3 id={`guide-${g.id}`}>{g.label}</h3>
            <div className="card guide-list">
              {entries
                .filter((e) => e.group === g.id)
                .map((e) => (
                  <Entry
                    key={e.id}
                    entry={e}
                    lang={lang}
                    // نتيجة بحث واحدة تُفتح وحدها
                    open={open === e.id || (!!q.trim() && entries.length === 1 && closed !== e.id)}
                    onToggle={() => {
                      const isOpen = open === e.id || (!!q.trim() && entries.length === 1 && closed !== e.id);
                      setOpen(isOpen ? null : e.id);
                      setClosed(isOpen ? e.id : null);
                    }}
                    onGo={props.onGo}
                  />
                ))}
            </div>
          </section>
        ))}

      {/* مسرد مختصر للمصطلحات الإنجليزية في الواجهة (F-75) */}
      {!q.trim() && (
        <section className="guide-group" aria-labelledby="guide-glossary">
          <h3 id="guide-glossary">{t.glossaryTitle}</h3>
          <dl className="card glossary">
            {GLOSSARY.map((term) => (
              <div key={term}>
                <dt>
                  <bdi>{term}</bdi>
                </dt>
                <dd className="muted">{t.glossary[term]}</dd>
              </div>
            ))}
          </dl>
        </section>
      )}
    </div>
  );
});

const GLOSSARY = ["Preset", "H.264 / HEVC", "ProRes / DNxHR", "CFR / VFR", "HDR / SDR", "LUT", "LUFS", "Proxy", "Keyframe", "Cookies"];

function Entry(props: {
  entry: GuideEntry;
  lang: "en" | "ar";
  open: boolean;
  onToggle: () => void;
  onGo: (tab: GuideTab, section?: string) => void;
}) {
  const { t } = useI18n();
  const e = props.entry;
  const x = entryText(e, props.lang, isMobile);
  const panel = `guide-panel-${e.id}`;
  return (
    <div className="guide-item" data-open={props.open}>
      <button className="guide-row" aria-expanded={props.open} aria-controls={panel} onClick={props.onToggle}>
        <span className="guide-icon">
          <Icon name={e.icon} size={18} />
        </span>
        <span className="guide-row-text">
          <b>{x.title}</b>
          <span className="faint">{x.what}</span>
        </span>
        <span className="guide-chevron">
          <Icon name="chevron" size={16} />
        </span>
      </button>
      <div className="collapse" id={panel} data-open={props.open} inert={!props.open || undefined}>
        <div>
          <div className="guide-detail">
            <GuideArt name={e.art} className="guide-detail-art" />
            <div className="guide-detail-text">
              <p className="guide-when">
                <span className="field-label">{t.guideWhen}</span>
                {x.when}
              </p>
              <span className="field-label">{t.guideSteps}</span>
              <ol className="guide-steps">
                {x.steps.map((s, i) => (
                  <li key={i}>{s}</li>
                ))}
              </ol>
              <button className="btn btn-sm" onClick={() => props.onGo(e.go.tab, e.go.section)}>
                {t.guideShowMe}{" "}
                <span className="guide-go-arrow" aria-hidden="true">
                  <Icon name="chevron" size={16} />
                </span>
              </button>
            </div>
          </div>
        </div>
      </div>
    </div>
  );
}
