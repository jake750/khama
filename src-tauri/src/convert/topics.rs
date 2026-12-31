//! تحليل المواضيع: يقرأ كلام الملف نصًا، ويقسّمه إلى مواضيع بأوقاتها، ويكشف الصمت
//! لتعرض الواجهة مدة كل موضوع قبل حذف الصمت وبعده، وأيّها يصلح ريلًا.
//!
//! النص، بالترتيب:
//!   1. ملف ترجمة بجانب الملف بنفس الاسم (.srt / .vtt، مثل «اسم.ar.srt»)
//!   2. ترجمة نصية داخل الملف
//!   3. ترجمة الموقع الذي نُزّل منه (يدوية، وإلا التلقائية بلغة الفيديو) عبر yt-dlp
//!   4. تفريغ الكلام بـ whisper.cpp (نموذج small، ~200MB تُنزَّل مرة واحدة ويُفحص بصمتها).
//!      متاح على Windows وLinux؛ على macOS وأندرويد يلزم ملف ترجمة.
//!
//! التقسيم بلا نموذج ولا إنترنت (TextTiling): نقسم الوقت إلى قطع من 10 ثوانٍ، ونقيس تشابه
//! الكلمات بين نصف دقيقة قبل كل حدّ ونصف دقيقة بعده. حيث يهبط التشابه بعمق (تغيّرت المفردات)
//! يبدأ موضوع جديد، عند أطول وقفة قريبة. عنوان الموضوع أكثر كلماته تميّزًا عن باقي الملف.

use std::collections::{HashMap, HashSet};
use std::sync::OnceLock;

use super::words::{self, Word};
use super::*;
use crate::srt::{self, Cue};

#[derive(Debug, Clone, Serialize, PartialEq)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct Topic {
    pub start: f64,
    pub end: f64,
    /// أكثر الكلمات تميّزًا (2–3) مفصولة بـ « · »
    pub title: String,
    /// أول الكلام (حتى ~160 حرفًا)
    pub text: String,
}

// ======================= النص =======================

/// الأطول أولًا. «وبال» «فلل»…: حرفا عطف وجر قبل «ال» («وبالصلاة» «فللوضوء») كانت مفتاحًا غير «صلاه» (TA41)
const ARTICLES: &[&str] = &["وبال", "فبال", "وكال", "فكال", "ولل", "فلل", "وال", "بال", "كال", "فال", "لل", "ال"];

const STOP_EN: &str = "the a an and or but if then so of to in on at by for with from as is are was were be been being am \
    it its this that these those there here i you he she we they me him her us them my your his our their what which who whom \
    whose when where why how all any both each few more most other some such no nor not only own same than too very can will \
    just don should now do does did done have has had having would could also into about over after before again out up down \
    off just like yeah okay oh um uh really thing things gonna know think going get got one two well right lot kind sort mean \
    say said see way let make made want because even much many still back actually something people time \
    didn doesn isn wasn aren weren couldn wouldn shouldn haven hasn hadn won ain mustn needn wanna gotta \
    maybe probably basically literally pretty quite bit stuff guys hey hello yes yep sure alright though anything everything \
    nothing someone anyone everyone";

/// الفرنسية (محاضرات ودروس بالفرنسية): بدونها كانت «les» «pour» «dans» «est» عناوين المواضيع
const STOP_FR: &str = "les des une un le la du de et ou mais donc que qui quoi dont où ce cet cette ces ça cela ceci est sont \
    était étaient être été avoir avons avez ont avait je tu il elle on nous vous ils elles moi toi lui leur leurs mon ma mes \
    ta tes sa ses notre nos votre vos dans sur sous avec sans pour par entre vers chez comme plus moins très trop aussi alors \
    puis bien pas rien tout tous toute toutes autre autres même mêmes oui non voilà voici ici là fait faire faut peut pouvez peux \
    veux veut vais vont aller dit dire bon ben bah euh hein quand pourquoi parce enfin juste vraiment déjà encore toujours \
    jamais après avant depuis chose choses quelque quelques chaque beaucoup peu";

const STOP_AR: &str = "في من على إلى الى عن مع هذا هذه ذلك تلك هذي هاذا هاد هادا التي الذي الذين اللي اللى هو هي هم هن انا أنا \
    انت أنت نحن انتم أنتم كان كانت يكون تكون كانوا يعني بس لكن ولكن لان لأن عشان علشان كل بعض اي أي ايش إيش شو وش ماذا لماذا \
    كيف متى اين أين هل لا لم لن ما ماهو مش مو ليس قد لقد ثم او أو اذا إذا لو حتى عند عندي عنده بين فيه فيها منه منها عليه \
    عليها له لها لهم لي به بها انه أنه انها أنها ان إن أن يا ايه إيه طيب يعني كذا كده هيك هنا هناك الان الآن جدا جداً اكثر \
    أكثر شي شيء حاجة واحد نفس غير مثل زي برضو كمان ايضا أيضا قال قالت يقول تقول احنا إحنا اللي ولا وما وهو وهي وفي     بعدين واللي مثلا مثلاً ابغى أبغى ابي أبي ابغا امم ممم اه آه ايوه إي يعني طب خلاص عارف شوف تعرف تشوف     كمان برضه برده لما لمن حنا راح رح ممكن لازم صار يصير اشي شيء عشان علشان كلش وايد مره مرة كثير";

/// أدوات الفصحى التي لم تكن في القائمة: كانت «بعد» و«حيث» و«أولئك» و«إليه» تُعدّ كلمات مميزة
const STOP_AR_MSA: &str = "بعد قبل حيث حين بينما عندما كما بل إنما خلال دون منذ لدى إلا سوى كلا ذات ذو ذي هؤلاء أولئك \
    اللذين اللتين اللاتي اللائي هنالك ثمة إذن إذ لعل ليت كأن سوف لكي كي مما عما فيما بما كلما مهما ربما وإن فإن بأن وأن إنه \
    إنها إنهم إنكم إنا إننا عنه عنها عنهم عنك عليك عليكم علينا عليهم إليه إليها إليهم إليك منك منكم منا منهم فيك فيكم فينا فيهم \
    لك لكم لنا لهما بهم بك بكم بنا هما هذان هاتان هذين هاتين ذلكم تلكم ذاك هكذا كذلك لذلك لذا فقط جميع معظم أقل إحدى نفسه \
    نفسها أنفسهم يوجد توجد أصبح أصبحت ليست لست ليسوا كنت كنا كنتم وكان وكانت فكان يمكن يجب ينبغي وهذا وهذه فهذا فهذه وذلك \
    فهو فهي وهم فإنه وإنه ولذلك أما وأما فأما إذا وإذا فإذا أيها والذي والتي فيه وفيه وعلى ومن وإلى";

/// كلمات اللهجات الشائعة التي لا تدل على موضوع (مصرية، شامية، خليجية، مغاربية). كان التفريغ بالعامية
/// يعطي عناوين مثل «بقى · دلوقتي · عايز»
const STOP_DIALECT: &str = "دلوقتي دلوقت ازاي إزاي ليه فين امتى إمتى مين عايز عايزة عاوز عاوزة عايزين بتاع بتاعة بتاعت بتوع \
    بتاعنا بتاعي بتاعك بتاعه بقى برضو بردو كدا اهو أهو اهي أهي اوي أوي خالص يلا يالا ماشي تمام انتو إنتو انتوا هما همه أيوه \
    لسه لسة شوية يبقى هيبقى مفيش مافيش فيش معلش طبعا بالظبط بالضبط اصلا أصلا اساسا أساسا ياريت بص بصوا \
    هلق هلأ ليش وين منيح كتير هاي هدول هيدا هيدي هيدول بدي بدك بده بدها بدنا بدهم يلي هون هونيك لسا إشي مبلا أيوا ايوا \
    منشان مشان لأنو لانو انو إنو خلص شلون شنو شنهو زين واجد يبي يبغى أبي نبغى تبي تبغى الحين اللحين هذولا هذول هاذي \
    ترى تراه ترا مب مافي جذي چذي اوكي واش علاش كيفاش وقتاش فاين شكون شنوة شنية برشا بزاف ديال متاع متاعي متاعك \
    متاعنا هذاكا هاذاكا هاكا هكا هكاكا توا دابا درك ضرك دروك راهو راهي راه راني راك راكم غادي غادا باش باه نحب نحبو مازال \
    مزال زادة زادا كيما فما فماش مافماش ماكانش كاين كاينة ماكاينش بصح خويا والو برك هذيكا ياخي والله بالله تالله \
    وده ودي وداه عندنا عندك عندكم عندهم كله كلها كلهم كلنا هنعمل هنعمله هنعملها هنشوف هنبدأ هنبدا هنروح هنتكلم \
    هتلاقي هتلاقيه هتحس هتعمل هيكون هتكون انشالله إنشالله شاء \
    أكتر اكتر بقت بقا تاني تانية تانيه التاني التانية التانيه أبدا ابدا حرفيا بتاعتك بتاعتي بتاعتنا بتاعتهم بتاعهم بتاعكم \
    قلنا قلت قلتلك نقول أقول اقول يقولون تقدر أقدر اقدر يقدر نقدر تحس أحس احس نحس";

/// أداة التعريف وحدها، كما تقطعها الترجمة المتدحرجة في آخر السطر («والـ» ثم الكلمة في السطر التالي):
/// كانت «والـ» عنوانًا في محاضرة يوتيوب (TA52)
const BARE_ARTICLES: &str = "ال وال بال كال فال لل ولل فلل وبال فبال";

/// صيغ التعظيم والدعاء والتحية: تتكرر في كل موضوع من الدرس، فكانت «صلى» و«وسلم» و«رضي» تصير عناوين.
/// تُحذف كاملة قبل اختيار الكلمات (كلمة «الله» وحدها تبقى لتقرر أهميتها ندرتها بين المواضيع)
const FORMULAS: &[&str] = &[
    "صلى الله عليه وآله وسلم",
    "صلى الله عليه وعلى آله وسلم",
    "صلى الله عليه وسلم",
    "عليه الصلاة والسلام",
    "عليه السلام",
    "عليهم السلام",
    "رضي الله عنه",
    "رضي الله عنها",
    "رضي الله عنهما",
    "رضي الله عنهم",
    "رحمه الله",
    "رحمها الله",
    "رحمهم الله",
    "سبحانه وتعالى",
    "تبارك وتعالى",
    "عز وجل",
    "جل وعلا",
    "جل جلاله",
    "إن شاء الله",
    "ان شاء الله",
    "بإذن الله",
    "الحمد لله رب العالمين",
    "الحمد لله",
    "بسم الله الرحمن الرحيم",
    "أعوذ بالله من الشيطان الرجيم",
    "السلام عليكم ورحمة الله وبركاته",
    "السلام عليكم",
    "وعليكم السلام",
    "جزاكم الله خيرا",
    "بارك الله فيكم",
    "بارك الله فيك",
    "والله أعلم",
    "الله أعلم",
    "سبحان الله",
    "ما شاء الله",
    "لا حول ولا قوة إلا بالله",
    // صيغ كتبتها الترجمة بشكل آخر: «و» منفصلة، و«جزيتم خيرًا» (درس الموشن)، و«قال تعالى»
    "صلى الله عليه و سلم",
    "عليه الصلاة و السلام",
    "سبحانه و تعالى",
    "عز و جل",
    "جل و علا",
    "جزاكم الله خير",
    "جزاك الله خيرا",
    "جزيتم خيرا",
    "انشاء الله",
    "قال الله تعالى",
    "قال تعالى",
    "الله تعالى",
];

fn stopwords() -> &'static HashSet<String> {
    static SET: OnceLock<HashSet<String>> = OnceLock::new();
    SET.get_or_init(|| {
        [STOP_EN, STOP_FR, STOP_AR, STOP_AR_MSA, STOP_DIALECT, BARE_ARTICLES]
            .iter()
            .flat_map(|s| s.split_whitespace())
            .map(normalize_word)
            .collect()
    })
}

/// الصيغ موحّدة الكتابة كلمةً كلمة، الأطول أولًا
fn formulas() -> &'static [Vec<String>] {
    static LIST: OnceLock<Vec<Vec<String>>> = OnceLock::new();
    LIST.get_or_init(|| {
        let mut l: Vec<Vec<String>> = FORMULAS
            .iter()
            .map(|f| f.split_whitespace().map(normalize_word).collect())
            .collect();
        l.sort_by_key(|f| std::cmp::Reverse(f.len()));
        l
    })
}

/// علامات تُكتب فوق الحرف أو تحته، لا تفصل الكلمة: التشكيل، وعلامات المصحف (۟ ۠ ۢ ۥ…) التي ليست
/// «حروفًا» في يونيكود فكانت تقطع «أُو۟لَـٰٓئِكَ» إلى كلمتين لا معنى لهما
fn is_mark(c: char) -> bool {
    matches!(c, '\u{0610}'..='\u{061A}' | '\u{064B}'..='\u{065F}' | '\u{0670}' | '\u{0640}' | '\u{06D6}'..='\u{06DC}' | '\u{06DF}'..='\u{06E8}' | '\u{06EA}'..='\u{06ED}')
}

/// حروف صغيرة، بلا تشكيل ولا تطويل، والألف والياء والتاء المربوطة بشكل واحد.
/// والياء والكاف الفارسيتان (ی ک) كما تكتبها بعض لوحات المفاتيح عربيةً: «فی» هي «في»
fn normalize_word(w: &str) -> String {
    w.chars()
        .filter(|c| !is_mark(*c))
        .map(|c| match c {
            'أ' | 'إ' | 'آ' | 'ٱ' => 'ا',
            'ى' | 'ی' => 'ي',
            'ة' | 'ۀ' => 'ه',
            'ک' => 'ك',
            _ => c,
        })
        .flat_map(char::to_lowercase)
        .collect()
}

/// كلمات النص المهمة: (الشكل الموحّد للمقارنة، الكلمة كما كُتبت للعنوان)
pub fn keywords(text: &str) -> Vec<(String, String)> {
    keywords_at(text).into_iter().map(|(_, k, s)| (k, s)).collect()
}

/// كلمات المفاتيح مع موضع كل منها بين كلمات النص كلها (أدوات وصيغ معها): كلمتان متجاورتان هنا
/// قيلتا متتاليتين فعلًا، لا بينهما أداة حُذفت (TA55)
fn keywords_at(text: &str) -> Vec<(usize, String, String)> {
    let stop = stopwords();
    let tokens: Vec<&str> = text
        .split(|c: char| !c.is_alphanumeric() && !is_mark(c))
        .filter(|w| !w.is_empty())
        .collect();
    let norms: Vec<String> = tokens.iter().map(|t| normalize_word(t)).collect();
    // صيغ الدعاء والتعظيم تُترك كاملة
    let mut skip = vec![false; tokens.len()];
    let mut i = 0;
    // «ورضي الله عنه» «وعليه السلام»: الصيغة بعد واو العطف
    let starts = |i: usize, f: &[String]| {
        norms.len() - i >= f.len()
            && (norms[i] == f[0] || norms[i].strip_prefix('و') == Some(f[0].as_str()))
            && norms[i + 1..i + f.len()] == f[1..]
    };
    while i < tokens.len() {
        match formulas().iter().find(|f| starts(i, f)) {
            Some(f) => {
                skip[i..i + f.len()].fill(true);
                i += f.len();
            }
            None => i += 1,
        }
    }
    tokens
        .into_iter()
        .zip(norms)
        .zip(skip)
        .enumerate()
        .filter(|(_, (_, s))| !s)
        .filter_map(|(at, ((surface, mut n), _))| {
            if stop.contains(&n) {
                return None;
            }
            // أداة بعد «و» أو «ف»: «وبعد» «فأنا» «وانت» «فقال» كانت عناوين. الباقي 3 حروف على الأقل، فـ«فهم»
            // و«فلم» لا تُعدّان «هم» و«لم»
            if n.strip_prefix(['و', 'ف'])
                .is_some_and(|r| r.chars().count() >= 3 && stop.contains(r))
            {
                return None;
            }
            for a in ARTICLES {
                if let Some(rest) = n.strip_prefix(a)
                    && rest.chars().count() >= 3
                {
                    n = rest.to_string();
                    break;
                }
            }
            // تنوين الفتح وألفه: «ظلمًا» «كتاباً» هي «ظلم» «كتاب» (كانت مفتاحين، فيتوزع تكرار الكلمة) (TA56).
            // بعد مطابقة الصيغ والأدوات، فـ«خيرًا» في «جزاكم الله خيرًا» تبقى كما كُتبت الصيغة
            if surface.contains('\u{064B}') && n.ends_with('ا') && n.chars().count() >= 4 {
                n.pop();
            }
            // جمع إنجليزي بسيط: topics = topic
            // «boxes» «patches» «classes» ← «box» «patch» «class»، و«status» «analysis» «focus» تبقى
            // (كانت «boxe» غير «box»، و«statu» «analysi») (TA54)
            if n.is_ascii() && n.len() > 3 && n.ends_with('s') {
                if let Some(stem) = ["sses", "xes", "ches", "shes", "zzes"]
                    .iter()
                    .find_map(|e| n.strip_suffix(e).map(|s| format!("{s}{}", &e[..e.len() - 2])))
                {
                    n = stem;
                } else if !["ss", "us", "is"].iter().any(|e| n.ends_with(e)) {
                    n.pop();
                }
            }
            // آآآ، ممم: حرف واحد مكرر
            let distinct = n.chars().collect::<HashSet<_>>().len();
            (n.chars().count() >= 3 && distinct > 1 && !n.chars().all(|c| c.is_numeric()) && !stop.contains(&n))
                .then(|| (at, n, surface.to_string()))
        })
        .collect()
}

/// رموز HTML في الترجمة (&amp;quot; &amp;#39; &amp;#x2019; …) في مرور واحد. كانت أربعة فقط تُفكّ، و«&amp;#39;»
/// يبقى في النص المعروض، و«&amp;amp;lt;» كان يُفكّ مرتين إلى «<»
fn decode_entities(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(i) = rest.find('&') {
        out.push_str(&rest[..i]);
        rest = &rest[i..];
        let end = rest[1..].find(';').map(|j| j + 1).filter(|&j| j <= 10);
        let decoded = end.and_then(|j| {
            let name = &rest[1..j];
            let ch = match name {
                "amp" => '&',
                "lt" => '<',
                "gt" => '>',
                "quot" => '"',
                "apos" => '\'',
                "nbsp" => ' ',
                "lrm" | "rlm" => return Some(String::new()),
                _ => {
                    let n = name.strip_prefix('#')?;
                    let code = match n.strip_prefix(['x', 'X']) {
                        Some(h) => u32::from_str_radix(h, 16).ok()?,
                        None => n.parse().ok()?,
                    };
                    char::from_u32(code)?
                }
            };
            Some(ch.to_string())
        });
        match (decoded, end) {
            (Some(d), Some(j)) => {
                out.push_str(&d);
                rest = &rest[j + 1..];
            }
            _ => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

/// أوصاف الصوت بين قوسين كما يكتبها whisper وبعض الترجمات: «(موسيقى)» «(تصفيق)» «(Applause)».
/// ما بين القوسين يُحذف فقط إن كان قصيرًا وفيه كلمة من هذه، فـ«(صلى الله عليه وسلم)» و«(البقرة: 255)» تبقيان
fn drop_sound_notes(s: &str) -> String {
    const NOTES: &[&str] = &[
        "موسيقي",
        "تصفيق",
        "ضحك",
        "ضحكات",
        "صمت",
        "ضجيج",
        "music",
        "applause",
        "laughter",
        "laughs",
        "laughing",
        "silence",
        "inaudible",
        "cheering",
        "noise",
        "musique",
        "applaudissements",
        "rires",
    ];
    let is_note = |inner: &str| {
        let words: Vec<String> = inner
            .split(|c: char| !c.is_alphanumeric())
            .filter(|w| !w.is_empty())
            .map(normalize_word)
            .collect();
        words.len() <= 4 && words.iter().any(|w| NOTES.contains(&w.as_str()))
    };
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(i) = rest.find(['(', '（']) {
        let open = rest[i..].chars().next().map_or(1, char::len_utf8);
        let body = &rest[i + open..];
        let Some(j) = body.find([')', '）']) else { break };
        let close = body[j..].chars().next().map_or(1, char::len_utf8);
        let end = i + open + j + close;
        out.push_str(&rest[..i]);
        if is_note(&body[..j]) {
            out.push(' ');
        } else {
            out.push_str(&rest[i..end]);
        }
        rest = &rest[end..];
    }
    out.push_str(rest);
    out
}

/// ينظّف الجمل: بلا وسوم HTML/VTT، وبلا التكرار المتدحرج في ترجمة يوتيوب التلقائية
/// (كل جملة فيها السطر السابق ثم الجديد)، فيبقى كل سطر مرة واحدة بوقته.
pub fn clean_cues(cues: Vec<Cue>) -> Vec<Cue> {
    let mut out: Vec<Cue> = Vec::new();
    let mut recent: Vec<String> = Vec::new();
    let mut prev_multi = false;
    for c in cues {
        let mut text = String::new();
        let mut in_tag = false;
        // وسوم ASS داخل SRT ({\an8} للأعلى، {\i1}…) تبقى في ملفات حُوّلت من ASS: كانت تظهر في النص
        // و«an8» تصير كلمة مميزة في عنوان الموضوع
        let mut in_ass = false;
        let mut chars = c.text.chars().peekable();
        while let Some(ch) = chars.next() {
            match ch {
                '<' if !in_ass => in_tag = true,
                '>' if in_tag => in_tag = false,
                '{' if !in_tag && chars.peek() == Some(&'\\') => in_ass = true,
                '}' if in_ass => in_ass = false,
                _ if !in_tag && !in_ass => text.push(ch),
                _ => {}
            }
        }
        let text = decode_entities(&text).replace(">>", " ");
        // [موسيقى] [Music] داخل السطر، و(تصفيق) (موسيقى) كما يكتبها whisper، ورموز ♪
        let mut plain = String::new();
        let mut depth = 0;
        for ch in text.chars() {
            match ch {
                '[' => depth += 1,
                ']' if depth > 0 => depth -= 1,
                '♪' | '♫' | '♬' | '♩' | '🎵' | '🎶' => plain.push(' '),
                _ if depth == 0 => plain.push(ch),
                _ => {}
            }
        }
        let plain = drop_sound_notes(&plain);
        let lines: Vec<String> = plain
            .lines()
            .map(|l| l.split_whitespace().collect::<Vec<_>>().join(" "))
            .filter(|l| !l.is_empty())
            .collect();
        // التدحرج وحده يُحذف: جملة بسطرين، أو بعد جملة بسطرين، أو ومضة (10 ms) تكرّر ما قبلها.
        // سطر يتكرّر فعلًا («الله أكبر» مرتين، «نعم… نعم») في جمل من سطر واحد يبقى بوقته
        let rolling = lines.len() > 1 || prev_multi || c.end - c.start < 0.05;
        let before = recent.clone();
        prev_multi = lines.len() > 1;
        for line in lines {
            if rolling && before.contains(&line) {
                continue;
            }
            recent.push(line.clone());
            if recent.len() > 3 {
                recent.remove(0);
            }
            out.push(Cue {
                start: c.start,
                end: c.end.max(c.start),
                text: line,
            });
        }
    }
    out.sort_by(|a, b| a.start.total_cmp(&b.start));
    out
}

// ======================= التقسيم =======================

pub struct SegParams {
    /// طول القطعة (ث)
    pub block: f64,
    /// كم قطعة في كل جهة عند المقارنة
    pub window: usize,
    /// أقصر موضوع (ث)
    pub min_len: f64,
    /// الوقفات المقيسة من الصوت [بداية، نهاية]: الحدّ ينتقل إلى أطولها قريبًا منه. فارغ = الفجوات بين الجمل وحدها
    pub pauses: Vec<[f64; 2]>,
}

impl Default for SegParams {
    fn default() -> Self {
        Self {
            block: 10.0,
            window: 3,
            min_len: 25.0,
            pauses: Vec::new(),
        }
    }
}

/// كلمات كل جملة، مع «و» و«ف» العطف ملحقة بالكلمة نفسها حين تأتي الكلمة وحدها في الملف أيضًا:
/// «وصلاة» و«فالوضوء» كانتا كلمتين غير «صلاة» و«وضوء»، فيتوزع تكرار أهم كلمة على أشكالها.
/// لا تُفصل إلا إن وُجد الباقي (3 حروف فأكثر) كلمةً مستقلة، فـ«وضوء» لا تصير «ضوء» في درس لا ذكر للضوء فيه
fn cue_keywords(cues: &[Cue]) -> Vec<Vec<(String, String)>> {
    let mut keys: Vec<Vec<(String, String)>> = cues.iter().map(|c| keywords(&c.text)).collect();
    let seen: HashSet<String> = keys.iter().flatten().map(|(k, _)| k.clone()).collect();
    let stop = stopwords();
    for (k, surface) in keys.iter_mut().flatten() {
        if let Some(rest) = k.strip_prefix(['و', 'ف'])
            && rest.chars().count() >= 3
            && seen.contains(rest)
            && !stop.contains(rest)
        {
            *k = rest.to_string();
        }
        // ضمير متصل: «يعرفونه» «كتابهم» «بيتنا» تُعدّ مع «يعرفون» «كتاب» «بيت» حين تُقال الكلمة وحدها في الملف
        // (كان العنوان «يعرفونه · يعرفون»). «ه» وحدها بعد و/ن/ت فقط («يعرفونه» «شافوه» «عرفته»): التاء المربوطة
        // تُكتب هاءً كثيرًا في الترجمة التلقائية («الصوتيه» «دقيقه»)، فلا تصير «مدرسه» «مدرس» (TA57)
        let no_ha = surface.trim_end_matches(is_mark).ends_with('ة') || !k.strip_suffix('ه').is_some_and(|r| r.ends_with(['و', 'ن', 'ت']));
        for suf in ["هما", "كم", "هم", "ها", "نا", "ه", "ك"] {
            if let Some(rest) = k.strip_suffix(suf)
                && rest.chars().count() >= 3
                && !(suf == "ه" && no_ha)
                && seen.contains(rest)
                && !stop.contains(rest)
            {
                *k = rest.to_string();
                break;
            }
        }
    }
    keys
}

type Bag = HashMap<String, f64>;

fn cosine(a: &Bag, b: &Bag) -> f64 {
    let dot: f64 = a.iter().filter_map(|(k, v)| b.get(k).map(|w| v * w)).sum();
    let na: f64 = a.values().map(|v| v * v).sum::<f64>().sqrt();
    let nb: f64 = b.values().map(|v| v * v).sum::<f64>().sqrt();
    if na == 0.0 || nb == 0.0 { 0.0 } else { dot / (na * nb) }
}

/// الوقفة قبل الجملة j: الفجوة بين الجملتين، أو وقفة مقيسة من الصوت تنتهي عند بدايتها.
/// ترجمة يوتيوب المتدحرجة جملها متلاصقة (لا فجوات)، فكان الحدّ يقع على أقرب جملة ولو في وسط كلام متصل
fn pause_before(cues: &[Cue], j: usize, pauses: &[[f64; 2]]) -> f64 {
    // نهاية أبعد جملة قبلها لا الجملة السابقة وحدها: في الترجمة المتدحرجة جملة طويلة قد تبدأ قبل
    // السابقة وتنتهي بعدها، فكانت «فجوة» تُرى وسط كلام ما زال يُقال (TA44)
    let said_until = cues[..j].iter().map(|c| c.end).fold(f64::MIN, f64::max);
    let gap = cues[j].start - said_until;
    let at = cues[j].start;
    let heard = pauses
        .iter()
        .filter(|s| s[1] >= at - 1.0 && s[1] <= at + 0.5 && s[0] >= cues[j - 1].start)
        .map(|s| s[1] - s[0])
        .fold(0.0, f64::max);
    gap.max(heard)
}

/// يقسّم الجمل إلى مواضيع متتالية (أرقام الجمل: [من، إلى))، بكلمات كل جملة من cue_keywords
fn boundaries(cues: &[Cue], keys: &[Vec<(String, String)>], p: &SegParams) -> Vec<(usize, usize)> {
    let n = cues.len();
    if n == 0 {
        return vec![];
    }
    let t0 = cues[0].start;
    let t1 = cues.iter().map(|c| c.end).fold(t0, f64::max);
    let nblocks = ((t1 - t0) / p.block).ceil().max(1.0) as usize;
    if t1 - t0 < p.min_len * 2.0 || nblocks < 2 * p.window {
        return vec![(0, n)];
    }
    let mut blocks: Vec<Bag> = vec![Bag::new(); nblocks];
    for (c, ks) in cues.iter().zip(keys) {
        let mid = (c.start + c.end) / 2.0;
        let b = (((mid - t0) / p.block) as usize).min(nblocks - 1);
        for (k, _) in ks {
            *blocks[b].entry(k.clone()).or_default() += 1.0;
        }
    }
    let sum = |r: std::ops::Range<usize>| {
        let mut bag = Bag::new();
        for b in &blocks[r] {
            for (k, v) in b {
                *bag.entry(k.clone()).or_default() += v;
            }
        }
        bag
    };
    // التشابه عند كل حد بين قطعتين (الحد g بين القطعة g-1 والقطعة g)
    let raw: Vec<f64> = (1..nblocks)
        .map(|g| cosine(&sum(g.saturating_sub(p.window)..g), &sum(g..(g + p.window).min(nblocks))))
        .collect();
    // تنعيم بسيط
    let sims: Vec<f64> = (0..raw.len())
        .map(|i| {
            let lo = i.saturating_sub(1);
            let hi = (i + 2).min(raw.len());
            raw[lo..hi].iter().sum::<f64>() / (hi - lo) as f64
        })
        .collect();
    // العمق: كم يرتفع التشابه على الجانبين قبل أن يهبط
    let depth: Vec<f64> = (0..sims.len())
        .map(|i| {
            let mut l = sims[i];
            for j in (0..i).rev() {
                if sims[j] < l {
                    break;
                }
                l = sims[j];
            }
            let mut r = sims[i];
            for &s in &sims[i + 1..] {
                if s < r {
                    break;
                }
                r = s;
            }
            (l - sims[i]) + (r - sims[i])
        })
        .collect();
    let mean = depth.iter().sum::<f64>() / depth.len() as f64;
    let sd = (depth.iter().map(|d| (d - mean).powi(2)).sum::<f64>() / depth.len() as f64).sqrt();
    let cutoff = (mean + sd * 0.25).max(0.05);
    let mut cand: Vec<(usize, f64)> = depth
        .iter()
        .enumerate()
        .filter(|(i, d)| **d > cutoff && (*i == 0 || sims[*i] <= sims[*i - 1]) && (*i + 1 == sims.len() || sims[*i] <= sims[*i + 1]))
        .map(|(i, d)| (i, *d))
        .collect();
    cand.sort_by(|a, b| b.1.total_cmp(&a.1));

    // الحدّ ينتقل إلى أطول وقفة بين جملتين قريبًا منه (±6 ث)
    let snap = |t: f64| -> Option<usize> {
        let near = (1..n).filter(|&j| (cues[j].start - t).abs() <= 6.0).max_by(|&a, &b| {
            pause_before(cues, a, &p.pauses)
                .total_cmp(&pause_before(cues, b, &p.pauses))
                .then((cues[b].start - t).abs().total_cmp(&(cues[a].start - t).abs()))
        });
        // لا جملة تبدأ قريبًا: الحدّ في فاصل بلا كلام (موسيقى بين فقرتين، أوضح حدّ في الملف) فكان يُترك.
        // الموضوع التالي يبدأ حين يعود الكلام
        near.or_else(|| {
            let j = cues.partition_point(|c| c.start < t);
            (j >= 1 && j < n && cues[j - 1].end <= t + 6.0).then_some(j)
        })
    };
    let mut cuts: Vec<usize> = Vec::new();
    for (g, _) in cand {
        let t = t0 + (g + 1) as f64 * p.block;
        let Some(j) = snap(t) else { continue };
        let at = cues[j].start;
        let far = |x: f64| (x - at).abs() >= p.min_len;
        if far(t0) && far(t1) && cuts.iter().all(|&c| far(cues[c].start)) {
            cuts.push(j);
        }
    }
    cuts.sort_unstable();
    let mut out = Vec::new();
    let mut from = 0;
    for c in cuts {
        out.push((from, c));
        from = c;
    }
    out.push((from, n));
    out
}

/// الكلمة كما تُعرض في العنوان: بلا «و» و«ف» و«ب» و«ك» قبل «ال»، و«لل» ← «ال»، وبلا العطف الذي فُصل
/// عن مفتاحها. كان العنوان «والصلاة · بالوضوء» لأن هذا أكثر ما قيل بها
fn display_form(surface: &str, key: &str) -> String {
    // ما بعد أول k حروف مع تشكيلها («وَالصَّلَاةِ» ← «الصَّلَاةِ» بلا فتحة معلّقة في أوله)
    let after = |k: usize| -> &str {
        let mut letters = 0;
        for (i, c) in surface.char_indices() {
            if !is_mark(c) {
                if letters == k {
                    return &surface[i..];
                }
                letters += 1;
            }
        }
        ""
    };
    let n = normalize_word(surface);
    let first = n.chars().next();
    // «وبالصلاة» «فللوضوء»: العطف أولًا، ثم ما بعده كما يُعرض وحده
    if matches!(first, Some('و' | 'ف'))
        && matches!(n.chars().nth(1), Some('ب' | 'ك' | 'ل'))
        && normalize_word(after(2)).starts_with(if n.chars().nth(1) == Some('ل') { "ل" } else { "ال" })
        && n.chars().count() >= 6
    {
        return display_form(after(1), key);
    }
    let rest = after(1);
    let rest_n = normalize_word(rest);
    // «وال…» «فال…» «بال…» «كال…»
    if matches!(first, Some('و' | 'ف' | 'ب' | 'ك')) && rest_n.starts_with("ال") && rest_n.chars().count() >= 5 {
        return rest.to_string();
    }
    // «للصلاة» ← «الصلاة» (لا «لله»)
    if n.starts_with("لل") && n.chars().count() >= 5 && !n.starts_with("لله") {
        return format!("ال{}", after(2));
    }
    // «وصلاة» حين فُصلت «و» عن المفتاح «صلاه»
    if matches!(first, Some('و' | 'ف')) && rest_n == key {
        return rest.to_string();
    }
    surface.to_string()
}

/// وزن كل كلمة بندرتها بين قطع الملف (10 ث): ln((القطع + 1) / القطع التي قيلت فيها).
/// كلمة تتكرر في كل مكان من الكلام أداةٌ أيًّا كانت اللغة («chúng» و«tôi» في درس فيتنامي، حشو عامي
/// لا تعرفه القائمة، «الله» في كل دقيقة من درس شرعي): كان وزنها في العنوان كأي كلمة فتغلب بكثرتها
/// كلمات الموضوع نفسه. ملف قصير بقطعة واحدة: الوزن واحد للكل (التكرار وحده)
/// ومعه نسبة القطع التي قيلت فيها الكلمة (0–1)
fn block_idf(cues: &[Cue], keys: &[Vec<(String, String)>], block: f64) -> HashMap<String, (f64, f64)> {
    let Some(first) = cues.first() else { return HashMap::new() };
    let t0 = first.start;
    let t1 = cues.iter().map(|c| c.end).fold(t0, f64::max);
    let n = ((t1 - t0) / block).ceil().max(1.0) as usize;
    let mut seen: HashMap<&str, HashSet<usize>> = HashMap::new();
    for (c, ks) in cues.iter().zip(keys) {
        let b = ((((c.start + c.end) / 2.0 - t0) / block) as usize).min(n - 1);
        for (k, _) in ks {
            seen.entry(k.as_str()).or_default().insert(b);
        }
    }
    // بين 0 و1: كلمة في قطعة واحدة 1، وفي كل القطع قرب الصفر
    let total = (n + 1) as f64;
    seen.into_iter()
        .map(|(k, blocks)| {
            let b = blocks.len() as f64;
            (k.to_string(), ((total / b).ln() / total.ln(), b / n as f64))
        })
        .collect()
}

/// المواضيع بعناوينها: أكثر الكلمات تكرارًا في الموضوع وأقلها في غيره
pub fn topics_from(cues: &[Cue], p: &SegParams) -> Vec<Topic> {
    let keys = cue_keywords(cues);
    // موضع كل مفتاح في كلمات جملته، بترتيب `keys` نفسه
    let at: Vec<Vec<usize>> = cues
        .iter()
        .map(|c| keywords_at(&c.text).into_iter().map(|(i, _, _)| i).collect())
        .collect();
    let ranges = boundaries(cues, &keys, p);
    // لكل موضوع: تكرار كل كلمة، وأشكالها كما تُعرض
    type Forms = HashMap<String, HashMap<String, usize>>;
    let bags: Vec<(Bag, Forms)> = ranges
        .iter()
        .map(|&(a, b)| {
            let mut tf: HashMap<String, f64> = HashMap::new();
            let mut forms: HashMap<String, HashMap<String, usize>> = HashMap::new();
            for (k, s) in keys[a..b].iter().flatten() {
                *tf.entry(k.clone()).or_default() += 1.0;
                *forms.entry(k.clone()).or_default().entry(display_form(s, k)).or_default() += 1;
            }
            (tf, forms)
        })
        .collect();
    let nt = ranges.len() as f64;
    let mut df: HashMap<&str, f64> = HashMap::new();
    for (tf, _) in &bags {
        for k in tf.keys() {
            *df.entry(k.as_str()).or_default() += 1.0;
        }
    }
    let spread = block_idf(cues, &keys, p.block);
    ranges
        .iter()
        .zip(&bags)
        .map(|(&(a, b), (tf, forms))| {
            let mut scored: Vec<(&String, f64)> = tf
                .iter()
                .map(|(k, v)| {
                    let w = spread.get(k.as_str()).map_or(1.0, |s| s.0);
                    (k, v * w * (1.0 + (nt / df[k.as_str()]).ln()) + if *v >= 2.0 { 0.5 } else { 0.0 })
                })
                .collect();
            // كلمة في أكثر من ¾ قطع الملف لا تُعرّف موضوعًا: كانت تملأ خانة العنوان الثالثة حين للموضوع
            // كلمتان فقط من كلماته (TA42). موضوع واحد، أو موضوع لا كلمات له غيرها: تبقى
            let everywhere = |k: &str| nt >= 2.0 && spread.get(k).is_some_and(|s| s.1 > 0.75);
            if scored.iter().any(|(k, _)| !everywhere(k)) {
                scored.retain(|(k, _)| !everywhere(k));
            }
            scored.sort_by(|x, y| y.1.total_cmp(&x.1).then(x.0.cmp(y.0)));
            let form = |k: &str| {
                forms[k]
                    .iter()
                    .max_by(|x, y| x.1.cmp(y.1).then(y.0.cmp(x.0)))
                    .map(|(s, _)| s.clone())
            };
            // كلمتان تأتيان معًا في أغلب ما قيلتا (اسم من كلمتين، مقطعا كلمة فيتنامية) خانة واحدة بترتيبهما:
            // كان العنوان «بكر · أبو» و«البيت · الحرام» و«thư · mục» و«الكي · ماسك · فريمز» (TA55)
            let mut pairs: HashMap<(&str, &str), f64> = HashMap::new();
            // متجاورتان في الكلام نفسه، لا بعد حذف أداة بينهما: «بتلف في إتجاه» ليست «بتلف إتجاه»
            for (ks, pos) in keys[a..b].iter().zip(&at[a..b]) {
                for j in 1..ks.len() {
                    if ks[j - 1].0 != ks[j].0 && pos.get(j) == pos.get(j - 1).map(|p| p + 1).as_ref() {
                        *pairs.entry((ks[j - 1].0.as_str(), ks[j].0.as_str())).or_default() += 1.0;
                    }
                }
            }
            let near: Vec<&str> = scored.iter().take(6).map(|(k, _)| k.as_str()).collect();
            let mut used: HashSet<&str> = HashSet::new();
            let mut slots: Vec<String> = Vec::new();
            for (k, _) in &scored {
                if slots.len() == 3 {
                    break;
                }
                let k = k.as_str();
                if used.contains(k) {
                    continue;
                }
                used.insert(k);
                let together = |x: &str, y: &str| {
                    let n = pairs.get(&(x, y)).copied().unwrap_or(0.0);
                    n >= 2.0 && n >= 0.6 * tf[x] && n >= 0.6 * tf[y]
                };
                let partner = near
                    .iter()
                    .copied()
                    .find(|q| !used.contains(q) && (together(k, q) || together(q, k)));
                let shown = match partner {
                    Some(q) => {
                        used.insert(q);
                        let (x, y) = if together(k, q) { (k, q) } else { (q, k) };
                        form(x).zip(form(y)).map(|(x, y)| format!("{x} {y}"))
                    }
                    None => form(k),
                };
                slots.extend(shown);
            }
            let title = slots.join(" · ");
            let mut text = String::new();
            for c in &cues[a..b] {
                if text.chars().count() > 160 {
                    break;
                }
                if !text.is_empty() {
                    text.push(' ');
                }
                text.push_str(&c.text);
            }
            if text.chars().count() > 160 {
                let cut: String = text.chars().take(160).collect();
                text = format!("{}…", cut.rsplit_once(' ').map_or(cut.as_str(), |(h, _)| h));
            }
            // ينتهي الموضوع قبل أن يبدأ التالي: جملة طويلة متداخلة كانت تمدّه فوق بداية التالي (في درس ben_1_1
            // 1087–1326 والتالي من 1322)، فيتكرر الكلام نفسه في آخر ريل وأول الذي بعده (TA51)
            let next = cues.get(b).map_or(f64::INFINITY, |c| c.start);
            Topic {
                start: cues[a].start,
                end: cues[a..b]
                    .iter()
                    .map(|c| c.end)
                    .fold(cues[a].start, f64::max)
                    .min(next.max(cues[a].start)),
                title,
                text,
            }
        })
        .collect()
}

// ======================= مصادر النص =======================

/// الاسم للمقارنة: حروف صغيرة، والحروف المفكوكة مركّبة. macOS (وملفات نُسخت منه) يكتب «أ» ألفًا ثم همزة
/// (NFD) و«é» حرفين، فكان «درس أول.srt» لا يطابق «درس أول.mp4» المكتوب بالشكل المركّب (TA47)
fn name_key(name: &str) -> String {
    let mut out = String::with_capacity(name.len());
    for c in name.chars().flat_map(char::to_lowercase) {
        let composed = match (out.chars().last(), c) {
            (Some('ا'), '\u{0653}') => Some('آ'),
            (Some('ا'), '\u{0654}') => Some('أ'),
            (Some('ا'), '\u{0655}') => Some('إ'),
            (Some('و'), '\u{0654}') => Some('ؤ'),
            (Some('ي'), '\u{0654}') => Some('ئ'),
            (Some('ه'), '\u{0654}') => Some('ۀ'),
            _ => None,
        };
        match composed {
            Some(k) => {
                out.pop();
                out.push(k);
            }
            // علامات لاتينية مفكوكة (é = e + ́): تُترك من الجهتين فيتطابق الشكلان
            None if ('\u{0300}'..='\u{036F}').contains(&c) => {}
            None => out.push(c),
        }
    }
    // والشكل المركّب في الجهة الأخرى بلا علامته اللاتينية
    out.chars()
        .map(|c| match c {
            'à' | 'á' | 'â' | 'ä' => 'a',
            'è' | 'é' | 'ê' | 'ë' => 'e',
            'ì' | 'í' | 'î' | 'ï' => 'i',
            'ò' | 'ó' | 'ô' | 'ö' => 'o',
            'ù' | 'ú' | 'û' | 'ü' => 'u',
            'ç' => 'c',
            'ñ' => 'n',
            _ => c,
        })
        .collect()
}

/// ملف ترجمة بجانب الملف: «اسم.srt» أو «اسم.ar.vtt»…
fn sidecar(input: &Path) -> Option<PathBuf> {
    let dir = input.parent()?;
    let stem = name_key(&input.file_stem()?.to_string_lossy());
    let files: Vec<(PathBuf, String)> = std::fs::read_dir(dir)
        .ok()?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .map(|p| {
            let name = p.file_name().map(|n| name_key(&n.to_string_lossy())).unwrap_or_default();
            (p, name)
        })
        .collect();
    let is_sub = |n: &str| n.ends_with(".srt") || n.ends_with(".vtt");
    // أسماء الملفات الأخرى: «محاضرة.س&ج.srt» لفيديو «محاضرة.س&ج.mp4»، لا لـ«محاضرة.mp4»
    // ملفات الوسائط وحدها: «اسم.en.txt» بجانب «اسم.en.srt» لا يجعل الترجمة لفيديو آخر
    let others: HashSet<&str> = files
        .iter()
        .filter_map(|(_, n)| n.rsplit_once('.'))
        .filter(|(_, ext)| super::MEDIA_EXT.contains(ext))
        .map(|(s, _)| s)
        .collect();
    // الاسم نفسه أولًا، ثم «اسم.لغة» بأقصر لاحقة (كان الترتيب أبجديًا: «اسم.en.srt» قبل «اسم.srt»)
    files
        .iter()
        .filter(|(_, n)| is_sub(n))
        .filter_map(|(p, n)| {
            let base = &n[..n.len() - 4];
            if base == stem {
                return Some((0, n, p));
            }
            let tag = base.strip_prefix(stem.as_str())?.strip_prefix('.')?;
            (!others.contains(base)).then_some((1 + tag.chars().count(), n, p))
        })
        .min()
        .map(|(_, _, p)| p.clone())
}

/// R3-U39: ملف الترجمة الذي يحمل اسم كل فيديو (أو null)، لحرق ترجمة كل فيديو في الدفعة لا ملف واحد للكل
#[tauri::command]
pub async fn find_subtitles(paths: Vec<String>) -> Vec<Option<String>> {
    tauri::async_runtime::spawn_blocking(move || {
        paths
            .iter()
            .map(|p| sidecar(Path::new(p)).map(|s| s.to_string_lossy().into_owned()))
            .collect()
    })
    .await
    .unwrap_or_default()
}

fn read_subs(path: &Path) -> Vec<Cue> {
    std::fs::read(path)
        .map(|b| clean_cues(srt::parse(&srt::decode(&b))))
        .unwrap_or_default()
}

/// أي ترجمة من الموقع نأخذ؟ اليدوية بلغة الفيديو، ثم التلقائية الأصلية، ثم أي يدوية.
/// يدوية بلغة أخرى والفيديو بلغة معروفة ترجمةٌ لا نصّ الكلام (إنجليزية لمحاضرة عربية): كانت تُؤخذ
/// فتصير المواضيع والترجمة المحروقة بغير لغة المتحدث. تُترك لتفريغ الكلام إن كان متاحًا
/// (`other_language` = false)، وتبقى آخر حل حيث لا تفريغ (macOS وأندرويد)
pub fn pick_caption(info: &Value, other_language: bool) -> Option<(String, bool)> {
    let keys = |field: &str| -> Vec<String> {
        let mut k: Vec<String> = info[field]
            .as_object()
            .map(|m| m.keys().filter(|k| *k != "live_chat").cloned().collect())
            .unwrap_or_default();
        k.sort();
        k
    };
    let manual = keys("subtitles");
    let auto = keys("automatic_captions");
    let lang = info["language"].as_str().unwrap_or("");
    // "en-US" يطابق "en" و"en-US" و"en-GB"…
    let primary = lang.split('-').next().unwrap_or("");
    let matches = |k: &str| !primary.is_empty() && (k == lang || k == primary || k.starts_with(&format!("{primary}-")));
    if let Some(k) = manual.iter().find(|k| matches(k)) {
        return Some((k.clone(), false));
    }
    if let Some(k) = auto.iter().find(|k| k.ends_with("-orig")) {
        return Some((k.clone(), true));
    }
    if let Some(k) = auto.iter().find(|k| !lang.is_empty() && *k == lang) {
        return Some((k.clone(), true));
    }
    if !primary.is_empty() && !other_language {
        return None;
    }
    manual.first().map(|k| (k.clone(), false))
}

/// معلومات الفيديو من `yt-dlp -J`: رابط قائمة تشغيل خالصة (لا يغيّره --no-playlist) يعطي القائمة
/// وفيها «entries»، فلم تكن تُرى ترجمة أول فيديو فيها أبدًا
fn video_info(info: Value) -> Value {
    match info.get("entries").and_then(Value::as_array).and_then(|e| e.first()) {
        Some(first) if info.get("subtitles").is_none() && info.get("automatic_captions").is_none() => first.clone(),
        _ => info,
    }
}

/// الترجمة من الموقع، وهل هي تلقائية: كلمات json3 في التلقائية مسموعة، وفي اليدوية موزّعة على السطر
/// `from` = معلومات الرابط: من معاينة حديثة، أو تُملأ من أول قراءة هنا، فلا يُقرأ الموقع من جديد للترجمة ثم للصوت (SPD)
async fn site_captions(tools: &Tools, url: &str, work: &Path, from: &mut Option<InfoFile>) -> Option<(Vec<Cue>, Vec<Word>, bool)> {
    // الخيارات المشتركة (مكان ffmpeg، Deno، تجاهل ملف إعدادات yt-dlp) مثل كل استدعاء آخر،
    // ومهلة لكل خطوة: موقع لا يرد لا يُعلّق التحليل كله
    let run = |extra: Vec<String>, from: Option<&InfoFile>| {
        let mut a = tools::ytdlp_base_args(tools);
        a.extend(extra);
        a.extend(["--".to_string(), url.to_string()]);
        if let Some(f) = from {
            f.replace_url(&mut a);
        }
        async move {
            let args: Vec<&str> = a.iter().map(String::as_str).collect();
            tokio::time::timeout(Duration::from_secs(90), tools::run_ytdlp(tools, &args))
                .await
                .ok()?
                .ok()
        }
    };
    let info = match from.as_ref().and_then(InfoFile::json) {
        Some(j) => j,
        None => {
            let (ok, out, _) = run(
                vec!["-J".into(), "--skip-download".into(), "--playlist-items".into(), "1".into()],
                None,
            )
            .await?;
            if !ok {
                return None;
            }
            let line = out.lines().last()?;
            let j: Value = serde_json::from_str(line).ok()?;
            *from = InfoFile::from_json(&j, line, work);
            video_info(j)
        }
    };
    let Some((key, auto)) = pick_caption(&info, WHISPER.is_none()) else {
        log::info!("captions: none in the video's language, transcribing instead");
        return None;
    };
    let tmpl = work.join("cap.%(ext)s").to_string_lossy().into_owned();
    // بلا --convert-subs: نقرأ الملف مباشرة، فلا نحتاج ffmpeg ولا نفشل لأجله.
    // json3 أولًا: فيه وقت كل كلمة في الترجمة التلقائية
    let ask = vec![
        "--skip-download".into(),
        "--playlist-items".into(),
        "1".into(),
        if auto { "--write-auto-subs" } else { "--write-subs" }.into(),
        "--sub-langs".into(),
        key,
        "--sub-format".into(),
        "json3/vtt/srt/best".into(),
        "-o".into(),
        tmpl,
    ];
    let (mut ok, _, mut err) = run(ask.clone(), from.as_ref()).await?;
    if !ok && from.take().is_some() {
        (ok, _, err) = run(ask, None).await?;
    }
    if !ok {
        // قد يكتب الملف ثم يفشل في خطوة لاحقة: نقبله إن وُجد
        log::warn!("captions: {}", crate::guard::redact(&tail(&err, 3)));
    }
    let file = std::fs::read_dir(work).ok()?.filter_map(|e| e.ok().map(|e| e.path())).find(|p| {
        p.file_name().is_some_and(|n| n.to_string_lossy().starts_with("cap."))
            && p.extension().is_some_and(|e| e == "srt" || e == "vtt" || e == "json3")
    })?;
    if file.extension().is_some_and(|e| e == "json3") {
        let (cues, words) = words::parse_json3(&std::fs::read_to_string(&file).ok()?);
        return Some((clean_cues(cues), words, auto)).filter(|(c, _, _)| !c.is_empty());
    }
    Some((read_subs(&file), Vec::new(), auto)).filter(|(c, _, _)| !c.is_empty())
}

// ======================= تفريغ الكلام (whisper.cpp) =======================

// لا يُبنى على macOS وأندرويد (لا نسخة جاهزة من whisper.cpp لهما)
#[allow(dead_code)]
struct Archive {
    url: &'static str,
    sha256: &'static str,
    size: u64,
    /// المجلد الأعلى داخل الأرشيف
    top: &'static str,
}

const WHISPER_BASE: &str = "https://github.com/ggml-org/whisper.cpp/releases/download/b5907/";

#[cfg(all(windows, target_arch = "x86_64"))]
const WHISPER: Option<Archive> = Some(Archive {
    url: "whisper-bin-x64.zip",
    sha256: "ecca07b277d943e9b9f4712856a144b857271a6b333104e511e1988e80db582b",
    size: 9_168_428,
    top: "Release",
});
#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
const WHISPER: Option<Archive> = Some(Archive {
    url: "whisper-bin-ubuntu-x64.tar.gz",
    sha256: "a6199027fe5b4239c84171d2bca4c0ff44ec86a515494d5a39b237b212d429bd",
    size: 10_413_708,
    top: "whisper-bin-ubuntu-x64",
});
#[cfg(all(target_os = "linux", target_arch = "aarch64"))]
const WHISPER: Option<Archive> = Some(Archive {
    url: "whisper-bin-ubuntu-arm64.tar.gz",
    sha256: "da2e86ac058e1db0281167355428665b82c0d92e4506d186a3894bec55ceefef",
    size: 4_623_550,
    top: "whisper-bin-ubuntu-arm64",
});
#[cfg(not(any(
    all(windows, target_arch = "x86_64"),
    all(target_os = "linux", any(target_arch = "x86_64", target_arch = "aarch64"))
)))]
const WHISPER: Option<Archive> = None;

/// نموذج small المضغوط (q5_1): أدق بكثير من base في العربية، ويعمل على المعالج بسرعة مقبولة
const WHISPER_MODEL: (&str, &str, u64) = (
    "https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-small-q5_1.bin",
    "ae85e4a935d7a567bd102fe55afc16bb595bdb618e11b2fc7591bc08120411bb",
    190_085_487,
);
const MODEL_NAME: &str = "ggml-small-q5_1.bin";

static SETUP: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

/// ينزّل whisper.cpp والنموذج مرة واحدة (مع فحص البصمة). يعيد (البرنامج، النموذج)، أو None إن أُلغي
async fn ensure_whisper(c: &Ctx<'_>, cancel: &mut watch::Receiver<bool>) -> Result<Option<(PathBuf, PathBuf)>, AppError> {
    let arch = WHISPER.ok_or_else(|| AppError::new("transcribeUnsupported"))?;
    // من ينتظر تنزيل النموذج لعملية أخرى يمكن إلغاؤه وهو ينتظر
    let _guard = tokio::select! {
        g = SETUP.lock() => g,
        _ = download::canceled(cancel) => return Ok(None),
    };
    let dir = separate::ai_dir(c.app)?;
    std::fs::create_dir_all(&dir)?;
    let bin_dir = dir.join("whisper");
    let cli = bin_dir.join(format!("whisper-cli{}", tools::EXE));
    let model = dir.join(MODEL_NAME);
    let ok_file = |p: &Path| p.with_extension(format!("{}.ok", p.extension().map(|e| e.to_string_lossy()).unwrap_or_default()));
    let bin_ok = cli.exists() && std::fs::read_to_string(bin_dir.join(".ok")).is_ok_and(|s| s.trim() == arch.sha256);
    let model_ok = std::fs::metadata(&model).is_ok_and(|m| m.len() == WHISPER_MODEL.2)
        && std::fs::read_to_string(ok_file(&model)).is_ok_and(|s| s.trim() == WHISPER_MODEL.1);
    if bin_ok && model_ok {
        return Ok(Some((cli, model)));
    }
    let total = (if bin_ok { 0 } else { arch.size }) + (if model_ok { 0 } else { WHISPER_MODEL.2 });
    let mut base = 0u64;
    let mut last = Instant::now() - Duration::from_secs(1);
    let jobs: [(String, &str, u64, bool); 2] = [
        (format!("{WHISPER_BASE}{}", arch.url), arch.sha256, arch.size, !bin_ok),
        (WHISPER_MODEL.0.to_string(), WHISPER_MODEL.1, WHISPER_MODEL.2, !model_ok),
    ];
    for (i, (url, sha, size, needed)) in jobs.into_iter().enumerate() {
        if !needed {
            continue;
        }
        let tmp = dir.join(if i == 0 { "whisper.download" } else { "whisper-model.download" });
        let b0 = base;
        let mut on_bytes = |b: u64| {
            if last.elapsed() >= Duration::from_millis(250) {
                last = Instant::now();
                emit(
                    c.app,
                    JobUpdate {
                        id: c.id,
                        state: "preparing",
                        percent: Some(((b0 + b) as f64 / total as f64 * 100.0).min(100.0)),
                        ..Default::default()
                    },
                );
            }
        };
        if !separate::fetch(c.app, &url, &tmp, &mut on_bytes, cancel).await? {
            return Ok(None);
        }
        let hash = separate::sha256_async(&tmp).await?;
        if hash != sha {
            let _ = std::fs::remove_file(&tmp);
            return Err(AppError::with_detail("aiChecksum", format!("{url}: {hash}")));
        }
        if i == 0 {
            let unpack = dir.join("whisper-unpack");
            let _ = std::fs::remove_dir_all(&unpack);
            std::fs::create_dir_all(&unpack)?;
            let out = tools::command(&separate::tar())
                .arg("-xf")
                .arg(&tmp)
                .arg("-C")
                .arg(&unpack)
                .output()
                .await
                .map_err(|e| AppError::with_detail("aiDownload", format!("tar: {e}")))?;
            if !out.status.success() {
                return Err(AppError::with_detail(
                    "aiDownload",
                    String::from_utf8_lossy(&out.stderr).into_owned(),
                ));
            }
            let _ = std::fs::remove_dir_all(&bin_dir);
            std::fs::rename(unpack.join(arch.top), &bin_dir)?;
            let _ = std::fs::remove_dir_all(&unpack);
            let _ = std::fs::remove_file(&tmp);
            std::fs::write(bin_dir.join(".ok"), sha)?;
        } else {
            let _ = std::fs::remove_file(&model);
            std::fs::rename(&tmp, &model)?;
            std::fs::write(ok_file(&model), sha)?;
        }
        base += size;
    }
    Ok(Some((cli, model)))
}

/// مرحلة التحليل الجارية للوحة المشروع: captions (قراءة الترجمة) · extract (استخراج الصوت) ·
/// transcribe (التفريغ) · topics (الوقفات والمواضيع). حقل إضافي في الحدث، فالواجهة القديمة تتجاهله
fn stage(c: &Ctx<'_>, stage: &'static str, percent: Option<f64>) {
    emit(
        c.app,
        JobUpdate {
            id: c.id,
            state: "analyzing",
            stage: Some(stage),
            percent,
            ..Default::default()
        },
    );
}

/// طول نافذة كشف اللغة (ث): whisper يكشفها من أول 30 ث مما يُعطى
const LANG_WINDOW: f64 = 30.0;

/// بدايات نوافذ كشف اللغة: عند خُمس الملف ونصفه وأربعة أخماسه. ملف قصير (أقل من دقيقة ونصف) تكفيه
/// نافذة واحدة بعد أول 30 ث إن طال عنها، وإلا يكشفها whisper كعادته
fn lang_windows(dur: f64) -> Vec<f64> {
    if !dur.is_finite() || dur < LANG_WINDOW * 1.5 {
        return Vec::new();
    }
    if dur < LANG_WINDOW * 3.0 {
        return vec![dur - LANG_WINDOW];
    }
    [0.2, 0.5, 0.8]
        .iter()
        .map(|f| (dur * f - LANG_WINDOW / 2.0).clamp(0.0, dur - LANG_WINDOW))
        .collect()
}

/// "whisper_full_with_state: auto-detected language: ar (p = 0.927611)" ← ("ar", 0.93)
fn detected_language(stderr: &str) -> Option<(String, f64)> {
    let rest = stderr.lines().rev().find_map(|l| l.split_once("auto-detected language:"))?.1;
    let (code, p) = rest.trim().split_once(' ')?;
    let p = p.trim().strip_prefix("(p =")?.trim().trim_end_matches(')').trim().parse().ok()?;
    let ok = !code.is_empty() && code.len() <= 8 && code.chars().all(|c| c.is_ascii_alphabetic());
    ok.then(|| (code.to_string(), p))
}

/// اللغة التي جمعت أعلى مجموع ثقة في النوافذ: الكلام في معظم الملف يغلب ضجيج نافذة أو موسيقاها
fn vote_language(votes: &[(String, f64)]) -> Option<String> {
    let mut sum: Vec<(&str, f64)> = Vec::new();
    for (code, p) in votes {
        match sum.iter_mut().find(|(c, _)| c == code) {
            Some(e) => e.1 += p,
            None => sum.push((code, *p)),
        }
    }
    sum.into_iter().max_by(|a, b| a.1.total_cmp(&b.1)).map(|(c, _)| c.to_string())
}

/// يكشف لغة الكلام من نوافذ في أنحاء الملف (`-dl` على كل نافذة). `-l auto` يقرأ أول 30 ث وحدها،
/// فعلى 40 ث من ضجيج قبل محاضرة عربية اختار الويلزية وفرّغ الملف كله بها. Some("auto") إن تعذّر الكشف،
/// None إن أُلغي
async fn detect_language(
    c: &Ctx<'_>,
    cli: &Path,
    model: &Path,
    wav: &Path,
    dur: f64,
    threads: usize,
    cancel: &mut watch::Receiver<bool>,
) -> Result<Option<String>, AppError> {
    let mut votes = Vec::new();
    for (i, at) in lang_windows(dur).into_iter().enumerate() {
        let part = c.work.join(format!("lang{i}.wav"));
        let mut cut = tools::command(&c.tools.ffmpeg);
        cut.args(["-hide_banner", "-nostdin", "-y", "-v", "error", "-ss", &format!("{at:.3}"), "-t"])
            .arg(format!("{LANG_WINDOW}"))
            .arg("-i")
            .arg(wav)
            .args(["-c", "copy"])
            .arg(&part);
        match run_streaming(cut, cancel, |_| {}).await? {
            RunOutcome::Canceled => return Ok(None),
            RunOutcome::Exited { success: true, .. } => {}
            RunOutcome::Exited { stderr, .. } => {
                log::warn!("language window {i}: {}", tail(&stderr, 2));
                continue;
            }
        }
        let mut cmd = tools::command(cli);
        cmd.arg("-m")
            .arg(model)
            .arg("-f")
            .arg(&part)
            .args(["-l", "auto", "-dl", "-t", &threads.to_string()]);
        if let Some(d) = cli.parent() {
            cmd.current_dir(d);
            #[cfg(target_os = "linux")]
            cmd.env("LD_LIBRARY_PATH", d);
        }
        let outcome = run_streaming(cmd, cancel, |_| {}).await?;
        let _ = std::fs::remove_file(&part);
        match outcome {
            RunOutcome::Canceled => return Ok(None),
            RunOutcome::Exited { stderr, .. } => match detected_language(&stderr) {
                Some(v) => votes.push(v),
                None => log::warn!("language window {i}: no detection: {}", tail(&stderr, 2)),
            },
        }
    }
    let lang = vote_language(&votes).unwrap_or_else(|| "auto".into());
    log::info!("whisper language: {lang} from {votes:?}");
    Ok(Some(lang))
}

/// "[00:01:02.500 --> 00:01:05.000]  نص" ← 65.0 (نهاية الجملة، للتقدّم)
fn whisper_line_end(line: &str) -> Option<f64> {
    let inner = line.trim_start().strip_prefix('[')?.split(']').next()?;
    let (_, b) = inner.split_once("-->")?;
    let p: Vec<f64> = b.trim().split(':').map(|x| x.parse().ok()).collect::<Option<_>>()?;
    match p[..] {
        [h, m, s] => Some(h * 3600.0 + m * 60.0 + s),
        [m, s] => Some(m * 60.0 + s),
        _ => None,
    }
}

async fn transcribe(
    c: &Ctx<'_>,
    info: &MediaInfo,
    o: &ConvertOptions,
    cancel: &mut watch::Receiver<bool>,
) -> Result<Option<(Vec<Cue>, Vec<Word>)>, AppError> {
    let Some((cli, model)) = ensure_whisper(c, cancel).await? else {
        return Ok(None);
    };
    let (start, hi) = range_of(o);
    let end = (hi.is_finite()).then_some(hi);
    // طول ما يُفرَّغ للتقدّم: نهاية بعد آخر الملف كانت تجعل النسبة لا تبلغ 100% أبدًا
    let dur = end
        .map_or(info.duration, |e| Some(info.duration.map_or(e, |d| e.min(d))))
        .unwrap_or(0.0)
        - start;
    // صوت 16kHz أحادي كما يحتاجه whisper
    let wav = c.work.join("speech.wav");
    let mut a: Vec<String> = ["-hide_banner", "-nostdin", "-y"].iter().map(|s| s.to_string()).collect();
    if start > 0.0 {
        a.extend(["-ss".into(), format!("{start:.3}")]);
    }
    if let Some(e) = end {
        a.extend(["-to".into(), format!("{e:.3}")]);
    }
    a.extend(crate::tools::local_input(&info.path));
    a.extend(
        [
            "-map",
            "0:a:0",
            "-vn",
            // WAV بلا أوقات: صوت يبدأ بعد الصورة (0.5 ث في تسجيلات الهاتف) كان يُكتب من أول عيّنة،
            // فتسبق كل جملة وكلمة صوتها بقدر التأخير. أول عيّنة عند بداية المدى كما في قياس الصمت
            "-af",
            "aresample=async=1:first_pts=0",
            "-ac",
            "1",
            "-ar",
            "16000",
            "-c:a",
            "pcm_s16le",
            "-progress",
            "pipe:1",
            "-nostats",
        ]
        .iter()
        .map(|s| s.to_string()),
    );
    a.push(wav.to_string_lossy().into_owned());
    stage(c, "extract", Some(0.0));
    if run_ffmpeg(c.app, c.id, c.tools, &a, c.work, dur, "analyzing", cancel)
        .await?
        .is_none()
    {
        return Ok(None);
    }
    let threads = std::thread::available_parallelism().map_or(4, |n| n.get()).clamp(2, 8);
    let out_base = c.work.join("speech");
    stage(c, "transcribe", Some(0.0));
    // لغة الكلام من نوافذ في أنحاء الملف، لا من أول 30 ث (موسيقى أو ضجيج في البداية أعطى الويلزية)
    let Some(lang) = detect_language(c, &cli, &model, &wav, dur, threads, cancel).await? else {
        return Ok(None);
    };
    // DTW = وقت كل كلمة (يتطلب إيقاف flash attention)، و-ojf يكتبه مع الرموز. نسخة whisper لا تعرف
    // هذه الخيارات تفشل بها: نعيد مرة بدونها، فيبقى التفريغ وتُقدَّر أوقات الكلمات من الجمل
    for dtw in [true, false] {
        let mut cmd = tools::command(&cli);
        cmd.arg("-m")
            .arg(&model)
            .arg("-f")
            .arg(&wav)
            .args(["-l", &lang, "-t", &threads.to_string(), "-osrt", "-of"])
            .arg(&out_base);
        if dtw {
            cmd.args(["-nfa", "-dtw", "small", "-ojf"]);
        }
        if let Some(d) = cli.parent() {
            cmd.current_dir(d);
            #[cfg(target_os = "linux")]
            cmd.env("LD_LIBRARY_PATH", d);
        }
        let began = Instant::now();
        let mut last = Instant::now() - Duration::from_secs(1);
        stage(c, "transcribe", Some(0.0));
        let outcome = run_streaming(cmd, cancel, |line| {
            if let Some(t) = whisper_line_end(line)
                && dur > 0.0
                && last.elapsed() >= Duration::from_millis(250)
            {
                last = Instant::now();
                let pct = (t / dur * 100.0).clamp(0.0, 100.0);
                emit(
                    c.app,
                    JobUpdate {
                        id: c.id,
                        state: "analyzing",
                        stage: Some("transcribe"),
                        percent: Some(pct),
                        eta: separate::separation_eta(began.elapsed().as_secs_f64(), pct),
                        ..Default::default()
                    },
                );
            }
        })
        .await?;
        match outcome {
            RunOutcome::Canceled => return Ok(None),
            RunOutcome::Exited { success: true, stderr } => {
                let srt = out_base.with_extension("srt");
                // انتهى بلا خطأ ولم يكتب ملفه (مسار لم يستطع فتحه، نسخة تخرج بصفر رغم الفشل): فشل التفريغ،
                // لا «لا كلام في الملف»
                if !srt.exists() {
                    return Err(AppError::with_detail("transcribeFailed", tail(&stderr, 8)));
                }
                let mut cues = read_subs(&srt);
                for q in &mut cues {
                    q.start += start;
                    q.end += start;
                }
                let words = std::fs::read_to_string(out_base.with_extension("json"))
                    .map(|j| words::parse_whisper_json(&j, start))
                    .unwrap_or_default();
                return Ok(Some((cues, words)));
            }
            RunOutcome::Exited { stderr, .. } if dtw => log::warn!("whisper with DTW failed, retrying without: {}", tail(&stderr, 3)),
            RunOutcome::Exited { stderr, .. } => return Err(AppError::with_detail("transcribeFailed", tail(&stderr, 8))),
        }
    }
    unreachable!("the second attempt always returns")
}

// ======================= ذاكرة التحليل (R3-F19) =======================

/// يتغيّر حين تتغيّر قراءة ناتج whisper (read_subs، parse_whisper_json): التفريغ المحفوظ قبله يُعاد.
/// 2: قراءة whisper الجديدة في words.rs (SW-29..SW-35). 3: بداية الكلمة بعد قفزة DTW أو قبل مقطعها، وحذف الدوران (SW-46، SW-48، SW-52)
/// 4: لغة whisper من نوافذ في أنحاء الملف لا من أول 30 ث (تفريغ قديم بلغة خاطئة يُعاد)
const SPEECH_FORMAT: u32 = 4;

/// التفريغ كما يُحفظ: صفوف مختصرة (الجملة: بداية ونهاية ونص؛ الكلمة: نص وبداية ونهاية وآخر جملتها)
#[derive(serde::Serialize, serde::Deserialize)]
struct SpeechRows {
    cues: Vec<(f64, f64, String)>,
    words: Vec<(String, f64, f64, bool)>,
}

impl SpeechRows {
    fn new(cues: &[Cue], words: &[Word]) -> Self {
        SpeechRows {
            cues: cues.iter().map(|c| (c.start, c.end, c.text.clone())).collect(),
            words: words.iter().map(|w| (w.w.clone(), w.start, w.end, w.last)).collect(),
        }
    }

    fn into_parts(self) -> (Vec<Cue>, Vec<Word>) {
        (
            self.cues.into_iter().map(|(start, end, text)| Cue { start, end, text }).collect(),
            self.words
                .into_iter()
                .map(|(w, start, end, last)| Word { w, start, end, last })
                .collect(),
        )
    }
}

/// الصمت كما يُحفظ: الفترات وما قيس (مع رسم المستوى)
#[derive(serde::Serialize, serde::Deserialize)]
struct SilenceRows {
    silences: Vec<[f64; 2]>,
    levels: Option<super::SilenceLevels>,
}

/// ذاكرة ملف محلي: المجلد وبصمة الملف. لا شيء لصوت رابط نُزّل للتو في مجلد العمل (يتغيّر كل مرة)
/// ولا لملف لا تُقرأ بصمته: يُحسب التحليل كما كان
struct Memo {
    cache: crate::analysis_cache::Cache,
    fingerprint: String,
}

/// البصمة وقراءة الذاكرة وكتابتها على خيط للقراءة والكتابة لا على خيط المهام: ملف على قرص شبكة أو
/// قرص نائم كان يوقف كل ما يجري في التطبيق (أحداث التقدّم، المهام الأخرى) حتى يُقرأ (TA46)
impl Memo {
    async fn open(c: &Ctx<'_>, input: &Path) -> Option<Self> {
        if input.starts_with(c.work) {
            return None;
        }
        let cache = crate::analysis_cache::Cache::for_app(c.app)?;
        let path = input.to_path_buf();
        let fp = tauri::async_runtime::spawn_blocking(move || crate::analysis_cache::fingerprint(&path)).await;
        match fp {
            Ok(Ok(fingerprint)) => Some(Memo { cache, fingerprint }),
            Ok(Err(e)) => {
                log::info!("analysis cache: no fingerprint for {}: {e}", input.display());
                None
            }
            Err(_) => None,
        }
    }

    async fn get<T: serde::de::DeserializeOwned + Send + 'static>(&self, kind: &'static str, params: &str) -> Option<T> {
        let (cache, fp, params) = (self.cache.clone(), self.fingerprint.clone(), params.to_string());
        tauri::async_runtime::spawn_blocking(move || cache.get::<T>(kind, &fp, &params))
            .await
            .ok()
            .flatten()
    }

    async fn put<T: Serialize + Send + 'static>(&self, kind: &'static str, params: &str, data: T) {
        let (cache, fp, params) = (self.cache.clone(), self.fingerprint.clone(), params.to_string());
        let _ = tauri::async_runtime::spawn_blocking(move || cache.put(kind, &fp, &params, &data)).await;
    }
}

/// المدى المحلَّل بالميلي ثانية: جزء آخر من الملف تحليل آخر
fn span_key(o: &ConvertOptions) -> String {
    let ms = |v: Option<f64>| v.filter(|x| x.is_finite() && *x > 0.0).map_or(0, |x| (x * 1000.0).round() as i64);
    format!("{}-{}", ms(o.start), ms(o.end))
}

/// مفتاح التفريغ: النموذج ونسخة whisper وصيغة القراءة والمدى
fn speech_params(o: &ConvertOptions) -> String {
    format!("{MODEL_NAME}|{}|{SPEECH_FORMAT}|{}", whisper_key(), span_key(o))
}

/// نسخة whisper في المفتاح: بناء آخر يعني تفريغًا آخر. كان المفتاح اسم الأرشيف وحده (لا يتغيّر بين البناءات)؛
/// يبقى كذلك لبناء b5907 حتى لا يُعاد تفريغ ما حُفظ، ويحمل رقم البناء بعده
fn whisper_key() -> String {
    let build = WHISPER_BASE.trim_end_matches('/').rsplit('/').next().unwrap_or("");
    WHISPER.map_or(String::new(), |a| {
        if build == "b5907" {
            a.url.to_string()
        } else {
            format!("{build}/{}", a.url)
        }
    })
}

/// مفتاح الصمت: المدى والعتبة وأقصر صمت، ونسخة التطبيق (حسابه رخيص: يُعاد بعد كل تحديث)
fn silence_params(o: &ConvertOptions) -> String {
    format!(
        "{}|{}|{:?}|{:?}",
        env!("CARGO_PKG_VERSION"),
        span_key(o),
        o.silence_db,
        o.silence_min
    )
}

/// التفريغ من الذاكرة إن حُلّل الملف نفسه بالمدى والنموذج نفسيهما، وإلا whisper ثم الحفظ
async fn transcribe_cached(
    c: &Ctx<'_>,
    info: &MediaInfo,
    o: &ConvertOptions,
    memo: Option<&Memo>,
    cancel: &mut watch::Receiver<bool>,
) -> Result<Option<(Vec<Cue>, Vec<Word>)>, AppError> {
    let params = speech_params(o);
    if let Some(m) = memo
        && let Some(rows) = m.get::<SpeechRows>("speech", &params).await
    {
        log::info!(
            "analysis cache: transcript reused ({} lines, {} words)",
            rows.cues.len(),
            rows.words.len()
        );
        return Ok(Some(drop_loops(rows.into_parts())));
    }
    let found = transcribe(c, info, o, cancel).await?;
    // تفريغ بلا كلام يُحفظ أيضًا: نشيد أو موسيقى بلا كلام كانت تُعيد whisper كله (40 دقيقة لساعة) في
    // كل تحليل ثم «لا كلام» من جديد. ما يصل هنا انتهى whisper فيه وكتب ملفه، فالفراغ نتيجته لا عطل
    if let (Some(m), Some((cues, words))) = (memo, &found) {
        m.put("speech", &params, SpeechRows::new(cues, words)).await;
    }
    Ok(found.map(drop_loops))
}

/// ما يكتبه whisper في الصمت والموسيقى من ترجمات الأفلام ونهايات الفيديوهات التي تدرّب عليها
const WHISPER_FILLERS: &[&str] = &[
    "ترجمة نانسي قنقر",
    "اشتركوا في القناة",
    "اشترك في القناة",
    "شكرا للمشاهدة",
    "شكرا على المشاهدة",
    "شكرا لكم على المشاهدة",
    "thanks for watching",
    "thank you for watching",
    "subtitles by the amara org community",
    "merci d avoir regardé",
    "sous titres réalisés par la communauté d amara org",
];

/// الجمل التي يكرّر فيها whisper نفسه بلا كلام: على 40 ث من ضجيج وردي (−50 dB) كتب «Felly, mae'r bwysig…
/// sydd wedi'i gweld i'r bwysig…» بالويلزية حتى امتلأ السطر، فتصير كلماته مواضيع وعناوين. سطر من 10 كلمات
/// فأكثر أقل من 40% منها مختلف حلقةٌ لا كلام («الله أكبر» ×4 ثماني كلمات فيبقى). تُترك كلماته معه (TA45).
/// تُطبّق عند القراءة لا الحفظ، فتفريغ محفوظ قبلها يُنظَّف أيضًا
fn drop_loops((cues, words): (Vec<Cue>, Vec<Word>)) -> (Vec<Cue>, Vec<Word>) {
    let looping = |text: &str| {
        let tokens: Vec<String> = text
            .split(|c: char| !c.is_alphanumeric() && !is_mark(c))
            .filter(|w| !w.is_empty())
            .map(normalize_word)
            .collect();
        let distinct = tokens.iter().collect::<HashSet<_>>().len();
        tokens.len() >= 10 && (distinct as f64) < tokens.len() as f64 * 0.4
    };
    // وجمل يكتبها whisper من بيانات تدريبه حين لا كلام (في آخر الملف أو في موسيقى)، سطرًا كاملًا (TA58)
    let filler = |text: &str| {
        let line: Vec<String> = text
            .split(|c: char| !c.is_alphanumeric() && !is_mark(c))
            .filter(|w| !w.is_empty())
            .map(normalize_word)
            .collect();
        let line = line.join(" ");
        WHISPER_FILLERS.iter().any(|f| {
            let f: Vec<String> = f.split_whitespace().map(normalize_word).collect();
            line == f.join(" ")
        })
    };
    let (keep, gone): (Vec<Cue>, Vec<Cue>) = cues.into_iter().partition(|c| !looping(&c.text) && !filler(&c.text));
    if gone.is_empty() {
        return (keep, words);
    }
    log::info!("transcript: {} looping whisper lines dropped", gone.len());
    let words = words
        .into_iter()
        .filter(|w| !gone.iter().any(|g| w.start >= g.start - 0.01 && w.end <= g.end + 0.01))
        .collect();
    (keep, words)
}

/// الصمت من الذاكرة بالخيارات نفسها، وإلا القياس ثم الحفظ
async fn silences_cached(
    c: &Ctx<'_>,
    info: &MediaInfo,
    o: &ConvertOptions,
    memo: Option<&Memo>,
    cancel: &mut watch::Receiver<bool>,
) -> Result<Option<(Vec<[f64; 2]>, Option<super::SilenceLevels>)>, AppError> {
    let params = silence_params(o);
    if let Some(m) = memo
        && let Some(rows) = m.get::<SilenceRows>("silences", &params).await
    {
        log::info!("analysis cache: silences reused ({})", rows.silences.len());
        return Ok(Some((rows.silences, rows.levels)));
    }
    let found = detect_silences(c, info, o, cancel).await?;
    if let (Some(m), Some((silences, levels))) = (memo, &found) {
        let rows = SilenceRows {
            silences: silences.clone(),
            levels: levels.clone(),
        };
        m.put("silences", &params, rows).await;
    }
    Ok(found)
}

// ======================= التشغيل =======================

pub(super) struct TopicsResult {
    pub silences: Vec<[f64; 2]>,
    pub levels: Option<super::SilenceLevels>,
    pub cues: Vec<Cue>,
    pub words: Vec<Word>,
    pub topics: Vec<Topic>,
    pub source: &'static str,
}

/// المدى المحلَّل (ث): بداية موجبة ونهاية بعدها، وإلا من أول الملف إلى آخره.
/// قيمة غير رقمية (NaN) تُعامل كالفارغة كما في قياس الصمت
fn range_of(o: &ConvertOptions) -> (f64, f64) {
    let lo = o.start.filter(|v| v.is_finite() && *v > 0.0).unwrap_or(0.0);
    let hi = o.end.filter(|e| e.is_finite() && *e > lo).unwrap_or(f64::INFINITY);
    (lo, hi)
}

pub(super) async fn run_topics(
    c: &Ctx<'_>,
    info: &MediaInfo,
    o: &ConvertOptions,
    cancel: &mut watch::Receiver<bool>,
) -> Result<Option<TopicsResult>, AppError> {
    if info.audio.is_empty() {
        return Err(AppError::new("noAudioStream"));
    }
    let input = Path::new(&info.path);
    // ذاكرة التحليل (R3-F19): تحليل الملف نفسه مرة ثانية لا يعيد whisper ولا قياس الصمت
    let memo = Memo::open(c, input).await;
    let (lo, hi) = range_of(o);
    // ترجمة فيلم كامل بجانب نسخة مقصوصة منه، أو ترجمة فيديو آخر: ما بعد نهاية الملف لا يُعدّ
    let in_file = hi.min(info.duration.map_or(f64::INFINITY, |d| d + 1.0));
    // كل مصدر يُقصّ إلى المدى قبل الحكم عليه: ترجمة بجانب الملف لا تقع في المدى (أو بعد نهايته)
    // كانت تمنع الترجمة الداخلية وترجمة الموقع، ثم تُفرَّغ بالقص فيُشغَّل whisper بدلهما
    let keep = |cues: &mut Vec<Cue>| cues.retain(|q| q.end > lo && q.start < in_file);

    // 1–3: ترجمة جاهزة
    stage(c, "captions", None);
    let mut source = "subtitles";
    let mut words: Vec<Word> = Vec::new();
    // أوقات الكلمات مسموعة (ترجمة يوتيوب التلقائية)، لا موزّعة على السطر
    let mut heard = false;
    let mut cues = sidecar(input).map(|p| read_subs(&p)).unwrap_or_default();
    keep(&mut cues);
    // كل مسار ترجمة داخلي بالترتيب حتى أول نص: الأول قد يكون صورًا (PGS، DVD) لا تتحول إلى SRT،
    // أو فارغًا، وكان يُكتفى به فتُترك ترجمة نصية بعده. الصور تفشل فورًا قبل قراءة الملف
    for k in 0..info.subtitles.min(4) {
        if !cues.is_empty() {
            break;
        }
        let out = c.work.join(format!("embedded{k}.srt"));
        let map = format!("0:s:{k}");
        let a = [
            "-hide_banner",
            "-nostdin",
            "-y",
            "-v",
            "error",
            "-protocol_whitelist",
            crate::tools::LOCAL_ONLY,
            "-i",
            &info.path,
            "-map",
            &map,
            "-f",
            "srt",
        ];
        let mut cmd = tools::command(&c.tools.ffmpeg);
        cmd.args(a).arg(&out);
        // ملف كبير على قرص شبكة: الإلغاء يوقفه، ولا ينتظر ffmpeg عالقًا للأبد (يُقتل بإسقاط أمره)
        let run = tokio::time::timeout(std::time::Duration::from_secs(600), crate::sandbox::output(&mut cmd));
        let done = tokio::select! {
            r = run => r.ok().and_then(|r| r.ok()),
            _ = download::canceled(cancel) => return Ok(None),
        };
        match done {
            Some(r) if r.status.success() => {
                cues = read_subs(&out);
                keep(&mut cues);
            }
            Some(r) => log::info!("embedded subtitles {k}: {}", tail(&String::from_utf8_lossy(&r.stderr), 2)),
            None => log::warn!("embedded subtitles {k}: timed out or did not start"),
        }
    }
    if cues.is_empty()
        // تحليل كامل للرابط كالتنزيل (SEC-13): البادئة وحدها كانت تقبل «httpx…» أو رابطًا بلا اسم موقع
        && let Some(url) = o.source_url.as_deref().filter(|u| download::validate_url(u).is_ok())
    {
        // الإلغاء يوقفه (إسقاطه يقتل yt-dlp)، ولا ينتظر موقعًا بطيئًا 90 ثانية مرتين ثم ينتهي «تم»
        let mut from = InfoFile::recent(c.app, url, c.work);
        let got = tokio::select! {
            r = site_captions(c.tools, url, c.work, &mut from) => r,
            _ = download::canceled(cancel) => return Ok(None),
        };
        if let Some((mut found, mut w, auto)) = got {
            keep(&mut found);
            if !found.is_empty() {
                w.retain(|w| w.end > lo && w.start < in_file);
                (cues, words, heard, source) = (found, w, auto, "captions");
            }
        }
    }
    // 4: تفريغ الكلام
    if cues.is_empty() {
        source = "speech";
        match transcribe_cached(c, info, o, memo.as_ref(), cancel).await? {
            Some((found, w)) => (cues, words) = (found, w),
            None => return Ok(None),
        }
    } else if o.align_speech && (words.is_empty() || !heard) && WHISPER.is_some() {
        // يوتيوب يعطي json3 دائمًا، وكلمات الترجمة اليدوية فيه موزّعة على السطر لا مسموعة:
        // كانت تُعدّ أوقات كلمات فلا تُوازن أبدًا
        // «موازنة الترجمة مع الصوت»: نص الترجمة كما هو، بأوقات الكلمات المسموعة
        match transcribe_cached(c, info, o, memo.as_ref(), cancel).await? {
            Some((_, heard)) if !heard.is_empty() => words = words::align(&cues, &heard),
            Some(_) => {}
            None => return Ok(None),
        }
    }
    if cues.is_empty() {
        return Err(AppError::new("noSpeech"));
    }

    // الصمت، لمدة كل موضوع بعد حذفه
    stage(c, "topics", Some(0.0));
    let Some((silences, levels)) = silences_cached(c, info, o, memo.as_ref(), cancel).await? else {
        return Ok(None);
    };

    let mut topics = topics_from(
        &cues,
        &SegParams {
            // كل حدّ ينتقل إلى أطول وقفة مقيسة قريبًا منه، لا إلى أقرب جملة في كلام متصل
            pauses: silences.clone(),
            ..SegParams::default()
        },
    );
    fit_topics(&mut topics, lo, info.duration.unwrap_or(f64::INFINITY).min(hi));
    Ok(Some(TopicsResult {
        silences,
        levels,
        cues,
        words,
        topics,
        source,
    }))
}

/// المواضيع داخل المدى المحلَّل [lo، end_max]. ترجمة أطول من الملف (ترجمة الفيديو الكامل بجانب نسخة
/// مقصوصة): لا موضوع بطول سالب ولا بعد نهاية الملف. مشتركة بين الملف والرابط (TA50)
fn fit_topics(topics: &mut Vec<Topic>, lo: f64, end_max: f64) {
    for t in topics.iter_mut() {
        t.start = t.start.max(lo);
        t.end = t.end.min(end_max);
    }
    topics.retain(|t| t.end > t.start);
}

/// أقصر وقفة كما في قياس الصمت: قيمة غير رقمية (NaN من الواجهة) = الافتراضية، لا «لا وقفات» (TA17)
fn min_pause(o: &ConvertOptions) -> f64 {
    o.silence_min.filter(|v| v.is_finite()).unwrap_or(0.6).clamp(0.1, 30.0)
}

/// وقفات من أوقات الكلمات (ترجمة الموقع بلا صوت منزَّل): فجوة بين كلمتين أو جملتين لا تقل عن `min`
pub fn gaps_as_silences(cues: &[Cue], words: &[Word], min: f64) -> Vec<[f64; 2]> {
    let spans: Vec<(f64, f64)> = if words.is_empty() {
        cues.iter().map(|c| (c.start, c.end)).collect()
    } else {
        // نهاية الكلمة هنا بداية التالية، فالفجوة تظهر فقط حين تنتهي جملتها قبل التالية
        words.iter().map(|w| (w.start, w.end)).collect()
    };
    // الفجوة بعد أبعد نهاية حتى الآن: جمل الترجمة المتدحرجة تتداخل، وجملة قصيرة داخل أطول منها كانت
    // تعطي «وقفة» بعدها والكلام مستمر في الجملة الطويلة (TA43)
    let mut out = Vec::new();
    let mut until = f64::MIN;
    for (i, &(s, e)) in spans.iter().enumerate() {
        if i > 0 && s - until >= min {
            out.push([until, s]);
        }
        until = until.max(e);
    }
    out
}

/// صيغة الصوت للتحليل: أفضل صوت حتى 70k بلا DRC، وإلا أي صوت بلا DRC، وإلا أي شيء
pub(crate) const AUDIO_FOR_ANALYSIS: &str = "ba[abr<=70][format_id!*=drc]/ba[format_id!*=drc]/ba/b";

/// تحليل رابط قبل تنزيله: ترجمة الموقع إن وُجدت (بلا تنزيل شيء)، وإلا الصوت وحده ثم تفريغه.
/// الفيديو لا يُنزَّل.
pub(super) async fn run_topics_url(
    c: &Ctx<'_>,
    url: &str,
    o: &ConvertOptions,
    cancel: &mut watch::Receiver<bool>,
) -> Result<Option<TopicsResult>, AppError> {
    let (lo, hi) = range_of(o);
    stage(c, "captions", None);
    let mut from = InfoFile::recent(c.app, url, c.work);
    let captions = if o.align_speech {
        None
    } else {
        tokio::select! {
            r = site_captions(c.tools, url, c.work, &mut from) => r,
            _ = download::canceled(cancel) => return Ok(None),
        }
    };
    if let Some((mut cues, mut words, _)) = captions {
        cues.retain(|q| q.end > lo && q.start < hi);
        words.retain(|w| w.end > lo && w.start < hi);
        if !cues.is_empty() {
            // أقصر وقفة كما في قياس الصمت (قيمة غير رقمية = الافتراضية، لا «لا وقفات»)
            let silences = gaps_as_silences(&cues, &words, min_pause(o));
            let mut topics = topics_from(
                &cues,
                &SegParams {
                    pauses: silences.clone(),
                    ..SegParams::default()
                },
            );
            // أبعد نهاية لا نهاية آخر جملة بدايةً: جملة طويلة قبلها قد تنتهي بعدها فيُقصّ موضوعها
            fit_topics(&mut topics, lo, cues.iter().map(|q| q.end).fold(lo, f64::max).min(hi));
            return Ok(Some(TopicsResult {
                silences,
                levels: None,
                cues,
                words,
                topics,
                source: "captions",
            }));
        }
    }
    // الصوت وحده في مجلد العمل المؤقت، بأخف صيغة تكفي: whisper يحوّله إلى 16 kHz أحادي، وعلى محاضرة
    // من يوتيوب أعطى صوت 64k مستويات الصمت نفسها وعدد الوقفات نفسه بنصف حجم أفضل صوت (24 ← 12 MB).
    // بلا DRC: ضغط المدى يغيّر مستوى ما بين الكلمات الذي تُقاس به العتبة
    let tmpl = c.work.join("audio.%(ext)s").to_string_lossy().into_owned();
    let mut a = tools::ytdlp_base_args(c.tools);
    a.extend(
        // أول فيديو وحده من رابط قائمة تشغيل خالصة (لا يمنعها --no-playlist): كانت تُنزَّل أصوات القائمة
        // كلها بالاسم نفسه، والترجمة تُطلب بهذا الخيار نفسه
        [
            "-f",
            AUDIO_FOR_ANALYSIS,
            "--playlist-items",
            "1",
            "--newline",
            "--no-part",
            "-o",
            &tmpl,
            "--",
            url,
        ]
        .iter()
        .map(|s| s.to_string()),
    );
    let mut last = Instant::now() - Duration::from_secs(1);
    let mut on_line = |line: &str| {
        // [download]  42.3% of ...
        if let Some(p) = line
            .strip_prefix("[download]")
            .and_then(|r| r.trim_start().split('%').next())
            .and_then(|v| v.trim().parse::<f64>().ok())
            && last.elapsed() >= Duration::from_millis(250)
        {
            last = Instant::now();
            emit(
                c.app,
                JobUpdate {
                    id: c.id,
                    state: "downloading",
                    stage: Some("audio"),
                    percent: Some(p),
                    ..Default::default()
                },
            );
        }
    };
    let link_args = a.clone();
    if let Some(f) = &from {
        f.replace_url(&mut a);
    }
    let mut outcome = run_ytdlp_streaming(c.tools, &a, cancel, &mut on_line).await?;
    if matches!(outcome, RunOutcome::Exited { success: false, .. }) && from.take().is_some() {
        outcome = run_ytdlp_streaming(c.tools, &link_args, cancel, &mut on_line).await?;
    }
    match outcome {
        RunOutcome::Canceled => return Ok(None),
        RunOutcome::Exited {
            success: false, stderr, ..
        } => {
            return Err(crate::errors::friendly_ytdlp_error(&stderr));
        }
        RunOutcome::Exited { .. } => {}
    }
    let audio = std::fs::read_dir(c.work)?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .find(|p| p.file_stem().is_some_and(|n| n == "audio"))
        .ok_or_else(|| AppError::new("noAudioStream"))?;
    let info = probe_file(c.tools, &audio).await?;
    // «موازنة الترجمة مع الصوت»: ترجمة الموقع تُجلب بعد الصوت وتُوازَن معه، كما في ملف منزَّل
    // (كانت تُترك كلها فيحلّ نص whisper محلّ الترجمة البشرية). وإلا جُرّبت أعلاه فلا تُطلب مرة ثانية
    let local = ConvertOptions {
        source_url: o.align_speech.then(|| url.to_string()),
        ..o.clone()
    };
    run_topics(c, &info, &local, cancel).await
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cue(start: f64, end: f64, text: &str) -> Cue {
        Cue {
            start,
            end,
            text: text.into(),
        }
    }

    #[test]
    fn arabic_words_are_normalized() {
        let k: Vec<String> = keywords("والمَدرسةُ في المدرسة، إلى الأطفال!").into_iter().map(|(n, _)| n).collect();
        assert_eq!(k, vec!["مدرسه", "مدرسه", "اطفال"]);
        let k: Vec<String> = keywords("The cats and the Topics of 2024").into_iter().map(|(n, _)| n).collect();
        assert_eq!(k, vec!["cat", "topic"]);
    }

    fn keys(text: &str) -> Vec<String> {
        keywords(text).into_iter().map(|(n, _)| n).collect()
    }

    #[test]
    fn markup_entities_and_sound_notes_are_cleaned() {
        let out = clean_cues(vec![
            cue(0.0, 1.0, "{\\an8}الصلاة {\\i1}عماد{\\i0} الدين"),
            cue(1.0, 2.0, "it&#39;s &quot;ok&quot; &amp;lt; &#x2019; &bogus; R&D"),
            cue(2.0, 3.0, "(موسيقى) بسم الله (Applause)"),
            cue(3.0, 4.0, "قال (صلى الله عليه وسلم) في (البقرة: 255)"),
            cue(4.0, 5.0, "♪ ♪"),
            cue(5.0, 6.0, "♪ la la ♪"),
        ]);
        let texts: Vec<&str> = out.iter().map(|c| c.text.as_str()).collect();
        assert_eq!(
            texts,
            vec![
                "الصلاة عماد الدين",
                "it's \"ok\" &lt; \u{2019} &bogus; R&D",
                "بسم الله",
                "قال (صلى الله عليه وسلم) في (البقرة: 255)",
                "la la",
            ]
        );
        assert_eq!(decode_entities("&#1575;&rlm;ب"), "اب");
    }

    #[test]
    fn quran_marks_do_not_split_words() {
        // المقدمة: علامة المصحف الصغيرة ليست «حرفًا» في يونيكود، فكان split يقطع الكلمة عندها
        assert!(!'\u{06DF}'.is_alphanumeric());
        assert_eq!(keys("أُو۟لَـٰٓئِكَ هُمُ ٱلْمُفْلِحُونَ"), vec!["مفلحون"]);
        // الياء والكاف الفارسيتان
        assert_eq!(keys("فی الکتاب"), vec!["كتاب"]);
    }

    #[test]
    fn formulas_dialect_and_other_languages_are_not_keywords() {
        assert_eq!(keys("قال النبي صلى الله عليه وسلم ورضي الله عنه"), vec!["نبي"]);
        // أداة ملتصقة بواو أو فاء ليست كلمة، و«فهم» «فلم» تبقيان
        assert_eq!(keys("فقال وانت فهم فلم"), vec!["فهم", "فلم"]);
        assert_eq!(keys("قال رسول الله صلى الله عليه وسلم"), vec!["رسول", "الله"]);
        assert_eq!(keys("دلوقتي أنا عايز أقولك بقى حاجة تانية والله"), vec!["اقولك"]);
        assert_eq!(keys("وبعد ذلك حيث أولئك إليه"), Vec::<String>::new());
        assert_eq!(keys("didn't won't the keyframes"), vec!["keyframe"]);
        assert_eq!(keys("les débutants pour les animations"), vec!["débutants", "animation"]);
        // كلمات تشبه الحشو لكنها مواضيع: النبي، النحو، الحول، الدول
        assert_eq!(keys("النبي النحو الحول الدول"), vec!["نبي", "نحو", "حول", "دول"]);
        // TA52، TA53
        assert_eq!(keys("والـ الكتاب قلنا تقدر أكتر التانية"), vec!["كتاب"]);
        // TA54
        assert_eq!(
            keys("boxes box patches classes status analysis focus videos menus"),
            vec!["box", "box", "patch", "class", "status", "analysis", "focus", "video", "menus"]
        );
        // TA39: صيغ بشكل آخر، و«إن شاء» في آخر سطر و«الله» في التالي
        assert_eq!(keys("جزيتم خيرًا يا شباب في الإكسبورت"), vec!["شباب", "اكسبورت"]);
        assert_eq!(keys("النبي صلى الله عليه و سلم قال تعالى الصيام"), vec!["نبي", "صيام"]);
        assert_eq!(keys("بريسيتس إن شاء"), vec!["بريسيتس"]);
        // TA40: «عندنا» «كله» «هنعمله» كانت عناوين دروس الموشن
        assert_eq!(keys("عندنا الصوت كله اللي هنعمله"), vec!["صوت"]);
    }

    #[test]
    fn conjunctions_merge_only_with_words_the_file_uses() {
        let cues = vec![cue(0.0, 2.0, "الصلاة وصلاة فالصلاة"), cue(2.0, 4.0, "وضوء الوضوء")];
        let k: Vec<Vec<String>> = cue_keywords(&cues)
            .into_iter()
            .map(|c| c.into_iter().map(|(k, _)| k).collect())
            .collect();
        assert_eq!(k[0], vec!["صلاه", "صلاه", "صلاه"]);
        // «ضوء» لم تُقل وحدها: «وضوء» تبقى كلمتها
        assert_eq!(k[1], vec!["وضوء", "وضوء"]);
    }

    /// TA56، TA57: تنوين الفتح والضمير المتصل
    #[test]
    fn tanween_and_attached_pronouns_join_their_word() {
        assert_eq!(keys("ظلمًا كتاباً خيرًا"), vec!["ظلم", "كتاب", "خير"]);
        let cues = vec![cue(0.0, 2.0, "يعرفون يعرفونه كتاب كتابهم"), cue(2.0, 4.0, "مدرس مدرسة مدرسه")];
        let k: Vec<Vec<String>> = cue_keywords(&cues)
            .into_iter()
            .map(|c| c.into_iter().map(|(k, _)| k).collect())
            .collect();
        assert_eq!(k[0], vec!["يعرفون", "يعرفون", "كتاب", "كتاب"]);
        // «مدرسة» و«مدرسه» (تاء مربوطة كُتبت هاءً) تبقيان، و«عرفته» مع «عرفت»
        assert_eq!(k[1], vec!["مدرس", "مدرسه", "مدرسه"]);
        let k = cue_keywords(&[cue(0.0, 1.0, "عرفت عرفته")]);
        assert_eq!(k[0].iter().map(|(k, _)| k.as_str()).collect::<Vec<_>>(), vec!["عرفت", "عرفت"]);
    }

    #[test]
    fn titles_show_words_without_attached_particles() {
        assert_eq!(display_form("والصلاة", "صلاه"), "الصلاة");
        assert_eq!(display_form("وَالصَّلَاةِ", "صلاه"), "الصَّلَاةِ");
        assert_eq!(display_form("لِلصَّلَاةِ", "صلاه"), "الصَّلَاةِ");
        assert_eq!(display_form("بالوضوء", "وضوء"), "الوضوء");
        assert_eq!(display_form("وصلاة", "صلاه"), "صلاة");
        assert_eq!(display_form("وضوء", "وضوء"), "وضوء");
        assert_eq!(display_form("لله", "لله"), "لله");
        assert_eq!(display_form("والد", "والد"), "والد");
        // TA41: عطف وجر معًا قبل «ال»
        assert_eq!(display_form("وبالصلاة", "صلاه"), "الصلاة");
        assert_eq!(display_form("فللوضوء", "وضوء"), "الوضوء");
        assert_eq!(display_form("وبلال", "وبلال"), "وبلال");
        assert_eq!(keys("وبالصلاة فللوضوء وكالصيام"), vec!["صلاه", "وضوء", "صيام"]);
    }

    /// موضوعان بينهما 50 ث موسيقى بلا كلام: أوضح حدّ في الملف، وكان يضيع لأن لا جملة تبدأ قربه
    #[test]
    fn a_break_without_speech_splits_topics() {
        let mut cues = Vec::new();
        for j in 0..25 {
            let t = j as f64 * 4.0;
            cues.push(cue(t, t + 3.5, "coffee beans roast grinder espresso"));
        }
        for j in 0..25 {
            let t = 150.0 + j as f64 * 4.0;
            cues.push(cue(t, t + 3.5, "football striker referee stadium goal"));
        }
        let topics = topics_from(&cues, &SegParams::default());
        assert_eq!(topics.iter().map(|t| t.start).collect::<Vec<_>>(), vec![0.0, 150.0], "{topics:?}");
    }

    /// ترجمة متدحرجة بلا فجوات بين الجمل: الحدّ يذهب إلى الوقفة المقيسة من الصوت لا إلى أقرب جملة
    #[test]
    fn boundary_moves_to_a_measured_pause() {
        let mut cues = Vec::new();
        for j in 0..30 {
            let t = j as f64 * 4.0;
            let words = if j < 15 {
                "coffee beans roast grinder espresso"
            } else {
                "football striker referee stadium goal"
            };
            cues.push(cue(t, t + 4.0, words));
        }
        let plain = topics_from(&cues, &SegParams::default());
        assert_eq!(plain.len(), 2, "{plain:?}");
        let near = plain[1].start;
        let paused = topics_from(
            &cues,
            &SegParams {
                pauses: vec![[near + 2.9, near + 3.9]],
                ..SegParams::default()
            },
        );
        assert_eq!(paused[1].start, near + 4.0, "{paused:?}");
    }

    /// كلمة تُقال في كل مكان («chúng» في درس فيتنامي) تأتي بعد كلمات الموضوع في العنوان
    #[test]
    fn words_spread_over_the_whole_file_come_after_topic_words() {
        let mut cues = Vec::new();
        for j in 0..30 {
            let t = j as f64 * 4.0;
            let topic = if j < 15 { "keyframe easing" } else { "masking layers" };
            cues.push(cue(t, t + 4.0, &format!("chúng chúng tôi {topic}")));
        }
        let topics = topics_from(&cues, &SegParams::default());
        // كلمتا الموضوع أولًا، وكانت «chúng» (أكثر الكلمات تكرارًا) أول العنوان
        // TA42: ولا تملأ الخانة الثالثة وهي في كل قطع الملف. TA55: الكلمتان معًا دائمًا فخانة واحدة بترتيبهما
        assert_eq!(
            topics.iter().map(|t| t.title.as_str()).collect::<Vec<_>>(),
            vec!["keyframe easing", "masking layers"],
            "{topics:?}"
        );
    }

    /// TA50: ما كان مراجعةً فقط (TA15، TA17، TA18) صار باختبار
    #[test]
    fn topics_fit_the_range_and_pauses_keep_their_default() {
        let t = |s: f64, e: f64| Topic {
            start: s,
            end: e,
            title: String::new(),
            text: String::new(),
        };
        let mut topics = vec![t(0.0, 40.0), t(40.0, 95.0), t(130.0, 160.0)];
        // مدى من 10 ث، والملف 101 ث وترجمته أطول منه
        fit_topics(&mut topics, 10.0, 101.0);
        assert_eq!(topics, vec![t(10.0, 40.0), t(40.0, 95.0)]);
        let o = |m: Option<f64>| ConvertOptions {
            silence_min: m,
            ..ConvertOptions::default()
        };
        assert_eq!(min_pause(&o(Some(f64::NAN))), 0.6);
        assert_eq!(min_pause(&o(None)), 0.6);
        assert_eq!(min_pause(&o(Some(0.01))), 0.1);
        assert_eq!(min_pause(&o(Some(1.5))), 1.5);
    }

    /// TA55: كلمتان تأتيان معًا خانة واحدة؛ TA51: الموضوع لا يمتد فوق بداية التالي
    #[test]
    fn names_stay_together_and_topics_do_not_overlap() {
        let mut cues = Vec::new();
        for j in 0..30 {
            let t = j as f64 * 4.0;
            let words = if j < 15 {
                "خلافة أبو بكر الصديق ومبايعته"
            } else {
                "football striker referee stadium goal"
            };
            // آخر جملة في الموضوع الأول أطول من مكانها (ترجمة متداخلة)
            cues.push(cue(t, if j == 14 { t + 9.0 } else { t + 4.0 }, words));
        }
        let topics = topics_from(&cues, &SegParams::default());
        assert_eq!(topics.len(), 2, "{topics:?}");
        assert!(topics[0].title.split(" · ").any(|w| w == "أبو بكر"), "{}", topics[0].title);
        assert!(topics[0].end <= topics[1].start, "{topics:?}");
    }

    /// TA61: كلمتان بينهما أداة في الكلام لا تُجمعان («بتلف في إتجاه» ليست «بتلف إتجاه»)
    #[test]
    fn keywords_split_by_a_stop_word_are_not_joined() {
        assert_eq!(
            keywords_at("الدائرة بتلف في إتجاه الساعة")
                .iter()
                .map(|(i, _, _)| *i)
                .collect::<Vec<_>>(),
            vec![0, 1, 3, 4]
        );
        let title = |text: &str| {
            let cues: Vec<Cue> = (0..12).map(|j| cue(j as f64 * 4.0, j as f64 * 4.0 + 4.0, text)).collect();
            topics_from(&cues, &SegParams::default())[0].title.clone()
        };
        assert_eq!(title("keyframe easing"), "keyframe easing");
        let t = title("keyframe in the easing");
        assert!(t == "keyframe · easing" || t == "easing · keyframe", "{t}");
    }

    #[test]
    fn ranges_ignore_bad_values() {
        let o = |s: Option<f64>, e: Option<f64>| ConvertOptions {
            start: s,
            end: e,
            ..ConvertOptions::default()
        };
        assert_eq!(range_of(&o(None, None)), (0.0, f64::INFINITY));
        assert_eq!(range_of(&o(Some(10.0), Some(5.0))), (10.0, f64::INFINITY));
        assert_eq!(range_of(&o(Some(f64::NAN), Some(30.0))), (0.0, 30.0));
    }

    #[test]
    fn youtube_rolling_captions_are_deduplicated() {
        let raw = vec![
            cue(0.0, 2.0, "hello <c>world</c>"),
            cue(2.0, 2.01, "hello world"),
            cue(2.0, 4.0, "hello world\nhow are <00:00:03.000><c>you</c>"),
            cue(4.0, 6.0, "how are you\n[Music]"),
        ];
        let out = clean_cues(raw);
        let texts: Vec<&str> = out.iter().map(|c| c.text.as_str()).collect();
        assert_eq!(texts, vec!["hello world", "how are you"]);
        assert_eq!(out[1].start, 2.0);
    }

    #[test]
    fn real_repeated_lines_are_kept() {
        let raw = vec![
            cue(0.0, 2.0, "الله أكبر"),
            cue(2.0, 4.0, "الله أكبر"),
            cue(4.0, 5.0, "نعم"),
            cue(5.0, 6.0, "ما الدليل؟"),
            cue(6.0, 7.0, "نعم"),
        ];
        let texts: Vec<String> = clean_cues(raw).into_iter().map(|c| c.text).collect();
        assert_eq!(texts, vec!["الله أكبر", "الله أكبر", "نعم", "ما الدليل؟", "نعم"]);
    }

    #[test]
    fn sidecar_prefers_own_name_over_other_videos() {
        let d = std::env::temp_dir().join(format!("khama-sidecar-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        for f in [
            "Lecture.mp4",
            "Lecture.Q&A.mp4",
            "Lecture.Q&A.srt",
            "Lecture.en.srt",
            "Lecture.en.txt",
        ] {
            std::fs::write(d.join(f), "").unwrap();
        }
        let pick = |f: &str| sidecar(&d.join(f)).map(|p| p.file_name().unwrap().to_string_lossy().into_owned());
        assert_eq!(pick("Lecture.mp4").as_deref(), Some("Lecture.en.srt"), "لا ترجمة فيديو آخر");
        std::fs::write(d.join("Lecture.srt"), "").unwrap();
        assert_eq!(pick("Lecture.mp4").as_deref(), Some("Lecture.srt"), "الاسم نفسه أولًا");
        assert_eq!(pick("Lecture.Q&A.mp4").as_deref(), Some("Lecture.Q&A.srt"));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn whisper_key_keeps_saved_transcripts() {
        assert_eq!(whisper_key(), WHISPER.map_or("", |a| a.url));
    }

    /// ثلاثة مواضيع بمفردات مختلفة (دقيقة لكل واحد) ← ثلاثة مواضيع بحدود قريبة من الحقيقة
    #[test]
    fn splits_where_vocabulary_changes() {
        let subjects = [
            "coffee beans roast grinder espresso brewing",
            "football match goal striker referee stadium",
            "python code compiler function variable debugging",
        ];
        let mut cues = Vec::new();
        for (i, s) in subjects.iter().enumerate() {
            let words: Vec<&str> = s.split(' ').collect();
            for j in 0..15 {
                let t = i as f64 * 60.0 + j as f64 * 4.0;
                // وقفة أطول قبل أول جملة في كل موضوع
                let t = if j == 0 && i > 0 { t + 0.8 } else { t };
                cues.push(cue(
                    t,
                    t + 3.0,
                    &format!("{} {} {}", words[j % 6], words[(j + 1) % 6], words[(j + 3) % 6]),
                ));
            }
        }
        let topics = topics_from(&cues, &SegParams::default());
        assert_eq!(topics.len(), 3, "{topics:?}");
        assert!(
            (topics[1].start - 60.8).abs() < 0.01 && (topics[2].start - 120.8).abs() < 0.01,
            "{topics:?}"
        );
        let from = |i: usize, w: &str| topics[i].title.split(" · ").all(|k| subjects[i].contains(k)) && topics[i].title.contains(w);
        assert!(from(0, "") && from(1, "") && from(2, ""), "{topics:?}");
    }

    #[test]
    fn short_talk_is_one_topic() {
        let cues = vec![cue(0.0, 5.0, "a short intro"), cue(5.0, 20.0, "and the end")];
        let t = topics_from(&cues, &SegParams::default());
        assert_eq!(t.len(), 1);
        assert_eq!((t[0].start, t[0].end), (0.0, 20.0));
    }

    #[test]
    fn picks_the_right_site_caption() {
        let j: Value = serde_json::json!({
            "language": "ar",
            "subtitles": {"en": [], "live_chat": []},
            "automatic_captions": {"ar": [], "ar-orig": [], "en": []}
        });
        assert_eq!(pick_caption(&j, false), Some(("ar-orig".into(), true)));
        let j: Value = serde_json::json!({"language": "ar", "subtitles": {"ar-SA": []}, "automatic_captions": {"ar-orig": []}});
        assert_eq!(pick_caption(&j, false), Some(("ar-SA".into(), false)));
        let j: Value = serde_json::json!({"language": "en-US", "subtitles": {"en": []}, "automatic_captions": {"en-orig": []}});
        assert_eq!(pick_caption(&j, false), Some(("en".into(), false)));
        let j: Value = serde_json::json!({"subtitles": {}, "automatic_captions": {}});
        assert_eq!(pick_caption(&j, false), None);
        // محاضرة عربية وترجمتها الإنجليزية وحدها: ترجمة لا نص الكلام، إلا حيث لا تفريغ
        let j: Value = serde_json::json!({"language": "ar", "subtitles": {"en": []}, "automatic_captions": {}});
        assert_eq!(pick_caption(&j, false), None);
        assert_eq!(pick_caption(&j, true), Some(("en".into(), false)));
        // لغة الفيديو غير معروفة: أي يدوية
        let j: Value = serde_json::json!({"subtitles": {"fr": []}, "automatic_captions": {}});
        assert_eq!(pick_caption(&j, false), Some(("fr".into(), false)));
    }

    #[test]
    fn playlist_info_uses_its_first_video() {
        let one = serde_json::json!({"language": "ar", "subtitles": {"ar": []}, "automatic_captions": {}});
        let list = serde_json::json!({"_type": "playlist", "entries": [one.clone(), {"language": "en"}]});
        assert_eq!(video_info(list), one);
        assert_eq!(video_info(one.clone()), one);
        // قائمة فارغة: كما هي (لا ترجمة)
        let empty = serde_json::json!({"_type": "playlist", "entries": []});
        assert_eq!(pick_caption(&video_info(empty), true), None);
    }

    /// تجربة يدوية على ترجمة حقيقية: KHAMA_SRT=ملف.srt cargo test print_topics -- --ignored --nocapture
    #[test]
    #[ignore]
    fn print_topics() {
        let p = std::env::var("KHAMA_SRT").unwrap();
        let cues = read_subs(Path::new(&p));
        println!("{} cues", cues.len());
        for t in topics_from(&cues, &SegParams::default()) {
            println!("{:7.1}–{:7.1} ({:5.1}s) {} | {}", t.start, t.end, t.end - t.start, t.title, t.text);
        }
    }

    #[test]
    fn caption_gaps_become_pauses() {
        let w = |s: f64, e: f64| Word {
            w: "x".into(),
            start: s,
            end: e,
            last: false,
        };
        let words = vec![w(0.0, 1.0), w(1.0, 2.0), w(3.0, 3.5), w(3.6, 4.0)];
        assert_eq!(gaps_as_silences(&[], &words, 0.6), vec![[2.0, 3.0]]);
        let cues = vec![cue(0.0, 2.0, "a"), cue(2.2, 4.0, "b"), cue(5.0, 6.0, "c")];
        assert_eq!(gaps_as_silences(&cues, &[], 0.6), vec![[4.0, 5.0]]);
        // TA43: جملة قصيرة داخل أطول منها (متدحرجة): لا وقفة بعدها والطويلة ما زالت تُقال
        let rolling = vec![cue(0.0, 6.0, "a"), cue(1.0, 2.0, "b"), cue(3.0, 7.0, "c"), cue(8.0, 9.0, "d")];
        assert_eq!(gaps_as_silences(&rolling, &[], 0.6), vec![[7.0, 8.0]]);
        // TA44: والحدّ لا يرى فجوة قبل «c» (كانت 1 ث بعد نهاية «b»)
        assert_eq!(pause_before(&rolling, 2, &[]), 0.0);
        assert_eq!(pause_before(&rolling, 3, &[]), 1.0);
    }

    /// TA45: ما كتبه whisper على 40 ث من الضجيج (ملف noise.srt من الاختبار الحقيقي)، وكلام حقيقي يبقى
    #[test]
    fn whisper_loops_on_noise_are_dropped() {
        let noise = "Felly, mae'r bwysig yng Nghymru wedi'i gweld i'r bwysig sydd wedi'u gweld i'r bwysig sydd wedi'i \
            gweld i'r bwysig sydd wedi'i gweld i'r bwysig sydd wedi'i gweld i'r bwysig sydd wedi'i gweld i'";
        let w = |s: f64, e: f64| Word {
            w: "x".into(),
            start: s,
            end: e,
            last: false,
        };
        let (cues, words) = drop_loops((
            vec![
                cue(0.0, 30.0, noise),
                cue(
                    30.0,
                    40.0,
                    "Yn ymwneud, mae'r ddweud yn ymwneud yn ymwneud, mae'r ddweud yn ymwneud yn ymwneud.",
                ),
                cue(40.0, 44.0, "الله أكبر الله أكبر الله أكبر الله أكبر"),
                cue(50.0, 52.0, "ترجمة نانسي قنقر"),
                cue(52.0, 54.0, "Thanks for watching!"),
                cue(44.0, 50.0, "ثم نبدأ بشرح شروط الصلاة وأولها الطهارة من الحدث والنجس في البدن"),
            ],
            vec![w(1.0, 2.0), w(41.0, 42.0)],
        ));
        assert_eq!(cues.iter().map(|c| c.start).collect::<Vec<_>>(), vec![40.0, 44.0]);
        assert_eq!(words.len(), 1);
    }

    #[test]
    fn whisper_progress_lines() {
        assert_eq!(whisper_line_end("[00:01:02.000 --> 00:01:05.500]   مرحبا"), Some(65.5));
        assert_eq!(whisper_line_end("whisper_init: loading"), None);
    }

    #[test]
    fn finds_sidecar_subtitles() {
        let dir = std::env::temp_dir().join(format!("khama-topics-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let video = dir.join("حلقة 1.mp4");
        std::fs::write(&video, b"").unwrap();
        assert_eq!(sidecar(&video), None);
        std::fs::write(dir.join("حلقة 1.ar.vtt"), "WEBVTT\n\n00:01.000 --> 00:03.000\nمرحبا\n").unwrap();
        std::fs::write(dir.join("حلقة 10.srt"), "").unwrap();
        let found = sidecar(&video).unwrap();
        assert!(found.ends_with("حلقة 1.ar.vtt"));
        let cues = read_subs(&found);
        assert_eq!(cues.len(), 1);
        assert_eq!((cues[0].start, cues[0].text.as_str()), (1.0, "مرحبا"));
        // TA47: ترجمة باسم مفكوك (NFD كما يكتبه macOS) لفيديو باسم مركّب
        let v2 = dir.join("درس أول café.mp4");
        std::fs::write(&v2, b"").unwrap();
        std::fs::write(dir.join("درس ا\u{0654}ول cafe\u{0301}.srt"), "").unwrap();
        assert!(sidecar(&v2).is_some_and(|p| p.to_string_lossy().contains("cafe\u{0301}")));
        assert_eq!(name_key("إ ا\u{0655} Ä"), "إ إ a");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn cached_speech_round_trips() {
        let cues = vec![cue(1.0, 2.5, "بسم الله"), cue(3.0, 4.0, "a, \"b\"")];
        let words = vec![
            Word {
                w: "بسم".into(),
                start: 1.0,
                end: 1.4,
                last: false,
            },
            Word {
                w: "الله".into(),
                start: 1.5,
                end: 2.5,
                last: true,
            },
        ];
        let json = serde_json::to_string(&SpeechRows::new(&cues, &words)).unwrap();
        let (c2, w2) = serde_json::from_str::<SpeechRows>(&json).unwrap().into_parts();
        assert_eq!((c2, w2), (cues, words));
        // مدى آخر أو عتبة أخرى = مفتاح آخر
        let a = ConvertOptions::default();
        let b = ConvertOptions {
            start: Some(10.0),
            ..ConvertOptions::default()
        };
        let d = ConvertOptions {
            silence_db: Some(-35.0),
            ..ConvertOptions::default()
        };
        assert_ne!(speech_params(&a), speech_params(&b));
        assert_eq!(speech_params(&a), speech_params(&d));
        assert_ne!(silence_params(&a), silence_params(&d));
        assert_eq!(span_key(&b), "10000-0");
    }

    /// على ملف حقيقي: whisper كما يشغّله التحليل، ثم القراءة من الذاكرة. يقيس ما يوفّره التحليل الثاني.
    /// `KHAMA_CACHE_INPUT=<ملف> cargo test --lib real_analysis_cache -- --ignored --nocapture`
    /// لغة whisper من نوافذ في أنحاء الملف، بما طبعه whisper-cli b5907 حقًا
    #[test]
    fn whisper_language_comes_from_windows_across_the_file() {
        assert!(lang_windows(40.0).is_empty());
        assert_eq!(lang_windows(88.0), vec![58.0]);
        assert_eq!(lang_windows(600.0), vec![105.0, 285.0, 465.0]);
        assert!(lang_windows(f64::NAN).is_empty());
        let err = "whisper_init_state: compute buffer (decode) =   97.20 MB\n\
                   whisper_full_with_state: auto-detected language: cy (p = 0.668140)\n";
        assert_eq!(detected_language(err), Some(("cy".into(), 0.66814)));
        assert_eq!(detected_language("whisper_full_with_state: failed"), None);
        let v = |c: &str, p: f64| (c.to_string(), p);
        // ضجيج في النافذة الأولى، كلام عربي في الباقي
        assert_eq!(vote_language(&[v("cy", 0.67), v("ar", 0.93), v("ar", 0.41)]).as_deref(), Some("ar"));
        assert_eq!(vote_language(&[v("cy", 0.99), v("ar", 0.45)]).as_deref(), Some("cy"));
        assert_eq!(vote_language(&[]), None);
    }

    /// whisper على ملف حقيقي بمقدمة ضجيج أو موسيقى: نوافذ اللغة كما في `detect_language` ثم التفريغ بها.
    /// KHAMA_LANG_INPUT = ملف صوت 16 kHz أحادي
    #[test]
    #[ignore]
    fn real_whisper_language() {
        use std::process::Command;
        let wav = PathBuf::from(std::env::var("KHAMA_LANG_INPUT").expect("KHAMA_LANG_INPUT"));
        let ai = PathBuf::from(std::env::var("LOCALAPPDATA").unwrap()).join("com.jake750.khama/ai");
        let (cli, model) = (ai.join("whisper/whisper-cli.exe"), ai.join(MODEL_NAME));
        let bin = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("binaries/ffmpeg/bin");
        let dur: f64 = String::from_utf8(
            Command::new(bin.join("ffprobe"))
                .args(["-v", "error", "-show_entries", "format=duration", "-of", "csv=p=0"])
                .arg(&wav)
                .output()
                .unwrap()
                .stdout,
        )
        .unwrap()
        .trim()
        .parse()
        .unwrap();
        let dir = std::env::temp_dir().join(format!("khama-lang-real-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut votes = Vec::new();
        let t0 = Instant::now();
        for (i, at) in lang_windows(dur).into_iter().enumerate() {
            let part = dir.join(format!("lang{i}.wav"));
            let ok = Command::new(bin.join("ffmpeg"))
                .args(["-hide_banner", "-nostdin", "-y", "-v", "error", "-ss", &format!("{at:.3}"), "-t"])
                .arg(format!("{LANG_WINDOW}"))
                .arg("-i")
                .arg(&wav)
                .args(["-c", "copy"])
                .arg(&part)
                .status()
                .unwrap();
            assert!(ok.success());
            let out = Command::new(&cli)
                .current_dir(cli.parent().unwrap())
                .arg("-m")
                .arg(&model)
                .arg("-f")
                .arg(&part)
                .args(["-l", "auto", "-dl", "-t", "8"])
                .output()
                .unwrap();
            votes.extend(detected_language(&String::from_utf8_lossy(&out.stderr)));
        }
        let detect_ms = t0.elapsed().as_millis();
        let lang = vote_language(&votes).unwrap_or_else(|| "auto".into());
        let base = dir.join("speech");
        let out = Command::new(&cli)
            .current_dir(cli.parent().unwrap())
            .arg("-m")
            .arg(&model)
            .arg("-f")
            .arg(&wav)
            .args(["-l", &lang, "-t", "8", "-osrt", "-of"])
            .arg(&base)
            .output()
            .unwrap();
        assert!(out.status.success());
        let cues = read_subs(&base.with_extension("srt"));
        println!(
            "\n{}",
            serde_json::json!({
                "file": wav.file_name().unwrap().to_string_lossy(), "duration": dur,
                "votes": votes, "lang": lang, "detect_ms": detect_ms,
                "lines": cues.iter().take(6).map(|c| format!("{:.1}-{:.1} {}", c.start, c.end, c.text)).collect::<Vec<_>>(),
            })
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    #[ignore]
    fn real_analysis_cache() {
        use std::process::Command;
        let input = PathBuf::from(std::env::var("KHAMA_CACHE_INPUT").expect("KHAMA_CACHE_INPUT"));
        let ai = PathBuf::from(std::env::var("LOCALAPPDATA").unwrap()).join("com.jake750.khama/ai");
        let (cli, model) = (ai.join("whisper/whisper-cli.exe"), ai.join(MODEL_NAME));
        let ffmpeg = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("binaries/ffmpeg/bin/ffmpeg");
        let dir = std::env::temp_dir().join(format!("khama-cache-real-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let wav = dir.join("speech.wav");
        let t0 = Instant::now();
        let ok = Command::new(&ffmpeg)
            .args(["-hide_banner", "-nostdin", "-y", "-v", "error", "-i"])
            .arg(&input)
            .args(["-map", "0:a:0", "-vn", "-ac", "1", "-ar", "16000", "-c:a", "pcm_s16le"])
            .arg(&wav)
            .status()
            .unwrap();
        assert!(ok.success());
        let threads = std::thread::available_parallelism().map_or(4, |n| n.get()).clamp(2, 8);
        let base = dir.join("speech");
        let out = Command::new(&cli)
            .current_dir(cli.parent().unwrap())
            .arg("-m")
            .arg(&model)
            .arg("-f")
            .arg(&wav)
            .args(["-l", "auto", "-t", &threads.to_string(), "-osrt", "-of"])
            .arg(&base)
            .args(["-nfa", "-dtw", "small", "-ojf"])
            .output()
            .unwrap();
        assert!(out.status.success());
        let cues = read_subs(&base.with_extension("srt"));
        let words = words::parse_whisper_json(&std::fs::read_to_string(base.with_extension("json")).unwrap(), 0.0);
        let whisper_ms = t0.elapsed().as_millis();
        // الحفظ ثم التحليل الثاني: البصمة والقراءة فقط
        let cache = crate::analysis_cache::Cache::new(dir.join("analysis"));
        let o = ConvertOptions::default();
        let fp = crate::analysis_cache::fingerprint(&input).unwrap();
        cache.put("speech", &fp, &speech_params(&o), &SpeechRows::new(&cues, &words));
        let t1 = Instant::now();
        let fp2 = crate::analysis_cache::fingerprint(&input).unwrap();
        let (c2, w2) = cache.get::<SpeechRows>("speech", &fp2, &speech_params(&o)).unwrap().into_parts();
        let hit_ms = t1.elapsed().as_secs_f64() * 1000.0;
        // النصوص كما هي، والأوقات إلى جزء من مليار من الثانية (قراءة JSON قد تختلف في آخر رقم)
        assert_eq!(
            c2.iter().map(|c| &c.text).collect::<Vec<_>>(),
            cues.iter().map(|c| &c.text).collect::<Vec<_>>()
        );
        assert_eq!(
            w2.iter().map(|w| (&w.w, w.last)).collect::<Vec<_>>(),
            words.iter().map(|w| (&w.w, w.last)).collect::<Vec<_>>()
        );
        let drift = c2
            .iter()
            .zip(&cues)
            .flat_map(|(a, b)| [a.start - b.start, a.end - b.end])
            .chain(w2.iter().zip(&words).flat_map(|(a, b)| [a.start - b.start, a.end - b.end]))
            .fold(0.0f64, |m, d| m.max(d.abs()));
        assert!(drift < 1e-9, "drift {drift}");
        let entry = std::fs::read_dir(dir.join("analysis"))
            .unwrap()
            .next()
            .unwrap()
            .unwrap()
            .metadata()
            .unwrap()
            .len();
        println!(
            "\n{}",
            serde_json::json!({
                "file": input.file_name().unwrap().to_string_lossy(),
                "file_bytes": std::fs::metadata(&input).unwrap().len(),
                "cues": cues.len(), "words": words.len(),
                "first_run_ms": whisper_ms, "cache_hit_ms": hit_ms, "entry_bytes": entry,
                "first_line": cues.first().map(|c| c.text.clone()),
            })
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
