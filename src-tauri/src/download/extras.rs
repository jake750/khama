use super::*;

// ======================= الإضافات: ترجمة، صورة، معلومات، لقطات، تايم لاين =======================

/// ما جُلب قبل التنزيل: ملفات بجانب الفيديو + معلومات المصدر
#[derive(Default)]
pub(super) struct Sidecars {
    /// (الملف، لاحقة اسمه بعد اسم الفيديو) مثل (".../side.en.srt", ".en.srt")
    pub(super) files: Vec<(PathBuf, String)>,
    pub(super) info: Option<Value>,
}

/// يجلب الترجمة والصورة المصغّرة ومعلومات المصدر دون تنزيل الفيديو.
/// Some(فارغ) إن لم يُطلب شيء، None إن ألغى المستخدم.
pub(super) async fn fetch_sidecars(
    tools: &Tools,
    cookies: &[String],
    req: &DownloadRequest,
    from: Option<&InfoFile>,
    dir: &Path,
    cancel: &mut watch::Receiver<bool>,
) -> Result<Option<Sidecars>, AppError> {
    if req.subs.is_empty() && !req.thumbnail && !req.info_file {
        return Ok(Some(Sidecars::default()));
    }
    std::fs::create_dir_all(dir)?;
    let mut a = tools::ytdlp_base_args(tools);
    a.extend(cookies.iter().cloned());
    a.extend(["--skip-download", "--no-simulate"].map(String::from));
    a.extend(single_item());
    if !req.subs.is_empty() {
        a.extend([
            "--write-subs".into(),
            "--write-auto-subs".into(),
            "--sub-langs".into(),
            req.subs.join(","),
            "--convert-subs".into(),
            "srt".into(),
        ]);
    }
    if req.thumbnail {
        a.extend(["--write-thumbnail", "--convert-thumbnails", "jpg"].map(String::from));
    }
    a.extend([
        "--print".into(),
        "KHAMA_INFO %(.{title,uploader,channel,webpage_url,upload_date,extractor_key,duration,license,id})j".into(),
        "-P".into(),
        dir.to_string_lossy().into_owned(),
        "-o".into(),
        "side.%(ext)s".into(),
        "--".into(),
        req.url.clone(),
    ]);
    if let Some(from) = from {
        from.replace_url(&mut a);
    }
    let mut info = None;
    let outcome = run_ytdlp_streaming(tools, &a, cancel, |line| {
        if let Some(j) = line.strip_prefix("KHAMA_INFO ") {
            info = serde_json::from_str(j).ok();
        }
    })
    .await?;
    match outcome {
        RunOutcome::Canceled => return Ok(None),
        // الإضافات ليست أساسية: إن فشلت نكمل تنزيل الفيديو نفسه
        RunOutcome::Exited { success: false, stderr } => log::warn!("sidecars: {}", req.loggable(&tail(&stderr, 6))),
        RunOutcome::Exited { success: true, .. } => {}
    }
    let mut files = Vec::new();
    for e in std::fs::read_dir(dir)?.flatten() {
        let p = e.path();
        let name = e.file_name().to_string_lossy().into_owned();
        let wanted = (req.thumbnail && name.ends_with(".jpg")) || (!req.subs.is_empty() && name.ends_with(".srt"));
        if let Some(suffix) = name.strip_prefix("side").filter(|_| wanted) {
            files.push((p, suffix.to_string()));
        }
    }
    files.sort();
    Ok(Some(Sidecars {
        files,
        info: info.filter(|_| req.info_file),
    }))
}

/// "اسم.mp4" ← "اسم"
pub(super) fn stem_of(p: &Path) -> String {
    p.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default()
}

/// نص ملف معلومات المصدر (لذكر المصدر وحقوق المحتوى)
pub(super) fn info_text(info: &Value, sections: &[(f64, f64)], downloaded: &str) -> String {
    let s = |k: &str| info[k].as_str().filter(|v| !v.is_empty() && *v != "NA");
    let mut out = String::new();
    let mut line = |label: &str, v: Option<String>| {
        if let Some(v) = v {
            out.push_str(&format!("{label}: {v}\n"));
        }
    };
    line("Title", s("title").map(String::from));
    line("Source", s("webpage_url").map(String::from));
    line("Uploader", s("uploader").or(s("channel")).map(String::from));
    line(
        "Published",
        s("upload_date")
            .filter(|d| d.len() == 8 && d.bytes().all(|b| b.is_ascii_digit()))
            .map(|d| format!("{}-{}-{}", &d[..4], &d[4..6], &d[6..])),
    );
    line("Site", s("extractor_key").map(String::from));
    line("License", s("license").map(String::from));
    line("Downloaded", Some(downloaded.to_string()));
    if !sections.is_empty() {
        let parts: Vec<String> = sections.iter().map(|(a, b)| format!("{} - {}", ts(*a), ts(*b))).collect();
        line("Section", Some(parts.join(", ")));
    }
    out.push_str("\nDownloaded with Khama. Respect the rights of the content owner.\n");
    out
}

/// ينقل الملف الرئيسي ثم ما معه (ترجمة مقصوصة على المقاطع، صورة، معلومات، لقطات) بنفس الاسم
#[allow(clippy::too_many_arguments, unused_variables)]
pub(super) async fn deliver_with_extras(
    app: &AppHandle,
    tools: &Tools,
    req: &DownloadRequest,
    file: &Path,
    final_dir: &Path,
    side: &Sidecars,
    sections: &[(f64, f64)],
    work: &Path,
    cancel: &mut watch::Receiver<bool>,
) -> Result<Option<PathBuf>, AppError> {
    std::fs::create_dir_all(final_dir).map_err(|e| AppError::with_detail("outputDirCreate", e.to_string()))?;

    // لقطات ثابتة: قبل نقل الفيديو (نحتاجه في مكانه المؤقت)
    // اللقطات إضافة: فشلها لا يُفشل تنزيلًا اكتمل (كانت كل إعادة محاولة تفشل كذلك والفيديو لا يُسلَّم)
    let stills_dir = match req.stills.as_deref().filter(|_| req.kind == "video" && !req.original) {
        Some(mode) => match grab_stills(tools, file, mode, &work.join("stills"), cancel).await {
            Ok(Some(d)) => Some(d),
            Ok(None) => return Ok(None),
            Err(e) => {
                log::warn!("stills: {}", req.loggable(&format!("{e:?}")));
                None
            }
        },
        None => None,
    };

    let done = deliver(app, file, final_dir).await?;
    // الملف الأساسي سُلّم: ما بعده (ترجمة، صورة، مصدر، لقطات) تحذير لا خطأ، وإلا ظهرت المهمة فاشلة
    // بلا سجلّ و«أعد المحاولة» تنزّل الملف كله باسم «(1)» (قرص امتلأ، مجلد بلا إذن)
    if let Err(e) = deliver_side_files(app, req, &done, final_dir, side, sections, work, stills_dir).await {
        log::warn!("deliver extras: {}", req.loggable(&format!("{e:?}")));
    }
    Ok(Some(done))
}

#[allow(clippy::too_many_arguments)]
async fn deliver_side_files(
    app: &AppHandle,
    req: &DownloadRequest,
    done: &Path,
    final_dir: &Path,
    side: &Sidecars,
    sections: &[(f64, f64)],
    work: &Path,
    stills_dir: Option<PathBuf>,
) -> Result<(), AppError> {
    let stem = stem_of(done);
    let extra_dir = work.join("extras");
    std::fs::create_dir_all(&extra_dir)?;
    if let Ok(entries) = std::fs::read_dir(work.join(COMPANIONS)) {
        for e in entries.flatten() {
            if let Err(e) = deliver(app, &e.path(), final_dir).await {
                log::warn!("deliver companion: {}", req.loggable(&format!("{e:?}")));
            }
        }
    }

    for (src, suffix) in &side.files {
        let target = extra_dir.join(format!("{stem}{suffix}"));
        if suffix.ends_with(".srt") && !sections.is_empty() {
            let content = tokio::fs::read_to_string(src).await.unwrap_or_default();
            tokio::fs::write(&target, crate::srt::for_sections(&content, sections)).await?;
        } else {
            tokio::fs::copy(src, &target).await?;
        }
        if let Err(e) = deliver(app, &target, final_dir).await {
            log::warn!("deliver extra: {}", req.loggable(&format!("{e:?}")));
        }
    }
    if let Some(info) = &side.info {
        let target = extra_dir.join(format!("{stem} - source.txt"));
        tokio::fs::write(&target, info_text(info, sections, &today(req.tz_offset_min))).await?;
        if let Err(e) = deliver(app, &target, final_dir).await {
            log::warn!("deliver info: {}", req.loggable(&format!("{e:?}")));
        }
    }
    if let Some(dir) = stills_dir {
        let dest = unique_dir(final_dir, &format!("{stem} stills"));
        // النسخ (حين يكون مجلد المستخدم على قرص آخر) خارج خيوط tokio (T-23)
        let (from, to) = (dir.clone(), dest.clone());
        blocking(move || {
            if std::fs::rename(&from, &to).is_err() {
                std::fs::create_dir_all(&to)?;
                for e in std::fs::read_dir(&from)?.flatten() {
                    std::fs::copy(e.path(), to.join(e.file_name()))?;
                }
            }
            for e in std::fs::read_dir(&to)?.flatten() {
                crate::sandbox::close(&e.path());
            }
            crate::sandbox::close(&to);
            Ok(())
        })
        .await?;
        // الهاتف: المجلد كله إلى مجلد الحفظ/<الاسم> stills
        #[cfg(mobile)]
        if let Err(e) = crate::mobile::publish_any(app, dest).await {
            log::warn!("deliver stills: {}", req.loggable(&format!("{e:?}")));
        }
    }
    Ok(())
}

/// لقطات JPG من الفيديو: كل N ثانية، أو عند تغيّر المشهد
pub(super) async fn grab_stills(
    tools: &Tools,
    file: &Path,
    mode: &str,
    dir: &Path,
    cancel: &mut watch::Receiver<bool>,
) -> Result<Option<PathBuf>, AppError> {
    std::fs::create_dir_all(dir)?;
    let filters: Vec<String> = match mode {
        // أول إطار + أول إطار نظيف بعد كل انتقال تكشفه خوارزمية خامة (scenes.rs)
        "scene" => {
            let Some(found) = crate::scenes::detect_file(tools, file, None, None, crate::scenes::Params::default(), |_| {}, cancel).await?
            else {
                return Ok(None);
            };
            // دفعات: كل انتقال حدّ في التعبير، وفيلم طويل (آلاف الانتقالات) يتجاوز طول سطر الأوامر في Windows (32K)
            let frames: Vec<usize> = std::iter::once(0).chain(found.iter().map(|b| b.end)).collect();
            frames.chunks(STILLS_PER_RUN).map(select_frames).collect()
        }
        n => vec![format!("fps=1/{}", n.parse::<u32>().unwrap_or(5).clamp(1, 600))],
    };
    for (k, filter) in filters.iter().enumerate() {
        let mut cmd = tools::ffmpeg_command(tools);
        cmd.args(["-hide_banner", "-nostdin", "-y", "-protocol_whitelist", tools::LOCAL_ONLY, "-i"])
            .arg(file)
            .args(["-vf", filter, "-fps_mode", "vfr", "-q:v", "2"])
            // سطر تقدّم كل نصف ثانية: بدونه لا يكتب ffmpeg شيئًا في stdout فيقتله مؤقّت التعليق (T-93) بعد 15 دقيقة
            .args(["-progress", "pipe:1", "-nostats"])
            .args(["-start_number", &(1 + k * STILLS_PER_RUN).to_string()])
            .arg(dir.join("still_%03d.jpg"));
        match run_streaming(cmd, cancel, |_| {}).await? {
            RunOutcome::Canceled => return Ok(None),
            RunOutcome::Exited { success: true, .. } => {}
            RunOutcome::Exited { stderr, .. } => return Err(AppError::with_detail("stillsFailed", tail(&stderr, 8))),
        }
    }
    Ok(Some(dir.to_path_buf()))
}

/// إطارات تُلتقط في تشغيل واحد لـffmpeg (نحو 6 KB من التعبير)
const STILLS_PER_RUN: usize = 400;

/// select لإطارات بعينها: «select='eq(n\,0)+eq(n\,120)…'»
fn select_frames(frames: &[usize]) -> String {
    let terms: Vec<String> = frames.iter().map(|n| format!("eq(n\\,{n})")).collect();
    format!("select='{}'", terms.join("+"))
}

/// ملف تايم لاين بصيغة Final Cut Pro 7 XML (يستورده Premiere و DaVinci Resolve):
/// المقاطع متتالية على مسار واحد، بنفس ترتيبها في الفيديو الأصلي.
#[cfg(desktop)]
pub(super) async fn write_timeline(tools: &Tools, clips: &[(PathBuf, (f64, f64))]) -> Result<(), AppError> {
    let Some((first, _)) = clips.first() else { return Ok(()) };
    let f = first.to_string_lossy();
    let (_, out, _) = tools::run_capture(
        &tools.ffprobe,
        &[
            "-v",
            "error",
            "-protocol_whitelist",
            tools::LOCAL_ONLY,
            "-select_streams",
            "v:0",
            "-show_entries",
            "stream=width,height,r_frame_rate",
            "-of",
            "json",
            &f,
        ],
    )
    .await?;
    let j: Value = serde_json::from_str(&out).unwrap_or(Value::Null);
    let s = &j["streams"][0];
    let width = s["width"].as_u64().unwrap_or(1920);
    let height = s["height"].as_u64().unwrap_or(1080);
    let fps = s["r_frame_rate"].as_str().and_then(fraction).unwrap_or(30.0);
    let mut durations = Vec::new();
    for (p, (a, b)) in clips {
        let d = check_media(tools, p).await.ok().and_then(|c| c.duration).unwrap_or(b - a);
        durations.push(d);
    }
    let xml = timeline_xml(clips, &durations, fps, width, height);
    let dir = first.parent().unwrap_or(Path::new("."));
    let base = joined_name(first, clips.len());
    let name = format!("{} timeline.xml", base.rsplit_once('.').map(|(s, _)| s).unwrap_or(&base));
    std::fs::write(unique_path(dir, &name), xml)?;
    Ok(())
}

/// المقاطع ملفات منفصلة، كل منها كاملًا على التايم لاين بالترتيب (الكتابة نفسها في timeline.rs)
#[cfg(desktop)]
pub fn timeline_xml(clips: &[(PathBuf, (f64, f64))], durations: &[f64], fps: f64, width: u64, height: u64) -> String {
    use crate::timeline::{Clip, Media, Rate, xmeml};
    let rate = Rate::new(fps, false);
    let files: Vec<Media> = clips
        .iter()
        .zip(durations)
        .map(|((p, _), d)| Media {
            path: p.clone(),
            rate,
            video: Some((width, height)),
            audio: Some((2, 48_000)),
            frames: rate.frames(*d).max(1),
            tc_start: 0,
        })
        .collect();
    let mut at = 0;
    let items: Vec<Clip> = files
        .iter()
        .enumerate()
        .map(|(file, m)| {
            let c = Clip {
                file,
                src_in: 0,
                src_out: m.frames,
                at,
            };
            at += m.frames;
            c
        })
        .collect();
    xmeml(&files, &items, "Khama clips")
}

/// تنزيل مقطع واحد (أو الملف كاملًا) بـ yt-dlp إلى dir/out.
/// part = (رقم المقطع، عدد المقاطع) لحساب نسبة التقدم الكلية.
/// from = معلومات المعاينة يبدأ منها بدل الرابط (SPD)؛ تُفرَّغ إن لم تنجح، فلا يجرّبها المقطع التالي.
#[allow(clippy::too_many_arguments)]
pub(super) async fn fetch(
    app: &AppHandle,
    id: u64,
    tools: &Tools,
    cookies: &[String],
    req: &DownloadRequest,
    opts: &JobOptions,
    section: Option<(f64, f64)>,
    dir: &Path,
    part: (usize, usize),
    from: &mut Option<InfoFile>,
    cancel: &mut watch::Receiver<bool>,
) -> Result<Option<(PathBuf, PathBuf)>, AppError> {
    let out_dir = dir.join("out");
    let link_args = download_args(tools, cookies.to_vec(), req, opts, section, &out_dir, &dir.join("work"));

    let (i, n) = (part.0 as f64, part.1.max(1) as f64);
    let mut file: Option<PathBuf>;
    // مدة الفيديو كما يعرفها الموقع، لمقارنتها بالملف الناتج (R3-F2)
    let mut total: Option<f64>;
    let outcome = loop {
        (file, total) = (None, None);
        let mut last = Instant::now() - Duration::from_secs(1);
        let mut args = link_args.clone();
        if let Some(info) = from.as_ref() {
            info.replace_url(&mut args);
        }
        let outcome = run_ytdlp_streaming(tools, &args, cancel, |line| {
            if let Some(rest) = line.strip_prefix("KHAMA_DL ") {
                if let Some(p) = parse_dl_line(rest) {
                    // نحدّث الواجهة 5 مرات في الثانية كحد أقصى
                    if p.finished || last.elapsed() >= Duration::from_millis(200) {
                        last = Instant::now();
                        emit(
                            app,
                            JobUpdate {
                                id,
                                state: "downloading",
                                stage: Some(p.stage),
                                percent: p.percent.map(|v| (i * 100.0 + v) / n),
                                speed: p.speed,
                                eta: p.eta,
                                ..Default::default()
                            },
                        );
                    }
                }
            } else if let Some(us) = line.strip_prefix("out_time_us=") {
                // جزء ينزّله ffmpeg (--download-sections): وقته في الناتج من طول الجزء
                if let (Some((s, e)), Ok(us)) = (section, us.trim().parse::<f64>())
                    && e > s
                    && us >= 0.0
                    && last.elapsed() >= Duration::from_millis(200)
                {
                    last = Instant::now();
                    let v = (us / 1e6 / (e - s) * 100.0).clamp(0.0, 99.0);
                    emit(
                        app,
                        JobUpdate {
                            id,
                            state: "downloading",
                            percent: Some((i * 100.0 + v) / n),
                            ..Default::default()
                        },
                    );
                }
            } else if let Some(rest) = line.strip_prefix("KHAMA_PP ") {
                if rest.starts_with("started") && !rest.ends_with("MoveFiles") {
                    emit(
                        app,
                        JobUpdate {
                            id,
                            state: "processing",
                            ..Default::default()
                        },
                    );
                }
            } else if let Some(path) = line.strip_prefix("KHAMA_FILE ") {
                file = Some(PathBuf::from(path.trim()));
            } else if let Some(rest) = line.strip_prefix("KHAMA_META ") {
                total = meta_duration(rest).or(total);
                if let Some((title, thumbnail)) = parse_meta_line(rest) {
                    emit(
                        app,
                        JobUpdate {
                            id,
                            state: "downloading",
                            title,
                            thumbnail,
                            ..Default::default()
                        },
                    );
                }
            }
        })
        .await?;
        // معلومات المعاينة لم تعد صالحة (روابط انتهت أو رُفضت): الرابط نفسه يُقرأ من الموقع كما كان
        if let RunOutcome::Exited { success: false, stderr } = &outcome
            && from.take().is_some()
            && !*cancel.borrow()
        {
            log::warn!(
                "download {id}: preview info failed, reading the link: {}",
                req.loggable(&tail(stderr, 2))
            );
            forget_info(&req.url);
            continue;
        }
        break outcome;
    };

    match outcome {
        RunOutcome::Canceled => return Ok(None),
        RunOutcome::Exited { success: false, stderr } => return Err(friendly_ytdlp_error(&stderr)),
        RunOutcome::Exited { success: true, .. } => {}
    }
    // المسار من سطر يطبعه yt-dlp: يُقبل فقط ما داخل مجلد هذه المهمة، فسطر غريب في الناتج
    // (عنوان مثلًا) لا يجعلنا ننقل ملفًا من مكان آخر إلى مجلد الحفظ
    let inside = |f: &Path| match (std::fs::canonicalize(f), std::fs::canonicalize(&out_dir)) {
        (Ok(f), Ok(o)) => f.starts_with(o),
        // قرص لا يدعم canonicalize (قرص ذاكرة، WinFsp): مقارنة المسارين كما هما، بلا «..»
        _ => f.starts_with(&out_dir) && !f.components().any(|c| c == std::path::Component::ParentDir),
    };
    match file.filter(|f| f.is_file() && inside(f)) {
        Some(f) => {
            if !req.original
                && let Some(want) = expected_duration(total, section)
            {
                check_length(tools, &f, want, dir).await?;
            }
            // مجلد فرعي من القالب (مثل YouTube/) يُحفظ كما هو داخل مجلد الحفظ
            let sub = f
                .parent()
                .and_then(|p| p.strip_prefix(&out_dir).ok())
                .map(Path::to_path_buf)
                .unwrap_or_default();
            Ok(Some((f, sub)))
        }
        None => Err(AppError::new("noOutputFile")),
    }
}

/// أثر محاولة سابقة وصل ملفها قصيرًا: مدته (R3-F2)
const SHORT_MARK: &str = "short.txt";

/// يقارن مدة الملف بما يجب أن تكون (R3-F2). أقصر بأكثر من الهامش = خطأ incomplete، ويُحذف الملف
/// حتى لا تجده «أعد المحاولة» فتسلّمه كما هو. وإن عادت المحاولة التالية بالمدة نفسها فالمدة المعلنة
/// هي الخاطئة (بعض المواقع تعلن مدة تقريبية) لا التنزيل، فيُقبل الملف. ffprobe لا يقرأه: لا حكم
pub(super) async fn check_length(tools: &Tools, file: &Path, want: f64, dir: &Path) -> Result<(), AppError> {
    let Some(got) = check_media(tools, file).await.ok().and_then(|c| c.duration) else {
        return Ok(());
    };
    if !is_incomplete(want, got) {
        return Ok(());
    }
    // في work: يبقى بعد «أعد المحاولة» اليدوية أيضًا (claim_job_dir يُبقي work وout فقط)
    let mark = dir.join("work").join(SHORT_MARK);
    let _ = std::fs::create_dir_all(dir.join("work"));
    let before = std::fs::read_to_string(&mark).ok().and_then(|s| s.trim().parse::<f64>().ok());
    if before.is_some_and(|b| (b - got).abs() < 0.5) {
        log::warn!("download is {got:.2}s, the site says {want:.2}s, same as the previous attempt: kept");
        return Ok(());
    }
    let _ = std::fs::write(&mark, format!("{got}"));
    let _ = tokio::fs::remove_file(file).await;
    Err(AppError::with_detail(
        "incomplete",
        format!("the file is {got:.2} s long, the site says {want:.2} s"),
    ))
}

/// ما بعد التنزيل: جاهز للمونتاج، ثم إزالة الموسيقى/الصوت. dir = مجلد عمل خاص بهذا الملف.
#[allow(unused_variables, unused_mut)]
pub(super) async fn finish(
    app: &AppHandle,
    id: u64,
    tools: &Tools,
    req: &DownloadRequest,
    mut file: PathBuf,
    dir: &Path,
    cancel: &mut watch::Receiver<bool>,
) -> Result<Option<PathBuf>, AppError> {
    // جاهز للمونتاج؟
    if req.kind == "video" && req.editor_ready && !req.original {
        emit(
            app,
            JobUpdate {
                id,
                state: "processing",
                ..Default::default()
            },
        );
        let check = check_media(tools, &file).await?;
        if !(check.video_ok && check.audio_ok) {
            emit(
                app,
                JobUpdate {
                    id,
                    state: "converting",
                    percent: Some(0.0),
                    ..Default::default()
                },
            );
            // التنزيل انتهى: لا نحجز خانته أثناء انتظار دور المعالج المشترك (مثل الفصل، T-40)،
            // وإلا وقفت طابور التنزيل كله خلف تحويل طويل والشبكة فارغة
            release_slot(id);
            let Some(_heavy) = heavy_turn(cancel).await else {
                return Ok(None);
            };
            match convert_for_editing(app, id, tools, req, &file, &dir.join("conv"), &check, cancel).await? {
                Some(converted) => file = converted,
                None => return Ok(None),
            }
        }
    }

    // إزالة الموسيقى (أو الصوت البشري)؟
    if let Some(keep) = req.stems.as_deref().and_then(crate::separate::Keep::parse) {
        use crate::separate;
        let duration = check_media(tools, &file).await.ok().and_then(|c| c.duration);
        let sep_dir = dir.join("sep");
        std::fs::create_dir_all(&sep_dir)?;
        let stem = file.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
        let ext = file
            .extension()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| "mp4".into());
        let audio = separate::audio_ext(&file);
        let tag = match keep {
            separate::Keep::Voice => "no music",
            separate::Keep::Music => "music only",
            // «الاثنان» (R3-F21): فيديو بمسارين، أو ملف الحوار والموسيقى بجانبه
            separate::Keep::Both if audio => "no music",
            separate::Keep::Both => "voice + music",
        };
        let out = sep_dir.join(format!("{stem} [{tag}].{ext}"));
        // الفصل واحد في كل مرة: إن كان غيره يفصل الآن تقول البطاقة «تنتظر دور الذكاء الاصطناعي»
        // لا «جارٍ الفصل» (U-71)، ثم تتحوّل حين يأتي دورها
        let busy = SEPARATING.try_lock().is_err();
        let separating = |stage| JobUpdate {
            id,
            state: "separating",
            stage,
            ..Default::default()
        };
        emit(app, separating(busy.then_some("wait")));
        // التنزيل انتهى: نترك خانته لغيره قبل انتظار دور الفصل (T-40)
        release_slot(id);
        let _turn = tokio::select! {
            g = SEPARATING.lock() => g,
            _ = canceled(cancel) => return Ok(None),
        };
        if busy {
            emit(app, separating(None));
        }
        let Some(_heavy) = heavy_turn(cancel).await else {
            return Ok(None);
        };
        if !separate::process_file(
            app,
            id,
            tools,
            &file,
            &out,
            &separate::VOICE,
            keep,
            None,
            None,
            duration,
            &[],
            &dir.join("sepwork"),
            cancel,
        )
        .await?
        {
            return Ok(None);
        }
        if keep == separate::Keep::Both && audio {
            // يُسلَّم مع الملف (deliver_with_extras يأخذ كل ما في companions)
            let companions = dir.join(COMPANIONS);
            std::fs::create_dir_all(&companions)?;
            std::fs::rename(
                separate::music_companion(&out),
                companions.join(format!("{stem} [music only].{ext}")),
            )?;
        }
        file = out;
    }
    Ok(Some(file))
}

/// ملفات تُسلَّم بجانب الملف الأساسي بأسمائها (الموسيقى مع الحوار في «الاثنان»، R3-F21)
pub(super) const COMPANIONS: &str = "companions";

/// يشغّل عملية ملفات طويلة على خيط مخصّص بدل خيوط tokio
pub(super) async fn blocking(f: impl FnOnce() -> std::io::Result<()> + Send + 'static) -> Result<(), AppError> {
    tauri::async_runtime::spawn_blocking(f)
        .await
        .map_err(|e| AppError::with_detail("saveFailed", e.to_string()))??;
    Ok(())
}

/// النقل إلى مجلد المستخدم (وعلى الهاتف: إلى مجلد الحفظ العام)
#[cfg_attr(mobile, allow(clippy::needless_return))]
pub(super) async fn deliver(app: &AppHandle, file: &Path, final_dir: &Path) -> Result<PathBuf, AppError> {
    let done = move_into(file, final_dir).await?;
    #[cfg(mobile)]
    {
        let app = app.clone();
        let published = tauri::async_runtime::spawn_blocking(move || crate::mobile::publish(&app, &done))
            .await
            .map_err(|e| AppError::with_detail("saveFailed", e.to_string()))??;
        return Ok(PathBuf::from(published.path));
    }
    #[cfg(desktop)]
    {
        let _ = app;
        Ok(done)
    }
}

/// "اسم [00m10s - 00m20s].mp4" + 3 مقاطع ← "اسم [3 clips].mp4"
pub(super) fn joined_name(first: &Path, count: usize) -> String {
    let stem = first.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let base = match stem.rfind(" [") {
        Some(i) if stem.ends_with(']') => &stem[..i],
        _ => stem.as_str(),
    };
    let ext = first
        .extension()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "mp4".into());
    format!("{base} [{count} clips].{ext}")
}

/// سطر في قائمة concat الخاصة بـ ffmpeg (نهرب علامة ' داخل المسار)
pub(super) fn concat_line(p: &Path) -> String {
    let s = p.to_string_lossy().replace('\\', "/").replace('\'', r"'\''");
    format!("file '{s}'\n")
}

/// يدمج المقاطع بالترتيب في ملف واحد. أولًا بلا إعادة ترميز (سريع، والمقاطع من نفس المصدر)،
/// وإن فشل ذلك نعيد الترميز.
pub(super) async fn concat_files(
    tools: &Tools,
    req: &DownloadRequest,
    inputs: &[PathBuf],
    dir: &Path,
    cancel: &mut watch::Receiver<bool>,
) -> Result<Option<PathBuf>, AppError> {
    std::fs::create_dir_all(dir)?;
    let list = dir.join("list.txt");
    std::fs::write(&list, inputs.iter().map(|p| concat_line(p)).collect::<String>())?;
    let output = dir.join(joined_name(&inputs[0], inputs.len()));
    let is_wav = output.extension().is_some_and(|e| e == "wav");

    let mut last_err = String::new();
    for reencode in [false, true] {
        let mut cmd = tools::command(&tools.ffmpeg);
        cmd.args([
            "-hide_banner",
            "-nostdin",
            "-y",
            "-protocol_whitelist",
            tools::LOCAL_ONLY,
            "-f",
            "concat",
            "-safe",
            "0",
            "-i",
        ])
        .arg(&list);
        if !reencode || is_wav {
            cmd.args(["-c", "copy"]);
        } else if req.kind == "video" {
            cmd.args([
                "-c:v", "libx264", "-preset", "veryfast", "-crf", "18", "-pix_fmt", "yuv420p", "-c:a", "aac", "-b:a", "320k",
            ]);
        } else if output.extension().is_some_and(|e| e == "mp3") {
            cmd.args(["-c:a", "libmp3lame", "-q:a", "0"]);
        } else {
            cmd.args(["-c:a", "aac", "-b:a", "320k"]);
        }
        if req.kind == "video" || output.extension().is_some_and(|e| e == "m4a") {
            cmd.args(["-movflags", "+faststart"]);
        }
        // إعادة الترميز قد تطول: أسطر التقدّم تُبقي مؤقّت التعليق راضيًا
        cmd.args(["-progress", "pipe:1", "-nostats"]).arg(&output);
        match run_streaming(cmd, cancel, |_| {}).await? {
            RunOutcome::Canceled => return Ok(None),
            RunOutcome::Exited { success: true, .. } => return Ok(Some(output)),
            RunOutcome::Exited { stderr, .. } => last_err = tail(&stderr, 10),
        }
        if is_wav {
            break;
        }
    }
    Err(AppError::with_detail("joinFailed", last_err))
}
