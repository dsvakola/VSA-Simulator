use vra_core::rp2040::{Pico, PinOut};

fn boot() -> Pico {
    let mut p = Pico::new(include_bytes!("../firmware/pico-micropython.bin"));
    for _ in 0..200 {
        p.run(1_250_000);
        assert!(p.fault().is_none(), "{:?}", p.fault());
        if String::from_utf8_lossy(&p.chip.uart_out).contains(">>> ") {
            return p;
        }
    }
    panic!("no prompt: {}", String::from_utf8_lossy(&p.chip.uart_out));
}

fn out(p: &Pico) -> String {
    String::from_utf8_lossy(&p.chip.uart_out).to_string()
}

/// Sends a program through the raw REPL and runs for `ms` of chip time.
fn run_code(p: &mut Pico, code: &str, ms: u64) {
    p.chip.uart_out.clear();
    p.chip.uart_send(b"\r\x03\x03\x01");
    p.chip.uart_send(code.as_bytes());
    p.chip.uart_send(b"\x04");
    for _ in 0..ms {
        p.run(125_000);
        assert!(p.fault().is_none(), "{:?}\n{}", p.fault(), out(p));
    }
}

#[test]
fn micropython_boots_to_prompt() {
    let p = boot();
    println!("{:.1} ms\n{}", p.millis(), out(&p));
}

#[test]
fn maths_and_text_work() {
    let mut p = boot();
    run_code(&mut p, "print(7*6, 2**100, 10/4, 'x'*3, sum(range(100)))\nimport math\nprint(math.sqrt(2), math.sin(1.0), int('ff',16), 17//5, -17%5)\n", 400);
    let o = out(&p);
    println!("{o}");
    assert!(
        o.contains("42 1267650600228229401496703205376 2.5 xxx 4950"),
        "{o}"
    );
    assert!(o.contains("1.414214 0.841471 255 3 3"), "{o}");
}

#[test]
fn blink_on_gp15_toggles_every_200_ms() {
    let mut p = boot();
    let code = "from machine import Pin\nimport time\nled = Pin(15, Pin.OUT)\nwhile True:\n    led.toggle()\n    time.sleep(0.2)\n";
    run_code(&mut p, code, 300);
    let start = p.millis();
    let mut changes = vec![];
    let mut last = p.chip.pin_out(15);
    while p.millis() - start < 1100.0 {
        p.run(12_500);
        let now = p.chip.pin_out(15);
        if now != last {
            changes.push(p.millis());
            last = now;
        }
    }
    println!("{}\nchanges {changes:?}", out(&p));
    assert!(matches!(last, PinOut::Digital(_)));
    assert!(changes.len() >= 5, "{changes:?}");
    for w in changes.windows(2) {
        let gap = w[1] - w[0];
        assert!((gap - 200.0).abs() < 3.0, "gap {gap}");
    }
}

#[test]
#[ignore]
fn busy_loop_speed() {
    let mut p = boot();
    run_code(&mut p, "import time\nn=0\nt=time.ticks_ms()\nwhile time.ticks_diff(time.ticks_ms(), t) < 1000:\n    n += 1\nprint('loops', n)\n", 0);
    let t0 = std::time::Instant::now();
    p.run(125_000_000);
    p.run(12_500_000);
    let wall = t0.elapsed().as_secs_f64();
    println!("{} \nwall {wall:.2} s for 1.1 s chip time", out(&p));
}

#[test]
fn python_language_features_work() {
    let mut p = boot();
    let code = r#"
class A:
    def __init__(self, v): self.v = v
    def __repr__(self): return 'A(%d)' % self.v
def gen(n):
    for i in range(n): yield i * i
d = {k: k ** 2 for k in range(5)}
try:
    raise ValueError('bad')
except ValueError as e:
    msg = str(e)
x = 3.14159
print([A(i) for i in range(3)], list(gen(5)), d[4], msg, f'{x:.2f}', '{:>5}|'.format('ab'), sorted([3,1,2], reverse=True))
print(round(2.675, 2), 1e10, 7 // -2, divmod(-7, 2), hex(255), bytes([65, 66]), 'abc'.upper(), max([1, 9, 3]), abs(-2.5))
import struct, json, random
print(struct.pack('<HI', 1, 2), json.dumps({'a': [1, 2]}), 0 <= random.random() < 1)
"#;
    run_code(&mut p, code, 500);
    let o = out(&p);
    println!("{o}");
    assert!(
        o.contains("[A(0), A(1), A(2)] [0, 1, 4, 9, 16] 16 bad 3.14    ab| [3, 2, 1]"),
        "{o}"
    );
    assert!(o.contains("1e+10 -4 (-4, 1) 0xff b'AB' ABC 9 2.5"), "{o}");
    assert!(
        o.contains("b'\\x01\\x00\\x02\\x00\\x00\\x00' {\"a\": [1, 2]} True"),
        "{o}"
    );
}

#[test]
fn pwm_and_pin_interrupts_work() {
    let mut p = boot();
    let code = "from machine import Pin, PWM\nimport time\npw = PWM(Pin(16))\npw.freq(1000)\npw.duty_u16(16384)\nn = 0\ndef h(pin):\n    global n\n    n += 1\nb = Pin(14, Pin.IN, Pin.PULL_UP)\nb.irq(trigger=Pin.IRQ_FALLING, handler=h)\nwhile True:\n    time.sleep_ms(50)\n    print('n', n)\n";
    p.chip.ext_in |= 1 << 14;
    run_code(&mut p, code, 100);
    let PinOut::Pwm(d) = p.chip.pin_out(16) else {
        panic!("{:?}", p.chip.pin_out(16))
    };
    assert!((d - 0.25).abs() < 0.01, "{d}");
    for _ in 0..3 {
        p.chip.ext_in &= !(1 << 14);
        p.chip.levels_set();
        p.run(1_250_000);
        p.chip.ext_in |= 1 << 14;
        p.chip.levels_set();
        p.run(1_250_000);
    }
    p.run(12_500_000);
    let o = out(&p);
    assert!(o.trim_end().ends_with("n 3"), "{o}");
}
