import { startDrag } from "@crabnebula/tauri-plugin-drag";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { getCurrentWindow, ProgressBarStatus } from "@tauri-apps/api/window";
import { open } from "@tauri-apps/plugin-dialog";
import { writeText } from "@tauri-apps/plugin-clipboard-manager";
import { isPermissionGranted, sendNotification } from "@tauri-apps/plugin-notification";
import { notifyText } from "./notifyText";
import { lazy, Suspense, useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import {
  api,
  asAppError,
  type AppError,
  type ConvertRequest,
  type DownloadRequest,
  type JobUpdate,
  type Settings,
  type TimelineRequest,
} from "./api";
import { ConvertView, defaultOptions, MEDIA_FILTER, newConvertSession, type SourceFile } from "./components/ConvertView";
import { DownloadView, newDownloadSession, type StartMeta } from "./components/DownloadView";
import type { ReelsProject, ReelsSession, ReelsStart } from "./components/ReelsView";
import { Icon, type IconName } from "./components/Icon";
import { Dialog, useConfirm } from "./components/Dialog";
import type { ErrorFix } from "./components/ErrorBox";
import { isActive, mergeUpdate, overallPercent, type Job } from "./components/JobCard";
import { JobList, type JobActions } from "./components/JobList";
import { Tour, Welcome, type TourStep } from "./components/Tour";
import { UpdateDialog, type UpdateStatus } from "./components/UpdateDialog";
import { extractUrls, formatTimecode } from "./format";
import { dictionaries, errorText, I18n, type Dict, type Lang } from "./i18n";
import { isMixed, resolveDir } from "./layoutDir";
import { Presence, reducedMotion, SlideSwitch, usePresence, useSlidingIndicator } from "./motion";
import { isMobile } from "./platform";
import type { Toast, ToastAction } from "./toast";
import { presetById } from "./presets";
import { logError } from "./log";
import { nextTheme } from "./theme";
import { limiter } from "./limit";
import { announceUpdate } from "./whatsNew";
import { WhatsNewDialog } from "./components/WhatsNewDialog";
import { allCuts, jobKind, packClips, queueTurns, removalCuts, topicsView, wordsOf, type JobKind } from "./jobView";
import { REELS_PACK, editableWords } from "./studio";
import { judgeClips, pruneParts } from "./topics";
import { exportCues, fileStem, keptSource, mergeRanges, savedSummary, shiftEdits, toSrt, type Range } from "./reels";
import { pausesFor, readSavedEdits, saveEdits, textDiff, textFor } from "./savedEdits";
import type { ExportOptions } from "./components/TopicPanel";
import { audioName, optionsFromMeta } from "./downloadPlan";

/** تحليل الملفات المضافة للمحوّل: 4 في كل مرة (U-93) */
const analyzeTurn = limiter(4);

// الدليل (~35KB نصوص) لا يلزم عند الإقلاع: يُحمَّل أول مرة يُفتح تبويبه (FE25)
const GuideView = lazy(() => import("./components/GuideView").then((m) => ({ default: m.GuideView })));
// السجلّ والإعدادات خارج حزمة الإقلاع أيضًا (ميزانية الحجم 600 KB)، وتُحمَّل مسبقًا بعد الإقلاع بقليل
const HistoryView = lazy(() => import("./components/HistoryView").then((m) => ({ default: m.HistoryView })));
const SettingsView = lazy(() => import("./components/SettingsView").then((m) => ({ default: m.SettingsView })));
// الريلز تُحمَّل حين يُفتح تبويبها: لا تثقل الإقلاع
const ReelsView = lazy(() => import("./components/ReelsView").then((m) => ({ default: m.ReelsView })));

type Tab = "download" | "reels" | "convert" | "history" | "settings" | "guide";
/** تبويب كل قسم من العمليات */
const KIND_TAB: Record<JobKind, Tab> = { download: "download", reels: "reels", convert: "convert" };
/** قسم العملية في هذا الجهاز: الهاتف بلا قسم ريلز، فتحليل المواضيع فيه يبقى في التحويل */
const kindOf = (j: Job): JobKind => {
  const k = jobKind(j);
  return isMobile && k === "reels" ? "convert" : k;
};

/** آخر ضغطة مفتاح: الاستوديو لا يُفتح وحده في وسط الكتابة */
let lastKeyAt = -Infinity;
window.addEventListener("keydown", () => (lastKeyAt = performance.now()), true);

/** R3-U40: ما لم يكتمل عند الإغلاق (بطاقات وملفات المحوّل) */
const UNFINISHED_KEY = "khama-unfinished";
function readUnfinished(): { jobs: Job[]; files: string[] } {
  try {
    const v = JSON.parse(localStorage.getItem(UNFINISHED_KEY) || "null");
    // بطاقة ناقصة (نسخة أقدم أو ملف تالف) كانت تُسقط الواجهة عند كل تشغيل، وإعادة التحميل تقرأ الشيء نفسه
    const ok = (j: Partial<Job> | null) => !!j && typeof j.type === "string" && typeof j.title === "string" && typeof j.meta === "string";
    return {
      jobs: Array.isArray(v?.jobs) ? v.jobs.filter(ok) : [],
      files: Array.isArray(v?.files) ? v.files.filter((f: unknown) => typeof f === "string") : [],
    };
  } catch {
    return { jobs: [], files: [] };
  }
}

/** R3-V3: الثيم واللغة والاتجاه المطبَّقة الآن، لبداية التشغيل القادم قبل React (public/boot.js) */
function saveBoot() {
  const r = document.documentElement;
  try {
    localStorage.setItem(
      "khama-boot",
      JSON.stringify({ lang: r.lang, dir: r.dir, theme: r.getAttribute("data-theme"), mixed: r.hasAttribute("data-mixed-dir") }),
    );
  } catch {
    /* التخزين معطّل: يبقى الإقلاع على القيم الافتراضية في index.html */
  }
}

/**
 * ثيم النظام كما رأيناه آخر مرة وخامة لا تفرض ثيمها. مع ثيم صريح تفرضه setTheme على النافذة والـ WebView،
 * فيقرأ prefers-color-scheme الثيم المفروض لا ثيم النظام؛ زر الشريط يحتاج الحقيقي ليعرف متى يرجع إلى «حسب النظام»
 */
let osLight = window.matchMedia("(prefers-color-scheme: light)").matches;

/** يطبّق الثيم ويعيد الثيم الفعلي. "system" يتبع إعداد النظام ويتغيّر معه */
function useTheme(theme: Settings["theme"] | undefined, loaded: boolean): "dark" | "light" {
  const media = useMemo(() => window.matchMedia("(prefers-color-scheme: light)"), []);
  const [systemLight, setSystemLight] = useState(media.matches);
  const following = theme === "system" || !theme;
  const followingRef = useRef(following);
  useEffect(() => {
    followingRef.current = following;
  }, [following]);
  useEffect(() => {
    const onChange = () => {
      setSystemLight(media.matches);
      if (followingRef.current) osLight = media.matches;
    };
    media.addEventListener("change", onChange);
    return () => media.removeEventListener("change", onChange);
  }, [media]);
  const resolved = theme === "system" || !theme ? (systemLight ? "light" : "dark") : theme;
  // تبديل الثيم: دائرة تكبر من مكان الضغط وتكشف الثيم الجديد (bubbly.css).
  // الثيمان لقطتان كاملتان، فلا تظهر ألوان نصفها قديم كما في التلاشي (D-79)
  const lastPress = useRef<{ x: number; y: number; at: number } | null>(null);
  useEffect(() => {
    const onDown = (e: PointerEvent) => (lastPress.current = { x: e.clientX, y: e.clientY, at: performance.now() });
    window.addEventListener("pointerdown", onDown, true);
    return () => window.removeEventListener("pointerdown", onDown, true);
  }, []);
  const switching = useRef(0);
  // R3-V16: شريط عنوان Windows وmacOS يتبع ثيم خامة لا ثيم النظام. «حسب النظام» = null لا الثيم الحالي:
  // ثيم صريح يوقف متابعة النظام (tao) ويثبّت prefers-color-scheme، فكان «حسب النظام» يتجمّد على أول قيمة
  const windowTheme = following ? null : resolved;
  useEffect(() => {
    if (!loaded || isMobile) return;
    try {
      getCurrentWindow()
        .setTheme(windowTheme)
        .catch(() => {});
    } catch {
      /* خارج Tauri (معاينة المتصفح) */
    }
  }, [windowTheme, loaded]);
  const firstApply = useRef(true);
  useEffect(() => {
    // R3-V3: قبل قراءة الإعدادات يبقى ثيم boot.js (آخر ثيم)، وأول تطبيق بعدها فوري بلا انتقال
    if (!loaded) return;
    const root = document.documentElement;
    const apply = () => {
      root.setAttribute("data-theme", resolved);
      saveBoot();
    };
    const from = root.getAttribute("data-theme");
    const first = firstApply.current;
    firstApply.current = false;
    // يحسب المتصفح الألوان الجديدة الآن والانتقالات مطفأة (data-theme-switch في bubbly.css)، وإلا تتلاشى
    // كل عنصر وحده حين تعود فتظهر ألوان مخلوطة (وجدتها جلسة skill «smooth-theme-switch»)
    const commit = () => void getComputedStyle(root).color;
    // الإقلاع بالثيم نفسه (boot.js طبّقه): لا شيء يتغيّر، وإطفاء الانتقالات يعيد حساب أنماط الصفحة كلها
    if (first && from === resolved) return saveBoot();
    if (first || !from || from === resolved || reducedMotion() || !document.startViewTransition) {
      // بلا دائرة: تبديل نظيف في إطار واحد، ويلغي تنظيف انتقال سابق لم ينته
      ++switching.current;
      root.dataset.themeSwitch = "";
      apply();
      commit();
      delete root.dataset.themeSwitch;
      return;
    }
    // من مكان آخر ضغطة إن كانت للتوّ، وإلا من وسط الشاشة (اختصار، أو تغيّر ثيم النظام)
    const p = lastPress.current;
    const recent = p && performance.now() - p.at < 1500;
    const x = recent ? p.x : window.innerWidth / 2;
    const y = recent ? p.y : window.innerHeight / 2;
    const r = Math.hypot(Math.max(x, window.innerWidth - x), Math.max(y, window.innerHeight - y));
    root.style.setProperty("--theme-x", `${x}px`);
    root.style.setProperty("--theme-y", `${y}px`);
    root.style.setProperty("--theme-r", `${Math.ceil(r)}px`);
    root.dataset.themeSwitch = "";
    const id = ++switching.current;
    // إن تُخطّي الانتقال (النافذة مخفية مثلًا) يُطبَّق الثيم فورًا، ولا نريد خطأً في السجل
    const vt = document.startViewTransition(apply);
    vt.ready.catch(() => {});
    vt.finished
      .catch(() => {})
      .then(() => {
        if (switching.current !== id) return;
        // انتقال تُخطّي (نافذة مخفية، أو ضغطة أحدث) قد لا يكون رسم الثيم الجديد بعد
        commit();
        delete root.dataset.themeSwitch;
      });
  }, [resolved, loaded]);
  return resolved;
}

function downloadMeta(t: Dict, r: DownloadRequest): string {
  if (r.private) return `${t.privateLabel} · ${downloadMeta(t, { ...r, private: false })}`;
  if (r.original) return t.driveFile;
  if (r.kind === "audio") return audioName(t, r.audioFormat);
  return `${r.videoFormat.toUpperCase()} · ${r.quality === "best" ? t.best : r.quality === "2160" ? "4K" : r.quality + "p"}`;
}

function activeProjectName(s: Settings | null): string | null {
  return s?.projects.find((p) => p.id === s.activeProject)?.name ?? null;
}

const MEDIA_EXT = new Set(MEDIA_FILTER.extensions);
const isMedia = (p: string) => MEDIA_EXT.has(p.split(".").pop()?.toLowerCase() ?? "");
const baseName = (p: string) => p.split(/[\\/]/).pop() ?? p;

/** صورة صغيرة تتبع المؤشر أثناء سحب ملف إلى برنامج آخر: الصورة المصغّرة للفيديو إن وُجدت (D-69)، وإلا الشعار */
const dragIcons = new Map<string, Promise<string>>();
const BLANK_PNG = "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNkYAAAAAYAAjCB0C8AAAAASUVORK5CYII=";
function getDragIcon(thumb?: string | null): Promise<string> {
  const src = thumb || "/logo.png";
  let icon = dragIcons.get(src);
  if (!icon) {
    icon = new Promise((resolve) => {
      const img = new Image();
      img.crossOrigin = "anonymous";
      img.onload = () => {
        try {
          const c = document.createElement("canvas");
          // مصغّرة 16:9 أو مربع للشعار
          c.width = thumb ? 112 : 64;
          c.height = 64;
          c.getContext("2d")!.drawImage(img, 0, 0, c.width, c.height);
          resolve(c.toDataURL("image/png"));
        } catch {
          // صورة من موقع لا يسمح بقراءتها: نعود للشعار
          resolve(thumb ? getDragIcon() : BLANK_PNG);
        }
      };
      img.onerror = () => resolve(thumb ? getDragIcon() : BLANK_PNG);
      img.src = src;
    });
    dragIcons.set(src, icon);
  }
  return icon;
}

/** اسم الموقع كما يراه المتصفح: punycode لنطاق بحروف تشبه اللاتينية، فلا يُخدع به أحد */
function linkSite(url: string): string {
  try {
    return new URL(url).hostname.replace(/^www\./, "");
  } catch {
    return url;
  }
}

/** إشعار من النظام (يطلب الإذن مرة واحدة) */
async function notify(title: string, body: string) {
  try {
    // الإذن يُطلب عند تفعيل «الإشعارات» في الإعدادات، لا فجأة بعد أول تنزيل (T-75)
    if (await isPermissionGranted()) sendNotification({ title, body: notifyText(body) });
  } catch {
    // الإشعارات ليست أساسية
  }
}

/** ما يكتبه Rust في السجلّ عند انتهاء التنزيل (T-19) */
function withHistory(request: DownloadRequest, base: { title: string; meta: string; thumbnail?: string | null }): DownloadRequest {
  return { ...request, history: { title: base.title, meta: base.meta, thumbnail: base.thumbnail ?? null } };
}

/** نقرة مزدوجة على زر تصدير كانت تبدأ كل المقاطع مرتين: الطلب نفسه خلال ثانية ونصف يُتجاهل */
function firstClick(recent: Map<string, number>, key: string): boolean {
  const now = Date.now();
  for (const [k, at] of recent) if (now - at >= 1500) recent.delete(k);
  if (recent.has(key)) return false;
  recent.set(key, now);
  return true;
}

export default function App() {
  const [settings, setSettings] = useState<Settings | null>(null);
  // فشل قراءة الإعدادات عند الفتح: نعرض السبب بدل شاشة فارغة
  const [bootError, setBootError] = useState<AppError | null>(null);
  const [defaultDir, setDefaultDir] = useState("");
  const [tab, setTab] = useState<Tab>("download");
  const tabNowRef = useRef<Tab>("download");
  const [jobs, setJobs] = useState<Job[]>([]);
  const [files, setFiles] = useState<SourceFile[]>([]);
  const filesRef = useRef<SourceFile[]>([]);
  const analyzed = useRef(new Map<string, Partial<SourceFile>>());
  const [hw, setHw] = useState<string[] | null>(null);
  const [dragging, setDragging] = useState(false);
  const [toastMsg, setToastMsg] = useState<{ msg: string; action?: ToastAction } | null>(null);
  const [clipUrl, setClipUrl] = useState<string | null>(null);
  const [inject, setInject] = useState<{ url: string; n: number } | null>(null);
  const [settingsSection, setSettingsSection] = useState<{ id: string; n: number } | null>(null);
  const [historyVersion, setHistoryVersion] = useState(0);
  const [compact, setCompact] = useState(false);
  // إغلاق النافذة وفيها عمليات جارية (U-27، U-44)
  const [closeAsk, setCloseAsk] = useState(false);
  const [shortcuts, setShortcuts] = useState(false);
  // تحديث خامة متاح: شارة على «الإعدادات» بدل نافذة عند الإقلاع (U-31، U-32)
  const [updateVersion, setUpdateVersion] = useState<string | null>(null);
  const [updateRequest, setUpdateRequest] = useState(0);
  const [updateStatus, setUpdateStatus] = useState<UpdateStatus>("idle");
  const [touring, setTouring] = useState(false);
  const jobsRef = useRef<Job[]>([]);
  const settingsRef = useRef<Settings | null>(null);
  /** الإعدادات الحالية لـ«تراجع» يأتي بعد مغادرة الإعدادات (الشاشة تُزال، فنسختها قديمة) */
  const liveSettings = useCallback(() => settingsRef.current, []);
  // التنزيلات المجدولة: بطاقات بـ id سالب (محلي)، تُحفظ في scheduled.json
  const nextLocalId = useRef(-1);
  // حالة شاشة التنزيل التي تبقى بين التبويبات (الرابط والمعاينة)
  const [downloadSession] = useState(newDownloadSession);
  const [convertSession] = useState(newConvertSession);
  const [reelsSession] = useState<ReelsSession>(() => ({ text: "", file: null, range: null, lastInject: 0 }));
  // رابط أو ملف يُرسَل لقسم الريلز (زر «مقاطع ريلز» في التنزيل، أو ملف أُفلت على القسم)
  const [reelsInject, setReelsInject] = useState<{
    source: string;
    title?: string;
    thumbnail?: string | null;
    range?: Range | null;
    n: number;
  } | null>(null);
  // قائمة العمليات المشتركة: ما يُعرض منها في كل تبويب (قسمه افتراضيًا، أو الكل)
  const [listKind, setListKind] = useState<Partial<Record<Tab, JobKind | "all">>>({});
  // آخر تحليل بدأ من شاشة الريلز: يظهر فوقها بتقدّمه، ويُفتح استوديوه حين ينتهي
  const [reelsProjectId, setReelsProjectId] = useState<number | null>(null);
  const reelsProjectRef = useRef<number | null>(null);
  reelsProjectRef.current = reelsProjectId;
  /** يفتح استوديو مهمة تحليل: بطاقتها تُعرض في قائمة الريلز، والاستوديو نافذة فوق كل شيء */
  const openStudioFor = useCallback((id: number) => {
    setListKind((k) => ({ ...k, reels: undefined }));
    setJobs((prev) => prev.map((j) => (j.id === id && j.topics?.length ? { ...j, studioAsk: Date.now() } : j)));
  }, []);
  const [scheduledLoaded, setScheduledLoaded] = useState(false);

  const lang = settings?.language ?? "en";
  const i18n = useMemo(() => ({ lang, t: dictionaries[lang] }), [lang]);
  const { t } = i18n;
  const tRef = useRef(t);
  const [confirmNode, confirm] = useConfirm();
  // رابط khama:// ينتظر الموافقة. الأحدث يحلّ محل الأقدم، والرابط يبقى أثناء حركة الإغلاق
  const [linkAsk, setLinkAsk] = useState({ url: "", show: false });
  const closeLinkAsk = () => setLinkAsk((l) => ({ ...l, show: false }));

  const resolvedTheme = useTheme(settings?.theme, settings != null);
  const [toastShown, toastLeaving] = usePresence(toastMsg, 260);
  const tabsRef = useRef<HTMLElement>(null);
  const tabPill = useSlidingIndicator(tabsRef, '.tab[aria-current="page"]', `${tab}|${lang}|${compact}`);

  // تغيير اللغة يغيّر النصوص فقط، واتجاه التخطيط إعداد مستقل (layoutDir): من اليمين لليسار افتراضيًا،
  // أو من اليسار لليمين، أو حسب اللغة. إن خالف النصُّ التخطيطَ يُرتَّب كل نص داخل مكانه حسب لغته (bubbly.css)
  const layoutDir = settings?.layoutDir;
  const loaded = settings != null;
  // آخر اتجاه طُلب: انتقال سابق لم يكتمل يطبّق الأحدث لا ما طُلب وقتها
  const wantDir = useRef<{ lang: Lang; layout?: string; dir?: string; loaded?: boolean }>({ lang });
  useEffect(() => {
    const root = document.documentElement;
    const dir = resolveDir(layoutDir, lang);
    const prev = wantDir.current;
    wantDir.current = { lang, layout: layoutDir, dir, loaded };
    const apply = () => {
      const w = wantDir.current;
      root.lang = w.lang;
      root.dir = w.dir!;
      const mixed = isMixed(w.layout, w.lang);
      if (mixed) root.dataset.mixedDir = "";
      else delete root.dataset.mixedDir;
      saveBoot();
    };
    // R3-V3: قبل قراءة الإعدادات يبقى اتجاه boot.js ولغته
    if (!loaded) return;
    // انقلاب التخطيط بيد المستخدم: تلاشٍ قصير بين الصورتين بدل قفزة، بلا دوران.
    // أول تطبيق بعد قراءة الإعدادات فوري (لا انتقال عند فتح البرنامج)
    if (!prev.loaded || prev.dir === dir || reducedMotion() || !document.startViewTransition) return apply();
    root.dataset.dirSwitch = "";
    const vt = document.startViewTransition(apply);
    vt.ready.catch(() => {});
    vt.finished.catch(() => {}).then(() => delete root.dataset.dirSwitch);
  }, [lang, layoutDir, loaded, t]);

  useEffect(() => {
    api
      .getSettings()
      // أول تشغيل بالإنجليزية دائمًا (الافتراضي في settings.rs)، واللغة التي يختارها المستخدم تُحفظ فورًا وتبقى
      .then(setSettings)
      .catch((e) => setBootError(asAppError(e)));
    api
      .defaultOutputDir()
      .then((d) => setDefaultDir(d ?? ""))
      .catch(logError("defaultOutputDir"));
  }, []);

  // مشفّرات كرت الشاشة: نفحصها عند أول فتح للمحوّل (تأخذ ثوانٍ)
  useEffect(() => {
    if (tab === "convert" && hw == null)
      api
        .hwEncoders()
        .then(setHw)
        .catch(() => setHw([]));
  }, [tab, hw]);

  const dragTip = useRef(() => {});
  // R3-U38: دفعة من 40 ملفًا إشعار ملخّص واحد في آخرها («جاهزة: 12 · فشلت: 1») لا 40 إشعارًا
  const finishedIds = useRef(new Set<number>());
  const pendingNote = useRef({ done: 0, failed: 0, last: "", title: "", timer: 0, ended: new Set<number>() });
  /** عند انتهاء عملية: إشعار (إن كانت النافذة في الخلفية) + إضافتها للسجلّ */
  const onFinished = useCallback((job: Job, u: JobUpdate) => {
    const tt = tRef.current;
    const s = settingsRef.current;
    // الإشعار يبقى في مركز إشعارات النظام: تنزيل خاص بلا عنوانه
    const name = job.request?.private ? tt.privateDownload : u.file ? baseName(u.file) : job.title;
    // لا يراها إن كانت النافذة في الخلفية، أو كان في تبويب آخر لا تظهر فيه بطاقتها (U-86)
    const cardShown = tabNowRef.current === KIND_TAB[kindOf(job)];
    const p = pendingNote.current;
    // jobsRef يتحدّث بعد الرسم: عمليتان تنتهيان في اللحظة نفسها لا ترى إحداهما الأخرى منتهية
    p.ended.add(job.id);
    if (s?.notify && (document.hidden || !document.hasFocus() || !cardShown)) {
      p.title = u.state === "error" ? tt.notifyFailed : job.type === "convert" ? tt.notifyConvertDone : tt.notifyDone;
      p.last = name;
      if (u.state === "error") p.failed++;
      else p.done++;
    }
    window.clearTimeout(p.timer);
    if (p.done + p.failed > 0) {
      // ننتظر لحظة تجمع ما ينتهي معًا؛ وإن بقيت عمليات تعمل ننتظر آخرها (أو دقيقة بلا جديد: أُلغيت مثلًا)
      const othersActive = jobsRef.current.some((j) => !p.ended.has(j.id) && isActive(j));
      p.timer = window.setTimeout(
        () => {
          const { done, failed, last, title } = pendingNote.current;
          pendingNote.current = { done: 0, failed: 0, last: "", title: "", timer: 0, ended: new Set() };
          if (done + failed === 1) notify(title, last);
          else notify(tRef.current.notifyBatchTitle, tRef.current.notifyBatch(done, failed));
        },
        othersActive ? 60_000 : 1200,
      );
    }
    // عنصر السجلّ كتبه Rust قبل إرسال "done" (T-19)؛ نعيد قراءة السجلّ فقط
    if (u.state === "done") setHistoryVersion((v) => v + 1);
    // تحليل بدأ من شاشة الريلز وهي المفتوحة: يُفتح الاستوديو وحده بعد أن تصل المواضيع إلى البطاقة
    // (والنافذة في الخلفية: يجده المستخدم مفتوحًا حين يرجع)
    if (u.state === "done" && job.id === reelsProjectRef.current && tabNowRef.current === "reels") {
      // لا فوق استوديو مفتوح لمشروع آخر (يستمع كلاهما للمسافة وEsc) ولا فوق نافذة حوار، ولا والمستخدم يكتب:
      // يأخذ الاستوديو التركيز فتصير الحروف أوامر («o» تضع نهاية المقطع). يبقى زر «افتح الاستوديو»
      window.setTimeout(() => {
        // يكتب الآن: حقل كتابة مركَّز وضغطة مفتاح للتوّ (شاشة الريلز تضع المؤشر في حقل الرابط بعد البدء)
        const typing =
          performance.now() - lastKeyAt < 1500 &&
          (document.activeElement as HTMLElement | null)?.closest(
            "input:not([type=checkbox]):not([type=radio]), textarea, select, [contenteditable='true']",
          );
        if (document.body.classList.contains("studio-open") || document.querySelector('[aria-modal="true"]') || typing) return;
        openStudioFor(job.id);
      }, 400);
    }
    // أول ملف مكتمل: نلفت النظر لسحب البطاقة إلى برنامج المونتاج، مرة واحدة فقط (U-38)
    if (u.state === "done" && u.file && !isMobile) {
      try {
        if (!localStorage.getItem("khama.dragTip")) {
          localStorage.setItem("khama.dragTip", "1");
          dragTip.current();
        }
      } catch {
        // بلا تخزين: لا تلميح، ولا شيء ينكسر
      }
    }
  }, []);

  /** ما يُفعل بملف تنزيل حين يكتمل (رقم التنزيل ← الدالة) */
  // الخطوة التالية بعد اكتمال عملية، برقم العملية التي اكتملت (قد يكون رقم «إعادة المحاولة» لا الأول)
  /** طلبات بدأت للتو (تصدير، تقسيم، حذف الفراغات): انظر firstClick */
  const recentStarts = useRef(new Map<string, number>());
  const afterDownload = useRef(new Map<number, (file: string, id: number) => void>());

  // نستمع لأحداث التقدّم القادمة من Rust.
  // التقدّم وحده يُجمَع ويُطبَّق مرة كل 150 ms (كل مهمة ترسل 4-5 تحديثات في الثانية، وكل تحديث كان يعيد رسم App كله)،
  // وتغيّر الحالة (بدأ، اكتمل، فشل، أُلغي) يُطبَّق فورًا مع ما قبله بترتيبه
  useEffect(() => {
    let pending: JobUpdate[] = [];
    let timer = 0;
    const flush = () => {
      clearTimeout(timer);
      timer = 0;
      const us = pending;
      pending = [];
      if (!us.length) return;
      const byId = new Map<number, JobUpdate[]>();
      for (const u of us) byId.set(u.id, [...(byId.get(u.id) ?? []), u]);
      // مواضيع وصلت: تعديلات الوقفات والنص المحفوظة لهذا الملف من تشغيل سابق ترجع
      const saved = us.some((u) => u.topics) ? readSavedEdits() : null;
      setJobs((prev) => {
        let hit = false;
        const next = prev.map((j) => {
          const list = byId.get(j.id);
          if (!list) return j;
          hit = true;
          const out = list.reduce((acc, u) => mergeUpdate(acc, u), j);
          const file = out.convert?.inputs[0];
          if (!saved || j.topics || !out.topics || !file || !saved[file]) return out;
          const silenceEdits = out.silenceEdits ?? (out.markers?.length ? pausesFor(saved, file, out.markers) : undefined);
          const editedWords = out.editedWords ?? textFor(saved, file, editableWords(out.cues, out.words));
          return silenceEdits || editedWords ? { ...out, silenceEdits, editedWords } : out;
        });
        return hit ? next : prev;
      });
    };
    const unlisten = api.onJobUpdate((u) => {
      const job = jobsRef.current.find((j) => j.id === u.id);
      // تحديثا «done» متتاليان قبل الرسم التالي يريان الحالة القديمة نفسها: مرة واحدة لكل عملية
      if (job && (u.state === "done" || u.state === "error") && job.state !== u.state && !finishedIds.current.has(u.id)) {
        finishedIds.current.add(u.id);
        onFinished(job, u);
      }
      // تصدير من تحليل رابط: ينتظر تنزيل المدى المطلوب، ثم يقص الملف المنزَّل
      // بعد فشل أو إلغاء تبقى الخطوة التالية محفوظة: «إعادة المحاولة» تنقلها إلى الرقم الجديد (القص والترجمة
      // والتسمية). كانت تُحذف عند الإلغاء، فإعادة مهمة ملغاة تنزّل المدى الخام فقط
      const then = afterDownload.current.get(u.id);
      if (then && u.state === "done") {
        afterDownload.current.delete(u.id);
        if (u.file) then(u.file, u.id);
      }
      // البطاقة تُضاف قبل أن يبدأ Rust (newJobId)، فلا تحديث يسبقها (T-18)
      pending.push(u);
      // الحالة قبل هذا التحديث: آخر ما ينتظر في الدفعة، وإلا ما رُسم
      let before = job?.state ?? null;
      for (let k = pending.length - 2; k >= 0; k--)
        if (pending[k].id === u.id) {
          before = pending[k].state;
          break;
        }
      if (u.state !== before) flush();
      else if (!timer) timer = window.setTimeout(flush, 150);
    });
    return () => {
      flush();
      unlisten.then((f) => f());
    };
  }, [onFinished]);

  useEffect(() => {
    if (isMobile) return;
    const un = api.onCloseRequested(() => setCloseAsk(true));
    // رابط khama:// فتح التطبيق، أو وصل والتطبيق مفتوح: يُعرض موقعه ثم يوضع في حقل الرابط (T-101)
    // ولا يُقرأ قبل موافقة المستخدم: أي صفحة ويب تستطيع فتح khama:// وحدها، والمعاينة تتصل بالموقع
    const toDownload = (url: string) => setLinkAsk({ url, show: true });
    api
      .takeDeepLink()
      .then((u) => u && toDownload(u))
      .catch(logError("takeDeepLink"));
    // وصل الرابط بالحدث: نأخذه من Rust أيضًا، وإلا عاد رابط قديم عند إعادة تحميل الواجهة
    const un2 = api.onDeepLink((url) => {
      toDownload(url);
      api.takeDeepLink().catch(logError("takeDeepLink"));
    });
    return () => {
      un.then((f) => f());
      un2.then((f) => f());
    };
  }, []);

  // مراقبة الحافظة (Rust): رابط منسوخ جديد يظهر كاقتراح في شاشة التنزيل
  useEffect(() => {
    const un = api.onClipboardUrl((url) => setClipUrl(url));
    return () => {
      un.then((f) => f());
    };
  }, []);

  // حفظ الإعدادات: خارج دالة setState (React قد يستدعيها مرتين)، وحفظ واحد في كل لحظة حتى لا يكتب
  // حفظٌ قديم فوق أحدث منه. التعديلات التي تصل أثناء الحفظ تُجمع في حفظ واحد بآخر قيمة (T-88)،
  // فعدة نقرات سريعة لا تكتب الملف عدة مرات، ولا تأخير على أول تعديل (Rust يقرأ الإعدادات عند بدء أي تنزيل).
  const saving = useRef(false);
  const queuedSave = useRef<Settings | null>(null);
  const saveFailed = useRef<(e: unknown) => void>(() => {});
  // «تم الحفظ» مرة كل 10 ثوانٍ على الأكثر، وفي تبويب الإعدادات فقط (U-57)
  const saveOk = useRef(() => {});
  const lastSavedNote = useRef(0);
  const flushSave = useCallback(async () => {
    if (saving.current) return;
    saving.current = true;
    try {
      while (queuedSave.current) {
        const next = queuedSave.current;
        queuedSave.current = null;
        try {
          await api.saveSettings(next);
          if (!queuedSave.current) saveOk.current();
        } catch (e) {
          saveFailed.current(e);
        }
      }
    } finally {
      saving.current = false;
    }
  }, []);
  const update = useCallback(
    (patch: Partial<Settings>) => {
      const prev = settingsRef.current;
      if (!prev) return;
      const next = { ...prev, ...patch };
      settingsRef.current = next;
      setSettings(next);
      queuedSave.current = next;
      void flushSave();
    },
    [flushSave],
  );

  // مؤقّت واحد للتنبيه: رسالة جديدة (أو نفس الرسالة مرة ثانية) تبدأ مدتها من جديد
  const toastTimer = useRef<number | undefined>(undefined);
  // إشعار بـ«تراجع» لا يمحوه إشعار عادي قبل مهلته (R2-6): العادي ينتظر ثم يظهر بعده
  const toastNow = useRef<{ msg: string; action?: ToastAction } | null>(null);
  const toastNext = useRef<{ msg: string; action?: ToastAction } | null>(null);
  const endToast = useCallback(() => {
    const next = toastNext.current;
    toastNext.current = null;
    toastNow.current = next;
    setToastMsg(next);
  }, []);
  const armToast = useCallback(() => {
    window.clearTimeout(toastTimer.current);
    const m = toastNow.current;
    if (m) toastTimer.current = window.setTimeout(endToast, m.action?.ms ?? 4000);
  }, [endToast]);
  useEffect(() => {
    armToast();
    return () => window.clearTimeout(toastTimer.current);
  }, [toastMsg, armToast]);
  /** المؤشر أو التركيز على التنبيه يوقف عدّه، ومغادرته تعيده بمهلة كاملة (UX12) */
  const holdToast = () => window.clearTimeout(toastTimer.current);
  const resumeToast = armToast;
  const toast: Toast = useCallback((msg, action) => {
    if (toastNow.current?.action?.ms && !action) {
      toastNext.current = { msg };
      return;
    }
    toastNext.current = null;
    toastNow.current = { msg, action };
    setToastMsg({ msg, action });
  }, []);
  // الملف نُقل أو حُذف (يحدث كثيرًا: الممنتج ينقل الملفات لمجلد المشروع): رسالة بدل نقرة بلا أثر
  const fileFailed = (e: unknown) => toast(errorText(t, asAppError(e)));
  // UXP-16: خطوة تبدأ بعد أخرى (تحويل بعد الذكاء الاصطناعي، تصدير المقاطع، القص هنا، حذف الصمت، تحليل المواضيع)
  // كان رفضُ بدئها يُكتب في السجل وحده: البطاقة تومض وتختفي، أو لا يحدث شيء
  const startFailed = (e: unknown) => toast(errorText(tRef.current, asAppError(e)));
  // تحميل الدليل مسبقًا بعد الإقلاع بقليل: فتحه لاحقًا فوري بلا فراغ
  useEffect(() => {
    const id = window.setTimeout(() => {
      void import("./components/HistoryView");
      void import("./components/SettingsView");
      void import("./components/GuideView");
      if (!isMobile) void import("./components/ReelsView");
    }, 1500);
    return () => window.clearTimeout(id);
  }, []);

  // «ما الجديد» بعد التحديث، بلغة المستخدم: ننتظر الإعدادات (U-59)
  const announced = useRef(false);
  const [whatsNew, setWhatsNew] = useState<{ from: string; to: string } | null>(null);
  useEffect(() => {
    if (!settings || announced.current) return;
    announced.current = true;
    void announceUpdate(t, toast, (from, to) => setWhatsNew({ from, to }));
  }, [settings, t, toast]);
  // أحدث القيم للمستمعين والمؤقّتات، تُحدَّث بعد الرسم لا أثناءه
  useLayoutEffect(() => {
    jobsRef.current = jobs;
    filesRef.current = files;
    settingsRef.current = settings;
    tRef.current = t;
    tabNowRef.current = tab;
    saveFailed.current = () => toast(t.settingsSaveFailed);

    dragTip.current = () => toast(t.dragTip, { label: t.gotIt, run: () => {}, ms: 9000 });
    saveOk.current = () => {
      if (tab !== "settings" || Date.now() - lastSavedNote.current < 10_000) return;
      lastSavedNote.current = Date.now();
      toast(t.settingsSaved);
    };
  });

  /** مجلد حفظ جديد، ويُضاف لأعلى قائمة «مجلدات استخدمتها مؤخرًا» */
  const pickDir = useCallback(
    (dir: string) => {
      const prev = settingsRef.current;
      const old = prev?.outputDir || defaultDir;
      const recent = [dir, old, ...(prev?.recentDirs ?? [])].filter((d, i, a) => d && a.indexOf(d) === i).slice(0, 6);
      update({ outputDir: dir, recentDirs: recent });
    },
    [update, defaultDir],
  );

  const chooseDir = useCallback(async () => {
    const dir = await open({ directory: true, defaultPath: settings?.outputDir ?? defaultDir }).catch(logError("chooseDir"));
    if (typeof dir === "string") pickDir(dir);
  }, [settings?.outputDir, defaultDir, pickDir]);

  /** remember: Rust يحفظ البطاقة لإعادة التحميل، ولا يقبلها إلا لرقم بدأ فعلًا (claim) */
  const addJob = useCallback((id: number, job: Omit<Job, "id" | "state">, remember = true) => {
    if (remember) api.rememberJob(id, job).catch(logError("rememberJob"));
    setJobs((prev) => [{ id, state: "starting", ...job } as Job, ...prev]);
  }, []);

  /** يحجز رقمًا، يضيف البطاقة، ثم يبدأ العملية به. إن رفضها Rust تُزال البطاقة ويُرمى الخطأ */
  const launch = useCallback(
    async (job: Omit<Job, "id" | "state">, start: (id: number) => Promise<number>) => {
      const id = await api.newJobId();
      addJob(id, job, false);
      try {
        await start(id);
      } catch (e) {
        setJobs((prev) => prev.filter((j) => j.id !== id));
        throw e;
      }
      // بعد البدء لا قبله: قبل start لم يحجز Rust الرقم فكان يتجاهل البطاقة، فلا تعود العملية الجارية
      // بعد إعادة التحميل وتظهر «توقفت حين أُغلقت خامة» وهي ما زالت تعمل (T-17)
      api.rememberJob(id, job).catch(logError("rememberJob"));
      return id;
    },
    [addJob],
  );

  const startDownload = useCallback(
    async (request: DownloadRequest, meta: StartMeta, at?: number) => {
      const base = {
        type: "download" as const,
        request,
        title: meta.title,
        thumbnail: meta.thumbnail,
        // المشروع النشط يظهر على البطاقة وفي السجلّ (U-83)
        meta: [downloadMeta(tRef.current, request), activeProjectName(settingsRef.current)].filter(Boolean).join(" · "),
        lastError: meta.lastError,
        section: meta.section,
      };
      if (at && at > Date.now()) {
        // مجدول: بطاقة تنتظر؛ يبدؤها فاحص المواعيد أدناه في وقتها
        const localId = nextLocalId.current--;
        setJobs((prev) => [{ id: localId, state: "scheduled", at, ...base } as Job, ...prev]);
        return;
      }
      const id = await launch(base, (id) => api.startDownload(withHistory(request, base), id));
      // R3-U19: البطاقة الجديدة تحت حافة النافذة غالبًا: نمرّر إليها بقدر ما يلزم لتظهر
      setTimeout(() => {
        document
          .querySelector(`[data-job-id="${id}"]`)
          ?.scrollIntoView({ block: "nearest", behavior: reducedMotion() ? "auto" : "smooth" });
      }, 120);
      return id;
    },
    [launch],
  );

  // التقدّم الكلي في عنوان النافذة وعلى أيقونة شريط المهام، واسم التبويب في العنوان (R2-31، R2-85):
  // يُرى من Alt+Tab ومن شريط المهام والنافذة مصغّرة أو خلف غيرها
  const titlePercent = useMemo(() => {
    const live = jobs.filter(isActive);
    if (!live.length) return null;
    return Math.round(live.reduce((sum, j) => sum + (overallPercent(j) ?? 0), 0) / live.length);
  }, [jobs]);
  const tabTitle = {
    download: t.tabDownload,
    reels: t.tabReels,
    convert: t.tabConvert,
    history: t.tabHistory,
    settings: t.tabSettings,
    guide: t.guideTitle,
  }[tab];
  useEffect(() => {
    document.title = [titlePercent != null && `${titlePercent}%`, tabTitle, t.appName].filter(Boolean).join(" · ");
  }, [titlePercent, tabTitle, t]);
  useEffect(() => {
    if (isMobile) return;
    getCurrentWindow()
      .setProgressBar(
        titlePercent == null ? { status: ProgressBarStatus.None } : { status: ProgressBarStatus.Normal, progress: titlePercent },
      )
      .catch(() => {});
  }, [titlePercent]);

  // فحص أسبوعي لتحديث yt-dlp، لمن فعّله فقط، وليس أثناء تنزيل (T-100)
  const ytdlpChecked = useRef(false);
  useEffect(() => {
    const s = settings;
    if (!s || ytdlpChecked.current || !s.ytdlpWeekly) return;
    if (Date.now() - (s.ytdlpCheckedAt ?? 0) < 7 * 86_400_000) return;
    if (jobs.some(isActive)) return;
    ytdlpChecked.current = true;
    api
      .updateYtdlp()
      .then((r) => {
        update({ ytdlpCheckedAt: Date.now() });
        if (r.updated) toast(tRef.current.updatedTo(r.version ?? ""));
      })
      .catch(logError("weeklyYtdlp"));
  }, [settings, jobs, update, toast]);

  const cancel = useCallback((j: Job) => {
    if (j.state === "scheduled") {
      setJobs((prev) => prev.map((x) => (x.id === j.id ? { ...x, state: "canceled" } : x)));
      return;
    }
    api.cancelDownload(j.id).catch(logError("cancelDownload"));
  }, []);

  // استرجاع المجدولة المحفوظة عند الفتح (ما فات وقته يبدأ فورًا عبر الفاحص)
  useEffect(() => {
    let alive = true;
    api
      .getScheduled()
      .then((items) => {
        if (!alive) return;
        const restored = (items ?? []).map((it) => ({ ...it, id: nextLocalId.current--, type: "download", state: "scheduled" }) as Job);
        setJobs((prev) => [...prev, ...restored]);
      })
      .catch(logError("getScheduled"))
      .finally(() => alive && setScheduledLoaded(true));
    return () => {
      alive = false;
    };
  }, []);

  // حفظ المجدولة كلما تغيّرت (بعد الاسترجاع حتى لا نمحو الملف قبل قراءته)
  const scheduledJson = JSON.stringify(
    jobs
      .filter((j) => j.state === "scheduled" && j.request && j.at)
      .map((j) => ({ at: j.at, request: j.request, title: j.title, meta: j.meta, thumbnail: j.thumbnail })),
  );
  const savedScheduled = useRef(scheduledJson);
  useEffect(() => {
    if (!scheduledLoaded || savedScheduled.current === scheduledJson) return;
    savedScheduled.current = scheduledJson;
    api.saveScheduled(JSON.parse(scheduledJson)).catch(logError("saveScheduled"));
  }, [scheduledLoaded, scheduledJson]);

  // فاحص المواعيد: كل 15 ثانية وعند عودة النافذة. لا يعتمد على مؤقّت واحد طويل
  // (setTimeout يتعطل فوق 24.8 يومًا وينحرف بعد سكون الجهاز)
  useEffect(() => {
    const tick = () => {
      const due = jobsRef.current.filter((j) => j.state === "scheduled" && j.request && (j.at ?? 0) <= Date.now());
      if (!due.length) return;
      const ids = new Set(due.map((j) => j.id));
      jobsRef.current = jobsRef.current.filter((j) => !ids.has(j.id));
      setJobs((prev) => prev.filter((j) => !ids.has(j.id)));
      for (const j of due) {
        const { request, title, meta, thumbnail } = j;
        const base = { type: "download" as const, request, title, meta, thumbnail };
        launch(base, (id) => api.startDownload(withHistory(request!, base), id)).catch((e) =>
          setJobs((prev) => [{ id: j.id, state: "error", error: asAppError(e), ...base } as Job, ...prev]),
        );
      }
    };
    if (!scheduledLoaded) return;
    const iv = window.setInterval(tick, 15_000);
    const onVisible = () => document.visibilityState === "visible" && tick();
    document.addEventListener("visibilitychange", onVisible);
    tick();
    return () => {
      window.clearInterval(iv);
      document.removeEventListener("visibilitychange", onVisible);
    };
  }, [launch, scheduledLoaded]);

  const startConvert = useCallback(
    async (convert: ConvertRequest, title: string, meta: string, lastError?: AppError, inDownloads?: boolean, section?: JobKind) => {
      return launch({ type: "convert", convert, title, meta, lastError, inDownloads, section }, (id) => api.startConvert(convert, id));
    },
    [launch],
  );

  /** خطوتان على ملف واحد (أداة ذكاء ثم تحويل): الثانية تبدأ على ناتج الأولى حين تكتمل */
  const chainConvert = useCallback(
    async (first: ConvertRequest, title: string, meta: string, next: (file: string) => { req: ConvertRequest; meta: string }) => {
      await launch({ type: "convert", convert: first, title, meta }, (id) => {
        // يُسجَّل قبل البدء، فلا يسبقه حدث «اكتمل» من عملية قصيرة
        afterDownload.current.set(id, (file) => {
          const n = next(file);
          startConvert(n.req, title, n.meta).catch(startFailed);
        });
        return api.startConvert(first, id).catch((e) => {
          afterDownload.current.delete(id);
          throw e;
        });
      });
    },
    [launch, startConvert],
  );

  /** يضيف ملفات للمحوّل ويقرأ معلوماتها */
  const addFiles = useCallback((paths: string[], stay?: boolean) => {
    const media = paths.filter(isMedia);
    if (!media.length) return;
    if (!stay) setTab("convert");
    // التحليل خارج دالة التحديث (FE16: React قد يستدعيها مرتين)، ونتيجته تُحفظ أيضًا
    // فـ«تراجع» بعد «مسح» يعيد الملفات محلَّلة لا عالقة على «جارٍ التحليل» (FE4)
    const fresh = media.filter((p) => !filesRef.current.some((f) => f.path === p));
    const apply = (p: string, r: Partial<SourceFile>) => {
      analyzed.current.set(p, r);
      setFiles((cur) => cur.map((f) => (f.path === p ? { ...f, ...r } : f)));
    };
    for (const p of fresh) {
      analyzeTurn(() => api.analyzeFile(p))
        .then((info) => apply(p, { info }))
        .catch((e) => apply(p, { error: asAppError(e) }));
    }
    setFiles((prev) => [...prev, ...fresh.filter((p) => !prev.some((f) => f.path === p)).map((path) => ({ path }))]);
  }, []);

  // العمليات التي ما زالت تعمل في Rust بعد إعادة تحميل الواجهة (T-17)
  // R3-U40: وما لم يكتمل قبل إغلاق خامة (فاشل أو انقطع) وقائمة ملفات المحوّل تعود بعد إعادة التشغيل.
  // المنقطع يعود بطاقة «توقّف حين أُغلقت خامة» بزر «أعد» (yt-dlp يكمل من الجزء المنزَّل)
  const [unfinishedLoaded, setUnfinishedLoaded] = useState(false);
  const restored = useRef(false);
  useEffect(() => {
    // مرة واحدة فقط: وضع StrictMode يشغّل الأثر مرتين، فتتكرر البطاقة المسترجعة
    if (restored.current) return;
    restored.current = true;
    api
      .listJobs()
      .catch((e) => {
        logError("listJobs")(e);
        return [];
      })
      .then((live) => {
        const cards = (live ?? []).filter((j) => typeof j.type === "string") as unknown as Job[];
        const saved = readUnfinished();
        const back = saved.jobs
          .filter((j) => !cards.some((c) => c.id === j.id))
          .map((j) => ({ ...j, id: nextLocalId.current--, state: "error", error: j.error ?? { code: "interrupted" } }) as Job);
        if (cards.length || back.length) setJobs((prev) => [...cards.filter((c) => !prev.some((j) => j.id === c.id)), ...prev, ...back]);
        if (saved.files.length) addFiles(saved.files, true);
      })
      .finally(() => setUnfinishedLoaded(true));
  }, [addFiles]);
  // تنزيل خاص، وما بدأ من ملفه، لا يُكتب على القرص
  const privateFiles = new Set(jobs.filter((j) => j.request?.private && j.file).map((j) => j.file!));
  const keptJobs = jobs.filter((j) => !j.request?.private && !j.convert?.inputs.some((f) => privateFiles.has(f)));
  const unfinishedJson = JSON.stringify({
    jobs: keptJobs
      .filter((j) => (j.state === "error" || isActive(j)) && (j.request || j.convert))
      .map((j) => ({
        id: j.id,
        type: j.type,
        title: j.title,
        meta: j.meta,
        request: j.request,
        convert: j.convert,
        thumbnail: j.thumbnail,
        inDownloads: j.inDownloads,
        section: j.section,
        error: j.state === "error" ? j.error : undefined,
      })),
    files: files.map((f) => f.path).filter((f) => !privateFiles.has(f)),
  });
  useEffect(() => {
    if (!unfinishedLoaded) return;
    try {
      localStorage.setItem(UNFINISHED_KEY, unfinishedJson);
    } catch {
      /* التخزين معطّل: لا استرجاع بعد إعادة التشغيل */
    }
  }, [unfinishedLoaded, unfinishedJson]);

  /** سحب ملف مكتمل إلى Premiere/DaVinci/CapCut أو إلى أي مجلد */
  const dragOut = useCallback(async (file: string | string[], thumbnail?: string | null) => {
    try {
      await startDrag({ item: Array.isArray(file) ? file : [file], icon: await getDragIcon(thumbnail) });
    } catch {
      // سحب فاشل لا يحتاج رسالة
    }
  }, []);

  // السحب والإفلات من خارج التطبيق (Tauri يعطينا المسارات الحقيقية)
  useEffect(() => {
    if (isMobile) return;
    const un = getCurrentWebview().onDragDropEvent((e) => {
      const p = e.payload;
      if (p.type === "enter" || p.type === "over") setDragging(true);
      else if (p.type === "leave") setDragging(false);
      else if (p.type === "drop") {
        setDragging(false);
        // ملف .txt فيه روابط يذهب لحقل التنزيل، لا للمحوّل (U-51)
        const texts = p.paths.filter((x) => x.toLowerCase().endsWith(".txt"));
        if (texts.length) {
          // UXP-14: ملف أكبر من 1 MB كان يُبلَّغ «لا روابط فيه»: رسالة الرفض نفسها تقول السبب وما يُفعل
          let refused: unknown = null;
          Promise.all(
            texts.map((x) =>
              api.readLinksFile(x).catch((e) => {
                refused ??= e;
                return "";
              }),
            ),
          )
            .then((all) => {
              const links = extractUrls(all.join(" "));
              // ملف نصي بلا روابط: نقول ذلك بدل إفلات بلا أثر (R2-87)
              if (!links.length) return toast(refused ? errorText(tRef.current, asAppError(refused)) : tRef.current.noLinksInFile);
              // على قسم الريلز: أول رابط إلى حقله (RV-73). كان ينقل إلى التنزيل ويضع الروابط هناك
              if (tabNowRef.current === "reels") {
                setReelsInject({ source: links[0], n: Date.now() });
                if (links.length > 1) toast(tRef.current.reelsFirstLink);
                return;
              }
              setInject({ url: links.join(" "), n: Date.now() });
              setTab("download");
            })
            .catch(logError("readLinksFile"));
        }
        // R3-U13: المجلد المُفلت يُستبدل بما فيه من وسائط
        api
          .expandMediaPaths(p.paths.filter((x) => !x.toLowerCase().endsWith(".txt")))
          .catch(() => p.paths)
          .then((paths) => {
            // على قسم الريلز: أول ملف وسائط هو ما يُقسَّم
            const first = paths.find(isMedia);
            if (tabNowRef.current === "reels" && first) {
              setReelsInject({ source: first, n: Date.now() });
              // عدة ملفات على قسم يقسّم واحدًا: يقال أيها أُخذ بدل أن تختفي البقية بصمت
              const media = paths.filter(isMedia).length;
              if (media > 1) toast(tRef.current.reelsDropMany(media));
              return;
            }
            addFiles(paths);
            // صور أو PDF أو ملفات لا يقرؤها المحوّل: رسالة بأسمائها بدل لا شيء (R2-10)
            const skipped = paths.filter((x) => !isMedia(x));
            if (skipped.length) toast(tRef.current.dropSkipped(skipped.length, baseName(skipped[0])));
            else if (!paths.length && !texts.length) toast(tRef.current.errors.noMediaInFolder);
          });
      }
    });
    return () => {
      un.then((f) => f());
    };
  }, [addFiles, toast]);

  const watchBurst = useRef({ n: 0, at: 0 });
  // المجلدات المراقَبة: Rust يخبرنا بالملف الجديد، ونضيفه لطابور التحويل
  useEffect(() => {
    const un = api.onWatchFile((hit) => {
      const p = presetById(hit.preset);
      addJob(hit.id, {
        type: "convert",
        // مجلد الناتج مع البطاقة: إعادة المحاولة تكتب في _khama بجانب الملف كالمرة الأولى
        convert: { inputs: [hit.path], preset: hit.preset, options: { ...defaultOptions(), outDir: hit.outDir ?? null } },
        title: baseName(hit.path),
        // اللغة من المرجع: تغييرها لا يعيد الاشتراك فيضيع ملف وصل بين الإلغاء والاشتراك (FE22)
        meta: p?.name[settingsRef.current?.language ?? "en"] ?? hit.preset,
      });
      // عشرة ملفات معًا = إشعار واحد بعددها، لا عشرة متتالية يمحو كل منها سابقه (R2-49)
      const now = Date.now();
      const w = watchBurst.current;
      w.n = now - w.at < 4000 ? w.n + 1 : 1;
      w.at = now;
      toast(w.n > 1 ? tRef.current.toastWatchN(w.n) : tRef.current.toastWatch(baseName(hit.path)));
    });
    return () => {
      un.then((f) => f());
    };
  }, [addJob, toast]);

  useEffect(() => {
    const order: Tab[] = isMobile
      ? ["download", "convert", "history", "settings", "guide"]
      : ["download", "reels", "convert", "history", "settings", "guide"];
    const onKey = (e: KeyboardEvent) => {
      // نافذة حوار أو الاستوديو مفتوح: تغيير التبويب يغلق الاستوديو ويضيّع تعديلاته، وCtrl+Enter يضغط
      // زر البدء المخفي خلفه فيبدأ تنزيلًا مكررًا. اختصاراته هو تعمل كما هي
      if (document.body.classList.contains("studio-open") || document.querySelector('[aria-modal="true"]')) return;
      const typing = (e.target as HTMLElement | null)?.closest("input, textarea, select, [contenteditable]");
      // بالمفتاح الفعلي (e.code) لا بالحرف: مع لوحة المفاتيح العربية يكون «,» حرف «و» و«?» «؟»
      const digit = /^Digit([1-6])$/.exec(e.code)?.[1];
      if ((e.ctrlKey || e.metaKey) && digit && order[Number(digit) - 1]) {
        e.preventDefault();
        setTab(order[Number(digit) - 1]);
      } else if ((e.ctrlKey || e.metaKey) && e.key === "Enter") {
        // Ctrl+Enter يبدأ التنزيل أو التحويل من أي مكان في الشاشة (R2-58)
        // اللوحة المغادرة تبقى في الصفحة لحظة (inert) وقبل الجديدة: زرها كان يُضغط بعد Ctrl+رقم مباشرة
        const btn = [...document.querySelectorAll<HTMLButtonElement>("main [data-primary]:not(:disabled)")].find(
          (b) => !b.closest("[inert]"),
        );
        if (btn) {
          e.preventDefault();
          btn.click();
        }
      } else if (e.key === "F1") {
        // F1 للدليل كما في أغلب البرامج (R2-47، R2-86)
        e.preventDefault();
        setTab("guide");
      } else if ((e.ctrlKey || e.metaKey) && e.code === "Comma") {
        e.preventDefault();
        setTab("settings");
      } else if (!typing && (e.key === "?" || e.key === "؟")) {
        setShortcuts((v) => !v);
      }
    };
    document.addEventListener("keydown", onKey);
    return () => document.removeEventListener("keydown", onKey);
  }, []);

  // المصغّرة للصق الروابط فقط، فتفتح على التنزيل؛ والعودة ترجع للتبويب الذي كنت فيه (U-53)
  const tabBeforeCompact = useRef<Tab>("download");
  const toggleCompact = useCallback(() => {
    const next = !compact;
    api
      .setCompact(next)
      .then(() => {
        setCompact(next);
        if (next) {
          tabBeforeCompact.current = tab;
          setTab("download");
        } else setTab(tabBeforeCompact.current);
      })
      .catch(logError("setCompact"));
  }, [compact, tab]);

  const openSettings = useCallback((id: string) => {
    setSettingsSection({ id, n: Date.now() });
    setTab("settings");
  }, []);

  /** الجولة تبدّل التبويب بنفسها (دالة ثابتة حتى لا تعيد الخطوة الحالية) */
  const tourTab = useCallback((x: Tab) => setTab(x), []);
  const tourSteps = useMemo<TourStep<Tab>[]>(() => {
    const s = (id: string) => ({ title: t.tourSteps[id][0], body: t.tourSteps[id][1] });
    return [
      { target: ".url-field", tab: "download", art: "link", ...s("link") },
      { target: ".options-box > summary", tab: "download", art: "trim", ...s("format") },
      { target: "details.extras:not(.options-box) > summary", tab: "download", art: "stems", ...s("extras") },
      { target: ".download-btn", tab: "download", art: "playlist", ...s("download") },
      // تبويب الريلز لا يظهر على الهاتف (المواضيع غير متاحة هناك)
      ...(isMobile ? [] : [{ target: '.tab[data-tab="reels"]', art: "timeline" as const, ...s("reels") }]),
      { target: '.tab[data-tab="convert"]', art: "convert", ...s("convert") },
      { target: '.tab[data-tab="history"]', art: "history", ...s("history") },
      // المجلدات المراقَبة للكمبيوتر وحده (قسمها مخفي على الهاتف)
      { target: '.tab[data-tab="settings"]', art: "projects", ...s(isMobile ? "settingsMobile" : "settings") },
      { target: ".guide-btn", art: "guide", ...s("guide") },
    ];
  }, [t]);

  const startTour = useCallback(() => {
    update({ seenTour: true });
    if (compact)
      api
        .setCompact(false)
        .then(() => setCompact(false))
        .catch(() => {});
    setTouring(true);
  }, [update, compact]);

  // «باقة الريلز» من المحوّل (reelsPack): حين ينتهي التحليل في هذه الجلسة تُصدَّر كل المقاطع الصالحة مرة واحدة.
  // finishedIds = انتهت أمامنا الآن، فبطاقة مكتملة من السجلّ عند الإقلاع لا تُصدَّر من جديد
  const packed = useRef(new Set<number>());
  const exportTopicsRef = useRef<((j: Job, sections: Range[], o: ExportOptions) => void) | null>(null);
  useEffect(() => {
    for (const j of jobs) {
      const opts = j.convert?.options;
      if (j.state !== "done" || !opts?.reelsPack || !j.topics || packed.current.has(j.id) || !finishedIds.current.has(j.id)) continue;
      packed.current.add(j.id);
      const clips = packClips(j, tRef.current.topicPart);
      if (!clips.length) {
        toast(tRef.current.reelsPackNone);
        continue;
      }
      exportTopicsRef.current?.(
        j,
        clips.map((c) => c.range),
        {
          ...REELS_PACK,
          subs: !!j.cues?.length,
          // 0 = بلا حد (الجملة كاملة)، وفارغ = 4
          maxWords: opts.lineWords === 0 ? null : (opts.lineWords ?? REELS_PACK.maxWords),
          removeMusic: !!opts.removeMusic,
          names: clips.map((c) => c.name),
        },
      );
    }
  }, [jobs, toast]);

  /** ما يصلح ريلًا من مواضيع المهمة بحدودها بعد التعديل */
  const reelsFit = (j: Job) => {
    const view = topicsView(j);
    if (!view) return 0;
    const e = j.clipEdits && pruneParts(j.clipEdits, j.clipEdits.parts, view.plans);
    return judgeClips(view.rows, view.plans, e?.shift ?? {}, view.partLength, view.range).fitting.size;
  };
  // مشروع شاشة الريلز: كائن ثابت بين الرسمات ما لم تتغيّر مهمته، فلا تُعاد رسم الشاشة مع كل تقدّم لعملية أخرى
  const reelsJob = reelsProjectId != null ? jobs.find((j) => j.id === reelsProjectId) : undefined;
  const reelsProject = useMemo<ReelsProject | null>(
    () =>
      reelsJob && reelsJob.state !== "canceled"
        ? {
            title: reelsJob.title,
            thumbnail: reelsJob.thumbnail,
            active: isActive(reelsJob),
            queued: reelsJob.state === "queued",
            percent: overallPercent(reelsJob),
            eta: reelsJob.eta,
            failed: reelsJob.state === "error",
            error: reelsJob.error,
            topics: reelsJob.topics?.length ?? 0,
            // بالحدود كما عُدّلت في البطاقة أو الاستوديو، كالباقة (RV-57): كان العدد من الحدود المقترحة
            fit: reelsFit(reelsJob),
            reel: topicsView(reelsJob)?.range,
            // التحليل بمرحلته (قراءة الترجمة، الصوت، التفريغ، المواضيع) إن أرسلها Rust، وإلا حال المهمة
            state: (reelsJob.state === "analyzing" && reelsJob.stage) || reelsJob.state,
          }
        : null,
    [reelsJob],
  );

  if (bootError)
    return (
      <div className="boot-error" role="alert" dir="auto">
        <p>تعذّر تحميل الإعدادات — Could not load settings</p>
        <code className="ltr">{bootError.code + (bootError.detail ? `: ${bootError.detail}` : "")}</code>
        {/* R3-U35: طريق للخروج بدل رمز خطأ وحده. اللغة غير معروفة بعد، فالأزرار باللغتين */}
        <div className="crash-actions">
          <button className="btn btn-primary" onClick={() => window.location.reload()}>
            أعد المحاولة — Try again
          </button>
          <button
            className="btn"
            onClick={() =>
              writeText(`Khama: settings failed to load
${bootError.code}${bootError.detail ? `: ${bootError.detail}` : ""}
${navigator.userAgent}`).catch(() => {})
            }
          >
            انسخ للتقرير — Copy for a report
          </button>
        </div>
      </div>
    );

  // شاشة إقلاع بالشعار بدل نافذة فارغة حتى تصل الإعدادات (D-87)
  if (!settings)
    return (
      <div className="boot" aria-busy="true">
        <img src="/logo.svg" alt="" />
      </div>
    );

  const outputDir = settings.outputDir || defaultDir;
  // قائمة واحدة للعمليات كلها: كل تبويب يعرض قسمه افتراضيًا، والأزرار فوقها تعرض الكل أو قسمًا آخر
  const tabKind: JobKind | null = tab === "download" || tab === "reels" || tab === "convert" ? tab : null;
  const kindCounts: Record<JobKind, number> = { download: 0, reels: 0, convert: 0 };
  for (const j of jobs) kindCounts[kindOf(j)]++;
  // زر قسم اختفى (حُذفت آخر بطاقة فيه) لا يبقى مختارًا: كانت القائمة تُخفي بطاقات التبويب الجديدة بلا زر مضغوط
  const picked = tabKind ? listKind[tab] : undefined;
  const listFilter = (picked && (picked === "all" || picked === tabKind || kindCounts[picked] > 0) ? picked : null) || tabKind || "all";
  const shown = listFilter === "all" ? jobs : jobs.filter((j) => kindOf(j) === listFilter);
  /** نقطة على التبويب: فيه عملية تعمل */
  const tabRunning = (id: Tab) =>
    (id === "download" || id === "reels" || id === "convert") && jobs.some((j) => isActive(j) && KIND_TAB[kindOf(j)] === id);
  // «الكل» فارغًا: رسالة القسم المفتوح لا رسالة التنزيلات
  const emptyKind = listFilter === "all" ? tabKind : listFilter;
  const finished = shown.filter((j) => !isActive(j) && j.state !== "scheduled");
  const doneFiles = shown.filter((j) => j.state === "done" && j.file).map((j) => j.file!);

  /**
   * «تراجع» بعد مسح ملفات المحوّل أو حذفها: ترجع بمواضعها، وما أُضيف في الثواني الخمس يبقى بعدها
   * (كانت لقطة ما قبل المسح تحلّ محلّ القائمة فتختفي الملفات الجديدة)
   */
  const restoreFiles = (prev: SourceFile[], cur: SourceFile[]) => {
    const now = new Map(cur.map((f) => [f.path, f]));
    const was = new Set(prev.map((f) => f.path));
    return [...prev.map((f) => now.get(f.path) ?? { ...f, ...analyzed.current.get(f.path) }), ...cur.filter((f) => !was.has(f.path))];
  };

  /** إزالة عمليات من القائمة مع «تراجع» لمدة 5 ثوانٍ (U-20، U-91) */
  const removeJobs = (gone: Job[]) => {
    if (!gone.length) return;
    const ids = new Set(gone.map((j) => j.id));
    // الخطوة التالية لمهمة ملغاة تبقى لإعادة المحاولة: تُنسى مع بطاقتها (فيها النص كله لتصدير من رابط)
    for (const id of ids) afterDownload.current.delete(id);
    const before = jobs.map((j) => j.id);
    setJobs((p) => p.filter((j) => !ids.has(j.id)));
    toast(t.removedN(gone.length), {
      label: t.undo,
      ms: 5000,
      run: () =>
        setJobs((cur) => {
          const have = new Set(cur.map((j) => j.id));
          const merged = [...cur, ...gone.filter((g) => !have.has(g.id))];
          const order = new Map(before.map((id, i) => [id, i]));
          const pos = (j: Job) => order.get(j.id) ?? -1;
          return merged.sort((a, b) => pos(a) - pos(b));
        }),
    });
  };
  const failed = shown.filter((j) => j.state === "error");
  const activeShown = shown.filter((j) => isActive(j) || j.state === "scheduled");

  const retry = (j: Job) => {
    // أُزيلت البطاقة أو أُعيدت من قبل (زر الإصلاح ينتظر تحديث yt-dlp ثوانيَ والزرّان ما زالا يعملان): لا تكرار
    if (!jobsRef.current.some((x) => x.id === j.id)) return;
    setJobs((p) => p.filter((x) => x.id !== j.id));
    const then = afterDownload.current.get(j.id);
    afterDownload.current.delete(j.id);
    const carry = (id: number | void) => {
      if (then && id != null) afterDownload.current.set(id, then);
    };
    if (j.type === "download" && j.request)
      startDownload(j.request, { title: j.title, thumbnail: j.thumbnail, lastError: j.error, section: j.section })
        .then(carry)
        .catch(logError("retryDownload"));
    if (j.type === "convert" && j.convert)
      startConvert(j.convert, j.title, j.meta, j.error, j.inDownloads, j.section)
        .then((id) => {
          carry(id);
          // تحليل شاشة الريلز يبقى مشروعها برقمه الجديد، وصورة الفيديو تبقى على البطاقة
          if (j.id === reelsProjectRef.current) {
            reelsProjectRef.current = id;
            setReelsProjectId(id);
          }
          if (j.thumbnail) setJobs((p) => p.map((x) => (x.id === id && !x.thumbnail ? { ...x, thumbnail: j.thumbnail } : x)));
        })
        .catch(logError("retryConvert"));
  };

  /** R3-U16: كوكيز المتصفح المختار تُحفظ أولًا (Rust يقرؤها من الإعدادات)، ثم تُعاد المحاولة */
  const cookiesAndRetry = async (j: Job, browser: string) => {
    update({ cookiesMode: "browser", cookiesBrowser: browser });
    // حفظ مباشر لا عبر الطابور: flushSave يعود فورًا إن كان حفظ آخر جاريًا، فتسبق الإعادةُ الحفظ
    if (settingsRef.current) await api.saveSettings(settingsRef.current).catch(logError("saveSettings"));
    retry(j);
  };

  /** زر الإصلاح على بطاقة تنزيل فاشلة (R2-2): الكوكيز تفتح الإعدادات، وyt-dlp يُحدَّث ثم يُعاد التنزيل */
  const fixJob = async (j: Job, fix: ErrorFix) => {
    if (fix === "cookies") return openSettings("cookies");
    if (fix === "ytdlp") {
      try {
        const r = await api.updateYtdlp();
        toast(r.updated ? t.updatedTo(r.version ?? "") : t.upToDate(r.version ?? ""));
      } catch (e) {
        toast(errorText(t, asAppError(e)));
        return;
      }
    }
    retry(j);
  };

  /** من نتائج الكشف: نقاط القطع = بداية المشهد، أو منتصف الفراغ الأسود/الصامت */
  const split = (j: Job) => {
    if (!j.convert || !j.markers?.length || !firstClick(recentStarts.current, `split:${j.id}`)) return;
    const input = j.convert.inputs[0];
    // نعيد الترميز حتى يكون القطع دقيقًا بالإطار، لا عند أقرب إطار مفتاحي.
    // بنفس عائلة المصدر: ProRes يبقى ProRes وDNxHR يبقى DNxHR، لا H.264 بصمت (U-39)،
    // والملف الصوتي يبقى صوتًا (H.264 على ملف بلا فيديو يفشل بـ noVideoStream)
    const preset = sameFamily(input);
    const splitAt = j.markers.map(([s, e]) => (s === e ? s : (s + e) / 2));
    startConvert(
      {
        inputs: [input],
        preset,
        options: {
          ...defaultOptions(),
          quality: "high",
          hw: settings.convertHw,
          start: j.convert.options.start,
          end: j.convert.options.end,
          splitAt,
        },
      },
      baseName(input),
      `${t.splitHere} · ${presetById(preset)?.name[lang] ?? preset}`,
    ).catch(startFailed);
  };

  /** صيغة الناتج عند القص والحذف: بنفس عائلة المصدر (ملف من التنزيلات قد لا يكون في قائمة المحوّل) */
  const sameFamily = (input: string): string => {
    const info = files.find((f) => f.path === input)?.info;
    const codec = info?.video?.codec ?? "";
    const ext = input.split(".").pop()?.toLowerCase() ?? "";
    const audio = ({ mp3: "mp3", m4a: "aac", aac: "aac", flac: "flac", opus: "opus", ogg: "opus", wav: "wav" } as Record<string, string>)[
      ext
    ];
    const hasVideo = info ? !!info.video : !audio;
    if (!hasVideo) return audio ?? "wav";
    return codec === "prores" ? "prores_hq" : codec === "dnxhd" ? "dnxhr_hq" : "edit_h264";
  };

  /** يحذف الفترات المكتشفة ويصل الباقي، بنفس عائلة المصدر */
  const removeFound = (j: Job) => {
    if (!j.convert) return;
    const cut = removalCuts(j);
    if (!cut.length || !firstClick(recentStarts.current, `remove:${j.id}`)) return;
    const input = j.convert.inputs[0];
    const preset = sameFamily(input);
    const label = j.convert.preset === "detect_silence" ? t.removeSilence : t.removeBlack;
    startConvert(
      {
        inputs: [input],
        preset,
        options: {
          ...defaultOptions(),
          quality: "high",
          hw: settings.convertHw,
          start: j.convert.options.start,
          end: j.convert.options.end,
          cut,
        },
      },
      baseName(input),
      `${label} · ${presetById(preset)?.name[lang] ?? preset}`,
    ).catch(startFailed);
  };

  /**
   * يصدّر المواضيع والأجزاء المختارة: ملف لكل مقطع، أو فيديو واحد يصلها (ما بينها يُحذف كما يُحذف الصمت).
   * بجانب كل ناتج ترجمته بتوقيت يبدأ من صفره، ويُعاد حسابه بعد حذف الصمت.
   */
  const exportTopics = (j: Job, picked: Range[], o: ExportOptions) => {
    if (!j.convert || !picked.length || !firstClick(recentStarts.current, `export:${j.id}:${JSON.stringify([picked, o])}`)) return;
    // فيديو واحد أو تايم لاين: المقاطع المتداخلة مقطع واحد (ملف لكل مقطع يبقى كما اختير)
    const sections = o.join || o.as === "timeline" ? mergeRanges(picked) : picked;
    const input = j.convert.inputs[0];
    // UXP-18: المقاطع تُضاف خلف الاستوديو المفتوح بلا أي علامة، فكانت نقرة ثانية تصدّرها كلها مرتين
    if (!o.as || o.as === "video") toast(t.exportQueued(o.join ? 1 : sections.length));
    if (/^https?:\/\//.test(input)) {
      exportFromUrl(j, input, sections, o);
      return;
    }
    exportFromFile(j, input, sections, o);
  };

  /**
   * تحليل رابط لم يُنزَّل: يُنزَّل المدى المطلوب فقط (مدى كل مقطع، أو من أول المقاطع إلى آخرها لفيديو واحد)،
   * ثم يُقص الملف المنزَّل كما يُقص ملف محلي، بأوقات تبدأ من بداية ما نُزّل.
   */
  const exportFromUrl = (j: Job, url: string, sections: Range[], o: ExportOptions) => {
    const spans: Range[][] = o.join ? [sections] : sections.map((s) => [s]);
    for (const secs of spans) {
      const from = secs[0][0];
      const to = secs[secs.length - 1][1];
      const shift = (r: Range): Range => [r[0] - from, r[1] - from];
      const moved: Job = {
        ...j,
        markers: j.markers?.map(shift),
        cues: j.cues?.map((c) => ({ ...c, start: c.start - from, end: c.end - from })),
        words: wordsOf(j)?.map((w) => ({ ...w, start: w.start - from, end: w.end - from })),
        editedWords: undefined,
        silenceEdits: shiftEdits(j.silenceEdits, j.markers ?? [], -from),
      };
      const request: DownloadRequest = {
        url,
        kind: "video",
        videoFormat: settings.videoFormat,
        audioFormat: settings.audioFormat,
        quality: settings.quality,
        editorReady: false,
        start: from,
        end: to,
        stems: null,
        clips: [],
        joinClips: false,
        subs: [],
        thumbnail: false,
        infoFile: false,
        stills: null,
        original: false,
      };
      // مدى المقطع يُنزَّل من مشروع ريلز: يبقى في قسمه (ويُحفظ القسم مع البطاقة من أولها)
      startDownload(request, { title: `${j.title} · ${formatTimecode(from)}`, thumbnail: j.thumbnail, section: "reels" })
        .then((id) => {
          // العلامات بأوقات ما نُزّل أيضًا (R3-F11)
          const shifted = o.marks && { ...o, marks: o.marks.map((m) => ({ ...m, start: m.start - from, end: m.end - from })) };
          if (id != null) afterDownload.current.set(id, (file) => exportFromFile(moved, file, secs.map(shift), shifted || o));
        })
        .catch(startFailed);
    }
  };

  /** يكتب ملفات التايم لاين (XML وEDL وSRT) بجانب التحويلات، ويقول أين (R3-F10) */
  const saveTimeline = (request: TimelineRequest) =>
    api
      .exportTimeline(request)
      .then((paths) => {
        const [name, kinds] = savedSummary(paths, t.listSep);
        toast(t.timelineSaved(name, kinds), { label: t.showInFolder, run: () => api.revealFile(paths[0]).catch(fileFailed), ms: 6000 });
      })
      .catch((e) => toast(errorText(t, asAppError(e))));

  const exportFromFile = (j: Job, input: string, sections: Range[], o: ExportOptions) => {
    const preset = sameFamily(input);
    const silence = o.tight ? allCuts(j) : [];
    const lines = { maxWords: o.maxWords, maxSecs: o.maxSecs };
    const cuesFor = (secs: Range[]) =>
      o.subs && j.cues?.length ? exportCues(j.cues, secs, silence, lines, wordsOf(j), j.markers ?? []) : [];
    const srt = (secs: Range[]) => (o.subs && j.cues?.length ? toSrt(cuesFor(secs)) : null);
    // تايم لاين: المقاطع كلها متتالية بقطعها على الأصل، بلا تحويل
    if (o.as === "timeline") {
      saveTimeline({
        input,
        pieces: keptSource(sections, silence),
        cues: cuesFor(sections),
        name: `${exportName(o, 0) || fileStem(input)} timeline`,
        keepCuts: false,
        markers: o.marks ?? [],
        markersOnly: false,
      });
      return;
    }
    // علامات المواضيع على الملف كله، والترجمة كلها بأوقاتها كما هي (R3-F11)
    if (o.as === "markers") {
      const whole: Range[] = [[0, 1e9]];
      saveTimeline({
        input,
        pieces: [],
        cues: o.subs && j.cues?.length ? exportCues(j.cues, whole, [], lines, wordsOf(j), j.markers ?? []) : [],
        name: `${fileStem(input)} markers`,
        keepCuts: false,
        markers: o.marks ?? [],
        markersOnly: true,
      });
      return;
    }
    const groups: Range[][] = o.join ? [sections] : sections.map((s) => [s]);
    groups.forEach((secs, n) => {
      const start = secs[0][0];
      const end = secs[secs.length - 1][1];
      // ما بين المقاطع يُحذف، ثم الصمت داخلها
      const gaps: Range[] = secs
        .slice(1)
        .map((s, i) => [secs[i][1], s[0]] as Range)
        .filter(([a, b]) => b - a > 0.01);
      const cut = [...gaps, ...silence.map(([a, b]) => [Math.max(a, start), Math.min(b, end)] as Range).filter(([a, b]) => b - a > 0.01)];
      const label = [`${o.tight ? t.topicClipTight : t.topicClip} ${o.join ? "" : n + 1}`.trim(), o.removeMusic ? t.removeMusic : ""]
        .filter(Boolean)
        .join(" · ");
      const convert: ConvertRequest = {
        inputs: [input],
        preset,
        options: {
          ...defaultOptions(),
          quality: "high",
          hw: settings.convertHw,
          start,
          end,
          cut: cut.sort((a, b) => a[0] - b[0]),
          sidecarSrt: srt(secs),
          removeMusic: !!o.removeMusic,
        },
      };
      const name = exportName(o, n);
      const title = name || `${baseName(input)} · ${formatTimecode(start)}`;
      const meta = `${label} · ${presetById(preset)?.name[lang] ?? preset}`;
      if (!name || isMobile) {
        startConvert(convert, title, meta, undefined, false, "reels").catch(startFailed);
        return;
      }
      // عنوان الموضوع اسمًا للملف (R3-U5): يُعاد تسمية الناتج حين يكتمل، ومعه ترجمته وسطره في السجلّ
      launch({ type: "convert", convert, title, meta, section: "reels" }, (id) => {
        afterDownload.current.set(id, (file, doneId) =>
          api
            .renameExport(file, name)
            .then((renamed) => setJobs((prev) => prev.map((x) => (x.id === doneId ? { ...x, file: renamed } : x))))
            .catch(logError("renameExport")),
        );
        return api.startConvert(convert, id).catch((e) => {
          afterDownload.current.delete(id);
          throw e;
        });
      }).catch(startFailed);
    });
  };

  exportTopicsRef.current = exportTopics;

  /** اسم ملف المقطع n من عناوين المواضيع (R3-U5). المدمج يأخذ العنوان إن كان واحدًا. فارغ = الاسم المعتاد */
  const exportName = (o: ExportOptions, n: number): string => {
    const names = (o.names ?? []).map((x) => x.trim());
    if (!o.join) return names[n] ?? "";
    const one = [...new Set(names)];
    return one.length === 1 ? one[0] : "";
  };

  /** من حقل الرابط: تحليل المواضيع قبل التنزيل (Rust يأخذ ترجمة الموقع أو الصوت وحده) */
  /** «مقاطع ريلز» في التنزيل: الرابط (ومداه إن قُص) يُفتح في قسم الريلز لتُختار مدة الريل ثم يبدأ */
  const sendToReels = (url: string, title: string, thumbnail?: string | null, range?: [number, number] | null) => {
    setReelsInject({ source: url, title, thumbnail, range: range ?? null, n: Date.now() });
    setTab("reels");
  };

  /** قسم الريلز: تحليل المواضيع لرابط (بلا تنزيل الفيديو كله) أو لملف، بخيارات القسم */
  const startReels = async ({ source, title, thumbnail, range, opts }: ReelsStart) => {
    const input = source.kind === "url" ? source.url : source.path;
    const id = await startConvert(
      {
        inputs: [input],
        preset: "topics",
        options: {
          ...defaultOptions(),
          sourceUrl: source.kind === "url" ? source.url : null,
          start: range?.[0] ?? null,
          end: range?.[1] ?? null,
          silenceDb: opts.silenceDb,
          silenceMin: opts.silenceMin === 0.6 ? null : opts.silenceMin,
          silencePad: opts.silencePad === 0.15 ? null : opts.silencePad,
          silencePadBefore: opts.silencePadBefore,
          reelMin: opts.reelMin === 15 ? null : opts.reelMin,
          reelMax: opts.reelMax === 90 ? null : opts.reelMax,
          alignSpeech: opts.alignSpeech,
          reelsPack: opts.pack,
          // 0 = بلا حد (الجملة كاملة)، وفارغ = 4
          lineWords: opts.pack ? (opts.lineWords ?? 0) : null,
          removeMusic: opts.pack && opts.removeMusic,
        },
      },
      title,
      presetById("topics")?.name[lang] ?? "topics",
    );
    // المرجع قبل الرسم: تحليل من نص محفوظ قد ينتهي قبل أن تُرسم الشاشة
    reelsProjectRef.current = id;
    setReelsProjectId(id);
    if (thumbnail) setJobs((prev) => prev.map((j) => (j.id === id && !j.thumbnail ? { ...j, thumbnail } : j)));
  };

  /** من بطاقة تنزيل مكتمل: تحليل مواضيعه، مع رابط الصفحة لأخذ ترجمتها (إن نُزّل كاملًا) */
  const findTopics = (j: Job) => {
    if (!j.file) return;
    const r = j.request;
    const whole = r && !r.clips?.length && r.start == null && r.end == null;
    startConvert(
      {
        inputs: [j.file],
        preset: "topics",
        options: { ...defaultOptions(), sourceUrl: whole && /^https?:\/\//.test(r.url) ? r.url : null },
      },
      j.title,
      presetById("topics")?.name[lang] ?? "topics",
    )
      // التحليل في قسم الريلز: هناك الاستوديو والباقة (والهاتف بلا ريلز: يبقى في التحويل).
      // ويصير مشروع الشاشة كما لو بدأ منها: تقدّمه فوقها، ويُفتح الاستوديو حين ينتهي، وصورة الفيديو معه
      .then((id) => {
        if (!isMobile) {
          reelsProjectRef.current = id;
          setReelsProjectId(id);
        }
        if (j.thumbnail) setJobs((prev) => prev.map((x) => (x.id === id && !x.thumbnail ? { ...x, thumbnail: j.thumbnail } : x)));
        setTab(isMobile ? "convert" : "reels");
      })
      .catch(startFailed);
  };

  const copyText = (text: string, note?: string) => {
    writeText(text)
      .then(() => toast(note ?? t.toastCopied))
      // UXP-17: حافظة يمسكها برنامج آخر: كان المستخدم يلصق ما كان فيها قبلُ دون أن يعرف
      .catch(() => toast(t.topicTextCopyFailed));
  };

  const copyMarkers = (j: Job) => {
    const text = (j.markers ?? []).map(([s, e]) => (s === e ? formatTimecode(s) : `${formatTimecode(s)}\t${formatTimecode(e)}`)).join("\n");
    // أين يُلصق؟ نقول ذلك بدل «تم النسخ» وحدها (U-60)
    writeText(text)
      .then(() => toast(t.timesCopied))
      .catch(() => toast(t.topicTextCopyFailed));
  };

  const jobActions: JobActions = {
    cancel,
    retry,
    fix: fixJob,
    cookies: cookiesAndRetry,
    // UXP-13: × على بطاقة واحدة بلا «تراجع» (بطاقة فاشلة ليست في السجل فتضيع بطلبها)، والتركيز كان يسقط إلى الصفحة
    remove: (j) => {
      const card = document.querySelector(`[data-job-id="${j.id}"]`);
      const near = (card?.nextElementSibling ?? card?.previousElementSibling)?.querySelector<HTMLElement>("button");
      removeJobs([j]);
      requestAnimationFrame(() => (near?.isConnected ? near : document.querySelector<HTMLElement>(".jobs-header h3"))?.focus());
    },
    startNow: (j) => void api.startNow(j.id).catch(logError("startNow")),
    reveal: (file) => void api.revealFile(file).catch(fileFailed),
    open: (file) => void api.openFile(file).catch(fileFailed),
    toConvert: (file) => {
      // ينقلك للمحوّل؛ والإشعار يقول ما حدث ويعيدك بنقرة (U-54)
      addFiles([file]);
      toast(t.sentToConvert, { label: t.backToDownloads, run: () => setTab("download"), ms: 5000 });
    },
    dragOut: (file, thumbnail) => void dragOut(file, thumbnail),
    copyText,
    copyMarkers,
    split,
    removeFound,
    findTopics,
    exportTopics,
    // التعديلات تبقى بعد الإغلاق: تحليل الملف نفسه مرة أخرى يرجعها (النص فرقًا عن كلمات التحليل)
    editWords: (j, words) => {
      setJobs((p) => p.map((x) => (x.id === j.id ? { ...x, editedWords: words ?? undefined } : x)));
      const file = j.convert?.inputs[0];
      if (file) saveEdits(file, { text: words ? textDiff(editableWords(j.cues, j.words), words) : null });
    },
    editClips: (j, edits) => setJobs((p) => p.map((x) => (x.id === j.id ? { ...x, clipEdits: edits } : x))),
    editSilences: (j, edits) => {
      setJobs((p) => p.map((x) => (x.id === j.id ? { ...x, silenceEdits: edits ?? undefined } : x)));
      const file = j.convert?.inputs[0];
      if (file) saveEdits(file, { pauses: edits });
    },
  };

  const tabs: { id: Tab; icon: IconName; label: string }[] = [
    { id: "download", icon: "download", label: t.tabDownload },
    // تحليل المواضيع يحتاج أدوات الكمبيوتر (whisper وffmpeg)
    ...(isMobile ? [] : [{ id: "reels" as Tab, icon: "scissors" as IconName, label: t.tabReels }]),
    { id: "convert" as Tab, icon: "convert" as IconName, label: t.tabConvert },
    { id: "history", icon: "history", label: t.tabHistory },
    { id: "settings", icon: "settings", label: t.tabSettings },
  ];

  // متوسط تقدّم العمليات الجارية، للخط الرفيع تحت الشريط العلوي
  const running = jobs.filter(isActive);
  /** مجدولة تنتظر وقتها: الإغلاق يسأل عنها أيضًا (تحدث فقط وخامة مفتوحة) */
  const scheduledN = jobs.filter((j) => j.state === "scheduled").length;
  const overall = running.length ? running.reduce((sum, j) => sum + (overallPercent(j) ?? 0), 0) / running.length : null;

  return (
    <I18n.Provider value={i18n}>
      {confirmNode}
      <div className={`app ${compact ? "compact" : ""}`}>
        {/* أثناء الجولة الواجهة خلفها لا تُصل بـTab ولا يُضغط فيها Enter: بطاقة الجولة وحدها (aria-modal) */}
        <header className="topbar" inert={touring || undefined}>
          <div className="brand">
            <img className="brand-mark" src="/logo.svg" alt="" />
            <h1 className="brand-name">{t.appName}</h1>
          </div>
          <nav className="tabs" ref={tabsRef} aria-label={t.tabsLabel}>
            <span className="tab-pill" ref={tabPill} aria-hidden="true" />
            {tabs.map((x) => (
              <button
                key={x.id}
                className="tab"
                data-tab={x.id}
                aria-current={tab === x.id ? "page" : undefined}
                // الاسم صريحًا: في النوافذ الضيقة يُخفى النص، فيصير اسم الزر نص النقطة وحده («عمليات تعمل»)
                aria-label={`${x.label}${tabRunning(x.id) ? t.jobsRunning : ""}${x.id === "settings" && updateVersion ? ` · ${t.appUpdateTitle}` : ""}`}
                onClick={() => {
                  // النقطة على «الإعدادات» تعني تحديثًا: نفتح القسم الذي فيه زر التحديث مباشرة
                  if (x.id === "settings" && updateVersion) setSettingsSection({ id: "about", n: Date.now() });
                  setTab(x.id);
                }}
                title={x.label}
              >
                <Icon name={x.icon} size={20} /> <span>{x.label}</span>
                {x.id === "settings" && updateVersion && <span className="tab-dot update" title={t.appUpdateTitle} />}
                {tabRunning(x.id) && <span className="tab-dot" />}
              </button>
            ))}
          </nav>
          <span className="spacer" />
          <div className="topbar-tools">
            {!compact && (
              <button
                className="icon-btn ghost guide-btn"
                title={t.guideOpen}
                aria-label={t.guideOpen}
                // تنقّل لا مفتاح: «الصفحة الحالية» كالتبويبات (كان يُقرأ «زر تبديل مضغوط» ولا يُطفأ)
                aria-current={tab === "guide" ? "page" : undefined}
                onClick={() => setTab("guide")}
              >
                <Icon name="help" size={20} />
              </button>
            )}
            {!isMobile && (
              <button className="btn btn-sm btn-ghost topbar-btn" title={compact ? t.compactOff : t.compactOn} onClick={toggleCompact}>
                <Icon name={compact ? "maximize" : "minimize"} size={18} />
                <span className="topbar-btn-label">{compact ? t.compactShortOff : t.compactShort}</span>
              </button>
            )}
            <button
              className="icon-btn ghost"
              title={
                (resolvedTheme === "light" ? t.themeNowLight : t.themeNowDark) + (settings?.theme === "system" ? t.themeFollowsSystem : "")
              }
              aria-label={resolvedTheme === "light" ? t.themeNowLight : t.themeNowDark}
              onClick={() => update({ theme: nextTheme(resolvedTheme, osLight) })}
            >
              <span className="theme-icon" key={resolvedTheme}>
                <Icon name={resolvedTheme === "light" ? "sun" : "moon"} size={20} />
              </span>
            </button>
          </div>
          {overall != null && (
            <span className="topbar-progress" aria-hidden="true">
              <span style={{ transform: `scaleX(${overall / 100})` }} />
            </span>
          )}
        </header>

        <main className="main" inert={touring || undefined}>
          <div className="container">
            <SlideSwitch id={tab} index={tab === "guide" ? tabs.length : tabs.findIndex((x) => x.id === tab)} fade={!isMobile}>
              <div className="view">
                {tab === "download" && (
                  <DownloadView
                    session={downloadSession}
                    onAnalyze={isMobile ? undefined : sendToReels}
                    settings={settings}
                    update={update}
                    outputDir={outputDir}
                    onChooseDir={chooseDir}
                    onPickDir={pickDir}
                    onStart={startDownload}
                    clipUrl={clipUrl}
                    onClipDone={() => setClipUrl(null)}
                    inject={inject}
                    onOpenSettings={(id) => {
                      setSettingsSection({ id, n: Date.now() });
                      setTab("settings");
                    }}
                    toast={toast}
                  />
                )}
                {tab === "reels" && !isMobile && (
                  <Suspense fallback={null}>
                    <ReelsView
                      project={reelsProject}
                      onOpenStudio={reelsProjectId != null ? () => openStudioFor(reelsProjectId) : undefined}
                      onCancelProject={reelsJob && isActive(reelsJob) ? () => cancel(reelsJob) : undefined}
                      onRetryProject={reelsJob?.state === "error" ? () => retry(reelsJob) : undefined}
                      onHideProject={reelsJob && !isActive(reelsJob) ? () => setReelsProjectId(null) : undefined}
                      onProjectReel={
                        reelsJob?.state === "done" && reelsJob.topics?.length
                          ? ([reelMin, reelMax]) =>
                              // المواضيع تُصنَّف من خيارات المهمة (topicsView): تغييرها يعيد الفرز والأجزاء والباقة والاستوديو
                              setJobs((prev) =>
                                prev.map((j) =>
                                  j.id === reelsJob.id && j.convert
                                    ? { ...j, convert: { ...j.convert, options: { ...j.convert.options, reelMin, reelMax } } }
                                    : j,
                                ),
                              )
                          : undefined
                      }
                      settings={settings}
                      update={update}
                      onOpenSettings={(id) => {
                        setSettingsSection({ id, n: Date.now() });
                        setTab("settings");
                      }}
                      toast={toast}
                      session={reelsSession}
                      inject={reelsInject}
                      onStart={startReels}
                    />
                  </Suspense>
                )}
                {tab === "convert" && (
                  <ConvertView
                    settings={settings}
                    onOpenReels={
                      isMobile
                        ? undefined
                        : (path) => {
                            if (path) setReelsInject({ source: path, n: Date.now() });
                            setTab("reels");
                          }
                    }
                    session={convertSession}
                    update={update}
                    files={files}
                    addFiles={addFiles}
                    setFiles={setFiles}
                    hw={hw}
                    dragging={dragging}
                    onClearFiles={() => {
                      const prev = files;
                      setFiles(() => []);
                      toast(t.filesCleared(prev.length), {
                        label: t.undo,
                        ms: 5000,
                        run: () => setFiles((cur) => restoreFiles(prev, cur)),
                      });
                    }}
                    onRemoveFiles={(paths) => {
                      // حذف ملف أو الفاشلة منها يُتراجع عنه بمواضعها كما كانت (R2-52، R2-53)
                      const prev = files;
                      const gone = new Set(paths);
                      setFiles((cur) => cur.filter((f) => !gone.has(f.path)));
                      toast(t.filesRemoved(paths.length), {
                        label: t.undo,
                        ms: 5000,
                        run: () => setFiles((cur) => restoreFiles(prev, cur)),
                      });
                    }}
                    onStart={startConvert}
                    onChain={chainConvert}
                  />
                )}
                {tab === "history" && (
                  <Suspense fallback={null}>
                    <HistoryView
                      version={historyVersion}
                      onDownloadAgain={(e) => {
                        // نفس النوع والصيغة والجودة لا الرابط وحده (U-40)
                        if (e.kind !== "convert") update(optionsFromMeta(e.kind, e.meta));
                        setInject({ url: e.url, n: Date.now() });
                        setTab("download");
                      }}
                      onDragOut={isMobile ? undefined : (file, thumb) => dragOut(file, thumb)}
                      onConvert={(file) => addFiles([file])}
                      toast={toast}
                    />
                  </Suspense>
                )}
                {tab === "settings" && (
                  <Suspense fallback={null}>
                    <SettingsView
                      settings={settings}
                      live={liveSettings}
                      update={update}
                      outputDir={outputDir}
                      onChooseDir={chooseDir}
                      onOpenDir={() => api.openOutputDir().catch(logError("openOutputDir"))}
                      toast={toast}
                      section={settingsSection}
                      updateVersion={updateVersion}
                      onInstallUpdate={() => setUpdateRequest((n) => n + 1)}
                      updateStatus={updateStatus}
                      onOpenGuide={() => setTab("guide")}
                      onTour={startTour}
                    />
                  </Suspense>
                )}
                {tab === "guide" && (
                  <Suspense fallback={null}>
                    <GuideView
                      onTour={startTour}
                      onGo={(to, section) => {
                        if (section) setSettingsSection({ id: section, n: Date.now() });
                        setTab(to);
                      }}
                    />
                  </Suspense>
                )}

                {tabKind && (
                  <>
                    <div className="jobs-header">
                      <h3 tabIndex={-1}>{t.jobsAllTitle}</h3>
                      <div className="job-filter" role="group" aria-label={t.jobsFilter}>
                        {(["all", "download", "reels", "convert"] as const)
                          .filter((k) => k === "all" || k === tabKind || kindCounts[k] > 0)
                          .filter((k) => k !== "reels" || !isMobile)
                          .map((k) => (
                            <button
                              key={k}
                              type="button"
                              className="job-chip"
                              aria-pressed={listFilter === k}
                              onClick={() => setListKind((m) => ({ ...m, [tab]: k }))}
                            >
                              {k === "all" ? t.jobsKindAll : k === "download" ? t.tabDownload : k === "reels" ? t.tabReels : t.tabConvert}
                              <span className="job-chip-n ltr-num">{k === "all" ? jobs.length : kindCounts[k]}</span>
                            </button>
                          ))}
                      </div>
                      {/* أفعال على القائمة كلها (U-45) */}
                      {failed.length > 1 && (
                        <button className="btn btn-sm btn-ghost" onClick={() => failed.forEach(retry)}>
                          <Icon name="retry" size={16} /> {t.retryFailed(failed.length)}
                        </button>
                      )}
                      {activeShown.length > 1 && (
                        <button
                          className="btn btn-sm btn-ghost danger-text"
                          onClick={async () =>
                            (await confirm(t.cancelAll, t.cancelAllConfirm(activeShown.length))) &&
                            // القائمة بعد التأكيد لا قبله: ما انتهى أثناء السؤال لا يُلغى (FE23)
                            jobsRef.current
                              // المجدولة محسوبة في رسالة التأكيد، فتُلغى معها لا تبدأ الليلة
                              .filter((j) => (isActive(j) || j.state === "scheduled") && activeShown.some((a) => a.id === j.id))
                              .forEach(cancel)
                          }
                        >
                          <Icon name="x" size={16} /> {t.cancelAll}
                        </button>
                      )}
                      {/* كل الملفات المكتملة بسحبة واحدة إلى برنامج المونتاج (U-99) */}
                      {!isMobile && doneFiles.length > 1 && (
                        <div
                          className="btn btn-sm drag-all"
                          role="button"
                          tabIndex={-1}
                          draggable
                          title={t.dragAllHint}
                          onDragStart={(e) => {
                            e.preventDefault();
                            void dragOut(doneFiles);
                          }}
                        >
                          <Icon name="grip" size={16} /> {t.dragAll(doneFiles.length)}
                        </div>
                      )}
                      {finished.length > 0 && (
                        <button className="btn btn-sm btn-ghost" onClick={() => removeJobs(finished)}>
                          {t.clearFinished}
                        </button>
                      )}
                    </div>
                    {shown.length === 0 && (
                      // سطر مضغوط لا كتلة كبيرة: يقع تحت النموذج ولا يُرى غالبًا إلا بالتمرير (D-51)
                      <div className="empty-state compact">
                        <div className="empty-art">
                          <Icon name={emptyKind === "reels" ? "scissors" : emptyKind === "convert" ? "convert" : "download"} size={20} />
                        </div>
                        <p>{emptyKind === "reels" ? t.reelsJobsEmpty : emptyKind === "convert" ? t.convertJobsEmpty : t.jobsEmpty}</p>
                        {emptyKind === "download" && !isMobile && <p className="faint">{t.jobsEmptyHint}</p>}
                      </div>
                    )}
                    <JobList
                      jobs={shown}
                      files={files}
                      actions={jobActions}
                      turns={queueTurns(jobs)}
                      parallel={settings.parallelDownloads ?? 3}
                      reelsProject={tab === "reels" ? reelsProjectId : null}
                    />
                  </>
                )}
              </div>
            </SlideSwitch>
          </div>
        </main>

        <Presence show={dragging && tab !== "convert"}>
          <div className="drop-overlay">
            <div>
              <Icon name="filePlus" size={24} />
              <b>{t.dropHere}</b>
              {/* يقول مسبقًا إلى أين تذهب الملفات بدل نقلة مفاجئة (D-56) */}
              <span className="faint">{tab === "reels" ? t.dropHereReels : t.dropHereSub}</span>
            </div>
          </div>
        </Presence>

        {/* منطقة حية دائمة: الرسالة التي تُركَّب مع حاويتها لا يعلنها قارئ الشاشة غالبًا */}
        <div className="sr-only" role="status" aria-live="polite">
          {toastShown && !toastLeaving ? toastShown.msg : ""}
        </div>
        {toastShown && (
          <div
            className={`toast ${toastLeaving ? "leaving" : ""}`}
            onMouseEnter={holdToast}
            onMouseLeave={resumeToast}
            onFocus={holdToast}
            onBlur={resumeToast}
          >
            <span>{toastShown.msg}</span>
            {toastShown.action && (
              <button
                className="toast-action"
                onClick={() => {
                  toastShown.action!.run();
                  endToast();
                }}
              >
                {toastShown.action.label}
              </button>
            )}
          </div>
        )}

        {/* تحديثات خامة: الكمبيوتر يثبّتها بنفسه، والهاتف يفتح رابط ملف APK الجديد */}
        {whatsNew && <WhatsNewDialog from={whatsNew.from} to={whatsNew.to} onClose={() => setWhatsNew(null)} />}
        <UpdateDialog
          enabled={settings.checkUpdates}
          busy={running.length > 0}
          request={updateRequest}
          onAvailable={setUpdateVersion}
          onStatus={setUpdateStatus}
        />

        {/* بعد الترحيب والجولة لا معهما (D15): كانت النافذة فوق الترحيب والتركيز في الترحيب المخفي تحتها،
            فيبدأ Enter الجولة تحت التنبيه */}
        <Presence show={!settings.acceptedNotice && (settings.seenTour || compact) && !touring}>
          <Dialog
            title={t.noticeTitle}
            actions={
              <button className="btn btn-primary" onClick={() => update({ acceptedNotice: true })}>
                {t.gotIt}
              </button>
            }
          >
            <p className="muted">{t.notice}</p>
          </Dialog>
        </Presence>

        <Presence show={linkAsk.show && settings.acceptedNotice && !touring}>
          <Dialog
            title={t.linkAskTitle}
            onClose={closeLinkAsk}
            actions={
              <>
                <button className="btn btn-ghost" data-autofocus onClick={closeLinkAsk}>
                  {t.linkAskIgnore}
                </button>
                <button
                  className="btn btn-primary"
                  onClick={() => {
                    closeLinkAsk();
                    setInject({ url: linkAsk.url, n: Date.now() });
                    setTab("download");
                  }}
                >
                  {t.linkAskOpen}
                </button>
              </>
            }
          >
            <p>
              <b className="ltr">{linkSite(linkAsk.url)}</b>
              <span className="faint ltr block break-all">{linkAsk.url}</span>
            </p>
            <p className="muted">{t.linkAskBody}</p>
          </Dialog>
        </Presence>

        <Presence show={closeAsk}>
          <Dialog
            title={running.length === 0 && scheduledN > 0 ? t.closeAskScheduledTitle : t.closeAskTitle}
            onClose={() => setCloseAsk(false)}
            actions={
              <>
                <button className="btn btn-ghost" onClick={() => setCloseAsk(false)}>
                  {t.stay}
                </button>
                <button className="btn btn-danger" onClick={() => api.quitApp().catch(logError("quitApp"))}>
                  {running.length === 0 ? t.quit : t.stopAndQuit}
                </button>
                <button
                  className="btn btn-primary"
                  onClick={() => {
                    setCloseAsk(false);
                    api.hideMain().catch(logError("hideMain"));
                  }}
                >
                  {t.keepInBackground}
                </button>
              </>
            }
          >
            <p className="muted">
              {running.length === 0 && scheduledN > 0 ? t.closeAskScheduled(scheduledN) : t.closeAskBody(running.length)}
            </p>
          </Dialog>
        </Presence>

        <Presence show={shortcuts}>
          <Dialog
            title={t.shortcutsTitle}
            onClose={() => setShortcuts(false)}
            actions={
              <button className="btn btn-primary" onClick={() => setShortcuts(false)}>
                {t.gotIt}
              </button>
            }
          >
            <dl className="shortcuts">
              {t.shortcutList.map(([k, v]) => (
                <div key={k}>
                  <dt>
                    <kbd className="ltr">{k}</kbd>
                  </dt>
                  <dd>{v}</dd>
                </div>
              ))}
            </dl>
          </Dialog>
        </Presence>

        {/* أول فتح: ترحيب يعرض جولة سريعة على الخصائص */}
        <Presence show={!settings.seenTour && !touring && !compact}>
          <Welcome onTour={startTour} onLater={() => update({ seenTour: true })} onLang={(language) => update({ language })} />
        </Presence>
        <Presence show={touring}>
          <Tour steps={tourSteps} onTab={tourTab} onClose={() => setTouring(false)} />
        </Presence>
      </div>
    </I18n.Provider>
  );
}
