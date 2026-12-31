import { getVersion } from "@tauri-apps/api/app";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { relaunch } from "@tauri-apps/plugin-process";
import { check, type Update } from "@tauri-apps/plugin-updater";
import { useEffect, useLayoutEffect, useRef, useState, type CSSProperties } from "react";
import { createPortal } from "react-dom";
import { api } from "../api";
import { useI18n } from "../i18n";
import { useBackdropClose } from "../backdrop";
import { ANTICIPATE, BOUNCE, D_BOUNCE, EASE_IN, EASE_OUT, reducedMotion, usePresence } from "../motion";
import { isMobile } from "../platform";
import { Icon } from "./Icon";
import { logError } from "../log";

/** صفحة آخر إصدار: بديل يدوي إن فشل التثبيت التلقائي */
const RELEASES_URL = "https://github.com/jake750/khama/releases/latest";
/** للهاتف: آخر إصدار منشور (المسودات والإصدارات التجريبية لا تظهر هنا) */
const LATEST_API = "https://api.github.com/repos/jake750/khama/releases/latest";
/** ننتظر قليلًا بعد الفتح حتى لا ينافس الفحصُ تحميلَ الواجهة */
const CHECK_DELAY_MS = 2500;
const RECHECK_MS = 12 * 3600_000;
const EXIT_MS = 220;
/** تنزيل التحديث بلا أي تقدّم هذه المدة: «لاحقًا» تعود متاحة (الطلب بلا مهلة فكانت النافذة لا تُغلق) */
const STALL_MS = 60_000;

/** آخر ضغطة مفتاح: النافذة التلقائية لا تظهر والمستخدم يكتب، وإلا أخذت Enter التالية إلى «حدّث الآن» */
let lastKeyAt = -Infinity;
if (typeof window !== "undefined") window.addEventListener("keydown", () => (lastKeyAt = performance.now()), true);
const typingNow = () =>
  performance.now() - lastKeyAt < 3000 &&
  !!(document.activeElement as HTMLElement | null)?.closest(
    "input:not([type=checkbox]):not([type=radio]), textarea, [contenteditable='true']",
  );
const occupied = () => document.body.classList.contains("studio-open") || !!document.querySelector('[aria-modal="true"]') || typingNow();

type Phase =
  | { step: "ask" }
  | { step: "downloading"; got: number; total: number | null }
  | { step: "installing" }
  /** نزل التحديث بعد «لاحقًا» على تنزيل متوقّف: لا يُثبَّت وحده (كان المثبّت يغلق خامة وسط تحويل بعد ساعات)،
   * بل ينتظر «تثبيت». path على أندرويد: ملف APK لم يُفتح مثبّته بعد */
  | { step: "ready"; path?: string }
  /** أندرويد: الملف نزل، ومثبّت النظام مفتوح (أو ينتظر إذن «تثبيت التطبيقات») */
  /** again: الرجوع من شاشة السماح يكمل التثبيت مرة واحدة، لا كلما عاد المستخدم إلى خامة */
  | { step: "apk"; path: string; allow: boolean; again?: boolean }
  | { step: "failed" };

/** حال البحث عن تحديث كما تظهر في الإعدادات ← حول */
export type UpdateStatus = "idle" | "checking" | "latest" | "available" | "failed";

/** تحديث متاح: على الكمبيوتر نثبّته بأنفسنا (native)، وعلى الهاتف نفتح رابط ملف APK (url) */
type Available = { version: string; current: string; notes?: string; native?: Update; url?: string; size?: number };

/** "v1.2.10" > "1.2.9"؟ نقارن الأرقام فقط ونتجاهل لاحقة مثل -beta */
export function isNewer(latest: string, current: string): boolean {
  const parts = (v: string) =>
    v
      .replace(/^v/i, "")
      .split("-")[0]
      .split(".")
      .map((n) => parseInt(n, 10) || 0);
  const a = parts(latest);
  const b = parts(current);
  for (let i = 0; i < Math.max(a.length, b.length); i++) {
    if ((a[i] ?? 0) !== (b[i] ?? 0)) return (a[i] ?? 0) > (b[i] ?? 0);
  }
  return false;
}

async function checkDesktop(): Promise<Available | null> {
  void api.noteUpdateCheck().catch(logError("noteUpdateCheck"));
  const u = await check({ timeout: 15_000 });
  return u && { version: u.version, current: u.currentVersion, notes: u.body, native: u };
}

/**
 * أندرويد: لا يمكن للتطبيق تثبيت نفسه، فنقارن نسختنا بآخر إصدار على GitHub،
 * ولا نعرض النافذة إلا إن كان فيه ملف APK يمكن تنزيله.
 */
async function checkMobile(): Promise<Available | null> {
  void api.noteUpdateCheck().catch(logError("noteUpdateCheck"));
  const ctrl = new AbortController();
  const timer = window.setTimeout(() => ctrl.abort(), 15_000);
  try {
    const res = await fetch(LATEST_API, { signal: ctrl.signal, headers: { Accept: "application/vnd.github+json" } });
    // حد طلبات GitHub أو خطأ عنده: فشل يُقال في الإعدادات، لا «عندك آخر نسخة»
    if (!res.ok) throw new Error(`GitHub ${res.status}`);
    const rel: { tag_name: string; body?: string | null; assets?: { name: string; browser_download_url: string; size?: number }[] } =
      await res.json();
    const current = await getVersion();
    // قد يكون هناك APK لكل معمارية: نفضّل الشامل، ثم arm64 (أغلب الهواتف)، ثم أي واحد
    const apks = (rel.assets ?? []).filter((a) => a.name.toLowerCase().endsWith(".apk"));
    const pick = (k: string) => apks.find((a) => a.name.toLowerCase().includes(k));
    const apk = pick("universal") ?? pick("arm64") ?? pick("aarch64") ?? apks[0];
    if (!apk || !isNewer(rel.tag_name, current)) return null;
    return {
      version: rel.tag_name.replace(/^v/i, ""),
      current,
      notes: rel.body ?? undefined,
      url: apk.browser_download_url,
      size: apk.size,
    };
  } finally {
    window.clearTimeout(timer);
  }
}

const openUrl = (url: string) => invoke("plugin:opener|open_url", { url }).catch(logError("openUrl"));

/**
 * يبحث عن نسخة أحدث من خامة مرة واحدة بعد الفتح، ويعرض نافذة «تحديث / لاحقًا».
 * بلا إنترنت أو بلا إصدار منشور: يفشل بصمت. «لاحقًا» تغلقها حتى الفتح القادم.
 */
export function UpdateDialog(props: {
  /** عمليات جارية: لا نقاطعها بنافذة */
  busy: boolean;
  /** يزيد حين يضغط المستخدم «ثبّت التحديث» في الإعدادات */
  request: number;
  /** البحث عند الفتح مسموح (إعداد «البحث عن تحديثات»، F-51) */
  enabled: boolean;
  /** وُجد تحديث: نافذة عند الفتح، وشارة على «الإعدادات» تبقى إن أُجّل */
  onAvailable: (version: string | null) => void;
  /** نتيجة آخر بحث، لسطر «تحديثات خامة» في الإعدادات */
  onStatus?: (s: UpdateStatus) => void;
}) {
  const { t } = useI18n();
  const [update, setUpdate] = useState<Available | null>(null);
  const found = useRef<Available | null>(null);
  const onAvailable = useRef(props.onAvailable);
  onAvailable.current = props.onAvailable;
  const onStatus = useRef(props.onStatus);
  onStatus.current = props.onStatus;
  /** آخر نسخة عُرضت نافذتها: تُعرض مرة واحدة لكل نسخة، والشارة على «الإعدادات» تبقى */
  const shownFor = useRef<string | null>(null);
  const [phase, setPhase] = useState<Phase>({ step: "ask" });
  const [shown, leaving] = usePresence(update, EXIT_MS);
  const started = useRef(false);
  const busyRef = useRef(props.busy);
  useEffect(() => {
    busyRef.current = props.busy;
  }, [props.busy]);

  /** فُتحت بطلب من المستخدم (زر في الإعدادات): التركيز على «حدّث الآن»؛ وإلا على «لاحقًا» */
  const asked = useRef(false);
  const waitFree = useRef(0);
  useEffect(() => () => window.clearTimeout(waitFree.current), []);
  /** التلقائية تنتظر حتى يفرغ المستخدم: لا فوق الاستوديو أو نافذة أخرى، ولا وهو يكتب */
  const showWhenFree = (u: Available) => {
    window.clearTimeout(waitFree.current);
    shownFor.current = u.version;
    if (!occupied()) return show(u);
    waitFree.current = window.setTimeout(() => {
      // بالنسخة لا بالكائن: فحص الـ12 ساعة يصنع كائنًا جديدًا لنفس النسخة فكانت الحلقة تتوقف ولا تعود النافذة
      const cur = found.current;
      if (!busyRef.current && cur?.version === u.version) showWhenFree(cur);
      else shownFor.current = null;
    }, 4000);
  };
  const show = (u: Available, manual = false) => {
    // فُتحت باليد: لا تعيدها محاولة تلقائية معلّقة بعد «لاحقًا»
    window.clearTimeout(waitFree.current);
    asked.current = manual;
    shownFor.current = u.version;
    // محاولة فاشلة سابقة لا تمنع محاولة جديدة: النافذة تبدأ من «حدّث» لا من «فشل»
    setPhase((p) => (p.step === "downloading" || p.step === "installing" || p.step === "ready" ? p : { step: "ask" }));
    setUpdate(u);
  };
  /** بحث واحد. التلقائي يعرض النافذة مرة لكل نسخة ولا أثناء عملية (تبقى الشارة وتظهر حين تنتهي)،
   * واليدوي (زر «ابحث الآن») يعرضها فورًا ويكتب نتيجته في الإعدادات، حتى الفشل */
  const runCheck = async (manual: boolean) => {
    if (manual) onStatus.current?.("checking");
    try {
      const u = await (isMobile ? checkMobile() : checkDesktop());
      found.current = u;
      onAvailable.current(u?.version ?? null);
      onStatus.current?.(u ? "available" : "latest");
      // البحث اليدوي قد يأخذ ثواني: إن بدأ المستخدم يكتب أثناءها فلا تأخذ Enter التالية إلى «تحديث»
      if (u && manual) show(u, !typingNow());
      else if (u && !busyRef.current && shownFor.current !== u.version) showWhenFree(u);
    } catch {
      // بلا اتصال، أو لا يوجد إصدار منشور بعد: التلقائي يفشل بصمت
      if (manual) onStatus.current?.("failed");
    }
  };
  const runCheckRef = useRef(runCheck);
  runCheckRef.current = runCheck;

  // الفحص التلقائي يتبع الإعداد وهو يتغيّر: إطفاؤه يوقف فحص الـ12 ساعة فورًا (يقول ذلك شرحه)، وتشغيله يبدؤه
  useEffect(() => {
    if (!props.enabled) return;
    // StrictMode يركّب ويفكّ ثم يركّب في التطوير: الإلغاء يمسح المؤقّت الأول،
    // والعلَم يُرفع عند انطلاق الفحص فعلًا، فيحدث فحص الفتح مرة واحدة فقط
    const timer = started.current
      ? 0
      : window.setTimeout(() => {
          started.current = true;
          void runCheckRef.current(false);
        }, CHECK_DELAY_MS);
    // التطبيق يبقى مفتوحًا في الخلفية أيامًا: فحص كل 12 ساعة، وإلا لا يرى الإصدار الجديد حتى يُعاد تشغيله (R2-16)
    const every = window.setInterval(() => void runCheckRef.current(false), RECHECK_MS);
    return () => {
      window.clearTimeout(timer);
      window.clearInterval(every);
    };
  }, [props.enabled]);

  // وُجد تحديث أثناء تنزيل أو تحويل: تظهر نافذته حين ينتهي آخرها، مرة واحدة
  // بعد مهلة: الاستوديو يُفتح تلقائيًا بعد انتهاء تحليل الريلز (400ms) ويرى نافذة مفتوحة فيتراجع؛
  // بالمهلة يُفتح هو أولًا، وتنتظر النافذة حتى يُغلق
  useEffect(() => {
    const u = found.current;
    if (props.busy || !u || shownFor.current === u.version) return;
    const id = window.setTimeout(() => {
      const cur = found.current;
      if (!busyRef.current && cur && shownFor.current !== cur.version) showWhenFree(cur);
    }, 1500);
    return () => window.clearTimeout(id);
    // حين تنتهي العمليات فقط، لا مع كل رسم (showWhenFree دالة جديدة كل مرة)
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [props.busy]);

  // «حدّث» أو «ابحث الآن» في الإعدادات: يفتح النافذة إن وُجد تحديث، وإلا يبحث الآن (ولو أُطفئ البحث التلقائي)
  useEffect(() => {
    if (props.request <= 0) return;
    if (found.current) show(found.current, true);
    else void runCheckRef.current(true);
  }, [props.request]);

  // تنزيل توقّف بلا تقدّم (انقطع الاتصال): «لاحقًا» تُغلقها ويكمل التنزيل في الخلفية إن عاد
  const [stalled, setStalled] = useState(false);
  const lastProgress = useRef(0);
  useEffect(() => {
    if (phase.step !== "downloading") return;
    const timer = window.setInterval(() => setStalled(performance.now() - lastProgress.current > STALL_MS), 5000);
    return () => {
      window.clearInterval(timer);
      setStalled(false);
    };
  }, [phase.step]);
  const working = phase.step === "downloading" || phase.step === "installing";
  /** يمنع «لاحقًا» فقط؛ «تحديث» يبقى معطّلًا ما دام التنزيل جاريًا ولو توقّف (ضغطة ثانية كانت تبدأ تنزيلًا ثانيًا) */
  const busy = working && !stalled;
  /** «لاحقًا» على تنزيل متوقّف: إن أكمل لا يُثبَّت وحده */
  const dismissed = useRef(false);
  /** نزل بعد «لاحقًا»: تعود النافذة حين يفرغ المستخدم، أو حين تنتهي العمليات */
  const readyLater = (u: Available, path?: string) => {
    found.current = u;
    setPhase({ step: "ready", path });
    if (busyRef.current) shownFor.current = null;
    else showWhenFree(u);
  };

  /** أندرويد: يفتح مثبّت النظام، أو شاشة السماح بالتثبيت أول مرة */
  const openInstaller = async (path: string, auto = false) => {
    try {
      const allow = await invoke<boolean>("install_app_update", { path });
      setPhase({ step: "apk", path, allow, again: allow && !auto });
    } catch (e) {
      logError("installApk")(e);
      setPhase({ step: "failed" });
    }
  };

  // بعد الرجوع من شاشة السماح بالتثبيت نكمل تلقائيًا، مرة واحدة: من رفض السماح لا يُعاد إلى الإعدادات
  // كلما رجع إلى خامة، ويبقى له زر «حدّث»
  useEffect(() => {
    if (phase.step !== "apk" || !phase.allow || !phase.again) return;
    const path = phase.path;
    const onVisible = () => document.visibilityState === "visible" && void openInstaller(path, true);
    document.addEventListener("visibilitychange", onVisible);
    return () => document.removeEventListener("visibilitychange", onVisible);
  }, [phase]);

  const installMobile = async (u: Available) => {
    if (!u.url) return;
    dismissed.current = false;
    lastProgress.current = performance.now();
    setPhase({ step: "downloading", got: 0, total: u.size ?? null });
    // الخلفية ترسل الحجم كل ربع ثانية ولو لم يتغيّر: التقدّم الحقيقي وحده يؤجّل «متوقّف»
    let seen = -1;
    const stop = await listen<number>("app-update-progress", (e) => {
      if (e.payload > seen) {
        seen = e.payload;
        lastProgress.current = performance.now();
      }
      setPhase((p) => (p.step === "downloading" ? { ...p, got: e.payload } : p));
    });
    try {
      const path = await invoke<string>("download_app_update", { url: u.url, version: u.version });
      if (dismissed.current) readyLater(u, path);
      else await openInstaller(path);
    } catch (e) {
      logError("downloadApk")(e);
      setPhase({ step: "failed" });
    } finally {
      stop();
    }
  };
  const close = () => {
    if (busy) return;
    if (working) dismissed.current = true;
    // «لاحقًا» أثناء عملية: تعود النافذة حين تنتهي آخرها، كما تقول
    if (props.busy) shownFor.current = null;
    setUpdate(null);
    // لا يبقى مستمع «الرجوع من شاشة السماح» بعد الإغلاق
    setPhase((p) => (p.step === "apk" ? { ...p, again: false } : p));
  };
  const backdropClose = useBackdropClose(close);

  const install = async () => {
    if (!update || working) return;
    if (phase.step === "ready" && phase.path) return openInstaller(phase.path);
    // الهاتف: ننزّل ملف APK داخل التطبيق، ثم يطلب أندرويد من المستخدم تأكيد تثبيته
    if (!update.native) return installMobile(update);
    const native = update.native;
    try {
      // التنزيل ثم التثبيت منفصلين: من اختار «لاحقًا» والتنزيل متوقّف لا يُثبَّت له شيء وحده حين يعود الاتصال
      if (phase.step !== "ready") {
        dismissed.current = false;
        lastProgress.current = performance.now();
        setPhase({ step: "downloading", got: 0, total: null });
        let got = 0;
        await native.download(
          (e) => {
            lastProgress.current = performance.now();
            if (e.event === "Started") setPhase({ step: "downloading", got: 0, total: e.data.contentLength ?? null });
            else if (e.event === "Progress") {
              got += e.data.chunkLength;
              setPhase((p) => (p.step === "downloading" ? { ...p, got } : p));
            }
          },
          // حدّ أعلى للطلب كله (كان بلا مهلة): اتصال انقطع لا يُبقيه معلّقًا للأبد
          { timeout: 30 * 60_000 },
        );
        if (dismissed.current) return readyLater(update);
      }
      setPhase({ step: "installing" });
      await native.install();
      // على Windows يغلق المثبّت التطبيق بنفسه؛ على الأنظمة الأخرى نعيد تشغيله
      await relaunch();
    } catch (e) {
      logError("appUpdate")(e);
      setPhase({ step: "failed" });
    }
  };

  const openPage = () => {
    openUrl(RELEASES_URL);
    setUpdate(null);
  };

  // Esc = «لاحقًا»، ولها وحدها: لا يصل إلى الاستوديو تحتها فيغلقه أيضًا
  useEffect(() => {
    if (!update) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key !== "Escape") return;
      e.preventDefault();
      e.stopPropagation();
      close();
    };
    window.addEventListener("keydown", onKey, true);
    return () => window.removeEventListener("keydown", onKey, true);
  });

  // دخول وخروج: الخلفية تبهت، والبطاقة تصعد وتكبر قليلًا (وتنزل عند الإغلاق)
  const backdrop = useRef<HTMLDivElement>(null);
  const card = useRef<HTMLDivElement>(null);
  const primary = useRef<HTMLButtonElement>(null);
  const later = useRef<HTMLButtonElement>(null);
  const entered = useRef(false);
  /** ما كان مركَّزًا قبلها: يعود إليه التركيز بعد الإغلاق (كان يضيع إلى أول الصفحة) */
  const opener = useRef<HTMLElement | null>(null);
  useLayoutEffect(() => {
    const b = backdrop.current;
    const c = card.current;
    if (!shown || !b || !c) {
      if (entered.current && opener.current?.isConnected) opener.current.focus({ preventScroll: true });
      entered.current = false;
      return;
    }
    const still = reducedMotion();
    if (!leaving && !entered.current) {
      entered.current = true;
      opener.current = document.activeElement as HTMLElement | null;
      (asked.current ? primary : later).current?.focus();
      if (still) return;
      b.animate([{ opacity: 0 }, { opacity: 1 }], { duration: 260, easing: EASE_OUT });
      c.animate(
        [
          { opacity: 0, transform: "translateY(14px) scale(0.85)" },
          { opacity: 1, transform: "none" },
        ],
        { duration: D_BOUNCE, easing: BOUNCE },
      );
    } else if (leaving && !still) {
      b.animate([{ opacity: 1 }, { opacity: 0 }], { duration: EXIT_MS, easing: EASE_IN, fill: "forwards" });
      c.animate(
        [
          { opacity: 1, transform: "none", easing: ANTICIPATE },
          { opacity: 0, transform: "translateY(8px) scale(0.9)" },
        ],
        {
          duration: EXIT_MS,
          fill: "forwards",
        },
      );
    }
  }, [shown, leaving]);

  if (!shown) return null;

  const pct = phase.step === "downloading" && phase.total ? Math.min(100, Math.round((phase.got / phase.total) * 100)) : null;
  const notes = shown.notes?.trim();

  // في body كباقي النوافذ: فوق الاستوديو (نافذة في body أيضًا) فيحبس التركيز فيها هي لا فيه
  return createPortal(
    <div className="update-backdrop" ref={backdrop} {...backdropClose}>
      <div
        className="update-card motif"
        ref={card}
        role="dialog"
        aria-modal="true"
        aria-labelledby="update-title"
        aria-describedby="update-body"
      >
        <div className="update-head">
          <span className="update-icon" aria-hidden="true">
            <Icon name="download" size={20} />
          </span>
          <div>
            <h2 id="update-title">{t.appUpdateTitle}</h2>
            <p id="update-body" className="muted">
              {t.appUpdateBody(shown.version, shown.current)}
              {!shown.native && <> {t.appUpdateApkHint}</>}
            </p>
          </div>
        </div>

        {/* «حدّث» من الإعدادات يفتحها ولو أثناء عملية: التثبيت يغلق خامة فيوقفها */}
        {props.busy && (phase.step === "ask" || phase.step === "ready") && (
          <div className="alert warn" role="alert">
            <Icon name="alert" size={16} />
            <span>{t.appUpdateJobsRunning}</span>
          </div>
        )}

        {notes && phase.step === "ask" && (
          <div className="update-notes">
            <b>{t.appUpdateNotes}</b>
            {/* ملاحظات الإصدار قد تكون بلغة غير لغة الواجهة: اتجاهها من نصّها */}
            <p dir="auto">{notes}</p>
          </div>
        )}

        {working && (
          <div className="update-progress" role="status">
            <span className="faint">
              {phase.step === "installing" ? t.appUpdateInstalling : t.appUpdateDownloading}
              {pct != null && <bdi className="ltr"> {pct}%</bdi>}
            </span>
            <div className={`progress ${pct == null ? "indeterminate" : ""}`}>
              <div style={{ "--p": pct ?? 0 } as CSSProperties} />
            </div>
          </div>
        )}

        {phase.step === "ready" && (
          <div className="update-progress" role="status">
            <span className="faint">{t.appUpdateReady}</span>
          </div>
        )}

        {phase.step === "apk" && (
          <div className="update-progress" role="status">
            <span className="faint">{phase.allow ? t.appUpdateApkAllow : t.appUpdateApkConfirm}</span>
          </div>
        )}

        {phase.step === "failed" && (
          <div className="alert" role="alert">
            <Icon name="alert" size={16} />
            <span>{t.appUpdateFailed}</span>
          </div>
        )}

        <div className="update-actions">
          <button className="btn btn-ghost" ref={later} onClick={close} disabled={busy}>
            {t.appUpdateLater}
          </button>
          {phase.step === "apk" ? (
            <button className="btn btn-primary" ref={primary} onClick={() => void openInstaller(phase.path)}>
              {t.appUpdateInstall}
            </button>
          ) : phase.step === "failed" ? (
            <button className="btn btn-primary" ref={primary} onClick={openPage}>
              {t.appUpdateOpenPage}
            </button>
          ) : (
            <button className="btn btn-primary" ref={primary} onClick={install} disabled={working}>
              {phase.step === "ready" ? t.appUpdateInstall : t.appUpdateNow}
            </button>
          )}
        </div>
      </div>
    </div>,
    document.body,
  );
}
