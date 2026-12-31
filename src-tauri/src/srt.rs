//! ملفات الترجمة SRT: قراءة، ثم قصّ ونقل التوقيت حتى تطابق الجزء الذي نُزّل.
//!
//! yt-dlp ينزّل ترجمة الفيديو كاملًا حتى لو طلبنا جزءًا منه، فنقصّها نحن
//! (بلا ffmpeg، فيعمل الشيء نفسه على الهاتف).

/// نص ملف ترجمة أيًّا كان ترميزه (RC10): UTF-8 (مع BOM أو بدونه)، UTF-16 بـ BOM أو بدونه،
/// وإلا يُخمَّن الترميز القديم (ملفات عربية كثيرة بـ Windows-1256) بدل أحرف مكسورة.
pub fn decode(bytes: &[u8]) -> String {
    if let Some((enc, bom)) = encoding_rs::Encoding::for_bom(bytes) {
        return enc.decode_without_bom_handling(&bytes[bom..]).0.into_owned();
    }
    // قبل UTF-8: حروف العربية في UTF-16LE بايتان أصغر من 0x80 (ا = 27 06)، فالملف كله «UTF-8 صالح» بأصفار بين أحرفه
    if let Some(enc) = utf16_without_bom(bytes) {
        return enc.decode_without_bom_handling(bytes).0.into_owned();
    }
    if let Ok(s) = std::str::from_utf8(bytes) {
        return s.to_owned();
    }
    // UTF-8 فيه بايتات تالفة قليلة (ملفان دُمجا، أو حرف قُطع): يبقى UTF-8. كان التخمين يقرأ الملف كله
    // بترميز قديم، فتنكسر كل أسطره لأجل بايت واحد
    if mostly_utf8(bytes) {
        return String::from_utf8_lossy(bytes).into_owned();
    }
    let mut det = chardetng::EncodingDetector::new(chardetng::Iso2022JpDetection::Allow);
    det.feed(bytes, true);
    det.guess(None, chardetng::Utf8Detection::Allow)
        .decode_without_bom_handling(bytes)
        .0
        .into_owned()
}

/// UTF-16 بلا BOM: لا يكون في نص UTF-8 أو ترميز قديم بايت صفر، وفي UTF-16 أرقام التوقيت وفواصل الأسطر
/// (ASCII) نصفها أصفار، كلها في المواضع الفردية (LE) أو الزوجية (BE)
fn utf16_without_bom(b: &[u8]) -> Option<&'static encoding_rs::Encoding> {
    let n = b.len().min(8192) & !1;
    if n < 16 {
        return None;
    }
    let (mut even, mut odd) = (0usize, 0usize);
    for pair in b[..n].as_chunks::<2>().0 {
        even += usize::from(pair[0] == 0);
        odd += usize::from(pair[1] == 0);
    }
    let half = n / 2;
    if odd * 5 >= half && even * 10 <= odd {
        Some(encoding_rs::UTF_16LE)
    } else if even * 5 >= half && odd * 10 <= even {
        Some(encoding_rs::UTF_16BE)
    } else {
        None
    }
}

/// أغلب الملف UTF-8 صحيح: أحرف متعددة البايتات صحيحة كثيرة، والتالف أقل من 5% منها
fn mostly_utf8(mut b: &[u8]) -> bool {
    let multi = |s: &[u8]| std::str::from_utf8(s).map_or(0, |s| s.chars().filter(|c| c.len_utf8() > 1).count());
    let (mut bad, mut good) = (0usize, 0usize);
    loop {
        match std::str::from_utf8(b) {
            Ok(_) => {
                good += multi(b);
                break;
            }
            Err(e) => {
                let (ok, rest) = b.split_at(e.valid_up_to());
                good += multi(ok);
                let skip = e.error_len().unwrap_or(rest.len());
                bad += skip;
                b = &rest[skip..];
            }
        }
    }
    good >= 8 && bad * 20 <= good
}

#[derive(Debug, Clone, PartialEq, serde::Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export))]
pub struct Cue {
    pub start: f64,
    pub end: f64,
    pub text: String,
}

/// "00:01:15,500" ← 75.5
fn parse_ts(s: &str) -> Option<f64> {
    let s = s.trim().replace(',', ".");
    // «-00:00:01,500» من أدوات الإزاحة: ‎"-00".parse()‎ هو ‎-0.0‎ فكان يُقرأ 1.5 موجبًا. الوقت السالب قبل أول الملف = 0
    if s.starts_with('-') {
        return Some(0.0);
    }
    // VTT يسمح بـ "01:15.500" بلا ساعات
    let parts: Vec<f64> = s.split(':').map(|p| p.trim().parse().ok()).collect::<Option<_>>()?;
    let t = match parts[..] {
        [h, m, sec] => h * 3600.0 + m * 60.0 + sec,
        [m, sec] => m * 60.0 + sec,
        _ => return None,
    };
    // f64::parse يقبل "inf" و"NaN" وأرقامًا سالبة: وقت كهذا يفسد القص وتقسيم المواضيع (مصفوفة بحجم لا نهائي)
    (t.is_finite() && t >= 0.0).then_some(t)
}

/// 75.5 ← "00:01:15,500"
fn fmt_ts(sec: f64) -> String {
    let ms = (sec.max(0.0) * 1000.0).round() as u64;
    format!(
        "{:02}:{:02}:{:02},{:03}",
        ms / 3_600_000,
        ms / 60_000 % 60,
        ms / 1000 % 60,
        ms % 1000
    )
}

/// علامات الاتجاه الخفية (RLM وLRM وRLE…): يضيفها Subtitle Edit وأدوات أخرى لتثبيت العربية في المشغلات،
/// وهذا التطبيق نفسه حين يكتب SRT. داخل النص كانت تُخفي النقطة في آخر الجملة عن كاسر الأسطر («كلمة.‏» لا تنتهي بنقطة)
fn is_bidi_mark(c: char) -> bool {
    matches!(c, '\u{200E}' | '\u{200F}' | '\u{061C}' | '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}')
}

pub fn parse(content: &str) -> Vec<Cue> {
    // «\r» وحده: نهاية الأسطر في ملفات ماك القديمة. كان الملف كله سطرًا واحدًا بلا جمل
    let content = content.trim_start_matches('\u{feff}').replace("\r\n", "\n").replace('\r', "\n");
    // من الملف كله لا من النص وحده: علامة خفية داخل سطر التوقيت كانت تجعله نصًّا في الجملة التي قبله
    let content: String = content.chars().filter(|c| !is_bidi_mark(*c)).collect();
    let lines: Vec<&str> = content.lines().collect();
    // سطر بسطر لا بالفصل على «\n\n»: الفاصل بين الجمل قد يكون سطرًا فيه مسافات أو مفقودًا، فكانت
    // الجملة التالية تُدمج في نص سابقتها بتوقيتها، ويضيع وقتها
    let is_index = |l: &str| {
        let l = l.trim();
        !l.is_empty() && l.chars().all(|c| c.is_ascii_digit())
    };
    let mut cues = Vec::new();
    let mut i = 0;
    while i < lines.len() {
        let Some((start, end)) = timing(lines[i]) else {
            i += 1;
            continue;
        };
        let mut j = i + 1;
        let mut text = Vec::new();
        while j < lines.len() && !lines[j].trim().is_empty() {
            // جملة جديدة بلا سطر فارغ قبلها: توقيت، أو رقم تسلسل يليه توقيت
            if timing(lines[j]).is_some() || (is_index(lines[j]) && lines.get(j + 1).is_some_and(|n| timing(n).is_some())) {
                break;
            }
            text.push(lines[j]);
            j += 1;
        }
        let text = text.join("\n");
        // سطر نهايته قبل بدايته (ملف تالف): يُترك، وإلا كتبه القص والأقسام «10s --> 5s»
        if !text.trim().is_empty() && end >= start {
            cues.push(Cue { start, end, text });
        }
        i = j;
    }
    // بترتيب الوقت: ملف عُدّل يدويًا أو دُمج من ملفين قد تأتي جمله بغير ترتيبها، والقص والمحاذاة
    // (نص الجمل بترتيبها على الكلمات المسموعة) يفترضان الترتيب. sort_by مستقر: المتساوية تبقى كما كانت
    cues.sort_by(|a, b| a.start.total_cmp(&b.start));
    cues
}

/// «00:00:01,000 --> 00:00:02,000» (وقد تأتي بعده إعدادات موضع X1:… فنأخذ أول كلمة فقط)
fn timing(line: &str) -> Option<(f64, f64)> {
    let (a, b) = line.split_once("-->")?;
    Some((parse_ts(a)?, parse_ts(b.split_whitespace().next().unwrap_or(""))?))
}

/// علامة RLM: حرف خفيّ اتجاهه من اليمين
const RLM: char = '\u{200F}';

/// حرف اتجاهه من اليمين (العربية والعبرية وما يشبههما)، لا علامات الترقيم والأرقام في كتلها
fn rtl_char(c: char) -> bool {
    matches!(c, '\u{0590}'..='\u{08FF}' | '\u{FB1D}'..='\u{FDFF}' | '\u{FE70}'..='\u{FEFC}')
        && !matches!(c, '\u{060C}' | '\u{0660}'..='\u{066C}' | '\u{06F0}'..='\u{06F9}')
}

/// سطر عربي يبدأ بكلمة لاتينية أو رقم، أو ينتهي بنقطة أو قوس: المشغلات تأخذ اتجاه السطر من أول حرف
/// قوي فيه، وبعضها يجعله من اليسار دائمًا، فتنقلب الكلمات أو تقفز النقطة إلى أول السطر. RLM في طرفه
/// يثبّته من اليمين. سطر أغلبه لاتيني يبقى كما هو
fn rtl_line(line: &str) -> String {
    let (rtl, ltr) = line
        .chars()
        .filter(|c| c.is_alphabetic())
        .fold((0, 0), |(r, l), c| if rtl_char(c) { (r + 1, l) } else { (r, l + 1) });
    let t = line.trim();
    if rtl == 0 || rtl < ltr || t.starts_with(is_bidi_mark) {
        return line.to_string();
    }
    let edge = |c: Option<char>| c.is_some_and(|c| !rtl_char(c));
    let mut out = String::with_capacity(t.len() + 6);
    if edge(t.chars().next()) {
        out.push(RLM);
    }
    out.push_str(t);
    if edge(t.chars().next_back()) && !t.ends_with(is_bidi_mark) {
        out.push(RLM);
    }
    out
}

/// نص جملة كما يُكتب في الملف: سطر فارغ داخلها ينهيها عند كل مشغل (فيضيع ما بعده أو يصير جملة بلا توقيت)،
/// و«-->» داخلها قد تصير توقيت جملة لم يكتبها أحد
fn cue_text(text: &str) -> String {
    text.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .map(|l| rtl_line(&l.replace("-->", "→")))
        .collect::<Vec<_>>()
        .join("\n")
}

/// ملف SRT: مرقّم من 1 بترتيب الوقت. جملة بلا نص، أو لا تبقى ظاهرة بعد التقريب إلى الملّي ثانية، لا تُكتب
pub fn write(cues: &[Cue]) -> String {
    let mut sorted: Vec<&Cue> = cues.iter().collect();
    sorted.sort_by(|a, b| a.start.total_cmp(&b.start));
    let mut out = String::new();
    let mut n = 0;
    for c in sorted {
        let text = cue_text(&c.text);
        let (a, b) = (fmt_ts(c.start), fmt_ts(c.end));
        if text.is_empty() || (c.end * 1000.0).round() <= (c.start.max(0.0) * 1000.0).round() {
            continue;
        }
        n += 1;
        out.push_str(&format!("{n}\n{a} --> {b}\n{text}\n\n"));
    }
    out
}

/// أقصر ما يبقى من جملة قطعها حدّ المقطع (ث): أقصر منه ومضة لا تُقرأ، من كلام قيل قبل المقطع أو بعده
const MIN_SLIVER: f64 = 0.3;

/// الجمل الواقعة داخل [start, end] بتوقيت يبدأ من offset (ما يقطعه الحدّان يُقصّ، وما يبقى منه ومضة يسقط)
pub fn cut(cues: &[Cue], start: f64, end: f64, offset: f64) -> Vec<Cue> {
    cues.iter()
        .filter(|c| c.end > start && c.start < end)
        .filter_map(|c| {
            let (s, e) = (c.start.max(start), c.end.min(end));
            (e - s >= MIN_SLIVER.min(c.end - c.start)).then(|| Cue {
                start: s - start + offset,
                end: e - start + offset,
                text: c.text.clone(),
            })
        })
        .collect()
}

/// ترجمة لعدة مقاطع: joined = تُدمج المقاطع متتالية في ملف واحد (كما يُدمج الفيديو)
pub fn for_sections(content: &str, sections: &[(f64, f64)]) -> String {
    let cues = parse(content);
    let mut out = Vec::new();
    let mut offset = 0.0;
    // مقطع نهايته قبل بدايته كان يطرح طوله من كل ما بعده، فتسبق الترجمة كلامها
    for (s, e) in sections.iter().filter(|(s, e)| s.is_finite() && e.is_finite() && e > s) {
        out.extend(cut(&cues, *s, *e, offset));
        offset += e - s;
    }
    write(&out)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// فاصل فيه مسافات، أو بلا فاصل: جملتان لا جملة واحدة فيها توقيت الثانية
    /// كشفه الاختبار العشوائي (fuzz.rs)
    #[test]
    fn hidden_marks_in_a_time_line_do_not_merge_cues() {
        let cues = parse("1\n00:00:01,000 --> 00:00:03,000\nأول\n2\n00:00:04,000 --> \u{202e}00:00:06,000\nثانٍ\n");
        assert_eq!(cues.iter().map(|c| c.text.as_str()).collect::<Vec<_>>(), ["أول", "ثانٍ"]);
        let odd = [Cue {
            start: 0.0,
            end: 1.0,
            text: "a\n00:00:05,000 --> 00:00:06,000".into(),
        }];
        assert_eq!(parse(&write(&odd)).len(), 1);
    }

    #[test]
    fn parse_survives_blank_lines_with_spaces_or_missing() {
        for sep in ["\r\n \r\n", "\r\n"] {
            let srt = format!("1\r\n00:00:01,000 --> 00:00:02,000\r\nHello\r\nthere{sep}2\r\n00:00:03,000 --> 00:00:04,000\r\nWorld");
            let c = parse(&srt);
            assert_eq!(c.len(), 2, "{sep:?}");
            assert_eq!(c[0].text, "Hello\nthere");
            assert_eq!((c[1].start, c[1].end, c[1].text.as_str()), (3.0, 4.0, "World"));
        }
        // بلا أرقام تسلسل، ونص فيه «-->» ليس توقيتًا
        let c = parse("00:00:01,000 --> 00:00:02,000\na --> b\n\n00:00:03,000 --> 00:00:04,000\nc");
        assert_eq!(c.len(), 2);
        assert_eq!(c[0].text, "a --> b");
    }

    #[test]
    fn decode_handles_legacy_and_bom_encodings() {
        let text = "1
00:00:01,000 --> 00:00:02,000
مرحبا بكم في هذا الفيديو، أهلًا وسهلًا
";
        let (cp1256, _, bad) = encoding_rs::WINDOWS_1256.encode(text);
        assert!(!bad);
        assert_eq!(decode(&cp1256), text, "Windows-1256");
        let mut bom = vec![0xEF, 0xBB, 0xBF];
        bom.extend_from_slice(text.as_bytes());
        assert_eq!(decode(&bom), text, "UTF-8 BOM");
        let mut utf16 = vec![0xFF, 0xFE];
        utf16.extend(text.encode_utf16().flat_map(u16::to_le_bytes));
        assert_eq!(decode(&utf16), text, "UTF-16LE");
        assert_eq!(decode(text.as_bytes()), text);
    }

    const SAMPLE: &str = "1\r\n00:00:01,000 --> 00:00:04,000\r\nHello\r\n\r\n2\r\n00:00:05,500 --> 00:00:08,000 align:start\r\nWorld\r\nline 2\r\n\r\n3\r\n00:01:00,000 --> 00:01:02,000\r\nLater\r\n";

    #[test]
    fn timestamps_round_trip() {
        assert_eq!(parse_ts("00:01:15,500"), Some(75.5));
        assert_eq!(parse_ts("1:02:03.25"), Some(3723.25), "نقطة بدل الفاصلة");
        assert_eq!(parse_ts("01:15.5"), Some(75.5), "VTT بلا ساعات");
        assert_eq!((parse_ts("0:0:1:2"), parse_ts("x:0:0"), parse_ts("15")), (None, None, None));
        assert_eq!(fmt_ts(75.5), "00:01:15,500");
        assert_eq!(fmt_ts(-3.0), "00:00:00,000", "لا وقت سالب");
        assert_eq!(fmt_ts(3723.2496), "01:02:03,250");
    }

    #[test]
    fn parses_and_writes() {
        let c = parse(SAMPLE);
        assert_eq!(c.len(), 3);
        assert_eq!(
            c[1],
            Cue {
                start: 5.5,
                end: 8.0,
                text: "World\nline 2".into()
            }
        );
        assert!(write(&c).starts_with("1\n00:00:01,000 --> 00:00:04,000\nHello\n\n2\n"));
    }

    #[test]
    fn cuts_and_shifts() {
        let c = parse(SAMPLE);
        let out = cut(&c, 3.0, 7.0, 0.0);
        assert_eq!(out.len(), 2);
        assert_eq!((out[0].start, out[0].end), (0.0, 1.0));
        assert_eq!((out[1].start, out[1].end), (2.5, 4.0));
    }

    #[test]
    fn decode_finds_utf16_without_bom_and_keeps_mostly_utf8() {
        let text = "1\r\n00:00:01,000 --> 00:00:02,000\r\nمرحبا بكم في هذا الدرس\r\n";
        let le: Vec<u8> = text.encode_utf16().flat_map(u16::to_le_bytes).collect();
        let be: Vec<u8> = text.encode_utf16().flat_map(u16::to_be_bytes).collect();
        assert!(std::str::from_utf8(&le).is_ok(), "UTF-16LE العربي بايتاته كلها ASCII");
        assert_eq!(decode(&le), text, "UTF-16LE بلا BOM");
        assert_eq!(decode(&be), text, "UTF-16BE بلا BOM");
        // UTF-8 فيه بايت تالف واحد (بعد رقم التسلسل): يبقى العربي، ويصير البايت وحده علامة استبدال
        let mut broken = text.repeat(3).into_bytes();
        broken.insert(1, 0xFF);
        let got = decode(&broken);
        assert!(got.contains("مرحبا بكم في هذا الدرس") && got.contains('\u{FFFD}'), "{got}");
        assert_eq!(parse(&got)[0].text, "مرحبا بكم في هذا الدرس");
        // Windows-1256 لا يُقرأ UTF-8 ولو صادف تسلسلًا صحيحًا
        let three = text.repeat(3);
        let (cp, _, _) = encoding_rs::WINDOWS_1256.encode(&three);
        assert_eq!(decode(&cp), three);
    }

    #[test]
    fn parse_reads_old_mac_line_ends_strips_bidi_marks_and_sorts() {
        let c = parse("1\r00:00:01,000 --> 00:00:02,000\rأهلا\r\r2\r00:00:03,000 --> 00:00:04,000\rوسهلا\r");
        assert_eq!(c.iter().map(|c| c.text.as_str()).collect::<Vec<_>>(), vec!["أهلا", "وسهلا"]);
        let c =
            parse("1\n00:00:05,000 --> 00:00:06,000\n\u{200F}ثانية.\u{200F}\n\n2\n00:00:01,000 --> 00:00:02,000\n\u{202B}أولى\u{202C}\n");
        assert_eq!(c[0].text, "أولى", "بترتيب الوقت");
        assert_eq!(c[1].text, "ثانية.", "النقطة آخر الجملة بلا علامة خفية بعدها");
    }

    #[test]
    fn write_keeps_each_cue_whole_and_readable() {
        let cue = |start: f64, end: f64, text: &str| Cue {
            start,
            end,
            text: text.into(),
        };
        let s = write(&[
            cue(5.0, 6.0, "بعدها"),
            cue(1.0, 2.0, "سطر أول\n\n  سطر ثانٍ  "),
            cue(3.0, 3.0004, "لا يظهر"),
            cue(4.0, 4.5, " \n "),
        ]);
        assert_eq!(
            s,
            "1\n00:00:01,000 --> 00:00:02,000\nسطر أول\nسطر ثانٍ\n\n2\n00:00:05,000 --> 00:00:06,000\nبعدها\n\n"
        );
        assert_eq!(parse(&s).len(), 2);
    }

    #[test]
    fn rtl_lines_get_marks_only_where_players_flip_them() {
        assert_eq!(rtl_line("قال الشيخ كلامًا"), "قال الشيخ كلامًا");
        assert_eq!(rtl_line("قال الشيخ."), "قال الشيخ.\u{200F}");
        assert_eq!(rtl_line("YouTube يقول هذا"), "\u{200F}YouTube يقول هذا");
        assert_eq!(rtl_line("3 أشياء مهمة (جدًا)"), "\u{200F}3 أشياء مهمة (جدًا)\u{200F}");
        assert_eq!(rtl_line("The word صبر means patience."), "The word صبر means patience.");
        assert_eq!(rtl_line("\u{200F}مثبّت."), "\u{200F}مثبّت.");
        assert_eq!(rtl_line("Hello."), "Hello.");
        // ما يكتبه write يقرؤه parse بلا العلامات
        let s = write(&[Cue {
            start: 0.0,
            end: 1.0,
            text: "قال الشيخ.".into(),
        }]);
        assert!(s.contains("قال الشيخ.\u{200F}"));
        assert_eq!(parse(&s)[0].text, "قال الشيخ.");
    }

    #[test]
    fn cut_drops_slivers_and_bad_sections() {
        let cue = |start: f64, end: f64, text: &str| Cue {
            start,
            end,
            text: text.into(),
        };
        let cues = [cue(8.0, 10.2, "قبل الحد"), cue(10.5, 10.7, "نعم"), cue(11.0, 14.0, "داخل")];
        let out = cut(&cues, 10.0, 20.0, 0.0);
        assert_eq!(
            out.iter().map(|c| c.text.as_str()).collect::<Vec<_>>(),
            vec!["نعم", "داخل"],
            "0.2 ث من سطر قطعه الحد تسقط"
        );
        let srt = write(&cues);
        let s = for_sections(&srt, &[(12.0, 11.0), (10.0, 12.0)]);
        let c = parse(&s);
        assert_eq!((c[0].start, c[0].text.as_str()), (0.5, "نعم"), "المقطع المقلوب لا يزيح ما بعده");
    }

    #[test]
    fn joins_sections() {
        let s = for_sections(SAMPLE, &[(0.0, 4.0), (59.0, 61.0)]);
        let c = parse(&s);
        assert_eq!(c.len(), 2);
        assert_eq!((c[0].start, c[0].end), (1.0, 4.0));
        assert_eq!((c[1].start, c[1].end), (5.0, 6.0));
        assert_eq!(c[1].text, "Later");
    }

    /// وقت سالب (أداة إزاحة): يبدأ من 0 بدل أن يُقرأ موجبًا («-00:00:01,500» كان 1.5)
    #[test]
    fn negative_time_starts_at_zero() {
        assert_eq!(parse_ts("-00:00:01,500"), Some(0.0));
        let c = parse("1\n-00:00:01,500 --> 00:00:02,000\nHi\n");
        assert_eq!(c.len(), 1);
        assert_eq!((c[0].start, c[0].end), (0.0, 2.0));
    }
}
