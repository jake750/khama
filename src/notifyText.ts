import { platform } from "@tauri-apps/plugin-os";

/**
 * نص إشعار النظام (SEC-20). على Linux يقرأ خادم الإشعارات النص كـ HTML مصغّر (‎<a href>‎، ‎<img src>‎، ‎<b>‎)،
 * وعنوان الفيديو يكتبه صاحب الموقع: «‎<a href=…>حدّث خامة من هنا</a>‎» كان يصير رابطًا يُضغط في إشعار من خامة،
 * و‎<img src>‎ يجعل بعض الأسطح تطلب صورة من خادمه. فنهرّب الرموز الثلاثة هناك، ويبقى النص كما هو في غيره
 */
export function notifyText(text: string, linux = isLinux()): string {
  return linux ? text.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;") : text;
}

function isLinux(): boolean {
  try {
    return platform() === "linux";
  } catch {
    return false;
  }
}
