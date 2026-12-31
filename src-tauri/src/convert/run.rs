use super::*;
use crate::errors::LockExt;

// ======================= تشغيل التحويل =======================

/// الـ JSON الذي يطبعه loudnorm في المرور الأول
pub(super) fn parse_loudnorm(stderr: &str) -> Option<String> {
    let start = stderr.rfind('{')?;
    let end = stderr[start..].find('}')? + start + 1;
    let j: Value = serde_json::from_str(&stderr[start..end]).ok()?;
    let g = |k: &str| j[k].as_str().and_then(num);
    Some(format!(
        "measured_I={:.2}:measured_TP={:.2}:measured_LRA={:.2}:measured_thresh={:.2}:offset={:.2}",
        g("input_i")?,
        g("input_tp")?,
        g("input_lra")?,
        g("input_thresh")?,
        g("target_offset")?
    ))
}

pub(super) fn output_dir_for(app: &AppHandle, o: &ConvertOptions, input: &Path) -> Result<PathBuf, AppError> {
    // الهاتف: ننهي الملف داخل التطبيق، ثم يُنقل إلى Download/Khama
    #[cfg(mobile)]
    {
        let _ = (o, input);
        return Ok(download::jobs_root(app)?.join("ready"));
    }
    #[allow(unreachable_code)]
    if let Some(d) = &o.out_dir {
        return Ok(PathBuf::from(d));
    }
    let s = app.state::<SettingsState>().0.lock_ok().clone();
    if s.convert_dest == "output" {
        settings::resolve_output_dir(app, &s)
    } else {
        Ok(input.parent().map(Path::to_path_buf).unwrap_or_default())
    }
}

/// يشغّل ffmpeg ويرسل النسبة والوقت المتبقي
#[allow(clippy::too_many_arguments)] // تُجمع في struct ضمن إعادة الهيكلة (T-11)
pub(super) async fn run_ffmpeg(
    app: &AppHandle,
    id: u64,
    tools: &Tools,
    args: &[String],
    cwd: &Path,
    duration: f64,
    state: &'static str,
    cancel: &mut watch::Receiver<bool>,
) -> Result<Option<String>, AppError> {
    // رسم فلاتر طويل (مئات الفترات المحذوفة) في ملف بمجلد العمل (graph_to_file)
    static GRAPHS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let name = format!("graph-{}.txt", GRAPHS.fetch_add(1, std::sync::atomic::Ordering::Relaxed));
    let args = graph_to_file(args, cwd, &name)?;
    let mut cmd = tools::command(&tools.ffmpeg);
    cmd.args(&args).current_dir(cwd);
    let mut last = Instant::now() - Duration::from_secs(1);
    let mut speed: Option<f64> = None;
    let outcome = run_streaming(cmd, cancel, |line| {
        if let Some(v) = line.strip_prefix("speed=") {
            speed = num(v.trim().trim_end_matches('x')).filter(|s| *s > 0.0);
        } else if let Some(us) = line.strip_prefix("out_time_us=").and_then(num)
            && duration > 0.0
            && last.elapsed() >= Duration::from_millis(250)
        {
            last = Instant::now();
            let done = (us / 1e6).max(0.0);
            emit(
                app,
                JobUpdate {
                    id,
                    state,
                    percent: Some((done / duration * 100.0).clamp(0.0, 100.0)),
                    eta: speed.map(|s| ((duration - done) / s).max(0.0)),
                    ..Default::default()
                },
            );
        }
    })
    .await?;
    match outcome {
        RunOutcome::Canceled => Ok(None),
        RunOutcome::Exited { success: true, stderr } => Ok(Some(stderr)),
        RunOutcome::Exited { stderr, .. } => Err(crate::errors::ffmpeg_error(&stderr, "encodeFailed", 14)),
    }
}

pub(super) async fn run_convert(app: &AppHandle, id: u64, req: ConvertRequest, cancel: &mut watch::Receiver<bool>) -> Converted {
    let p = preset(&req.preset).ok_or_else(|| AppError::with_param("unknownPreset", req.preset.clone(), ""))?;
    let o = &req.options;
    if req.inputs.is_empty() {
        return Err(AppError::new("badInput"));
    }
    let tools = tools::resolve(app)?;

    emit(
        app,
        JobUpdate {
            id,
            state: "analyzing",
            ..Default::default()
        },
    );
    // تحليل رابط قبل تنزيله: لا ملف محلي يُفحص (ترجمة الموقع أو الصوت وحده)
    if let Some(url) = topics_link(&req) {
        let work = download::jobs_root(app)?.join(format!("c{id}"));
        std::fs::create_dir_all(&work)?;
        let c = Ctx {
            app,
            id,
            tools: &tools,
            work: &work,
        };
        let Some(r) = run_topics_url(&c, url, o, cancel).await? else {
            return Ok(None);
        };
        let found = Found {
            markers: r.silences,
            topics: Some(r.topics),
            transcript: Some(r.source),
            levels: r.levels,
            cues: Some(r.cues),
            words: Some(r.words).filter(|w| !w.is_empty()),
        };
        return Ok(Some((PathBuf::from(url), Some(found))));
    }
    let mut infos = Vec::new();
    for i in &req.inputs {
        infos.push(probe_file(&tools, Path::new(i)).await?);
    }
    let first_path = PathBuf::from(&infos[0].path);

    // مجلد عمل مؤقت: ملفات LUT والترجمة تُنسخ إليه بأسماء بسيطة
    let work = download::jobs_root(app)?.join(format!("c{id}"));
    std::fs::create_dir_all(&work)?;
    let copy_in = |src: &Option<String>, name: &str| -> Result<(), AppError> {
        if let Some(s) = src {
            std::fs::copy(s, work.join(name)).map_err(|e| AppError::with_detail("badInput", format!("{s}: {e}")))?;
        }
        Ok(())
    };
    copy_in(&o.lut, "lut.cube")?;
    if let Some(sub) = &o.subtitles {
        // نصًّا بـ UTF-8 لا نسخًا: FFmpeg يفترض UTF-8، وملف Windows-1256 كان يُحرق رموزًا مكسورة (RC10)
        let bytes = std::fs::read(sub).map_err(|e| AppError::with_detail("badInput", format!("{sub}: {e}")))?;
        std::fs::write(work.join(format!("sub.{}", sub_ext(sub))), crate::srt::decode(&bytes))?;
    }

    // ---- الكشف: لا ملف ناتج، فقط قائمة أوقات ----
    let c = Ctx {
        app,
        id,
        tools: &tools,
        work: &work,
    };
    if p.kind == PKind::Detect {
        return run_detect(&c, &p, &infos[0], o, cancel).await;
    }
    // ---- إزالة الموسيقى / الصوت البشري ----
    if p.kind == PKind::Stems {
        return run_stems(&c, &p, &infos[0], o, cancel).await;
    }

    // ---- مكان الناتج ----
    // قبل فصل الصوت وقياس العلوّ: مجلد لا يُنشأ (قرص منزوع، بلا إذن) أو قرص ممتلئ كان يظهر بعد دقائق
    // من عمل النموذج، فتضيع كلها
    let dir = output_dir_for(app, o, &first_path)?;
    std::fs::create_dir_all(&dir).map_err(|e| AppError::with_detail("outputDirCreate", e.to_string()))?;
    let parts = PartDir::new(&dir)?;
    let voice_only = wants_voice_only(&p, o, &infos);
    check_space(&p, o, &infos, &parts.0, &work, voice_only)?;
    let stem = first_path
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "file".into());
    let stem = if infos.len() > 1 { format!("{stem} merged") } else { stem };
    let folder_out = p.kind == PKind::Sequence || !o.split_at.is_empty();
    let tail_name = if folder_out {
        format!(" {}", if p.kind == PKind::Sequence { p.suffix } else { "parts" })
    } else {
        format!(" [{}].{}", p.suffix, p.ext)
    };
    let stem = short_stem(&stem, &tail_name);
    let final_name = format!("{stem}{tail_name}");
    // رقم العملية في الاسم: أرقام المهام تبدأ من 1 كل جلسة، فمجلد أجزاء بقي من جلسة أُغلقت وسط تقسيم
    // كان يُكمل به تقسيم جديد بالرقم نفسه ويُسلَّم معه
    let temp = parts.0.join(format!(
        "{}-{id}-part{}",
        std::process::id(),
        if folder_out { String::new() } else { format!(".{}", p.ext) }
    ));
    // ترجمة المقطع (توقيتها من صفره) تُكتب الآن بجانب الجزء وتُنقل معه: كانت تُكتب بعد التسليم وفشلها
    // يُسجَّل فقط، فيصل الريل بلا ترجمة ولا خطأ
    let mut srt = TempFile(
        (!folder_out)
            .then_some(o.sidecar_srt.as_deref())
            .flatten()
            .filter(|s| !s.trim().is_empty())
            .map(|s| -> Result<PathBuf, AppError> {
                let f = temp.with_extension("srt");
                std::fs::write(&f, s).map_err(|e| crate::errors::ffmpeg_error(&e.to_string(), "outputDirCreate", 2))?;
                Ok(f)
            })
            .transpose()?,
    );

    // ---- إزالة الموسيقى قبل القص (مقاطع الريلز) ----
    // يُفصل مدى المقطع وحده [start, end] فيبدأ الصوت النظيف من صفره كالصورة المقصوصة، ثم يحلّ محلّ
    // صوت الملف: الحذف (cut) وتوحيد الصوت يمرّان عليه بأوقات القص نفسها (args.rs، replace_idx)
    let voiced;
    let o = if voice_only {
        let start = o.start.filter(|v| *v > 0.0);
        let model = separate::sep_model("voice");
        let Some(wav) = separate::separate_wav(
            app,
            id,
            &tools,
            &first_path,
            model,
            separate::Keep::Voice,
            start,
            o.end,
            infos[0].duration,
            &work,
            cancel,
        )
        .await?
        else {
            return Ok(None);
        };
        voiced = ConvertOptions {
            replace_audio: Some(wav.to_string_lossy().into_owned()),
            ..o.clone()
        };
        &voiced
    } else {
        o
    };

    let hw = if o.hw { hw_list(app, &tools).await } else { vec![] };

    // ---- توحيد الصوت: مرور أول للقياس ----
    // كل مسار يُقاس وحده حين تبقى المسارات منفصلة (R3-F12): المايك والصوت الداخلي بعلوّين مختلفين
    let mut loudnorm = Vec::new();
    // ملف بلا صوت: لا شيء يُوحَّد (كان القياس يفشل بـ «لا صوت» فيفشل تحويل الفيديو كله)
    let has_audio = o.replace_audio.is_some() || infos.iter().any(|i| !i.audio.is_empty());
    if let Some(target) = o
        .loudness
        .filter(|_| matches!(p.kind, PKind::Video | PKind::Audio) && !o.mute && has_audio)
    {
        let tracks = if keeps_all_audio(&p, o, &infos) { infos[0].audio.len() } else { 1 };
        for t in 0..tracks {
            let m = ConvertOptions {
                audio_track: (tracks > 1).then_some(t),
                ..o.clone()
            };
            match measure_loudness(&c, &m, &infos, target, cancel).await? {
                Some(l) => loudnorm.push(l),
                None => return Ok(None),
            }
        }
    }

    // ---- الناتج: مجلد مؤقت مخفي داخل مجلد الحفظ (نفس القرص)، ثم إعادة تسمية (لحظية) عند النجاح ----
    let target = if folder_out {
        let _ = std::fs::remove_dir_all(&temp);
        std::fs::create_dir_all(&temp)?;
        // مُخرجا image2 وsegment يقرآن المسار كله كقالب: «%» في الاسم («100% real.mp4») أو في
        // مجلد الحفظ يُفسَد القالب فيفشل التحويل. نضاعفه ليبقى حرفًا عاديًا
        let lit = |x: &str| x.replace('%', "%%");
        let pattern = if p.kind == PKind::Sequence {
            format!("{}_%05d.{}", lit(&stem), p.ext)
        } else {
            format!("{}_%03d.{}", lit(&stem), p.ext)
        };
        PathBuf::from(lit(&temp.to_string_lossy())).join(pattern)
    } else {
        temp.clone()
    };

    let mut plan = build_plan_tracks(&p, o, &infos, &hw, &target, &loudnorm)?;
    let no_location = app.state::<SettingsState>().0.lock_ok().strip_location;
    set_tags(&mut plan.args, &infos, no_location);
    emit(
        app,
        JobUpdate {
            id,
            state: "converting",
            percent: Some(0.0),
            ..Default::default()
        },
    );
    let mut result = run_ffmpeg(app, id, &tools, &plan.args, &work, plan.duration, "converting", cancel).await;
    // مشفّر كرت الشاشة/الهاتف أنهى بلا فيديو (يحدث مع MediaCodec على بعض الأجهزة): نعيد بالمعالج
    let used_hw = plan.args.iter().any(|a| hw.contains(a));
    // أو فشل المشفّر نفسه: جلسات NVENC محدودة (OBS يسجّل معًا)، دقة فوق حد العتاد، تعريف تغيّر
    // الفحص للمشفّر العتادي وحده: كان يُقرأ ناتج كل تحويل (صوتًا كان أو بالمعالج)
    // والتقسيم إلى أجزاء أيضًا: يُفحص أول جزء (كان فشل المشفّر فيه خطأً نهائيًا بلا إعادة)
    let retry_cpu = used_hw && p.kind == PKind::Video;
    let hw_failed = retry_cpu
        && match &result {
            Ok(Some(_)) => match first_part(&temp, folder_out) {
                Some(f) => video_packets(&tools, &f).await == 0,
                None => true,
            },
            Err(_) => !*cancel.borrow(),
            Ok(None) => false,
        };
    if hw_failed {
        log::warn!(
            "hw encoder failed or produced no video, retrying on CPU: {:?}",
            result.as_ref().err()
        );
        if folder_out {
            let _ = std::fs::remove_dir_all(&temp);
            std::fs::create_dir_all(&temp)?;
        } else {
            let _ = std::fs::remove_file(&temp);
        }
        let mut plan = build_plan_tracks(&p, o, &infos, &[], &target, &loudnorm)?;
        set_tags(&mut plan.args, &infos, no_location);
        emit(
            app,
            JobUpdate {
                id,
                state: "converting",
                percent: Some(0.0),
                ..Default::default()
            },
        );
        result = run_ffmpeg(app, id, &tools, &plan.args, &work, plan.duration, "converting", cancel).await;
    }
    let cleanup = || {
        if folder_out {
            let _ = std::fs::remove_dir_all(&temp);
        } else {
            let _ = std::fs::remove_file(&temp);
        }
    };
    match result {
        Ok(Some(_)) => {}
        Ok(None) => {
            cleanup();
            return Ok(None);
        }
        Err(e) => {
            cleanup();
            return Err(e);
        }
    }
    // مجلد الناتج يُحجز مجلدًا فارغًا لا ملفًا: إعادة تسمية مجلد فوق ملف تفشل دائمًا على Unix،
    // وفي Windows تفشل من ثاني تصدير للملف نفسه
    let dest = if folder_out {
        download::unique_dir(&dir, &final_name)
    } else if o.sidecar_srt.is_some() {
        download::unique_path_beside(&dir, &final_name, &["srt"])
    } else {
        unique_path(&dir, &final_name)
    };
    if let Err(e) = std::fs::rename(&temp, &dest) {
        let _ = if folder_out {
            std::fs::remove_dir(&dest)
        } else {
            std::fs::remove_file(&dest)
        };
        cleanup();
        return Err(AppError::with_detail("moveFailed", e.to_string()));
    }
    crate::sandbox::close(&dest);
    if let Some(srt) = srt.keep() {
        // الاسم محجوز بجانبه (unique_path_beside لا يعطي اسمًا بجانبه .srt)
        let to = dest.with_extension("srt");
        match std::fs::rename(&srt, &to) {
            Err(e) => {
                let _ = std::fs::remove_file(&srt);
                log::error!("convert {id}: srt: {e}");
            }
            // الهاتف: الترجمة تُنقل إلى مجلد الحفظ العام مع المقطع (كانت تُكتب بجانب مساره داخل التطبيق)
            Ok(()) => {
                crate::sandbox::close(&to);
                if let Err(e) = deliver(app, to).await {
                    log::error!("convert {id}: srt: {e:?}");
                }
            }
        }
    }
    Ok(Some((deliver(app, dest).await?, None)))
}

/// ملف مؤقت يُحذف إن لم يُسلَّم (إلغاء، خطأ، أي return مبكر)
struct TempFile(Option<PathBuf>);

impl TempFile {
    fn keep(&mut self) -> Option<PathBuf> {
        self.0.take()
    }
}

impl Drop for TempFile {
    fn drop(&mut self) {
        if let Some(f) = &self.0 {
            let _ = std::fs::remove_file(f);
        }
    }
}

/// أطول جذع اسم (بايت UTF-8) يبقى معه الاسم كاملًا («جذع [لاحقة].ext (12)») تحت حد 255 لاسم الملف في
/// Windows (255 وحدة UTF-16) وAndroid/Linux (255 بايت): عنوان طويل (عنوان فيديو يوتيوب، اسم موضوع) كان
/// يُفشل التسليم بعد انتهاء الترميز كله. القص على حرف كامل، بلا مسافة أو نقطة في آخره (Windows يرفضهما)
pub(super) fn short_stem(stem: &str, tail: &str) -> String {
    // « (999)» من unique_path، وهامش لـ «_%05d» في مجلد التسلسل
    let max = 255usize.saturating_sub(tail.len() + 12).max(16);
    if stem.len() <= max {
        return stem.to_string();
    }
    let mut cut = max;
    while !stem.is_char_boundary(cut) {
        cut -= 1;
    }
    stem[..cut].trim_end_matches([' ', '.', '\u{200f}', '\u{200e}']).to_string()
}

/// المساحة الحرة قبل البدء: قرص ممتلئ كان يظهر بعد الترميز كله (وفي الريلز بعد دقائق من فصل الصوت) بخطأ
/// FFmpeg «No space left». التقدير بحجم المصدر في المدى المطلوب: صيغ المونتاج أكبر من المصدر عادة، والصيغ
/// المضغوطة ربعه أو أقل، فالخطأ لا يظهر إلا حين لا يتسع الناتج يقينًا. وصوت النموذج (WAV) في مجلد العمل
fn check_space(p: &Preset, o: &ConvertOptions, infos: &[MediaInfo], out: &Path, work: &Path, voice: bool) -> Result<(), AppError> {
    let total: f64 = infos.iter().map(|i| i.duration.unwrap_or(0.0)).sum();
    let bytes: u64 = infos.iter().filter_map(|i| std::fs::metadata(&i.path).ok()).map(|m| m.len()).sum();
    if total <= 0.0 || bytes == 0 {
        return Ok(());
    }
    let span = o.end.unwrap_or(total).min(total) - o.start.unwrap_or(0.0).max(0.0);
    let share = (span / total).clamp(0.0, 1.0) * bytes as f64;
    let factor = if is_edit_preset(p.id) { 1.0 } else { 0.25 };
    const SLACK: f64 = 32e6;
    let need_out = match p.kind {
        // سلسلة PNG لا علاقة لحجمها بحجم المصدر: 4 ث من clip1 (1080p، 31 MB لـ 48 ث) = 189 MB
        // (1.9 MB للإطار، 0.91 بايت للبكسل)، والتقدير القديم 0.65 MB
        PKind::Sequence => sequence_bytes(o, infos, span),
        _ => share * factor,
    } + SLACK;
    // الصوت وحده بعد النموذج: ستيريو 44.1kHz بـ 16 بت
    let need_work = if voice { span.max(0.0) * 176_400.0 + SLACK } else { 0.0 };
    let short = |dir: &Path, need: f64| match crate::download::disk_free(dir) {
        Some(free) if (free as f64) < need => Some(format!(
            "{}: {} MB free, about {} MB needed",
            dir.display(),
            free / 1_000_000,
            (need / 1e6).ceil()
        )),
        _ => None,
    };
    // القرص نفسه للاثنين: الحاجة مجموعة
    let same = crate::download::disk_free(out) == crate::download::disk_free(work) && voice;
    let detail = if same {
        short(out, need_out + need_work)
    } else {
        short(out, need_out).or_else(|| short(work, need_work))
    };
    match detail {
        Some(d) => Err(AppError::with_detail("diskFull", d)),
        None => Ok(()),
    }
}

/// أقل حجم متوقَّع لسلسلة صور: الإطارات (المدة على السرعة × معدل الإطارات) × البكسلات بعد المقاس والاقتصاص
/// × 0.45 بايت للبكسل، نصف المقيس على تصوير حقيقي (0.91): الشاشات والخلفيات المسطحة تنضغط أكثر،
/// والخطأ «القرص ممتلئ» يظهر فقط حين لا يتسع الناتج يقينًا
pub(super) fn sequence_bytes(o: &ConvertOptions, infos: &[MediaInfo], span: f64) -> f64 {
    const BYTES_PER_PIXEL: f64 = 0.45;
    let Some(v) = infos.first().and_then(|i| i.video.as_ref()) else {
        return 0.0;
    };
    let fps = o
        .fps
        .as_deref()
        .and_then(|f| f.parse::<f64>().ok())
        .or(v.fps)
        .filter(|f| f.is_finite() && *f > 0.0)
        .unwrap_or(25.0)
        .min(120.0);
    let frames = span.max(0.0) / speed_of(o).unwrap_or(1.0) * fps;
    let (w, h) = output_dims(v.width, v.height, o, None);
    frames * w as f64 * h as f64 * BYTES_PER_PIXEL
}

/// مجلد مخفي للملفات غير المكتملة داخل مجلد الحفظ (T-52). كان الملف المؤقت يُكتب في مجلد
/// الحفظ نفسه باسم يبدأ بنقطة، والنقطة لا تُخفي شيئًا في Windows، فقد يلتقطه برنامج المونتاج
/// أو مجلد مراقَب. المجلد الفرعي لا يراه المراقِب (غير تكراري)، ويُعلَّم «مخفيًا» في Windows،
/// ويُحذف حين يفرغ. على نفس القرص لتبقى إعادة التسمية لحظية.
pub(super) struct PartDir(pub PathBuf, PathBuf);

impl PartDir {
    pub(super) fn new(dir: &Path) -> Result<Self, AppError> {
        let p = dir.join(".khama-parts");
        // علامة لكل تحويل حيّ: المجلد لا يفرغ ما دام أحدها يعمل. فصل الصوت يبقى دقائق بلا ملف فيه
        // (يكتبه في خطوته الأخيرة)، فكان تحويل خفيف بجانبه يحذف المجلد عند انتهائه فيفشل الفصل في آخره
        static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let mine = format!(".busy-{}-", std::process::id());
        let busy = p.join(format!("{mine}{n}"));
        // العلامة فور الإنشاء، وإعادة إن حذف تحويل آخر المجلد الفارغ بين الخطوتين
        let mut tries = 0;
        loop {
            std::fs::create_dir_all(&p).map_err(|e| AppError::with_detail("outputDirCreate", e.to_string()))?;
            match std::fs::write(&busy, b"") {
                Ok(()) => break,
                Err(e) if e.kind() == std::io::ErrorKind::NotFound && tries < 3 => tries += 1,
                Err(e) => return Err(AppError::with_detail("outputDirCreate", e.to_string())),
            }
        }
        crate::sandbox::open_dir(&p);
        // بقايا تحويل انقطع (إغلاق، انهيار، انقطاع كهرباء) قد تكون غيغابايتات في مجلد مخفي.
        // لا تحويل يبقى يومًا بلا كتابة (مؤقّت التعليق T-93)، فما هو أقدم من ذلك يُحذف
        if let Ok(rd) = std::fs::read_dir(&p) {
            for e in rd.flatten() {
                let old = e
                    .metadata()
                    .and_then(|m| m.modified())
                    .ok()
                    .and_then(|t| t.elapsed().ok())
                    .is_some_and(|age| age > Duration::from_secs(24 * 3600));
                // علامات هذه الجلسة حيّة مهما طال التحويل
                if old && !e.file_name().to_string_lossy().starts_with(&mine) {
                    let path = e.path();
                    let _ = if path.is_dir() {
                        std::fs::remove_dir_all(&path)
                    } else {
                        std::fs::remove_file(&path)
                    };
                }
            }
        }
        #[cfg(windows)]
        {
            use std::os::windows::ffi::OsStrExt;
            use windows_sys::Win32::Storage::FileSystem::{FILE_ATTRIBUTE_HIDDEN, SetFileAttributesW};
            let wide: Vec<u16> = p.as_os_str().encode_wide().chain(std::iter::once(0)).collect();
            // SAFETY: wide مسار منتهٍ بصفر
            unsafe { SetFileAttributesW(wide.as_ptr(), FILE_ATTRIBUTE_HIDDEN) };
        }
        Ok(Self(p, busy))
    }
}

impl Drop for PartDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.1);
        // يفشل إن لم يفرغ (تحويل آخر يعمل في نفس المجلد)، وهذا المطلوب
        let _ = std::fs::remove_dir(&self.0);
    }
}

/// على الهاتف: الناتج (ملف أو مجلد) يُنقل إلى مجلد الحفظ العام
pub(super) async fn deliver(app: &AppHandle, dest: PathBuf) -> Result<PathBuf, AppError> {
    #[cfg(mobile)]
    return crate::mobile::publish_any(app, dest).await;
    #[cfg(desktop)]
    {
        let _ = app;
        Ok(dest)
    }
}

/// ملفات اختارها المستخدم: على الهاتف تأتي كروابط content:// فننسخها داخل التطبيق أولًا
#[tauri::command]
#[cfg_attr(mobile, allow(clippy::needless_return))]
pub async fn import_files(app: AppHandle, paths: Vec<String>) -> Result<Vec<String>, AppError> {
    #[cfg(mobile)]
    {
        return tauri::async_runtime::spawn_blocking(move || {
            paths
                .iter()
                .map(|p| crate::mobile::import_file(&app, p))
                .collect::<Result<Vec<_>, _>>()
        })
        .await
        .map_err(|e| AppError::with_detail("badInput", e.to_string()))?;
    }
    #[cfg(desktop)]
    {
        let _ = app;
        Ok(paths)
    }
}

/// رابط يُحلَّل قبل تنزيله: «المواضيع» وحدها تقبله، ويذهب إلى yt-dlp لا إلى ffmpeg
pub(super) fn topics_link(r: &ConvertRequest) -> Option<&str> {
    match &r.inputs[..] {
        [u] if r.preset == "topics" && (u.starts_with("https://") || u.starts_with("http://")) => {
            download::validate_url(u).is_ok_and(|v| v == *u).then_some(u)
        }
        _ => None,
    }
}

/// المدخلات والملفات المساعدة في طلب تحويل: ملفات محلية موجودة فقط (SEC-1)، إلا رابط [`topics_link`]
pub(super) fn request_files(r: &ConvertRequest) -> Result<(), AppError> {
    let o = &r.options;
    let extra = [
        (&o.watermark, "watermark"),
        (&o.replace_audio, "audio"),
        (&o.lut, "LUT"),
        (&o.subtitles, "subtitles"),
    ];
    if topics_link(r).is_none() {
        for p in &r.inputs {
            crate::guard::local_file(p, "input")?;
        }
    }
    for (p, what) in extra.iter().filter_map(|(p, w)| p.as_deref().map(|p| (p, *w))) {
        crate::guard::local_file(p, what)?;
    }
    Ok(())
}

#[tauri::command]
pub async fn start_convert(app: AppHandle, request: ConvertRequest, id: Option<u64>) -> Result<u64, AppError> {
    queue_convert(&app, request, id)
}

/// يضع تحويلًا في الطابور ويعيد رقمه. تستدعيه الواجهة ومراقبة المجلدات.
pub fn queue_convert(app: &AppHandle, request: ConvertRequest, id: Option<u64>) -> Result<u64, AppError> {
    // مجلد الحفظ يُثبَّت عند الطلب لا عند البدء: عشرة مقاطع في الطابور ثم تبديل المشروع كانت تذهب من
    // الثاني فصاعدًا إلى مجلد المشروع الجديد (التنزيلات تأخذ نسخة الإعدادات عند الطلب أصلًا)
    #[cfg(desktop)]
    let request = {
        let mut request = request;
        if request.options.out_dir.is_none() {
            let s = app.state::<SettingsState>().0.lock_ok().clone();
            if s.convert_dest == "output" {
                request.options.out_dir = settings::resolve_output_dir(app, &s).ok().map(|d| d.to_string_lossy().into_owned());
            }
        }
        request
    };
    let jobs = app.state::<Jobs>();
    let queue = app.state::<ConvertQueue>();
    let Some(p) = preset(&request.preset) else {
        return Err(AppError::with_param("unknownPreset", request.preset.clone(), ""));
    };
    // كل مسار يصل ffmpeg ملف موجود، لا رابط ولا بروتوكول (SEC-1)
    request_files(&request)?;
    let (id, mut rx) = jobs.claim(id);
    // الخفيف في مساره ولا يأخذ من الحد المشترك مع التنزيلات (R3-F22)
    let light = is_light_for(&p, &request.options);
    let sem = queue.lane(light);
    let app2 = app.clone();
    // للسجلّ: التحويلات (ومنها المجلدات المراقَبة) تُسجَّل كالتنزيلات (U-62، U-75)
    let private = request.inputs.iter().any(|f| download::is_private(f));
    let (source, preset_id) = (request.inputs.first().cloned().unwrap_or_default(), request.preset.clone());
    tauri::async_runtime::spawn(async move {
        emit(
            &app2,
            JobUpdate {
                id,
                state: "queued",
                ..Default::default()
            },
        );
        // ننتظر دورنا في الطابور، ويمكن الإلغاء أثناء الانتظار
        let permit = tokio::select! {
            p = sem.acquire_owned() => p.ok(),
            _ = download::canceled(&mut rx) => None,
        };
        // ثم دورنا في الحدّ المشترك مع التنزيلات (T-41)، للثقيل وحده
        let heavy = match permit {
            Some(_) if light => Some(None),
            Some(_) => download::heavy_turn(&mut rx).await.map(Some),
            None => None,
        };
        let result = match (permit, heavy) {
            // panic داخل التحويل يصير خطأً على البطاقة لا بطاقة عالقة (RD7)
            (Some(_), Some(_)) => {
                let (app3, mut rx2) = (app2.clone(), rx.clone());
                tauri::async_runtime::spawn(async move { run_convert(&app3, id, request, &mut rx2).await })
                    .await
                    .unwrap_or_else(|e| {
                        log::error!("convert {id}: task panicked: {e}");
                        Err(AppError::with_detail("unknown", e.to_string()))
                    })
            }
            _ => Ok(None),
        };
        let update = match result {
            Ok(Some((path, found))) => JobUpdate {
                id,
                state: "done",
                percent: Some(100.0),
                file: found.is_none().then(|| path.to_string_lossy().into_owned()),
                transcript: found.as_ref().and_then(|f| f.transcript),
                topics: found.as_ref().and_then(|f| f.topics.clone()),
                levels: found.as_ref().and_then(|f| f.levels.clone()),
                cues: found.as_ref().and_then(|f| f.cues.clone()),
                words: found.as_ref().and_then(|f| f.words.clone()),
                markers: found.map(|f| f.markers),
                ..Default::default()
            },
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
        if let Ok(root) = download::jobs_root(&app2) {
            let _ = tokio::fs::remove_dir_all(root.join(format!("c{id}"))).await;
        }
        app2.state::<Jobs>().cancels.lock_ok().remove(&id);
        // من ملف نُزّل «خاصًّا»: ناتجه خاص مثله
        if let Some(file) = update.file.as_deref().filter(|_| private) {
            download::remember_private(file);
        }
        if let Some(file) = update.file.as_deref().filter(|_| update.state == "done" && !private) {
            let entry = convert_history_entry(
                &source,
                &preset_id,
                Path::new(file),
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map_or(0, |d| d.as_millis() as u64),
            );
            if let Err(e) = crate::history::add_entry(&app2, entry).await {
                log::error!("history: {e}");
            }
        }
        emit(&app2, update);
    });
    Ok(id)
}

/// عنصر سجلّ لتحويل مكتمل: kind = "convert"، والرابط = الملف المصدر، وmeta = رقم الـ preset
/// (الواجهة تعرض اسمه بلغة المستخدم)
pub(super) fn convert_history_entry(source: &str, preset: &str, out: &Path, now_ms: u64) -> crate::history::HistoryEntry {
    crate::history::HistoryEntry {
        id: 0,
        title: out.file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default(),
        url: source.to_string(),
        file: out.to_string_lossy().into_owned(),
        kind: "convert".into(),
        meta: preset.to_string(),
        thumbnail: None,
        date: now_ms,
        exists: true,
    }
}

type Converted = Result<Option<(PathBuf, Option<Found>)>, AppError>;

/// نتائج الكشف (بدل ملف ناتج)
pub(super) struct Found {
    pub markers: Vec<[f64; 2]>,
    pub topics: Option<Vec<Topic>>,
    pub transcript: Option<&'static str>,
    pub levels: Option<silence::SilenceLevels>,
    pub cues: Option<Vec<crate::srt::Cue>>,
    pub words: Option<Vec<super::words::Word>>,
}

impl From<Vec<[f64; 2]>> for Found {
    fn from(markers: Vec<[f64; 2]>) -> Self {
        Self {
            markers,
            topics: None,
            transcript: None,
            levels: None,
            cues: None,
            words: None,
        }
    }
}

/// ما تحتاجه مراحل التحويل كلها
pub(super) struct Ctx<'a> {
    pub app: &'a AppHandle,
    pub id: u64,
    pub tools: &'a Tools,
    pub work: &'a Path,
}

/// الكشف: لا ملف ناتج، فقط قائمة أوقات
async fn run_detect(c: &Ctx<'_>, p: &Preset, info: &MediaInfo, o: &ConvertOptions, cancel: &mut watch::Receiver<bool>) -> Converted {
    if p.id == "topics" {
        let Some(r) = run_topics(c, info, o, cancel).await? else {
            return Ok(None);
        };
        let found = Found {
            markers: r.silences,
            topics: Some(r.topics),
            transcript: Some(r.source),
            levels: r.levels,
            cues: Some(r.cues),
            words: Some(r.words).filter(|w| !w.is_empty()),
        };
        return Ok(Some((PathBuf::from(&info.path), Some(found))));
    }
    if p.id == "detect_silence" && info.audio.is_empty() {
        return Err(AppError::new("noAudioStream"));
    }
    if p.id != "detect_silence" && info.video.is_none() {
        return Err(AppError::new("noVideoStream"));
    }
    let dur = detect_span(o, info);
    if p.id == "detect_silence" {
        let Some((found, levels)) = detect_silences(c, info, o, cancel).await? else {
            return Ok(None);
        };
        let found = Found { levels, ..found.into() };
        return Ok(Some((PathBuf::from(&info.path), Some(found))));
    }
    // المشاهد: خوارزمية خامة (مدرّج ألوان HSV + عتبة متكيّفة + كشف الانتقالات التدريجية)، انظر scenes.rs
    if p.id == "detect_scenes" {
        let t0 = o.start.unwrap_or(0.0);
        let mut last = std::time::Instant::now() - std::time::Duration::from_secs(1);
        let path = PathBuf::from(&info.path);
        let found = crate::scenes::detect_file(
            c.tools,
            &path,
            o.start,
            o.end,
            crate::scenes::Params::default(),
            |t| {
                if dur > 0.0 && last.elapsed() >= std::time::Duration::from_millis(250) {
                    last = std::time::Instant::now();
                    let pct = ((t - t0) / dur * 100.0).clamp(0.0, 100.0);
                    emit(
                        c.app,
                        JobUpdate {
                            id: c.id,
                            state: "analyzing",
                            percent: Some(pct),
                            ..Default::default()
                        },
                    );
                }
            },
            cancel,
        )
        .await?;
        let Some(found) = found else { return Ok(None) };
        return Ok(Some((path, Some(found.iter().map(|b| b.marker()).collect::<Vec<_>>().into()))));
    }
    let args = detect_args(p.id, &info.path, o);
    let Some(log) = run_ffmpeg(c.app, c.id, c.tools, &args, c.work, dur, "analyzing", cancel).await? else {
        return Ok(None);
    };
    Ok(Some((PathBuf::from(&info.path), Some(parse_markers(p.id, &log).into()))))
}

/// مدة ما يُحلَّل، للنسبة: نهاية بعد آخر الملف (موضوع «حتى النهاية»، مدة مقرّبة للأعلى) كانت تُبقي النسبة
/// دون 100% حتى ينتهي التحليل فجأة
pub(super) fn detect_span(o: &ConvertOptions, info: &MediaInfo) -> f64 {
    let end = match (o.end, info.duration) {
        (Some(e), Some(d)) if d > 0.0 => e.min(d),
        (Some(e), _) => e,
        (None, d) => d.unwrap_or(0.0),
    };
    end - o.start.unwrap_or(0.0)
}

/// فترات الصمت بعتبة الملف نفسه (انظر silence.rs)، مع تقدّم «تحليل» على البطاقة
pub(super) async fn detect_silences(
    c: &Ctx<'_>,
    info: &MediaInfo,
    o: &ConvertOptions,
    cancel: &mut watch::Receiver<bool>,
) -> Result<Option<(Vec<[f64; 2]>, Option<silence::SilenceLevels>)>, AppError> {
    let t0 = o.start.unwrap_or(0.0);
    let dur = detect_span(o, info);
    let mut last = std::time::Instant::now() - std::time::Duration::from_secs(1);
    let levels = silence::levels_file(
        c.tools,
        Path::new(&info.path),
        o.start,
        o.end,
        |t| {
            if dur > 0.0 && last.elapsed() >= std::time::Duration::from_millis(250) {
                last = std::time::Instant::now();
                emit(
                    c.app,
                    JobUpdate {
                        id: c.id,
                        state: "analyzing",
                        percent: Some(((t - t0) / dur * 100.0).clamp(0.0, 100.0)),
                        ..Default::default()
                    },
                );
            }
        },
        cancel,
    )
    .await?;
    Ok(levels.map(|lv| {
        (
            silence::find_silences(&lv, o.silence_db, o.silence_min).0,
            silence::levels_summary(&lv, o.silence_db),
        )
    }))
}

/// إزالة الموسيقى أو الصوت البشري بالنموذج
async fn run_stems(c: &Ctx<'_>, p: &Preset, info: &MediaInfo, o: &ConvertOptions, cancel: &mut watch::Receiver<bool>) -> Converted {
    if p.id == "denoise_voice" {
        return super::denoise::run_denoise(c, p, info, o, cancel).await;
    }
    let first_path = PathBuf::from(&info.path);
    if info.audio.is_empty() {
        return Err(AppError::new("noAudioStream"));
    }
    let src_ext = first_path.extension().and_then(|e| e.to_str()).unwrap_or("").to_lowercase();
    let trimmed = o.start.is_some_and(|v| v > 0.0) || o.end.is_some();
    let ext = if info.video.is_some() {
        // مقطع من WebM يُعاد ترميز صورته بـ H.264 (final_args)، وWebM لا يقبله: كان يفشل بعد الفصل كله
        if matches!(src_ext.as_str(), "mp4" | "mov" | "mkv") || (src_ext == "webm" && !trimmed) {
            src_ext.as_str()
        } else {
            "mp4"
        }
    } else {
        "wav"
    };
    // الصوت الأساسي وحده (KARA_2)، وإلا إزالة الموسيقى (Voc_FT)
    let model = separate::sep_model(if p.id == "stem_lead" { "lead" } else { "voice" });
    let keep = match p.id {
        "stem_music" => separate::Keep::Music,
        "stem_both" => separate::Keep::Both,
        _ => separate::Keep::Voice,
    };
    // «الاثنان» لملف صوتي (R3-F21): ملفان بجانب بعضهما، الحوار والموسيقى. والفيديو: ملف واحد بمسارين
    let two_files = keep == separate::Keep::Both && info.video.is_none();
    let dir = output_dir_for(c.app, o, &first_path)?;
    std::fs::create_dir_all(&dir).map_err(|e| AppError::with_detail("outputDirCreate", e.to_string()))?;
    let stem = first_path
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "file".into());
    let parts = PartDir::new(&dir)?;
    let temp = parts.0.join(format!("{}-part.{ext}", c.id));
    let suffix = if two_files { "no music" } else { p.suffix };
    let stem = short_stem(&stem, &format!(" [{}].{ext}", if two_files { "music only" } else { suffix }));
    let start = o.start.filter(|v| *v > 0.0);
    let no_location = c.app.state::<SettingsState>().0.lock_ok().strip_location;
    let metadata = tag_args(std::slice::from_ref(info), no_location, &temp);
    let ok = separate::process_file(
        c.app,
        c.id,
        c.tools,
        &first_path,
        &temp,
        model,
        keep,
        start,
        o.end,
        info.duration,
        &metadata,
        c.work,
        cancel,
    )
    .await;
    let music_temp = separate::music_companion(&temp);
    match ok {
        Ok(true) => {}
        Ok(false) => {
            let _ = std::fs::remove_file(&temp);
            let _ = std::fs::remove_file(&music_temp);
            return Ok(None);
        }
        Err(e) => {
            let _ = std::fs::remove_file(&temp);
            let _ = std::fs::remove_file(&music_temp);
            return Err(e);
        }
    }
    let dest = unique_path(&dir, &format!("{stem} [{suffix}].{ext}"));
    // الجزء (وموسيقاه) يُحذف أيضًا: كان يبقى في المجلد المخفي يومًا بحجم الفيديو كله
    std::fs::rename(&temp, &dest).map_err(|e| {
        let _ = std::fs::remove_file(&dest);
        let _ = std::fs::remove_file(&temp);
        let _ = std::fs::remove_file(&music_temp);
        AppError::with_detail("moveFailed", e.to_string())
    })?;
    crate::sandbox::close(&dest);
    if two_files {
        let music = unique_path(&dir, &format!("{stem} [music only].{ext}"));
        // ملف الصوت سُلِّم فعلًا: فشل نقل ملف الموسيقى لا يجعل المهمة «فشلت» (إعادتها كانت تصنع نسخًا «(1)»)
        // ولا يترك حجز الاسم الفارغ
        if let Err(e) = std::fs::rename(&music_temp, &music) {
            log::warn!("convert {}: music file: {e}", c.id);
            let _ = std::fs::remove_file(&music);
            let _ = std::fs::remove_file(&music_temp);
        } else {
            crate::sandbox::close(&music);
            if let Err(e) = deliver(c.app, music).await {
                log::warn!("convert {}: music file: {e:?}", c.id);
            }
        }
    }
    Ok(Some((deliver(c.app, dest).await?, None)))
}

/// توحيد الصوت: مرور أول يقيس الملف ويعيد مرشّح loudnorm بالقياسات (None إن أُلغي)
async fn measure_loudness(
    c: &Ctx<'_>,
    o: &ConvertOptions,
    infos: &[MediaInfo],
    target: f64,
    cancel: &mut watch::Receiver<bool>,
) -> Result<Option<String>, AppError> {
    let base = format!("loudnorm=I={target:.1}:TP=-1.5:LRA=11");
    let mut measure = ConvertOptions {
        split_at: vec![],
        ..o.clone()
    };
    measure.subtitles = None;
    measure.timecode = false;
    let probe_plan = build_plan(
        &preset("wav").unwrap(),
        &measure,
        infos,
        &[],
        Path::new("-"),
        Some(&format!("{base}:print_format=json")),
    )?;
    let mut args = probe_plan.args;
    // نستبدل الناتج بـ "لا شيء": نريد القياس فقط
    args.pop();
    args.extend(["-f", "null", "-"].iter().map(|s| s.to_string()));
    emit(
        c.app,
        JobUpdate {
            id: c.id,
            state: "analyzing",
            percent: Some(0.0),
            ..Default::default()
        },
    );
    let Some(log) = run_ffmpeg(c.app, c.id, c.tools, &args, c.work, probe_plan.duration, "analyzing", cancel).await? else {
        return Ok(None);
    };
    // مسار صامت تمامًا (مسار OBS غير مستعمل): القياس «‎-inf‎» لا رقم، ولا شيء يُرفع فيه. يمرّ كما هو
    // بدل أن يُفشل التحويل كله
    if parse_loudnorm(&log).is_none() && log.contains("\"input_i\" : \"-inf\"") {
        return Ok(Some("anull".into()));
    }
    let measured = parse_loudnorm(&log).ok_or_else(|| AppError::with_detail("loudnessFailed", tail(&log, 10)))?;
    Ok(Some(format!("{base}:{measured}:linear=true")))
}

/// الملف الذي يُفحص بعد مشفّر العتاد: الناتج نفسه، أو أول جزء (بالاسم) في مجلد الأجزاء
fn first_part(temp: &Path, folder: bool) -> Option<PathBuf> {
    if !folder {
        return Some(temp.to_path_buf());
    }
    let mut files: Vec<PathBuf> = std::fs::read_dir(temp)
        .ok()?
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_file())
        .collect();
    files.sort();
    files.into_iter().next()
}

#[cfg(test)]
mod run_tests {
    use super::*;

    #[test]
    fn long_names_fit_the_file_name_limit() {
        let tail = " [reel].mp4";
        assert_eq!(short_stem("محاضرة", tail), "محاضرة");
        let long = "عنوان طويل جدًا ".repeat(30);
        let s = short_stem(&long, tail);
        assert!(s.len() + tail.len() + " (999)".len() <= 255, "{}", s.len());
        assert!(long.starts_with(&s) && !s.ends_with(' '));
    }

    /// EX-39: سلسلة PNG تُقدَّر من الإطارات والمقاس، لا من حجم المصدر
    #[test]
    fn png_sequence_estimate_follows_frames_and_size() {
        let mut info = MediaInfo {
            path: "a.mp4".into(),
            name: "a.mp4".into(),
            size: 1,
            duration: Some(48.0),
            container: "mov,mp4".into(),
            bitrate: None,
            video: Some(VideoInfo {
                codec: "h264".into(),
                profile: None,
                width: 1920,
                height: 1080,
                fps: Some(25.0),
                vfr: false,
                pix_fmt: "yuv420p".into(),
                bit_depth: 8,
                hdr: false,
                interlaced: false,
                start: 0.0,
            }),
            audio: vec![],
            subtitles: 0,
            thumbnail: None,
            issues: vec![],
            location: vec![],
            created: None,
        };
        let o = ConvertOptions::default();
        // 4 ث من clip1 = 100 إطار، 189 MB مقيسة: التقدير دونها (لا خطأ إلا يقينًا) وأكثر من نصفها بقليل
        let est = sequence_bytes(&o, std::slice::from_ref(&info), 4.0);
        assert!(est < 189e6 && est > 85e6, "{est}");
        // 720p ربع… أقل من نصف البكسلات، و«2x» نصف الإطارات، و30 إطارًا بدل 25
        let small = ConvertOptions {
            size: Some(720),
            ..Default::default()
        };
        assert!((sequence_bytes(&small, std::slice::from_ref(&info), 4.0) / est - 1280.0 * 720.0 / (1920.0 * 1080.0)).abs() < 1e-6);
        let fast = ConvertOptions {
            speed: Some(2.0),
            ..Default::default()
        };
        assert!((sequence_bytes(&fast, std::slice::from_ref(&info), 4.0) / est - 0.5).abs() < 1e-6);
        let thirty = ConvertOptions {
            fps: Some("30".into()),
            ..Default::default()
        };
        assert!((sequence_bytes(&thirty, std::slice::from_ref(&info), 4.0) / est - 1.2).abs() < 1e-6);
        info.video = None;
        assert_eq!(sequence_bytes(&o, &[info], 4.0), 0.0);
    }

    #[test]
    fn detection_span_stops_at_the_file_end() {
        let info = MediaInfo {
            path: "a.mp4".into(),
            name: "a.mp4".into(),
            size: 1,
            duration: Some(48.0),
            container: "mov,mp4".into(),
            bitrate: None,
            video: None,
            audio: vec![],
            subtitles: 0,
            thumbnail: None,
            issues: vec![],
            location: vec![],
            created: None,
        };
        let o = |s: Option<f64>, e: Option<f64>| ConvertOptions {
            start: s,
            end: e,
            ..Default::default()
        };
        assert_eq!(detect_span(&o(Some(40.0), Some(60.0)), &info), 8.0);
        assert_eq!(detect_span(&o(Some(10.0), Some(20.0)), &info), 10.0);
        assert_eq!(detect_span(&o(None, None), &info), 48.0);
    }
}
