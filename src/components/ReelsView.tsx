import { Announce } from "./Announce";
import { maxAbove, minBelow, REEL_MAX, REEL_MIN } from "../reels";
import { open } from "@tauri-apps/plugin-dialog";
import { useEffect, useRef, useState } from "react";
import { api, asAppError, type AppError, type MediaInfo, type ProbeInfo, type Settings } from "../api";
import { clipboardLinks, takeAutoLink, useClipboardLink } from "../clipboardLink";
import { extractUrls, formatDuration, isHttpUrl } from "../format";
import { useI18n } from "../i18n";
import { MEDIA_EXTENSIONS } from "../mediaExt";
import { memoView } from "../stable";
import { REELS_PACK } from "../studio";
import { ErrorBox } from "./ErrorBox";
import { Hint } from "./Hint";
import { Icon, type IconName } from "./Icon";
import { LineWords } from "./LineWords";
import { Pick } from "./Pick";
import { Toggle } from "./Segmented";

export type Range = [number, number];

/** ما يُحلَّل: رابط أو ملف، ومعه ما عُرف عنه */
export type ReelsSource = { kind: "url"; url: string } | { kind: "file"; path: string };

/** خيارات التقسيم، محفوظة بين التشغيلات */
export interface ReelsOptions {
  reelMin: number;
  reelMax: number;
  /** كلمات سطر الترجمة في الباقة: null = الجملة كاملة */
  lineWords: number | null;
  pack: boolean;
  removeMusic: boolean;
  alignSpeech: boolean;
  silenceDb: number | null;
  silenceMin: number;
  silencePad: number;
  silencePadBefore: number | null;
}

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

const OPTS_KEY = "khama-reels-opts";
function readOpts(): ReelsOptions {
  try {
    return { ...reelsDefaults(), ...JSON.parse(localStorage.getItem(OPTS_KEY) || "{}") };
  } catch {
    return reelsDefaults();
  }
}

/** ما يبقى عند الانتقال بين التبويبات */
export interface ReelsSession {
  text: string;
  file: string | null;
  range: Range | null;
  lastInject: number;
}

export interface ReelsStart {
  source: ReelsSource;
  title: string;
  thumbnail?: string | null;
  range: Range | null;
  opts: ReelsOptions;
}

const baseName = (p: string) => p.split(/[\\/]/).pop() ?? p;

type Preview =
  | { status: "idle" }
  | { status: "loading" }
  /** قائمة تشغيل: التقسيم لفيديو واحد */
  | { status: "playlist" }
  | { status: "ok"; title: string; thumb?: string | null; duration?: number | null; site?: string | null }
  | { status: "error"; error: AppError };

/**
 * قسم الريلز: رابط أو ملف ← مواضيع تصلح ريلز ← الاستوديو ← باقة جاهزة بترجمة.
 * الرابط لا يُنزَّل كاملًا: يُقرأ صوته أو ترجمته فقط، وعند التصدير يُنزَّل مدى كل مقطع
 */
/** آخر تحليل بدأ من هذه الشاشة كما يظهر فوقها: تقدّمه، ثم ما وُجد وزر الاستوديو */
export interface ReelsProject {
  title: string;
  thumbnail?: string | null;
  active: boolean;
  percent?: number;
  failed: boolean;
  topics: number;
  fit: number;
}

export const ReelsView = memoView(function ReelsView(props: {
  project?: ReelsProject | null;
  onOpenStudio?: () => void;
  settings: Settings;
  session: ReelsSession;
  inject: { source: string; title?: string; thumbnail?: string | null; range?: Range | null; n: number } | null;
  onStart: (r: ReelsStart) => Promise<void>;
}) {
  const { t } = useI18n();
  const { session } = props;
  const [text, setText] = useState(session.text);
  const [file, setFile] = useState<string | null>(session.file);
  const [range, setRange] = useState<Range | null>(session.range);
  const [opts, setOpts] = useState<ReelsOptions>(readOpts);
  const [preview, setPreview] = useState<Preview>({ status: "idle" });
  const [autoPasted, setAutoPasted] = useState<string | null>(null);
  const [started, setStarted] = useState<string | null>(null);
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

  // من زر «مقاطع ريلز» في التنزيل، أو ملف أُفلت هنا
  useEffect(() => {
    const inj = props.inject;
    if (!inj || inj.n === session.lastInject) return;
    session.lastInject = inj.n;
    known.current = { title: inj.title, thumbnail: inj.thumbnail };
    setRange(inj.range ?? null);
    setStarted(null);
    setAutoPasted(null);
    setError(null);
    if (isHttpUrl(inj.source)) {
      setFile(null);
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
      setText(one);
      setAutoPasted(one);
      setStarted(null);
    },
  );

  const url = file ? null : (extractUrls(text)[0] ?? null);
  // معاينة ما سيُقسَّم: عنوان الرابط وصورته ومدته، أو مدة الملف
  useEffect(() => {
    let alive = true;
    if (file) {
      setPreview({ status: "loading" });
      api
        .analyzeFile(file)
        .then((m: MediaInfo) => alive && setPreview({ status: "ok", title: m.name, thumb: m.thumbnail, duration: m.duration }))
        .catch((e) => alive && setPreview({ status: "error", error: asAppError(e) }));
      return () => {
        alive = false;
      };
    }
    if (!url) {
      setPreview({ status: "idle" });
      return;
    }
    setPreview({ status: "loading" });
    const timer = setTimeout(() => {
      api
        .probe(url, { replace: true })
        .then((p: ProbeInfo) => {
          if (!alive) return;
          if (p.entries?.length) setPreview({ status: "playlist" });
          else setPreview({ status: "ok", title: p.title, thumb: p.thumbnail, duration: p.duration, site: p.site });
        })
        .catch((e) => alive && setPreview({ status: "error", error: asAppError(e) }));
    }, 400);
    return () => {
      alive = false;
      clearTimeout(timer);
    };
  }, [url, file]);

  const source: ReelsSource | null = file ? { kind: "file", path: file } : url ? { kind: "url", url } : null;
  const playlist = preview.status === "playlist";
  const canStart = !!source && !starting && !playlist;

  // يعود التركيز إلى حقل الرابط بعد «مسح» أو «ابدأ»: الحقل لا يُرسم وشريحة الملف ظاهرة، فيُركَّز بعد الرسم
  const focusInput = useRef(false);
  useEffect(() => {
    if (!focusInput.current || file) return;
    focusInput.current = false;
    input.current?.focus();
  });
  /** ما بدأ أو مُسح لا يعود من الحافظة عند الرجوع إلى النافذة (ولو لصقه المستخدم بنفسه) */
  const markSeen = () => {
    // ما لصقته خامة مسجَّل كاملًا (قد يكون في الحافظة أكثر من رابط): استبداله بالأول يعيد لصقه
    if (url && url !== autoPasted) takeAutoLink(url);
  };

  const clear = () => {
    markSeen();
    setText("");
    setFile(null);
    setRange(null);
    setAutoPasted(null);
    setError(null);
    known.current = null;
    focusInput.current = true;
  };
  async function paste() {
    const found = await clipboardLinks();
    if (found) {
      setFile(null);
      setText(found.split(" ")[0]);
      setRange(null);
      // عنوان الرابط السابق وصورته لا يُسمّى بهما مصدر جديد
      known.current = null;
    }
  }
  async function chooseFile() {
    const p = await open({ multiple: false, filters: [{ name: t.reelsFileFilter, extensions: MEDIA_EXTENSIONS }] }).catch(() => null);
    if (typeof p === "string") {
      setFile(p);
      setText("");
      setRange(null);
      setAutoPasted(null);
      setStarted(null);
      known.current = null;
    }
  }
  async function start() {
    if (!source || starting) return;
    setStarting(true);
    setError(null);
    const title = preview.status === "ok" ? preview.title : (known.current?.title ?? (file ? baseName(file) : (url ?? "")));
    const thumbnail = preview.status === "ok" ? preview.thumb : known.current?.thumbnail;
    try {
      await props.onStart({ source, title, thumbnail, range, opts });
      markSeen();
      focusInput.current = true;
      setStarted(title);
      setText("");
      setFile(null);
      setRange(null);
      setAutoPasted(null);
      known.current = null;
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
  // ما يُقرأ لقارئ الشاشة: الحالة حين تتغيّر لا كل نسبة (منطقة حيّة ثابتة، فيُعلن تبدّل نصّها)
  const projectStatus = !project
    ? ""
    : project.active
      ? t.reelsProjectRunning
      : project.failed
        ? t.reelsProjectFailed
        : project.topics
          ? t.studioSummary(project.topics, project.fit)
          : t.reelsProjectNone;
  return (
    <>
      <span className="sr-only" role="status">
        {projectStatus}
      </span>
      {project && (
        <div className={`card reels-project${project.active ? " active" : ""}`}>
          {project.thumbnail ? <img className="reels-thumb" src={project.thumbnail} alt="" /> : <span className="reels-thumb" />}
          <div className="reels-project-text">
            <b dir="auto">{project.title}</b>
            {project.active ? (
              <>
                <span className="faint">{t.reelsProjectRunning}</span>
                <div
                  className={`progress${pct == null ? " indeterminate" : ""}`}
                  role="progressbar"
                  aria-label={project.title}
                  aria-valuemin={0}
                  aria-valuemax={100}
                  aria-valuenow={pct == null ? undefined : Math.round(pct)}
                >
                  <div style={{ width: `${pct ?? 0}%` }} />
                </div>
              </>
            ) : project.failed ? (
              <span className="danger-text">{t.reelsProjectFailed}</span>
            ) : project.topics ? (
              <span className="faint">{t.studioSummary(project.topics, project.fit)}</span>
            ) : (
              <span className="faint">{t.reelsProjectNone}</span>
            )}
          </div>
          {project.active && pct != null && (
            <span className="spec reels-project-pct" aria-hidden="true">
              {pct.toFixed(1)}%
            </span>
          )}
          {!project.active && project.topics > 0 && props.onOpenStudio && (
            <button className="btn btn-primary" onClick={props.onOpenStudio}>
              <Icon name="film" size={16} /> {t.studioOpen}
            </button>
          )}
        </div>
      )}
      <div className="card reels-card">
        <div className="hero motif reels-hero">
          <div className="card-head">
            <h2>{t.reelsTitle}</h2>
            <p className="faint">{t.reelsSub}</p>
          </div>
          {file ? (
            <div className="url-field reels-file">
              <Icon name="film" size={20} />
              <span className="reels-file-name" dir="auto" title={file}>
                {baseName(file)}
              </span>
              <button className="url-action" onClick={clear} title={t.reelsClear} aria-label={t.reelsClear}>
                <Icon name="x" size={20} />
              </button>
            </div>
          ) : (
            <div className={`url-field ${preview.status === "error" ? "has-error" : ""}`}>
              <Icon name="link" size={20} />
              <input
                ref={input}
                className="url-input ltr"
                placeholder={t.reelsPlaceholder}
                value={text}
                spellCheck={false}
                autoComplete="off"
                inputMode="url"
                aria-label={t.reelsPlaceholder}
                onChange={(e) => {
                  setText(e.target.value);
                  setRange(null);
                  setStarted(null);
                  setAutoPasted(null);
                  known.current = null;
                }}
                onKeyDown={(e) => {
                  if (e.key === "Enter" && canStart) void start();
                  else if (e.key === "Escape" && text) {
                    e.preventDefault();
                    clear();
                  }
                }}
              />
              {text ? (
                <button className="url-action" onClick={clear} title={t.reelsClear} aria-label={t.reelsClear}>
                  <Icon name="x" size={20} />
                </button>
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
          {autoPasted && autoPasted === text.trim() && (
            <div className="url-note clip-note">
              <Icon name="paste" size={16} /> <span className="grow">{t.pastedFromClipboard}</span>
              <button className="btn btn-sm btn-ghost" onClick={clear}>
                <Icon name="x" size={14} /> {t.removePasted}
              </button>
            </div>
          )}
          {started && !source && !project && (
            <div className="url-note">
              <Icon name="check" size={16} /> <span className="grow">{t.reelsStarted(started)}</span>
            </div>
          )}
          <Announce
            text={
              autoPasted && autoPasted === text.trim() ? t.pastedFromClipboard : started && !source && !project && t.reelsStarted(started)
            }
          />
        </div>

        {preview.status === "loading" && (
          <div className="reels-preview loading" aria-busy="true">
            <span className="reels-thumb" />
            <span className="faint">{t.reelsReading}</span>
          </div>
        )}
        {preview.status === "ok" && (
          <div className="reels-preview">
            {preview.thumb ? <img className="reels-thumb" src={preview.thumb} alt="" /> : <span className="reels-thumb" />}
            <div className="reels-preview-text">
              <b dir="auto">{preview.title}</b>
              <span className="faint">
                {[preview.site, preview.duration ? formatDuration(preview.duration) : null].filter(Boolean).join(" · ")}
                {range && ` · ${t.reelsRange(formatDuration(range[0]), formatDuration(range[1]))}`}
              </span>
            </div>
            {range && (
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
        {preview.status === "error" && <ErrorBox error={preview.error} inline />}
        {error && <ErrorBox error={error} inline />}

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
          <details className="extras reels-advanced">
            <summary>
              <Icon name="settings" size={16} /> <span className="summary-label">{t.reelsAdvanced}</span>
              <Icon name="chevron" size={16} />
            </summary>
            <div className="reels-advanced-body">
              <div className="pick-grid">
                <Pick<number | null>
                  label={t.silenceLevel}
                  value={opts.silenceDb}
                  onChange={(v) => set({ silenceDb: v })}
                  options={[
                    { value: null, label: t.silenceAuto },
                    ...[-25, -30, -35, -40, -50, -60].map((v) => ({ value: v, label: `\u200E\u2212${-v} dB` })),
                  ]}
                />
                <Pick
                  label={t.silenceMin}
                  value={opts.silenceMin}
                  onChange={(v) => set({ silenceMin: v })}
                  options={[0.3, 0.4, 0.5, 0.6, 0.8, 1, 1.5, 2, 3].map((v) => ({ value: v, label: t.secs(v) }))}
                />
                <Pick<number | null>
                  label={t.silencePadBefore}
                  value={opts.silencePadBefore}
                  onChange={(v) => set({ silencePadBefore: v })}
                  options={[
                    { value: null, label: t.sameAsAfter },
                    ...[0, 0.05, 0.1, 0.2, 0.3, 0.5].map((v) => ({ value: v, label: t.secs(v) })),
                  ]}
                />
                <Pick
                  label={t.silencePad}
                  value={opts.silencePad}
                  onChange={(v) => set({ silencePad: v })}
                  options={[0, 0.05, 0.1, 0.15, 0.2, 0.3, 0.5].map((v) => ({ value: v, label: t.secs(v) }))}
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
            </div>
          </details>
        </div>

        <div className="action-row reels-action">
          <span className="faint reels-note">{source?.kind === "url" ? t.reelsUrlNote : t.reelsFileNote}</span>
          <span className="spacer" />
          <button
            className="btn btn-primary btn-lg"
            data-primary
            disabled={!source || playlist}
            aria-disabled={starting}
            onClick={() => void start()}
          >
            <Icon name="scissors" /> {starting ? t.reelsStarting : t.reelsStart}
          </button>
        </div>

        <ol className="reels-steps" aria-label={t.reelsHow}>
          {steps.map((s, i) => (
            <li key={s.title}>
              <span className="reels-step-icon">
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
