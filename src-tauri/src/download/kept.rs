use super::*;

// ======================= معلومات الرابط من المعاينة (SPD) =======================

/// ما قرأته المعاينة (`-J`) يبقى عشر دقائق: التنزيل والترجمة والصورة تبدأ منه (`--load-info-json`) بدل أن تقرأ
/// الموقع من أوله مرة ثانية (3 إلى 6 ثوانٍ على يوتيوب). في الذاكرة وحدها: فيه روابط موقّعة وكوكيز الصيغ.
/// روابط يوتيوب تعيش ست ساعات وغيرها أقصر، وإن انتهت أعاد yt-dlp ثم خامة القراءة من الرابط
const KEEP_FOR: Duration = Duration::from_secs(10 * 60);
const KEEP_MAX: usize = 6;

struct Kept {
    url: String,
    cookies: String,
    at: Instant,
    json: Arc<str>,
}

static KEPT: Mutex<Vec<Kept>> = Mutex::new(Vec::new());

/// معاينة بحساب لا تُستعمل بعد تغيير مصدر الكوكيز
fn account(s: &Settings) -> String {
    format!("{}:{}", s.cookies_mode, s.cookies_browser)
}

/// فيديو واحد مسجَّل وحده: قائمة تُقرأ عناصرها عند التنزيل، وبث جارٍ أو لم يبدأ يتغيّر كل ثانية
pub(super) fn keepable(j: &Value) -> bool {
    let kind = j["_type"].as_str().unwrap_or("video");
    let recorded = j["is_live"].as_bool() != Some(true) && matches!(j["live_status"].as_str(), None | Some("not_live" | "was_live"));
    kind == "video" && recorded && (j["formats"].as_array().is_some_and(|f| !f.is_empty()) || j["url"].is_string())
}

pub(super) fn keep_info(url: &str, s: &Settings, j: &Value, raw: &str) {
    if !keepable(j) {
        return;
    }
    let mut kept = KEPT.lock_ok();
    kept.retain(|k| k.url != url && k.at.elapsed() < KEEP_FOR);
    if kept.len() >= KEEP_MAX {
        kept.remove(0);
    }
    kept.push(Kept {
        url: url.to_string(),
        cookies: account(s),
        at: Instant::now(),
        json: raw.trim().into(),
    });
}

fn find(url: &str, s: &Settings) -> Option<Arc<str>> {
    let who = account(s);
    KEPT.lock_ok()
        .iter()
        .find(|k| k.url == url && k.cookies == who && k.at.elapsed() < KEEP_FOR)
        .map(|k| k.json.clone())
}

pub(crate) fn forget_info(url: &str) {
    KEPT.lock_ok().retain(|k| k.url != url);
}

/// ملف الكوكيز تغيّر أو حُذف: ما قُرئ بالحساب القديم لا يُستعمل
pub(crate) fn forget_all_info() {
    KEPT.lock_ok().clear();
}

/// ملف معلومات المعاينة في مجلد العمل، يُحذف حين تُسقط القيمة. None = لا معاينة حديثة، فيُقرأ الموقع
pub(crate) struct InfoFile(PathBuf);

impl InfoFile {
    pub(crate) fn of(url: &str, s: &Settings, dir: &Path) -> Option<InfoFile> {
        Self::write(&find(url, s)?, dir)
    }

    fn write(json: &str, dir: &Path) -> Option<InfoFile> {
        static N: AtomicU64 = AtomicU64::new(0);
        std::fs::create_dir_all(dir).ok()?;
        let p = dir.join(format!("info-{}.json", N.fetch_add(1, Ordering::Relaxed)));
        crate::persist::write_atomic_private(&p, json.as_bytes()).ok()?;
        Some(InfoFile(p))
    }

    /// معاينة حديثة للرابط بحساب الإعدادات الحالية (تحليل رابط بلا تنزيل)
    pub(crate) fn recent(app: &AppHandle, url: &str, dir: &Path) -> Option<InfoFile> {
        let s = app.state::<SettingsState>().0.lock_ok().clone();
        Self::of(url, &first_attempt(url, &s), dir)
    }

    /// ما طبعه `-J` للتو، إن كان فيديو واحدًا
    pub(crate) fn from_json(j: &Value, raw: &str, dir: &Path) -> Option<InfoFile> {
        if keepable(j) { Self::write(raw.trim(), dir) } else { None }
    }

    pub(crate) fn json(&self) -> Option<Value> {
        serde_json::from_slice(&std::fs::read(&self.0).ok()?).ok()
    }

    /// الوسائط نفسها، ومن الملف بدل الرابط (آخر وسيطين: ‎`--`‎ ثم الرابط)
    pub(crate) fn replace_url(&self, args: &mut Vec<String>) {
        from_info(args, &self.0);
    }
}

impl Drop for InfoFile {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

pub(super) fn from_info(args: &mut Vec<String>, file: &Path) {
    if args.len() >= 2 && args[args.len() - 2] == "--" {
        args.truncate(args.len() - 2);
        args.extend(["--load-info-json".into(), file.to_string_lossy().into_owned()]);
    }
}

#[cfg(test)]
mod kept_tests {
    use super::*;
    use serde_json::json;

    fn with(mode: &str) -> Settings {
        Settings {
            cookies_mode: mode.into(),
            ..Default::default()
        }
    }

    #[test]
    fn a_preview_is_reused_only_for_the_same_link_and_account() {
        let (u, s) = ("https://kept.test/a", with("none"));
        let j = json!({"title": "t", "formats": [{"format_id": "1"}]});
        keep_info(u, &s, &j, "{\"title\":\"t\"}\n");
        assert_eq!(find(u, &s).as_deref(), Some("{\"title\":\"t\"}"));
        assert!(find("https://kept.test/b", &s).is_none());
        assert!(find(u, &with("file")).is_none(), "حساب آخر");
        forget_info(u);
        assert!(find(u, &s).is_none());
    }

    #[test]
    fn live_and_lists_are_read_again() {
        let f = json!([{"format_id": "1"}]);
        assert!(keepable(&json!({"formats": f})));
        assert!(keepable(&json!({"formats": f, "live_status": "was_live", "is_live": false})));
        assert!(!keepable(&json!({"formats": f, "is_live": true})));
        assert!(!keepable(&json!({"formats": f, "live_status": "is_upcoming"})));
        assert!(!keepable(&json!({"_type": "playlist", "entries": []})));
        assert!(!keepable(&json!({"formats": []})));
    }

    #[test]
    fn the_link_is_replaced_by_the_info_file() {
        let mut a: Vec<String> = ["-f", "b", "--", "https://x.y"].map(String::from).to_vec();
        from_info(&mut a, Path::new("i.json"));
        assert_eq!(a, ["-f", "b", "--load-info-json", "i.json"]);
    }
}
