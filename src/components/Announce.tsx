/**
 * منطقة حية دائمة لقارئ الشاشة: الرسالة التي تُركَّب مع حاويتها (ملاحظة «لُصق من الحافظة»، «حُذف المقطع»)
 * لا يعلنها غالبًا، فتُكرَّر هنا في عنصر موجود من البداية ويتغيّر نصه فقط
 */
export function Announce({ text }: { text?: string | false | null }) {
  return (
    <span className="sr-only" role="status">
      {text || ""}
    </span>
  );
}
