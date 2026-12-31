//! تحديد أماكن الأدوات المضمّنة وتشغيلها.
//!
//! - khama-yt-dlp و khama-deno: ملفات "sidecar" يضعها Tauri بجانب ملف التطبيق التنفيذي.
//! - ffmpeg و ffprobe: داخل مجلد الموارد (resources/ffmpeg/bin).
//!
//! لماذا ننسخ yt-dlp إلى مجلد بيانات التطبيق؟
//! لأن مجلد التثبيت غالبًا للقراءة فقط (Program Files، أو داخل .app على macOS)،
//! وyt-dlp يحتاج أن يستبدل نفسه عند التحديث (yt-dlp -U). فننسخه مرة واحدة إلى
//! مجلد قابل للكتابة ونحدّثه هناك.

use std::{
    path::{Path, PathBuf},
    process::Stdio,
};

use serde::Serialize;
use tauri::{AppHandle, Manager};
use tokio::process::Command;

use crate::errors::AppError;

pub const EXE: &str = if cfg!(windows) { ".exe" } else { "" };

#[derive(Clone)]
pub struct Tools {
    /// البرنامج الذي نشغّله لـ yt-dlp (على الهاتف: Python، و yt-dlp أول وسيط له)
    pub ytdlp: PathBuf,
    /// وسائط تسبق وسائط yt-dlp (فارغة على الكمبيوتر)
    pub ytdlp_prefix: Vec<String>,
    /// متغيرات بيئة إضافية لكل الأدوات (مكتبات Python/FFmpeg على الهاتف)
    pub env: Vec<(String, String)>,
    /// محرّك JavaScript ليوتيوب: "deno:<path>" على الكمبيوتر، "quickjs:<path>" على الهاتف
    pub js_runtime: String,
    pub ffmpeg: PathBuf,
    pub ffprobe: PathBuf,
    /// يُمرَّر لـ yt-dlp عبر --ffmpeg-location (مجلد على الكمبيوتر، ملف ffmpeg نفسه على الهاتف)
    pub ffmpeg_dir: PathBuf,
}

#[cfg_attr(mobile, allow(dead_code))]
fn exe_dir() -> Result<PathBuf, AppError> {
    let exe = std::env::current_exe()?;
    Ok(exe.parent().map(Path::to_path_buf).unwrap_or_default())
}

#[cfg_attr(mobile, allow(dead_code))]
fn bundled_ytdlp() -> Result<PathBuf, AppError> {
    Ok(exe_dir()?.join(format!("khama-yt-dlp{EXE}")))
}

#[cfg_attr(mobile, allow(dead_code))]
fn managed_ytdlp(app: &AppHandle) -> Result<PathBuf, AppError> {
    let dir = app
        .path()
        .app_local_data_dir()
        .map_err(|e| AppError::with_detail("dataDir", e.to_string()))?
        .join("bin");
    std::fs::create_dir_all(&dir)?;
    Ok(dir.join(format!("yt-dlp{EXE}")))
}

#[cfg(desktop)]
fn missing(name: &str, path: &Path) -> AppError {
    AppError::with_param("toolMissing", name, path.display().to_string())
}

#[cfg(mobile)]
pub fn resolve(app: &AppHandle) -> Result<Tools, AppError> {
    let p = crate::mobile::paths(app)?;
    Ok(Tools {
        ytdlp: PathBuf::from(&p.python),
        ytdlp_prefix: vec![p.ytdlp.clone()],
        env: p.env.into_iter().collect(),
        js_runtime: format!("quickjs:{}", p.quickjs),
        ffmpeg: PathBuf::from(&p.ffmpeg),
        ffprobe: PathBuf::from(&p.ffprobe),
        ffmpeg_dir: PathBuf::from(&p.ffmpeg),
    })
}

/// آخر نتيجة لـ resolve (T-90): لا نعيد فحص الملفات وإنشاء المجلد في كل أمر.
/// تُمسح حين تتغيّر نسخة yt-dlp المدارة، وتُهمل إن اختفى ملف yt-dlp.
#[cfg(desktop)]
static RESOLVED: std::sync::Mutex<Option<Tools>> = std::sync::Mutex::new(None);

#[cfg(desktop)]
fn forget_resolved() {
    use crate::errors::LockExt;
    *RESOLVED.lock_ok() = None;
}

#[cfg(desktop)]
pub fn resolve(app: &AppHandle) -> Result<Tools, AppError> {
    use crate::errors::LockExt;
    // القفل حتى النهاية: أول نداء يحسب بصمات الأدوات (integrity.rs)، ومن يأتي معه ينتظره بدل أن يعيد الحساب
    let mut resolved = RESOLVED.lock_ok();
    if let Some(t) = resolved.as_ref().filter(|t| t.ytdlp.exists()) {
        return Ok(t.clone());
    }
    let tools = resolve_uncached(app)?;
    *resolved = Some(tools.clone());
    Ok(tools)
}

/// مجلد مؤقت ومخبأ لـ yt-dlp وما يشغّله داخل مجلد نفتحه له: معزولًا لا يكتب في مجلد المستخدم المؤقت ولا في
/// ‎~/.cache‎، فكان لا يبدأ، أو يعيد تنزيل مشغّل يوتيوب في كل مرة
#[cfg(desktop)]
fn work_env(app: &AppHandle) -> Vec<(String, String)> {
    if !cfg!(any(windows, target_os = "linux")) {
        return Vec::new();
    }
    let Ok(root) = app.path().app_cache_dir().map(|d| d.join("ytdlp")) else {
        return Vec::new();
    };
    let (temp, cache) = (root.join("tmp"), root.join("cache"));
    if std::fs::create_dir_all(&temp)
        .and_then(|()| std::fs::create_dir_all(&cache))
        .is_err()
    {
        return Vec::new();
    }
    // نسخ مفكوكة تركها إغلاق مفاجئ (عشرات الميغابايت لكل واحدة). ما يستعمله yt-dlp يعمل الآن لا يُحذف على Windows
    static CLEANED: std::sync::Once = std::sync::Once::new();
    CLEANED.call_once(|| {
        for e in std::fs::read_dir(&temp).into_iter().flatten().flatten() {
            let p = e.path();
            let _ = if p.is_dir() {
                std::fs::remove_dir_all(p)
            } else {
                std::fs::remove_file(p)
            };
        }
    });
    crate::sandbox::open_dir(&root);
    let text = |p: &Path| p.to_string_lossy().into_owned();
    let mut env = vec![
        ("XDG_CACHE_HOME".to_string(), text(&cache)),
        ("DENO_DIR".to_string(), text(&cache.join("deno"))),
    ];
    let names: &[&str] = if cfg!(windows) { &["TEMP", "TMP"] } else { &["TMPDIR"] };
    env.extend(names.iter().map(|n| (n.to_string(), text(&temp))));
    env
}

/// يعيد فحص بصمات الأدوات الآن (تقرير الحماية): ملف تغيّر بعد فتح التطبيق يظهر هنا
pub fn check_files(app: &AppHandle) -> Result<(), AppError> {
    #[cfg(desktop)]
    return resolve_uncached(app).map(drop);
    #[cfg(mobile)]
    resolve(app).map(drop)
}

#[cfg(desktop)]
fn resolve_uncached(app: &AppHandle) -> Result<Tools, AppError> {
    let managed = managed_ytdlp(app)?;
    // نسخة تغيّرت بعد أن كتبنا بصمتها لا تُشغَّل: المضمّنة مكانها، وتُستبدل عند الإقلاع القادم
    let ytdlp = if managed.exists() && crate::integrity::is_recorded(&managed) {
        managed
    } else {
        bundled_ytdlp()?
    };
    let deno = exe_dir()?.join(format!("khama-deno{EXE}"));
    let ffmpeg_dir = app
        .path()
        .resource_dir()
        .map_err(|e| AppError::with_detail("resourceDir", e.to_string()))?
        .join("ffmpeg")
        .join("bin");
    if !deno.exists() {
        return Err(missing("Deno", &deno));
    }
    let tools = Tools {
        ffmpeg: ffmpeg_dir.join(format!("ffmpeg{EXE}")),
        ffprobe: ffmpeg_dir.join(format!("ffprobe{EXE}")),
        ytdlp,
        ytdlp_prefix: Vec::new(),
        env: work_env(app),
        js_runtime: format!("deno:{}", deno.to_string_lossy()),
        ffmpeg_dir,
    };
    for (name, p) in [("yt-dlp", &tools.ytdlp), ("FFmpeg", &tools.ffmpeg), ("FFprobe", &tools.ffprobe)] {
        if !p.exists() {
            return Err(missing(name, p));
        }
    }
    let mut files = crate::integrity::bundled_in(&tools.ffmpeg_dir);
    files.extend([deno, tools.ytdlp.clone()]);
    crate::integrity::check_bundled(&files)?;
    Ok(tools)
}

/// أمر جاهز لتشغيل أداة: بلا نافذة سوداء على Windows، وبترميز UTF-8 (للعناوين العربية)
pub fn command(program: &Path) -> Command {
    let mut c = Command::new(program);
    c.stdin(Stdio::null())
        .env("PYTHONUTF8", "1")
        .env("PYTHONIOENCODING", "utf-8")
        .kill_on_drop(true);
    #[cfg(windows)]
    {
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        c.creation_flags(CREATE_NO_WINDOW);
    }
    #[cfg(unix)]
    {
        // مجموعة عمليات خاصة، حتى نستطيع إيقاف yt-dlp وكل ما شغّله (ffmpeg) معًا عند الإلغاء
        c.process_group(0);
    }
    c
}

/// الخيارات المشتركة لكل استدعاءات yt-dlp
pub fn ytdlp_base_args(tools: &Tools) -> Vec<String> {
    let mut a = vec![
        "--ignore-config".into(), // لا نتأثر بملف إعدادات yt-dlp لو وُجد على الجهاز
        "--encoding".into(),
        "utf-8".into(),
        "--no-playlist".into(),
        "--ffmpeg-location".into(),
        tools.ffmpeg_dir.to_string_lossy().into_owned(),
        "--js-runtimes".into(),
        tools.js_runtime.clone(),
    ];
    a.extend(crate::gate::args());
    a
}

/// ما يُسمح لـ FFmpeg بفتحه من ملف على الجهاز: ملفات فقط. قائمة تشغيل أو ملف مصنوع يشير إلى موقع أو إلى خادم
/// داخلي لا يُتبع. FFmpeg يرفضه وحده اليوم؛ هنا نكتبه فلا يتغيّر مع نسخة قادمة منه
pub const LOCAL_ONLY: &str = "file,crypto,data";

/// `-i` لملف على الجهاز
pub fn local_input(path: &str) -> [String; 4] {
    ["-protocol_whitelist", LOCAL_ONLY, "-i", path].map(String::from)
}

/// أمر yt-dlp جاهز (مع Python ومتغيرات البيئة على الهاتف)
pub fn ytdlp_command(tools: &Tools) -> Command {
    let mut c = command(&tools.ytdlp);
    c.args(&tools.ytdlp_prefix).envs(tools.env.iter().map(|(k, v)| (k, v)));
    c
}

/// أمر ffmpeg جاهز
pub fn ffmpeg_command(tools: &Tools) -> Command {
    let mut c = command(&tools.ffmpeg);
    c.envs(tools.env.iter().map(|(k, v)| (k, v)));
    c
}

/// يشغّل yt-dlp وينتظر مخرجاته كاملة، في مجموعة عمليات: إسقاط المستقبل (إلغاء أو مهلة) يقتل yt-dlp وما شغّله.
/// نسخة Windows تشغّل نفسها مرتين، فقتل الأب وحده (kill_on_drop) كان يُبقي الابن يكتب في مجلد العمل
pub async fn run_ytdlp(tools: &Tools, args: &[&str]) -> Result<(bool, String, String), AppError> {
    use tokio::io::AsyncReadExt;
    let mut child = crate::standby::spawn(tools, args).await?;
    let (mut so, mut se) = (child.stdout.take(), child.stderr.take());
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let (_, _, status) = tokio::join!(
        async {
            if let Some(p) = so.as_mut() {
                let _ = p.read_to_end(&mut out).await;
            }
        },
        async {
            if let Some(p) = se.as_mut() {
                let _ = p.read_to_end(&mut err).await;
            }
        },
        child.wait(),
    );
    Ok((
        status?.success(),
        String::from_utf8_lossy(&out).into_owned(),
        String::from_utf8_lossy(&err).into_owned(),
    ))
}

/// يشغّل أداة وينتظر مخرجاتها كاملة
pub async fn run_capture(program: &Path, args: &[&str]) -> Result<(bool, String, String), AppError> {
    let out = crate::sandbox::output(command(program).args(args)).await?;
    Ok((
        out.status.success(),
        String::from_utf8_lossy(&out.stdout).into_owned(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    ))
}

#[cfg_attr(mobile, allow(dead_code))]
async fn first_line(program: &Path, arg: &str) -> Option<String> {
    let (_, out, _) = run_capture(program, &[arg]).await.ok()?;
    out.lines().next().map(|l| l.trim().to_string())
}

/// على الهاتف: نفكّ الأدوات مبكرًا في الخلفية حتى يكون أول تنزيل سريعًا
#[cfg(mobile)]
pub async fn ensure_managed_ytdlp(app: &AppHandle) -> Result<(), AppError> {
    let app = app.clone();
    tauri::async_runtime::spawn_blocking(move || crate::mobile::paths(&app).map(|_| ()))
        .await
        .map_err(|e| AppError::with_detail("toolsSetup", e.to_string()))?
}

/// تسخين بعد الإقلاع (U-96): أول تشغيل لـ yt-dlp يفكّ Python ويقرأ مئات الملفات من القرص،
/// فتكون أول معاينة أبطأ بثوانٍ. بعد أن تهدأ الواجهة نجهّز نسخة تنتظر أول رابط (standby.rs)،
/// وعلى الهاتف نشغّل --version مرة لتكون الملفات في ذاكرة النظام.
pub fn warm_up(app: AppHandle) {
    tauri::async_runtime::spawn(async move {
        #[cfg(desktop)]
        {
            tokio::time::sleep(std::time::Duration::from_millis(1200)).await;
            crate::standby::open();
            prepare_ytdlp(&app);
        }
        #[cfg(mobile)]
        {
            tokio::time::sleep(std::time::Duration::from_secs(3)).await;
            if let Ok(tools) = resolve(&app) {
                let _ = run_ytdlp(&tools, &["--version"]).await;
            }
        }
    });
}

/// نسخة yt-dlp جاهزة للرابط القادم، إن لم تكن هناك واحدة
#[cfg(desktop)]
pub fn prepare_ytdlp(app: &AppHandle) {
    if let Ok(tools) = resolve(app) {
        crate::standby::prepare(tools);
    }
}

/// بصمة الملف المضمّن (حجمه وتاريخه): ما دامت كما هي فلا شيء يُنسخ، بلا تشغيل النسختين لمقارنة إصدارهما
#[cfg(desktop)]
fn file_stamp(p: &Path) -> Option<String> {
    let m = std::fs::metadata(p).ok()?;
    let at = m.modified().ok()?.duration_since(std::time::UNIX_EPOCH).ok()?.as_secs();
    Some(format!("{} {at}", m.len()))
}

/// أول تشغيل (أو بعد تحديث التطبيق): انسخ yt-dlp المضمّن إلى مجلد البيانات
/// إن لم يكن موجودًا هناك، أو إن كانت النسخة المضمّنة أحدث.
#[cfg(desktop)]
pub async fn ensure_managed_ytdlp(app: &AppHandle) -> Result<(), AppError> {
    let bundled = bundled_ytdlp()?;
    let managed = managed_ytdlp(app)?;
    if !bundled.exists() {
        return Ok(()); // لا شيء لننسخه؛ resolve() سيبلّغ عن النقص
    }
    // كل إقلاع كان يشغّل النسختين ليعرف إصدارهما (3 إلى 5 ثوانٍ من المعالج مع فتح التطبيق)
    let stamp_file = managed.with_file_name("bundled.txt");
    let stamp = file_stamp(&bundled);
    let check = managed.clone();
    let intact = managed.exists()
        && tauri::async_runtime::spawn_blocking(move || crate::integrity::is_recorded(&check))
            .await
            .unwrap_or(false);
    if intact && stamp.is_some() && std::fs::read_to_string(&stamp_file).ok() == stamp {
        return Ok(());
    }
    // بلا سجل صحيح لا نشغّل الملف ولو لنعرف إصداره
    let copy = if !intact {
        true
    } else {
        // إصدارات yt-dlp بصيغة YYYY.MM.DD، فالمقارنة النصية تكفي
        let b = first_line(&bundled, "--version").await.unwrap_or_default();
        let m = first_line(&managed, "--version").await.unwrap_or_default();
        b > m
    };
    if copy {
        // نسخ إلى ملف جانبي ثم إعادة تسمية: معاينة تبدأ أثناء النسخ لا تشغّل ملفًا نصف مكتوب
        let _free = crate::standby::pause().await;
        crate::integrity::check_bundled(std::slice::from_ref(&bundled))?;
        let fresh = managed.with_extension("new");
        tokio::fs::copy(&bundled, &fresh).await?;
        let copied = crate::separate::sha256_async(&fresh).await?;
        if let Err(e) = tokio::fs::rename(&fresh, &managed).await {
            // Windows: yt-dlp يعمل الآن فالملف مقفل. نحاول في التشغيل القادم
            let _ = tokio::fs::remove_file(&fresh).await;
            return Err(e.into());
        }
        crate::integrity::record(&managed, &copied)?;
        forget_resolved();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&managed, std::fs::Permissions::from_mode(0o755))?;
        }
    }
    if let Some(s) = stamp {
        let _ = std::fs::write(&stamp_file, s);
    }
    Ok(())
}

// ---------------- أوامر تستدعيها الواجهة ----------------

#[derive(Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct ToolsInfo {
    ytdlp: Option<String>,
    ffmpeg: Option<String>,
    deno: Option<String>,
}

/// أول سطر من رقم إصدار الأداة. يُحفظ ما دام الملف كما هو: فتح الإعدادات كان يشغّل الأدوات الثلاث كل مرة
/// (yt-dlp وحده يفكّ Python في ثانيتين)
async fn version_of(program: &Path, mut cmd: Command, arg: &str) -> Option<String> {
    type Known = std::collections::HashMap<PathBuf, (u64, std::time::SystemTime, String)>;
    use crate::errors::LockExt;
    static KNOWN: std::sync::Mutex<Option<Known>> = std::sync::Mutex::new(None);
    let stamp = std::fs::metadata(program).ok().and_then(|m| Some((m.len(), m.modified().ok()?)));
    if let Some((len, at)) = stamp
        && let Some((l, a, v)) = KNOWN.lock_ok().get_or_insert_default().get(program)
        && (*l, *a) == (len, at)
    {
        return Some(v.clone());
    }
    let out = cmd.arg(arg).stdout(Stdio::piped()).stderr(Stdio::null()).output().await.ok()?;
    let line = String::from_utf8_lossy(&out.stdout).lines().next()?.trim().to_string();
    if let Some((len, at)) = stamp
        && out.status.success()
    {
        KNOWN
            .lock_ok()
            .get_or_insert_default()
            .insert(program.to_path_buf(), (len, at, line.clone()));
    }
    Some(line)
}

#[tauri::command]
pub async fn tools_info(app: AppHandle) -> Result<ToolsInfo, AppError> {
    let t = resolve(&app)?;
    let js = t.js_runtime.split_once(':').map(|(_, p)| PathBuf::from(p)).unwrap_or_default();
    let js_cmd = command(&js);
    let (ytdlp, ffmpeg, deno) = tokio::join!(
        version_of(&t.ytdlp, ytdlp_command(&t), "--version"),
        version_of(&t.ffmpeg, ffmpeg_command(&t), "-version"),
        version_of(&js, js_cmd, "--version"),
    );
    Ok(ToolsInfo {
        ytdlp,
        // "ffmpeg version N-12345-gabc Copyright..." ← نأخذ رقم الإصدار فقط
        ffmpeg: ffmpeg.and_then(|l| l.split_whitespace().nth(2).map(str::to_string)),
        // "deno 2.x.y" أو "QuickJS version 2025-04-26": نأخذ أول كلمة تبدأ برقم
        deno: deno.and_then(|l| {
            l.split_whitespace()
                .find(|w| w.starts_with(|c: char| c.is_ascii_digit()))
                .map(str::to_string)
        }),
    })
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateResult {
    version: Option<String>,
    updated: bool,
}

/// تحديث yt-dlp على الهاتف: عبر مكتبة youtubedl-android
#[cfg(mobile)]
#[tauri::command]
pub async fn update_ytdlp(app: AppHandle) -> Result<UpdateResult, AppError> {
    crate::netlog::record(&app, crate::netlog::Why::Update, crate::ytdlp_update::RELEASES);
    let r = tauri::async_runtime::spawn_blocking(move || crate::mobile::update_ytdlp(&app))
        .await
        .map_err(|e| AppError::with_detail("updateFailed", e.to_string()))??;
    if r.updated {
        new_ytdlp();
    }
    Ok(UpdateResult {
        updated: r.updated,
        version: r.version,
    })
}

/// تحديث واحد في كل مرة: زر «تحديث» والإصلاح التلقائي معًا كانا يستبدلان yt-dlp.exe في الوقت نفسه
/// (فشل إعادة التسمية على Windows أو نسخة نصف مكتوبة). قفل غير AUTO_UPDATE، الذي يمسكه heal_ytdlp وهو يستدعينا
#[cfg(desktop)]
static UPDATING: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

/// نسخ الإقلاع بقفل التحديث (لا داخل ensure_managed_ytdlp: update_ytdlp يستدعيها وهو ممسك به)
#[cfg(desktop)]
pub async fn ensure_managed_ytdlp_locked(app: &AppHandle) -> Result<(), AppError> {
    let _one = UPDATING.lock().await;
    ensure_managed_ytdlp(app).await
}

#[cfg(mobile)]
pub async fn ensure_managed_ytdlp_locked(app: &AppHandle) -> Result<(), AppError> {
    ensure_managed_ytdlp(app).await
}

/// تحديث yt-dlp: يتصل بـ GitHub فقط عندما يضغط المستخدم الزر
#[cfg(desktop)]
#[tauri::command]
pub async fn update_ytdlp(app: AppHandle) -> Result<UpdateResult, AppError> {
    let r = replace_ytdlp(&app).await;
    // النسخة المنتظرة أُغلقت للتحديث: تُجهَّز غيرها نجح أو فشل، وإلا دفع الرابط التالي ثمن الإقلاع
    prepare_ytdlp(&app);
    r
}

#[cfg(desktop)]
async fn replace_ytdlp(app: &AppHandle) -> Result<UpdateResult, AppError> {
    let _one = UPDATING.lock().await;
    ensure_managed_ytdlp(app).await?;
    let path = managed_ytdlp(app)?;
    if !path.exists() {
        return Err(missing("yt-dlp", &path));
    }
    // النسخة المنتظرة تُقفل الملف على Windows، فتُغلق ولا تُجهَّز غيرها حتى ينتهي التحديث
    let _free = crate::standby::pause().await;
    let before = first_line(&path, "--version").await.unwrap_or_default();
    // لا ‎`yt-dlp -U`‎: هو يثق ببصمة منشورة مع الملف نفسه. هنا التوقيع أولًا، ثم البصمة، ثم التشغيل (ytdlp_update.rs)
    crate::netlog::record(app, crate::netlog::Why::Update, crate::ytdlp_update::RELEASES);
    let Some(new) = crate::ytdlp_update::download(&before).await? else {
        return Ok(UpdateResult {
            updated: false,
            version: Some(before),
        });
    };
    let fresh = path.with_file_name(format!("yt-dlp-new{EXE}"));
    let swap = async {
        tokio::fs::write(&fresh, &new.bytes).await?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&fresh, std::fs::Permissions::from_mode(0o755))?;
        }
        // إصدار قديم موقّع قُدّم باسم الأحدث، أو نسخة لا تعمل على هذا الجهاز: تبقى الحالية كما هي
        let runs = first_line(&fresh, "--version").await.unwrap_or_default();
        if runs != new.version {
            return Err(crate::ytdlp_update::unverified(&format!(
                "it reports version {runs:?}, not {}",
                new.version
            )));
        }
        tokio::fs::rename(&fresh, &path).await?;
        crate::integrity::record(&path, &new.sha256)
    };
    if let Err(e) = swap.await {
        let _ = tokio::fs::remove_file(&fresh).await;
        return Err(e);
    }
    forget_resolved();
    new_ytdlp();
    Ok(UpdateResult {
        updated: true,
        version: Some(new.version),
    })
}

// ======================= إصلاح yt-dlp تلقائيًا (R3-F5) =======================

/// يزيد كلما حلّت نسخة yt-dlp جديدة محل القديمة (بالزر أو تلقائيًا): مهمة فشلت بالنسخة القديمة تُعاد
static YTDLP_GEN: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

fn new_ytdlp() {
    YTDLP_GEN.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
}

/// رقم نسخة yt-dlp الحالية (تأخذه المهمة قبل أن تبدأ)
pub fn ytdlp_generation() -> u64 {
    YTDLP_GEN.load(std::sync::atomic::Ordering::SeqCst)
}

/// آخر محاولة تحديث تلقائي، وقفل يجعل المهام الفاشلة معًا تنتظر تحديثًا واحدًا
static AUTO_UPDATE: tokio::sync::Mutex<Option<std::time::Instant>> = tokio::sync::Mutex::const_new(None);

/// مرة في الساعة على الأكثر: المواقع تتعطّل لساعات قبل أن يصدر yt-dlp إصلاحه، وكل فشل لا يستحق اتصالًا بـ GitHub
pub(crate) const AUTO_UPDATE_EVERY: std::time::Duration = std::time::Duration::from_secs(3600);

/// هل يُحدَّث الآن؟ نعم إن لم يُحاوَل من قبل أو مرّت ساعة منذ آخر محاولة (نجحت أو فشلت)
pub(crate) fn auto_update_due(last: Option<std::time::Instant>, now: std::time::Instant) -> bool {
    last.is_none_or(|t| now.saturating_duration_since(t) >= AUTO_UPDATE_EVERY)
}

/// تنزيل فشل لأن yt-dlp لم يعد يفهم الموقع (extractorOutdated) أو رُفض (forbidden): نحدّث yt-dlp مرة في الساعة
/// على الأكثر. `since` = ytdlp_generation() قبل أن تبدأ المهمة. true = هناك الآن نسخة أحدث مما فشلت به المهمة،
/// سواء حدّثناها هنا أو حدّثها المستخدم أو مهمة أخرى في الأثناء، فتستحق الإعادة
pub async fn heal_ytdlp(app: &AppHandle, since: u64) -> bool {
    let mut last = AUTO_UPDATE.lock().await;
    if ytdlp_generation() != since {
        return true;
    }
    let now = std::time::Instant::now();
    if !auto_update_due(*last, now) {
        return false;
    }
    *last = Some(now);
    match update_ytdlp(app.clone()).await {
        Ok(r) => {
            log::info!("auto-update yt-dlp: updated={} version={:?}", r.updated, r.version);
            r.updated
        }
        Err(e) => {
            log::warn!("auto-update yt-dlp failed: {e:?}");
            false
        }
    }
}

// ======================= تقمّص متصفح (R3-F6) =======================

/// هل في قائمة `--list-impersonate-targets` هدف Chrome متاح؟ السطر "Chrome-136      Macos-15     curl_cffi"،
/// والهدف الذي تنقصه مكتبته يُكتب "(unavailable)"
pub(crate) fn lists_chrome(out: &str) -> bool {
    out.lines().any(|l| {
        let l = l.trim().to_ascii_lowercase();
        l.starts_with("chrome") && !l.contains("unavailable")
    })
}

/// نتيجة الفحص لكل نسخة yt-dlp: (رقم النسخة، يستطيع)
static IMPERSONATE: tokio::sync::Mutex<Option<(u64, bool)>> = tokio::sync::Mutex::const_new(None);

/// هل يستطيع yt-dlp على هذا الجهاز تقمّص Chrome (curl_cffi)؟ يُسأل yt-dlp نفسه مرة لكل نسخة منه، لأن
/// المكتبة مضمّنة في بعض نسخه وأنظمته دون غيرها (الهاتف مثلًا)
pub async fn can_impersonate(tools: &Tools) -> bool {
    let mut cached = IMPERSONATE.lock().await;
    let generation = ytdlp_generation();
    if let Some((g, ok)) = *cached
        && g == generation
    {
        return ok;
    }
    let mut cmd = ytdlp_command(tools);
    cmd.args(ytdlp_base_args(tools)).arg("--list-impersonate-targets");
    let ok = match cmd.stdout(Stdio::piped()).stderr(Stdio::piped()).output().await {
        Ok(o) => lists_chrome(&format!(
            "{}\n{}",
            String::from_utf8_lossy(&o.stdout),
            String::from_utf8_lossy(&o.stderr)
        )),
        Err(e) => {
            log::warn!("--list-impersonate-targets: {e}");
            false
        }
    };
    log::info!("yt-dlp can impersonate Chrome: {ok}");
    *cached = Some((generation, ok));
    ok
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ytdlp_always_ignores_user_config_and_gets_our_tools() {
        let t = Tools {
            ytdlp: PathBuf::from("yt-dlp"),
            ytdlp_prefix: vec![],
            env: vec![],
            js_runtime: "deno:/x/deno".into(),
            ffmpeg: PathBuf::new(),
            ffprobe: PathBuf::new(),
            ffmpeg_dir: PathBuf::from("/x/ffmpeg"),
        };
        let a = ytdlp_base_args(&t);
        let after = |k: &str| a.iter().position(|x| x == k).and_then(|i| a.get(i + 1)).map(String::as_str);
        assert_eq!(a[0], "--ignore-config", "ملف إعدادات yt-dlp على الجهاز لا يغيّر سلوكنا");
        assert!(a.contains(&"--no-playlist".to_string()), "رابط فيديو داخل قائمة = الفيديو وحده");
        assert_eq!(after("--encoding"), Some("utf-8"));
        assert_eq!(after("--ffmpeg-location"), Some("/x/ffmpeg"));
        assert_eq!(after("--js-runtimes"), Some("deno:/x/deno"));
    }

    /// التحديث التلقائي بعد فشل (R3-F5): أول مرة، ثم لا شيء قبل ساعة
    #[test]
    fn auto_update_at_most_once_an_hour() {
        use std::time::{Duration, Instant};
        let now = Instant::now() + Duration::from_secs(2 * 3600);
        assert!(auto_update_due(None, now));
        assert!(!auto_update_due(Some(now - Duration::from_secs(59 * 60)), now));
        assert!(auto_update_due(Some(now - Duration::from_secs(3600)), now));
        let g = ytdlp_generation();
        new_ytdlp();
        assert!(ytdlp_generation() > g, "نسخة جديدة: المهمة التي فشلت بالقديمة تُعاد");
    }

    /// مخرجات yt-dlp 2026.10.26 المضمّن (مختصرة)، وهي نفسها بلا curl_cffi
    #[test]
    fn impersonate_targets_need_an_available_chrome() {
        let ok = "[info] Available impersonate targets\nClient          OS           Source\n--------------------------------------\nChrome-133      Macos-15     curl_cffi\nSafari-17.2     Ios-17.2     curl_cffi\n";
        assert!(lists_chrome(ok));
        let missing = "[info] Available impersonate targets\nClient          OS           Source\n--------------------------------------\nChrome          -            curl_cffi (unavailable)\nSafari          -            curl_cffi (unavailable)\n";
        assert!(!lists_chrome(missing));
        assert!(!lists_chrome("Safari-17.2     Ios-17.2     curl_cffi\n"));
        assert!(!lists_chrome(""));
    }

    /// ملفات مصنوعة تشير إلى خادم: تُفتح بخيارات خامة فلا يصل الخادم أي طلب. والضابط: مع السماح بـ http يصل
    /// cargo test --lib -- --ignored crafted_files
    #[test]
    #[ignore = "needs the bundled FFmpeg"]
    fn crafted_files_never_reach_the_network() {
        use std::{
            io::{Read, Write},
            sync::{
                Arc,
                atomic::{AtomicUsize, Ordering},
            },
        };
        let hits = Arc::new(AtomicUsize::new(0));
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        let seen = hits.clone();
        std::thread::spawn(move || {
            for mut c in l.incoming().flatten() {
                seen.fetch_add(1, Ordering::SeqCst);
                let _ = c.read(&mut [0; 1024]);
                let _ = c.write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
            }
        });
        let dir = std::env::temp_dir().join(format!("khama-crafted-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let at = format!("http://127.0.0.1:{port}");
        let hls = format!("#EXTM3U\n#EXT-X-TARGETDURATION:9\n#EXTINF:9,\n{at}/a.ts\n#EXT-X-ENDLIST\n");
        let files = [
            ("list.m3u8", hls.clone()),
            ("renamed.mp4", hls.clone()),
            (
                "key.m3u8",
                format!("#EXTM3U\n#EXT-X-TARGETDURATION:9\n#EXT-X-KEY:METHOD=AES-128,URI=\"{at}/k\"\n#EXTINF:9,\na.ts\n#EXT-X-ENDLIST\n"),
            ),
            ("list.ffconcat", format!("ffconcat version 1.0\nfile {at}/a.mp4\n")),
            (
                "m.mpd",
                format!(
                    "<?xml version=\"1.0\"?><MPD xmlns=\"urn:mpeg:dash:schema:mpd:2011\" type=\"static\" mediaPresentationDuration=\"PT9S\"><Period><AdaptationSet mimeType=\"video/mp4\"><Representation id=\"1\" bandwidth=\"1\" codecs=\"avc1\"><BaseURL>{at}/v.mp4</BaseURL><SegmentBase indexRange=\"0-9\"/></Representation></AdaptationSet></Period></MPD>"
                ),
            ),
        ];
        let bin = Path::new(env!("CARGO_MANIFEST_DIR")).join("binaries/ffmpeg/bin");
        let open = |tool: &str, args: &[&str]| {
            let _ = std::process::Command::new(bin.join(format!("{tool}{EXE}")))
                .args(["-v", "error"])
                .args(args)
                .stdin(Stdio::null())
                .output()
                .unwrap();
        };
        for (name, text) in &files {
            let f = dir.join(name);
            std::fs::write(&f, text).unwrap();
            let f = f.to_string_lossy();
            let input = local_input(&f);
            let input: Vec<&str> = input.iter().map(String::as_str).collect();
            open("ffmpeg", &[&input[..], &["-f", "null", "-"]].concat());
            open("ffprobe", &["-protocol_whitelist", LOCAL_ONLY, "-show_format", &f]);
            assert_eq!(hits.load(Ordering::SeqCst), 0, "{name}");
        }
        let f = dir.join("list.m3u8");
        open(
            "ffmpeg",
            &[
                "-protocol_whitelist",
                "file,crypto,data,http,tcp",
                "-i",
                &f.to_string_lossy(),
                "-f",
                "null",
                "-",
            ],
        );
        assert!(hits.load(Ordering::SeqCst) > 0, "الضابط: الخادم لم يصله شيء حتى مع السماح");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
