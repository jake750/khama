import { memo } from "react";
import { CHAPTER_MIN_COUNT, chapterStarts, youtubeChapters } from "../format";
import { useI18n } from "../i18n";
import { isRemoval, removalLengths, removalView, topicsView, type Lane } from "../jobView";
import { AnimatedList } from "../motion";
import { isMobile } from "../platform";
import type { Range, SilenceEdits, Word } from "../reels";
import { useActions } from "../stable";
import { topicsText } from "../topics";
import type { SourceFile } from "./ConvertView";
import type { ErrorFix } from "./ErrorBox";
import { JobCard, type Job } from "./JobCard";
import type { ClipEdits, ExportOptions } from "./TopicPanel";

export interface JobActions {
  cancel: (j: Job) => void;
  retry: (j: Job) => void;
  fix: (j: Job, fix: ErrorFix) => Promise<void>;
  cookies: (j: Job, browser: string) => Promise<void>;
  remove: (j: Job) => void;
  startNow: (j: Job) => void;
  reveal: (file: string) => void;
  open: (file: string) => void;
  toConvert: (file: string) => void;
  dragOut: (file: string, thumbnail?: string | null) => void;
  copyText: (text: string, note?: string) => void;
  copyMarkers: (j: Job) => void;
  split: (j: Job) => void;
  removeFound: (j: Job) => void;
  findTopics: (j: Job) => void;
  exportTopics: (j: Job, sections: Range[], o: ExportOptions) => void;
  editWords: (j: Job, words: Word[] | null) => void;
  editSilences: (j: Job, edits: SilenceEdits | null) => void;
  editClips: (j: Job, edits: ClipEdits) => void;
}

/** بطاقات العمليات. App يُعاد رسمه مع كل تقدّم، ولا تُرسم من جديد إلا بطاقة تغيّرت مهمتها أو دورها */
export function JobList(props: {
  jobs: Job[];
  files: SourceFile[];
  actions: JobActions;
  /** ترتيب المنتظرين في طوابيرهم، من كل المهام (queueTurns) */
  turns: Map<number, [number, number, Lane]>;
  /** عدد التنزيلات معًا (الإعدادات) */
  parallel: number;
  /** مهمة مشروع تبويب الريلز، والتبويب ظاهر */
  reelsProject?: number | null;
}) {
  const { t } = useI18n();
  const actions = useActions(props.actions);
  const infos = new Map(props.files.map((f) => [f.path, f.info]));
  const note = (lane: Lane) =>
    lane === "download" ? t.queueLimitDownload(props.parallel) : lane === "light" ? t.queueLimitLight : t.queueLimitConvert;
  return (
    <AnimatedList className="job-list">
      {props.jobs.map((j) => (
        <JobRow
          key={j.id}
          job={j}
          info={j.convert && infos.get(j.convert.inputs[0])}
          reelsProject={j.id === props.reelsProject}
          turn={props.turns.get(j.id)?.[0]}
          turns={props.turns.get(j.id)?.[1] ?? 0}
          queueNote={props.turns.has(j.id) ? note(props.turns.get(j.id)![2]) : undefined}
          actions={actions}
        />
      ))}
    </AnimatedList>
  );
}

const JobRow = memo(function JobRow(props: {
  job: Job;
  /** معلومات ملف التحويل إن كان في قائمة المحوّل */
  info: SourceFile["info"];
  /** موقعها في الطابور من عدد المنتظرين */
  turn?: number;
  turns: number;
  /** لماذا ينتظر: حدّ طابوره (F-97) */
  queueNote?: string;
  actions: JobActions;
  reelsProject: boolean;
}) {
  const { t } = useI18n();
  const { job: j, info, actions: a } = props;
  const { file } = j;
  const download = j.type === "download";
  const found = !!j.markers?.length && !j.topics;
  const topics = topicsView(j);
  return (
    <JobCard
      job={j}
      onCancel={() => a.cancel(j)}
      onReveal={isMobile ? undefined : () => file && a.reveal(file)}
      onOpen={isMobile ? undefined : () => file && a.open(file)}
      onCopyPath={isMobile ? undefined : () => file && a.copyText(file, t.pathCopied)}
      onRetry={() => a.retry(j)}
      onFix={download ? (fix) => a.fix(j, fix) : undefined}
      onCookies={download ? (browser) => a.cookies(j, browser) : undefined}
      onRemove={() => a.remove(j)}
      onConvert={download && file ? () => a.toConvert(file) : undefined}
      onSplit={found ? () => a.split(j) : undefined}
      onRemoveFound={j.markers?.length && isRemoval(j) ? () => a.removeFound(j) : undefined}
      removeLabel={j.convert?.preset === "detect_silence" ? t.removeSilence : t.removeBlack}
      lengths={found ? removalLengths(j, info) : null}
      removal={removalView(j, info)}
      queuePos={props.turn ? [props.turn, props.turns] : undefined}
      queueNote={props.queueNote}
      onStartNow={download ? () => a.startNow(j) : undefined}
      onCopyMarkers={found ? () => a.copyMarkers(j) : undefined}
      onCopyChapters={
        found
          ? () => {
              const starts = j.markers!.map(([s, e]) => (s === e ? s : e));
              // YouTube يتجاهل الفصول كلها إن قلّت عن 3 (R2-4)
              const few = chapterStarts(starts).length < CHAPTER_MIN_COUNT;
              a.copyText(youtubeChapters(starts, t.chapterName), few ? t.chaptersTooFew : t.chaptersCopied);
            }
          : undefined
      }
      onDragOut={!isMobile && file ? () => a.dragOut(file, j.thumbnail) : undefined}
      topicRows={topics?.rows}
      reelRange={topics?.range}
      onCopyTopics={topics?.rows.length ? (rows) => a.copyText(topicsText(rows, t.topicReel), t.topicsCopied) : undefined}
      topicPlans={topics?.plans}
      partLength={topics?.partLength}
      onExportTopics={j.topics?.length ? (secs, o) => a.exportTopics(j, secs, o) : undefined}
      onEditWords={j.topics?.length ? (w) => a.editWords(j, w) : undefined}
      onEditSilences={j.topics?.length ? (e) => a.editSilences(j, e) : undefined}
      onEditClips={j.topics?.length ? (e) => a.editClips(j, e) : undefined}
      onFindTopics={download && file ? () => a.findTopics(j) : undefined}
      reelsProject={props.reelsProject}
    />
  );
});
