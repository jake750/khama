#!/usr/bin/env node
// ثغرات FFmpeg المنشورة مقابل النسخ المثبّتة في scripts/binaries.lock.json: أيها إصلاحه ليس فيها؟
//
//   node scripts/ffmpeg-cves.mjs                 ← ثغرات آخر سنة
//   node scripts/ffmpeg-cves.mjs 6d1bfd7609 …    ← مع بناءات أخرى (رقم commit) للمقارنة
//
// القائمة من NVD، ورابط الإصلاح في كل ثغرة commit في FFmpeg. البناء اسمه يحمل رقم commit الذي بُني منه، فالإصلاح
// إما قبله في التاريخ أو لا. لا يحكم: هل تصل خامة إلى الكود المصاب؟ ولا يرى macOS (إصدار لا commit).

import { execFileSync } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const DAY = 86_400_000;
const wait = (ms) => new Promise((r) => setTimeout(r, ms));

/** NVD يقبل 120 يومًا في كل سؤال، وخمسة أسئلة كل نصف دقيقة */
async function published(from, to) {
  const u = new URL("https://services.nvd.nist.gov/rest/json/cves/2.0");
  u.search = new URLSearchParams({ keywordSearch: "ffmpeg", pubStartDate: from.toISOString(), pubEndDate: to.toISOString() });
  for (let i = 0; ; i++) {
    const res = await fetch(u, { signal: AbortSignal.timeout(60_000) }).catch(() => null);
    if (res?.ok) return (await res.json()).vulnerabilities.map((v) => v.cve);
    if (i === 4) throw new Error(`NVD: ${res?.status ?? "no answer"}`);
    await wait(8000);
  }
}

const now = Date.now();
const cves = [];
for (let at = now - 365 * DAY; at < now; at += 119 * DAY) {
  cves.push(...(await published(new Date(at), new Date(Math.min(at + 119 * DAY, now)))));
  await wait(6500);
}
const list = cves
  .map((c) => ({
    id: c.id,
    text: c.descriptions.find((d) => d.lang === "en")?.value ?? "",
    fixes: [...new Set(c.references.flatMap((r) => /ffmpeg\/commit\/([0-9a-f]{7,40})/i.exec(r.url)?.[1] ?? []))],
  }))
  .filter((c) => c.fixes.length > 0);

const dir = fs.mkdtempSync(path.join(os.tmpdir(), "khama-ffmpeg-"));
const git = (...a) =>
  execFileSync("git", a, { cwd: dir, encoding: "utf8", maxBuffer: 1 << 28, env: { ...process.env, GIT_NO_LAZY_FETCH: "1" } });
try {
  // التاريخ وحده، بلا ملفات: دقيقة ونصف دقيقة أقل من تنزيل المستودع
  const since = new Date(now - 430 * DAY).toISOString().slice(0, 10);
  execFileSync(
    "git",
    [
      "clone",
      "-q",
      "--bare",
      "--filter=tree:0",
      `--shallow-since=${since}`,
      "--single-branch",
      "https://github.com/FFmpeg/FFmpeg.git",
      dir,
    ],
    { stdio: ["ignore", "ignore", "inherit"] },
  );
  const master = git("rev-list", "HEAD").trim().split("\n");
  const full = (h) => master.find((c) => c.startsWith(h));

  const { targets } = JSON.parse(fs.readFileSync(path.join(ROOT, "scripts", "binaries.lock.json"), "utf8"));
  const builds = Object.entries(targets).flatMap(([t, p]) => {
    const h = /-g([0-9a-f]{7,})-/.exec(p.ffmpeg?.[0]?.url ?? "")?.[1];
    return h ? [[t, h]] : [];
  });
  builds.push(...process.argv.slice(2).map((h) => [h, h]));

  console.log(`${cves.length} CVEs mention FFmpeg, ${list.length} name the commit that fixes them\n`);
  console.log("| Build | Commit | Fixed | Missing | in decoders and demuxers |\n|---|---|--:|--:|--:|");
  for (const [name, h] of builds) {
    const at = full(h);
    if (!at) {
      console.log(`| ${name} | ${h} | not on master | | |`);
      continue;
    }
    const has = new Set(git("rev-list", at).trim().split("\n"));
    const onMaster = list.map((c) => ({ ...c, at: c.fixes.map(full).filter(Boolean) })).filter((c) => c.at.length);
    const missing = onMaster.filter((c) => !c.at.some((f) => has.has(f)));
    const readers = missing.filter((c) => /libav(codec|format)/.test(c.text));
    console.log(`| ${name} | ${h} | ${onMaster.length - missing.length} | ${missing.length} | ${readers.length} |`);
    if (readers.length && process.env.GITHUB_ACTIONS)
      console.log(`::warning::${name}: FFmpeg lacks ${readers.length} published fixes. node scripts/fetch-binaries.mjs --update-lock`);
  }
} finally {
  fs.rmSync(dir, { recursive: true, force: true });
}
