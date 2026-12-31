//! فحوص ما يعبر من الواجهة أو من موقع إلى عملية أخرى (ffmpeg، yt-dlp، مثبّت أندرويد) أو إلى ملف السجلّ.
//! Checks on what crosses from the interface or a website into another process or into the log file.

use std::{
    io::Read,
    net::{IpAddr, Ipv4Addr},
    path::Path,
};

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

/// عنوان على الإنترنت، لا الجهاز نفسه ولا شبكته
pub fn public_ip(ip: IpAddr) -> bool {
    match ip {
        // ‎100.64/10‎: شبكة المزوّد المشتركة وTailscale. و‎0.0.0.0/8‎ كله (‎0.1.2.3‎ يصل الجهاز نفسه على Linux
        // وmacOS)، والبث المتعدد والمحجوز (‎224.0.0.0‎ فما فوق). مثل isPublicUrl في format.ts (SEC-14)
        IpAddr::V4(ip) => {
            let o = ip.octets();
            let cgnat = o[0] == 100 && o[1] & 0xc0 == 64;
            !(ip.is_private() || ip.is_loopback() || ip.is_link_local() || o[0] == 0 || o[0] >= 224 || cgnat)
        }
        IpAddr::V6(ip) => {
            let s = ip.segments();
            // ‎64:ff9b::/96‎ (NAT64) يترجمه الراوتر إلى عنوان IPv4 المكتوب في آخره: شبكات هواتف كثيرة تعطي كل
            // المواقع هكذا، فالحكم على العنوان الداخلي
            let inner = if s[0] == 0x64 && s[1] == 0xff9b {
                Some(Ipv4Addr::from((u32::from(s[6]) << 16) | u32::from(s[7])))
            } else {
                ip.to_ipv4_mapped()
            };
            match inner {
                Some(v4) => public_ip(v4.into()),
                None => !(ip.is_loopback() || ip.is_unspecified() || s[0] & 0xfe00 == 0xfc00 || s[0] & 0xffc0 == 0xfe80 || s[0] >= 0xff00),
            }
        }
    }
}

/// موقع على الإنترنت، لا الجهاز ولا الشبكة المحلية: الحقل يُعاين وحده (yt-dlp ومعه الكوكيز)، فرابط من صفحة ويب
/// إلى ‎192.168.1.1‎ أو ‎127.0.0.1‎ كان يجعل الجهاز يطلبه متجاوزًا حماية المتصفح للشبكة المحلية
pub fn public_host(host: &str) -> bool {
    if let Ok(ip) = host.trim_start_matches('[').trim_end_matches(']').parse::<IpAddr>() {
        return public_ip(ip);
    }
    let d = host.trim_end_matches('.').to_ascii_lowercase();
    // نطاقات الشبكات المنزلية والراوترات (fritz.box، router.lan، nas.home.arpa)، وأسماء تُترجم لعنوان داخلي
    // مكتوب فيها (192.168.1.1.nip.io)
    const LOCAL: &[&str] = &[
        ".localhost",
        ".local",
        ".internal",
        ".lan",
        ".home",
        ".home.arpa",
        ".box",
        ".corp",
        ".intranet",
        ".nip.io",
        ".sslip.io",
    ];
    d.contains('.') && !LOCAL.iter().any(|s| d.ends_with(s))
}

/// يرفض رابطًا إلى الجهاز أو شبكته المحلية (الراوتر، كاميرا، خادم في البيت) ما لم يسمح به المستخدم في الخصوصية:
/// رابط من صفحة أو رسالة كان يجعل خامة تطلبه من داخل الشبكة. اسم عام يشير إلى عنوان داخلي يُرفض أيضًا.
///
/// ما لا يغطيه: ‏yt-dlp يسأل عن العنوان بنفسه بعدنا، ويتبع تحويلات الموقع (docs/SECURITY.md)
pub async fn check_public(url: &str, allow_local: bool) -> Result<(), AppError> {
    if allow_local {
        return Ok(());
    }
    let refused = |d: String| Err(AppError::with_detail("localNetwork", d));
    let Ok(u) = tauri::Url::parse(url) else { return Ok(()) };
    let Some(host) = u.host_str() else { return Ok(()) };
    if !public_host(host) {
        return refused(host.to_string());
    }
    let port = u.port_or_known_default().unwrap_or(443);
    // اسم لا يُعرف أو شبكة مقطوعة: ليس من عملنا، وخطأ yt-dlp بعده أوضح
    let found = tokio::time::timeout(std::time::Duration::from_secs(3), tokio::net::lookup_host((host, port))).await;
    if let Ok(Ok(mut ips)) = found
        && let Some(ip) = ips.find(|a| !public_ip(a.ip()))
    {
        return refused(format!("{host} → {}", ip.ip()));
    }
    Ok(())
}

/// روابط الملفات داخل معلومات الموقع: صفحة عامة قد تعطي عنوانًا داخليًا كأنه فيديوها
pub fn names_local_media(info: &serde_json::Value) -> bool {
    let local = |v: &serde_json::Value| {
        ["url", "manifest_url"].iter().any(|k| {
            v[*k]
                .as_str()
                .and_then(|u| tauri::Url::parse(u).ok())
                .is_some_and(|u| matches!(u.scheme(), "http" | "https") && u.host_str().is_some_and(|h| !public_host(h)))
        })
    };
    local(info) || info["formats"].as_array().is_some_and(|f| f.iter().any(local))
}

/// برنامج أو ملف أوامر جاء مكان ملف الوسائط؟ بالاسم أو بأول بايتات الملف، فتغيير الاسم إلى mp4 لا يخفيه
pub fn is_program(path: &Path) -> bool {
    const RUNS: &[&str] = &[
        "exe", "com", "scr", "pif", "msi", "msix", "appx", "bat", "cmd", "ps1", "vbs", "vbe", "js", "jse", "wsf", "wsh", "hta", "lnk",
        "url", "reg", "dll", "cpl", "jar", "apk", "app", "dmg", "pkg", "command", "sh", "desktop", "appimage", "deb", "rpm", "scf", "msc",
        "chm", "iso", "vhd", "vhdx",
    ];
    if path
        .extension()
        .is_some_and(|e| RUNS.contains(&e.to_string_lossy().to_ascii_lowercase().as_str()))
    {
        return true;
    }
    let mut head = Vec::new();
    let _ = std::fs::File::open(path).and_then(|f| std::io::Read::take(f, 64).read_to_end(&mut head));
    is_program_head(&head)
}

fn is_program_head(head: &[u8]) -> bool {
    const MAGIC: &[&[u8]] = &[
        b"MZ",           // Windows
        b"\x7fELF",      // Linux وأندرويد
        b"\xfe\xed\xfa", // macOS
        b"\xce\xfa\xed\xfe",
        b"\xcf\xfa\xed\xfe",
        b"\xca\xfe\xba\xbe",              // macOS لمعالجين، وJava
        b"\xd0\xcf\x11\xe0",              // ‏msi
        b"L\x00\x00\x00\x01\x14\x02\x00", // اختصار Windows
        b"#!/",                           // ملف أوامر («‎#!AMR‎» صوت)
        b"#! /",
    ];
    MAGIC.iter().any(|m| head.starts_with(m))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn links_to_this_network_are_refused() {
        let check = |u: &str, allow| tauri::async_runtime::block_on(check_public(u, allow)).map_err(|e| e.code);
        for u in [
            "http://127.0.0.1:8080/a.mp4",
            "http://192.168.1.1/",
            "http://[::1]/a",
            "http://[::ffff:10.0.0.5]/a",
            "http://[64:ff9b::c0a8:101]/a",
            "http://router.lan/a",
            "http://localhost/a",
            // المتصفح ومحلّل الروابط يحوّلان هذه الصيغ إلى 127.0.0.1
            "http://2130706433/",
            "http://0x7f.1/",
            "http://169.254.169.254/latest/meta-data",
        ] {
            assert_eq!(check(u, false), Err("localNetwork"), "{u}");
            assert_eq!(check(u, true), Ok(()), "{u}");
        }
        assert!(public_ip("64:ff9b::808:808".parse().unwrap()), "موقع عام على شبكة هاتف IPv6");
        assert!(public_ip("142.250.1.1".parse().unwrap()) && public_ip("2a00:1450::1".parse().unwrap()));
        // اسم لا وجود له: خطأ الشبكة من yt-dlp، لا هذا
        assert_eq!(check("https://no-such-host.invalid/", false), Ok(()));
    }

    /// أسماء عامة حقيقية تشير إلى عناوين داخلية: cargo test -- --ignored public_names
    #[test]
    #[ignore = "network"]
    fn public_names_for_local_addresses_are_refused() {
        let check = |u: &str| tauri::async_runtime::block_on(check_public(u, false)).map_err(|e| e.code);
        assert_eq!(check("http://localtest.me/"), Err("localNetwork"));
        assert_eq!(check("https://www.youtube.com/"), Ok(()));
    }

    #[test]
    fn a_page_cannot_name_a_local_file_as_its_video() {
        let j = |u: &str| serde_json::json!({ "url": "https://cdn.example/v.mp4", "formats": [{ "url": u }] });
        assert!(names_local_media(&j("http://192.168.0.10/cam.mp4")));
        assert!(names_local_media(&serde_json::json!({ "manifest_url": "http://localhost/x.m3u8" })));
        assert!(!names_local_media(&j("https://rr1.googlevideo.com/videoplayback")));
        assert!(!names_local_media(&serde_json::json!({})));
    }

    #[test]
    fn programs_are_found_by_name_and_by_content() {
        let dir = std::env::temp_dir().join(format!("khama-program-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let is = |name: &str, body: &[u8]| {
            let p = dir.join(name);
            std::fs::write(&p, body).unwrap();
            is_program(&p)
        };
        assert!(is("video.mp4", b"MZ\x90\0\x03"), "exe باسم mp4");
        assert!(is("song.mp3", b"\x7fELF\x02"));
        assert!(is("clip.mp4.scr", b"anything"));
        assert!(is("a.mp4", b"#!/bin/sh\nrm"));
        assert!(is("a.mov", b"L\0\0\0\x01\x14\x02\0"));
        assert!(!is("a.mp4", b"\0\0\0 ftypisom"));
        assert!(!is("voice.amr", b"#!AMR\n"));
        assert!(!is("a.mp3", b"ID3\x04"));
        assert!(!is("empty.mp4", b""));
        let _ = std::fs::remove_dir_all(&dir);
    }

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
