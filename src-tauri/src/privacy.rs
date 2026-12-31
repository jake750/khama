//! صفحة «الخصوصية والأمان»: ما يحفظه التطبيق على الجهاز، ومسحه كله.

use std::path::{Path, PathBuf};

use serde::Serialize;
use tauri::{AppHandle, Manager};

use crate::{
    download::{self, Jobs},
    errors::{AppError, LockExt},
    history, settings,
};

/// أحجام وأعداد ما هو محفوظ على الجهاز، للعرض
#[derive(Debug, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct StoredData {
    pub history: usize,
    /// ملف الأخطاء
    #[cfg_attr(test, ts(type = "number"))]
    pub log_bytes: u64,
    /// تنزيلات انقطعت ونتائج تحليل محفوظة
    #[cfg_attr(test, ts(type = "number"))]
    pub temp_bytes: u64,
}

/// المؤقت الذي تملكه خامة. بالاسم لا مجلد الكاش كله: على Windows فيه أيضًا المتصفح المضمَّن ونماذج
/// الذكاء الاصطناعي وyt-dlp
fn temp_dirs(app: &AppHandle) -> Vec<PathBuf> {
    let analysis = app.path().app_cache_dir().map(|d| d.join("analysis")).ok();
    download::jobs_root(app).ok().into_iter().chain(analysis).collect()
}

fn size_of(dir: &Path) -> u64 {
    std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| match e.file_type() {
            Ok(t) if t.is_dir() => size_of(&e.path()),
            // من الملف نفسه: Windows يترك حجم ملف مفتوح للكتابة قديمًا في فهرس المجلد (ملف الأخطاء دائمًا)
            Ok(t) if t.is_file() => std::fs::metadata(e.path()).map(|m| m.len()).unwrap_or(0),
            // الروابط الرمزية لا تُتبع: ما خارج المجلد ليس لنا
            _ => 0,
        })
        .sum()
}

#[tauri::command]
pub async fn stored_data(app: AppHandle) -> Result<StoredData, AppError> {
    tauri::async_runtime::spawn_blocking(move || StoredData {
        history: history::count(&app),
        log_bytes: app.path().app_log_dir().map(|d| size_of(&d)).unwrap_or(0),
        temp_bytes: temp_dirs(&app).iter().map(|d| size_of(d)).sum(),
    })
    .await
    .map_err(|e| AppError::with_detail("unknown", e.to_string()))
}

/// يفرغ المجلد من ملفاته. ملف الأخطاء مفتوح في هذه العملية ولا يُحذف على Windows: يُفرَّغ مكانه
fn empty_logs(dir: &Path) {
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let p = e.path();
        if e.file_type().is_ok_and(|t| t.is_file()) {
            let _ = std::fs::OpenOptions::new().write(true).truncate(true).open(&p);
            let _ = std::fs::remove_file(&p);
        }
    }
}

/// «امسح كل بياناتي»: السجلّ والمجدول والكوكيز والإعدادات والمشاريع والمؤقت وملف الأخطاء وما يحفظه المتصفح المضمَّن.
/// الملفات التي نزّلها المستخدم أو حوّلها، ونماذج الذكاء الاصطناعي، وyt-dlp لا تُمس.
/// يُرفض وتنزيل أو تحويل يعمل: مجلد عمله في المؤقت
#[tauri::command]
pub async fn erase_all_data(app: AppHandle) -> Result<(), AppError> {
    if !app.state::<Jobs>().cancels.lock_ok().is_empty() {
        return Err(AppError::new("eraseBusy"));
    }
    let app2 = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        // الكوكيز أولًا: الأهم، ولو تعذّر ما بعدها
        crate::cookies::delete_cookies(app2.clone())?;
        history::erase(&app2)?;
        crate::netlog::erase(&app2)?;
        settings::erase(&app2)?;
        let scans = settings::config_dir(&app2)?.join("watch-scans.json");
        crate::persist::remove_with_leftovers(&scans)?;
        for dir in temp_dirs(&app2) {
            let _ = std::fs::remove_dir_all(dir);
        }
        download::forget_session();
        if let Ok(dir) = app2.path().app_log_dir() {
            empty_logs(&dir);
        }
        Ok::<(), AppError>(())
    })
    .await
    .map_err(|e| AppError::with_detail("unknown", e.to_string()))??;
    // صور المواقع في كاش المتصفح المضمَّن، وتفضيلات الواجهة (localStorage)
    for w in app.webview_windows().values() {
        if let Err(e) = w.clear_all_browsing_data() {
            log::warn!("clear browsing data: {e}");
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn logs_are_emptied_while_open() {
        use std::io::Write;
        let dir = std::env::temp_dir().join(format!("khama-privacy-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let log = dir.join("Khama.log");
        let mut open = std::fs::OpenOptions::new().create(true).append(true).open(&log).unwrap();
        open.write_all(b"https://site.example/secret").unwrap();
        std::fs::write(dir.join("Khama_old.log"), "old").unwrap();
        assert_eq!(size_of(&dir), 30);
        empty_logs(&dir);
        assert_eq!(size_of(&dir), 0);
        assert!(!dir.join("Khama_old.log").exists());
        drop(open);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
