//! 8051 emulator tests with programs compiled by SDCC (sources next to the .hex files).

use vra_core::mcs51::{parse_hex, Mcs51, PinOut, Variant};

fn load(name: &str, v: Variant, hz: f64) -> Mcs51 {
    let path = format!(
        "{}/tests/fixtures/mcs51/{name}.hex",
        env!("CARGO_MANIFEST_DIR")
    );
    let text = std::fs::read_to_string(path).unwrap();
    Mcs51::new(v, parse_hex(&text, v).unwrap(), hz)
}

#[test]
fn timer0_interrupt_blinks_every_50ms() {
    let mut m = load("t0blink", Variant::At89c51, 12e6);
    let mut changes = Vec::new();
    let mut last = m.pin_out(1, 0);
    for ms in 0..1000u32 {
        m.run_ms(1.0);
        let now = m.pin_out(1, 0);
        if now != last {
            changes.push(ms + 1);
            last = now;
        }
    }
    assert_eq!(changes.len(), 19, "{changes:?}");
    for w in changes.windows(2) {
        assert!((w[1] - w[0]).abs_diff(50) <= 1, "{changes:?}");
    }
    // P2 shows the tick counter.
    assert_eq!(m.latch(2), 19);
    assert!(m.fault.is_none());
}

#[test]
fn int0_edges_and_t1_counter() {
    let mut m = load("int0", Variant::At89c52, 12e6);
    m.run_ms(5.0);
    for _ in 0..7 {
        m.set_input(3, 2, false);
        m.set_input(3, 5, false);
        m.run_ms(1.0);
        m.set_input(3, 2, true);
        m.set_input(3, 5, true);
        m.run_ms(1.0);
    }
    assert_eq!(m.latch(2), 7, "INT0 count");
    assert_eq!(m.latch(0), 7, "T1 counter");
    // P0 is open drain: ones float, zeros pull low.
    assert_eq!(m.pin_out(0, 0), PinOut::Float);
    assert_eq!(m.pin_out(0, 3), PinOut::Low);
    assert_eq!(m.pin_out(1, 0), PinOut::PullUp);
}

#[test]
fn serial_with_timer2_baud_rate() {
    let mut m = load("echo2", Variant::At89s52, 11_059_200.0);
    m.run_ms(10.0);
    assert_eq!(m.serial_out, b"HI");
    m.serial_send(b"abc1");
    // 4 bytes in and out at 9600 baud take about 4.2 ms each way.
    m.run_ms(3.0);
    assert!(m.serial_out.len() < 6, "too fast: {:?}", m.serial_out);
    m.run_ms(10.0);
    assert_eq!(m.serial_out, b"HIABC1");
}

#[test]
fn watchdog_resets_when_not_fed() {
    let mut m = load("wdt", Variant::At89s52, 12e6);
    // 16384 machine cycles at 1 MHz = 16.4 ms.
    m.run_ms(100.0);
    assert!((5..=6).contains(&m.wdt_resets), "{}", m.wdt_resets);
    // The AT89C52 has no watchdog.
    let mut c = load("wdt", Variant::At89c52, 12e6);
    c.run_ms(100.0);
    assert_eq!(c.wdt_resets, 0);
}

#[test]
fn sdcc_maths_and_printf() {
    let mut m = load("math", Variant::At89s52, 11_059_200.0);
    m.run_ms(400.0);
    let out = String::from_utf8_lossy(&m.serial_out).to_string();
    // Same output as the reference simulator gives for this program.
    assert!(out.starts_with("A 66476732 -437387\nB 610 "), "{out}");
}

#[test]
fn program_too_big_for_chip() {
    let mut text = String::new();
    // One data byte at 0x1800 (6 KB): fits the 8 KB C52 but not the 4 KB C51.
    let rec = [1u8, 0x18, 0x00, 0, 0x00];
    let sum = rec
        .iter()
        .fold(0u8, |a, b| a.wrapping_add(*b))
        .wrapping_neg();
    text.push_str(&format!(
        ":{}{:02X}\n:00000001FF\n",
        rec.iter().map(|b| format!("{b:02X}")).collect::<String>(),
        sum
    ));
    assert!(parse_hex(&text, Variant::At89c52).is_ok());
    assert!(parse_hex(&text, Variant::At89c51)
        .unwrap_err()
        .contains("4 KB"));
}

#[test]
fn arduino_hex_is_refused_with_a_clear_message() {
    let path = format!("{}/tests/fixtures/blink.hex", env!("CARGO_MANIFEST_DIR"));
    let text = std::fs::read_to_string(path).unwrap();
    let e = parse_hex(&text, Variant::At89s52).unwrap_err();
    assert!(e.contains("Arduino"), "{e}");
}
