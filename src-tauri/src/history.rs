//! سجلّ التنزيلات: يبقى بعد إغلاق التطبيق (ملف JSON مشفّر بجانب الإعدادات، لا يغادر الجهاز).

use crate::errors::LockExt;
use std::{fs, path::PathBuf, sync::Mutex};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager, State};

use crate::errors::AppError;

/// أقصى عدد عناصر نحتفظ به (الأقدم يُحذف)
const MAX_ENTRIES: usize = 1000;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct HistoryEntry {
    pub id: u64,
    pub title: String,
    pub url: String,
    pub file: String,
    /// "video" | "audio"
    pub kind: String,
    /// سطر الوصف: الصيغة والجودة
    pub meta: String,
    #[serde(default)]
    pub thumbnail: Option<String>,
    /// وقت الانتهاء (ميلي ثانية منذ 1970)
    pub date: u64,
    /// يُحسب عند القراءة: هل الملف ما زال موجودًا؟
    #[serde(default, skip_deserializing)]
    pub exists: bool,
}

#[derive(Default)]
pub struct HistoryState(pub Mutex<Option<Vec<HistoryEntry>>>);

fn path(app: &AppHandle) -> Result<PathBuf, AppError> {
    let dir = app
        .path()
        .app_config_dir()
        .map_err(|e| AppError::with_detail("configDir", e.to_string()))?;
    fs::create_dir_all(&dir)?;
    Ok(dir.join("history.json"))
}

fn with_list<T>(app: &AppHandle, state: &HistoryState, f: impl FnOnce(&mut Vec<HistoryEntry>) -> (T, bool)) -> Result<T, AppError> {
    let mut guard = state.0.lock_ok();
    if guard.is_none() {
        let list = match path(app) {
            Ok(p) => crate::persist::read_private_json(&p).or_default_logged("history.json"),
            Err(_) => Vec::new(),
        };
        *guard = Some(list);
    }
    let list = guard.as_mut().expect("loaded above");
    let (out, changed) = f(list);
    if changed {
        crate::persist::write_private_json(&path(app)?, list)?;
    }
    Ok(out)
}

/// يحذف ما تجاوز مدة البقاء التي اختارها المستخدم (`history_days`، ‏0 = دائمًا). true إن حُذف شيء
fn drop_old(list: &mut Vec<HistoryEntry>, days: u32, now_ms: u64) -> bool {
    if days == 0 {
        return false;
    }
    let oldest = now_ms.saturating_sub(u64::from(days) * 24 * 60 * 60 * 1000);
    let before = list.len();
    list.retain(|e| e.date >= oldest);
    list.len() != before
}

fn keep_days(app: &AppHandle) -> u32 {
    app.state::<crate::settings::SettingsState>().0.lock_ok().history_days
}

pub fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// عند فتح التطبيق: سجلّ ومجدول حفظهما إصدار سابق نصًّا يُشفّران في مكانهما
pub fn protect_existing(app: &AppHandle) {
    let state = app.state::<HistoryState>();
    if path(app).is_ok_and(|p| crate::persist::is_unprotected(&p))
        && let Err(e) = with_list(app, &state, |_| ((), true))
    {
        log::warn!("history: could not protect the saved file: {}", e.code);
    }
    let _one = state.0.lock_ok();
    if let Ok(p) = scheduled_path(app)
        && crate::persist::is_unprotected(&p)
        && let crate::persist::Loaded::Ok(v) = crate::persist::read_private_json::<serde_json::Value>(&p)
        && let Err(e) = crate::persist::write_private_json(&p, &v)
    {
        log::warn!("scheduled: could not protect the saved file: {e}");
    }
}

/// عند فتح التطبيق وبعد حفظ الإعدادات. بلا مدة محددة لا يُقرأ الملف أصلًا
pub fn prune(app: &AppHandle) {
    let days = keep_days(app);
    if days == 0 {
        return;
    }
    if let Err(e) = with_list(app, &app.state::<HistoryState>(), |list| ((), drop_old(list, days, now_ms()))) {
        log::warn!("history: prune: {}", e.code);
    }
}

pub fn count(app: &AppHandle) -> usize {
    with_list(app, &app.state::<HistoryState>(), |list| (list.len(), false)).unwrap_or(0)
}

/// «امسح كل بياناتي»: السجلّ والمجدول ونسخهما الجانبية
pub fn erase(app: &AppHandle) -> Result<(), AppError> {
    let state = app.state::<HistoryState>();
    let mut guard = state.0.lock_ok();
    crate::persist::remove_with_leftovers(&path(app)?)?;
    *guard = Some(Vec::new());
    crate::persist::remove_with_leftovers(&scheduled_path(app)?)?;
    HAS_SCHEDULED.store(false, std::sync::atomic::Ordering::Relaxed);
    Ok(())
}

/// async + خيط منفصل (T-22): فحص وجود حتى 1000 ملف لا يجمّد النافذة
/// (الأوامر المتزامنة في Tauri تعمل على الخيط الرئيسي).
#[tauri::command]
pub async fn get_history(app: AppHandle, state: State<'_, HistoryState>) -> Result<Vec<HistoryEntry>, AppError> {
    let days = keep_days(&app);
    let mut out = with_list(&app, &state, |list| {
        let changed = drop_old(list, days, now_ms());
        (list.clone(), changed)
    })?;
    tauri::async_runtime::spawn_blocking(move || {
        for e in &mut out {
            e.exists = std::path::Path::new(&e.file).exists();
        }
        out
    })
    .await
    .map_err(|e| AppError::with_detail("history", e.to_string()))
}

/// هل هذا الملف في السجلّ؟ (للتحقق من مسارات تطلبها الواجهة)
pub fn contains_file(app: &AppHandle, file: &str) -> bool {
    let state = app.state::<HistoryState>();
    with_list(app, &state, |list| (list.iter().any(|e| e.file == file), false)).unwrap_or(false)
}

/// معرّف جديد أكبر من كل ما في السجلّ (T-20): لا تصادم حتى لو انتهى تنزيلان في نفس الجزء من الثانية
fn next_id(list: &[HistoryEntry], now_ms: u64) -> u64 {
    let newest = list.iter().map(|e| e.id).max().unwrap_or(0);
    newest.max(now_ms.saturating_mul(1000)) + 1
}

/// يضيف عنصرًا للسجلّ. يستدعيه Rust نفسه عند انتهاء التنزيل (T-19)، فلا يضيع العنصر إن فات الواجهةَ الحدث.
///
/// الصورة المصغّرة الدائمة تُصنع بعده في الخلفية (RD8): جلبها قد يستغرق حتى 40 ثانية،
/// وكان «اكتمل» ينتظرها. حتى تجهز يبقى رابط الصورة الأصلي.
pub async fn add_entry(app: &AppHandle, mut entry: HistoryEntry) -> Result<(), AppError> {
    let state = app.state::<HistoryState>();
    let (now, days) = (now_ms(), keep_days(app));
    let id = with_list(app, &state, |list| {
        drop_old(list, days, now);
        entry.id = next_id(list, now);
        let id = entry.id;
        list.insert(0, entry.clone());
        list.truncate(MAX_ENTRIES);
        (id, true)
    })?;
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let Some(local) = local_thumbnail(&app, &entry).await else { return };
        let state = app.state::<HistoryState>();
        let _ = with_list(&app, &state, |list| match list.iter_mut().find(|e| e.id == id) {
            Some(e) => {
                e.thumbnail = Some(local);
                ((), true)
            }
            None => ((), false),
        });
    });
    Ok(())
}

/// نسخة صغيرة دائمة من الصورة المصغّرة (T-21): روابط صور إنستغرام وتيك توك موقّعة
/// وتنتهي خلال ساعات، فنحفظ الصورة نفسها (حوالي 4 كيلوبايت) بدل رابطها.
/// المصدر: رابط الصورة وهو ما زال صالحًا، وإلا إطار من الفيديو المنزَّل.
async fn local_thumbnail(app: &AppHandle, entry: &HistoryEntry) -> Option<String> {
    let current = entry.thumbnail.as_deref().unwrap_or_default();
    if current.starts_with("data:") {
        return None;
    }
    let tools = crate::tools::resolve(app).ok()?;
    if (current.starts_with("https://") || current.starts_with("http://"))
        && let Some(img) = crate::convert::small_jpeg(&tools, current.as_ref(), 0.0, 160, 6).await
    {
        return Some(img);
    }
    let file = std::path::Path::new(&entry.file);
    if entry.kind == "video" && file.is_file() {
        return crate::convert::small_jpeg(&tools, file.as_os_str(), 3.0, 160, 6).await;
    }
    None
}

#[tauri::command]
pub fn remove_history(app: AppHandle, state: State<'_, HistoryState>, id: u64) -> Result<(), AppError> {
    with_list(&app, &state, |list| {
        list.retain(|e| e.id != id);
        ((), true)
    })
}

/// حذف عدة عناصر معًا (R2-35: «احذف المفقودة»)، بكتابة واحدة للملف
#[tauri::command]
pub fn remove_history_many(app: AppHandle, state: State<'_, HistoryState>, ids: Vec<u64>) -> Result<(), AppError> {
    let ids: std::collections::HashSet<u64> = ids.into_iter().collect();
    with_list(&app, &state, |list| {
        let before = list.len();
        list.retain(|e| !ids.contains(&e.id));
        ((), list.len() != before)
    })
}

#[tauri::command]
pub fn clear_history(app: AppHandle, state: State<'_, HistoryState>) -> Result<(), AppError> {
    with_list(&app, &state, |list| {
        list.clear();
        ((), true)
    })
}

// ---------------- التنزيلات المجدولة ----------------
// تُحفظ في scheduled.json حتى تبقى بعد إغلاق التطبيق. محتواها تملكه الواجهة (قائمة JSON).

fn scheduled_path(app: &AppHandle) -> Result<PathBuf, AppError> {
    Ok(path(app)?.with_file_name("scheduled.json"))
}

/// تنزيلات مجدولة تنتظر وقتها (تعيش في الواجهة): إغلاق النافذة يسأل بدل أن يخرج فلا يحدث شيء ليلًا
pub static HAS_SCHEDULED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

#[tauri::command]
pub fn get_scheduled(app: AppHandle) -> Result<serde_json::Value, AppError> {
    let list: serde_json::Value = crate::persist::read_private_json(&scheduled_path(&app)?).or_default_logged("scheduled.json");
    HAS_SCHEDULED.store(list.as_array().is_some_and(|a| !a.is_empty()), std::sync::atomic::Ordering::Relaxed);
    Ok(if list.is_array() {
        list
    } else {
        serde_json::Value::Array(Vec::new())
    })
}

#[tauri::command]
pub fn save_scheduled(app: AppHandle, items: serde_json::Value) -> Result<(), AppError> {
    HAS_SCHEDULED.store(
        items.as_array().is_some_and(|a| !a.is_empty()),
        std::sync::atomic::Ordering::Relaxed,
    );
    crate::persist::write_private_json(&scheduled_path(&app)?, &items)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(id: u64) -> HistoryEntry {
        HistoryEntry {
            id,
            title: String::new(),
            url: String::new(),
            file: String::new(),
            kind: "video".into(),
            meta: String::new(),
            thumbnail: None,
            date: 0,
            exists: false,
        }
    }

    #[test]
    fn next_id_is_unique_even_within_the_same_millisecond() {
        let mut list = vec![];
        for _ in 0..5 {
            let id = next_id(&list, 1_000);
            assert!(list.iter().all(|e: &HistoryEntry| e.id != id));
            list.insert(0, entry(id));
        }
        assert_eq!(list[0].id, 1_000_005);
    }

    #[test]
    fn old_entries_go_only_when_a_limit_is_chosen() {
        const DAY: u64 = 24 * 60 * 60 * 1000;
        let now = 1000 * DAY;
        let aged = |days: u64| HistoryEntry {
            date: now - days * DAY,
            ..entry(days)
        };
        let ids = |l: &[HistoryEntry]| l.iter().map(|e| e.id).collect::<Vec<_>>();
        let mut list = vec![aged(1), aged(29), aged(31), aged(400)];
        assert!(!drop_old(&mut list, 0, now), "دائمًا");
        assert_eq!(list.len(), 4);
        assert!(drop_old(&mut list, 30, now));
        assert_eq!(ids(&list), [1, 29]);
        assert!(!drop_old(&mut list, 30, now), "لا تغيير = لا كتابة على القرص");
    }

    #[test]
    fn next_id_keeps_growing_if_the_clock_goes_back() {
        let list = vec![entry(9_000_000)];
        assert_eq!(next_id(&list, 1), 9_000_001);
    }
}
