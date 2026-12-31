//! اختبار عشوائي (fuzzing) لكل ما يقرأ نصًّا من خارج خامة: روابط، كوكيز، ترجمات، مخرجات yt-dlp وffprobe، صفحات
//! مواقع، توقيعات، نسخ احتياطية. يشوّه عينات صحيحة ويتأكد من أمرين: لا انهيار، وبقاء خصائص الأمان صحيحة.
//!
//! طريقان للعينات نفسها والفحوص نفسها (`ALL`): الاختبار هنا، والجولة الموجّهة بالتغطية (cargo-fuzz) في ‎fuzz/‎
//! على GitHub (fuzz.yml): تحتفظ بكل مدخل وصل إلى سطر جديد وتشوّهه هو.
//!
//! الاختبار: بلا مكتبة خارجية وبمولّد ثابت البذرة، فأي فشل يتكرر كما هو. في كل تشغيل للاختبارات ثانية تقريبًا لكل قارئ،
//! وللجولة الطويلة: ‎KHAMA_FUZZ_SECS=60 cargo test --lib fuzz -- --nocapture

use serde_json::Value;

/// اسم وعينات صحيحة وفحص
pub type Target = (&'static str, &'static [&'static [u8]], fn(&[u8]));

pub const ALL: &[Target] = &[
(
"links",
&[b"https://www.youtube.com/watch?v=aqz-KE-bpKQ&list=PL1&t=10",
            b"https://user:secretpw@example.com:8080/a/b.mp4?sig=topsecret#x",
            b"http://[::ffff:10.0.0.1]/x",
            b"http://192.168.1.1/",
            b"https://open.spotify.com/playlist/37i9dQZF1DXcBWIGoYBM5M?si=1",
            b"ERROR: https://a.example/?token=topsecret and http://b/?v=1",
            b"https://github.com/jake750/khama/releases/download/v0.3.72/Khama_0.3.72_universal.apk"],
links,
),
(
"secrets",
&[b"x", b" \"", b"/a/b?v=1&", b"#", b"/p?list=2&t=3&x=", b"<>()[]"],
secrets,
),
(
"cookies",
&[b"# Netscape HTTP Cookie File\n.youtube.com\tTRUE\t/\tTRUE\t4102444800\tSID\tabc\n",
            b"#HttpOnly_.instagram.com\tTRUE\t/\tFALSE\t0\tsessionid\t1%3A2\r\nbank.co.uk\tFALSE\t/\tTRUE\t4102444800\ta\tb\n",
            b"[{\"domain\":\".x.com\",\"name\":\"a\"}]"],
cookies,
),
(
"subtitles",
&["1\n00:00:01,000 --> 00:00:03,500\nمرحبا <b>يا</b> عالم\n\n2\n00:00:04,000 --> 00:00:06,000\nسطر ثانٍ\n".as_bytes(),
            b"WEBVTT\n\n00:01.000 --> 00:02.000 align:start\nhello &amp; &#1605;\n",
            b"\xff\xfe1\0\n\0",
            b"{\"events\":[{\"tStartMs\":0,\"dDurationMs\":2000,\"segs\":[{\"utf8\":\"hi\",\"tOffsetMs\":5}]}]}"],
subtitles,
),
(
"tool_output",
&[br#"{"_type":"playlist","title":"T","extractor_key":"YoutubeTab","entries":[{"id":"a","url":"https://youtu.be/a","title":"x","duration":12.5,"thumbnails":[{"url":"https://i/x.jpg"}]},{"_type":"playlist","entries":[]}]}"#,
            br#"{"format":{"duration":"12.5","size":"99","format_name":"mov,mp4","tags":{"location":"+24.7+046.6/"}},"streams":[{"codec_type":"video","width":1920,"height":1080,"r_frame_rate":"30000/1001","avg_frame_rate":"0/0","side_data_list":[{"rotation":-90}]},{"codec_type":"audio","channels":2,"sample_rate":"48000"}]}"#,
            br#"{"title":"v","direct":true,"url":"http://192.168.1.1/x","formats":[{"url":"https://c/x","height":720,"vcodec":"avc1","filesize":1}],"subtitles":{"ar":[{"ext":"vtt","url":"https://s"}]}}"#],
tool_output,
),
(
"web_pages",
&[br#"<html><script id="__NEXT_DATA__" type="application/json">{"props":{"pageProps":{"state":{"data":{"entity":{"name":"L","trackList":[{"title":"s","subtitle":"a","duration":1000}]}}}}}}</script></html>"#,
            b"<html></html>"],
web_pages,
),
(
"signature",
&[include_bytes!("fixtures/ytdlp-2026.12.12-SHA2-256SUMS.sig")],
signature,
),
(
"backup",
&[br#"{"language":"ar","theme":"dark","historyDays":30,"projects":[{"name":"p","kind":"video"}]}"#,
            br#"{"khamaEncryptedBackup":1,"memoryKb":4294967295,"rounds":3,"salt":"AAAAAAAAAAAAAAAAAAAAAA==","nonce":"AAAAAAAAAAAAAAAA","data":"AAAA"}"#],
backup,
),
];

fn text(b: &[u8]) -> String {
    String::from_utf8_lossy(b).into_owned()
}

fn links(b: &[u8]) {
    let s = text(b);
    if let Ok(u) = crate::download::validate_url(&s) {
        let p = tauri::Url::parse(&u).expect("an accepted link parses");
        assert!(matches!(p.scheme(), "http" | "https"));
    }
    crate::playlist::spotify_embed_url(&s);
    crate::playlist::redirected_to(&s);
    crate::guard::redact(&s);
    if crate::guard::release_apk_url(&s) {
        let p = tauri::Url::parse(&s).expect("an accepted apk link parses");
        assert_eq!(p.host_str(), Some("github.com"));
        assert!(p.path().starts_with("/jake750/khama/releases/download/"), "{p}");
    }
    #[cfg(desktop)]
    {
        let link = format!(
            "khama://download?url={}",
            s.replace('%', "%25").replace('&', "%26").replace('+', "%2B")
        );
        for l in [link, format!("khama://download?url={s}"), s] {
            if let Some(u) = crate::background::link_target(&l) {
                let p = tauri::Url::parse(&u).expect("an accepted khama link parses");
                assert!(crate::guard::public_host(p.host_str().unwrap()), "{u}");
            }
        }
    }
}

fn secrets(b: &[u8]) {
    // السر في مكانه داخل رابط صحيح، والتشويه حوله
    let around = text(b).replace(|c: char| c.is_whitespace() || "\"'<>()[]".contains(c), "");
    let out = crate::guard::redact(&format!("{} https://h.example/p?a=1&sig=TOPSECRET&b={around} end", text(b)));
    assert!(!out.contains("TOPSECRET"), "{out}");
}

fn cookies(b: &[u8]) {
    let Ok(clean) = crate::cookies::clean_cookies(&text(b), 1_800_000_000) else {
        return;
    };
    // ما يُقبل يُقبل ثانية كما هو، وكل سطر فيه سبعة حقول
    assert_eq!(crate::cookies::clean_cookies(&clean, 1_800_000_000).as_deref(), Ok(clean.as_str()));
    for l in clean.lines().filter(|l| !l.starts_with("# ") && !l.is_empty()) {
        assert_eq!(l.split('\t').count(), 7, "{l:?}");
    }
    // موقع لم يختره المستخدم لا يبقى
    if let Some(kept) = crate::cookies::only_sites(&clean, |s| s == "youtube.com") {
        for l in kept.lines().filter(|l| l.contains('\t')) {
            let domain = l.trim_start_matches("#HttpOnly_").split('\t').next().unwrap();
            assert!(domain.to_ascii_lowercase().ends_with("youtube.com"), "{l:?}");
        }
    }
}

fn subtitles(b: &[u8]) {
    let s = crate::srt::decode(b);
    let cues = crate::srt::parse(&s);
    let again = crate::srt::parse(&crate::srt::write(&cues));
    assert!(again.len() <= cues.len());
    crate::srt::for_sections(&s, &[(0.0, 2.0), (3.0, 5.0)]);
    crate::convert::clean_cues(cues);
    crate::convert::words::parse_json3(&s);
}

fn tool_output(b: &[u8]) {
    crate::errors::friendly_ytdlp_error(&text(b));
    let Ok(j) = serde_json::from_slice::<Value>(b) else { return };
    crate::playlist::entries_from_ytdlp(&j);
    crate::guard::names_local_media(&j);
    crate::convert::parse_probe(std::path::Path::new("x.mp4"), 1, &j);
    crate::download::sub_langs(&j);
}

fn web_pages(b: &[u8]) {
    let s = text(b);
    let _ = crate::playlist::parse_spotify_page(&s);
    if let Some(name) = crate::playlist::folder_name(&s) {
        assert!(!name.contains(['/', '\\', ':', '\0']) && name != "..", "{name:?}");
    }
}

fn signature(b: &[u8]) {
    const SUMS: &[u8] = include_bytes!("fixtures/ytdlp-2026.12.12-SHA2-256SUMS");
    crate::ytdlp_update::signed_parts(SUMS, b);
    crate::ytdlp_update::hash_of(&text(b), "yt-dlp.exe");
    crate::ytdlp_update::is_version(&text(b));
    crate::vault::open(b);
}

fn backup(b: &[u8]) {
    let s = text(b);
    if let Ok(set) = crate::settings::parse_backup(&s) {
        assert!([0, 7, 30, 90].contains(&set.history_days) && (1..=5).contains(&set.parallel_downloads));
    }
    #[cfg(desktop)]
    if crate::backup::is_sealed(&s) {
        let Ok(v) = serde_json::from_str::<Value>(&s) else { return };
        // اشتقاق المفتاح الحقيقي عُشر ثانية: يُجرَّب ما يُرفض قبله فقط
        if !(8 * 1024..=256 * 1024).contains(&v["memoryKb"].as_u64().unwrap()) {
            assert!(crate::backup::open(&s, "12345678").is_err());
        }
    }
}

#[cfg(test)]
mod random {
    use std::time::{Duration, Instant};

    use super::ALL;

    struct Rng(u64);

    impl Rng {
        fn next(&mut self) -> u64 {
            // xorshift64*
            self.0 ^= self.0 >> 12;
            self.0 ^= self.0 << 25;
            self.0 ^= self.0 >> 27;
            self.0.wrapping_mul(0x2545_F491_4F6C_DD1D)
        }
        fn below(&mut self, n: usize) -> usize {
            (self.next() % n.max(1) as u64) as usize
        }
    }

    /// قطع يحبها المهاجم: حدود الأرقام، علامات الاتجاه، محارف التحكم، وصيغ تعني شيئًا للقارئات
    const PIECES: &[&str] = &[
        "\0",
        "\r\n",
        "\t",
        "\u{202e}",
        "\u{feff}",
        "٣",
        "𝟗",
        "ß",
        "%",
        "%00",
        "%2e%2e/",
        "../",
        "@",
        "://",
        "http://127.0.0.1/",
        "https://u:p@h/",
        "?v=",
        "&",
        "#",
        "-->",
        "00:00:01,000 --> 99999999:00:00,000",
        "-1",
        "1e308",
        "NaN",
        "18446744073709551616",
        "9999999999999999999999",
        "{",
        "}",
        "[",
        "]",
        "\"",
        "\\",
        "null",
        "<",
        "&#1114112;",
        "TRUE",
        "#HttpOnly_",
        "--",
        ".",
        ":",
        "/",
    ];

    fn mutate(rng: &mut Rng, seeds: &[&[u8]]) -> Vec<u8> {
        let mut b = seeds[rng.below(seeds.len())].to_vec();
        for _ in 0..=rng.below(6) {
            let at = rng.below(b.len() + 1);
            match rng.below(7) {
                0 if at < b.len() => b[at] ^= 1 << rng.below(8),
                1 if at < b.len() => b[at] = rng.next() as u8,
                2 => b.truncate(at),
                3 => {
                    let end = (at + rng.below(20)).min(b.len());
                    b.drain(at..end);
                }
                // تكرار جزء
                4 => {
                    let end = (at + rng.below(40)).min(b.len());
                    let part = b[at..end].to_vec();
                    for _ in 0..=rng.below(8) {
                        b.splice(at..at, part.iter().copied());
                    }
                }
                // وصل نصفين من عينتين
                5 => {
                    let other = seeds[rng.below(seeds.len())];
                    b.truncate(at);
                    b.extend_from_slice(&other[rng.below(other.len() + 1)..]);
                }
                _ => {
                    b.splice(at..at, PIECES[rng.below(PIECES.len())].bytes());
                }
            }
        }
        b
    }

    /// يشغّل `check` على عينات مشوّهة حتى ينتهي الوقت. الفشل يطبع العينة التي سببته
    fn fuzz(name: &str, seeds: &[&[u8]], check: impl Fn(&[u8]) + std::panic::RefUnwindSafe) {
        let secs = std::env::var("KHAMA_FUZZ_SECS").ok().and_then(|s| s.parse().ok()).unwrap_or(0.7);
        let end = Instant::now() + Duration::from_secs_f64(secs);
        let mut rng = Rng(0x6b68_616d_6100 ^ name.len() as u64);
        let (mut n, mut slowest) = (0u64, Duration::ZERO);
        let run = |input: &[u8]| {
            let at = Instant::now();
            if std::panic::catch_unwind(|| check(input)).is_err() {
                panic!("{name} failed on {:?}", String::from_utf8_lossy(input));
            }
            at.elapsed()
        };
        for s in seeds {
            run(s);
        }
        // للمقارنة بالجولة الموجّهة (fuzz.yml): أول عشرة آلاف مدخل عشوائي ملفات
        if let Ok(dir) = std::env::var("KHAMA_FUZZ_DUMP") {
            let dir = std::path::Path::new(&dir).join(name);
            std::fs::create_dir_all(&dir).unwrap();
            let mut rng = Rng(rng.0);
            for i in 0..10_000 {
                std::fs::write(dir.join(i.to_string()), mutate(&mut rng, seeds)).unwrap();
            }
        }
        while Instant::now() < end {
            for _ in 0..64 {
                let input = mutate(&mut rng, seeds);
                slowest = slowest.max(run(&input));
                n += 1;
            }
        }
        println!("fuzz {name:14} {n:>9} inputs, slowest {:.1} ms", slowest.as_secs_f64() * 1000.0);
        // مدخل قصير يعلّق القارئ هجوم أيضًا (تعطيل الخدمة)
        assert!(slowest < Duration::from_secs(2), "{name}: one input took {slowest:?}");
    }

    macro_rules! tests {
        ($($name:ident),*) => {$(
            #[test]
            fn $name() {
                let (name, seeds, check) = ALL.iter().find(|t| t.0 == stringify!($name)).unwrap();
                fuzz(name, seeds, check);
            }
        )*};
    }
    tests!(links, secrets, cookies, subtitles, tool_output, web_pages, signature, backup);

    #[test]
    fn every_target_has_a_test() {
        assert_eq!(ALL.len(), 8);
    }
}
