use super::*;

// ======================= الحساب عند الحاجة =======================

// الكوكيز تصل الموقع باسم صاحبها: كل رابط يُفتح بها يُسجَّل في حسابه، وكثرة التنزيل بها قد تعرّضه للإيقاف.
// أغلب الروابط عامة، فتُجرَّب بدونها أولًا، ولا تُستعمل إلا إن رفض الموقع بخطأ قد يحلّه الدخول.

/// مواقع وروابط لم تعمل إلا بالحساب في هذه الجلسة: تبدأ به مباشرة بدل محاولة فاشلة كل مرة. في الذاكرة وحدها
static WITH_ACCOUNT: Mutex<Vec<String>> = Mutex::new(Vec::new());
const REMEMBER_MAX: usize = 200;

fn host_of(url: &str) -> Option<String> {
    host_port(url).map(|(h, _)| h.to_ascii_lowercase())
}

fn has_account(s: &Settings) -> bool {
    matches!(s.cookies_mode.as_str(), "browser" | "file")
}

fn without_account(s: &Settings) -> Settings {
    Settings {
        cookies_mode: "none".into(),
        ..s.clone()
    }
}

/// هل تبدأ محاولة هذا الرابط بدون الحساب المضاف؟
pub(super) fn starts_without(url: &str, s: &Settings) -> bool {
    if !has_account(s) || !s.cookies_on_demand {
        return false;
    }
    let host = host_of(url);
    !WITH_ACCOUNT.lock_ok().iter().any(|k| k == url || Some(k) == host.as_ref())
}

/// إعدادات محاولة: بالحساب، أو كأن المستخدم لم يضف واحدًا
pub(super) fn attempt(s: &Settings, signed_in: bool) -> Settings {
    if signed_in { s.clone() } else { without_account(s) }
}

/// إعدادات المحاولة الأولى لهذا الرابط
pub(super) fn first_attempt(url: &str, s: &Settings) -> Settings {
    attempt(s, !starts_without(url, s))
}

/// الموقع يطلب الدخول صراحة
fn asks_to_sign_in(code: &str) -> bool {
    matches!(
        code,
        "ageRestricted" | "botCheck" | "loginRequired" | "membersOnly" | "privateVideo"
    )
}

/// خطأ قد يحلّه الحساب: طلب دخول صريح، أو ما تقوله مواقع كثيرة بدله («غير موجود»، ‏403، صفحة لم تُفهم).
/// انقطاع الشبكة والحظر المؤقت وDRM وبلد محجوب لا يحلّها الدخول
pub(super) fn account_may_help(code: &str) -> bool {
    asks_to_sign_in(code)
        || matches!(
            code,
            "unavailable" | "forbidden" | "unknown" | "extractorOutdated" | "formatUnavailable" | "playlistEmpty"
        )
}

/// نجح الرابط بالحساب بعد أن فشل بدونه بالخطأ `code`. فحص الروبوت وطلب الدخول يخصّان الموقع كله،
/// والبقية (فيديو خاص، للأعضاء) هذا الرابط وحده
pub(super) fn remember_account(url: &str, code: &str) {
    let key = match code {
        "botCheck" | "loginRequired" => host_of(url),
        _ => None,
    }
    .unwrap_or_else(|| url.to_string());
    let mut list = WITH_ACCOUNT.lock_ok();
    if !list.contains(&key) {
        if list.len() >= REMEMBER_MAX {
            list.remove(0);
        }
        list.push(key);
    }
}

/// الكوكيز تغيّرت أو حُذفت
pub(crate) fn forget_accounts() {
    WITH_ACCOUNT.lock_ok().clear();
}

/// فشلت محاولة الحساب لأن كوكيز المتصفح لم تُقرأ: الخطأ الأول هو الأوضح، إلا إن كان الموقع يطلب الدخول
/// (حينها قراءة الكوكيز هي فعلًا ما يجب حلّه)
pub(super) fn first_error_is_clearer(first: &str, with_account: &str) -> bool {
    with_account == "cookiesRead" && !asks_to_sign_in(first)
}

#[cfg(test)]
mod account_tests {
    use super::*;

    fn with(mode: &str, on_demand: bool) -> Settings {
        Settings {
            cookies_mode: mode.into(),
            cookies_on_demand: on_demand,
            ..Default::default()
        }
    }

    #[test]
    fn the_account_waits_until_the_site_asks() {
        let s = with("file", true);
        let (a, b) = ("https://account-a.test/1", "https://account-a.test/2");
        assert!(starts_without(a, &s));
        assert_eq!(first_attempt(a, &s).cookies_mode, "none");
        assert_eq!(first_attempt(a, &with("file", false)).cookies_mode, "file", "أطفأ المستخدم الخيار");
        assert!(!starts_without(a, &with("none", true)), "لا حساب أصلًا: لا محاولة ثانية");

        remember_account(a, "privateVideo");
        assert_eq!(first_attempt(a, &s).cookies_mode, "file");
        assert!(starts_without(b, &s), "فيديو خاص واحد لا يعني الموقع كله");
        remember_account(b, "botCheck");
        assert!(!starts_without("https://ACCOUNT-A.test/3", &s), "فحص الروبوت للموقع كله");
    }

    #[test]
    fn only_errors_an_account_can_fix_are_tried_again() {
        for c in [
            "ageRestricted",
            "botCheck",
            "loginRequired",
            "membersOnly",
            "privateVideo",
            "unavailable",
            "forbidden",
        ] {
            assert!(account_may_help(c), "{c}");
        }
        for c in [
            "network",
            "timeout",
            "rateLimited",
            "drm",
            "geoBlocked",
            "unsupportedUrl",
            "live",
            "canceled",
            "diskFull",
        ] {
            assert!(!account_may_help(c), "{c}");
        }
        assert!(first_error_is_clearer("unavailable", "cookiesRead"));
        assert!(!first_error_is_clearer("loginRequired", "cookiesRead"));
        assert!(!first_error_is_clearer("unavailable", "privateVideo"));
    }
}
