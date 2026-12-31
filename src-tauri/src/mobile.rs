//! جسر أندرويد.
//!
//! مكتبة youtubedl-android (عبر ToolsPlugin.kt) تفكّ Python و yt-dlp و FFmpeg و QuickJS
//! داخل التطبيق وتعطينا مساراتها. بعدها يشغّلها كود Rust نفسه الذي يعمل على الكمبيوتر
//! (نفس أوامر yt-dlp، ونفس قراءة التقدّم، ونفس الإلغاء).

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::OnceLock,
};

use serde::{Deserialize, Serialize};
use tauri::{
    AppHandle, Manager, Runtime, Wry,
    plugin::{Builder, PluginHandle, TauriPlugin},
};

use crate::errors::AppError;

#[derive(Debug, Clone, Deserialize)]
pub struct Paths {
    pub python: String,
    pub ytdlp: String,
    pub ffmpeg: String,
    #[serde(default)]
    pub ffprobe: String,
    pub quickjs: String,
    /// مجلد المكتبات الأصلية (فيه libonnxruntime.so)
    #[serde(default)]
    pub libdir: String,
    pub env: HashMap<String, String>,
}

static PATHS: OnceLock<Paths> = OnceLock::new();

struct Bridge<R: Runtime>(PluginHandle<R>);

pub fn init<R: Runtime>() -> TauriPlugin<R> {
    Builder::new("khama-tools")
        .setup(|app, api| {
            let handle = api.register_android_plugin("com.jake750.khama", "ToolsPlugin")?;
            app.manage(Bridge(handle));
            Ok(())
        })
        .build()
}

fn bridge(app: &AppHandle) -> Result<tauri::State<'_, Bridge<Wry>>, AppError> {
    app.try_state::<Bridge<Wry>>()
        .ok_or_else(|| AppError::with_detail("toolMissing", "android bridge"))
}

/// أول استدعاء يفكّ الأدوات (ثوانٍ قليلة في أول تشغيل فقط)، والباقي من الذاكرة
pub fn paths(app: &AppHandle) -> Result<Paths, AppError> {
    if let Some(p) = PATHS.get() {
        return Ok(p.clone());
    }
    let p: Paths = bridge(app)?
        .0
        .run_mobile_plugin("setup", ())
        .map_err(|e| AppError::with_detail("toolsSetup", e.to_string()))?;
    if PATHS.set(p.clone()).is_ok() {
        // كل عملية نشغّلها (ffmpeg للمحوّل، ffprobe، إزالة الموسيقى...) ترث مكتبات FFmpeg و Python.
        // لا يؤثر على التطبيق نفسه: المكتبات المحمّلة لا تتغير بعد بدء العملية.
        for (k, v) in &p.env {
            // SAFETY: مرة واحدة، قبل تشغيل أي أداة؛ لا كود آخر يقرأ هذه المتغيرات
            unsafe { std::env::set_var(k, v) };
        }
    }
    Ok(p)
}

#[derive(Debug, Deserialize)]
pub struct UpdateOut {
    pub updated: bool,
    pub version: Option<String>,
}

pub fn update_ytdlp(app: &AppHandle) -> Result<UpdateOut, AppError> {
    paths(app)?;
    bridge(app)?
        .0
        .run_mobile_plugin("updateYtdlp", ())
        .map_err(|e| AppError::with_detail("updateFailed", e.to_string()))
}

#[derive(Serialize)]
struct PublishArgs<'a> {
    path: &'a str,
    subdir: Option<&'a str>,
    /// المجلد العام وفرعه من الإعدادات (U-76)
    base: String,
    folder: String,
}

#[derive(Debug, Deserialize)]
pub struct Published {
    pub path: String,
}

/// ينقل الملف المنتهي إلى مجلد الحفظ العام المختار في الإعدادات (Download/Khama افتراضيًا)،
/// فيظهر في المعرض ومدير الملفات
pub fn publish(app: &AppHandle, file: &Path) -> Result<Published, AppError> {
    publish_in(app, file, None)
}

/// مثل publish، داخل مجلد فرعي من مجلد الحفظ
pub fn publish_in(app: &AppHandle, file: &Path, subdir: Option<&str>) -> Result<Published, AppError> {
    let (base, folder) = {
        let s = app.state::<crate::settings::SettingsState>();
        let s = crate::errors::LockExt::lock_ok(&s.0);
        (s.mobile_base.clone(), s.mobile_folder.clone())
    };
    bridge(app)?
        .0
        .run_mobile_plugin(
            "publish",
            PublishArgs {
                path: &file.to_string_lossy(),
                subdir,
                base,
                folder,
            },
        )
        .map_err(|e| AppError::with_detail("saveFailed", e.to_string()))
}

/// ينشر ملفًا أو مجلدًا كاملًا (لقطات ثابتة، أجزاء، تسلسل صور): المجلد يصبح مجلدًا فرعيًا
pub async fn publish_any(app: &AppHandle, path: PathBuf) -> Result<PathBuf, AppError> {
    let app = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        if path.is_dir() {
            let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            let mut files: Vec<PathBuf> = std::fs::read_dir(&path)?
                .flatten()
                .map(|e| e.path())
                .filter(|p| p.is_file())
                .collect();
            files.sort();
            let mut last = None;
            for f in files {
                last = Some(publish_in(&app, &f, Some(&name))?.path);
            }
            let _ = std::fs::remove_dir_all(&path);
            // نعيد مسار المجلد نفسه في مجلد الحفظ
            Ok(last
                .map(|p| PathBuf::from(p).parent().map(Path::to_path_buf).unwrap_or_default())
                .unwrap_or_default())
        } else {
            Ok(PathBuf::from(publish(&app, &path)?.path))
        }
    })
    .await
    .map_err(|e| AppError::with_detail("saveFailed", e.to_string()))?
}

#[derive(Serialize)]
struct ImportArgs<'a> {
    uri: &'a str,
    dir: &'a str,
}

#[derive(Debug, Deserialize)]
struct Imported {
    path: String,
}

/// ملفات اختارها المستخدم (content://...) تُنسخ داخل التطبيق باسمها الحقيقي.
/// المسار العادي يبقى كما هو.
pub fn import_file(app: &AppHandle, uri: &str) -> Result<String, AppError> {
    if !uri.starts_with("content://") {
        return Ok(uri.to_string());
    }
    // مجلد لكل ملف: ملفان بنفس الاسم من مكانين مختلفين لا يتصادمان
    let n = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let dir = crate::download::jobs_root(app)?.join("import").join(format!("{n:x}"));
    let out: Imported = bridge(app)?
        .0
        .run_mobile_plugin(
            "importFile",
            ImportArgs {
                uri,
                dir: &dir.to_string_lossy(),
            },
        )
        .map_err(|e| AppError::with_detail("badInput", e.to_string()))?;
    Ok(out.path)
}

#[derive(Serialize)]
struct FetchArgs<'a> {
    url: &'a str,
    dest: &'a str,
}

/// تنزيل ملف كبير بشبكة أندرويد (بلا تشغيل عملية منفصلة). يعود بعد الاكتمال أو الخطأ أو الإلغاء.
pub fn fetch_file(app: &AppHandle, url: &str, dest: &Path) -> Result<(), AppError> {
    bridge(app)?
        .0
        .run_mobile_plugin::<serde_json::Value>(
            "fetchFile",
            FetchArgs {
                url,
                dest: &dest.to_string_lossy(),
            },
        )
        .map(|_| ())
        .map_err(|e| AppError::with_detail("aiDownload", e.to_string()))
}

#[derive(Serialize)]
struct FetchTextArgs<'a> {
    url: &'a str,
}

#[derive(Debug, Deserialize)]
struct FetchedText {
    text: String,
}

/// رد نصي صغير (عنوان الفيديو من oEmbed): ‏https فقط، وبحد للحجم والوقت في ToolsPlugin.kt
pub fn fetch_text(app: &AppHandle, url: &str) -> Result<String, AppError> {
    bridge(app)?
        .0
        .run_mobile_plugin::<FetchedText>("fetchText", FetchTextArgs { url })
        .map(|r| r.text)
        .map_err(|e| AppError::with_detail("network", e.to_string()))
}

pub fn cancel_fetch(app: &AppHandle) {
    if let Ok(b) = bridge(app) {
        let _ = b.0.run_mobile_plugin::<serde_json::Value>("cancelFetch", ());
    }
}

fn update_dir(app: &AppHandle) -> Result<PathBuf, AppError> {
    let dir = app
        .path()
        .app_cache_dir()
        .map_err(|e| AppError::with_detail("updateFailed", e.to_string()))?
        .join("app-update");
    std::fs::create_dir_all(&dir)?;
    Ok(dir)
}

/// تحديث خامة من داخلها: ينزّل ملف APK الجديد إلى الكاش، ويرسل عدد البايتات في "app-update-progress".
/// يعيد مسار الملف. ملف نزل كاملًا من قبل يُستعمل مباشرة.
#[tauri::command]
pub async fn download_app_update(app: AppHandle, url: String, version: String) -> Result<String, AppError> {
    use tauri::Emitter;
    let bad = |d: &str| AppError::with_detail("updateFailed", d.to_string());
    if !crate::guard::release_apk_url(&url) {
        return Err(bad("url"));
    }
    if version.is_empty() || !version.chars().all(|c| c.is_ascii_digit() || c == '.') {
        return Err(bad("version"));
    }
    let dir = update_dir(&app)?;
    let name = format!("khama-{version}.apk");
    let dest = dir.join(&name);
    if dest.is_file() {
        return Ok(dest.to_string_lossy().into_owned());
    }
    // نسخ قديمة أو تنزيل انقطع: لا نتركها تأكل المساحة
    for e in std::fs::read_dir(&dir)?.flatten() {
        let _ = std::fs::remove_file(e.path());
    }
    let part = dir.join(format!("{name}.part"));
    let (app2, part2) = (app.clone(), part.clone());
    let mut task = tauri::async_runtime::spawn_blocking(move || fetch_file(&app2, &url, &part2));
    let size = || std::fs::metadata(&part).map(|m| m.len()).unwrap_or(0);
    loop {
        tokio::select! {
            r = &mut task => {
                r.map_err(|e| bad(&e.to_string()))?.map_err(|e| bad(&format!("{e:?}")))?;
                let _ = app.emit("app-update-progress", size());
                std::fs::rename(&part, &dest)?;
                return Ok(dest.to_string_lossy().into_owned());
            }
            _ = tokio::time::sleep(std::time::Duration::from_millis(250)) => {
                let _ = app.emit("app-update-progress", size());
            }
        }
    }
}

#[derive(Serialize)]
struct InstallArgs<'a> {
    path: &'a str,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Installed {
    needs_permission: bool,
}

/// يفتح مثبّت أندرويد على الملف الذي نزّله download_app_update.
/// يعيد true إن فتحنا شاشة «السماح بتثبيت التطبيقات» بدلًا منه (أول مرة فقط).
#[tauri::command]
pub async fn install_app_update(app: AppHandle, path: String) -> Result<bool, AppError> {
    let dir = update_dir(&app)?;
    let file = PathBuf::from(&path);
    if file.parent() != Some(dir.as_path()) || file.extension().and_then(|e| e.to_str()) != Some("apk") {
        return Err(AppError::with_detail("updateFailed", "path"));
    }
    tauri::async_runtime::spawn_blocking(move || {
        let out: Installed = bridge(&app)?
            .0
            .run_mobile_plugin("installApk", InstallArgs { path: &path })
            .map_err(|e| AppError::with_detail("updateFailed", e.to_string()))?;
        Ok(out.needs_permission)
    })
    .await
    .map_err(|e| AppError::with_detail("updateFailed", e.to_string()))?
}
