//! نسخة yt-dlp جاهزة تنتظر أوامرها (SPD).
//!
//! كل تشغيل لـ yt-dlp يفكّ Python ويحمّل وحداته قبل أول اتصال بالموقع: 1.8 إلى 2.9 ثانية على حاسوب محمول،
//! تُدفع مع كل معاينة وكل تنزيل. هنا نشغّل نسخة مسبقًا بلا رابط (`--config-locations -`): تنهي الإقلاع ثم تنتظر
//! خياراتها من stdin. حين يصل رابط نكتب لها الخيارات نفسها التي كانت ستصل في سطر الأوامر، فتبدأ بالموقع فورًا.
//!
//! نسخة واحدة على الأكثر، تنتظر بلا معالج (نحو 60 MB)، وتُغلق بعد خمس دقائق بلا استعمال والنافذة ليست أمام المستخدم.
//! أي شيء غير متوقّع (ماتت، تغيّر الملف، وسيط لا يُكتب في سطر) = التشغيل العادي كما كان.
//! على الهاتف لا نسخة منتظرة: أندرويد يقتل العمليات الخاملة، ولم تُجرَّب عليه.

use std::process::Stdio;

use crate::{
    download::{TreeChild, spawn_tree},
    tools::{self, Tools},
};

/// الخيارات نصًّا كما يقرؤها yt-dlp من stdin (قواعد shlex: ما بين ' ' حرفي). None = لا تُكتب هكذا.
/// `--` يُحذف: خيارات stdin توضع قبل سطر الأوامر، فكان ما فيه يصير روابط. وما بعده روابط مفحوصة (http)،
/// فإن بدأ أحدها بـ - رُفض هنا
#[cfg_attr(mobile, allow(dead_code))]
fn config_text(args: &[&str]) -> Option<String> {
    let mut out = String::new();
    let mut only_urls = false;
    for a in args {
        if a.contains(['\n', '\r', '\0']) || (only_urls && a.starts_with('-')) {
            return None;
        }
        match *a {
            "--" if !only_urls => only_urls = true,
            // في سطر أوامر النسخة المنتظرة أصلًا
            "--ignore-config" => {}
            _ => {
                out.push('\'');
                out.push_str(&a.replace('\'', "'\"'\"'"));
                out.push_str("'\n");
            }
        }
    }
    Some(out)
}

/// يشغّل yt-dlp بهذه الوسائط (stdout وstderr موصولان): بالنسخة الجاهزة إن وُجدت، وإلا بتشغيل جديد
pub async fn spawn(tools: &Tools, args: &[&str]) -> std::io::Result<TreeChild> {
    #[cfg(desktop)]
    if crate::sandbox::fits(args)
        && let Some(text) = config_text(args)
        && let Some(mut child) = pool::take(tools)
    {
        use tokio::io::AsyncWriteExt;
        if let Some(mut stdin) = child.stdin.take()
            && stdin.write_all(text.as_bytes()).await.is_ok()
            && stdin.shutdown().await.is_ok()
        {
            drop(stdin);
            pool::refill(tools.clone());
            return Ok(child);
        }
    }
    let child = spawn_tree(tools::ytdlp_command(tools).args(args).stdout(Stdio::piped()).stderr(Stdio::piped()));
    #[cfg(desktop)]
    pool::refill(tools.clone());
    child
}

#[cfg(desktop)]
pub use pool::{focused, open, pause, prepare};

#[cfg(desktop)]
mod pool {
    use std::{
        path::PathBuf,
        process::Stdio,
        sync::{
            Mutex,
            atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering},
        },
        time::Duration,
    };

    use super::*;
    use crate::errors::LockExt;

    struct Ready {
        child: TreeChild,
        program: PathBuf,
        n: u64,
    }

    static READY: Mutex<Option<Ready>> = Mutex::new(None);
    static SERIAL: AtomicU64 = AtomicU64::new(0);
    /// لا نسخ منتظرة قبل أن يُجهَّز yt-dlp عند الإقلاع (نسخه فوق ملف يعمل يفشل على Windows)
    static OPEN: AtomicBool = AtomicBool::new(false);
    /// تحديث yt-dlp جارٍ: الملف يجب أن يكون حرًّا
    static PAUSED: AtomicUsize = AtomicUsize::new(0);
    static FOCUSED: AtomicBool = AtomicBool::new(true);

    const IDLE: Duration = Duration::from_secs(5 * 60);
    /// بعد استعمال النسخة: العمل الذي أخذها يبدأ أولًا، ثم تُجهَّز التالية
    const REFILL_AFTER: Duration = Duration::from_millis(700);

    fn alive(r: &mut Ready, tools: &Tools) -> bool {
        r.program == tools.ytdlp && matches!(r.child.try_wait(), Ok(None))
    }

    pub fn take(tools: &Tools) -> Option<TreeChild> {
        let mut r = READY.lock_ok().take()?;
        alive(&mut r, tools).then_some(r.child)
    }

    /// يجهّز نسخة إن لم تكن هناك واحدة حيّة. رخيص حين تكون موجودة، فيُستدعى عند كل عودة للنافذة
    pub fn prepare(tools: Tools) {
        tauri::async_runtime::spawn(async move { start(&tools) });
    }

    pub(super) fn refill(tools: Tools) {
        tauri::async_runtime::spawn(async move {
            tokio::time::sleep(REFILL_AFTER).await;
            start(&tools);
        });
    }

    fn start(tools: &Tools) {
        let mut slot = READY.lock_ok();
        if !OPEN.load(Ordering::SeqCst) || PAUSED.load(Ordering::SeqCst) > 0 || slot.as_mut().is_some_and(|r| alive(r, tools)) {
            return;
        }
        let mut cmd = tools::ytdlp_command(tools);
        cmd.args(["--ignore-config", "--config-locations", "-"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        match spawn_tree(&mut cmd) {
            Ok(child) => {
                let n = SERIAL.fetch_add(1, Ordering::Relaxed);
                *slot = Some(Ready {
                    child,
                    program: tools.ytdlp.clone(),
                    n,
                });
                expire(n);
            }
            Err(e) => log::warn!("yt-dlp standby: {e}"),
        }
    }

    /// يغلق النسخة رقم n بعد المهلة إن لم تُستعمل، إلا والنافذة أمام المستخدم (قد يلصق رابطًا في أي لحظة)
    fn expire(n: u64) {
        tauri::async_runtime::spawn(async move {
            loop {
                tokio::time::sleep(IDLE).await;
                let mut slot = READY.lock_ok();
                if slot.as_ref().is_none_or(|r| r.n != n) {
                    return;
                }
                if !FOCUSED.load(Ordering::Relaxed) {
                    *slot = None;
                    return;
                }
            }
        });
    }

    /// النافذة صارت أمام المستخدم أو تركها
    pub fn focused(on: bool) {
        FOCUSED.store(on, Ordering::Relaxed);
    }

    /// yt-dlp جاهز في مكانه: من الآن تُجهَّز النسخ المنتظرة
    pub fn open() {
        OPEN.store(true, Ordering::SeqCst);
    }

    pub struct Paused;

    impl Drop for Paused {
        fn drop(&mut self) {
            PAUSED.fetch_sub(1, Ordering::SeqCst);
        }
    }

    /// يغلق النسخة المنتظرة وينتظر خروجها، ولا تُجهَّز غيرها ما دامت القيمة حيّة: على Windows لا يُستبدل ملف يعمل
    pub async fn pause() -> Paused {
        PAUSED.fetch_add(1, Ordering::SeqCst);
        let paused = Paused;
        let old = READY.lock_ok().take();
        if let Some(mut r) = old {
            crate::download::kill_tree(&mut r.child).await;
        }
        paused
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn options_are_written_as_literal_words() {
        let t = config_text(&[
            "--ignore-config",
            "-o",
            "C:\\مجلد\\it's %(title)s #1.%(ext)s",
            "--",
            "https://x.y/?a=1&b=2",
        ])
        .unwrap();
        assert_eq!(t, "'-o'\n'C:\\مجلد\\it'\"'\"'s %(title)s #1.%(ext)s'\n'https://x.y/?a=1&b=2'\n");
    }

    #[test]
    fn what_cannot_be_written_safely_starts_normally() {
        assert_eq!(config_text(&["-o", "a\nb"]), None, "سطر جديد");
        assert_eq!(config_text(&["-J", "--", "--exec=calc"]), None, "رابط يبدأ بـ - خيار، لا رابط");
        assert_eq!(config_text(&["-J", "--", "https://x.y", "--"]), None);
    }
}
