// اختبارات الطرف للطرف (T-16): الواجهة على خادم Vite مع dev-mock.ts بدل Rust. Chromium فقط.
import { defineConfig, devices } from "@playwright/test";

// KHAMA_PORT: كل نسخة من المستودع تختبر خادمها هي، لا خادمًا آخر شغّالًا على 1420
const url = `http://localhost:${Number(process.env.KHAMA_PORT) || 1420}`;

export default defineConfig({
  testDir: "e2e",
  fullyParallel: true,
  workers: 2,
  forbidOnly: !!process.env.CI,
  retries: process.env.CI ? 1 : 0,
  reporter: process.env.CI ? "github" : "line",
  use: { baseURL: url, trace: "retain-on-failure" },
  projects: [{ name: "chromium", use: { ...devices["Desktop Chrome"] } }],
  webServer: { command: "npm run dev", url, reuseExistingServer: !process.env.CI, timeout: 120_000 },
});
