import { describe, expect, test } from "vitest";
import { normalizeSearch, searchTools, type ToolEntry } from "./components/ToolSearch";

const tools: ToolEntry<"audio" | "frame" | "analysis">[] = [
  { id: "stems", cat: "audio", label: "إزالة الموسيقى (ذكاء اصطناعي)", extra: "يبقي الكلام وحده" },
  { id: "opt:speed", cat: "frame", label: "السرعة", extra: "المقاس والسرعة" },
  { id: "opt:removeMusic", cat: "analysis", label: "إزالة الموسيقى", extra: "التحليل والاستخراج" },
  { id: "topics", cat: "analysis", label: "استخراج المواضيع (للريلز)", extra: "يقسّم الكلام إلى مواضيع" },
];

describe("tool search", () => {
  test("Arabic letter forms, tashkeel and case don't matter", () => {
    expect(normalizeSearch("إزالةُ  الموسيقى")).toBe("ازاله الموسيقي");
    expect(normalizeSearch("ProRes")).toBe("prores");
    expect(searchTools(tools, "ازاله موسيقي").map((t) => t.id)).toEqual(["stems", "opt:removeMusic"]);
  });

  test("every word must match, names before descriptions", () => {
    expect(searchTools(tools, "موسيقى تحليل").map((t) => t.id)).toEqual(["opt:removeMusic"]);
    // «مواضيع» في اسم استخراج المواضيع، و«الكلام» في الوصف فقط
    expect(searchTools(tools, "الكلام").map((t) => t.id)).toEqual(["stems", "topics"]);
    expect(searchTools(tools, "سرعة")[0].id).toBe("opt:speed");
  });

  test("an empty query or no match gives nothing", () => {
    expect(searchTools(tools, "  ")).toEqual([]);
    expect(searchTools(tools, "xyz")).toEqual([]);
  });
});
