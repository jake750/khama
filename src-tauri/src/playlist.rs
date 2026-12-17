//! قوائم التشغيل: نقرأ عناصر القائمة (دون تنزيل) لتختار الواجهة منها ما يُنزَّل.
//!
//! - يوتيوب وساوندكلاود وأغلب المواقع: yt-dlp مع --flat-playlist (سريع: لا يفتح كل عنصر).
//! - سبوتيفاي: أغانيه محمية ولا تُنزَّل منه، فنقرأ أسماء الأغاني من صفحة المشغّل المضمَّن
//!   (open.spotify.com/embed/...) ونبحث عن كل أغنية في YouTube Music عند التنزيل
//!   (قسم "الأغاني" يعطي النسخة الأصلية، لا فيديو كليب أو أداءً حيًا).
//!   نجلب الصفحة بـ yt-dlp نفسه (--dump-pages) حتى يعمل الشيء نفسه على الكمبيوتر والهاتف
//!   دون مكتبة اتصال إضافية.

use base64::Engine;
use serde::Serialize;
use serde_json::Value;

use crate::errors::AppError;

/// عنصر في القائمة: url هو ما يُعطى لـ yt-dlp عند التنزيل
#[derive(Debug, Clone, Serialize, PartialEq)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct Entry {
    pub url: String,
    pub title: String,
    pub uploader: Option<String>,
    pub duration: Option<f64>,
    pub thumbnail: Option<String>,
    /// بث جارٍ الآن (قناة الأخبار أو محطة 24 ساعة): لا ينتهي تنزيله، فلا يُحدَّد تلقائيًا (RDG-10)
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub live: bool,
}

/// بحث في أغاني YouTube Music. التنزيل يأخذ أول نتيجة (--playlist-items 1)
pub const MUSIC_SEARCH: &str = "https://music.youtube.com/search?q=";

/// "Ashe - Stop!" → "Ashe+-+Stop%21" (ترميز النص داخل الرابط)
fn query_encode(q: &str) -> String {
    let mut out = String::new();
    for b in q.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => out.push(b as char),
            b' ' => out.push('+'),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

pub fn music_search_url(query: &str) -> String {
    format!("{MUSIC_SEARCH}{}#songs", query_encode(query))
}

// ======================= yt-dlp =======================

/// "https://soundcloud.com/forss/city-ports" → "city ports" (ساوندكلاود لا يعطي العناوين مع --flat-playlist)
fn title_from_url(url: &str) -> String {
    let path = url.split(['?', '#']).next().unwrap_or(url);
    let slug = path.trim_end_matches('/').rsplit('/').next().unwrap_or("");
    let t = slug.replace(['-', '_'], " ");
    let t = t.trim();
    if t.is_empty() { url.to_string() } else { t.to_string() }
}

fn str_field(e: &Value, keys: &[&str]) -> Option<String> {
    keys.iter()
        .find_map(|k| e[*k].as_str().filter(|s| !s.trim().is_empty()))
        .map(|s| s.trim().to_string())
}

/// عناصر القائمة وعناصر القوائم التي في داخلها بالترتيب: رابط قناة (youtube.com/@x) يعطي تبويباتها
/// (الفيديوهات، المباشر، Shorts) قوائمَ فيها عناصرها، فكانت تُسقط كلها ويظهر «القائمة فارغة» (RDG-1)
fn flat_entries(j: &Value, depth: u8) -> Vec<&Value> {
    let Some(list) = j["entries"].as_array() else { return vec![] };
    list.iter()
        .flat_map(|e| {
            if depth < 3 && e["_type"].as_str() == Some("playlist") && e["entries"].is_array() {
                flat_entries(e, depth + 1)
            } else {
                vec![e]
            }
        })
        .collect()
}

/// عناصر قائمة من مخرجات `yt-dlp -J --flat-playlist`
pub fn entries_from_ytdlp(j: &Value) -> Vec<Entry> {
    // صفحة عادية قد تضع الملف نفسه في وسمَي <video> (للحاسوب وللهاتف): يُعرض ويُنزَّل مرة واحدة
    let mut seen = std::collections::HashSet::new();
    flat_entries(j, 0)
        .into_iter()
        .filter(|e| !e.is_null())
        // قائمة داخل قائمة (مثل تبويبات قناة) لا تُنزَّل كملف واحد
        .filter(|e| {
            e["_type"].as_str() != Some("playlist")
                && !e["ie_key"]
                    .as_str()
                    .is_some_and(|k| k.ends_with("Tab") || k.contains("Playlist") || k.ends_with("Folder"))
                // بث مجدول لم يبدأ: لا شيء يُنزَّل، وكان يُحدَّد ثم يفشل ببطاقة خطأ (RDG-10)
                && e["live_status"].as_str() != Some("is_upcoming")
        })
        .filter_map(|e| {
            let url =
                str_field(e, &["url", "webpage_url", "original_url"]).filter(|u| u.starts_with("http://") || u.starts_with("https://"))?;
            if !seen.insert(url.clone()) {
                return None;
            }
            let title = str_field(e, &["title", "track"]).unwrap_or_else(|| title_from_url(&url));
            // أصغر صورة مصغّرة تكفي للقائمة
            let thumbnail = e["thumbnails"]
                .as_array()
                .and_then(|t| t.first())
                .and_then(|t| t["url"].as_str())
                .or(e["thumbnail"].as_str())
                .map(String::from);
            Some(Entry {
                uploader: str_field(e, &["uploader", "channel", "artist"]),
                duration: e["duration"].as_f64().filter(|d| *d > 0.0),
                live: e["live_status"].as_str() == Some("is_live") || e["is_live"].as_bool() == Some(true),
                thumbnail,
                title,
                url,
            })
        })
        .collect()
}

// ======================= سبوتيفاي =======================

/// رابط سبوتيفاي → رابط المشغّل المضمَّن الذي فيه قائمة الأغاني
/// (playlist / album / track / artist، مع أو بدون /intl-xx/ و ?si=...). صفحة الفنان المضمَّنة فيها أشهر
/// عشر أغانٍ له؛ كان رابطه يذهب لـ yt-dlp فيرفضه بـ «DRM» (RDG-19)
pub fn spotify_embed_url(url: &str) -> Option<String> {
    let rest = url.trim().strip_prefix("https://").or_else(|| url.trim().strip_prefix("http://"))?;
    let (host, path) = rest.split_once('/')?;
    if !matches!(host, "open.spotify.com" | "play.spotify.com") {
        return None;
    }
    let path = path.split(['?', '#']).next().unwrap_or("");
    let segs: Vec<&str> = path
        .split('/')
        .filter(|s| !s.is_empty() && *s != "embed" && !s.starts_with("intl-"))
        .collect();
    match segs.as_slice() {
        [kind @ ("playlist" | "album" | "track" | "artist"), id, ..] if id.chars().all(|c| c.is_ascii_alphanumeric()) => {
            Some(format!("https://open.spotify.com/embed/{kind}/{id}"))
        }
        _ => None,
    }
}

/// آخر رابط انتقل إليه yt-dlp («[redirect] Following redirect to …»). رابط مختصر (spotify.link من زر
/// المشاركة في تطبيق Spotify) ينتهي في open.spotify.com، فيرفضه yt-dlp («DRM»)، وقائمته تُقرأ من المشغّل
/// المضمَّن كالرابط الكامل (RDG-11)
pub fn redirected_to(stderr: &str) -> Option<&str> {
    const MARK: &str = "Following redirect to ";
    stderr
        .lines()
        .filter_map(|l| l.find(MARK).map(|i| l[i + MARK.len()..].trim()))
        .next_back()
        .filter(|u| u.starts_with("https://") || u.starts_with("http://"))
}

/// الصفحة من مخرجات `yt-dlp --dump-pages`: سطر base64 بعد "Dumping request to"
pub fn page_from_dump(stdout: &str) -> Option<String> {
    let mut lines = stdout.lines();
    lines.find(|l| l.contains("Dumping request to"))?;
    let b64 = lines.next()?.trim();
    let bytes = base64::engine::general_purpose::STANDARD.decode(b64).ok()?;
    Some(String::from_utf8_lossy(&bytes).into_owned())
}

pub struct SpotifyList {
    pub title: String,
    pub owner: Option<String>,
    pub thumbnail: Option<String>,
    pub entries: Vec<Entry>,
}

fn search_entry(title: &str, artists: Option<&str>, duration_ms: Option<f64>) -> Entry {
    let query = match artists {
        Some(a) if !a.is_empty() => format!("{a} {title}"),
        _ => title.to_string(),
    };
    Entry {
        url: music_search_url(&query),
        title: title.to_string(),
        uploader: artists.map(String::from).filter(|a| !a.is_empty()),
        duration: duration_ms.map(|ms| ms / 1000.0).filter(|d| *d > 0.0),
        thumbnail: None,
        live: false,
    }
}

/// يقرأ قائمة الأغاني من صفحة المشغّل المضمَّن (JSON داخل __NEXT_DATA__)
pub fn parse_spotify_page(html: &str) -> Result<SpotifyList, AppError> {
    const START: &str = r#"<script id="__NEXT_DATA__" type="application/json">"#;
    let fail = || AppError::new("spotifyFailed");
    let from = html.find(START).ok_or_else(fail)? + START.len();
    let len = html[from..].find("</script>").ok_or_else(fail)?;
    let j: Value = serde_json::from_str(&html[from..from + len]).map_err(|_| fail())?;
    let e = &j["props"]["pageProps"]["state"]["data"]["entity"];
    if e.is_null() {
        return Err(fail());
    }
    let name = str_field(e, &["name", "title"]).unwrap_or_else(|| "Spotify".into());
    // الفنان: subtitle وصف القائمة («Top tracks»)، لا صاحبها
    let artist = e["type"].as_str() == Some("artist");
    let owner = str_field(e, &["subtitle"]).filter(|_| !artist);
    let title = match str_field(e, &["subtitle"]).filter(|_| artist) {
        Some(what) => format!("{name} · {what}"),
        None => name,
    };
    let thumbnail = e["coverArt"]["sources"]
        .as_array()
        .and_then(|s| s.iter().rev().find_map(|x| x["url"].as_str()))
        .map(String::from);

    let mut entries: Vec<Entry> = e["trackList"]
        .as_array()
        .map(|list| {
            list.iter()
                .filter_map(|t| {
                    let name = str_field(t, &["title", "name"])?;
                    Some(search_entry(&name, str_field(t, &["subtitle"]).as_deref(), t["duration"].as_f64()))
                })
                .collect()
        })
        .unwrap_or_default();

    // رابط أغنية واحدة: لا قائمة، الأغنية نفسها هي الكيان
    if entries.is_empty() && e["type"].as_str() == Some("track") {
        let artists = e["artists"]
            .as_array()
            .map(|a| a.iter().filter_map(|x| x["name"].as_str()).collect::<Vec<_>>().join(", "))
            .filter(|a| !a.is_empty())
            .or_else(|| owner.clone());
        let ms = e["duration"].as_f64().or(e["duration"]["totalMilliseconds"].as_f64());
        entries.push(search_entry(&title, artists.as_deref(), ms));
    }
    if entries.is_empty() {
        return Err(AppError::new("playlistEmpty"));
    }
    Ok(SpotifyList {
        title,
        owner,
        thumbnail,
        entries,
    })
}

// ======================= اسم مجلد القائمة =======================

/// اسم جهاز محجوز في Windows (CON، AUX، COM1…COM9، LPT0…)، ولو تبعه امتداد: لا يُنشأ ملف أو مجلد به
#[cfg(desktop)]
pub fn windows_reserved(name: &str) -> bool {
    let base = name.split('.').next().unwrap_or("").trim_end().to_ascii_uppercase();
    matches!(base.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || (base.len() == 4 && (base.starts_with("COM") || base.starts_with("LPT")) && base.as_bytes()[3].is_ascii_digit())
}

/// اسم القائمة → اسم مجلد صالح على كل الأنظمة (أو None إن لم يبقَ منه شيء)
#[cfg(desktop)]
pub fn folder_name(name: &str) -> Option<String> {
    let cleaned: String = name
        .chars()
        .map(|c| if c.is_control() || "<>:\"/\\|?*".contains(c) { ' ' } else { c })
        .collect();
    let cleaned = cleaned.split_whitespace().collect::<Vec<_>>().join(" ");
    let cleaned: String = cleaned.chars().take(100).collect();
    let mut cleaned = cleaned.trim_matches(|c: char| c == '.' || c == ' ').to_string();
    // أسماء أجهزة محجوزة في Windows (قائمة اسمها «Aux» أو «Con»): لا يُنشأ مجلد بها فيفشل كل عنصر
    // الشرطة بعد الاسم قبل أول نقطة: «con.mix_» يبقى محجوزًا (ما قبل النقطة CON)، و«con_.mix» لا
    if windows_reserved(&cleaned) {
        let at = cleaned.find('.').unwrap_or(cleaned.len());
        cleaned.insert(at, '_');
    }
    (!cleaned.is_empty()).then_some(cleaned)
}

// ======================= اختبارات =======================

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn spotify_urls() {
        assert_eq!(
            spotify_embed_url("https://open.spotify.com/playlist/37i9dQZF1DXcBWIGoYBM5M?si=abc").as_deref(),
            Some("https://open.spotify.com/embed/playlist/37i9dQZF1DXcBWIGoYBM5M")
        );
        assert_eq!(
            spotify_embed_url("https://open.spotify.com/intl-ar/album/4aawyAB9vmqN3uQ7FjRGTy").as_deref(),
            Some("https://open.spotify.com/embed/album/4aawyAB9vmqN3uQ7FjRGTy")
        );
        assert_eq!(
            spotify_embed_url("https://open.spotify.com/intl-fr/artist/4dpARuHxo51G3z768sgnrY?si=x").as_deref(),
            Some("https://open.spotify.com/embed/artist/4dpARuHxo51G3z768sgnrY")
        );
        assert!(spotify_embed_url("https://open.spotify.com/episode/abc").is_none());
        assert!(spotify_embed_url("https://www.youtube.com/playlist?list=x").is_none());
        assert!(spotify_embed_url("https://open.spotify.com/track/../../x").is_none());
    }

    /// RDG-11: stderr حقيقي لـ yt-dlp 2026.10.26 على رابط spotify.link، ثم شكل الرابط حين يذهب لقائمة
    #[test]
    fn spotify_short_link_redirect() {
        let err = "ERROR: [DRM] The requested site is known to use DRM protection. It will NOT be supported.
[generic] Extracting URL: https://spotify.link/ZsBKcfZqfDb
[generic] ZsBKcfZqfDb: Downloading webpage
[redirect] Following redirect to https://open.spotify.com/
[DRM] Extracting URL: https://open.spotify.com/";
        assert_eq!(redirected_to(err), Some("https://open.spotify.com/"));
        assert_eq!(redirected_to(err).and_then(spotify_embed_url), None);
        let to_list = "[redirect] Following redirect to https://open.spotify.com/playlist/37i9dQZF1DXcBWIGoYBM5M?si=1&_branch_match_id=9";
        assert_eq!(
            redirected_to(to_list).and_then(spotify_embed_url).as_deref(),
            Some("https://open.spotify.com/embed/playlist/37i9dQZF1DXcBWIGoYBM5M")
        );
        assert_eq!(redirected_to("ERROR: Unsupported URL"), None);
    }

    #[test]
    fn ytdlp_entries() {
        let j = json!({ "_type": "playlist", "entries": [
            { "url": "https://www.youtube.com/watch?v=a", "title": "A", "duration": 61.0, "channel": "Ch",
              "thumbnails": [{ "url": "https://i/s.jpg" }, { "url": "https://i/l.jpg" }] },
            { "url": "https://soundcloud.com/forss/city-ports", "ie_key": "Soundcloud" },
            { "url": "https://www.youtube.com/@x/shorts", "ie_key": "YoutubeTab", "title": "Shorts" },
            null,
            { "url": "not-a-link", "title": "bad" },
            { "url": "https://www.youtube.com/watch?v=a", "title": "A again" }
        ]});
        let e = entries_from_ytdlp(&j);
        assert_eq!(e.len(), 2);
        assert_eq!(e[0].title, "A");
        assert_eq!(e[0].uploader.as_deref(), Some("Ch"));
        assert_eq!(e[0].thumbnail.as_deref(), Some("https://i/s.jpg"));
        assert_eq!(e[1].title, "city ports");
    }

    /// RDG-1: مخرجات yt-dlp 2026.10.26 الحقيقية لرابط قناة (youtube.com/@3blue1brown، مختصرة):
    /// ثلاث قوائم (Videos، Live، Shorts) وعناصرها داخلها. كانت تُسقط كلها فـ«القائمة فارغة»
    #[test]
    fn channel_tabs_are_flattened() {
        let j = json!({ "_type": "playlist", "title": "3Blue1Brown", "entries": [
            { "_type": "playlist", "title": "3Blue1Brown - Videos", "entries": [
                { "_type": "url", "ie_key": "Youtube", "url": "https://www.youtube.com/watch?v=j2OwxOGwadU",
                  "title": "This solution defies* expectations", "duration": 1038 },
                { "_type": "url", "ie_key": "Youtube", "url": "https://www.youtube.com/watch?v=zqzk43bSdDI", "title": "B", "duration": 819 }
            ]},
            { "_type": "playlist", "title": "3Blue1Brown - Live", "entries": [
                { "_type": "url", "ie_key": "Youtube", "url": "https://www.youtube.com/watch?v=QvuQH4_05LI",
                  "title": "Tips", "duration": 4100, "live_status": "was_live" }
            ]},
            { "_type": "playlist", "title": "3Blue1Brown - Shorts", "entries": [
                { "_type": "url", "ie_key": "Youtube", "url": "https://www.youtube.com/shorts/FRxrnyYaNuc", "title": "16 ants on a circle" },
                { "_type": "url", "ie_key": "Youtube", "url": "https://www.youtube.com/watch?v=j2OwxOGwadU", "title": "dup" }
            ]}
        ]});
        let e = entries_from_ytdlp(&j);
        let urls: Vec<&str> = e.iter().map(|x| x.url.as_str()).collect();
        assert_eq!(
            urls,
            [
                "https://www.youtube.com/watch?v=j2OwxOGwadU",
                "https://www.youtube.com/watch?v=zqzk43bSdDI",
                "https://www.youtube.com/watch?v=QvuQH4_05LI",
                "https://www.youtube.com/shorts/FRxrnyYaNuc"
            ]
        );
        assert_eq!(e[0].duration, Some(1038.0));
    }

    /// RDG-10: تبويب البث في قناة NASA (yt-dlp 2026.10.26، مختصر): بث مجدول، وبثّان على مدار الساعة، وتسجيل
    #[test]
    fn upcoming_streams_are_dropped_and_live_ones_marked() {
        let j = json!({ "_type": "playlist", "title": "NASA - Live", "entries": [
            { "_type": "url", "url": "https://www.youtube.com/watch?v=R19FrlmQu7I", "title": "Port Relocation", "live_status": "is_upcoming" },
            { "_type": "url", "url": "https://www.youtube.com/watch?v=-7rurBIgjgw", "title": "Live Video from the ISS", "live_status": "is_live" },
            { "_type": "url", "url": "https://www.youtube.com/watch?v=sdqmf-ZuWJ4", "title": "First Images", "duration": 2902, "live_status": "was_live" }
        ]});
        let e = entries_from_ytdlp(&j);
        assert_eq!(e.len(), 2);
        assert!(e[0].live && !e[1].live);
        assert_eq!(serde_json::to_value(&e[1]).unwrap().get("live"), None);
    }

    #[test]
    fn spotify_page() {
        let data = json!({ "props": { "pageProps": { "state": { "data": { "entity": {
            "type": "playlist", "name": "Hits", "subtitle": "Spotify",
            "coverArt": { "sources": [{ "url": "https://c/1.jpg" }] },
            "trackList": [
                { "title": "Song", "subtitle": "Artist, Other", "duration": 198840 },
                { "title": "" }
            ]
        }}}}}});
        let html = format!(r#"<html><script id="__NEXT_DATA__" type="application/json">{data}</script></html>"#);
        let l = parse_spotify_page(&html).unwrap();
        assert_eq!(l.title, "Hits");
        assert_eq!(l.entries.len(), 1);
        assert_eq!(l.entries[0].url, "https://music.youtube.com/search?q=Artist%2C+Other+Song#songs");
        assert_eq!(
            music_search_url("عمرو"),
            "https://music.youtube.com/search?q=%D8%B9%D9%85%D8%B1%D9%88#songs"
        );
        assert_eq!(l.entries[0].duration, Some(198.84));
        assert!(parse_spotify_page("<html></html>").is_err());
    }

    /// RDG-19: صفحة الفنان المضمَّنة كما جاءت من open.spotify.com/embed/artist/4dpARuHxo51G3z768sgnrY (مختصرة)
    #[test]
    fn spotify_artist_page() {
        let data = json!({ "props": { "pageProps": { "state": { "data": { "entity": {
            "type": "artist", "name": "Adele", "title": "Adele", "subtitle": "Top tracks",
            "trackList": [
                { "title": "Set Fire to the Rain", "subtitle": "Adele", "duration": 242973 },
                { "title": "Someone Like You", "subtitle": "Adele", "duration": 285240 }
            ]
        }}}}}});
        let html = format!(r#"<script id="__NEXT_DATA__" type="application/json">{data}</script>"#);
        let l = parse_spotify_page(&html).unwrap();
        assert_eq!(l.title, "Adele · Top tracks");
        assert_eq!(l.owner, None);
        assert_eq!(l.entries.len(), 2);
        assert_eq!(
            l.entries[0].url,
            "https://music.youtube.com/search?q=Adele+Set+Fire+to+the+Rain#songs"
        );
    }

    #[test]
    fn dump_and_folder() {
        let b64 = base64::engine::general_purpose::STANDARD.encode("<html>hi</html>");
        let out = format!("[generic] x: Downloading webpage\n[generic] Dumping request to https://x\n{b64}\n");
        assert_eq!(page_from_dump(&out).as_deref(), Some("<html>hi</html>"));
        assert_eq!(folder_name("  My: Mix / 2024?. ").as_deref(), Some("My Mix 2024"));
        assert_eq!(folder_name("..."), None);
        assert_eq!(folder_name("Aux").as_deref(), Some("Aux_"));
        assert_eq!(folder_name("con.mix").as_deref(), Some("con_.mix"));
        for name in ["Aux", "con.mix", "COM7", "nul.a.b"] {
            assert!(!windows_reserved(&folder_name(name).unwrap()), "{name}");
        }
        assert_eq!(folder_name("COM7").as_deref(), Some("COM7_"));
        assert_eq!(folder_name("Comedy").as_deref(), Some("Comedy"));
    }
}
