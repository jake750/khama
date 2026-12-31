import { Announce } from "./Announce";
import { readText } from "@tauri-apps/plugin-clipboard-manager";
import type { Toast } from "../toast";
import { useEffect, useMemo, useRef, useState } from "react";
import {
  api,
  asAppError,
  type AppError,
  type AudioFormat,
  type DownloadRequest,
  type HistoryEntry,
  type Kind,
  type ProbeInfo,
  type QuickInfo,
  type Settings,
  type VideoFormat,
  reading,
} from "../api";
import { extractUrls, formatBytes, formatDuration, isHttpUrl, mediaKey } from "../format";
import { limiter } from "../limit";
import { cachedProbe, probeShared, quickInfo } from "../probeCache";
import { audioName, planDownloads, type EntryClips, RATES, scheduledAt, type Stems, type Stills } from "../downloadPlan";
import { numLocale, useI18n } from "../i18n";
import { ErrorBox, type ErrorFix } from "./ErrorBox";
import { Hint } from "./Hint";
import { Icon } from "./Icon";
import { Segmented, Toggle } from "./Segmented";
import { SlideSwitch } from "../motion";
import { isMobile, mobileSaveDir } from "../platform";
import { logError } from "../log";
import { convertMinutes, estimateDownload } from "../estimate";
import { memoView } from "../stable";
import { clipboardLinks, takeAutoLink, useClipboardLink } from "../clipboardLink";
import type { Range } from "./TrimRange";
import type { Job } from "./JobCard";
import { ClipEditor } from "./ClipEditor";
import { PlaylistPanel } from "./PlaylistPanel";
import { FolderPicker } from "./FolderPicker";
import { ExtrasPanel } from "./download/ExtrasPanel";
import { ProjectPicker } from "./download/ProjectPicker";
import { ScheduleRow, type When } from "./download/ScheduleRow";
import { StemsRow } from "./download/StemsRow";

const QUALITIES = ["best", "2160", "1440", "1080", "720", "480"] as const;

// النتيجة تحمل رابطها: في نصف الثانية قبل معاينة رابط جديد تبقى نتيجة القديم، ولا تُستعمل له (Enter يبدأ القديم)
type ProbeState =
  | { status: "idle" }
  /** quick: العنوان والصورة وصلا والباقي (الدقات، المدة) ما زال يُقرأ (SPD) */
  | { status: "loading"; url: string; quick: QuickInfo | null }
  | { status: "ok"; url: string; info: ProbeInfo }
  | { status: "error"; url: string; error: AppError };

/**
 * ما يجب أن يبقى عند الانتقال لتبويب آخر والعودة (الشاشة تُبنى من جديد).
 * يملكه App (useRef) ويمرّره صراحة، بدل متغيرات عامة في الوحدة (T-12).
 */
/** عناصر القائمة المحدَّدة أولًا: كلها إلا البث الجاري الذي لا ينتهي تنزيله (RDG-10) */
const firstPick = (info: ProbeInfo) => new Set(info.entries?.flatMap((e, i) => (e.live ? [] : [i])) ?? []);

/** الرابط الواحد في الحقل مكتملًا: «www.youtube.com/…» المكتوب بيده يُفحص كالملصوق (R2-39) */
function singleUrl(text: string): string {
  const found = extractUrls(text);
  return found.length === 1 ? found[0] : text.trim();
}

export interface DownloadSession {
  /** النص في حقل الرابط */
  draftUrl: string;
  /** آخر معاينة، لعرضها فورًا عند العودة لنفس الرابط */
  lastProbe: { url: string; info: ProbeInfo } | null;
  /** آخر رابط من السجلّ عولج (لا يعود بعد الانتقال بين التبويبات) */
  lastInject: number;
  /** معاينة كل رابط في دفعة عدة روابط (U-65، U-94) */
  links: Map<string, LinkInfo | "loading" | "error">;
  /** «خاص»: يبقى مفعّلًا حتى يُطفأ أو يُغلق التطبيق، ولا يُحفظ في الإعدادات */
  private: boolean;
}

export const newDownloadSession = (): DownloadSession => ({
  draftUrl: "",
  lastProbe: null,
  lastInject: 0,
  links: new Map(),
  private: false,
});

/** ما يُعرض عن رابط في قائمة الروابط: من المعاينة الكاملة، أو من العنوان السريع وحده */
type LinkInfo = Pick<ProbeInfo, "title" | "thumbnail" | "site" | "duration" | "entries">;

/** معاينات الدفعة: اثنتان في كل مرة، فعشرة روابط لا تشغّل عشر عمليات Python معًا */
const linkTurn = limiter(2);
/** العناوين السريعة: طلب صغير لكل رابط بلا yt-dlp */
const titleTurn = limiter(5);
const BATCH_TITLES = 50;
const BATCH_PREVIEW = 10;

export interface StartMeta {
  title: string;
  thumbnail?: string | null;
  /** إعادة محاولة: خطأ المحاولة السابقة يبقى ظاهرًا (U-61) */
  lastError?: AppError;
  /** قسم البطاقة إن لم يكن التنزيل (مقطع من مشروع ريلز) */
  section?: Job["section"];
}

export const DownloadView = memoView(function DownloadView(props: {
  settings: Settings;
  update: (patch: Partial<Settings>) => void;
  outputDir: string;
  onChooseDir: () => void;
  onPickDir: (dir: string) => void;
  /** at = وقت البدء (ms) للتنزيل المجدول */
  onStart: (req: DownloadRequest, meta: StartMeta, at?: number) => Promise<unknown>;
  /** رابط نسخه المستخدم وخامة تراقب الحافظة */
  clipUrl: string | null;
  onClipDone: () => void;
  /** رابط من خارج الشاشة (السجلّ: «نزّله مرة أخرى») */
  inject: { url: string; n: number } | null;
  onOpenSettings: (section: string) => void;
  toast: Toast;
  session: DownloadSession;
  /** تحليل المواضيع قبل التنزيل (ترجمة الموقع أو الصوت وحده). range = المقطع المحدد إن وُجد */
  onAnalyze?: (url: string, title: string, thumbnail?: string | null, range?: [number, number] | null) => void;
}) {
  const { t, lang } = useI18n();
  const { settings: s, update, session } = props;
  const [url, setUrl] = useState(() => session.draftUrl);
  useEffect(() => {
    session.draftUrl = url;
  }, [session, url]);
  // رابط الحافظة يُلصق وحده إن كان الحقل فارغًا (طلب المستخدم، 0.3.57؛ كان اقتراحًا بزر في U-5، U-8)،
  // ومعه «إزالة». وإن كان في الحقل رابط آخر يبقى اقتراحًا بزر
  const [autoPasted, setAutoPasted] = useState<string | null>(null);
  // آخر رابط بدأ تنزيله: يبقى في الحقل مع سطر «أُضيف للقائمة» (U-10)
  const [startedUrl, setStartedUrl] = useState<string | null>(null);
  const [free, setFree] = useState<number | null>(null);
  const [probe, setProbe] = useState<ProbeState>({ status: "idle" });
  const [reprobe, setReprobe] = useState(0);
  const [starting, setStarting] = useState(false);
  const [startError, setStartError] = useState<AppError | null>(null);
  const [priv, setPriv] = useState(session.private);
  useEffect(() => {
    reading.private = priv;
  }, [priv]);
  const togglePrivate = () => {
    session.private = !priv;
    setPriv(!priv);
  };
  const probeToken = useRef(0);
  /** الرابط التالي وصل كاملًا (لصق أو اختيار): لا انتظار للكتابة قبل قراءته */
  const wholeUrl = useRef(false);
  const seenReprobe = useRef(0);
  const [trimOn, setTrimOn] = useState(false);
  // المقاطع المختارة (null = مقطع واحد يغطي الفيديو كله، قبل أن يحرّك المستخدم شيئًا)
  const [clips, setClips] = useState<Range[] | null>(null);
  const [joinClips, setJoinClips] = useState(true);
  const [timeline, setTimeline] = useState(true);
  const [stems, setStems] = useState<Stems>("off");
  const [stills, setStills] = useState<Stills>("off");
  // قائمة التشغيل: العناصر المحدَّدة للتنزيل، وأيّها تُزال منه الموسيقى (إن اختار "عناصر أحدّدها")
  const [selected, setSelected] = useState<Set<number>>(new Set());
  const [stemsScope, setStemsScope] = useState<"all" | "pick">("all");
  const [picked, setPicked] = useState<Set<number>>(new Set());
  // مقاطع عناصر القائمة التي قُصّت (رقم العنصر ← مقاطعه)
  const [entryClips, setEntryClips] = useState<Map<number, EntryClips>>(new Map());
  const [when, setWhen] = useState<When>("now");
  const [atTime, setAtTime] = useState(() => {
    const d = new Date(Date.now() + 60 * 60 * 1000);
    return `${String(d.getHours()).padStart(2, "0")}:00`;
  });
  const [atDay, setAtDay] = useState(0);
  const [savingThumb, setSavingThumb] = useState(false);
  const input = useRef<HTMLInputElement>(null);

  const urls = useMemo(() => extractUrls(url), [url]);
  const multiLinks = urls.length > 1;

  // عند تغيّر الرابط: ننتظر نصف ثانية (حتى ينتهي اللصق/الكتابة) ثم نجلب معلوماته.
  // probeToken يمنع ردًّا قديمًا من الكتابة فوق رد أحدث.
  useEffect(() => {
    const clean = singleUrl(url);
    setStartError(null);
    setClips(null);
    if (!isHttpUrl(clean)) {
      probeToken.current++;
      wholeUrl.current = false;
      setProbe({ status: "idle" });
      return;
    }
    const token = ++probeToken.current;
    // «أعد المحاولة» (reprobe) يقرأ من جديد، وإلا فمعاينة حديثة للرابط نفسه (هنا أو في الريلز) تُعرض فورًا بلا yt-dlp (SPD)
    const fresh = reprobe !== seenReprobe.current;
    seenReprobe.current = reprobe;
    const known = fresh ? null : session.lastProbe?.url === clean ? session.lastProbe.info : cachedProbe(clean);
    if (known) {
      const info = known;
      session.lastProbe = { url: clean, info };
      wholeUrl.current = false;
      setSelected(firstPick(info));
      setPicked(new Set());
      setEntryClips(new Map());
      setProbe({ status: "ok", url: clean, info });
      return;
    }
    // رابط وصل كاملًا (لصق، الحافظة، السجلّ، زر الإصلاح) يُقرأ فورًا؛ والكتابة حرفًا حرفًا تنتظر نصف ثانية (SPD)
    const wait = wholeUrl.current || fresh ? 0 : 500;
    wholeUrl.current = false;
    const timer = setTimeout(async () => {
      setProbe({ status: "loading", url: clean, quick: null });
      void quickInfo(clean).then((quick) => {
        if (quick && token === probeToken.current) setProbe((p) => (p.status === "loading" ? { ...p, quick } : p));
      });
      try {
        const info = await probeShared(clean, { replace: true, fresh });
        session.lastProbe = { url: clean, info };
        if (token === probeToken.current) {
          setSelected(firstPick(info));
          setPicked(new Set());
          setEntryClips(new Map());
          setProbe({ status: "ok", url: clean, info });
        }
      } catch (e) {
        if (token === probeToken.current) setProbe({ status: "error", url: clean, error: asAppError(e) });
      }
    }, wait);
    return () => clearTimeout(timer);
  }, [session, url, reprobe]);

  // R3-U11: رابط نُزّل من قبل: سطر يقول متى وبأي صيغة، بدل إعادة كل شيء بلا تنبيه.
  // الحالة تحمل مفتاح الرابط الذي بُحث عنه، فلا يظهر سطر رابط قديم على رابط جديد
  const [already, setAlready] = useState<{ key: string; entry: HistoryEntry | null } | null>(null);
  const urlKey = isHttpUrl(singleUrl(url)) ? mediaKey(singleUrl(url)) : null;
  useEffect(() => {
    if (!urlKey) return;
    let live = true;
    api
      .getHistory()
      .then((list) => {
        if (!live) return;
        const hits = list.filter((e) => e.kind !== "convert" && mediaKey(e.url) === urlKey);
        const entry = hits.reduce<HistoryEntry | null>((a, e) => (!a || e.date > a.date ? e : a), null);
        setAlready({ key: urlKey, entry });
      })
      .catch(logError("getHistory"));
    return () => {
      live = false;
    };
  }, [urlKey]);
  const before = already && already.key === urlKey ? already.entry : null;

  // عدة روابط: نقرأ عنوان كل واحد وصورته (أول 10) بدل عرض الروابط نفسها (U-65، U-94)
  const [, bumpLinks] = useState(0);
  useEffect(() => {
    if (!multiLinks) return;
    urls.slice(0, BATCH_TITLES).forEach((u, i) => {
      if (session.links.has(u)) return;
      session.links.set(u, "loading");
      const show = (info: LinkInfo | "error" | null) => {
        if (info) session.links.set(u, info);
        else session.links.delete(u);
        bumpLinks((n) => n + 1);
      };
      // العنوان والصورة أولًا بطلب صغير. وعلى الهاتف يكفيان: كان yt-dlp كاملًا لكل رابط (ثوانٍ طويلة هناك)
      // ليُعرض عنوانه، ويزاحم التنزيلات نفسها
      void titleTurn(() => quickInfo(u)).then((q) => {
        if (q) show(q);
        if (q && isMobile) return;
        if (i >= BATCH_PREVIEW) return q ? undefined : show(null);
        linkTurn(() => probeShared(u)).then(show, () => q ?? show("error"));
      });
    });
  }, [multiLinks, urls, session]);

  // ثوانٍ منذ بدء قراءة الرابط (U-77)
  const [probeSecs, setProbeSecs] = useState(0);
  useEffect(() => {
    if (probe.status !== "loading") return;
    const started = Date.now();
    const timer = setInterval(() => setProbeSecs(Math.floor((Date.now() - started) / 1000)), 1000);
    return () => {
      clearInterval(timer);
      setProbeSecs(0);
    };
  }, [probe.status]);
  const cancelProbe = () => {
    probeToken.current++;
    setProbe({ status: "idle" });
    api.cancelProbe().catch(logError("cancelProbe"));
  };

  // رابط من السجلّ
  useEffect(() => {
    // نتجاهل رابطًا عالجناه من قبل (لا يعود بعد الانتقال بين التبويبات)
    if (props.inject && props.inject.n !== session.lastInject) {
      session.lastInject = props.inject.n;
      wholeUrl.current = true;
      setUrl(props.inject.url);
      // UXP-15: «نزّله مرة أخرى» من السجل أو ملف روابط: التركيز في الحقل، فيعمل Enter بعد الفحص كما يقول الدليل
      requestAnimationFrame(() => input.current?.focus());
    }
  }, [session, props.inject]);

  const urlRef = useRef(url);
  urlRef.current = url;
  const autoFill = (link: string) => {
    wholeUrl.current = true;
    setUrl(link);
    setStartedUrl(null);
    setAutoPasted(link);
  };
  useClipboardLink(s.clipboardOnFocus, () => !urlRef.current.trim(), autoFill);
  // مراقبة الحافظة أثناء العمل (إعداد منفصل): رابط جديد يُلصق في الحقل الفارغ، وإلا يبقى اقتراحًا
  const watched = props.clipUrl;
  const onClipDone = props.onClipDone;
  useEffect(() => {
    if (!watched || urlRef.current.trim()) return;
    const link = takeAutoLink(watched);
    if (link) autoFill(link);
    onClipDone();
  }, [watched, onClipDone]);

  // Ctrl+V في أي مكان من النافذة (خارج حقول الكتابة) يلصق في حقل الرابط
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      const target = e.target as HTMLElement | null;
      if (target?.closest("input, textarea, select, [contenteditable]")) return;
      // خلف نافذة حوار أو الاستوديو لا يُستبدل الرابط في الحقل
      if (document.querySelector('[aria-modal="true"]')) return;
      // e.code: مع لوحة المفاتيح العربية يكون الحرف «ر» لا «v»
      if ((e.ctrlKey || e.metaKey) && !e.altKey && e.code === "KeyV") {
        e.preventDefault();
        paste();
      }
    };
    document.addEventListener("keydown", onKey);
    return () => document.removeEventListener("keydown", onKey);
  }, []);

  // نتيجة رابط غير الذي في الحقل الآن كأنها لم تكن
  const shown: ProbeState = "url" in probe && probe.url !== singleUrl(url) ? { status: "idle" } : probe;
  const info = shown.status === "ok" && !multiLinks ? shown.info : null;
  const entries = info?.entries ?? null;
  const maxHeight = info?.heights[0];
  const duration = info && !entries && !info.isLive && info.duration ? info.duration : null;
  const activeClips = trimOn && duration ? (clips ?? [{ start: 0, end: duration }]) : null;
  const stemsOn = stems !== "off";
  const stemsLabel = stems === "music" ? t.stemsMusic : stems === "both" ? t.stemsBoth : t.stemsVoice;
  // العناصر المحدَّدة التي ستُزال منها الموسيقى
  const stemsCount = !entries || !stemsOn ? 0 : stemsScope === "all" ? selected.size : [...picked].filter((i) => selected.has(i)).length;
  const multi = !!activeClips && activeClips.length > 1;
  // الدمج يحتاج ffmpeg على الكمبيوتر؛ على الهاتف تُحفظ المقاطع ملفات منفصلة
  const willJoin = multi && joinClips;
  const original = !!info?.original;
  // فيديو واحد معروف العنوان: الخيارات وزر التنزيل يعملان قبل أن تكتمل القراءة
  const quick = shown.status === "loading" && !multiLinks ? shown.quick : null;
  const ready = !!info || !!quick || multiLinks;

  async function paste() {
    const found = await clipboardLinks();
    if (found) {
      wholeUrl.current = true;
      setUrl(found);
      return;
    }
    try {
      const text = await readText();
      wholeUrl.current = true;
      setUrl(extractUrls(text).join(" ") || text.trim());
    } catch {
      setStartError({ code: "clipboard" });
    }
  }

  /** R3-U16: كوكيز المتصفح تُحفظ (وتنتظر الحفظ فيقرؤها Rust) ثم يُعاد الفحص */
  async function useBrowserCookies(browser: string) {
    const patch = { cookiesMode: "browser", cookiesBrowser: browser } as const;
    update(patch);
    await api.saveSettings({ ...s, ...patch }).catch(logError("saveSettings"));
    setStartError(null);
    setReprobe((n) => n + 1);
  }

  async function fix(f: ErrorFix) {
    if (f === "cookies") return props.onOpenSettings("cookies");
    if (f === "ytdlp") {
      try {
        const r = await api.updateYtdlp();
        props.toast(r.updated ? t.updatedTo(r.version ?? "") : t.upToDate(r.version ?? ""));
      } catch (e) {
        setStartError(asAppError(e));
        return;
      }
    }
    setReprobe((n) => n + 1);
  }

  async function saveThumb() {
    if (!info || savingThumb) return;
    setSavingThumb(true);
    try {
      const path = await api.saveThumbnail(singleUrl(url));
      props.toast(
        t.toastThumbSaved,
        isMobile ? undefined : { label: t.show, run: () => api.revealFile(path).catch(logError("revealFile")) },
      );
    } catch (e) {
      setStartError(asAppError(e));
    } finally {
      setSavingThumb(false);
    }
  }

  async function start() {
    const clean = singleUrl(url);
    if (starting || (!multiLinks && !isHttpUrl(clean))) return;
    if (entries && selected.size === 0) return;
    setStarting(true);
    setStartError(null);
    const at = scheduledAt(when, atTime, new Date(), atDay);
    const plan = planDownloads({
      settings: { ...s, quality: effQuality },
      urls: multiLinks ? urls : [clean],
      info,
      quick,
      stills,
      stems,
      selected,
      stemsScope,
      picked,
      clips: activeClips,
      joinClips,
      entryClips,
      timeline,
      canTimeline: !isMobile,
      private: priv,
    });
    // كل طلب يُرسل حتى لو فشل غيره؛ نعرض أول خطأ
    let firstError: AppError | null = null;
    for (const d of plan) {
      try {
        await props.onStart(d.request, { title: d.title, thumbnail: d.thumbnail }, at);
      } catch (e) {
        firstError ??= asAppError(e);
      }
    }
    setStarting(false);
    if (firstError) return setStartError(firstError);
    // الرابط يبقى في الحقل (لتنزيله بصيغة أخرى مثلًا)، مع سطر يؤكّد الإضافة وزر «امسح» (U-10)
    setStartedUrl(clean);
    // خيارات لمرة واحدة تُصفَّر بعد كل تنزيل، كما يقول سطر «إضافات» (U-9)
    setTrimOn(false);
    setStems("off");
    setStills("off");
    setEntryClips(new Map());
    setWhen("now");
  }

  const clearUrl = () => {
    setUrl("");
    setStartedUrl(null);
    input.current?.focus();
  };

  const formatNote =
    s.kind === "video"
      ? s.videoFormat === "mov"
        ? t.movTooltip
        : null
      : ((
          { mp3: t.mp3Note, m4a: t.aacTooltip, "m4a-fast": t.m4aFastNote, wav: t.wavNote, original: t.audioOriginalTooltip } as Record<
            string,
            string
          >
        )[s.audioFormat] ?? null);
  const qualityLabel = (q: string) => (q === "best" ? t.best : q === "2160" ? "4K" : `${q}p`);
  // الدقة المختارة أعلى مما يوفّره الفيديو: نستعمل أقرب دقة أقل منها لهذا الرابط فقط،
  // ولا نغيّر الإعداد المحفوظ (U-13)
  const fellBack = s.kind === "video" && !!maxHeight && s.quality !== "best" && Number(s.quality) > maxHeight;
  const effQuality = fellBack ? (QUALITIES.find((q) => q !== "best" && Number(q) <= maxHeight!) ?? "best") : s.quality;
  // تحويل طويل بعد التنزيل: تنبيه واضح مع تقدير بالدقائق لا سطر باهت (U-14)
  const needsConvert =
    s.kind === "video" && s.editorReady && (s.quality === "best" || Number(s.quality) > 1080) && (maxHeight ?? 2160) > 1080;
  const convertMin = needsConvert
    ? convertMinutes(duration, Math.min(maxHeight ?? 2160, s.quality === "best" ? 4320 : Number(s.quality)))
    : null;
  const qualityHint =
    s.kind !== "video"
      ? null
      : fellBack
        ? t.qualityFellBack(qualityLabel(s.quality), qualityLabel(effQuality))
        : needsConvert
          ? t.qualityNeedsConvert + (convertMin ? " " + t.convertAbout(convertMin) : "")
          : null;
  const canStart = (multiLinks || isHttpUrl(singleUrl(url))) && !starting && !(entries && selected.size === 0);
  // اقتراح من مراقبة الحافظة حين يكون في الحقل رابط آخر (U-82)
  const clipSuggest = props.clipUrl && props.clipUrl !== singleUrl(url) ? props.clipUrl : null;

  // الحجم المتوقّع والمساحة الحرة (U-36، U-37، T-96)
  const clipFraction = activeClips && duration ? activeClips.reduce((n, c) => n + (c.end - c.start), 0) / duration : 1;
  const expected = info && !entries && !original ? estimateDownload(info, s.kind, effQuality, clipFraction) : null;
  const hasEstimate = expected != null;
  useEffect(() => {
    if (isMobile || !hasEstimate) return;
    let alive = true;
    api
      .freeSpace(props.outputDir)
      .then((f) => alive && setFree(f))
      .catch(() => alive && setFree(null));
    return () => {
      alive = false;
    };
    // المساحة لا تتغيّر مع كل خطوة من سحب حدّي القص: نسأل حين يظهر تقدير أو يتغيّر المجلد فقط
  }, [props.outputDir, hasEstimate]);
  const noRoom = expected != null && free != null && expected > free;
  const startCount = multiLinks ? urls.length : entries ? selected.size : 0;

  // ملخّص الإعداد الحالي: يظهر على سطر «الصيغة والجودة» المطويّ وعلى زر التنزيل،
  // فيعرف المستخدم ما سيحصل عليه دون أن يفتح الخيارات
  const formatName = s.kind === "video" ? s.videoFormat.toUpperCase() : audioName(t, s.audioFormat);
  const optionsSummary = // الدقة الفعلية لهذا الرابط لا المحفوظة: حين لا يوفّر الفيديو 1440 يُنزَّل 1080 ويُكتب 1080 (R2-3)
    (s.kind === "video" ? [t.video, formatName, qualityLabel(effQuality), s.editorReady && t.editorReady] : [t.audio, formatName])
      .filter(Boolean)
      .join(" · ");
  // موعد لغير اليوم: اليوم مع الساعة على الزر، لا الساعة وحدها (R2-41)
  const laterAt = when === "later" ? scheduledAt(when, atTime, new Date(), atDay) : null;
  const laterLabel =
    laterAt && new Date(laterAt).toDateString() !== new Date().toDateString()
      ? `${new Date(laterAt).toLocaleDateString(numLocale(lang), { weekday: "short" })} ${atTime}`
      : atTime;
  const buttonMeta = original
    ? null
    : [formatName, s.kind === "video" && qualityLabel(effQuality), when === "later" && laterLabel].filter(Boolean).join(" · ");

  // موجتا الرأس تتوقفان وهو خارج الشاشة (قائمة تنزيلات طويلة): لا تُرسم خلفية لا يراها أحد
  const heroRef = useRef<HTMLDivElement>(null);
  useEffect(() => {
    const el = heroRef.current;
    if (!el) return;
    const io = new IntersectionObserver(([e]) => el.toggleAttribute("data-idle", !e.isIntersecting));
    io.observe(el);
    return () => io.disconnect();
  }, []);

  return (
    <div className="card download-card">
      <Announce
        text={
          clipSuggest
            ? t.clipboardBanner
            : autoPasted && autoPasted === singleUrl(url) && !startedUrl
              ? t.pastedFromClipboard
              : probe.status === "loading" && !multiLinks && t.probeReading
        }
      />
      <div className="hero motif" ref={heroRef}>
        <div className="card-head">
          <h2>{t.pasteTitle}</h2>
          <p className="faint">{t.pasteSub}</p>
        </div>

        {clipSuggest && (
          <div className="clip-banner">
            <Icon name="link" size={16} />
            <span className="clip-banner-text">
              <b>{t.clipboardBanner}</b>
              <span className="ltr">{clipSuggest}</span>
            </span>
            <button
              className="btn btn-sm btn-primary"
              onClick={() => {
                wholeUrl.current = true;
                setUrl(clipSuggest);
                setStartedUrl(null);
                props.onClipDone();
              }}
            >
              {t.useLink}
            </button>
            <button className="btn btn-sm btn-ghost" onClick={() => props.onClipDone()}>
              {t.dismiss}
            </button>
          </div>
        )}

        <div className={`url-field ${shown.status === "error" || startError ? "has-error" : ""}`}>
          <Icon name="link" size={20} />
          <input
            ref={input}
            className="url-input ltr"
            placeholder={t.urlPlaceholder}
            value={url}
            spellCheck={false}
            autoComplete="off"
            autoCapitalize="none"
            autoCorrect="off"
            inputMode="url"
            enterKeyHint="go"
            aria-invalid={shown.status === "error" || !!startError || undefined}
            // قارئ الشاشة يسمع سبب الخطأ من الحقل نفسه، كما في تبويب الريلز (UXP-2)
            aria-describedby={(shown.status === "error" && !multiLinks) || startError ? "download-field-error" : undefined}
            autoFocus={!isMobile}
            onPaste={() => (wholeUrl.current = true)}
            onChange={(e) => {
              setUrl(e.target.value);
              setStartedUrl(null);
            }}
            // Enter يبدأ فقط بعد اكتمال المعاينة: لا تنزيل بخيارات لم يرها المستخدم بعد (U-1)
            onKeyDown={(e) => {
              if (e.key === "Enter" && !e.ctrlKey && (multiLinks || shown.status === "ok")) start();
              // Esc يمسح الرابط (R2-48)
              else if (e.key === "Escape" && url) {
                e.preventDefault();
                clearUrl();
              }
            }}
            aria-label={t.urlAria}
          />
          {url ? (
            <>
              <button className="url-action" onClick={clearUrl} title={t.clearLink} aria-label={t.clearLink}>
                <Icon name="x" size={20} />
              </button>
              {/* لاستبدال الرابط بلصقة واحدة، بلا مسح أولًا (U-81) */}
              <button className="url-action" onClick={paste} title={t.pasteReplace} aria-label={t.pasteReplace}>
                <Icon name="paste" size={20} />
              </button>
            </>
          ) : (
            <button className="url-action paste" onClick={paste} title={t.pasteTooltip}>
              <Icon name="paste" size={20} /> <span>{t.paste}</span>
            </button>
          )}
        </div>
        {autoPasted && autoPasted === singleUrl(url) && !startedUrl && (
          <div className="url-note clip-note">
            <Icon name="paste" size={16} /> <span className="grow">{t.pastedFromClipboard}</span>
            <button
              className="btn btn-sm btn-ghost"
              onClick={() => {
                setAutoPasted(null);
                clearUrl();
              }}
            >
              <Icon name="x" size={14} /> {t.removePasted}
            </button>
          </div>
        )}
        {startedUrl && startedUrl === singleUrl(url) && (
          <div className="url-note">
            <Icon name="check" size={16} /> <span className="grow">{t.addedToQueue}</span>
            <button className="btn btn-sm btn-ghost" onClick={clearUrl}>
              {t.clearLink}
            </button>
          </div>
        )}
      </div>

      {((shown.status === "error" && !multiLinks) || startError) && (
        <div id="download-field-error">
          {shown.status === "error" && !multiLinks && <ErrorBox error={shown.error} inline onFix={fix} onCookies={useBrowserCookies} />}
          {startError && <ErrorBox error={startError} inline onFix={fix} onCookies={useBrowserCookies} />}
        </div>
      )}
      {before && !multiLinks && (
        <div className="alert info already">
          <Icon name="history" size={16} />
          <span className="grow">
            {t.alreadyDownloaded(
              new Date(before.date).toLocaleDateString(numLocale(lang), { weekday: "long", day: "numeric", month: "long" }),
              before.meta,
            )}
          </span>
          {before.exists && !isMobile && (
            <button className="btn btn-sm" onClick={() => api.revealFile(before.file).catch(logError("revealFile"))}>
              <Icon name="folder" size={16} /> {t.showInFolder}
            </button>
          )}
        </div>
      )}
      {noRoom && (
        <div className="alert warn" role="alert">
          <Icon name="alert" size={16} />
          <span>{t.noRoom(formatBytes(t, expected!), formatBytes(t, free!))}</span>
        </div>
      )}

      {multiLinks && (
        <div className="link-list">
          <div className="faint">{t.multiLinks(urls.length)}</div>
          {urls.map((u) => {
            const li = session.links.get(u);
            const info = typeof li === "object" ? li : null;
            return (
              <div className="link-item" key={u} data-state={info ? "ok" : (li ?? "idle")}>
                {info?.thumbnail ? (
                  <img className="link-thumb" src={info.thumbnail} alt="" loading="lazy" referrerPolicy="no-referrer" decoding="async" />
                ) : (
                  <span className={`link-thumb ${li === "loading" ? "skeleton" : ""}`}>
                    <Icon name={li === "error" ? "alert" : "link"} size={16} />
                  </span>
                )}
                {info ? (
                  <span className="link-text">
                    <span className="link-title" dir="auto" title={info.title}>
                      {info.title}
                    </span>
                    <span className="faint link-meta" title={u}>
                      {[info.site, formatDuration(info.duration), info.entries && t.plItems(info.entries.length)]
                        .filter(Boolean)
                        .join(" · ")}
                    </span>
                  </span>
                ) : (
                  <span className="ltr" title={u}>
                    {u}
                  </span>
                )}
                <button
                  className="icon-btn sm"
                  aria-label={`${t.removeLink}: ${info?.title ?? u}`}
                  title={t.removeLink}
                  onClick={() => {
                    setUrl(urls.filter((x) => x !== u).join(" "));
                    // الزر يختفي بنقرته (وآخر رابط يُخفي القائمة كلها): التركيز إلى حقل الروابط
                    requestAnimationFrame(() => input.current?.focus());
                  }}
                >
                  <Icon name="x" size={16} />
                </button>
              </div>
            );
          })}
        </div>
      )}

      {probe.status === "loading" && !multiLinks && (
        <div className="preview" aria-busy="true">
          {quick?.thumbnail ? (
            <img
              className="thumb"
              src={quick.thumbnail}
              alt=""
              referrerPolicy="no-referrer"
              decoding="async"
              onError={(e) => (e.currentTarget.style.visibility = "hidden")}
            />
          ) : (
            <div className="thumb skeleton" />
          )}
          <div className="grow stack-2">
            {quick ? (
              <div className="preview-title selectable" dir="auto">
                {quick.title}
              </div>
            ) : (
              <div className="skeleton skeleton-title" />
            )}
            {/* بشكل المعاينة الحقيقية: عنوان ثم شارات (D-52) */}
            <div className="meta-tags">
              {quick?.uploader ? (
                <span className="meta-tag" dir="auto">
                  {quick.uploader}
                </span>
              ) : (
                <span className="skeleton skeleton-tag" />
              )}
              <span className="skeleton skeleton-tag" />
              <span className="skeleton skeleton-tag" />
            </div>
            {/* نص صريح وعدّاد بدل هيكل رمادي فقط (U-77)، وإلغاء لمعاينة عالقة (U-78) */}
            <div className="faint probe-wait">
              {quick ? t.probeDetails : t.probeReading}
              {probeSecs >= 3 && <span className="ltr-num"> {t.probeSecs(probeSecs)}</span>}
            </div>
          </div>
          <button className="btn btn-sm btn-ghost" onClick={cancelProbe}>
            {t.cancel}
          </button>
        </div>
      )}

      {info && (
        <div className="preview">
          {info.thumbnail ? (
            <img
              className="thumb"
              src={info.thumbnail}
              alt=""
              referrerPolicy="no-referrer"
              decoding="async"
              // صورة محجوبة أو منتهية: مربع فارغ بدل أيقونة صورة مكسورة (R2-54)
              onError={(e) => (e.currentTarget.style.visibility = "hidden")}
            />
          ) : (
            <div className="thumb" />
          )}
          <div className="preview-body">
            <div className="preview-title selectable" dir="auto">
              {info.title}
            </div>
            {/* شارات منفصلة بدل سطر واحد بنقاط فاصلة (D-74) */}
            <div className="meta-tags">
              {(entries
                ? [t.plItems(entries.length), info.uploader, info.site]
                : [info.uploader, formatDuration(info.duration), info.site, maxHeight ? t.upTo(maxHeight) : null]
              )
                .filter(Boolean)
                .map((x, i) => (
                  <span key={i} className="meta-tag" dir="auto">
                    {x}
                  </span>
                ))}
            </div>
            {info.thumbnail && !entries && (
              <button className="btn btn-sm preview-action" onClick={saveThumb} disabled={savingThumb}>
                <Icon name="image" size={16} /> {t.saveThumb}
              </button>
            )}
          </div>
        </div>
      )}

      {entries && info?.site === "Spotify" && (
        <div className="alert info">
          <Icon name="music" size={16} />
          <span>{t.spotifyHint}</span>
        </div>
      )}
      {original && (
        <div className="alert info">
          <Icon name="file" size={16} />
          <span>{t.driveHint}</span>
        </div>
      )}

      {entries && (
        <PlaylistPanel
          entries={entries}
          selected={selected}
          onSelected={setSelected}
          pickLabel={stemsOn && stemsScope === "pick" ? stemsLabel : null}
          picked={picked}
          onPicked={setPicked}
          clips={entryClips}
          onClips={(i, v) =>
            setEntryClips((m) => {
              const next = new Map(m);
              if (v) next.set(i, v);
              else next.delete(i);
              return next;
            })
          }
        />
      )}
      {/* أين تذهب العناصر (F-56) */}
      {entries && info?.title && <div className="faint mt-2">{t.plFolderNote(info.title)}</div>}

      {!ready && (
        <div className="faint options-locked">
          {/* بعد فحص فشل الرابط موجود: «الصق رابطًا أولًا» كان يناقض ما في الحقل (UXP-1) */}
          <Icon name="info" size={16} /> {shown.status === "error" ? t.pasteFixFirst : t.pasteFirst}
        </div>
      )}
      <div className={`options-wrap ${ready ? "" : "locked"}`} inert={!ready || undefined}>
        {!original && <h3 className="form-section">{t.secFile}</h3>}
        {!original && (
          <details className="extras options-box">
            <summary>
              <Icon name="film" size={16} /> <span className="summary-label">{t.optionsLabel}</span>
              <span className="extras-count">{optionsSummary}</span>
              <Icon name="chevron" size={16} />
            </summary>
            <div className="options">
              <div>
                <span className="field-label">{t.kind}</span>
                <Segmented<Kind>
                  label={t.kind}
                  value={s.kind}
                  onChange={(kind) => update({ kind })}
                  options={[
                    {
                      value: "video",
                      label: (
                        <>
                          <Icon name="film" size={16} /> {t.video}
                        </>
                      ),
                    },
                    {
                      value: "audio",
                      label: (
                        <>
                          <Icon name="music" size={16} /> {t.audio}
                        </>
                      ),
                    },
                  ]}
                />
              </div>

              <div>
                <span className="field-label">{t.format}</span>
                <SlideSwitch id={s.kind} index={s.kind === "video" ? 0 : 1} distance={28}>
                  {s.kind === "video" ? (
                    <Segmented<VideoFormat>
                      label={t.format}
                      value={s.videoFormat}
                      onChange={(videoFormat) => update({ videoFormat })}
                      options={[
                        { value: "mp4", label: "MP4", title: t.mp4Tooltip },
                        { value: "mov", label: "MOV", title: t.movTooltip },
                      ]}
                    />
                  ) : (
                    <Segmented<AudioFormat>
                      label={t.format}
                      value={s.audioFormat}
                      onChange={(audioFormat) => update({ audioFormat })}
                      options={[
                        { value: "mp3", label: "MP3" },
                        { value: "m4a", label: "AAC", title: t.aacTooltip },
                        { value: "m4a-fast", label: t.m4aFast, title: t.m4aFastNote },
                        { value: "wav", label: "WAV" },
                        { value: "original", label: t.audioOriginal, title: t.audioOriginalTooltip },
                      ]}
                    />
                  )}
                </SlideSwitch>
                {/* الشرح ظاهرًا لا في title فقط، فالهاتف لا يعرض title (F-24، F-25) */}
                {formatNote && <div className="faint mt-2">{formatNote}</div>}
              </div>

              <div className="collapse slide-x" data-open={s.kind === "video"} inert={!(s.kind === "video") || undefined}>
                <div>
                  <div className="video-only">
                    <div>
                      <span className="field-label">{t.quality}</span>
                      <Segmented<string>
                        label={t.quality}
                        value={effQuality}
                        onChange={(quality) => update({ quality })}
                        options={QUALITIES.map((q) => ({
                          value: q,
                          label: qualityLabel(q),
                          title: q === "best" ? t.bestTooltip : undefined,
                          // بعد جلب معلومات الرابط: نعطّل الدقات الأعلى من المتاح
                          disabled: q !== "best" && maxHeight != null && Number(q) > maxHeight,
                        }))}
                      />
                      {qualityHint && <div className={`mt-2 ${fellBack || needsConvert ? "warn-text" : "muted"}`}>{qualityHint}</div>}
                    </div>
                    {
                      <div>
                        <Toggle
                          checked={s.editorReady}
                          onChange={(editorReady) => update({ editorReady })}
                          title={t.editorReady}
                          hint={t.editorReadyHint}
                        />
                      </div>
                    }
                  </div>
                </div>
              </div>
            </div>
          </details>
        )}
        {/* التنبيه يبقى ظاهرًا حتى لو كانت الخيارات مطويّة */}
        {qualityHint && !original && <div className={`quality-hint ${needsConvert ? "warn-text" : "muted"}`}>{qualityHint}</div>}

        {info && !entries && <h3 className="form-section">{t.secPart}</h3>}
        {info && !entries && (
          <div className="trim-box">
            <Toggle
              checked={trimOn && !info.isLive}
              onChange={setTrimOn}
              title={t.trimToggle}
              hint={info.isLive ? `${t.trimLive} ${t.liveNote}` : t.trimHint}
            />
            <div className="collapse" data-open={!!activeClips} inert={!activeClips || undefined}>
              <div>
                {activeClips && duration && (
                  <ClipEditor
                    duration={duration}
                    clips={activeClips}
                    onClips={setClips}
                    join={joinClips}
                    onJoin={setJoinClips}
                    previewUrl={info.previewUrl}
                    poster={info.thumbnail}
                  />
                )}
                {multi && !willJoin && !isMobile && s.kind === "video" && (
                  <div className="mt-3">
                    <Toggle checked={timeline} onChange={setTimeline} title={t.timelineToggle} hint={t.timelineHint} />
                  </div>
                )}
              </div>
            </div>
          </div>
        )}

        {/* ---------- إضافات: ترجمة، صورة، معلومات المصدر، لقطات ---------- */}
        <ExtrasPanel
          settings={s}
          update={update}
          video={info && !entries ? info : null}
          original={original}
          stills={stills}
          onStills={setStills}
          more={[stems !== "off" && t.stemsShort, when === "later" && t.scheduleShort, s.rateLimitKb > 0 && t.speedLimit(s.rateLimitKb)]}
        >
          {!original && (
            <StemsRow
              stems={stems}
              onStems={setStems}
              playlist={!!entries}
              scope={stemsScope}
              onScope={setStemsScope}
              count={stemsCount}
              selected={selected.size}
            />
          )}
          <ScheduleRow when={when} onWhen={setWhen} atTime={atTime} onAtTime={setAtTime} atDay={atDay} onAtDay={setAtDay} />
          {/* حد السرعة هنا أيضًا: يُحتاج أثناء مكالمة فيديو، لا في الإعدادات (U-56) */}
          <div className="rate-row">
            <span className="field-label">{t.rateLimit}</span>
            <Segmented<string>
              label={t.rateLimit}
              value={String(s.rateLimitKb)}
              onChange={(v) => update({ rateLimitKb: Number(v) })}
              options={RATES.map((r) => ({ value: String(r), label: r ? t.speedLimit(r) : t.rateOff }))}
            />
          </div>
        </ExtrasPanel>
      </div>

      <div className="action-row">
        {isMobile ? (
          <div className="save-to">
            <Icon name="folder" size={16} />
            <span className="path ltr">{mobileSaveDir(s)}</span>
          </div>
        ) : (
          <FolderPicker
            current={props.outputDir}
            recent={s.recentDirs}
            onPick={props.onPickDir}
            onChoose={props.onChooseDir}
            onForget={(d) => update({ recentDirs: s.recentDirs.filter((x) => x !== d) })}
            sub={
              [s.kindFolders && (s.kind === "audio" ? "Audio" : "Video"), s.siteFolders && (info?.site ?? t.siteFolderAny)]
                .filter(Boolean)
                .join("/") || null
            }
          />
        )}
        {/* بعد منتقي المجلد: ظهوره مع أول مشروع لا يُزيح المجلد من مكانه (D-77) */}
        <ProjectPicker settings={s} update={update} toast={props.toast} />
        <span className="spacer" />
        {expected != null && (
          <span className="estimate ltr-num" title={t.estimateHint}>
            <span key={formatBytes(t, expected)} className="roll">
              {t.estimate(formatBytes(t, expected))}
            </span>
          </span>
        )}
        {/* رابط فيديو واحد: تحليل مواضيعه قبل تنزيله، بلا تنزيل الفيديو */}
        {props.onAnalyze && info && duration && (
          <button
            className="btn reels-btn"
            onClick={() =>
              props.onAnalyze!(
                urls[0] ?? url.trim(),
                info.title,
                info.thumbnail,
                activeClips?.length === 1 ? [activeClips[0].start, activeClips[0].end] : null,
              )
            }
            title={t.analyzeVideoHint}
          >
            <Icon name="scissors" /> {t.analyzeVideo}
          </button>
        )}
        <button type="button" className="chip-btn" aria-pressed={priv} title={t.privateHint} onClick={togglePrivate}>
          <Icon name={priv ? "eyeOff" : "eye"} size={16} /> {t.privateLabel}
        </button>
        <button className="btn btn-primary btn-lg download-btn" data-primary disabled={!canStart} onClick={start}>
          <Icon name={when === "later" ? "clock" : "download"} />
          <span className="download-btn-text">
            <span>{startCount ? t.downloadN(startCount) : t.download}</span>
            {buttonMeta && <small className={s.kind === "video" ? "ltr" : undefined}>{buttonMeta}</small>}
          </span>
        </button>
      </div>
      {priv && <Hint className="mt-2" icon="eyeOff" text={when === "later" ? `${t.privateHint} ${t.privateLater}` : t.privateHint} />}
    </div>
  );
});
