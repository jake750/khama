//! العمل في الخلفية (الكمبيوتر فقط):
//! - أيقونة في شريط المهام (System tray) بقائمة: إظهار خامة / خروج
//! - زر الإغلاق يُخفي النافذة بدل إنهاء التطبيق، فتكمل التنزيلات (إن فعّل المستخدم ذلك)
//! - مراقبة الحافظة: أي رابط يُنسخ يُقترح تنزيله
//! - الوضع المصغّر: نافذة صغيرة تبقى فوق البرامج الأخرى

use crate::errors::LockExt;
use std::{
    sync::atomic::{AtomicBool, Ordering},
    time::Duration,
};

use tauri::{
    AppHandle, Emitter, LogicalSize, Manager, Size, Window, WindowEvent,
    menu::{Menu, MenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
};
use tauri_plugin_clipboard_manager::ClipboardExt;
use tauri_plugin_notification::NotificationExt;

use crate::settings::SettingsState;

/// هل أخبرنا المستخدم مرة أن خامة ما زالت تعمل في الخلفية؟
static TOLD_HIDDEN: AtomicBool = AtomicBool::new(false);
/// إشعار «رابط منسوخ» مرة واحدة في كل تشغيل، لا مع كل رابط (U-82)
static TOLD_CLIP: AtomicBool = AtomicBool::new(false);
/// رابط khama:// وصل قبل أن تجهز الواجهة (فتح التطبيق من المتصفح)
static PENDING_LINK: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);

fn is_ar(app: &AppHandle) -> bool {
    app.state::<SettingsState>().0.lock_ok().language == "ar"
}

pub fn show_main(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.unminimize();
        let _ = w.show();
        let _ = w.set_focus();
    }
}

pub fn setup_tray(app: &AppHandle) -> tauri::Result<()> {
    let ar = is_ar(app);
    let show = MenuItem::with_id(app, "show", if ar { "إظهار خامة" } else { "Show Khama" }, true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", if ar { "خروج" } else { "Quit" }, true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&show, &quit])?;
    let mut tray = TrayIconBuilder::with_id("main")
        .tooltip(if ar { "خامة" } else { "Khama" })
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, e| match e.id.as_ref() {
            "show" => show_main(app),
            "quit" => app.exit(0),
            _ => {}
        })
        .on_tray_icon_event(|tray, e| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = e
            {
                show_main(tray.app_handle());
            }
        });
    if let Some(icon) = app.default_window_icon() {
        tray = tray.icon(icon.clone());
    }
    tray.build(app)?;
    Ok(())
}

pub fn on_window_event(window: &Window, event: &WindowEvent) {
    // عاد المستخدم إلى خامة (نسخ رابطًا غالبًا): yt-dlp جاهز قبل أن يلصقه
    if let WindowEvent::Focused(on) = event {
        crate::standby::focused(*on);
        if *on {
            crate::tools::prepare_ytdlp(window.app_handle());
        }
    }
    if let WindowEvent::CloseRequested { api, .. } = event {
        let app = window.app_handle();
        if !app.state::<SettingsState>().0.lock_ok().close_to_tray {
            // عمليات جارية: نسأل بدل أن نقطعها بصمت (U-27، U-44)
            // ولتنزيلات مجدولة: الخروج كان يُسقطها بلا سؤال
            if !app.state::<crate::download::Jobs>().cancels.lock_ok().is_empty() || crate::history::HAS_SCHEDULED.load(Ordering::Relaxed) {
                api.prevent_close();
                let _ = app.emit("close-requested", ());
            }
            return;
        }
        api.prevent_close();
        let _ = window.hide();
        if !TOLD_HIDDEN.swap(true, Ordering::Relaxed) {
            let ar = is_ar(app);
            let _ = app
                .notification()
                .builder()
                .title(if ar { "خامة" } else { "Khama" })
                .body(if ar {
                    "خامة ما زالت تعمل في الخلفية. افتحها من أيقونتها في شريط المهام."
                } else {
                    "Khama keeps running in the background. Open it from its tray icon."
                })
                .show();
        }
    }
}

/// أول رابط http(s) في نص منسوخ
pub fn first_url(text: &str) -> Option<String> {
    text.split_whitespace()
        .map(|w| w.trim_matches(|c: char| matches!(c, '"' | '\'' | '<' | '>' | '(' | ')')))
        .find(|w| (w.starts_with("https://") || w.starts_with("http://")) && w.len() > 10)
        .map(String::from)
}

/// هل مراقبة الحافظة مفعّلة؟ نسخة من الإعداد لا تحتاج قفل الإعدادات كل ثانية (T-24)
static CLIP_ON: AtomicBool = AtomicBool::new(false);
static CLIP_THREAD: std::sync::OnceLock<std::thread::Thread> = std::sync::OnceLock::new();

/// تستدعيها قراءة الإعدادات وحفظها. إطفاء المراقبة يوقف الخيط تمامًا (park) حتى تُفعَّل من جديد
pub fn set_clipboard_watch(on: bool) {
    CLIP_ON.store(on, Ordering::Relaxed);
    if on && let Some(t) = CLIP_THREAD.get() {
        t.unpark();
    }
}

/// رقم يتغيّر مع كل نسخ في Windows: لا نقرأ محتوى الحافظة إلا إن تغيّر،
/// فلا تمرّ كلمة سر منسوخة على خامة كل ثانية (T-24). في الأنظمة الأخرى None = اقرأ دائمًا.
fn clipboard_seq() -> Option<u32> {
    #[cfg(windows)]
    {
        // SAFETY: دالة بلا وسائط ولا حالة، تُرجع عدّادًا فقط
        Some(unsafe { windows_sys::Win32::System::DataExchange::GetClipboardSequenceNumber() })
    }
    #[cfg(not(windows))]
    None
}

/// نسخة خاصة (SEC-3): مديرو كلمات السر (KeePass، Bitwarden، 1Password) وغيرهم يعلّمون ما ينسخونه بصيغة
/// «لا تقرأه برامج المراقبة» في Windows، فلا نقرأ نص الحافظة حينها أصلًا
fn clipboard_private() -> bool {
    #[cfg(windows)]
    {
        use windows_sys::Win32::System::DataExchange::{IsClipboardFormatAvailable, RegisterClipboardFormatW};
        ["ExcludeClipboardContentFromMonitorProcessing", "Clipboard Viewer Ignore"]
            .iter()
            .any(|name| {
                let wide: Vec<u16> = name.encode_utf16().chain(std::iter::once(0)).collect();
                // SAFETY: wide نص منتهٍ بصفر يبقى حيًا طوال الاستدعاء، والدالتان لا تحتاجان فتح الحافظة
                unsafe {
                    let format = RegisterClipboardFormatW(wide.as_ptr());
                    format != 0 && IsClipboardFormatAvailable(format) != 0
                }
            })
    }
    #[cfg(not(windows))]
    false
}

/// اللصق التلقائي في الواجهة عند الرجوع إلى النافذة يسأل أولًا (SEC-19): نسخة خاصة لا تُقرأ هناك أيضًا
#[tauri::command]
pub fn clipboard_is_private() -> bool {
    clipboard_private()
}

/// ما يظهر من الرابط في إشعار النظام: اسم الموقع وحده. الإشعار يبقى في مركز الإشعارات، والرابط الكامل قد يحمل
/// رمز دخول أو توقيعًا (رابط Drive خاص، رابط موقّع) (SEC-4)
fn notice_label(url: &str) -> String {
    tauri::Url::parse(url)
        .ok()
        .and_then(|u| u.host_str().map(|h| h.trim_start_matches("www.").to_string()))
        .unwrap_or_default()
}

/// أطول نص نفحصه: الرابط المنسوخ قصير، والنص الطويل لا نمسح فيه عن روابط
const CLIP_MAX: usize = 4096;

/// يفحص الحافظة كل ثانية (إن فعّل المستخدم المراقبة) ويخبر الواجهة بأي رابط جديد
pub fn spawn_clipboard_watcher(app: AppHandle) {
    let handle = std::thread::spawn(move || {
        let mut last: Option<String> = None;
        let mut primed = false;
        let mut seq = None;
        loop {
            if !CLIP_ON.load(Ordering::Relaxed) {
                primed = false;
                std::thread::park();
                continue;
            }
            // على Windows رقم تسلسل الحافظة لا يكلّف شيئًا، فنسأله أربع مرات في الثانية؛ غيره يقرأ النص كل ثانية
            std::thread::sleep(Duration::from_millis(if cfg!(windows) { 250 } else { 1000 }));
            let now = clipboard_seq();
            if primed && now.is_some() && now == seq {
                continue;
            }
            seq = now;
            if clipboard_private() {
                continue;
            }
            let url = app
                .clipboard()
                .read_text()
                .ok()
                .filter(|t| t.len() <= CLIP_MAX)
                .and_then(|t| first_url(&t));
            // أول قراءة بعد التفعيل: ما في الحافظة قديم، لا نقترحه
            if !primed {
                primed = true;
                last = url;
                continue;
            }
            let Some(url) = url else { continue };
            if last.as_deref() == Some(url.as_str()) {
                continue;
            }
            last = Some(url.clone());
            crate::tools::prepare_ytdlp(&app);
            let _ = app.emit("clipboard-url", &url);
            let focused = app.get_webview_window("main").and_then(|w| w.is_focused().ok()).unwrap_or(false);
            if !focused && !TOLD_CLIP.swap(true, Ordering::Relaxed) {
                let ar = is_ar(&app);
                let _ = app
                    .notification()
                    .builder()
                    .title(if ar { "رابط منسوخ" } else { "Link copied" })
                    .body(format!(
                        "{}\n{}",
                        if ar {
                            "افتح خامة لتنزيله:"
                        } else {
                            "Open Khama to download it:"
                        },
                        notice_label(&url)
                    ))
                    .show();
            }
        }
    });
    let _ = CLIP_THREAD.set(handle.thread().clone());
    // قد تكون المراقبة فُعّلت قبل أن يُسجَّل الخيط
    if CLIP_ON.load(Ordering::Relaxed) {
        handle.thread().unpark();
    }
}

#[tauri::command]
pub fn quit_app(app: AppHandle) {
    app.exit(0);
}

/// «أكمل في الخلفية»: نخفي النافذة، والأيقونة في شريط المهام تعيدها
#[tauri::command]
pub fn hide_main(app: AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.hide();
    }
}

/// رابط khama://download?url=<رابط مُرمَّز> ← الرابط نفسه، إن كان http(s) (T-101).
/// لا نبدأ تنزيلًا من رابط خارجي: نضعه في الحقل فقط، والمستخدم يختار ويضغط «تنزيل»
pub fn link_target(link: &str) -> Option<String> {
    let rest = link.strip_prefix("khama://")?;
    let (_, query) = rest.split_once('?')?;
    let raw = query.split('&').find_map(|kv| kv.strip_prefix("url="))?;
    let url = percent_decode(raw)?;
    let parsed = tauri::Url::parse(&url).ok()?;
    (matches!(parsed.scheme(), "http" | "https") && parsed.host_str().is_some_and(public_host)).then_some(url)
}

/// موقع على الإنترنت، لا الجهاز ولا الشبكة المحلية: الحقل يُعاين وحده (yt-dlp ومعه الكوكيز)، فرابط من صفحة ويب
/// إلى ‎192.168.1.1‎ أو ‎127.0.0.1‎ كان يجعل الجهاز يطلبه متجاوزًا حماية المتصفح للشبكة المحلية
fn public_host(host: &str) -> bool {
    use std::net::{Ipv4Addr, Ipv6Addr};
    // 100.64/10: شبكة المزوّد المشتركة وTailscale، عناوين داخلية لا عامة
    let cgnat = |ip: Ipv4Addr| ip.octets()[0] == 100 && ip.octets()[1] & 0xc0 == 64;
    // ومثل isPublicUrl في format.ts (SEC-14): ‎0.0.0.0/8‎ كله (‎0.1.2.3‎ يصل الجهاز نفسه على Linux وmacOS)،
    // والبث المتعدد والمحجوز (‎224.0.0.0‎ فما فوق)
    let v4 = |ip: Ipv4Addr| {
        !(ip.is_private() || ip.is_loopback() || ip.is_link_local() || ip.octets()[0] == 0 || ip.octets()[0] >= 224 || cgnat(ip))
    };
    if let Ok(ip) = host.parse::<Ipv4Addr>() {
        return v4(ip);
    }
    if let Ok(ip) = host.trim_start_matches('[').trim_end_matches(']').parse::<Ipv6Addr>() {
        let first = ip.segments()[0];
        // ‎64:ff9b::/96‎ (NAT64) يترجمه الراوتر إلى العنوان الداخلي المكتوب في آخره، و‎ff00::/8‎ بث متعدد
        let nat64 = first == 0x64 && ip.segments()[1] == 0xff9b;
        return !(ip.is_loopback()
            || ip.is_unspecified()
            || first & 0xfe00 == 0xfc00
            || first & 0xffc0 == 0xfe80
            || first >= 0xff00
            || nat64)
            && ip.to_ipv4_mapped().is_none_or(v4);
    }
    let d = host.trim_end_matches('.').to_ascii_lowercase();
    // نطاقات الشبكات المنزلية والراوترات (fritz.box، router.lan، nas.home.arpa)، وأسماء تُترجم لعنوان داخلي
    // مكتوب فيها (192.168.1.1.nip.io)
    const LOCAL: &[&str] = &[
        ".localhost",
        ".local",
        ".internal",
        ".lan",
        ".home",
        ".home.arpa",
        ".box",
        ".corp",
        ".intranet",
        ".nip.io",
        ".sslip.io",
    ];
    d.contains('.') && !LOCAL.iter().any(|s| d.ends_with(s))
}

fn percent_decode(s: &str) -> Option<String> {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            b'%' => {
                let h = std::str::from_utf8(b.get(i + 1..i + 3)?).ok()?;
                out.push(u8::from_str_radix(h, 16).ok()?);
                i += 3;
            }
            b'+' => {
                out.push(b' ');
                i += 1;
            }
            c => {
                out.push(c);
                i += 1;
            }
        }
    }
    String::from_utf8(out).ok()
}

/// رابط khama:// وصل: نُظهر النافذة ونرسله للواجهة، ونحفظه إن لم تجهز بعد
pub fn open_link(app: &AppHandle, link: &str) {
    let Some(url) = link_target(link) else { return };
    *PENDING_LINK.lock_ok() = Some(url.clone());
    show_main(app);
    let _ = app.emit("deep-link", url);
}

/// تسألها الواجهة عند فتحها: رابط khama:// فتح التطبيق
#[tauri::command]
pub fn take_deep_link() -> Option<String> {
    PENDING_LINK.lock_ok().take()
}

#[cfg(test)]
mod link_tests {
    use super::link_target;

    #[test]
    fn reads_the_url_and_rejects_others() {
        assert_eq!(
            link_target("khama://download?url=https%3A%2F%2Fyoutu.be%2Fabc%3Ft%3D5").as_deref(),
            Some("https://youtu.be/abc?t=5")
        );
        assert_eq!(link_target("khama://download?url=file%3A%2F%2F%2Fc%3A%2Fx"), None);
        assert_eq!(link_target("khama://download"), None);
        assert_eq!(link_target("https://x.com/?url=https://y"), None);
        assert_eq!(link_target("khama://download?url=%zz"), None);
        for local in [
            "http%3A%2F%2F192.168.1.1%2Fx",
            "http%3A%2F%2F127.0.0.1%3A8080%2F",
            "http%3A%2F%2Flocalhost%2F",
            "http%3A%2F%2Frouter%2F",
            "http%3A%2F%2F%5B%3A%3A1%5D%2F",
            "http%3A%2F%2F10.0.0.5%2F",
            "http%3A%2F%2Fnas.local%2F",
            "http%3A%2F%2Ffritz.box%2F",
            "http%3A%2F%2F192.168.1.1.nip.io%2F",
            "http%3A%2F%2F100.101.1.2%2F",
            // SEC-14
            "http%3A%2F%2F0.1.2.3%2F",
            "http%3A%2F%2F224.0.0.251%2F",
            "http%3A%2F%2F255.255.255.255%2F",
            "http%3A%2F%2F%5B64%3Aff9b%3A%3Ac0a8%3A101%5D%2F",
            "http%3A%2F%2F%5Bff02%3A%3A1%5D%2F",
        ] {
            assert_eq!(link_target(&format!("khama://download?url={local}")), None, "{local}");
        }
        assert!(link_target("khama://download?url=https%3A%2F%2F8.8.8.8%2Fv").is_some());
    }
}

/// الوضع المصغّر: نافذة ضيقة فوق البرامج الأخرى (للعمل بجانب برنامج المونتاج)
#[tauri::command]
pub fn set_compact(app: AppHandle, compact: bool) -> Result<(), crate::errors::AppError> {
    let Some(w) = app.get_webview_window("main") else { return Ok(()) };
    let err = |e: tauri::Error| crate::errors::AppError::with_detail("window", e.to_string());
    // لا يتغيّر حجم نافذة مصغّرة أو مكبّرة: نعيدها لحالتها العادية أولًا
    let _ = w.unminimize();
    let _ = w.unmaximize();
    if compact {
        w.set_min_size(Some(Size::Logical(LogicalSize::new(360.0, 420.0)))).map_err(err)?;
        w.set_size(Size::Logical(LogicalSize::new(420.0, 640.0))).map_err(err)?;
        w.set_always_on_top(true).map_err(err)?;
    } else {
        w.set_always_on_top(false).map_err(err)?;
        w.set_size(Size::Logical(LogicalSize::new(1040.0, 760.0))).map_err(err)?;
        w.set_min_size(Some(Size::Logical(LogicalSize::new(760.0, 560.0)))).map_err(err)?;
        let _ = w.center();
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{first_url, notice_label};

    #[test]
    fn notices_show_the_site_not_the_link() {
        assert_eq!(
            notice_label("https://drive.google.com/file/d/1/view?resourcekey=SECRET"),
            "drive.google.com"
        );
        assert_eq!(notice_label("https://www.youtube.com/watch?v=abc"), "youtube.com");
        assert_eq!(notice_label("https://user:pw@x.com/a"), "x.com");
        assert_eq!(notice_label("not a link"), "");
    }

    #[test]
    fn finds_urls() {
        assert_eq!(
            first_url("look: https://youtu.be/abc123 nice"),
            Some("https://youtu.be/abc123".into())
        );
        assert_eq!(first_url("\"https://x.com/a/status/1\""), Some("https://x.com/a/status/1".into()));
        assert_eq!(first_url("no link here"), None);
    }
}
