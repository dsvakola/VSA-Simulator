//! Unpacks the compiler packs with the app's own unpacker, for the example
//! tests. Set VSA_ARCHIVES to the folder of the packs (src-tauri/compilers) and
//! VSA_UNPACK_TO to an empty folder; it gets avr, esp32, esp8266 and mcs51.

use std::path::PathBuf;
use std::sync::atomic::AtomicBool;

#[test]
fn unpack_the_compiler_packs() {
    let (Ok(from), Ok(to)) = (
        std::env::var("VSA_ARCHIVES"),
        std::env::var("VSA_UNPACK_TO"),
    ) else {
        eprintln!("VSA_ARCHIVES or VSA_UNPACK_TO not set: skipped");
        return;
    };
    let os = if cfg!(windows) { "windows" } else { "linux" };
    let cancel = AtomicBool::new(false);
    for (name, file) in [
        ("avr", format!("avr-{os}.tar.xz")),
        ("esp32", format!("esp32-{os}.tar.zst")),
        ("esp8266", format!("esp8266-{os}.tar.zst")),
        ("mcs51", format!("mcs51-{os}.tar.zst")),
    ] {
        let data = std::fs::read(PathBuf::from(&from).join(&file)).expect(&file);
        let t = std::time::Instant::now();
        let dir =
            vra_build::bundle::install(&data, &PathBuf::from(&to), name, &cancel, &mut |_| {})
                .unwrap_or_else(|e| panic!("{file}: {e}"));
        println!(
            "{file} -> {} in {:.1} s",
            dir.display(),
            t.elapsed().as_secs_f32()
        );
    }
}
