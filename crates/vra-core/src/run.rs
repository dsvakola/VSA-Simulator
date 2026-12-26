//! Running programs on the boards together with the circuit.
//!
//! Each Arduino Uno or Nano with a program gets its own emulated AVR chip;
//! each Raspberry Pi Pico W with a MicroPython program gets an emulated RP2040;
//! each ESP32 DevKit with an Arduino program (.bin) gets an emulated ESP32,
//! and each ESP8266 NodeMCU an emulated ESP8266.
//! The chips run in small time slices; whenever the pins they drive change,
//! the circuit is solved again and the pin voltages are fed back as inputs
//! (buttons, sensors, analogRead).

use std::collections::BTreeMap;

use crate::avr::{self, Avr, PinOut};
use crate::esp32::{self, Esp32};
use crate::esp8266::{self, Esp8266};
use crate::mcs51::{self, Mcs51};
use crate::pins::{Device, PinBus, Servo, Target};
use crate::project::{self, Project};
use crate::pyhelp::{self, Mistake};
use crate::rp2040::{self, Pico};
use crate::servo::Arm;
use crate::sim::{self, PartState, PinDrive, Screen, SimInput, SimResult};

/// Board kinds that run AVR programs.
pub fn runs_avr(kind: &str) -> bool {
    matches!(
        kind,
        "arduino-uno" | "arduino-uno-smd" | "arduino-nano" | "arduino-mega"
    )
}

/// The chip, header pins and "L" LED pin of an Arduino board.
fn avr_board(kind: &str) -> (&'static avr::Mcu, &'static [AvrPin], (usize, u8)) {
    if kind == "arduino-mega" {
        (&avr::ATMEGA2560, &MEGA_PINS, (1, 7))
    } else {
        (&avr::ATMEGA328P, &UNO_PINS, (0, 5))
    }
}

/// The chip on a development board, from the board kind and its Inspector
/// choice. None for anything that is not a development board.
pub fn dev_chip<'a>(kind: &str, chip: Option<&'a str>) -> Option<&'a str> {
    let pick = |allowed: &[&'static str], default: &'static str| -> &'a str {
        match chip {
            Some(c) if allowed.contains(&c) => c,
            _ => default,
        }
    };
    Some(match kind {
        "dev-8051" => pick(&["at89c51", "at89c52", "at89s51", "at89s52"], "at89s52"),
        "dev-atmega8" => "atmega8",
        "dev-atmega16" => pick(&["atmega16", "atmega32"], "atmega16"),
        "dev-atmega128" => "atmega128",
        _ => return None,
    })
}

/// Bare ATmega chips (ATmega8, ATmega16, ATmega32, ATmega128).
pub fn runs_avr_chip(kind: &str) -> bool {
    avr::chip_mcu(kind).is_some()
}

/// Pins and pin numbers of a bare ATmega chip.
struct BareSpec {
    pins: &'static [AvrPin],
    vcc: &'static str,
    gnd: &'static str,
    xtal1: &'static str,
    xtal2: &'static str,
    /// Pin numbers for messages: VCC, GND, XTAL1, XTAL2, RESET, AVCC.
    nums: [&'static str; 6],
}

/// Header pins of the ATmega development boards: the port pins keep their
/// names; power comes in on 5V and GND.
fn dev_spec(kind: &str) -> &'static BareSpec {
    static M8: BareSpec = BareSpec {
        pins: &M8_PINS,
        vcc: "5V",
        gnd: "GND.1",
        xtal1: "",
        xtal2: "",
        nums: ["", "", "", "", "", ""],
    };
    static M16: BareSpec = BareSpec {
        pins: &M16_PINS,
        vcc: "5V",
        gnd: "GND.1",
        xtal1: "",
        xtal2: "",
        nums: ["", "", "", "", "", ""],
    };
    static M128: BareSpec = BareSpec {
        pins: &M128_PINS,
        vcc: "5V",
        gnd: "GND.1",
        xtal1: "",
        xtal2: "",
        nums: ["", "", "", "", "", ""],
    };
    match kind {
        "atmega8" => &M8,
        "atmega128" => &M128,
        _ => &M16,
    }
}

fn bare_spec(kind: &str) -> &'static BareSpec {
    static M8: BareSpec = BareSpec {
        pins: &M8_PINS,
        vcc: "VCC",
        gnd: "GND.1",
        xtal1: "PB6",
        xtal2: "PB7",
        nums: ["7", "8", "9", "10", "1", "20"],
    };
    static M16: BareSpec = BareSpec {
        pins: &M16_PINS,
        vcc: "VCC",
        gnd: "GND.1",
        xtal1: "XTAL1",
        xtal2: "XTAL2",
        nums: ["10", "11", "13", "12", "9", "30"],
    };
    static M128: BareSpec = BareSpec {
        pins: &M128_PINS,
        vcc: "VCC.1",
        gnd: "GND.1",
        xtal1: "XTAL1",
        xtal2: "XTAL2",
        nums: ["21", "22", "24", "23", "20", "64"],
    };
    match kind {
        "atmega8" => &M8,
        "atmega128" => &M128,
        _ => &M16,
    }
}

/// Port pins of the bare ATmega chips: name, (port, bit), ADC channel.
const M8_PINS: [AvrPin; 22] = [
    ("PB0", Some((0, 0)), None),
    ("PB1", Some((0, 1)), None),
    ("PB2", Some((0, 2)), None),
    ("PB3", Some((0, 3)), None),
    ("PB4", Some((0, 4)), None),
    ("PB5", Some((0, 5)), None),
    ("PB6", Some((0, 6)), None),
    ("PB7", Some((0, 7)), None),
    ("PC0", Some((1, 0)), Some(0)),
    ("PC1", Some((1, 1)), Some(1)),
    ("PC2", Some((1, 2)), Some(2)),
    ("PC3", Some((1, 3)), Some(3)),
    ("PC4", Some((1, 4)), Some(4)),
    ("PC5", Some((1, 5)), Some(5)),
    ("PD0", Some((2, 0)), None),
    ("PD1", Some((2, 1)), None),
    ("PD2", Some((2, 2)), None),
    ("PD3", Some((2, 3)), None),
    ("PD4", Some((2, 4)), None),
    ("PD5", Some((2, 5)), None),
    ("PD6", Some((2, 6)), None),
    ("PD7", Some((2, 7)), None),
];
const M16_PINS: [AvrPin; 32] = [
    ("PA0", Some((0, 0)), Some(0)),
    ("PA1", Some((0, 1)), Some(1)),
    ("PA2", Some((0, 2)), Some(2)),
    ("PA3", Some((0, 3)), Some(3)),
    ("PA4", Some((0, 4)), Some(4)),
    ("PA5", Some((0, 5)), Some(5)),
    ("PA6", Some((0, 6)), Some(6)),
    ("PA7", Some((0, 7)), Some(7)),
    ("PB0", Some((1, 0)), None),
    ("PB1", Some((1, 1)), None),
    ("PB2", Some((1, 2)), None),
    ("PB3", Some((1, 3)), None),
    ("PB4", Some((1, 4)), None),
    ("PB5", Some((1, 5)), None),
    ("PB6", Some((1, 6)), None),
    ("PB7", Some((1, 7)), None),
    ("PC0", Some((2, 0)), None),
    ("PC1", Some((2, 1)), None),
    ("PC2", Some((2, 2)), None),
    ("PC3", Some((2, 3)), None),
    ("PC4", Some((2, 4)), None),
    ("PC5", Some((2, 5)), None),
    ("PC6", Some((2, 6)), None),
    ("PC7", Some((2, 7)), None),
    ("PD0", Some((3, 0)), None),
    ("PD1", Some((3, 1)), None),
    ("PD2", Some((3, 2)), None),
    ("PD3", Some((3, 3)), None),
    ("PD4", Some((3, 4)), None),
    ("PD5", Some((3, 5)), None),
    ("PD6", Some((3, 6)), None),
    ("PD7", Some((3, 7)), None),
];
const M128_PINS: [AvrPin; 53] = [
    ("PA0", Some((0, 0)), None),
    ("PA1", Some((0, 1)), None),
    ("PA2", Some((0, 2)), None),
    ("PA3", Some((0, 3)), None),
    ("PA4", Some((0, 4)), None),
    ("PA5", Some((0, 5)), None),
    ("PA6", Some((0, 6)), None),
    ("PA7", Some((0, 7)), None),
    ("PB0", Some((1, 0)), None),
    ("PB1", Some((1, 1)), None),
    ("PB2", Some((1, 2)), None),
    ("PB3", Some((1, 3)), None),
    ("PB4", Some((1, 4)), None),
    ("PB5", Some((1, 5)), None),
    ("PB6", Some((1, 6)), None),
    ("PB7", Some((1, 7)), None),
    ("PC0", Some((2, 0)), None),
    ("PC1", Some((2, 1)), None),
    ("PC2", Some((2, 2)), None),
    ("PC3", Some((2, 3)), None),
    ("PC4", Some((2, 4)), None),
    ("PC5", Some((2, 5)), None),
    ("PC6", Some((2, 6)), None),
    ("PC7", Some((2, 7)), None),
    ("PD0", Some((3, 0)), None),
    ("PD1", Some((3, 1)), None),
    ("PD2", Some((3, 2)), None),
    ("PD3", Some((3, 3)), None),
    ("PD4", Some((3, 4)), None),
    ("PD5", Some((3, 5)), None),
    ("PD6", Some((3, 6)), None),
    ("PD7", Some((3, 7)), None),
    ("PE0", Some((4, 0)), None),
    ("PE1", Some((4, 1)), None),
    ("PE2", Some((4, 2)), None),
    ("PE3", Some((4, 3)), None),
    ("PE4", Some((4, 4)), None),
    ("PE5", Some((4, 5)), None),
    ("PE6", Some((4, 6)), None),
    ("PE7", Some((4, 7)), None),
    ("PF0", Some((5, 0)), Some(0)),
    ("PF1", Some((5, 1)), Some(1)),
    ("PF2", Some((5, 2)), Some(2)),
    ("PF3", Some((5, 3)), Some(3)),
    ("PF4", Some((5, 4)), Some(4)),
    ("PF5", Some((5, 5)), Some(5)),
    ("PF6", Some((5, 6)), Some(6)),
    ("PF7", Some((5, 7)), Some(7)),
    ("PG0", Some((6, 0)), None),
    ("PG1", Some((6, 1)), None),
    ("PG2", Some((6, 2)), None),
    ("PG3", Some((6, 3)), None),
    ("PG4", Some((6, 4)), None),
];

/// A bare ATmega chip on the breadboard. It runs only when it is wired as
/// the real chip needs: power on VCC and GND, RESET not pulled low, and a
/// crystal on XTAL1 and XTAL2 (unless the internal clock is chosen).
struct Bare {
    spec: &'static BareSpec,
    /// On a development board: crystal, AVCC and the RESET pull-up are on the board.
    dev: bool,
    /// Internal RC clock in Hz, when chosen in the Inspector.
    internal: Option<f64>,
    /// Crystal frequency in Hz, when a crystal is wired to XTAL1 and XTAL2.
    clock: Option<f64>,
    /// Both crystal capacitors are fitted.
    caps: bool,
    vcc: f64,
    powered: bool,
    reset: bool,
    avcc: bool,
}

impl Bare {
    fn hz(&self) -> Option<f64> {
        self.internal.or(self.clock)
    }

    fn running(&self) -> bool {
        self.powered && !self.reset && self.hz().is_some()
    }

    /// Why the chip does not run, for the student.
    fn notice(&self, name: &str) -> Option<String> {
        let [vcc, gnd, x1, x2, rst, avcc] = self.spec.nums;
        if self.dev {
            return self.reset.then(|| {
                format!("The {name} board is held in reset because its RESET pin is low.")
            });
        }
        if !self.powered {
            return Some(format!(
                "The {name} has no power: connect VCC (pin {vcc}) to +5 V and GND (pin {gnd}) to ground."
            ));
        }
        if self.hz().is_none() {
            return Some(format!(
                "The {name} has no clock: put a crystal between XTAL1 (pin {x1}) and XTAL2 (pin {x2}), with a 22 pF capacitor from each of these pins to ground, or choose the internal clock in the Inspector."
            ));
        }
        if self.reset {
            return Some(format!(
                "The {name} is held in reset because RESET (pin {rst}) is low. Release the reset button, or connect RESET to +5 V through a 10 kΩ resistor."
            ));
        }
        if !self.avcc {
            return Some(format!(
                "Tip: connect AVCC (pin {avcc}) to +5 V as on a real {name}; analogRead() reads 0 without it."
            ));
        }
        if self.internal.is_none() && !self.caps {
            return Some(format!(
                "Tip: a real {name} needs a 22 pF capacitor from XTAL1 and from XTAL2 to ground, or the crystal may not start."
            ));
        }
        None
    }
}

/// Board kinds that run MicroPython programs.
pub fn runs_python(kind: &str) -> bool {
    kind == "pico-w"
}

/// Board kinds that run ESP32 programs (Arduino .bin or MicroPython).
pub fn runs_esp32(kind: &str) -> bool {
    kind == "esp32-devkit"
}

/// Board kinds that run ESP8266 programs (Arduino .bin or MicroPython).
pub fn runs_esp8266(kind: &str) -> bool {
    kind == "esp8266-nodemcu"
}

/// Chips of the 8051 family (AT89C51, AT89C52, AT89S51, AT89S52).
pub fn runs_8051(kind: &str) -> bool {
    mcs51::Variant::from_kind(kind).is_some()
}

fn runs_program(kind: &str) -> bool {
    dev_chip(kind, None).is_some()
        || runs_avr(kind)
        || runs_avr_chip(kind)
        || runs_python(kind)
        || runs_esp32(kind)
        || runs_esp8266(kind)
        || runs_8051(kind)
}

/// Port pins of an 8051 chip: name, port, bit.
const MCS51_PINS: [(&str, usize, u8); 32] = {
    const NAMES: [&str; 32] = [
        "P0.0", "P0.1", "P0.2", "P0.3", "P0.4", "P0.5", "P0.6", "P0.7", "P1.0", "P1.1", "P1.2",
        "P1.3", "P1.4", "P1.5", "P1.6", "P1.7", "P2.0", "P2.1", "P2.2", "P2.3", "P2.4", "P2.5",
        "P2.6", "P2.7", "P3.0", "P3.1", "P3.2", "P3.3", "P3.4", "P3.5", "P3.6", "P3.7",
    ];
    let mut v = [("", 0usize, 0u8); 32];
    let mut i = 0;
    while i < 32 {
        v[i] = (NAMES[i], i / 8, (i % 8) as u8);
        i += 1;
    }
    v
};

/// A bare 8051 chip on the breadboard. It runs only when it is wired as the
/// real chip needs: power on VCC and GND, a crystal on XTAL1 and XTAL2, RST
/// low and EA high.
struct Mcs51Run {
    m: Box<Mcs51>,
    /// On a development board: crystal, EA and the reset circuit are on the board.
    dev: bool,
    /// Crystal frequency in Hz, when a crystal is wired to XTAL1 and XTAL2.
    clock: Option<f64>,
    /// Both crystal capacitors are fitted.
    caps: bool,
    vcc: f64,
    powered: bool,
    reset: bool,
    ea: bool,
}

impl Mcs51Run {
    fn running(&self) -> bool {
        self.powered && self.clock.is_some() && !self.reset && self.ea
    }

    /// Why the chip does not run, for the student.
    fn notice(&self) -> Option<String> {
        let name = self.m.variant.name();
        if self.dev {
            return self.reset.then(|| {
                format!("The {name} board is held in reset because its RST pin is high.")
            });
        }
        if !self.powered {
            return Some(format!(
                "The {name} has no power: connect VCC (pin 40) to +5 V and GND (pin 20) to ground."
            ));
        }
        if self.clock.is_none() {
            return Some(format!(
                "The {name} has no clock: put a crystal between XTAL1 (pin 19) and XTAL2 (pin 18), with a 22 pF capacitor from each of these pins to ground."
            ));
        }
        if !self.ea {
            return Some(format!(
                "The {name} does not run its program: connect EA (pin 31) to +5 V so it uses its own flash memory."
            ));
        }
        if self.reset {
            return Some(format!(
                "The {name} is held in reset because RST (pin 9) is high. Release the reset button or connect RST to ground through a resistor."
            ));
        }
        if !self.caps {
            return Some(format!(
                "Tip: a real {name} needs a 22 pF capacitor from XTAL1 and from XTAL2 to ground, or the crystal may not start."
            ));
        }
        None
    }
}

/// The MicroPython firmware the emulated Pico runs (built from the official
/// MicroPython source for this simulator).
static PICO_FIRMWARE: &[u8] = include_bytes!("../firmware/pico-micropython.bin");

/// The official MicroPython firmware for the ESP32 (ESP32_GENERIC, as it is
/// written to flash at 0x1000).
static ESP32_MICROPYTHON: &[u8] = include_bytes!("../firmware/esp32-micropython.bin");

/// The official MicroPython firmware for the ESP8266 (ESP8266_GENERIC). It is
/// not shipped with the program: Espressif's SDK inside it may be used on
/// ESP8266 chips only. The student downloads it from micropython.org once and
/// the app passes it in with [`set_esp8266_micropython`].
static ESP8266_MICROPYTHON: std::sync::RwLock<Option<std::sync::Arc<[u8]>>> =
    std::sync::RwLock::new(None);

/// Shown when MicroPython is needed on the ESP8266 but its firmware is missing.
pub const ESP8266_FIRMWARE_MISSING: &str = "MicroPython on the ESP8266 needs its firmware file, \
     which is not included with VSA Simulator. Download ESP8266_GENERIC (.bin) from \
     micropython.org, then choose File > ESP8266 MicroPython firmware… to add it.";

/// Sets (or clears) the ESP8266 MicroPython firmware. Check it first with
/// [`crate::esp8266::check_micropython`].
pub fn set_esp8266_micropython(image: Option<Vec<u8>>) {
    *ESP8266_MICROPYTHON
        .write()
        .unwrap_or_else(|e| e.into_inner()) = image.map(Into::into);
}

/// True once the ESP8266 MicroPython firmware has been added.
pub fn has_esp8266_micropython() -> bool {
    esp8266_micropython().is_some()
}

fn esp8266_micropython() -> Option<std::sync::Arc<[u8]>> {
    let fw = ESP8266_MICROPYTHON
        .read()
        .unwrap_or_else(|e| e.into_inner())
        .clone();
    // The tests use the developer's own downloaded copy, if it is there.
    #[cfg(test)]
    let fw = fw.or_else(|| {
        std::fs::read(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/firmware/esp8266-micropython.bin"
        ))
        .ok()
        .map(Into::into)
    });
    fw
}

/// True if an ESP32 board's program is a compiled Arduino program (base64 of
/// an ESP32 image) rather than MicroPython source.
fn is_esp_image(program: &str) -> bool {
    !program.contains(char::is_whitespace)
        && esp32::from_base64(program).is_some_and(|b| b.first() == Some(&0xE9))
}

/// A chip running MicroPython.
enum PyBoard {
    Pico(Box<Pico>),
    Esp(Box<Esp32>),
    Esp8266(Box<Esp8266>),
}

impl PyBoard {
    fn send(&mut self, bytes: &[u8]) {
        match self {
            PyBoard::Pico(p) => p.chip.uart_send(bytes),
            PyBoard::Esp(e) => e.sys.io.uart_send(0, bytes),
            PyBoard::Esp8266(e) => e.sys.io.uart_send(bytes),
        }
    }

    fn take_out(&mut self) -> Vec<u8> {
        match self {
            PyBoard::Pico(p) => std::mem::take(&mut p.chip.uart_out),
            PyBoard::Esp(e) => std::mem::take(&mut e.sys.io.serial_out),
            PyBoard::Esp8266(e) => std::mem::take(&mut e.sys.io.serial_out),
        }
    }

    fn has_out(&self) -> bool {
        match self {
            PyBoard::Pico(p) => !p.chip.uart_out.is_empty(),
            PyBoard::Esp(e) => !e.sys.io.serial_out.is_empty(),
            PyBoard::Esp8266(e) => !e.sys.io.serial_out.is_empty(),
        }
    }

    fn chip_fault(&self) -> Option<String> {
        match self {
            PyBoard::Pico(p) => p.fault().map(|f| format!("The Pico stopped: {f}")),
            PyBoard::Esp(e) => e.fault().map(|f| format!("The ESP32 stopped: {f}")),
            PyBoard::Esp8266(e) => e.fault().map(|f| format!("The ESP8266 stopped: {f}")),
        }
    }

    fn run(&mut self, ms: f64) {
        if self.chip_fault().is_some() {
            return;
        }
        match self {
            PyBoard::Pico(p) => p.run((rp2040::SYS_HZ as f64 * ms / 1000.0) as u64),
            PyBoard::Esp(e) => e.run((esp32::CPU_HZ as f64 * ms / 1000.0) as u64),
            PyBoard::Esp8266(e) => e.run((esp8266::CPU_HZ as f64 * ms / 1000.0) as u64),
        }
    }
}

/// An Arduino header pin: name, (port, bit) of a digital pin, ADC channel.
type AvrPin = (&'static str, Option<(usize, u8)>, Option<usize>);

/// Uno and Nano (ports B = 0, C = 1, D = 2). A6 and A7 (Nano) are analog only.
const UNO_PINS: [AvrPin; 22] = [
    ("D0", Some((2, 0)), None),
    ("D1", Some((2, 1)), None),
    ("D2", Some((2, 2)), None),
    ("D3", Some((2, 3)), None),
    ("D4", Some((2, 4)), None),
    ("D5", Some((2, 5)), None),
    ("D6", Some((2, 6)), None),
    ("D7", Some((2, 7)), None),
    ("D8", Some((0, 0)), None),
    ("D9", Some((0, 1)), None),
    ("D10", Some((0, 2)), None),
    ("D11", Some((0, 3)), None),
    ("D12", Some((0, 4)), None),
    ("D13", Some((0, 5)), None),
    ("A0", Some((1, 0)), Some(0)),
    ("A1", Some((1, 1)), Some(1)),
    ("A2", Some((1, 2)), Some(2)),
    ("A3", Some((1, 3)), Some(3)),
    ("A4", Some((1, 4)), Some(4)),
    ("A5", Some((1, 5)), Some(5)),
    ("A6", None, Some(6)),
    ("A7", None, Some(7)),
];

/// Mega 2560 (ports A = 0, B = 1, ... H = 7, J = 8, K = 9, L = 10).
const MEGA_PINS: [AvrPin; 70] = [
    ("D0", Some((4, 0)), None),
    ("D1", Some((4, 1)), None),
    ("D2", Some((4, 4)), None),
    ("D3", Some((4, 5)), None),
    ("D4", Some((6, 5)), None),
    ("D5", Some((4, 3)), None),
    ("D6", Some((7, 3)), None),
    ("D7", Some((7, 4)), None),
    ("D8", Some((7, 5)), None),
    ("D9", Some((7, 6)), None),
    ("D10", Some((1, 4)), None),
    ("D11", Some((1, 5)), None),
    ("D12", Some((1, 6)), None),
    ("D13", Some((1, 7)), None),
    ("D14", Some((8, 1)), None),
    ("D15", Some((8, 0)), None),
    ("D16", Some((7, 1)), None),
    ("D17", Some((7, 0)), None),
    ("D18", Some((3, 3)), None),
    ("D19", Some((3, 2)), None),
    ("D20", Some((3, 1)), None),
    ("D21", Some((3, 0)), None),
    ("D22", Some((0, 0)), None),
    ("D23", Some((0, 1)), None),
    ("D24", Some((0, 2)), None),
    ("D25", Some((0, 3)), None),
    ("D26", Some((0, 4)), None),
    ("D27", Some((0, 5)), None),
    ("D28", Some((0, 6)), None),
    ("D29", Some((0, 7)), None),
    ("D30", Some((2, 7)), None),
    ("D31", Some((2, 6)), None),
    ("D32", Some((2, 5)), None),
    ("D33", Some((2, 4)), None),
    ("D34", Some((2, 3)), None),
    ("D35", Some((2, 2)), None),
    ("D36", Some((2, 1)), None),
    ("D37", Some((2, 0)), None),
    ("D38", Some((3, 7)), None),
    ("D39", Some((6, 2)), None),
    ("D40", Some((6, 1)), None),
    ("D41", Some((6, 0)), None),
    ("D42", Some((10, 7)), None),
    ("D43", Some((10, 6)), None),
    ("D44", Some((10, 5)), None),
    ("D45", Some((10, 4)), None),
    ("D46", Some((10, 3)), None),
    ("D47", Some((10, 2)), None),
    ("D48", Some((10, 1)), None),
    ("D49", Some((10, 0)), None),
    ("D50", Some((1, 3)), None),
    ("D51", Some((1, 2)), None),
    ("D52", Some((1, 1)), None),
    ("D53", Some((1, 0)), None),
    ("A0", Some((5, 0)), Some(0)),
    ("A1", Some((5, 1)), Some(1)),
    ("A2", Some((5, 2)), Some(2)),
    ("A3", Some((5, 3)), Some(3)),
    ("A4", Some((5, 4)), Some(4)),
    ("A5", Some((5, 5)), Some(5)),
    ("A6", Some((5, 6)), Some(6)),
    ("A7", Some((5, 7)), Some(7)),
    ("A8", Some((9, 0)), Some(8)),
    ("A9", Some((9, 1)), Some(9)),
    ("A10", Some((9, 2)), Some(10)),
    ("A11", Some((9, 3)), Some(11)),
    ("A12", Some((9, 4)), Some(12)),
    ("A13", Some((9, 5)), Some(13)),
    ("A14", Some((9, 6)), Some(14)),
    ("A15", Some((9, 7)), Some(15)),
];

/// The Pico's GPIO pins on its header, with the ADC channel where there is one.
const PICO_PINS: [(&str, usize, Option<usize>); 26] = [
    ("GP0", 0, None),
    ("GP1", 1, None),
    ("GP2", 2, None),
    ("GP3", 3, None),
    ("GP4", 4, None),
    ("GP5", 5, None),
    ("GP6", 6, None),
    ("GP7", 7, None),
    ("GP8", 8, None),
    ("GP9", 9, None),
    ("GP10", 10, None),
    ("GP11", 11, None),
    ("GP12", 12, None),
    ("GP13", 13, None),
    ("GP14", 14, None),
    ("GP15", 15, None),
    ("GP16", 16, None),
    ("GP17", 17, None),
    ("GP18", 18, None),
    ("GP19", 19, None),
    ("GP20", 20, None),
    ("GP21", 21, None),
    ("GP22", 22, None),
    ("GP26", 26, Some(0)),
    ("GP27", 27, Some(1)),
    ("GP28", 28, Some(2)),
];

/// The ESP32 DevKit's GPIO pins on its header, with the ADC1 channel where
/// there is one (analogRead works on ADC1 pins).
const ESP32_PINS: [(&str, usize, Option<usize>); 25] = [
    ("D15", 15, None),
    ("D2", 2, None),
    ("D4", 4, None),
    ("RX2", 16, None),
    ("TX2", 17, None),
    ("D5", 5, None),
    ("D18", 18, None),
    ("D19", 19, None),
    ("D21", 21, None),
    ("RX0", 3, None),
    ("TX0", 1, None),
    ("D22", 22, None),
    ("D23", 23, None),
    ("D13", 13, None),
    ("D12", 12, None),
    ("D14", 14, None),
    ("D27", 27, None),
    ("D26", 26, None),
    ("D25", 25, None),
    ("D33", 33, Some(5)),
    ("D32", 32, Some(4)),
    ("D35", 35, Some(7)),
    ("D34", 34, Some(6)),
    ("VN", 39, Some(3)),
    ("VP", 36, Some(0)),
];

/// The DevKit's blue on-board LED.
const ESP32_LED: usize = 2;

/// The NodeMCU's GPIO pins on its header (A0 is the only analog input).
const ESP8266_PINS: [(&str, usize); 11] = [
    ("D0", 16),
    ("D1", 5),
    ("D2", 4),
    ("D3", 0),
    ("D4", 2),
    ("D5", 14),
    ("D6", 12),
    ("D7", 13),
    ("D8", 15),
    ("RX", 3),
    ("TX", 1),
];

/// The ESP-12 module's blue LED, lit when GPIO2 (D4) is low.
const ESP8266_LED: usize = 2;

/// The on-board LED of our Pico firmware (Pin("LED")).
const PICO_LED: usize = 25;

/// A pin state, compared to spot changes cheaply.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Out {
    /// Not driven: -1 pull-down, 0 none, +1 pull-up.
    In(i8),
    /// Driven, as the fraction of time high (0 or 1 unless PWM).
    Level(f64),
}

/// Where a Pico is in running the student's program.
#[derive(Debug, Clone, Copy, PartialEq)]
enum PyStage {
    /// Starting up: waiting for the ">>> " prompt.
    Boot,
    /// Copying driver libraries the program imports onto the board.
    Libs,
    /// Program sent through the raw REPL; waiting for "OK".
    Sent,
    /// The program runs: its output goes to the Serial Monitor.
    Running,
    /// The program ended; MicroPython is printing the error, if any.
    Error,
    /// Finished: the prompt is shown and typed lines go to the REPL.
    Done,
}

/// MicroPython drivers a student would copy onto the board with Thonny:
/// (module name, source, modules it needs).
const PY_LIBS: [(&str, &str, &[&str]); 6] = [
    ("ssd1306", include_str!("../firmware/pylib/ssd1306.py"), &[]),
    ("lcd_api", include_str!("../firmware/pylib/lcd_api.py"), &[]),
    (
        "i2c_lcd",
        include_str!("../firmware/pylib/i2c_lcd.py"),
        &["lcd_api"],
    ),
    (
        "machine_i2c_lcd",
        include_str!("../firmware/pylib/machine_i2c_lcd.py"),
        &["lcd_api"],
    ),
    (
        "esp8266_i2c_lcd",
        include_str!("../firmware/pylib/esp8266_i2c_lcd.py"),
        &["lcd_api"],
    ),
    (
        "pico_i2c_lcd",
        include_str!("../firmware/pylib/pico_i2c_lcd.py"),
        &["lcd_api"],
    ),
];

/// True if the program imports module `name`.
fn imports(code: &str, name: &str) -> bool {
    code.lines().any(|l| {
        let l = l.trim_start();
        let rest = l
            .strip_prefix("import ")
            .or_else(|| l.strip_prefix("from "))
            .unwrap_or("");
        rest.split([',', ' ']).map(str::trim).any(|w| w == name)
    })
}

/// Short programs that write the driver files the student's program
/// imports (empty when it needs none). Each is small, so a board with
/// little memory can run it.
fn library_setup(code: &str) -> Vec<String> {
    let mut need: Vec<&str> = Vec::new();
    for (name, _, deps) in PY_LIBS {
        if imports(code, name) {
            for d in deps.iter().chain([&name]) {
                if !need.contains(d) {
                    need.push(d);
                }
            }
        }
    }
    let mut out = Vec::new();
    for name in need {
        let Some(src) = PY_LIBS.iter().find(|l| l.0 == name).map(|l| l.1) else {
            continue;
        };
        // The file stays open between the pieces (the REPL keeps `f`), so
        // it is written to flash once, when it is closed.
        let mut pieces = Vec::new();
        let mut piece = String::new();
        for line in src.split_inclusive('\n') {
            piece.push_str(line);
            if piece.len() > 1000 {
                pieces.push(std::mem::take(&mut piece));
            }
        }
        pieces.push(piece);
        let last = pieces.len() - 1;
        for (i, piece) in pieces.iter().enumerate() {
            let mut prog = String::new();
            if i == 0 {
                prog.push_str(&format!("f = open('{name}.py', 'w')\n"));
            }
            prog.push_str(&format!("f.write({})\n", py_string(piece)));
            if i == last {
                prog.push_str("f.close()\ndel f\n");
            }
            out.push(prog);
        }
    }
    out
}

/// A Python string literal holding `s`.
fn py_string(s: &str) -> String {
    let mut o = String::from("'");
    for c in s.chars() {
        match c {
            '\\' => o.push_str("\\\\"),
            '\'' => o.push_str("\\'"),
            '\n' => o.push_str("\\n"),
            '\r' => {}
            '\t' => o.push_str("\\t"),
            c if c.is_ascii() && !c.is_ascii_control() => o.push(c),
            c if (c as u32) < 0x1_0000 => o.push_str(&format!("\\u{:04x}", c as u32)),
            c => o.push_str(&format!("\\U{:08x}", c as u32)),
        }
    }
    o.push('\'');
    o
}

struct PyRun {
    board: PyBoard,
    /// Bytes waiting to be typed into the board, a few each millisecond like
    /// a real serial line (MicroPython's input buffer is small).
    outbox: std::collections::VecDeque<u8>,
    code: String,
    stage: PyStage,
    /// Driver files still to be written, one small program each.
    libs: std::collections::VecDeque<String>,
    /// Output not yet looked at.
    pending: Vec<u8>,
    /// Text of the error the program stopped with.
    error: String,
    /// The window knows about that error.
    told: bool,
    banner_skipped: bool,
}

impl PyRun {
    fn new(code: &str, kind: &str) -> Result<Self, String> {
        let board = if runs_esp32(kind) {
            let mut flash = vec![0xFF; 0x1000];
            flash.extend_from_slice(ESP32_MICROPYTHON);
            PyBoard::Esp(Box::new(Esp32::new(&flash)?))
        } else if runs_esp8266(kind) {
            let fw = esp8266_micropython().ok_or(ESP8266_FIRMWARE_MISSING)?;
            PyBoard::Esp8266(Box::new(Esp8266::new(&fw)?))
        } else {
            PyBoard::Pico(Box::new(Pico::new(PICO_FIRMWARE)))
        };
        Ok(PyRun {
            board,
            outbox: Default::default(),
            code: code.replace("\r\n", "\n"),
            stage: PyStage::Boot,
            libs: Default::default(),
            pending: Vec::new(),
            error: String::new(),
            told: false,
            banner_skipped: false,
        })
    }

    fn send(&mut self, bytes: &[u8]) {
        self.outbox.extend(bytes);
    }

    /// Sends the next driver file piece, or the student's program when all
    /// are written.
    fn next_raw_program(&mut self) {
        match self.libs.pop_front() {
            Some(p) => {
                self.outbox.extend(p.as_bytes());
                self.stage = PyStage::Libs;
            }
            None => {
                self.outbox.extend(self.code.clone().as_bytes());
                self.stage = PyStage::Sent;
            }
        }
        self.send(b"\x04");
    }

    /// Runs the board for `ms`, typing up to 32 bytes per millisecond.
    fn run(&mut self, ms: f64) {
        let n = ((ms * 32.0) as usize).max(1).min(self.outbox.len());
        if n > 0 {
            let chunk: Vec<u8> = self.outbox.drain(..n).collect();
            self.board.send(&chunk);
        }
        self.board.run(ms);
    }

    /// Follows the REPL's output and returns the text meant for the student.
    fn take_output(&mut self) -> String {
        let bytes = self.board.take_out();
        self.pending.extend(bytes);
        let mut shown = Vec::new();
        loop {
            match self.stage {
                PyStage::Boot => {
                    let Some(at) = find(&self.pending, b">>> ") else {
                        break;
                    };
                    self.pending.drain(..at + 4);
                    // Raw REPL: Ctrl-C stops anything, Ctrl-A enters raw
                    // mode, then the program and Ctrl-D to run it.
                    self.send(b"\r\x03\x03\x01");
                    self.libs = library_setup(&self.code).into();
                    self.next_raw_program();
                }
                PyStage::Libs => {
                    // "OK", the output, Ctrl-D, any error, Ctrl-D, then the
                    // raw prompt ">": the files are written.
                    let Some(ok) = find(&self.pending, b"OK") else {
                        break;
                    };
                    let ends: Vec<usize> = self.pending[ok..]
                        .iter()
                        .enumerate()
                        .filter(|(_, &b)| b == 4)
                        .map(|(i, _)| ok + i)
                        .take(2)
                        .collect();
                    if ends.len() < 2 || self.pending.len() <= ends[1] + 1 {
                        break;
                    }
                    // Keep the ">" prompt: the next program's "OK" follows it.
                    self.pending.drain(..ends[1] + 1);
                    self.next_raw_program();
                }
                PyStage::Sent => {
                    let Some(at) = find(&self.pending, b">OK") else {
                        break;
                    };
                    self.pending.drain(..at + 3);
                    self.stage = PyStage::Running;
                }
                PyStage::Running => match self.pending.iter().position(|&b| b == 4) {
                    Some(at) => {
                        shown.extend(self.pending.drain(..at));
                        self.pending.remove(0);
                        self.stage = PyStage::Error;
                    }
                    None => {
                        shown.append(&mut self.pending);
                        break;
                    }
                },
                PyStage::Error => {
                    let Some(at) = self.pending.iter().position(|&b| b == 4) else {
                        break;
                    };
                    let err: Vec<u8> = self.pending.drain(..at).collect();
                    self.pending.drain(..1);
                    self.error = String::from_utf8_lossy(&err).trim().to_string();
                    if !self.error.is_empty() {
                        shown.extend(err);
                    }
                    if shown.last().is_some_and(|&b| b != b'\n') {
                        shown.push(b'\n');
                    }
                    shown.extend(b"--- Program ended ---\n");
                    // Back to the normal prompt (Ctrl-B) so the student can type.
                    self.send(b"\x02");
                    self.stage = PyStage::Done;
                }
                PyStage::Done => {
                    // Skip the banner that Ctrl-B prints; keep the prompt.
                    if !self.banner_skipped {
                        let Some(at) = find(&self.pending, b"information.\r\n") else {
                            break;
                        };
                        self.pending.drain(..at + 14);
                        self.banner_skipped = true;
                    }
                    shown.append(&mut self.pending);
                    break;
                }
            }
        }
        String::from_utf8_lossy(&shown).replace('\r', "")
    }

    /// The mistake that stopped the program, once.
    fn take_mistake(&mut self, kind: &str) -> Option<Mistake> {
        if self.stage != PyStage::Done || self.told {
            return None;
        }
        self.told = true;
        pyhelp::explain(&self.error, &self.code, kind)
    }
}

/// Looks for mistakes in the way a MicroPython program is written, without
/// running it. A Pico reads it for every board: the language is the same.
pub fn check_python(code: &str, kind: &str) -> Result<Option<Mistake>, String> {
    let code = code.replace("\r\n", "\n");
    let reader = format!("compile({}, '<stdin>', 'exec')", py_string(&code));
    let mut run = PyRun::new(&reader, "pico-w")?;
    // Enough time to type 100 kB into the board.
    for _ in 0..800 {
        run.run(5.0);
        run.take_output();
        if run.stage == PyStage::Done {
            return Ok(pyhelp::explain(&run.error, &code, kind));
        }
    }
    Err("The code could not be checked. Press Simulate to run it.".into())
}

fn find(hay: &[u8], needle: &[u8]) -> Option<usize> {
    hay.windows(needle.len()).position(|w| w == needle)
}

enum Chip {
    /// An Arduino board (no `Bare`) or a bare ATmega chip.
    Avr(Box<Avr>, &'static [AvrPin], (usize, u8), Option<Box<Bare>>),
    Py(PyRun),
    Esp(Box<Esp32>),
    Esp8266(Box<Esp8266>),
    Mcs51(Mcs51Run),
}

struct BoardRun {
    id: String,
    /// The chip's kind (the chip chosen on a development board).
    kind: String,
    /// The program text, to notice when it is replaced.
    program: String,
    chip: Chip,
    /// Pin drives at the last solve.
    drives: BTreeMap<String, PinDrive>,
    /// Pin states at the last solve, a cheap way to spot changes.
    outs: Vec<Out>,
    /// Time since the last serial output, for the TX light.
    tx_ms: f64,
    /// Program time when this chip started, to tell its own clock.
    start_ms: f64,
    /// Shift register outputs and display contents at the last solve.
    parts_sig: Vec<u32>,
    /// The arms of the servos on this board.
    arms: BTreeMap<String, Arm>,
    /// The header pin each servo's signal wire goes to.
    servo_pins: BTreeMap<String, String>,
    /// Unfinished lines from Serial1 to Serial3 (Mega).
    aux_lines: [String; 3],
    /// Finished Serial1 to Serial3 lines waiting for Serial to end its line.
    aux_ready: String,
    aux_held: u32,
    /// Serial's last text did not end a line.
    mid_line: bool,
}

impl BoardRun {
    /// `kind` is the chip's kind; `dev` when it sits on a development board.
    fn new(id: &str, kind: &str, program: &str, dev: bool) -> Result<Self, String> {
        let chip = if runs_python(kind)
            || ((runs_esp32(kind) || runs_esp8266(kind)) && !is_esp_image(program))
        {
            Chip::Py(PyRun::new(program, kind)?)
        } else if runs_esp32(kind) {
            let image = esp32::from_base64(program)
                .ok_or("The ESP32 program in this project is damaged. Load the .bin file again.")?;
            Chip::Esp(Box::new(Esp32::new(&image)?))
        } else if runs_esp8266(kind) {
            let image = esp32::from_base64(program).ok_or(
                "The ESP8266 program in this project is damaged. Load the .bin file again.",
            )?;
            Chip::Esp8266(Box::new(Esp8266::new(&image)?))
        } else if let Some(variant) = mcs51::Variant::from_kind(kind) {
            let code = mcs51::parse_hex(program, variant)?;
            Chip::Mcs51(Mcs51Run {
                m: Box::new(Mcs51::new(variant, code, 11_059_200.0)),
                dev,
                clock: None,
                caps: false,
                vcc: 0.0,
                powered: false,
                reset: false,
                ea: false,
            })
        } else if let Some(mcu) = avr::chip_mcu(kind) {
            let spec = if dev { dev_spec(kind) } else { bare_spec(kind) };
            Chip::Avr(
                Box::new(Avr::new(avr::parse_hex(program, mcu)?, mcu)),
                spec.pins,
                (99, 0),
                Some(Box::new(Bare {
                    spec,
                    dev,
                    internal: None,
                    clock: None,
                    caps: false,
                    vcc: 0.0,
                    powered: false,
                    reset: false,
                    avcc: false,
                })),
            )
        } else {
            let (mcu, pins, led) = avr_board(kind);
            Chip::Avr(
                Box::new(Avr::new(avr::parse_hex(program, mcu)?, mcu)),
                pins,
                led,
                None,
            )
        };
        Ok(BoardRun {
            id: id.to_string(),
            kind: kind.to_string(),
            program: program.to_string(),
            chip,
            drives: BTreeMap::new(),
            outs: Vec::new(),
            tx_ms: 1e9,
            start_ms: 0.0,
            parts_sig: Vec::new(),
            arms: BTreeMap::new(),
            servo_pins: BTreeMap::new(),
            aux_lines: Default::default(),
            aux_ready: String::new(),
            aux_held: 0,
            mid_line: false,
        })
    }

    fn run(&mut self, ms: f64) {
        match &mut self.chip {
            Chip::Avr(a, _, _, bare) => {
                if let Some(b) = bare {
                    if !b.running() {
                        return;
                    }
                    a.clock_hz = b.hz().unwrap_or(16e6) as u64;
                }
                if a.fault.is_none() {
                    a.run((a.clock_hz as f64 * ms / 1000.0) as u64);
                }
            }
            Chip::Py(p) => p.run(ms),
            Chip::Mcs51(r) => {
                if r.running() && r.m.fault.is_none() {
                    r.m.run_ms(ms);
                }
            }
            Chip::Esp(e) => {
                if e.fault().is_none() {
                    e.run((esp32::CPU_HZ as f64 * ms / 1000.0) as u64);
                }
            }
            Chip::Esp8266(e) => {
                if e.fault().is_none() {
                    e.run((esp8266::CPU_HZ as f64 * ms / 1000.0) as u64);
                }
            }
        }
    }

    /// New serial text since the last call.
    fn take_serial(&mut self) -> String {
        match &mut self.chip {
            Chip::Avr(a, ..) => {
                let mut text = String::from_utf8_lossy(&a.serial_out).into_owned();
                a.serial_out.clear();
                // Serial1 to Serial3 of the Mega: whole lines, marked with the port.
                for (n, out) in a.aux_out.iter_mut().enumerate() {
                    if out.is_empty() {
                        continue;
                    }
                    let line = &mut self.aux_lines[n];
                    line.push_str(&String::from_utf8_lossy(out));
                    out.clear();
                    while let Some(end) = line.find('\n') {
                        let one: String = line.drain(..=end).collect();
                        let one = one.trim_end();
                        self.aux_ready
                            .push_str(&format!("[Serial{}] {one}\n", n + 1));
                    }
                    if line.len() > 200 {
                        self.aux_ready
                            .push_str(&format!("[Serial{}] {line}\n", n + 1));
                        line.clear();
                    }
                }
                let mid = if text.is_empty() {
                    self.mid_line
                } else {
                    !text.ends_with('\n')
                };
                if !self.aux_ready.is_empty() {
                    // Put them between Serial's lines, never inside one.
                    let aux = std::mem::take(&mut self.aux_ready);
                    if !mid {
                        text.push_str(&aux);
                        self.aux_held = 0;
                    } else if let Some(end) = text.rfind('\n') {
                        text.insert_str(end + 1, &aux);
                        self.aux_held = 0;
                    } else if self.aux_held > 20 {
                        text.push('\n');
                        text.push_str(&aux);
                        self.aux_held = 0;
                        self.mid_line = false;
                        return text;
                    } else {
                        self.aux_ready = aux;
                        self.aux_held += 1;
                    }
                }
                self.mid_line = mid;
                text
            }
            Chip::Py(p) => p.take_output(),
            Chip::Mcs51(r) => {
                let text = String::from_utf8_lossy(&r.m.serial_out).into_owned();
                r.m.serial_out.clear();
                text
            }
            Chip::Esp(e) => {
                let text = String::from_utf8_lossy(&e.sys.io.serial_out).into_owned();
                e.sys.io.serial_out.clear();
                text
            }
            Chip::Esp8266(e) => {
                let text = String::from_utf8_lossy(&e.sys.io.serial_out).into_owned();
                e.sys.io.serial_out.clear();
                text
            }
        }
    }

    fn has_serial(&self) -> bool {
        match &self.chip {
            Chip::Avr(a, ..) => !a.serial_out.is_empty(),
            Chip::Mcs51(r) => !r.m.serial_out.is_empty(),
            Chip::Py(p) => p.board.has_out(),
            Chip::Esp(e) => !e.sys.io.serial_out.is_empty(),
            Chip::Esp8266(e) => !e.sys.io.serial_out.is_empty(),
        }
    }

    fn fault(&self) -> Option<String> {
        match &self.chip {
            Chip::Avr(a, ..) => a.fault.clone(),
            Chip::Mcs51(r) => {
                r.m.fault
                    .as_ref()
                    .map(|f| format!("The {} stopped: {f}", r.m.variant.name()))
            }
            Chip::Py(p) => p.board.chip_fault(),
            Chip::Esp(e) => e.fault(),
            Chip::Esp8266(e) => e.fault(),
        }
    }

    /// The mistake that stopped a MicroPython program, once.
    fn take_mistake(&mut self) -> Option<Mistake> {
        match &mut self.chip {
            Chip::Py(p) => p.take_mistake(&self.kind),
            _ => None,
        }
    }

    fn send_serial(&mut self, text: &str) {
        match &mut self.chip {
            Chip::Avr(a, ..) => a.serial_send(text.as_bytes()),
            Chip::Mcs51(r) => r.m.serial_send(text.as_bytes()),
            Chip::Py(p) => {
                // MicroPython reads lines ending in Enter (CR).
                let t = text.replace("\r\n", "\r").replace('\n', "\r");
                p.send(t.as_bytes());
            }
            Chip::Esp(e) => e.sys.io.uart_send(0, text.as_bytes()),
            Chip::Esp8266(e) => e.sys.io.uart_send(text.as_bytes()),
        }
    }

    /// The emulated ESP8266, whatever program it runs.
    fn esp8266(&self) -> Option<&Esp8266> {
        match &self.chip {
            Chip::Esp8266(e) => Some(e),
            Chip::Py(PyRun {
                board: PyBoard::Esp8266(e),
                ..
            }) => Some(e),
            _ => None,
        }
    }

    fn esp8266_mut(&mut self) -> Option<&mut Esp8266> {
        match &mut self.chip {
            Chip::Esp8266(e) => Some(e),
            Chip::Py(PyRun {
                board: PyBoard::Esp8266(e),
                ..
            }) => Some(e),
            _ => None,
        }
    }

    /// The emulated ESP32, whatever program it runs.
    fn esp(&self) -> Option<&Esp32> {
        match &self.chip {
            Chip::Esp(e) => Some(e),
            Chip::Py(PyRun {
                board: PyBoard::Esp(e),
                ..
            }) => Some(e),
            _ => None,
        }
    }

    fn esp_mut(&mut self) -> Option<&mut Esp32> {
        match &mut self.chip {
            Chip::Esp(e) => Some(e),
            Chip::Py(PyRun {
                board: PyBoard::Esp(e),
                ..
            }) => Some(e),
            _ => None,
        }
    }

    /// The chip's own number for a header pin: GPIO number, or port * 8 +
    /// bit on the AVR.
    fn chip_pin(&self, name: &str) -> Option<u8> {
        if self.esp().is_some() {
            return ESP32_PINS.iter().find(|p| p.0 == name).map(|p| p.1 as u8);
        }
        if self.esp8266().is_some() {
            return ESP8266_PINS.iter().find(|p| p.0 == name).map(|p| p.1 as u8);
        }
        match &self.chip {
            Chip::Avr(_, pins, ..) => {
                let (port, bit) = pins.iter().find(|p| p.0 == name)?.1?;
                Some(port as u8 * 8 + bit)
            }
            Chip::Mcs51(_) => {
                let &(_, port, bit) = MCS51_PINS.iter().find(|p| p.0 == name)?;
                Some(port as u8 * 8 + bit)
            }
            Chip::Py(PyRun {
                board: PyBoard::Pico(_),
                ..
            }) => PICO_PINS.iter().find(|p| p.0 == name).map(|p| p.1 as u8),
            _ => None,
        }
    }

    /// What the chip drives on a header pin (for servos on hardware PWM).
    fn pin_state(&self, name: &str) -> Option<Out> {
        let g = self.chip_pin(name)? as usize;
        let conv = |o: esp32::PinOut| match o {
            esp32::PinOut::Pwm(d) => Out::Level(d),
            esp32::PinOut::Digital(h) => Out::Level(f64::from(u8::from(h))),
            esp32::PinOut::Input { pull } => Out::In(pull),
        };
        if let Some(e) = self.esp() {
            return Some(conv(e.sys.io.pin_out(g)));
        }
        if let Some(e) = self.esp8266() {
            return Some(conv(e.sys.io.pin_out(g)));
        }
        match &self.chip {
            Chip::Avr(a, ..) => Some(match a.pin_out(g / 8, (g % 8) as u8) {
                PinOut::Pwm(d) => Out::Level(d),
                PinOut::Digital(h) => Out::Level(f64::from(u8::from(h))),
                PinOut::Input { pullup } => Out::In(i8::from(pullup)),
            }),
            Chip::Mcs51(r) => Some(mcs51_out(r, g / 8, (g % 8) as u8)),
            Chip::Py(PyRun {
                board: PyBoard::Pico(p),
                ..
            }) => Some(match p.chip.pin_out(g) {
                rp2040::PinOut::Pwm(d) => Out::Level(d),
                rp2040::PinOut::Digital(h) => Out::Level(f64::from(u8::from(h))),
                rp2040::PinOut::Input { pull } => Out::In(pull),
            }),
            _ => None,
        }
    }

    /// The chip's pin bus, for parts with exact pin timing.
    fn bus(&self) -> Option<&PinBus> {
        if let Some(e) = self.esp() {
            return Some(&e.sys.io.bus);
        }
        if let Some(e) = self.esp8266() {
            return Some(&e.sys.io.bus);
        }
        match &self.chip {
            Chip::Avr(a, ..) => Some(&a.bus),
            Chip::Mcs51(r) => Some(&r.m.bus),
            Chip::Py(PyRun {
                board: PyBoard::Pico(p),
                ..
            }) => Some(&p.chip.bus),
            _ => None,
        }
    }

    fn bus_mut(&mut self) -> Option<&mut PinBus> {
        if self.esp().is_some() {
            return self.esp_mut().map(|e| &mut e.sys.io.bus);
        }
        if self.esp8266().is_some() {
            return self.esp8266_mut().map(|e| &mut e.sys.io.bus);
        }
        match &mut self.chip {
            Chip::Avr(a, ..) => Some(&mut a.bus),
            Chip::Mcs51(r) => Some(&mut r.m.bus),
            Chip::Py(PyRun {
                board: PyBoard::Pico(p),
                ..
            }) => Some(&mut p.chip.bus),
            _ => None,
        }
    }

    /// Shift register outputs and display contents, to notice changes.
    /// Servo arms are not among them: they turn without a change in the
    /// circuit (see `turn_arms`).
    fn parts_sig(&self) -> Vec<u32> {
        let Some(bus) = self.bus() else {
            return Vec::new();
        };
        bus.devices
            .iter()
            .map(|(_, d)| match d {
                Device::Servo(_) => 0,
                Device::Shift595(r) => u32::from(r.latch),
                Device::Sonar(_) => 0,
                Device::I2c(i) => i.target.rev(),
                Device::Dht(_) => 0,
                Device::LcdPar(l) => l.lcd.rev,
            })
            .collect()
    }

    /// The angle a servo is told to go to, from its last control pulse
    /// (544 µs = 0°, 2400 µs = 180°, as the Arduino Servo library), or from
    /// the pin's PWM at 50 Hz. None when it gets no pulses.
    fn servo_target(&self, id: &str, s: &Servo, now_ms: f64) -> Option<f64> {
        let chip_ms = now_ms - self.start_ms;
        let from_pulse = |us: f64| ((us - 544.0) / (2400.0 - 544.0) * 180.0).clamp(0.0, 180.0);
        if s.pulse_at / 1000.0 > chip_ms - 100.0 {
            return Some(from_pulse(s.pulse_us));
        }
        let name = self.servo_pins.get(id);
        if let Some(Out::Level(d)) = name.and_then(|n| self.pin_state(n)) {
            let us = d * 20_000.0;
            if (400.0..3000.0).contains(&us) {
                return Some(from_pulse(us));
            }
        }
        None
    }

    /// Turns the servo arms for `ms` milliseconds towards their angles.
    fn turn_arms(&mut self, ms: f64, now_ms: f64) {
        let targets: Vec<(String, Option<f64>)> = self
            .bus()
            .into_iter()
            .flat_map(|bus| &bus.devices)
            .filter_map(|(id, d)| match d {
                Device::Servo(s) => Some((id.clone(), self.servo_target(id, s, now_ms))),
                _ => None,
            })
            .collect();
        for (id, to) in targets {
            self.arms.entry(id).or_default().turn(to, ms);
        }
    }

    /// The state of every I/O pin, with PWM rounded so a steady PWM does not
    /// count as a change. Checked every millisecond, so it avoids strings.
    /// True while the Pico's ADC waits for a fresh solve (see `adc_stale`).
    fn adc_waiting(&self) -> bool {
        matches!(&self.chip, Chip::Py(PyRun { board: PyBoard::Pico(p), .. }) if p.chip.adc_stale)
    }

    fn outs(&self) -> Vec<Out> {
        let round = |d: f64| (d * 100.0).round() / 100.0;
        if let Some(e) = self.esp() {
            return ESP32_PINS
                .iter()
                .map(|&(_, g, _)| match e.sys.io.pin_out(g) {
                    esp32::PinOut::Pwm(d) => Out::Level(round(d)),
                    esp32::PinOut::Digital(h) => Out::Level(f64::from(u8::from(h))),
                    esp32::PinOut::Input { pull } => Out::In(pull),
                })
                .collect();
        }
        if let Some(e) = self.esp8266() {
            return ESP8266_PINS
                .iter()
                .map(|&(_, g)| match e.sys.io.pin_out(g) {
                    esp32::PinOut::Pwm(d) => Out::Level(round(d)),
                    esp32::PinOut::Digital(h) => Out::Level(f64::from(u8::from(h))),
                    esp32::PinOut::Input { pull } => Out::In(pull),
                })
                .collect();
        }
        match &self.chip {
            Chip::Avr(a, pins, _, bare) => {
                let off = bare.as_ref().is_some_and(|b| !b.powered);
                pins.iter()
                    .filter_map(|p| p.1)
                    .map(|(port, bit)| match a.pin_out(port, bit) {
                        _ if off => Out::In(0),
                        PinOut::Pwm(d) => Out::Level(round(d)),
                        PinOut::Digital(h) => Out::Level(f64::from(u8::from(h))),
                        PinOut::Input { pullup } => Out::In(i8::from(pullup)),
                    })
                    .collect()
            }
            Chip::Mcs51(r) => MCS51_PINS
                .iter()
                .map(|&(_, port, bit)| mcs51_out(r, port, bit))
                .collect(),
            Chip::Py(PyRun {
                board: PyBoard::Pico(pico),
                ..
            }) => PICO_PINS
                .iter()
                .map(|&(_, gp, _)| gp)
                .chain([PICO_LED])
                .map(|gp| match pico.chip.pin_out(gp) {
                    rp2040::PinOut::Pwm(d) => Out::Level(round(d)),
                    rp2040::PinOut::Digital(h) => Out::Level(f64::from(u8::from(h))),
                    rp2040::PinOut::Input { pull } => Out::In(pull),
                })
                .collect(),
            _ => Vec::new(),
        }
    }

    /// What each I/O pin drives into the circuit.
    fn drives(&self) -> BTreeMap<String, PinDrive> {
        let mut m = BTreeMap::new();
        let esp = self.esp().is_some();
        let esp8266 = self.esp8266().is_some();
        let (names, high, out_ohms, pull_ohms): (Vec<&str>, f64, f64, f64) = match &self.chip {
            _ if esp => (
                ESP32_PINS.iter().map(|p| p.0).collect(),
                3.3,
                40.0,
                45_000.0,
            ),
            _ if esp8266 => (
                ESP8266_PINS.iter().map(|p| p.0).collect(),
                3.3,
                40.0,
                45_000.0,
            ),
            Chip::Avr(_, pins, _, bare) => (
                pins.iter().filter(|p| p.1.is_some()).map(|p| p.0).collect(),
                bare.as_ref().map_or(5.0, |b| b.vcc),
                25.0,
                35_000.0,
            ),
            // 8051 ports are quasi-bidirectional: a strong pull down, and only
            // a weak pull-up for a 1 (port 0 has none at all).
            Chip::Mcs51(r) => (
                MCS51_PINS.iter().map(|p| p.0).collect(),
                r.vcc,
                40.0,
                50_000.0,
            ),
            _ => (PICO_PINS.iter().map(|p| p.0).collect(), 3.3, 40.0, 50_000.0),
        };
        for (name, out) in names.iter().zip(self.outs()) {
            let d = match out {
                Out::Level(l) => PinDrive {
                    volts: (high * l * 100.0).round() / 100.0,
                    ohms: out_ohms,
                },
                Out::In(1) => PinDrive {
                    volts: high,
                    ohms: pull_ohms,
                },
                Out::In(-1) => PinDrive {
                    volts: 0.0,
                    ohms: pull_ohms,
                },
                Out::In(_) => continue,
            };
            m.insert(format!("{}:{name}", self.id), d);
        }
        // Development boards: the reset resistor on the board (10 kΩ to +5 V
        // for an ATmega, 8.2 kΩ to ground for an 8051).
        match &self.chip {
            Chip::Avr(_, _, _, Some(b)) if b.dev => {
                m.insert(
                    format!("{}:RESET", self.id),
                    PinDrive {
                        volts: b.vcc,
                        ohms: 10_000.0,
                    },
                );
            }
            Chip::Mcs51(r) if r.dev => {
                m.insert(
                    format!("{}:RST", self.id),
                    PinDrive {
                        volts: 0.0,
                        ohms: 8_200.0,
                    },
                );
            }
            _ => {}
        }
        m
    }

    /// Feeds the solved pin voltages back into the chip and returns the
    /// level of the on-board LED.
    fn read_pins(&mut self, pins: &BTreeMap<String, f64>) -> f64 {
        let id = self.id.clone();
        let v = |name: &str| pins.get(&format!("{id}:{name}")).copied();
        if let Some(e) = self.esp_mut() {
            let io = &mut e.sys.io;
            for &(name, g, adc) in &ESP32_PINS {
                // A pin left unconnected reads its pull (or low).
                match v(name) {
                    Some(v) => {
                        io.ext_drive |= 1 << g;
                        if v > 1.65 {
                            io.ext_in |= 1 << g;
                        } else {
                            io.ext_in &= !(1 << g);
                        }
                        if let Some(ch) = adc {
                            io.adc1[ch] = ((v / 3.3) * 4095.0).round().clamp(0.0, 4095.0) as u16;
                        }
                    }
                    None => io.ext_drive &= !(1 << g),
                }
            }
            io.levels_set();
            return match io.pin_out(ESP32_LED) {
                esp32::PinOut::Digital(true) => 1.0,
                esp32::PinOut::Pwm(d) => d,
                _ => 0.0,
            };
        }
        if let Some(e) = self.esp8266_mut() {
            let io = &mut e.sys.io;
            for &(name, g) in &ESP8266_PINS {
                match v(name) {
                    Some(v) => {
                        io.ext_drive |= 1 << g;
                        if v > 1.65 {
                            io.ext_in |= 1 << g;
                        } else {
                            io.ext_in &= !(1 << g);
                        }
                    }
                    None => io.ext_drive &= !(1 << g),
                }
            }
            io.levels_set();
            // The NodeMCU divides A0 so that 3.2 V reads as full scale.
            if let Some(v) = v("A0") {
                io.adc = ((v / 3.2) * 1023.0).round().clamp(0.0, 1023.0) as u16;
            }
            // The module's LED is wired from 3.3 V to GPIO2: lit when low.
            return match io.pin_out(ESP8266_LED) {
                esp32::PinOut::Digital(false) => 1.0,
                esp32::PinOut::Pwm(d) => 1.0 - d,
                _ => 0.0,
            };
        }
        match &mut self.chip {
            Chip::Avr(a, pins, _, Some(b)) => {
                let gnd = v(b.spec.gnd).unwrap_or(0.0);
                let rel = |name: &str| v(name).map(|x| x - gnd);
                let vcc = rel(b.spec.vcc).unwrap_or(0.0);
                let powered = (2.7..=6.0).contains(&vcc) && v(b.spec.gnd).is_some();
                if b.powered && !powered {
                    a.reset();
                }
                b.powered = powered;
                b.vcc = if powered { vcc } else { 0.0 };
                // RESET has an internal pull-up: low (below 0.3 VCC) resets.
                let was_reset = b.reset;
                b.reset = powered && rel("RESET").is_some_and(|x| x < 0.3 * vcc);
                if b.reset && !was_reset {
                    a.reset();
                }
                b.avcc = powered && (b.dev || rel("AVCC").is_some_and(|x| (x - vcc).abs() < 0.6));
                for &(name, port, adc) in pins.iter() {
                    let Some(x) = rel(name) else {
                        continue;
                    };
                    if let Some((port, bit)) = port {
                        a.set_input(port, bit, x > 0.5 * vcc);
                    }
                    if let Some(ch) = adc {
                        a.adc[ch] = if b.avcc {
                            ((x / vcc) * 1023.0).round().clamp(0.0, 1023.0) as u16
                        } else {
                            0
                        };
                    }
                }
                0.0
            }
            Chip::Avr(a, pins, led, None) => {
                for &(name, port, adc) in pins.iter() {
                    let Some(v) = v(name) else {
                        continue;
                    };
                    if let Some((port, bit)) = port {
                        a.set_input(port, bit, v > 2.5);
                    }
                    if let Some(ch) = adc {
                        a.adc[ch] = ((v / 5.0) * 1023.0).round().clamp(0.0, 1023.0) as u16;
                    }
                }
                match a.pin_out(led.0, led.1) {
                    PinOut::Digital(true) => 1.0,
                    PinOut::Pwm(d) => d,
                    _ => 0.0,
                }
            }
            Chip::Mcs51(r) => {
                // A development board takes 5V and GND on its header.
                let (vcc_pin, gnd_pin) = if r.dev {
                    ("5V", "GND.1")
                } else {
                    ("VCC", "GND")
                };
                let gnd = v(gnd_pin).unwrap_or(0.0);
                let rel = |name: &str| v(name).map(|x| x - gnd);
                let vcc = rel(vcc_pin).unwrap_or(0.0);
                let powered = (4.0..=6.6).contains(&vcc) && v(gnd_pin).is_some();
                // Pins solved while the chip was still without power carry no
                // pull-ups of its own: do not mistake them for real low levels.
                let first_power = powered && !r.powered;
                if r.powered && !powered {
                    r.m.power_off();
                }
                r.powered = powered;
                r.vcc = if powered { vcc } else { 0.0 };
                // RST has an internal pull-down; EA has no pull and must be wired.
                r.reset = powered && rel("RST").is_some_and(|x| x > 0.6 * vcc);
                r.ea = powered && (r.dev || rel("EA").is_some_and(|x| x > 0.6 * vcc));
                if r.reset {
                    r.m.reset();
                }
                for &(name, port, bit) in &MCS51_PINS {
                    // TTL input levels: high above about 1.9 V. An open pin reads 1.
                    // A pin the chip pulls low itself says nothing about the
                    // circuit: count it as high, so that it reads back its
                    // latch once the program writes a 1 (until the next solve).
                    let own_low = r.m.pin_out(port, bit) == mcs51::PinOut::Low;
                    let high =
                        own_low || first_power || rel(name).is_none_or(|x| x > 0.2 * vcc + 0.9);
                    r.m.set_input(port, bit, high);
                }
                0.0
            }
            Chip::Py(PyRun {
                board: PyBoard::Pico(pico),
                ..
            }) => {
                let chip = &mut pico.chip;
                for &(name, gp, adc) in &PICO_PINS {
                    // A pin left unconnected reads its pull (or low).
                    let level = match v(name) {
                        Some(v) => v > 1.65,
                        None => matches!(chip.pin_out(gp), rp2040::PinOut::Input { pull: 1 }),
                    };
                    if level {
                        chip.ext_in |= 1 << gp;
                    } else {
                        chip.ext_in &= !(1 << gp);
                    }
                    if let (Some(ch), Some(v)) = (adc, v(name)) {
                        chip.adc[ch] = ((v / 3.3) * 4095.0).round().clamp(0.0, 4095.0) as u16;
                    }
                }
                chip.levels_set();
                chip.adc_stale = false;
                match chip.pin_out(PICO_LED) {
                    rp2040::PinOut::Digital(true) => 1.0,
                    rp2040::PinOut::Pwm(d) => d,
                    _ => 0.0,
                }
            }
            _ => 0.0,
        }
    }
}

/// What an 8051 drives on a port pin: nothing at all while it has no power.
fn mcs51_out(r: &Mcs51Run, port: usize, bit: u8) -> Out {
    if !r.powered {
        return Out::In(0);
    }
    match r.m.pin_out(port, bit) {
        mcs51::PinOut::Low => Out::Level(0.0),
        mcs51::PinOut::PullUp => Out::In(1),
        mcs51::PinOut::Float => Out::In(0),
    }
}

/// Output of one step for the window.
#[derive(Debug, Clone, Default, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RunOutput {
    /// New circuit state, when something changed.
    pub result: Option<SimResult>,
    /// New Serial text from each board, by part id.
    pub serial: BTreeMap<String, String>,
    /// Program time in milliseconds.
    pub ms: f64,
    /// A program stopped with a problem.
    pub faults: Vec<String>,
    /// New mistakes that stopped MicroPython programs, by part id.
    pub mistakes: BTreeMap<String, Mistake>,
}

/// Finds the servos, ultrasonic sensors and shift registers wired to each
/// board's pins and gives them to that board's chip.
/// An I2C address written as "0x27", "27h" or "39".
fn parse_address(text: &str) -> Option<u8> {
    let t = text.trim().to_ascii_lowercase();
    let v = if let Some(h) = t.strip_prefix("0x") {
        u8::from_str_radix(h, 16).ok()?
    } else if let Some(h) = t.strip_suffix('h') {
        u8::from_str_radix(h, 16).ok()?
    } else {
        t.parse().ok()?
    };
    (v < 0x80).then_some(v)
}

/// What an I2C display shows, for the app to draw.
fn screen_of(t: &Target) -> Screen {
    match t {
        Target::Lcd(l) => Screen {
            cells: l.cells(),
            cgram: l.cgram.to_vec(),
            cursor: l.cursor_cell(),
            light: l.backlight(),
            contrast: if l.display_on { 255 } else { 0 },
            ..Screen::default()
        },
        Target::Oled(o) => Screen {
            light: o.on,
            pixels: esp32::to_base64(&o.picture()),
            contrast: o.contrast,
            ..Screen::default()
        },
    }
}

/// What a 16x2 LCD wired straight to the chip shows. The contrast comes from
/// the voltage on V0: near ground the characters are dark and clear, near
/// VDD they fade away. `backlight` is how brightly its LED (A, K) lights.
fn parallel_screen(
    l: &crate::pins::LcdPar,
    id: &str,
    pins: &BTreeMap<String, f64>,
    backlight: f64,
) -> Screen {
    let v = |pin: &str| pins.get(&format!("{id}:{pin}")).copied();
    let vss = v("VSS").unwrap_or(0.0);
    let vdd = v("VDD").map_or(5.0, |x| x - vss);
    // An open V0 pin floats: most modules then show nothing readable.
    let contrast = match v("V0") {
        Some(v0) => (1.0 - (v0 - vss) / (0.6 * vdd.max(0.1))).clamp(0.0, 1.0),
        None => 0.0,
    };
    let lcd = &l.lcd;
    Screen {
        cells: lcd.cells(),
        cgram: lcd.cgram.to_vec(),
        cursor: lcd.cursor_cell(),
        light: backlight > 0.05,
        contrast: if lcd.display_on {
            (contrast * 255.0).round() as u8
        } else {
            0
        },
        ..Screen::default()
    }
}

fn connect_parts(project: &Project, boards: &mut [BoardRun]) {
    let nets = project::connections(project).nets;
    let net_of = |pin: &str| nets.iter().position(|n| n.pins.iter().any(|p| p == pin));
    for b in boards.iter_mut() {
        // The chip pin on the same net as a part's pin, with its header name.
        let reach = |b: &BoardRun, part: &str, pin: &str| -> Option<(u8, String)> {
            let net = &nets[net_of(&format!("{part}:{pin}"))?];
            net.pins.iter().find_map(|p| {
                let name = p.strip_prefix(&format!("{}:", b.id))?;
                Some((b.chip_pin(name)?, name.to_string()))
            })
        };
        let mut devices = Vec::new();
        let mut servo_pins = BTreeMap::new();
        for p in &project.parts {
            let at = |pin: &str| reach(b, &p.id, pin).map(|(g, _)| g);
            let d = match p.kind.as_str() {
                "servo" => reach(b, &p.id, "SIG").map(|(g, name)| {
                    servo_pins.insert(p.id.clone(), name);
                    Device::servo(g)
                }),
                "hc-sr04" => match (at("TRIG"), at("ECHO")) {
                    (Some(t), Some(e)) => {
                        let cm = p
                            .props
                            .get("distance")
                            .and_then(|v| v.parse().ok())
                            .unwrap_or(20.0);
                        Some(Device::sonar(t, e, cm))
                    }
                    _ => None,
                },
                "dht11" => at("DATA").map(|g| {
                    let num =
                        |k: &str, d: f64| p.props.get(k).and_then(|v| v.parse().ok()).unwrap_or(d);
                    Device::dht(g, num("temp", 25.0), num("humidity", 60.0))
                }),
                "lcd-i2c" | "oled-ssd1306" => match (at("SDA"), at("SCL")) {
                    (Some(sda), Some(scl)) => {
                        let lcd = p.kind == "lcd-i2c";
                        let addr = p
                            .props
                            .get("address")
                            .and_then(|a| parse_address(a))
                            .unwrap_or(if lcd { 0x27 } else { 0x3C });
                        Some(if lcd {
                            Device::lcd(sda, scl, addr)
                        } else {
                            Device::oled(sda, scl, addr)
                        })
                    }
                    _ => None,
                },
                "74hc595" => {
                    let (ds, sh, st) = (at("DS"), at("SHCP"), at("STCP"));
                    (sh.is_some() && st.is_some()).then(|| Device::shift595(ds, sh, st, at("MR")))
                }
                "lcd-16x2" => at("E").map(|e| {
                    let d = std::array::from_fn(|i| at(&format!("D{i}")));
                    Device::lcd_parallel(at("RS"), at("RW"), e, d)
                }),
                _ => None,
            };
            if let Some(d) = d {
                devices.push((p.id.clone(), d));
            }
        }
        b.servo_pins = servo_pins;
        // The crystal on a development board (16 MHz unless changed in the Inspector).
        let board_mhz = |id: &str| {
            project
                .parts
                .iter()
                .find(|p| p.id == id)
                .and_then(|p| p.props.get("mhz"))
                .and_then(|v| v.parse::<f64>().ok())
                .unwrap_or(16.0)
                .clamp(0.5, 40.0)
        };
        // The crystal on XTAL1 and XTAL2: (frequency in Hz, both 22 pF capacitors fitted).
        let crystal = |id: &str, xtal1: &str, xtal2: &str, gnd: &str, mhz: f64| {
            let net_id = |part: &str, pin: &str| net_of(&format!("{part}:{pin}"));
            let x1 = net_id(id, xtal1);
            let x2 = net_id(id, xtal2);
            let gnd = net_id(id, gnd);
            let mut clock = None;
            if let (Some(x1), Some(x2)) = (x1, x2) {
                // A crystal part with one leg on XTAL1's net and the other on XTAL2's.
                for p in project
                    .parts
                    .iter()
                    .filter(|p| p.kind == "crystal" || p.kind == "crystal-caps")
                {
                    let (a, c) = if p.kind == "crystal" {
                        (net_id(&p.id, "1"), net_id(&p.id, "2"))
                    } else {
                        (net_id(&p.id, "X1"), net_id(&p.id, "X2"))
                    };
                    if (a, c) == (Some(x1), Some(x2)) || (a, c) == (Some(x2), Some(x1)) {
                        let mhz = p
                            .props
                            .get("mhz")
                            .and_then(|v| v.parse::<f64>().ok())
                            .unwrap_or(mhz)
                            .clamp(0.5, 40.0);
                        clock = Some(mhz * 1e6);
                    }
                }
            }
            // A crystal with its capacitors built in, its GND leg on ground.
            let set = project.parts.iter().any(|p| {
                p.kind == "crystal-caps" && {
                    let (a, c) = (net_id(&p.id, "X1"), net_id(&p.id, "X2"));
                    gnd.is_some()
                        && net_id(&p.id, "GND") == gnd
                        && ((a, c) == (x1, x2) || (a, c) == (x2, x1))
                }
            });
            // A capacitor from each crystal pin to ground.
            let cap_to_gnd = |x: Option<usize>| {
                project.parts.iter().any(|p| {
                    let pins: &[&str] = match p.kind.as_str() {
                        "capacitor-ceramic" => &["1", "2"],
                        "capacitor" => &["+", "-"],
                        _ => return false,
                    };
                    let (a, c) = (net_id(&p.id, pins[0]), net_id(&p.id, pins[1]));
                    x.is_some() && gnd.is_some() && ((a, c) == (x, gnd) || (a, c) == (gnd, x))
                })
            };
            (clock, set || (cap_to_gnd(x1) && cap_to_gnd(x2)))
        };
        match &mut b.chip {
            Chip::Mcs51(r) if r.dev => {
                r.clock = Some(board_mhz(&b.id) * 1e6);
                r.caps = true;
                if let Some(hz) = r.clock {
                    r.m.clock_hz = hz;
                }
            }
            Chip::Avr(_, _, _, Some(bare)) if bare.dev => {
                bare.clock = Some(board_mhz(&b.id) * 1e6);
                bare.caps = true;
                bare.internal = None;
            }
            Chip::Mcs51(r) => {
                (r.clock, r.caps) = crystal(&b.id, "XTAL1", "XTAL2", "GND", 11.0592);
                if let Some(hz) = r.clock {
                    r.m.clock_hz = hz;
                }
            }
            Chip::Avr(_, _, _, Some(bare)) => {
                let spec = bare.spec;
                (bare.clock, bare.caps) = crystal(&b.id, spec.xtal1, spec.xtal2, spec.gnd, 16.0);
                // The Inspector's clock: an external crystal, or the internal RC oscillator.
                let props = project
                    .parts
                    .iter()
                    .find(|p| p.id == b.id)
                    .map(|p| &p.props);
                bare.internal = props
                    .and_then(|p| p.get("clock"))
                    .and_then(|c| c.strip_prefix("rc"))
                    .and_then(|m| m.parse::<f64>().ok())
                    .map(|mhz| mhz * 1e6);
            }
            _ => {}
        }
        if let Some(bus) = b.bus_mut() {
            bus.set_devices(devices);
        }
    }
}

pub struct Machine {
    project: Project,
    input: SimInput,
    boards: Vec<BoardRun>,
    last: Option<SimResult>,
    dirty: bool,
    ms: f64,
    since_solve: f64,
}

/// Shows a servo's arm in its state: channel 0 is the angle as a part of 180°.
fn show_arm(st: &mut PartState, arm: &Arm) {
    st.channels = vec![arm.at / 180.0];
    st.level = arm.at;
}

impl Machine {
    pub fn new(project: Project, input: SimInput) -> Result<Self, String> {
        let mut m = Machine {
            project: Project::default(),
            input,
            boards: Vec::new(),
            last: None,
            dirty: true,
            ms: 0.0,
            since_solve: 0.0,
        };
        m.set_project(project)?;
        Ok(m)
    }

    /// The clock (Hz) a board's chip runs at, as wired: the crystal of a bare chip
    /// or the internal clock chosen in the Inspector; 16 MHz for an Arduino board.
    /// None for a bare chip with no clock. Programs are built for this clock.
    pub fn clock_hz(project: &Project, board: &str) -> Option<f64> {
        let mut p = project.clone();
        for q in &mut p.parts {
            if q.id == board {
                // A tiny program, so that the board is set up.
                q.props.insert("program".into(), ":00000001FF\n".into());
            } else {
                q.props.remove("program");
            }
        }
        let m = Machine::new(p, SimInput::default()).ok()?;
        let b = m.boards.iter().find(|b| b.id == board)?;
        match &b.chip {
            Chip::Avr(_, _, _, Some(bare)) => bare.hz(),
            Chip::Avr(a, _, _, None) => Some(a.clock_hz as f64),
            Chip::Mcs51(r) => r.clock,
            _ => None,
        }
    }

    /// True if any board in the project has a program to run.
    pub fn has_program(project: &Project) -> bool {
        project
            .parts
            .iter()
            .any(|p| runs_program(&p.kind) && p.props.get("program").is_some_and(|h| !h.is_empty()))
    }

    /// The circuit was edited. Boards keep running unless their program changed.
    pub fn set_project(&mut self, project: Project) -> Result<(), String> {
        let mut boards = Vec::new();
        for p in &project.parts {
            if !runs_program(&p.kind) {
                continue;
            }
            let Some(program) = p.props.get("program").filter(|h| !h.is_empty()) else {
                continue;
            };
            let dev = dev_chip(&p.kind, p.props.get("chip").map(String::as_str));
            let kind = dev.unwrap_or(&p.kind);
            let old = self
                .boards
                .iter()
                .position(|b| b.id == p.id && &b.program == program && b.kind == kind);
            match old {
                Some(i) => boards.push(self.boards.swap_remove(i)),
                None => {
                    let mut b = BoardRun::new(&p.id, kind, program, dev.is_some())?;
                    b.start_ms = self.ms;
                    boards.push(b);
                }
            }
        }
        self.boards = boards;
        connect_parts(&project, &mut self.boards);
        self.project = project;
        // Solve once now, so parts without power are known before the
        // programs start talking to them, and the first analogRead sees the
        // circuit (not 0).
        if self.last.is_none()
            || self
                .boards
                .iter()
                .any(|b| b.bus().is_some_and(|x| !x.i2c_lines().is_empty()))
        {
            self.solve();
        }
        self.dirty = true;
        Ok(())
    }

    /// Buttons pressed and parts burnt, from the window.
    pub fn set_input(&mut self, pressed: Vec<String>, burnt: Vec<String>) {
        self.input.pressed = pressed;
        for b in burnt {
            if !self.input.burnt.contains(&b) {
                self.input.burnt.push(b);
            }
        }
        self.dirty = true;
    }

    /// Text typed in the Serial Monitor for one board.
    pub fn send_serial(&mut self, board: &str, text: &str) {
        if let Some(b) = self.boards.iter_mut().find(|b| b.id == board) {
            b.send_serial(text);
        }
    }

    /// Runs every board for `ms` milliseconds of program time, solving the
    /// circuit whenever the pins change (at most every 2 ms).
    pub fn step(&mut self, ms: f64) -> RunOutput {
        let mut out = RunOutput::default();
        // The program's first look at a pin already finds the circuit there.
        if self.last.is_none() {
            out.result = Some(self.solve());
        }
        let slice = 1.0f64;
        let mut left = ms;
        while left > 0.0 {
            let dt = slice.min(left);
            left -= dt;
            for b in &mut self.boards {
                b.run(dt);
                b.turn_arms(dt, self.ms + dt);
                b.tx_ms += dt;
                if b.has_serial() {
                    b.tx_ms = 0.0;
                }
            }
            self.ms += dt;
            self.since_solve += dt;
            let changed = self
                .boards
                .iter()
                .any(|b| b.outs() != b.outs || b.parts_sig() != b.parts_sig || b.adc_waiting());
            if (changed || self.dirty) && self.since_solve >= 2.0 {
                out.result = Some(self.solve());
            }
        }
        // The TX light: a fresh result now and then while text flows.
        if out.result.is_none()
            && self.boards.iter().any(|b| b.tx_ms < 60.0)
            && self.since_solve > 30.0
        {
            out.result = Some(self.solve());
        }
        if self.show_arms() {
            out.result = self.last.clone();
        }
        for b in &mut self.boards {
            let text = b.take_serial();
            if !text.is_empty() {
                out.serial.insert(b.id.clone(), text);
            }
            if let Some(f) = b.fault() {
                out.faults.push(f);
            }
            if let Some(m) = b.take_mistake() {
                out.mistakes.insert(b.id.clone(), m);
            }
        }
        out.ms = self.ms;
        out
    }

    /// Puts the servo arms into the last result, where they are now. True when
    /// one of them has moved. The circuit need not be solved for that.
    fn show_arms(&mut self) -> bool {
        let Some(last) = &mut self.last else {
            return false;
        };
        let mut moved = false;
        for (id, arm) in self.boards.iter().flat_map(|b| &b.arms) {
            if let Some(st) = last.parts.get_mut(id) {
                if (st.level - arm.at).abs() > 0.05 {
                    show_arm(st, arm);
                    moved = true;
                }
            }
        }
        moved
    }

    /// Solves the circuit with the current pin drives and feeds the pin
    /// voltages back into the chips.
    fn solve(&mut self) -> SimResult {
        self.since_solve = 0.0;
        self.dirty = false;
        let mut drives = BTreeMap::new();
        for b in &mut self.boards {
            b.outs = b.outs();
            b.drives = if self.project.parts.iter().any(|p| p.id == b.id) {
                b.drives()
            } else {
                BTreeMap::new()
            };
            drives.extend(b.drives.iter().map(|(k, v)| (k.clone(), *v)));
            b.parts_sig = b.parts_sig();
            // Shift register outputs drive the circuit like board pins.
            if let Some(bus) = b.bus() {
                for (id, d) in &bus.devices {
                    let Device::Shift595(r) = d else { continue };
                    let vcc = self
                        .last
                        .as_ref()
                        .and_then(|l| l.pins.get(&format!("{id}:VCC")).copied())
                        .unwrap_or(5.0);
                    if vcc < 1.5 {
                        continue;
                    }
                    for q in 0..8 {
                        let high = r.latch & (1 << q) != 0;
                        drives.insert(
                            format!("{id}:Q{q}"),
                            PinDrive {
                                volts: if high { vcc } else { 0.0 },
                                ohms: 50.0,
                            },
                        );
                    }
                }
            }
        }
        self.input.drives = drives;
        let mut res = sim::simulate(&self.project, &self.input);
        for (id, st) in &res.parts {
            if st.burnt && !self.input.burnt.contains(id) {
                self.input.burnt.push(id.clone());
            }
        }
        for b in &mut self.boards {
            if !self.project.parts.iter().any(|p| p.id == b.id) {
                continue;
            }
            // On-board lights: the LED (pin 13 on Arduino, LED on the Pico) and TX.
            let led = b.read_pins(&res.pins);
            if let Some(st) = res.parts.get_mut(&b.id) {
                st.channels = vec![led, if b.tx_ms < 60.0 { 1.0 } else { 0.0 }];
            }
            // I2C displays: power them as the circuit does, and show their picture.
            if let Some(bus) = b.bus_mut() {
                let ids: Vec<String> = bus
                    .devices
                    .iter()
                    .filter(|(_, d)| {
                        matches!(d, Device::I2c(_) | Device::Dht(_) | Device::LcdPar(_))
                    })
                    .map(|(id, _)| id.clone())
                    .collect();
                for id in ids {
                    let on = res.parts.get(&id).is_some_and(|s| s.on && !s.burnt);
                    bus.set_powered(&id, on);
                }
                for (id, d) in &bus.devices {
                    if let (Device::I2c(i), Some(st)) = (d, res.parts.get_mut(id)) {
                        if i.powered {
                            st.screen = Some(screen_of(&i.target));
                        }
                    }
                    if let (Device::LcdPar(l), Some(st)) = (d, res.parts.get_mut(id)) {
                        if l.powered {
                            st.screen = Some(parallel_screen(l, id, &res.pins, st.level));
                        }
                    }
                }
            }
            let notice = match &b.chip {
                Chip::Mcs51(r) => r.notice(),
                Chip::Avr(a, _, _, Some(bare)) => bare.notice(a.mcu.name),
                _ => None,
            };
            if let Some(n) = notice {
                res.warnings.push(n);
            }
            // A servo keeps its place, also when its signal wire is taken off.
            for (id, arm) in &mut b.arms {
                if let Some(st) = res.parts.get_mut(id) {
                    arm.powered = st.on && !st.burnt;
                    show_arm(st, arm);
                }
            }
        }
        self.last = Some(res.clone());
        res
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::project::{Endpoint, PlacedPart, Wire};

    /// A part placed well away from the breadboard, joined only by wires.
    fn part(id: &str, kind: &str, props: &[(&str, &str)]) -> PlacedPart {
        PlacedPart {
            id: id.into(),
            kind: kind.into(),
            x: -2000.0,
            y: -2000.0,
            rotation: 0.0,
            flip_h: false,
            flip_v: false,
            props: props
                .iter()
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .collect(),
            legs: Default::default(),
        }
    }

    fn wire(a: (&str, &str), b: (&str, &str)) -> Wire {
        let ep = |(part, pin): (&str, &str)| Endpoint::Pin {
            part: part.into(),
            pin: pin.into(),
        };
        Wire {
            id: format!("{}-{}", a.1, b.1),
            from: ep(a),
            to: ep(b),
            color: "#000".into(),
            points: vec![],
            curved: false,
        }
    }

    #[test]
    fn blink_sketch_lights_an_led_on_pin_13() {
        let hex = include_str!("../tests/fixtures/blink.hex");
        let mut p = Project::default();
        p.parts
            .push(part("uno1", "arduino-uno", &[("program", hex)]));
        p.parts.push(part("r1", "resistor", &[("ohms", "220")]));
        p.parts.push(part("led1", "led", &[]));
        p.wires.push(wire(("uno1", "D13"), ("r1", "1")));
        p.wires.push(wire(("r1", "2"), ("led1", "A")));
        p.wires.push(wire(("led1", "K"), ("uno1", "GND.1")));
        assert!(Machine::has_program(&p));
        let mut m = Machine::new(p, SimInput::default()).expect("machine");
        let mut on = None;
        let mut off = None;
        let mut text = String::new();
        for i in 0..40 {
            let out = m.step(50.0);
            if let Some(t) = out.serial.get("uno1") {
                text.push_str(t);
            }
            if let Some(r) = out.result {
                let lit = r.parts["led1"].on;
                if lit && on.is_none() {
                    on = Some(i);
                }
                if !lit && on.is_some() && off.is_none() {
                    off = Some(i);
                }
            }
        }
        let (on, off) = (on.expect("LED never lit"), off.expect("LED never went off"));
        // On for about 500 ms = 10 steps of 50 ms.
        assert!((9..=11).contains(&(off - on)), "on {on} off {off}");
        assert!(text.contains("Hello from VRA"), "{text}");
    }

    #[test]
    fn button_on_pin_2_controls_the_program() {
        let hex = include_str!("../tests/fixtures/inputs.hex");
        let mut p = Project::default();
        p.parts
            .push(part("uno1", "arduino-uno", &[("program", hex)]));
        p.parts.push(part("sw1", "push-button-2pin", &[]));
        p.parts
            .push(part("pot1", "potentiometer", &[("position", "50")]));
        p.wires.push(wire(("uno1", "D2"), ("sw1", "1")));
        p.wires.push(wire(("sw1", "2"), ("uno1", "GND.2")));
        p.wires.push(wire(("pot1", "1"), ("uno1", "GND.3")));
        p.wires.push(wire(("pot1", "2"), ("uno1", "5V")));
        p.wires.push(wire(("pot1", "wiper"), ("uno1", "A0")));
        let mut m = Machine::new(p, SimInput::default()).expect("machine");
        let out = m.step(200.0);
        let text = out.serial.get("uno1").cloned().unwrap_or_default();
        assert!(text.contains("A0=51"), "{text}");
        let l = |m: &mut Machine| m.step(100.0);
        let r = l(&mut m);
        let _ = r;
        assert!(m.last.as_ref().expect("result").parts["uno1"].channels[0] < 0.5);
        m.set_input(vec!["sw1".into()], vec![]);
        m.step(100.0);
        assert!(m.last.as_ref().expect("result").parts["uno1"].channels[0] > 0.5);
    }

    fn pico_text(m: &mut Machine, ms: f64) -> String {
        let mut text = String::new();
        let mut t = 0.0;
        while t < ms {
            let out = m.step(50.0);
            if let Some(s) = out.serial.get("pico1") {
                text.push_str(s);
            }
            t += 50.0;
        }
        text
    }

    #[test]
    fn python_blink_on_gp15_lights_an_led() {
        let code = "from machine import Pin\nimport time\nled = Pin(15, Pin.OUT)\nprint('start')\nwhile True:\n    led.toggle()\n    time.sleep(0.2)\n";
        let mut p = Project::default();
        p.parts.push(part("pico1", "pico-w", &[("program", code)]));
        p.parts.push(part("r1", "resistor", &[("ohms", "220")]));
        p.parts.push(part("led1", "led", &[]));
        p.wires.push(wire(("pico1", "GP15"), ("r1", "1")));
        p.wires.push(wire(("r1", "2"), ("led1", "A")));
        p.wires.push(wire(("led1", "K"), ("pico1", "GND.4")));
        assert!(Machine::has_program(&p));
        let mut m = Machine::new(p, SimInput::default()).expect("machine");
        let mut changes = vec![];
        let mut lit = false;
        let mut text = String::new();
        for i in 0..60 {
            let out = m.step(20.0);
            if let Some(t) = out.serial.get("pico1") {
                text.push_str(t);
            }
            if let Some(r) = out.result {
                if r.parts["led1"].on != lit {
                    lit = !lit;
                    changes.push(i);
                }
            }
        }
        assert!(text.contains("start"), "{text:?}");
        assert!(changes.len() >= 4, "{changes:?}");
        for w in changes.windows(2) {
            assert_eq!(w[1] - w[0], 10, "{changes:?}");
        }
    }

    #[test]
    fn python_reads_a_button_and_a_potentiometer() {
        let code = "from machine import Pin, ADC\nimport time\nb = Pin(14, Pin.IN, Pin.PULL_UP)\nled = Pin('LED', Pin.OUT)\npot = ADC(26)\nprint('pot', pot.read_u16() >> 4)\nwhile True:\n    led.value(not b.value())\n    time.sleep_ms(10)\n";
        let mut p = Project::default();
        p.parts.push(part("pico1", "pico-w", &[("program", code)]));
        p.parts.push(part("sw1", "push-button-2pin", &[]));
        p.parts
            .push(part("pot1", "potentiometer", &[("position", "25")]));
        p.wires.push(wire(("pico1", "GP14"), ("sw1", "1")));
        p.wires.push(wire(("sw1", "2"), ("pico1", "GND.4")));
        p.wires.push(wire(("pot1", "1"), ("pico1", "GND.6")));
        p.wires.push(wire(("pot1", "2"), ("pico1", "3V3")));
        p.wires.push(wire(("pot1", "wiper"), ("pico1", "GP26")));
        let mut m = Machine::new(p, SimInput::default()).expect("machine");
        let text = pico_text(&mut m, 300.0);
        let n: i32 = text
            .split_whitespace()
            .nth(1)
            .and_then(|v| v.parse().ok())
            .unwrap_or(-1);
        assert!((900..1150).contains(&n), "{text:?}");
        m.step(100.0);
        assert!(m.last.as_ref().expect("result").parts["pico1"].channels[0] < 0.5);
        m.set_input(vec!["sw1".into()], vec![]);
        m.step(100.0);
        assert!(m.last.as_ref().expect("result").parts["pico1"].channels[0] > 0.5);
    }

    #[test]
    fn a_button_nobody_presses_is_not_pressed_at_the_start() {
        for board in [
            "arduino-uno",
            "arduino-mega",
            "esp32",
            "pico-w",
            "8051",
            "atmega8",
            "atmega128",
        ] {
            let (_, p) = crate::examples::open(board, "02-Button").expect("example");
            let button = p
                .parts
                .iter()
                .find(|x| x.kind.starts_with("push-button"))
                .expect("button")
                .id
                .clone();
            let mut m = Machine::new(p, SimInput::default()).expect("machine");
            let mut text = String::new();
            let mut run = |m: &mut Machine, ms: usize| {
                for _ in 0..ms / 10 {
                    text.extend(m.step(10.0).serial.into_values());
                }
                std::mem::take(&mut text)
            };
            assert_eq!(run(&mut m, 700), "", "{board}");
            m.set_input(vec![button], vec![]);
            let pressed = run(&mut m, 300);
            assert!(pressed.contains("Button pressed"), "{board}: {pressed:?}");
        }
    }

    #[test]
    fn a_python_mistake_is_told_once() {
        let mut p = Project::default();
        let code = "print('on')\nprint(1 / 0)\n";
        p.parts.push(part("pico1", "pico-w", &[("program", code)]));
        let mut m = Machine::new(p, SimInput::default()).expect("machine");
        let mut told: Vec<Mistake> = Vec::new();
        for _ in 0..40 {
            let out = m.step(10.0);
            assert!(out.faults.is_empty(), "{:?}", out.faults);
            told.extend(out.mistakes.into_values());
        }
        assert_eq!(told.len(), 1, "{told:?}");
        assert_eq!(told[0].line, 2);
        assert_eq!(told[0].message, "A number cannot be divided by 0.");
        assert_eq!(told[0].detail, "ZeroDivisionError: divide by zero");
        assert!(!told[0].unreadable);
    }

    #[test]
    fn python_is_checked_without_running_it() {
        let good = "import time\nwhile True:\n    print('it\\'s \"on\"')\n    time.sleep(1)\n";
        assert_eq!(check_python(good, "pico-w"), Ok(None));
        let bad = "import time\r\nx = 1\r\nfor i in range(3)\r\n    print(i)\r\n";
        let m = check_python(bad, "esp32-devkit")
            .expect("checked")
            .expect("a mistake");
        assert_eq!(m.line, 3);
        assert!(m.unreadable && m.message.starts_with("A colon"), "{m:?}");
    }

    #[test]
    fn python_errors_name_the_line_and_input_reaches_the_program() {
        let code = "name = input('Name? ')\nprint('Hi', name)\nprint(1 / 0)\n";
        let mut p = Project::default();
        p.parts.push(part("pico1", "pico-w", &[("program", code)]));
        let mut m = Machine::new(p, SimInput::default()).expect("machine");
        let text = pico_text(&mut m, 200.0);
        assert!(text.contains("Name? "), "{text:?}");
        m.send_serial("pico1", "Asha\n");
        let text = pico_text(&mut m, 300.0);
        assert!(text.contains("Hi Asha"), "{text:?}");
        assert!(text.contains("ZeroDivisionError"), "{text:?}");
        assert!(text.contains("--- Program ended ---"), "{text:?}");
        assert!(text.ends_with(">>> "), "{text:?}");
        // The REPL answers after the program ends.
        m.send_serial("pico1", "6*7\n");
        let text = pico_text(&mut m, 200.0);
        assert!(text.contains("42"), "{text:?}");
    }

    #[test]
    fn esp32_sketch_reads_a_button_and_pot_in_the_circuit() {
        let bin = include_bytes!("../tests/fixtures/esp32-iotest.bin");
        let code = esp32::to_base64(&esp32::program_image(bin).expect("image"));
        let mut p = Project::default();
        p.parts
            .push(part("esp1", "esp32-devkit", &[("program", &code)]));
        p.parts.push(part("sw1", "push-button-2pin", &[]));
        p.parts
            .push(part("pot1", "potentiometer", &[("position", "25")]));
        p.wires.push(wire(("esp1", "D15"), ("sw1", "1")));
        p.wires.push(wire(("sw1", "2"), ("esp1", "GND.1")));
        p.wires.push(wire(("pot1", "1"), ("esp1", "GND.2")));
        p.wires.push(wire(("pot1", "2"), ("esp1", "3V3")));
        p.wires.push(wire(("pot1", "wiper"), ("esp1", "D34")));
        let mut m = Machine::new(p, SimInput::default()).expect("machine");
        let mut text = String::new();
        let mut run = |m: &mut Machine, ms: usize| {
            for _ in 0..ms / 50 {
                let out = m.step(50.0);
                assert!(out.faults.is_empty(), "{:?}", out.faults);
                if let Some(t) = out.serial.get("esp1") {
                    text.push_str(t);
                }
            }
            std::mem::take(&mut text)
        };
        let t = run(&mut m, 700);
        assert!(t.contains("button=0"), "{t}");
        let pot: i32 = t
            .rsplit("pot=")
            .next()
            .and_then(|r| r.trim().parse().ok())
            .expect("pot value");
        assert!((900..1150).contains(&pot), "pot {pot}\n{t}");
        m.set_input(vec!["sw1".into()], vec![]);
        let t = run(&mut m, 500);
        assert!(t.contains("button=1"), "{t}");
        assert!(m.last.as_ref().expect("result").parts["esp1"].channels[0] > 0.5);
    }

    fn board_text(m: &mut Machine, id: &str, ms: f64) -> String {
        let mut text = String::new();
        let mut t = 0.0;
        while t < ms {
            let out = m.step(50.0);
            assert!(out.faults.is_empty(), "{:?}\n{text}", out.faults);
            if let Some(s) = out.serial.get(id) {
                text.push_str(s);
            }
            t += 50.0;
        }
        text
    }

    #[test]
    fn esp32_runs_micropython_with_button_pot_and_input() {
        let code = [
            "from machine import Pin, ADC, PWM",
            "import time",
            "led = Pin(2, Pin.OUT)",
            "btn = Pin(15, Pin.IN, Pin.PULL_UP)",
            "pot = ADC(Pin(34))",
            "pot.atten(ADC.ATTN_11DB)",
            "fade = PWM(Pin(4), freq=1000)",
            "name = input('Name? ')",
            "print('Hello', name)",
            "for i in range(6):",
            "    led.value(btn.value() == 0)",
            "    v = pot.read()",
            "    fade.duty(v // 4)",
            "    print('b', btn.value(), 'pot', v)",
            "    time.sleep_ms(100)",
            "",
        ]
        .join("\n");
        let code = code.as_str();
        let mut p = Project::default();
        p.parts
            .push(part("esp1", "esp32-devkit", &[("program", code)]));
        p.parts.push(part("sw1", "push-button-2pin", &[]));
        p.parts
            .push(part("pot1", "potentiometer", &[("position", "50")]));
        p.wires.push(wire(("esp1", "D15"), ("sw1", "1")));
        p.wires.push(wire(("sw1", "2"), ("esp1", "GND.1")));
        p.wires.push(wire(("pot1", "1"), ("esp1", "GND.2")));
        p.wires.push(wire(("pot1", "2"), ("esp1", "3V3")));
        p.wires.push(wire(("pot1", "wiper"), ("esp1", "D34")));
        let mut m = Machine::new(p, SimInput::default()).expect("machine");
        let t = board_text(&mut m, "esp1", 600.0);
        assert!(t.contains("Name? "), "{t}");
        m.set_input(vec!["sw1".into()], vec![]);
        m.send_serial("esp1", "Asha\n");
        let t = board_text(&mut m, "esp1", 900.0);
        assert!(t.contains("Hello Asha"), "{t}");
        assert!(t.contains("b 0 pot"), "{t}");
        let pot: i32 = t
            .lines()
            .rev()
            .find_map(|l| l.rsplit("pot ").next()?.trim().parse().ok())
            .expect("pot value");
        assert!((1700..2400).contains(&pot), "pot {pot}\n{t}");
        assert!(m.last.as_ref().expect("result").parts["esp1"].channels[0] > 0.5);
        let pwm = m.boards[0].esp().expect("esp").sys.io.pin_out(4);
        assert!(
            matches!(pwm, esp32::PinOut::Pwm(d) if (0.45..0.55).contains(&d)),
            "{pwm:?}"
        );
        let t2 = board_text(&mut m, "esp1", 500.0);
        assert!(format!("{t}{t2}").contains("Program ended"), "{t}{t2}");
    }

    fn nodemcu_circuit(program: &str, pot: &str) -> Machine {
        let mut p = Project::default();
        p.parts
            .push(part("esp1", "esp8266-nodemcu", &[("program", program)]));
        p.parts.push(part("sw1", "push-button-2pin", &[]));
        p.parts
            .push(part("pot1", "potentiometer", &[("position", pot)]));
        p.wires.push(wire(("esp1", "D5"), ("sw1", "1")));
        p.wires.push(wire(("sw1", "2"), ("esp1", "GND.1")));
        p.wires.push(wire(("pot1", "1"), ("esp1", "GND.2")));
        p.wires.push(wire(("pot1", "2"), ("esp1", "3V3.1")));
        p.wires.push(wire(("pot1", "wiper"), ("esp1", "A0")));
        Machine::new(p, SimInput::default()).expect("machine")
    }

    #[test]
    fn esp8266_sketch_reads_a_button_and_pot_and_fades() {
        let bin = include_bytes!("../tests/fixtures/esp8266-iotest.bin");
        let mut m = nodemcu_circuit(&esp32::to_base64(bin), "50");
        let t = board_text(&mut m, "esp1", 700.0);
        assert!(t.contains("button=0"), "{t}");
        let pot: i32 = t
            .lines()
            .rev()
            .find_map(|l| l.rsplit("pot=").next()?.trim().parse().ok())
            .expect("pot value");
        assert!((450..600).contains(&pot), "pot {pot}\n{t}");
        m.set_input(vec!["sw1".into()], vec![]);
        let t = board_text(&mut m, "esp1", 500.0);
        assert!(t.contains("button=1"), "{t}");
        let io = &m.boards[0].esp8266().expect("esp8266").sys.io;
        assert!(matches!(io.pin_out(12), esp32::PinOut::Digital(true)));
        // analogWrite(4, pot / 16) out of 255: about 13 %.
        let pwm = io.pin_out(4);
        assert!(
            matches!(pwm, esp32::PinOut::Pwm(d) if (0.08..0.2).contains(&d)),
            "{pwm:?}"
        );
    }

    #[test]
    fn esp8266_blink_sketch_toggles_the_module_led() {
        let bin = include_bytes!("../tests/fixtures/esp8266-blink.bin");
        let mut m = nodemcu_circuit(&esp32::to_base64(bin), "0");
        let mut seen = [false; 2];
        let mut text = String::new();
        for _ in 0..24 {
            text.push_str(&board_text(&mut m, "esp1", 100.0));
            let lit = m.last.as_ref().expect("result").parts["esp1"].channels[0] > 0.5;
            seen[usize::from(lit)] = true;
        }
        assert!(
            text.contains("LED ON") && text.contains("LED OFF"),
            "{text}"
        );
        assert_eq!(seen, [true, true]);
    }

    #[test]
    fn esp8266_runs_micropython_with_button_pot_and_pwm() {
        let code = [
            "from machine import Pin, ADC, PWM",
            "import time",
            "led = Pin(2, Pin.OUT)",
            "btn = Pin(14, Pin.IN, Pin.PULL_UP)",
            "pot = ADC(0)",
            "fade = PWM(Pin(4), freq=1000)",
            "name = input('Name? ')",
            "print('Hello', name)",
            "for i in range(6):",
            "    led.value(btn.value())",
            "    v = pot.read()",
            "    fade.duty(v)",
            "    print('b', btn.value(), 'pot', v)",
            "    time.sleep_ms(100)",
            "",
        ]
        .join("\n");
        let mut m = nodemcu_circuit(&code, "50");
        let t = board_text(&mut m, "esp1", 1500.0);
        assert!(t.contains("Name? "), "{t}");
        m.set_input(vec!["sw1".into()], vec![]);
        m.send_serial("esp1", "Asha\n");
        let t = board_text(&mut m, "esp1", 900.0);
        assert!(t.contains("Hello Asha"), "{t}");
        assert!(t.contains("b 0 pot"), "{t}");
        let pot: i32 = t
            .lines()
            .rev()
            .find_map(|l| l.rsplit("pot ").next()?.trim().parse().ok())
            .expect("pot value");
        assert!((450..600).contains(&pot), "pot {pot}\n{t}");
        assert!(m.last.as_ref().expect("result").parts["esp1"].channels[0] > 0.5);
        let pwm = m.boards[0].esp8266().expect("esp8266").sys.io.pin_out(4);
        assert!(
            matches!(pwm, esp32::PinOut::Pwm(d) if (0.4..0.6).contains(&d)),
            "{pwm:?}"
        );
        let t2 = board_text(&mut m, "esp1", 500.0);
        assert!(format!("{t}{t2}").contains("Program ended"), "{t}{t2}");
    }

    #[test]
    fn uno_drives_a_servo_an_ultrasonic_sensor_and_a_shift_register() {
        let hex = include_str!("../tests/fixtures/timed-parts.hex");
        let mut p = Project::default();
        p.parts
            .push(part("uno1", "arduino-uno", &[("program", hex)]));
        p.parts.push(part("sv1", "servo", &[]));
        p.parts.push(part("us1", "hc-sr04", &[("distance", "30")]));
        p.parts.push(part("sr1", "74hc595", &[]));
        p.wires.push(wire(("uno1", "D9"), ("sv1", "SIG")));
        p.wires.push(wire(("sv1", "V+"), ("uno1", "5V")));
        p.wires.push(wire(("sv1", "GND"), ("uno1", "GND.1")));
        p.wires.push(wire(("uno1", "D7"), ("us1", "TRIG")));
        p.wires.push(wire(("us1", "ECHO"), ("uno1", "D8")));
        p.wires.push(wire(("us1", "VCC"), ("uno1", "5V")));
        p.wires.push(wire(("us1", "GND"), ("uno1", "GND.2")));
        p.wires.push(wire(("uno1", "D11"), ("sr1", "DS")));
        p.wires.push(wire(("uno1", "D12"), ("sr1", "SHCP")));
        p.wires.push(wire(("uno1", "D10"), ("sr1", "STCP")));
        p.wires.push(wire(("sr1", "VCC"), ("uno1", "5V")));
        p.wires.push(wire(("sr1", "MR"), ("uno1", "5V")));
        p.wires.push(wire(("sr1", "GND"), ("uno1", "GND.3")));
        p.wires.push(wire(("sr1", "OE"), ("uno1", "GND.3")));
        for q in 0..2 {
            let (r, l) = (format!("r{q}"), format!("led{q}"));
            p.parts.push(part(&r, "resistor", &[("ohms", "220")]));
            p.parts.push(part(&l, "led", &[]));
            p.wires.push(wire(("sr1", &format!("Q{q}")), (&r, "1")));
            p.wires.push(wire((&r, "2"), (&l, "A")));
            p.wires.push(wire((&l, "K"), ("uno1", "GND.1")));
        }
        let mut m = Machine::new(p, SimInput::default()).expect("machine");
        let t = board_text(&mut m, "uno1", 600.0);
        let echo: f64 = t
            .lines()
            .rev()
            .find_map(|l| l.strip_prefix("echo ")?.strip_suffix(" us")?.parse().ok())
            .expect("echo time");
        assert!((echo - 30.0 * 58.3).abs() < 30.0, "echo {echo}\n{t}");
        let res = m.last.as_ref().expect("result");
        // 0xA5: Q0 on, Q1 off.
        assert!(res.parts["led0"].on, "{:?}", res.parts["led0"]);
        assert!(!res.parts["led1"].on);
        let angle = res.parts["sv1"].level;
        assert!((angle - 92.7).abs() < 3.0, "servo at {angle}");
    }

    #[test]
    fn mega_drives_parts_on_its_own_pins_and_tags_serial1() {
        let hex = include_str!("../tests/fixtures/mega_parts.hex");
        let mut p = Project::default();
        p.parts
            .push(part("mega1", "arduino-mega", &[("program", hex)]));
        p.parts.push(part("sv1", "servo", &[]));
        p.parts.push(part("us1", "hc-sr04", &[("distance", "40")]));
        p.parts.push(part("sr1", "74hc595", &[]));
        p.parts.push(part("lcd1", "lcd-i2c", &[]));
        p.wires.push(wire(("mega1", "D44"), ("sv1", "SIG")));
        p.wires.push(wire(("sv1", "V+"), ("mega1", "5V")));
        p.wires.push(wire(("sv1", "GND"), ("mega1", "GND.1")));
        p.wires.push(wire(("mega1", "D30"), ("us1", "TRIG")));
        p.wires.push(wire(("us1", "ECHO"), ("mega1", "D31")));
        p.wires.push(wire(("us1", "VCC"), ("mega1", "5V.2")));
        p.wires.push(wire(("us1", "GND"), ("mega1", "GND.4")));
        p.wires.push(wire(("mega1", "D51"), ("sr1", "DS")));
        p.wires.push(wire(("mega1", "D52"), ("sr1", "SHCP")));
        p.wires.push(wire(("mega1", "D49"), ("sr1", "STCP")));
        p.wires.push(wire(("sr1", "VCC"), ("mega1", "5V.3")));
        p.wires.push(wire(("sr1", "MR"), ("mega1", "5V")));
        p.wires.push(wire(("sr1", "GND"), ("mega1", "GND.5")));
        p.wires.push(wire(("sr1", "OE"), ("mega1", "GND.5")));
        p.wires.push(wire(("mega1", "D20"), ("lcd1", "SDA")));
        p.wires.push(wire(("mega1", "SCL"), ("lcd1", "SCL")));
        p.wires.push(wire(("lcd1", "VCC"), ("mega1", "5V")));
        p.wires.push(wire(("lcd1", "GND"), ("mega1", "GND.2")));
        for q in 0..2 {
            let (r, l) = (format!("r{q}"), format!("led{q}"));
            p.parts.push(part(&r, "resistor", &[("ohms", "220")]));
            p.parts.push(part(&l, "led", &[]));
            p.wires.push(wire(("sr1", &format!("Q{q}")), (&r, "1")));
            p.wires.push(wire((&r, "2"), (&l, "A")));
            p.wires.push(wire((&l, "K"), ("mega1", "GND.3")));
        }
        let mut m = Machine::new(p, SimInput::default()).expect("machine");
        let t = board_text(&mut m, "mega1", 1800.0);
        assert!(t.contains("[Serial1] parts ready\n"), "{t}");
        let echo: f64 = t
            .lines()
            .rev()
            .find_map(|l| l.strip_prefix("echo ")?.strip_suffix(" us")?.parse().ok())
            .expect("echo time");
        // Interrupts (servo, millis) during pulseIn shorten it, as on a real board.
        assert!((echo - 40.0 * 58.3).abs() < 90.0, "echo {echo}\n{t}");
        let res = m.last.as_ref().expect("result");
        // 0xA5 through hardware SPI: Q0 on, Q1 off.
        assert!(res.parts["led0"].on, "{:?}", res.parts["led0"]);
        assert!(!res.parts["led1"].on);
        let angle = res.parts["sv1"].level;
        assert!((angle - 90.0).abs() < 3.0, "servo at {angle}");
        assert!(
            lcd_text(&m, "lcd1").starts_with("Mega 2560 OK"),
            "{}",
            lcd_text(&m, "lcd1")
        );
        assert!(res.warnings.is_empty(), "{:?}", res.warnings);
    }

    #[test]
    fn uno_program_on_a_mega_says_which_board_to_pick() {
        let hex = include_str!("../tests/fixtures/blink.hex");
        let mut p = Project::default();
        p.parts
            .push(part("mega1", "arduino-mega", &[("program", hex)]));
        let e = Machine::new(p, SimInput::default()).err().expect("error");
        assert!(e.contains("Arduino Mega or Mega 2560"), "{e}");
    }

    /// The LCD's two lines as text.
    fn lcd_text(m: &Machine, id: &str) -> String {
        let res = m.last.as_ref().expect("result");
        let sc = res.parts[id].screen.as_ref().expect("screen");
        let t: String = sc.cells.iter().map(|&c| c as char).collect();
        format!("{}|{}", &t[..16], &t[16..])
    }

    /// Number of lit pixels on an OLED.
    fn oled_lit(m: &Machine, id: &str) -> u32 {
        let res = m.last.as_ref().expect("result");
        let sc = res.parts[id].screen.as_ref().expect("screen");
        esp32::from_base64(&sc.pixels)
            .expect("pixels")
            .iter()
            .map(|b| b.count_ones())
            .sum()
    }

    #[test]
    fn uno_writes_to_an_i2c_lcd_with_the_wire_library() {
        let hex = include_str!("../tests/fixtures/i2c-lcd.hex");
        let mut p = Project::default();
        p.parts
            .push(part("uno1", "arduino-uno", &[("program", hex)]));
        p.parts.push(part("lcd1", "lcd-i2c", &[]));
        p.wires.push(wire(("uno1", "A4"), ("lcd1", "SDA")));
        p.wires.push(wire(("uno1", "SCL"), ("lcd1", "SCL")));
        p.wires.push(wire(("lcd1", "VCC"), ("uno1", "5V")));
        p.wires.push(wire(("lcd1", "GND"), ("uno1", "GND.1")));
        let mut m = Machine::new(p, SimInput::default()).expect("machine");
        // LiquidCrystal_I2C waits a second before it sets up the LCD.
        let t = board_text(&mut m, "uno1", 1600.0);
        // Address 0x3F: no answer (2); 0x27: ACK (0).
        assert!(t.contains("scan 2 0"), "{t}");
        let shown = lcd_text(&m, "lcd1");
        assert!(shown.starts_with("Hello, VSA!     |Count: "), "{shown}");
        let sc = m.last.as_ref().unwrap().parts["lcd1"]
            .screen
            .clone()
            .unwrap();
        assert!(sc.light);
    }

    #[test]
    fn i2c_lcd_without_power_does_not_answer() {
        let hex = include_str!("../tests/fixtures/i2c-lcd.hex");
        let mut p = Project::default();
        p.parts
            .push(part("uno1", "arduino-uno", &[("program", hex)]));
        p.parts.push(part("lcd1", "lcd-i2c", &[]));
        p.wires.push(wire(("uno1", "A4"), ("lcd1", "SDA")));
        p.wires.push(wire(("uno1", "A5"), ("lcd1", "SCL")));
        p.wires.push(wire(("lcd1", "GND"), ("uno1", "GND.1")));
        let mut m = Machine::new(p, SimInput::default()).expect("machine");
        let t = board_text(&mut m, "uno1", 300.0);
        assert!(t.contains("scan 2 2"), "{t}");
        assert!(m.last.as_ref().unwrap().parts["lcd1"].screen.is_none());
    }

    #[test]
    fn uno_draws_on_an_i2c_oled_with_adafruit_ssd1306() {
        let hex = include_str!("../tests/fixtures/i2c-oled.hex");
        let mut p = Project::default();
        p.parts
            .push(part("uno1", "arduino-uno", &[("program", hex)]));
        p.parts.push(part("oled1", "oled-ssd1306", &[]));
        p.wires.push(wire(("uno1", "A4"), ("oled1", "SDA")));
        p.wires.push(wire(("uno1", "A5"), ("oled1", "SCL")));
        p.wires.push(wire(("oled1", "VCC"), ("uno1", "5V")));
        p.wires.push(wire(("oled1", "GND"), ("uno1", "GND.1")));
        let mut m = Machine::new(p, SimInput::default()).expect("machine");
        let t = board_text(&mut m, "uno1", 800.0);
        assert!(t.contains("oled ok"), "{t}");
        let lit = oled_lit(&m, "oled1");
        // A 10x10 square plus the text "VSA".
        assert!(lit > 100 && lit < 200, "{lit} pixels lit");
        let res = m.last.as_ref().unwrap();
        let px = esp32::from_base64(&res.parts["oled1"].screen.as_ref().unwrap().pixels).unwrap();
        assert_eq!(px[0] & 0x80, 0x80, "top-left pixel lit");
        assert_eq!(px[63 * 16 + 15] & 1, 0, "bottom-right pixel dark");
    }

    /// Servo, HC-SR04 and 74HC595 driven by MicroPython on board `kind`.
    /// `pins` are the header pins for SIG, TRIG, ECHO, DS, SHCP, STCP and the
    /// GPIO numbers the program uses for them; `five` and `three` are the 5 V
    /// and 3.3 V pins, `gnd` a ground pin.
    fn micropython_timed_parts(
        kind: &str,
        pins: [(&str, u8); 6],
        five: &str,
        three: &str,
        gnd: &str,
    ) {
        let g = |i: usize| pins[i].1;
        let code = format!(
            "from machine import Pin, PWM, time_pulse_us\n\
             import time\n\
             ds = Pin({}, Pin.OUT)\n\
             sh = Pin({}, Pin.OUT)\n\
             st = Pin({}, Pin.OUT)\n\
             def out(v):\n    for i in range(7, -1, -1):\n        ds.value((v >> i) & 1)\n        sh.value(1)\n        sh.value(0)\n    st.value(1)\n    st.value(0)\n\
             out(0xA5)\n\
             sv = PWM(Pin({}))\n\
             sv.freq(50)\n\
             sv.duty_u16(4915)\n\
             trig = Pin({}, Pin.OUT, value=0)\n\
             echo = Pin({}, Pin.IN)\n\
             for i in range(4):\n    trig.value(1)\n    time.sleep_us(10)\n    trig.value(0)\n    print('echo', time_pulse_us(echo, 1, 100000))\n    time.sleep_ms(100)\n",
            g(3), g(4), g(5), g(0), g(1), g(2)
        );
        let mut p = Project::default();
        p.parts.push(part("b1", kind, &[("program", &code)]));
        p.parts.push(part("sv1", "servo", &[]));
        p.parts.push(part("us1", "hc-sr04", &[("distance", "30")]));
        p.parts.push(part("sr1", "74hc595", &[]));
        let w = |p: &mut Project, a: (&str, &str), b: (&str, &str)| p.wires.push(wire(a, b));
        w(&mut p, ("b1", pins[0].0), ("sv1", "SIG"));
        w(&mut p, ("sv1", "V+"), ("b1", five));
        w(&mut p, ("sv1", "GND"), ("b1", gnd));
        w(&mut p, ("b1", pins[1].0), ("us1", "TRIG"));
        w(&mut p, ("us1", "ECHO"), ("b1", pins[2].0));
        w(&mut p, ("us1", "VCC"), ("b1", five));
        w(&mut p, ("us1", "GND"), ("b1", gnd));
        w(&mut p, ("b1", pins[3].0), ("sr1", "DS"));
        w(&mut p, ("b1", pins[4].0), ("sr1", "SHCP"));
        w(&mut p, ("b1", pins[5].0), ("sr1", "STCP"));
        w(&mut p, ("sr1", "VCC"), ("b1", three));
        w(&mut p, ("sr1", "GND"), ("b1", gnd));
        p.parts.push(part("r0", "resistor", &[("ohms", "220")]));
        p.parts.push(part("led0", "led", &[]));
        w(&mut p, ("sr1", "Q0"), ("r0", "1"));
        w(&mut p, ("r0", "2"), ("led0", "A"));
        w(&mut p, ("led0", "K"), ("b1", gnd));
        let mut m = Machine::new(p, SimInput::default()).expect("machine");
        let t = board_text(&mut m, "b1", 3000.0);
        let echo: f64 = t
            .lines()
            .rev()
            .find_map(|l| l.trim().strip_prefix("echo ")?.parse().ok())
            .unwrap_or_else(|| panic!("no echo time\n{t}"));
        assert!((echo - 30.0 * 58.3).abs() < 40.0, "echo {echo}\n{t}");
        let res = m.last.as_ref().expect("result");
        assert!(res.parts["led0"].on, "{kind}: Q0 LED off\n{t}");
        let angle = res.parts["sv1"].level;
        assert!((angle - 92.7).abs() < 4.0, "{kind}: servo at {angle}\n{t}");
    }

    /// A servo needs time to turn: its arm passes every angle on the way.
    #[test]
    fn a_servo_arm_turns_from_one_angle_to_the_next() {
        let program = "from machine import Pin, PWM\n\
            from time import sleep_ms\n\
            s = PWM(Pin(15))\n\
            s.freq(50)\n\
            s.duty_ns(544000)\n\
            sleep_ms(1000)\n\
            print('go')\n\
            s.duty_ns(2400000)\n\
            sleep_ms(3000)\n";
        let mut p = Project::default();
        p.parts
            .push(part("b1", "pico-w", &[("program", program)]));
        p.parts.push(part("sv1", "servo", &[]));
        p.wires.push(wire(("b1", "GP15"), ("sv1", "SIG")));
        p.wires.push(wire(("sv1", "V+"), ("b1", "VBUS")));
        p.wires.push(wire(("sv1", "GND"), ("b1", "GND.1")));
        let mut m = Machine::new(p, SimInput::default()).expect("machine");
        let mut text = String::new();
        while !text.contains("go") && m.ms < 10_000.0 {
            let out = m.step(10.0);
            text.extend(out.serial.into_values());
        }
        let at = |m: &Machine| m.last.as_ref().expect("result").parts["sv1"].level;
        assert!(text.contains("go"), "{text}");
        assert!(at(&m) < 10.0, "servo at {}", at(&m));
        // The window gets a picture of every step on the way to 180°.
        let (from, mut before, mut pictures, mut there) = (m.ms, at(&m), 0, None);
        while m.ms < from + 1500.0 {
            let shown = m.step(10.0).result.is_some();
            let now = at(&m);
            assert!(now >= before - 0.5, "went back from {before} to {now}");
            assert!(now - before < 5.0, "jumped from {before} to {now}");
            if now - before > 0.5 && shown {
                pictures += 1;
            }
            if now > 179.0 && there.is_none() {
                there = Some(m.ms - from);
            }
            before = now;
        }
        let took = there.expect("reached 180 degrees");
        assert!((300.0..800.0).contains(&took), "took {took} ms");
        assert!(pictures > 30, "{pictures} pictures");
    }

    #[test]
    fn pico_micropython_drives_timed_parts() {
        micropython_timed_parts(
            "pico-w",
            [
                ("GP15", 15),
                ("GP2", 2),
                ("GP3", 3),
                ("GP4", 4),
                ("GP5", 5),
                ("GP6", 6),
            ],
            "VBUS",
            "3V3",
            "GND.1",
        );
    }

    #[test]
    fn micropython_floats_and_sleep_are_right_on_every_board() {
        // The first float in a task and float division once went wrong on
        // the ESP32 (lazy FPU switch-on, division helper instructions).
        let code = "import time, math\n\
                    print('F', 1.0, 1000 * 1.0, 1 / 3, -7.5 / 2.5, math.sqrt(2))\n\
                    a = time.ticks_ms()\n\
                    time.sleep(1)\n\
                    print('S', time.ticks_diff(time.ticks_ms(), a))\n";
        for kind in ["esp32-devkit", "esp8266-nodemcu", "pico-w"] {
            let mut p = Project::default();
            p.parts.push(part("b1", kind, &[("program", code)]));
            let mut m = Machine::new(p, SimInput::default()).expect("machine");
            let t = board_text(&mut m, "b1", 4000.0);
            let f = t
                .lines()
                .find(|l| l.starts_with("F "))
                .unwrap_or_else(|| panic!("{kind}: {t}"));
            let v: Vec<f64> = f[2..]
                .split_whitespace()
                .map(|x| x.parse().expect("number"))
                .collect();
            assert_eq!(v[0], 1.0, "{kind}: {f}");
            assert_eq!(v[1], 1000.0, "{kind}: {f}");
            assert!((v[2] - 1.0 / 3.0).abs() < 1e-5, "{kind}: {f}");
            assert_eq!(v[3], -3.0, "{kind}: {f}");
            assert!((v[4] - 2f64.sqrt()).abs() < 1e-5, "{kind}: {f}");
            let s = t
                .lines()
                .find(|l| l.starts_with("S "))
                .unwrap_or_else(|| panic!("{kind}: {t}"));
            let ms: f64 = s[2..].trim().parse().expect("ms");
            assert!((ms - 1000.0).abs() < 20.0, "{kind}: slept {ms} ms");
        }
    }

    #[test]
    fn pico_first_adc_reading_is_right() {
        // ADC(26) switches the pin's pull-down off; the first read must
        // already see the voltage without it.
        let code = "from machine import ADC\nprint('V', ADC(26).read_u16())\n";
        let mut p = Project::default();
        p.parts.push(part("b1", "pico-w", &[("program", code)]));
        p.parts.push(part("pot1", "potentiometer", &[]));
        p.wires.push(wire(("pot1", "1"), ("b1", "3V3")));
        p.wires.push(wire(("pot1", "2"), ("b1", "GND.1")));
        p.wires.push(wire(("pot1", "wiper"), ("b1", "GP26")));
        let mut m = Machine::new(p, SimInput::default()).expect("machine");
        let t = board_text(&mut m, "b1", 2000.0);
        let v: u32 = t
            .lines()
            .find_map(|l| l.strip_prefix("V ")?.trim().parse().ok())
            .unwrap_or_else(|| panic!("{t}"));
        assert!((32000..33500).contains(&v), "first reading {v}");
    }

    #[test]
    fn esp32_micropython_drives_timed_parts() {
        micropython_timed_parts(
            "esp32-devkit",
            [
                ("D13", 13),
                ("D5", 5),
                ("D18", 18),
                ("D19", 19),
                ("D21", 21),
                ("D22", 22),
            ],
            "VIN",
            "3V3",
            "GND.1",
        );
    }

    #[test]
    fn esp8266_micropython_drives_timed_parts() {
        micropython_timed_parts(
            "esp8266-nodemcu",
            [
                ("D1", 5),
                ("D5", 14),
                ("D6", 12),
                ("D7", 13),
                ("D2", 4),
                ("D8", 15),
            ],
            "VIN",
            "3V3.1",
            "GND.1",
        );
    }

    /// An LCD (0x27) and an OLED (0x3C) on one I2C bus, driven by
    /// MicroPython on board `kind`. `make` creates the bus as `i2c`.
    fn micropython_i2c(kind: &str, make: &str, sda: &str, scl: &str, vcc: &str, gnd: &str) {
        let code = format!(
            "from machine import Pin, I2C, SoftI2C\n\
             import time\n\
             {make}\n\
             print('scan', i2c.scan())\n\
             def nib(n, rs):\n    v = (n << 4) | 8 | rs\n    i2c.writeto(0x27, bytes([v, v | 4, v]))\n\
             def send(b, rs):\n    nib(b >> 4, rs)\n    nib(b & 15, rs)\n\
             for n in (3, 3, 3, 2):\n    nib(n, 0)\n\
             for c in (0x28, 0x0C, 0x01, 0x06):\n    send(c, 0)\n\
             for ch in 'Hi there':\n    send(ord(ch), 1)\n\
             for c in (0xAE, 0x20, 0x00, 0xA1, 0xC8, 0x8D, 0x14, 0xAF, 0x21, 0, 127, 0x22, 0, 7):\n    i2c.writeto(0x3C, bytes([0x80, c]))\n\
             i2c.writeto(0x3C, b'\\x40' + b'\\xff' * 16)\n\
             print('read', i2c.readfrom(0x27, 1))\n\
             print('done')\n"
        );
        let mut p = Project::default();
        p.parts.push(part("b1", kind, &[("program", &code)]));
        p.parts.push(part("lcd1", "lcd-i2c", &[]));
        p.parts.push(part("oled1", "oled-ssd1306", &[]));
        for d in ["lcd1", "oled1"] {
            p.wires.push(wire(("b1", sda), (d, "SDA")));
            p.wires.push(wire(("b1", scl), (d, "SCL")));
            p.wires.push(wire((d, "VCC"), ("b1", vcc)));
            p.wires.push(wire((d, "GND"), ("b1", gnd)));
        }
        let mut m = Machine::new(p, SimInput::default()).expect("machine");
        let t = board_text(&mut m, "b1", 3000.0);
        assert!(t.contains("scan [39, 60]"), "{kind}: {t}");
        assert!(t.contains("read b'Y'"), "{kind}: {t}");
        assert!(t.contains("done"), "{kind}: {t}");
        assert!(
            lcd_text(&m, "lcd1").starts_with("Hi there"),
            "{kind}: {}",
            lcd_text(&m, "lcd1")
        );
        assert_eq!(oled_lit(&m, "oled1"), 128, "{kind}");
    }

    #[test]
    fn pico_micropython_uses_i2c_displays() {
        micropython_i2c(
            "pico-w",
            "i2c = I2C(0, sda=Pin(4), scl=Pin(5))",
            "GP4",
            "GP5",
            "VBUS",
            "GND.1",
        );
    }

    #[test]
    fn pico_micropython_uses_soft_i2c_displays() {
        micropython_i2c(
            "pico-w",
            "i2c = SoftI2C(sda=Pin(2), scl=Pin(3))",
            "GP2",
            "GP3",
            "VBUS",
            "GND.1",
        );
    }

    #[test]
    fn esp32_micropython_uses_i2c_displays() {
        micropython_i2c(
            "esp32-devkit",
            "i2c = I2C(0, sda=Pin(21), scl=Pin(22))",
            "D21",
            "D22",
            "VIN",
            "GND.1",
        );
    }

    #[test]
    fn esp32_micropython_uses_soft_i2c_displays() {
        micropython_i2c(
            "esp32-devkit",
            "i2c = SoftI2C(sda=Pin(21), scl=Pin(22))",
            "D21",
            "D22",
            "VIN",
            "GND.1",
        );
    }

    #[test]
    fn esp8266_micropython_uses_i2c_displays() {
        micropython_i2c(
            "esp8266-nodemcu",
            "i2c = I2C(sda=Pin(4), scl=Pin(5))",
            "D2",
            "D1",
            "VIN",
            "GND.1",
        );
    }

    /// The usual MicroPython drivers (copied onto the board for the program):
    /// an LCD library `lcd_mod` and ssd1306.
    fn micropython_drivers(kind: &str, make: &str, lcd_mod: &str, pins: (&str, &str, &str, &str)) {
        let code = format!(
            "from machine import Pin, I2C, SoftI2C\n\
             from {lcd_mod} import I2cLcd\n\
             import ssd1306\n\
             {make}\n\
             lcd = I2cLcd(i2c, 0x27, 2, 16)\n\
             lcd.putstr('Driver OK')\n\
             lcd.move_to(0, 1)\n\
             lcd.putstr('Line 2')\n\
             oled = ssd1306.SSD1306_I2C(128, 64, i2c)\n\
             oled.fill(0)\n\
             oled.fill_rect(0, 0, 8, 8, 1)\n\
             oled.show()\n\
             print('drivers done')\n"
        );
        let (sda, scl, vcc, gnd) = pins;
        let mut p = Project::default();
        p.parts.push(part("b1", kind, &[("program", &code)]));
        p.parts.push(part("lcd1", "lcd-i2c", &[]));
        p.parts.push(part("oled1", "oled-ssd1306", &[]));
        for d in ["lcd1", "oled1"] {
            p.wires.push(wire(("b1", sda), (d, "SDA")));
            p.wires.push(wire(("b1", scl), (d, "SCL")));
            p.wires.push(wire((d, "VCC"), ("b1", vcc)));
            p.wires.push(wire((d, "GND"), ("b1", gnd)));
        }
        let mut m = Machine::new(p, SimInput::default()).expect("machine");
        let t = board_text(&mut m, "b1", 4000.0);
        assert!(t.contains("drivers done"), "{kind}: {t}");
        let shown = lcd_text(&m, "lcd1");
        assert_eq!(shown, "Driver OK       |Line 2          ", "{kind}");
        assert_eq!(oled_lit(&m, "oled1"), 64, "{kind}");
    }

    #[test]
    fn pico_runs_the_usual_display_drivers() {
        micropython_drivers(
            "pico-w",
            "i2c = I2C(0, sda=Pin(4), scl=Pin(5), freq=400000)",
            "pico_i2c_lcd",
            ("GP4", "GP5", "VBUS", "GND.1"),
        );
    }

    #[test]
    fn esp32_runs_the_usual_display_drivers() {
        micropython_drivers(
            "esp32-devkit",
            "i2c = SoftI2C(sda=Pin(21), scl=Pin(22))",
            "machine_i2c_lcd",
            ("D21", "D22", "VIN", "GND.1"),
        );
    }

    #[test]
    fn esp8266_runs_the_usual_display_drivers() {
        micropython_drivers(
            "esp8266-nodemcu",
            "i2c = I2C(sda=Pin(4), scl=Pin(5))",
            "i2c_lcd",
            ("D2", "D1", "VIN", "GND.1"),
        );
    }

    #[test]
    fn finds_the_imported_libraries() {
        assert!(imports("import ssd1306\n", "ssd1306"));
        assert!(imports("from pico_i2c_lcd import I2cLcd", "pico_i2c_lcd"));
        assert!(imports("import time, ssd1306", "ssd1306"));
        assert!(!imports("import ssd1306x", "ssd1306"));
        assert!(library_setup("print(1)").is_empty());
        let s = library_setup("from i2c_lcd import I2cLcd").concat();
        assert!(s.contains("open('lcd_api.py', 'w')") && s.contains("open('i2c_lcd.py', 'w')"));
    }

    /// A DHT11 read by MicroPython's dht module on board `kind`.
    fn micropython_dht(kind: &str, data: (&str, u8), vcc: &str, gnd: &str) {
        let code = format!(
            "import dht, time\nfrom machine import Pin\n\
             d = dht.DHT11(Pin({}))\n\
             for i in range(2):\n    d.measure()\n    print('T', d.temperature(), 'H', d.humidity())\n    time.sleep(1)\n",
            data.1
        );
        let mut p = Project::default();
        p.parts.push(part("b1", kind, &[("program", &code)]));
        p.parts
            .push(part("dht1", "dht11", &[("temp", "31"), ("humidity", "47")]));
        p.wires.push(wire(("b1", data.0), ("dht1", "DATA")));
        p.wires.push(wire(("dht1", "VCC"), ("b1", vcc)));
        p.wires.push(wire(("dht1", "GND"), ("b1", gnd)));
        let mut m = Machine::new(p, SimInput::default()).expect("machine");
        let t = board_text(&mut m, "b1", 4000.0);
        assert!(t.contains("T 31 H 47"), "{kind}: {t}");
    }

    #[test]
    fn pico_reads_a_dht11() {
        micropython_dht("pico-w", ("GP15", 15), "3V3", "GND.1");
    }

    #[test]
    fn esp32_reads_a_dht11() {
        micropython_dht("esp32-devkit", ("D15", 15), "3V3", "GND.1");
    }

    #[test]
    fn esp8266_reads_a_dht11() {
        micropython_dht("esp8266-nodemcu", ("D5", 14), "3V3.1", "GND.1");
    }

    #[test]
    fn uno_reads_a_dht11_with_the_adafruit_library() {
        let hex = include_str!("../tests/fixtures/dht11.hex");
        let mut p = Project::default();
        p.parts
            .push(part("uno1", "arduino-uno", &[("program", hex)]));
        p.parts
            .push(part("dht1", "dht11", &[("temp", "28"), ("humidity", "65")]));
        p.wires.push(wire(("uno1", "D2"), ("dht1", "DATA")));
        p.wires.push(wire(("dht1", "VCC"), ("uno1", "5V")));
        p.wires.push(wire(("dht1", "GND"), ("uno1", "GND.1")));
        let mut m = Machine::new(p, SimInput::default()).expect("machine");
        let t = board_text(&mut m, "uno1", 3500.0);
        assert!(t.contains("T 28 H 65"), "{t}");
    }

    /// An AT89C51 on a 5 V supply with crystal, capacitors and EA tied high;
    /// `extra` adds parts and wires.
    fn chip_circuit(hex: &str, kind: &str, crystal: bool, ea: bool) -> Project {
        let mut p = Project::default();
        p.parts.push(part("u1", kind, &[("program", hex)]));
        p.parts.push(part("ps", "dc-supply", &[("volts", "5")]));
        let mut w = |a: (&str, &str), b: (&str, &str)| {
            let mut x = wire(a, b);
            x.id = format!("w{}", p.wires.len());
            p.wires.push(x);
        };
        w(("ps", "+"), ("u1", "VCC"));
        w(("ps", "-"), ("u1", "GND"));
        if ea {
            w(("u1", "EA"), ("u1", "VCC"));
        }
        if crystal {
            p.parts.push(part("x1", "crystal", &[("mhz", "12")]));
            p.parts.push(part("c1", "capacitor-ceramic", &[]));
            p.parts.push(part("c2", "capacitor-ceramic", &[]));
            let mut w = |a: (&str, &str), b: (&str, &str)| {
                let mut x = wire(a, b);
                x.id = format!("w{}", p.wires.len());
                p.wires.push(x);
            };
            w(("x1", "1"), ("u1", "XTAL1"));
            w(("x1", "2"), ("u1", "XTAL2"));
            w(("c1", "1"), ("u1", "XTAL1"));
            w(("c1", "2"), ("u1", "GND"));
            w(("c2", "1"), ("u1", "XTAL2"));
            w(("c2", "2"), ("u1", "GND"));
        }
        p
    }

    fn add_wire(p: &mut Project, a: (&str, &str), b: (&str, &str)) {
        let mut x = wire(a, b);
        x.id = format!("w{}", p.wires.len());
        p.wires.push(x);
    }

    /// LED from +5 V through 330 ohm into P1.0: lit when the pin is low.
    fn with_led(mut p: Project) -> Project {
        p.parts.push(part("r1", "resistor", &[("ohms", "330")]));
        p.parts.push(part("led1", "led", &[]));
        add_wire(&mut p, ("u1", "VCC"), ("r1", "1"));
        add_wire(&mut p, ("r1", "2"), ("led1", "A"));
        add_wire(&mut p, ("led1", "K"), ("u1", "P1.0"));
        p
    }

    fn led_changes(m: &mut Machine, steps: usize) -> usize {
        let mut last = None;
        let mut n = 0;
        for _ in 0..steps {
            let out = m.step(10.0);
            if let Some(r) = out.result {
                let lit = r.parts["led1"].on;
                if last.is_some_and(|l| l != lit) {
                    n += 1;
                }
                last = Some(lit);
            }
        }
        n
    }

    #[test]
    fn at89c51_blinks_an_led_when_wired_correctly() {
        let hex = include_str!("../tests/fixtures/mcs51/t0blink.hex");
        let mut m = Machine::new(
            with_led(chip_circuit(hex, "at89c51", true, true)),
            SimInput::default(),
        )
        .unwrap();
        // 50 ms per change: about 20 changes in a second.
        let n = led_changes(&mut m, 100);
        assert!((18..=21).contains(&n), "{n}");
        assert!(
            m.last.as_ref().unwrap().warnings.is_empty(),
            "{:?}",
            m.last.as_ref().unwrap().warnings
        );
    }

    #[test]
    fn at89c51_needs_crystal_and_ea() {
        let hex = include_str!("../tests/fixtures/mcs51/t0blink.hex");
        for (crystal, ea, says) in [(false, true, "no clock"), (true, false, "EA (pin 31)")] {
            let mut m = Machine::new(
                with_led(chip_circuit(hex, "at89c51", crystal, ea)),
                SimInput::default(),
            )
            .unwrap();
            assert_eq!(led_changes(&mut m, 50), 0);
            let w = &m.last.as_ref().unwrap().warnings;
            assert!(w.iter().any(|x| x.contains(says)), "{w:?}");
        }
    }

    #[test]
    fn at89c51_held_in_reset_by_rst_high() {
        let hex = include_str!("../tests/fixtures/mcs51/t0blink.hex");
        let mut p = with_led(chip_circuit(hex, "at89c51", true, true));
        p.parts.push(part("b1", "push-button-2pin", &[]));
        add_wire(&mut p, ("u1", "VCC"), ("b1", "1"));
        add_wire(&mut p, ("b1", "2"), ("u1", "RST"));
        let mut m = Machine::new(
            p,
            SimInput {
                pressed: vec!["b1".into()],
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(led_changes(&mut m, 50), 0);
        assert!(m
            .last
            .as_ref()
            .unwrap()
            .warnings
            .iter()
            .any(|x| x.contains("reset")));
        m.set_input(vec![], vec![]);
        assert!(led_changes(&mut m, 50) >= 8);
    }

    #[test]
    fn at89s52_writes_to_a_parallel_lcd_in_4_bit_mode() {
        let hex = include_str!("../tests/fixtures/mcs51/lcd4.hex");
        let mut p = chip_circuit(hex, "at89s52", true, true);
        p.parts.push(part("lcd", "lcd-16x2", &[]));
        p.parts
            .push(part("pot", "potentiometer", &[("position", "20")]));
        for (a, b) in [
            (("lcd", "VSS"), ("u1", "GND")),
            (("lcd", "VDD"), ("u1", "VCC")),
            (("lcd", "RW"), ("u1", "GND")),
            (("lcd", "RS"), ("u1", "P2.0")),
            (("lcd", "E"), ("u1", "P2.1")),
            (("lcd", "D4"), ("u1", "P2.4")),
            (("lcd", "D5"), ("u1", "P2.5")),
            (("lcd", "D6"), ("u1", "P2.6")),
            (("lcd", "D7"), ("u1", "P2.7")),
            (("lcd", "A"), ("u1", "VCC")),
            (("lcd", "K"), ("u1", "GND")),
            (("pot", "1"), ("u1", "GND")),
            (("pot", "2"), ("u1", "VCC")),
            (("pot", "wiper"), ("lcd", "V0")),
        ] {
            add_wire(&mut p, a, b);
        }
        let mut m = Machine::new(p, SimInput::default()).unwrap();
        for _ in 0..30 {
            m.step(20.0);
        }
        assert_eq!(lcd_text(&m, "lcd"), "HELLO 8051      |VSA Simulator   ");
        let res = m.last.as_ref().unwrap();
        let sc = res.parts["lcd"].screen.as_ref().unwrap();
        assert!(sc.light, "backlight");
        assert!(sc.contrast > 150, "contrast {}", sc.contrast);
    }

    #[test]
    fn at89c51_serial_reaches_the_monitor() {
        let hex = include_str!("../tests/fixtures/mcs51/echo2.hex");
        // echo2 uses Timer 2, which the AT89C52 has.
        let mut p = chip_circuit(hex, "at89c52", true, true);
        p.parts
            .iter_mut()
            .find(|q| q.id == "x1")
            .unwrap()
            .props
            .insert("mhz".into(), "11.0592".into());
        let mut m = Machine::new(p, SimInput::default()).unwrap();
        let t = board_text(&mut m, "u1", 100.0);
        assert_eq!(t, "HI");
        m.send_serial("u1", "ok");
        let t = board_text(&mut m, "u1", 100.0);
        assert_eq!(t, "OK");
    }

    /// A bare ATmega chip on a 5 V supply. `clock` is "crystal" (16 MHz
    /// crystal and capacitors) or an Inspector choice such as "rc8".
    fn atmega_circuit(hex: &str, kind: &str, clock: &str, avcc: bool) -> Project {
        let spec = bare_spec(kind);
        let mut p = Project::default();
        let props = [("program", hex), ("clock", clock)];
        p.parts.push(part("u1", kind, &props));
        p.parts.push(part("ps", "dc-supply", &[("volts", "5")]));
        add_wire(&mut p, ("ps", "+"), ("u1", spec.vcc));
        add_wire(&mut p, ("ps", "-"), ("u1", spec.gnd));
        if avcc {
            add_wire(&mut p, ("u1", "AVCC"), ("u1", spec.vcc));
        }
        if clock == "crystal" {
            p.parts.push(part("x1", "crystal", &[("mhz", "16")]));
            p.parts.push(part("c1", "capacitor-ceramic", &[]));
            p.parts.push(part("c2", "capacitor-ceramic", &[]));
            add_wire(&mut p, ("x1", "1"), ("u1", spec.xtal1));
            add_wire(&mut p, ("x1", "2"), ("u1", spec.xtal2));
            add_wire(&mut p, ("c1", "1"), ("u1", spec.xtal1));
            add_wire(&mut p, ("c1", "2"), ("u1", spec.gnd));
            add_wire(&mut p, ("c2", "1"), ("u1", spec.xtal2));
            add_wire(&mut p, ("c2", "2"), ("u1", spec.gnd));
        }
        p
    }

    /// LED `id` from a chip pin through 330 ohm to ground: lit when the pin is high.
    fn led_on_pin(p: &mut Project, id: &str, pin: &str, gnd: &str) {
        let r = format!("r{id}");
        p.parts.push(part(&r, "resistor", &[("ohms", "330")]));
        p.parts.push(part(id, "led", &[]));
        add_wire(p, ("u1", pin), (&r, "1"));
        add_wire(p, (&r, "2"), (id, "A"));
        add_wire(p, (id, "K"), ("u1", gnd));
    }

    fn warnings(m: &Machine) -> Vec<String> {
        m.last
            .as_ref()
            .map(|r| r.warnings.clone())
            .unwrap_or_default()
    }

    #[test]
    fn atmega16_blinks_with_a_crystal_and_slower_on_the_internal_8_mhz_clock() {
        let hex = include_str!("../tests/fixtures/atmega/m16_blink.hex");
        for (clock, changes) in [("crystal", 10), ("rc8", 5)] {
            let mut p = atmega_circuit(hex, "atmega16", clock, true);
            led_on_pin(&mut p, "led1", "PB0", "GND.1");
            let mut m = Machine::new(p, SimInput::default()).unwrap();
            // The program toggles PB0 every 100 ms of a 16 MHz clock.
            let n = led_changes(&mut m, 100);
            assert!(
                (changes - 1..=changes + 1).contains(&n),
                "{clock}: {n} {:?}",
                warnings(&m)
            );
            assert!(warnings(&m).is_empty(), "{:?}", warnings(&m));
        }
        let mut m = Machine::new(
            atmega_circuit(hex, "atmega16", "crystal", true),
            SimInput::default(),
        )
        .unwrap();
        assert_eq!(board_text(&mut m, "u1", 520.0), "012345");
    }

    #[test]
    fn atmega16_needs_a_clock_and_reset_high() {
        let hex = include_str!("../tests/fixtures/atmega/m16_blink.hex");
        let mut p = atmega_circuit(hex, "atmega16", "rc8", true);
        p.parts[0].props.insert("clock".into(), "crystal".into());
        led_on_pin(&mut p, "led1", "PB0", "GND.1");
        let mut m = Machine::new(p, SimInput::default()).unwrap();
        assert_eq!(led_changes(&mut m, 30), 0);
        assert!(
            warnings(&m).iter().any(|w| w.contains("no clock")),
            "{:?}",
            warnings(&m)
        );

        let mut p = atmega_circuit(hex, "atmega16", "crystal", true);
        led_on_pin(&mut p, "led1", "PB0", "GND.1");
        p.parts.push(part("b1", "push-button-2pin", &[]));
        add_wire(&mut p, ("u1", "RESET"), ("b1", "1"));
        add_wire(&mut p, ("b1", "2"), ("u1", "GND.1"));
        let mut m = Machine::new(
            p,
            SimInput {
                pressed: vec!["b1".into()],
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(led_changes(&mut m, 30), 0);
        assert!(warnings(&m).iter().any(|w| w.contains("held in reset")));
        m.set_input(vec![], vec![]);
        assert!(led_changes(&mut m, 50) >= 4);
    }

    #[test]
    fn atmega16_reads_a_potentiometer_only_with_avcc_wired() {
        let hex = include_str!("../tests/fixtures/atmega/m16_adc.hex");
        for avcc in [true, false] {
            let mut p = atmega_circuit(hex, "atmega16", "crystal", avcc);
            p.parts
                .push(part("pot", "potentiometer", &[("position", "25")]));
            add_wire(&mut p, ("pot", "1"), ("u1", "GND.1"));
            add_wire(&mut p, ("pot", "2"), ("u1", "VCC"));
            add_wire(&mut p, ("pot", "wiper"), ("u1", "PA0"));
            let mut m = Machine::new(p, SimInput::default()).unwrap();
            let text = board_text(&mut m, "u1", 300.0);
            let last: u32 = text.lines().last().unwrap().trim().parse().unwrap();
            if avcc {
                assert!((200..=320).contains(&last), "{text}");
            } else {
                assert_eq!(last, 0);
                assert!(warnings(&m).iter().any(|w| w.contains("AVCC (pin 30)")));
            }
        }
    }

    #[test]
    fn atmega32_counts_presses_on_int0() {
        let hex = include_str!("../tests/fixtures/atmega/m32_int0.hex");
        let mut p = atmega_circuit(hex, "atmega32", "rc8", true);
        led_on_pin(&mut p, "led1", "PB0", "GND.1");
        led_on_pin(&mut p, "led2", "PB1", "GND.1");
        p.parts.push(part("b1", "push-button-2pin", &[]));
        add_wire(&mut p, ("u1", "PD2"), ("b1", "1"));
        add_wire(&mut p, ("b1", "2"), ("u1", "GND.1"));
        let mut m = Machine::new(p, SimInput::default()).unwrap();
        // Let the program turn on the pull-up before the first press.
        for _ in 0..5 {
            m.step(10.0);
        }
        for _ in 0..3 {
            m.set_input(vec!["b1".into()], vec![]);
            for _ in 0..5 {
                m.step(10.0);
            }
            m.set_input(vec![], vec![]);
            for _ in 0..5 {
                m.step(10.0);
            }
        }
        let r = m.last.as_ref().unwrap();
        assert!(r.parts["led1"].on && r.parts["led2"].on, "{:?}", r.warnings);
    }

    #[test]
    fn atmega8_and_atmega128_run_arduino_sketches() {
        for (kind, hex) in [
            (
                "atmega8",
                include_str!("../tests/fixtures/atmega/arduino_m8.hex"),
            ),
            (
                "atmega128",
                include_str!("../tests/fixtures/atmega/arduino_m128.hex"),
            ),
        ] {
            let gnd = bare_spec(kind).gnd;
            let mut p = atmega_circuit(hex, kind, "crystal", true);
            led_on_pin(&mut p, "led1", "PB5", gnd);
            let mut m = Machine::new(p, SimInput::default()).unwrap();
            let text = board_text(&mut m, "u1", 600.0);
            assert!(text.starts_with("Hello from the chip"), "{kind}: {text}");
            assert!(text.contains("ms=500 a0="), "{kind}: {text}");
            let n = led_changes(&mut m, 100);
            assert!((3..=5).contains(&n), "{kind}: {n}");
        }
    }

    #[test]
    fn development_boards_run_with_their_own_crystal() {
        // ATmega16/32 board: USB power, 16 MHz crystal and reset pull-up on the board.
        let hex = include_str!("../tests/fixtures/atmega/m16_blink.hex");
        let mut p = Project::default();
        p.parts.push(part(
            "u1",
            "dev-atmega16",
            &[("program", hex), ("chip", "atmega32")],
        ));
        led_on_pin(&mut p, "led1", "PB0", "GND.1");
        let mut m = Machine::new(p, SimInput::default()).unwrap();
        let n = led_changes(&mut m, 100);
        assert!((9..=11).contains(&n), "{n} {:?}", warnings(&m));
        assert!(warnings(&m).is_empty(), "{:?}", warnings(&m));

        // 8051 board at 12 MHz: the LED from 5V into P1.0 blinks 20 times a second.
        let hex = include_str!("../tests/fixtures/mcs51/t0blink.hex");
        let mut p = Project::default();
        p.parts.push(part(
            "u1",
            "dev-8051",
            &[("program", hex), ("chip", "at89c51"), ("mhz", "12")],
        ));
        p.parts.push(part("r1", "resistor", &[("ohms", "330")]));
        p.parts.push(part("led1", "led", &[]));
        add_wire(&mut p, ("u1", "5V"), ("r1", "1"));
        add_wire(&mut p, ("r1", "2"), ("led1", "A"));
        add_wire(&mut p, ("led1", "K"), ("u1", "P1.0"));
        let mut m = Machine::new(p, SimInput::default()).unwrap();
        let n = led_changes(&mut m, 100);
        assert!((18..=21).contains(&n), "{n} {:?}", warnings(&m));
    }

    #[test]
    fn three_leg_crystal_needs_no_extra_capacitors() {
        let hex = include_str!("../tests/fixtures/atmega/m16_blink.hex");
        let mut p = atmega_circuit(hex, "atmega16", "rc8", true);
        p.parts[0].props.insert("clock".into(), "crystal".into());
        p.parts.push(part("x1", "crystal-caps", &[("mhz", "16")]));
        add_wire(&mut p, ("x1", "X1"), ("u1", "XTAL2"));
        add_wire(&mut p, ("x1", "X2"), ("u1", "XTAL1"));
        add_wire(&mut p, ("x1", "GND"), ("u1", "GND.1"));
        led_on_pin(&mut p, "led1", "PB0", "GND.1");
        let mut m = Machine::new(p, SimInput::default()).unwrap();
        let n = led_changes(&mut m, 100);
        assert!((9..=11).contains(&n), "{n}");
        assert!(warnings(&m).is_empty(), "{:?}", warnings(&m));
    }
}
