//! عزل FFmpeg وffprobe: هما اللذان يقرآن ملفات من مصادر مجهولة، وأغلب ثغرات برامج الوسائط في قراءة ملف خبيث.
//! لو استُغلّت ثغرة فيهما لا تملك العملية إلا ما يلزم التحويل:
//!
//! - Windows: مستوى سلامة منخفض (Low integrity) فلا تكتب إلا في مجلدات العمل التي فتحناها لها، وبلا أي امتياز،
//!   وفي Job لا يسمح لها بتشغيل برنامج آخر. الإعداد كله قبل أن تنفّذ أول تعليمة (تبدأ موقوفة).
//! - Linux وأندرويد: `no_new_privs`، فلا ترتفع صلاحياتها ببرنامج setuid. (أندرويد يعزل التطبيق كله أصلًا.)
//! - macOS: لا شيء بعد.
//!
//! القراءة ليست ممنوعة: العملية تقرأ ما يقرؤه المستخدم. والشبكة ليست ممنوعة على مستوى النظام.
//! FFmpeg الذي يشغّله yt-dlp بنفسه (دمج الصوت والصورة) خارج هذا العزل.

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
    #[cfg(windows)]
    win::open_dir(dir);
    #[cfg(not(windows))]
    let _ = dir;
}

/// ملف أو مجلد خرج من مجلد العمل إلى مكان المستخدم: يعود محميًا كأي ملف من ملفاته
pub fn close(path: &Path) {
    #[cfg(windows)]
    win::close(path);
    #[cfg(not(windows))]
    let _ = path;
}

/// يشغّل الأمر، معزولًا إن كان أداة وسائط
pub fn spawn(cmd: &mut tokio::process::Command) -> std::io::Result<tokio::process::Child> {
    #[cfg(windows)]
    if win::confinable(cmd.as_std()) {
        cmd.creation_flags(win::FLAGS);
        let mut child = cmd.spawn()?;
        let ok = child
            .raw_handle()
            .zip(child.id())
            .is_some_and(|(h, pid)| win::confine_and_resume(h.cast(), pid));
        if !ok {
            let _ = child.start_kill();
            return Err(std::io::Error::other("could not isolate the media tool"));
        }
        return Ok(child);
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
        if win::confinable(cmd) {
            cmd.creation_flags(win::FLAGS);
            let mut child = cmd.spawn()?;
            if !win::confine_and_resume(child.as_raw_handle().cast(), child.id()) {
                let _ = child.kill();
                let _ = child.wait();
                return Err(std::io::Error::other("could not isolate the media tool"));
            }
            return Ok(child);
        }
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

#[cfg(windows)]
mod win {
    use std::{
        os::windows::ffi::OsStrExt,
        path::{Path, PathBuf},
        sync::Mutex,
    };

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

    use crate::errors::LockExt;

    /// CREATE_SUSPENDED، وDETACHED_PROCESS (بلا نافذة، وبلا conhost الذي يحسبه حدّ العمليات)
    pub const FLAGS: u32 = 0x0000_0004 | 0x0000_0008;

    const SE_GROUP_INTEGRITY: u32 = 0x20;
    const LOW: u32 = 0x1000;

    /// المجلدات التي وُسمت بنجاح في هذه الجلسة
    static OPEN: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());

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

    pub fn open_dir(dir: &Path) {
        let known = OPEN.lock_ok().iter().any(|d| d == dir);
        // مجلد حُذف وأُعيد إنشاؤه بالاسم نفسه يحتاج وسمًا جديدًا، فالوسم يُكتب دائمًا
        if label(dir, "S:(ML;OICI;NW;;;LW)") {
            if !known {
                OPEN.lock_ok().push(dir.to_path_buf());
            }
        } else {
            // قرص بلا صلاحيات تغيير المالك (مجلد مشترك مثلًا): التحويل إليه يعمل بلا عزل بدل أن يفشل
            log::warn!("isolation: a work folder could not be opened, FFmpeg runs there without isolation");
            OPEN.lock_ok().retain(|d| d != dir);
        }
    }

    pub fn close(path: &Path) {
        label(path, "S:");
    }

    fn is_open(dir: &Path) -> bool {
        OPEN.lock_ok().iter().any(|d| dir.starts_with(d))
    }

    /// أداة وسائط لا تكتب خارج المجلدات المفتوحة. آخر وسيط في FFmpeg هو الناتج، وffprobe لا يكتب شيئًا
    pub fn confinable(cmd: &std::process::Command) -> bool {
        let program = cmd.get_program();
        if !super::is_media_tool(program) {
            return false;
        }
        if Path::new(program).file_stem().is_some_and(|s| s.eq_ignore_ascii_case("ffprobe")) {
            return true;
        }
        let Some(out) = cmd.get_args().last().map(|a| a.to_string_lossy()) else {
            return true;
        };
        if out.starts_with('-') || out.starts_with("pipe:") {
            return true;
        }
        // قوالب image2 وsegment تكتب «%» مضاعفة
        let out = PathBuf::from(out.replace("%%", "%"));
        let dir = match out.parent() {
            Some(p) if p.is_absolute() => p.to_path_buf(),
            _ => cmd.get_current_dir().map(Path::to_path_buf).unwrap_or_default(),
        };
        let ok = is_open(&dir);
        if !ok {
            log::warn!("isolation: FFmpeg writes outside the work folders, running without isolation");
        }
        ok
    }

    /// يخفض صلاحيات عملية بدأت موقوفة ثم يطلقها. false = لم يكتمل العزل، والعملية ما زالت موقوفة
    pub fn confine_and_resume(process: HANDLE, pid: u32) -> bool {
        for (step, ok) in [
            ("token", lower_token as fn(HANDLE) -> bool),
            ("job", one_process as fn(HANDLE) -> bool),
        ] {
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
                "testsrc2=s=1920x1080:r=30:d=8",
                "-f",
                "lavfi",
                "-i",
                "sine=d=8",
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
