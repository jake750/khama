import { readText } from "@tauri-apps/plugin-clipboard-manager";
import { useEffect, useRef } from "react";
import { api } from "./api";
import { extractUrls, isPublicUrl } from "./format";

/**
 * الرابط المنسوخ يُلصق وحده في حقل الرابط حين تُفتح خامة أو يرجع إليها المستخدم (والحقل فارغ)، مع «إزالة».
 * الروابط التي لُصقت أو بدأت أو مُسحت محفوظة هنا لا في كل شاشة: لا يُلصق الرابط نفسه في التنزيل بعد أن مسحه
 * من الريلز، أو العكس. كل رابط وحده لا النص كله: تعديل رابط ملصوق أو لصق حافظة فيها عدة روابط كان يعيده
 */
const seen = new Set<string>();

/** يقرأ الروابط في الحافظة (عبر Tauri: يعمل على الكمبيوتر والهاتف)، أو null */
export async function clipboardLinks(): Promise<string | null> {
  try {
    return extractUrls(await readText()).join(" ") || null;
  } catch {
    return null;
  }
}

/** فيه رابط لم يُرَ من قبل؟ تُسجَّل روابطه كلها فلا تتكرر */
export function takeAutoLink(link: string | null | undefined): string | null {
  if (!link?.trim()) return null;
  const urls = extractUrls(link);
  const list = urls.length ? urls : [link.trim()];
  const fresh = list.some((u) => !seen.has(u));
  list.forEach((u) => seen.add(u));
  return fresh ? link : null;
}

/**
 * عند فتح الشاشة وكل رجوع إلى النافذة: إن كان الحقل فارغًا وفي الحافظة رابط جديد، يُعطى لـ onLink.
 * `enabled` من الإعدادات (R3-U31: لا تُقرأ الحافظة إلا بإذن)، و`isEmpty` يُقرأ لحظة الفحص
 */
export function useClipboardLink(
  enabled: boolean,
  isEmpty: () => boolean,
  onLink: (link: string) => void,
  accept?: (link: string) => boolean,
) {
  const latest = useRef({ isEmpty, onLink, accept });
  useEffect(() => {
    latest.current = { isEmpty, onLink, accept };
  });
  useEffect(() => {
    if (!enabled) return;
    let alive = true;
    const check = async () => {
      if (!latest.current.isEmpty()) return;
      // ما نسخه مدير كلمات السر لا يُقرأ تلقائيًا (SEC-19). الهاتف بلا هذا الأمر: يُعدّ عاديًا
      if (await api.clipboardPrivate().catch(() => false)) return;
      // روابط الإنترنت وحدها تُلصق تلقائيًا: رابط شبكة محلية في الحافظة (وضعته صفحة ويب ربما) لا يُطلب دون فعل
      // من المستخدم، ويبقى لصقه باليد أو بزر اللصق كما هو
      const found = extractUrls((await clipboardLinks()) ?? "")
        .filter(isPublicUrl)
        .join(" ");
      if (!alive || !found || !latest.current.isEmpty()) return;
      if (latest.current.accept && !latest.current.accept(found)) return;
      const link = takeAutoLink(found);
      if (link) latest.current.onLink(link);
    };
    void check();
    window.addEventListener("focus", check);
    return () => {
      alive = false;
      window.removeEventListener("focus", check);
    };
  }, [enabled]);
}
