use super::*;

// ======================= العملية الكاملة =======================

pub(crate) fn jobs_root(app: &AppHandle) -> Result<PathBuf, AppError> {
    let dir = app
        .path()
        .app_cache_dir()
        .map_err(|e| AppError::with_detail("cacheDir", e.to_string()))?
        .join("jobs");
    // هنا يكتب FFmpeg المعزول (sandbox.rs). مرة لكل تشغيل، ومرة أخرى إن حُذف المجلد («امحُ كل بياناتي»)
    static OPENED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if !OPENED.swap(true, Ordering::SeqCst) || !dir.is_dir() {
        let _ = std::fs::create_dir_all(&dir);
        crate::sandbox::open_dir(&dir);
    }
    Ok(dir)
}

/// كم يبقى تنزيل منقطع قابلًا للاستكمال
const RESUME_FOR: std::time::Duration = std::time::Duration::from_secs(3 * 24 * 3600);

/// يُستدعى عند بدء التطبيق: يحذف بقايا عمليات قديمة (لو أُغلق التطبيق فجأة)،
/// ويُبقي مجلدات التنزيلات المنقطعة الحديثة (r…) ليكمل منها طلب التنزيل نفسه (T-56)
pub fn clean_stale_jobs(app: &AppHandle) {
    let Ok(entries) = jobs_root(app).and_then(|r| std::fs::read_dir(r).map_err(AppError::from)) else {
        return;
    };
    let fresh = |e: &std::fs::DirEntry| {
        e.metadata()
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| t.elapsed().ok())
            .is_some_and(|age| age < RESUME_FOR)
    };
    let remove = |p: std::path::PathBuf| {
        let _ = if p.is_dir() {
            std::fs::remove_dir_all(p)
        } else {
            std::fs::remove_file(p)
        };
    };
    for e in entries.flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        // نسخ الملفات المختارة على أندرويد (content://): قائمة التحويل والبطاقات المنقطعة تُستعاد بعد أن يقتل
        // النظام التطبيق في الخلفية، وكانت مدخلاتها تُحذف هنا عند كل فتح. يُحذف منها القديم وحده
        if name == "import" && e.path().is_dir() {
            for f in std::fs::read_dir(e.path()).into_iter().flatten().flatten() {
                if !fresh(&f) {
                    remove(f.path());
                }
            }
            continue;
        }
        if !(is_resumable_dir(&name) && fresh(&e)) {
            remove(e.path());
        }
    }
}

pub(super) fn is_resumable_dir(name: &str) -> bool {
    name.len() == 17 && name.starts_with('r') && name[1..].bytes().all(|b| b.is_ascii_hexdigit())
}

/// اسم مجلد العمل لطلب تنزيل: ثابت للطلب نفسه (الرابط والخيارات)، فإن انقطع التنزيل
/// (إغلاق التطبيق، انقطاع الكهرباء) وطُلب مرة أخرى، وجد yt-dlp ملف .part فأكمل منه (T-56)
pub(super) fn resume_key(req: &DownloadRequest) -> String {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    format!("{req:?}").hash(&mut h);
    format!("r{:016x}", h.finish())
}

/// مجلدات عمل مستعملة الآن: طلبان متطابقان معًا لا يتشاركان مجلدًا
static ACTIVE_DIRS: Mutex<Option<std::collections::HashSet<String>>> = Mutex::new(None);

/// يحجز مجلد العمل. للاستكمال نُبقي ما نزّله yt-dlp (work للأجزاء، out لما اكتمل)
/// ونحذف ما بعده من مراحل (تحويل، فصل) لتُعاد من أولها
pub(super) fn claim_job_dir(root: &Path, id: u64, req: &DownloadRequest) -> (PathBuf, Option<String>) {
    // تنزيل خاص: مجلد باسم رقمه لا يُستكمل بعد إغلاق التطبيق، فيُحذف بما فيه عند الفتح التالي
    if req.private {
        let dir = root.join(id.to_string());
        prune_for_resume(&dir, true);
        return (dir, None);
    }
    let key = resume_key(req);
    let mut active = ACTIVE_DIRS.lock_ok();
    if !active.get_or_insert_with(Default::default).insert(key.clone()) {
        return (root.join(id.to_string()), None);
    }
    let dir = root.join(&key);
    prune_for_resume(&dir, true);
    (dir, Some(key))
}

/// يحذف من مجلد العمل كل شيء إلا work وout، وفي مجلدات المقاطع (clip0، clip1…) ما سُلّم أيضًا:
/// كانت تُحذف كلها فيُنزّل المقطع المسلَّم مرة ثانية باسم «(1)» وتضيع أجزاء الباقي (RD20، T-56)
fn prune_for_resume(dir: &Path, top: bool) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for e in entries.flatten() {
        let name = e.file_name();
        let name = name.to_string_lossy();
        let p = e.path();
        if name == "work" || name == "out" || (!top && name == DELIVERED) {
            continue;
        }
        if top
            && p.is_dir()
            && name
                .strip_prefix("clip")
                .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
        {
            prune_for_resume(&p, false);
            continue;
        }
        let _ = if p.is_dir() {
            std::fs::remove_dir_all(p)
        } else {
            std::fs::remove_file(p)
        };
    }
}

pub(super) fn release_job_dir(key: Option<String>) {
    if let (Some(k), Some(set)) = (key, ACTIVE_DIRS.lock_ok().as_mut()) {
        set.remove(&k);
    }
}

/// أغنية من سبوتيفاي (T-46): كانت تُنزَّل أول نتيجة لبحث YouTube Music كما هي، فقد تكون
/// نسخة حية أو غلافًا أو أغنية أخرى. نقرأ أول 5 نتائج (بلا فتح كل واحدة) ونختار الأنسب.
/// None = نترك البحث كما هو (yt-dlp يأخذ أول نتيجة).
async fn pick_song(tools: &Tools, cookies: &[String], req: &DownloadRequest) -> Option<String> {
    if req.expect_title.is_none() && req.expect_duration.is_none() {
        return None;
    }
    let mut args = tools::ytdlp_base_args(tools);
    args.extend(cookies.iter().cloned());
    args.extend(["-J", "--flat-playlist", "--playlist-items", "1:5", "--"].map(String::from));
    args.push(req.url.clone());
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let (ok, out, _) = run_probe(tools, &args, false).await.ok()?;
    let json: serde_json::Value = serde_json::from_str(&out).ok().filter(|_| ok)?;
    let found: Vec<SongHit> = json["entries"]
        .as_array()?
        .iter()
        .filter_map(|e| {
            Some(SongHit {
                url: e["url"].as_str().or(e["webpage_url"].as_str())?.to_string(),
                title: e["title"].as_str().unwrap_or_default().to_string(),
                duration: e["duration"].as_f64(),
            })
        })
        .collect();
    best_song(&found, req.expect_title.as_deref(), req.expect_duration)
}

/// الرابط الذي اختاره البحث يأتي من نتائج الموقع: يمرّ بفحص روابط الواجهة نفسه (http/https باسم موقع) قبل أن
/// يحلّ محل رابط المستخدم في التنزيل (SEC-12). غير ذلك = نترك البحث كما هو
pub(super) fn song_url(picked: Option<String>) -> Option<String> {
    picked.and_then(|u| validate_url(&u).ok())
}

pub(super) struct SongHit {
    pub url: String,
    pub title: String,
    pub duration: Option<f64>,
}

/// كلمات تعني نسخة غير الأصلية، إلا إن كانت في عنوان سبوتيفاي نفسه
const VARIANTS: &[&str] = &[
    "live",
    "cover",
    "remix",
    "karaoke",
    "instrumental",
    "acoustic",
    "sped up",
    "slowed",
    "مباشر",
    "ريمكس",
];

fn norm(s: &str) -> String {
    s.to_lowercase()
        .chars()
        .map(|c| if c.is_alphanumeric() { c } else { ' ' })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// أعلى نقاطًا: العنوان نفسه، ثم يحتويه، والمدة القريبة (10 ثوانٍ أو 5%) إن عُرفت،
/// وخصم لنسخة حية أو غلاف لم تُطلب. التعادل لترتيب YouTube Music. لا نتائج = None
pub(super) fn best_song(found: &[SongHit], title: Option<&str>, duration: Option<f64>) -> Option<String> {
    let want = title.map(norm).unwrap_or_default();
    let score = |h: &SongHit| {
        let got = norm(&h.title);
        let mut s = 0i32;
        if !want.is_empty() {
            if got == want {
                s += 4;
            } else if got.contains(&want) {
                s += 2;
            }
            if VARIANTS.iter().any(|v| got.contains(v) && !want.contains(v)) {
                s -= 5;
            }
        }
        if let (Some(d), Some(e)) = (h.duration, duration) {
            s += if (d - e).abs() <= (e * 0.05).max(10.0) { 3 } else { -3 };
        }
        s
    };
    let mut best: Option<(&SongHit, i32)> = None;
    for h in found {
        let sc = score(h);
        if best.is_none_or(|(_, b)| sc > b) {
            best = Some((h, sc));
        }
    }
    best.map(|(h, _)| h.url.clone())
}

/// علامة في مجلد المقطع: سُلّم إلى هذا المسار. تبقى مع مجلد العملية بعد خطأ (T-56)
const DELIVERED: &str = "delivered.txt";

pub(super) fn mark_delivered(clip_dir: &Path, file: &Path) {
    let _ = std::fs::create_dir_all(clip_dir);
    let _ = std::fs::write(clip_dir.join(DELIVERED), file.to_string_lossy().as_bytes());
}

/// المسار الذي سُلّم إليه المقطع في محاولة سابقة، إن كان الملف ما زال هناك
pub(super) fn delivered_before(clip_dir: &Path) -> Option<PathBuf> {
    let p = PathBuf::from(std::fs::read_to_string(clip_dir.join(DELIVERED)).ok()?);
    p.is_file().then_some(p)
}

/// جلب الإضافات بجانب التنزيل. إسقاطه (فشل التنزيل أو إلغاؤه) يوقف yt-dlp الذي شغّله
struct SideTask(tauri::async_runtime::JoinHandle<Result<Option<Sidecars>, AppError>>);

impl SideTask {
    async fn done(mut self) -> Result<Option<Sidecars>, AppError> {
        (&mut self.0)
            .await
            .unwrap_or_else(|e| Err(AppError::with_detail("unknown", e.to_string())))
    }
}

impl Drop for SideTask {
    fn drop(&mut self) {
        self.0.abort();
    }
}

pub(super) async fn run_job(
    app: &AppHandle,
    id: u64,
    req: DownloadRequest,
    settings: Settings,
    job_dir: &Path,
    impersonate: bool,
    cancel: &mut watch::Receiver<bool>,
) -> Result<Option<PathBuf>, AppError> {
    let tools = tools::resolve(app)?;
    let mut req = req;
    if req.url.starts_with(playlist::MUSIC_SEARCH)
        && let Some(url) = song_url(pick_song(&tools, &cookie_args(app, &settings), &req).await)
    {
        req.url = url;
    }
    // على الهاتف: ننهي الملف داخل التطبيق ثم ننقله إلى مجلد الحفظ العام
    #[cfg(mobile)]
    let final_dir = jobs_root(app)?.join("ready");
    #[cfg(desktop)]
    let final_dir = {
        let mut base = settings::resolve_output_dir(app, &settings)?;
        // الصوت والفيديو كلٌّ في مجلده إن طلب المستخدم ذلك (U-88)
        if settings.kind_folders {
            base = base.join(if req.kind == "audio" { "Audio" } else { "Video" });
        }
        match req.subdir.as_deref().and_then(playlist::folder_name) {
            Some(sub) => base.join(sub),
            None => base,
        }
    };
    std::fs::create_dir_all(&final_dir).map_err(|e| AppError::with_detail("outputDirCreate", e.to_string()))?;
    let cookies = cookie_args(app, &settings)
        .impersonating(impersonate)
        .lightly(light(&req.url, &settings));
    let user_tpl = &settings.filename_template;
    let n = if user_tpl.contains("{n}") {
        settings::reserve_counter(app, id, &settings)
    } else {
        0
    };
    let opts = JobOptions {
        template: output_template(user_tpl, settings.site_folders, n, &today(req.tz_offset_min)),
        rate_limit_kb: settings.rate_limit_kb,
        max_name: max_name_len(&[&final_dir, &job_dir.join("work")]),
    };
    let parts = clips(&req);
    // الدمج يحتاج ffmpeg، وهو على الكمبيوتر فقط
    let join = req.join_clips && parts.len() > 1;

    // معاينة حديثة للرابط: يبدأ التنزيل منها بلا قراءة الموقع مرة ثانية (SPD)
    let info = |url: &str| if impersonate { None } else { InfoFile::of(url, &settings, job_dir) };
    let mut from = info(&req.url);
    // الترجمة والصورة ومعلومات المصدر: تُجلب مرة واحدة، مع التنزيل لا قبله (كانت تؤخّر بدايته بقراءة كاملة للموقع)
    let side = {
        let (tools, cookies, req, from) = (tools.clone(), cookies.to_vec(), req.clone(), info(&req.url));
        let (dir, mut cancel) = (job_dir.join("side"), cancel.clone());
        SideTask(tauri::async_runtime::spawn(async move {
            fetch_sidecars(&tools, &cookies, &req, from.as_ref(), &dir, &mut cancel).await
        }))
    };

    // مقطع واحد أو الملف كاملًا
    if parts.len() <= 1 {
        let section = parts.first().copied();
        let Some((file, sub)) = fetch(app, id, &tools, &cookies, &req, &opts, section, job_dir, (0, 1), &mut from, cancel).await? else {
            return Ok(None);
        };
        let Some(file) = finish(app, id, &tools, &req, file, job_dir, cancel).await? else {
            return Ok(None);
        };
        let dir = final_dir.join(sub);
        let Some(side) = side.done().await? else { return Ok(None) };
        let done = deliver_with_extras(app, &tools, &req, &file, &dir, &side, &parts, job_dir, cancel).await?;
        return Ok(done);
    }

    let count = parts.len();
    let mut files = Vec::with_capacity(count);
    for (i, sec) in parts.iter().enumerate() {
        let dir = job_dir.join(format!("clip{i}"));
        // «أعد المحاولة» بعد فشل في منتصف الملفات المنفصلة: ما سُلّم قبله لا يُنزّل ولا يُسلّم مرة ثانية (RD20)
        if !join && let Some(done) = delivered_before(&dir) {
            files.push(Err(done));
            continue;
        }
        let Some((file, sub)) = fetch(
            app,
            id,
            &tools,
            &cookies,
            &req,
            &opts,
            Some(*sec),
            &dir,
            (i, count),
            &mut from,
            cancel,
        )
        .await?
        else {
            return Ok(None);
        };
        files.push(Ok((file, dir, sub)));
    }

    if join {
        emit(
            app,
            JobUpdate {
                id,
                state: "processing",
                ..Default::default()
            },
        );
        let files: Vec<_> = files.into_iter().flatten().collect();
        let inputs: Vec<PathBuf> = files.iter().map(|(f, _, _)| f.clone()).collect();
        let Some(joined) = concat_files(&tools, &req, &inputs, &job_dir.join("joined"), cancel).await? else {
            return Ok(None);
        };
        let Some(file) = finish(app, id, &tools, &req, joined, job_dir, cancel).await? else {
            return Ok(None);
        };
        let dir = final_dir.join(&files[0].2);
        let Some(side) = side.done().await? else { return Ok(None) };
        return deliver_with_extras(app, &tools, &req, &file, &dir, &side, &parts, job_dir, cancel).await;
    }

    let Some(side) = side.done().await? else { return Ok(None) };
    // ملف لكل مقطع: نعيد مسار الأول (الواجهة تفتح مجلده)
    let mut first = None;
    let mut delivered = Vec::with_capacity(count);
    for (i, clip) in files.into_iter().enumerate() {
        let done = match clip {
            Err(done) => done,
            Ok((file, dir, sub)) => {
                let Some(file) = finish(app, id, &tools, &req, file, &dir, cancel).await? else {
                    return Ok(None);
                };
                let target = final_dir.join(sub);
                let Some(done) = deliver_with_extras(app, &tools, &req, &file, &target, &side, &parts[i..=i], &dir, cancel).await? else {
                    return Ok(None);
                };
                mark_delivered(&dir, &done);
                done
            }
        };
        delivered.push((done.clone(), parts[i]));
        first.get_or_insert(done);
    }
    #[cfg(desktop)]
    if req.timeline
        && req.kind == "video"
        && let Err(e) = write_timeline(&tools, &delivered).await
    {
        log::warn!("timeline: {}", req.loggable(&format!("{e:?}")));
    }
    Ok(first)
}
