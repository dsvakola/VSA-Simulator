//! The Microsoft Store package has the compilers as plain files beside the program,
//! so that Windows signs and checks them together with the app. `lay_out` puts them
//! there when the package is made (see msix.bat); `find` gives a compiler's folder
//! when the app runs.

use crate::bundle;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

/// The compilers: the folder of each in the package, and the archive it comes from.
pub const PACKS: [(&str, &str); 4] = [
    ("avr", "avr-windows.tar.xz"),
    ("esp32", "esp32-windows.tar.zst"),
    ("esp8266", "esp8266-windows.tar.zst"),
    ("mcs51", "mcs51-windows.tar.zst"),
];

/// The folder of the compilers, beside the program.
const FOLDER: &str = "compilers";

/// Left out of the package: headers with paths too long for it. They belong to a
/// library (Matter) that the simulator does not have.
const LEFT_OUT: &str = "esp32/sdk/include/espressif__esp_matter";

/// The longest path a file may have inside the package. Windows allows 259
/// characters in all, and the package's own folder takes up to 90 of them.
const LONGEST_PATH: usize = 169;

/// The folder of the compiler `name` in the package whose program is in `app`.
pub fn find(app: &Path, name: &str) -> Option<PathBuf> {
    let dir = app.join(FOLDER).join(name);
    dir.join("VERSION").is_file().then_some(dir)
}

/// Unpacks every compiler from the folder `archives` to its place in the package
/// that is being made in the folder `app`.
pub fn lay_out(archives: &Path, app: &Path) -> io::Result<()> {
    let root = app.join(FOLDER);
    let never = AtomicBool::new(false);
    for (name, archive) in PACKS {
        let packed = fs::read(archives.join(archive))?;
        bundle::install(&packed, &root, name, &never, &mut |_| {})?;
    }
    let left_out = root.join(LEFT_OUT);
    if left_out.is_dir() {
        fs::remove_dir_all(left_out)?;
    }
    check_paths(&root, FOLDER.len())
}

/// Refuses a file whose path would be too long in the installed package. `len` is
/// the length of the path of `dir` in the package.
fn check_paths(dir: &Path, len: usize) -> io::Result<()> {
    for e in fs::read_dir(dir)? {
        let e = e?;
        let len = len + 1 + e.file_name().to_string_lossy().chars().count();
        if len > LONGEST_PATH {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                format!(
                    "the path is too long for the package: {}",
                    e.path().display()
                ),
            ));
        }
        if e.file_type()?.is_dir() {
            check_paths(&e.path(), len)?;
        }
    }
    Ok(())
}

/// Empties the build cache after an update of the app, because the compilers and
/// the cores may have changed.
pub fn renew_cache(cache: &Path, version: &str) -> io::Result<()> {
    let made_by = cache.join("VERSION");
    if fs::read_to_string(&made_by).is_ok_and(|v| v == version) {
        return Ok(());
    }
    if cache.exists() {
        fs::remove_dir_all(cache)?;
    }
    fs::create_dir_all(cache)?;
    fs::write(made_by, version)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A folder for one test, removed at its end.
    struct Folder(PathBuf);

    impl Folder {
        fn new(name: &str) -> Folder {
            let dir = std::env::temp_dir().join(format!("vsa-store-{name}-{}", std::process::id()));
            let _ = fs::remove_dir_all(&dir);
            fs::create_dir_all(&dir).unwrap();
            Folder(dir)
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    /// Small archives with the names of the real ones; `extra` is a file in the ESP32 one.
    fn archives(dir: &Path, extra: &str) {
        for (name, archive) in PACKS {
            let mut tar = tar::Builder::new(Vec::new());
            let mut add = |path: &str, body: &str| {
                let mut h = tar::Header::new_gnu();
                h.set_size(body.len() as u64);
                h.set_mode(0o644);
                tar.append_data(&mut h, path, body.as_bytes()).unwrap();
            };
            add("VERSION", name);
            add("bin/tool.exe", "tool");
            if name == "esp32" {
                add("sdk/include/freertos/FreeRTOS.h", "used");
                add(extra, "extra");
            }
            let tar = tar.into_inner().unwrap();
            let packed = if archive.ends_with(".xz") {
                let mut xz = Vec::new();
                lzma_rs::xz_compress(&mut &tar[..], &mut xz).unwrap();
                xz
            } else {
                ruzstd::encoding::compress_to_vec(
                    &tar[..],
                    ruzstd::encoding::CompressionLevel::Fastest,
                )
            };
            fs::write(dir.join(archive), packed).unwrap();
        }
    }

    #[test]
    fn every_compiler_is_found_beside_the_program() {
        let t = Folder::new("found");
        archives(&t.0, "sdk/extra.h");
        lay_out(&t.0, &t.0.join("app")).unwrap();
        for (name, _) in PACKS {
            let dir = find(&t.0.join("app"), name).unwrap();
            assert_eq!(fs::read_to_string(dir.join("VERSION")).unwrap(), name);
            assert_eq!(
                fs::read_to_string(dir.join("bin/tool.exe")).unwrap(),
                "tool"
            );
        }
    }

    #[test]
    fn a_missing_compiler_is_not_found() {
        let t = Folder::new("missing");
        fs::create_dir_all(t.0.join("compilers/avr")).unwrap();
        assert_eq!(find(&t.0, "avr"), None);
    }

    #[test]
    fn headers_with_too_long_paths_are_left_out() {
        let t = Folder::new("left-out");
        let long = format!("sdk/include/espressif__esp_matter/{}/x.h", "d".repeat(90));
        archives(&t.0, &long);
        lay_out(&t.0, &t.0.join("app")).unwrap();
        let sdk = find(&t.0.join("app"), "esp32").unwrap().join("sdk/include");
        assert!(sdk.join("freertos/FreeRTOS.h").is_file());
        assert!(!sdk.join("espressif__esp_matter").exists());
    }

    #[test]
    fn a_path_too_long_for_a_package_is_refused() {
        let t = Folder::new("too-long");
        let long = format!("sdk/{}/{}.h", "d".repeat(80), "f".repeat(80));
        archives(&t.0, &long);
        let e = lay_out(&t.0, &t.0.join("app")).unwrap_err().to_string();
        assert!(e.contains(&"f".repeat(80)), "{e}");
    }

    #[test]
    fn an_update_empties_the_build_cache() {
        let t = Folder::new("cache");
        let cache = t.0.join("cache");
        renew_cache(&cache, "1.1.1").unwrap();
        fs::write(cache.join("core.a"), "built").unwrap();
        renew_cache(&cache, "1.1.1").unwrap();
        assert!(cache.join("core.a").is_file(), "the same version keeps it");
        renew_cache(&cache, "1.1.2").unwrap();
        assert!(!cache.join("core.a").exists(), "a new version empties it");
        assert!(cache.is_dir());
    }
}
