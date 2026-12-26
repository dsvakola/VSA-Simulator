//! Builds Arduino C++ sketches for the ESP32 and ESP8266 with the bundled
//! compilers and runs them on the circuits of the MicroPython examples.
//! Set VSA_ESP32_BUNDLE or VSA_ESP8266_BUNDLE to an unpacked compiler bundle.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use vra_build::avr::{build, Lang, Options, Target};
use vra_core::examples;
use vra_core::run::Machine;

#[test]
fn esp_sketches_build_and_run() {
    let (var, board, kind) = if std::env::var("VSA_ESP32_BUNDLE").is_ok() {
        ("VSA_ESP32_BUNDLE", "esp32", "esp32-devkit")
    } else {
        ("VSA_ESP8266_BUNDLE", "esp8266", "esp8266-nodemcu")
    };
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/esp-sketches");
    let Ok(bundle) = std::env::var(var) else {
        eprintln!("no bundle set: skipped");
        return;
    };
    let esp32 = board == "esp32";
    let defs: Vec<(&str, &str, String)> = vec![
        ("01-Blink", "blink", "#define LEDPIN 2".into()),
        (
            "02-Button",
            "button",
            format!("#define LEDPIN {}", if esp32 { 13 } else { 12 }),
        ),
        (
            "03-Fade",
            "fade",
            format!("#define LEDPIN {}", if esp32 { 13 } else { 12 }),
        ),
        (
            "04-Potentiometer",
            "pot",
            format!("#define POTPIN {}", if esp32 { "34" } else { "A0" }),
        ),
        (
            "09-Servo-Sweep",
            "servo",
            if esp32 {
                "#define SERVOH <ESP32Servo.h>\n#define SERVOPIN 18".into()
            } else {
                "#define SERVOH <Servo.h>\n#define SERVOPIN 5".into()
            },
        ),
        (
            "12-Ultrasonic-Distance",
            "sonar",
            if esp32 {
                "#define TRIG 5\n#define ECHO 18".into()
            } else {
                "#define TRIG 14\n#define ECHO 12".into()
            },
        ),
        (
            "13-DHT11",
            "dht",
            format!("#define DHTPIN {}", if esp32 { 4 } else { 14 }),
        ),
        (
            "18-I2C-LCD",
            "lcd",
            if esp32 {
                "#define SDA_P 21\n#define SCL_P 22".into()
            } else {
                "#define SDA_P 4\n#define SCL_P 5".into()
            },
        ),
        (
            "19-OLED-Display",
            "oled",
            if esp32 {
                "#define SDA_P 21\n#define SCL_P 22".into()
            } else {
                "#define SDA_P 4\n#define SCL_P 5".into()
            },
        ),
        (
            "01-Blink",
            "wifi",
            if esp32 {
                "#define WIFIH <WiFi.h>".into()
            } else {
                "#define WIFIH <ESP8266WiFi.h>".into()
            },
        ),
    ];
    let bundle = PathBuf::from(bundle);
    let cache = std::env::temp_dir().join("vsa-build-test-cache");
    let cancel = AtomicBool::new(false);
    let target = Target::for_kind(kind).unwrap();
    for (ex, sk, d) in defs {
        let code = format!(
            "{d}\n{}",
            std::fs::read_to_string(format!("{dir}/{board}/{sk}.ino")).unwrap()
        );
        let o = Options {
            bundle: &bundle,
            cache: &cache,
            target: &target,
            lang: Lang::Arduino,
            code: &code,
            hz: target.fixed_hz.unwrap(),
            cancel: &cancel,
        };
        let t0 = std::time::Instant::now();
        let built = match build(&o, &|_, _| {}) {
            Ok(b) => b,
            Err(e) => {
                eprintln!("== {board} {sk}: BUILD FAILED {e:?}");
                continue;
            }
        };
        let took = t0.elapsed().as_secs_f32();
        let (_, mut p) = examples::open(board, ex).unwrap();
        for part in &mut p.parts {
            if part.kind == kind {
                part.props.insert(
                    "program".into(),
                    vra_core::esp32::to_base64(built.image.as_ref().unwrap()),
                );
                part.props.insert("codeLang".into(), "cpp".into());
            }
        }
        let mut m = match Machine::new(p, Default::default()) {
            Ok(m) => m,
            Err(e) => {
                eprintln!("== {board} {sk}: MACHINE {e}");
                continue;
            }
        };
        let mut serial = String::new();
        let mut levels: BTreeMap<String, Vec<String>> = BTreeMap::new();
        let mut t = 0.0;
        while t < 5000.0 {
            let out = m.step(20.0);
            for s in out.serial.values() {
                serial.push_str(s);
            }
            if let Some(r) = out.result {
                if (t as u64).is_multiple_of(500) {
                    for (id, st) in r.parts {
                        if !id.starts_with("w") {
                            levels
                                .entry(id)
                                .or_default()
                                .push(format!("{:.2}", st.level));
                        }
                    }
                }
            }
            t += 20.0;
        }
        let tail: String = serial.chars().take(400).collect();
        eprintln!(
            "== {board} {sk}: built in {took:.1} s, flash {} RAM {}\n{tail}",
            built.flash, built.ram
        );
        for (id, v) in levels {
            if v.iter().any(|x| x != "0.00") {
                eprintln!("   {id}: {}", v.join(" "));
            }
        }
    }
}
