use sha2::{Digest, Sha256};
use std::{io::Read, path::Path};

fn main() {
    embed_tool_hashes();
    tauri_build::build()
}

/// بصمة SHA-256 لكل أداة مضمّنة، تُكتب داخل التطبيق ليقارن بها ملفات الجهاز قبل تشغيلها (integrity.rs).
/// ‏Windows وحده: على macOS يُعاد توقيع الأدوات عند التحزيم وعلى Linux قد يعدّلها AppImage، فتتغيّر بصماتها بعد هذه الخطوة
fn embed_tool_hashes() {
    let target = std::env::var("TARGET").unwrap_or_default();
    let mut rows = Vec::new();
    if target.contains("windows") {
        for tool in ["yt-dlp", "deno"] {
            rows.push((format!("khama-{tool}.exe"), format!("binaries/khama-{tool}-{target}.exe")));
        }
        let bin = Path::new("binaries/ffmpeg/bin");
        println!("cargo:rerun-if-changed={}", bin.display());
        let mut names: Vec<_> = std::fs::read_dir(bin)
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        rows.extend(names.into_iter().map(|n| (n.clone(), format!("binaries/ffmpeg/bin/{n}"))));
    }
    let mut code = String::from("&[\n");
    for (name, path) in rows {
        println!("cargo:rerun-if-changed={path}");
        // ملف فارغ = بناء الفحص على GitHub بلا الأدوات الحقيقية
        if let Some(hash) = sha256(&path) {
            code.push_str(&format!("    ({name:?}, {hash:?}),\n"));
        }
    }
    code.push(']');
    let out = Path::new(&std::env::var("OUT_DIR").expect("OUT_DIR")).join("tool_hashes.rs");
    std::fs::write(out, code).expect("write tool_hashes.rs");
}

fn sha256(path: &str) -> Option<String> {
    let mut file = std::fs::File::open(path).ok()?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 1 << 20];
    let mut total = 0;
    loop {
        let n = file.read(&mut buf).ok()?;
        if n == 0 {
            break;
        }
        total += n;
        hasher.update(&buf[..n]);
    }
    (total > 0).then(|| hasher.finalize().iter().map(|b| format!("{b:02x}")).collect())
}
