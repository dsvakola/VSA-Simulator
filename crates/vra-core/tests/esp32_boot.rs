use vra_core::esp32::{self, Esp32, PinOut};

fn run_ms(e: &mut Esp32, ms: u64) -> String {
    for _ in 0..ms {
        e.run(esp32::CPU_HZ / 1000);
        assert!(e.fault().is_none(), "{:?}", e.fault());
    }
    String::from_utf8_lossy(&e.sys.io.serial_out).to_string()
}

#[test]
fn blink_sketch_prints_and_blinks() {
    let mut e = Esp32::new(include_bytes!("fixtures/esp32-blink.bin")).expect("image");
    let text = run_ms(&mut e, 400);
    assert!(text.contains("Blink32 started"), "{text}");
    assert!(!text.contains("E ("), "error in the start-up log: {text}");
    let on = e.sys.io.pin_out(2);
    let text = run_ms(&mut e, 500);
    assert!(
        text.contains("LED ON") && text.contains("LED OFF"),
        "{text}"
    );
    assert_ne!(on, e.sys.io.pin_out(2), "GPIO2 did not change");
}

#[test]
fn inputs_sketch_reads_button_and_pot() {
    let mut e = Esp32::new(include_bytes!("fixtures/esp32-iotest.bin")).expect("image");
    let text = run_ms(&mut e, 500);
    assert!(text.contains("button=0 pot=0"), "{text}");
    assert_eq!(e.sys.io.pin_out(15), PinOut::Input { pull: 1 });
    // Press the button (GPIO15 to ground) and turn the pot (GPIO34) half way.
    e.sys.io.ext_drive = 1 << 15;
    e.sys.io.levels_set();
    e.sys.io.adc1[6] = 2048;
    e.sys.io.serial_out.clear();
    let text = run_ms(&mut e, 500);
    assert!(text.contains("button=1 pot=2048"), "{text}");
    assert_eq!(e.sys.io.pin_out(2), PinOut::Digital(true));
    assert_eq!(e.sys.io.pin_out(4), PinOut::Pwm(0.5));
}

#[test]
fn rejects_files_that_are_not_esp32_programs() {
    assert!(esp32::program_image(b":100000000C9434000C9446000C9446000C944600").is_err());
    let img = esp32::program_image(include_bytes!("fixtures/esp32-blink.bin")).expect("ok");
    assert_eq!(
        esp32::from_base64(&esp32::to_base64(&img)).as_deref(),
        Some(&img[..])
    );
}
