//! Builds the Arduino C++ examples of the ESP32 and ESP8266 with the bundled
//! compiler and checks that each one runs and prints something.
//! Set VSA_ESP32_BUNDLE or VSA_ESP8266_BUNDLE to an unpacked compiler bundle.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use vra_build::avr::{build, Lang, Options, Target};
use vra_core::examples;
use vra_core::run::Machine;

#[test]
fn esp_arduino_examples_build_and_run() {
    let (var, board) = if std::env::var("VSA_ESP32_BUNDLE").is_ok() {
        ("VSA_ESP32_BUNDLE", "esp32-arduino")
    } else if std::env::var("VSA_ESP8266_BUNDLE").is_ok() {
        ("VSA_ESP8266_BUNDLE", "esp8266-arduino")
    } else {
        eprintln!("no compiler bundle set: skipped");
        return;
    };
    let bundle = PathBuf::from(std::env::var(var).unwrap());
    let cache = std::env::temp_dir().join("vsa-build-test-cache");
    let cancel = AtomicBool::new(false);
    let only = std::env::var("VSA_ONLY").unwrap_or_default();
    let mut bad = Vec::new();
    let cat = examples::catalogue().unwrap();
    let b = cat.iter().find(|b| b.id == board).expect("board");
    for it in &b.items {
        if !only.is_empty() && !it.id.contains(only.as_str()) {
            continue;
        }
        let (_, mut project) = examples::open(board, &it.id).unwrap();
        examples::attach_code(&mut project);
        let dev = project
            .parts
            .iter()
            .find(|p| p.props.contains_key("code"))
            .cloned()
            .expect("board with code");
        assert!(
            !dev.props.contains_key("program"),
            "{}: ships a program",
            it.id
        );
        let target = Target::for_kind(&dev.kind).unwrap();
        let o = Options {
            bundle: &bundle,
            cache: &cache,
            target: &target,
            lang: Lang::Arduino,
            code: &dev.props["code"],
            hz: target.fixed_hz.unwrap_or(80_000_000),
            cancel: &cancel,
        };
        let built = match build(&o, &|_, _| {}) {
            Ok(r) => r,
            Err(e) => {
                bad.push(format!("{}: {e}", it.id));
                continue;
            }
        };
        let img = vra_core::esp32::to_base64(built.image.as_ref().expect("image"));
        for p in &mut project.parts {
            if p.id == dev.id {
                p.props.insert("program".into(), img.clone());
            }
        }
        let mut m = Machine::new(project.clone(), Default::default()).expect("machine");
        let mut serial = String::new();
        let mut changes: BTreeMap<String, (f64, u32, f64)> = BTreeMap::new();
        let mut t = 0.0;
        while t < 6000.0 {
            let out = m.step(20.0);
            for s in out.serial.values() {
                serial.push_str(s);
            }
            if let Some(r) = out.result {
                for (id, st) in r.parts {
                    let e = changes.entry(id).or_insert((st.level, 0, st.level));
                    if (st.level - e.0).abs() > 0.05 {
                        e.1 += 1;
                    }
                    e.0 = st.level;
                    e.2 = e.2.max(st.level);
                }
            }
            t += 20.0;
        }
        let lines: Vec<&str> = serial.lines().filter(|l| !l.trim().is_empty()).collect();
        let tail: Vec<&str> = lines.iter().rev().take(3).rev().cloned().collect();
        let moving: Vec<String> = changes
            .iter()
            .filter(|(_, v)| v.1 > 0 || v.2 > 0.05)
            .map(|(k, v)| format!("{k}:{}x/max{:.2}", v.1, v.2))
            .collect();
        println!(
            "{} | {} lines | {:?} | {}",
            it.id,
            lines.len(),
            tail,
            moving.join(" ")
        );
        if lines.is_empty() {
            bad.push(format!("{}: printed nothing", it.id));
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}
