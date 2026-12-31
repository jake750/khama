use super::*;

// ======================= بناء الأوامر =======================

pub(super) fn even(v: f64) -> u32 {
    ((v / 2.0).round() as u32).max(1) * 2
}

pub(super) fn parse_aspect(a: &str) -> Option<f64> {
    let (x, y) = a.split_once(':')?;
    let (x, y) = (num(x)?, num(y)?);
    (x > 0.0 && y > 0.0).then_some(x / y)
}

pub(super) fn fps_expr(f: &str) -> Option<&'static str> {
    Some(match f {
        "23.976" => "24000/1001",
        "24" => "24",
        "25" => "25",
        "29.97" => "30000/1001",
        "30" => "30",
        "50" => "50",
        "59.94" => "60000/1001",
        "60" => "60",
        _ => return None,
    })
}

/// atempo يقبل 0.5–2 فقط، فنركّب أكثر من واحد للسرعات الأبعد
/// أقرب معدل قياسي لمتوسط معدل ملف VFR. دون هذا يأخذ `-fps_mode cfr` المعدل
/// الاسمي (r_frame_rate)، وهو في ملفات الهاتف غالبًا 60 أو 90 مع أن المتوسط نحو 30،
/// فيكرّر الإطارات ويضاعف حجم ProRes وDNxHR.
/// المعدل كما يكتبه FFmpeg: 29.97 تقريبًا = «30000/1001» بالضبط لا 29.97003 الذي ينحرف
/// إطارًا كل بضع دقائق في الدمج (RC16). معدل غير قياسي يبقى رقمًا عشريًا.
pub(super) fn exact_fps(fps: f64) -> String {
    let std = standard_fps(fps);
    let value = match std.split_once('/') {
        Some((n, d)) => n.parse::<f64>().unwrap_or(0.0) / d.parse::<f64>().unwrap_or(1.0),
        None => std.parse().unwrap_or(0.0),
    };
    if (value - fps).abs() < 0.01 {
        std.to_string()
    } else {
        format!("{fps:.5}")
    }
}

pub(super) fn standard_fps(avg: f64) -> &'static str {
    const RATES: [(f64, &str); 8] = [
        (24000.0 / 1001.0, "24000/1001"),
        (24.0, "24"),
        (25.0, "25"),
        (30000.0 / 1001.0, "30000/1001"),
        (30.0, "30"),
        (50.0, "50"),
        (60000.0 / 1001.0, "60000/1001"),
        (60.0, "60"),
    ];
    RATES
        .iter()
        .min_by(|a, b| (a.0 - avg).abs().total_cmp(&(b.0 - avg).abs()))
        .map(|r| r.1)
        .unwrap_or("30")
}

/// السرعة المطلوبة إن كانت غير 1، محصورة في 0.25–4. القائمة في الواجهة لا تعطي غير ذلك، لكن
/// الأمر يصل عبر IPC: صفر أو سالب كان يعلّق atempo_chain في حلقة لا تنتهي، و NaN يفسد setpts
pub(super) fn speed_of(o: &ConvertOptions) -> Option<f64> {
    o.speed
        .filter(|s| s.is_finite() && *s > 0.0)
        .map(|s| s.clamp(0.25, 4.0))
        .filter(|s| (*s - 1.0).abs() > 1e-3)
}

pub(super) fn atempo_chain(speed: f64) -> Vec<String> {
    let mut v = Vec::new();
    let mut s = speed;
    while s > 2.0 {
        v.push("atempo=2".to_string());
        s /= 2.0;
    }
    while s < 0.5 {
        v.push("atempo=0.5".to_string());
        s /= 0.5;
    }
    if (s - 1.0).abs() > 1e-3 {
        v.push(format!("atempo={s:.4}"));
    }
    v
}

/// مسار خط للتايم كود المحروق (خط بعرض ثابت من النظام)
pub(super) fn timecode_font() -> Option<String> {
    let candidates: &[&str] = if cfg!(windows) {
        &[
            "C:/Windows/Fonts/consola.ttf",
            "C:/Windows/Fonts/cour.ttf",
            "C:/Windows/Fonts/arial.ttf",
        ]
    } else if cfg!(target_os = "android") {
        &[
            "/system/fonts/DroidSansMono.ttf",
            "/system/fonts/CutiveMono.ttf",
            "/system/fonts/Roboto-Regular.ttf",
        ]
    } else if cfg!(target_os = "macos") {
        &[
            "/System/Library/Fonts/Menlo.ttc",
            "/System/Library/Fonts/Monaco.ttf",
            "/Library/Fonts/Arial.ttf",
        ]
    } else {
        &[
            "/usr/share/fonts/truetype/dejavu/DejaVuSansMono.ttf",
            "/usr/share/fonts/dejavu/DejaVuSansMono.ttf",
            "/usr/share/fonts/TTF/DejaVuSansMono.ttf",
            "/usr/share/fonts/liberation/LiberationMono-Regular.ttf",
        ]
    };
    candidates.iter().find(|p| Path::new(p).exists()).map(|p| p.replace(':', "\\:"))
}

/// مقاس الصورة بعد كل الفلاتر: نحتاجه لتحجيم العلامة المائية والتحقق من الأبعاد
pub fn output_dims(w: u32, h: u32, o: &ConvertOptions, default_short: Option<u32>) -> (u32, u32) {
    let (mut w, mut h) = (w as f64, h as f64);
    // التدوير قبل الاقتصاص: «9:16» لمقطع هاتف مُدار يُقاس على الصورة بعد تدويرها (كان يخرج 16:9)
    if matches!(o.rotate.as_deref(), Some("90" | "270")) {
        std::mem::swap(&mut w, &mut h);
    }
    if let Some(r) = o.aspect.as_deref().and_then(parse_aspect) {
        if w / h > r {
            w = h * r;
        } else {
            h = w / r;
        }
    }
    if let Some(short) = o.size.or(default_short) {
        let cur = w.min(h);
        // نصغّر فقط: لا نكبّر صورة صغيرة بلا فائدة إلا إن طلب المستخدم مقاسًا صراحة
        if o.size.is_some() || (short as f64) < cur {
            let k = short as f64 / cur;
            w *= k;
            h *= k;
        }
    }
    (even(w), even(h))
}

/// إعدادات المشفّر لكل Preset
/// مشفّر الهاتف لا يفهم CRF: نحسب معدّل بت يقابله من المقاس وعدد الإطارات
pub(super) fn mediacodec_bitrate(src: Option<&VideoInfo>, o: &ConvertOptions, crf: u32) -> u64 {
    let (w, h, fps) = src
        .map(|v| (v.width, v.height, v.fps.unwrap_or(30.0)))
        .unwrap_or((1920, 1080, 30.0));
    let (w, h) = output_dims(w, h, o, None);
    // بت لكل بكسل: أعلى جودة ← رقم أكبر
    let bpp = match crf {
        0..=18 => 0.16,
        19..=22 => 0.11,
        23..=26 => 0.07,
        _ => 0.04,
    };
    ((w as f64 * h as f64 * fps.clamp(1.0, 120.0) * bpp) as u64).clamp(500_000, 80_000_000)
}

/// Hardware quality value that gives the same VMAF as the software CRF (x264 for H.264, x265 for HEVC).
/// The (crf, value) points come from the measurements in bench/codecs (results/codecs_calibration.csv);
/// between points the value is interpolated linearly, outside them it follows the slope of the nearest segment.
/// Encoders that could not be measured keep the previous rule, crf + 1.
pub fn calibrated_quality(encoder: &str, crf: u32) -> u32 {
    let table: &[(f64, f64)] = match encoder {
        "h264_qsv" => QSV_H264,
        "hevc_qsv" => QSV_HEVC,
        _ => &[],
    };
    if table.len() < 2 {
        return crf + 1;
    }
    let c = crf as f64;
    let i = table.windows(2).position(|w| c <= w[1].0).unwrap_or(table.len() - 2);
    let ((x0, y0), (x1, y1)) = (table[i], table[i + 1]);
    let y = y0 + (c - x0) * (y1 - y0) / (x1 - x0);
    y.round().clamp(1.0, 51.0) as u32
}

/// Measured on an Intel i5-1135G7 (Iris Xe, Quick Sync), 12 Xiph.org clips: median over clips.
/// (CRF of the software encoder, global_quality giving the same VMAF), at the CRFs the app uses.
pub(super) const QSV_H264: &[(f64, f64)] = &[
    (16.0, 17.89),
    (17.0, 18.90),
    (18.0, 20.32),
    (19.0, 21.44),
    (21.0, 22.66),
    (22.0, 23.43),
    (23.0, 24.69),
    (26.0, 28.04),
    (30.0, 32.99),
];
pub(super) const QSV_HEVC: &[(f64, f64)] = &[(19.0, 22.28), (23.0, 25.28), (28.0, 29.79)];

pub(super) fn codec_args(p: &Preset, o: &ConvertOptions, hw: &[String], src: Option<&VideoInfo>) -> Vec<String> {
    let q = o.quality.as_str();
    let pick = |high: u32, bal: u32, small: u32| match q {
        "high" => high,
        "small" => small,
        _ => bal,
    };
    let s = |v: &[&str]| v.iter().map(|x| x.to_string()).collect::<Vec<_>>();

    // H.264 / H.265 بالمعالج أو بكرت الشاشة
    let avc_hevc = |family: &str, crf: u32| -> Vec<String> {
        let hw_enc = o.hw.then(|| hw.iter().find(|e| e.starts_with(&format!("{family}_")))).flatten();
        let mut a: Vec<String> = match hw_enc.map(String::as_str) {
            Some(e) if e.ends_with("_nvenc") => s(&[
                "-c:v",
                e,
                "-preset",
                "p5",
                "-rc",
                "vbr",
                "-cq",
                &(crf + 1).to_string(),
                "-b:v",
                "0",
                "-pix_fmt",
                "yuv420p",
            ]),
            Some(e) if e.ends_with("_qsv") => s(&[
                "-c:v",
                e,
                "-preset",
                "medium",
                "-global_quality",
                &calibrated_quality(e, crf).to_string(),
                "-pix_fmt",
                "nv12",
            ]),
            Some(e) if e.ends_with("_amf") => {
                let qp = (crf + 1).to_string();
                s(&[
                    "-c:v", e, "-rc", "cqp", "-qp_i", &qp, "-qp_p", &qp, "-qp_b", &qp, "-pix_fmt", "yuv420p",
                ])
            }
            Some(e) if e.ends_with("_mediacodec") => s(&[
                "-c:v",
                e,
                "-b:v",
                &mediacodec_bitrate(src, o, crf).to_string(),
                "-pix_fmt",
                "yuv420p",
            ]),
            Some(e) if e.ends_with("_videotoolbox") => {
                // مقياس جودة VideoToolbox من 1 إلى 100
                let vq = 100 - (crf * 2).min(90);
                s(&["-c:v", e, "-q:v", &vq.to_string(), "-pix_fmt", "yuv420p"])
            }
            _ if family == "hevc" => s(&[
                "-c:v",
                "libx265",
                "-preset",
                "fast",
                "-crf",
                &crf.to_string(),
                "-pix_fmt",
                "yuv420p",
            ]),
            _ => s(&[
                "-c:v",
                "libx264",
                "-preset",
                "fast",
                "-crf",
                &crf.to_string(),
                "-pix_fmt",
                "yuv420p",
            ]),
        };
        if family == "hevc" {
            // hvc1 = حتى تفتحه أجهزة Apple
            a.extend(s(&["-tag:v", "hvc1"]));
        } else if hw_enc.is_none() {
            a.extend(s(&["-profile:v", "high"]));
        }
        a
    };
    let aac = |k: u32| s(&["-c:a", "aac", "-b:a", &format!("{k}k")]);
    let pcm = || s(&["-c:a", "pcm_s16le"]);
    let mut a = match p.id {
        "edit_h264" => [avc_hevc("h264", pick(16, 18, 22)), aac(320)].concat(),
        "proxy" => [avc_hevc("h264", 26), aac(160), s(&["-g", "12"])].concat(),
        "youtube" => [avc_hevc("h264", pick(16, 18, 21)), aac(320)].concat(),
        "vertical" => [avc_hevc("h264", pick(17, 19, 23)), aac(256)].concat(),
        "whatsapp" => [avc_hevc("h264", pick(23, 26, 30)), aac(128)].concat(),
        "h265" => [avc_hevc("hevc", pick(19, 23, 28)), aac(256)].concat(),
        "av1" => [
            s(&[
                "-c:v",
                "libsvtav1",
                "-preset",
                "8",
                "-crf",
                &pick(24, 32, 40).to_string(),
                "-pix_fmt",
                "yuv420p",
            ]),
            aac(256),
        ]
        .concat(),
        "webm" => s(&[
            "-c:v",
            "libvpx-vp9",
            "-crf",
            &pick(24, 32, 40).to_string(),
            "-b:v",
            "0",
            "-row-mt",
            "1",
            "-deadline",
            "good",
            "-cpu-used",
            "4",
            "-pix_fmt",
            "yuv420p",
            "-c:a",
            "libopus",
            "-b:a",
            "160k",
        ]),
        id if id.starts_with("prores_") => {
            let (profile, pix) = match id {
                "prores_proxy" => ("0", "yuv422p10le"),
                "prores_lt" => ("1", "yuv422p10le"),
                "prores_422" => ("2", "yuv422p10le"),
                "prores_hq" => ("3", "yuv422p10le"),
                _ => ("4", "yuva444p10le"),
            };
            // prores_aw أسرع من prores_ks بمرتين إلى خمس على المعالج نفسه، والجودة نفسها عمليًا: من −1.1 إلى +3 dB
            // حول 34–65 dB (docs/PERFORMANCE.md). ‏4444 يبقى على prores_ks: فيه الشفافية
            let encoder = if profile == "4" { "prores_ks" } else { "prores_aw" };
            [
                s(&["-c:v", encoder, "-profile:v", profile, "-vendor", "apl0", "-pix_fmt", pix]),
                pcm(),
            ]
            .concat()
        }
        id if id.starts_with("dnxhr_") => {
            let profile = id;
            // HQX هو الوحيد بـ 10-bit
            let pix = if id == "dnxhr_hqx" { "yuv422p10le" } else { "yuv422p" };
            [s(&["-c:v", "dnxhd", "-profile:v", profile, "-pix_fmt", pix]), pcm()].concat()
        }
        "wav" => s(&["-c:a", "pcm_s16le"]),
        "mp3" => s(&["-c:a", "libmp3lame", "-b:a", &format!("{}k", pick(320, 256, 160))]),
        "aac" => s(&["-c:a", "aac", "-b:a", &format!("{}k", pick(320, 256, 160))]),
        "flac" => s(&["-c:a", "flac"]),
        "opus" => s(&["-c:a", "libopus", "-b:a", &format!("{}k", pick(192, 128, 96))]),
        _ => vec![],
    };
    if p.kind == PKind::Video && p.id != "webm" {
        a.extend(s(&["-movflags", "+faststart+write_colr"]));
    }
    a
}

/// HDR (PQ أو HLG) إلى SDR بـ BT.709: للمحوّل ولـ«جاهز للمونتاج» بعد التنزيل (R3-F8)
pub(crate) const TONEMAP: &str =
    "zscale=t=linear:npl=100,format=gbrpf32le,zscale=p=bt709,tonemap=hable:desat=0,zscale=t=bt709:m=bt709:r=tv";

/// مشفّر الفيديو لـ«جاهز للمونتاج» بعد التنزيل (R3-F7): نفس وسائط صيغة «H.264 للمونتاج» في المحوّل
/// (الجودة المتوازنة) على مشفّر كرت الشاشة `enc`، بلا وسائط الصوت والحاوية
pub(crate) fn edit_video_args(enc: &str, src: Option<&VideoInfo>) -> Vec<String> {
    let p = preset("edit_h264").expect("edit_h264");
    let o = ConvertOptions {
        hw: true,
        ..Default::default()
    };
    let a = codec_args(&p, &o, &[enc.to_string()], src);
    let end = a.iter().position(|x| x == "-c:a").unwrap_or(a.len());
    a[..end].to_vec()
}

/// مقاس افتراضي لبعض الـ Presets (الضلع القصير)
pub(super) fn default_short(p: &Preset) -> Option<u32> {
    match p.id {
        "proxy" => Some(540),
        "whatsapp" => Some(720),
        "vertical" => Some(1080),
        "gif" => Some(360),
        _ => None,
    }
}

/// سلسلة فلاتر الصورة قبل العلامة المائية
/// keep_ts: القص تم مع الحفاظ على التوقيت الأصلي (-copyts) حتى تتطابق الترجمة والتايم كود،
/// فنعيد التوقيت للصفر بعدهما
pub(super) fn video_filters(p: &Preset, o: &ConvertOptions, v: &VideoInfo, keep_ts: bool) -> Vec<String> {
    let mut f = Vec::new();
    if o.deinterlace || v.interlaced {
        f.push("bwdif=mode=send_frame:deint=interlaced".to_string());
    }
    if o.tonemap && v.hdr {
        f.push(TONEMAP.to_string());
    }
    if o.lut.is_some() {
        // نسخنا ملف LUT إلى مجلد العمل باسم بسيط، فلا نحتاج تهريب المسار
        f.push("lut3d=file=lut.cube:interp=tetrahedral".to_string());
    }
    if o.denoise {
        f.push("hqdn3d=2:1.5:3:3".to_string());
    }
    // تحسين الصورة: إزالة التشويش قبل تغيير المقاس، والتوضيح بعده (بالمقاس الجديد)
    // القيم مقيسة بـ SSIM على مقاطع نظيفة شُوّهت عمدًا (تشويش كاميرا، وضغط شديد): انظر D20 في DECISIONS.md.
    // fftdnoiz أنظف من hqdn3d بكثير على تشويش الكاميرا بكلفة أقل من الوقت الحقيقي، وnlmeans بقوة 4
    // أنظف من 2.5 بنفس الوقت، وكلاهما لا يُسيء إلى الفيديو المضغوط الخالي من التشويش
    match o.enhance.as_deref() {
        Some("light") => f.push("fftdnoiz=sigma=8".to_string()),
        Some("strong") => f.push("nlmeans=s=4:p=5:r=7".to_string()),
        _ => {}
    }
    match o.rotate.as_deref() {
        Some("90") => f.push("transpose=1".into()),
        Some("270") => f.push("transpose=2".into()),
        Some("180") => f.push("hflip,vflip".into()),
        Some("hflip") => f.push("hflip".into()),
        Some("vflip") => f.push("vflip".into()),
        _ => {}
    }
    // الاقتصاص بعد التدوير وعلى مقاسه (كما في output_dims)
    let aspect = o.aspect.as_deref().and_then(parse_aspect);
    if let Some(r) = aspect {
        let turned = matches!(o.rotate.as_deref(), Some("90" | "270"));
        let (w, h) = if turned {
            (v.height as f64, v.width as f64)
        } else {
            (v.width as f64, v.height as f64)
        };
        let (cw, ch) = if w / h > r { (h * r, h) } else { (w, w / r) };
        // الأقرب، لكن لا أكبر من المصدر: مصدر بعرض فردي (1079) كان يطلب قصًّا أعرض منه (1080) فيفشل الفلتر
        let fit = |x: f64, max: f64| even(x).min(((max / 2.0).floor() as u32).max(1) * 2);
        f.push(format!("crop={}:{}", fit(cw.min(w), w), fit(ch.min(h), h)));
    }
    let (ow, oh) = output_dims(v.width, v.height, o, default_short(p));
    let (cw, ch) = output_dims(v.width, v.height, &ConvertOptions { size: None, ..o.clone() }, None);
    if (ow, oh) != (cw, ch) || ow % 2 == 1 || oh % 2 == 1 || v.width % 2 == 1 || v.height % 2 == 1 {
        f.push(format!("scale={ow}:{oh}:flags=lanczos"));
    }
    match o.enhance.as_deref() {
        Some("light") => f.push("unsharp=5:5:0.5:5:5:0".to_string()),
        Some("strong") => f.push("unsharp=5:5:0.7:5:5:0".to_string()),
        Some("sharpen") => f.push("unsharp=5:5:0.9:3:3:0.3".to_string()),
        _ => {}
    }
    // الترجمة والتايم كود قبل تغيير السرعة: يتبعان توقيت المصدر
    if o.subtitles.is_some() {
        let ext = o.subtitles.as_deref().map(sub_ext).unwrap_or("srt");
        f.push(format!("subtitles=sub.{ext}"));
    }
    if o.timecode {
        f.push(timecode_filter());
    }
    // حذف الفترات بعد الترجمة والتايم كود (يتبعان توقيت المصدر)، ثم وصل ما بقي
    let rate = o
        .fps
        .as_deref()
        .and_then(fps_expr)
        .or_else(|| v.fps.filter(|_| v.vfr).map(standard_fps));
    let grid = cut_rate(o, v);
    let st = o.start.filter(|v| *v > 0.0).unwrap_or(0.0);
    let voff = if keep_ts { 0.0 } else { st };
    // الشبكة تبدأ من بداية المقطع في الحالين: مع ‎-copyts‎ كانت من صفر الملف بينما fps:start_time يبدأ
    // الإطارات من البداية، فبداية لا تقع على مضاعف الإطار تضع حدود الحذف على الإطارات نفسها
    let cuts = snapped_cuts(o, grid.as_deref().map(|r| (rate_value(r), st)));
    if let Some(e) = video_cut_expr(&cuts, grid.as_deref().map(rate_value), voff) {
        // N/FRAME_RATE يفترض إطارات متساوية المسافة بالمعدل الاسمي (r_frame_rate، 60 أو 90 في
        // تسجيلات الهاتف بينما المتوسط ~30): بلا توحيد المعدل قبله يخرج الفيديو أقصر من الصوت
        // ويفقدان التزامن. نوحّده أولًا (المعدل المطلوب، أو أقرب معدل قياسي للمتوسط)
        // start_time: الإطارات من بداية المدى لا من أول إطار. صورة تبدأ بعد الصوت (0.64 ث في تسجيل هاتف)
        // كانت تُرقَّم من صفر فتسبقه طول الفارق بعد كل حذف (والصوت يُصفَّر مثلها في audio_graph)
        let from = if keep_ts {
            o.start.filter(|v| *v > 0.0).unwrap_or(0.0)
        } else {
            0.0
        };
        if let Some(r) = &grid {
            f.push(format!("fps={r}:start_time={from:.3}"));
        }
        f.push(format!("select='{e}',setpts=N/FRAME_RATE/TB"));
    } else if keep_ts {
        // ‎-copyts‎: نطرح بداية القص نفسها من الصورة والصوت (audio_graph)، لا أول إطار لكلٍّ منهما:
        // صورة تبدأ بعد الصوت (0.64 ث في تسجيل هاتف) كانت تُصفَّر وحدها فيتأخر الصوت عنها.
        // fps:start_time=0 يملأ ما قبل أول إطار بتكراره، فيبدآن معًا من الصفر
        f.push(format!("setpts=PTS-{:.4}/TB", keep_ts_shift(o, v)));
        if let Some(r) = rate.map(str::to_string).or_else(|| own_rate(v)) {
            f.push(format!("fps={r}:start_time=0"));
        }
    } else if let Some(r) = rate {
        f.push(format!("fps={r}"));
    }
    if let Some(sp) = speed_of(o) {
        f.push(format!("setpts=PTS/{sp:.4}"));
        // الإسقاط داخل الرسم لا في ‎-fps_mode cfr‎ عند الكتابة: كان يُبقي الصورة متأخرة إطارين عن الصوت.
        // للتسريع فقط: مع الإبطاء يكرّر fps الإطارات فيسبق الصوت قليلًا، و-fps_mode وحده أدق هناك
        // بمعدل الناتج نفسه: معدل المصدر كما هو (15 أو 120) لا أقرب معدل قياسي، إلا بعد الحذف
        let out_rate = if cuts.is_empty() {
            rate.map(str::to_string).or_else(|| own_rate(v))
        } else {
            grid.clone()
        };
        if let Some(r) = out_rate.filter(|_| sp > 1.0) {
            f.push(format!("fps={r}"));
        }
    }
    f
}

/// معدل الصورة على شبكته تُحذف الفترات: المطلوب، أو معدل المصدر كما هو، وأقرب معدل قياسي لملف VFR فقط.
/// كان أقرب معدل قياسي دائمًا: تسجيل شاشة بـ 15 إطارًا يخرج بعد حذف الصمت 23.976 بإطارات مكرّرة،
/// ومقطع 120 إطارًا (تصوير بطيء) يخرج 60 فيفقد نصف إطاراته
pub(super) fn cut_rate(o: &ConvertOptions, v: &VideoInfo) -> Option<String> {
    o.fps.as_deref().and_then(fps_expr).map(str::to_string).or_else(|| own_rate(v))
}

/// شبكة إطارات المصدر: (معدله، ووقت أول إطار من بداية الملف)، لصيغة فيديو تكتب بمعدل المصدر الثابت.
/// None لملف VFR (تُعاد صورته إلى معدل قياسي أصلًا) أو لمعدل اختاره المستخدم
pub(super) fn frame_grid(p: &Preset, o: &ConvertOptions, v: &VideoInfo) -> Option<(f64, f64)> {
    if p.kind != PKind::Video || v.vfr || o.fps.is_some() {
        return None;
    }
    let r = own_rate(v).map(|r| rate_value(&r)).filter(|r| *r > 0.0)?;
    Some((r, v.start.max(0.0)))
}

/// بداية المقطع على أول إطار من المصدر عندها أو بعدها، ونهايته بعدد صحيح من الإطارات بعدها.
/// بداية بين إطارين (بداية موضوع في منتصف إطار) كانت تُرقّم الإطارات من صفر الصوت فيتأخر كل إطار
/// عن صوته حتى نصف إطار (20ms في 25 إطارًا، مقيسة). وبلا بداية مع الحذف: أول نقطة على الشبكة بعد صفر
/// الملف (TS يبدأ أول إطار فيه في منتصف الشبكة)، فيُحذف من الصوت أقل من إطار في أوله.
/// البداية لا تتقدم على المطلوب: الصوت البديل (إزالة الموسيقى) فُصل منها، فيُحذف منه ما قبل الإطار
pub(super) fn on_frames(o: &ConvertOptions, (r, v0): (f64, f64)) -> Option<ConvertOptions> {
    // ‎-ss‎ يُكتب بثلاث خانات: مقرّبًا لأعلى كان يتجاوز الإطار فيبدأ من الذي بعده
    let floor_ms = |t: f64| (t * 1000.0 + 1e-6).floor() / 1000.0;
    let next = |t: f64| v0 + ((t - v0) * r - 1e-6).ceil() / r;
    let asked = o.start.filter(|s| s.is_finite() && *s > 0.0);
    let exact = match asked {
        Some(s) => next(s),
        None if !cut_ranges(o).is_empty() => next(0.0),
        None => return None,
    };
    let start = (exact > 0.0005).then(|| floor_ms(exact));
    let from = start.map_or(0.0, |_| exact);
    let end = o.end.filter(|e| e.is_finite()).map(|e| {
        let n = ((e - from) * r).round();
        if n >= 1.0 { from + n / r } else { e }
    });
    Some(ConvertOptions { start, end, ..o.clone() })
}

/// معدل المصدر كما هو (29.97 = 30000/1001)، وأقرب معدل قياسي لملف VFR فقط
pub(super) fn own_rate(v: &VideoInfo) -> Option<String> {
    v.fps
        .filter(|f| *f > 0.0)
        .map(|f| if v.vfr { standard_fps(f).to_string() } else { exact_fps(f) })
}

/// «30000/1001» أو «25» رقمًا
pub(super) fn rate_value(r: &str) -> f64 {
    match r.split_once('/') {
        Some((n, d)) => n.parse::<f64>().unwrap_or(0.0) / d.parse::<f64>().unwrap_or(1.0),
        None => r.parse().unwrap_or(0.0),
    }
}

/// ما يُطرح من توقيت المصدر مع ‎-copyts‎: بداية القص على شبكة الإطارات، فيبدأ الصوت عند أول إطار تمامًا
pub(super) fn keep_ts_shift(o: &ConvertOptions, v: &VideoInfo) -> f64 {
    let st = o.start.filter(|v| *v > 0.0).unwrap_or(0.0);
    // على شبكة المعدل الذي يُكتب به: معدل الحذف، أو بلا حذف المطلوب أو معدل المصدر
    let r = if cut_ranges(o).is_empty() {
        o.fps.as_deref().and_then(fps_expr).map(str::to_string).or_else(|| own_rate(v))
    } else {
        cut_rate(o, v)
    };
    match r.as_deref().map(rate_value).filter(|r| *r > 0.0) {
        // على إطارات المصدر نفسها (من أول إطار)، لا على شبكة تبدأ من صفر الملف: في TS يقع أول إطار
        // في منتصف تلك الشبكة، فكان الطرح يقع بين إطارين
        Some(r) => v.start + ((st - v.start) * r).round() / r,
        None => st,
    }
}

pub(super) fn sub_ext(path: &str) -> &'static str {
    let l = path.to_lowercase();
    if l.ends_with(".ass") || l.ends_with(".ssa") {
        "ass"
    } else if l.ends_with(".vtt") {
        "vtt"
    } else {
        "srt"
    }
}

pub(super) fn overlay_pos(pos: Option<&str>) -> &'static str {
    match pos.unwrap_or("br") {
        "tl" => "x=W*0.03:y=H*0.03",
        "tr" => "x=W-w-W*0.03:y=H*0.03",
        "bl" => "x=W*0.03:y=H-h-H*0.03",
        "c" => "x=(W-w)/2:y=(H-h)/2",
        _ => "x=W-w-W*0.03:y=H-h-H*0.03",
    }
}

pub(super) fn timecode_filter() -> String {
    let font = match timecode_font() {
        Some(f) => format!("fontfile='{f}'"),
        None => "font=monospace".to_string(),
    };
    format!(
        "drawtext={font}:text='%{{pts\\:hms}}':x=(w-tw)/2:y=h*0.04:fontsize=h*0.045:fontcolor=white:box=1:boxcolor=black@0.55:boxborderw=10"
    )
}

/// أطول رسم فلاتر يُكتب في سطر الأوامر نفسه
pub(super) const INLINE_GRAPH_MAX: usize = 16_000;

/// رسم فلاتر طويل يُكتب في ملف داخل `dir` ويُقرأ بـ ‎-/filter_complex‎: Windows يرفض سطر أوامر فوق
/// 32767 حرفًا، وكل فترة محذوفة تضيف نحو 66 حرفًا (للصورة والصوت)، فحذف الصمت من محاضرة طويلة (500 فترة
/// فأكثر) كان يفشل قبل أن يبدأ FFmpeg. على الهاتف يبقى في السطر (حد Linux أكبر بكثير، وFFmpeg هناك أقدم)
pub(super) fn graph_to_file(args: &[String], dir: &Path, name: &str) -> std::io::Result<Vec<String>> {
    let Some(i) = args.iter().position(|a| a == "-filter_complex") else {
        return Ok(args.to_vec());
    };
    if cfg!(mobile) || args.get(i + 1).is_none_or(|g| g.len() <= INLINE_GRAPH_MAX) {
        return Ok(args.to_vec());
    }
    std::fs::write(dir.join(name), &args[i + 1])?;
    let mut out = args.to_vec();
    out[i] = "-/filter_complex".into();
    out[i + 1] = name.into();
    Ok(out)
}

/// صيغة البكسل التي يحتاجها المشفّر في آخر السلسلة (حتى لا يختار FFmpeg شيئًا غريبًا)
pub(super) fn final_pix(args: &[String]) -> Option<String> {
    args.windows(2).find(|w| w[0] == "-pix_fmt").map(|w| w[1].clone())
}

/// الأمر الكامل لتحويل ملف (أو دمج عدة ملفات) — بدون ffmpeg نفسه
pub struct Plan {
    pub args: Vec<String>,
    /// مدة الناتج المتوقعة بالثواني (لحساب النسبة)
    pub duration: f64,
}

/// صيغ المونتاج والبروكسي: تُبقي كل مسارات الصوت منفصلة كما في المصدر (R3-F12)
pub(super) fn is_edit_preset(id: &str) -> bool {
    matches!(id, "edit_h264" | "proxy") || id.starts_with("prores_") || id.starts_with("dnxhr_")
}

/// مسارات صوت المصدر التي تُبقى أو تُدمج: ملف واحد، بلا كتم ولا استبدال للصوت
fn source_tracks(o: &ConvertOptions, infos: &[MediaInfo]) -> usize {
    match infos {
        [one] if !o.mute && o.replace_audio.is_none() => one.audio.len(),
        _ => 0,
    }
}

/// هل يخرج كل مسار صوت مسارًا منفصلًا (OBS: سطح المكتب والمايك)؟ صيغة مونتاج، وأكثر من مسار، وبلا «ادمجها»
/// «إزالة الموسيقى» قبل القص: لملف واحد فيه صوت، في صيغة فيديو أو صوت، ما لم يُكتم الصوت أو يُستبدل بملف آخر
pub fn wants_voice_only(p: &Preset, o: &ConvertOptions, infos: &[MediaInfo]) -> bool {
    o.remove_music
        && matches!(p.kind, PKind::Video | PKind::Audio)
        && !o.mute
        && o.replace_audio.is_none()
        && matches!(infos, [one] if !one.audio.is_empty())
}

pub fn keeps_all_audio(p: &Preset, o: &ConvertOptions, infos: &[MediaInfo]) -> bool {
    p.kind == PKind::Video && is_edit_preset(p.id) && source_tracks(o, infos) > 1 && !o.mix_audio && o.audio_track.is_none()
}

/// أوسع تخطيط قنوات بين المسارات المدموجة: amix يأخذ تخطيط أول مدخل، فمايك أحادي أولًا كان يُخرج الكل أحاديًّا
fn mix_layout(channels: u32) -> &'static str {
    match channels {
        1 => "mono",
        3 => "2.1",
        4 => "quad",
        5 => "5.0",
        6 => "5.1",
        7 => "6.1",
        8 => "7.1",
        _ => "stereo",
    }
}

pub fn build_plan(
    p: &Preset,
    o: &ConvertOptions,
    infos: &[MediaInfo],
    hw: &[String],
    output: &Path,
    loudnorm: Option<&str>,
) -> Result<Plan, AppError> {
    let ln: Vec<String> = loudnorm.map(String::from).into_iter().collect();
    build_plan_tracks(p, o, infos, hw, output, &ln)
}

/// مثل build_plan، وloudnorm لكل مسار صوت ناتج بالترتيب (R3-F12: كل مسار بقياسه)
pub fn build_plan_tracks(
    p: &Preset,
    o: &ConvertOptions,
    infos: &[MediaInfo],
    hw: &[String],
    output: &Path,
    loudnorm: &[String],
) -> Result<Plan, AppError> {
    let first = infos.first().ok_or_else(|| AppError::new("badInput"))?;
    let merging = infos.len() > 1;
    // الحذف لملف واحد فقط (أوقاته من ذلك الملف)، ولا يصح مع نسخ بلا ترميز
    let owned;
    let o = if !o.cut.is_empty() && (merging || p.kind == PKind::Copy) {
        owned = ConvertOptions { cut: vec![], ..o.clone() };
        &owned
    } else {
        o
    };
    // نهاية قبل البداية أو عندها: كانت النهاية تُهمل فيُصدَّر من البداية إلى آخر الملف كله
    if let (Some(st), Some(e)) = (o.start.filter(|v| *v > 0.0), o.end)
        && e <= st + 1e-3
    {
        return Err(AppError::with_detail("badRange", format!("start {st:.3} ≥ end {e:.3}")));
    }
    let adjusted = preset_defaults(p, o);
    let o = adjusted.as_ref().unwrap_or(o);
    // بداية القص كما طلبها المستخدم: الصوت البديل يبدأ عندها، لا عند بداية البحث المبكر
    let user_start = o.start.filter(|v| *v > 0.0).unwrap_or(0.0);
    // البداية والنهاية على إطارات المصدر (on_frames)
    let grid = first.video.as_ref().filter(|_| !merging).and_then(|v| frame_grid(p, o, v));
    let framed = grid.and_then(|g| on_frames(o, g));
    let o = framed.as_ref().unwrap_or(o);
    let clip_start = o.start.filter(|v| *v > 0.0).unwrap_or(0.0);
    let lead = (!merging && matches!(p.kind, PKind::Video | PKind::Audio) && !o.no_lead)
        .then(|| seek_lead_on(o, &first.path, grid.map(|g| g.0)))
        .flatten();
    let o = lead.as_ref().unwrap_or(o);
    let s = |v: &[&str]| v.iter().map(|x| x.to_string()).collect::<Vec<String>>();
    // في فيديو بنهاية (‎-t‎ في آخر الأمر): صوت صيغة «صوت» بلا صورة لا يُمدّ، فلا شيء أقصر منه يوقفه
    let pad_replaced = o.replace_audio.is_some()
        && !merging
        && o.end.is_some_and(|e| e > o.start.unwrap_or(0.0))
        && p.kind == PKind::Video
        && first.video.is_some();

    let needs_video = matches!(p.kind, PKind::Video | PKind::Gif | PKind::Frame | PKind::Sequence);
    if needs_video && first.video.is_none() {
        return Err(AppError::new("noVideoStream"));
    }
    // في الدمج يكفي ملف واحد بصوت: البقية يُولَّد لها صمت (كان يُرفض إن كان الأول صامتًا)
    let no_audio = if merging {
        infos.iter().all(|i| i.audio.is_empty())
    } else {
        first.audio.is_empty()
    };
    if p.kind == PKind::Audio && no_audio && o.replace_audio.is_none() {
        return Err(AppError::new("noAudioStream"));
    }

    let start = o.start.filter(|v| *v > 0.0);
    let end = o.end.filter(|e| *e > start.unwrap_or(0.0));
    let total: f64 = infos.iter().map(|i| i.duration.unwrap_or(0.0)).sum();
    let speed = speed_of(o).unwrap_or(1.0);
    // للنسبة فقط: نهاية بعد آخر الملف (موضوع «حتى النهاية») كانت تُبقي النسبة دون 100% والوقت الباقي فوق صفر.
    // ‎-t‎ لا يُقص بها: مدة حاوية TS ملصوق أو VOB أقصر من الحقيقة
    let last = match end {
        Some(e) if total > 0.0 && !merging => e.min(total),
        Some(e) => e,
        None => total,
    };
    let removed: f64 = cut_ranges(o).iter().map(|(s, e)| e.min(last) - s).filter(|d| *d > 0.0).sum();
    let span = last - start.unwrap_or(0.0) - removed;
    let duration = (span / if p.kind == PKind::Copy { 1.0 } else { speed }).max(0.0);

    // الترجمة المحروقة والتايم كود يحتاجان التوقيت الأصلي بعد القص
    let keep_ts = !merging && start.is_some() && (o.subtitles.is_some() || o.timecode) && p.kind != PKind::Copy;
    let mut a = s(&["-hide_banner", "-nostdin", "-y"]);
    if keep_ts {
        // ‎-start_at_zero‎: التوقيت من بداية الملف لا من start_time الحاوية (TS وMTS وOBS تبدأ بعد صفر)،
        // وإلا انزاحت الترجمة والتايم كود وفترات الحذف بقدره
        a.extend(s(&["-copyts", "-start_at_zero"]));
    }

    // ---- المدخلات ----
    for info in infos {
        if !merging {
            if let Some(st) = start {
                a.extend(["-ss".into(), format!("{st:.3}")]);
            }
            if let Some(e) = end {
                a.extend(["-to".into(), format!("{e:.3}")]);
            }
        }
        a.extend(crate::tools::local_input(&info.path));
    }
    let mut next_input = infos.len();
    let replace_idx = o.replace_audio.as_ref().map(|path| {
        a.extend(crate::tools::local_input(path));
        next_input += 1;
        next_input - 1
    });
    let wm_idx = (p.kind == PKind::Video).then_some(()).and(o.watermark.as_ref()).map(|path| {
        a.extend(crate::tools::local_input(path));
        next_input += 1;
        next_input - 1
    });
    // ملفات بلا صوت داخل الدمج: نولّد صمتًا بنفس المدة
    let mut silent_idx = vec![None; infos.len()];
    if merging && !o.mute && replace_idx.is_none() {
        for (i, info) in infos.iter().enumerate() {
            if info.audio.is_empty() {
                a.extend(s(&[
                    "-f",
                    "lavfi",
                    "-t",
                    &format!("{:.3}", info.duration.unwrap_or(1.0)),
                    "-i",
                    "anullsrc=r=48000:cl=stereo",
                ]));
                silent_idx[i] = Some(next_input);
                next_input += 1;
            }
        }
    }
    // في الدمج: القص على الناتج (توقيته بعد تغيير السرعة)
    if merging {
        let k = if p.kind == PKind::Copy { 1.0 } else { speed };
        if let Some(st) = start {
            a.extend(["-ss".into(), format!("{:.3}", st / k)]);
        }
        if let Some(e) = end {
            a.extend(["-to".into(), format!("{:.3}", e / k)]);
        }
    }

    // ---- نسخ بلا ترميز ----
    if p.kind == PKind::Copy {
        if merging {
            return Err(AppError::new("mergeCopy"));
        }
        a.extend(s(&[
            "-map",
            "0:v?",
            "-map",
            "0:a?",
            "-c",
            "copy",
            "-avoid_negative_ts",
            "make_zero",
        ]));
        if o.mute {
            a.push("-an".into());
        }
        if p.ext != "mkv" {
            a.extend(s(&["-movflags", "+faststart"]));
        }
        push_split(&mut a, o, false);
        a.extend(s(&["-progress", "pipe:1", "-nostats"]));
        a.push(output.to_string_lossy().into_owned());
        return Ok(Plan {
            args: a,
            duration: span.max(0.0),
        });
    }

    let codec = codec_args(p, o, hw, first.video.as_ref());
    let mut graph: Vec<String> = Vec::new();
    let mut vlabel: Option<String> = None;
    let mut alabel: Option<String> = None;

    // ---- الدمج: توحيد المقاس والمعدل والصوت ثم concat ----
    if merging {
        let with_audio = !o.mute && replace_idx.is_none();
        (vlabel, alabel) = merge_graph(infos, needs_video, with_audio, &silent_idx, &mut graph)?;
    }

    // ---- فلاتر الصورة ----
    if needs_video {
        let v = first.video.as_ref().expect("checked");
        let src = vlabel.clone().map(|l| format!("[{l}]")).unwrap_or_else(|| "[0:v:0]".into());
        graph.push(video_graph(p, o, v, keep_ts, &src, &codec, wm_idx));
        vlabel = Some("vout".into());
    }

    // ---- فلاتر الصوت ----
    let wants_audio = matches!(p.kind, PKind::Video | PKind::Audio) && !o.mute;
    let tracks = source_tracks(o, infos);
    let ln = |i: usize| loudnorm.get(i).map(String::as_str);
    let opus = matches!(p.id, "webm" | "opus");
    let mut alabels: Vec<String> = Vec::new();
    // الحذف على شبكة إطارات الصورة إن كان في الناتج صورة، فيحذف الصوت المدة نفسها بالضبط
    let pic = first.video.as_ref().filter(|_| p.kind == PKind::Video);
    // الشبكة من بداية المقطع كما في الصورة (video_filters)
    let cuts = snapped_cuts(o, pic.and_then(|v| cut_rate(o, v)).map(|r| (rate_value(&r), start.unwrap_or(0.0))));
    let shift = keep_ts.then(|| pic.map(|v| keep_ts_shift(o, v)).unwrap_or(start.unwrap_or(0.0)));
    if wants_audio && keeps_all_audio(p, o, infos) {
        // كل مسار بفلاتره (القص والسرعة وتوحيد الصوت) وبعدد قنواته كما هو
        for i in 0..tracks {
            let out = format!("aout{i}");
            graph.push(audio_graph(o, &cuts, &format!("[0:a:{i}]"), shift, ln(i), opus, &out, None, None));
            alabels.push(out);
        }
    } else {
        let asrc = if !wants_audio {
            None
        } else if let Some(r) = replace_idx {
            Some(format!("[{r}:a:0]"))
        } else if let Some(l) = &alabel {
            Some(format!("[{l}]"))
        } else if o.mix_audio && tracks > 1 {
            // «ادمجها في مسار واحد»: بلا خفض للعلوّ (normalize=0)، كما يسمعها صاحب التسجيل معًا
            let layout = mix_layout(first.audio.iter().map(|t| t.channels).max().unwrap_or(2));
            let mut ins = String::new();
            for i in 0..tracks {
                graph.push(format!("[0:a:{i}]aformat=channel_layouts={layout}[m{i}]"));
                ins.push_str(&format!("[m{i}]"));
            }
            graph.push(format!("{ins}amix=inputs={tracks}:duration=longest:normalize=0[amix]"));
            Some("[amix]".to_string())
        } else if let Some(t) = o.audio_track.filter(|t| *t < first.audio.len()) {
            // مرور القياس لمسار بعينه
            Some(format!("[0:a:{t}]"))
        } else if !first.audio.is_empty() {
            Some("[0:a:0]".to_string())
        } else {
            None
        };
        if let Some(src) = asrc {
            // الصوت البديل يبدأ من صفر الناتج (بداية القص) لا بتوقيت المصدر: الحذف عليه بأوقات من بداية القص
            let own = shift.filter(|_| replace_idx.is_none());
            // الصوت البديل (ملف المستخدم، أو الصوت وحده بعد إزالة الموسيقى) يبدأ عند بداية القص المطلوبة:
            // فترة البحث المبكر في TS ليست فيه، فتُحذف منه فترات المستخدم فقط ومن بدايته هو
            let (acuts, aoff) = if replace_idx.is_some() {
                let mut c: Vec<(f64, f64)> = cuts
                    .iter()
                    .filter(|(_, e)| *e > user_start)
                    .map(|(s, e)| (s.max(user_start), *e))
                    .collect();
                // البداية انتقلت إلى أول إطار (on_frames): ما قبله من الصوت البديل يُحذف معه
                if clip_start > user_start + 1e-4 {
                    c.push((user_start, clip_start));
                }
                (merge_ranges(c), user_start)
            } else {
                (cuts.clone(), 0.0)
            };
            // الصوت البديل بمعدل عينات الملف نفسه: صوت «إزالة الموسيقى» يخرج من النموذج 44.1kHz، فكان
            // مقطع الريل بلا موسيقى 44.1kHz وبجانبه مقاطع الباقة الأخرى 48kHz
            let rate = first
                .audio
                .first()
                .map(|a| a.sample_rate)
                .filter(|r| replace_idx.is_some() && p.kind == PKind::Video && *r >= 8000);
            let mut g = audio_graph(
                o,
                &acuts,
                &src,
                own,
                ln(0),
                opus,
                "aout",
                (replace_idx.is_some()).then_some(aoff),
                rate,
            );
            // الصوت البديل بنهاية: يُمدّ بصمت فتحدد الصورة نهاية الناتج (‎-t‎ و‎-shortest‎)، بدل أن يقطعها
            // ‎-shortest‎ عند آخر عينة منه (صوت أقصر ببضع عينات، أو ينتهي قبل نهاية المقطع، كان يُسقط آخر إطار)
            if pad_replaced {
                g.truncate(g.len() - "[aout]".len());
                g.push_str(",apad[aout]");
            }
            graph.push(g);
            alabels.push("aout".to_string());
        }
    }

    if !graph.is_empty() {
        a.extend(["-filter_complex".into(), graph.join(";")]);
    }
    if let Some(v) = &vlabel {
        a.extend(["-map".into(), format!("[{v}]")]);
    }
    for al in &alabels {
        a.extend(["-map".into(), format!("[{al}]")]);
    }
    // مع apad: الصوت لا ينتهي، فالصورة (المقطوعة بـ ‎-t‎) هي الأقصر وتحدد النهاية، حتى لو امتدت النهاية
    // المطلوبة بعد آخر الملف
    if replace_idx.is_some() {
        a.push("-shortest".into());
    }

    match p.kind {
        PKind::Video => {
            a.extend(codec);
            a.extend(s(&["-fps_mode", "cfr"]));
            if alabels.is_empty() {
                a.push("-an".into());
            }
        }
        PKind::Audio => {
            a.extend(codec);
            a.push("-vn".into());
        }
        PKind::Gif => a.extend(s(&["-loop", "0"])),
        PKind::Frame => a.extend(s(&["-frames:v", "1", "-update", "1"])),
        PKind::Sequence => a.extend(s(&["-start_number", "1"])),
        _ => {}
    }
    // قص يبدأ قبل أول إطار (صورة تبدأ بعد 0.64 ث): ‎-to‎ يُحسب من أول إطار فيطول الفيديو عن الصوت.
    // وفي TS تمتد الصورة بعد ‎-to‎. المدة المطلوبة حدٌّ للناتج، محسوبة بحدود الحذف على الإطارات
    let (lo, hi) = (start.unwrap_or(0.0), end.unwrap_or(total));
    let kept = hi - lo - cuts.iter().map(|(s, e)| e.min(hi) - s.max(lo)).filter(|d| *d > 0.0).sum::<f64>();
    // الحذف يغطي المقطع كله: خطأ واضح بدل «Output file is empty» من FFmpeg بعد بدء الترميز
    if !merging && !o.cut.is_empty() && hi > lo && kept < 0.02 && matches!(p.kind, PKind::Video | PKind::Audio) {
        return Err(AppError::new("nothingLeft"));
    }
    let cap = kept / speed;
    // مع نهاية فقط: بلاها تُحسب من مدة الحاوية، وهي في TS ملصوق أو VOB أقصر من الحقيقة فيُقطع الناتج
    if !merging && end.is_some() && cap > 0.0 && matches!(p.kind, PKind::Video | PKind::Audio) {
        a.extend(["-t".into(), format!("{:.3}", cap + 0.001)]);
    }
    push_split(&mut a, o, true);
    a.extend(s(&["-progress", "pipe:1", "-nostats"]));
    a.push(output.to_string_lossy().into_owned());
    let duration = if p.kind == PKind::Frame { 0.0 } else { duration };
    Ok(Plan { args: a, duration })
}

/// ما يعنيه الـ Preset ولم يُختر صراحة: «عمودي» يقتص إلى 9:16 كما يقول وصفه (كان يصغّر فقط فيبقى 16:9)
pub(super) fn preset_defaults(p: &Preset, o: &ConvertOptions) -> Option<ConvertOptions> {
    // «الأصلي» يصل نصًّا ("original") فيُحترم: None فقط = لم يُختر شيء
    (p.id == "vertical" && o.aspect.is_none()).then(|| ConvertOptions {
        aspect: Some("9:16".into()),
        ..o.clone()
    })
}

/// حاويات بلا فهرس (TS وMTS من الهاتف والكاميرا، MPEG-PS): ‎-ss‎ على المدخل يقع على أول إطار مفتاحي
/// بعد الوقت المطلوب، فقص من الثانية 2 في ملف إطاره المفتاحي كل 10 ث كان يبدأ صورته من 8.65 (مجمّدة
/// أو أقصر من الصوت). نبحث قبله بـ 15 ث ونحذف الزيادة بدقة الإطار، كأي فترة محذوفة
#[cfg(test)]
pub(super) fn seek_lead(o: &ConvertOptions, path: &str) -> Option<ConvertOptions> {
    seek_lead_on(o, path, None)
}

/// حاويات بلا فهرس: ‎-ss‎ على المدخل فيها يقع على أول إطار مفتاحي بعد الوقت (seek_lead)
pub(crate) fn needs_lead(path: &str) -> bool {
    let ext = Path::new(path)
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_lowercase)
        .unwrap_or_default();
    matches!(ext.as_str(), "ts" | "mts" | "m2ts" | "m2t" | "mpg" | "mpeg" | "vob")
}

/// seek_lead، ونقطة البحث على شبكة إطارات المصدر إن عُرف معدله (rate): الزيادة عدد صحيح من الإطارات،
/// وبداية قبل 15 ث تبحث إلى أول نقطة على الشبكة بعد صفر الملف بدل صفر الملف نفسه (كانت الشبكة من الصفر
/// وأول إطار في TS يقع في منتصفها، فيتأخر كل إطار عن صوته نصف إطار)
pub(super) fn seek_lead_on(o: &ConvertOptions, path: &str, rate: Option<f64>) -> Option<ConvertOptions> {
    const LEAD: f64 = 15.0;
    let st = o.start.filter(|v| *v > 0.0)?;
    if o.end.is_some_and(|e| e <= st) || !needs_lead(path) || !o.split_at.is_empty() {
        return None;
    }
    let from = match rate.filter(|r| *r > 0.0) {
        Some(r) => st - (st * r + 1e-6).floor().min((LEAD * r).round()) / r,
        None => (st - LEAD).max(0.0),
    };
    let mut cut = o.cut.clone();
    cut.push([from, st]);
    Some(ConvertOptions {
        start: (from > 0.0005).then_some(from),
        cut,
        ..o.clone()
    })
}

/// الفترات المحذوفة داخل [البداية، النهاية]، مرتبة ومدموجة، بثواني المصدر
pub(super) fn cut_ranges(o: &ConvertOptions) -> Vec<(f64, f64)> {
    let lo = o.start.filter(|v| *v > 0.0).unwrap_or(0.0);
    let hi = o.end.filter(|e| *e > lo).unwrap_or(f64::INFINITY);
    let mut r: Vec<(f64, f64)> = o
        .cut
        .iter()
        .filter(|[s, e]| s.is_finite() && e.is_finite())
        .map(|[s, e]| (s.max(lo), e.min(hi)))
        .filter(|(s, e)| e - s > 0.01)
        .collect();
    r.sort_by(|x, y| x.0.partial_cmp(&y.0).unwrap());
    let mut out: Vec<(f64, f64)> = Vec::new();
    for (s, e) in r {
        match out.last_mut() {
            Some(last) if s <= last.1 => last.1 = last.1.max(e),
            _ => out.push((s, e)),
        }
    }
    out
}

/// تعبير select/aselect الذي يُسقط الفترات المحذوفة. `t` بتوقيت المصدر مع -copyts، وإلا من بداية القص
/// فترات الحذف بثواني المصدر، وحدودها على إطارات الصورة (grid = المعدل بعد fps، والإطار k عند
/// off + k/المعدل). بلا ذلك كان كل حذف يُسقط من الصورة إطارًا زائدًا تقريبًا (حد لا يقع على إطار،
/// وbetween يشمل الطرفين) بينما يحذف الصوت المدة كما هي: فرق يتراكم (~35ms مع كل حذف، 0.35 ث بعد عشرة)
/// كل حد كان يُقرّب إلى أقرب إطار وحده، فيتراكم فرق المحذوف: بعد 15 حذفًا في مقطع حقيقي خرج أطول بـ 139ms،
/// وبعد 20 تأخرت الصورة عن أوقات الترجمة (التي تحسبها الواجهة من الحدود كما هي) 132ms. الآن بداية الحذف
/// على أقرب إطار، ونهايته بحيث يبقى مجموع المحذوف على الشبكة قريبًا من المطلوب بأقل من نصف إطار
pub(super) fn snapped_cuts(o: &ConvertOptions, grid: Option<(f64, f64)>) -> Vec<(f64, f64)> {
    let r = cut_ranges(o);
    let Some((rate, off)) = grid.filter(|(rate, _)| *rate > 0.0) else {
        return r;
    };
    let frame = |t: f64| (t - off) * rate;
    let (mut asked, mut taken) = (0.0f64, 0.0f64);
    let mut out = Vec::new();
    for (i, &(s, e)) in r.iter().enumerate() {
        asked += frame(e) - frame(s);
        let a = frame(s).round();
        let mut b = a + (asked - taken).round();
        // لا يدخل الإطار الأول من الحذف التالي
        if let Some(&(next, _)) = r.get(i + 1) {
            b = b.min(frame(next).round());
        }
        if b > a {
            taken += b - a;
            out.push((a / rate + off, b / rate + off));
        }
    }
    out
}

/// فترات مرتبة بلا تداخل
pub(super) fn merge_ranges(mut r: Vec<(f64, f64)>) -> Vec<(f64, f64)> {
    r.retain(|(s, e)| s.is_finite() && e.is_finite() && e > s);
    r.sort_by(|x, y| x.0.total_cmp(&y.0));
    let mut out: Vec<(f64, f64)> = Vec::new();
    for (s, e) in r {
        match out.last_mut() {
            Some(last) if s <= last.1 => last.1 = last.1.max(e),
            _ => out.push((s, e)),
        }
    }
    out
}

/// شرط select للصورة: الإطارات بين حدين على الشبكة تُحذف. الحد قبل الإطار بنصف إطار، فلا يقع
/// إطار على الحد بالضبط: يُحذف من الإطارات عدد يساوي المدة تمامًا
pub(super) fn video_cut_expr(cuts: &[(f64, f64)], rate: Option<f64>, off: f64) -> Option<String> {
    if cuts.is_empty() {
        return None;
    }
    let h = rate.filter(|r| *r > 0.0).map(|r| 0.5 / r).unwrap_or(0.0);
    let parts: Vec<String> = cuts
        .iter()
        .map(|(s, e)| format!("between(t,{:.4},{:.4})", s - off - h, e - off - h))
        .collect();
    Some(format!("not({})", parts.join("+")))
}

/// شرط aselect للصوت بالحدود نفسها، نصف مفتوح [s, e): يُقطَّع الصوت قبله إلى قطع صغيرة (asetnsamples)
/// فلا يُحذف أو يبقى منه عند كل حد أكثر من 5ms
pub(super) fn audio_cut_expr(cuts: &[(f64, f64)], off: f64) -> Option<String> {
    if cuts.is_empty() {
        return None;
    }
    let parts: Vec<String> = cuts
        .iter()
        .map(|(s, e)| format!("gte(t,{:.4})*lt(t,{:.4})", s - off, e - off))
        .collect();
    Some(format!("not({})", parts.join("+")))
}

/// التقسيم عند أوقات محددة (مثلًا عند المشاهد المكتشفة)
pub(super) fn push_split(a: &mut Vec<String>, o: &ConvertOptions, reencode: bool) {
    let mut times: Vec<f64> = o.split_at.iter().copied().filter(|t| t.is_finite() && *t > 0.0).collect();
    if times.is_empty() {
        return;
    }
    times.sort_by(|x, y| x.partial_cmp(y).unwrap());
    let st = o.start.unwrap_or(0.0);
    let list = times
        .iter()
        .map(|t| format!("{:.3}", (t - st).max(0.0)))
        .collect::<Vec<_>>()
        .join(",");
    if reencode {
        // إطار مفتاحي عند كل نقطة قص = قص دقيق
        a.extend(["-force_key_frames".into(), list.clone()]);
    }
    a.extend([
        "-f".into(),
        "segment".into(),
        "-segment_times".into(),
        list,
        "-reset_timestamps".into(),
        "1".into(),
    ]);
}

/// الدمج: كل مقطع بمقاس الأول ومعدله وصوت 48kHz ستيريو، ثم concat. يعيد تسميتي الصورة والصوت
fn merge_graph(
    infos: &[MediaInfo],
    needs_video: bool,
    with_audio: bool,
    silent_idx: &[Option<usize>],
    graph: &mut Vec<String>,
) -> Result<(Option<String>, Option<String>), AppError> {
    let first = &infos[0];
    let v0 = first.video.as_ref();
    let (tw, th) = v0.map(|v| (even(v.width as f64), even(v.height as f64))).unwrap_or((1920, 1080));
    // معدل متغيّر (هاتف): أقرب معدل قياسي كما في الملف الواحد، لا متوسطه (29.87)
    let fps = match v0 {
        Some(v) if v.vfr => v.fps.map(|f| standard_fps(f).to_string()).unwrap_or_else(|| exact_fps(30.0)),
        _ => exact_fps(v0.and_then(|v| v.fps).unwrap_or(30.0)),
    };
    let mut pads = String::new();
    for (i, info) in infos.iter().enumerate() {
        if needs_video {
            if info.video.is_none() {
                return Err(AppError::with_param("noVideoStream", info.name.clone(), info.path.clone()));
            }
            graph.push(format!(
                "[{i}:v:0]scale={tw}:{th}:force_original_aspect_ratio=decrease,pad={tw}:{th}:(ow-iw)/2:(oh-ih)/2,setsar=1,fps={fps},format=yuv420p[mv{i}]"
            ));
            pads.push_str(&format!("[mv{i}]"));
        }
        if with_audio {
            let src = silent_idx[i].map(|k| format!("[{k}:a]")).unwrap_or_else(|| format!("[{i}:a:0]"));
            graph.push(format!("{src}aresample=48000,aformat=channel_layouts=stereo[ma{i}]"));
            pads.push_str(&format!("[ma{i}]"));
        }
    }
    let vflag = if needs_video { 1 } else { 0 };
    let aflag = if with_audio { 1 } else { 0 };
    let mut outs = String::new();
    let (mut vlabel, mut alabel) = (None, None);
    if needs_video {
        outs.push_str("[cv]");
        vlabel = Some("cv".into());
    }
    if with_audio {
        outs.push_str("[ca]");
        alabel = Some("ca".into());
    }
    graph.push(format!("{pads}concat=n={}:v={vflag}:a={aflag}{outs}", infos.len()));
    Ok((vlabel, alabel))
}

/// سلسلة فلاتر الصورة من `src` إلى [vout]: فلاتر الخيارات، ثم لوحة الألوان للـ GIF
/// أو العلامة المائية وصيغة البكسل التي يحتاجها المشفّر
pub(super) fn video_graph(
    p: &Preset,
    o: &ConvertOptions,
    v: &VideoInfo,
    keep_ts: bool,
    src: &str,
    codec: &[String],
    wm_idx: Option<usize>,
) -> String {
    // بعد الدمج صارت كل المقاطع بمقاس المقطع الأول
    let mut chain = video_filters(p, o, v, keep_ts);
    let (ow, _oh) = output_dims(v.width, v.height, o, default_short(p));
    match p.kind {
        PKind::Gif => {
            let fps = o.fps.as_deref().and_then(fps_expr).unwrap_or("15");
            chain.retain(|f| !f.starts_with("fps="));
            chain.push(format!("fps={fps}"));
            let pre = chain.join(",");
            format!("{src}{pre},split[g1][g2];[g1]palettegen=stats_mode=diff[pal];[g2][pal]paletteuse=dither=sierra2_4a[vout]")
        }
        _ => {
            let mut post: Vec<String> = Vec::new();
            if let Some(pix) = final_pix(codec) {
                post.push(format!("format={pix}"));
            }
            let pre = if chain.is_empty() { "null".to_string() } else { chain.join(",") };
            if let Some(wi) = wm_idx {
                let ww = even(ow as f64 * 0.16);
                let pos = overlay_pos(o.watermark_pos.as_deref());
                let post = if post.is_empty() { "null".to_string() } else { post.join(",") };
                format!(
                    "{src}{pre}[base];[{wi}:v]scale={ww}:-1,format=rgba,colorchannelmixer=aa=0.9[wm];[base][wm]overlay={pos}:format=auto,{post}[vout]"
                )
            } else {
                let all: Vec<String> = std::iter::once(pre).chain(post).collect();
                format!("{src}{}[vout]", all.join(","))
            }
        }
    }
}

/// سلسلة فلاتر الصوت من `src` إلى [out]: تصفير التوقيت بعد القص، والسرعة، وتوحيد الصوت
/// cuts: فترات الحذف بثواني المصدر (على شبكة الصورة، snapped_cuts). shift: مع ‎-copyts‎ ما يُطرح
/// من توقيت المصدر (keep_ts_shift، كما في الصورة)، وإلا None والتوقيت من بداية القص أصلًا
#[allow(clippy::too_many_arguments)]
fn audio_graph(
    o: &ConvertOptions,
    cuts: &[(f64, f64)],
    src: &str,
    shift: Option<f64>,
    loudnorm: Option<&str>,
    opus: bool,
    out: &str,
    origin: Option<f64>,
    rate: Option<u32>,
) -> String {
    let mut af: Vec<String> = Vec::new();
    if let Some(r) = rate {
        af.push(format!("aresample={r}"));
    }
    let st = origin.unwrap_or_else(|| o.start.filter(|v| *v > 0.0).unwrap_or(0.0));
    if let Some(sh) = shift {
        // بداية القص نفسها التي تُطرح من الصورة، لا أول عينة: كانا يُصفَّران كلٌّ على حدة فيفترقان
        af.push(format!("asetpts=PTS-{sh:.4}/TB"));
    }
    let e = audio_cut_expr(cuts, shift.unwrap_or(st));
    if e.is_some() || shift.is_some() {
        // كالصورة (fps:start_time): العينات من بداية المدى، وما قبل أول عينة صمت، فلا يُرقَّم صوت يبدأ متأخرًا من صفر
        af.push("aresample=async=1:first_pts=0".into());
    }
    if let Some(e) = e {
        af.push(format!("asetnsamples=n=256:p=0,aselect='{e}',asetpts=N/SR/TB"));
    }
    if let Some(sp) = speed_of(o) {
        af.extend(atempo_chain(sp));
    }
    if let Some(ln) = loudnorm {
        af.push(ln.to_string());
        // loudnorm يرفع معدل العينة لـ 192kHz داخليًا؛ نرجعه لمعدل المونتاج
        af.push("aresample=48000".to_string());
    }
    // libopus يرفض 5.1(side) (صوت AC3/DTS في MKV، وبعض الكاميرات): «Invalid channel layout» ويفشل التحويل
    if opus {
        af.push("aformat=channel_layouts=7.1|6.1|5.1|5.0|quad|3.0|stereo|mono".into());
    }
    if af.is_empty() {
        af.push("anull".into());
    }
    format!("{src}{}[{out}]", af.join(","))
}

#[cfg(test)]
mod frame_tests {
    use super::*;

    fn opts(start: Option<f64>, end: Option<f64>, cut: Vec<[f64; 2]>) -> ConvertOptions {
        ConvertOptions {
            start,
            end,
            cut,
            ..Default::default()
        }
    }

    #[test]
    fn cuts_keep_the_removed_total_within_half_a_frame() {
        // 30 فترة حدودها بين الإطارات: التقريب المستقل كان يجمع خطأ يصل إلى عشرات الإطارات
        let cut: Vec<[f64; 2]> = (0..30).map(|i| [3.0 + i as f64 * 1.37, 3.0 + i as f64 * 1.37 + 0.513]).collect();
        let o = opts(None, None, cut);
        let (r, off) = (25.0, 0.64);
        let asked: f64 = cut_ranges(&o).iter().map(|(s, e)| e - s).sum();
        let got = snapped_cuts(&o, Some((r, off)));
        let mut removed = 0.0;
        let mut last = f64::MIN;
        for (s, e) in &got {
            for t in [s, e] {
                let f = (t - off) * r;
                assert!((f - f.round()).abs() < 1e-6, "{t} off the grid");
            }
            assert!(*s >= last, "overlap");
            last = *e;
            removed += e - s;
            // المحذوف حتى هنا قريب من المطلوب حتى هنا
        }
        assert!((removed - asked).abs() <= 0.5 / r + 1e-9, "{removed} vs {asked}");
    }

    #[test]
    fn clip_starts_on_the_next_source_frame() {
        // أول إطار عند 0.64، 25 إطارًا: 2.1 بين إطارين ← 2.12، والنهاية بعدد صحيح من الإطارات
        let o = on_frames(&opts(Some(2.1), Some(44.9), vec![[5.0, 6.0]]), (25.0, 0.64)).unwrap();
        assert_eq!(o.start, Some(2.12));
        assert!((o.end.unwrap() - 44.92).abs() < 1e-9, "{:?}", o.end);
        // 29.97: ‎-ss‎ مقطوع لأسفل إلى الملّي ثانية فلا يتجاوز الإطار
        let o = on_frames(&opts(Some(1.0), None, vec![]), (30000.0 / 1001.0, 0.0)).unwrap();
        assert_eq!(o.start, Some(1.001));
        // بلا بداية مع حذف: أول نقطة على الشبكة بعد صفر الملف (أول إطار TS عند 0.53)
        let o = on_frames(&opts(None, None, vec![[5.0, 6.0]]), (25.0, 0.53)).unwrap();
        assert_eq!(o.start, Some(0.01));
        assert!(on_frames(&opts(None, None, vec![]), (25.0, 0.53)).is_none());
    }

    #[test]
    fn lead_is_whole_frames_and_lands_on_the_grid_near_zero() {
        let o = opts(Some(30.0), Some(40.0), vec![]);
        let l = seek_lead_on(&o, "a.ts", Some(25.0)).unwrap();
        assert_eq!((l.start, l.cut.clone()), (Some(15.0), vec![[15.0, 30.0]]));
        let l = seek_lead_on(&opts(Some(2.1), None, vec![]), "a.mts", Some(25.0)).unwrap();
        assert!((l.start.unwrap() - 0.02).abs() < 1e-9, "{:?}", l.start);
        assert!(seek_lead_on(&o, "a.mp4", Some(25.0)).is_none());
    }

    #[test]
    fn own_rate_survives_cuts() {
        let v = |fps: f64, vfr: bool| VideoInfo {
            codec: "h264".into(),
            profile: None,
            width: 1280,
            height: 720,
            fps: Some(fps),
            vfr,
            pix_fmt: "yuv420p".into(),
            bit_depth: 8,
            hdr: false,
            interlaced: false,
            start: 0.0,
        };
        let o = ConvertOptions::default();
        assert_eq!(cut_rate(&o, &v(15.0, false)).map(|r| rate_value(&r)), Some(15.0));
        assert_eq!(cut_rate(&o, &v(120.0, false)).map(|r| rate_value(&r)), Some(120.0));
        assert_eq!(cut_rate(&o, &v(28.7, true)).as_deref(), Some(standard_fps(28.7)));
    }

    #[test]
    fn long_graph_goes_to_a_file() {
        let dir = std::env::temp_dir().join(format!("khama-graph-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let short: Vec<String> = ["-i", "a.mp4", "-filter_complex", "[0:v]null[v]", "o.mp4"]
            .map(String::from)
            .to_vec();
        assert_eq!(graph_to_file(&short, &dir, "g.txt").unwrap(), short);
        let long_graph = "x".repeat(INLINE_GRAPH_MAX + 1);
        let long: Vec<String> = vec!["-filter_complex".into(), long_graph.clone(), "o.mp4".into()];
        let out = graph_to_file(&long, &dir, "g.txt").unwrap();
        assert_eq!(out, vec!["-/filter_complex".to_string(), "g.txt".into(), "o.mp4".into()]);
        assert_eq!(std::fs::read_to_string(dir.join("g.txt")).unwrap(), long_graph);
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn clip(dur: f64) -> MediaInfo {
        MediaInfo {
            path: "in.mp4".into(),
            name: "in.mp4".into(),
            size: 1,
            duration: Some(dur),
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
            audio: vec![AudioInfo {
                codec: "aac".into(),
                channels: 2,
                sample_rate: 48000,
            }],
            subtitles: 0,
            thumbnail: None,
            issues: vec![],
            location: vec![],
            created: None,
        }
    }

    #[test]
    fn end_before_start_is_an_error() {
        let p = preset("edit_h264").unwrap();
        let e = build_plan(
            &p,
            &opts(Some(20.0), Some(10.0), vec![]),
            &[clip(60.0)],
            &[],
            Path::new("o.mp4"),
            None,
        );
        assert_eq!(e.err().map(|e| e.code), Some("badRange"));
        assert!(build_plan(&p, &opts(None, Some(10.0), vec![]), &[clip(60.0)], &[], Path::new("o.mp4"), None).is_ok());
    }

    /// الصوت البديل بنهاية يُمدّ بصمت (الصورة تحدد النهاية)، والنسبة لا تتجاوز آخر الملف
    #[test]
    fn replaced_audio_is_padded_and_progress_stops_at_the_file_end() {
        let p = preset("edit_h264").unwrap();
        let o = ConvertOptions {
            replace_audio: Some("stem.wav".into()),
            ..opts(Some(40.0), Some(60.0), vec![])
        };
        let plan = build_plan(&p, &o, &[clip(48.0)], &[], Path::new("o.mp4"), None).unwrap();
        let s = plan.args.join(" ");
        assert!(s.contains(",apad[aout]") && s.contains("-shortest"), "{s}");
        assert!((plan.duration - 8.0).abs() < 1e-6, "{}", plan.duration);
        // بلا نهاية: كما كان
        let o = ConvertOptions { end: None, ..o };
        let s = build_plan(&p, &o, &[clip(48.0)], &[], Path::new("o.mp4"), None)
            .unwrap()
            .args
            .join(" ");
        assert!(!s.contains("apad") && s.contains("-shortest"), "{s}");
    }

    #[test]
    fn merged_ranges_do_not_overlap() {
        assert_eq!(merge_ranges(vec![(3.0, 4.0), (1.0, 2.0), (1.5, 3.0), (5.0, 5.0)]), vec![(1.0, 4.0)]);
    }
}
