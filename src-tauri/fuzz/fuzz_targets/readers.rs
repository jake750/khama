//! برنامج واحد لكل القارئات: KHAMA_FUZZ=links يختار أيها. والعينات الصحيحة تُكتب في KHAMA_SEEDS إن وُجد
#![no_main]

use std::sync::LazyLock;

use khama_lib::fuzz::{ALL, Target};
use libfuzzer_sys::fuzz_target;

static TARGET: LazyLock<&Target> = LazyLock::new(|| {
    let name = std::env::var("KHAMA_FUZZ").expect("KHAMA_FUZZ");
    let t = ALL.iter().find(|t| t.0 == name).expect("no such reader");
    if let Ok(dir) = std::env::var("KHAMA_SEEDS") {
        for (i, s) in t.1.iter().enumerate() {
            std::fs::write(std::path::Path::new(&dir).join(format!("seed-{i}")), s).expect("seed");
        }
    }
    t
});

fuzz_target!(init: { LazyLock::force(&TARGET); }, |data: &[u8]| (TARGET.2)(data));
