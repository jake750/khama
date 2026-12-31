//! تحديث yt-dlp بتحقق كامل قبل تشغيل أي بايت من الملف الجديد.
//!
//! `yt-dlp -U` يقارن الملف ببصمة منشورة في الإصدار نفسه: من يستطيع تبديل الملف (حساب مخترق على GitHub) يبدّل
//! بصمته معه. هنا نتحقق أولًا أن قائمة البصمات موقّعة بمفتاح فريق yt-dlp المكتوب في هذا الملف، ثم نقارن الملف بها،
//! ثم نتأكد أن رقم الإصدار داخله هو المعلن (فلا يُقدَّم إصدار قديم موقّع على أنه الأحدث).

use crate::errors::AppError;

/// مفتاح توقيع yt-dlp (RSA 4096)، بصمته AC0C BBE6 848D 6A87 3464 AF4E 57CF 6593 3B5A 7581:
/// https://github.com/yt-dlp/yt-dlp/blob/master/public.key
const KEY_N: &str = "f4ac5f738c63c0b74b6196de42d5e6f371c0155fb35bd6ff9ea908e4f961197531135428375803399e002b947766fdf66acd\
     480efa9018ac1eb418a7a0edf7d40dff92d1714a11975e44b61e01aaaa2a14a26d56a50e3bce04ecedbb75bad3b1cb113400\
     a80ef04cfb88b765aa9a92fad0d21ccabdbb2f1aa681d37798dbd9da22cef9b3f49ca47f0be3e013d1f8cadcb00dad76cccc\
     7a3e66429d538e3aee97644166754c71750f5f143a9df4b701298d8b0ce712628d6c698d185a26561edcd5a19bb590ece39d\
     2e458eaff204724b2260c7ee93711e6eecfcf9dababa66405b4316bba4b7eda58439e9294986aff23fdc81ea1ff5fef673e8\
     4b8ba2a90e47a5b941f012bee167e96a2120ef92e7bee38f7d920f298c976bfd00ed0a2333080eac3f3ca334fe54290a9242\
     7e8a35d9ee01cd8e670169474a2bb7c320439823adcbc9ce905a41904e28057df4945d61c308ef5a5cd84fdde8ea15680632\
     d094b2b6e4709916b9663bab9011cbfd391db48cdcae0353d7aab67c66895d5643c9d7b88f49809411be1e4f4e49f2e4bb71\
     ab3726aaf58ef538c705baecd7804f10ef5f717c4a2ff08505bcd70d2bef02002b76aaa53289dc43fca271395f2faab327c1\
     0a162a96d7840c4dd027e92bae653a1d5c24e2227c284fb5a38ee14f28a76f7c7d463f86e7a9dcd39f32f10920c812d7f27c\
     fb085fef4623b26493fcd98d";
pub const KEY_E: [u8; 3] = [1, 0, 1];
const FINGERPRINT: [u8; 20] = [
    0xac, 0x0c, 0xbb, 0xe6, 0x84, 0x8d, 0x6a, 0x87, 0x34, 0x64, 0xaf, 0x4e, 0x57, 0xcf, 0x65, 0x93, 0x3b, 0x5a, 0x75, 0x81,
];

pub fn key_n() -> Vec<u8> {
    KEY_N
        .as_bytes()
        .chunks(2)
        .filter_map(|c| u8::from_str_radix(std::str::from_utf8(c).ok()?, 16).ok())
        .collect()
}

/// توقيع OpenPGP منفصل (RFC 4880 §5.2.3) لملف `data`: (ما وُقّع عليه فعلًا، التوقيع). None = ليس توقيع RSA/SHA-512
/// من مفتاح yt-dlp، أو بايتات لا تُفهم
pub fn signed_parts(data: &[u8], sig: &[u8]) -> Option<(Vec<u8>, Vec<u8>)> {
    let (&tag, rest) = sig.split_first()?;
    // حزمة قديمة الصيغة من النوع 2 (توقيع)، وطولها في بايتين. هكذا يكتبها gpg، وغيرها يُرفض
    if tag != 0x89 {
        return None;
    }
    let len = u16::from_be_bytes([*rest.first()?, *rest.get(1)?]) as usize;
    let body = rest.get(2..)?;
    if body.len() != len {
        return None;
    }
    // الإصدار 4، ملف ثنائي، RSA، ‏SHA-512
    if body.get(..4)? != [4, 0, 1, 10] {
        return None;
    }
    let hashed_len = u16::from_be_bytes([*body.get(4)?, *body.get(5)?]) as usize;
    let hashed = body.get(..6 + hashed_len)?;
    if !names_our_key(&hashed[6..]) {
        return None;
    }
    let after = body.get(6 + hashed_len..)?;
    let unhashed_len = u16::from_be_bytes([*after.first()?, *after.get(1)?]) as usize;
    // بعد الحقول غير الموقّعة: أول بايتين من البصمة، ثم رقم التوقيع بعدد بتّاته
    let mpi = after.get(2 + unhashed_len + 2..)?;
    let bits = u16::from_be_bytes([*mpi.first()?, *mpi.get(1)?]) as usize;
    let number = mpi.get(2..)?;
    if number.is_empty() || number.len() != bits.div_ceil(8) || number.len() > 512 {
        return None;
    }
    // RSA يحتاجه بطول المفتاح كاملًا (الأصفار في أوله لا تُكتب في MPI)
    let mut value = vec![0u8; 512 - number.len()];
    value.extend_from_slice(number);
    let mut message = Vec::with_capacity(data.len() + hashed.len() + 6);
    message.extend_from_slice(data);
    message.extend_from_slice(hashed);
    message.extend_from_slice(&[4, 0xff]);
    message.extend_from_slice(&(hashed.len() as u32).to_be_bytes());
    Some((message, value))
}

/// الحقل 33 (بصمة المفتاح الموقِّع) في الحقول الموقّعة هو مفتاح yt-dlp
fn names_our_key(mut fields: &[u8]) -> bool {
    while let Some((&len, rest)) = fields.split_first() {
        // حقول gpg هنا قصيرة: طولها بايت واحد دائمًا
        let Some(field) = (len < 192).then(|| rest.get(..len as usize)).flatten() else {
            return false;
        };
        if let [33, 4, print @ ..] = field {
            return print == FINGERPRINT;
        }
        fields = &rest[len as usize..];
    }
    false
}

/// هل وقّع فريق yt-dlp هذه القائمة؟
#[cfg(desktop)]
pub fn is_signed(sums: &[u8], sig: &[u8]) -> bool {
    use aws_lc_rs::signature::{RSA_PKCS1_2048_8192_SHA512, RsaPublicKeyComponents};
    signed_parts(sums, sig).is_some_and(|(message, value)| {
        RsaPublicKeyComponents {
            n: &key_n()[..],
            e: &KEY_E[..],
        }
        .verify(&RSA_PKCS1_2048_8192_SHA512, &message, &value)
        .is_ok()
    })
}

/// بصمة ملف من قائمة «بصمة  اسم»
pub fn hash_of(sums: &str, name: &str) -> Option<String> {
    sums.lines().find_map(|l| {
        let (hash, file) = l.split_once(char::is_whitespace)?;
        (file.trim().trim_start_matches('*') == name && hash.len() == 64 && hash.bytes().all(|b| b.is_ascii_hexdigit()))
            .then(|| hash.to_ascii_lowercase())
    })
}

/// رقم إصدار yt-dlp كما يُكتب في الوسم: 2026.12.12 أو 2026.12.12.1. يدخل في رابط التنزيل فلا يُقبل غيره
pub fn is_version(tag: &str) -> bool {
    let parts: Vec<&str> = tag.split('.').collect();
    matches!(parts.len(), 3 | 4) && tag.len() <= 20 && parts.iter().all(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()))
}

/// هل `new` أحدث من `old`؟ (بالأرقام: 2026.9.1 قبل 2026.12.12)
pub fn is_newer(new: &str, old: &str) -> bool {
    let key = |v: &str| v.trim().split('.').map(|p| p.parse::<u32>().unwrap_or(0)).collect::<Vec<_>>();
    key(new) > key(old)
}

pub const RELEASES: &str = "https://github.com/yt-dlp/yt-dlp/releases";

pub fn unverified(why: &str) -> AppError {
    AppError::with_detail("updateUnverified", why)
}

pub fn failed(e: impl std::fmt::Display) -> AppError {
    AppError::with_detail("updateFailed", e.to_string())
}

/// اسم ملف yt-dlp لهذا النظام في صفحة الإصدار
#[cfg(desktop)]
const ASSET: &str = if cfg!(windows) {
    "yt-dlp.exe"
} else if cfg!(target_os = "macos") {
    "yt-dlp_macos"
} else if cfg!(target_arch = "aarch64") {
    "yt-dlp_linux_aarch64"
} else {
    "yt-dlp_linux"
};

/// الملف الجديد بعد التحقق من توقيعه وبصمته (ولم يُشغَّل بعد)
#[cfg(desktop)]
pub struct Verified {
    pub version: String,
    pub bytes: Vec<u8>,
    pub sha256: String,
}

/// أحدث إصدار من GitHub إن كان أحدث من `current`. None = لا جديد
#[cfg(desktop)]
pub async fn download(current: &str) -> Result<Option<Verified>, AppError> {
    use sha2::{Digest, Sha256};
    use std::time::Duration;

    let http = reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(15))
        .read_timeout(Duration::from_secs(30))
        .https_only(true)
        .user_agent("Khama")
        .build()
        .map_err(failed)?;
    let get = |url: String, max: usize| {
        let http = http.clone();
        async move {
            let mut r = http.get(url).send().await.and_then(|r| r.error_for_status()).map_err(failed)?;
            let mut out = Vec::new();
            while let Some(part) = r.chunk().await.map_err(failed)? {
                if out.len() + part.len() > max {
                    return Err(failed("the file is larger than expected"));
                }
                out.extend_from_slice(&part);
            }
            Ok::<_, AppError>(out)
        }
    };
    // صفحة «الأحدث» تحوّل إلى صفحة وسمه
    let latest = http
        .get(format!("{RELEASES}/latest"))
        .send()
        .await
        .and_then(|r| r.error_for_status())
        .map_err(failed)?;
    let version = latest
        .url()
        .path_segments()
        .and_then(|mut s| s.next_back())
        .unwrap_or_default()
        .to_string();
    if !is_version(&version) {
        return Err(failed(format!("unexpected release page: {}", latest.url())));
    }
    if !is_newer(&version, current) {
        return Ok(None);
    }
    let base = format!("{RELEASES}/download/{version}");
    let (sums, sig) = tokio::try_join!(
        get(format!("{base}/SHA2-256SUMS"), 64 * 1024),
        get(format!("{base}/SHA2-256SUMS.sig"), 16 * 1024)
    )?;
    if !is_signed(&sums, &sig) {
        return Err(unverified("the checksum list is not signed by the yt-dlp team"));
    }
    let want = hash_of(&String::from_utf8_lossy(&sums), ASSET).ok_or_else(|| unverified("no checksum for this system"))?;
    let bytes = get(format!("{base}/{ASSET}"), 150 * 1024 * 1024).await?;
    let got: String = Sha256::digest(&bytes).iter().map(|b| format!("{b:02x}")).collect();
    if got != want {
        return Err(unverified("the file does not match its signed checksum"));
    }
    Ok(Some(Verified {
        version,
        bytes,
        sha256: got,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    const SUMS: &[u8] = include_bytes!("fixtures/ytdlp-2026.12.12-SHA2-256SUMS");
    const SIG: &[u8] = include_bytes!("fixtures/ytdlp-2026.12.12-SHA2-256SUMS.sig");

    #[cfg(desktop)]
    #[test]
    fn only_the_real_signature_is_accepted() {
        assert!(is_signed(SUMS, SIG));
        // المهاجم بدّل بصمة ملف واحد في القائمة
        let mut changed = SUMS.to_vec();
        changed[0] = if changed[0] == b'0' { b'1' } else { b'0' };
        assert!(!is_signed(&changed, SIG));
        assert!(!is_signed(&SUMS[1..], SIG));
        assert!(!is_signed(SUMS, &[]));
        // كل بايت من التوقيع مهم، إلا ما لا يُوقَّع عليه (المعرّف القصير وأول بايتين من البصمة)
        for i in (0..SIG.len()).step_by(7).filter(|i| !(38..52).contains(i)) {
            let mut bad = SIG.to_vec();
            bad[i] ^= 1;
            assert!(!is_signed(SUMS, &bad), "byte {i}");
        }
        for n in 0..SIG.len() {
            assert!(!is_signed(SUMS, &SIG[..n]), "cut at {n}");
        }
    }

    #[test]
    fn versions_and_checksums_are_read_strictly() {
        assert_eq!(key_n().len(), 512);
        let sums = std::str::from_utf8(SUMS).unwrap();
        assert!(hash_of(sums, "yt-dlp.exe").is_some_and(|h| h.starts_with("4ecf269c")));
        assert_eq!(hash_of(sums, "yt-dlp.ex"), None);
        for ok in ["2026.12.12", "2026.12.12.1"] {
            assert!(is_version(ok));
        }
        for bad in ["latest", "../../evil", "2026.12", "2026.12.12/../x", "", "2026..12"] {
            assert!(!is_version(bad), "{bad}");
        }
        assert!(is_newer("2026.12.12", "2026.9.30"));
        assert!(!is_newer("2026.12.12", "2026.12.12"));
        assert!(!is_newer("2025.11.12", "2026.10.26"));
    }

    /// الإصدار الحقيقي على GitHub، بالشبكة: cargo test -- --ignored real_release
    #[cfg(desktop)]
    #[test]
    #[ignore = "network"]
    fn real_release_is_verified() {
        let v = tauri::async_runtime::block_on(download("2025.01.01")).unwrap().unwrap();
        assert!(is_version(&v.version) && v.bytes.len() > 2_000_000, "{}", v.version);
        assert!(tauri::async_runtime::block_on(download(&v.version)).unwrap().is_none());
    }
}
