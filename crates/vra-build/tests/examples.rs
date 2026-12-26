//! Builds every Arduino and ATmega example with the real compiler bundle.
//! Set VSA_AVR_BUNDLE to an unpacked bundle (with tools for this computer) to run it.

use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use vra_build::avr::{build, Lang, Options, Target};

#[test]
fn builds_all_examples() {
    let Ok(bundle) = std::env::var("VSA_AVR_BUNDLE") else {
        eprintln!("VSA_AVR_BUNDLE not set: skipped");
        return;
    };
    let bundle = PathBuf::from(bundle);
    let cache = std::env::temp_dir().join("vsa-build-test-cache");
    let out_dir = std::env::var("VSA_BUILD_OUT").ok().map(PathBuf::from);
    let text = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../vra-core/data/examples.json"
    ))
    .unwrap();
    let v: serde_json::Value = serde_json::from_str(&text).unwrap();
    let cancel = AtomicBool::new(false);
    let mut failed = Vec::new();
    let mut count = 0;
    for b in v["boards"].as_array().unwrap() {
        let id = b["id"].as_str().unwrap();
        let kind = match id {
            "arduino-uno" | "arduino-nano" | "arduino-mega" | "atmega8" | "atmega16"
            | "atmega32" | "atmega128" => id,
            _ => continue,
        };
        let target = Target::for_kind(kind).unwrap();
        for it in b["items"].as_array().unwrap() {
            let name = it["sourceName"].as_str().unwrap();
            let lang = if name.ends_with(".c") {
                Lang::AvrC
            } else {
                Lang::Arduino
            };
            let code = it["source"].as_str().unwrap();
            let o = Options {
                bundle: &bundle,
                cache: &cache,
                target: &target,
                lang,
                code,
                hz: 16_000_000,
                cancel: &cancel,
            };
            count += 1;
            match build(&o, &|_, _| {}) {
                Ok(r) => {
                    eprintln!("ok {id}/{name}: {} bytes flash, {} RAM", r.flash, r.ram);
                    if let Some(d) = &out_dir {
                        std::fs::create_dir_all(d.join(id)).unwrap();
                        std::fs::write(d.join(id).join(format!("{name}.hex")), r.hex).unwrap();
                    }
                }
                Err(e) => failed.push(format!("{id}/{name}: {e:?}")),
            }
        }
    }
    assert!(
        failed.is_empty(),
        "{} of {count} failed:\n{}",
        failed.len(),
        failed.join("\n")
    );
}

/// The examples show how code should be laid out, so they get no such warning.
#[test]
fn examples_are_laid_out_well() {
    let text = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../vra-core/data/examples.json"
    ))
    .unwrap();
    let v: serde_json::Value = serde_json::from_str(&text).unwrap();
    for b in v["boards"].as_array().unwrap() {
        for it in b["items"].as_array().unwrap() {
            let name = it["sourceName"].as_str().unwrap();
            if !name.ends_with(".py") && !name.to_ascii_lowercase().ends_with(".a51") {
                let d = vra_build::diag::layout_mistakes(it["source"].as_str().unwrap());
                assert!(d.is_empty(), "{} {name}: {d:?}", b["id"]);
            }
        }
    }
}
