// اختبارات الطرف للطرف (T-16): الواجهة الحقيقية في Chromium، وRust بدله dev-mock.ts.
// نستعمل الأدوار والتسميات (كما يراها قارئ الشاشة) لا CSS، فلا تنكسر مع تغيير التصميم.
import { expect, test, type Page } from "@playwright/test";

const OK_LINK = "https://youtu.be/ok";
const OK_TITLE = "كيف تصوّر لقطات سينمائية بهاتفك — دليل كامل للمبتدئين";

/** كل اختبار يبدأ بإعدادات معروفة: إنجليزي، والجولة التعريفية مرّت (الإعدادات يحفظها dev-mock في localStorage) */
async function open(page: Page, settings: Record<string, unknown> = {}) {
  await page.addInitScript(
    (s) => {
      if (!localStorage.getItem("khama.mock.settings")) localStorage.setItem("khama.mock.settings", JSON.stringify(s));
    },
    { language: "en", seenTour: true, ...settings },
  );
  await page.goto("/");
}

const tab = (page: Page, name: string) => page.getByRole("navigation").getByRole("button", { name, exact: true });

/** dev-mock يحفظ بعد 120ms والحفظات تتتابع: ننتظر وصول القيم إلى localStorage قبل إعادة التحميل وإلا سبقها */
async function saved(page: Page, expected: Record<string, unknown>) {
  await expect.poll(() => page.evaluate(() => JSON.parse(localStorage.getItem("khama.mock.settings") ?? "{}"))).toMatchObject(expected);
}

async function paste(page: Page, url: string) {
  await page.getByRole("textbox", { name: "Video link" }).fill(url);
}

test("رابط ← معاينة ← تنزيل ← تنتهي البطاقة ويظهر في السجلّ", async ({ page }) => {
  await open(page);
  await paste(page, OK_LINK);
  await expect(page.getByText(OK_TITLE)).toBeVisible();
  await page.getByRole("button", { name: /^Download MP4/ }).click();
  await expect(page.getByText("Done", { exact: true })).toBeVisible({ timeout: 30_000 });
  await tab(page, "History").click();
  await expect(page.getByText(OK_TITLE)).toBeVisible();
});

test("قص مدى من الفيديو", async ({ page }) => {
  await open(page);
  await paste(page, OK_LINK);
  await page.getByText("Download only a part", { exact: true }).click();
  await page.getByRole("textbox", { name: "Start" }).fill("0:10");
  await page.getByRole("textbox", { name: "Start" }).blur();
  await page.getByRole("textbox", { name: "End" }).fill("0:40");
  await page.getByRole("textbox", { name: "End" }).blur();
  await expect(page.getByRole("slider", { name: "Start" })).toHaveValue("10");
  await expect(page.getByRole("slider", { name: "End" })).toHaveValue("40");
});

test("التحويل إلى صوت فقط يغيّر زر التنزيل", async ({ page }) => {
  await open(page);
  await paste(page, OK_LINK);
  await expect(page.getByRole("button", { name: /^Download MP4/ })).toBeVisible();
  await page.getByText("Format and quality").click();
  await page.getByRole("group", { name: "Type" }).getByRole("button", { name: "Audio only" }).click();
  await expect(page.getByRole("button", { name: /^Download MP3/ })).toBeVisible();
  await expect(page.getByRole("button", { name: /^Download MP4/ })).toHaveCount(0);
  // «M4A سريع» خيار بجانب AAC، ولا يصير المختار وحده
  await page.getByRole("group", { name: "Format" }).getByText("Fast M4A", { exact: true }).click();
  await expect(page.getByRole("button", { name: /^Download Fast M4A/ })).toBeVisible();
  await saved(page, { kind: "audio", audioFormat: "m4a-fast" });
});

test("المحوّل: إضافة ملف ثم اختيار إعداد ثم البدء", async ({ page }) => {
  await open(page);
  await tab(page, "Convert").click();
  await page.getByRole("button", { name: "Choose files" }).click();
  await expect(page.getByText("clip-phone.mp4").first()).toBeVisible();
  // البطاقة في قسم «الصيغة» (شارة الوصفة تحمل الاسم نفسه)
  const preset = page.locator(".cat-pane").getByRole("button", { name: /^H\.264 for editing/ });
  await preset.click();
  await expect(preset).toHaveAttribute("aria-pressed", "true");
  await page.getByRole("main").getByRole("button", { name: "Convert", exact: true }).click();
  await expect(page.getByText("Done", { exact: true })).toBeVisible({ timeout: 30_000 });
});

test("القص في المحوّل على عرض الهاتف: الوقت كامل في حقلي البداية والنهاية", async ({ page }) => {
  await page.setViewportSize({ width: 360, height: 800 });
  await open(page);
  await tab(page, "Convert").click();
  await page.getByRole("button", { name: "Choose files" }).first().click();
  await page.getByRole("button", { name: /^Trim/ }).first().click();
  await page.getByText("Trim", { exact: true }).click();
  for (const name of ["Start", "End"]) {
    const field = page.getByRole("textbox", { name, exact: true });
    await expect(field).toHaveValue(/^\d\d:\d\d:\d\d:\d\d$/);
    expect(await field.evaluate((e) => e.scrollWidth - e.clientWidth)).toBeLessThanOrEqual(0);
  }
});

test("اللغة والمظهر يبقيان بعد إعادة التحميل", async ({ page }) => {
  await open(page);
  await expect(page.locator("html")).toHaveAttribute("lang", "en");
  await tab(page, "Settings").click();
  await page.getByRole("group", { name: "Appearance" }).getByRole("button", { name: "Light" }).click();
  await expect(page.locator("html")).toHaveAttribute("data-theme", "light");
  await page.getByRole("group", { name: "Language" }).getByRole("button", { name: "العربية" }).click();
  await expect(page.locator("html")).toHaveAttribute("dir", "rtl");
  await expect(page.locator("html")).toHaveAttribute("lang", "ar");
  await saved(page, { theme: "light", language: "ar" });

  await page.reload();
  await expect(page.locator("html")).toHaveAttribute("lang", "ar");
  await expect(page.locator("html")).toHaveAttribute("data-theme", "light");
  await expect(page.getByRole("button", { name: "المظهر الفاتح. انقر للداكن" })).toBeVisible({ timeout: 15_000 });
});

test("نص عربي بتخطيط من اليسار لليمين يبقى بعد إعادة التحميل", async ({ page }) => {
  await open(page, { language: "ar" });
  const html = page.locator("html");
  await expect(html).toHaveAttribute("dir", "rtl");
  await tab(page, "الإعدادات").click();
  await page.getByRole("group", { name: "اتجاه الواجهة" }).getByRole("button", { name: "من اليسار لليمين" }).click();
  await expect(html).toHaveAttribute("dir", "ltr");
  await expect(html).toHaveAttribute("lang", "ar");
  await expect(html).toHaveAttribute("data-mixed-dir", "");
  await saved(page, { layoutDir: "ltr" });

  await page.reload();
  await expect(html).toHaveAttribute("dir", "ltr");
  await expect(html).toHaveAttribute("lang", "ar");
  await tab(page, "الإعدادات").click();
  await expect(page.getByRole("group", { name: "اتجاه الواجهة" }).getByRole("button", { name: "من اليسار لليمين" })).toHaveAttribute(
    "aria-pressed",
    "true",
  );
});

test("رابط يفشل: رسالة مفهومة وزر إعادة المحاولة", async ({ page }) => {
  await open(page);
  await paste(page, "https://example.com/offline");
  const alert = page.getByRole("alert");
  await expect(alert).toBeVisible();
  await expect(alert.getByRole("button", { name: "Try again" })).toBeVisible();
  // التفاصيل التقنية مطويّة تحت الرسالة
  await expect(page.getByText("Technical details")).toBeVisible();
});

test("تغيّر ارتفاع لوح المحوّل ينساب ولا يقفز (مجموعات الصيغ)", async ({ page }) => {
  await open(page);
  await tab(page, "Convert").click();
  await page.getByRole("button", { name: "Choose files" }).click();
  await expect(page.getByText("clip-phone.mp4").first()).toBeVisible();
  const box = page.locator(".slide-switch").first();
  // كل تحريك لارتفاع الحاوي يُسجَّل: من، إلى
  await box.evaluate((el) => {
    const w = window as unknown as { heights: string[] };
    w.heights = [];
    const orig = el.animate.bind(el);
    el.animate = (k, o) => {
      const f = k as Keyframe[];
      if (f[0]?.height) w.heights.push(`${f[0].height}→${f[1].height}`);
      return orig(k, o);
    };
  });
  for (const g of ["Audio", "For publishing", "For editing"]) {
    const before = await box.evaluate((el) => el.getBoundingClientRect().height);
    await page
      .locator(".cat-pane")
      .getByRole("radio", { name: g, exact: true })
      .or(page.locator(".cat-pane").getByRole("button", { name: g, exact: true }))
      .first()
      .click();
    await expect.poll(() => box.evaluate((el) => el.getAnimations().length === 0)).toBe(true);
    const after = await box.evaluate((el) => el.getBoundingClientRect().height);
    const log: string[] = await page.evaluate(() => (window as unknown as { heights: string[] }).heights);
    expect(before).not.toBe(after);
    // آخر تحريك ينتهي عند الارتفاع الجديد (بفارق كسور البكسل): الارتفاع انساب ولم يقفز
    const px = (v: string) => parseFloat(v);
    expect(Math.abs(px(log.at(-1)!.split("→")[1]) - after)).toBeLessThan(2);
  }
});

test("رابط khama:// ينتظر الموافقة قبل أن يُقرأ", async ({ page }) => {
  await page.addInitScript(() => {
    if (!sessionStorage.getItem("linked")) localStorage.setItem("khama.mockLink", "https://www.youtu.be/ok?from=page");
    sessionStorage.setItem("linked", "1");
  });
  await open(page);
  const ask = page.getByRole("dialog", { name: "Open this link in Khama?" });
  await expect(ask).toContainText("youtu.be");
  await expect(page.getByText(OK_TITLE)).toHaveCount(0);
  await ask.getByRole("button", { name: "Open", exact: true }).click();
  await expect(page.getByRole("textbox", { name: "Video link" })).toHaveValue("https://www.youtu.be/ok?from=page");
  await expect(page.getByText(OK_TITLE)).toBeVisible();
});

test("«تجاهل» لرابط khama:// لا يضع شيئًا في الحقل", async ({ page }) => {
  await page.addInitScript(() => localStorage.setItem("khama.mockLink", "https://bad.example/x"));
  await open(page);
  const ask = page.getByRole("dialog", { name: "Open this link in Khama?" });
  await ask.getByRole("button", { name: "Ignore" }).click();
  await expect(ask).toHaveCount(0);
  await expect(page.getByRole("textbox", { name: "Video link" })).toHaveValue("");
});

test("تنزيل خاص لا يظهر في السجلّ", async ({ page }) => {
  await open(page);
  await tab(page, "History").click();
  const before = await page.getByText(OK_TITLE).count();
  await tab(page, "Download").click();
  await paste(page, OK_LINK);
  await page.getByRole("button", { name: "Private", exact: true }).click();
  await page.getByRole("button", { name: /^Download MP4/ }).click();
  await expect(page.getByText("Done", { exact: true })).toBeVisible({ timeout: 30_000 });
  // لا يُكتب على القرص حتى لو أُغلق التطبيق قبل أن ينتهي
  expect(await page.evaluate(() => localStorage.getItem("khama-unfinished"))).not.toContain("youtu.be/ok");
  await tab(page, "History").click();
  await expect(page.getByText(OK_TITLE)).toHaveCount(before);
});

test("ملف كوكيز بعدة مواقع: يُحفظ المختار وحده", async ({ page }) => {
  await open(page, { cookiesMode: "file" });
  await tab(page, "Settings").click();
  const line = (d: string) => [d, "TRUE", "/", "TRUE", "0", "SID", "v"].join("\t");
  await page.getByRole("textbox", { name: /cookies\.txt/ }).fill([".youtube.com", "www.mybank.example", ".vimeo.com"].map(line).join("\n"));
  await page.getByRole("button", { name: "Save cookies" }).click();
  await expect(page.getByRole("checkbox", { name: "youtube.com" })).toBeChecked();
  await expect(page.getByRole("checkbox", { name: "mybank.example" })).not.toBeChecked();
  await page.getByRole("checkbox", { name: "vimeo.com" }).uncheck();
  await page.getByRole("button", { name: "Save 1 site" }).click();
  await expect(page.getByRole("button", { name: "Remove youtube.com" })).toBeVisible();
  await expect(page.getByRole("button", { name: /^Remove (vimeo|mybank)/ })).toHaveCount(0);
});

test("مدة أقصر للسجلّ تسأل قبل الحذف", async ({ page }) => {
  await open(page);
  await tab(page, "Settings").click();
  const keep = page.getByRole("group", { name: "Keep History for" });
  await keep.getByRole("button", { name: "7 days" }).click();
  const ask = page.getByRole("dialog", { name: /last 7 days/ });
  if (await ask.isVisible().catch(() => false)) await ask.getByRole("button", { name: "Remove" }).click();
  await saved(page, { historyDays: 7 });
});

test("عدة روابط على عرض الهاتف: لا سطر يخرج من القائمة، وزر الحذف ظاهر", async ({ page }) => {
  await page.setViewportSize({ width: 360, height: 780 });
  await open(page);
  const long = "?si=tY5LxyNlzB3pTracking-parameter-that-is-much-longer-than-the-screen";
  await paste(page, [OK_LINK, `https://youtu.be/AX6fiTtQqRI${long}`, `https://example.com/bad/video${long}`].join(" "));
  const remove = page.getByRole("button", { name: /^Remove link: / });
  await expect(remove).toHaveCount(3);
  await expect(page.getByText(OK_TITLE).first()).toBeVisible();
  for (const b of await remove.all()) {
    const box = (await b.boundingBox())!;
    expect(box.x).toBeGreaterThanOrEqual(0);
    expect(box.x + box.width).toBeLessThanOrEqual(360);
  }
});

test("تصدير الإعدادات: كلمة سر قصيرة تُرفض برسالة", async ({ page }) => {
  await open(page);
  await tab(page, "Settings").click();
  await page.getByRole("button", { name: "Export…" }).click();
  const ask = page.getByRole("dialog", { name: "Protect the backup with a password?" });
  const pw = ask.getByLabel("Password (optional)");
  await pw.fill("short");
  await pw.press("Enter");
  await expect(ask.getByRole("alert")).toHaveText("Choose a password of 8 characters or more.");
  await pw.fill("long enough");
  await expect(ask.getByRole("alert")).toHaveCount(0);
});

test("الخصوصية: تقرير الحماية يعدّ ما يعمل ويقول ما العمل حين لا يعمل", async ({ page }) => {
  await open(page);
  await page.evaluate(() => localStorage.setItem("khama.mockProtection", "failed"));
  await tab(page, "Settings").click();
  const report = page.locator("details", { hasText: "Is protection working on this device?" });
  await report.locator("summary").click();
  await expect(report.getByText("5 of 7 working fully")).toBeVisible();
  await expect(report.getByRole("listitem")).toHaveCount(7);
  const broken = report.getByRole("listitem").filter({ hasText: "History and cookies are encrypted" });
  await expect(broken).toContainText("Not working");
  await expect(broken).toContainText("Cookies won't be saved.");
});

test("الخصوصية: روابط الشبكة المحلية تُسمح بخيار، وقائمة المواقع تظهر", async ({ page }) => {
  await open(page);
  await tab(page, "Settings").click();
  await page.getByRole("switch", { name: "Allow links to devices on my network" }).press("Space");
  await saved(page, { allowLocalNetwork: true });
  await page.getByText("Who does Khama connect to?").click();
  await expect(page.getByText("huggingface.co", { exact: true })).toBeVisible();
  await page.getByRole("button", { name: "Clear this list" }).click();
  await expect(page.getByText("No connections yet.")).toBeVisible();
});
