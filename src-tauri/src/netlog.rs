//! سجلّ الاتصالات: مع أي موقع اتصلت خامة، ولماذا، ومتى آخر مرة. أسماء المواقع وحدها، لا الروابط.
//!
//! على الجهاز فقط، مشفّر كالسجلّ (vault.rs)، ويُحذف منه ما مضى عليه 30 يومًا أو مدة بقاء السجلّ إن كانت أقصر.
//! ما يُقرأ أو يُنزَّل وخيار «خاص» مفعّل لا يُكتب. خوادم الفيديو التي يختارها الموقع نفسه لا تظهر منفصلة:
//! ‏yt-dlp هو من يتصل بها.

use std::{path::PathBuf, sync::Mutex};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager};

use crate::{errors::AppError, errors::LockExt, settings};

/// سبب الاتصال، تترجمه الواجهة
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub enum Why {
    /// قراءة رابط أو تنزيله
    Link,
    /// هل لخامة أو yt-dlp إصدار جديد؟
    Update,
    /// نماذج الذكاء الاصطناعي
    Model,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct Contact {
    pub host: String,
    pub why: Why,
    pub count: u32,
    /// آخر مرة (ميلي ثانية منذ 1970)
    #[cfg_attr(test, ts(type = "number"))]
    pub last: u64,
}

const KEEP_DAYS: u32 = 30;
const MAX: usize = 300;

static LIST: Mutex<Option<Vec<Contact>>> = Mutex::new(None);

fn path(app: &AppHandle) -> Result<PathBuf, AppError> {
    Ok(settings::config_dir(app)?.join("connections.json"))
}

fn add(list: &mut Vec<Contact>, host: &str, why: Why, now: u64) {
    let old = list.iter().position(|c| c.host == host && c.why == why).map(|i| list.remove(i));
    list.insert(
        0,
        Contact {
            host: host.into(),
            why,
            count: old.map_or(1, |c| c.count.saturating_add(1)),
            last: now,
        },
    );
    list.truncate(MAX);
}

fn drop_old(list: &mut Vec<Contact>, history_days: u32, now: u64) {
    let days = if history_days == 0 {
        KEEP_DAYS
    } else {
        history_days.min(KEEP_DAYS)
    };
    let oldest = now.saturating_sub(u64::from(days) * 24 * 60 * 60 * 1000);
    list.retain(|c| c.last >= oldest);
}

fn with_list<T>(app: &AppHandle, f: impl FnOnce(&mut Vec<Contact>) -> T) -> Result<T, AppError> {
    let p = path(app)?;
    let days = app.state::<settings::SettingsState>().0.lock_ok().history_days;
    let mut guard = LIST.lock_ok();
    let list = guard.get_or_insert_with(|| crate::persist::read_private_json(&p).or_default_logged("connections.json"));
    let before = list.clone();
    let out = f(list);
    drop_old(list, days, crate::history::now_ms());
    if *list != before {
        crate::persist::write_private_json(&p, list)?;
    }
    Ok(out)
}

/// اسم الموقع من رابط
fn host_of(url: &str) -> Option<String> {
    let u = tauri::Url::parse(url).ok()?;
    let h = u.host_str()?.trim_start_matches("www.").to_ascii_lowercase();
    (!h.is_empty()).then_some(h)
}

/// يكتب اتصالًا في الخلفية: التشفير والقرص لا يؤخران التنزيل، وفشلهما لا يوقفه
pub fn record(app: &AppHandle, why: Why, url: &str) {
    let Some(host) = host_of(url) else { return };
    let app = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        if let Err(e) = with_list(&app, |l| add(l, &host, why, crate::history::now_ms())) {
            log::warn!("connections: {}", e.code);
        }
    });
}

#[tauri::command]
pub fn connections(app: AppHandle) -> Result<Vec<Contact>, AppError> {
    with_list(&app, |l| l.clone())
}

#[tauri::command]
pub fn clear_connections(app: AppHandle) -> Result<(), AppError> {
    erase(&app)
}

/// فحص إصدار خامة تبدؤه الواجهة (إضافة التحديث)، فتخبرنا به
#[tauri::command]
pub fn note_update_check(app: AppHandle) {
    record(&app, Why::Update, "https://github.com/");
}

pub fn erase(app: &AppHandle) -> Result<(), AppError> {
    let mut guard = LIST.lock_ok();
    crate::persist::remove_with_leftovers(&path(app)?)?;
    *guard = Some(Vec::new());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hosts_are_counted_once_per_reason_and_expire() {
        const DAY: u64 = 24 * 60 * 60 * 1000;
        let mut l = Vec::new();
        add(&mut l, "youtube.com", Why::Link, 100 * DAY);
        add(&mut l, "github.com", Why::Update, 101 * DAY);
        add(&mut l, "youtube.com", Why::Link, 120 * DAY);
        assert_eq!(l.len(), 2);
        assert_eq!((l[0].host.as_str(), l[0].count, l[0].last), ("youtube.com", 2, 120 * DAY));
        drop_old(&mut l, 0, 132 * DAY);
        assert_eq!(l.len(), 1, "أقدم من 30 يومًا");
        // من اختار سجلًّا أقصر لا يبقى له سجلّ اتصالات أطول منه
        drop_old(&mut l, 7, 132 * DAY);
        assert!(l.is_empty());
    }

    #[test]
    fn only_the_host_is_kept() {
        assert_eq!(
            host_of("https://user:pw@www.YouTube.com/watch?v=secret").as_deref(),
            Some("youtube.com")
        );
        assert_eq!(host_of("not a link"), None);
    }
}
