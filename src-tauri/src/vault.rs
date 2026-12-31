//! تشفير ملف صغير على القرص بحماية النظام نفسه.
//! Windows: ‏DPAPI بمفتاح حساب المستخدم، فلا يُفتح الملف من حساب آخر ولا بعد نسخه إلى جهاز آخر.
//! بقية الأنظمة: النص كما هو (الملف بصلاحيات صاحبه وحده، ومجلد التطبيق على أندرويد معزول أصلًا).

/// أول الملف المشفّر. ملف بدونه نص عادي كتبه إصدار سابق
const MAGIC: &[u8] = b"KHAMA-DPAPI-1\n";

/// هل يشفّر هذا النظام ما نحفظه؟ (تقوله صفحة الكوكيز للمستخدم)
pub const ENCRYPTS: bool = cfg!(windows);

pub fn is_sealed(raw: &[u8]) -> bool {
    raw.starts_with(MAGIC)
}

/// ما يُكتب على القرص. None = رفض النظام التشفير
pub fn seal(text: &[u8]) -> Option<Vec<u8>> {
    #[cfg(windows)]
    {
        let blob = dpapi(text, true)?;
        Some([MAGIC, &blob].concat())
    }
    #[cfg(not(windows))]
    Some(text.to_vec())
}

/// النص من محتوى الملف. None = مشفّر ولا يُفتح هنا (حساب آخر، أو جهاز آخر، أو ملف تالف)
pub fn open(raw: &[u8]) -> Option<Vec<u8>> {
    let Some(blob) = raw.strip_prefix(MAGIC) else {
        return Some(raw.to_vec());
    };
    #[cfg(windows)]
    return dpapi(blob, false);
    #[cfg(not(windows))]
    {
        let _ = blob;
        None
    }
}

#[cfg(windows)]
fn dpapi(data: &[u8], protect: bool) -> Option<Vec<u8>> {
    use windows_sys::Win32::{
        Foundation::LocalFree,
        Security::Cryptography::{CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN, CryptProtectData, CryptUnprotectData},
    };
    let input = CRYPT_INTEGER_BLOB {
        cbData: data.len().try_into().ok()?,
        pbData: data.as_ptr().cast_mut(),
    };
    let mut out = CRYPT_INTEGER_BLOB {
        cbData: 0,
        pbData: std::ptr::null_mut(),
    };
    // SAFETY: input يشير إلى data الحيّ طوال الاستدعاء ولا تكتب فيه الدالتان، وout بنية مهيّأة تملؤها الدالة،
    // وبقية المؤشرات اختيارية (null)
    let ok = unsafe {
        if protect {
            CryptProtectData(
                &input,
                std::ptr::null(),
                std::ptr::null(),
                std::ptr::null(),
                std::ptr::null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut out,
            )
        } else {
            CryptUnprotectData(
                &input,
                std::ptr::null_mut(),
                std::ptr::null(),
                std::ptr::null(),
                std::ptr::null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut out,
            )
        }
    };
    if ok == 0 || out.pbData.is_null() {
        return None;
    }
    // SAFETY: بعد النجاح يشير out إلى cbData بايتًا خصّصها النظام، ننسخها ثم نحررها مرة واحدة كما يطلب DPAPI
    unsafe {
        let bytes = std::slice::from_raw_parts(out.pbData, out.cbData as usize).to_vec();
        LocalFree(out.pbData.cast());
        Some(bytes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_sealed_opens_again() {
        let text = ".youtube.com\tTRUE\t/\tTRUE\t0\tSID\tsecret-value";
        let raw = seal(text.as_bytes()).unwrap();
        assert_eq!(is_sealed(&raw), ENCRYPTS);
        if ENCRYPTS {
            assert!(!String::from_utf8_lossy(&raw).contains("secret-value"), "القيمة لا تظهر على القرص");
        }
        assert_eq!(open(&raw).as_deref(), Some(text.as_bytes()));
    }

    #[test]
    fn older_plain_files_still_open_and_damaged_ones_do_not() {
        assert_eq!(
            open(b"# Netscape HTTP Cookie File\n").as_deref(),
            Some(&b"# Netscape HTTP Cookie File\n"[..])
        );
        assert_eq!(open(&[MAGIC, b"not a real blob"].concat()), None);
    }
}
