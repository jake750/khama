//! وقت كل كلمة، لترجمة جاهزة للمونتاج (أسطر قصيرة لا تظهر قبل أن تُنطق كلماتها).
//!
//! مصدران بلا نموذج إضافي:
//!   1. ترجمة يوتيوب التلقائية بصيغة json3: لكل كلمة `tOffsetMs` من بداية حدثها.
//!   2. whisper.cpp مع DTW (`--dtw small -ojf`): وقت كل رمز من محاذاة الانتباه، كما في مهارة arabic-word-timing
//!      (يُقدَّم 80 ms لأن DTW يقع داخل أول صوت الكلمة).
//!
//! «موازنة الترجمة مع الصوت»: نص الترجمة يُحاذى على الكلمات المسموعة (مسافة تحرير على تهجئة موحّدة)،
//! والكلمات التي لم تُسمع توزَّع بين جارتيها بطولها.

use serde::Serialize;
use serde_json::Value;

use crate::srt::Cue;

#[derive(Debug, Clone, Serialize, PartialEq)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export))]
pub struct Word {
    pub w: String,
    pub start: f64,
    pub end: f64,
    /// آخر كلمة في جملتها
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub last: bool,
}

/// DTW يقع داخل أول صوت الكلمة: نقدّمه قليلًا
const DTW_LEAD: f64 = 0.10;
/// أطول مدة معقولة لكلمة واحدة (ما زاد فهو وقفة بعدها)
const MAX_WORD: f64 = 1.2;

fn finish(mut words: Vec<Word>, ends: &[f64]) -> Vec<Word> {
    // نهاية كل كلمة: بداية التالية، أو نهاية جملتها، بحد أقصى معقول
    for i in 0..words.len() {
        let next = words.get(i + 1).map(|w| w.start);
        let cap = ends.get(i).copied().unwrap_or(f64::INFINITY);
        let end = next.unwrap_or(cap).min(cap).min(words[i].start + MAX_WORD);
        words[i].end = end.max(words[i].start + 0.05);
    }
    untangle(&mut words);
    words
}

/// كلمة بلا حرف ولا رقم: «،» مفصولة بمسافة، «-» الحوار، «…»، «»». ليست كلامًا له وقت.
/// وعلامات الوقف في المصحف (ۛ ۚ ۖ مفصولة بمسافة كما في نص التنزيل): «أبجدية» في يونيكود، فكانت كلمة بوقتها
/// تُعدّ في حد الكلمات للسطر. ما يحذفه norm كله ليس كلامًا
fn is_mark(w: &str) -> bool {
    norm(w).is_empty()
}

/// علامات الترقيم المنفصلة تُلصق بالكلمة قبلها («كلمة ،» ← «كلمة،»)، وفي أول السطر بالتي بعدها:
/// كانت كل علامة كلمة بوقتها، تُعدّ في حد الكلمات للسطر («4 كلمات» فيها «،») ويظهر لها سطر وحدها
fn glue_marks<T>(parts: Vec<(String, T)>) -> Vec<(String, T)> {
    let mut out: Vec<(String, T)> = Vec::with_capacity(parts.len());
    let mut lead = String::new();
    for (p, t) in parts {
        if !is_mark(&p) {
            out.push((std::mem::take(&mut lead) + &p, t));
        } else if let Some((prev, _)) = out.last_mut() {
            prev.push_str(&p);
        } else {
            lead.push_str(&p);
        }
    }
    out
}

/// رموز الموسيقى وحدها («♪»): وصف للصوت لا كلام، كـ«[موسيقى]»
fn is_music(w: &str) -> bool {
    !w.is_empty() && w.chars().all(|c| matches!(c, '♪' | '♫' | '♬' | '♩' | '🎵' | '🎶'))
}

/// «(موسيقى)» و«(تصفيق)» و«(Music)»: وصف للصوت بين قوسين في كلمة واحدة. ما بين قوسين من كلام
/// («(صلى الله عليه وسلم)») يبقى، فالقائمة محصورة
fn is_sound_note(w: &str) -> bool {
    let inner = w.trim_matches(|c: char| !c.is_alphanumeric());
    w.starts_with('(')
        && w.trim_end_matches(|c: char| !c.is_alphanumeric() && c != ')').ends_with(')')
        && matches!(
            norm(inner).as_str(),
            "موسيقي" | "تصفيق" | "ضحك" | "ضحكات" | "صمت" | "music" | "applause" | "laughter" | "laughs" | "silence"
        )
}

/// مقطع json3: وقته وكلماته المنطوقة
type Seg = (f64, Vec<String>);

/// ترجمة يوتيوب json3: الجمل (حدث لكل سطر) وكلماتها بأوقاتها
pub fn parse_json3(text: &str) -> (Vec<Cue>, Vec<Word>) {
    let Ok(v) = serde_json::from_str::<Value>(text) else {
        return (Vec::new(), Vec::new());
    };
    let start_of = |ev: &Value| ev["tStartMs"].as_f64().filter(|t| t.is_finite() && *t >= 0.0);
    // بترتيب الوقت. حدث بلا tStartMs لا يُعرف مكانه: كان يُعدّ عند الصفر فتقفز كلماته إلى أول الفيديو
    let mut events: Vec<&Value> = v["events"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|ev| ev["segs"].is_array() && start_of(ev).is_some())
        .collect();
    events.sort_by(|a, b| start_of(a).unwrap_or(0.0).total_cmp(&start_of(b).unwrap_or(0.0)));
    // كل حدث: بدايته، ونهايته، ومقاطعه (وقت المقطع وكلماته المنطوقة)
    let mut lines: Vec<(f64, Option<f64>, Vec<Seg>)> = Vec::new();
    for ev in events {
        let t0 = start_of(ev).unwrap_or(0.0) / 1000.0;
        let dur = ev["dDurationMs"].as_f64().filter(|d| d.is_finite() && *d > 0.0);
        let mut segs = Vec::new();
        // «[موسيقى]» و«[تصفيق]» و«[Music playing]»: وصف للصوت لا كلام. يوتيوب يعطيه وقتًا يتداخل مع
        // الكلمات حوله، فكان يظهر في الترجمة ويسبب تداخل سطرين (قيس على محاضرة حقيقية)
        let mut in_note = false;
        for s in ev["segs"].as_array().into_iter().flatten() {
            let raw = s["utf8"].as_str().unwrap_or("");
            let at = t0 + s["tOffsetMs"].as_f64().filter(|o| o.is_finite() && *o >= 0.0).unwrap_or(0.0) / 1000.0;
            // «>>» علامة تغيّر المتكلم في ترجمة يوتيوب التلقائية، لا كلام
            let spoken: Vec<String> = raw
                .split_whitespace()
                .filter(|p| {
                    let note = in_note || p.starts_with('[');
                    in_note = note && !p.ends_with(']');
                    !note && *p != ">>" && !is_music(p)
                })
                .map(str::to_string)
                .collect();
            if !spoken.is_empty() {
                segs.push((at, spoken));
            }
        }
        if !segs.is_empty() {
            lines.push((t0, dur.map(|d| t0 + d / 1000.0), segs));
        }
    }
    let mut cues = Vec::new();
    let mut words = Vec::new();
    let mut ends = Vec::new();
    for n in 0..lines.len() {
        let next = lines.get(n + 1).map(|l| l.0);
        let (t0, end, segs) = &lines[n];
        // حدث بلا مدة: يبقى حتى الحدث التالي (كان ينتهي عند بدايته، فتنتهي كلماته كلها بعد 0.05 ث)
        let spoken: usize = segs.iter().map(|s| s.1.len()).sum();
        let end = end.or(next).unwrap_or(t0 + 0.4 * spoken as f64).max(*t0);
        // مقطع فيه أكثر من كلمة (الترجمة اليدوية: السطر كله مقطع واحد): كلماته بين وقته ووقت المقطع التالي
        // أو نهاية السطر، بطولها. كانت توزَّع حتى بداية السطر التالي ولو بعد صمت طويل، وما زاد على 10
        // كلمات في مقطع واحد ينضغط في 10 ms
        let mut parts: Vec<(String, f64)> = Vec::with_capacity(spoken);
        for (k, (at, ws)) in segs.iter().enumerate() {
            let to = segs.get(k + 1).map_or(end, |s| s.0).max(*at);
            let total: usize = ws.iter().map(|w| w.chars().count() + 1).sum();
            let mut t = *at;
            for w in ws {
                parts.push((w.clone(), t));
                t += (to - at) * (w.chars().count() + 1) as f64 / total as f64;
            }
        }
        let parts = glue_marks(parts);
        if parts.is_empty() {
            continue;
        }
        let text = parts.iter().map(|p| p.0.as_str()).collect::<Vec<_>>().join(" ");
        cues.push(Cue { start: *t0, end, text });
        let count = parts.len();
        for (k, (w, t)) in parts.into_iter().enumerate() {
            words.push(Word {
                w,
                start: t,
                end: t,
                last: k + 1 == count,
            });
        }
        ends.extend(std::iter::repeat_n(end, count));
    }
    // أحداث يوتيوب التلقائية تتداخل (السطر يبقى حتى يظهر التالي): نهاية الجملة = بداية التالية.
    // سطران يبدآن معًا (نافذتان) لا يصير أولهما بطول صفر
    for i in 0..cues.len().saturating_sub(1) {
        let next = cues[i + 1].start;
        if cues[i].end > next && next > cues[i].start {
            cues[i].end = next;
        }
    }
    (cues, finish(words, &ends))
}

/// مخرجات whisper-cli `-ojf` مع `--dtw`: كلمات بأوقاتها (`offset` = بداية المقطع في الملف)
pub fn parse_whisper_json(text: &str, offset: f64) -> Vec<Word> {
    let Ok(v) = serde_json::from_str::<Value>(text) else {
        return Vec::new();
    };
    let mut words: Vec<Word> = Vec::new();
    let mut ends = Vec::new();
    let segs: Vec<&Value> = v["transcription"].as_array().into_iter().flatten().collect();
    let looped = whisper_loops(&segs);
    for (seg, _) in segs.iter().zip(&looped).filter(|(_, l)| !**l) {
        let seg_end = seg["offsets"]["to"].as_f64().unwrap_or(0.0) / 1000.0 + offset;
        let mut parts: Vec<(String, f64)> = Vec::new();
        // لكل كلمة: وقت كل رمز منها وعدد حروفه، لتصحيح بدايتها بعد جمع رموزها
        let mut toks: Vec<Vec<(f64, usize)>> = Vec::new();
        // آخر رمز كان مسافة وحدها: ما بعده كلمة جديدة
        let mut space = false;
        for tok in seg["tokens"].as_array().into_iter().flatten() {
            let t = tok["text"].as_str().unwrap_or("");
            // رموز خاصة: [_BEG_]، [_TT_123]…
            if t.starts_with("[_") || t.is_empty() {
                continue;
            }
            let dtw = tok["t_dtw"].as_f64().filter(|v| *v >= 0.0);
            let from = tok["offsets"]["from"].as_f64().unwrap_or(0.0) / 1000.0;
            let at = dtw.map_or(from, |d| d / 100.0 - DTW_LEAD).max(0.0) + offset;
            // رمز يبدأ بمسافة = كلمة جديدة، وإلا فهو تكملة الكلمة السابقة. ورمز هو مسافة وحدها (قبل ﷺ أو رمز نادر)
            // يجعل ما بعده كلمة جديدة: كان يُتخطّى فتلتصق الكلمة التالية بالسابقة («قالﷺ» بوقت «قال»)
            if t.starts_with(' ') || space || parts.is_empty() {
                let w = t.trim();
                space = w.is_empty();
                if !w.is_empty() {
                    parts.push((w.to_string(), at));
                    toks.push(vec![(at, w.chars().count())]);
                }
            } else if let Some(last) = parts.last_mut() {
                last.0.push_str(t);
                if let Some(k) = toks.last_mut() {
                    k.push((at, t.chars().count()));
                }
            }
        }
        // وقت المقطع نفسه (من رموز الوقت لا من DTW): كلمة يضعها DTW قبله بأكثر من 0.3 ث بدأت في الصمت قبله
        // («النبي» 1.1 ث قبل مقطعها، و«الضن» 1 ث، وترجمة يوتيوب تضعهما عند بداية المقطع). لا يحدث في
        // تسجيلات قرة أعين الست
        let seg_from = seg["offsets"]["from"].as_f64().map(|f| f / 1000.0 + offset);
        for (p, k) in parts.iter_mut().zip(&toks) {
            p.1 = word_start(k);
            if let Some(f) = seg_from.filter(|f| p.1 < f - SEG_EARLY) {
                p.1 = f - SEG_LEAD;
            }
        }
        // «[موسيقى]» و«(تصفيق)» و«♪»: وصف للصوت يكتبه whisper حين لا كلام، كما في ترجمة يوتيوب.
        // كان كلمة بوقتها تظهر في سطر الترجمة
        let mut in_note = false;
        parts.retain(|(w, _)| {
            let note = in_note || w.starts_with('[');
            in_note = note && !w.ends_with(']');
            !note && !is_music(w) && !is_sound_note(w)
        });
        let parts = glue_marks(parts);
        let count = parts.len();
        for (k, (w, at)) in parts.into_iter().enumerate() {
            words.push(Word {
                w,
                start: at,
                end: at,
                last: k + 1 == count,
            });
        }
        ends.extend(std::iter::repeat_n(seg_end, count));
    }
    monotone(&mut words);
    finish(words, &ends)
}

/// أقل عدد لمقاطع متتالية بالنص نفسه يُعدّ دورانًا
const LOOP: usize = 3;

/// whisper في صمت أو ضجيج خفيف يدور على جملة واحدة: على ملف ضجيج 40 ث كتب «ومصادر الثاني» تسع مرات،
/// مقطعًا كل 4 ث، فكانت تصير أسطر ترجمة ومواضيع من كلام لم يُقل. ثلاثة مقاطع متتالية فأكثر بالنص نفسه
/// (بتهجئة موحّدة) وأطوالها واحدة: يبقى أولها وحده. تكرار حقيقي مرتين («الله أكبر، الله أكبر») يبقى، وكذلك
/// التلقين (المعلم يعيد الآية ثلاثًا): أطوال الكلام المكرر تختلف، ودوران whisper مقاطع بطول واحد (4.000 ث)
fn whisper_loops(segs: &[&Value]) -> Vec<bool> {
    let keys: Vec<String> = segs
        .iter()
        .map(|s| {
            s["text"]
                .as_str()
                .unwrap_or("")
                .split_whitespace()
                .map(norm)
                .collect::<Vec<_>>()
                .join(" ")
        })
        .collect();
    let mut drop = vec![false; segs.len()];
    let mut i = 0;
    while i < keys.len() {
        let mut j = i + 1;
        while j < keys.len() && keys[j] == keys[i] {
            j += 1;
        }
        if j - i >= LOOP && !keys[i].is_empty() && even_lengths(&segs[i..j]) {
            drop[i + 1..j].fill(true);
        }
        i = j;
    }
    drop
}

/// مقاطع بطول واحد (±0.15 ث)، إلا واحدًا قد يقطعه آخر الملف
fn even_lengths(segs: &[&Value]) -> bool {
    let mut lens: Vec<f64> = segs
        .iter()
        .map(|s| (s["offsets"]["to"].as_f64().unwrap_or(0.0) - s["offsets"]["from"].as_f64().unwrap_or(0.0)) / 1000.0)
        .collect();
    lens.sort_by(f64::total_cmp);
    let mid = lens[lens.len() / 2];
    let close = lens.iter().filter(|l| (*l - mid).abs() <= 0.15).count();
    close >= LOOP && close + 1 >= lens.len()
}

/// كلمة تبدأ قبل وقت مقطعها بأكثر من هذا (ث) بدأت في الصمت قبله
const SEG_EARLY: f64 = 0.3;
/// ما يسبق به أول الكلام وقت المقطع عادة (ث)
const SEG_LEAD: f64 = 0.05;

/// قفزة بين رمزين من كلمة واحدة لا يأخذها نطق حروفها (ث)
const TOKEN_JUMP: f64 = 0.75;
/// زمن تقريبي لنطق حرف واحد (ث)، لما قبل القفزة
const LETTER: f64 = 0.06;

/// بداية كلمة من أوقات رموزها. DTW يضع أول رمز قصير («ف»، «و»، «ال») أحيانًا داخل الصمت قبل الكلمة،
/// ثانيةً أو أكثر قبل بقيتها («فهذا» 1.8 ث قبل كلامها): كانت الكلمة تبدأ في الصمت ويظهر سطرها قبل أن
/// تُقال. قفزة أكبر من 0.75 ث في أول الكلمة (قبلها حروف أقل مما بعدها): البداية من الرمز بعد القفزة
/// ناقص زمن الحروف قبله. قفزة قرب آخر الكلمة (مدّ آخرها) لا تمسّ بدايتها
fn word_start(toks: &[(f64, usize)]) -> f64 {
    let first = toks.first().map_or(0.0, |t| t.0);
    let total: usize = toks.iter().map(|t| t.1).sum();
    let mut before = 0;
    let mut start = first;
    for k in 1..toks.len() {
        before += toks[k - 1].1;
        if before * 2 > total {
            break;
        }
        if toks[k].0 - toks[k - 1].0 > TOKEN_JUMP {
            start = (toks[k].0 - LETTER * before as f64).max(toks[k - 1].0);
        }
    }
    start
}

/// DTW قد يعطي كلمة وقتًا بعيدًا، قبل ما قبلها أو بعد ما بعدها. كان كل ما بعد وقت متأخر يُدفع وراءه
/// (+0.01 ث لكل كلمة)، فيتأخر المقطع كله لأجل رمز واحد. تبقى أطول سلسلة أوقات متصاعدة، وما خرج عنها
/// يوضع بالتساوي بين جارتيه الباقيتين
fn monotone(words: &mut [Word]) {
    let n = words.len();
    if n < 2 || words.windows(2).all(|p| p[1].start >= p[0].start) {
        return;
    }
    // أطول سلسلة غير متناقصة (ترتيب الصبر): آخر كل طول، ومن قبل كل كلمة فيها
    let mut tails: Vec<usize> = Vec::new();
    let mut prev = vec![usize::MAX; n];
    for i in 0..n {
        let s = words[i].start;
        let pos = tails.partition_point(|&k| words[k].start <= s);
        if pos > 0 {
            prev[i] = tails[pos - 1];
        }
        if pos == tails.len() {
            tails.push(i);
        } else {
            tails[pos] = i;
        }
    }
    let mut keep = vec![false; n];
    let mut k = tails.last().copied().unwrap_or(0);
    loop {
        keep[k] = true;
        if prev[k] == usize::MAX {
            break;
        }
        k = prev[k];
    }
    let mut i = 0;
    while i < n {
        if keep[i] {
            i += 1;
            continue;
        }
        let mut j = i;
        while j < n && !keep[j] {
            j += 1;
        }
        let gap = (j - i + 1) as f64;
        let t0 = i.checked_sub(1).map(|a| words[a].start);
        let t1 = words.get(j).map(|w| w.start);
        for q in 0..j - i {
            let step = (q + 1) as f64;
            words[i + q].start = match (t0, t1) {
                (Some(a), Some(b)) => a + (b - a) * step / gap,
                (Some(a), None) => a + MIN_WORD * step,
                (None, Some(b)) => (b - MIN_WORD * (gap - step)).max(0.0),
                (None, None) => words[i + q].start,
            };
        }
        i = j;
    }
}

/// أشكال العرض العربية (FE80–FEFC) ← الحرف نفسه: نص منسوخ من PDF يأتي بها («ﺍﻟﺼﻼﺓ»)، فلا يطابق
/// أي كلمة مسموعة. لكل حرف شكلان أو أربعة متتالية
const PRESENTATION: &[(u32, u32, &str)] = &[
    (0xFE80, 1, "ء"),
    (0xFE81, 2, "آ"),
    (0xFE83, 2, "أ"),
    (0xFE85, 2, "ؤ"),
    (0xFE87, 2, "إ"),
    (0xFE89, 4, "ئ"),
    (0xFE8D, 2, "ا"),
    (0xFE8F, 4, "ب"),
    (0xFE93, 2, "ة"),
    (0xFE95, 4, "ت"),
    (0xFE99, 4, "ث"),
    (0xFE9D, 4, "ج"),
    (0xFEA1, 4, "ح"),
    (0xFEA5, 4, "خ"),
    (0xFEA9, 2, "د"),
    (0xFEAB, 2, "ذ"),
    (0xFEAD, 2, "ر"),
    (0xFEAF, 2, "ز"),
    (0xFEB1, 4, "س"),
    (0xFEB5, 4, "ش"),
    (0xFEB9, 4, "ص"),
    (0xFEBD, 4, "ض"),
    (0xFEC1, 4, "ط"),
    (0xFEC5, 4, "ظ"),
    (0xFEC9, 4, "ع"),
    (0xFECD, 4, "غ"),
    (0xFED1, 4, "ف"),
    (0xFED5, 4, "ق"),
    (0xFED9, 4, "ك"),
    (0xFEDD, 4, "ل"),
    (0xFEE1, 4, "م"),
    (0xFEE5, 4, "ن"),
    (0xFEE9, 4, "ه"),
    (0xFEED, 2, "و"),
    (0xFEEF, 2, "ى"),
    (0xFEF1, 4, "ي"),
    (0xFEF5, 2, "لآ"),
    (0xFEF7, 2, "لأ"),
    (0xFEF9, 2, "لإ"),
    (0xFEFB, 2, "لا"),
];

fn unpresent(c: char, out: &mut String) {
    let u = c as u32;
    match PRESENTATION.iter().find(|(s, n, _)| u >= *s && u < s + n) {
        Some((_, _, base)) => out.push_str(base),
        None => out.push(c),
    }
}

/// تهجئة موحّدة للمقارنة: بلا تشكيل ولا تطويل ولا علامات، والهمزات على ألف ألفٌ وعلى واو واوٌ وعلى ياء ياءٌ
/// (شؤون = شوون، شئون = شيون: يبقى بينهما حرف تقبله مسافة التحرير)، والتاء المربوطة هاء، والألف المقصورة
/// ياء، والياء والكاف الفارسيتان عربيتان (لوحة مفاتيح فارسية)، والأرقام الهندية والفارسية أرقام عادية،
/// وأشكال العرض حروفها
pub fn norm(w: &str) -> String {
    let mut plain = String::with_capacity(w.len());
    for c in w.chars() {
        unpresent(c, &mut plain);
    }
    plain
        .chars()
        // التشكيل وعلامات المصحف (الوقف والصلة الصغيرة) حروف «أبجدية» في يونيكود: تُحذف صراحة
        .filter(|c| !matches!(c, '\u{064B}'..='\u{065F}' | '\u{0670}' | '\u{0640}' | '\u{06D6}'..='\u{06ED}') && c.is_alphanumeric())
        .map(|c| match c {
            'أ' | 'إ' | 'آ' | 'ٱ' => 'ا',
            'ؤ' => 'و',
            'ئ' | 'ی' => 'ي',
            'ى' => 'ي',
            'ة' => 'ه',
            'ک' => 'ك',
            '٠'..='٩' => char::from(b'0' + (c as u32 - '٠' as u32) as u8),
            '۰'..='۹' => char::from(b'0' + (c as u32 - '۰' as u32) as u8),
            c => c.to_lowercase().next().unwrap_or(c),
        })
        .collect()
}

#[cfg(test)]
fn similar(a: &str, b: &str) -> bool {
    let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    similar_chars(&a, &b, &mut Vec::new(), &mut Vec::new())
}

/// الحروف مقطّعة مسبقًا ومخزنا الصفين يُعاد استعمالهما: تُستدعى لكل خانة في نافذة المحاذاة
fn similar_chars(a: &[char], b: &[char], prev: &mut Vec<usize>, cur: &mut Vec<usize>) -> bool {
    if a == b {
        return true;
    }
    let n = a.len().max(b.len());
    // فرق الطول وحده حدّ أدنى لمسافة التحرير: يُرفض قبل حسابها (أغلب الخانات)
    if n < 3 || a.len().abs_diff(b.len()) * 3 > n {
        return false;
    }
    // مسافة تحرير بسيطة: كلمة تختلف في حرف أو حرفين تُعدّ نفسها (whisper يخطئ في الهمزات والحروف المتقاربة)
    prev.clear();
    prev.extend(0..=b.len());
    for i in 1..=a.len() {
        cur.clear();
        cur.resize(b.len() + 1, i);
        for j in 1..=b.len() {
            cur[j] = (prev[j] + 1)
                .min(cur[j - 1] + 1)
                .min(prev[j - 1] + usize::from(a[i - 1] != b[j - 1]));
        }
        std::mem::swap(prev, cur);
    }
    prev[b.len()] * 3 <= n
}

/// أوسع نافذة حول القطر: فرق كبير في عدد الكلمات (ترجمة إنجليزية لصوت عربي، أو موسيقى طويلة لم تُفرَّغ)
/// كان يحجز (عدد الكلمات × ضعف الفرق) خانة: نحو 1.5 GB لمحاضرة ثلاث ساعات. ما خارجها يُوزَّع كغير المطابَق
const MAX_BAND: usize = 2000;

/// «موازنة الترجمة مع الصوت»: كلمات الترجمة بأوقات الكلمات المسموعة.
/// المطابقة بمحاذاة تسلسلين (LCS على التهجئة الموحّدة)؛ ما لم يُطابَق يوزَّع بين جارتيه داخل جملته.
pub fn align(cues: &[Cue], heard: &[Word]) -> Vec<Word> {
    // علامات الترقيم المنفصلة في نص الترجمة («قال ، ثم») تُلصق بجارتها داخل جملتها
    let script: Vec<(String, usize)> = cues
        .iter()
        .enumerate()
        .flat_map(|(ci, c)| glue_marks(c.text.split_whitespace().map(|w| (w.to_string(), ci)).collect()))
        .collect();
    let (a, b): (Vec<Vec<char>>, Vec<Vec<char>>) = (
        script.iter().map(|(w, _)| norm(w).chars().collect()).collect(),
        heard.iter().map(|w| norm(&w.w).chars().collect()).collect(),
    );
    let (mut ra, mut rb) = (Vec::new(), Vec::new());
    // التطابق التام يزن ضعف القريب: «موصًى» تقترب من «اوصى» المسموعة، لكن «أوصى» بعدها تطابقها تمامًا،
    // ومع وزن واحد كان التعادل يُحسم للأقرب فتنزاح خمس كلمات ثانيتين
    let mut weight = |i: usize, j: usize| {
        if a[i] == b[j] {
            2
        } else {
            u32::from(similar_chars(&a[i], &b[j], &mut ra, &mut rb))
        }
    };
    // LCS بالبرمجة الديناميكية (نص ساعة ≈ 9000 كلمة: نافذة حول القطر تكفي لأن النصين متقاربان).
    // تُحفظ القيم في صفين فقط، واتجاه كل خانة في بتّين: ساعة كانت تحجز نحو 14 م.ب، والآن أقل من 1
    let (n, m) = (a.len(), b.len());
    let mut matched: Vec<Option<usize>> = vec![None; n];
    if n > 0 && m > 0 {
        let band = 200usize.max(n.abs_diff(m) + 50).min(MAX_BAND);
        let width = (2 * band + 1).min(m);
        let lo_of = |i: usize| (i * m / n).saturating_sub(band).max(1);
        let hi_of = |i: usize| (i * m / n + band).min(m);
        // الاتجاه: 0 مطابقة قطرية، 1 أعلى، 2 يسار
        const DIAG: u8 = 0;
        const UP: u8 = 1;
        const LEFT: u8 = 2;
        let mut dirs = vec![0u8; ((n + 1) * width).div_ceil(4)];
        let set_dir = |dirs: &mut [u8], k: usize, d: u8| dirs[k / 4] |= d << ((k % 4) * 2);
        let dir_at = |dirs: &[u8], k: usize| (dirs[k / 4] >> ((k % 4) * 2)) & 3;
        // u32: أكثر من 65535 كلمة مطابقة (محاضرة سبع ساعات) كانت تلتفّ بصمت.
        // ما خارج نافذة صفه صفر، كما كان في الجدول الكامل
        let (mut prev, mut cur) = (vec![0u32; width], vec![0u32; width]);
        let mut prev_lo = 1;
        let val = |row: &[u32], lo: usize, j: usize| if j < lo || j - lo >= width { 0 } else { row[j - lo] };
        for i in 1..=n {
            let (lo, hi) = (lo_of(i), hi_of(i));
            cur.fill(0);
            for j in lo..=hi {
                let w = weight(i - 1, j - 1);
                let up = val(&prev, prev_lo, j);
                let left = if j > lo { cur[j - 1 - lo] } else { 0 };
                let diag = val(&prev, prev_lo, j - 1) + w;
                let (v, d) = if w > 0 && diag >= up.max(left) {
                    (diag, DIAG)
                } else if up >= left {
                    (up, UP)
                } else {
                    (left, LEFT)
                };
                cur[j - lo] = v;
                set_dir(&mut dirs, i * width + (j - lo), d);
            }
            std::mem::swap(&mut prev, &mut cur);
            prev_lo = lo;
        }
        let (mut i, mut j) = (n, m);
        while i > 0 && j > 0 {
            // خارج النافذة: نحوها (يسارًا إن تجاوزها، وإلا لأعلى)
            let d = if j > hi_of(i) {
                LEFT
            } else if j < lo_of(i) {
                UP
            } else {
                dir_at(&dirs, i * width + (j - lo_of(i)))
            };
            match d {
                DIAG => {
                    matched[i - 1] = Some(j - 1);
                    i -= 1;
                    j -= 1;
                }
                UP => i -= 1,
                _ => j -= 1,
            }
        }
    }
    drop_far_matches(&mut matched, &script, cues, heard);
    let mut times: Vec<Option<(f64, f64)>> = matched.iter().map(|m| m.map(|j| (heard[j].start, heard[j].end))).collect();
    pair_splits(&mut times, &matched, &a, &b, heard);
    // ما لم يُطابَق: بين آخر مطابَق قبله وأول مطابَق بعده (أو حدود الجملة)، بطول الكلمة
    let mut out: Vec<Word> = Vec::with_capacity(n);
    // هل الكلمة الأخيرة في `out` مسموعة (لها وقتها من التفريغ)؟
    let mut prev_heard = false;
    let mut i = 0;
    while i < n {
        if let Some((s, e)) = times[i] {
            out.push(Word {
                w: script[i].0.clone(),
                start: s,
                end: e,
                last: false,
            });
            prev_heard = true;
            i += 1;
            continue;
        }
        let mut j = i;
        while j < n && times[j].is_none() {
            j += 1;
        }
        // كل جملة على حدة: ما فات من جملتين لا يمتد على الصمت أو الموسيقى بينهما،
        // ويبقى داخل وقت جملته (من بدايتها أو بعد آخر كلمة قبلها، إلى نهايتها أو أول مطابَق بعده)
        while i < j {
            let ci = script[i].1;
            let mut g = i;
            while g < j && script[g].1 == ci {
                g += 1;
            }
            let cue = &cues[ci];
            let next = if g == j && j < n {
                times[j].unwrap().0.min(cue.end)
            } else {
                cue.end
            };
            let room = 0.05 * (g - i) as f64;
            let total: usize = (i..g).map(|k| script[k].0.chars().count() + 1).sum();
            // من بداية الجملة، إلا إن سُمعت الكلمة التالية قبلها (ترجمة متأخرة، وهي ما يُصلحه التزامن):
            // عندها قبل تلك الكلمة مباشرة، وإلا انتهت الكلمات قبل أن تبدأ
            let mut from = out.last().map_or(0.0, |w| w.end).max(cue.start.min(next - room));
            // لا مكان بين كلمتين مسموعتين متلاصقتين: ما لم يُسمع قيل داخل التي قبله (التفريغ ألصقه بها أو
            // أسقطه)، فيأخذ من وقتها بطوله. كان يأخذ 0.05 ث لكل كلمة فوق الكلمة التالية، فتتأخر هي وما بعدها
            // وكذلك كلمة مسموعة ممدودة حتى التالية في جملتها نفسها (SW-47). من جملة قبلها لا: كانت الفائتة تبدأ
            // قبل جملتها («وش ظلمًا» 1.4 ث قبل سطرها في محاضرة يوتيوب)
            let same_cue = i > 0 && script[i - 1].1 == ci;
            if prev_heard
                && (same_cue || next - from < room)
                && let Some(p) = out.last_mut()
            {
                let own = (p.w.chars().count() + 1) as f64;
                let cut = p.start + (next.max(p.start) - p.start) * own / (own + total as f64);
                if cut > p.start + 0.02 && cut < from {
                    p.end = cut;
                    from = cut;
                }
            }
            let to = next.max(from + room);
            let mut t = from;
            for (w, _) in &script[i..g] {
                let d = (to - from) * (w.chars().count() + 1) as f64 / total as f64;
                out.push(Word {
                    w: w.clone(),
                    start: t,
                    end: t + d,
                    last: false,
                });
                t += d;
            }
            prev_heard = false;
            i = g;
        }
    }
    for k in 0..out.len() {
        out[k].last = script.get(k + 1).is_none_or(|(_, c)| *c != script[k].1);
        if k > 0 && out[k].start < out[k - 1].start {
            out[k].start = out[k - 1].start;
        }
    }
    untangle(&mut out);
    out
}

/// أبعد ما تبتعد مطابقة عن وقت جملتها زيادةً على جاراتها (ث)
const FAR: f64 = 4.0;

/// مطابقة تبعد عن وقت جملتها أكثر من 4 ث مما تبعده المطابقات حولها: كلمة شائعة («الله»، «في») طابقت
/// نظيرتها بعد مقطع فاته التفريغ أو فاتته الترجمة، فكانت تأخذ وقتًا بعيدًا وتمدّ ما حولها عليه. تُترك
/// فتوزَّع داخل جملتها. ترجمة متأخرة كلها بالقدر نفسه لا يُترك منها شيء (جاراتها مثلها)
fn drop_far_matches(matched: &mut [Option<usize>], script: &[(String, usize)], cues: &[Cue], heard: &[Word]) {
    const NEAR: usize = 10;
    let devs: Vec<(usize, f64)> = matched
        .iter()
        .enumerate()
        .filter_map(|(i, m)| {
            let h = heard[(*m)?].start;
            let c = &cues[script[i].1];
            Some((i, h - h.clamp(c.start, c.end.max(c.start))))
        })
        .collect();
    let mut around = Vec::with_capacity(2 * NEAR);
    for k in 0..devs.len() {
        around.clear();
        let (lo, hi) = (k.saturating_sub(NEAR), (k + NEAR + 1).min(devs.len()));
        around.extend((lo..hi).filter(|x| *x != k).map(|x| devs[x].1));
        if around.len() < 4 {
            continue;
        }
        around.sort_by(f64::total_cmp);
        if (devs[k].1 - around[around.len() / 2]).abs() > FAR {
            matched[devs[k].0] = None;
        }
    }
}

/// كلمتان في النص سُمعتا كلمة واحدة («عبد الله» ← «عبدالله»، «إن شاء» ← «إنشاء»)، أو كلمة سُمعت كلمتين:
/// المحاذاة لا تطابقهما لأن كل جزء وحده بعيد عن الكلمة كلها، فكانتا توزَّعان تخمينًا. بين كل مطابقتين
/// تُبحث الكلمات غير المطابَقة عن هذا النمط (حتى ثلاث كلمات مسموعة للأمام)
fn pair_splits(times: &mut [Option<(f64, f64)>], matched: &[Option<usize>], a: &[Vec<char>], b: &[Vec<char>], heard: &[Word]) {
    let (n, m) = (a.len(), b.len());
    let (mut ra, mut rb) = (Vec::new(), Vec::new());
    let cat = |x: &[char], y: &[char]| -> Vec<char> { x.iter().chain(y).copied().collect() };
    let joinable = |x: &[char], y: &[char]| !x.is_empty() && !y.is_empty() && x.len() + y.len() >= 4;
    let mut i = 0;
    while i < n {
        if matched[i].is_some() {
            i += 1;
            continue;
        }
        let i0 = i;
        while i < n && matched[i].is_none() {
            i += 1;
        }
        // الكلمات المسموعة بين المطابقتين حول هذه الفجوة
        let lo = i0.checked_sub(1).and_then(|k| matched[k]).map_or(0, |j| j + 1);
        let hi = matched.get(i).copied().flatten().unwrap_or(m);
        let (mut k, mut j) = (i0, lo);
        while k < i && j < hi {
            let mut hit = false;
            let from = j;
            for jj in from..hi.min(from + 3) {
                if k + 1 < i && joinable(&a[k], &a[k + 1]) && similar_chars(&cat(&a[k], &a[k + 1]), &b[jj], &mut ra, &mut rb) {
                    let w = &heard[jj];
                    let share = a[k].len() as f64 / (a[k].len() + a[k + 1].len()) as f64;
                    let mid = w.start + (w.end - w.start) * share;
                    times[k] = Some((w.start, mid));
                    times[k + 1] = Some((mid, w.end));
                    (k, j, hit) = (k + 2, jj + 1, true);
                    break;
                }
                if jj + 1 < hi && joinable(&b[jj], &b[jj + 1]) && similar_chars(&a[k], &cat(&b[jj], &b[jj + 1]), &mut ra, &mut rb) {
                    times[k] = Some((heard[jj].start, heard[jj + 1].end));
                    (k, j, hit) = (k + 1, jj + 2, true);
                    break;
                }
            }
            if !hit {
                k += 1;
            }
        }
    }
}

/// أقصر مدة لكلمة (ث): الواجهة تُسقط من الأسطر كلمة أقصر من 10 ms
const MIN_WORD: f64 = 0.02;

/// كلمات بوقت واحد أو متداخلة: تُوزَّع بين بدايتها وآخر ما تنتهي إليه (بلا تجاوز الكلمة التالية) بطولها،
/// فلا تتداخل كلمتان ولا تقصر كلمة عن 20 ms. كانت الكلمة تنتهي فوق التالية، والواجهة تؤخّر التالية لأجلها
/// فيتراكم التأخير، وكلمة بطول صفر تختفي من نص السطر
fn untangle(words: &mut [Word]) {
    let n = words.len();
    let mut i = 0;
    while i < n {
        let mut j = i + 1;
        // والكلمة التي يبلغها توزيع المجموعة (كل كلمة 20 ms على الأقل) تدخل فيها: ثلاث كلمات على إطار DTW واحد
        // ثم كلمة بعد 30 ms كانت المجموعة تمتد فوقها فتبدأ قبل سابقتها
        while j < n && (words[j].start < words[j - 1].start + MIN_WORD || words[j].start < words[i].start + MIN_WORD * (j - i) as f64) {
            j += 1;
        }
        if j - i > 1 {
            let from = words[i].start;
            let reach = words[i..j].iter().map(|w| w.end).fold(from, f64::max);
            let to = words
                .get(j)
                .map_or(reach, |w| reach.min(w.start))
                .max(from + MIN_WORD * (j - i) as f64);
            // مدى ضيق: بالتساوي، فلا تقصر كلمة من حرف بجانب كلمة طويلة عن الحد الأدنى
            let weight = |w: &Word| {
                if to - from < 0.1 * (j - i) as f64 {
                    1
                } else {
                    w.w.chars().count() + 1
                }
            };
            let total: usize = words[i..j].iter().map(weight).sum();
            let mut t = from;
            for w in &mut words[i..j] {
                let d = (to - from) * weight(w) as f64 / total as f64;
                (w.start, w.end) = (t, t + d);
                t += d;
            }
        }
        i = j;
    }
    for k in 0..n {
        let next = words.get(k + 1).map_or(f64::INFINITY, |w| w.start);
        let w = &mut words[k];
        w.end = w.end.max(w.start + MIN_WORD).min(next.max(w.start + 0.01));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_youtube_json3_word_times() {
        let j = r#"{"events":[
            {"tStartMs":1000,"dDurationMs":3000,"segs":[{"utf8":"السلام"},{"utf8":" عليكم","tOffsetMs":600},{"utf8":" ورحمة","tOffsetMs":1200}]},
            {"tStartMs":3500,"dDurationMs":10,"aAppend":1,"segs":[{"utf8":"\n"}]},
            {"tStartMs":3600,"dDurationMs":2000,"segs":[{"utf8":">> الله"},{"utf8":" [موسيقى]","tOffsetMs":300},{"utf8":" [Music","tOffsetMs":400},{"utf8":" playing]","tOffsetMs":500}]}
        ]}"#;
        let (cues, words) = parse_json3(j);
        assert_eq!(cues.len(), 2);
        assert_eq!(cues[0].text, "السلام عليكم ورحمة");
        assert_eq!(cues[0].end, 3.6, "السطر ينتهي حين يبدأ التالي");
        let w: Vec<(&str, f64)> = words.iter().map(|w| (w.w.as_str(), w.start)).collect();
        assert_eq!(w, vec![("السلام", 1.0), ("عليكم", 1.6), ("ورحمة", 2.2), ("الله", 3.6)]);
        assert!((words[0].end - 1.6).abs() < 1e-9);
        assert!(words[2].last && !words[1].last);
    }

    #[test]
    fn reads_whisper_dtw_tokens() {
        let j = r#"{"transcription":[{"offsets":{"from":0,"to":2000},"tokens":[
            {"text":"[_BEG_]","offsets":{"from":0,"to":0},"t_dtw":-1},
            {"text":" الحج","offsets":{"from":0,"to":400},"t_dtw":30},
            {"text":" عب","offsets":{"from":400,"to":600},"t_dtw":70},
            {"text":"ادة","offsets":{"from":600,"to":800},"t_dtw":80},
            {"text":"[_TT_100]","offsets":{"from":2000,"to":2000},"t_dtw":-1}
        ]}]}"#;
        let w = parse_whisper_json(j, 10.0);
        assert_eq!(w.len(), 2);
        assert_eq!(w[1].w, "عبادة");
        assert!((w[0].start - 10.20).abs() < 1e-9, "{}", w[0].start);
        assert!((w[1].start - 10.60).abs() < 1e-9);
        assert!((w[1].end - 11.80).abs() < 1e-9, "لا تتجاوز الكلمة أقصى مدة: {}", w[1].end);
        assert!(w[1].last);
    }

    /// ملف ضجيج 40 ث: «ومصادر الثاني» تسع مرات. يبقى أولها، وتكرار مرتين حقيقي يبقى كما هو
    #[test]
    fn whisper_loops_on_noise_are_dropped() {
        let seg = |from: u32, text: &str| {
            let toks: Vec<String> = text
                .split(' ')
                .enumerate()
                .map(|(k, w)| {
                    format!(
                        r#"{{"text":" {w}","offsets":{{"from":0,"to":0}},"t_dtw":{}}}"#,
                        from / 10 + 50 * k as u32
                    )
                })
                .collect();
            format!(
                r#"{{"offsets":{{"from":{from},"to":{}}},"text":" {text}","tokens":[{}]}}"#,
                from + 4000,
                toks.join(",")
            )
        };
        let mut segs = vec![seg(0, "الله أكبر"), seg(4000, "الله أكبر"), seg(8000, "بحاجة لتجمع")];
        segs.extend((0..9).map(|k| seg(12000 + 4000 * k, "ومصادر الثاني")));
        let w = parse_whisper_json(&format!(r#"{{"transcription":[{}]}}"#, segs.join(",")), 0.0);
        let text: Vec<&str> = w.iter().map(|w| w.w.as_str()).collect();
        assert_eq!(text, ["الله", "أكبر", "الله", "أكبر", "بحاجة", "لتجمع", "ومصادر", "الثاني"]);
        // التلقين: الآية نفسها ثلاث مرات بأطوال مختلفة تبقى كلها
        let teach = |from: u32, to: u32| {
            format!(
                r#"{{"offsets":{{"from":{from},"to":{to}}},"text":" قل هو الله أحد","tokens":[{{"text":" قل","offsets":{{"from":0,"to":0}},"t_dtw":{}}}]}}"#,
                from / 10
            )
        };
        let segs = [teach(0, 2600), teach(5000, 8100), teach(10000, 12300)];
        let w = parse_whisper_json(&format!(r#"{{"transcription":[{}]}}"#, segs.join(",")), 0.0);
        assert_eq!(w.len(), 3);
    }

    /// «النبي» في محاضرة يوتيوب: DTW 1.1 ث قبل مقطعها (110.2 ث)، وترجمة يوتيوب عند 110.16
    #[test]
    fn word_far_before_its_segment_starts_with_the_segment() {
        let j = r#"{"transcription":[{"offsets":{"from":110200,"to":112300},"tokens":[
            {"text":" الن","offsets":{"from":110200,"to":110200},"t_dtw":10916},
            {"text":"بي","offsets":{"from":110200,"to":110200},"t_dtw":11036},
            {"text":" صلى","offsets":{"from":110200,"to":110200},"t_dtw":11050}
        ]}]}"#;
        let w = parse_whisper_json(j, 0.0);
        assert!((w[0].start - (110.2 - SEG_LEAD)).abs() < 1e-9, "{}", w[0].start);
        assert!((w[1].start - (110.5 - DTW_LEAD)).abs() < 1e-9);
    }

    /// ما لم يُسمع في أول جملة لا يأخذ من كلمة مسموعة في الجملة قبلها: يبقى في جملته
    #[test]
    fn unheard_words_do_not_start_before_their_own_line() {
        let cues = vec![
            Cue {
                start: 3.0,
                end: 5.8,
                text: "هذا أبو بكر".into(),
            },
            Cue {
                start: 6.0,
                end: 7.6,
                text: "وش ظلمًا كثيرًا".into(),
            },
        ];
        let h = |w: &str, s: f64, e: f64| Word {
            w: w.into(),
            start: s,
            end: e,
            last: false,
        };
        let heard = [h("هذا", 3.2, 3.4), h("هو", 3.4, 3.5), h("بكر", 3.5, 4.7), h("كثيرا", 6.6, 7.0)];
        let out = align(&cues, &heard);
        assert!(out[3].start >= 6.0 - 1e-9, "«وش» في سطرها: {}", out[3].start);
    }

    /// «فهذا» على الملف الحقيقي: «ف» عند 39.2 ث في الصمت و«هذا» عند 41.06. البداية بعد القفزة لا قبلها،
    /// وقفزة قرب آخر الكلمة (مدّ آخرها) لا تمسّ بدايتها
    #[test]
    fn early_first_token_does_not_start_the_word_in_the_pause() {
        let j = r#"{"transcription":[{"offsets":{"from":0,"to":5000},"tokens":[
            {"text":" ف","offsets":{"from":0,"to":0},"t_dtw":120},
            {"text":"ه","offsets":{"from":0,"to":0},"t_dtw":306},
            {"text":"ذا","offsets":{"from":0,"to":0},"t_dtw":316},
            {"text":" بالف","offsets":{"from":0,"to":0},"t_dtw":330},
            {"text":"ريض","offsets":{"from":0,"to":0},"t_dtw":340},
            {"text":"ة","offsets":{"from":0,"to":0},"t_dtw":440}
        ]}]}"#;
        let w = parse_whisper_json(j, 0.0);
        assert_eq!(w[0].w, "فهذا");
        assert!((w[0].start - (3.06 - DTW_LEAD - LETTER)).abs() < 1e-9, "{}", w[0].start);
        assert!((w[1].start - (3.30 - DTW_LEAD)).abs() < 1e-9, "{}", w[1].start);
    }

    /// كلمة مسموعة تمتد حتى التالية (لا نهاية لها في التفريغ) وبعدها ما لم يُسمع («يعني [الله عز وجل] أوصى»):
    /// كانت تأخذ المدى كله وتنضغط الكلمات الفائتة في آخره
    #[test]
    fn unheard_words_share_the_stretched_time_of_the_word_before() {
        let cues = vec![Cue {
            start: 0.0,
            end: 5.0,
            text: "يعني الله عز وجل أوصى".into(),
        }];
        let h = |w: &str, s: f64, e: f64| Word {
            w: w.into(),
            start: s,
            end: e,
            last: false,
        };
        let out = align(&cues, &[h("يعني", 1.0, 2.2), h("اوصى", 2.4, 2.9)]);
        assert_eq!(out.len(), 5);
        assert!(out[1].start < 1.6, "«الله» بعد «يعني» لا في آخر المدى: {}", out[1].start);
        assert!(out[0].end <= out[1].start + 1e-9 && out[3].end <= 2.4 + 1e-9);
    }

    #[test]
    fn aligns_subtitle_text_to_heard_words() {
        let cues = vec![Cue {
            start: 0.0,
            end: 4.0,
            text: "إنّ الحجَّ عبادةٌ عظيمة جداً".into(),
        }];
        let h = |w: &str, s: f64| Word {
            w: w.into(),
            start: s,
            end: s + 0.4,
            last: false,
        };
        // whisper سمع «ان الحج عباده عظيمه» وفاتته «جداً»
        let heard = vec![h("ان", 0.5), h("الحج", 1.0), h("عباده", 1.5), h("عظيمه", 2.0)];
        let out = align(&cues, &heard);
        assert_eq!(out.len(), 5);
        assert_eq!(out[0].w, "إنّ");
        assert_eq!((out[0].start, out[2].start, out[3].start), (0.5, 1.5, 2.0));
        // الكلمة التي لم تُسمع: بعد السابقة وقبل نهاية الجملة
        assert!(out[4].start >= out[3].end - 1e-9 && out[4].end <= 4.0 + 1e-9);
        assert!(out[4].last);
    }

    /// ما لم يُسمع لا يمتد على الموسيقى بين جملتين: كلمتا الجملة الأولى تبقيان قبل 12 ث،
    /// وأول كلمة في الثانية تبدأ مع جملتها عند 40 ث
    #[test]
    fn unmatched_words_stay_inside_their_cue() {
        let cue = |start: f64, end: f64, text: &str| Cue {
            start,
            end,
            text: text.into(),
        };
        let cues = vec![cue(10.0, 12.0, "قال الشيخ كلاما"), cue(40.0, 42.0, "ثم سكت طويلا")];
        let h = |w: &str, s: f64| Word {
            w: w.into(),
            start: s,
            end: s + 0.4,
            last: false,
        };
        let out = align(&cues, &[h("قال", 10.0), h("طويلا", 41.5)]);
        assert_eq!(out.len(), 6);
        assert!(out[1].start >= 10.4 - 1e-9 && out[2].end <= 12.0 + 1e-9, "{:?}", out);
        assert!(out[2].last);
        assert!((out[3].start - 40.0).abs() < 1e-9 && out[4].end <= 41.5 + 1e-9, "{:?}", out);
        assert_eq!(out[5].start, 41.5);
    }

    #[test]
    fn late_cue_words_end_after_they_start() {
        // الترجمة متأخرة: الجملة [41، 43] وسُمعت «سكت» عند 40.2 و«طويلا» عند 40.6
        let cues = vec![Cue {
            start: 41.0,
            end: 43.0,
            text: "ثم سكت طويلا".into(),
        }];
        let h = |w: &str, s: f64| Word {
            w: w.into(),
            start: s,
            end: s + 0.4,
            last: false,
        };
        let out = align(&cues, &[h("سكت", 40.2), h("طويلا", 40.6)]);
        assert_eq!(out.len(), 3);
        assert!(out.iter().all(|w| w.end > w.start), "{:?}", out);
        assert!(out[0].end <= 40.2 + 1e-9 && out[1].start == 40.2, "{:?}", out);
    }

    #[test]
    fn aligns_long_lecture_inside_the_band() {
        // محاضرة طويلة: كلمات مختلفة كلها، whisper فاتته كل كلمة سابعة وسمع كلمة زائدة كل 50
        let vocab = ["علم", "صبر", "قلب", "نور", "باب", "درس", "خير", "وقت", "عمل", "حق", "فهم"];
        let word = |k: usize| format!("{}{}", vocab[k % vocab.len()], k / vocab.len());
        let n = 2000;
        let cues: Vec<Cue> = (0..n / 10)
            .map(|c| Cue {
                start: c as f64 * 5.0,
                end: c as f64 * 5.0 + 5.0,
                text: (c * 10..c * 10 + 10).map(word).collect::<Vec<_>>().join(" "),
            })
            .collect();
        let mut heard = Vec::new();
        for k in 0..n {
            if k % 50 == 0 {
                heard.push(Word {
                    w: "زائدة".into(),
                    start: k as f64 * 0.5,
                    end: k as f64 * 0.5 + 0.1,
                    last: false,
                });
            }
            if k % 7 != 3 {
                heard.push(Word {
                    w: word(k),
                    start: k as f64 * 0.5,
                    end: k as f64 * 0.5 + 0.4,
                    last: false,
                });
            }
        }
        let out = align(&cues, &heard);
        assert_eq!(out.len(), n);
        for (k, w) in out.iter().enumerate() {
            if k % 7 != 3 {
                assert_eq!(w.start, k as f64 * 0.5, "الكلمة {k}");
            } else {
                // ما لم يُسمع يقع بين جارتيه
                assert!(w.start >= out[k - 1].start && w.start <= (k + 1) as f64 * 0.5, "الكلمة {k}");
            }
        }
    }

    /// قياس على ملفات حقيقية بالكود نفسه (docs/reels-review/SW.md): قائمة مهام JSON في `KHAMA_SW_JOBS`،
    /// كل مهمة تقرأ ملفًا وتكتب الكلمات (والجمل) JSON يقارنه سكربت القياس بالمرجع وبالصوت:
    /// `{"kind":"whisper","in":…,"out":…}`، `{"kind":"json3","in":…,"out":…,"cues_out":…}`،
    /// `{"kind":"align","cues":…,"heard":…,"out":…}`.
    /// `KHAMA_SW_JOBS=<jobs.json> cargo test --lib real_words -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn real_words() {
        let read = |p: &Value| std::fs::read_to_string(p.as_str().unwrap()).unwrap();
        let cues_of = |v: &Value| -> Vec<Cue> {
            v.as_array()
                .unwrap()
                .iter()
                .map(|c| Cue {
                    start: c["start"].as_f64().unwrap(),
                    end: c["end"].as_f64().unwrap(),
                    text: c["text"].as_str().unwrap().to_string(),
                })
                .collect()
        };
        let words_of = |v: &Value| -> Vec<Word> {
            v.as_array()
                .unwrap()
                .iter()
                .map(|w| Word {
                    w: w["w"].as_str().unwrap().to_string(),
                    start: w["start"].as_f64().unwrap(),
                    end: w["end"].as_f64().unwrap(),
                    last: w["last"].as_bool().unwrap_or(false),
                })
                .collect()
        };
        let jobs: Value = serde_json::from_str(&std::fs::read_to_string(std::env::var("KHAMA_SW_JOBS").unwrap()).unwrap()).unwrap();
        for job in jobs.as_array().unwrap() {
            let t0 = std::time::Instant::now();
            let words = match job["kind"].as_str().unwrap() {
                "whisper" => parse_whisper_json(&read(&job["in"]), job["offset"].as_f64().unwrap_or(0.0)),
                "json3" => {
                    let (cues, words) = parse_json3(&read(&job["in"]));
                    std::fs::write(job["cues_out"].as_str().unwrap(), serde_json::to_string(&cues).unwrap()).unwrap();
                    words
                }
                _ => {
                    let cues = cues_of(&serde_json::from_str(&read(&job["cues"])).unwrap());
                    let heard = words_of(&serde_json::from_str(&read(&job["heard"])).unwrap());
                    align(&cues, &heard)
                }
            };
            println!("{} {} words {} ms", job["out"], words.len(), t0.elapsed().as_millis());
            std::fs::write(job["out"].as_str().unwrap(), serde_json::to_string(&words).unwrap()).unwrap();
        }
    }

    fn wd(w: &str, start: f64, end: f64) -> Word {
        Word {
            w: w.into(),
            start,
            end,
            last: false,
        }
    }

    /// ترجمة يدوية: السطر كله مقطع واحد. كلماته على السطر بطولها حتى نهايته، لا 1 ms بينها
    #[test]
    fn manual_json3_line_spreads_its_words_by_length() {
        let j = r#"{"events":[{"tStartMs":2000,"dDurationMs":3000,"segs":[{"utf8":"قال رسول الله صلى الله عليه وسلم"}]}]}"#;
        let (cues, w) = parse_json3(j);
        assert_eq!((cues.len(), w.len()), (1, 7));
        assert_eq!(w[0].start, 2.0);
        assert!(w.windows(2).all(|p| p[1].start - p[0].start > 0.2), "{w:?}");
        assert!(w[6].start < 5.0 && w[6].end <= 5.0 + 1e-9 && w[6].last);
    }

    /// حدث بلا مدة يبقى حتى التالي، وحدث بلا بداية لا يُعرف مكانه فيُترك (كان يقفز إلى الصفر)
    #[test]
    fn json3_events_without_duration_or_start() {
        let j = r#"{"events":[
            {"segs":[{"utf8":"ضائع"}]},
            {"tStartMs":1000,"segs":[{"utf8":"أول"},{"utf8":" سطر","tOffsetMs":300}]},
            {"tStartMs":4000,"dDurationMs":1000,"segs":[{"utf8":"ثان"}]}
        ]}"#;
        let (cues, w) = parse_json3(j);
        assert_eq!(cues.iter().map(|c| c.text.as_str()).collect::<Vec<_>>(), ["أول سطر", "ثان"]);
        assert_eq!(cues[0].end, 4.0);
        assert!(w[1].end > 2.0, "الكلمة الأخيرة لا تنتهي بعد 0.05 ث: {}", w[1].end);
    }

    /// وقت DTW شاذ في وسط الكلام لا يدفع ما بعده: يوضع بين جارتيه
    #[test]
    fn monotone_moves_an_outlier_between_its_neighbours() {
        let mut w = vec![wd("أ", 1.0, 1.0), wd("ب", 9.0, 9.0), wd("ج", 1.4, 1.4), wd("د", 1.6, 1.6)];
        monotone(&mut w);
        let s: Vec<f64> = w.iter().map(|w| w.start).collect();
        assert!((s[1] - 1.2).abs() < 1e-9 && s[2] == 1.4 && s[3] == 1.6, "{s:?}");
    }

    /// كلمة شائعة طابقت نظيرتها بعد 30 ث تُترك وتوزَّع داخل جملتها، وجاراتها تبقى
    #[test]
    fn far_match_of_a_common_word_is_dropped() {
        let cues: Vec<Cue> = (0..8)
            .map(|k| Cue {
                start: k as f64 * 2.0,
                end: k as f64 * 2.0 + 2.0,
                text: format!("كلمة{k}"),
            })
            .collect();
        let script: Vec<(String, usize)> = (0..8).map(|k| (format!("كلمة{k}"), k)).collect();
        let mut heard: Vec<Word> = (0..8).map(|k| wd("x", k as f64 * 2.0 + 0.5, k as f64 * 2.0 + 1.0)).collect();
        heard[4].start = 40.0;
        let mut matched: Vec<Option<usize>> = (0..8).map(Some).collect();
        drop_far_matches(&mut matched, &script, &cues, &heard);
        assert_eq!(matched[4], None);
        assert!(matched.iter().enumerate().all(|(k, m)| k == 4 || m.is_some()));
    }

    /// كلمتان سُمعتا كلمة («عبد الله» ← «عبدالله»): تأخذان وقتها مقسومًا بطولهما
    #[test]
    fn two_words_heard_as_one_share_its_time() {
        let cues = vec![Cue {
            start: 0.0,
            end: 4.0,
            text: "قال عبد الله بن عمر".into(),
        }];
        let heard = [
            wd("قال", 0.2, 0.6),
            wd("عبدالله", 0.6, 1.6),
            wd("بن", 1.6, 1.8),
            wd("عمر", 1.8, 2.2),
        ];
        let out = align(&cues, &heard);
        assert_eq!(out[1].start, 0.6);
        assert!(
            (out[2].start - (0.6 + 3.0 / 7.0)).abs() < 1e-9 && (out[2].end - 1.6).abs() < 1e-9,
            "{:?}",
            out[2]
        );
    }

    /// كلمات بوقت واحد: تتوزع حتى أبعد نهاية بينها بلا تجاوز التالية، ولا تقصر عن 20 ms ولا تتداخل
    #[test]
    fn untangle_spreads_words_sharing_a_start() {
        let mut w = vec![wd("في", 1.0, 1.0), wd("سبيل", 1.0, 1.6), wd("الله", 1.0, 1.2), wd("ثم", 1.5, 1.8)];
        untangle(&mut w);
        assert!(w.windows(2).all(|p| p[1].start >= p[0].end - 1e-9), "{w:?}");
        assert!(w.iter().all(|w| w.end - w.start >= MIN_WORD - 1e-9));
        assert_eq!(w[0].start, 1.0);
        assert!(w[2].end <= 1.5 + 1e-9);
    }

    /// ثلاث كلمات على إطار واحد وكلمة بعده بـ 30 ms: لا تبدأ كلمة قبل سابقتها
    #[test]
    fn untangle_keeps_starts_in_order_after_a_crowded_frame() {
        let mut w = vec![wd("في", 1.0, 1.05), wd("من", 1.0, 1.05), wd("ما", 1.0, 1.05), wd("الذي", 1.03, 1.5)];
        untangle(&mut w);
        assert!(w.windows(2).all(|p| p[1].start >= p[0].end - 1e-9), "{w:?}");
        assert!(w.iter().all(|w| w.end - w.start >= MIN_WORD - 1e-9));
    }

    #[test]
    fn norm_reads_presentation_forms_and_digits() {
        assert_eq!(norm("ﺍﻟﺼﻼﺓ"), "الصلاه");
        assert_eq!(norm("ﻻ"), "لا");
        assert_eq!(norm("١٢٣"), "123");
        assert_eq!(norm("۴۵"), "45");
        assert_eq!(norm("مُّوسَىٰ ۖ"), "موسي");
    }

    #[test]
    fn normalizes_arabic_spelling() {
        assert_eq!(norm("الصَّلاةُ"), "الصلاه");
        assert_eq!(norm("إلى،"), "الي");
        assert!(similar("استشفينا", "استشفيناه"));
        assert!(!similar("قال", "قوله"));
    }

    /// علامة وقف مفصولة بمسافة (نص التنزيل): تُلصق بالكلمة قبلها ولا تأخذ وقتًا ولا مكان كلمة في السطر
    #[test]
    fn quran_pause_marks_are_not_words() {
        assert!(is_mark("ۛ") && is_mark("ۚ") && is_mark("،") && !is_mark("ﷺ") && !is_mark("12"));
        let cues = [Cue {
            start: 0.0,
            end: 3.0,
            text: "لَا رَيْبَ ۛ فِيهِ ۛ هُدًى".into(),
        }];
        let heard: Vec<Word> = ["لا", "ريب", "فيه", "هدى"]
            .iter()
            .enumerate()
            .map(|(i, w)| Word {
                w: (*w).into(),
                start: i as f64 * 0.7,
                end: i as f64 * 0.7 + 0.5,
                last: false,
            })
            .collect();
        let w = align(&cues, &heard);
        assert_eq!(w.len(), 4, "{w:?}");
        assert_eq!(w[1].w, "رَيْبَ ۛ".replace(' ', ""));
        assert!((w[2].start - 1.4).abs() < 1e-9, "فيه في وقتها: {}", w[2].start);
    }

    /// رمز هو مسافة وحدها: ما بعده كلمة جديدة بوقتها، لا تكملة للسابقة
    #[test]
    fn bare_space_token_starts_a_new_word() {
        let j = r#"{"transcription":[{"offsets":{"from":0,"to":2000},"tokens":[
            {"text":" قال","offsets":{"from":0,"to":400},"t_dtw":30},
            {"text":" ","offsets":{"from":400,"to":500},"t_dtw":60},
            {"text":"ﷺ","offsets":{"from":500,"to":900},"t_dtw":70}
        ]}]}"#;
        let w = parse_whisper_json(j, 0.0);
        assert_eq!(w.iter().map(|w| w.w.as_str()).collect::<Vec<_>>(), ["قال", "ﷺ"]);
        assert!((w[1].start - 0.6).abs() < 1e-9, "{}", w[1].start);
    }
}
