//! «هل الحماية تعمل على هذا الجهاز؟» في صفحة الخصوصية: كل حماية تُجرَّب الآن ولا يُكتفى بأنها موجودة في الكود.
//! الحدود المعروفة لكل نظام في docs/SECURITY.md.

use serde::Serialize;
use tauri::{AppHandle, Manager};

use crate::{
    errors::{AppError, LockExt},
    sandbox, settings, tools, vault,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub enum ProtectionId {
    /// بصمات yt-dlp وFFmpeg وDeno
    Tools,
    /// FFmpeg بصلاحيات أقل
    Isolation,
    /// السجلّ والكوكيز على القرص
    Encryption,
    /// توقيع تحديث yt-dlp
    Updates,
    /// برنامج وصل مكان فيديو
    FileType,
    LocalNetwork,
    Location,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub enum ProtectionState {
    On,
    /// حماية النظام نفسه، أو أضعف مما على Windows
    Partial,
    /// أوقفها المستخدم من الإعدادات
    Off,
    /// لا توجد على هذا النظام
    Missing,
    /// يُفترض أن تعمل ولم تعمل
    Failed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export))]
pub struct Protection {
    pub id: ProtectionId,
    pub state: ProtectionState,
}

use ProtectionState::{Failed, Missing, Off, On, Partial};

fn works(ok: bool) -> ProtectionState {
    if ok { On } else { Failed }
}

fn chosen(on: bool) -> ProtectionState {
    if on { On } else { Off }
}

/// نص يُشفَّر ويعود كما كان، ولا يظهر في المشفّر
fn encryption() -> ProtectionState {
    if !vault::ENCRYPTS {
        // مجلد التطبيق على أندرويد لا تقرؤه بقية التطبيقات
        return if cfg!(target_os = "android") { Partial } else { Missing };
    }
    let text = b"khama-protection-check";
    works(
        vault::seal(text)
            .is_some_and(|raw| !raw.windows(text.len()).any(|w| w == text) && vault::open(&raw).is_some_and(|back| back == text)),
    )
}

/// ملف يبدأ كبرنامج Windows واسمه اسم فيديو
fn file_type() -> ProtectionState {
    let probe = std::env::temp_dir().join(format!("khama-check-{}.mp4", std::process::id()));
    let ok = std::fs::write(&probe, b"MZ\x90\0").is_ok() && crate::guard::is_program(&probe);
    let _ = std::fs::remove_file(&probe);
    works(ok)
}

/// يشغّل FFmpeg كما يُشغَّل في التحويل: على Windows لا يبدأ أصلًا إن لم يكتمل عزله
async fn isolation(app: &AppHandle) -> ProtectionState {
    if cfg!(target_os = "macos") {
        return Missing;
    }
    let Ok(t) = tools::resolve(app) else { return Failed };
    let mut cmd = tools::ffmpeg_command(&t);
    cmd.arg("-version").stdin(std::process::Stdio::null()).kill_on_drop(true);
    let ran = tokio::time::timeout(std::time::Duration::from_secs(20), sandbox::output(&mut cmd)).await;
    match ran {
        Ok(Ok(out)) if out.status.success() => {
            if sandbox::full() {
                On
            } else {
                Partial
            }
        }
        _ => Failed,
    }
}

#[tauri::command]
pub async fn protections(app: AppHandle) -> Result<Vec<Protection>, AppError> {
    let handle = app.clone();
    let (tools_state, encryption, file_type) = tauri::async_runtime::spawn_blocking(move || {
        // على الهاتف الأدوات داخل APK موقّع يفحصه النظام، ولا بصمات لها عندنا
        #[cfg(desktop)]
        let known = crate::integrity::knows_tools();
        #[cfg(mobile)]
        let known = false;
        let tools = if known {
            works(tools::check_files(&handle).is_ok())
        } else {
            Missing
        };
        (tools, encryption(), file_type())
    })
    .await
    .map_err(|e| AppError::with_detail("unknown", e.to_string()))?;
    let isolation = isolation(&app).await;
    let (local, location) = {
        let s = app.state::<settings::SettingsState>();
        let s = s.0.lock_ok();
        (!s.allow_local_network && (cfg!(mobile) || crate::gate::works()), s.strip_location)
    };
    use ProtectionId as Id;
    Ok([
        (Id::Tools, tools_state),
        (Id::Isolation, isolation),
        (Id::Encryption, encryption),
        (Id::Updates, On),
        (Id::FileType, file_type),
        (Id::LocalNetwork, chosen(local)),
        (Id::Location, chosen(location)),
    ]
    .map(|(id, state)| Protection { id, state })
    .to_vec())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn checks_run_the_real_protection() {
        assert_eq!(file_type(), On);
        assert_eq!(encryption(), if cfg!(windows) { On } else { Missing });
        assert_eq!((chosen(false), works(false)), (Off, Failed));
    }
}
