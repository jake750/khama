//! نسخة احتياطية بكلمة سر: يقرؤها من يعرف الكلمة وحده، على أي جهاز (تشفير vault.rs مربوط بهذا الحساب فلا يصلح هنا).
//!
//! المفتاح من كلمة السر بـ Argon2id (64MB وثلاث دورات: تجربة كل كلمة مكلفة للمهاجم)، والتشفير AES-256-GCM،
//! وهو يكشف أيضًا أي تعديل في الملف. ترويسة الملف (الإعدادات والملح) داخلة في الفحص.

use argon2::{Algorithm, Argon2, Params, Version};
use aws_lc_rs::{
    aead::{AES_256_GCM, Aad, LessSafeKey, Nonce, UnboundKey},
    rand,
};
use base64::{Engine as _, engine::general_purpose::STANDARD as B64};
use serde::{Deserialize, Serialize};

use crate::errors::AppError;

/// أقصر كلمة سر تُقبل عند التصدير
pub const MIN_PASSWORD: usize = 8;

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Sealed {
    /// نسخة الصيغة
    khama_encrypted_backup: u32,
    memory_kb: u32,
    rounds: u32,
    salt: String,
    nonce: String,
    data: String,
}

const VERSION: u32 = 1;
const MEMORY_KB: u32 = 64 * 1024;
const ROUNDS: u32 = 3;

fn bad(why: &str) -> AppError {
    AppError::with_detail("settingsFile", why)
}

fn key(password: &str, salt: &[u8], memory_kb: u32, rounds: u32) -> Result<LessSafeKey, AppError> {
    // حدود لما يُقرأ من ملف: رقم ضخم فيه كان يحجز ذاكرة الجهاز كلها
    if !(8 * 1024..=256 * 1024).contains(&memory_kb) || !(1..=10).contains(&rounds) {
        return Err(bad("unexpected key settings"));
    }
    let params = Params::new(memory_kb, rounds, 1, Some(32)).map_err(|e| bad(&e.to_string()))?;
    let mut out = [0u8; 32];
    Argon2::new(Algorithm::Argon2id, Version::V0x13, params)
        .hash_password_into(password.as_bytes(), salt, &mut out)
        .map_err(|e| bad(&e.to_string()))?;
    let k = UnboundKey::new(&AES_256_GCM, &out).map_err(|_| bad("key"))?;
    Ok(LessSafeKey::new(k))
}

/// ما يحميه الفحص غير النص نفسه
fn header(memory_kb: u32, rounds: u32, salt: &[u8]) -> Vec<u8> {
    [
        b"khama-backup".as_slice(),
        &VERSION.to_be_bytes(),
        &memory_kb.to_be_bytes(),
        &rounds.to_be_bytes(),
        salt,
    ]
    .concat()
}

pub fn seal(text: &str, password: &str) -> Result<String, AppError> {
    if password.chars().count() < MIN_PASSWORD {
        return Err(AppError::new("backupPasswordShort"));
    }
    let random = rand::SystemRandom::new();
    let salt: [u8; 16] = rand::generate(&random).map_err(|_| bad("random"))?.expose();
    let nonce: [u8; 12] = rand::generate(&random).map_err(|_| bad("random"))?.expose();
    let mut data = text.as_bytes().to_vec();
    key(password, &salt, MEMORY_KB, ROUNDS)?
        .seal_in_place_append_tag(
            Nonce::assume_unique_for_key(nonce),
            Aad::from(header(MEMORY_KB, ROUNDS, &salt)),
            &mut data,
        )
        .map_err(|_| bad("encrypt"))?;
    let file = Sealed {
        khama_encrypted_backup: VERSION,
        memory_kb: MEMORY_KB,
        rounds: ROUNDS,
        salt: B64.encode(salt),
        nonce: B64.encode(nonce),
        data: B64.encode(data),
    };
    Ok(serde_json::to_string_pretty(&file).expect("backup serialize"))
}

pub fn is_sealed(text: &str) -> bool {
    serde_json::from_str::<Sealed>(text).is_ok()
}

/// كلمة خاطئة وملف معدَّل يعطيان الخطأ نفسه: التشفير لا يفرّق بينهما
pub fn open(text: &str, password: &str) -> Result<String, AppError> {
    let s: Sealed = serde_json::from_str(text).map_err(|e| bad(&e.to_string()))?;
    if s.khama_encrypted_backup != VERSION {
        return Err(bad("made by a newer version of Khama"));
    }
    let bytes = |v: &str| B64.decode(v).map_err(|e| bad(&e.to_string()));
    let (salt, mut data) = (bytes(&s.salt)?, bytes(&s.data)?);
    let nonce: [u8; 12] = bytes(&s.nonce)?.try_into().map_err(|_| bad("nonce"))?;
    if salt.len() != 16 {
        return Err(bad("salt"));
    }
    let text = key(password, &salt, s.memory_kb, s.rounds)?
        .open_in_place(
            Nonce::assume_unique_for_key(nonce),
            Aad::from(header(s.memory_kb, s.rounds, &salt)),
            &mut data,
        )
        .map_err(|_| AppError::new("backupPassword"))?;
    String::from_utf8(text.to_vec()).map_err(|e| bad(&e.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn opens_only_with_the_same_password() {
        let sealed = seal("{\"language\":\"ar\"}", "كلمة سر طويلة").unwrap();
        assert!(is_sealed(&sealed) && !sealed.contains("language"));
        assert_eq!(open(&sealed, "كلمة سر طويلة").unwrap(), "{\"language\":\"ar\"}");
        assert_eq!(open(&sealed, "كلمة سر طويله").unwrap_err().code, "backupPassword");
        assert_ne!(seal("x", "12345678").unwrap(), seal("x", "12345678").unwrap(), "ملح جديد كل مرة");
        assert_eq!(seal("x", "1234567").unwrap_err().code, "backupPasswordShort");
    }

    #[test]
    fn a_changed_file_is_refused() {
        let sealed = seal("secret", "12345678").unwrap();
        let mut v: serde_json::Value = serde_json::from_str(&sealed).unwrap();
        let flip = |s: &str| {
            let mut b = B64.decode(s).unwrap();
            b[0] ^= 1;
            B64.encode(b)
        };
        for field in ["salt", "nonce", "data"] {
            let mut bad = v.clone();
            bad[field] = flip(bad[field].as_str().unwrap()).into();
            assert_eq!(open(&bad.to_string(), "12345678").unwrap_err().code, "backupPassword", "{field}");
        }
        // ملف يطلب 4 تيرابايت ذاكرة لا يُحاول فتحه
        v["memoryKb"] = u32::MAX.into();
        assert_eq!(open(&v.to_string(), "12345678").unwrap_err().code, "settingsFile");
        assert!(!is_sealed("{\"language\":\"ar\",\"theme\":\"dark\"}"));
    }
}
