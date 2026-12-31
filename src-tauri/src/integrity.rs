//! بصمة الأدوات على جهاز المستخدم: لا يُشغَّل yt-dlp أو FFmpeg أو Deno إن تغيّر ملفه بعد التثبيت.
//!
//! - المضمّنة: بصماتها مكتوبة داخل التطبيق وقت البناء (build.rs)، وتُفحص مرة في كل تشغيل.
//! - نسخة yt-dlp التي تتحدّث: بصمتها تُكتب بعد كل نسخ أو تحديث موثوق، مشفّرة بحساب المستخدم (vault.rs).
//!
//! يكشف هذا ملفًا تالفًا أو أداة بدّلها فيروس عام. لا يوقف برنامجًا كُتب لخامة بالذات ويعمل بصلاحيات المستخدم:
//! يستطيع تعديل خامة نفسها. هذا الحد مكتوب في docs/SECURITY.md.

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::Mutex,
    time::SystemTime,
};

use crate::{
    errors::{AppError, LockExt},
    vault,
};

/// (اسم الملف، بصمته) لكل أداة مضمّنة. فارغة على غير Windows
static BUNDLED: &[(&str, &str)] = include!(concat!(env!("OUT_DIR"), "/tool_hashes.rs"));

/// هل لهذا النظام بصمات أدوات؟
pub fn knows_tools() -> bool {
    !BUNDLED.is_empty()
}

/// بصمة الملف، محسوبة مرة ما دام حجمه وتاريخه كما هما في هذه الجلسة
pub fn hash(path: &Path) -> std::io::Result<String> {
    type Known = HashMap<PathBuf, (u64, SystemTime, String)>;
    static KNOWN: Mutex<Option<Known>> = Mutex::new(None);
    let meta = std::fs::metadata(path)?;
    let (len, at) = (meta.len(), meta.modified()?);
    if let Some((l, a, h)) = KNOWN.lock_ok().get_or_insert_default().get(path)
        && (*l, *a) == (len, at)
    {
        return Ok(h.clone());
    }
    let h = crate::separate::sha256_file(path)?;
    KNOWN
        .lock_ok()
        .get_or_insert_default()
        .insert(path.to_path_buf(), (len, at, h.clone()));
    Ok(h)
}

/// يفحص الأدوات المضمّنة معًا (كل ملف في خيط). الخطأ يسمّي أول ملف تغيّر
pub fn check_bundled(files: &[PathBuf]) -> Result<(), AppError> {
    check(files, BUNDLED)
}

fn check(files: &[PathBuf], known: &[(&str, &str)]) -> Result<(), AppError> {
    let bad = std::thread::scope(|s| {
        let jobs: Vec<_> = files
            .iter()
            .filter_map(|f| {
                let name = f.file_name()?.to_str()?;
                let want = known.iter().find(|(n, _)| n.eq_ignore_ascii_case(name))?.1;
                Some(s.spawn(move || (hash(f).ok().as_deref() != Some(want)).then_some(f)))
            })
            .collect();
        jobs.into_iter().filter_map(|j| j.join().ok().flatten()).next()
    });
    match bad {
        None => Ok(()),
        Some(f) => {
            log::error!("integrity: {} does not match the file this version shipped with", f.display());
            let name = f.file_name().unwrap_or_default().to_string_lossy().into_owned();
            Err(AppError::with_param("toolChanged", name, f.display().to_string()))
        }
    }
}

/// كل ملف في مجلد FFmpeg له بصمة (المكتبات أيضًا: تبديل DLL يكفي لتشغيل كود داخل ffmpeg)
pub fn bundled_in(dir: &Path) -> Vec<PathBuf> {
    BUNDLED
        .iter()
        .filter(|(n, _)| !n.starts_with("khama-"))
        .map(|(n, _)| dir.join(n))
        .collect()
}

fn record_file(tool: &Path) -> PathBuf {
    tool.with_file_name("yt-dlp.sha256")
}

/// يكتب بصمة نسخة yt-dlp المدارة بعد نسخها من التطبيق أو تنزيلها بتوقيعها
pub fn record(tool: &Path, sha256: &str) -> Result<(), AppError> {
    let sealed = vault::seal(sha256.as_bytes()).ok_or_else(|| AppError::with_detail("io", "DPAPI refused"))?;
    Ok(crate::persist::write_atomic_private(&record_file(tool), &sealed)?)
}

/// هل نسخة yt-dlp المدارة هي التي كتبنا بصمتها؟ بلا سجل = لا
pub fn is_recorded(tool: &Path) -> bool {
    let Ok(raw) = std::fs::read(record_file(tool)) else {
        return false;
    };
    // نص غير مشفّر على Windows لم نكتبه نحن
    if vault::ENCRYPTS && !vault::is_sealed(&raw) {
        return false;
    }
    let Some(want) = vault::open(&raw) else { return false };
    let ok = hash(tool).is_ok_and(|h| h.as_bytes() == want);
    if !ok {
        log::error!("integrity: yt-dlp changed since Khama installed it; the bundled copy will be used");
    }
    ok
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("khama-integrity-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn a_changed_tool_is_refused() {
        let d = dir("bundled");
        let tool = d.join("ffmpeg.exe");
        std::fs::write(&tool, "abc").unwrap();
        let known = [("ffmpeg.exe", "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad")];
        assert!(check(std::slice::from_ref(&tool), &known).is_ok());
        std::fs::write(&tool, "abcd").unwrap();
        let e = check(std::slice::from_ref(&tool), &known).unwrap_err();
        assert_eq!((e.code, e.param.as_deref()), ("toolChanged", Some("ffmpeg.exe")));
        // أداة محذوفة ليست سليمة
        std::fs::remove_file(&tool).unwrap();
        assert!(check(&[tool], &known).is_err());
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn the_updated_ytdlp_needs_our_record() {
        let d = dir("managed");
        let tool = d.join("yt-dlp.exe");
        std::fs::write(&tool, "new version").unwrap();
        assert!(!is_recorded(&tool), "بلا سجل");
        record(&tool, &hash(&tool).unwrap()).unwrap();
        assert!(is_recorded(&tool));
        std::fs::write(&tool, "replaced by a virus").unwrap();
        assert!(!is_recorded(&tool));
        // المهاجم يكتب بصمة ملفه بنفسه: على Windows لا تُقبل لأنها غير مشفّرة بحساب المستخدم
        if vault::ENCRYPTS {
            std::fs::write(record_file(&tool), hash(&tool).unwrap()).unwrap();
            assert!(!is_recorded(&tool));
        }
        let _ = std::fs::remove_dir_all(d);
    }

    /// كلفة الحماية على هذا الجهاز (docs/PERFORMANCE.md). وسيط خمس مرات، والأدوات من مجلد البناء:
    /// ‎cargo test --release --lib -- --ignored --nocapture protection_cost
    #[test]
    #[ignore = "قياس"]
    fn protection_cost() {
        let median = |name: &str, f: &dyn Fn()| {
            let mut ms: Vec<f64> = (0..5)
                .map(|_| {
                    let at = std::time::Instant::now();
                    f();
                    at.elapsed().as_secs_f64() * 1000.0
                })
                .collect();
            ms.sort_by(f64::total_cmp);
            println!("{name:<40} {:>9.2} ms  ({:.2} to {:.2})", ms[2], ms[0], ms[4]);
        };
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("binaries");
        let mut tools: Vec<PathBuf> = BUNDLED
            .iter()
            .filter(|(n, _)| !n.starts_with("khama-"))
            .map(|(n, _)| root.join("ffmpeg/bin").join(n))
            .collect();
        for t in ["khama-yt-dlp", "khama-deno"] {
            tools.push(root.join(format!("{t}-x86_64-pc-windows-msvc.exe")));
        }
        let mb: u64 = tools.iter().map(|t| std::fs::metadata(t).unwrap().len()).sum();
        println!("{} files, {:.0} MB", tools.len(), mb as f64 / 1e6);
        median("SHA-256 of all tools, in parallel", &|| {
            std::thread::scope(|s| {
                for t in &tools {
                    s.spawn(|| crate::separate::sha256_file(t).unwrap());
                }
            })
        });
        // سجلّ ممتلئ: ألف تنزيل
        let row = r#"{"id":"1767139200000","title":"عنوان فيديو طويل نسبيًا A fairly long video title","url":"https://www.youtube.com/watch?v=aqz-KE-bpKQ","path":"C:\\Users\\someone\\Downloads\\Khama\\video.mp4","at":1767139200000}"#;
        let history = format!("[{}]", vec![row; 1000].join(","));
        println!("history of 1000 entries: {} KB", history.len() / 1024);
        let sealed = vault::seal(history.as_bytes()).unwrap();
        median("history: encrypt", &|| drop(vault::seal(history.as_bytes()).unwrap()));
        median("history: decrypt", &|| drop(vault::open(&sealed).unwrap()));
        let backup = crate::backup::seal("{}", "long password").unwrap();
        median("backup: encrypt with a password", &|| {
            crate::backup::seal("{}", "long password").unwrap();
        });
        median("backup: decrypt with a password", &|| {
            crate::backup::open(&backup, "long password").unwrap();
        });
        median("yt-dlp signature check", &|| {
            let sums = include_bytes!("fixtures/ytdlp-2026.12.12-SHA2-256SUMS");
            assert!(crate::ytdlp_update::is_signed(
                sums,
                include_bytes!("fixtures/ytdlp-2026.12.12-SHA2-256SUMS.sig")
            ));
        });
        let f = std::env::temp_dir().join(format!("khama-cost-{}", std::process::id()));
        std::fs::write(&f, vec![0u8; 4096]).unwrap();
        median("file type check", &|| assert!(!crate::guard::is_program(&f)));
        let _ = std::fs::remove_file(f);
    }
}
