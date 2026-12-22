//! Makes the ready-built Arduino cores and libraries that come with the app.
//! Set VSA_AVR_BUNDLE to an unpacked bundle and VSA_PREBUILD_OUT to an empty folder;
//! the folder's contents then go into the bundle as `prebuilt/`. VSA_PREBUILD_FAMILY
//! chooses the bundle's kind: avr (the default), esp32 or esp8266.

use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use vra_build::avr::{build, Lang, Options, Target};

#[test]
fn make_prebuilt() {
    let (Ok(bundle), Ok(out)) = (
        std::env::var("VSA_AVR_BUNDLE"),
        std::env::var("VSA_PREBUILD_OUT"),
    ) else {
        eprintln!("VSA_AVR_BUNDLE or VSA_PREBUILD_OUT not set: skipped");
        return;
    };
    let bundle = PathBuf::from(bundle);
    let out = PathBuf::from(out);
    let cancel = AtomicBool::new(false);
    let family = std::env::var("VSA_PREBUILD_FAMILY").unwrap_or_else(|_| "avr".into());
    let mut jobs: Vec<(&str, u32)> = Vec::new();
    let headers: &[&str] = match family.as_str() {
        "esp32" => {
            jobs.push(("esp32-devkit", 240_000_000));
            &[
                "Wire.h",
                "SPI.h",
                "EEPROM.h",
                "Preferences.h",
                "WiFi.h",
                "ESP32Servo.h",
                "LiquidCrystal.h",
                "LiquidCrystal_I2C.h",
                "DHT.h",
                "Adafruit_SSD1306.h",
                "Adafruit_GFX.h",
            ]
        }
        "esp8266" => {
            jobs.push(("esp8266-nodemcu", 80_000_000));
            &[
                "Wire.h",
                "SPI.h",
                "EEPROM.h",
                "Servo.h",
                "SoftwareSerial.h",
                "ESP8266WiFi.h",
                "LiquidCrystal.h",
                "LiquidCrystal_I2C.h",
                "DHT.h",
                "Adafruit_SSD1306.h",
                "Adafruit_GFX.h",
            ]
        }
        _ => {
            for b in ["arduino-uno", "arduino-nano", "arduino-mega"] {
                jobs.push((b, 16_000_000));
            }
            for c in ["atmega8", "atmega16", "atmega32", "atmega128"] {
                for hz in [
                    16_000_000, 8_000_000, 1_000_000, 11_059_200, 12_000_000, 20_000_000,
                ] {
                    jobs.push((c, hz));
                }
            }
            &[
                "Wire.h",
                "SPI.h",
                "EEPROM.h",
                "SoftwareSerial.h",
                "Servo.h",
                "LiquidCrystal.h",
                "LiquidCrystal_I2C.h",
                "DHT.h",
                "Adafruit_SSD1306.h",
                "Adafruit_GFX.h",
            ]
        }
    };
    for (kind, hz) in jobs {
        let target = Target::for_kind(kind).unwrap();
        for h in headers {
            let code = format!(
                "#include <{h}>\nvoid setup() {{ Serial.begin(9600); }}\nvoid loop() {{}}\n"
            );
            let o = Options {
                bundle: &bundle,
                cache: &out,
                target: &target,
                lang: Lang::Arduino,
                code: &code,
                hz,
                cancel: &cancel,
            };
            match build(&o, &|_, _| {}) {
                Ok(_) => {}
                Err(e) => eprintln!("{kind} {hz} {h}: not ready-built ({e})"),
            }
        }
    }
    // Keep only the core and libraries.
    for e in std::fs::read_dir(&out).unwrap().flatten() {
        for sub in ["sketch", "c"] {
            let _ = std::fs::remove_dir_all(e.path().join(sub));
        }
        let _ = std::fs::remove_dir_all(e.path().join("core").join("obj"));
    }
}
