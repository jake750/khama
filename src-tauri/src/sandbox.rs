//! عزل FFmpeg وffprobe وyt-dlp: كلها تقرأ ملفات وصفحات من مصادر مجهولة، وأغلب ثغرات برامج الوسائط في قراءة ملف خبيث.
//! لو استُغلّت ثغرة فيها لا تملك العملية إلا ما يلزم عملها:
//!
//! - Windows: مستوى سلامة منخفض (Low integrity) فلا تكتب إلا في مجلدات العمل التي فتحناها لها، وبلا أي امتياز.
//!   وFFmpeg في Job لا يسمح له بتشغيل برنامج آخر. الإعداد كله قبل أن تنفّذ أول تعليمة (تبدأ موقوفة).
//! - Linux ‏5.19 وما بعده: Landlock، فلا تكتب إلا في مجلدات العمل و/dev. وFFmpeg بلا اتصالات TCP على 6.7 وما بعده.
//!   نواة أقدم: `no_new_privs` وحده، فلا ترتفع الصلاحيات ببرنامج setuid.
//! - أندرويد: `no_new_privs`، والنظام يعزل التطبيق كله أصلًا.
//! - macOS: لا شيء بعد.
//!
//! ما يشغّله yt-dlp (FFmpeg للدمج، وDeno) يرث حدوده.
//!
//! القراءة ليست ممنوعة: العملية تقرأ ما يقرؤه المستخدم. والشبكة على Windows ليست ممنوعة على مستوى النظام.
//! خارج العزل: yt-dlp حين يقرأ الكوكيز من المتصفح (يحتاج مفتاح الحساب)، وFFmpeg حين يكتب خارج مجلدات العمل.

use std::{ffi::OsStr, path::Path};

/// أداة تقرأ ملفات من مصادر مجهولة؟
pub fn is_media_tool(program: &OsStr) -> bool {
    Path::new(program).file_stem().is_some_and(|s| {
        let s = s.to_string_lossy().to_ascii_lowercase();
        s == "ffmpeg" || s == "ffprobe" || s == "libffmpeg" || s == "libffprobe"
    })
}

/// مجلد عمل تكتب فيه الأدوات المعزولة. يُستدعى بعد إنشائه، وما يُنشأ تحته يرث الإذن.
pub fn open_dir(dir: &Path) {
    #[cfg(any(windows, target_os = "linux"))]
    limits::open_dir(dir);
    #[cfg(not(any(windows, target_os = "linux")))]
    let _ = dir;
}

/// ملف أو مجلد خرج من مجلد العمل إلى مكان المستخدم: يعود محميًا كأي ملف من ملفاته
pub fn close(path: &Path) {
    #[cfg(windows)]
    win::close(path);
    #[cfg(not(windows))]
    let _ = path;
}

/// هل تعمل هذه الوسائط ونسخة yt-dlp معزولة؟ (النسخة المنتظرة تُعزل قبل أن تُعرف وسائطها)
#[cfg_attr(mobile, allow(dead_code))]
pub fn fits(args: &[&str]) -> bool {
    #[cfg(any(windows, target_os = "linux"))]
    return limits::downloader_fits(args.iter().copied());
    #[cfg(not(any(windows, target_os = "linux")))]
    {
        let _ = args;
        true
    }
}

/// هل يعزل هذا النظام أدوات الوسائط عزلًا كاملًا؟
pub fn full() -> bool {
    #[cfg(target_os = "linux")]
    return landlock::version() >= landlock::NEEDED;
    #[cfg(not(target_os = "linux"))]
    cfg!(windows)
}

/// يشغّل الأمر، معزولًا إن كان أداة وسائط أو yt-dlp
pub fn spawn(cmd: &mut tokio::process::Command) -> std::io::Result<tokio::process::Child> {
    #[cfg(windows)]
    if let Some(tool) = limits::confinable(cmd.as_std()) {
        cmd.creation_flags(win::flags(tool));
        let mut child = cmd.spawn()?;
        let ok = child
            .raw_handle()
            .zip(child.id())
            .is_some_and(|(h, pid)| win::confine_and_resume(h.cast(), pid, tool));
        if !ok {
            let _ = child.start_kill();
            return Err(std::io::Error::other("could not isolate the tool"));
        }
        return Ok(child);
    }
    #[cfg(target_os = "linux")]
    if let Some(rules) = landlock::rules_for(cmd.as_std()) {
        use std::os::fd::AsRawFd;
        let fd = rules.as_raw_fd();
        // SAFETY: نداءا نظام فقط بين fork وexec، والواصف مفتوح حتى تعود spawn
        unsafe { cmd.pre_exec(move || no_new_privs().and_then(|()| landlock::enter(fd))) };
        return cmd.spawn();
    }
    #[cfg(any(target_os = "linux", target_os = "android"))]
    if is_media_tool(cmd.as_std().get_program()) {
        // SAFETY: prctl نداء نظام واحد آمن بين fork وexec، ولا يلمس ذاكرة الأب
        unsafe { cmd.pre_exec(no_new_privs) };
    }
    cmd.spawn()
}

/// كـ spawn لأوامر std (القراءة في خيوط)
pub fn spawn_std(cmd: &mut std::process::Command) -> std::io::Result<std::process::Child> {
    #[cfg(windows)]
    {
        use std::os::windows::{io::AsRawHandle, process::CommandExt};
        if let Some(tool) = limits::confinable(cmd) {
            cmd.creation_flags(win::flags(tool));
            let mut child = cmd.spawn()?;
            if !win::confine_and_resume(child.as_raw_handle().cast(), child.id(), tool) {
                let _ = child.kill();
                let _ = child.wait();
                return Err(std::io::Error::other("could not isolate the tool"));
            }
            return Ok(child);
        }
    }
    #[cfg(target_os = "linux")]
    if let Some(rules) = landlock::rules_for(cmd) {
        use std::os::{fd::AsRawFd, unix::process::CommandExt};
        let fd = rules.as_raw_fd();
        // SAFETY: كما في spawn
        unsafe { cmd.pre_exec(move || no_new_privs().and_then(|()| landlock::enter(fd))) };
        return cmd.spawn();
    }
    #[cfg(any(target_os = "linux", target_os = "android"))]
    if is_media_tool(cmd.get_program()) {
        use std::os::unix::process::CommandExt;
        // SAFETY: كما في spawn
        unsafe { cmd.pre_exec(no_new_privs) };
    }
    cmd.spawn()
}

/// يشغّل أمرًا وينتظر مخرجاته كاملة (بديل `Command::output` الذي لا يمرّ بالعزل)
pub async fn output(cmd: &mut tokio::process::Command) -> std::io::Result<std::process::Output> {
    use std::process::Stdio;
    spawn(cmd.stdout(Stdio::piped()).stderr(Stdio::piped()))?.wait_with_output().await
}

#[cfg(any(target_os = "linux", target_os = "android"))]
fn no_new_privs() -> std::io::Result<()> {
    // SAFETY: وسائط ثابتة كما يطلبها prctl(2)
    if unsafe { libc::prctl(libc::PR_SET_NO_NEW_PRIVS, 1, 0, 0, 0) } != 0 {
        return Err(std::io::Error::last_os_error());
    }
    Ok(())
}

/// أي أمر يُعزل، وأي مجلدات يكتب فيها
#[cfg(any(windows, target_os = "linux"))]
mod limits {
    use std::{
        ffi::OsStr,
        path::{Path, PathBuf},
        process::Command,
        sync::Mutex,
    };

    use crate::errors::LockExt;

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub enum Tool {
        /// FFmpeg وffprobe: عملية واحدة
        Media,
        /// yt-dlp، ويشغّل FFmpeg وDeno
        Downloader,
    }

    /// المجلدات المفتوحة في هذه الجلسة
    static OPEN: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());

    pub fn open_dir(dir: &Path) {
        let known = OPEN.lock_ok().iter().any(|d| d == dir);
        // مجلد حُذف وأُعيد إنشاؤه بالاسم نفسه يحتاج وسمًا جديدًا على Windows، فالوسم يُكتب دائمًا
        #[cfg(windows)]
        let ok = super::win::mark(dir);
        #[cfg(target_os = "linux")]
        let ok = dir.is_dir();
        if !ok {
            // قرص بلا صلاحيات تغيير المالك (مجلد مشترك مثلًا): التحويل إليه يعمل بلا عزل بدل أن يفشل
            log::warn!("isolation: a work folder could not be opened, tools run there without isolation");
            OPEN.lock_ok().retain(|d| d != dir);
        } else if !known {
            OPEN.lock_ok().push(dir.to_path_buf());
        }
    }

    #[cfg(target_os = "linux")]
    pub fn opened() -> Vec<PathBuf> {
        OPEN.lock_ok().clone()
    }

    fn is_open(dir: &Path) -> bool {
        OPEN.lock_ok().iter().any(|d| dir.starts_with(d))
    }

    /// كل `-P` في مجلد مفتوح، ولا كوكيز من المتصفح (فكّ تشفيرها يحتاج صلاحيات الحساب)
    pub fn downloader_fits<'a>(args: impl Iterator<Item = &'a str>) -> bool {
        let mut path_next = false;
        for a in args {
            if a == "--cookies-from-browser" {
                return false;
            }
            if path_next && !is_open(Path::new(a.strip_prefix("temp:").unwrap_or(a))) {
                log::warn!("isolation: yt-dlp writes outside the work folders, running without isolation");
                return false;
            }
            path_next = a == "-P";
        }
        true
    }

    /// أداة لا تكتب خارج المجلدات المفتوحة. آخر وسيط في FFmpeg هو الناتج، وffprobe لا يكتب شيئًا
    pub fn confinable(cmd: &Command) -> Option<Tool> {
        let program = cmd.get_program();
        let stem = Path::new(program).file_stem()?.to_string_lossy().to_ascii_lowercase();
        if stem == "yt-dlp" || stem == "khama-yt-dlp" {
            // يفكّ نفسه في المجلد المؤقت: بلا مجلد مؤقت مفتوح (tools::work_env) لا يبدأ أصلًا
            let temp = cmd
                .get_envs()
                .find(|(k, _)| *k == OsStr::new(if cfg!(windows) { "TEMP" } else { "TMPDIR" }))?
                .1?;
            let args: Vec<_> = cmd.get_args().map(|a| a.to_string_lossy()).collect();
            return (is_open(Path::new(temp)) && downloader_fits(args.iter().map(AsRef::as_ref))).then_some(Tool::Downloader);
        }
        if !super::is_media_tool(program) {
            return None;
        }
        if stem == "ffprobe" {
            return Some(Tool::Media);
        }
        let Some(out) = cmd.get_args().last().map(|a| a.to_string_lossy()) else {
            return Some(Tool::Media);
        };
        if out.starts_with('-') || out.starts_with("pipe:") {
            return Some(Tool::Media);
        }
        // قوالب image2 وsegment تكتب «%» مضاعفة
        let out = PathBuf::from(out.replace("%%", "%"));
        let dir = match out.parent() {
            Some(p) if p.is_absolute() => p.to_path_buf(),
            _ => cmd.get_current_dir().map(Path::to_path_buf).unwrap_or_default(),
        };
        if !is_open(&dir) {
            log::warn!("isolation: FFmpeg writes outside the work folders, running without isolation");
            return None;
        }
        Some(Tool::Media)
    }
}

/// Landlock (landlock(7)): العملية تتنازل عن الكتابة خارج مجلدات محددة، ولا تستعيدها هي ولا ما تشغّله
#[cfg(target_os = "linux")]
mod landlock {
    use std::{
        fs::File,
        io,
        os::{
            fd::{AsRawFd, FromRawFd, OwnedFd},
            unix::fs::OpenOptionsExt,
        },
        path::Path,
        process::Command,
    };

    use super::limits::{self, Tool};

    /// 2 = نقل ملف بين مجلدين مسموح لمن له الحق (قبلها يصير كل نقل نسخًا كاملًا)
    pub const NEEDED: i64 = 2;

    const WRITE_FILE: u64 = 1 << 1;
    /// حذف وإنشاء ملفات ومجلدات (REMOVE_DIR … MAKE_SYM)
    const CHANGE_DIR: u64 = ((1 << 13) - 1) & !((1 << 4) - 1);
    const REFER: u64 = 1 << 13;
    const TRUNCATE: u64 = 1 << 14;
    const CONNECT_TCP: u64 = 1 << 1;
    const RULE_PATH_BENEATH: libc::c_long = 1;
    const GET_VERSION: libc::c_long = 1;

    #[repr(C)]
    struct RulesetAttr {
        fs: u64,
        net: u64,
    }

    #[repr(C, packed)]
    struct PathBeneath {
        allowed: u64,
        dir: libc::c_int,
    }

    /// رقم الواجهة في هذه النواة، أو أقل من 1 إن لم تكن فيها
    pub fn version() -> i64 {
        // SAFETY: سؤال عن الرقم بلا مؤشرات
        unsafe { libc::syscall(libc::SYS_landlock_create_ruleset, std::ptr::null::<u8>(), 0usize, GET_VERSION) }
    }

    /// قواعد هذا الأمر. None = لا يُعزل، أو لا Landlock هنا
    pub fn rules_for(cmd: &Command) -> Option<OwnedFd> {
        let abi = version();
        if abi < NEEDED {
            return None;
        }
        let tool = limits::confinable(cmd)?;
        // مدة ملف مباشر على الويب يقرؤها ffprobe بنفسه (download::direct_duration)
        let web = cmd.get_args().any(|a| a.to_string_lossy().starts_with("http"));
        match rules(abi, tool == Tool::Media && !web) {
            Ok(fd) => Some(fd),
            Err(e) => {
                log::error!("isolation: landlock: {e}");
                None
            }
        }
    }

    fn rules(abi: i64, offline: bool) -> io::Result<OwnedFd> {
        let fs = WRITE_FILE | CHANGE_DIR | REFER | if abi >= 3 { TRUNCATE } else { 0 };
        let attr = RulesetAttr {
            fs,
            net: if abi >= 4 && offline { CONNECT_TCP } else { 0 },
        };
        // نواة قبل 6.7 ترفض البنية الأطول إن كان الزائد غير صفر، وتقبلها صفرًا
        // SAFETY: attr حيّ بحجمه الصحيح
        let fd = unsafe {
            libc::syscall(
                libc::SYS_landlock_create_ruleset,
                &raw const attr,
                size_of::<RulesetAttr>(),
                0 as libc::c_long,
            )
        };
        if fd < 0 {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: واصف جديد نملكه
        let set = unsafe { OwnedFd::from_raw_fd(fd as libc::c_int) };
        for dir in limits::opened() {
            // مجلد حُذف منذ فتحه لا يمنع التشغيل
            if dir.is_dir() {
                allow(&set, &dir, fs)?;
            }
        }
        // /dev/null، وكرت الشاشة، وذاكرة مشتركة بينه وبين المعالج
        allow(&set, Path::new("/dev"), fs)?;
        Ok(set)
    }

    fn allow(set: &OwnedFd, dir: &Path, rights: u64) -> io::Result<()> {
        let dir = File::options().read(true).custom_flags(libc::O_PATH | libc::O_CLOEXEC).open(dir)?;
        let rule = PathBeneath {
            allowed: rights,
            dir: dir.as_raw_fd(),
        };
        // SAFETY: rule حيّ، والواصفان مفتوحان
        let r = unsafe {
            libc::syscall(
                libc::SYS_landlock_add_rule,
                set.as_raw_fd(),
                RULE_PATH_BENEATH,
                &raw const rule,
                0 as libc::c_long,
            )
        };
        if r != 0 { Err(io::Error::last_os_error()) } else { Ok(()) }
    }

    /// في العملية الجديدة قبل exec: نداء واحد بلا تخصيص ذاكرة
    pub fn enter(rules: libc::c_int) -> io::Result<()> {
        // SAFETY: الواصف مفتوح في الابن أيضًا (نُسخ عند fork)
        if unsafe { libc::syscall(libc::SYS_landlock_restrict_self, rules, 0 as libc::c_long) } != 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(())
    }
}

#[cfg(windows)]
mod win {
    use std::{os::windows::ffi::OsStrExt, path::Path};

    use windows_sys::Win32::{
        Foundation::{CloseHandle, HANDLE, INVALID_HANDLE_VALUE, LocalFree},
        Security::{
            ACL, AdjustTokenPrivileges,
            Authorization::{ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1, SE_FILE_OBJECT, SetNamedSecurityInfoW},
            GetSecurityDescriptorSacl, GetTokenInformation, LABEL_SECURITY_INFORMATION, LUID_AND_ATTRIBUTES, LookupPrivilegeValueW,
            PSECURITY_DESCRIPTOR, SE_PRIVILEGE_REMOVED, SID, SID_AND_ATTRIBUTES, SID_IDENTIFIER_AUTHORITY, SetTokenInformation,
            TOKEN_ADJUST_DEFAULT, TOKEN_ADJUST_PRIVILEGES, TOKEN_MANDATORY_LABEL, TOKEN_PRIVILEGES, TOKEN_QUERY, TokenIntegrityLevel,
            TokenPrivileges,
        },
        System::{
            Diagnostics::ToolHelp::{CreateToolhelp32Snapshot, TH32CS_SNAPTHREAD, THREADENTRY32, Thread32First, Thread32Next},
            JobObjects::{
                AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_ACTIVE_PROCESS, JOB_OBJECT_LIMIT_DIE_ON_UNHANDLED_EXCEPTION,
                JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectExtendedLimitInformation, SetInformationJobObject,
            },
            Threading::{OpenProcessToken, OpenThread, ResumeThread, THREAD_SUSPEND_RESUME},
        },
    };

    use super::limits::Tool;

    /// موقوفة حتى يكتمل عزلها. FFmpeg: ‏DETACHED_PROCESS (بلا نافذة، وبلا conhost الذي يحسبه حدّ العمليات).
    /// yt-dlp: ‏CREATE_NO_WINDOW، فما يشغّله يجد وحدة تحكم مخفية ولا يفتح نافذة
    pub fn flags(tool: Tool) -> u32 {
        const CREATE_SUSPENDED: u32 = 0x0000_0004;
        CREATE_SUSPENDED
            | match tool {
                Tool::Media => 0x0000_0008,
                Tool::Downloader => 0x0800_0000,
            }
    }

    const SE_GROUP_INTEGRITY: u32 = 0x20;
    const LOW: u32 = 0x1000;

    fn wide(s: &std::ffi::OsStr) -> Vec<u16> {
        s.encode_wide().chain([0]).collect()
    }

    /// يضع وسم السلامة المكتوب بصيغة SDDL على ملف أو مجلد (وما تحته يرثه إن كان الوسم قابلًا للتوريث)
    fn label(path: &Path, sddl: &str) -> bool {
        let text = wide(std::ffi::OsStr::new(sddl));
        let name = wide(path.as_os_str());
        let mut sd: PSECURITY_DESCRIPTOR = std::ptr::null_mut();
        // SAFETY: النصان منتهيان بصفر ويعيشان حتى نهاية الدالة، وsd يخصّصه النظام ويُحرَّر هنا مرة،
        // وsacl يشير داخله فلا يُستعمل بعد تحريره
        unsafe {
            if ConvertStringSecurityDescriptorToSecurityDescriptorW(text.as_ptr(), SDDL_REVISION_1, &mut sd, std::ptr::null_mut()) == 0 {
                return false;
            }
            let (mut present, mut defaulted) = (0, 0);
            let mut sacl: *mut ACL = std::ptr::null_mut();
            let ok = GetSecurityDescriptorSacl(sd, &mut present, &mut sacl, &mut defaulted) != 0
                && present != 0
                && SetNamedSecurityInfoW(
                    name.as_ptr(),
                    SE_FILE_OBJECT,
                    LABEL_SECURITY_INFORMATION,
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    std::ptr::null(),
                    sacl,
                ) == 0;
            LocalFree(sd);
            ok
        }
    }

    /// يفتح المجلد وما سيُنشأ تحته لمن هو في المستوى المنخفض
    pub fn mark(dir: &Path) -> bool {
        label(dir, "S:(ML;OICI;NW;;;LW)")
    }

    pub fn close(path: &Path) {
        label(path, "S:");
    }

    /// يخفض صلاحيات عملية بدأت موقوفة ثم يطلقها. false = لم يكتمل العزل، والعملية ما زالت موقوفة
    pub fn confine_and_resume(process: HANDLE, pid: u32, tool: Tool) -> bool {
        for (step, ok) in [
            ("token", lower_token as fn(HANDLE) -> bool),
            ("job", one_process as fn(HANDLE) -> bool),
        ] {
            // yt-dlp يشغّل FFmpeg وDeno، فيبقى له المستوى المنخفض الذي يرثانه
            if step == "job" && tool == Tool::Downloader {
                continue;
            }
            if !ok(process) {
                log::error!("isolation: {step}: {}", std::io::Error::last_os_error());
                return false;
            }
        }
        resume(pid)
    }

    fn lower_token(process: HANDLE) -> bool {
        // SAFETY: كل المؤشرات إلى متغيرات حيّة بأحجامها الصحيحة، والمقبض يُغلق في كل مسار
        unsafe {
            let mut token: HANDLE = std::ptr::null_mut();
            if OpenProcessToken(process, TOKEN_ADJUST_DEFAULT | TOKEN_ADJUST_PRIVILEGES | TOKEN_QUERY, &mut token) == 0 {
                return false;
            }
            let mut sid = SID {
                Revision: 1,
                SubAuthorityCount: 1,
                IdentifierAuthority: SID_IDENTIFIER_AUTHORITY {
                    Value: [0, 0, 0, 0, 0, 16],
                },
                SubAuthority: [LOW],
            };
            let low = TOKEN_MANDATORY_LABEL {
                Label: SID_AND_ATTRIBUTES {
                    Sid: (&raw mut sid).cast(),
                    Attributes: SE_GROUP_INTEGRITY,
                },
            };
            let size = (size_of::<TOKEN_MANDATORY_LABEL>() + size_of::<SID>()) as u32;
            let ok = SetTokenInformation(token, TokenIntegrityLevel, (&raw const low).cast(), size) != 0 && drop_privileges(token);
            CloseHandle(token);
            ok
        }
    }

    /// يحذف كل الامتيازات إلا عبور المجلدات (تحتاجه كل قراءة ملف بمسار كامل)
    unsafe fn drop_privileges(token: HANDLE) -> bool {
        // SAFETY: الحجم يُسأل أولًا، والمخزن بمحاذاة u64 تكفي TOKEN_PRIVILEGES، والعدد من النظام نفسه
        unsafe {
            let mut need = 0u32;
            GetTokenInformation(token, TokenPrivileges, std::ptr::null_mut(), 0, &mut need);
            if need == 0 {
                return false;
            }
            let mut buf = vec![0u64; (need as usize).div_ceil(8)];
            if GetTokenInformation(token, TokenPrivileges, buf.as_mut_ptr().cast(), need, &mut need) == 0 {
                return false;
            }
            let keep_name = wide(std::ffi::OsStr::new("SeChangeNotifyPrivilege"));
            let mut keep = std::mem::zeroed();
            if LookupPrivilegeValueW(std::ptr::null(), keep_name.as_ptr(), &mut keep) == 0 {
                return false;
            }
            let all = buf.as_mut_ptr().cast::<TOKEN_PRIVILEGES>();
            let first = (&raw mut (*all).Privileges).cast::<LUID_AND_ATTRIBUTES>();
            for i in 0..(*all).PrivilegeCount as usize {
                let p = &mut *first.add(i);
                if p.Luid.LowPart != keep.LowPart || p.Luid.HighPart != keep.HighPart {
                    p.Attributes = SE_PRIVILEGE_REMOVED;
                }
            }
            AdjustTokenPrivileges(token, 0, all, 0, std::ptr::null_mut(), std::ptr::null_mut()) != 0
        }
    }

    /// Job بعملية واحدة: لا تشغّل العملية برنامجًا آخر. الـ Job يبقى ما بقيت العملية وإن أُغلق مقبضه
    fn one_process(process: HANDLE) -> bool {
        // SAFETY: البنية مصفّرة ثم تُملأ، والمقبض يُغلق في كل مسار
        unsafe {
            let job = CreateJobObjectW(std::ptr::null(), std::ptr::null());
            if job.is_null() {
                return false;
            }
            let mut info: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = std::mem::zeroed();
            info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_ACTIVE_PROCESS | JOB_OBJECT_LIMIT_DIE_ON_UNHANDLED_EXCEPTION;
            info.BasicLimitInformation.ActiveProcessLimit = 1;
            let size = size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32;
            let ok = SetInformationJobObject(job, JobObjectExtendedLimitInformation, (&raw const info).cast(), size) != 0
                && AssignProcessToJobObject(job, process) != 0;
            CloseHandle(job);
            ok
        }
    }

    /// يطلق خيط العملية الموقوفة (std لا يعطي مقبض خيطها، فنجده برقم العملية)
    fn resume(pid: u32) -> bool {
        // SAFETY: البنية بحجمها الصحيح كما يطلب النظام، وكل مقبض يُغلق
        unsafe {
            let snap = CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD, 0);
            if snap == INVALID_HANDLE_VALUE {
                return false;
            }
            let mut t: THREADENTRY32 = std::mem::zeroed();
            t.dwSize = size_of::<THREADENTRY32>() as u32;
            let mut resumed = false;
            let mut more = Thread32First(snap, &mut t) != 0;
            while more {
                if t.th32OwnerProcessID == pid {
                    let h = OpenThread(THREAD_SUSPEND_RESUME, 0, t.th32ThreadID);
                    if !h.is_null() {
                        resumed |= ResumeThread(h) != u32::MAX;
                        CloseHandle(h);
                    }
                }
                more = Thread32Next(snap, &mut t) != 0;
            }
            CloseHandle(snap);
            resumed
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_media_tools_are_confined() {
        for p in ["ffmpeg", "C:/x/ffmpeg.exe", "/a/ffprobe", "FFprobe.EXE", "/lib/libffmpeg.so"] {
            assert!(is_media_tool(OsStr::new(p)), "{p}");
        }
        for p in ["yt-dlp.exe", "khama-deno.exe", "curl", "ffmpeg-helper.exe"] {
            assert!(!is_media_tool(OsStr::new(p)), "{p}");
        }
    }

    /// العزل نفسه: «ffmpeg» هنا نسخة من cmd.exe بهذا الاسم، فنجرّب ما قد يفعله ملف خبيث لو سيطر على العملية
    #[cfg(windows)]
    #[test]
    fn a_confined_tool_writes_only_in_its_work_folder() {
        let root = std::env::temp_dir().join(format!("khama-sandbox-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let (work, user) = (root.join("work"), root.join("user"));
        std::fs::create_dir_all(&work).unwrap();
        std::fs::create_dir_all(&user).unwrap();
        std::fs::write(user.join("mine.txt"), "original").unwrap();
        open_dir(&work);
        let fake = root.join("ffprobe.exe");
        std::fs::copy(std::env::var_os("ComSpec").unwrap(), &fake).unwrap();
        let run = |script: String| {
            use std::os::windows::process::CommandExt;
            let mut c = std::process::Command::new(&fake);
            c.current_dir(&work)
                .stdin(std::process::Stdio::null())
                .stdout(std::process::Stdio::null());
            c.stderr(std::process::Stdio::null()).arg("/d").arg("/c").raw_arg(script);
            spawn_std(&mut c).unwrap().wait().unwrap().success()
        };
        let u = user.display();
        assert!(run("echo ok>inside.txt".into()), "the work folder must be writable");
        assert!(!run(format!("echo hacked>\"{u}\\mine.txt\"")));
        assert!(!run(format!("echo x>\"{u}\\new.txt\"")));
        assert!(!run(format!("del \"{u}\\mine.txt\" & if exist \"{u}\\mine.txt\" exit 1")));
        assert!(!run("whoami.exe".into()), "it must not start another program");
        assert_eq!(std::fs::read_to_string(user.join("mine.txt")).unwrap(), "original");
        assert!(!user.join("new.txt").exists());

        // ملف سُلّم للمستخدم يعود محميًا
        let done = user.join("done.txt");
        std::fs::rename(work.join("inside.txt"), &done).unwrap();
        close(&done);
        assert!(!run(format!("echo hacked>\"{u}\\done.txt\"")));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[cfg(any(windows, target_os = "linux"))]
    #[test]
    fn yt_dlp_is_confined_only_when_it_stays_in_the_work_folders() {
        use limits::{Tool, confinable};
        let root = std::env::temp_dir().join(format!("khama-fits-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        open_dir(&root);
        let temp = if cfg!(windows) { "TEMP" } else { "TMPDIR" };
        let tool = |temp_dir: &Path, args: &[&str]| {
            let mut c = std::process::Command::new(root.join("yt-dlp.exe"));
            c.env(temp, temp_dir).args(args);
            confinable(&c)
        };
        let inside = root.join("job").to_string_lossy().into_owned();
        let work = format!("temp:{inside}");
        assert_eq!(tool(&root, &["-P", &inside, "-P", &work, "-J"]), Some(Tool::Downloader));
        assert_eq!(tool(&root, &["-P", "/somewhere/else"]), None);
        assert_eq!(tool(&root, &["--cookies-from-browser", "firefox"]), None);
        assert_eq!(tool(Path::new("/somewhere/else"), &["-J"]), None);
        assert_eq!(confinable(&std::process::Command::new("yt-dlp")), None, "no temp folder of ours");
        assert!(fits(&["-J", "--", "https://example.com"]) && !fits(&["-P", "/somewhere/else"]));
        let _ = std::fs::remove_dir_all(&root);
    }

    /// على خوادم CI يجب أن تكون النواة حديثة، وإلا كان نجاح هذا الاختبار بلا معنى
    #[cfg(target_os = "linux")]
    #[test]
    fn a_confined_tool_writes_only_in_its_work_folder_on_linux() {
        if !full() {
            assert!(
                std::env::var_os("CI").is_none(),
                "this kernel has no Landlock ({})",
                landlock::version()
            );
            return;
        }
        let root = std::env::temp_dir().join(format!("khama-sandbox-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let (work, user) = (root.join("work"), root.join("user"));
        std::fs::create_dir_all(work.join("sub")).unwrap();
        std::fs::create_dir_all(&user).unwrap();
        std::fs::write(user.join("mine.txt"), "original").unwrap();
        open_dir(&work);
        let fake = root.join("ffprobe");
        std::fs::copy("/bin/bash", &fake).unwrap();
        let run = |script: &str| {
            let mut c = std::process::Command::new(&fake);
            c.current_dir(&work).args(["-c", script]).env("USER_DIR", &user);
            c.stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null());
            spawn_std(&mut c).unwrap().wait().unwrap().success()
        };
        assert!(run(
            "echo ok > inside.txt && mv inside.txt sub/ && mv sub/inside.txt . && echo x > /dev/null"
        ));
        assert!(
            run("read -r x < \"$USER_DIR/mine.txt\" && [ \"$x\" = original ]"),
            "reading stays possible"
        );
        for bad in [
            "echo hacked > \"$USER_DIR/mine.txt\"",
            "echo x > \"$USER_DIR/new.txt\"",
            "rm -f \"$USER_DIR/mine.txt\"",
            "mv \"$USER_DIR/mine.txt\" .",
        ] {
            assert!(!run(bad), "{bad}");
        }
        assert_eq!(std::fs::read_to_string(user.join("mine.txt")).unwrap(), "original");
        assert!(!user.join("new.txt").exists());

        let server = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let connect = format!("exec 3<>/dev/tcp/127.0.0.1/{}", server.local_addr().unwrap().port());
        assert_eq!(run(&connect), landlock::version() < 4, "FFmpeg must not reach the network");
        let _ = std::fs::remove_dir_all(&root);
    }

    /// yt-dlp الحقيقي معزولًا وبدون عزل: تنزيل بدمج، وجزء ينزّله FFmpeg، وDeno ليوتيوب
    /// cargo test --release --lib -- --ignored --nocapture real_ytdlp
    #[cfg(windows)]
    #[test]
    #[ignore = "needs the bundled tools and the network; about a minute"]
    fn real_ytdlp_works_confined() {
        use std::{process::Stdio, time::Instant};
        let bin = Path::new(env!("CARGO_MANIFEST_DIR")).join("binaries");
        let root = std::env::temp_dir().join(format!("khama-ytdlp-{}", std::process::id()));
        let temp = root.join("tmp");
        std::fs::create_dir_all(&temp).unwrap();
        open_dir(&root);
        // خارج المجلد المفتوح: برنامج عليه الوسم المنخفض يبدأ منخفضًا مهما كان من شغّله
        let home = std::env::temp_dir().join(format!("khama-ytdlp-bin-{}", std::process::id()));
        std::fs::create_dir_all(&home).unwrap();
        let program = home.join("yt-dlp.exe");
        // KHAMA_YTDLP: نسخة أخرى غير التي في مجلد التطوير، كالمثبّتة في ملف القفل
        let from = std::env::var_os("KHAMA_YTDLP").map_or_else(|| bin.join("khama-yt-dlp-x86_64-pc-windows-msvc.exe"), Into::into);
        std::fs::copy(from, &program).unwrap();
        // موقع محلي: DASH بصوت وصورة منفصلين، فيدمجهما yt-dlp بـ FFmpeg كما يفعل مع يوتيوب
        let www = home.join("www");
        std::fs::create_dir_all(&www).unwrap();
        let made = std::process::Command::new(bin.join("ffmpeg/bin/ffmpeg.exe"))
            .args([
                "-v",
                "error",
                "-f",
                "lavfi",
                "-i",
                "testsrc2=s=1280x720:r=30:d=12",
                "-f",
                "lavfi",
                "-i",
            ])
            .args(["sine=d=12", "-c:v", "libx264", "-preset", "veryfast", "-g", "60", "-c:a", "aac"])
            .args(["-f", "dash", "-seg_duration", "2", "v.mpd"])
            .current_dir(&www)
            .status()
            .unwrap();
        assert!(made.success());
        let site = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/v.mpd", site.local_addr().unwrap());
        std::thread::spawn(move || {
            use std::io::{Read, Write};
            for mut c in site.incoming().flatten() {
                let www = www.clone();
                std::thread::spawn(move || {
                    let mut b = [0; 4096];
                    let n = c.read(&mut b).unwrap_or(0);
                    let head = String::from_utf8_lossy(&b[..n]).into_owned();
                    let name = head.split(' ').nth(1).unwrap_or("/").trim_start_matches('/').to_string();
                    let (status, body) = std::fs::read(www.join(name)).map_or(("404 Not Found", Vec::new()), |b| ("200 OK", b));
                    let _ =
                        c.write_all(format!("HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len()).as_bytes());
                    if !head.starts_with("HEAD") {
                        let _ = c.write_all(&body);
                    }
                });
            }
        });
        let deno = format!("deno:{}", bin.join("khama-deno-x86_64-pc-windows-msvc.exe").display());
        let run = |confined: bool, name: &str, extra: &[&str]| {
            let work = root.join(format!("عمل {name} {confined}"));
            std::fs::create_dir_all(&work).unwrap();
            let mut c = std::process::Command::new(&program);
            c.args(["--ignore-config", "--js-runtimes", &deno, "--ffmpeg-location"])
                .arg(bin.join("ffmpeg/bin"))
                .arg("-P")
                .arg(&work)
                .args(extra)
                .args(["--", &url]);
            if confined {
                c.env("TEMP", &temp).env("TMP", &temp).env("XDG_CACHE_HOME", root.join("cache"));
                c.env("DENO_DIR", root.join("cache/deno"));
                assert!(limits::confinable(&c).is_some());
            }
            c.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::piped());
            let at = Instant::now();
            let o = if confined { spawn_std(&mut c) } else { c.spawn() }
                .unwrap()
                .wait_with_output()
                .unwrap();
            let files: Vec<_> = std::fs::read_dir(&work)
                .unwrap()
                .flatten()
                .map(|e| e.metadata().map_or(0, |m| m.len()))
                .collect();
            println!(
                "{name:8} confined={confined:5} ok={} {:5.2}s files={files:?} {}",
                o.status.success(),
                at.elapsed().as_secs_f64(),
                String::from_utf8_lossy(&o.stderr).lines().last().unwrap_or_default()
            );
            assert!(o.status.success());
            files
        };
        for (name, args) in [
            ("merge", &["-f", "bv+ba"][..]),
            (
                "section",
                &["-f", "bv+ba", "--download-sections", "*2-6", "--force-keyframes-at-cuts"],
            ),
            ("merge2", &["-f", "bv+ba"]),
        ] {
            assert_eq!(run(false, name, args).len(), run(true, name, args).len());
        }
        let _ = std::fs::remove_dir_all(&root);
        let _ = std::fs::remove_dir_all(&home);
    }

    /// FFmpeg الحقيقي معزولًا وبدون عزل: يعمل كل مرمّز كما كان، وكم يزيد الوقت؟
    /// cargo test --release --lib -- --ignored --nocapture real_encoders
    #[cfg(windows)]
    #[test]
    #[ignore = "needs the bundled FFmpeg; about a minute"]
    fn real_encoders_work_confined() {
        use std::{process::Stdio, time::Instant};
        let bin = Path::new(env!("CARGO_MANIFEST_DIR")).join("binaries/ffmpeg/bin");
        let root = std::env::temp_dir().join(format!("khama-encoders-{}", std::process::id()));
        let (work, input) = (root.join("عمل"), root.join("مصدر"));
        std::fs::create_dir_all(&work).unwrap();
        std::fs::create_dir_all(&input).unwrap();
        open_dir(&work);
        let run = |confined: bool, args: &[&str], out: &str| {
            let mut c = std::process::Command::new(bin.join("ffmpeg.exe"));
            // cwd كما في المحوّل، ليصل فلتر الترجمة والـLUT إلى ملفاته بلا حرف القرص
            c.current_dir(&input).args(["-v", "error", "-y"]).args(args).arg(work.join(out));
            c.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::piped());
            let at = Instant::now();
            let child = if confined { spawn_std(&mut c) } else { c.spawn() }.unwrap();
            let o = child.wait_with_output().unwrap();
            (
                o.status.success(),
                at.elapsed().as_secs_f64(),
                String::from_utf8_lossy(&o.stderr).into_owned(),
            )
        };
        let made = run(
            false,
            &[
                "-f",
                "lavfi",
                "-i",
                "testsrc2=s=1920x1080:r=30:d=4",
                "-f",
                "lavfi",
                "-i",
                "sine=d=4",
                "-c:v",
                "libx264",
                "-preset",
                "ultrafast",
                "-c:a",
                "aac",
            ],
            "src.mp4",
        );
        assert!(made.0, "{}", made.2);
        std::fs::rename(work.join("src.mp4"), input.join("src.mp4")).unwrap();
        std::fs::write(input.join("list.txt"), "file 'src.mp4'\nfile 'src.mp4'\n").unwrap();
        std::fs::write(input.join("s.srt"), "1\n00:00:01,000 --> 00:00:03,000\nمرحبا\n").unwrap();
        std::fs::write(
            input.join("l.cube"),
            "LUT_3D_SIZE 2\n0 0 0\n1 0 0\n0 1 0\n1 1 0\n0 0 1\n1 0 1\n0 1 1\n1 1 1\n",
        )
        .unwrap();
        let cases: &[(&str, &[&str], &str)] = &[
            ("x264", &["-i", "src.mp4", "-c:v", "libx264", "-preset", "veryfast"], "a.mp4"),
            ("copy", &["-i", "src.mp4", "-c", "copy"], "b.mkv"),
            ("concat", &["-f", "concat", "-i", "list.txt", "-c", "copy"], "c.mp4"),
            (
                "subtitles",
                &["-i", "src.mp4", "-vf", "subtitles=s.srt", "-c:v", "libx264", "-preset", "veryfast"],
                "d.mp4",
            ),
            (
                "lut3d",
                &["-i", "src.mp4", "-vf", "lut3d=l.cube", "-c:v", "libx264", "-preset", "veryfast"],
                "e.mp4",
            ),
            ("prores", &["-i", "src.mp4", "-c:v", "prores_ks"], "f.mov"),
            ("mp3", &["-i", "src.mp4", "-vn", "-c:a", "libmp3lame"], "g.mp3"),
            (
                "hwaccel",
                &["-hwaccel", "auto", "-i", "src.mp4", "-c:v", "libx264", "-preset", "veryfast"],
                "h.mp4",
            ),
            ("nvenc", &["-i", "src.mp4", "-c:v", "h264_nvenc"], "i.mp4"),
            ("qsv", &["-i", "src.mp4", "-c:v", "h264_qsv"], "j.mp4"),
            ("amf", &["-i", "src.mp4", "-c:v", "h264_amf"], "k.mp4"),
            ("mediafoundation", &["-i", "src.mp4", "-c:v", "h264_mf"], "l.mp4"),
        ];
        let mut broken = Vec::new();
        for (name, args, out) in cases {
            let best = |confined| (0..3).map(|_| run(confined, args, out)).min_by(|a, b| a.1.total_cmp(&b.1)).unwrap();
            let (plain, safe) = (best(false), best(true));
            println!("{name:16} plain {} {:.2}s | confined {} {:.2}s", plain.0, plain.1, safe.0, safe.1);
            if plain.0 && !safe.0 {
                broken.push(format!("{name}: {}", safe.2));
            }
        }
        let _ = std::fs::remove_dir_all(&root);
        assert!(broken.is_empty(), "{broken:#?}");
    }
}
