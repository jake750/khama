use super::*;

// ======================= عنوان الرابط وصورته فورًا (SPD) =======================

/// ما يعرفه الموقع عن الرابط بطلب واحد صغير (oEmbed): يُعرض في أقل من ثانية بينما يقرأ yt-dlp الدقات والمدة
#[derive(Debug, Clone, Serialize, PartialEq)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct QuickInfo {
    pub title: String,
    pub thumbnail: Option<String>,
    pub uploader: Option<String>,
    pub site: String,
}

/// (اسم الموقع، رابط oEmbed) لرابط فيديو واحد من موقع يقدّمه علنًا. None = ننتظر yt-dlp.
/// قوائم وقنوات لا: عنوانها هنا لا يقول شيئًا عن عناصرها. والطلب للموقع الذي سيقرؤه yt-dlp بعده، لا لطرف آخر
pub(super) fn oembed(link: &str) -> Option<(&'static str, String)> {
    let u = tauri::Url::parse(link).ok()?;
    let host = u.host_str()?.to_ascii_lowercase();
    let host = ["www.", "m."].iter().find_map(|p| host.strip_prefix(p)).unwrap_or(&host);
    let parts: Vec<&str> = u.path_segments()?.filter(|s| !s.is_empty()).collect();
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    // الرابط المرسل بلا معاملات التتبّع (si، utm_…): المعرّف وحده يكفي
    let (site, base, target) = match (host, parts.as_slice()) {
        ("youtube.com" | "music.youtube.com" | "youtu.be", p) => {
            let id = match p {
                ["watch"] => u.query_pairs().find(|(k, _)| k == "v")?.1.into_owned(),
                [id] if host == "youtu.be" => (*id).to_string(),
                ["shorts" | "live", id, ..] => (*id).to_string(),
                _ => return None,
            };
            if id.len() != 11 || !id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_') {
                return None;
            }
            (
                "Youtube",
                "https://www.youtube.com/oembed",
                format!("https://www.youtube.com/watch?v={id}"),
            )
        }
        ("vimeo.com", [id]) if digits(id) => ("Vimeo", "https://vimeo.com/api/oembed.json", format!("https://vimeo.com/{id}")),
        ("dailymotion.com", ["video", id]) => (
            "Dailymotion",
            "https://www.dailymotion.com/services/oembed",
            format!("https://www.dailymotion.com/video/{id}"),
        ),
        ("tiktok.com", [who, "video", id]) if who.starts_with('@') && digits(id) => (
            "TikTok",
            "https://www.tiktok.com/oembed",
            format!("https://www.tiktok.com/{who}/video/{id}"),
        ),
        ("soundcloud.com", [who, track]) if !matches!(*track, "sets" | "tracks" | "albums" | "likes" | "reposts" | "popular-tracks") => (
            "Soundcloud",
            "https://soundcloud.com/oembed",
            format!("https://soundcloud.com/{who}/{track}"),
        ),
        _ => return None,
    };
    let q = tauri::Url::parse_with_params(base, [("format", "json"), ("url", &target)]).ok()?;
    Some((site, q.into()))
}

pub(super) fn parse_oembed(site: &str, body: &[u8]) -> Option<QuickInfo> {
    let j: Value = serde_json::from_slice(body).ok()?;
    let text = |k: &str| j[k].as_str().map(str::trim).filter(|s| !s.is_empty()).map(String::from);
    Some(QuickInfo {
        title: text("title")?,
        thumbnail: text("thumbnail_url").filter(|u| u.starts_with("https://")),
        uploader: text("author_name"),
        site: site.to_string(),
    })
}

/// None في كل حال غير الناجحة (موقع آخر، فيديو خاص، لا شبكة): المعاينة الكاملة تأتي بعدها على أي حال
#[tauri::command]
pub async fn quick_info(app: AppHandle, url: String) -> Option<QuickInfo> {
    let url = validate_url(&url).ok()?;
    let (site, ask) = oembed(&url)?;
    #[cfg(desktop)]
    {
        let _ = app;
        const MAX: usize = 256 * 1024;
        static HTTP: std::sync::OnceLock<Option<reqwest::Client>> = std::sync::OnceLock::new();
        let http = HTTP
            .get_or_init(|| {
                reqwest::Client::builder()
                    .timeout(Duration::from_secs(4))
                    .redirect(reqwest::redirect::Policy::limited(2))
                    .https_only(true)
                    .user_agent("Mozilla/5.0")
                    .build()
                    .ok()
            })
            .as_ref()?;
        let mut r = http.get(ask).send().await.ok().filter(|r| r.status().is_success())?;
        let mut body = Vec::new();
        while let Some(part) = r.chunk().await.ok()? {
            if body.len() + part.len() > MAX {
                return None;
            }
            body.extend_from_slice(&part);
        }
        parse_oembed(site, &body)
    }
    // بشبكة أندرويد نفسها: لا مكتبة شبكة في Rust على الهاتف
    #[cfg(mobile)]
    {
        let body = tauri::async_runtime::spawn_blocking(move || crate::mobile::fetch_text(&app, &ask))
            .await
            .ok()?
            .ok()?;
        parse_oembed(site, body.as_bytes())
    }
}

#[cfg(test)]
mod quick_tests {
    use super::*;

    #[test]
    fn single_videos_only_and_without_tracking() {
        let ask = |u: &str| oembed(u).map(|(_, q)| q);
        let yt = Some("https://www.youtube.com/oembed?format=json&url=https%3A%2F%2Fwww.youtube.com%2Fwatch%3Fv%3Daqz-KE-bpKQ".to_string());
        for u in [
            "https://www.youtube.com/watch?v=aqz-KE-bpKQ&list=PL1&si=abc",
            "https://youtu.be/aqz-KE-bpKQ?si=abc",
            "https://m.youtube.com/shorts/aqz-KE-bpKQ",
            "https://music.youtube.com/watch?v=aqz-KE-bpKQ",
        ] {
            assert_eq!(ask(u), yt, "{u}");
        }
        for u in [
            "https://www.youtube.com/playlist?list=PL1",
            "https://www.youtube.com/@Blender",
            "https://www.youtube.com/watch?v=bad",
            "https://youtube.com.evil.test/watch?v=aqz-KE-bpKQ",
            "https://soundcloud.com/forss/sets/x",
            "https://soundcloud.com/forss/likes",
            "https://example.com/video/1",
        ] {
            assert_eq!(ask(u), None, "{u}");
        }
        assert!(ask("https://vimeo.com/76979871").is_some());
        assert!(
            ask("https://www.tiktok.com/@scout2015/video/6718335390845095173?lang=en")
                .unwrap()
                .ends_with("6718335390845095173")
        );
    }

    #[test]
    fn a_reply_without_a_title_is_no_preview() {
        let q = parse_oembed("Vimeo", br#"{"title":" T ","author_name":"","thumbnail_url":"http://x/y.jpg"}"#).unwrap();
        assert_eq!((q.title.as_str(), q.thumbnail, q.uploader), ("T", None, None));
        assert!(parse_oembed("Vimeo", b"{}").is_none());
        assert!(parse_oembed("Vimeo", b"<html>").is_none());
    }
}
