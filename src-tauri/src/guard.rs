//! فحوص ما يعبر من الواجهة أو من موقع إلى عملية أخرى (ffmpeg، yt-dlp، مثبّت أندرويد) أو إلى ملف السجلّ.
//! Checks on what crosses from the interface or a website into another process or into the log file.

use std::path::Path;

use crate::errors::AppError;

/// ملف اختاره المستخدم: مسار كامل لملف موجود. ffmpeg يقرأ ما بعد `-i` رابطًا أو بروتوكولًا أيضًا
/// (`http://`، `concat:`، `subfile,,…:`)، فمسار علامة مائية أو صوت بديل من الواجهة كان يجعله يطلب
/// عنوانًا في الشبكة المحلية أو يقرأ أجزاء ملفات أخرى (SEC-1)
pub fn local_file(path: &str, what: &str) -> Result<(), AppError> {
    let p = Path::new(path);
    if p.is_absolute() && p.is_file() {
        Ok(())
    } else {
        Err(AppError::with_detail("badInput", format!("{what}: not a local file")))
    }
}

/// ملفات APK تأتي من إصدارات خامة على GitHub فقط
#[cfg_attr(not(mobile), allow(dead_code))]
pub const RELEASE_DOWNLOADS: &str = "https://github.com/jake750/khama/releases/download/";

/// رابط ملف APK في إصدار من إصدارات خامة: «<البادئة>/<الوسم>/<الاسم>.apk» بحروف آمنة فقط.
/// فحص البادئة وحده كان يقبل ‎%2e%2e/‎ وأمثالها، وعميل HTTP في أندرويد يحلّها إلى ‎../‎ فيخرج الرابط
/// إلى مستودع آخر على github.com (SEC-9)
#[cfg_attr(not(mobile), allow(dead_code))]
pub fn release_apk_url(url: &str) -> bool {
    let Some(rest) = url.strip_prefix(RELEASE_DOWNLOADS) else {
        return false;
    };
    let mut parts = rest.split('/');
    let (Some(tag), Some(name), None) = (parts.next(), parts.next(), parts.next()) else {
        return false;
    };
    let safe = |s: &str| !s.is_empty() && !s.starts_with('.') && s.bytes().all(|b| b.is_ascii_alphanumeric() || b"._-+".contains(&b));
    safe(tag) && safe(name) && name.to_ascii_lowercase().ends_with(".apk")
}

/// نص لملف السجلّ: معاملات الروابط (التوقيع، الرموز، عنوان IP في روابط googlevideo) واسم المستخدم وكلمة السر
/// في الرابط تُحذف، ويبقى ما يعرّف الفيديو (v وlist وt) كما في «انسخ للتقرير» في الواجهة (SEC-15)
pub fn redact(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = find_url(rest) {
        out.push_str(&rest[..at]);
        let tail = &rest[at..];
        let end = tail
            .find(|c: char| c.is_whitespace() || matches!(c, '"' | '\'' | '<' | '>' | '(' | ')' | '[' | ']'))
            .unwrap_or(tail.len());
        out.push_str(&redact_url(&tail[..end]));
        rest = &tail[end..];
    }
    out.push_str(rest);
    out
}

/// موضع أول http:// أو https:// (أي حالة أحرف)
fn find_url(s: &str) -> Option<usize> {
    let lower = s.to_ascii_lowercase();
    [lower.find("https://"), lower.find("http://")].into_iter().flatten().min()
}

fn redact_url(url: &str) -> String {
    let scheme_end = url.find("://").map_or(0, |i| i + 3);
    let (scheme, after) = url.split_at(scheme_end);
    let host_end = after.find(['/', '?', '#']).unwrap_or(after.len());
    let (authority, path) = after.split_at(host_end);
    let host = authority.rsplit_once('@').map_or(authority, |(_, h)| h);
    let Some(q) = path.find(['?', '#']) else {
        return format!("{scheme}{host}{path}");
    };
    let (path, query) = path.split_at(q);
    let keep: Vec<&str> = query[1..]
        .split(['&', '#'])
        .filter(|p| p.starts_with("v=") || p.starts_with("list=") || p.starts_with("t="))
        .collect();
    let mut kept = keep.join("&");
    if !kept.is_empty() {
        kept.push('&');
    }
    format!("{scheme}{host}{path}?{kept}…")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_existing_absolute_files_reach_ffmpeg() {
        let dir = std::env::temp_dir().join(format!("khama-guard-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("logo.png");
        std::fs::write(&file, b"x").unwrap();
        assert!(local_file(&file.to_string_lossy(), "watermark").is_ok());
        for bad in [
            "http://192.168.1.1/logo.png",
            "https://example.com/a.mp3",
            "concat:a.mp4|b.mp4",
            "subfile,,start,0,end,99,,:logo.png",
            "logo.png",
            "",
        ] {
            assert!(local_file(bad, "watermark").is_err(), "{bad}");
        }
        assert!(local_file(&dir.to_string_lossy(), "watermark").is_err(), "a folder is not a file");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn apk_links_stay_in_khama_releases() {
        assert!(release_apk_url(
            "https://github.com/jake750/khama/releases/download/v0.3.72/Khama_0.3.72_universal.apk"
        ));
        for bad in [
            "https://github.com/jake750/khama/releases/download/%2e%2e/%2e%2e/%2e%2e/%2e%2e/evil/app/releases/download/v1/x.apk",
            "https://github.com/jake750/khama/releases/download/../../../../evil/x.apk",
            "https://github.com/jake750/khama/releases/download/v1/sub/x.apk",
            "https://github.com/jake750/khama/releases/download/v1/x.apk?y",
            "https://github.com/jake750/khama/releases/download/v1/x.zip",
            "https://github.com/jake750/khama/releases/download/v1/.apk",
            "https://github.com/jake750/khama-fork/releases/download/v1/x.apk",
            "http://github.com/jake750/khama/releases/download/v1/x.apk",
        ] {
            assert!(!release_apk_url(bad), "{bad}");
        }
    }

    #[test]
    fn logs_lose_link_secrets_but_keep_the_video() {
        let raw = "ERROR: fragment https://rr3---sn-x.googlevideo.com/videoplayback?expire=1&ip=41.1.2.3&sig=AB failed\n\
                   see 'https://www.youtube.com/watch?v=abc&pp=SIG' and HTTP://user:pass@cdn.example.com/a.mp4#t=4";
        let out = redact(raw);
        for secret in ["41.1.2.3", "sig=AB", "SIG", "user", "pass"] {
            assert!(!out.contains(secret), "{secret} in {out}");
        }
        assert!(out.contains("https://rr3---sn-x.googlevideo.com/videoplayback?…"));
        assert!(out.contains("'https://www.youtube.com/watch?v=abc&…'"));
        assert!(out.contains("cdn.example.com/a.mp4?t=4&…"));
        assert_eq!(redact("no link here"), "no link here");
        assert_eq!(redact("https://x.com/a"), "https://x.com/a");
    }
}
