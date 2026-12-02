import { useRef, type MouseEvent, type PointerEvent } from "react";

/**
 * إغلاق النافذة بالضغط على خلفيتها: الضغطة تبدأ على الخلفية وتنتهي عليها. سحب يبدأ داخل البطاقة
 * (تحديد نص من «ما الجديد» مثلًا) وينتهي على الخلفية كان يصل نقرة عليها فيغلق النافذة.
 */
export function useBackdropClose(close?: () => void) {
  const down = useRef(false);
  return {
    onPointerDown: (e: PointerEvent) => {
      down.current = e.target === e.currentTarget;
    },
    onClick: (e: MouseEvent) => {
      if (down.current && e.target === e.currentTarget) close?.();
      down.current = false;
    },
  };
}
