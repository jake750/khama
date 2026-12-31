//! البوّابة: وسيط على هذا الجهاز تمرّ منه اتصالات yt-dlp، فيُفحص عنوان كل اتصال وقت فتحه.
//!
//! `guard::check_public` يفحص الرابط قبل الطلب، لكن yt-dlp يسأل عن العنوان بنفسه بعدنا ويتبع تحويلات الموقع: صفحة
//! عامة تحوّل إلى ‎192.168.1.1‎، أو اسم يتغيّر عنوانه بين السؤالين، كانت تصل إلى الشبكة المحلية. هنا العنوان الذي
//! يُفحص هو نفسه الذي يُتصل به.
//!
//! تنقل البايتات كما هي (TLS بين yt-dlp والموقع، فلا نرى المحتوى). SOCKS5 لأن الاتصال به أنبوب خام: يبقى مفتوحًا
//! لطلبات كثيرة مع http أيضًا. وFFmpeg لا يعرف SOCKS، فللمقاطع التي ينزّلها هو بوّابة HTTP على المنفذ نفسه.
//!
//! السرعة شرطها: قيست قبل إضافتها (docs/PERFORMANCE.md). ولا تُستعمل إن سمح المستخدم بالشبكة المحلية، أو كان على
//! النظام وسيط (yt-dlp يأخذه وحده، ومن دونه قد لا يصل)، أو على الهاتف (لم تُقَس عليه).

use std::{
    net::{IpAddr, SocketAddr},
    sync::{
        OnceLock,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{TcpListener, TcpStream},
};

/// نص الرفض كما يكتبه yt-dlp لرمز SOCKS5 رقم 2، ونكتبه نحن في رد HTTP. errors.rs يعرفه
const REFUSED: &str = "not allowed by ruleset";
const CONNECT: Duration = Duration::from_secs(20);
/// عنوان لا يرد لا يؤخّر الذي بعده (IPv6 معطّل في الشبكة مثلًا)
const NEXT_ADDRESS: Duration = Duration::from_millis(250);

static OPEN: AtomicBool = AtomicBool::new(false);

/// يتبع إعداد «الشبكة المحلية»: مسموحة = لا بوّابة
pub fn follow(settings: &crate::settings::Settings) {
    OPEN.store(!settings.allow_local_network, Ordering::Relaxed);
}

/// تعمل الآن؟ (تقرير الحماية)
pub fn works() -> bool {
    port().is_some()
}

/// خيارات yt-dlp لتمرّ اتصالاته من البوّابة، أو لا شيء
pub fn args() -> Vec<String> {
    using()
        .map(|p| vec!["--proxy".into(), format!("socks5h://127.0.0.1:{p}")])
        .unwrap_or_default()
}

/// لمقطع ينزّله FFmpeg: تأتي بعد `args` فتحلّ محلّها
pub fn ffmpeg_args() -> Vec<String> {
    using()
        .map(|p| vec!["--proxy".into(), format!("http://127.0.0.1:{p}")])
        .unwrap_or_default()
}

fn using() -> Option<u16> {
    if cfg!(mobile) || !OPEN.load(Ordering::Relaxed) || system_proxy() {
        return None;
    }
    port()
}

/// وسيط يأخذه yt-dlp من النظام (كما تفعل urllib في بايثون): متغيرات البيئة، ثم إعدادات النظام
fn system_proxy() -> bool {
    let from_env = std::env::vars_os().any(|(k, v)| {
        let k = k.to_string_lossy().to_ascii_lowercase();
        !v.is_empty() && matches!(k.as_str(), "http_proxy" | "https_proxy" | "all_proxy")
    });
    from_env || os_proxy()
}

#[cfg(windows)]
fn os_proxy() -> bool {
    use windows_sys::{
        Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW},
        core::w,
    };
    let (mut on, mut size) = (0u32, 4u32);
    // SAFETY: مؤشران إلى متغيّرين حيّين، والحجم حجم الأول
    let ok = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!("Software\\Microsoft\\Windows\\CurrentVersion\\Internet Settings"),
            w!("ProxyEnable"),
            RRF_RT_REG_DWORD,
            std::ptr::null_mut(),
            (&raw mut on).cast(),
            &raw mut size,
        )
    };
    ok == 0 && on != 0
}

#[cfg(target_os = "macos")]
fn os_proxy() -> bool {
    let out = std::process::Command::new("/usr/sbin/scutil").arg("--proxy").output();
    out.is_ok_and(|o| {
        String::from_utf8_lossy(&o.stdout)
            .lines()
            .any(|l| matches!(l.trim(), "HTTPEnable : 1" | "HTTPSEnable : 1" | "SOCKSEnable : 1"))
    })
}

#[cfg(not(any(windows, target_os = "macos")))]
fn os_proxy() -> bool {
    false
}

/// تبدأ مع أول استعمال وتبقى حتى يُغلق التطبيق. لا تُفتح إلا على الجهاز نفسه
fn port() -> Option<u16> {
    static PORT: OnceLock<Option<u16>> = OnceLock::new();
    *PORT.get_or_init(|| {
        let l = std::net::TcpListener::bind(("127.0.0.1", 0)).ok()?;
        l.set_nonblocking(true).ok()?;
        let port = l.local_addr().ok()?.port();
        tauri::async_runtime::spawn(async move {
            match TcpListener::from_std(l) {
                Ok(l) => serve(l, crate::guard::public_ip).await,
                Err(e) => log::warn!("gate: {e}"),
            }
        });
        Some(port)
    })
}

async fn serve(l: TcpListener, allowed: fn(IpAddr) -> bool) {
    loop {
        match l.accept().await {
            Ok((c, _)) => {
                tokio::spawn(async move {
                    let _ = handle(c, allowed).await;
                });
            }
            // نفدت مقابض النظام مثلًا: لا ندور بلا توقّف
            Err(_) => tokio::time::sleep(Duration::from_millis(50)).await,
        }
    }
}

enum Fail {
    Refused,
    Unreachable,
}

async fn dial(host: &str, port: u16, allowed: fn(IpAddr) -> bool) -> Result<TcpStream, Fail> {
    let found: Vec<SocketAddr> = tokio::net::lookup_host((host, port))
        .await
        .map_err(|_| Fail::Unreachable)?
        .collect();
    let good: Vec<SocketAddr> = found.iter().copied().filter(|a| allowed(a.ip())).collect();
    if good.is_empty() {
        if found.is_empty() {
            return Err(Fail::Unreachable);
        }
        log::warn!("gate: refused {}", crate::guard::redact(&format!("http://{host}/")));
        return Err(Fail::Refused);
    }
    let mut tries = tokio::task::JoinSet::new();
    for (i, a) in good.into_iter().enumerate() {
        tries.spawn(async move {
            tokio::time::sleep(NEXT_ADDRESS * u32::try_from(i).unwrap_or(0)).await;
            TcpStream::connect(a).await
        });
    }
    let first = async {
        while let Some(r) = tries.join_next().await {
            if let Ok(Ok(s)) = r {
                return Ok(s);
            }
        }
        Err(Fail::Unreachable)
    };
    tokio::time::timeout(CONNECT, first).await.unwrap_or(Err(Fail::Unreachable))
}

async fn handle(mut c: TcpStream, allowed: fn(IpAddr) -> bool) -> std::io::Result<()> {
    let _ = c.set_nodelay(true);
    let mut first = [0u8; 1];
    c.read_exact(&mut first).await?;
    let s = if first[0] == 5 {
        socks(&mut c, allowed).await?
    } else {
        http(&mut c, first[0], allowed).await?
    };
    if let Some(mut s) = s {
        let _ = s.set_nodelay(true);
        tokio::io::copy_bidirectional_with_sizes(&mut c, &mut s, 64 * 1024, 256 * 1024).await?;
    }
    Ok(())
}

/// SOCKS5 بلا كلمة سر (RFC 1928)، وأمر CONNECT وحده
async fn socks(c: &mut TcpStream, allowed: fn(IpAddr) -> bool) -> std::io::Result<Option<TcpStream>> {
    let n = c.read_u8().await?;
    let mut methods = vec![0u8; n.into()];
    c.read_exact(&mut methods).await?;
    if !methods.contains(&0) {
        c.write_all(&[5, 0xff]).await?;
        return Ok(None);
    }
    c.write_all(&[5, 0]).await?;
    let mut head = [0u8; 4];
    c.read_exact(&mut head).await?;
    let host = match head[3] {
        1 => IpAddr::from(<[u8; 4]>::try_from(read_n(c, 4).await?).unwrap_or_default()).to_string(),
        4 => IpAddr::from(<[u8; 16]>::try_from(read_n(c, 16).await?).unwrap_or_default()).to_string(),
        3 => {
            let n = c.read_u8().await?;
            String::from_utf8_lossy(&read_n(c, n.into()).await?).into_owned()
        }
        _ => return Ok(None),
    };
    let port = c.read_u16().await?;
    let made = if head[1] == 1 {
        dial(&host, port, allowed)
            .await
            .map_err(|f| if matches!(f, Fail::Refused) { 2 } else { 4 })
    } else {
        Err(7)
    };
    let code = made.as_ref().err().copied().unwrap_or(0);
    c.write_all(&[5, code, 0, 1, 0, 0, 0, 0, 0, 0]).await?;
    Ok(made.ok())
}

async fn read_n(c: &mut TcpStream, n: usize) -> std::io::Result<Vec<u8>> {
    let mut b = vec![0u8; n];
    c.read_exact(&mut b).await?;
    Ok(b)
}

/// وسيط HTTP لـ FFmpeg: CONNECT لروابط https، والطلب بالرابط الكامل لروابط http (اتصال لكل طلب)
async fn http(c: &mut TcpStream, first: u8, allowed: fn(IpAddr) -> bool) -> std::io::Result<Option<TcpStream>> {
    const MAX_HEAD: usize = 64 * 1024;
    let mut buf = vec![first];
    let end = loop {
        if let Some(i) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
            break i + 4;
        }
        if buf.len() > MAX_HEAD || c.read_buf(&mut buf).await? == 0 {
            return Ok(None);
        }
    };
    let head = String::from_utf8_lossy(&buf[..end]).into_owned();
    let Some((connect, host, port, forward)) = parse_http(&head) else {
        c.write_all(b"HTTP/1.1 400 Bad Request\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
            .await?;
        return Ok(None);
    };
    let mut s = match dial(&host, port, allowed).await {
        Ok(s) => s,
        Err(f) => {
            let status = if matches!(f, Fail::Refused) {
                format!("470 {REFUSED}")
            } else {
                "502 Host unreachable".into()
            };
            c.write_all(format!("HTTP/1.1 {status}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").as_bytes())
                .await?;
            return Ok(None);
        }
    };
    if connect {
        c.write_all(b"HTTP/1.1 200 Connection established\r\n\r\n").await?;
    } else {
        s.write_all(forward.as_bytes()).await?;
    }
    s.write_all(&buf[end..]).await?;
    Ok(Some(s))
}

/// (نفق؟، الموقع، المنفذ، الطلب كما يُرسل للموقع). None = ليس طلبًا لوسيط: صفحة ويب تطلب ‎127.0.0.1‎ مثلًا
fn parse_http(head: &str) -> Option<(bool, String, u16, String)> {
    let (line, rest) = head.split_once("\r\n")?;
    let mut w = line.split(' ');
    let (method, target, version) = (w.next()?, w.next()?, w.next()?);
    let connect = method == "CONNECT";
    let u = tauri::Url::parse(&if connect { format!("http://{target}") } else { target.to_string() }).ok()?;
    if u.scheme() != "http" {
        return None;
    }
    let host = u.host_str()?.trim_matches(['[', ']']).to_string();
    // ‎CONNECT x:80‎ يُسقط Url منفذه لأنه الافتراضي لـ http، وهو 80 فعلًا
    let port = u.port_or_known_default()?;
    if connect {
        return Some((true, host, port, String::new()));
    }
    let path = u.query().map_or_else(|| u.path().to_string(), |q| format!("{}?{q}", u.path()));
    let mut out = format!("{method} {path} {version}\r\n");
    for l in rest.lines().filter(|l| !l.is_empty()) {
        let name = l.split(':').next().unwrap_or_default().to_ascii_lowercase();
        // طلب واحد لكل اتصال: التالي قد يكون لموقع آخر
        if name != "connection" && !name.starts_with("proxy-") {
            out.push_str(l);
            out.push_str("\r\n");
        }
    }
    out.push_str("Connection: close\r\n\r\n");
    Some((false, host, port, out))
}

#[cfg(test)]
mod tests {
    use super::*;

    async fn start(allowed: fn(IpAddr) -> bool) -> u16 {
        let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let p = l.local_addr().unwrap().port();
        tokio::spawn(serve(l, allowed));
        p
    }

    /// خادم يرد بنص الطلب الذي وصله
    async fn echo() -> u16 {
        let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let p = l.local_addr().unwrap().port();
        tokio::spawn(async move {
            while let Ok((mut c, _)) = l.accept().await {
                tokio::spawn(async move {
                    let mut b = vec![0u8; 4096];
                    let n = c.read(&mut b).await.unwrap_or(0);
                    let _ = c.write_all(&b[..n]).await;
                });
            }
        });
        p
    }

    async fn ask(gate: u16, send: &[u8]) -> Vec<u8> {
        let mut c = TcpStream::connect(("127.0.0.1", gate)).await.unwrap();
        c.write_all(send).await.unwrap();
        let mut out = Vec::new();
        let _ = tokio::time::timeout(Duration::from_secs(5), c.read_to_end(&mut out)).await;
        out
    }

    fn socks_to(host: &str, port: u16) -> Vec<u8> {
        let mut b = vec![5, 1, 0, 5, 1, 0, 3, u8::try_from(host.len()).unwrap()];
        b.extend(host.as_bytes());
        b.extend(port.to_be_bytes());
        b
    }

    #[test]
    fn local_addresses_are_refused_when_the_connection_opens() {
        tauri::async_runtime::block_on(async {
            let (gate, site) = (start(crate::guard::public_ip).await, echo().await);
            for host in ["127.0.0.1", "localhost", "192.168.1.1", "10.0.0.1", "169.254.169.254", "::1"] {
                let r = ask(gate, &socks_to(host, site)).await;
                assert_eq!(r[..4], [5, 0, 5, 2], "{host}");
                let h = if host.contains(':') { format!("[{host}]") } else { host.into() };
                for q in [
                    format!("CONNECT {h}:{site} HTTP/1.1\r\n\r\n"),
                    format!("GET http://{h}:{site}/ HTTP/1.1\r\n\r\n"),
                ] {
                    let r = String::from_utf8(ask(gate, q.as_bytes()).await).unwrap();
                    assert!(r.starts_with("HTTP/1.1 470 "), "{q} → {r}");
                }
            }
        });
    }

    #[test]
    fn allowed_connections_pass_unchanged() {
        tauri::async_runtime::block_on(async {
            let (gate, site) = (start(|_| true).await, echo().await);
            let mut q = socks_to("127.0.0.1", site);
            q.extend(b"\x16\x03\x01 raw");
            let r = ask(gate, &q).await;
            assert_eq!(r[2..4], [5, 0]);
            assert!(r.ends_with(b"\x16\x03\x01 raw"), "{r:?}");
            let r = ask(gate, format!("CONNECT 127.0.0.1:{site} HTTP/1.1\r\n\r\nraw").as_bytes()).await;
            assert!(r.starts_with(b"HTTP/1.1 200 ") && r.ends_with(b"raw"));
            let q = format!("GET http://127.0.0.1:{site}/a?b=1 HTTP/1.1\r\nHost: x\r\nProxy-Connection: keep-alive\r\n\r\n");
            let r = String::from_utf8(ask(gate, q.as_bytes()).await).unwrap();
            assert_eq!(r, "GET /a?b=1 HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n");
            // صفحة ويب تطلب المنفذ مباشرة: ليست بوّابة لها
            let r = ask(gate, b"GET / HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n").await;
            assert!(r.starts_with(b"HTTP/1.1 400 "));
        });
    }

    /// رفض البوّابة كما يصل في رسالة yt-dlp
    #[test]
    fn a_refusal_is_explained() {
        for m in [
            "ERROR: [generic] Unable to download webpage: [Errno 2] connection not allowed by ruleset (caused by ProxyError)",
            "ERROR: Unable to download webpage: Tunnel connection failed: 470 not allowed by ruleset",
        ] {
            assert_eq!(crate::errors::friendly_ytdlp_error(m).code, "localNetwork");
        }
    }

    /// yt-dlp الحقيقي من البوّابة ومن دونها: قراءة، ومقطع ينزّله FFmpeg، وتقمّص Chrome، وتحويل إلى هذا الجهاز
    /// cargo test --lib -- --ignored --nocapture real_ytdlp_through
    #[test]
    #[ignore = "needs the bundled tools and the network"]
    fn real_ytdlp_through_the_gate() {
        let bin = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("binaries");
        let out = std::env::temp_dir().join(format!("khama-gate-{}", std::process::id()));
        let port_of = std::sync::atomic::AtomicU16::new(port().unwrap());
        let run = |gate: Option<&str>, extra: &[&str], url: &str| {
            let mut c = std::process::Command::new(bin.join("khama-yt-dlp-x86_64-pc-windows-msvc.exe"));
            c.args(["--ignore-config", "--ffmpeg-location"])
                .arg(bin.join("ffmpeg/bin"))
                .arg("--js-runtimes");
            c.arg(format!("deno:{}", bin.join("khama-deno-x86_64-pc-windows-msvc.exe").display()));
            if let Some(s) = gate {
                c.args(["--proxy", &format!("{s}://127.0.0.1:{}", port_of.load(Ordering::Relaxed))]);
            }
            let at = std::time::Instant::now();
            let o = c
                .arg("-P")
                .arg(&out)
                .args(["--force-overwrites", "--retries", "1", "--socket-timeout", "5"])
                .args(extra)
                .args(["--", url])
                .output()
                .unwrap();
            let err = String::from_utf8_lossy(&o.stderr).into_owned();
            println!(
                "{:5.2}s ok={} {gate:?} {extra:?} {}",
                at.elapsed().as_secs_f64(),
                o.status.success(),
                err.lines().last().unwrap_or("")
            );
            (o.status.success(), err)
        };
        let me = "https://www.youtube.com/watch?v=jNQXAC9IVRw";
        let section = ["-f", "b/bv*[ext=mp4]", "--download-sections", "*2-6", "--force-keyframes-at-cuts"];
        for (extra, scheme) in [
            (&["-J"][..], "socks5h"),
            (&section, "http"),
            (&["-J", "--impersonate", "chrome"], "socks5h"),
        ] {
            let plain = run(None, extra, me).0;
            assert_eq!(plain, run(Some(scheme), extra, me).0);
            assert!(plain);
        }
        // موقع مسموح (127.0.0.1 هنا) يحوّل إلى عنوان ممنوع (127.0.0.2) عليه خادم يعدّ ما يصله
        let inside = std::net::TcpListener::bind("127.0.0.2:0").unwrap();
        inside.set_nonblocking(true).unwrap();
        let to = inside.local_addr().unwrap().port();
        let site = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let from = site.local_addr().unwrap().port();
        std::thread::spawn(move || {
            use std::io::{Read, Write};
            for mut c in site.incoming().flatten() {
                let _ = c.read(&mut [0; 4096]);
                let _ = c.write_all(
                    format!(
                        "HTTP/1.1 302 Found\r\nLocation: http://127.0.0.2:{to}/v.mp4\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                    )
                    .as_bytes(),
                );
            }
        });
        port_of.store(
            tauri::async_runtime::block_on(start(|ip| ip != IpAddr::from([127, 0, 0, 2]))),
            Ordering::Relaxed,
        );
        let bad = format!("http://127.0.0.1:{from}/video");
        assert!(
            run(None, &[], &bad).1.contains("ERROR") && inside.accept().is_ok(),
            "الضابط: بلا بوّابة يصل"
        );
        while inside.accept().is_ok() {}
        for scheme in ["socks5h", "http"] {
            let (ok, err) = run(Some(scheme), &[], &bad);
            assert!(!ok && inside.accept().is_err(), "وصل التحويل إلى العنوان الممنوع");
            assert_eq!(crate::errors::friendly_ytdlp_error(&err).code, "localNetwork", "{err}");
        }
        let _ = std::fs::remove_dir_all(&out);
    }
}
