use super::*;
use crate::errors::LockExt;

// ======================= أوامر تستدعيها الواجهة =======================

/// قبل أي طلب لرابط: ليس إلى الشبكة المحلية، ويُكتب موقعه في سجلّ الاتصالات (إلا مع «خاص»)
async fn open_link(app: &AppHandle, url: &str, private: bool) -> Result<(), AppError> {
    let allow = app.state::<SettingsState>().0.lock_ok().allow_local_network;
    crate::guard::check_public(url, allow).await?;
    if !private {
        crate::netlog::record(app, crate::netlog::Why::Link, url);
    }
    Ok(())
}

#[tauri::command]
pub async fn start_download(
    app: AppHandle,
    jobs: State<'_, Jobs>,
    queue: State<'_, DownloadQueue>,
    settings: State<'_, SettingsState>,
    request: DownloadRequest,
    id: Option<u64>,
) -> Result<u64, AppError> {
    let mut req = request;
    req.url = validate_url(&req.url)?;
    open_link(&app, &req.url, req.private).await?;
    let (history_url, history_kind, history_start) = (req.url.clone(), req.kind.clone(), req.history.take());
    let settings = settings.0.lock_ok().clone();
    let (id, mut rx) = jobs.claim(id);
    let slots = queue.0.clone();

    let app2 = app.clone();
    tauri::async_runtime::spawn(async move {
        // حدّ السرعة يُقسم على التنزيلات الحية (R3-F31)
        let _live = Live::new();
        let mut job_dir: Result<PathBuf, AppError> = Err(AppError::new("canceled"));
        let mut dir_key: Option<String> = None;
        // إعادات بعد خطأ عابر (R3-F4)، و«ابدأ الآن» أثناء انتظار إحداها، والتباطؤ بعد rateLimited
        let mut retries = 0;
        let mut jumped = false;
        let mut throttled = false;
        // تحديث yt-dlp ثم إعادة واحدة (R3-F5)، والخانة تبقى محجوزة له
        let mut healed = false;
        let mut keep_slot = false;
        // 403 أو Cloudflare: إعادة واحدة بتقمّص Chrome (R3-F6)
        let mut impersonate = wants_browser(&req.url);
        // الحساب عند الحاجة: خطأ المحاولة التي سبقته، ليُتذكَّر الموقع إن نجح
        let mut signed_in = !starts_without(&req.url, &settings);
        let mut before_account: Option<AppError> = None;
        let result = loop {
            // ننتظر دورنا إن كانت كل الخانات مشغولة (والإلغاء ممكن أثناء الانتظار)
            let slot = if keep_slot {
                None
            } else {
                match slots.clone().try_acquire_owned() {
                    Ok(p) => Some(p),
                    Err(_) if jumped => None,
                    Err(_) => {
                        let jump = jump_signal(id);
                        emit(
                            &app2,
                            JobUpdate {
                                id,
                                state: "queued",
                                ..Default::default()
                            },
                        );
                        let got = tokio::select! {
                            p = slots.clone().acquire_owned() => Some(p.expect("semaphore never closed")),
                            // «ابدأ الآن»: بلا خانة، فوق العدد المحدد (U-11)
                            _ = jump.notified() => None,
                            _ = canceled(&mut rx) => {
                                forget_jump(id);
                                break Ok(None);
                            }
                        };
                        forget_jump(id);
                        got
                    }
                }
            };
            jumped = false;
            keep_slot = false;
            if let Some(slot) = slot {
                hold_slot(id, slot);
            }
            emit(
                &app2,
                JobUpdate {
                    id,
                    state: "starting",
                    ..Default::default()
                },
            );
            // المجلد نفسه في كل إعادة: yt-dlp يكمل من ملفات .part (T-56)
            release_job_dir(dir_key.take());
            let claimed = jobs_root(&app2).map(|r| claim_job_dir(&r, id, &req));
            (job_dir, dir_key) = match claimed {
                Ok((d, k)) => (Ok(d), k),
                Err(e) => (Err(e), None),
            };
            let generation = crate::tools::ytdlp_generation();
            let result = match &job_dir {
                // في مهمة منفصلة: panic داخلها (خلل غير متوقع) يصير خطأً على البطاقة،
                // وتُحرَّر الخانة والمجلد تحته، بدل بطاقة عالقة وخانة محجوزة إلى الأبد (RD7)
                Ok(dir) => {
                    let (app3, dir, mut rx2) = (app2.clone(), dir.clone(), rx.clone());
                    let (req, mut settings) = (req.clone(), attempt(&settings, signed_in));
                    // نصيب هذا التنزيل من الحد حين يبدأ (R3-F31)
                    let slots = app3.state::<DownloadQueue>().slots();
                    settings.rate_limit_kb = rate_share(settings.rate_limit_kb, Live::count(), slots);
                    tauri::async_runtime::spawn(async move { run_job(&app3, id, req, settings, &dir, impersonate, &mut rx2).await })
                        .await
                        .unwrap_or_else(|e| {
                            log::error!("download {id}: task panicked: {e}");
                            Err(AppError::with_detail("unknown", e.to_string()))
                        })
                }
                Err(e) => Err(e.clone()),
            };
            let result = match (result, &before_account) {
                (Err(e), Some(first)) if first_error_is_clearer(first.code, e.code) => {
                    signed_in = false;
                    Err(first.clone())
                }
                (r, _) => r,
            };
            // قبل تحديث yt-dlp: الرفض غالبًا من حماية الموقع (Cloudflare) لا من نسخة قديمة. ونسأل yt-dlp مرة لكل نسخة
            // هل يستطيع التقمّص هنا، فلا نعيد بخيار يفشل فورًا («Impersonate target "chrome" is not available»)
            // العميل السريع على الهاتف رفض: مرة بالطريقة الكاملة قبل أي حل آخر
            if let Err(e) = &result
                && !*rx.borrow()
                && account_may_help(e.code)
                && light(&req.url, &attempt(&settings, signed_in))
            {
                log::info!("download {id}: {} from the quick client, reading in full", e.code);
                needs_full(&req.url);
                keep_slot = true;
                continue;
            }
            let as_browser = !impersonate
                && !*rx.borrow()
                && matches!(&result, Err(e) if e.code == "forbidden")
                && match tools::resolve(&app2) {
                    Ok(t) => tools::can_impersonate(&t).await,
                    Err(_) => false,
                };
            let error = match result {
                Err(e) if !*rx.borrow() && transient(e.code) && retries < RETRY_AFTER.len() => e,
                Err(e) if as_browser => {
                    impersonate = true;
                    log::warn!(
                        "download {id}: forbidden, retrying once as Chrome: {:?}",
                        e.detail.as_deref().map(|d| req.loggable(d))
                    );
                    emit(
                        &app2,
                        JobUpdate {
                            id,
                            state: "starting",
                            retry: Some(Retry {
                                attempt: 1,
                                max: 1,
                                at: None,
                                reason: "impersonate",
                                error: e,
                            }),
                            ..Default::default()
                        },
                    );
                    keep_slot = true;
                    continue;
                }
                // الموقع رفض بدون الحساب، والمستخدم أضاف واحدًا: مرة به
                Err(e) if !signed_in && before_account.is_none() && !*rx.borrow() && account_may_help(e.code) => {
                    signed_in = true;
                    log::info!("download {id}: {}, retrying once with the account", e.code);
                    before_account = Some(e.clone());
                    emit(
                        &app2,
                        JobUpdate {
                            id,
                            state: "starting",
                            retry: Some(Retry {
                                attempt: 1,
                                max: 1,
                                at: None,
                                reason: "account",
                                error: e,
                            }),
                            ..Default::default()
                        },
                    );
                    keep_slot = true;
                    continue;
                }
                // الموقع تغيّر أو رفض: تحديث yt-dlp (مرة في الساعة على الأكثر) ثم إعادة هذه المهمة وحدها مرة (R3-F5).
                // فقط لمن وافق على تحديث yt-dlp تلقائيًا (مفتاح «افحص تحديثات yt-dlp أسبوعيًا»، معطّل افتراضيًا، T-100):
                // تنزيل ملف تنفيذي من GitHub لا يحدث بلا موافقة، ويبقى للبقية زر «حدّث yt-dlp» على البطاقة
                Err(e) if !*rx.borrow() && !healed && settings.ytdlp_weekly && heals(e.code) => {
                    healed = true;
                    emit(
                        &app2,
                        JobUpdate {
                            id,
                            state: "queued",
                            retry: Some(Retry {
                                attempt: 1,
                                max: 1,
                                at: None,
                                reason: "update",
                                error: e.clone(),
                            }),
                            ..Default::default()
                        },
                    );
                    // التحديث لا يُقطع بالإلغاء (نسخته الاحتياطية تُعاد في آخره)، ثم يُحترم الإلغاء
                    let newer = crate::tools::heal_ytdlp(&app2, generation).await;
                    if *rx.borrow() {
                        break Ok(None);
                    }
                    if !newer {
                        break Err(e);
                    }
                    log::warn!("download {id}: {}, retrying once with the updated yt-dlp", e.code);
                    keep_slot = true;
                    continue;
                }
                other => break other,
            };

            // ---- إعادة تلقائية بعد خطأ عابر (R3-F4): الخانة تُحرَّر أثناء الانتظار ----
            // رقم {n} يبقى للمهمة حتى تنتهي (finish_counter بعد الحلقة)
            release_slot(id);
            let reason = error.code;
            if reason == "rateLimited" && !throttled {
                throttled = true;
                app2.state::<DownloadQueue>().throttle(true, user_parallel(&app2));
            }
            let wait = RETRY_AFTER[retries];
            retries += 1;
            log::warn!(
                "download {id}: {reason}, retry {retries}/{} in {wait}s: {:?}",
                RETRY_AFTER.len(),
                error.detail.as_deref().map(|d| req.loggable(d))
            );
            emit(
                &app2,
                JobUpdate {
                    id,
                    state: "queued",
                    retry: Some(Retry {
                        attempt: retries as u32,
                        max: RETRY_AFTER.len() as u32,
                        at: Some(now_ms() + wait * 1000),
                        reason,
                        error,
                    }),
                    ..Default::default()
                },
            );
            let jump = jump_signal(id);
            let target = if reason == "network" { host_port(&req.url) } else { None };
            tokio::select! {
                _ = tokio::time::sleep(Duration::from_secs(wait)) => {}
                // انقطع الاتصال ثم عاد: لا ننتظر بقية المدة
                _ = back_online(target, Duration::from_secs(5)) => {}
                // «ابدأ الآن» على البطاقة المنتظرة: الآن، وبلا انتظار خانة
                _ = jump.notified() => jumped = true,
                _ = canceled(&mut rx) => {
                    forget_jump(id);
                    break Ok(None);
                }
            }
            forget_jump(id);
        };
        if impersonate && matches!(result, Ok(Some(_))) {
            remember_browser(&history_url);
        }
        if let (true, Ok(Some(_)), Some(e)) = (signed_in, &result, &before_account) {
            remember_account(&history_url, e.code);
        }
        if throttled {
            app2.state::<DownloadQueue>().throttle(false, user_parallel(&app2));
        }
        let update = match result {
            Ok(Some(path)) => JobUpdate {
                id,
                state: "done",
                percent: Some(100.0),
                file: Some(path.to_string_lossy().into_owned()),
                ..Default::default()
            },
            // إن فشل شيء بعد ضغط "إلغاء" فهو نتيجة الإلغاء، لا خطأ حقيقي
            Ok(None) | Err(_) if *rx.borrow() => JobUpdate {
                id,
                state: "canceled",
                ..Default::default()
            },
            Ok(None) => JobUpdate {
                id,
                state: "canceled",
                ..Default::default()
            },
            Err(e) => JobUpdate {
                id,
                state: "error",
                error: Some(e),
                ..Default::default()
            },
        };
        release_slot(id);
        crate::settings::finish_counter(&app2, id, update.state == "done");
        // بعد خطأ (انقطاع الشبكة مثلًا) يبقى المجلد، فتكمل «أعد المحاولة» من حيث توقّف (T-56)
        if let Ok(dir) = job_dir
            && (update.state != "error" || req.private)
        {
            let _ = tokio::fs::remove_dir_all(dir).await;
        }
        release_job_dir(dir_key);
        app2.state::<Jobs>().cancels.lock_ok().remove(&id);
        let printed = take_meta(id);
        if let Some(file) = update.file.as_deref().filter(|_| req.private) {
            remember_private(file);
        }
        // السجلّ يُكتب هنا في Rust قبل إعلان الانتهاء (T-19): حين تستقبل الواجهة "done" يكون موجودًا
        if let Some(file) = update.file.as_deref().filter(|_| update.state == "done" && !req.private) {
            let now = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_millis() as u64)
                .unwrap_or(0);
            let entry = history_entry(&history_url, &history_kind, history_start, printed, Path::new(file), now);
            if let Err(e) = crate::history::add_entry(&app2, entry).await {
                log::error!("history: {e}");
            }
        }
        emit(&app2, update);
    });
    Ok(id)
}

/// إعادة المحاولة التلقائية بعد خطأ عابر (R3-F4): بعد 30 ث، ثم 2 د، ثم 10 د
pub(super) const RETRY_AFTER: [u64; 3] = [30, 120, 600];

/// أخطاء تزول وحدها غالبًا: انقطاع الاتصال، مهلة، حظر مؤقت لكثرة الطلبات، تنزيل وصل ناقصًا
pub(super) fn transient(code: &str) -> bool {
    matches!(code, "network" | "timeout" | "rateLimited" | "incomplete")
}

/// مواقع احتاجت تقمّص Chrome في هذه الجلسة (R3-F6): معاينتها وتنزيلاتها التالية تبدأ به بدل 403 أولًا
static AS_BROWSER: Mutex<Option<std::collections::HashSet<String>>> = Mutex::new(None);

pub(super) fn remember_browser(url: &str) {
    if let Some((host, _)) = host_port(url) {
        AS_BROWSER
            .lock_ok()
            .get_or_insert_with(Default::default)
            .insert(host.to_ascii_lowercase());
    }
}

pub(super) fn wants_browser(url: &str) -> bool {
    host_port(url).is_some_and(|(h, _)| AS_BROWSER.lock_ok().as_ref().is_some_and(|s| s.contains(&h.to_ascii_lowercase())))
}

/// «امسح كل بياناتي»: ما تذكّرته هذه الجلسة عن الروابط
pub(crate) fn forget_session() {
    forget_all_info();
    forget_accounts();
    *AS_BROWSER.lock_ok() = None;
}

/// أخطاء يصلحها تحديث yt-dlp غالبًا (R3-F5): الموقع تغيّر، أو صار يرفض النسخة القديمة (403)
pub(super) fn heals(code: &str) -> bool {
    matches!(code, "extractorOutdated" | "forbidden")
}

/// عدد التنزيلات معًا كما في الإعدادات الآن (يعود إليه الحد بعد التباطؤ)
fn user_parallel(app: &AppHandle) -> usize {
    app.state::<SettingsState>().0.lock_ok().parallel_downloads.into()
}

pub(super) fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// الخادم والمنفذ من رابط http(s)، لفحص عودة الاتصال
pub(super) fn host_port(url: &str) -> Option<(String, u16)> {
    let (scheme, rest) = url.split_once("://")?;
    let default = match scheme.to_ascii_lowercase().as_str() {
        "https" => 443,
        "http" => 80,
        _ => return None,
    };
    let auth = rest.split(['/', '?', '#']).next()?;
    let auth = auth.rsplit_once('@').map_or(auth, |(_, h)| h);
    let (host, port) = match auth.strip_prefix('[') {
        // IPv6: [::1]:8080
        Some(v6) => {
            let (h, after) = v6.split_once(']')?;
            (h, after.strip_prefix(':'))
        }
        None => match auth.rsplit_once(':') {
            Some((h, p)) => (h, Some(p)),
            None => (auth, None),
        },
    };
    let port = match port {
        Some(p) => p.parse().ok()?,
        None => default,
    };
    (!host.is_empty()).then(|| (host.to_string(), port))
}

/// يعود حين يصل الجهاز إلى الموقع بعد أن تعذّر الوصول إليه (R3-F4: «عند عودة الاتصال»).
/// اتصال TCP فقط كل `every`. بلا هدف، أو إن لم ينقطع أصلًا (الموقع نفسه يرفض)، لا يعود: ينتظر المؤقت
pub(super) async fn back_online(target: Option<(String, u16)>, every: Duration) {
    let Some((host, port)) = target else {
        return std::future::pending().await;
    };
    let mut was_down = false;
    loop {
        let h = host.clone();
        let up = tokio::task::spawn_blocking(move || {
            use std::net::{TcpStream, ToSocketAddrs};
            (h.as_str(), port)
                .to_socket_addrs()
                .ok()
                .and_then(|mut a| a.next())
                .is_some_and(|a| TcpStream::connect_timeout(&a, Duration::from_secs(4)).is_ok())
        })
        .await
        .unwrap_or(false);
        if up && was_down {
            return;
        }
        was_down |= !up;
        tokio::time::sleep(every).await;
    }
}

#[tauri::command]
pub fn cancel_download(jobs: State<'_, Jobs>, id: u64) {
    if let Some(tx) = jobs.cancels.lock_ok().get(&id) {
        let _ = tx.send(true);
    }
}

#[derive(Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct ProbeInfo {
    pub(super) title: String,
    pub(super) thumbnail: Option<String>,
    pub(super) duration: Option<f64>,
    pub(super) uploader: Option<String>,
    pub(super) site: Option<String>,
    /// الدقات المتوفرة (للفيديو)، من الأعلى للأقل
    pub(super) heights: Vec<u32>,
    pub(super) is_live: bool,
    /// رابط قائمة تشغيل: عناصرها (والحقول أعلاه تصف القائمة نفسها)
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) entries: Option<Vec<Entry>>,
    /// لغات الترجمة المتاحة
    pub(super) subtitles: Vec<SubLang>,
    /// رابط مباشر لنسخة صغيرة (فيديو + صوت) لمعاينة القص داخل التطبيق
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) preview_url: Option<String>,
    /// ملفات Google Drive: تُنزَّل كما هي (بلا تحويل صيغة)
    pub(super) original: bool,
    /// الحجم التقريبي لأفضل فيديو بكل دقة [الارتفاع، البايتات]، من الأعلى (U-36)
    pub(super) video_sizes: Vec<[u64; 2]>,
    /// الحجم التقريبي لأفضل صوت منفصل
    pub(super) audio_size: Option<u64>,
}

/// نسخة فيها صورة: vcodec غير "none"، أو بلا vcodec ولها ارتفاع. قائمة HLS بلا CODECS (مواقع الأخبار والبث،
/// وخادم محلي في التجربة) تعطي 360p و720p بلا vcodec، فكانت تُقرأ «بلا دقات ولا أحجام» (RDG-20)
pub(super) fn has_video(f: &Value) -> bool {
    match f["vcodec"].as_str() {
        Some(v) => v != "none",
        None => f["height"].as_u64().is_some_and(|h| h > 0),
    }
}

/// أحجام النسخ من قائمة formats: أكبر فيديو لكل ارتفاع، وأكبر صوت منفصل.
/// yt-dlp يعطي filesize أو filesize_approx، وقد لا يعطي أيًا منهما: حينها معدل البت (tbr) × المدة
pub(super) fn format_sizes(j: &Value) -> (Vec<[u64; 2]>, Option<u64>) {
    let duration = j["duration"].as_f64().filter(|d| *d > 0.0);
    let size = |f: &Value| {
        f["filesize"].as_u64().or_else(|| f["filesize_approx"].as_u64()).or_else(|| {
            let kbps = f["tbr"].as_f64().filter(|t| *t > 0.0)?;
            Some((kbps * 125.0 * duration?) as u64)
        })
    };
    let mut video: Vec<[u64; 2]> = Vec::new();
    let mut audio: Option<u64> = None;
    for f in j["formats"].as_array().map(Vec::as_slice).unwrap_or_default() {
        let Some(bytes) = size(f) else { continue };
        let has_v = has_video(f);
        let has_a = f["acodec"].as_str().is_some_and(|a| a != "none");
        if has_v {
            let Some(h) = f["height"].as_u64() else { continue };
            match video.iter_mut().find(|e| e[0] == h) {
                Some(e) => e[1] = e[1].max(bytes),
                None => video.push([h, bytes]),
            }
        } else if has_a {
            audio = Some(audio.map_or(bytes, |a| a.max(bytes)));
        }
    }
    video.sort_unstable_by(|a, b| b[0].cmp(&a[0]));
    (video, audio)
}

/// المساحة الحرة (بايت) على القرص الذي فيه المجلد، أو أقرب مجلد أب موجود (T-96)
/// غير متزامن وبمهلة: مجلد على قرص شبكة نائم كان يجمّد النافذة كلها حتى تنتهي مهلة SMB
/// والأقل منه ومن قرص مجلد العمل: yt-dlp يكتب الملف (و«جاهز للمونتاج» نسخته) هناك أولًا ثم يُنقل،
/// فقرص C: ممتلئ مع مجلد حفظ على D: كان يقول «المساحة تكفي» ثم يفشل التنزيل
#[tauri::command]
pub async fn free_space(app: AppHandle, path: String) -> Option<u64> {
    let work = super::job::jobs_root(&app).ok();
    let job = tauri::async_runtime::spawn_blocking(move || {
        let free = |p: std::path::PathBuf| {
            let mut p = p;
            while !p.exists() {
                if !p.pop() {
                    return None;
                }
            }
            disk_free(&p)
        };
        let out = free(std::path::PathBuf::from(path))?;
        Some(work.and_then(free).map_or(out, |w| w.min(out)))
    });
    tokio::time::timeout(Duration::from_secs(3), job).await.ok()?.ok()?
}

#[cfg(windows)]
pub(crate) fn disk_free(p: &std::path::Path) -> Option<u64> {
    use std::os::windows::ffi::OsStrExt;
    let wide: Vec<u16> = p.as_os_str().encode_wide().chain(std::iter::once(0)).collect();
    let mut free = 0u64;
    // SAFETY: wide ينتهي بصفر، والمؤشرات الأخرى اختيارية (null) أو تشير إلى u64 صالح
    let ok = unsafe {
        windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW(wide.as_ptr(), &mut free, std::ptr::null_mut(), std::ptr::null_mut())
    };
    (ok != 0).then_some(free)
}

#[cfg(unix)]
pub(crate) fn disk_free(p: &std::path::Path) -> Option<u64> {
    use std::os::unix::ffi::OsStrExt;
    let c = std::ffi::CString::new(p.as_os_str().as_bytes()).ok()?;
    let mut st: libc::statvfs = unsafe { std::mem::zeroed() };
    // SAFETY: c مسار منتهٍ بصفر، وst بنية مهيّأة يملؤها النظام
    if unsafe { libc::statvfs(c.as_ptr(), &mut st) } != 0 {
        return None;
    }
    #[allow(clippy::unnecessary_cast)]
    Some(st.f_bavail as u64 * st.f_frsize as u64)
}

#[derive(Serialize, Debug, PartialEq)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct SubLang {
    pub(super) code: String,
    pub(super) name: String,
    /// ترجمة تلقائية (من الكلام) لا مكتوبة
    pub(super) auto: bool,
}

/// لغات الترجمة: المكتوبة أولًا، ثم التلقائية المفيدة فقط (لغة الفيديو الأصلية + العربية والإنجليزية)
/// لأن يوتيوب يعرض ترجمة آلية لأكثر من 100 لغة.
pub fn sub_langs(j: &Value) -> Vec<SubLang> {
    let name_of = |v: &Value, code: &str| {
        v.as_array()
            .and_then(|a| a.iter().find_map(|t| t["name"].as_str()))
            .map(String::from)
            .unwrap_or_else(|| code.to_string())
    };
    let mut out: Vec<SubLang> = Vec::new();
    if let Some(m) = j["subtitles"].as_object() {
        for (code, v) in m {
            if code == "live_chat" {
                continue;
            }
            out.push(SubLang {
                code: code.clone(),
                name: name_of(v, code),
                auto: false,
            });
        }
    }
    if let Some(m) = j["automatic_captions"].as_object() {
        let lang = j["language"].as_str().unwrap_or("");
        for (code, v) in m {
            let base = code.trim_end_matches("-orig");
            let useful = code.ends_with("-orig") || code == lang || code == "ar" || code == "en";
            if useful && !out.iter().any(|s| s.code == base || s.code.split('-').next() == Some(base)) {
                out.push(SubLang {
                    code: code.clone(),
                    name: name_of(v, code),
                    auto: true,
                });
            }
        }
    }
    out
}

/// أصغر نسخة فيها صورة وصوت معًا بصيغة MP4 (تكفي للمعاينة وتُشغَّل في المتصفح مباشرة)
pub(super) fn preview_url(j: &Value) -> Option<String> {
    j["formats"]
        .as_array()?
        .iter()
        .filter(|f| {
            f["vcodec"].as_str().is_some_and(|v| v != "none" && v.starts_with("avc1"))
                && f["acodec"].as_str().is_some_and(|a| a != "none")
                && f["ext"].as_str() == Some("mp4")
                && f["protocol"].as_str() == Some("https")
        })
        .min_by_key(|f| f["height"].as_u64().unwrap_or(9999))
        .and_then(|f| f["url"].as_str())
        .map(String::from)
}

/// رابط ملف مباشر (مثل وسم <video> في صفحة عادية): yt-dlp يقرأ رؤوس HTTP فقط ولا يعرف المدة
/// وصفحة عادية فيها وسم <video> واحد (HTML5MediaEmbed): ملفها في صيغتها الوحيدة، وyt-dlp لا يعرف مدتها
/// أيضًا، فكانت لوحة القص لا تظهر لها (RDG-14)
pub(super) fn direct_file_url(j: &Value) -> Option<&str> {
    let url = if j["direct"].as_bool() == Some(true) {
        j["url"].as_str()
    } else if j["extractor_key"].as_str() == Some("HTML5MediaEmbed") {
        match j["formats"].as_array().map(Vec::as_slice) {
            Some([f]) => f["url"].as_str(),
            _ => None,
        }
    } else {
        None
    };
    url.filter(|u| u.starts_with("https://") || u.starts_with("http://"))
}

/// مدة الملف المباشر من ffprobe: خادم يدعم Range يكفيه جزء صغير من الملف.
/// مهلة قصيرة حتى لا يعلّق خادم بطيء لوحة القص (العملية تُقتل حين تنتهي المهلة).
pub(super) async fn direct_duration(tools: &Tools, url: &str, user_agent: Option<&str>) -> Option<f64> {
    let mut args = vec!["-v", "error", "-rw_timeout", "10000000"];
    if let Some(ua) = user_agent {
        args.extend(["-user_agent", ua]);
    }
    args.extend(["-show_entries", "format=duration", "-of", "default=nw=1:nk=1", url]);
    let run = tools::run_capture(&tools.ffprobe, &args);
    let (ok, out, _) = tokio::time::timeout(std::time::Duration::from_secs(15), run).await.ok()?.ok()?;
    if !ok {
        return None;
    }
    out.trim().parse::<f64>().ok().filter(|d| d.is_finite() && *d > 0.0)
}

/// قائمة سبوتيفاي: نجلب صفحة المشغّل المضمَّن بـ yt-dlp ونقرأ منها أسماء الأغاني
pub(super) async fn probe_spotify(tools: &Tools, embed: String) -> Result<ProbeInfo, AppError> {
    let mut args = tools::ytdlp_base_args(tools);
    args.extend(["--force-generic-extractor", "--dump-pages", "--skip-download", "--"].map(String::from));
    args.push(embed);
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    // yt-dlp ينتهي بخطأ "Unsupported URL" بعد طباعة الصفحة، وهذا متوقّع
    let (_, out, err) = tokio::time::timeout(Duration::from_secs(60), tools::run_ytdlp(tools, &args))
        .await
        .map_err(|_| AppError::new("timeout"))??;
    let Some(page) = playlist::page_from_dump(&out) else {
        return Err(AppError::with_detail("spotifyFailed", tail(&err, 6)));
    };
    let list = playlist::parse_spotify_page(&page)?;
    Ok(ProbeInfo {
        title: list.title,
        thumbnail: list.thumbnail,
        duration: None,
        uploader: list.owner,
        site: Some("Spotify".into()),
        heights: vec![],
        is_live: false,
        entries: Some(list.entries),
        subtitles: vec![],
        preview_url: None,
        original: false,
        video_sizes: vec![],
        audio_size: None,
    })
}

/// قراءة رابط واحدة بـ yt-dlp بحساب `s` (أو بدونه)، مع إعادة بتقمّص Chrome إن رفض الموقع
async fn read_link(app: &AppHandle, tools: &Tools, url: &str, s: &Settings, replace: bool) -> Result<(bool, String, String), AppError> {
    // نسخة الكوكيز الخاصة تُحذف حين يُسقط Cookies: يُعاد مع الوسائط ويبقى حيًّا حتى ينتهي yt-dlp،
    // وإلا حُذفت قبل أن يبدأ فعاينّا منشورًا خاصًا بلا كوكيز («يلزم تسجيل الدخول») والتنزيل نفسه يعمل
    let quick = light(url, s);
    let probe_args = |browser: bool, quick: bool| {
        let mut args = tools::ytdlp_base_args(tools);
        let cookies = cookie_args(app, s).impersonating(browser).lightly(quick);
        args.extend(cookies.iter().cloned());
        // --flat-playlist: عناصر القائمة دون فتح كل واحد منها (لا يؤثّر على رابط فيديو واحد)
        args.extend(["-J".to_string(), "--flat-playlist".to_string(), "--".to_string(), url.to_string()]);
        (args, cookies)
    };
    let browser = wants_browser(url);
    let (args, _cookies) = probe_args(browser, quick);
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let mut first = run_probe(tools, &args, replace).await?;
    if quick && let Some(code) = probe_failure(first.0, &first.1, &first.2).filter(|c| account_may_help(c)) {
        log::info!("probe: {code} from the quick client, reading in full");
        needs_full(url);
        let (args, _cookies) = probe_args(browser, false);
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        first = run_probe(tools, &args, replace).await?;
    }
    // 403 أو Cloudflare: مرة بتقمّص Chrome، ويتذكّر الموقع لتنزيله (R3-F6)
    if first.0 || browser || friendly_ytdlp_error(&first.2).code != "forbidden" || !tools::can_impersonate(tools).await {
        return Ok(first);
    }
    let (again, _cookies_again) = probe_args(true, false);
    let again: Vec<&str> = again.iter().map(String::as_str).collect();
    let second = run_probe(tools, &again, replace).await?;
    if second.0 {
        remember_browser(url);
    }
    Ok(second)
}

/// رمز فشل القراءة. قائمة خاصة تُقرأ بدون حساب «ناجحة» وفارغة: فشل أيضًا
fn probe_failure(ok: bool, out: &str, err: &str) -> Option<&'static str> {
    if !ok {
        Some(friendly_ytdlp_error(err).code)
    } else if out.contains("\"entries\": []") {
        Some("playlistEmpty")
    } else {
        None
    }
}

/// يقرأ معلومات الرابط (العنوان، الصورة، الدقات المتاحة) دون تنزيل.
/// رابط قائمة تشغيل: يعيد عناصرها في entries.
#[tauri::command]
pub async fn probe(
    app: AppHandle,
    settings: State<'_, SettingsState>,
    url: String,
    replace: Option<bool>,
    private: Option<bool>,
) -> Result<ProbeInfo, AppError> {
    let url = validate_url(&url)?;
    open_link(&app, &url, private.unwrap_or(false)).await?;
    let s = settings.0.lock_ok().clone();
    let tools = tools::resolve(&app)?;
    if let Some(embed) = playlist::spotify_embed_url(&url) {
        return probe_spotify(&tools, embed).await;
    }
    let site = url.clone();
    // الحساب المضاف عند الحاجة وحدها: القراءة بدونه أولًا
    let mut used = first_attempt(&site, &s);
    let (mut ok, mut out, mut err) = read_link(&app, &tools, &url, &used, replace.unwrap_or(false)).await?;
    if starts_without(&site, &s)
        && let Some(code) = probe_failure(ok, &out, &err).filter(|c| account_may_help(c))
        && playlist::redirected_to(&err).and_then(playlist::spotify_embed_url).is_none()
    {
        log::info!("probe: {code}, reading once with the account");
        let again = read_link(&app, &tools, &url, &s, replace.unwrap_or(false)).await?;
        match probe_failure(again.0, &again.1, &again.2) {
            None => {
                remember_account(&site, code);
                used = s;
                (ok, out, err) = again;
            }
            Some(c) if first_error_is_clearer(code, c) => {}
            Some(_) => (ok, out, err) = again,
        }
    }
    if !ok {
        if let Some(embed) = playlist::redirected_to(&err).and_then(playlist::spotify_embed_url) {
            return probe_spotify(&tools, embed).await;
        }
        return Err(friendly_ytdlp_error(&err));
    }
    let j: Value = serde_json::from_str(&out).map_err(|e| AppError::with_detail("probeParse", e.to_string()))?;
    if !used.allow_local_network && crate::guard::names_local_media(&j) {
        return Err(AppError::with_detail("localNetwork", "the page names a local address as its video"));
    }
    // التنزيل بعدها يبدأ من هنا بدل قراءة الموقع مرة ثانية (المتقمّص لا: تقمّصه من سطر الأوامر لا من المعلومات)
    if !wants_browser(&site) {
        keep_info(&site, &used, &j, &out);
    }
    if j["_type"].as_str() == Some("playlist") {
        let entries = playlist::entries_from_ytdlp(&j);
        if entries.is_empty() {
            return Err(AppError::new("playlistEmpty"));
        }
        let thumbnail = j["thumbnails"]
            .as_array()
            .and_then(|t| t.last())
            .and_then(|t| t["url"].as_str())
            .map(String::from)
            .or_else(|| entries.iter().find_map(|e| e.thumbnail.clone()));
        return Ok(ProbeInfo {
            title: j["title"].as_str().unwrap_or("Playlist").to_string(),
            thumbnail,
            duration: None,
            uploader: j["uploader"].as_str().or(j["channel"].as_str()).map(String::from),
            site: j["extractor_key"]
                .as_str()
                .map(|k| k.trim_end_matches("Tab").trim_end_matches("Set").to_string()),
            heights: vec![],
            is_live: false,
            entries: Some(entries),
            subtitles: vec![],
            preview_url: None,
            original: j["extractor_key"].as_str().is_some_and(|k| k.starts_with("GoogleDrive")),
            video_sizes: vec![],
            audio_size: None,
        });
    }
    let mut heights: Vec<u32> = j["formats"]
        .as_array()
        .map(|fs| {
            fs.iter()
                .filter(|f| has_video(f))
                .filter_map(|f| f["height"].as_u64().map(|h| h as u32))
                .collect()
        })
        .unwrap_or_default();
    heights.sort_unstable_by(|a, b| b.cmp(a));
    heights.dedup();
    let direct = direct_file_url(&j);
    let duration = match (j["duration"].as_f64(), direct) {
        (Some(d), _) => Some(d),
        (None, Some(u)) => direct_duration(&tools, u, j["http_headers"]["User-Agent"].as_str()).await,
        (None, None) => None,
    };
    Ok(ProbeInfo {
        title: j["title"].as_str().unwrap_or("Untitled").to_string(),
        thumbnail: j["thumbnail"].as_str().map(String::from),
        duration,
        uploader: j["uploader"].as_str().or(j["channel"].as_str()).map(String::from),
        site: j["extractor_key"].as_str().map(String::from),
        heights,
        is_live: j["is_live"].as_bool().unwrap_or(false),
        entries: None,
        subtitles: sub_langs(&j),
        // ملف mp4 أو webm مباشر يُعرض هو نفسه في المعاينة
        preview_url: preview_url(&j).or_else(|| {
            direct
                .filter(|u| u.starts_with("https://") && matches!(j["ext"].as_str(), Some("mp4" | "m4v" | "webm")))
                .map(String::from)
        }),
        original: j["extractor_key"].as_str().is_some_and(|k| k.starts_with("GoogleDrive")),
        video_sizes: format_sizes(&j).0,
        audio_size: format_sizes(&j).1,
    })
}

/// يحفظ الصورة المصغّرة بأعلى دقة (JPG) في مجلد الحفظ، دون تنزيل الفيديو
#[tauri::command]
pub async fn save_thumbnail(
    app: AppHandle,
    settings: State<'_, SettingsState>,
    url: String,
    private: Option<bool>,
) -> Result<String, AppError> {
    let url = validate_url(&url)?;
    open_link(&app, &url, private.unwrap_or(false)).await?;
    let s = settings.0.lock_ok().clone();
    let tools = tools::resolve(&app)?;
    let first = first_attempt(&url, &s);
    let done = thumbnail_once(&app, &first, &tools, &url).await;
    match done {
        Err(e) if starts_without(&url, &s) && account_may_help(e.code) => match thumbnail_once(&app, &s, &tools, &url).await {
            Ok(file) => {
                remember_account(&url, e.code);
                Ok(file)
            }
            Err(again) if first_error_is_clearer(e.code, again.code) => Err(e),
            Err(again) => Err(again),
        },
        done => done,
    }
}

async fn thumbnail_once(app: &AppHandle, s: &Settings, tools: &Tools, url: &str) -> Result<String, AppError> {
    static N: AtomicU64 = AtomicU64::new(0);
    let work = jobs_root(app)?.join(format!("thumb-{}", N.fetch_add(1, Ordering::Relaxed)));
    let _ = tokio::fs::remove_dir_all(&work).await;
    tokio::fs::create_dir_all(&work).await?;
    let mut a = tools::ytdlp_base_args(tools);
    let cookies = cookie_args(app, s);
    a.extend(cookies.iter().cloned());
    a.extend(single_item());
    a.extend(["--skip-download", "--write-thumbnail", "--convert-thumbnails", "jpg", "-P"].map(String::from));
    a.push(work.to_string_lossy().into_owned());
    a.extend([
        "-o".into(),
        "%(title).150B.%(ext)s".into(),
        "--windows-filenames".into(),
        "--".into(),
        url.to_string(),
    ]);
    // من المعاينة الحديثة إن وُجدت، وإن لم تنجح فمن الرابط
    let info = InfoFile::of(url, s, &work);
    let mut done = Err(AppError::new("noThumbnail"));
    if let Some(info) = &info {
        let mut quick = a.clone();
        info.replace_url(&mut quick);
        done = thumbnail_into(app, s, tools, &quick, &work).await;
    }
    // مخرج واحد لكل الحالات: مجلد العمل لا يبقى بعد مهلة أو خطأ
    if done.is_err() {
        done = thumbnail_into(app, s, tools, &a, &work).await;
    }
    let _ = tokio::fs::remove_dir_all(&work).await;
    done
}

async fn thumbnail_into(app: &AppHandle, s: &Settings, tools: &Tools, a: &[String], work: &Path) -> Result<String, AppError> {
    let args: Vec<&str> = a.iter().map(String::as_str).collect();
    let (ok, _, err) = tokio::time::timeout(Duration::from_secs(90), tools::run_ytdlp(tools, &args))
        .await
        .map_err(|_| AppError::new("timeout"))??;
    let mut jpg = None;
    let mut rd = tokio::fs::read_dir(work).await?;
    while let Some(e) = rd.next_entry().await? {
        if e.path().extension().is_some_and(|x| x == "jpg") {
            jpg = Some(e.path());
            break;
        }
    }
    let Some(jpg) = jpg else {
        return Err(if ok {
            AppError::new("noThumbnail")
        } else {
            friendly_ytdlp_error(&err)
        });
    };
    #[cfg(mobile)]
    let dir = {
        let _ = s;
        jobs_root(app)?.join("ready")
    };
    #[cfg(desktop)]
    let dir = settings::resolve_output_dir(app, s)?;
    tokio::fs::create_dir_all(&dir).await?;
    Ok(deliver(app, &jpg, &dir).await?.to_string_lossy().into_owned())
}

/// يشغّل yt-dlp للمعاينة (حد 90 ثانية). replace = معاينة شاشة التنزيل: كل معاينة جديدة
/// توقف السابقة وكل ما شغّلته (T-42)، فكتابة رابط ببطء أو تغييره لا تُراكم عمليات Python.
fn latest_probe() -> &'static watch::Sender<u64> {
    static LATEST: std::sync::OnceLock<watch::Sender<u64>> = std::sync::OnceLock::new();
    LATEST.get_or_init(|| watch::channel(0).0)
}

/// زر «إلغاء» أثناء قراءة الرابط (U-78): يوقف معاينة شاشة التنزيل الجارية كما تفعل معاينة أحدث
#[tauri::command]
pub fn cancel_probe() {
    latest_probe().send_modify(|g| *g += 1);
}

pub(super) async fn run_probe(tools: &Tools, args: &[&str], replace: bool) -> Result<(bool, String, String), AppError> {
    use tokio::io::AsyncReadExt;
    let latest = latest_probe();
    let mut mine = 0;
    if replace {
        latest.send_modify(|g| {
            *g += 1;
            mine = *g;
        });
    }
    let mut newer = latest.subscribe();

    let mut child = crate::standby::spawn(tools, args).await?;
    let read = |pipe: Option<Box<dyn tokio::io::AsyncRead + Send + Unpin>>| {
        tokio::spawn(async move {
            let mut buf = Vec::new();
            if let Some(mut p) = pipe {
                let _ = p.read_to_end(&mut buf).await;
            }
            String::from_utf8_lossy(&buf).into_owned()
        })
    };
    let out = read(child.stdout.take().map(|p| Box::new(p) as _));
    let err = read(child.stderr.take().map(|p| Box::new(p) as _));

    let status = tokio::select! {
        s = child.wait() => s?,
        // (داخل async حتى لا يبقى Ref غير القابل للإرسال بين الخيوط)
        _ = async { let _ = newer.wait_for(|g| replace && *g != mine).await; } => {
            kill_tree(&mut child).await;
            return Err(AppError::new("canceled"));
        }
        _ = tokio::time::sleep(Duration::from_secs(90)) => {
            kill_tree(&mut child).await;
            return Err(AppError::new("timeout"));
        }
    };
    Ok((status.success(), out.await.unwrap_or_default(), err.await.unwrap_or_default()))
}

#[tauri::command]
pub fn reveal_file(app: AppHandle, path: String) -> Result<(), AppError> {
    use tauri_plugin_opener::OpenerExt;
    // فقط ملفات أنتجها التطبيق: في هذه الجلسة أو في السجلّ (T-33)
    if !was_produced(&path) && !crate::history::contains_file(&app, &path) {
        return Err(AppError::with_detail("openFolder", "not a file produced by Khama"));
    }
    // الملف نُقل أو حُذف (الممنتج نقله لمجلد المشروع): نفتح مجلده إن بقي، ونقول إن الملف لم يعد فيه (R2-17)
    let p = Path::new(&path);
    if !p.exists() {
        if let Some(dir) = p.parent().filter(|d| d.is_dir()) {
            app.opener()
                .open_path(dir.to_string_lossy(), None::<&str>)
                .map_err(|e| AppError::with_detail("openFolder", e.to_string()))?;
            return Err(AppError::with_detail("fileGoneFolderOpened", path));
        }
        return Err(AppError::with_detail("fileGone", path));
    }
    app.opener()
        .reveal_item_in_dir(&path)
        .map_err(|e| AppError::with_detail("openFolder", e.to_string()))
}

/// ملف نصي فيه روابط أُفلت على التطبيق (U-51): نقرأ .txt فقط وحتى 1MB، والواجهة تستخرج الروابط
#[tauri::command]
pub fn read_links_file(path: String) -> Result<String, AppError> {
    let p = Path::new(&path);
    let is_txt = p.extension().is_some_and(|e| e.eq_ignore_ascii_case("txt"));
    let small = std::fs::metadata(p).is_ok_and(|m| m.is_file() && m.len() <= 1_048_576);
    if !is_txt || !small {
        return Err(AppError::with_detail("linksFile", "only .txt up to 1MB"));
    }
    // Notepad يحفظ «Unicode» بـ UTF-16، وملفات عربية قديمة بـ Windows-1256: نفس فك الترميز المستعمل للترجمات
    Ok(crate::srt::decode(&std::fs::read(p)?))
}

/// يفتح الملف ببرنامجه الافتراضي (U-64)، بنفس شرط reveal_file: ملفات أنتجها التطبيق فقط
#[tauri::command]
pub fn open_file(app: AppHandle, path: String) -> Result<(), AppError> {
    use tauri_plugin_opener::OpenerExt;
    if !was_produced(&path) && !crate::history::contains_file(&app, &path) {
        return Err(AppError::with_detail("openFolder", "not a file produced by Khama"));
    }
    app.opener()
        .open_path(&path, None::<&str>)
        .map_err(|e| AppError::with_detail("openFolder", e.to_string()))
}

#[tauri::command]
pub fn open_output_dir(app: AppHandle, settings: State<'_, SettingsState>) -> Result<(), AppError> {
    use tauri_plugin_opener::OpenerExt;
    let s = settings.0.lock_ok().clone();
    let dir = settings::resolve_output_dir(&app, &s)?;
    std::fs::create_dir_all(&dir)?;
    app.opener()
        .open_path(dir.to_string_lossy(), None::<&str>)
        .map_err(|e| AppError::with_detail("openFolder", e.to_string()))
}
