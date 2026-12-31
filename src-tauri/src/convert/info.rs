use super::*;

// ======================= معلومات الملف =======================

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct VideoInfo {
    pub codec: String,
    pub profile: Option<String>,
    /// المقاس كما يُعرض (بعد تطبيق دوران الجوال)
    pub width: u32,
    pub height: u32,
    pub fps: Option<f64>,
    pub vfr: bool,
    pub pix_fmt: String,
    pub bit_depth: u32,
    pub hdr: bool,
    pub interlaced: bool,
    /// وقت أول إطار من بداية الملف (ث، بعد طرح start_time الحاوية): شبكة الإطارات التي تُقص عليها
    /// المقاطع، فتبدأ الصورة والصوت من اللحظة نفسها. داخلي (لا يصل للواجهة)
    #[serde(skip)]
    #[cfg_attr(test, ts(skip))]
    pub start: f64,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct AudioInfo {
    pub codec: String,
    pub channels: u32,
    pub sample_rate: u32,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct MediaInfo {
    pub path: String,
    pub name: String,
    pub size: u64,
    pub duration: Option<f64>,
    pub container: String,
    /// بت/ثانية
    pub bitrate: Option<f64>,
    pub video: Option<VideoInfo>,
    pub audio: Vec<AudioInfo>,
    pub subtitles: u32,
    /// صورة مصغّرة data:image/jpeg;base64,...
    pub thumbnail: Option<String>,
    /// ملاحظات للمونتير: vfr | hdr | interlaced | tenBit | heavyCodec | noAudio | resolveFreeAudio
    pub issues: Vec<&'static str>,
    /// أسماء وسوم موقع التصوير في الملف (location_keys)، لحذفها من الناتج
    #[serde(skip)]
    #[cfg_attr(test, ts(skip))]
    pub location: Vec<String>,
    /// تاريخ التصوير كما في الملف (creation_time)، لينتقل إلى الناتج
    #[serde(skip)]
    #[cfg_attr(test, ts(skip))]
    pub created: Option<String>,
}

/// وسوم مكان التصوير كما يسمّيها ffprobe: ‎`location`‎ و‎`location-eng`‎ (أندرويد)،
/// ‎`com.apple.quicktime.location.ISO6709`‎ وأخواتها (آيفون)، وأي وسم فيه GPS. للملف ولمساراته
fn location_keys(j: &Value) -> Vec<String> {
    let of = |v: &Value| {
        v["tags"]
            .as_object()
            .into_iter()
            .flatten()
            .map(|(k, _)| k.clone())
            .collect::<Vec<_>>()
    };
    let mut keys = of(&j["format"]);
    keys.extend(j["streams"].as_array().into_iter().flatten().flat_map(of));
    keys.retain(|k| {
        let l = k.to_lowercase();
        // «=» يفصل الاسم عن القيمة في ‎-metadata‎
        !l.contains('=') && (l.contains("location") || l.contains("gps") || l.contains("xyz") || l.contains("geotag"))
    });
    keys.sort();
    keys.dedup();
    keys
}

/// يضيف قبل ملف الناتج (آخر وسيط) ما يمحو وسوم الموقع. ffmpeg ينسخ وسوم المدخل الأول كلها إلى الناتج،
/// فكان فيديو مصوَّر في البيت يحمل إحداثياته بعد التحويل إلى MP4 وMOV
pub fn set_tags(args: &mut Vec<String>, infos: &[MediaInfo], no_location: bool) {
    let Some(out) = args.pop() else { return };
    args.extend(tag_args(infos, no_location, Path::new(&out)));
    args.push(out);
}

/// وسوم الناتج: بلا موقع (إن طُلب)، وبتاريخ تصوير المدخل الأول. ffmpeg ينسخ كل الوسوم إلا التاريخ،
/// والمونتير يرتّب المقاطع به. لملفات الفيديو وحدها: في MP3 مثلًا يصير وسمًا غريبًا
pub fn tag_args(infos: &[MediaInfo], no_location: bool, out: &Path) -> Vec<String> {
    let mut a = if no_location { location_args(infos) } else { Vec::new() };
    let video = out
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| matches!(e, "mp4" | "mov" | "mkv"));
    if let Some(date) = infos.first().and_then(|i| i.created.as_ref()).filter(|_| video) {
        a.extend(["-metadata".into(), format!("creation_time={date}")]);
    }
    a
}

/// ‎`-metadata <key>=`‎ (للملف ولمساراته) لكل وسم موقع في المدخلات. قيمة فارغة = احذف الوسم
fn location_args(infos: &[MediaInfo]) -> Vec<String> {
    let mut keys: Vec<&String> = infos.iter().flat_map(|i| &i.location).collect();
    keys.sort();
    keys.dedup();
    keys.into_iter()
        .flat_map(|k| ["-metadata".into(), format!("{k}="), "-metadata:s".into(), format!("{k}=")])
        .collect()
}

pub(super) fn rotation_of(s: &Value) -> i64 {
    let from_side = s["side_data_list"].as_array().and_then(|l| {
        l.iter()
            .find_map(|d| d["rotation"].as_f64().or_else(|| d["rotation"].as_str().and_then(num)))
    });
    let from_tag = s["tags"]["rotate"].as_str().and_then(num);
    (from_side.or(from_tag).unwrap_or(0.0).round() as i64).rem_euclid(360)
}

/// يقرأ JSON من ffprobe ويحوّله لمعلومات مفهومة
pub fn parse_probe(path: &Path, size: u64, j: &Value) -> MediaInfo {
    let streams = j["streams"].as_array().cloned().unwrap_or_default();
    let mut video = None;
    let mut audio = Vec::new();
    let mut subtitles = 0;
    for s in &streams {
        match s["codec_type"].as_str() {
            // صورة الغلاف داخل ملف صوتي ليست فيديو
            Some("video") if video.is_none() && s["disposition"]["attached_pic"].as_i64() != Some(1) => {
                let pix = s["pix_fmt"].as_str().unwrap_or("").to_string();
                let r = s["r_frame_rate"].as_str().and_then(fraction);
                let avg = s["avg_frame_rate"].as_str().and_then(fraction);
                let vfr = match (r, avg) {
                    (Some(r), Some(avg)) if r > 0.0 && avg > 0.0 => ((r - avg) / r).abs() > 0.02,
                    _ => false,
                };
                let fps = avg.filter(|v| *v > 0.0 && *v < 1000.0).or(r.filter(|v| *v > 0.0 && *v < 1000.0));
                let bit_depth = s["bits_per_raw_sample"]
                    .as_str()
                    .and_then(|b| b.parse().ok())
                    .unwrap_or(if pix.contains("10") {
                        10
                    } else if pix.contains("12") {
                        12
                    } else {
                        8
                    });
                let transfer = s["color_transfer"].as_str().unwrap_or("");
                let field = s["field_order"].as_str().unwrap_or("progressive");
                let (mut w, mut h) = (s["width"].as_u64().unwrap_or(0) as u32, s["height"].as_u64().unwrap_or(0) as u32);
                if matches!(rotation_of(s), 90 | 270) {
                    std::mem::swap(&mut w, &mut h);
                }
                video = Some(VideoInfo {
                    codec: s["codec_name"].as_str().unwrap_or("?").to_string(),
                    profile: s["profile"].as_str().map(String::from),
                    width: w,
                    height: h,
                    fps,
                    vfr,
                    pix_fmt: pix,
                    bit_depth,
                    hdr: matches!(transfer, "smpte2084" | "arib-std-b67"),
                    interlaced: !matches!(field, "progressive" | "unknown" | ""),
                    start: {
                        let t = |v: &Value| v.as_str().and_then(num).filter(|t| t.is_finite());
                        (t(&s["start_time"]).unwrap_or(0.0) - t(&j["format"]["start_time"]).unwrap_or(0.0)).max(0.0)
                    },
                });
            }
            Some("audio") => audio.push(AudioInfo {
                codec: s["codec_name"].as_str().unwrap_or("?").to_string(),
                channels: s["channels"].as_u64().unwrap_or(0) as u32,
                sample_rate: s["sample_rate"].as_str().and_then(|v| v.parse().ok()).unwrap_or(0),
            }),
            Some("subtitle") => subtitles += 1,
            _ => {}
        }
    }

    let mut issues = Vec::new();
    if let Some(v) = &video {
        if v.vfr {
            issues.push("vfr");
        }
        if v.hdr {
            issues.push("hdr");
        }
        if v.interlaced {
            issues.push("interlaced");
        }
        if v.bit_depth > 8 && !v.hdr && !v.codec.starts_with("prores") && v.codec != "dnxhd" {
            issues.push("tenBit");
        }
        if matches!(v.codec.as_str(), "hevc" | "av1" | "vp9" | "vp8") {
            issues.push("heavyCodec");
        }
        if audio.is_empty() {
            issues.push("noAudio");
        }
    }
    // DaVinci Resolve المجاني على Linux لا يفك AAC (ولا H.264)
    if audio.iter().any(|a| a.codec == "aac") && cfg!(target_os = "linux") {
        issues.push("resolveFreeAudio");
    }
    // تركيبات لا تقرؤها برامج المونتاج غالبًا (U-89)
    let format = j["format"]["format_name"].as_str().unwrap_or("");
    let ext = path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    issues.extend(editor_issues(format, &ext, audio.iter().map(|a| a.codec.as_str())));

    MediaInfo {
        path: path.to_string_lossy().into_owned(),
        name: path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(),
        size,
        duration: j["format"]["duration"].as_str().and_then(num).or_else(|| stream_duration(&streams)),
        container: j["format"]["format_name"].as_str().unwrap_or("").to_string(),
        bitrate: j["format"]["bit_rate"].as_str().and_then(num),
        video,
        audio,
        subtitles,
        thumbnail: None,
        issues,
        location: location_keys(j),
        // 1904 و1970 = لم يُكتب تاريخ أصلًا
        created: j["format"]["tags"]["creation_time"]
            .as_str()
            // وسم مكرر في الملف يصل «أ;ب»، وffmpeg لا يفهم إلا تاريخًا واحدًا
            .and_then(|d| d.split(';').next())
            .filter(|d| !d.is_empty() && !d.starts_with("1904") && !d.starts_with("1970"))
            .map(String::from),
    }
}

/// "00:01:23.456000000" (وسم DURATION في Matroska) أو "83.456" ← ثوانٍ
fn clock_secs(s: &str) -> Option<f64> {
    s.split(':').try_fold(0.0, |acc, p| num(p).map(|v| acc * 60.0 + v))
}

/// مدة الملف من مساراته حين لا تذكرها الحاوية: أطول مسار بمدته أو بوسم DURATION (Matroska) (RDG-2)
fn stream_duration(streams: &[Value]) -> Option<f64> {
    streams
        .iter()
        .filter_map(|s| {
            s["duration"]
                .as_str()
                .and_then(num)
                .or_else(|| s["tags"]["DURATION"].as_str().and_then(clock_secs))
        })
        .filter(|d| *d > 0.0)
        .reduce(f64::max)
}

/// آخر لحظة في الملف من حزمه نفسها (`pts_time,duration_time` لكل حزمة)، من بداية الملف
pub(crate) fn packets_end(csv: &str, start: f64) -> Option<f64> {
    csv.lines()
        .filter_map(|l| {
            let mut it = l.split(',');
            let pts = num(it.next()?)?;
            Some(pts + it.next().and_then(num).unwrap_or(0.0))
        })
        .reduce(f64::max)
        .map(|end| end - start)
        .filter(|d| *d > 0.0)
}

/// المدة الحقيقية بقراءة الحزم كلها (بلا فك ترميز). لملفات لا تذكر مدتها (WebM من المتصفح أو من
/// تسجيل الشاشة) أو تقدّرها من معدل البت (AAC خام، MP3 بلا ترويسة Xing): كانت المدة فارغة أو خاطئة
/// بدقيقة في الساعة، فيخطئ القص وشريط التقدّم (RDG-2، RDG-3)
async fn exact_duration(tools: &Tools, path: &Path, start: f64) -> Option<f64> {
    let p = path.to_string_lossy();
    let args = [
        "-v",
        "error",
        "-protocol_whitelist",
        tools::LOCAL_ONLY,
        "-show_entries",
        "packet=pts_time,duration_time",
        "-of",
        "csv=p=0",
        &p,
    ];
    let run = tools::run_capture(&tools.ffprobe, &args);
    // قرص شبكي أو ملف ضخم: المدة التقريبية (أو لا مدة) خير من انتظار بلا حد
    let (ok, out, _) = tokio::time::timeout(Duration::from_secs(60), run).await.ok()?.ok()?;
    ok.then(|| packets_end(&out, start)).flatten()
}

/// RDG-17: MP4 أو MOV لم يكتمل نسخه أو تسجيله (لا «moov» في آخره) كان «قد يكون تالفًا أو ليس ملف وسائط»؛
/// fileCorrupt يقول إنه ناقص وربما ما زال يُنسخ. وإلا badInput كما كان
pub(crate) fn unreadable(stderr: &str) -> AppError {
    let code = if stderr.to_lowercase().contains("moov atom not found") {
        "fileCorrupt"
    } else {
        "badInput"
    };
    AppError::with_detail(code, tail(stderr, 6))
}

/// آخر الملفات المقروءة (SPD): الملف نفسه كان يُفحص بـ ffprobe عند إضافته، ومع كل إطار معاينة، وكل تقدير حجم،
/// ومرة رابعة عند التحويل. الحجم والتاريخ في المفتاح، فملف تغيّر يُقرأ من جديد
type Read = (PathBuf, u64, std::time::SystemTime, MediaInfo);
static READ: std::sync::Mutex<Vec<Read>> = std::sync::Mutex::new(Vec::new());
const READ_MAX: usize = 32;

pub(super) async fn probe_file(tools: &Tools, path: &Path) -> Result<MediaInfo, AppError> {
    use crate::errors::LockExt;
    let meta = tokio::fs::metadata(path)
        .await
        .map_err(|e| AppError::with_detail("badInput", e.to_string()))?;
    let Ok(at) = meta.modified() else {
        return probe_uncached(tools, path, &meta).await;
    };
    let hit = READ
        .lock_ok()
        .iter()
        .find(|(p, len, t, _)| p == path && *len == meta.len() && *t == at)
        .map(|r| r.3.clone());
    if let Some(info) = hit {
        return Ok(info);
    }
    let info = probe_uncached(tools, path, &meta).await?;
    let mut read = READ.lock_ok();
    read.retain(|(p, ..)| p != path);
    if read.len() >= READ_MAX {
        read.remove(0);
    }
    read.push((path.to_path_buf(), meta.len(), at, info.clone()));
    Ok(info)
}

async fn probe_uncached(tools: &Tools, path: &Path, meta: &std::fs::Metadata) -> Result<MediaInfo, AppError> {
    let p = path.to_string_lossy();
    // warning لا error: تحذير «Estimating duration from bitrate» هو ما يكشف المدة التقديرية
    let (ok, out, err) = tools::run_capture(
        &tools.ffprobe,
        &[
            "-v",
            "warning",
            "-protocol_whitelist",
            tools::LOCAL_ONLY,
            "-show_format",
            "-show_streams",
            "-of",
            "json",
            &p,
        ],
    )
    .await?;
    if !ok {
        return Err(unreadable(&err));
    }
    let j: Value = serde_json::from_str(&out).unwrap_or(Value::Null);
    let mut info = parse_probe(path, meta.len(), &j);
    if info.video.is_none() && info.audio.is_empty() {
        return Err(AppError::new("badInput"));
    }
    if info.duration.is_none() || err.contains("Estimating duration from bitrate") {
        let start = j["format"]["start_time"].as_str().and_then(num).unwrap_or(0.0);
        if let Some(d) = exact_duration(tools, path, start).await {
            info.duration = Some(d);
        }
    }
    Ok(info)
}

/// صورة مصغّرة من منتصف الفيديو تقريبًا
pub(super) async fn thumbnail(tools: &Tools, path: &Path, duration: Option<f64>) -> Option<String> {
    let at = duration.map(|d| (d * 0.1).min(30.0)).unwrap_or(0.0);
    small_jpeg(tools, path.as_os_str(), at, 320, 4).await
}

/// إطار واحد من `input` (ملف أو رابط صورة) كـ data URL بعرض `width`.
/// `quality`: 2 (أفضل) إلى 31 (أصغر حجمًا).
pub async fn small_jpeg(tools: &Tools, input: &std::ffi::OsStr, seek: f64, width: u32, quality: u8) -> Option<String> {
    use base64::Engine;
    let mut cmd = tools::command(&tools.ffmpeg);
    cmd.args(["-hide_banner", "-loglevel", "error", "-nostdin"]);
    if seek > 0.0 {
        cmd.args(["-ss", &format!("{seek:.2}")]);
    }
    cmd.args(["-protocol_whitelist", tools::LOCAL_ONLY, "-i"]).arg(input).args([
        "-frames:v",
        "1",
        "-vf",
        &format!("scale={width}:-2"),
        "-f",
        "image2pipe",
        "-c:v",
        "mjpeg",
        "-q:v",
        &quality.to_string(),
        "-",
    ]);
    let out = tokio::time::timeout(std::time::Duration::from_secs(20), crate::sandbox::output(&mut cmd))
        .await
        .ok()?
        .ok()?;
    (out.status.success() && !out.stdout.is_empty()).then(|| {
        format!(
            "data:image/jpeg;base64,{}",
            base64::engine::general_purpose::STANDARD.encode(&out.stdout)
        )
    })
}

#[tauri::command]
pub async fn analyze_file(app: AppHandle, path: String) -> Result<MediaInfo, AppError> {
    let tools = tools::resolve(&app)?;
    read_file(&tools, &PathBuf::from(&path)).await
}

/// معلومات الملف وصورته المصغّرة كما تعرضها شاشة المحوّل (ولـ khama-bench info)
pub async fn read_file(tools: &Tools, p: &Path) -> Result<MediaInfo, AppError> {
    let mut info = probe_file(tools, p).await?;
    info.thumbnail = if info.video.is_some() {
        thumbnail(tools, p, info.duration).await
    } else {
        // RDG-15: صورة الغلاف داخل MP3 أو M4A أو FLAC (مسار attached_pic): كان الملف الصوتي يظهر بلا صورة.
        // ملف بلا صورة يفشل فيه FFmpeg فورًا (لا مسار صورة) فلا صورة
        small_jpeg(tools, p.as_os_str(), 0.0, 320, 4).await
    };
    Ok(info)
}

// ======================= مشفّرات كرت الشاشة =======================

pub(super) fn hw_candidates() -> &'static [&'static str] {
    if cfg!(target_os = "android") {
        // شريحة الهاتف (MediaCodec): أسرع بكثير من المعالج وأقل حرارة
        &["h264_mediacodec", "hevc_mediacodec"]
    } else if cfg!(target_os = "macos") {
        &["h264_videotoolbox", "hevc_videotoolbox"]
    } else if cfg!(windows) {
        &["h264_nvenc", "hevc_nvenc", "h264_qsv", "hevc_qsv", "h264_amf", "hevc_amf"]
    } else {
        &["h264_nvenc", "hevc_nvenc"]
    }
}

/// يجرّب كل مشفّر بترميز إطارات قليلة إلى ملف حقيقي: الموجود في FFmpeg لا يعني أن الجهاز يدعمه،
/// وبعض المشفّرات (MediaCodec على بعض الهواتف) تنجح بلا أن تُخرج أي إطار، فنتأكد أن في الملف فيديو.
/// `root` مجلد التطبيق المؤقت لا /tmp المشترك (SEC-5): ffmpeg ‎-y‎ يكتب فوق ما يجده باسم متوقَّع، ولو رابطًا رمزيًا
/// وضعه مستخدم آخر على Linux
pub(super) async fn detect_hw(tools: &Tools, root: &Path) -> Vec<String> {
    let mut found = Vec::new();
    let dir = root.join(format!("khama-hw-{}", std::process::id()));
    // مجلدات فحص سابقة بقيت بعد انهيار أو إغلاق قسري (T-92)
    if let Ok(entries) = std::fs::read_dir(root) {
        for e in entries.flatten() {
            if e.file_name().to_string_lossy().starts_with("khama-hw-") && e.path() != dir {
                let _ = std::fs::remove_dir_all(e.path());
            }
        }
    }
    let _ = std::fs::create_dir_all(&dir);
    crate::sandbox::open_dir(&dir);
    // كل صانع وحده في مهمة (SPD): NVIDIA وIntel وAMD لا يتقاسمون شيئًا، فلا ينتظر أحدهم مهلة الآخر.
    // ومشفّرا الصانع نفسه واحدًا بعد الآخر: بعض الكروت تحدّ الجلسات المفتوحة معًا
    let vendor = |e: &str| e.rsplit('_').next().unwrap_or_default().to_string();
    let mut groups: Vec<Vec<&'static str>> = Vec::new();
    for e in hw_candidates() {
        match groups.iter_mut().find(|g| vendor(g[0]) == vendor(e)) {
            Some(g) => g.push(e),
            None => groups.push(vec![e]),
        }
    }
    let tasks: Vec<_> = groups
        .into_iter()
        .map(|g| {
            let (tools, dir) = (tools.clone(), dir.clone());
            tokio::spawn(async move {
                let mut ok = Vec::new();
                for enc in g {
                    if encoder_works(&tools, enc, &dir).await {
                        ok.push(enc.to_string());
                    }
                }
                ok
            })
        })
        .collect();
    // بترتيب المرشّحين كما كان
    for t in tasks {
        found.extend(t.await.unwrap_or_default());
    }
    let _ = std::fs::remove_dir_all(&dir);
    found
}

async fn encoder_works(tools: &Tools, enc: &str, dir: &Path) -> bool {
    let fmt = if enc.ends_with("_qsv") { "nv12" } else { "yuv420p" };
    let out = dir.join(format!("{enc}.mp4"));
    let mut cmd = tools::command(&tools.ffmpeg);
    cmd.args([
        "-hide_banner",
        "-loglevel",
        "error",
        "-nostdin",
        "-y",
        "-f",
        "lavfi",
        "-i",
        "testsrc2=s=320x240:r=30:d=0.5",
        "-pix_fmt",
        fmt,
        "-c:v",
        enc,
        "-b:v",
        "1M",
    ])
    .arg(&out);
    if let Ok(Ok(o)) = tokio::time::timeout(Duration::from_secs(20), crate::sandbox::output(&mut cmd)).await
        && o.status.success()
        && video_packets(tools, &out).await > 0
    {
        return true;
    }
    false
}

/// إطارات الفيديو المرمّزة في أول الملف (0 = لا فيديو). يكفي أولها: كان يقرأ الملف كله
/// (ProRes بعشرات الغيغابايتات بعد كل تحويل) والسؤال «هل فيه فيديو؟» فقط
pub(crate) async fn video_packets(tools: &Tools, file: &Path) -> u64 {
    let f = file.to_string_lossy();
    let args = [
        "-v",
        "error",
        "-protocol_whitelist",
        tools::LOCAL_ONLY,
        "-select_streams",
        "v:0",
        "-read_intervals",
        "%+#1",
        "-count_packets",
        "-show_entries",
        "stream=nb_read_packets",
        "-of",
        "csv=p=0",
        &f,
    ];
    match tools::run_capture(&tools.ffprobe, &args).await {
        Ok((true, out, _)) => out.trim().parse().unwrap_or(0),
        _ => 0,
    }
}

/// نتيجة الفحص محفوظة على القرص (T-51): الفحص الحقيقي يأخذ ثواني، فلا نكرّره في كل جلسة.
/// تُعاد عند تغيّر إصدار التطبيق أو ملف FFmpeg، أو بعد 14 يومًا (تحديث تعريف كرت الشاشة مثلًا).
/// إن تعطّل مشفّر بعد الحفظ فالتحويل يعيد المحاولة على المعالج (run.rs) فلا يفشل.
#[derive(Serialize, Deserialize, PartialEq, Debug)]
pub(super) struct HwCache {
    pub(super) key: String,
    pub(super) at_ms: u64,
    pub(super) encoders: Vec<String>,
}

pub(super) const HW_CACHE_TTL_MS: u64 = 14 * 24 * 3600 * 1000;

/// بصمة ما يحدّد نتيجة الفحص: إصدار التطبيق وحجم ملف FFmpeg وتاريخه
pub(super) fn hw_cache_key(ffmpeg: &Path) -> String {
    let meta = std::fs::metadata(ffmpeg).ok();
    let len = meta.as_ref().map(|m| m.len()).unwrap_or(0);
    let modified = meta
        .and_then(|m| m.modified().ok())
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_secs())
        .unwrap_or(0);
    format!("{}|{len}|{modified}", env!("CARGO_PKG_VERSION"))
}

/// القائمة المحفوظة إن كانت صالحة لهذه البصمة وهذا الوقت
pub(super) fn hw_cache_valid(cache: &HwCache, key: &str, now_ms: u64) -> Option<Vec<String>> {
    (cache.key == key && now_ms.saturating_sub(cache.at_ms) < HW_CACHE_TTL_MS).then(|| cache.encoders.clone())
}

fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

pub(crate) async fn hw_list(app: &AppHandle, tools: &Tools) -> Vec<String> {
    HW.get_or_init(|| async {
        let file = app.path().app_cache_dir().ok().map(|d| d.join("hw-encoders.json"));
        let key = hw_cache_key(&tools.ffmpeg);
        if let Some(f) = &file
            && let crate::persist::Loaded::Ok(cache) = crate::persist::read_json::<HwCache>(f)
            && let Some(list) = hw_cache_valid(&cache, &key, now_ms())
        {
            return list;
        }
        let root = app.path().app_cache_dir().unwrap_or_else(|_| std::env::temp_dir());
        let encoders = detect_hw(tools, &root).await;
        if let Some(f) = &file {
            let cache = HwCache {
                key,
                at_ms: now_ms(),
                encoders: encoders.clone(),
            };
            if let Some(dir) = f.parent() {
                let _ = std::fs::create_dir_all(dir);
            }
            if let Ok(json) = serde_json::to_vec(&cache) {
                let _ = crate::persist::write_atomic(f, &json);
            }
        }
        encoders
    })
    .await
    .clone()
}

#[tauri::command]
pub async fn hw_encoders(app: AppHandle) -> Result<Vec<String>, AppError> {
    let tools = tools::resolve(&app)?;
    Ok(hw_list(&app, &tools).await)
}

/// ما تتعثّر به برامج المونتاج (U-89): Premiere لا يقرأ Opus/Vorbis ولا MKV/WebM،
/// وPCM داخل MP4 غير قياسي فيرفضه Premiere وResolve غالبًا.
/// format = format_name من ffprobe ("matroska,webm" أو "mov,mp4,m4a,3gp,3g2,mj2")، وext امتداد الملف
/// (ffprobe يسمّي MOV وMP4 باسم واحد، وPCM سليم في MOV)
pub(crate) fn editor_issues<'a>(format: &str, ext: &str, audio: impl Iterator<Item = &'a str>) -> Vec<&'static str> {
    let mut out = Vec::new();
    let codecs: Vec<&str> = audio.collect();
    if codecs.iter().any(|c| matches!(*c, "opus" | "vorbis")) {
        out.push("editorAudio");
    }
    if format.contains("matroska") || format.contains("webm") {
        out.push("editorContainer");
    }
    if matches!(ext, "mp4" | "m4v") && codecs.iter().any(|c| c.starts_with("pcm_")) {
        out.push("pcmInMp4");
    }
    out
}
