//! Builds every Arduino and ATmega example with the bundled compiler and checks
//! that it runs as the program shipped with the example does.
//! Set VSA_AVR_BUNDLE, VSA_ESP32_BUNDLE, VSA_ESP8266_BUNDLE or VSA_MCS51_BUNDLE to an unpacked
//! compiler bundle to test the boards it builds for.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use vra_build::avr::{build, Lang, Options, Target};
use vra_build::mcs51::{Chip51, Lang51, Options51};
use vra_core::examples;
use vra_core::project::Project;
use vra_core::run::{dev_chip, Machine};

fn trace(p: &Project, ms: f64) -> (String, Vec<Vec<f64>>) {
    let mut m = Machine::new(p.clone(), Default::default()).expect("machine");
    let mut serial = String::new();
    let mut samples = Vec::new();
    let mut last: BTreeMap<String, f64> = BTreeMap::new();
    let mut t = 0.0;
    while t < ms {
        let out = m.step(20.0);
        for s in out.serial.values() {
            serial.push_str(s);
        }
        if let Some(r) = out.result {
            for (id, st) in r.parts {
                last.insert(id, st.level);
            }
        }
        t += 20.0;
        if (t as u64).is_multiple_of(100) {
            samples.push(last.values().cloned().collect());
        }
    }
    (serial, samples)
}

#[test]
fn compiled_examples_run_like_the_shipped_programs() {
    let (var, boards): (&str, &[&str]) = if std::env::var("VSA_MCS51_BUNDLE").is_ok() {
        ("VSA_MCS51_BUNDLE", &["8051"])
    } else if std::env::var("VSA_ESP32_BUNDLE").is_ok() {
        ("VSA_ESP32_BUNDLE", &["esp32"])
    } else if std::env::var("VSA_ESP8266_BUNDLE").is_ok() {
        ("VSA_ESP8266_BUNDLE", &["esp8266"])
    } else {
        (
            "VSA_AVR_BUNDLE",
            &[
                "arduino-uno",
                "arduino-nano",
                "arduino-mega",
                "atmega8",
                "atmega16",
                "atmega32",
                "atmega128",
            ],
        )
    };
    let Ok(bundle) = std::env::var(var) else {
        eprintln!("no compiler bundle set: skipped");
        return;
    };
    let bundle = PathBuf::from(bundle);
    let cache = std::env::temp_dir().join("vsa-build-test-cache");
    let cancel = AtomicBool::new(false);
    let mut bad = Vec::new();
    let mut n = 0;
    let only = std::env::var("VSA_ONLY").unwrap_or_default();
    for b in examples::catalogue().unwrap() {
        if !boards.contains(&b.id.as_str()) {
            continue;
        }
        for it in &b.items {
            if !only.is_empty() && !format!("{}/{}", b.id, it.id).contains(only.as_str()) {
                continue;
            }
            let (_, mut project) = examples::open(&b.id, &it.id).unwrap();
            let Some(board) = project
                .parts
                .iter()
                .find(|p| p.props.contains_key("program"))
                .cloned()
            else {
                bad.push(format!("{}/{}: no board", b.id, it.id));
                continue;
            };
            let kind = dev_chip(&board.kind, board.props.get("chip").map(String::as_str))
                .unwrap_or(&board.kind)
                .to_string();
            if var == "VSA_MCS51_BUNDLE" {
                let chip = Chip51::for_kind(&kind).unwrap();
                let code = board.props.get("code").cloned().unwrap_or_default();
                let lang = if board.props.get("codeLang").map(String::as_str) == Some("asm51") {
                    Lang51::Asm
                } else {
                    Lang51::C
                };
                let work = cache.join("mcs51");
                let o = Options51 {
                    bundle: &bundle,
                    work: &work,
                    chip,
                    lang,
                    code: &code,
                    cancel: &cancel,
                };
                let built = match vra_build::mcs51::build(&o) {
                    Ok(r) => r,
                    Err(e) => {
                        bad.push(format!("{}/{}: {e}", b.id, it.id));
                        continue;
                    }
                };
                n += 1;
                compare(
                    &mut project,
                    &board.id,
                    built.hex,
                    &format!("{}/{}", b.id, it.id),
                    0,
                    &mut bad,
                );
                continue;
            }
            let target = Target::for_kind(&kind).unwrap();
            let hz = target
                .fixed_hz
                .unwrap_or_else(|| Machine::clock_hz(&project, &board.id).unwrap_or(16e6) as u32);
            let code = board.props.get("code").cloned().unwrap_or_default();
            let lang = match board.props.get("codeLang").map(String::as_str) {
                Some("avrc") => Lang::AvrC,
                Some("python") => continue,
                _ => Lang::Arduino,
            };
            let o = Options {
                bundle: &bundle,
                cache: &cache,
                target: &target,
                lang,
                code: &code,
                hz,
                cancel: &cancel,
            };
            let built = match build(&o, &|_, _| {}) {
                Ok(r) => r,
                Err(e) => {
                    bad.push(format!("{}/{}: {e}", b.id, it.id));
                    continue;
                }
            };
            n += 1;
            let program = match &built.image {
                Some(img) => vra_core::esp32::to_base64(img),
                None => built.hex.clone(),
            };
            compare(
                &mut project,
                &board.id,
                program,
                &format!("{}/{}", b.id, it.id),
                hz,
                &mut bad,
            );
        }
    }
    assert!(
        bad.is_empty(),
        "{} of {n} differ:\n{}",
        bad.len(),
        bad.join("\n")
    );
}

/// Runs the example with its shipped program and with the new one, and notes a difference.
fn compare(
    project: &mut Project,
    board: &str,
    program: String,
    name: &str,
    hz: u32,
    bad: &mut Vec<String>,
) {
    let (s_old, l_old) = trace(project, 4000.0);
    for p in &mut project.parts {
        if p.id == board {
            p.props.insert("program".into(), program.clone());
        }
    }
    let (s_new, l_new) = trace(project, 4000.0);
    // Measured values may differ by a count (timing), so digits are not compared.
    let norm = |s: &str| {
        s.chars()
            .map(|c| if c.is_ascii_digit() { '#' } else { c })
            .collect::<String>()
    };
    let (s_old, s_new) = (norm(&s_old), norm(&s_new));
    let k = s_old.len().min(s_new.len()).saturating_sub(40);
    let serial_ok = s_old.get(..k) == s_new.get(..k)
        && (s_old.len() as f64 - s_new.len() as f64).abs() <= 40.0 + s_old.len() as f64 * 0.1;
    let diff = l_old
        .iter()
        .zip(&l_new)
        .filter(|(a, b)| a.iter().zip(b.iter()).any(|(x, y)| (x - y).abs() > 0.3))
        .count();
    let worst = l_old
        .iter()
        .zip(&l_new)
        .flat_map(|(a, b)| a.iter().zip(b.iter()).map(|(x, y)| (x - y).abs()))
        .fold(0.0f64, f64::max);
    let line = format!(
        "{name} @{} Hz (largest level change {worst:.2}): serial {} ({} vs {} chars), level samples differing {}/{}",
        hz,
        if serial_ok { "same" } else { "DIFFERENT" },
        s_old.len(),
        s_new.len(),
        diff,
        l_old.len()
    );
    eprintln!("{line}");
    // A servo angle may move by about a degree when timing changes slightly.
    if !serial_ok || (diff > l_old.len() / 4 && worst > 2.0) {
        bad.push(format!(
            "{line}\n   old: {:?}\n   new: {:?}",
            &s_old[..s_old.len().min(120)],
            &s_new[..s_new.len().min(120)]
        ));
    }
}
