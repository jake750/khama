//! نقطة دخول التطبيق: نسجّل الإضافات والحالة المشتركة والأوامر التي تستدعيها الواجهة.

#[cfg(desktop)]
mod background;
#[cfg(desktop)]
mod backup;
mod convert;
mod cookies;
mod download;
mod errors;
#[cfg(any(test, feature = "fuzzing"))]
pub mod fuzz;
mod gate;
mod guard;
mod history;
#[cfg(desktop)]
mod integrity;
#[cfg(mobile)]
mod mobile;
mod netlog;
mod persist;
mod playlist;
mod privacy;
mod protection;
mod sandbox;
pub mod scenes;
pub mod separate;
/// لأداة khama-bench: تحليل المواضيع بالكود نفسه على ملفات تجربة
pub mod topics_bench {
    pub use crate::convert::silence;
    pub use crate::convert::words;
    pub use crate::convert::{ConvertOptions, SegParams, Topic, clean_cues, detect_args, gaps_as_silences, parse_markers, topics_from};
    pub use crate::srt::parse as parse_subs;
}
/// لأمر khama-bench clip: تصدير مقطع بخطة المحوّل نفسها
pub mod clip_bench {
    pub use crate::convert::{ConvertOptions, MediaInfo, build_plan, parse_probe, preset, set_tags, wants_voice_only};
}
/// لأمرَي khama-bench info وentries: قراءة الملفات ومخرجات yt-dlp بالكود نفسه
pub mod read_bench {
    pub use crate::{convert::read_file, playlist::entries_from_ytdlp, tools::Tools};
}
mod analysis_cache;
mod settings;
mod srt;
mod standby;
#[cfg(desktop)]
mod timeline;
mod tools;
mod vault;
mod ytdlp_update;

use std::sync::Mutex;

use tauri::Manager;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let builder = tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_clipboard_manager::init())
        .plugin(tauri_plugin_os::init())
        // ملف سجلّ في مجلد سجلات التطبيق (Windows: %LOCALAPPDATA%\com.jake750.khama\logs)،
        // يُستبدل عند 2 ميغابايت ويبقى ملف سابق واحد (KeepOne كان يحذف السجلّ كله عند الاستبدال،
        // فيضيع الخطأ الذي يريد المستخدم إرساله)
        .plugin(
            tauri_plugin_log::Builder::new()
                .level(log::LevelFilter::Info)
                .max_file_size(2_000_000)
                .rotation_strategy(tauri_plugin_log::RotationStrategy::KeepSome(1))
                .target(tauri_plugin_log::Target::new(tauri_plugin_log::TargetKind::LogDir {
                    file_name: None,
                }))
                .target(tauri_plugin_log::Target::new(tauri_plugin_log::TargetKind::Stderr))
                .build(),
        )
        .manage(download::Jobs::default())
        .manage(download::DownloadQueue::default())
        .manage(history::HistoryState::default())
        .manage(convert::ConvertQueue::default());
    #[cfg(desktop)]
    let builder = builder
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_process::init())
        .plugin(tauri_plugin_drag::init())
        // نسخة واحدة فقط: فتح خامة مرة ثانية يُظهر النافذة الموجودة (المخفية في شريط المهام مثلًا)
        .plugin(tauri_plugin_single_instance::init(|app, args, _cwd| {
            background::show_main(app);
            // فتح رابط khama:// والتطبيق مفتوح: يصل كوسيط للنسخة الثانية
            for a in args.iter().filter(|a| a.starts_with("khama://")) {
                background::open_link(app, a);
            }
        }))
        .plugin(tauri_plugin_deep_link::init())
        .on_window_event(background::on_window_event);
    #[cfg(mobile)]
    let builder = builder.plugin(mobile::init());

    builder
        .setup(|app| {
            let handle = app.handle().clone();
            let loaded = settings::load(&handle);
            app.state::<download::DownloadQueue>().set_limit(loaded.parallel_downloads.into());
            #[cfg(desktop)]
            background::set_clipboard_watch(loaded.watch_clipboard);
            gate::follow(&loaded);
            app.manage(settings::SettingsState(Mutex::new(loaded)));
            download::clean_stale_jobs(&handle);
            cookies::protect_existing(&handle);
            #[cfg(desktop)]
            {
                convert::spawn_watcher(handle.clone());
                background::setup_tray(&handle)?;
                background::spawn_clipboard_watcher(handle.clone());
                // روابط khama:// (T-101): التسجيل في النظام يكتبه المثبّت، ونكرّره هنا لنسخ التطوير وAppImage
                use tauri_plugin_deep_link::DeepLinkExt;
                #[cfg(any(windows, target_os = "linux"))]
                if let Err(e) = app.deep_link().register_all() {
                    log::warn!("deep link register: {e}");
                }
                if let Ok(Some(urls)) = app.deep_link().get_current() {
                    for u in urls {
                        background::open_link(&handle, u.as_str());
                    }
                }
                let h = handle.clone();
                app.deep_link().on_open_url(move |e| {
                    for u in e.urls() {
                        background::open_link(&h, u.as_str());
                    }
                });
            }
            // ما تجاوز مدة بقاء السجلّ يُحذف عند الفتح، حتى لو لم يُفتح قسم السجلّ
            let pruning = handle.clone();
            tauri::async_runtime::spawn_blocking(move || {
                cookies::expire(&pruning);
                history::protect_existing(&pruning);
                history::prune(&pruning);
            });
            // في الخلفية: جهّز yt-dlp (نسخة قابلة للتحديث على الكمبيوتر، أو فكّ الأدوات على الهاتف)
            tauri::async_runtime::spawn(async move {
                // بقفل التحديث: الفحص الأسبوعي يبدأ مع الإعدادات وينسخ إلى الملف المؤقت نفسه، فكان أحدهما يفشل
                if let Err(e) = tools::ensure_managed_ytdlp_locked(&handle).await {
                    log::error!("ensure_managed_ytdlp: {e:?}");
                }
                // بعد تجهيزه لا قبله: على Windows تشغيله أثناء نسخه يقفل الملف
                tools::warm_up(handle);
            });
            Ok(())
        })
        .invoke_handler(handlers())
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}

/// قائمة الأوامر مرة واحدة: المشتركة بين الكمبيوتر والهاتف، وبعدها أوامر خاصة بالمنصة.
macro_rules! handlers_with {
    ($($m:ident :: $f:ident),* $(,)?) => {
        tauri::generate_handler![
            settings::get_settings,
            settings::save_settings,
            settings::export_settings,
            settings::read_settings_file,
            settings::default_output_dir,
            cookies::cookie_sites,
            cookies::saved_cookies,
            cookies::save_cookies,
            cookies::remove_cookie_site,
            cookies::delete_cookies,
            settings::counter_next,
            settings::reset_counter,
            tools::tools_info,
            tools::update_ytdlp,
            download::probe,
            download::start_download,
            download::cancel_download,
            download::remember_job,
            download::list_jobs,
            download::new_job_id,
            download::reveal_file,
            download::open_file,
            download::cancel_probe,
            download::quick_info,
            download::read_links_file,
            download::start_now,
            separate::ai_ready,
            download::open_output_dir,
            download::save_thumbnail,
            download::free_space,
            history::get_history,
            history::remove_history,
            history::remove_history_many,
            history::clear_history,
            netlog::connections,
            netlog::clear_connections,
            netlog::note_update_check,
            history::get_scheduled,
            history::save_scheduled,
            privacy::stored_data,
            protection::protections,
            privacy::erase_all_data,
            convert::analyze_file,
            convert::sample_estimate,
            convert::preview_frame,
            convert::allow_media,
            convert::hw_encoders,
            convert::start_convert,
            convert::import_files,
            convert::find_subtitles,
            $($m::$f),*
        ]
    };
}

#[cfg(desktop)]
fn handlers() -> impl Fn(tauri::ipc::Invoke) -> bool + Send + Sync + 'static {
    handlers_with![
        background::quit_app,
        background::set_compact,
        background::hide_main,
        background::take_deep_link,
        background::clipboard_is_private,
        convert::expand_media_paths,
        timeline::export_timeline,
        timeline::rename_export
    ]
}

#[cfg(mobile)]
fn handlers() -> impl Fn(tauri::ipc::Invoke) -> bool + Send + Sync + 'static {
    handlers_with![mobile::download_app_update, mobile::install_app_update]
}
