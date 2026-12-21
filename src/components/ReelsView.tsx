import { Announce } from "./Announce";
import {
  cleanReelsOptions,
  localMediaPath,
  maxAbove,
  minBelow,
  REEL_MAX,
  REEL_MIN,
  SILENCE_DB,
  SILENCE_MIN,
  SILENCE_PAD,
  SILENCE_PAD_BEFORE,
  singleVideoUrl,
  type ReelsOptions,
} from "../reels";
import { open } from "@tauri-apps/plugin-dialog";
import { readText } from "@tauri-apps/plugin-clipboard-manager";
import { useEffect, useRef, useState, type CSSProperties } from "react";
import { api, asAppError, type AppError, type MediaInfo, type ProbeInfo, type QuickInfo, type Settings } from "../api";
import { cachedProbe, probeShared, quickInfo } from "../probeCache";
import { clipboardLinks, takeAutoLink, useClipboardLink } from "../clipboardLink";
import { extractUrls, formatDuration, formatEta, isHttpUrl } from "../format";
import { errorText, useI18n } from "../i18n";
import { logError } from "../log";
import { MEDIA_EXTENSIONS } from "../mediaExt";
import { memoView } from "../stable";
import { REELS_PACK } from "../studio";
import type { Toast } from "../toast";
import { ErrorBox, type ErrorFix } from "./ErrorBox";
import { Hint } from "./Hint";
import { Icon, type IconName } from "./Icon";
import { LineWords } from "./LineWords";
import { Pick } from "./Pick";
import { Toggle } from "./Segmented";

export type Range = [number, number];
export type { ReelsOptions };

/** ما يُحلَّل: رابط أو ملف، ومعه ما عُرف عنه */
export type ReelsSource = { kind: "url"; url: string } | { kind: "file"; path: string };

export const reelsDefaults = (): ReelsOptions => ({
  reelMin: 15,
  reelMax: 90,
  lineWords: REELS_PACK.maxWords,
  pack: false,
  removeMusic: false,
  alignSpeech: false,
  silenceDb: null,
  silenceMin: 0.6,
  silencePad: 0.15,
  silencePadBefore: null,
});

/** خيارات «الوقفات والتوقيت»: مطويّة، فيُقال في عنوانها إن تغيّرت عن الأصل ويُعاد ضبطها بزر */
const ADVANCED = ["silenceDb", "silenceMin", "silencePad", "silencePadBefore", "alignSpeech"] as const;

const OPTS_KEY = "khama-reels-opts";
function readOpts(): ReelsOptions {
  try {
    return cleanReelsOptions(JSON.parse(localStorage.getItem(OPTS_KEY) || "{}"), reelsDefaults());
  } catch {
    return reelsDefaults();
  }
}

type Preview =
  | { status: "idle" }
  | { status: "loading"; quick?: QuickInfo }
  /** قائمة تشغيل: التقسيم لفيديو واحد */
  | { status: "playlist" }
  | {
      status: "ok";
      title: string;
      thumb?: string | null;
      duration?: number | null;
      site?: string | null;
      /** بث مباشر: لا نهاية يُحلَّل حتى بلوغها */
      live?: boolean;
      /** ملف بلا مسار صوت: لا كلام يُقسَّم */
      silent?: boolean;
    }
  | { status: "error"; error: AppError };

/** ما يبقى عند الانتقال بين التبويبات */
export interface ReelsSession {
  text: string;
  file: string | null;
  range: Range | null;
  lastInject: number;
  /** آخر معاينة نجحت ومفتاح مصدرها: الرجوع إلى التبويب لا يعيد قراءة الرابط ولا يومض «جارٍ القراءة» */
  preview?: { key: string; value: Preview };
  /** «الوقفات والتوقيت» مفتوحة */
  advanced?: boolean;
}

export interface ReelsStart {
  source: ReelsSource;
  title: string;
  thumbnail?: string | null;
  range: Range | null;
  opts: ReelsOptions;
}

const baseName = (p: string) => p.split(/[\\/]/).pop() ?? p;

/** صورة الفيديو، أو مكانها فارغًا إن لم تُحمَّل (رابط صورة انتهى أو حُجب): بدل أيقونة صورة مكسورة */
function Thumb({ src }: { src?: string | null }) {
  const [broken, setBroken] = useState<string | null>(null);
  return src && broken !== src ? (
    <img className="reels-thumb" src={src} alt="" decoding="async" onError={() => setBroken(src)} />
  ) : (
    <span className="reels-thumb" aria-hidden="true" />
  );
}

/** آخر تحليل بدأ من هذه الشاشة كما يظهر فوقها: تقدّمه، ثم ما وُجد وزر الاستوديو */
export interface ReelsProject {
  title: string;
  thumbnail?: string | null;
  active: boolean;
  /** ينتظر دوره خلف عملية ثقيلة أخرى */
  queued?: boolean;
  percent?: number;
  /** الوقت الباقي (ث) إن عُرف */
  eta?: number | null;
  failed: boolean;
  /** سبب الفشل كما على البطاقة */
  error?: AppError;
  topics: number;
  fit: number;
  /** مدة الريل التي صُنّفت بها مواضيعه (ث) */
  reel?: Range;
  /** حال المهمة الآن (preparing، downloading، separating، analyzing): المرحلة الجارية تُذكر بدل سطر واحد */
  state?: string;
}

/**
 * قسم الريلز: رابط أو ملف ← مواضيع تصلح ريلز ← الاستوديو ← باقة جاهزة بترجمة.
 * الرابط لا يُنزَّل كاملًا: يُقرأ صوته أو ترجمته فقط، وعند التصدير يُنزَّل مدى كل مقطع
 */
export const ReelsView = memoView(function ReelsView(props: {
  project?: ReelsProject | null;
  onOpenStudio?: () => void;
  /** إلغاء التحليل الجاري وإعادته بعد فشله، من لوحة المشروع نفسها */
  onCancelProject?: () => void;
  onRetryProject?: () => void;
  /** يخفي لوحة المشروع المنتهي أو الفاشل (المهمة نفسها تبقى). كانت تبقى فوق الشاشة إلى التحليل التالي */
  onHideProject?: () => void;
  /** يعيد تصنيف مواضيع المشروع المنتهي بمدة ريل أخرى (حساب في الواجهة، بلا تحليل جديد) */
  onProjectReel?: (reel: Range) => void;
  settings: Settings;
  /** إصلاح خطأ المعاينة كما في شاشة التنزيل: كوكيز المتصفح، تحديث yt-dlp، والإعدادات */
  update?: (patch: Partial<Settings>) => void;
  onOpenSettings?: (section: string) => void;
  toast?: Toast;
  session: ReelsSession;
  inject: { source: string; title?: string; thumbnail?: string | null; range?: Range | null; n: number } | null;
  onStart: (r: ReelsStart) => Promise<void>;
}) {
  const { t } = useI18n();
  const { session } = props;
  const [text, setText] = useState(session.text);
  /** النص التالي وصل كاملًا (لصق، إفلات، الحافظة، رابط من خارج الشاشة): يُقرأ بلا انتظار */
  const wholeText = useRef(false);
  const [file, setFile] = useState<string | null>(session.file);
  const [range, setRange] = useState<Range | null>(session.range);
  const [opts, setOpts] = useState<ReelsOptions>(readOpts);
  const [preview, setPreview] = useState<Preview>({ status: "idle" });
  const [autoPasted, setAutoPasted] = useState<string | null>(null);
  const [starting, setStarting] = useState(false);
  const [error, setError] = useState<AppError | null>(null);
  const input = useRef<HTMLInputElement>(null);
  const known = useRef<{ title?: string; thumbnail?: string | null } | null>(null);

  useEffect(() => {
    session.text = text;
    session.file = file;
    session.range = range;
  }, [session, text, file, range]);
  const set = (patch: Partial<ReelsOptions>) =>
    setOpts((o) => {
      const next = { ...o, ...patch };
      try {
        localStorage.setItem(OPTS_KEY, JSON.stringify(next));
      } catch {
        /* بلا تخزين: تبقى حتى الإغلاق */
      }
      return next;
    });

  /** مصدر جديد في الحقل: ما عُرف عن السابق وخطؤه لا يبقيان معه */
  const fresh = () => {
    setRange(null);
    setAutoPasted(null);
    setError(null);
    known.current = null;
  };

  // من زر «مقاطع ريلز» في التنزيل، أو ملف أُفلت هنا
  useEffect(() => {
    const inj = props.inject;
    if (!inj || inj.n === session.lastInject) return;
    session.lastInject = inj.n;
    known.current = { title: inj.title, thumbnail: inj.thumbnail };
    setRange(inj.range ?? null);
    setAutoPasted(null);
    setError(null);
    if (isHttpUrl(inj.source)) {
      setFile(null);
      wholeText.current = true;
      setText(inj.source);
    } else {
      setText("");
      setFile(inj.source);
    }
  }, [props.inject, session]);

  const textRef = useRef(text);
  textRef.current = text;
  const fileRef = useRef(file);
  fileRef.current = file;
  useClipboardLink(
    props.settings.clipboardOnFocus,
    () => !textRef.current.trim() && !fileRef.current,
    (link) => {
      // رابط واحد: التقسيم لملف واحد في كل مرة
      const one = link.split(" ")[0];
      fresh();
      wholeText.current = true;
      setText(one);
      setAutoPasted(one);
    },
  );

  // مسار ملف لُصق في حقل الرابط («نسخ كمسار» في ويندوز، أو file:///) يُقسَّم كملف اختير
  const typedPath = file ? null : localMediaPath(text, MEDIA_EXTENSIONS);
  const path = file ?? typedPath;
  const links = path ? [] : extractUrls(text);
  // فيديو داخل قائمة تشغيل: الفيديو وحده (القسم لفيديو واحد)
  const url = links[0] ? singleVideoUrl(links[0]) : null;
  const sourceKey = path ? `file:${path}` : url ? `url:${url}` : "";
  const sourceKeyRef = useRef(sourceKey);
  sourceKeyRef.current = sourceKey;
  // زر الإصلاح تحت خطأ المعاينة يعيد قراءة المصدر نفسه (الخطأ لا يُحفظ في الجلسة، فلا شيء يتخطاه)
  const [reprobe, setReprobe] = useState(0);
  const seenReprobe = useRef(0);
  // معاينة ما سيُقسَّم: عنوان الرابط وصورته ومدته، أو مدة الملف
  useEffect(() => {
    let alive = true;
    const keep = (p: Preview) => {
      if (!alive) return;
      setPreview(p);
      if (p.status === "ok" || p.status === "playlist") session.preview = { key: sourceKey, value: p };
    };
    if (!sourceKey) {
      setPreview({ status: "idle" });
      return;
    }
    // رجوع إلى التبويب والمصدر نفسه: المعاينة المحفوظة بدل قراءة جديدة
    // «أعد المحاولة» يقرأ من جديد
    const again = reprobe !== seenReprobe.current;
    seenReprobe.current = reprobe;
    const whole = wholeText.current;
    wholeText.current = false;
    if (!again && session.preview?.key === sourceKey) {
      setPreview(session.preview.value);
      return;
    }
    const fromProbe = (p: ProbeInfo) => {
      if (p.entries?.length) keep({ status: "playlist" });
      else keep({ status: "ok", title: p.title, thumb: p.thumbnail, duration: p.duration, site: p.site, live: p.isLive });
    };
    // الرابط نفسه عوين في التنزيل أو هنا قبل قليل: يُعرض فورًا بلا yt-dlp (SPD)
    const known = !again && !path && url ? cachedProbe(url) : null;
    if (known) {
      fromProbe(known);
      return;
    }
    setPreview({ status: "loading" });
    const read = () =>
      path
        ? api
            .analyzeFile(path)
            .then((m: MediaInfo) =>
              keep({ status: "ok", title: m.name, thumb: m.thumbnail, duration: m.duration, silent: !m.audio.length }),
            )
        : (void quickInfo(url!).then((q) => {
            if (q && alive) setPreview((p) => (p.status === "loading" ? { ...p, quick: q } : p));
          }),
          probeShared(url!, { replace: true, fresh: again }).then(fromProbe));
    // ملف اختير أو رابط لُصق أو أُفلت يُقرأ فورًا، وما يُكتب حرفًا حرفًا بعد توقف قصير (لا قراءة لكل حرف، SPD)
    const wait = file || whole || again ? 0 : 400;
    const timer = setTimeout(() => read().catch((e) => alive && setPreview({ status: "error", error: asAppError(e) })), wait);
    return () => {
      alive = false;
      clearTimeout(timer);
    };
    // المفتاح يكفي: path وurl منه
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [sourceKey, session, reprobe]);

  const source: ReelsSource | null = path ? { kind: "file", path } : url ? { kind: "url", url } : null;
  const playlist = preview.status === "playlist";
  const ok = preview.status === "ok" ? preview : null;
  // ما يمنع البدء: بث لم ينتهِ، أو ملف بلا صوت (التحليل يفشل بعد انتظار)
  const blocked = playlist || !!ok?.live || !!ok?.silent;
  const canStart = !!source && !starting && !blocked;
  // أقصر من أقصر ريل: كل موضوع سيُعلَّم «لا يصلح». تنبيه لا منع (المدة المقروءة قد لا تكون دقيقة)
  // مدى يغطي الفيديو كله («مقاطع ريلز» والقص مفتوح بلا تغيير): الفيديو كله، لا «من 0:00 إلى آخره فقط»
  const span = range && ok?.duration && range[0] <= 0.5 && range[1] >= ok.duration - 0.5 ? null : range;
  const length = span ? span[1] - span[0] : ok?.duration;
  const tooShort = !!length && !ok?.live && length < opts.reelMin;
  const trimmed = text.trim();
  const advancedChanged = ADVANCED.some((k) => opts[k] !== reelsDefaults()[k]);
  // نص ليس رابطًا ولا مسار ملف: يُقال ذلك بدل زر معطّل بلا سبب. بداية رابط تُكتب الآن ليست خطأ بعد
  const notLink = !!trimmed && !source && !/^(h(t(t(p(s?(:\/{0,2})?)?)?)?)?|w(w(w\.?)?)?)$/i.test(trimmed);

  // يعود التركيز إلى حقل الرابط بعد «مسح» أو «ابدأ»: الحقل لا يُرسم وشريحة الملف ظاهرة، فيُركَّز بعد الرسم
  const focusInput = useRef(false);
  useEffect(() => {
    if (!focusInput.current || file) return;
    focusInput.current = false;
    input.current?.focus();
  });
  // UXP-19: «إلغاء» في لوحة المشروع كان يوقف تحليلًا طويلًا (whisper) بنقرة واحدة ثم تختفي اللوحة:
  // الضغطة الأولى تطلب تأكيدًا كبطاقات المهام (U-28)، وبعد الإلغاء أو الإخفاء يعود التركيز إلى حقل الرابط
  const [cancelArmed, setCancelArmed] = useState(false);
  useEffect(() => {
    if (!cancelArmed) return;
    const tm = window.setTimeout(() => setCancelArmed(false), 3000);
    return () => window.clearTimeout(tm);
  }, [cancelArmed]);
  /** ما بدأ أو مُسح لا يعود من الحافظة عند الرجوع إلى النافذة (ولو لصقه المستخدم بنفسه) */
  const markSeen = () => {
    // ما لصقته خامة مسجَّل كاملًا (قد يكون في الحافظة أكثر من رابط): استبداله بالأول يعيد لصقه
    if (links[0] && links[0] !== autoPasted) takeAutoLink(links[0]);
  };

  const clear = () => {
    markSeen();
    setText("");
    setFile(null);
    fresh();
    focusInput.current = true;
  };
  async function paste() {
    const found = await clipboardLinks();
    let next = found?.split(" ")[0] ?? null;
    if (!next) {
      // بلا رابط: نص الحافظة كما هو (مسار ملف منسوخ يُقبل، ونص آخر يقال إنه ليس رابطًا) بدل لا شيء
      try {
        next = (await readText()).trim();
      } catch {
        setError({ code: "clipboard" });
        return;
      }
    }
    if (!next) return;
    takeText(next);
  }
  /** نص لُصق أو أُفلت في الحقل: مسار ملف يصير شريحة الملف (كما لو اختير)، وغيره يبقى نصًا */
  function takeText(next: string) {
    const p = localMediaPath(next, MEDIA_EXTENSIONS);
    wholeText.current = true;
    setFile(p);
    setText(p ? "" : next);
    fresh();
  }
  const pasteRef = useRef(paste);
  pasteRef.current = paste;
  // Ctrl+V في أي مكان من التبويب (خارج حقول الكتابة) يلصق في حقل الرابط، كما في التنزيل
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      const target = e.target as HTMLElement | null;
      if (target?.closest("input, textarea, select, [contenteditable]")) return;
      // خلف نافذة حوار أو الاستوديو لا يُستبدل ما في الحقل
      if (document.querySelector('[aria-modal="true"]') || document.body.classList.contains("studio-open")) return;
      // e.code: مع لوحة المفاتيح العربية يكون الحرف «ر» لا «v»
      if ((e.ctrlKey || e.metaKey) && !e.altKey && !e.shiftKey && e.code === "KeyV") {
        e.preventDefault();
        void pasteRef.current();
      }
    };
    document.addEventListener("keydown", onKey);
    return () => document.removeEventListener("keydown", onKey);
  }, []);
  async function chooseFile() {
    const p = await open({ multiple: false, filters: [{ name: t.reelsFileFilter, extensions: MEDIA_EXTENSIONS }] }).catch(() => null);
    if (typeof p === "string") {
      setFile(p);
      setText("");
      fresh();
    }
  }
  /** يحدّث yt-dlp ويقول النتيجة، أو يعيد الخطأ */
  async function updateYtdlp(): Promise<AppError | null> {
    try {
      const r = await api.updateYtdlp();
      props.toast?.(r.updated ? t.updatedTo(r.version ?? "") : t.upToDate(r.version ?? ""));
      return null;
    } catch (e) {
      return asAppError(e);
    }
  }
  async function fixPreview(f: ErrorFix) {
    if (f === "cookies") return props.onOpenSettings?.("cookies");
    const err = f === "ytdlp" ? await updateYtdlp() : null;
    if (err) setPreview({ status: "error", error: err });
    else setReprobe((n) => n + 1);
  }
  /** زر الإصلاح تحت خطأ البدء (RV-67)، كخطأ المعاينة: «أعد المحاولة» يبدأ من جديد، وتحديث yt-dlp ثم البدء */
  async function fixStart(f: ErrorFix) {
    if (f === "cookies") return props.onOpenSettings?.("cookies");
    const err = f === "ytdlp" ? await updateYtdlp() : null;
    if (err) setError(err);
    else await start();
  }

  async function saveCookies(browser: string) {
    const patch = { cookiesMode: "browser", cookiesBrowser: browser } as const;
    props.update?.(patch);
    await api.saveSettings({ ...props.settings, ...patch }).catch(logError("saveSettings"));
  }
  async function browserCookies(browser: string) {
    await saveCookies(browser);
    setReprobe((n) => n + 1);
  }

  async function start() {
    if (!source || !canStart) return;
    setStarting(true);
    setError(null);
    const title = ok ? ok.title : (known.current?.title ?? (path ? baseName(path) : (url ?? "")));
    const thumbnail = ok ? ok.thumb : known.current?.thumbnail;
    const started = sourceKey;
    try {
      await props.onStart({ source, title, thumbnail, range: span, opts });
      markSeen();
      // مصدر آخر لُصق أو اختير أثناء «جارٍ البدء» (RV-69): يبقى في الحقل، وكان يُمسح مع ما بدأ
      if (sourceKeyRef.current !== started) return;
      // الجلسة مباشرة لا عبر الأثر: من ترك التبويب أثناء «جارٍ البدء» كان يجد الرابط في الحقل بعد أن بدأ تحليله
      Object.assign(session, { text: "", file: null, range: null });
      focusInput.current = true;
      setText("");
      setFile(null);
      fresh();
    } catch (e) {
      setError(asAppError(e));
    } finally {
      setStarting(false);
    }
  }

  const steps: { icon: IconName; title: string; text: string }[] = [
    { icon: "link", title: t.reelsStep1, text: t.reelsStep1Text },
    { icon: "list", title: t.reelsStep2, text: t.reelsStep2Text },
    { icon: "timeline", title: t.reelsStep3, text: t.reelsStep3Text },
    { icon: "captions", title: t.reelsStep4, text: t.reelsStep4Text },
  ];

  const project = props.project;
  const pct = project?.percent;
  const projectLine = !project
    ? ""
    : project.queued
      ? t.reelsProjectQueued
      : project.active
        ? ((project.state && t.reelsStage[project.state]) ?? t.reelsProjectRunning)
        : project.failed
          ? project.error
            ? errorText(t, project.error)
            : t.reelsProjectFailed
          : project.topics
            ? t.studioSummary(project.topics, project.fit)
            : t.reelsProjectNone;
  // ما يُقرأ لقارئ الشاشة: الحالة حين تتغيّر لا كل نسبة (منطقة حيّة ثابتة، فيُعلن تبدّل نصّها)
  const noFit = !!project && !project.active && !project.failed && project.topics > 0 && project.fit === 0;
  // مدة الريل المختارة بالأسفل غير التي صُنّف بها المشروع: تُطبَّق عليه بنقرة. كانت تنفع التحليل التالي وحده،
  // وتلميح «لا مقطع يصلح» كان يطلب تحليلًا جديدًا لما يُحسب في لحظة
  const otherReel =
    !!project?.reel &&
    !project.active &&
    !project.failed &&
    project.topics > 0 &&
    (project.reel[0] !== opts.reelMin || project.reel[1] !== opts.reelMax);
  const projectStatus = project ? `${project.title}: ${projectLine}${noFit ? ` ${t.reelsProjectNoFit}` : ""}` : "";
  const fieldNote = preview.status === "error" ? "reels-field-note" : undefined;
  return (
    <>
      <span className="sr-only" role="status">
        {projectStatus}
      </span>
      {project && (
        <div className={`card reels-project${project.active ? " active" : ""}${project.failed ? " failed" : ""}`}>
          <Thumb src={project.thumbnail} />
          <div className="reels-project-text">
            <b dir="auto" title={project.title}>
              {project.title}
            </b>
            {project.active ? (
              <>
                <span className="faint">
                  {projectLine}
                  {!project.queued && project.eta != null && project.eta > 0 && ` · ${formatEta(t, project.eta)}`}
                </span>
                <div
                  // في الانتظار: شريط ساكن فارغ، لا حركة توحي بعمل لم يبدأ
                  className={`progress${pct == null && !project.queued ? " indeterminate" : ""}`}
                  role="progressbar"
                  aria-label={project.title}
                  aria-valuemin={0}
                  aria-valuemax={100}
                  aria-valuenow={pct == null || project.queued ? undefined : Math.round(pct)}
                >
                  <div style={{ "--p": project.queued ? 0 : (pct ?? 0) } as CSSProperties} />
                </div>
              </>
            ) : project.failed ? (
              <span className="danger-text" dir="auto">
                {projectLine}
              </span>
            ) : (
              <>
                <span className="faint">{projectLine}</span>
                {noFit && <span className="faint reels-project-hint">{t.reelsProjectNoFit}</span>}
              </>
            )}
          </div>
          {project.active && !project.queued && pct != null && (
            <span className="spec reels-project-pct ltr" aria-hidden="true">
              {pct.toFixed(1)}%
            </span>
          )}
          <div className="reels-project-actions">
            {!project.active && props.onHideProject && (
              <button
                className="btn btn-sm btn-ghost"
                title={t.reelsProjectHideHint}
                onClick={() => {
                  focusInput.current = true;
                  props.onHideProject!();
                }}
              >
                <Icon name="x" size={16} /> {t.reelsProjectHide}
              </button>
            )}
            {project.active && props.onCancelProject && (
              <button
                className={`btn btn-sm btn-ghost ${cancelArmed ? "armed" : ""}`}
                onClick={() => {
                  if (!cancelArmed) return setCancelArmed(true);
                  setCancelArmed(false);
                  focusInput.current = true;
                  props.onCancelProject!();
                }}
              >
                <Icon name="x" size={16} /> {cancelArmed ? t.cancelConfirm : t.cancel}
              </button>
            )}
            {project.failed && props.onRetryProject && (
              <button className="btn btn-primary" onClick={props.onRetryProject}>
                <Icon name="retry" size={16} /> {t.tryAgain}
              </button>
            )}
            {otherReel && props.onProjectReel && (
              <button
                className="btn btn-sm"
                title={t.reelsProjectApplyHint}
                onClick={() => props.onProjectReel!([opts.reelMin, opts.reelMax])}
              >
                <Icon name="retry" size={16} /> {t.reelsProjectApply(opts.reelMin, opts.reelMax)}
              </button>
            )}
            {!project.active && !project.failed && project.topics > 0 && props.onOpenStudio && (
              <button className="btn btn-primary" onClick={props.onOpenStudio}>
                <Icon name="film" size={16} /> {t.studioOpen}
              </button>
            )}
          </div>
        </div>
      )}
      <div className="card reels-card">
        <div className="hero motif reels-hero">
          <div className="card-head">
            <h2>{t.reelsTitle}</h2>
            <p className="faint">{t.reelsSub}</p>
          </div>
          {file ? (
            <div
              className="url-field reels-file"
              // Esc يزيل الملف كما يمسح الرابط من الحقل (RV-66)
              onKeyDown={(e) => {
                if (e.key !== "Escape") return;
                e.preventDefault();
                clear();
              }}
            >
              <Icon name="film" size={20} />
              <span className="reels-file-name" dir="auto" title={file}>
                {baseName(file)}
              </span>
              <button className="url-action" onClick={clear} title={t.reelsClear} aria-label={t.reelsFileClear(baseName(file))}>
                <Icon name="x" size={20} />
              </button>
            </div>
          ) : (
            <div className={`url-field ${preview.status === "error" || notLink ? "has-error" : ""}`}>
              <Icon name="link" size={20} />
              <input
                ref={input}
                className="url-input ltr"
                placeholder={t.reelsPlaceholder}
                value={text}
                spellCheck={false}
                autoComplete="off"
                inputMode="url"
                aria-label={t.urlAria}
                aria-invalid={preview.status === "error" || notLink || undefined}
                aria-describedby={notLink ? "reels-not-link" : fieldNote}
                onChange={(e) => {
                  const how = (e.nativeEvent as InputEvent).inputType;
                  if (how === "insertFromPaste" || how === "insertFromDrop") takeText(e.target.value);
                  else {
                    setText(e.target.value);
                    fresh();
                  }
                }}
                onKeyDown={(e) => {
                  // Enter بعد اكتمال المعاينة (كما في التنزيل): البدء أثناء القراءة كان يسمّي المشروع بالرابط نفسه
                  if (e.key === "Enter" && canStart && preview.status !== "loading") void start();
                  else if (e.key === "Escape" && text) {
                    e.preventDefault();
                    clear();
                  }
                }}
              />
              {text ? (
                <>
                  <button className="url-action" onClick={clear} title={t.reelsClear} aria-label={t.reelsClear}>
                    <Icon name="x" size={20} />
                  </button>
                  {/* لاستبدال الرابط بلصقة واحدة، بلا مسح أولًا (كما في التنزيل) */}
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
          )}
          <div className="reels-or">
            <span className="faint">{t.reelsOr}</span>
            <button className="btn btn-sm" onClick={chooseFile}>
              <Icon name="filePlus" size={16} /> {t.reelsChooseFile}
            </button>
            <span className="faint reels-drop">{t.reelsDrop}</span>
          </div>
          {autoPasted && autoPasted === trimmed && (
            <div className="url-note clip-note">
              <Icon name="paste" size={16} /> <span className="grow">{t.pastedFromClipboard}</span>
              <button className="btn btn-sm btn-ghost" onClick={clear}>
                <Icon name="x" size={14} /> {t.removePasted}
              </button>
            </div>
          )}
          {notLink && (
            <div className="url-note" id="reels-not-link">
              <Icon name="info" size={16} /> <span className="grow">{t.reelsNotLink}</span>
            </div>
          )}
          {links.length > 1 && (
            <div className="url-note">
              <Icon name="info" size={16} /> <span className="grow">{t.reelsFirstLink}</span>
            </div>
          )}
          <Announce text={autoPasted && autoPasted === trimmed && t.pastedFromClipboard} />
        </div>

        {preview.status === "loading" && (
          <div className="reels-preview loading" role="status" aria-busy="true">
            {preview.quick ? (
              <>
                <Thumb src={preview.quick.thumbnail} />
                <div className="reels-preview-text">
                  <b dir="auto" title={preview.quick.title}>
                    {preview.quick.title}
                  </b>
                  <span className="faint">{t.reelsReading}</span>
                </div>
              </>
            ) : (
              <>
                <span className="reels-thumb" aria-hidden="true" />
                <span className="faint">{t.reelsReading}</span>
              </>
            )}
          </div>
        )}
        {ok && (
          <div className="reels-preview">
            <Thumb src={ok.thumb} />
            <div className="reels-preview-text">
              <b dir="auto" title={ok.title}>
                {ok.title}
              </b>
              <span className="faint">
                {[ok.site, ok.duration ? formatDuration(ok.duration) : null].filter(Boolean).join(" · ")}
                {/* بلا موقع ولا مدة: المدى وحده بلا « · » قبله */}
                {span && `${ok.site || ok.duration ? " · " : ""}${t.reelsRange(formatDuration(span[0]), formatDuration(span[1]))}`}
              </span>
            </div>
            {span && (
              <button className="btn btn-sm btn-ghost" onClick={() => setRange(null)}>
                {t.reelsWhole}
              </button>
            )}
          </div>
        )}
        {playlist && (
          <div className="alert warn" role="alert">
            <Icon name="alert" size={16} /> <span>{t.reelsPlaylist}</span>
          </div>
        )}
        {ok?.live && (
          <div className="alert warn" role="alert">
            <Icon name="alert" size={16} /> <span>{t.reelsLive}</span>
          </div>
        )}
        {ok?.silent && (
          <div className="alert warn" role="alert">
            <Icon name="alert" size={16} /> <span>{t.reelsNoAudio}</span>
          </div>
        )}
        {tooShort && length != null && (
          <div className="alert warn" role="status">
            <Icon name="alert" size={16} /> <span>{t.reelsTooShort(formatDuration(length), opts.reelMin)}</span>
          </div>
        )}
        {preview.status === "error" && (
          <div id="reels-field-note">
            <ErrorBox
              error={preview.error}
              inline
              onFix={url ? fixPreview : undefined}
              onCookies={url && props.update ? browserCookies : undefined}
            />
          </div>
        )}
        {error && (
          <ErrorBox
            error={error}
            inline
            onFix={source ? fixStart : undefined}
            onCookies={url && props.update ? (b) => saveCookies(b).then(start) : undefined}
          />
        )}

        <div className="reels-options">
          <div className="pick-grid">
            <Pick
              label={`${t.reelLength} · ${t.reelMin}`}
              value={opts.reelMin}
              // الأقصر فوق الأطول كان يجعل كل موضوع «لا يصلح» بلا تقسيم ممكن: الآخر يتبعه
              onChange={(v) => set({ reelMin: v, reelMax: maxAbove(v, opts.reelMax) })}
              options={REEL_MIN.map((v) => ({ value: v, label: t.secs(v) }))}
            />
            <Pick
              label={`${t.reelLength} · ${t.reelMax}`}
              value={opts.reelMax}
              onChange={(v) => set({ reelMax: v, reelMin: minBelow(v, opts.reelMin) })}
              options={REEL_MAX.map((v) => ({ value: v, label: t.secs(v) }))}
            />
          </div>
          <div className="reels-toggles">
            <Toggle checked={opts.pack} onChange={(pack) => set({ pack })} title={t.reelsPackAuto} hint={t.reelsPackAutoHint} />
            {opts.pack && (
              <>
                <div className="pick-grid">
                  <LineWords label={t.packLineWords} value={opts.lineWords} onChange={(n) => set({ lineWords: n })} />
                </div>
                <Toggle
                  checked={opts.removeMusic}
                  onChange={(removeMusic) => set({ removeMusic })}
                  title={t.removeMusic}
                  hint={t.removeMusicHint}
                />
              </>
            )}
          </div>
          <details
            className="extras reels-advanced"
            open={session.advanced}
            onToggle={(e) => {
              session.advanced = (e.currentTarget as HTMLDetailsElement).open;
            }}
          >
            <summary>
              <Icon name="settings" size={16} /> <span className="summary-label">{t.reelsAdvanced}</span>
              {advancedChanged && <span className="extras-count faint">{t.customOpts}</span>}
              <Icon name="chevron" size={16} />
            </summary>
            <div className="reels-advanced-body">
              <div className="pick-grid">
                <Pick<number | null>
                  label={t.silenceLevel}
                  value={opts.silenceDb}
                  onChange={(v) => set({ silenceDb: v })}
                  options={[{ value: null, label: t.silenceAuto }, ...SILENCE_DB.map((v) => ({ value: v, label: `‎−${-v} dB` }))]}
                />
                <Pick
                  label={t.silenceMin}
                  value={opts.silenceMin}
                  onChange={(v) => set({ silenceMin: v })}
                  options={SILENCE_MIN.map((v) => ({ value: v, label: t.secs(v) }))}
                />
                <Pick<number | null>
                  label={t.silencePadBefore}
                  value={opts.silencePadBefore}
                  onChange={(v) => set({ silencePadBefore: v })}
                  options={[{ value: null, label: t.sameAsAfter }, ...SILENCE_PAD_BEFORE.map((v) => ({ value: v, label: t.secs(v) }))]}
                />
                <Pick
                  label={t.silencePad}
                  value={opts.silencePad}
                  onChange={(v) => set({ silencePad: v })}
                  options={SILENCE_PAD.map((v) => ({ value: v, label: t.secs(v) }))}
                />
              </div>
              <Hint className="mt-2" icon="wave" text={t.silenceHint} />
              <div className="mt-2">
                <Toggle
                  checked={opts.alignSpeech}
                  onChange={(alignSpeech) => set({ alignSpeech })}
                  title={t.alignSpeech}
                  hint={t.alignSpeechHint}
                />
              </div>
              {advancedChanged && (
                <button
                  className="btn btn-sm btn-ghost mt-2"
                  onClick={() => set(Object.fromEntries(ADVANCED.map((k) => [k, reelsDefaults()[k]])))}
                >
                  {t.resetOptions}
                </button>
              )}
            </div>
          </details>
        </div>

        <div className="action-row reels-action">
          <span className="faint reels-note">{source?.kind === "url" ? t.reelsUrlNote : t.reelsFileNote}</span>
          <span className="spacer" />
          <button
            className="btn btn-primary btn-lg"
            data-primary
            disabled={!source || blocked}
            aria-disabled={starting || undefined}
            aria-busy={starting || undefined}
            onClick={() => void start()}
          >
            <Icon name="scissors" /> {starting ? t.reelsStarting : t.reelsStart}
          </button>
        </div>

        <ol className="reels-steps" aria-label={t.reelsHow}>
          {steps.map((s, i) => (
            <li key={s.title}>
              {/* الرقم للعين: القائمة المرقّمة يقرأ قارئ الشاشة رقمها، فكان يُقرأ مرتين */}
              <span className="reels-step-icon" aria-hidden="true">
                <Icon name={s.icon} size={18} />
                <span className="reels-step-n">{i + 1}</span>
              </span>
              <span>
                <b>{s.title}</b>
                <span className="faint">{s.text}</span>
              </span>
            </li>
          ))}
        </ol>
      </div>
    </>
  );
});
