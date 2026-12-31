//! حفظ ملفات الإعدادات والسجل بأمان:
//! - الكتابة الذرّية: نكتب إلى ملف مؤقت ثم نعيد تسميته، فانقطاع الكهرباء أو إغلاق التطبيق
//!   أثناء الحفظ لا يترك ملفًا نصف مكتوب.
//! - الملف التالف لا يُستبدل بصمت: نحتفظ بنسخة منه (.corrupt) قبل الرجوع للقيم الافتراضية.

use std::{
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
};

use serde::de::DeserializeOwned;

/// يكتب `data` إلى `path` كاملًا أو لا يكتب شيئًا.
pub fn write_atomic(path: &Path, data: &[u8]) -> io::Result<()> {
    write_atomic_opts(path, data, false)
}

/// مثل write_atomic لكن الملف يقرؤه صاحبه فقط (T-32: الكوكيز). على Unix/Android صلاحيات 600؛
/// على Windows مجلد إعدادات التطبيق (AppData) خاص بالمستخدم أصلًا.
pub fn write_atomic_private(path: &Path, data: &[u8]) -> io::Result<()> {
    write_atomic_opts(path, data, true)
}

fn write_atomic_opts(path: &Path, data: &[u8], private: bool) -> io::Result<()> {
    keep_unread(path)?;
    // اسم مؤقت لكل كتابة: كاتبان للملف نفسه (تحليلان للملف نفسه يحفظان مدخل الذاكرة نفسه) كانا يكتبان
    // «.tmp» واحدًا، فيفتحه الثاني ويقطعه والأول يكتب أو ينقله، فتفشل إحدى الكتابتين أو يُنقل نصف ملف.
    // الامتداد يبقى «tmp» فتحذف ذاكرة التحليل بقايا كتابة لم تكتمل كما كانت
    static WRITES: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let n = WRITES.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let tmp = sibling(path, &format!("{}-{n}.tmp", std::process::id()));
    {
        let mut opts = fs::OpenOptions::new();
        opts.write(true).create(true).truncate(true);
        #[cfg(unix)]
        if private {
            use std::os::unix::fs::OpenOptionsExt;
            opts.mode(0o600);
        }
        #[cfg(not(unix))]
        let _ = private;
        let mut f = opts.open(&tmp)?;
        f.write_all(data)?;
        f.sync_all()?;
    }
    // على Windows وUnix تستبدل rename الملف الموجود في خطوة واحدة
    fs::rename(&tmp, path).inspect_err(|_| {
        let _ = fs::remove_file(&tmp);
    })
}

/// نتيجة قراءة ملف JSON
#[derive(Debug, PartialEq)]
pub enum Loaded<T> {
    /// الملف غير موجود (أول تشغيل)
    Missing,
    Ok(T),
    /// الملف موجود لكنه تالف؛ نُقل إلى المسار المرفق
    Corrupt(PathBuf),
}

/// يقرأ JSON من `path`. إن كان تالفًا يُنقل جانبًا حتى لا يمحوه الحفظ التالي.
pub fn read_json<T: DeserializeOwned>(path: &Path) -> Loaded<T> {
    let text = match read_retrying(path) {
        Ok(t) => t,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Loaded::Missing,
        Err(_) => return quarantine(path),
    };
    match serde_json::from_str(&text) {
        Ok(v) => Loaded::Ok(v),
        Err(_) => quarantine(path),
    }
}

/// كـ read_json لملف يُحفظ مشفّرًا (vault). نسخة نصّية من إصدار سابق تُقرأ كما هي.
/// ملف لا يُفتح على هذا الحساب يُنقل جانبًا كالتالف
pub fn read_private_json<T: DeserializeOwned>(path: &Path) -> Loaded<T> {
    let raw = match retrying(|| fs::read(path)) {
        Ok(r) => r,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Loaded::Missing,
        Err(_) => return quarantine(path),
    };
    match crate::vault::open(&raw).and_then(|t| serde_json::from_slice(&t).ok()) {
        Some(v) => Loaded::Ok(v),
        None => quarantine(path),
    }
}

/// يكتب مشفّرًا. إن رفض النظام التشفير لا يُكتب مكشوفًا، بل تفشل الكتابة
pub fn write_private_json<T: serde::Serialize>(path: &Path, value: &T) -> io::Result<()> {
    let json = serde_json::to_vec(value)?;
    let sealed = crate::vault::seal(&json).ok_or_else(|| io::Error::other("the system refused to encrypt"))?;
    write_atomic_private(path, &sealed)
}

/// ملف كتبه إصدار سابق نصًّا؟
pub fn is_unprotected(path: &Path) -> bool {
    crate::vault::ENCRYPTS && fs::read(path).is_ok_and(|raw| !crate::vault::is_sealed(&raw))
}

/// قفل مؤقت (مضاد فيروسات أو مزامنة سحابية تفتح الملف على Windows) ليس تلفًا (RD15):
/// نعيد المحاولة قليلًا قبل أن نعدّه تالفًا وننقله جانبًا. نص غير UTF-8 تالف فورًا.
fn read_retrying(path: &Path) -> io::Result<String> {
    retrying(|| fs::read_to_string(path))
}

fn retrying<T>(read: impl Fn() -> io::Result<T>) -> io::Result<T> {
    let mut last = None;
    for wait in [0u64, 50, 150, 400] {
        if wait > 0 {
            std::thread::sleep(std::time::Duration::from_millis(wait));
        }
        match read() {
            Ok(t) => return Ok(t),
            Err(e) if matches!(e.kind(), io::ErrorKind::NotFound | io::ErrorKind::InvalidData) => return Err(e),
            Err(e) => last = Some(e),
        }
    }
    Err(last.unwrap_or_else(|| io::Error::other("read failed")))
}

impl<T: Default> Loaded<T> {
    /// القيمة أو الافتراضي، مع تسجيل التلف في سجل الأخطاء
    pub fn or_default_logged(self, what: &str) -> T {
        match self {
            Loaded::Ok(v) => v,
            Loaded::Missing => T::default(),
            Loaded::Corrupt(backup) => {
                log::error!("khama: {what} تالف، حُفظت نسخة في {}", backup.display());
                T::default()
            }
        }
    }
}

/// ملفات لم تُقرأ ولم تُنقل جانبًا (مقفلة عند البدء، RD15): أول حفظ فوقها ينقلها أولًا إلى «.unread»،
/// وإلا استُبدل سجلّ كامل بعنصر واحد بلا نسخة
static UNREAD: std::sync::Mutex<Vec<PathBuf>> = std::sync::Mutex::new(Vec::new());

fn quarantine<T>(path: &Path) -> Loaded<T> {
    let backup = free_sibling(path, "corrupt");
    if fs::rename(path, &backup).is_err() && path.exists() {
        UNREAD.lock().unwrap_or_else(|e| e.into_inner()).push(path.to_path_buf());
    }
    Loaded::Corrupt(backup)
}

fn keep_unread(path: &Path) -> io::Result<()> {
    let mut unread = UNREAD.lock().unwrap_or_else(|e| e.into_inner());
    let Some(i) = unread.iter().position(|p| p == path) else {
        return Ok(());
    };
    if path.exists() {
        fs::rename(path, free_sibling(path, "unread"))?;
    }
    unread.remove(i);
    Ok(())
}

/// «.corrupt»، أو «.corrupt-2»… إن وُجد: تلف ثانٍ لا يمحو نسخة الأول
fn free_sibling(path: &Path, ext: &str) -> PathBuf {
    (2..100)
        .map(|n| sibling(path, &format!("{ext}-{n}")))
        .fold(sibling(path, ext), |found, next| if found.exists() { next } else { found })
}

fn sibling(path: &Path, ext: &str) -> PathBuf {
    let mut name = path.file_name().unwrap_or_default().to_os_string();
    name.push(".");
    name.push(ext);
    path.with_file_name(name)
}

/// يحذف الملفات التي بجانب `path` باسمه وبعده لاحقة (‎.tmp‎، ‎.corrupt‎، ‎.unread‎…) ويقبلها `which`. الملف نفسه يبقى
pub fn remove_leftovers(path: &Path, which: impl Fn(&str) -> bool) {
    let (Some(dir), Some(name)) = (path.parent(), path.file_name().and_then(|n| n.to_str())) else {
        return;
    };
    let prefix = format!("{name}.");
    for e in fs::read_dir(dir).into_iter().flatten().flatten() {
        let n = e.file_name().to_string_lossy().into_owned();
        if n.starts_with(&prefix) && which(&n) {
            let _ = fs::remove_file(e.path());
        }
    }
}

/// يحذف الملف وكل نسخه الجانبية. ملف غير موجود ليس خطأً
pub fn remove_with_leftovers(path: &Path) -> io::Result<()> {
    remove_leftovers(path, |_| true);
    match fs::remove_file(path) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("khama-persist-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn write_atomic_replaces_existing_and_leaves_no_tmp() {
        let d = temp_dir("write");
        let p = d.join("settings.json");
        fs::write(&p, "old").unwrap();
        write_atomic(&p, b"new").unwrap();
        assert_eq!(fs::read_to_string(&p).unwrap(), "new");
        assert_eq!(fs::read_dir(&d).unwrap().count(), 1, "لا ملف مؤقت باقٍ");
    }

    /// كاتبان للمدخل نفسه في الوقت نفسه: كل كتابة تنجح والملف كامل من إحداها (كان «.tmp» واحدًا لهما)
    #[test]
    fn concurrent_writers_of_one_file_do_not_share_a_temp_file() {
        let d = temp_dir("race");
        let p = d.join("speech-1.json");
        let bodies: Vec<Vec<u8>> = (0..6u8).map(|i| vec![b'a' + i; 200_000]).collect();
        let fails: usize = std::thread::scope(|s| {
            let hs: Vec<_> = bodies
                .iter()
                .map(|b| {
                    let p = &p;
                    s.spawn(move || (0..20).filter(|_| write_atomic(p, b).is_err()).count())
                })
                .collect();
            hs.into_iter().map(|h| h.join().unwrap()).sum()
        });
        let got = fs::read(&p).unwrap();
        assert!(bodies.contains(&got), "ملف من كتابة واحدة كاملة");
        // على Windows قد يرفض النظام نقلًا فوق ملف يُستبدل في اللحظة نفسها؛ الملف يبقى سليمًا ولا بقايا
        assert!(fails < 120, "{fails}");
        assert_eq!(fs::read_dir(&d).unwrap().count(), 1, "لا ملف مؤقت باقٍ");
    }

    #[cfg(unix)]
    #[test]
    fn private_file_is_owner_only() {
        use std::os::unix::fs::PermissionsExt;
        let d = temp_dir("private");
        let p = d.join("cookies.txt");
        write_atomic_private(&p, b"x").unwrap();
        assert_eq!(fs::metadata(&p).unwrap().permissions().mode() & 0o777, 0o600);
    }

    #[test]
    fn read_json_missing_ok_and_corrupt() {
        let d = temp_dir("read");
        let p = d.join("h.json");
        assert_eq!(read_json::<Vec<u32>>(&p), Loaded::Missing);

        fs::write(&p, "[1,2]").unwrap();
        assert_eq!(read_json::<Vec<u32>>(&p), Loaded::Ok(vec![1, 2]));

        fs::write(&p, "[1,2").unwrap();
        let backup = d.join("h.json.corrupt");
        assert_eq!(read_json::<Vec<u32>>(&p), Loaded::Corrupt(backup.clone()));
        assert!(!p.exists(), "التالف نُقل جانبًا");
        assert_eq!(fs::read_to_string(backup).unwrap(), "[1,2");

        fs::write(&p, "{").unwrap();
        assert_eq!(
            read_json::<Vec<u32>>(&p),
            Loaded::Corrupt(d.join("h.json.corrupt-2")),
            "لا يمحو نسخة التلف الأول"
        );
        assert_eq!(fs::read_to_string(d.join("h.json.corrupt")).unwrap(), "[1,2");
    }

    #[test]
    fn unread_file_is_kept_before_first_save() {
        let d = temp_dir("unread");
        let p = d.join("s.json");
        fs::write(&p, "[1,2,3]").unwrap();
        UNREAD.lock().unwrap().push(p.clone());
        write_atomic(&p, b"[9]").unwrap();
        assert_eq!(fs::read_to_string(&p).unwrap(), "[9]");
        assert_eq!(fs::read_to_string(d.join("s.json.unread")).unwrap(), "[1,2,3]", "ما لم يُقرأ لا يُمحى");
        write_atomic(&p, b"[10]").unwrap();
        assert!(!d.join("s.json.unread-2").exists(), "مرة واحدة فقط");
    }
}
