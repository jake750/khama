import { Announce } from "./Announce";
import { writeText } from "@tauri-apps/plugin-clipboard-manager";
import type { Toast } from "../toast";
import { startTransition, useEffect, useMemo, useRef, useState, useSyncExternalStore } from "react";
import { matches } from "../search";
import { api, asAppError, type AppError, type HistoryEntry } from "../api";
import { errorText, numLocale, useI18n } from "../i18n";
import { ErrorBox } from "./ErrorBox";
import { isMobile } from "../platform";
import { Icon } from "./Icon";
import { MoreMenu } from "./MoreMenu";
import { Segmented } from "./Segmented";
import { presetById } from "../presets";
import { logError } from "../log";
import { memoView } from "../stable";

/** منسّق واحد لكل لغة، لا واحد لكل عنصر في كل رسم (R2-67) */
const relFormats = new Map<string, Intl.RelativeTimeFormat>();
function relFormat(lang: string): Intl.RelativeTimeFormat {
  let f = relFormats.get(lang);
  if (!f) relFormats.set(lang, (f = new Intl.RelativeTimeFormat(numLocale(lang), { numeric: "auto" })));
  return f;
}

/** أسطر أول رسم: أكثر مما تعرضه شاشة طويلة */
const FIRST_ROWS = 24;

/** حذف من السجل ينتظر مهلة «تراجع» ثم يُكتب، حتى لو غادر المستخدم التبويب (R2-34) */
const UNDO_MS = 5000;

/** «اليوم»، «أمس»، أو التاريخ: عنوان كل مجموعة في السجلّ */
function dayLabel(lang: string, ms: number): string {
  const d = new Date(ms);
  const today = new Date();
  const days = Math.round((new Date(today.toDateString()).getTime() - new Date(d.toDateString()).getTime()) / 86_400_000);
  const rtf = relFormat(lang);
  if (days <= 1) {
    const s = rtf.format(-days, "day");
    return s.charAt(0).toLocaleUpperCase(lang) + s.slice(1);
  }
  return d.toLocaleDateString(numLocale(lang), {
    weekday: "long",
    day: "numeric",
    month: "long",
    year: d.getFullYear() === today.getFullYear() ? undefined : "numeric",
  });
}

/** عناصر السجلّ المحذوفة أو التي تنتظر «تراجع» في هذا التشغيل */
const hiddenIds = new Set<number>();
// كل شاشة سجلّ مركّبة تُعاد رسمها حين يتغيّر hiddenIds: «تراجع» من إشعار شاشة سابقة يُظهر العناصر في الحالية
let hiddenVersion = 0;
const hiddenSubs = new Set<() => void>();
function setHidden(ids: number[], hide: boolean) {
  ids.forEach((id) => (hide ? hiddenIds.add(id) : hiddenIds.delete(id)));
  hiddenVersion++;
  hiddenSubs.forEach((f) => f());
}
const subscribeHidden = (f: () => void) => {
  hiddenSubs.add(f);
  return () => void hiddenSubs.delete(f);
};
const hiddenSnapshot = () => hiddenVersion;

/** سجلّ التنزيلات: يبقى بعد إغلاق التطبيق، مع بحث وفتح المجلد وإعادة التنزيل */

export const HistoryView = memoView(function HistoryView(props: {
  /** يتغيّر بعد كل تنزيل مكتمل، فنعيد القراءة */
  version: number;
  onDownloadAgain: (e: HistoryEntry) => void;
  onDragOut?: (file: string, thumbnail?: string | null) => void;
  /** R3-U12: الملف إلى المحوّل (تحويل، تحليل، مواضيع) بدل طريق مسدود */
  onConvert?: (file: string) => void;
  toast: Toast;
}) {
  const { t, lang } = useI18n();
  const [list, setList] = useState<HistoryEntry[] | null>(null);
  const [q, setQ] = useState("");
  // تصفية بالنوع والتاريخ، ورسم أول 100 فقط حتى يطلب المستخدم المزيد (U-63، T-87)
  const [kind, setKind] = useState<"all" | "video" | "audio" | "convert">("all");
  const [since, setSince] = useState<"all" | "7" | "30">("all");
  const [limit, setLimit] = useState(100);
  // ما يملأ الشاشة أولًا، ثم بقية المئة بعد أن تظهر: رسمها كلها كان يؤخّر فتح السجل
  const [all, setAll] = useState(false);
  const listed = !!list;
  useEffect(() => {
    if (!listed) return;
    const id = window.setTimeout(() => startTransition(() => setAll(true)), 350);
    return () => window.clearTimeout(id);
  }, [listed]);
  const [brokenThumbs, setBrokenThumbs] = useState<Set<number>>(() => new Set());

  // خطأ القراءة يُعرض خطأً مع «حاول مرة أخرى»، لا سجلًّا فارغًا
  const [loadError, setLoadError] = useState<AppError | null>(null);
  const [reload, setReload] = useState(0);
  const loaded = useRef(false);
  const seenReload = useRef(0);
  useEffect(() => {
    // ردّ قديم (تنزيلان انتهيا معًا) لا يكتب فوق أحدث، ولا يعيد عنصرًا حُذف للتو.
    // تأخير قصير يجمع اكتمالات متتالية (قائمة تشغيل) في قراءة واحدة. أول قراءة عند فتح التبويب و«حاول مرة أخرى»
    // بلا تأخير: لا شيء لتجميعه، وكان التبويب يبقى فارغًا 300 ms قبل أن يطلب السجلّ (SPD)
    let alive = true;
    const now = !loaded.current || reload !== seenReload.current;
    seenReload.current = reload;
    const timer = window.setTimeout(
      () => {
        api
          .getHistory()
          .then((l) => {
            if (!alive) return;
            loaded.current = true;
            setList(l);
            setLoadError(null);
          })
          .catch((e) => alive && setLoadError(asAppError(e)));
      },
      now ? 0 : 300,
    );
    return () => {
      alive = false;
      window.clearTimeout(timer);
    };
  }, [props.version, reload]);
  const fail = (e: unknown) => props.toast(errorText(t, asAppError(e)));

  // ما يُحذف الآن ويُنتظر «تراجع» عنه، وما حُذف: مخفي من القائمة. في الوحدة لا في الشاشة (hiddenIds)،
  // فلا يعود إن خرج المستخدم من التبويب ورجع في المهلة. hiddenVer يعيد الرسم حين يتغيّر
  const hiddenVer = useSyncExternalStore(subscribeHidden, hiddenSnapshot);
  // كل ما يطابق البحث والفلتر (قبل حد العرض): عدده يقرر زر «المزيد» ويظهر بجانب البحث (R2-12، R2-82)
  // ما لم يُحذف (أو ينتظر «تراجع»): منه العدد والحالة الفارغة، لا من القائمة كلها (بعد «امسح الكل» والرجوع
  // في المهلة كانت الشاشة تبقى بمربع بحث و«لا نتائج» بدل «لا شيء بعد»)
  const visible = useMemo(
    () => (list ?? []).filter((e) => !hiddenIds.has(e.id)),
    // eslint-disable-next-line react-hooks/exhaustive-deps -- hiddenVer يقول متى تغيّر hiddenIds
    [list, hiddenVer],
  );
  const filtered = useMemo(() => {
    // الوقت يُحسب عند تغيّر الفلتر فقط: يكفي
    const from = since === "all" ? 0 : Date.now() - Number(since) * 86_400_000;
    return (
      visible
        .filter((e) => (kind === "all" || e.kind === kind) && e.date >= from)
        // والتحويل يُبحث باسم الصيغة الظاهر عليه، لا بمعرّفها وحده
        .filter((e) => matches(q, [e.title, e.url, e.meta, e.file, e.kind === "convert" ? (presetById(e.meta)?.name[lang] ?? "") : ""]))
    );
  }, [visible, q, kind, since, lang]);
  const shown = useMemo(() => {
    // مجموعات حسب اليوم
    const groups: { label: string; items: HistoryEntry[] }[] = [];
    let day = "";
    for (const e of filtered.slice(0, all ? limit : FIRST_ROWS)) {
      const d = new Date(e.date).toDateString();
      if (d === day) groups[groups.length - 1].items.push(e);
      else groups.push({ label: dayLabel(lang, e.date), items: [e] });
      day = d;
    }
    return groups;
  }, [filtered, lang, limit, all]);
  const time = useMemo(() => new Intl.DateTimeFormat(numLocale(lang), { hour: "2-digit", minute: "2-digit" }), [lang]);
  const total = visible.length;
  const any = !!list && visible.length > 0;
  /** زر يختفي بنقرته (حذف سطر، مسح البحث): التركيز ينتقل إلى السطر التالي أو مربع البحث بدل أن يضيع إلى أول الصفحة */
  const keepFocus = (from: HTMLElement) => {
    const all = [...document.querySelectorAll<HTMLElement>(".history [data-remove]")];
    const i = all.indexOf(from);
    const next = i >= 0 ? (all[i + 1] ?? all[i - 1]) : undefined;
    // آخر سطر: لا بحث ولا أسطر بعده، فإلى عنوان السجل
    requestAnimationFrame(() => (next?.isConnected ? next : searchBox.current?.isConnected ? searchBox.current : heading.current)?.focus());
  };

  /** يخفي العناصر فورًا مع «تراجع»، ويكتب الحذف بعد المهلة. فشل الكتابة يعيدها ويقول السبب */
  const remove = (gone: HistoryEntry[]) => {
    if (!gone.length) return;
    const ids = gone.map((e) => e.id);
    setHidden(ids, true);
    let undone = false;
    const unhide = () => setHidden(ids, false);
    props.toast(t.removedN(gone.length), {
      label: t.undo,
      ms: UNDO_MS,
      run: () => {
        undone = true;
        unhide();
      },
    });
    window.setTimeout(() => {
      if (undone) return;
      api
        .removeHistoryMany(ids)
        // حُذف: يبقى مخفيًا (الشاشة المبنية من جديد قد تحمل نسخة قرأتها قبل الحذف)
        .then(() => setList((l) => l?.filter((e) => !ids.includes(e.id)) ?? null))
        .catch((e) => {
          unhide();
          fail(e);
        });
    }, UNDO_MS + 200);
  };
  const missing = filtered.filter((e) => !e.exists);

  // Ctrl+F أو / يضعان المؤشر في البحث (R2-47)
  const searchBox = useRef<HTMLInputElement>(null);
  const heading = useRef<HTMLHeadingElement>(null);
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      const typing = (e.target as HTMLElement | null)?.closest("input, textarea, select, [contenteditable]");
      if (((e.ctrlKey || e.metaKey) && e.code === "KeyF") || (!typing && e.key === "/")) {
        if (!searchBox.current) return;
        e.preventDefault();
        searchBox.current.focus();
        searchBox.current.select();
      }
    };
    document.addEventListener("keydown", onKey);
    return () => document.removeEventListener("keydown", onKey);
  }, []);

  // R3-U37: مسح السجل كله بمهلة «تراجع» كالحذف الفردي، بدل حذف فوري لا رجعة فيه
  const clear = () => {
    if (list?.length) remove(list);
  };

  return (
    <div className="card history">
      <Announce text={any && (q.trim() || kind !== "all" || since !== "all") && t.historyFound(filtered.length, total)} />
      <div className="history-head">
        <div>
          <h2 ref={heading} tabIndex={-1}>
            {t.historyTitle}
          </h2>
          {any && <p className="faint">{t.historyCount(visible.length)}</p>}
        </div>
        {/* R3-D48: الفعل الجماعي الخطِر داخل ⋯ لا زرًا أحمر بجانب العنوان (والتأكيد باقٍ) */}
        {any && <MoreMenu label={t.moreActions} items={[{ label: t.historyClear, icon: "trash", onClick: clear }]} />}
      </div>

      {any && (
        <label className="search">
          <Icon name="search" size={16} />
          <input
            ref={searchBox}
            autoComplete="off"
            enterKeyHint="search"
            value={q}
            onChange={(e) => {
              setQ(e.target.value);
              setLimit(100);
            }}
            // Escape يمسح البحث (R2-81)
            onKeyDown={(e) => {
              if (e.key === "Escape" && q) {
                e.stopPropagation();
                setQ("");
              }
            }}
            aria-label={t.historySearch}
            placeholder={t.historySearch}
            spellCheck={false}
          />
          {q && (
            <button
              type="button"
              className="icon-btn sm"
              aria-label={t.clearSearch}
              title={t.clearSearch}
              onClick={() => {
                setQ("");
                searchBox.current?.focus();
              }}
            >
              <Icon name="x" size={14} />
            </button>
          )}
        </label>
      )}
      {any && (
        <div className="row-2 wrap mt-2">
          <Segmented<"all" | "video" | "audio" | "convert">
            label={t.kind}
            value={kind}
            onChange={setKind}
            options={[
              { value: "all", label: t.filterAll },
              { value: "video", label: t.video },
              { value: "audio", label: t.audio },
              { value: "convert", label: t.historyConverted },
            ]}
          />
          <Segmented<"all" | "7" | "30">
            label={t.filterSince}
            value={since}
            onChange={setSince}
            options={[
              { value: "all", label: t.filterAnyTime },
              { value: "7", label: t.filterDays(7) },
              { value: "30", label: t.filterDays(30) },
            ]}
          />
        </div>
      )}

      {loadError && (
        <>
          <ErrorBox error={loadError} />
          <button className="btn btn-sm" onClick={() => setReload((n) => n + 1)}>
            <Icon name="retry" size={16} /> {t.tryAgain}
          </button>
        </>
      )}
      {list && visible.length === 0 && !loadError && (
        <div className="empty-state">
          <div className="empty-art">
            <Icon name="history" size={24} />
          </div>
          <p>{t.historyEmpty}</p>
        </div>
      )}
      {any && (q.trim() || kind !== "all" || since !== "all" || (!isMobile && missing.length > 0)) && (
        <div className="history-found mt-2">
          {/* كم يطابق من كم (R2-82) */}
          {(q.trim() || kind !== "all" || since !== "all") && (
            <span className="faint ltr-num">{t.historyFound(filtered.length, total)}</span>
          )}
          <span className="spacer" />
          {/* كل ما فُقد ملفه بنقرة، مع تراجع (R2-35) */}
          {!isMobile && missing.length > 0 && (
            <button
              className="btn btn-sm btn-ghost"
              onClick={() => {
                remove(missing);
                requestAnimationFrame(() => searchBox.current?.focus());
              }}
            >
              <Icon name="trash" size={16} /> {t.removeMissing(missing.length)}
            </button>
          )}
        </div>
      )}
      {list === null && !loadError && (
        // هيكل بشكل السجل بدل صفحة فارغة أثناء القراءة (R2-32)
        <div className="history-loading" role="status" aria-busy="true">
          <span className="sr-only">{t.historyLoading}</span>
          {[0, 1, 2].map((i) => (
            <div key={i} className="history-item">
              <div className="history-thumb skeleton" />
              <div className="history-body stack-2">
                <div className="skeleton skeleton-title" />
                <div className="skeleton skeleton-tag" />
              </div>
            </div>
          ))}
        </div>
      )}
      {/* لا نتائج: زر يعيد كل شيء بدل البحث عن أي مرشّح بقي مفعّلًا (UXP-3) */}
      {any && shown.length === 0 && (
        <div className="faint text-center">
          <p>{t.historyNoMatch}</p>
          <button
            className="btn btn-sm mt-2"
            onClick={() => {
              setQ("");
              setKind("all");
              setSince("all");
              searchBox.current?.focus();
            }}
          >
            {t.historyShowAll}
          </button>
        </div>
      )}

      {shown.map((g) => (
        <section key={g.label} className="history-group">
          <h3 className="history-day">
            {g.label} <span className="faint ltr-num">{g.items.length}</span>
          </h3>
          {g.items.map((e) => {
            const canDrag = e.exists && !!props.onDragOut;
            return (
              <div
                key={e.id}
                className={`history-item ${e.exists ? "" : "missing"}`}
                draggable={canDrag || undefined}
                onDragStart={
                  canDrag
                    ? (ev) => {
                        ev.preventDefault();
                        props.onDragOut!(e.file, e.thumbnail);
                      }
                    : undefined
                }
              >
                {/* تلميح السحب على الصورة لا على السطر كله، فلا يظهر مع كل مرور (R2-55) */}
                {e.thumbnail && !brokenThumbs.has(e.id) ? (
                  <img
                    className="history-thumb"
                    src={e.thumbnail}
                    alt=""
                    title={canDrag ? t.dragHint : undefined}
                    loading="lazy"
                    decoding="async"
                    // سجلّات قديمة حفظت رابطًا انتهت صلاحيته: نعرض الأيقونة بدل صورة مكسورة
                    onError={() => setBrokenThumbs((b) => new Set(b).add(e.id))}
                  />
                ) : (
                  <div className={`history-thumb kind-${e.kind === "audio" ? "audio" : "video"}`} title={canDrag ? t.dragHint : undefined}>
                    <Icon name={e.kind === "audio" ? "music" : e.kind === "convert" ? "convert" : "film"} size={20} />
                  </div>
                )}
                <div className="history-body">
                  <div className="job-title selectable" dir="auto" title={e.title}>
                    {e.title}
                  </div>
                  <div className="job-meta">
                    <span>{time.format(e.date)}</span>
                    <span className="faint">{e.kind === "convert" ? (presetById(e.meta)?.name[lang] ?? e.meta) : e.meta}</span>
                    {!e.exists && !isMobile && (
                      <span className="missing-tag">
                        <Icon name="alert" size={14} /> {t.historyMissing}
                      </span>
                    )}
                  </div>
                </div>
                <div className="job-actions">
                  {e.exists && !isMobile && (
                    <button
                      className="icon-btn sm"
                      title={t.openFile}
                      aria-label={`${t.openFile}: ${e.title}`}
                      onClick={() => api.openFile(e.file).catch(fail)}
                    >
                      <Icon name="eye" size={16} />
                    </button>
                  )}
                  {e.exists && !isMobile && (
                    <button
                      className="btn btn-sm"
                      aria-label={`${t.showInFolder}: ${e.title}`}
                      onClick={() => api.revealFile(e.file).catch(fail)}
                    >
                      <Icon name="folder" size={16} /> {t.showInFolder}
                    </button>
                  )}
                  {e.exists && props.onConvert && (
                    <button
                      className="icon-btn sm"
                      title={t.sendToConvert}
                      aria-label={`${t.sendToConvert}: ${e.title}`}
                      onClick={() => props.onConvert!(e.file)}
                    >
                      <Icon name="convert" size={16} />
                    </button>
                  )}
                  {e.kind !== "convert" && (
                    <button
                      className="btn btn-sm"
                      onClick={() => props.onDownloadAgain(e)}
                      title={t.downloadAgain}
                      aria-label={`${t.downloadAgain}: ${e.title}`}
                    >
                      <Icon name="retry" size={16} /> <span className="hide-sm">{t.downloadAgain}</span>
                    </button>
                  )}
                  <button
                    className="icon-btn sm"
                    title={e.kind === "convert" ? t.copySourcePath : t.copyLink}
                    aria-label={`${e.kind === "convert" ? t.copySourcePath : t.copyLink}: ${e.title}`}
                    onClick={() =>
                      writeText(e.url)
                        .then(() => props.toast(t.toastCopied))
                        .catch(logError("copyLink"))
                    }
                  >
                    <Icon name="copy" size={16} />
                  </button>
                  <button
                    className="icon-btn sm"
                    data-remove
                    title={t.remove}
                    aria-label={`${t.remove}: ${e.title}`}
                    onClick={(ev) => {
                      keepFocus(ev.currentTarget);
                      remove([e]);
                    }}
                  >
                    <Icon name="x" size={16} />
                  </button>
                </div>
              </div>
            );
          })}
        </section>
      ))}
      {filtered.length > limit && (
        <button className="btn btn-sm mt-3" onClick={() => setLimit((l) => l + 100)}>
          {t.showMore}
        </button>
      )}
    </div>
  );
});
