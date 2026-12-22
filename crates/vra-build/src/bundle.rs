//! The compilers come inside the app as compressed archives (tar.xz for AVR,
//! tar.zst for the larger ESP compilers, which unpack much faster). Each archive is
//! unpacked into the app's data folder once.

use std::fs;
use std::io::{self, BufReader, Read};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

/// Unpacks `archive` into `root/<name>`, unless it is there already, and returns that
/// folder. `progress` gets the share done (0 to 1). Unpacking goes to a temporary
/// folder that is renamed when complete, so a stopped unpack is never used.
pub fn install(
    archive: &[u8],
    root: &Path,
    name: &str,
    cancel: &AtomicBool,
    progress: &mut dyn FnMut(f32),
) -> io::Result<PathBuf> {
    let dest = root.join(name);
    if dest.join("VERSION").is_file() {
        return Ok(dest);
    }
    fs::create_dir_all(root)?;
    let tmp = root.join(format!("{name}.unpacking"));
    let tar = root.join(format!("{name}.tar.unpacking"));
    let _ = fs::remove_dir_all(&tmp);
    let result = (|| {
        if archive.starts_with(&[0x28, 0xB5, 0x2F, 0xFD]) {
            // Zstandard: decompress and unpack in one pass.
            let total = archive.len().max(1) as f32;
            let reader = BufReader::with_capacity(
                1 << 20,
                Counter {
                    inner: archive,
                    read: 0,
                    last: 0,
                    total,
                    cancel,
                    progress,
                },
            );
            let dec = ruzstd::decoding::StreamingDecoder::new(reader)
                .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, format!("{e}")))?;
            let mut t = tar::Archive::new(BufReader::with_capacity(1 << 20, dec));
            t.unpack(&tmp)?;
            if cancel.load(Ordering::Relaxed) {
                return Err(io::Error::new(io::ErrorKind::Interrupted, "stopped"));
            }
            fs::rename(&tmp, &dest)?;
            return Ok(dest.clone());
        }
        // 1. Decompress the archive to a .tar file (about 90 % of the time).
        {
            let total = archive.len().max(1) as f32;
            let mut scaled = |share: f32| progress(share * 0.9);
            let mut reader = BufReader::new(Counter {
                inner: archive,
                read: 0,
                last: 0,
                total,
                cancel,
                progress: &mut scaled,
            });
            let mut out = io::BufWriter::new(fs::File::create(&tar)?);
            lzma_rs::xz_decompress(&mut reader, &mut out).map_err(|e| match e {
                lzma_rs::error::Error::IoError(e) => e,
                other => io::Error::new(io::ErrorKind::InvalidData, format!("{other:?}")),
            })?;
            io::Write::flush(&mut out)?;
        }
        if cancel.load(Ordering::Relaxed) {
            return Err(io::Error::new(io::ErrorKind::Interrupted, "stopped"));
        }
        // 2. Unpack the .tar.
        let mut t = tar::Archive::new(BufReader::new(fs::File::open(&tar)?));
        t.unpack(&tmp)?;
        progress(1.0);
        fs::rename(&tmp, &dest)?;
        Ok(dest.clone())
    })();
    let _ = fs::remove_file(&tar);
    if result.is_err() {
        let _ = fs::remove_dir_all(&tmp);
    }
    result
}

struct Counter<'a, 'b> {
    inner: &'a [u8],
    read: usize,
    last: u32,
    total: f32,
    cancel: &'a AtomicBool,
    progress: &'b mut dyn FnMut(f32),
}

impl Read for Counter<'_, '_> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if self.cancel.load(Ordering::Relaxed) {
            return Err(io::Error::new(io::ErrorKind::Interrupted, "stopped"));
        }
        let n = self.inner.read(buf)?;
        self.read += n;
        let pct = (self.read as f32 / self.total * 100.0) as u32;
        if pct != self.last {
            self.last = pct;
            (self.progress)(self.read as f32 / self.total);
        }
        Ok(n)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unpacks_once() {
        let dir = std::env::temp_dir().join(format!("vsa-bundle-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        // Make a small tar.xz.
        let mut tar_bytes = Vec::new();
        {
            let mut b = tar::Builder::new(&mut tar_bytes);
            for (name, body) in [("VERSION", "t 1\n"), ("tools/bin/x.txt", "hello")] {
                let mut h = tar::Header::new_gnu();
                h.set_size(body.len() as u64);
                h.set_mode(0o644);
                h.set_cksum();
                b.append_data(&mut h, name, body.as_bytes()).unwrap();
            }
            b.finish().unwrap();
        }
        let mut xz = Vec::new();
        lzma_rs::xz_compress(&mut &tar_bytes[..], &mut xz).unwrap();
        let zst = ruzstd::encoding::compress_to_vec(
            &tar_bytes[..],
            ruzstd::encoding::CompressionLevel::Fastest,
        );
        let cancel = AtomicBool::new(false);
        let mut last = 0.0;
        let p = install(&xz, &dir, "avr-t", &cancel, &mut |s| last = s).unwrap();
        assert_eq!(
            fs::read_to_string(p.join("tools/bin/x.txt")).unwrap(),
            "hello"
        );
        assert_eq!(last, 1.0);
        // Second time: nothing to do.
        let p2 = install(b"not an archive", &dir, "avr-t", &cancel, &mut |_| {}).unwrap();
        assert_eq!(p, p2);
        // The same as Zstandard.
        let p3 = install(&zst, &dir, "esp-t", &cancel, &mut |_| {}).unwrap();
        assert_eq!(
            fs::read_to_string(p3.join("tools/bin/x.txt")).unwrap(),
            "hello"
        );
        // A broken archive leaves nothing behind.
        assert!(install(b"bad", &dir, "avr-u", &cancel, &mut |_| {}).is_err());
        assert!(!dir.join("avr-u").exists() && !dir.join("avr-u.unpacking").exists());
        let _ = fs::remove_dir_all(&dir);
    }
}

/// Times unpacking a real archive (VSA_UNPACK_ARCHIVE), for checking by hand.
#[cfg(test)]
#[test]
fn unpack_speed() {
    let Ok(path) = std::env::var("VSA_UNPACK_ARCHIVE") else {
        return;
    };
    let data = fs::read(path).unwrap();
    let dir = std::env::temp_dir().join("vsa-unpack-speed");
    let _ = fs::remove_dir_all(&dir);
    let t = std::time::Instant::now();
    install(&data, &dir, "x", &AtomicBool::new(false), &mut |_| {}).unwrap();
    eprintln!("unpacked in {:?}", t.elapsed());
}
