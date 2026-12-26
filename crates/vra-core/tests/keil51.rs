//! Keil-style 8051 C and A51 assembly, built with the bundled compiler and the
//! built-in assembler, run on the circuit of the 8051 Blink example.
//! Set VSA_MCS51_BUNDLE to an unpacked SDCC bundle for the C programs.

use std::sync::atomic::AtomicBool;
use vra_build::mcs51::{build, Chip51, Lang51, Options51};
use vra_core::examples;
use vra_core::run::Machine;

const KEIL_C: &str = r#"#include <reg52.h>
#include <intrins.h>
#include <stdio.h>

sbit LED = P1^0;
bit toggled;
unsigned char code msg[] = "Keil style";
volatile unsigned int ticks;

void timer0(void) interrupt 1 using 1
{
  TH0 = 0xFC; TL0 = 0x66;
  ticks++;
}

void delay_ms(unsigned int ms)
{
  unsigned int start = ticks;
  while ((unsigned int)(ticks - start) < ms) _nop_();
}

void main(void)
{
  unsigned char r = 0x81;
  SCON = 0x50; TMOD = 0x21; TH1 = 0xFD; TR1 = 1; TI = 1;
  TH0 = 0xFC; TL0 = 0x66; ET0 = 1; EA = 1; TR0 = 1;
  printf("%s\n", msg);
  r = _crol_(r, 1);
  printf("crol %u\n", (unsigned int)r);
  while (1) {
    LED = !LED;
    toggled = !toggled;
    printf("LED %u\n", (unsigned int)LED);
    delay_ms(500);
  }
}
"#;

const A51: &str = r#"$MOD51
; Blink an LED on P1.0 and print "Hi" on the serial port.
LED     BIT  P1.0
COUNT   EQU  250

        ORG  0000H
        LJMP MAIN

        ORG  0030H
MAIN:   MOV  SCON, #50H
        MOV  TMOD, #20H
        MOV  TH1, #0FDH
        SETB TR1
        MOV  DPTR, #TEXT
SEND:   CLR  A
        MOVC A, @A+DPTR
        JZ   LOOP
        MOV  SBUF, A
        JNB  TI, $
        CLR  TI
        INC  DPTR
        SJMP SEND
LOOP:   CPL  LED
        MOV  R5, #2
D1:     MOV  R6, #COUNT
D2:     MOV  R7, #COUNT
D3:     DJNZ R7, D3
        DJNZ R6, D2
        DJNZ R5, D1
        SJMP LOOP
TEXT:   DB   'Hi from A51', 0DH, 0AH, 0
        END
"#;

fn run(hex: String) -> (String, Vec<String>) {
    let (_, mut p) = examples::open("8051", "01-Blink").unwrap();
    for part in &mut p.parts {
        if part.props.contains_key("program") {
            part.props.insert("program".into(), hex.clone());
        }
    }
    let mut m = Machine::new(p, Default::default()).expect("machine");
    let mut serial = String::new();
    let mut led = Vec::new();
    let mut level = String::new();
    let mut t = 0.0;
    while t < 3000.0 {
        let out = m.step(20.0);
        for s in out.serial.values() {
            serial.push_str(s);
        }
        if let Some(r) = out.result {
            for (id, st) in r.parts {
                if id.starts_with("led") {
                    level = format!("{:.0}", st.level);
                }
            }
        }
        t += 20.0;
        if (t as u64).is_multiple_of(100) {
            led.push(level.clone());
        }
    }
    (serial, led)
}

#[test]
fn a51_program_runs() {
    let cancel = AtomicBool::new(false);
    let o = Options51 {
        bundle: std::path::Path::new("."),
        work: &std::env::temp_dir().join("vsa-a51"),
        chip: Chip51::for_kind("at89s52").unwrap(),
        lang: Lang51::Asm,
        code: A51,
        cancel: &cancel,
    };
    let b = build(&o).unwrap_or_else(|e| panic!("{e}"));
    let (serial, led) = run(b.hex);
    eprintln!("A51 serial: {serial:?}\n  LED: {led:?}");
    assert!(serial.contains("Hi from A51"));
    assert!(led.iter().any(|l| l == "1") && led.iter().any(|l| l == "0"));
}

#[test]
fn keil_c_program_runs() {
    let Ok(bundle) = std::env::var("VSA_MCS51_BUNDLE") else {
        eprintln!("VSA_MCS51_BUNDLE not set: skipped");
        return;
    };
    let cancel = AtomicBool::new(false);
    let o = Options51 {
        bundle: std::path::Path::new(&bundle),
        work: &std::env::temp_dir().join("vsa-keil"),
        chip: Chip51::for_kind("at89s52").unwrap(),
        lang: Lang51::C,
        code: KEIL_C,
        cancel: &cancel,
    };
    let b = build(&o).unwrap_or_else(|e| panic!("{e:?}"));
    eprintln!("flash {} ram {} warnings {:?}", b.flash, b.ram, b.warnings);
    let (serial, led) = run(b.hex);
    eprintln!("Keil serial: {serial:?}\n  LED: {led:?}");
    assert!(serial.contains("Keil style"));
    assert!(serial.contains("crol 3"));
    assert!(led.iter().any(|l| l == "1") && led.iter().any(|l| l == "0"));
}
