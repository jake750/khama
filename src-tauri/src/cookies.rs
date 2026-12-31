//! كوكيز الحسابات التي أضافها المستخدم: أي مواقع فيها، وما يبقى منها، وحفظها مشفّرة (vault).

use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
};

use serde::Serialize;
use tauri::{AppHandle, Manager};

use crate::{
    errors::{AppError, LockExt},
    settings::config_dir,
    vault,
};

fn cookies_path(app: &AppHandle) -> Result<PathBuf, AppError> {
    Ok(config_dir(app)?.join("cookies.txt"))
}

/// موقع في ملف الكوكيز
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct CookieSite {
    /// النطاق المسجَّل: youtube.com لكل من www.youtube.com و‎.youtube.com
    pub site: String,
    pub count: u32,
    /// موقع فيديو أو صوت معروف: يُختار وحده في القائمة، والبقية (بنك، بريد) لا
    pub media: bool,
}

/// المحفوظ على الجهاز
#[derive(Debug, Clone, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct SavedCookies {
    pub sites: Vec<CookieSite>,
    /// false = الملف مشفّر بحساب أو جهاز آخر (أو تالف): يلزم إضافته من جديد
    pub readable: bool,
    pub encrypted: bool,
}

/// مواقع يحمّل منها الناس بحساباتهم. ما ليس هنا يبقى في القائمة بدون اختيار
const MEDIA_SITES: &[&str] = &[
    "youtube.com",
    "instagram.com",
    "facebook.com",
    "tiktok.com",
    "x.com",
    "twitter.com",
    "vimeo.com",
    "dailymotion.com",
    "twitch.tv",
    "reddit.com",
    "soundcloud.com",
    "bandcamp.com",
    "mixcloud.com",
    "threads.net",
    "threads.com",
    "snapchat.com",
    "pinterest.com",
    "linkedin.com",
    "tumblr.com",
    "bilibili.com",
    "nicovideo.jp",
    "vk.com",
    "vkvideo.ru",
    "ok.ru",
    "rutube.ru",
    "rumble.com",
    "odysee.com",
    "patreon.com",
    "nebula.tv",
    "ted.com",
    "udemy.com",
    "coursera.org",
    "shahid.net",
    "bbc.co.uk",
    "weibo.com",
    "douyin.com",
    "loom.com",
    "streamable.com",
    "kick.com",
];

/// النطاق المسجَّل من نطاق الكوكي: آخر جزأين، أو ثلاثة حين يكون قبل رمز الدولة جزء عام (co.uk، com.sa)
fn site_of(domain: &str) -> String {
    let d = domain.trim_start_matches('.').to_ascii_lowercase();
    let parts: Vec<&str> = d.split('.').filter(|p| !p.is_empty()).collect();
    let public = |p: &str| {
        matches!(
            p,
            "co" | "com" | "net" | "org" | "gov" | "edu" | "ac" | "or" | "ne" | "go" | "gob" | "mil" | "sch"
        )
    };
    // عنوان IP ليس نطاقًا: آخر جزأين منه لا يعنيان شيئًا
    if parts.last().is_some_and(|l| l.bytes().all(|b| b.is_ascii_digit())) {
        return d;
    }
    let keep = match parts.as_slice() {
        [.., second, last] if last.len() == 2 && public(second) => 3,
        _ => 2,
    };
    parts[parts.len().saturating_sub(keep)..].join(".")
}

fn line_site(line: &str) -> String {
    let domain = line.split('\t').next().unwrap_or_default();
    site_of(domain.strip_prefix("#HttpOnly_").unwrap_or(domain))
}

/// مواقع ملف منقّى (clean_cookies): مواقع الفيديو أولًا، ثم بالاسم
fn sites_in(clean: &str) -> Vec<CookieSite> {
    let mut count: BTreeMap<String, u32> = BTreeMap::new();
    for line in clean.lines().filter(|l| cookie_expiry(l).is_some()) {
        *count.entry(line_site(line)).or_default() += 1;
    }
    let mut out: Vec<CookieSite> = count
        .into_iter()
        .map(|(site, count)| CookieSite {
            media: MEDIA_SITES.contains(&site.as_str()),
            site,
            count,
        })
        .collect();
    out.sort_by_key(|s| !s.media);
    out
}

/// أسطر المواقع التي يقبلها keep وحدها. None = لم يبق شيء
pub(crate) fn only_sites(clean: &str, keep: impl Fn(&str) -> bool) -> Option<String> {
    let mut out = String::from(HEADER);
    let mut any = false;
    for line in clean.lines().filter(|l| cookie_expiry(l).is_some() && keep(&line_site(l))) {
        any = true;
        out.push_str(line);
        out.push('\n');
    }
    any.then_some(out)
}

const HEADER: &str = "# Netscape HTTP Cookie File\n";

fn now_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// هل مضى على حفظها أكثر من المدة التي اختارها المستخدم؟ (0 = تبقى حتى يحذفها). ساعة رجعت للخلف ليست انتهاء
fn too_old(path: &Path, days: u32) -> bool {
    days > 0
        && fs::metadata(path)
            .and_then(|m| m.modified())
            .is_ok_and(|t| t.elapsed().is_ok_and(|age| age.as_secs() >= u64::from(days) * 24 * 60 * 60))
}

/// يحذف الكوكيز التي انتهت مدتها. عند فتح التطبيق، وبعد حفظ الإعدادات، وقبل كل استعمال لها
pub fn expire(app: &AppHandle) {
    let days = app.state::<crate::settings::SettingsState>().0.lock_ok().cookies_days;
    if cookies_path(app).is_ok_and(|p| too_old(&p, days)) {
        match delete_cookies(app.clone()) {
            Ok(()) => log::info!("cookies: deleted after {days} days"),
            Err(e) => log::warn!("cookies: could not delete the old file: {}", e.code),
        }
    }
}

/// يعيد كتابة الملف بدون أن تبدأ مدته من جديد
fn keep_age<T>(path: &Path, f: impl FnOnce() -> Result<T, AppError>) -> Result<T, AppError> {
    let saved_at = fs::metadata(path).and_then(|m| m.modified()).ok();
    let out = f()?;
    if let Some(t) = saved_at
        && let Ok(file) = fs::OpenOptions::new().write(true).open(path)
    {
        let _ = file.set_modified(t);
    }
    Ok(out)
}

/// نص الكوكيز المحفوظة لتشغيل yt-dlp. None = لا ملف، أو لا يُفتح على هذا الحساب
pub fn read(app: &AppHandle) -> Option<Vec<u8>> {
    expire(app);
    vault::open(&fs::read(cookies_path(app).ok()?).ok()?)
}

/// يكتب مشفّرًا. إن رفض النظام التشفير لا يُكتب النص مكشوفًا، بل يفشل الحفظ
fn write(path: &Path, clean: &str) -> Result<(), AppError> {
    let raw = vault::seal(clean.as_bytes()).ok_or_else(|| AppError::new("cookiesEncrypt"))?;
    crate::persist::write_atomic_private(path, &raw)?;
    crate::download::forget_all_info();
    crate::download::forget_accounts();
    remove_cookie_leftovers(path, false);
    Ok(())
}

/// عند فتح التطبيق: ملف حفظه إصدار سابق نصًّا يُشفَّر في مكانه
pub fn protect_existing(app: &AppHandle) {
    let Ok(path) = cookies_path(app) else { return };
    if let Err(e) = protect(&path) {
        log::warn!("cookies: could not protect the saved file: {}", e.code);
    }
}

fn protect(path: &Path) -> Result<(), AppError> {
    if !vault::ENCRYPTS {
        return Ok(());
    }
    let Ok(raw) = fs::read(path) else { return Ok(()) };
    if vault::is_sealed(&raw) {
        return Ok(());
    }
    let sealed = vault::seal(&raw).ok_or_else(|| AppError::new("cookiesEncrypt"))?;
    // لا يُستبدل الأصل إلا بما ثبت أنه يُفتح
    if vault::open(&sealed).as_deref() != Some(&raw) {
        return Err(AppError::new("cookiesEncrypt"));
    }
    keep_age(path, || Ok(crate::persist::write_atomic_private(path, &sealed)?))
}

// ---------------- أوامر تستدعيها الواجهة ----------------

/// المواقع في نص لصقه المستخدم أو استورده، ليختار ما يبقى منها قبل الحفظ
#[tauri::command]
pub fn cookie_sites(content: String) -> Result<Vec<CookieSite>, AppError> {
    Ok(sites_in(&clean_cookies(&content, now_secs()).map_err(AppError::new)?))
}

fn saved(path: &Path) -> Option<SavedCookies> {
    let raw = fs::read(path).ok()?;
    let encrypted = vault::is_sealed(&raw);
    let text = vault::open(&raw);
    Some(SavedCookies {
        readable: text.is_some(),
        sites: text.map(|t| sites_in(&String::from_utf8_lossy(&t))).unwrap_or_default(),
        encrypted,
    })
}

/// ما هو محفوظ الآن: مواقعه لا قيمه. None = لا كوكيز محفوظة
#[tauri::command]
pub fn saved_cookies(app: AppHandle) -> Option<SavedCookies> {
    saved(&cookies_path(&app).ok()?)
}

/// يحفظ كوكيز ملصوقة يدويًا (صيغة Netscape التي تصدّرها إضافات المتصفح)، لمواقع `sites` وحدها
#[tauri::command]
pub fn save_cookies(app: AppHandle, content: String, sites: Vec<String>) -> Result<(), AppError> {
    let clean = clean_cookies(&content, now_secs()).map_err(AppError::new)?;
    let out = only_sites(&clean, |s| sites.iter().any(|k| k == s)).ok_or_else(|| AppError::new("cookiesInvalid"))?;
    write(&cookies_path(&app)?, &out)
}

/// يحذف كوكيز موقع واحد من المحفوظ. آخر موقع = يُحذف الملف
#[tauri::command]
pub fn remove_cookie_site(app: AppHandle, site: String) -> Result<Option<SavedCookies>, AppError> {
    let path = cookies_path(&app)?;
    let Some(text) = read(&app) else {
        return Ok(saved(&path));
    };
    match only_sites(&String::from_utf8_lossy(&text), |s| s != site) {
        Some(rest) => keep_age(&path, || write(&path, &rest))?,
        None => delete_cookies(app)?,
    }
    Ok(saved(&path))
}

#[tauri::command]
pub fn delete_cookies(app: AppHandle) -> Result<(), AppError> {
    let p = cookies_path(&app)?;
    if p.exists() {
        fs::remove_file(&p)?;
    }
    crate::download::forget_all_info();
    crate::download::forget_accounts();
    remove_cookie_leftovers(&p, true);
    Ok(())
}

/// سطر كوكيز بصيغة Netscape: نطاق، TRUE/FALSE، مسار، TRUE/FALSE، انتهاء (ثوانٍ، 0 = للجلسة)، اسم، قيمة.
/// يُرجع وقت الانتهاء إن كان السطر صالحًا.
fn cookie_expiry(line: &str) -> Option<u64> {
    let f: Vec<&str> = line.split('\t').collect();
    let flag = |s: &str| s == "TRUE" || s == "FALSE";
    let domain = f.first()?.trim_start_matches("#HttpOnly_");
    // اسم نطاق سليم: «youtube..com» كان يُعرض باسم youtube.com وهو نطاق آخر (كشفه fuzz.rs)
    let name = domain.trim_start_matches('.');
    let named = name.contains('.')
        && !name.contains("..")
        && !name.ends_with('.')
        && name.bytes().all(|b| b.is_ascii_alphanumeric() || b"-._".contains(&b));
    let ok = f.len() == 7 && named && flag(f[1]) && f[2].starts_with('/') && flag(f[3]) && !f[5].is_empty();
    if !ok {
        return None;
    }
    f[4].parse::<f64>().ok().filter(|e| *e >= 0.0).map(|e| e as u64)
}

/// يتحقق من ملف الكوكيز الملصوق ويُبقي الأسطر الصالحة فقط (T-59).
/// "cookiesInvalid" = لا سطر صالح، "cookiesExpired" = كل الكوكيز منتهية.
pub(crate) fn clean_cookies(content: &str, now: u64) -> Result<String, &'static str> {
    let mut out = String::from(HEADER);
    let (mut valid, mut alive) = (0, 0);
    for line in content.lines().map(|l| l.trim_end_matches('\r')) {
        // تعليق عادي (لا #HttpOnly_ الذي هو كوكيز حقيقية)
        if line.is_empty() || (line.starts_with('#') && !line.starts_with("#HttpOnly_")) {
            continue;
        }
        if let Some(exp) = cookie_expiry(line) {
            valid += 1;
            if exp == 0 || exp > now {
                alive += 1;
            }
            out.push_str(line);
            out.push('\n');
        }
    }
    match (valid, alive) {
        (0, _) => Err("cookiesInvalid"),
        (_, 0) => Err("cookiesExpired"),
        _ => Ok(out),
    }
}

/// نسخ الكوكيز بجانب الملف: حفظ انقطع (‎cookies.txt.<pid>-<n>.tmp‎) أو ملف تالف نُقل جانبًا (‎.corrupt‎، ‎.unread‎).
/// فيها جلسات الحسابات نفسها، وكانت تبقى بعد «احذف الكوكيز»، ولا تستثنيها قواعد نسخ أندرويد الاحتياطي (SEC-17).
/// `all` = كلها (الحذف)، وإلا ملفات الحفظ المنقطع وحدها (بعد حفظ ناجح)
fn remove_cookie_leftovers(cookies: &Path, all: bool) {
    crate::persist::remove_leftovers(cookies, |name| all || name.ends_with(".tmp"));
}

#[cfg(test)]
mod tests {
    use super::*;

    /// SEC-17: بقايا حفظ منقطع ونسخ تالفة تُحذف مع الكوكيز، وملفات المجلد الأخرى تبقى
    #[test]
    fn old_cookies_expire_and_edits_do_not_renew_them() {
        let dir = std::env::temp_dir().join(format!("khama-cookie-age-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let p = dir.join("cookies.txt");
        fs::write(&p, "x").unwrap();
        let week_ago = std::time::SystemTime::now() - std::time::Duration::from_secs(8 * 24 * 60 * 60);
        fs::OpenOptions::new().write(true).open(&p).unwrap().set_modified(week_ago).unwrap();
        assert!(!too_old(&p, 0), "تبقى حتى يحذفها");
        assert!(too_old(&p, 7) && !too_old(&p, 30));
        keep_age(&p, || Ok(fs::write(&p, "fewer sites")?)).unwrap();
        assert!(too_old(&p, 7), "حذف موقع منها لا يجدّد مدتها");
        assert!(!too_old(&dir.join("none"), 7));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn cookie_leftovers_go_with_the_cookies() {
        let dir = std::env::temp_dir().join(format!("khama-sec17-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let names = [
            "cookies.txt",
            "cookies.txt.4242-0.tmp",
            "cookies.txt.corrupt",
            "settings.json",
            "cookies-old.txt",
        ];
        for n in names {
            fs::write(dir.join(n), b"x").unwrap();
        }
        let cookies = dir.join("cookies.txt");
        remove_cookie_leftovers(&cookies, false);
        assert!(!dir.join("cookies.txt.4242-0.tmp").exists(), "حفظ منقطع");
        assert!(
            cookies.exists() && dir.join("cookies.txt.corrupt").exists(),
            "بعد الحفظ تبقى الكوكيز نفسها"
        );
        remove_cookie_leftovers(&cookies, true);
        assert!(!dir.join("cookies.txt.corrupt").exists());
        assert!(dir.join("settings.json").exists() && dir.join("cookies-old.txt").exists());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn cookies_are_validated_line_by_line() {
        let good = ".youtube.com\tTRUE\t/\tTRUE\t1900000000\tSID\tabc";
        let http_only = "#HttpOnly_.youtube.com\tTRUE\t/\tTRUE\t0\tHSID\txyz";
        let old = ".youtube.com\tTRUE\t/\tTRUE\t1000\tOLD\tv";
        let text = format!("# Netscape HTTP Cookie File\r\n# comment\r\n{good}\r\nnot a cookie\r\n{http_only}\r\n{old}\r\n");
        let out = clean_cookies(&text, 1_800_000_000).unwrap();
        assert_eq!(out, format!("# Netscape HTTP Cookie File\n{good}\n{http_only}\n{old}\n"));

        assert_eq!(clean_cookies("hello\tworld", 0), Err("cookiesInvalid"));
        assert_eq!(clean_cookies("a\tb\tc\td\te\tf\tg", 0), Err("cookiesInvalid"), "7 حقول لا تكفي");
        assert_eq!(clean_cookies(old, 1_800_000_000), Err("cookiesExpired"));
    }

    fn cookie(domain: &str, name: &str) -> String {
        format!("{domain}\tTRUE\t/\tTRUE\t0\t{name}\tv")
    }

    #[test]
    fn sites_are_grouped_by_registered_domain() {
        for (d, s) in [
            (".youtube.com", "youtube.com"),
            ("www.youtube.com", "youtube.com"),
            ("accounts.google.com", "google.com"),
            ("www.bbc.co.uk", "bbc.co.uk"),
            (".moi.gov.sa", "moi.gov.sa"),
            ("t.co", "t.co"),
            ("x.com", "x.com"),
            ("192.168.1.10", "192.168.1.10"),
        ] {
            assert_eq!(site_of(d), s, "{d}");
        }
    }

    /// ملف صدّرته الإضافة من المتصفح كله: يظهر البنك في القائمة بدون اختيار، ولا يُحفظ إلا ما اختير
    #[test]
    fn only_the_chosen_sites_are_kept() {
        let text = [
            cookie("online.bank.example", "SESSION"),
            cookie(".youtube.com", "SID"),
            format!("#HttpOnly_{}", cookie("www.youtube.com", "HSID")),
            cookie("mail.google.com", "OSID"),
        ]
        .join("\n");
        let clean = clean_cookies(&text, 0).unwrap();
        let sites = sites_in(&clean);
        let names: Vec<_> = sites.iter().map(|s| (s.site.as_str(), s.count, s.media)).collect();
        assert_eq!(
            names,
            [("youtube.com", 2, true), ("bank.example", 1, false), ("google.com", 1, false)]
        );
        let kept = only_sites(&clean, |s| s == "youtube.com").unwrap();
        assert!(kept.starts_with(HEADER) && kept.contains("HSID"));
        assert!(!kept.contains("SESSION") && !kept.contains("OSID"));
        assert_eq!(only_sites(&clean, |_| false), None);
    }

    /// ملف حفظه إصدار سابق نصًّا: يُشفَّر عند الفتح ويبقى مقروءًا
    #[test]
    fn older_plain_file_is_protected_in_place() {
        let dir = std::env::temp_dir().join(format!("khama-cookies-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("cookies.txt");
        let text = format!("{HEADER}{}\n", cookie(".vimeo.com", "vimeo"));
        fs::write(&path, &text).unwrap();
        protect(&path).unwrap();
        let raw = fs::read(&path).unwrap();
        assert_eq!(vault::is_sealed(&raw), vault::ENCRYPTS);
        assert_eq!(vault::open(&raw).as_deref(), Some(text.as_bytes()));
        let s = saved(&path).unwrap();
        assert!(s.readable && s.encrypted == vault::ENCRYPTS);
        assert_eq!(s.sites[0].site, "vimeo.com");
        // مرة ثانية: لا يُشفَّر المشفّر
        protect(&path).unwrap();
        assert_eq!(fs::read(&path).unwrap(), raw);
        let _ = fs::remove_dir_all(&dir);
    }
}
