import { memo } from "react";
// أيقونات SVG خفيفة مرسومة يدويًا (بلا مكتبة خارجية)

const paths = {
  download: "M12 3v12m0 0-5-5m5 5 5-5M4 19h16",
  settings:
    "M12 15a3 3 0 1 0 0-6 3 3 0 0 0 0 6Zm7.4-3a7.4 7.4 0 0 0-.1-1.2l2-1.6-2-3.4-2.4.9a7.4 7.4 0 0 0-2-1.2L14.5 3h-5l-.4 2.5a7.4 7.4 0 0 0-2 1.2l-2.4-.9-2 3.4 2 1.6a7.4 7.4 0 0 0 0 2.4l-2 1.6 2 3.4 2.4-.9a7.4 7.4 0 0 0 2 1.2l.4 2.5h5l.4-2.5a7.4 7.4 0 0 0 2-1.2l2.4.9 2-3.4-2-1.6c.1-.4.1-.8.1-1.2Z",
  sun: "M12 17a5 5 0 1 0 0-10 5 5 0 0 0 0 10ZM12 1v2m0 18v2M4.2 4.2l1.4 1.4m12.8 12.8 1.4 1.4M1 12h2m18 0h2M4.2 19.8l1.4-1.4M18.4 5.6l1.4-1.4",
  moon: "M21 12.8A9 9 0 1 1 11.2 3a7 7 0 0 0 9.8 9.8Z",
  paste: "M9 4h6m-6 0a2 2 0 0 0-2 2v0H5v15h14V6h-2v0a2 2 0 0 0-2-2m-6 0a1 1 0 0 1 1-1h4a1 1 0 0 1 1 1",
  folder: "M3 6a1 1 0 0 1 1-1h5l2 2h9a1 1 0 0 1 1 1v10a1 1 0 0 1-1 1H4a1 1 0 0 1-1-1V6Z",
  x: "M6 6l12 12M18 6 6 18",
  retry: "M4 4v6h6M20 20v-6h-6M5.5 15a7 7 0 0 0 12.2 2.3M18.5 9A7 7 0 0 0 6.3 6.7",
  check: "M5 12.5 10 17l9-10",
  alert: "M12 8v5m0 3.5v.5M10.3 3.9 2.4 18a2 2 0 0 0 1.7 3h15.8a2 2 0 0 0 1.7-3L13.7 3.9a2 2 0 0 0-3.4 0Z",
  film: "M4 4h16v16H4zM8 4v16M16 4v16M4 8h4M4 12h4M4 16h4M16 8h4M16 12h4M16 16h4",
  music: "M9 18V5l11-2v13M9 18a3 3 0 1 1-6 0 3 3 0 0 1 6 0Zm11-2a3 3 0 1 1-6 0 3 3 0 0 1 6 0Z",
  link: "M10 14a4 4 0 0 0 5.7 0l3-3a4 4 0 0 0-5.7-5.7l-1 1M14 10a4 4 0 0 0-5.7 0l-3 3a4 4 0 0 0 5.7 5.7l1-1",
  trash: "M4 7h16M10 11v6m4-6v6M6 7l1 13h10l1-13M9 7V4h6v3",
  convert: "M4 9h13l-4-4M20 15H7l4 4",
  scissors: "M6 9a3 3 0 1 0 0-6 3 3 0 0 0 0 6Zm0 12a3 3 0 1 0 0-6 3 3 0 0 0 0 6ZM8.1 8.1 20 20M8.1 15.9 20 4",
  plus: "M12 5v14M5 12h14",
  minus: "M5 12h14",
  chevron: "m6 9 6 6 6-6",
  file: "M14 3H6v18h12V7l-4-4Zm0 0v4h4",
  chip: "M7 7h10v10H7zM9 3v4m6-4v4M9 17v4m6-4v4M3 9h4m-4 6h4m10-6h4m-4 6h4",
  flagStart: "M6 4v16M6 5h11l-3 4 3 4H6",
  flagEnd: "M18 4v16M18 5H7l3 4-3 4h11",
  history: "M3 12a9 9 0 1 0 3-6.7L3 8m0-5v5h5m4-1v5l3 3",
  image: "M4 5h16v14H4zM4 16l5-5 4 4 2-2 5 5M15 9.5a1.5 1.5 0 1 0 0-.01",
  captions: "M3 6h18v12H3zM7 11h3m4 0h3M7 14h6m3 0h1",
  info: "M12 21a9 9 0 1 0 0-18 9 9 0 0 0 0 18Zm0-11v6m0-9v.5",
  clock: "M12 21a9 9 0 1 0 0-18 9 9 0 0 0 0 18Zm0-14v5l3 2",
  search: "M11 18a7 7 0 1 0 0-14 7 7 0 0 0 0 14Zm5-2 5 5",
  minimize: "M9 4v5H4m11-5v5h5M9 20v-5H4m11 5v-5h5",
  maximize: "M4 9V4h5m6 0h5v5M4 15v5h5m6 0h5v-5",
  grip: "M9 6h.01M9 12h.01M9 18h.01M15 6h.01M15 12h.01M15 18h.01",
  layers: "M12 3 2 8l10 5 10-5-10-5Zm-10 9 10 5 10-5M2 16l10 5 10-5",
  timeline: "M3 7h8M13 7h8M3 12h5m2 0h11M3 17h12m2 0h4",
  bell: "M6 16V11a6 6 0 1 1 12 0v5l2 2H4l2-2Zm4 4h4",
  copy: "M8 8h12v12H8zM16 8V4H4v12h4",
  help: "M12 21a9 9 0 1 0 0-18 9 9 0 0 0 0 18Zm-2.6-11.6a2.7 2.7 0 1 1 3.8 2.5c-.7.3-1.2.9-1.2 1.6v.6m0 3v.4",
  eye: "M2 12s4-7 10-7 10 7 10 7-4 7-10 7S2 12 2 12Zm10 3a3 3 0 1 0 0-6 3 3 0 0 0 0 6Z",
  eyeOff:
    "M3 3l18 18M10.6 5.1A10 10 0 0 1 12 5c6 0 10 7 10 7a17 17 0 0 1-3 3.7M6.5 6.6A16.6 16.6 0 0 0 2 12s4 7 10 7a9.7 9.7 0 0 0 5-1.4M9.9 9.9a3 3 0 0 0 4.2 4.2",
  dots: "M5 12h.01M12 12h.01M19 12h.01",
  play: "M7 4.5v15l12-7.5-12-7.5Z",
  pause: "M8 5v14M16 5v14",
  volume: "M4 9v6h4l5 4V5L8 9H4Zm12.5-.5a5 5 0 0 1 0 7",
  mute: "M4 9v6h4l5 4V5L8 9H4Zm12 1 5 5m0-5-5 5",
  rotateCw: "M20 12a8 8 0 1 1-2.3-5.7L20 8.5M20 3.5v5h-5",
  rotateCcw: "M4 12a8 8 0 1 0 2.3-5.7L4 8.5M4 3.5v5h5",
  rotate180: "M5 12a7 7 0 0 1 14 0M19 12l-3-3m3 3 3-3M5 16v4h14v-4",
  flipH: "M12 3v18M9 7 3 17h6V7Zm6 0 6 10h-6V7Z",
  flipV: "M3 12h18M7 9 17 3V9H7Zm0 6 10 6v-6H7Z",
  // أيقونات مميِّزة لكل معنى (D-70)
  gauge: "M4 18a9 9 0 1 1 16 0M12 18l4-6M12 18h.01",
  contrast: "M12 21a9 9 0 1 0 0-18 9 9 0 0 0 0 18ZM12 3v18M12 7a5 5 0 0 1 0 10",
  interlace: "M4 4h16v16H4zM4 8h16M4 12h16M4 16h16",
  drop: "M12 3s6 6.5 6 11a6 6 0 0 1-12 0c0-4.5 6-11 6-11Z",
  weight: "M8.5 8a3.5 3.5 0 1 1 7 0M6 8h12l2 12H4L6 8Z",
  musicOff: "M9 18V5l11-2v13M9 18a3 3 0 1 1-6 0 3 3 0 0 1 6 0Zm11-2a3 3 0 1 1-6 0 3 3 0 0 1 6 0ZM3 3l18 18",
  block: "M12 21a9 9 0 1 0 0-18 9 9 0 0 0 0 18ZM5.6 5.6l12.8 12.8",
  wave: "M3 12h2m3-5v10m4-13v16m4-12v8m4-4h2",
  box: "M12 3 3 7.5v9L12 21l9-4.5v-9L12 3ZM3 7.5l9 4.5 9-4.5M12 12v9",
  filePlus: "M14 3H6v18h12V7l-4-4Zm0 0v4h4M12 11v6m-3-3h6",
  shield: "M12 3 4 6v6c0 4.5 3.4 8 8 9 4.6-1 8-4.5 8-9V6l-8-3Z",
  compass: "M12 21a9 9 0 1 0 0-18 9 9 0 0 0 0 18Zm3-12-2 5-5 2 2-5 5-2Z",
  list: "M8 6h13M8 12h13M8 18h13M3 6h.01M3 12h.01M3 18h.01",
} as const;

export type IconName = keyof typeof paths;

/** memo: عشرات الأيقونات في كل شاشة، وخاصيتاها نص ورقم لا يتغيّران */
export const Icon = memo(function Icon({ name, size = 20 }: { name: IconName; size?: number }) {
  return (
    <svg
      width={size}
      height={size}
      viewBox="0 0 24 24"
      fill="none"
      stroke="currentColor"
      // R3-V20: سماكة مرئية ثابتة 1.5px في كل المقاسات (كانت بين 1.05 و2.4px)
      strokeWidth={(1.5 * 24) / size}
      strokeLinecap="round"
      strokeLinejoin="round"
      aria-hidden="true"
    >
      <path d={paths[name]} />
    </svg>
  );
});
