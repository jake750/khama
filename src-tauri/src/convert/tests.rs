use super::*;

#[test]
fn calibrated_quality_interpolates_and_falls_back() {
    // unmeasured encoders keep the previous rule
    assert_eq!(calibrated_quality("h264_nvenc", 18), 19);
    for (enc, table) in [("h264_qsv", QSV_H264), ("hevc_qsv", QSV_HEVC)] {
        // the table points are reproduced, and the mapping never decreases
        for &(c, q) in table {
            assert_eq!(calibrated_quality(enc, c as u32), q.round() as u32);
        }
        let mut prev = 0;
        for crf in 10..40 {
            let q = calibrated_quality(enc, crf);
            assert!(q >= prev, "{enc}: q({crf}) = {q} < {prev}");
            prev = q;
        }
    }
}

fn video(w: u32, h: u32) -> MediaInfo {
    MediaInfo {
        path: "in.mp4".into(),
        name: "in.mp4".into(),
        size: 1,
        duration: Some(60.0),
        container: "mov,mp4".into(),
        bitrate: None,
        video: Some(VideoInfo {
            codec: "h264".into(),
            profile: None,
            width: w,
            height: h,
            fps: Some(30.0),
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

fn joined(plan: &Plan) -> String {
    plan.args.join(" ")
}

#[test]
fn vertical_crop_dims() {
    let o = ConvertOptions {
        aspect: Some("9:16".into()),
        ..Default::default()
    };
    assert_eq!(output_dims(1920, 1080, &o, Some(1080)), (608, 1080));
    let o = ConvertOptions {
        aspect: Some("9:16".into()),
        size: Some(1080),
        ..Default::default()
    };
    assert_eq!(output_dims(1920, 1080, &o, None), (1080, 1920));
}

#[test]
fn prores_plan() {
    let p = preset("prores_hq").unwrap();
    let plan = build_plan(&p, &ConvertOptions::default(), &[video(1920, 1080)], &[], Path::new("o.mov"), None).unwrap();
    let s = joined(&plan);
    assert!(s.contains("-c:v prores_aw -profile:v 3"));
    assert!(s.contains("-c:a pcm_s16le"));
    assert!(s.contains("format=yuv422p10le"));
    assert_eq!(plan.duration, 60.0);
}

#[test]
fn trim_and_speed() {
    let p = preset("edit_h264").unwrap();
    let o = ConvertOptions {
        start: Some(10.0),
        end: Some(30.0),
        speed: Some(2.0),
        ..Default::default()
    };
    let plan = build_plan(&p, &o, &[video(1920, 1080)], &[], Path::new("o.mp4"), None).unwrap();
    let s = joined(&plan);
    assert!(s.contains("-ss 10.000 -to 30.000 -protocol_whitelist file,crypto,data -i in.mp4"));
    assert!(s.contains("setpts=PTS/2.0000"));
    assert!(s.contains("atempo=2"));
    assert_eq!(plan.duration, 10.0);
}

#[test]
fn hw_encoder_used_when_available() {
    let p = preset("edit_h264").unwrap();
    let o = ConvertOptions {
        hw: true,
        ..Default::default()
    };
    let plan = build_plan(&p, &o, &[video(1920, 1080)], &["h264_qsv".into()], Path::new("o.mp4"), None).unwrap();
    assert!(joined(&plan).contains("-c:v h264_qsv"));
}

#[test]
fn audio_only_rejects_video_preset() {
    let mut m = video(1, 1);
    m.video = None;
    let p = preset("prores_422").unwrap();
    assert!(build_plan(&p, &ConvertOptions::default(), &[m], &[], Path::new("o"), None).is_err());
}

#[test]
fn atempo_ranges() {
    // حاصل ضرب السرعات = المطلوب، وكل واحدة ضمن 0.5–2
    for want in [4.0, 0.25, 3.0, 0.3, 1.5] {
        let chain = atempo_chain(want);
        let prod: f64 = chain.iter().map(|a| a[7..].parse::<f64>().unwrap()).product();
        assert!((prod - want).abs() < 1e-3, "{want}: {chain:?}");
        assert!(chain.iter().all(|a| (0.5..=2.0).contains(&a[7..].parse::<f64>().unwrap())));
    }
    assert!(atempo_chain(1.0).is_empty());
}

#[test]
fn markers() {
    let log = "[blackdetect @ 0x1] black_start:0 black_end:1.52 black_duration:1.52\n\
                   [silencedetect @ 0x2] silence_start: 3.5\n[silencedetect @ 0x2] silence_end: 4.75 | silence_duration: 1.25\n\
                   [Parsed_showinfo_2 @ 0x3] n:   0 pts:  12345 pts_time:4.115   duration:1";
    assert_eq!(parse_markers("detect_black", log), vec![[0.0, 1.52]]);
    assert_eq!(parse_markers("detect_silence", log), vec![[3.5, 4.75]]);
    assert_eq!(parse_markers("detect_scenes", log), vec![[4.115, 4.115]]);
}

#[test]
fn cut_ranges_merge_and_offset() {
    let o = ConvertOptions {
        start: Some(2.0),
        end: Some(20.0),
        cut: vec![[5.0, 6.0], [1.0, 3.0], [5.5, 7.0], [19.0, 25.0], [8.0, 8.001]],
        ..Default::default()
    };
    assert_eq!(cut_ranges(&o), vec![(2.0, 3.0), (5.0, 7.0), (19.0, 20.0)]);
    // بلا صورة: الحدود كما هي، والصوت نصف مفتوح من بداية القص
    let c = snapped_cuts(&o, None);
    assert_eq!(
        audio_cut_expr(&c, 2.0).unwrap(),
        "not(gte(t,0.0000)*lt(t,1.0000)+gte(t,3.0000)*lt(t,5.0000)+gte(t,17.0000)*lt(t,18.0000))"
    );
    assert!(audio_cut_expr(&snapped_cuts(&ConvertOptions::default(), None), 0.0).is_none());
}

#[test]
fn cuts_snap_to_frames_so_sound_and_picture_drop_the_same() {
    let o = ConvertOptions {
        cut: vec![[3.0, 5.0], [1.479, 2.201]],
        ..Default::default()
    };
    let c = snapped_cuts(&o, Some((25.0, 0.0)));
    assert_eq!(c, vec![(1.48, 2.2), (3.0, 5.0)]);
    // الحد قبل الإطار بنصف إطار: [3,5] يُسقط 50 إطارًا (2.00 ث) لا 51
    assert_eq!(
        video_cut_expr(&c, Some(25.0), 0.0).unwrap(),
        "not(between(t,1.4600,2.1800)+between(t,2.9800,4.9800))"
    );
    let p = preset("edit_h264").unwrap();
    let s = joined(&build_plan(&p, &o, &[video(1920, 1080)], &[], Path::new("o.mp4"), None).unwrap());
    assert!(
        s.contains("fps=30:start_time=0.000,select='not(between(t,1.4500,2.1833)+between(t,2.9833,4.9833))'"),
        "{s}"
    );
    assert!(
        s.contains("asetnsamples=n=256:p=0,aselect='not(gte(t,1.4667)*lt(t,2.2000)+gte(t,3.0000)*lt(t,5.0000))'"),
        "{s}"
    );
}

#[test]
fn subtitles_trim_shifts_sound_and_picture_by_the_same_start() {
    let p = preset("edit_h264").unwrap();
    let o = ConvertOptions {
        start: Some(0.3),
        end: Some(8.0),
        subtitles: Some("sub.srt".into()),
        ..Default::default()
    };
    let s = joined(&build_plan(&p, &o, &[video(1920, 1080)], &[], Path::new("o.mp4"), None).unwrap());
    // 0.3 على شبكة 30 إطارًا = 0.3 بالضبط: الطرح نفسه للاثنين، لا أول إطار وأول عينة كلٌّ على حدة
    assert!(s.contains("setpts=PTS-0.3000/TB,fps=30:start_time=0"), "{s}");
    assert!(s.contains("asetpts=PTS-0.3000/TB,aresample=async=1:first_pts=0"), "{s}");
    assert!(!s.contains("STARTPTS"), "{s}");
    assert!(s.contains(" -t 7.701 "), "{s}");
}

#[test]
fn speed_drops_frames_inside_the_graph() {
    let p = preset("edit_h264").unwrap();
    let o = ConvertOptions {
        speed: Some(1.5),
        ..Default::default()
    };
    let s = joined(&build_plan(&p, &o, &[video(1920, 1080)], &[], Path::new("o.mp4"), None).unwrap());
    assert!(s.contains("setpts=PTS/1.5000,fps=30"), "{s}");
}

#[test]
fn vertical_crops_to_nine_sixteen_and_ts_seeks_early() {
    let p = preset("vertical").unwrap();
    let s = joined(&build_plan(&p, &ConvertOptions::default(), &[video(1920, 1080)], &[], Path::new("o.mp4"), None).unwrap());
    assert!(s.contains("crop="), "{s}");
    let chosen = ConvertOptions {
        aspect: Some("1:1".into()),
        ..Default::default()
    };
    assert!(preset_defaults(&p, &chosen).is_none());

    // TS: البحث قبل البداية بـ 15 ث، والزيادة تُحذف بدقة الإطار
    let o = ConvertOptions {
        start: Some(30.0),
        end: Some(40.0),
        ..Default::default()
    };
    let lead = seek_lead(&o, "C:/v/phone.MTS").unwrap();
    assert_eq!((lead.start, lead.cut.clone()), (Some(15.0), vec![[15.0, 30.0]]));
    assert!(seek_lead(&o, "C:/v/phone.mp4").is_none());
    let early = ConvertOptions {
        start: Some(2.0),
        ..o.clone()
    };
    assert_eq!(seek_lead(&early, "a.ts").unwrap().start, None);
    let ts = MediaInfo {
        path: "in.ts".into(),
        ..video(1920, 1080)
    };
    let plan = build_plan(&preset("edit_h264").unwrap(), &o, &[ts], &[], Path::new("o.mp4"), None).unwrap();
    let s = joined(&plan);
    assert!(
        s.contains("-ss 15.000 -to 40.000 -protocol_whitelist file,crypto,data -i in.ts"),
        "{s}"
    );
    assert!(s.contains("between(t,-0.0167,14.9833)"), "{s}");
    assert_eq!(plan.duration, 10.0);
}

#[test]
fn detect_silence_params() {
    let o = ConvertOptions {
        silence_db: Some(-35.0),
        silence_min: Some(1.0),
        ..Default::default()
    };
    assert!(detect_args("detect_silence", "in.wav", &o).contains(&"silencedetect=n=-35dB:d=1.00".to_string()));
    let d = detect_args("detect_silence", "in.wav", &ConvertOptions::default());
    assert!(d.contains(&"silencedetect=n=-40dB:d=0.60".to_string()));
}

#[test]
fn loudnorm_json() {
    let err = "blah\n{\n\t\"input_i\" : \"-20.31\",\n\t\"input_tp\" : \"-3.10\",\n\t\"input_lra\" : \"6.20\",\n\t\"input_thresh\" : \"-30.62\",\n\t\"output_i\" : \"-14.1\",\n\t\"target_offset\" : \"0.12\"\n}\n";
    assert_eq!(
        parse_loudnorm(err).unwrap(),
        "measured_I=-20.31:measured_TP=-3.10:measured_LRA=6.20:measured_thresh=-30.62:offset=0.12"
    );
}

/// اختبار حقيقي لكل Preset مع FFmpeg المضمّن (بطيء؛ يعمل يدويًا فقط):
/// KHAMA_SAMPLE=<فيديو قصير> cargo test -- --ignored presets_real
mod real {
    use super::*;
    use std::process::Command as Std;

    fn bin(name: &str) -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("binaries/ffmpeg/bin")
            .join(format!("{name}{}", tools::EXE))
    }

    fn probe(path: &Path) -> MediaInfo {
        let o = Std::new(bin("ffprobe"))
            .args(["-v", "error", "-show_format", "-show_streams", "-of", "json"])
            .arg(path)
            .output()
            .unwrap();
        let j: Value = serde_json::from_slice(&o.stdout).unwrap();
        parse_probe(path, 1, &j)
    }

    #[test]
    #[ignore]
    fn presets_real() {
        let sample = PathBuf::from(std::env::var("KHAMA_SAMPLE").expect("KHAMA_SAMPLE"));
        let out = std::env::temp_dir().join("khama-presets");
        let _ = std::fs::remove_dir_all(&out);
        std::fs::create_dir_all(&out).unwrap();
        // ملفات مساعدة: علامة مائية، LUT، ترجمة عربية
        Std::new(bin("ffmpeg"))
            .args([
                "-v",
                "error",
                "-y",
                "-f",
                "lavfi",
                "-i",
                "color=c=red@0.8:s=400x200,format=rgba",
                "-frames:v",
                "1",
            ])
            .arg(out.join("wm.png"))
            .status()
            .unwrap();
        let mut cube = String::from("LUT_3D_SIZE 2\n");
        for b in 0..2 {
            for g in 0..2 {
                for r in 0..2 {
                    cube.push_str(&format!("{} {} {}\n", r as f64 * 0.9, g as f64, b as f64 * 0.8));
                }
            }
        }
        std::fs::write(out.join("lut.cube"), cube).unwrap();
        std::fs::write(out.join("sub.srt"), "1\n00:00:01,000 --> 00:00:04,000\nمرحبا بالعالم — Hello\n").unwrap();

        let info = probe(&sample);
        let hw: Vec<String> = std::env::var("KHAMA_HW")
            .map(|v| v.split(',').map(String::from).collect())
            .unwrap_or_default();
        let o = |f: &dyn Fn(&mut ConvertOptions)| {
            let mut x = ConvertOptions {
                start: Some(1.0),
                end: Some(6.0),
                ..Default::default()
            };
            f(&mut x);
            x
        };
        let cases: Vec<(&str, ConvertOptions)> = vec![
            ("edit_h264", o(&|_| {})),
            ("edit_h264", o(&|x| x.hw = true)),
            ("prores_proxy", o(&|_| {})),
            ("prores_hq", o(&|_| {})),
            ("prores_4444", o(&|_| {})),
            ("dnxhr_sq", o(&|_| {})),
            ("dnxhr_hqx", o(&|_| {})),
            ("proxy", o(&|_| {})),
            ("youtube", o(&|x| x.loudness = Some(-14.0))),
            ("vertical", o(&|x| x.aspect = Some("9:16".into()))),
            ("whatsapp", o(&|x| x.watermark = Some(out.join("wm.png").to_string_lossy().into()))),
            ("h265", o(&|x| x.fps = Some("25".into()))),
            ("h265", o(&|x| x.hw = true)),
            ("av1", o(&|x| x.size = Some(480))),
            ("webm", o(&|x| x.size = Some(480))),
            ("gif", o(&|_| {})),
            ("wav", o(&|_| {})),
            ("mp3", o(&|x| x.speed = Some(1.5))),
            ("aac", o(&|_| {})),
            ("flac", o(&|_| {})),
            ("opus", o(&|_| {})),
            ("rewrap_mov", o(&|_| {})),
            ("rewrap_mkv", o(&|x| x.split_at = vec![3.0, 4.5])),
            ("frame_png", o(&|_| {})),
            (
                "edit_h264",
                o(&|x| {
                    x.lut = Some("lut.cube".into());
                    x.subtitles = Some("sub.srt".into());
                    x.timecode = true;
                    x.denoise = true;
                    x.rotate = Some("90".into());
                    x.speed = Some(0.5);
                }),
            ),
            ("edit_h264", o(&|x| x.mute = true)),
        ];
        let mut failures = Vec::new();
        for (i, (id, opts)) in cases.iter().enumerate() {
            let p = preset(id).unwrap();
            let target = if opts.split_at.is_empty() {
                out.join(format!("{i:02}_{id}.{}", p.ext))
            } else {
                out.join(format!("{i:02}_{id}_%03d.{}", p.ext))
            };
            let plan = build_plan(&p, opts, std::slice::from_ref(&info), &hw, &target, None).unwrap();
            let mut args = plan.args.clone();
            if let Some(t) = opts.loudness {
                // مرور القياس مختصر هنا: نستخدم loudnorm بمرور واحد
                let i = args.iter().position(|a| a == "anull").unwrap_or(0);
                if i > 0 {
                    args[i] = format!("loudnorm=I={t}");
                }
            }
            let t0 = Instant::now();
            let r = Std::new(bin("ffmpeg")).args(&args).current_dir(&out).output().unwrap();
            let ok = r.status.success();
            let what = if opts.split_at.is_empty() {
                let m = probe(&target);
                format!(
                    "{:?} {:?} dur={:?}",
                    m.video.as_ref().map(|v| format!(
                        "{} {}x{} {:?}fps {}",
                        v.codec,
                        v.width,
                        v.height,
                        v.fps.map(|f| (f * 100.0).round() / 100.0),
                        v.pix_fmt
                    )),
                    m.audio.first().map(|a| a.codec.clone()),
                    m.duration.map(|d| (d * 100.0).round() / 100.0)
                )
            } else {
                format!(
                    "{} parts",
                    std::fs::read_dir(&out)
                        .unwrap()
                        .filter(|e| e.as_ref().unwrap().file_name().to_string_lossy().starts_with(&format!("{i:02}_")))
                        .count()
                )
            };
            println!(
                "{} {i:02} {id:<14} {:>5.1}s  {what}",
                if ok { "OK  " } else { "FAIL" },
                t0.elapsed().as_secs_f64()
            );
            if !ok {
                println!(
                    "     args: {}\n     {}",
                    args.join(" "),
                    tail(&String::from_utf8_lossy(&r.stderr), 6).replace('\n', "\n     ")
                );
                failures.push(*id);
            }
        }
        assert!(failures.is_empty(), "failed: {failures:?}");
    }

    /// دقة التقدير بالقياس (sample_estimate) مقابل الأحجام الحقيقية التي كتبها presets_eval.
    /// KHAMA_EVAL_DIR=<المجلد نفسه> KHAMA_EVAL_OUT=<ملف presets_eval> cargo test --release -- --ignored sampled_estimate_eval --nocapture
    #[test]
    #[ignore]
    fn sampled_estimate_eval() {
        let dir = PathBuf::from(std::env::var("KHAMA_EVAL_DIR").expect("KHAMA_EVAL_DIR"));
        let rows = std::fs::read_to_string(std::env::var("KHAMA_EVAL_OUT").expect("KHAMA_EVAL_OUT")).unwrap();
        let tmp = std::env::temp_dir().join("khama-eval");
        std::fs::create_dir_all(&tmp).unwrap();
        let mut errs: std::collections::BTreeMap<String, Vec<f64>> = Default::default();
        for line in rows.lines() {
            let r: Value = serde_json::from_str(line).unwrap();
            let (file, id, quality) = (
                r["file"].as_str().unwrap(),
                r["preset"].as_str().unwrap(),
                r["quality"].as_str().unwrap(),
            );
            let actual = r["bytes"].as_f64().unwrap();
            let info = probe(&dir.join(file));
            let p = preset(id).unwrap();
            let opts = ConvertOptions {
                quality: quality.into(),
                ..Default::default()
            };
            let full = build_plan(&p, &opts, std::slice::from_ref(&info), &[], Path::new("x"), None)
                .unwrap()
                .duration;
            let (mut bytes, mut secs) = (0u64, 0.0);
            for (s, e) in sample_windows(0.0, info.duration.unwrap()) {
                let o = ConvertOptions {
                    start: Some(s),
                    end: Some(e),
                    ..opts.clone()
                };
                let out = tmp.join(format!("sample.{}", p.ext));
                let plan = build_plan(&p, &o, std::slice::from_ref(&info), &[], &out, None).unwrap();
                let r = Std::new(bin("ffmpeg")).args(&plan.args).output().unwrap();
                assert!(r.status.success());
                bytes += std::fs::metadata(&out).unwrap().len();
                secs += plan.duration;
            }
            let est = bytes as f64 * full / secs;
            let err = (est - actual) / actual * 100.0;
            println!("{file} | {id} | {quality} | {:.1} | {:.1} | {err:.0}", est / 1e6, actual / 1e6);
            errs.entry(format!("{id} {quality}")).or_default().push(err);
        }
        println!("preset | mean error % | mean |error| %");
        for (k, v) in errs {
            let n = v.len() as f64;
            println!(
                "{k} | {:.0} | {:.0}",
                v.iter().sum::<f64>() / n,
                v.iter().map(|e| e.abs()).sum::<f64>() / n
            );
        }
    }

    /// تقييم الصيغ للتقرير (A-30 A-31): الحجم الحقيقي، وSSIM مقابل الأصل، والزمن.
    /// KHAMA_EVAL_DIR=<مجلد ملفات> KHAMA_EVAL_OUT=<ملف jsonl> [KHAMA_REPEAT=3] cargo test --release -- --ignored presets_eval
    /// ثم: KHAMA_EVAL_OUT=<الملف نفسه> npx vitest run src/estimate.eval.test.ts
    #[test]
    #[ignore]
    fn presets_eval() {
        use std::io::Write;
        let dir = PathBuf::from(std::env::var("KHAMA_EVAL_DIR").expect("KHAMA_EVAL_DIR"));
        let out_file = std::env::var("KHAMA_EVAL_OUT").expect("KHAMA_EVAL_OUT");
        let repeat: usize = std::env::var("KHAMA_REPEAT").ok().and_then(|v| v.parse().ok()).unwrap_or(1);
        let tmp = std::env::temp_dir().join("khama-eval");
        std::fs::create_dir_all(&tmp).unwrap();
        let mut log = std::fs::File::create(&out_file).unwrap();
        let cases = [
            ("edit_h264", "high"),
            ("edit_h264", "balanced"),
            ("edit_h264", "small"),
            ("youtube", "balanced"),
            ("whatsapp", "balanced"),
            ("h265", "balanced"),
            ("av1", "balanced"),
            ("webm", "balanced"),
            ("prores_proxy", "balanced"),
            ("prores_422", "balanced"),
            ("dnxhr_sq", "balanced"),
            ("proxy", "balanced"),
        ];
        let mut files: Vec<PathBuf> = std::fs::read_dir(&dir).unwrap().map(|e| e.unwrap().path()).collect();
        files.sort();
        for file in files {
            let info = probe(&file);
            if info.video.is_none() {
                continue;
            }
            for (id, quality) in cases {
                let Some(p) = preset(id) else { continue };
                let opts = ConvertOptions {
                    quality: quality.into(),
                    ..Default::default()
                };
                let target = tmp.join(format!("out.{}", p.ext));
                let plan = build_plan(&p, &opts, std::slice::from_ref(&info), &[], &target, None).unwrap();
                let mut secs = Vec::new();
                for _ in 0..repeat {
                    let t0 = Instant::now();
                    let r = Std::new(bin("ffmpeg")).args(&plan.args).output().unwrap();
                    assert!(r.status.success(), "{id} {}", tail(&String::from_utf8_lossy(&r.stderr), 4));
                    secs.push(t0.elapsed().as_secs_f64());
                }
                let bytes = std::fs::metadata(&target).unwrap().len();
                // SSIM مقابل الأصل بعد إعادة القياس إلى أبعاده (الصيغ التي تقص الصورة تُستثنى)
                let v = info.video.as_ref().unwrap();
                let r = Std::new(bin("ffmpeg"))
                    .args(["-hide_banner", "-i"])
                    .arg(&target)
                    .arg("-i")
                    .arg(&file)
                    .args([
                        "-lavfi",
                        &format!(
                            "[0:v]scale={}:{}:flags=bicubic,format=yuv420p[a];[1:v]format=yuv420p[b];[a][b]ssim",
                            v.width, v.height
                        ),
                        "-f",
                        "null",
                        "-",
                    ])
                    .output()
                    .unwrap();
                let err = String::from_utf8_lossy(&r.stderr);
                let ssim = err
                    .split("All:")
                    .nth(1)
                    .and_then(|s| s.split_whitespace().next())
                    .and_then(|s| s.parse::<f64>().ok());
                let line = serde_json::json!({
                    "file": file.file_name().unwrap().to_string_lossy(),
                    "preset": id,
                    "quality": quality,
                    "media": info,
                    "bytes": bytes,
                    "secs": secs,
                    "ssim": ssim,
                });
                writeln!(log, "{line}").unwrap();
                println!("{id:<13} {quality:<8} {:>8} KB  ssim={ssim:?}  {secs:.1?}s", bytes / 1024);
            }
        }
    }

    /// علوّ مسار صوت (LUFS) وعدد قنواته
    fn track(path: &Path, i: usize) -> (f64, u32) {
        let r = Std::new(bin("ffmpeg"))
            .args(["-hide_banner", "-nostdin", "-i"])
            .arg(path)
            .args(["-map", &format!("0:a:{i}"), "-af", "ebur128", "-f", "null", "-"])
            .output()
            .unwrap();
        let err = String::from_utf8_lossy(&r.stderr);
        let lufs = err.rsplit("I:").next().unwrap().split_whitespace().next().unwrap().parse().unwrap();
        (lufs, probe(path).audio[i].channels)
    }

    /// ملف بعدة مسارات صوت (R3-F12) بالأوامر التي يبنيها الكود: مرور القياس لكل مسار، ثم صيغة المونتاج والبروكسي
    /// بالمسارات كلها بعدد قنواتها، وكل مسار بعلوّه المطلوب، ثم «ادمجها».
    /// KHAMA_MULTITRACK=<ملف بمسارين> cargo test -- --ignored multitrack_real --nocapture
    #[test]
    #[ignore]
    fn multitrack_real() {
        let src = PathBuf::from(std::env::var("KHAMA_MULTITRACK").expect("KHAMA_MULTITRACK"));
        let info = probe(&src);
        let n = info.audio.len();
        assert!(n > 1, "الملف بمسار صوت واحد");
        for i in 0..n {
            println!("source track {i}: {:?}", track(&src, i));
        }
        let out = std::env::temp_dir().join("khama-multitrack");
        std::fs::create_dir_all(&out).unwrap();
        let base = "loudnorm=I=-16.0:TP=-1.5:LRA=11";
        for id in ["edit_h264", "proxy", "prores_proxy"] {
            let p = preset(id).unwrap();
            let o = ConvertOptions {
                loudness: Some(-16.0),
                ..Default::default()
            };
            // مثل measure_loudness في run.rs: مرور لكل مسار
            let mut ln = Vec::new();
            for t in 0..n {
                let m = ConvertOptions {
                    audio_track: Some(t),
                    ..o.clone()
                };
                let wav = preset("wav").unwrap();
                let measure = format!("{base}:print_format=json");
                let mut args = build_plan(&wav, &m, std::slice::from_ref(&info), &[], Path::new("-"), Some(&measure))
                    .unwrap()
                    .args;
                args.pop();
                args.extend(["-f", "null", "-"].map(String::from));
                let r = Std::new(bin("ffmpeg")).args(&args).output().unwrap();
                let measured = parse_loudnorm(&String::from_utf8_lossy(&r.stderr)).unwrap();
                ln.push(format!("{base}:{measured}:linear=true"));
            }
            let file = out.join(format!("{id}.{}", p.ext));
            let plan = build_plan_tracks(&p, &o, std::slice::from_ref(&info), &[], &file, &ln).unwrap();
            let r = Std::new(bin("ffmpeg")).args(&plan.args).output().unwrap();
            assert!(r.status.success(), "{id}: {}", String::from_utf8_lossy(&r.stderr));
            let got = probe(&file);
            assert_eq!(got.audio.len(), n, "{id}: كل المسارات");
            for (i, a) in info.audio.iter().enumerate().take(n) {
                let (lufs, ch) = track(&file, i);
                println!("{id} track {i}: {lufs} LUFS, {ch} ch");
                assert_eq!(ch, a.channels, "{id}: عدد القنوات كما هو");
                assert!((lufs + 16.0).abs() < 1.5, "{id} track {i}: {lufs} LUFS");
            }
        }
        // «ادمجها في مسار واحد»
        let p = preset("edit_h264").unwrap();
        let o = ConvertOptions {
            mix_audio: true,
            ..Default::default()
        };
        let file = out.join("mixed.mp4");
        let plan = build_plan(&p, &o, std::slice::from_ref(&info), &[], &file, None).unwrap();
        let r = Std::new(bin("ffmpeg")).args(&plan.args).output().unwrap();
        assert!(r.status.success(), "{}", String::from_utf8_lossy(&r.stderr));
        let got = probe(&file);
        let widest = info.audio.iter().map(|a| a.channels).max().unwrap();
        println!("mixed: {:?}", track(&file, 0));
        assert_eq!((got.audio.len(), got.audio[0].channels), (1, widest));
    }
}

#[test]
fn hw_cache_is_reused_only_for_the_same_key_and_age() {
    let cache = HwCache {
        key: "0.3.1|10|20".into(),
        at_ms: 1_000,
        encoders: vec!["h264_nvenc".into()],
    };
    assert_eq!(hw_cache_valid(&cache, "0.3.1|10|20", 2_000), Some(vec!["h264_nvenc".to_string()]));
    assert_eq!(hw_cache_valid(&cache, "0.3.2|10|20", 2_000), None, "إصدار جديد = فحص جديد");
    assert_eq!(hw_cache_valid(&cache, "0.3.1|10|20", 1_000 + HW_CACHE_TTL_MS), None, "انتهت المدة");
}

#[cfg(desktop)]
#[test]
fn watched_folder_skips_files_still_being_downloaded() {
    use super::watcher::in_progress_name;
    for busy in [
        "محاضرة.f137.mp4",
        "Talk.f251-drc.webm",
        "Talk.f140-1.m4a",
        "clip.temp.mp4",
        "clip.part.MKV",
    ] {
        assert!(in_progress_name(busy), "{busy}");
    }
    for done in [
        "محاضرة.mp4",
        "my.file.mp4",
        "v1.final.mov",
        "a.f.mp4",
        "a.fps30.mp4",
        "flac.f",
        "temp.mp4",
    ] {
        assert!(!in_progress_name(done), "{done}");
    }
}

#[cfg(desktop)]
#[test]
fn watched_folder_converts_files_that_arrived_while_closed() {
    use super::watcher::arrived_while_closed;
    assert!(arrived_while_closed(2_000, Some(1_000)), "وصل بعد آخر فحص");
    assert!(!arrived_while_closed(500, Some(1_000)), "كان موجودًا");
    assert!(!arrived_while_closed(2_000, None), "مجلد أُضيف للتو: لا نلمس ما فيه");
}

#[test]
fn part_dir_is_removed_once_empty() {
    let out = std::env::temp_dir().join(format!("khama-parts-{}", std::process::id()));
    std::fs::create_dir_all(&out).unwrap();
    {
        let parts = super::run::PartDir::new(&out).unwrap();
        assert!(parts.0.is_dir());
        std::fs::write(parts.0.join("1-part.mp4"), b"x").unwrap();
        std::fs::rename(parts.0.join("1-part.mp4"), out.join("done.mp4")).unwrap();
    }
    assert!(!out.join(".khama-parts").exists());
    assert!(out.join("done.mp4").exists());
    // تحويلان معًا: انتهاء أحدهما لا يحذف المجلد والآخر لم يكتب ملفه بعد
    let long = super::run::PartDir::new(&out).unwrap();
    drop(super::run::PartDir::new(&out).unwrap());
    assert!(long.0.is_dir(), "الآخر ما زال يعمل");
    drop(long);
    assert!(!out.join(".khama-parts").exists());
    let _ = std::fs::remove_dir_all(&out);
}

// أدوات صغيرة في بناء الأوامر بلا اختبار من قبل (T-15)
#[test]
fn small_command_helpers() {
    assert_eq!(
        (even(1919.4), even(0.2), even(721.0)),
        (1920, 2, 722),
        "الأبعاد زوجية دائمًا وليست صفرًا"
    );
    assert_eq!(parse_aspect("16:9").map(|a| (a * 1000.0).round()), Some(1778.0));
    assert_eq!((parse_aspect("0:9"), parse_aspect("wide")), (None, None));
    assert_eq!(
        (fps_expr("29.97"), fps_expr("23.976"), fps_expr("31")),
        (Some("30000/1001"), Some("24000/1001"), None)
    );
    assert_eq!(
        (sub_ext("a.ASS"), sub_ext("b.vtt"), sub_ext("c.srt"), sub_ext("d")),
        ("ass", "vtt", "srt", "srt")
    );
    assert_eq!(overlay_pos(None), overlay_pos(Some("br")), "الافتراضي أسفل الطرف");
    assert_eq!(overlay_pos(Some("c")), "x=(W-w)/2:y=(H-h)/2");
    let args = ["-c:v", "libx264", "-pix_fmt", "yuv420p"].map(String::from);
    assert_eq!(final_pix(&args).as_deref(), Some("yuv420p"));
    assert_eq!(final_pix(&args[..2]), None);
}

#[test]
fn editor_issues_flags_what_editors_cant_read() {
    let mp4 = "mov,mp4,m4a,3gp,3g2,mj2";
    assert_eq!(
        editor_issues("matroska,webm", "webm", ["opus"].into_iter()),
        vec!["editorAudio", "editorContainer"]
    );
    assert_eq!(editor_issues(mp4, "mp4", ["pcm_s16le"].into_iter()), vec!["pcmInMp4"]);
    assert!(editor_issues(mp4, "mov", ["pcm_s24le"].into_iter()).is_empty(), "PCM سليم في MOV");
    assert!(editor_issues(mp4, "mp4", ["aac"].into_iter()).is_empty());
}

#[test]
fn vfr_output_uses_average_rate() {
    assert_eq!(standard_fps(25.66), "25");
    assert_eq!(standard_fps(29.9), "30000/1001");
    assert_eq!(standard_fps(59.7), "60000/1001");
    let mut m = video(1280, 720);
    if let Some(v) = m.video.as_mut() {
        v.fps = Some(25.66);
        v.vfr = true;
    }
    let p = preset("dnxhr_sq").unwrap();
    let plan = build_plan(&p, &ConvertOptions::default(), &[m], &[], Path::new("o.mov"), None).unwrap();
    assert!(joined(&plan).contains("fps=25"), "{}", joined(&plan));
    // ملف بمعدل ثابت لا يُضاف له مرشّح
    let plan = build_plan(&p, &ConvertOptions::default(), &[video(1280, 720)], &[], Path::new("o.mov"), None).unwrap();
    assert!(!joined(&plan).contains("fps="));
}

#[test]
fn estimate_windows() {
    // مقطع قصير: شريحة واحدة هي المقطع كله
    assert_eq!(sample_windows(0.0, 5.0), vec![(0.0, 5.0)]);
    // مقطع طويل: ثلاث شرائح داخل الحدود
    let w = sample_windows(10.0, 70.0);
    assert_eq!(w.len(), 3);
    assert!(w.iter().all(|(s, e)| *s >= 10.0 && *e <= 70.0 && (e - s - 1.5).abs() < 1e-9));
    assert!((w[1].0 - 39.25).abs() < 1e-9);
}

// ---- معاينة قبل/بعد (D-84) ----

fn preview(id: &str, o: &ConvertOptions, info: &MediaInfo) -> String {
    preview_args(&preset(id).unwrap(), o, info, 12.5, Path::new("after.jpg"))
        .unwrap()
        .join(" ")
}

#[test]
fn preview_uses_same_filters_as_build_plan() {
    let o = ConvertOptions {
        aspect: Some("9:16".into()),
        rotate: Some("hflip".into()),
        lut: Some("C:/x/look.cube".into()),
        size: Some(720),
        ..Default::default()
    };
    let info = video(1920, 1080);
    let a = preview("youtube", &o, &info);
    let plan = joined(
        &build_plan(
            &preset("youtube").unwrap(),
            &o,
            std::slice::from_ref(&info),
            &[],
            Path::new("o.mp4"),
            None,
        )
        .unwrap(),
    );
    for f in ["crop=608:1080", "hflip", "lut3d=file=lut.cube", "scale=720:1280"] {
        assert!(a.contains(f), "{f} missing in {a}");
        assert!(plan.contains(f), "{f} missing in plan");
    }
    // إطار واحد مصغّر، بلا صوت ولا مشفّر الفيديو
    assert!(a.contains("-ss 12.500 -protocol_whitelist file,crypto,data -i in.mp4"));
    assert!(a.contains("[vout]scale=480:480:force_original_aspect_ratio=decrease[pv]"));
    assert!(a.contains("-frames:v 1"));
    assert!(a.ends_with("after.jpg"));
    assert!(!a.contains("libx264") && !a.contains("-copyts"));
}

#[test]
fn preview_watermark_and_timecode() {
    let o = ConvertOptions {
        watermark: Some("logo.png".into()),
        watermark_pos: Some("tl".into()),
        timecode: true,
        speed: Some(2.0),
        fps: Some("60".into()),
        ..Default::default()
    };
    let a = preview("edit_h264", &o, &video(1920, 1080));
    assert!(a.contains("-copyts"), "timecode follows source time");
    assert!(a.contains("-protocol_whitelist file,crypto,data -i in.mp4 -protocol_whitelist file,crypto,data -i logo.png"));
    assert!(a.contains("[1:v]scale=") && a.contains("overlay=x=W*0.03:y=H*0.03"));
    assert!(a.contains("drawtext="));
    // السرعة والمعدل لا يغيّران إطارًا ثابتًا
    assert!(!a.contains("setpts=PTS/") && !a.contains("fps="));
}

#[test]
fn preview_gif_skips_palette_and_vfr() {
    let mut info = video(1280, 720);
    info.video.as_mut().unwrap().vfr = true;
    let a = preview("gif", &ConvertOptions::default(), &info);
    assert!(!a.contains("palettegen") && !a.contains("fps="));
    assert!(a.contains("scale=640:360"), "gif default size: {a}");
}

#[test]
fn preview_needs_video() {
    let mut info = video(1920, 1080);
    info.video = None;
    assert!(
        preview_args(
            &preset("youtube").unwrap(),
            &ConvertOptions::default(),
            &info,
            0.0,
            Path::new("a.jpg")
        )
        .is_err()
    );
}

#[test]
fn exact_fps_snaps_only_near_standard_rates() {
    assert_eq!(exact_fps(29.97003), "30000/1001");
    assert_eq!(exact_fps(25.0), "25");
    assert_eq!(exact_fps(59.94006), "60000/1001");
    // غير القياسي يبقى كما هو
    assert_eq!(exact_fps(15.0), "15.00000");
    assert_eq!(exact_fps(29.5), "29.50000");
}

#[test]
fn enhance_cleans_before_scaling_and_sharpens_after() {
    let p = preset("edit_h264").unwrap();
    let o = ConvertOptions {
        enhance: Some("strong".into()),
        size: Some(2160),
        ..Default::default()
    };
    let s = joined(&build_plan(&p, &o, &[video(1920, 1080)], &[], Path::new("o.mp4"), None).unwrap());
    let (dn, sc, sh) = (
        s.find("nlmeans=").unwrap(),
        s.find("scale=3840:2160").unwrap(),
        s.find("unsharp=").unwrap(),
    );
    assert!(dn < sc && sc < sh, "{s}");
    let o = ConvertOptions {
        enhance: Some("sharpen".into()),
        ..Default::default()
    };
    let s = joined(&build_plan(&p, &o, &[video(1920, 1080)], &[], Path::new("o.mp4"), None).unwrap());
    assert!(s.contains("unsharp=") && !s.contains("nlmeans") && !s.contains("fftdnoiz"), "{s}");
    let o = ConvertOptions {
        enhance: Some("light".into()),
        size: Some(2160),
        ..Default::default()
    };
    let s = joined(&build_plan(&p, &o, &[video(1920, 1080)], &[], Path::new("o.mp4"), None).unwrap());
    assert!(s.find("fftdnoiz=").unwrap() < s.find("scale=3840:2160").unwrap(), "{s}");
}

/// تسجيل OBS: مسار سطح المكتب ستيريو ومايك أحادي
fn two_tracks() -> MediaInfo {
    let mut v = video(1920, 1080);
    v.audio = vec![
        AudioInfo {
            codec: "aac".into(),
            channels: 2,
            sample_rate: 48000,
        },
        AudioInfo {
            codec: "aac".into(),
            channels: 1,
            sample_rate: 48000,
        },
    ];
    v
}

/// صيغ المونتاج والبروكسي تُبقي كل مسارات الصوت، ولكل مسار توحيد صوته (R3-F12)
#[test]
fn edit_presets_keep_every_audio_track() {
    let src = [two_tracks()];
    for id in ["edit_h264", "proxy", "prores_hq", "dnxhr_sq"] {
        let p = preset(id).unwrap();
        let o = ConvertOptions::default();
        assert!(keeps_all_audio(&p, &o, &src), "{id}");
        let s = joined(&build_plan(&p, &o, &src, &[], Path::new("o.mov"), None).unwrap());
        assert!(s.contains("[0:a:0]anull[aout0]") && s.contains("[0:a:1]anull[aout1]"), "{id}: {s}");
        assert!(s.contains("-map [aout0] -map [aout1]"), "{id}: {s}");
        assert!(!s.contains("-ac "), "عدد القنوات كما هو: {s}");
    }
    // لكل مسار قياسه
    let p = preset("edit_h264").unwrap();
    let ln = ["loudnorm=A".to_string(), "loudnorm=B".to_string()];
    let s = joined(&build_plan_tracks(&p, &ConvertOptions::default(), &src, &[], Path::new("o.mp4"), &ln).unwrap());
    assert!(
        s.contains("[0:a:0]loudnorm=A,aresample=48000[aout0]") && s.contains("[0:a:1]loudnorm=B,aresample=48000[aout1]"),
        "{s}"
    );
    // صيغ النشر: مسار واحد كما كان
    let yt = preset("youtube").unwrap();
    let s = joined(&build_plan(&yt, &ConvertOptions::default(), &src, &[], Path::new("o.mp4"), None).unwrap());
    assert!(s.contains("[0:a:0]anull[aout]") && !s.contains("0:a:1"), "{s}");
    // مسار واحد: الأمر القديم نفسه
    let one = [video(1920, 1080)];
    let s = joined(&build_plan(&p, &ConvertOptions::default(), &one, &[], Path::new("o.mp4"), None).unwrap());
    assert!(s.contains("[0:a:0]anull[aout]") && s.contains("-map [aout]"), "{s}");
    // استبدال الصوت والكتم: كما كانا
    let o = ConvertOptions {
        mute: true,
        ..Default::default()
    };
    assert!(!keeps_all_audio(&p, &o, &src));
    let o = ConvertOptions {
        replace_audio: Some("song.mp3".into()),
        ..Default::default()
    };
    assert!(!keeps_all_audio(&p, &o, &src));
}

/// «ادمجها في مسار واحد»: amix بلا خفض للعلوّ، والتوحيد على الناتج المدموج، وفي أي صيغة
#[test]
fn mix_audio_merges_tracks_into_one() {
    let src = [two_tracks()];
    let o = ConvertOptions {
        mix_audio: true,
        ..Default::default()
    };
    for id in ["edit_h264", "youtube", "mp3"] {
        let p = preset(id).unwrap();
        assert!(!keeps_all_audio(&p, &o, &src));
        let s = joined(&build_plan(&p, &o, &src, &[], Path::new("o.mp4"), Some("loudnorm=X")).unwrap());
        // كل مسار إلى أوسع تخطيط أولًا: وإلا يأخذ amix تخطيط أول مدخل، فمايك أحادي أولًا يُخرج الكل أحاديًّا
        assert!(
            s.contains("[0:a:0]aformat=channel_layouts=stereo[m0];[0:a:1]aformat=channel_layouts=stereo[m1]"),
            "{id}: {s}"
        );
        assert!(s.contains("[m0][m1]amix=inputs=2:duration=longest:normalize=0[amix]"), "{id}: {s}");
        assert!(
            s.contains("[amix]loudnorm=X,aresample=48000[aout]") && s.contains("-map [aout]"),
            "{id}: {s}"
        );
    }
    // مرور القياس لمسار بعينه
    let o = ConvertOptions {
        audio_track: Some(1),
        ..Default::default()
    };
    let s = joined(&build_plan(&preset("wav").unwrap(), &o, &src, &[], Path::new("-"), None).unwrap());
    assert!(s.contains("[0:a:1]anull[aout]") && !s.contains("0:a:0"), "{s}");
}

/// مساران (R3-F22): نسخ أو صوت أو إطار أو كشف لا ينتظر خلف ترميز طويل، والثقيل الثاني ينتظر
#[test]
fn light_jobs_run_beside_a_heavy_one() {
    let p = |id: &str| preset(id).unwrap();
    for id in [
        "rewrap_mp4",
        "rewrap_mkv",
        "mp3",
        "wav",
        "flac",
        "frame_png",
        "detect_scenes",
        "detect_black",
        "detect_silence",
    ] {
        assert!(is_light(&p(id)), "{id} خفيف");
    }
    for id in [
        "edit_h264",
        "prores_hq",
        "dnxhr_sq",
        "proxy",
        "youtube",
        "gif",
        "sequence_png",
        "stem_voice",
        "stem_both",
        "denoise_voice",
        "topics",
    ] {
        assert!(!is_light(&p(id)), "{id} ثقيل");
    }
    // إزالة الموسيقى في صيغة صوت تشغّل نموذج الفصل: ثقيلة رغم أن الصيغة خفيفة
    let no_music = ConvertOptions {
        remove_music: true,
        ..Default::default()
    };
    assert!(!is_light_for(&p("mp3"), &no_music));
    assert!(is_light_for(&p("mp3"), &ConvertOptions::default()));
    assert!(is_light_for(&p("rewrap_mp4"), &no_music), "النسخ بلا ترميز لا يفصل");
    let q = ConvertQueue::default();
    let _prores = q.lane(is_light(&p("prores_hq"))).try_acquire_owned().expect("الأول يبدأ");
    assert!(
        q.lane(is_light(&p("edit_h264"))).try_acquire_owned().is_err(),
        "الثقيل الثاني ينتظر"
    );
    let _a = q.lane(is_light(&p("rewrap_mp4"))).try_acquire_owned().expect("النسخ بجانب ProRes");
    let _b = q.lane(is_light(&p("mp3"))).try_acquire_owned().expect("والصوت أيضًا");
    assert!(
        q.lane(is_light(&p("frame_png"))).try_acquire_owned().is_err(),
        "حتى LIGHT_JOBS خفيفين معًا"
    );
    assert_eq!(LIGHT_JOBS, 2);
}

/// مقطع ريل بلا موسيقى: الصوت النظيف (يبدأ من بداية القص) يحلّ محلّ صوت الملف، والحذف عليه بأوقات القص نفسها
#[test]
fn clean_voice_replaces_audio_and_keeps_cut_times() {
    let p = preset("edit_h264").unwrap();
    let src = [video(1920, 1080)];
    let o = ConvertOptions {
        remove_music: true,
        start: Some(100.0),
        end: Some(130.0),
        cut: vec![[110.0, 112.0]],
        ..Default::default()
    };
    assert!(wants_voice_only(&p, &o, &src));
    // لا يصح مع الكتم، ولا مع صوت بديل اختاره المستخدم، ولا في الدمج، ولا في الكشف
    assert!(!wants_voice_only(&p, &ConvertOptions { mute: true, ..o.clone() }, &src));
    assert!(!wants_voice_only(
        &p,
        &ConvertOptions {
            replace_audio: Some("x.mp3".into()),
            ..o.clone()
        },
        &src
    ));
    assert!(!wants_voice_only(&p, &o, &[video(1920, 1080), video(1920, 1080)]));
    assert!(!wants_voice_only(&preset("topics").unwrap(), &o, &src));
    assert!(!wants_voice_only(
        &p,
        &ConvertOptions {
            remove_music: false,
            ..o.clone()
        },
        &src
    ));
    // ما يفعله run.rs بعد الفصل
    let voiced = ConvertOptions {
        replace_audio: Some("stem.wav".into()),
        ..o.clone()
    };
    let s = joined(&build_plan(&p, &voiced, &src, &[], Path::new("o.mp4"), None).unwrap());
    assert!(
        s.contains(
            "-ss 100.000 -to 130.000 -protocol_whitelist file,crypto,data -i in.mp4 -protocol_whitelist file,crypto,data -i stem.wav"
        ),
        "{s}"
    );
    assert!(
        s.contains(
            "[1:a:0]aresample=48000,aresample=async=1:first_pts=0,asetnsamples=n=256:p=0,aselect='not(gte(t,10.0000)*lt(t,12.0000))'"
        ),
        "{s}"
    );
    assert!(s.contains("-map [aout]") && s.contains("-shortest"), "{s}");
}

#[cfg(desktop)]
#[test]
fn dropped_folder_sorts_like_the_file_explorer() {
    use super::watcher::natural_cmp;
    let mut v = vec!["part 10.mp4", "B.mp4", "part 2.mp4", "a.mp4", "part 02b.mp4"];
    v.sort_by(|a, b| natural_cmp(a, b));
    assert_eq!(v, vec!["a.mp4", "B.mp4", "part 2.mp4", "part 02b.mp4", "part 10.mp4"]);
}

#[test]
fn crop_to_ratio_follows_rotation() {
    let o = ConvertOptions {
        rotate: Some("90".into()),
        aspect: Some("9:16".into()),
        ..Default::default()
    };
    // مقطع هاتف مُدار (1920×1080 يصير 1080×1920): 9:16 بلا قصّ، لا 16:9
    assert_eq!(output_dims(1920, 1080, &o, None), (1080, 1920));
    let f = video_filters(&preset("edit_h264").unwrap(), &o, &video(1920, 1080).video.unwrap(), false).join(",");
    assert!(f.find("transpose=1").unwrap() < f.find("crop=1080:1920").unwrap(), "{f}");
}

#[test]
fn ts_lead_spares_the_replacement_audio_and_odd_rates_stay() {
    let ts = MediaInfo {
        path: "in.ts".into(),
        ..video(1920, 1080)
    };
    // الصوت البديل يبدأ عند بداية القص المطلوبة: فترة البحث المبكر لا تُحذف منه
    let o = ConvertOptions {
        start: Some(8.0),
        end: Some(12.0),
        replace_audio: Some("voice.wav".into()),
        ..Default::default()
    };
    let s = joined(
        &build_plan(
            &preset("edit_h264").unwrap(),
            &o,
            std::slice::from_ref(&ts),
            &[],
            Path::new("o.mp4"),
            None,
        )
        .unwrap(),
    );
    assert!(
        s.contains("-to 12.000 -protocol_whitelist file,crypto,data -i in.ts -protocol_whitelist file,crypto,data -i voice.wav"),
        "{s}"
    );
    // بمعدل عينات المصدر فقط، بلا حذف فترة البحث المبكر، ويُمدّ بصمت حتى نهاية الصورة (apad)
    assert!(s.contains("[1:a:0]aresample=48000,apad[aout]"), "{s}");
    // بلا نهاية: لا حد للمدة (مدة حاوية TS قد تكون أقصر من الحقيقة)
    let open = ConvertOptions {
        start: Some(20.0),
        ..Default::default()
    };
    let s = joined(
        &build_plan(
            &preset("edit_h264").unwrap(),
            &open,
            std::slice::from_ref(&ts),
            &[],
            Path::new("o.mp4"),
            None,
        )
        .unwrap(),
    );
    assert!(!s.contains(" -t "), "{s}");
    // GIF من TS: بلا بحث مبكر
    let g = ConvertOptions {
        start: Some(20.0),
        end: Some(22.0),
        ..Default::default()
    };
    let s = joined(
        &build_plan(
            &preset("gif").unwrap(),
            &g,
            std::slice::from_ref(&ts),
            &[],
            Path::new("o.gif"),
            None,
        )
        .unwrap(),
    );
    assert!(s.contains("-ss 20.000 -to 22.000"), "{s}");
    // 15 إطارًا يبقى 15 مع التسريع ومع الترجمة، لا 23.976
    let mut v15 = video(1280, 720);
    if let Some(v) = v15.video.as_mut() {
        v.fps = Some(15.0);
    }
    let sp = ConvertOptions {
        speed: Some(1.5),
        ..Default::default()
    };
    let s = joined(
        &build_plan(
            &preset("edit_h264").unwrap(),
            &sp,
            std::slice::from_ref(&v15),
            &[],
            Path::new("o.mp4"),
            None,
        )
        .unwrap(),
    );
    assert!(s.contains("setpts=PTS/1.5000,fps=15"), "{s}");
}

/// SEC-1: علامة مائية أو صوت بديل برابط أو ببروتوكول ffmpeg لا يصل إلى `-i`
#[test]
fn convert_requests_take_local_files_only() {
    let dir = std::env::temp_dir().join(format!("khama-sec1-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let input = dir.join("a.mp4");
    std::fs::write(&input, b"x").unwrap();
    let req = |options: ConvertOptions| ConvertRequest {
        inputs: vec![input.to_string_lossy().into_owned()],
        preset: "h264".into(),
        options,
    };
    assert!(request_files(&req(ConvertOptions::default())).is_ok());
    for o in [
        ConvertOptions {
            watermark: Some("http://192.168.1.1/logo.png".into()),
            ..Default::default()
        },
        ConvertOptions {
            replace_audio: Some("concat:a.wav|b.wav".into()),
            ..Default::default()
        },
        ConvertOptions {
            lut: Some("look.cube".into()),
            ..Default::default()
        },
    ] {
        assert!(request_files(&req(o)).is_err());
    }
    let url = ConvertRequest {
        inputs: vec!["https://example.com/v.mp4".into()],
        ..req(ConvertOptions::default())
    };
    assert!(request_files(&url).is_err());
    // قسم الريلز يحلّل رابطًا قبل تنزيله: فحص الملفات كان يرفضه فلا يبدأ شيء (0.3.73)
    let topics = |inputs: &[&str]| ConvertRequest {
        inputs: inputs.iter().map(|s| s.to_string()).collect(),
        preset: "topics".into(),
        ..req(ConvertOptions::default())
    };
    assert!(request_files(&topics(&["https://example.com/watch?v=1"])).is_ok());
    for bad in [
        &["file:///c:/a.mp4"][..],
        &["concat:a.wav|b.wav"],
        &["https://"],
        &[" https://example.com/v"],
        &["https://example.com/a", "https://example.com/b"],
    ] {
        assert!(request_files(&topics(bad)).is_err(), "{bad:?}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// فيديو من الهاتف: إحداثياته لا تصل الناتج، وتاريخه وبقية وسومه تبقى
#[test]
fn location_tags_are_found_and_cleared() {
    let j = serde_json::json!({
        "format": {"duration": "4", "tags": {
            "creation_time": "2026-12-01T10:00:00Z;2026-12-01T10:00:00Z",
            "com.apple.quicktime.make": "Apple",
            "com.apple.quicktime.location.ISO6709": "+15.5007+032.5599+380/",
            "com.apple.quicktime.location.accuracy.horizontal": "5.1",
            "location": "+15.5007+032.5599/",
            "location-eng": "+15.5007+032.5599/",
        }},
        "streams": [{"codec_type": "video", "codec_name": "h264", "tags": {"handler_name": "Core Media Video", "GPSLatitude": "15.5"}}],
    });
    let info = parse_probe(Path::new("in.mov"), 1, &j);
    assert_eq!(
        info.location,
        [
            "GPSLatitude",
            "com.apple.quicktime.location.ISO6709",
            "com.apple.quicktime.location.accuracy.horizontal",
            "location",
            "location-eng"
        ]
    );
    let mut args: Vec<String> = ["-i", "in.mov", "out.mp4"].map(String::from).to_vec();
    set_tags(&mut args, std::slice::from_ref(&info), true);
    assert_eq!(args.last().unwrap(), "out.mp4", "ملف الناتج يبقى آخر وسيط");
    let s = args.join(" ");
    assert!(s.contains("-metadata location= -metadata:s location="), "{s}");
    assert!(
        s.contains("-metadata creation_time=2026-12-01T10:00:00Z"),
        "تاريخ التصوير يبقى: {s}"
    );
    assert!(!s.contains("make"));
    // أُطفئ الخيار: الموقع لا يُمس والتاريخ يبقى. والصوت بلا وسم تاريخ
    let one = std::slice::from_ref(&info);
    assert_eq!(
        tag_args(one, false, Path::new("o.mov")),
        ["-metadata", "creation_time=2026-12-01T10:00:00Z"]
    );
    assert!(tag_args(one, false, Path::new("o.mp3")).is_empty());
    // بلا موقع: الأمر كما كان
    let mut plain: Vec<String> = ["-i", "in.mov", "out.mp4"].map(String::from).to_vec();
    set_tags(&mut plain, &[video(640, 360)], true);
    assert_eq!(plain, ["-i", "in.mov", "out.mp4"]);
}
