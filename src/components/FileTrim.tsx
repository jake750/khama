import { convertFileSrc } from "@tauri-apps/api/core";
import { useEffect, useRef, useState } from "react";
import { api } from "../api";
import { PreviewVideo } from "./download/PreviewVideo";
import { TrimRange, type PreviewLink, type Range } from "./TrimRange";

/**
 * قص ملف على الجهاز في المحوّل: الشريط نفسه مع معاينة الملف، فتُرى نقطتا القص وتعمل I وO والمسافة والأسهم
 * كما في قص التنزيل. كان القص هنا بالأرقام وحدها. الملف يُحمَّل حين يُفتح القص فقط
 */
export function FileTrim(props: {
  path: string;
  duration: number;
  fps?: number | null;
  value: Range;
  onChange: (r: Range) => void;
  /** القص مفتوح: المعاينة تُحمَّل والاختصارات تعمل */
  open: boolean;
}) {
  const video = useRef<HTMLVideoElement>(null);
  const [src, setSrc] = useState<string | null>(null);
  const { open, path } = props;
  useEffect(() => {
    if (!open || src) return;
    let live = true;
    api
      .allowMedia(path)
      .then(() => live && setSrc(convertFileSrc(path)))
      .catch(() => {});
    return () => {
      live = false;
    };
  }, [open, path, src]);
  // القص يُطوى: لا صوت من معاينة مخفية
  useEffect(() => {
    if (!open) video.current?.pause();
  }, [open]);
  const preview: PreviewLink | null = src
    ? {
        now: () => video.current?.currentTime ?? null,
        seek: (v) => {
          if (video.current) video.current.currentTime = v;
        },
        toggle: () => {
          const v = video.current;
          if (!v) return;
          if (v.paused) void v.play().catch(() => {});
          else v.pause();
        },
      }
    : null;
  return (
    <>
      {src && <PreviewVideo video={video} src={src} fps={props.fps} />}
      <TrimRange duration={props.duration} fps={props.fps} value={props.value} onChange={props.onChange} preview={preview} keys={open} />
    </>
  );
}
