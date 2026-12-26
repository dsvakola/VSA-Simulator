//! AVR emulator for the chips on the Arduino boards: the ATmega328P (Uno
//! and Nano) and the ATmega2560 (Mega 2560).
//!
//! It runs the real machine code from a `.hex` file exported by the Arduino
//! IDE: the full AVR instruction set used by avr-gcc (with the 3-byte
//! program counter, ELPM, EIJMP and EICALL of the 256 KB chip), the 8-bit and
//! 16-bit timers (so `millis()`, `delay()` and `analogWrite()` work), the I/O
//! ports, the ADC (`analogRead()`), the serial ports (`Serial`, and
//! `Serial1` to `Serial3` on the Mega), I2C (`Wire`), SPI, the EEPROM, and the
//! external and pin-change interrupts.
//!
//! Each chip is described by an [`Mcu`] table: memory sizes, register
//! addresses, pins and interrupt vectors. The emulator itself is shared.

use crate::pins::PinBus;
use std::collections::VecDeque;

pub const F_CPU: u64 = 16_000_000;
/// Cycles run before the timers and pins catch up (16 = 1 microsecond).
const PERIPHERAL_BATCH: u64 = 16;
/// Largest flash of any chip (the ATmega2560).
const MAX_FLASH: usize = 256 * 1024;
/// Most ports of any chip (A to L, without I).
const MAX_PORTS: usize = 11;

// Data-space addresses shared by the ATmega328P and ATmega2560.
const TIFR0: usize = 0x35;
const PCIFR: usize = 0x3B;
const EIFR: usize = 0x3C;
const EIMSK: usize = 0x3D;
const EECR: usize = 0x3F;
const EEDR: usize = 0x40;
const EEARL: usize = 0x41;
const SPCR: usize = 0x4C;
const SPSR: usize = 0x4D;
const SPDR: usize = 0x4E;
const RAMPZ: usize = 0x5B;
const EIND: usize = 0x5C;
const SPL: usize = 0x5D;
const SPH: usize = 0x5E;
const SREG: usize = 0x5F;
const PCICR: usize = 0x68;
const EICRA: usize = 0x69;
const EICRB: usize = 0x6A;
const PCMSK0: usize = 0x6B;
const TIMSK0: usize = 0x6E;
const ADCL: usize = 0x78;
const ADCH: usize = 0x79;
const ADCSRA: usize = 0x7A;
const ADCSRB: usize = 0x7B;
const ADMUX: usize = 0x7C;
const TWBR: usize = 0xB8;
const TWSR: usize = 0xB9;
const TWDR: usize = 0xBB;
const TWCR: usize = 0xBC;

/// Control register A of each timer (0 to 5). 8-bit timers (0 and 2) have
/// A, B, TCNT, OCRA, OCRB from there; 16-bit timers have A, B, C, -, TCNTL,
/// TCNTH, ICRL, ICRH, OCRAL, OCRAH, OCRBL, OCRBH, OCRCL, OCRCH.
const TIMER_BASE: [usize; 6] = [0x44, 0x80, 0xB0, 0x90, 0xA0, 0x120];

// Status register bits.
const C: u8 = 0;
const Z: u8 = 1;
const N: u8 = 2;
const V: u8 = 3;
const S: u8 = 4;
const H: u8 = 5;
const T: u8 = 6;
const I: u8 = 7;

/// A pin as (port number in [`Mcu::ports`], bit).
pub type PortPin = (u8, u8);

/// One USART: its first register (UCSRnA), pins and interrupt vectors.
pub struct Usart {
    pub base: usize,
    pub rx: PortPin,
    pub tx: PortPin,
    /// RX complete, data register empty, TX complete.
    pub vec: [u8; 3],
}

/// Everything that differs between the chips.
pub struct Mcu {
    pub name: &'static str,
    /// The boards that use this chip, for messages.
    pub board: &'static str,
    /// The board name in the Arduino IDE's Tools > Board menu.
    pub ide_board: &'static str,
    pub flash: usize,
    /// Size of the data space: registers, I/O and RAM.
    pub data: usize,
    pub ram_start: usize,
    pub eeprom: usize,
    /// 22-bit program counter: 3-byte return addresses.
    pub pc22: bool,
    /// Number of entries in the interrupt vector table.
    pub vectors: usize,
    /// PINx address of each port. Pin numbers are port * 8 + bit.
    pub ports: &'static [usize],
    /// Port letters, for messages.
    pub port_names: &'static str,
    /// Timers present (0 to 5).
    pub timers: &'static [usize],
    /// 16-bit timers with an output compare C channel.
    pub has_ocrc: bool,
    pub usarts: &'static [Usart],
    /// Pins a timer channel (0 = A, 1 = B, 2 = C) drives in PWM modes.
    pub pwm: &'static [(PortPin, u8, u8)],
    /// INT0, INT1, ... pins.
    pub ints: &'static [PortPin],
    /// Pins behind each bit of PCMSK0, PCMSK1, PCMSK2.
    pub pcint: [[Option<PortPin>; 8]; 3],
    pub adc_channels: usize,
    /// SDA and SCL of the I2C interface.
    pub twi: (PortPin, PortPin),
    /// SCK, MOSI, MISO of the SPI interface.
    pub spi: (PortPin, PortPin, PortPin),
    pub vec: Vectors,
    /// Older chips (ATmega8/16/32/128) with their own register addresses.
    pub legacy: Option<&'static Legacy>,
}

/// How an older chip's registers map onto the emulator's own layout (which
/// follows the ATmega328P and ATmega2560). Its RAM starts at
/// [`LEGACY_RAM`] inside the emulator.
pub struct Legacy {
    /// First RAM address on the real chip.
    pub ram_start: usize,
    pub sram: usize,
    /// What each I/O address of the real chip is.
    pub map: &'static [(u16, Lm)],
    /// ATmega128: timer 0 has the prescaler of the others' timer 2, and
    /// timer 2 the prescaler of the others' timer 0.
    pub swap_t02: bool,
    /// ATmega8: one-word (RJMP) interrupt vectors.
    pub one_word_vectors: bool,
    /// ADMUX value that reads the bandgap, and its reading against 5 V.
    pub bandgap: (u8, u16),
}

/// One I/O register of an older chip.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Lm {
    /// Kept, but does nothing in the simulator.
    None,
    /// The same register at another address.
    To(u16),
    /// TCCR0 or TCCR2: WGM, COM and clock select in one register.
    Tccr(u8),
    /// TIFR, TIMSK: flags of several timers in one register.
    Tifr,
    Timsk,
    /// ETIFR, ETIMSK of the ATmega128 (timer 3 and OCR1C).
    Etifr,
    Etimsk,
    /// GICR, GIFR: INT0..INT2 enables and flags.
    Gicr,
    Gifr,
    /// MCUCR: sense control of INT0 and INT1.
    Mcucr,
    /// MCUCSR: ISC2 (sense of INT2).
    Mcucsr,
    /// UBRRH and UCSRC share one address (URSEL picks UCSRC).
    UbrrhUcsrc(u16),
}

/// Where an older chip's RAM starts inside the emulator.
const LEGACY_RAM: usize = 0x200;

/// TIFR and TIMSK bits: (timer, bit in its own TIFRn/TIMSKn).
const TIFR_BITS: [(usize, u8); 8] = [
    (0, 0),
    (0, 1),
    (1, 0),
    (1, 2),
    (1, 1),
    (1, 5),
    (2, 0),
    (2, 1),
];
/// ETIFR and ETIMSK bits of the ATmega128 (bits 6 and 7 unused).
const ETIFR_BITS: [(usize, u8); 6] = [(1, 3), (3, 0), (3, 3), (3, 2), (3, 1), (3, 5)];
/// GICR and GIFR bits 5, 6, 7 are INT2, INT0, INT1.
const GICR_BITS: [(u8, u8); 3] = [(6, 0), (7, 1), (5, 2)];

/// Interrupt vector numbers (0 = not on this chip).
pub struct Vectors {
    pub int: [u8; 8],
    pub pcint: [u8; 3],
    /// Compare A, compare B, compare C, overflow of each timer.
    pub timer: [[u8; 4]; 6],
    pub spi: u8,
    pub adc: u8,
    pub twi: u8,
}

const fn pb(port: u8) -> [Option<PortPin>; 8] {
    [
        Some((port, 0)),
        Some((port, 1)),
        Some((port, 2)),
        Some((port, 3)),
        Some((port, 4)),
        Some((port, 5)),
        Some((port, 6)),
        Some((port, 7)),
    ]
}

/// ATmega328P: Arduino Uno and Nano. Ports B, C, D are numbered 0, 1, 2.
pub static ATMEGA328P: Mcu = Mcu {
    name: "ATmega328P",
    board: "Arduino Uno or Nano",
    ide_board: "Arduino Uno (or Arduino Nano)",
    flash: 32 * 1024,
    data: 0x900,
    ram_start: 0x100,
    eeprom: 1024,
    pc22: false,
    vectors: 26,
    ports: &[0x23, 0x26, 0x29],
    port_names: "BCD",
    timers: &[0, 1, 2],
    has_ocrc: false,
    usarts: &[Usart {
        base: 0xC0,
        rx: (2, 0),
        tx: (2, 1),
        vec: [18, 19, 20],
    }],
    pwm: &[
        ((2, 6), 0, 0),
        ((2, 5), 0, 1),
        ((0, 1), 1, 0),
        ((0, 2), 1, 1),
        ((0, 3), 2, 0),
        ((2, 3), 2, 1),
    ],
    ints: &[(2, 2), (2, 3)],
    pcint: [
        pb(0),
        [
            Some((1, 0)),
            Some((1, 1)),
            Some((1, 2)),
            Some((1, 3)),
            Some((1, 4)),
            Some((1, 5)),
            Some((1, 6)),
            None,
        ],
        pb(2),
    ],
    adc_channels: 8,
    twi: ((1, 4), (1, 5)),
    spi: ((0, 5), (0, 3), (0, 4)),
    vec: Vectors {
        int: [1, 2, 0, 0, 0, 0, 0, 0],
        pcint: [3, 4, 5],
        timer: [
            [14, 15, 0, 16],
            [11, 12, 0, 13],
            [7, 8, 0, 9],
            [0; 4],
            [0; 4],
            [0; 4],
        ],
        spi: 17,
        adc: 21,
        twi: 24,
    },
    legacy: None,
};

/// ATmega2560: Arduino Mega 2560. Ports A to L (no I) are numbered 0 to 10.
pub static ATMEGA2560: Mcu = Mcu {
    name: "ATmega2560",
    board: "Arduino Mega 2560",
    ide_board: "Arduino Mega or Mega 2560",
    flash: 256 * 1024,
    data: 0x2200,
    ram_start: 0x200,
    eeprom: 4096,
    pc22: true,
    vectors: 57,
    ports: &[
        0x20, 0x23, 0x26, 0x29, 0x2C, 0x2F, 0x32, 0x100, 0x103, 0x106, 0x109,
    ],
    port_names: "ABCDEFGHJKL",
    timers: &[0, 1, 2, 3, 4, 5],
    has_ocrc: true,
    usarts: &[
        Usart {
            base: 0xC0,
            rx: (4, 0),
            tx: (4, 1),
            vec: [25, 26, 27],
        },
        Usart {
            base: 0xC8,
            rx: (3, 2),
            tx: (3, 3),
            vec: [36, 37, 38],
        },
        Usart {
            base: 0xD0,
            rx: (7, 0),
            tx: (7, 1),
            vec: [51, 52, 53],
        },
        Usart {
            base: 0x130,
            rx: (8, 0),
            tx: (8, 1),
            vec: [54, 55, 56],
        },
    ],
    pwm: &[
        ((1, 7), 0, 0),  // D13: OC0A (also OC1C)
        ((6, 5), 0, 1),  // D4
        ((1, 5), 1, 0),  // D11
        ((1, 6), 1, 1),  // D12
        ((1, 7), 1, 2),  // D13
        ((1, 4), 2, 0),  // D10
        ((7, 6), 2, 1),  // D9
        ((4, 3), 3, 0),  // D5
        ((4, 4), 3, 1),  // D2
        ((4, 5), 3, 2),  // D3
        ((7, 3), 4, 0),  // D6
        ((7, 4), 4, 1),  // D7
        ((7, 5), 4, 2),  // D8
        ((10, 3), 5, 0), // D46
        ((10, 4), 5, 1), // D45
        ((10, 5), 5, 2), // D44
    ],
    ints: &[
        (3, 0),
        (3, 1),
        (3, 2),
        (3, 3),
        (4, 4),
        (4, 5),
        (4, 6),
        (4, 7),
    ],
    pcint: [
        pb(1),
        [
            Some((4, 0)),
            Some((8, 0)),
            Some((8, 1)),
            Some((8, 2)),
            Some((8, 3)),
            Some((8, 4)),
            Some((8, 5)),
            Some((8, 6)),
        ],
        pb(9),
    ],
    adc_channels: 16,
    twi: ((3, 1), (3, 0)),
    spi: ((1, 1), (1, 2), (1, 3)),
    vec: Vectors {
        int: [1, 2, 3, 4, 5, 6, 7, 8],
        pcint: [9, 10, 11],
        timer: [
            [21, 22, 0, 23],
            [17, 18, 19, 20],
            [13, 14, 0, 15],
            [32, 33, 34, 35],
            [42, 43, 44, 45],
            [47, 48, 49, 50],
        ],
        spi: 24,
        adc: 29,
        twi: 39,
    },
    legacy: None,
};

// ---------- Older chips: ATmega8, ATmega16, ATmega32, ATmega128 ----------

use Lm::{Gicr, Gifr, Mcucr, Mcucsr, Tccr, Tifr, Timsk, To, UbrrhUcsrc};

/// I/O map shared by the ATmega16 and ATmega32 (ports A to D become the
/// emulator's 0x20, 0x23, 0x26, 0x29).
const M16_MAP: &[(u16, Lm)] = &[
    (0x20, To(0xB8)), // TWBR
    (0x21, To(0xB9)), // TWSR
    (0x22, To(0xBA)), // TWAR
    (0x23, To(0xBB)), // TWDR
    (0x24, To(0x78)), // ADCL
    (0x25, To(0x79)), // ADCH
    (0x26, To(0x7A)), // ADCSRA
    (0x27, To(0x7C)), // ADMUX
    (0x29, To(0xC4)), // UBRRL
    (0x2A, To(0xC1)), // UCSRB
    (0x2B, To(0xC0)), // UCSRA
    (0x2C, To(0xC6)), // UDR
    (0x2D, To(0x4C)), // SPCR
    (0x2E, To(0x4D)), // SPSR
    (0x2F, To(0x4E)), // SPDR
    (0x30, To(0x29)), // PIND
    (0x31, To(0x2A)),
    (0x32, To(0x2B)),
    (0x33, To(0x26)), // PINC
    (0x34, To(0x27)),
    (0x35, To(0x28)),
    (0x36, To(0x23)), // PINB
    (0x37, To(0x24)),
    (0x38, To(0x25)),
    (0x39, To(0x20)), // PINA
    (0x3A, To(0x21)),
    (0x3B, To(0x22)),
    (0x3C, To(0x3F)), // EECR
    (0x3D, To(0x40)), // EEDR
    (0x3E, To(0x41)), // EEARL
    (0x3F, To(0x42)), // EEARH
    (0x40, UbrrhUcsrc(0xC0)),
    (0x43, To(0xB3)), // OCR2
    (0x44, To(0xB2)), // TCNT2
    (0x45, Tccr(2)),
    (0x46, To(0x86)), // ICR1
    (0x47, To(0x87)),
    (0x48, To(0x8A)), // OCR1B
    (0x49, To(0x8B)),
    (0x4A, To(0x88)), // OCR1A
    (0x4B, To(0x89)),
    (0x4C, To(0x84)), // TCNT1
    (0x4D, To(0x85)),
    (0x4E, To(0x81)), // TCCR1B
    (0x4F, To(0x80)), // TCCR1A
    (0x52, To(0x46)), // TCNT0
    (0x53, Tccr(0)),
    (0x54, Mcucsr),
    (0x55, Mcucr),
    (0x56, To(0xBC)), // TWCR
    (0x58, Tifr),
    (0x59, Timsk),
    (0x5A, Gifr),
    (0x5B, Gicr),
    (0x5C, To(0x47)), // OCR0
    (0x5D, To(0x5D)), // SPL
    (0x5E, To(0x5E)), // SPH
    (0x5F, To(0x5F)), // SREG
];

/// I/O map of the ATmega8: like the ATmega16 without port A, OCR0 and INT2.
const M8_MAP: &[(u16, Lm)] = &[
    (0x20, To(0xB8)),
    (0x21, To(0xB9)),
    (0x22, To(0xBA)),
    (0x23, To(0xBB)),
    (0x24, To(0x78)),
    (0x25, To(0x79)),
    (0x26, To(0x7A)),
    (0x27, To(0x7C)),
    (0x29, To(0xC4)),
    (0x2A, To(0xC1)),
    (0x2B, To(0xC0)),
    (0x2C, To(0xC6)),
    (0x2D, To(0x4C)),
    (0x2E, To(0x4D)),
    (0x2F, To(0x4E)),
    (0x30, To(0x29)), // PIND
    (0x31, To(0x2A)),
    (0x32, To(0x2B)),
    (0x33, To(0x26)), // PINC
    (0x34, To(0x27)),
    (0x35, To(0x28)),
    (0x36, To(0x23)), // PINB
    (0x37, To(0x24)),
    (0x38, To(0x25)),
    (0x3C, To(0x3F)),
    (0x3D, To(0x40)),
    (0x3E, To(0x41)),
    (0x3F, To(0x42)),
    (0x40, UbrrhUcsrc(0xC0)),
    (0x43, To(0xB3)),
    (0x44, To(0xB2)),
    (0x45, Tccr(2)),
    (0x46, To(0x86)),
    (0x47, To(0x87)),
    (0x48, To(0x8A)),
    (0x49, To(0x8B)),
    (0x4A, To(0x88)),
    (0x4B, To(0x89)),
    (0x4C, To(0x84)),
    (0x4D, To(0x85)),
    (0x4E, To(0x81)),
    (0x4F, To(0x80)),
    (0x52, To(0x46)),
    (0x53, Tccr(0)),
    (0x55, Mcucr),
    (0x56, To(0xBC)),
    (0x58, Tifr),
    (0x59, Timsk),
    (0x5A, Gifr),
    (0x5B, Gicr),
    (0x5D, To(0x5D)),
    (0x5E, To(0x5E)),
    (0x5F, To(0x5F)),
];

/// I/O map of the ATmega128 (ports A to G become the emulator's 0x20 to
/// 0x32, as on the ATmega2560; timer 3 and USART1 as on the ATmega2560).
const M128_MAP: &[(u16, Lm)] = &[
    (0x20, To(0x2F)), // PINF
    (0x21, To(0x2C)), // PINE
    (0x22, To(0x2D)),
    (0x23, To(0x2E)),
    (0x24, To(0x78)), // ADC
    (0x25, To(0x79)),
    (0x26, To(0x7A)),
    (0x27, To(0x7C)),
    (0x29, To(0xC4)), // UBRR0L
    (0x2A, To(0xC1)), // UCSR0B
    (0x2B, To(0xC0)), // UCSR0A
    (0x2C, To(0xC6)), // UDR0
    (0x2D, To(0x4C)),
    (0x2E, To(0x4D)),
    (0x2F, To(0x4E)),
    (0x30, To(0x29)), // PIND
    (0x31, To(0x2A)),
    (0x32, To(0x2B)),
    (0x33, To(0x26)), // PINC
    (0x34, To(0x27)),
    (0x35, To(0x28)),
    (0x36, To(0x23)), // PINB
    (0x37, To(0x24)),
    (0x38, To(0x25)),
    (0x39, To(0x20)), // PINA
    (0x3A, To(0x21)),
    (0x3B, To(0x22)),
    (0x3C, To(0x3F)), // EECR
    (0x3D, To(0x40)),
    (0x3E, To(0x41)),
    (0x3F, To(0x42)),
    (0x43, To(0xB3)), // OCR2
    (0x44, To(0xB2)), // TCNT2
    (0x45, Tccr(2)),
    (0x46, To(0x86)), // ICR1
    (0x47, To(0x87)),
    (0x48, To(0x8A)), // OCR1B
    (0x49, To(0x8B)),
    (0x4A, To(0x88)), // OCR1A
    (0x4B, To(0x89)),
    (0x4C, To(0x84)), // TCNT1
    (0x4D, To(0x85)),
    (0x4E, To(0x81)),
    (0x4F, To(0x80)),
    (0x51, To(0x47)), // OCR0
    (0x52, To(0x46)), // TCNT0
    (0x53, Tccr(0)),
    (0x56, Tifr),
    (0x57, Timsk),
    (0x58, To(0x3C)), // EIFR
    (0x59, To(0x3D)), // EIMSK
    (0x5A, To(0x6A)), // EICRB
    (0x5B, To(0x5B)), // RAMPZ
    (0x5D, To(0x5D)),
    (0x5E, To(0x5E)),
    (0x5F, To(0x5F)),
    (0x61, To(0x30)), // DDRF
    (0x62, To(0x31)), // PORTF
    (0x63, To(0x32)), // PING
    (0x64, To(0x33)),
    (0x65, To(0x34)),
    (0x6A, To(0x69)), // EICRA
    (0x70, To(0xB8)), // TWBR
    (0x71, To(0xB9)),
    (0x72, To(0xBA)),
    (0x73, To(0xBB)),
    (0x74, To(0xBC)), // TWCR
    (0x78, To(0x8C)), // OCR1C
    (0x79, To(0x8D)),
    (0x7A, To(0x82)), // TCCR1C
    (0x7C, Lm::Etifr),
    (0x7D, Lm::Etimsk),
    (0x80, To(0x96)), // ICR3
    (0x81, To(0x97)),
    (0x82, To(0x9C)), // OCR3C
    (0x83, To(0x9D)),
    (0x84, To(0x9A)), // OCR3B
    (0x85, To(0x9B)),
    (0x86, To(0x98)), // OCR3A
    (0x87, To(0x99)),
    (0x88, To(0x94)), // TCNT3
    (0x89, To(0x95)),
    (0x8A, To(0x91)), // TCCR3B
    (0x8B, To(0x90)), // TCCR3A
    (0x8C, To(0x92)), // TCCR3C
    (0x90, To(0xC5)), // UBRR0H
    (0x95, To(0xC2)), // UCSR0C
    (0x98, To(0xCD)), // UBRR1H
    (0x99, To(0xCC)), // UBRR1L
    (0x9A, To(0xC9)), // UCSR1B
    (0x9B, To(0xC8)), // UCSR1A
    (0x9C, To(0xCE)), // UDR1
    (0x9D, To(0xCA)), // UCSR1C
];

const NO_PCINT: [[Option<PortPin>; 8]; 3] = [[None; 8]; 3];

/// ATmega8 (28-pin DIP). Ports B, C, D are numbered 0, 1, 2.
pub static ATMEGA8: Mcu = Mcu {
    name: "ATmega8",
    board: "ATmega8 chip",
    ide_board: "MiniCore > ATmega8",
    flash: 8 * 1024,
    data: LEGACY_RAM + 1024,
    ram_start: LEGACY_RAM,
    eeprom: 512,
    pc22: false,
    vectors: 19,
    ports: &[0x23, 0x26, 0x29],
    port_names: "BCD",
    timers: &[0, 1, 2],
    has_ocrc: false,
    usarts: &[Usart {
        base: 0xC0,
        rx: (2, 0),
        tx: (2, 1),
        vec: [11, 12, 13],
    }],
    pwm: &[((0, 1), 1, 0), ((0, 2), 1, 1), ((0, 3), 2, 0)],
    ints: &[(2, 2), (2, 3)],
    pcint: NO_PCINT,
    adc_channels: 8,
    twi: ((1, 4), (1, 5)),
    spi: ((0, 5), (0, 3), (0, 4)),
    vec: Vectors {
        int: [1, 2, 0, 0, 0, 0, 0, 0],
        pcint: [0; 3],
        timer: [
            [0, 0, 0, 9],
            [6, 7, 0, 8],
            [3, 0, 0, 4],
            [0; 4],
            [0; 4],
            [0; 4],
        ],
        spi: 10,
        adc: 14,
        twi: 17,
    },
    legacy: Some(&Legacy {
        ram_start: 0x60,
        sram: 1024,
        map: M8_MAP,
        swap_t02: false,
        one_word_vectors: true,
        bandgap: (14, 266),
    }),
};

/// ATmega16 (40-pin DIP). Ports A, B, C, D are numbered 0 to 3.
pub static ATMEGA16: Mcu = Mcu {
    name: "ATmega16",
    board: "ATmega16 chip",
    ide_board: "MightyCore > ATmega16",
    flash: 16 * 1024,
    data: LEGACY_RAM + 1024,
    ram_start: LEGACY_RAM,
    eeprom: 512,
    pc22: false,
    vectors: 21,
    ports: &[0x20, 0x23, 0x26, 0x29],
    port_names: "ABCD",
    timers: &[0, 1, 2],
    has_ocrc: false,
    usarts: &[Usart {
        base: 0xC0,
        rx: (3, 0),
        tx: (3, 1),
        vec: [11, 12, 13],
    }],
    pwm: &[
        ((1, 3), 0, 0),
        ((3, 5), 1, 0),
        ((3, 4), 1, 1),
        ((3, 7), 2, 0),
    ],
    ints: &[(3, 2), (3, 3), (1, 2)],
    pcint: NO_PCINT,
    adc_channels: 8,
    twi: ((2, 1), (2, 0)),
    spi: ((1, 7), (1, 5), (1, 6)),
    vec: Vectors {
        int: [1, 2, 18, 0, 0, 0, 0, 0],
        pcint: [0; 3],
        timer: [
            [19, 0, 0, 9],
            [6, 7, 0, 8],
            [3, 0, 0, 4],
            [0; 4],
            [0; 4],
            [0; 4],
        ],
        spi: 10,
        adc: 14,
        twi: 17,
    },
    legacy: Some(&Legacy {
        ram_start: 0x60,
        sram: 1024,
        map: M16_MAP,
        swap_t02: false,
        one_word_vectors: false,
        bandgap: (0x1E, 250),
    }),
};

/// ATmega32 (40-pin DIP): the ATmega16 with twice the memory and its
/// interrupt vectors in another order.
pub static ATMEGA32: Mcu = Mcu {
    name: "ATmega32",
    board: "ATmega32 chip",
    ide_board: "MightyCore > ATmega32",
    flash: 32 * 1024,
    data: LEGACY_RAM + 2048,
    ram_start: LEGACY_RAM,
    eeprom: 1024,
    pc22: false,
    vectors: 21,
    ports: &[0x20, 0x23, 0x26, 0x29],
    port_names: "ABCD",
    timers: &[0, 1, 2],
    has_ocrc: false,
    usarts: &[Usart {
        base: 0xC0,
        rx: (3, 0),
        tx: (3, 1),
        vec: [13, 14, 15],
    }],
    pwm: &[
        ((1, 3), 0, 0),
        ((3, 5), 1, 0),
        ((3, 4), 1, 1),
        ((3, 7), 2, 0),
    ],
    ints: &[(3, 2), (3, 3), (1, 2)],
    pcint: NO_PCINT,
    adc_channels: 8,
    twi: ((2, 1), (2, 0)),
    spi: ((1, 7), (1, 5), (1, 6)),
    vec: Vectors {
        int: [1, 2, 3, 0, 0, 0, 0, 0],
        pcint: [0; 3],
        timer: [
            [10, 0, 0, 11],
            [7, 8, 0, 9],
            [4, 0, 0, 5],
            [0; 4],
            [0; 4],
            [0; 4],
        ],
        spi: 12,
        adc: 16,
        twi: 19,
    },
    legacy: Some(&Legacy {
        ram_start: 0x60,
        sram: 2048,
        map: M16_MAP,
        swap_t02: false,
        one_word_vectors: false,
        bandgap: (0x1E, 250),
    }),
};

/// ATmega128 (64-pin TQFP on an adapter board). Ports A to G are numbered
/// 0 to 6.
pub static ATMEGA128: Mcu = Mcu {
    name: "ATmega128",
    board: "ATmega128 chip",
    ide_board: "MegaCore > ATmega128",
    flash: 128 * 1024,
    data: LEGACY_RAM + 4096,
    ram_start: LEGACY_RAM,
    eeprom: 4096,
    pc22: false,
    vectors: 35,
    ports: &[0x20, 0x23, 0x26, 0x29, 0x2C, 0x2F, 0x32],
    port_names: "ABCDEFG",
    timers: &[0, 1, 2, 3],
    has_ocrc: true,
    usarts: &[
        Usart {
            base: 0xC0,
            rx: (4, 0),
            tx: (4, 1),
            vec: [18, 19, 20],
        },
        Usart {
            base: 0xC8,
            rx: (3, 2),
            tx: (3, 3),
            vec: [30, 31, 32],
        },
    ],
    pwm: &[
        ((1, 4), 0, 0),
        ((1, 5), 1, 0),
        ((1, 6), 1, 1),
        ((1, 7), 1, 2),
        ((1, 7), 2, 0),
        ((4, 3), 3, 0),
        ((4, 4), 3, 1),
        ((4, 5), 3, 2),
    ],
    ints: &[
        (3, 0),
        (3, 1),
        (3, 2),
        (3, 3),
        (4, 4),
        (4, 5),
        (4, 6),
        (4, 7),
    ],
    pcint: NO_PCINT,
    adc_channels: 8,
    twi: ((3, 1), (3, 0)),
    spi: ((1, 1), (1, 2), (1, 3)),
    vec: Vectors {
        int: [1, 2, 3, 4, 5, 6, 7, 8],
        pcint: [0; 3],
        timer: [
            [15, 0, 0, 16],
            [12, 13, 24, 14],
            [9, 0, 0, 10],
            [26, 27, 28, 29],
            [0; 4],
            [0; 4],
        ],
        spi: 17,
        adc: 21,
        twi: 33,
    },
    legacy: Some(&Legacy {
        ram_start: 0x100,
        sram: 4096,
        map: M128_MAP,
        swap_t02: true,
        one_word_vectors: false,
        bandgap: (0x1E, 252),
    }),
};

/// The bare ATmega chips, by part kind.
pub fn chip_mcu(kind: &str) -> Option<&'static Mcu> {
    Some(match kind {
        "atmega8" => &ATMEGA8,
        "atmega16" => &ATMEGA16,
        "atmega32" => &ATMEGA32,
        "atmega128" => &ATMEGA128,
        _ => return None,
    })
}

/// Counts the JMP instructions at the start of flash: avr-gcc fills the
/// interrupt vector table with them, so the count tells the chip.
fn vector_jumps(flash: &[u8]) -> usize {
    (0..64)
        .take_while(|i| {
            let a = i * 4;
            a + 1 < flash.len()
                && (u16::from(flash[a]) | u16::from(flash[a + 1]) << 8) & 0xFE0E == 0x940C
        })
        .count()
}

/// Counts the RJMP instructions at the start of flash (the ATmega8's
/// interrupt vector table).
fn rjmp_vectors(flash: &[u8]) -> usize {
    (0..32)
        .take_while(|i| {
            let a = i * 2;
            a + 1 < flash.len() && flash[a + 1] & 0xF0 == 0xC0
        })
        .count()
}

/// Checks a .hex file and returns the size of the program in bytes. With a
/// chip, also checks that the program was built for it and fits.
pub fn program_size(text: &str, mcu: Option<&Mcu>) -> Result<usize, String> {
    match mcu {
        Some(m) => {
            let flash = parse_hex(text, m)?;
            Ok(flash.iter().rposition(|b| *b != 0xFF).map_or(0, |i| i + 1))
        }
        None => parse_image(text, &ATMEGA2560).map(|(_, end)| end),
    }
}

/// Reads an Intel HEX file into a flash image for `mcu`.
pub fn parse_hex(text: &str, mcu: &Mcu) -> Result<Vec<u8>, String> {
    let (mut flash, end) = parse_image(text, mcu)?;
    // A program built for the other chip cannot run: say which board to pick.
    // Mega programs may have more jumps after the table (EIND trampolines).
    // The ATmega8 uses one-word RJMP vectors; the others two-word JMPs.
    let jumps = vector_jumps(&flash);
    let built_for = if rjmp_vectors(&flash) >= ATMEGA8.vectors {
        Some(&ATMEGA8)
    } else {
        [&ATMEGA2560, &ATMEGA128, &ATMEGA328P, &ATMEGA16]
            .into_iter()
            .find(|m| jumps >= m.vectors)
    };
    if let Some(other) = built_for {
        // The ATmega16 and ATmega32 have the same number of vectors.
        let same = other.vectors == mcu.vectors && other.legacy.is_some() == mcu.legacy.is_some();
        if !same {
            let other_name = if other.legacy.is_some() {
                other.board.to_string()
            } else {
                format!("{} ({})", other.board, other.name)
            };
            let other_name = if std::ptr::eq(other, &ATMEGA16) {
                "ATmega16 or ATmega32 chip".to_string()
            } else {
                other_name
            };
            return Err(format!(
                "This program was compiled for the {other_name}, not for the {}. In the Arduino IDE choose Tools > Board > {}, then Sketch > Export Compiled Binary, and load the new .hex file.",
                mcu.board, mcu.ide_board
            ));
        }
    }
    if end > mcu.flash {
        return Err(format!(
            "This program is bigger than the {} KB memory of the {}.",
            mcu.flash / 1024,
            mcu.board
        ));
    }
    flash.truncate(mcu.flash);
    Ok(flash)
}

/// Reads an Intel HEX file into a 256 KB image; also returns the end of the
/// data. `mcu` only names the board in messages.
fn parse_image(text: &str, mcu: &Mcu) -> Result<(Vec<u8>, usize), String> {
    let mut flash = vec![0xFFu8; MAX_FLASH];
    let mut base: usize = 0;
    let mut end = 0;
    let mut any = false;
    for (n, raw) in text.lines().enumerate() {
        let line = raw.trim();
        if line.is_empty() {
            continue;
        }
        let bad = || format!("Line {} of the .hex file is not valid.", n + 1);
        let hex = line.strip_prefix(':').ok_or_else(bad)?;
        if hex.len() < 10 || hex.len() % 2 != 0 {
            return Err(bad());
        }
        let bytes: Vec<u8> = (0..hex.len() / 2)
            .map(|i| u8::from_str_radix(&hex[2 * i..2 * i + 2], 16))
            .collect::<Result<_, _>>()
            .map_err(|_| bad())?;
        let len = bytes[0] as usize;
        if bytes.len() != len + 5 {
            return Err(bad());
        }
        let sum = bytes.iter().fold(0u8, |a, b| a.wrapping_add(*b));
        if sum != 0 {
            return Err(format!(
                "Line {} of the .hex file has a wrong checksum.",
                n + 1
            ));
        }
        let addr = ((bytes[1] as usize) << 8) | bytes[2] as usize;
        let data = &bytes[4..4 + len];
        match bytes[3] {
            0 => {
                let start = base + addr;
                if start + len > MAX_FLASH {
                    return Err(format!(
                        "This program is bigger than the {} KB memory of the {}.",
                        mcu.flash / 1024,
                        mcu.board
                    ));
                }
                flash[start..start + len].copy_from_slice(data);
                end = end.max(start + len);
                any = true;
            }
            1 => break,
            2 if len == 2 => base = (((data[0] as usize) << 8) | data[1] as usize) << 4,
            4 if len == 2 => base = (((data[0] as usize) << 8) | data[1] as usize) << 16,
            3 | 5 => {}
            _ => return Err(bad()),
        }
    }
    if !any {
        return Err("The .hex file has no program in it.".to_string());
    }
    Ok((flash, end))
}

/// An 8-bit or 16-bit timer's counting state.
#[derive(Default, Clone)]
struct Timer {
    /// Clock cycles left over from the prescaler.
    acc: u64,
    /// Counting down (phase-correct modes).
    down: bool,
}

/// Snapshot of what the chip drives on one port pin.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum PinOut {
    /// High impedance input (with or without the internal pull-up).
    Input { pullup: bool },
    /// Driven high or low.
    Digital(bool),
    /// PWM from a timer, with the fraction of time it is high.
    Pwm(f64),
}

/// What a register below RAM does when it is read or written.
#[derive(Clone, Copy, PartialEq)]
enum Reg {
    Plain,
    /// PINx of port n: reads the pins, writing 1 toggles PORTx.
    Pin(u8),
    /// DDRx or PORTx: the outputs change.
    Port,
    /// Interrupt flags, cleared by writing 1.
    Flags,
    Ucsra(u8),
    Udr(u8),
    Adcsra,
    Twcr,
    Twsr,
    /// Low and high byte of a 16-bit timer register (shared TEMP latch).
    Lo16,
    Hi16,
    Eecr,
    Spdr,
}

pub struct Avr {
    pub mcu: &'static Mcu,
    flash: Vec<u8>,
    flash_mask: usize,
    /// Program counter mask (words).
    pc_mask: u32,
    data: Vec<u8>,
    regs: Vec<Reg>,
    eeprom: Vec<u8>,
    pc: u32,
    pub cycles: u64,
    /// Interrupts wait one instruction after SEI or RETI.
    irq_hold: bool,
    /// Clock cycles not yet given to the timers and pins.
    pending: u64,
    /// An interrupt flag or enable bit may have changed since the last check.
    irq_maybe: bool,
    timers: [Timer; 6],
    /// High byte latch for 16-bit timer registers.
    temp: u8,
    /// Levels the circuit puts on the input pins of each port.
    ext: [u8; MAX_PORTS],
    /// Pull-ups that were on when the circuit gave those levels.
    pulled: [u8; MAX_PORTS],
    /// ADC readings (0..1023) for channels 0..15.
    pub adc: [u16; 16],
    /// Bytes the program wrote to the first serial port (Serial).
    pub serial_out: Vec<u8>,
    /// Bytes written to Serial1, Serial2 and Serial3 (Mega).
    pub aux_out: [Vec<u8>; 3],
    serial_in: [VecDeque<u8>; 4],
    rx_wait: [u64; 4],
    rx_full: [bool; 4],
    /// Last port levels seen by the edge detectors.
    last_pins: [u8; MAX_PORTS],
    /// Stopped because the program ran into something it cannot do.
    pub fault: Option<String>,
    /// I2C (TWI) operation in progress: cycles left and the status it ends with.
    twi_wait: u64,
    twi_status: u8,
    /// SPI transfer in progress: cycles left and the byte received.
    spi_wait: u64,
    spi_rx: u8,
    /// Parts with exact pin timing (servo, ultrasonic, shift register).
    /// Pins are numbered port * 8 + bit, ports as in [`Mcu::ports`].
    pub bus: PinBus,
    /// Clock frequency in Hz (16 MHz on the Arduino boards).
    pub clock_hz: u64,
    /// Older chips: what each real I/O address is, and the registers that
    /// do nothing in the simulator.
    lmap: Vec<Lm>,
    lio: Vec<u8>,
}

impl Avr {
    pub fn new(flash: Vec<u8>, mcu: &'static Mcu) -> Self {
        let mut regs = vec![Reg::Plain; mcu.ram_start];
        for (p, &a) in mcu.ports.iter().enumerate() {
            regs[a] = Reg::Pin(p as u8);
            regs[a + 1] = Reg::Port;
            regs[a + 2] = Reg::Port;
        }
        for &t in mcu.timers {
            regs[TIFR0 + t] = Reg::Flags;
            if t != 0 && t != 2 {
                let b = TIMER_BASE[t];
                let n = if mcu.has_ocrc { 5 } else { 4 };
                for k in 0..n {
                    regs[b + 4 + 2 * k] = Reg::Lo16;
                    regs[b + 5 + 2 * k] = Reg::Hi16;
                }
            }
        }
        regs[EIFR] = Reg::Flags;
        regs[PCIFR] = Reg::Flags;
        for (n, u) in mcu.usarts.iter().enumerate() {
            regs[u.base] = Reg::Ucsra(n as u8);
            regs[u.base + 6] = Reg::Udr(n as u8);
        }
        regs[ADCSRA] = Reg::Adcsra;
        regs[TWCR] = Reg::Twcr;
        regs[TWSR] = Reg::Twsr;
        regs[EECR] = Reg::Eecr;
        regs[SPDR] = Reg::Spdr;
        let mut a = Avr {
            mcu,
            flash,
            flash_mask: mcu.flash - 1,
            pc_mask: (mcu.flash / 2 - 1) as u32,
            data: vec![0; mcu.data],
            regs,
            eeprom: vec![0xFF; mcu.eeprom],
            pc: 0,
            cycles: 0,
            irq_hold: false,
            pending: 0,
            irq_maybe: true,
            timers: Default::default(),
            temp: 0,
            ext: [0; MAX_PORTS],
            pulled: [0; MAX_PORTS],
            adc: [0; 16],
            serial_out: Vec::new(),
            aux_out: Default::default(),
            serial_in: Default::default(),
            rx_wait: [0; 4],
            rx_full: [false; 4],
            last_pins: [0; MAX_PORTS],
            fault: None,
            twi_wait: 0,
            twi_status: 0xF8,
            spi_wait: 0,
            spi_rx: 0,
            bus: PinBus::default(),
            clock_hz: F_CPU,
            lmap: Vec::new(),
            lio: Vec::new(),
        };
        if let Some(l) = mcu.legacy {
            a.lmap = vec![Lm::None; l.ram_start];
            a.lio = vec![0; l.ram_start];
            for &(addr, m) in l.map {
                a.lmap[addr as usize] = m;
            }
        }
        a.flash.resize(mcu.flash, 0xFF);
        a.reset();
        a
    }

    pub fn reset(&mut self) {
        self.data.iter_mut().for_each(|b| *b = 0);
        self.lio.iter_mut().for_each(|b| *b = 0);
        let ramend = match self.mcu.legacy {
            Some(l) => {
                // INT2 of the ATmega16 and ATmega32 starts on a falling edge.
                if l.map.iter().any(|&(_, m)| m == Lm::Mcucsr) {
                    self.data[EICRA] = 0x20;
                }
                l.ram_start + l.sram - 1
            }
            None => self.mcu.data - 1,
        };
        self.data[SPL] = (ramend & 0xFF) as u8;
        self.data[SPH] = (ramend >> 8) as u8;
        for u in self.mcu.usarts {
            self.data[u.base] = 0x20; // transmit buffer empty
            self.data[u.base + 2] = 0x06; // 8 data bits
        }
        self.data[TWSR] = 0xF8; // I2C: nothing to report
        self.twi_wait = 0;
        self.spi_wait = 0;
        self.pc = 0;
        self.cycles = 0;
        self.fault = None;
    }

    // ---------- Pins seen from outside ----------

    /// Sets the level that the circuit puts on a port pin, as the pin is now.
    pub fn set_input(&mut self, port: usize, bit: u8, high: bool) {
        let Some(&a) = self.mcu.ports.get(port) else {
            return;
        };
        let m = 1 << bit;
        let pull_ups = self.data[a + 2] & !self.data[a + 1];
        let put = |p: &mut u8, on: bool| if on { *p |= m } else { *p &= !m };
        put(&mut self.ext[port], high);
        put(&mut self.pulled[port], pull_ups & m != 0);
    }

    /// What the chip does with a port pin.
    pub fn pin_out(&self, port: usize, bit: u8) -> PinOut {
        let Some(&pin) = self.mcu.ports.get(port) else {
            return PinOut::Input { pullup: false };
        };
        let (ddr, portr) = (self.data[pin + 1], self.data[pin + 2]);
        let m = 1 << bit;
        let at = (port as u8, bit);
        // A serial port takes over its pins: TX idles high, RX is an input.
        for u in self.mcu.usarts {
            let ucsrb = self.data[u.base + 1];
            if u.tx == at && ucsrb & 0x08 != 0 {
                return PinOut::Digital(true);
            }
            if u.rx == at && ucsrb & 0x10 != 0 {
                return PinOut::Input {
                    pullup: portr & m != 0,
                };
            }
        }
        if ddr & m != 0 {
            if let Some(duty) = self.pwm_on(at) {
                return PinOut::Pwm(duty);
            }
            PinOut::Digital(portr & m != 0)
        } else {
            PinOut::Input {
                pullup: portr & m != 0,
            }
        }
    }

    /// Duty cycle when a timer drives this pin in a PWM mode.
    fn pwm_on(&self, at: PortPin) -> Option<f64> {
        for &(pin, t, ch) in self.mcu.pwm {
            if pin != at {
                continue;
            }
            let t = t as usize;
            let b = TIMER_BASE[t];
            let com = (self.data[b] >> (6 - 2 * ch)) & 3;
            if com < 2 {
                continue;
            }
            let (ocr, top) = if t == 0 || t == 2 {
                (
                    f64::from(self.data[b + 3 + ch as usize]),
                    f64::from(self.top8(t)),
                )
            } else {
                (
                    f64::from(self.reg16(b + 8 + 2 * ch as usize)),
                    f64::from(self.top16(t)),
                )
            };
            if top <= 0.0 {
                continue;
            }
            let duty = (ocr / top).clamp(0.0, 1.0);
            return Some(if com == 3 { 1.0 - duty } else { duty });
        }
        None
    }

    /// Queues bytes typed in the Serial Monitor (for Serial).
    pub fn serial_send(&mut self, bytes: &[u8]) {
        self.serial_send_to(0, bytes);
    }

    /// Queues bytes for serial port `n` (0 = Serial, 1 = Serial1, ...).
    pub fn serial_send_to(&mut self, n: usize, bytes: &[u8]) {
        if let Some(q) = self.serial_in.get_mut(n) {
            q.extend(bytes);
        }
    }

    // ---------- Running ----------

    /// Runs until at least `cycles` more clock cycles have passed.
    pub fn run(&mut self, cycles: u64) {
        let end = self.cycles + cycles;
        while self.cycles < end && self.fault.is_none() {
            let before = self.cycles;
            if !self.irq_hold && self.irq_maybe && self.sreg(I) {
                if self.irq_waiting() {
                    self.service_interrupt();
                } else {
                    self.irq_maybe = false;
                }
            }
            self.irq_hold = false;
            self.step();
            // Timers and pins are brought up to date every few cycles
            // instead of after every instruction: much faster, and the
            // delay (at most 1 microsecond) cannot be noticed.
            self.pending += self.cycles - before;
            if self.pending >= PERIPHERAL_BATCH {
                let n = std::mem::take(&mut self.pending);
                self.tick_peripherals(n);
            }
        }
        if self.pending > 0 {
            let n = std::mem::take(&mut self.pending);
            self.tick_peripherals(n);
        }
    }

    /// Quick check, run before every instruction: is any enabled interrupt
    /// flag set? The full search in service_interrupt is much slower.
    fn irq_waiting(&self) -> bool {
        let d = &self.data;
        if d[EIFR] & d[EIMSK] != 0 || d[PCIFR] & d[PCICR] & 7 != 0 {
            return true;
        }
        for &t in self.mcu.timers {
            if d[TIFR0 + t] & d[TIMSK0 + t] & 0x0F != 0 {
                return true;
            }
        }
        for u in self.mcu.usarts {
            let (a, b) = (d[u.base], d[u.base + 1]);
            if (b & 0x80 & a) | ((b >> 1) & 0x30 & (a >> 1)) != 0 {
                return true;
            }
        }
        d[ADCSRA] & 0x18 == 0x18 || d[TWCR] & 0x81 == 0x81 || d[SPCR] & d[SPSR] & 0x80 != 0
    }

    fn sreg(&self, bit: u8) -> bool {
        self.data[SREG] & (1 << bit) != 0
    }

    fn set_flag(&mut self, bit: u8, on: bool) {
        if on {
            self.data[SREG] |= 1 << bit;
        } else {
            self.data[SREG] &= !(1 << bit);
        }
    }

    fn reg16(&self, lo: usize) -> u16 {
        self.data[lo] as u16 | (self.data[lo + 1] as u16) << 8
    }

    // ---------- Peripherals ----------

    fn tick_peripherals(&mut self, spent: u64) {
        self.irq_maybe = true;
        for i in 0..self.mcu.timers.len() {
            let t = self.mcu.timers[i];
            if t == 0 || t == 2 {
                self.tick_timer8(t, spent);
            } else {
                self.tick_timer16(t, spent);
            }
        }
        // Serial receive: one byte about every millisecond.
        for n in 0..self.mcu.usarts.len() {
            let base = self.mcu.usarts[n].base;
            if !self.serial_in[n].is_empty() && !self.rx_full[n] && self.data[base + 1] & 0x10 != 0
            {
                self.rx_wait[n] += spent;
                if self.rx_wait[n] > self.clock_hz / 1000 {
                    self.rx_wait[n] = 0;
                    self.rx_full[n] = true;
                    self.data[base] |= 0x80;
                }
            }
        }
        if self.twi_wait > 0 {
            self.twi_wait = self.twi_wait.saturating_sub(spent);
            if self.twi_wait == 0 {
                self.data[TWSR] = self.twi_status | (self.data[TWSR] & 3);
                self.data[TWCR] |= 0x80;
            }
        }
        if self.spi_wait > 0 {
            self.spi_wait = self.spi_wait.saturating_sub(spent);
            if self.spi_wait == 0 {
                self.data[SPDR] = self.spi_rx;
                self.data[SPSR] |= 0x80;
            }
        }
        self.detect_edges();
    }

    /// Bus pin number of a port pin.
    fn bus_pin(p: PortPin) -> u8 {
        p.0 * 8 + p.1
    }

    /// Clock cycles for `bits` I2C clock periods at the TWBR/TWSR rate.
    fn twi_bits(&self, bits: u64) -> u64 {
        let pre = 1u64 << (2 * (self.data[TWSR] & 3));
        bits * (16 + 2 * u64::from(self.data[TWBR]) * pre)
    }

    /// The program wrote TWCR. Writing 1 to TWINT starts the next step of
    /// the transfer; the result shows in TWSR when TWINT comes back.
    fn twi_control(&mut self, v: u8) {
        // TWINT is cleared by writing 1 to it; TWSTO clears itself.
        let keep = self.data[TWCR] & 0x80 & !v;
        self.data[TWCR] = (v & 0x7F) | keep;
        let (sda, scl) = (Self::bus_pin(self.mcu.twi.0), Self::bus_pin(self.mcu.twi.1));
        if v & 0x04 == 0 {
            self.twi_wait = 0;
            return;
        }
        if v & 0x80 == 0 {
            return;
        }
        if v & 0x10 != 0 {
            self.bus.i2c_stop(sda, scl);
            self.data[TWCR] &= !0x10;
            if v & 0x20 == 0 {
                self.data[TWSR] = 0xF8 | (self.data[TWSR] & 3);
                return;
            }
        }
        let state = self.data[TWSR] & 0xF8;
        let (status, bits) = if v & 0x20 != 0 {
            let again = matches!(state, 0x18 | 0x20 | 0x28 | 0x30 | 0x40 | 0x48 | 0x50 | 0x58)
                && v & 0x10 == 0;
            (if again { 0x10 } else { 0x08 }, 1)
        } else {
            match state {
                0x08 | 0x10 => {
                    let a = self.data[TWDR];
                    let read = a & 1 != 0;
                    let ack = self.bus.i2c_start(sda, scl, a >> 1, read);
                    let s = match (read, ack) {
                        (false, true) => 0x18,
                        (false, false) => 0x20,
                        (true, true) => 0x40,
                        (true, false) => 0x48,
                    };
                    (s, 9)
                }
                0x18 | 0x28 => {
                    let ack = self.bus.i2c_write(sda, scl, self.data[TWDR]);
                    (if ack { 0x28 } else { 0x30 }, 9)
                }
                0x40 | 0x50 => {
                    self.data[TWDR] = self.bus.i2c_read(sda, scl);
                    (if v & 0x40 != 0 { 0x50 } else { 0x58 }, 9)
                }
                _ => return,
            }
        };
        self.twi_status = status;
        self.twi_wait = self.twi_bits(bits).max(1);
    }

    /// The program wrote SPDR: as SPI master, clock the byte out on MOSI
    /// and read MISO. Parts on the pin bus (a 74HC595) see every clock edge.
    fn spi_start(&mut self, v: u8) {
        let spcr = self.data[SPCR];
        self.data[SPSR] &= !0x80;
        if spcr & 0x50 != 0x50 {
            return; // SPI off, or slave mode: nothing to clock
        }
        let lsb_first = spcr & 0x20 != 0;
        let cpol = spcr & 0x08 != 0;
        let cpha = spcr & 0x04 != 0;
        let (sck, mosi, miso) = self.mcu.spi;
        let (sck, mosi) = (Self::bus_pin(sck), Self::bus_pin(mosi));
        let (mut high, low) = self.out_masks();
        let mut low = low;
        let mut rx = 0u8;
        let mut t = self.now_us();
        let set = |high: &mut u128, low: &mut u128, pin: u8, on: bool| {
            if on {
                *high |= 1 << pin;
                *low &= !(1 << pin);
            } else {
                *high &= !(1 << pin);
                *low |= 1 << pin;
            }
        };
        for i in 0..8 {
            let bit = if lsb_first { i } else { 7 - i };
            let out = v >> bit & 1 != 0;
            if !cpha {
                set(&mut high, &mut low, mosi, out);
            }
            set(&mut high, &mut low, sck, !cpol);
            t += 0.01;
            self.bus.drive(t, high, low);
            if cpha {
                set(&mut high, &mut low, mosi, out);
            }
            let level = self.pin_levels()[miso.0 as usize] >> miso.1 & 1;
            rx |= level << bit;
            set(&mut high, &mut low, sck, cpol);
            t += 0.01;
            self.bus.drive(t, high, low);
        }
        self.report_outputs();
        let rate = [4u64, 16, 64, 128][(spcr & 3) as usize];
        let rate = if self.data[SPSR] & 1 != 0 {
            rate / 2
        } else {
            rate
        };
        self.spi_rx = rx;
        self.spi_wait = 8 * rate;
    }

    /// EECR was written: EERE reads a byte, EEMPE then EEPE writes one.
    fn eeprom_control(&mut self, v: u8) {
        let old = self.data[EECR];
        let addr = self.reg16(EEARL) as usize % self.eeprom.len();
        let mut x = v & 0x3F;
        if v & 0x01 != 0 {
            self.data[EEDR] = self.eeprom[addr];
            self.cycles += 4;
            x &= !0x01;
        }
        if v & 0x02 != 0 && old & 0x04 != 0 {
            let d = self.data[EEDR];
            self.eeprom[addr] = match (old >> 4) & 3 {
                1 => 0xFF,
                2 => self.eeprom[addr] & d,
                _ => d,
            };
            x &= !0x06;
        } else if v & 0x02 != 0 {
            x &= !0x02; // EEPE without EEMPE does nothing
        }
        self.data[EECR] = x;
    }

    fn pin_levels(&self) -> [u8; MAX_PORTS] {
        let n = self.mcu.ports.len();
        let mut ext = self.ext;
        // A pull-up that was just switched on lifts its pin at once, before
        // the circuit is looked at again: a button that nobody presses must
        // not look pressed when the program starts.
        for (p, e) in ext.iter_mut().enumerate().take(n) {
            let a = self.mcu.ports[p];
            *e |= self.data[a + 2] & !self.data[a + 1] & !self.pulled[p];
        }
        if self.bus.driven() != 0 {
            let mut all = 0u128;
            for (p, e) in ext.iter().enumerate().take(n) {
                all |= u128::from(*e) << (8 * p);
            }
            let all = self.bus.apply(self.now_us(), all);
            for (p, e) in ext.iter_mut().enumerate().take(n) {
                *e = (all >> (8 * p)) as u8;
            }
        }
        let mut v = [0u8; MAX_PORTS];
        for (p, out) in v.iter_mut().enumerate().take(n) {
            let a = self.mcu.ports[p];
            let (ddr, port) = (self.data[a + 1], self.data[a + 2]);
            // Outputs read back what they drive; inputs read the circuit.
            *out = (port & ddr) | (ext[p] & !ddr);
        }
        v
    }

    fn now_us(&self) -> f64 {
        self.cycles as f64 * 1e6 / self.clock_hz as f64
    }

    /// Output pins driven high and low, as bus pin masks.
    fn out_masks(&self) -> (u128, u128) {
        let (mut high, mut low) = (0u128, 0u128);
        for (p, &a) in self.mcu.ports.iter().enumerate() {
            let (ddr, port) = (self.data[a + 1], self.data[a + 2]);
            high |= u128::from(port & ddr) << (8 * p);
            low |= u128::from(!port & ddr) << (8 * p);
        }
        (high, low)
    }

    /// Tells the pin bus which output pins are high now.
    fn report_outputs(&mut self) {
        if !self.bus.active() {
            return;
        }
        let (high, low) = self.out_masks();
        let now = self.now_us();
        self.bus.drive(now, high, low);
    }

    /// Sense control (0 = low level, 1 = any change, 2 = falling, 3 = rising)
    /// of external interrupt `k`.
    fn int_mode(&self, k: usize) -> u8 {
        if k < 4 {
            (self.data[EICRA] >> (2 * k)) & 3
        } else {
            (self.data[EICRB] >> (2 * (k - 4))) & 3
        }
    }

    /// The 8 pins of pin-change group `g` as one byte.
    fn pcint_byte(&self, levels: &[u8; MAX_PORTS], g: usize) -> u8 {
        let mut v = 0;
        for (i, p) in self.mcu.pcint[g].iter().enumerate() {
            if let Some((port, bit)) = p {
                v |= (levels[*port as usize] >> bit & 1) << i;
            }
        }
        v
    }

    fn detect_edges(&mut self) {
        let eimsk = self.data[EIMSK];
        let now = self.pin_levels();
        if eimsk == 0 && now == self.last_pins {
            return;
        }
        // INTn set to "low level" keeps firing while the pin is low.
        if eimsk != 0 {
            for (k, &(port, bit)) in self.mcu.ints.iter().enumerate() {
                if eimsk & (1 << k) != 0
                    && self.int_mode(k) == 0
                    && now[port as usize] >> bit & 1 == 0
                {
                    self.data[EIFR] |= 1 << k;
                }
            }
        }
        let old = self.last_pins;
        if now == old {
            return;
        }
        self.last_pins = now;
        for (k, &(port, bit)) in self.mcu.ints.iter().enumerate() {
            let was = old[port as usize] >> bit & 1;
            let is = now[port as usize] >> bit & 1;
            if was == is {
                continue;
            }
            let hit = match self.int_mode(k) {
                1 => true,
                2 => was == 1 && is == 0,
                3 => was == 0 && is == 1,
                _ => false,
            };
            if hit {
                self.data[EIFR] |= 1 << k;
            }
        }
        for g in 0..3 {
            let changed =
                (self.pcint_byte(&old, g) ^ self.pcint_byte(&now, g)) & self.data[PCMSK0 + g];
            if changed != 0 {
                self.data[PCIFR] |= 1 << g;
            }
        }
    }

    fn top8(&self, t: usize) -> u16 {
        let b = TIMER_BASE[t];
        let (a, bb, ocra) = (self.data[b], self.data[b + 1], self.data[b + 3]);
        let wgm = (a & 3) | ((bb >> 1) & 4);
        match wgm {
            2 | 5 | 7 => ocra as u16,
            _ => 0xFF,
        }
    }

    fn tick_timer8(&mut self, which: usize, spent: u64) {
        let b = TIMER_BASE[which];
        let (ra, rb, rc, rocra, rocrb) = (b, b + 1, b + 2, b + 3, b + 4);
        let tifr = TIFR0 + which;
        let cs = self.data[rb] & 7;
        let kind = match self.mcu.legacy {
            Some(l) if l.swap_t02 => 2 - which,
            _ => which,
        };
        let div: u64 = match (kind, cs) {
            (_, 0) => return,
            (_, 1) => 1,
            (_, 2) => 8,
            (0, 3) => 64,
            (0, 4) => 256,
            (0, 5) => 1024,
            (2, 3) => 32,
            (2, 4) => 64,
            (2, 5) => 128,
            (2, 6) => 256,
            (2, 7) => 1024,
            _ => return, // external clock: not modelled
        };
        let wgm = (self.data[ra] & 3) | ((self.data[rb] >> 1) & 4);
        let top = self.top8(which);
        let phase = wgm == 1 || wgm == 5;
        let mut t = std::mem::take(&mut self.timers[which]);
        t.acc += spent;
        while t.acc >= div {
            t.acc -= div;
            let mut cnt = self.data[rc] as u16;
            if phase {
                if t.down {
                    if cnt == 0 {
                        t.down = false;
                        cnt = 1.min(top);
                    } else {
                        cnt -= 1;
                        if cnt == 0 {
                            self.data[tifr] |= 1; // TOV at BOTTOM
                        }
                    }
                } else if cnt >= top {
                    t.down = true;
                    cnt = top.saturating_sub(1);
                } else {
                    cnt += 1;
                }
            } else if cnt >= top {
                cnt = 0;
                if wgm == 2 {
                    // CTC: compare A flag is set below; no overflow at OCR.
                } else {
                    self.data[tifr] |= 1;
                }
            } else {
                cnt += 1;
            }
            self.data[rc] = cnt as u8;
            if cnt == self.data[rocra] as u16 {
                self.data[tifr] |= 2;
            }
            if cnt == self.data[rocrb] as u16 {
                self.data[tifr] |= 4;
            }
        }
        self.timers[which] = t;
    }

    fn timer16_mode(&self, t: usize) -> u8 {
        let b = TIMER_BASE[t];
        (self.data[b] & 3) | ((self.data[b + 1] >> 1) & 0x0C)
    }

    fn top16(&self, t: usize) -> u16 {
        let b = TIMER_BASE[t];
        match self.timer16_mode(t) {
            1 | 5 => 0xFF,
            2 | 6 => 0x1FF,
            3 | 7 => 0x3FF,
            4 | 9 | 11 | 15 => self.reg16(b + 8),
            8 | 10 | 12 | 14 => self.reg16(b + 6),
            _ => 0xFFFF,
        }
    }

    fn tick_timer16(&mut self, which: usize, spent: u64) {
        let b = TIMER_BASE[which];
        let tifr = TIFR0 + which;
        let div: u64 = match self.data[b + 1] & 7 {
            1 => 1,
            2 => 8,
            3 => 64,
            4 => 256,
            5 => 1024,
            _ => return,
        };
        let mode = self.timer16_mode(which);
        let top = self.top16(which);
        let phase = matches!(mode, 1 | 2 | 3 | 8 | 9 | 10 | 11);
        let ctc = matches!(mode, 4 | 12);
        let ocrc = self.mcu.has_ocrc;
        let mut t = std::mem::take(&mut self.timers[which]);
        t.acc += spent;
        while t.acc >= div {
            t.acc -= div;
            let mut cnt = self.reg16(b + 4);
            if phase {
                if t.down {
                    if cnt == 0 {
                        t.down = false;
                        cnt = 1.min(top);
                    } else {
                        cnt -= 1;
                        if cnt == 0 {
                            self.data[tifr] |= 1;
                        }
                    }
                } else if cnt >= top {
                    t.down = true;
                    cnt = top.saturating_sub(1);
                } else {
                    cnt += 1;
                }
            } else if cnt >= top {
                cnt = 0;
                if !ctc {
                    self.data[tifr] |= 1;
                }
            } else {
                cnt = cnt.wrapping_add(1);
                if cnt == 0 {
                    self.data[tifr] |= 1;
                }
            }
            self.data[b + 4] = cnt as u8;
            self.data[b + 5] = (cnt >> 8) as u8;
            if cnt == self.reg16(b + 8) {
                self.data[tifr] |= 2;
            }
            if cnt == self.reg16(b + 10) {
                self.data[tifr] |= 4;
            }
            if ocrc && cnt == self.reg16(b + 12) {
                self.data[tifr] |= 8;
            }
        }
        self.timers[which] = t;
    }

    /// Takes the highest-priority pending interrupt, if any.
    fn service_interrupt(&mut self) {
        let d = &self.data;
        let mcu = self.mcu;
        let mut pending: Option<(u8, Option<(usize, u8)>)> = None;
        let mut want = |v: u8, clear: Option<(usize, u8)>| {
            let better = match pending {
                Some((p, _)) => v < p,
                None => true,
            };
            if v != 0 && better {
                pending = Some((v, clear));
            }
        };
        let flags = d[EIFR] & d[EIMSK];
        for (k, &v) in mcu.vec.int.iter().enumerate().take(mcu.ints.len()) {
            if flags & (1 << k) != 0 {
                want(v, Some((EIFR, 1 << k)));
            }
        }
        for (p, &v) in mcu.vec.pcint.iter().enumerate() {
            if d[PCIFR] & (1 << p) != 0 && d[PCICR] & (1 << p) != 0 {
                want(v, Some((PCIFR, 1 << p)));
            }
        }
        for &t in mcu.timers {
            let tifr = TIFR0 + t;
            let f = d[tifr] & d[TIMSK0 + t];
            let [ca, cb, cc, ovf] = mcu.vec.timer[t];
            if f & 2 != 0 {
                want(ca, Some((tifr, 2)));
            }
            if f & 4 != 0 {
                want(cb, Some((tifr, 4)));
            }
            if f & 8 != 0 {
                want(cc, Some((tifr, 8)));
            }
            if f & 1 != 0 {
                want(ovf, Some((tifr, 1)));
            }
        }
        for u in mcu.usarts {
            let (a, b) = (d[u.base], d[u.base + 1]);
            if b & 0x80 != 0 && a & 0x80 != 0 {
                want(u.vec[0], None);
            }
            if b & 0x20 != 0 && a & 0x20 != 0 {
                want(u.vec[1], None);
            }
            if b & 0x40 != 0 && a & 0x40 != 0 {
                want(u.vec[2], Some((u.base, 0x40)));
            }
        }
        if d[SPCR] & d[SPSR] & 0x80 != 0 {
            want(mcu.vec.spi, Some((SPSR, 0x80)));
        }
        if d[ADCSRA] & 0x18 == 0x18 {
            want(mcu.vec.adc, Some((ADCSRA, 0x10)));
        }
        // TWINT stays set until the program clears it.
        if d[TWCR] & 0x81 == 0x81 {
            want(mcu.vec.twi, None);
        }
        let Some((v, clear)) = pending else {
            return;
        };
        if let Some((reg, bits)) = clear {
            self.data[reg] &= !bits;
        }
        self.irq_maybe = true;
        self.push_pc(self.pc);
        self.set_flag(I, false);
        let words = if self.mcu.legacy.is_some_and(|l| l.one_word_vectors) {
            1
        } else {
            2
        };
        self.pc = v as u32 * words;
        self.cycles += if self.mcu.pc22 { 5 } else { 4 };
    }

    /// Reads the ADC channel ADMUX (and MUX5 on the Mega) selects.
    fn adc_value(&self) -> u16 {
        let mut mux = (self.data[ADMUX] & 0x1F) as usize;
        if let Some(l) = self.mcu.legacy {
            return match mux {
                0..=7 => self.adc[mux],
                m if m == l.bandgap.0 as usize => l.bandgap.1,
                _ => 0,
            };
        }
        if self.mcu.adc_channels > 8 && self.data[ADCSRB] & 0x08 != 0 {
            mux |= 0x20;
        }
        match (self.mcu.adc_channels, mux) {
            (_, 0..=7) => self.adc[mux],
            (16, 0x20..=0x27) => self.adc[mux - 0x18],
            (8, 14) | (16, 0x1E) => 225, // 1.1 V bandgap against 5 V
            _ => 0,
        }
    }

    // ---------- Data space ----------

    fn read(&mut self, addr: u16) -> u8 {
        let mut a = addr as usize;
        if let Some(l) = self.mcu.legacy {
            if a >= l.ram_start {
                return self
                    .data
                    .get(a - l.ram_start + LEGACY_RAM)
                    .copied()
                    .unwrap_or(0);
            }
            if a >= 0x20 {
                match self.lmap[a] {
                    Lm::To(x) => a = x as usize,
                    m => return self.legacy_read(a, m),
                }
            }
        }
        if a >= self.mcu.ram_start {
            return self.data.get(a).copied().unwrap_or(0);
        }
        match self.regs[a] {
            Reg::Pin(p) => self.pin_levels()[p as usize],
            Reg::Udr(n) => {
                let n = n as usize;
                let b = self.serial_in[n].pop_front().unwrap_or(0);
                self.rx_full[n] = false;
                self.data[self.mcu.usarts[n].base] &= !0x80;
                b
            }
            Reg::Lo16 => {
                self.temp = self.data[a + 1];
                self.data[a]
            }
            Reg::Hi16 => self.temp,
            Reg::Spdr => {
                self.data[SPSR] &= !0x80;
                self.data[a]
            }
            _ => self.data[a],
        }
    }

    fn write(&mut self, addr: u16, v: u8) {
        let mut a = addr as usize;
        if let Some(l) = self.mcu.legacy {
            if a >= l.ram_start {
                if let Some(x) = self.data.get_mut(a - l.ram_start + LEGACY_RAM) {
                    *x = v;
                }
                return;
            }
            if a >= 0x20 {
                match self.lmap[a] {
                    Lm::To(x) => a = x as usize,
                    m => {
                        self.irq_maybe = true;
                        self.legacy_write(a, m, v);
                        return;
                    }
                }
            }
        }
        if a >= self.mcu.ram_start {
            if let Some(x) = self.data.get_mut(a) {
                *x = v;
            }
            return;
        }
        self.irq_maybe = true;
        match self.regs[a] {
            Reg::Plain => self.data[a] = v,
            Reg::Pin(_) => {
                // Writing 1 to PINx toggles the PORTx bit.
                self.data[a + 2] ^= v;
                self.report_outputs();
            }
            Reg::Port => {
                self.data[a] = v;
                self.report_outputs();
            }
            Reg::Flags => self.data[a] &= !v,
            Reg::Udr(n) => {
                match n {
                    0 => self.serial_out.push(v),
                    _ => self.aux_out[n as usize - 1].push(v),
                }
                self.data[self.mcu.usarts[n as usize].base] |= 0x60; // empty again, transmit complete
            }
            Reg::Ucsra(_) => {
                // Writing 1 to TXC clears it; U2X and MPCM can be written.
                self.data[a] = (self.data[a] & 0xFC & !(v & 0x40)) | (v & 0x03);
            }
            Reg::Adcsra => {
                // ADIF stays unless a 1 is written to it.
                let mut x = (v & !0x10) | (self.data[a] & 0x10);
                if v & 0x10 != 0 {
                    x &= !0x10;
                }
                if v & 0xC0 == 0xC0 {
                    // Start a conversion: finished at once.
                    let value = self.adc_value();
                    let (lo, hi) = if self.data[ADMUX] & 0x20 != 0 {
                        (((value << 6) & 0xFF) as u8, (value >> 2) as u8)
                    } else {
                        ((value & 0xFF) as u8, (value >> 8) as u8)
                    };
                    self.data[ADCL] = lo;
                    self.data[ADCH] = hi;
                    x &= !0x40;
                    x |= 0x10;
                }
                self.data[a] = x;
            }
            Reg::Twcr => self.twi_control(v),
            Reg::Twsr => self.data[a] = (self.data[a] & 0xF8) | (v & 3),
            Reg::Hi16 => self.temp = v,
            Reg::Lo16 => {
                self.data[a] = v;
                self.data[a + 1] = self.temp;
            }
            Reg::Eecr => self.eeprom_control(v),
            Reg::Spdr => {
                self.data[a] = v;
                self.spi_start(v);
            }
        }
    }

    /// Reads an older chip's register that has no twin in the emulator.
    fn legacy_read(&self, a: usize, m: Lm) -> u8 {
        let d = &self.data;
        let gather = |table: &[(usize, u8)], base: usize| {
            table
                .iter()
                .enumerate()
                .fold(0u8, |acc, (i, &(t, b))| acc | ((d[base + t] >> b) & 1) << i)
        };
        match m {
            Lm::Tccr(t) => {
                let b = TIMER_BASE[t as usize];
                let (ra, rb) = (d[b], d[b + 1]);
                ((ra & 1) << 6) | (((ra >> 6) & 3) << 4) | (((ra >> 1) & 1) << 3) | (rb & 7)
            }
            Lm::Tifr => gather(&TIFR_BITS, TIFR0),
            Lm::Timsk => gather(&TIFR_BITS, TIMSK0),
            Lm::Etifr => gather(&ETIFR_BITS, TIFR0),
            Lm::Etimsk => gather(&ETIFR_BITS, TIMSK0),
            Lm::Gicr | Lm::Gifr => {
                let src = d[if m == Lm::Gicr { EIMSK } else { EIFR }];
                let bits = GICR_BITS
                    .iter()
                    .fold(0u8, |acc, &(l, i)| acc | ((src >> i) & 1) << l);
                bits | (self.lio[a] & 0x1F)
            }
            Lm::Mcucr => (self.lio[a] & 0xF0) | (d[EICRA] & 0x0F),
            Lm::Mcucsr => {
                let isc2 = if (d[EICRA] >> 4) & 3 == 3 { 0x40 } else { 0 };
                (self.lio[a] & !0x40) | isc2
            }
            Lm::UbrrhUcsrc(base) => d[base as usize + 5],
            Lm::None | Lm::To(_) => self.lio[a],
        }
    }

    /// Writes an older chip's register that has no twin in the emulator.
    fn legacy_write(&mut self, a: usize, m: Lm, v: u8) {
        let scatter = |d: &mut Vec<u8>, table: &[(usize, u8)], base: usize, clear: bool| {
            for (i, &(t, b)) in table.iter().enumerate() {
                let on = v & (1 << i) != 0;
                if clear {
                    if on {
                        d[base + t] &= !(1 << b);
                    }
                } else if on {
                    d[base + t] |= 1 << b;
                } else {
                    d[base + t] &= !(1 << b);
                }
            }
        };
        match m {
            Lm::Tccr(t) => {
                let b = TIMER_BASE[t as usize];
                self.data[b] = (((v >> 4) & 3) << 6) | (((v >> 3) & 1) << 1) | ((v >> 6) & 1);
                self.data[b + 1] = v & 7;
            }
            Lm::Tifr => scatter(&mut self.data, &TIFR_BITS, TIFR0, true),
            Lm::Timsk => scatter(&mut self.data, &TIFR_BITS, TIMSK0, false),
            Lm::Etifr => scatter(&mut self.data, &ETIFR_BITS, TIFR0, true),
            Lm::Etimsk => scatter(&mut self.data, &ETIFR_BITS, TIMSK0, false),
            Lm::Gicr => {
                let mut x = 0;
                for &(l, i) in &GICR_BITS {
                    x |= ((v >> l) & 1) << i;
                }
                self.data[EIMSK] = x;
                self.lio[a] = v & 0x03;
            }
            Lm::Gifr => {
                for &(l, i) in &GICR_BITS {
                    if v & (1 << l) != 0 {
                        self.data[EIFR] &= !(1 << i);
                    }
                }
            }
            Lm::Mcucr => {
                self.lio[a] = v;
                self.data[EICRA] = (self.data[EICRA] & 0xF0) | (v & 0x0F);
            }
            Lm::Mcucsr => {
                self.lio[a] = v;
                let isc2 = if v & 0x40 != 0 { 0x30 } else { 0x20 };
                self.data[EICRA] = (self.data[EICRA] & !0x30) | isc2;
            }
            Lm::UbrrhUcsrc(base) => {
                let base = base as usize;
                if v & 0x80 != 0 {
                    self.data[base + 2] = v & 0x7F;
                } else {
                    self.data[base + 5] = v;
                }
            }
            Lm::None | Lm::To(_) => self.lio[a] = v,
        }
    }

    fn sp(&self) -> u16 {
        self.reg16(SPL)
    }

    fn set_sp(&mut self, sp: u16) {
        self.data[SPL] = sp as u8;
        self.data[SPH] = (sp >> 8) as u8;
    }

    fn push(&mut self, v: u8) {
        let sp = self.sp();
        if (sp as usize) < self.mcu.legacy.map_or(self.mcu.ram_start, |l| l.ram_start) {
            self.fault = Some("The program ran out of memory (stack overflow).".into());
            return;
        }
        self.write(sp, v);
        self.set_sp(sp.wrapping_sub(1));
    }

    fn pop(&mut self) -> u8 {
        let sp = self.sp().wrapping_add(1);
        self.set_sp(sp);
        self.read(sp)
    }

    fn push_pc(&mut self, pc: u32) {
        self.push(pc as u8);
        self.push((pc >> 8) as u8);
        if self.mcu.pc22 {
            self.push((pc >> 16) as u8);
        }
    }

    fn pop_pc(&mut self) -> u32 {
        let top = if self.mcu.pc22 {
            (self.pop() as u32) << 16
        } else {
            0
        };
        let hi = self.pop() as u32;
        let lo = self.pop() as u32;
        (top | (hi << 8) | lo) & self.pc_mask
    }

    /// Extra cycle for calls and returns with a 3-byte return address.
    fn pc_extra(&self) -> u64 {
        u64::from(self.mcu.pc22)
    }

    /// RAMPZ:Z, the flash byte address ELPM reads.
    fn rampz_z(&self) -> usize {
        (usize::from(self.data[RAMPZ]) << 16 | usize::from(self.rw(30))) & self.flash_mask
    }

    fn set_rampz_z(&mut self, v: usize) {
        self.data[RAMPZ] = (v >> 16) as u8;
        self.set_rw(30, v as u16);
    }

    /// EIND:Z, the word address EIJMP and EICALL jump to.
    fn eind_z(&self) -> u32 {
        (u32::from(self.data[EIND]) << 16 | u32::from(self.rw(30))) & self.pc_mask
    }

    fn word(&self, pc: u32) -> u16 {
        let i = (pc as usize * 2) & self.flash_mask;
        self.flash[i] as u16 | (self.flash[i + 1] as u16) << 8
    }

    fn r(&self, n: usize) -> u8 {
        self.data[n]
    }

    fn rw(&self, n: usize) -> u16 {
        self.data[n] as u16 | (self.data[n + 1] as u16) << 8
    }

    fn set_rw(&mut self, n: usize, v: u16) {
        self.data[n] = v as u8;
        self.data[n + 1] = (v >> 8) as u8;
    }

    /// Size in words of the instruction at `pc` (for skips).
    fn size_at(&self, pc: u32) -> u32 {
        let op = self.word(pc);
        let two = (op & 0xFE0E) == 0x940C // JMP
            || (op & 0xFE0E) == 0x940E // CALL
            || (op & 0xFE0F) == 0x9000 // LDS
            || (op & 0xFE0F) == 0x9200; // STS
        if two {
            2
        } else {
            1
        }
    }

    fn skip(&mut self) {
        let n = self.size_at(self.pc);
        self.pc += n;
        self.cycles += n as u64;
    }

    // ---------- Flag helpers ----------

    fn flags_nzs(&mut self, r: u8) {
        let n = r & 0x80 != 0;
        self.set_flag(N, n);
        self.set_flag(Z, r == 0);
        let v = self.sreg(V);
        self.set_flag(S, n ^ v);
    }

    fn add_flags(&mut self, d: u8, r: u8, res: u8) {
        let (d7, r7, s7) = (d >> 7 & 1, r >> 7 & 1, res >> 7 & 1);
        let (d3, r3, s3) = (d >> 3 & 1, r >> 3 & 1, res >> 3 & 1);
        self.set_flag(H, (d3 & r3 | r3 & (1 - s3) | (1 - s3) & d3) != 0);
        self.set_flag(V, (d7 & r7 & (1 - s7) | (1 - d7) & (1 - r7) & s7) != 0);
        self.set_flag(C, (d7 & r7 | r7 & (1 - s7) | (1 - s7) & d7) != 0);
        self.flags_nzs(res);
    }

    /// Flags for d - r (- carry) = res. `keep_z` is for SBC/CPC/SBCI.
    fn sub_flags(&mut self, d: u8, r: u8, res: u8, keep_z: bool) {
        let (d7, r7, s7) = (d >> 7 & 1, r >> 7 & 1, res >> 7 & 1);
        let (d3, r3, s3) = (d >> 3 & 1, r >> 3 & 1, res >> 3 & 1);
        self.set_flag(H, ((1 - d3) & r3 | r3 & s3 | s3 & (1 - d3)) != 0);
        self.set_flag(V, (d7 & (1 - r7) & (1 - s7) | (1 - d7) & r7 & s7) != 0);
        self.set_flag(C, ((1 - d7) & r7 | r7 & s7 | s7 & (1 - d7)) != 0);
        let z = if keep_z {
            res == 0 && self.sreg(Z)
        } else {
            res == 0
        };
        let n = res & 0x80 != 0;
        self.set_flag(N, n);
        self.set_flag(Z, z);
        let v = self.sreg(V);
        self.set_flag(S, n ^ v);
    }

    fn logic_flags(&mut self, res: u8) {
        self.set_flag(V, false);
        self.flags_nzs(res);
    }

    // ---------- Instructions ----------

    fn step(&mut self) {
        let op = self.word(self.pc);
        self.pc += 1;
        self.cycles += 1;
        let d5 = ((op >> 4) & 0x1F) as usize;
        let r5 = ((op & 0x0F) | ((op >> 5) & 0x10)) as usize;
        let d4 = (16 + ((op >> 4) & 0x0F)) as usize;
        let k8 = ((op & 0x0F) | ((op >> 4) & 0xF0)) as u8;

        match op {
            0x0000 => {} // NOP
            _ if op & 0xFF00 == 0x0100 => {
                // MOVW
                let d = ((op >> 4) & 0xF) as usize * 2;
                let r = (op & 0xF) as usize * 2;
                self.data[d] = self.data[r];
                self.data[d + 1] = self.data[r + 1];
            }
            _ if op & 0xFF00 == 0x0200 => {
                // MULS
                let d = 16 + ((op >> 4) & 0xF) as usize;
                let r = 16 + (op & 0xF) as usize;
                let p = (self.r(d) as i8 as i16 * self.r(r) as i8 as i16) as u16;
                self.mul_result(p);
            }
            _ if op & 0xFF88 == 0x0300 => {
                // MULSU
                let d = 16 + ((op >> 4) & 7) as usize;
                let r = 16 + (op & 7) as usize;
                let p = (self.r(d) as i8 as i32 * self.r(r) as i32) as u16;
                self.mul_result(p);
            }
            _ if op & 0xFF88 == 0x0308 || op & 0xFF80 == 0x0380 => {
                // FMUL, FMULS, FMULSU
                let d = 16 + ((op >> 4) & 7) as usize;
                let r = 16 + (op & 7) as usize;
                let (a, b) = (self.r(d), self.r(r));
                let p: i32 = match op & 0x0088 {
                    0x0008 => a as i32 * b as i32,
                    0x0080 => a as i8 as i32 * b as i8 as i32,
                    _ => a as i8 as i32 * b as i32,
                };
                let c = p & 0x8000 != 0;
                let res = ((p << 1) & 0xFFFF) as u16;
                self.set_rw(0, res);
                self.set_flag(C, c);
                self.set_flag(Z, res == 0);
                self.cycles += 1;
            }
            _ if op & 0xFC00 == 0x0400 => {
                // CPC
                let (a, b) = (self.r(d5), self.r(r5));
                let res = a.wrapping_sub(b).wrapping_sub(self.sreg(C) as u8);
                self.sub_flags(a, b, res, true);
            }
            _ if op & 0xFC00 == 0x0800 => {
                // SBC
                let (a, b) = (self.r(d5), self.r(r5));
                let res = a.wrapping_sub(b).wrapping_sub(self.sreg(C) as u8);
                self.sub_flags(a, b, res, true);
                self.data[d5] = res;
            }
            _ if op & 0xFC00 == 0x0C00 => {
                // ADD (LSL)
                let (a, b) = (self.r(d5), self.r(r5));
                let res = a.wrapping_add(b);
                self.add_flags(a, b, res);
                self.data[d5] = res;
            }
            _ if op & 0xFC00 == 0x1000 => {
                // CPSE
                if self.r(d5) == self.r(r5) {
                    self.skip();
                }
            }
            _ if op & 0xFC00 == 0x1400 => {
                // CP
                let (a, b) = (self.r(d5), self.r(r5));
                self.sub_flags(a, b, a.wrapping_sub(b), false);
            }
            _ if op & 0xFC00 == 0x1800 => {
                // SUB
                let (a, b) = (self.r(d5), self.r(r5));
                let res = a.wrapping_sub(b);
                self.sub_flags(a, b, res, false);
                self.data[d5] = res;
            }
            _ if op & 0xFC00 == 0x1C00 => {
                // ADC (ROL)
                let (a, b) = (self.r(d5), self.r(r5));
                let res = a.wrapping_add(b).wrapping_add(self.sreg(C) as u8);
                self.add_flags(a, b, res);
                self.data[d5] = res;
            }
            _ if op & 0xFC00 == 0x2000 => {
                // AND (TST)
                let res = self.r(d5) & self.r(r5);
                self.logic_flags(res);
                self.data[d5] = res;
            }
            _ if op & 0xFC00 == 0x2400 => {
                // EOR (CLR)
                let res = self.r(d5) ^ self.r(r5);
                self.logic_flags(res);
                self.data[d5] = res;
            }
            _ if op & 0xFC00 == 0x2800 => {
                // OR
                let res = self.r(d5) | self.r(r5);
                self.logic_flags(res);
                self.data[d5] = res;
            }
            _ if op & 0xFC00 == 0x2C00 => self.data[d5] = self.r(r5), // MOV
            _ if op & 0xF000 == 0x3000 => {
                // CPI
                let a = self.r(d4);
                self.sub_flags(a, k8, a.wrapping_sub(k8), false);
            }
            _ if op & 0xF000 == 0x4000 => {
                // SBCI
                let a = self.r(d4);
                let res = a.wrapping_sub(k8).wrapping_sub(self.sreg(C) as u8);
                self.sub_flags(a, k8, res, true);
                self.data[d4] = res;
            }
            _ if op & 0xF000 == 0x5000 => {
                // SUBI
                let a = self.r(d4);
                let res = a.wrapping_sub(k8);
                self.sub_flags(a, k8, res, false);
                self.data[d4] = res;
            }
            _ if op & 0xF000 == 0x6000 => {
                // ORI
                let res = self.r(d4) | k8;
                self.logic_flags(res);
                self.data[d4] = res;
            }
            _ if op & 0xF000 == 0x7000 => {
                // ANDI
                let res = self.r(d4) & k8;
                self.logic_flags(res);
                self.data[d4] = res;
            }
            _ if op & 0xD000 == 0x8000 => {
                // LDD/STD with displacement (Y or Z), also LD/ST Y, Z.
                let q = (op & 7) | ((op >> 7) & 0x18) | ((op >> 8) & 0x20);
                let base = if op & 0x0008 != 0 { 28 } else { 30 };
                let addr = self.rw(base).wrapping_add(q);
                if op & 0x0200 != 0 {
                    let v = self.r(d5);
                    self.write(addr, v);
                } else {
                    let v = self.read(addr);
                    self.data[d5] = v;
                }
                self.cycles += 1;
            }
            _ if op & 0xFE0F == 0x9000 => {
                // LDS
                let addr = self.word(self.pc);
                self.pc += 1;
                let v = self.read(addr);
                self.data[d5] = v;
                self.cycles += 1;
            }
            _ if op & 0xFE0F == 0x9200 => {
                // STS
                let addr = self.word(self.pc);
                self.pc += 1;
                let v = self.r(d5);
                self.write(addr, v);
                self.cycles += 1;
            }
            _ if op & 0xFC00 == 0x9000 && matches!(op & 0xF, 1 | 2 | 9 | 10 | 12 | 13 | 14) => {
                // LD/ST with Z+, -Z, Y+, -Y, X, X+, -X
                let store = op & 0x0200 != 0;
                let (base, mode) = match op & 0xF {
                    1 => (30, 1),
                    2 => (30, 2),
                    9 => (28, 1),
                    10 => (28, 2),
                    12 => (26, 0),
                    13 => (26, 1),
                    _ => (26, 2),
                };
                let mut addr = self.rw(base);
                if mode == 2 {
                    addr = addr.wrapping_sub(1);
                    self.set_rw(base, addr);
                }
                if store {
                    let v = self.r(d5);
                    self.write(addr, v);
                } else {
                    let v = self.read(addr);
                    self.data[d5] = v;
                }
                if mode == 1 {
                    self.set_rw(base, addr.wrapping_add(1));
                }
                self.cycles += 1;
            }
            _ if op & 0xFE0E == 0x9004 => {
                // LPM Rd, Z / Z+
                let z = self.rw(30);
                self.data[d5] = self.flash[z as usize & self.flash_mask];
                if op & 1 != 0 {
                    self.set_rw(30, z.wrapping_add(1));
                }
                self.cycles += 2;
            }
            _ if op & 0xFE0E == 0x9006 => {
                // ELPM Rd, Z / Z+: RAMPZ:Z reaches all of a 256 KB flash
                let z = self.rampz_z();
                self.data[d5] = self.flash[z];
                if op & 1 != 0 {
                    self.set_rampz_z(z + 1);
                }
                self.cycles += 2;
            }
            0x95C8 => {
                // LPM r0, Z
                let z = self.rw(30);
                self.data[0] = self.flash[z as usize & self.flash_mask];
                self.cycles += 2;
            }
            0x95D8 => {
                // ELPM r0, RAMPZ:Z
                self.data[0] = self.flash[self.rampz_z()];
                self.cycles += 2;
            }
            _ if op & 0xFE0F == 0x900F => {
                // POP
                self.data[d5] = self.pop();
                self.cycles += 1;
            }
            _ if op & 0xFE0F == 0x920F => {
                // PUSH
                let v = self.r(d5);
                self.push(v);
                self.cycles += 1;
            }
            _ if op & 0xFE0F == 0x9400 => {
                // COM
                let res = !self.r(d5);
                self.logic_flags(res);
                self.set_flag(C, true);
                self.data[d5] = res;
            }
            _ if op & 0xFE0F == 0x9401 => {
                // NEG
                let a = self.r(d5);
                let res = 0u8.wrapping_sub(a);
                self.sub_flags(0, a, res, false);
                self.data[d5] = res;
            }
            _ if op & 0xFE0F == 0x9402 => {
                // SWAP
                let a = self.r(d5);
                self.data[d5] = a.rotate_left(4);
            }
            _ if op & 0xFE0F == 0x9403 => {
                // INC
                let res = self.r(d5).wrapping_add(1);
                self.set_flag(V, res == 0x80);
                self.flags_nzs(res);
                self.data[d5] = res;
            }
            _ if op & 0xFE0F == 0x9405 => {
                // ASR
                let a = self.r(d5);
                let res = (a >> 1) | (a & 0x80);
                self.shift_flags(a, res);
                self.data[d5] = res;
            }
            _ if op & 0xFE0F == 0x9406 => {
                // LSR
                let a = self.r(d5);
                let res = a >> 1;
                self.shift_flags(a, res);
                self.data[d5] = res;
            }
            _ if op & 0xFE0F == 0x9407 => {
                // ROR
                let a = self.r(d5);
                let res = (a >> 1) | ((self.sreg(C) as u8) << 7);
                self.shift_flags(a, res);
                self.data[d5] = res;
            }
            _ if op & 0xFE0F == 0x940A => {
                // DEC
                let res = self.r(d5).wrapping_sub(1);
                self.set_flag(V, res == 0x7F);
                self.flags_nzs(res);
                self.data[d5] = res;
            }
            _ if op & 0xFF8F == 0x9408 => {
                // BSET / BCLR (SEI, CLI, SEC, ...)
                let bit = ((op >> 4) & 7) as u8;
                self.set_flag(bit, true);
                if bit == I {
                    self.irq_hold = true;
                }
            }
            _ if op & 0xFF8F == 0x9488 => {
                let bit = ((op >> 4) & 7) as u8;
                self.set_flag(bit, false);
            }
            0x9508 => {
                // RET
                self.pc = self.pop_pc();
                self.cycles += 3 + self.pc_extra();
            }
            0x9518 => {
                // RETI
                self.pc = self.pop_pc();
                self.set_flag(I, true);
                self.irq_hold = true;
                self.cycles += 3 + self.pc_extra();
            }
            0x9588 | 0x95A8 | 0x9598 | 0x95E8 | 0x95F8 => {} // SLEEP, WDR, BREAK, SPM
            0x9409 => {
                // IJMP
                self.pc = self.rw(30) as u32;
                self.cycles += 1;
            }
            0x9509 => {
                // ICALL
                self.push_pc(self.pc);
                self.pc = self.rw(30) as u32;
                self.cycles += 2 + self.pc_extra();
            }
            0x9419 => {
                // EIJMP: EIND:Z
                self.pc = self.eind_z();
                self.cycles += 1;
            }
            0x9519 => {
                // EICALL: EIND:Z
                self.push_pc(self.pc);
                self.pc = self.eind_z();
                self.cycles += 2 + self.pc_extra();
            }
            _ if op & 0xFE0E == 0x940C => {
                // JMP
                let k =
                    (((op as u32 >> 3) & 0x3E) | (op as u32 & 1)) << 16 | self.word(self.pc) as u32;
                self.pc = k & self.pc_mask;
                self.cycles += 2;
            }
            _ if op & 0xFE0E == 0x940E => {
                // CALL
                let k =
                    (((op as u32 >> 3) & 0x3E) | (op as u32 & 1)) << 16 | self.word(self.pc) as u32;
                self.push_pc(self.pc + 1);
                self.pc = k & self.pc_mask;
                self.cycles += 3 + self.pc_extra();
            }
            _ if op & 0xFF00 == 0x9600 || op & 0xFF00 == 0x9700 => {
                // ADIW / SBIW
                let d = 24 + ((op >> 4) & 3) as usize * 2;
                let k = (op & 0xF) | ((op >> 2) & 0x30);
                let a = self.rw(d);
                let (res, c, v) = if op & 0x0100 == 0 {
                    let r = a.wrapping_add(k);
                    (
                        r,
                        r & 0x8000 == 0 && a & 0x8000 != 0,
                        a & 0x8000 == 0 && r & 0x8000 != 0,
                    )
                } else {
                    let r = a.wrapping_sub(k);
                    (
                        r,
                        r & 0x8000 != 0 && a & 0x8000 == 0,
                        a & 0x8000 != 0 && r & 0x8000 == 0,
                    )
                };
                self.set_rw(d, res);
                self.set_flag(C, c);
                self.set_flag(V, v);
                self.set_flag(N, res & 0x8000 != 0);
                self.set_flag(Z, res == 0);
                self.set_flag(S, (res & 0x8000 != 0) ^ v);
                self.cycles += 1;
            }
            _ if op & 0xFC00 == 0x9800 => {
                // CBI, SBIC, SBI, SBIS
                let io = 0x20 + ((op >> 3) & 0x1F);
                let bit = (op & 7) as u8;
                match op & 0x0300 {
                    0x0000 => {
                        let v = self.read(io) & !(1 << bit);
                        self.io_bit_write(io, v, bit, false);
                        self.cycles += 1;
                    }
                    0x0200 => {
                        let v = self.read(io) | (1 << bit);
                        self.io_bit_write(io, v, bit, true);
                        self.cycles += 1;
                    }
                    0x0100 => {
                        if self.read(io) & (1 << bit) == 0 {
                            self.skip();
                        }
                    }
                    _ => {
                        if self.read(io) & (1 << bit) != 0 {
                            self.skip();
                        }
                    }
                }
            }
            _ if op & 0xFC00 == 0x9C00 => {
                // MUL
                let p = self.r(d5) as u16 * self.r(r5) as u16;
                self.mul_result(p);
            }
            _ if op & 0xF800 == 0xB000 => {
                // IN
                let io = 0x20 + ((op & 0xF) | ((op >> 5) & 0x30));
                self.data[d5] = self.read(io);
            }
            _ if op & 0xF800 == 0xB800 => {
                // OUT
                let io = 0x20 + ((op & 0xF) | ((op >> 5) & 0x30));
                let v = self.r(d5);
                self.write(io, v);
            }
            _ if op & 0xF000 == 0xC000 => {
                // RJMP
                let k = ((op & 0x0FFF) as i16) << 4 >> 4;
                self.pc = (self.pc as i32 + k as i32) as u32 & self.pc_mask;
                self.cycles += 1;
            }
            _ if op & 0xF000 == 0xD000 => {
                // RCALL
                let k = ((op & 0x0FFF) as i16) << 4 >> 4;
                self.push_pc(self.pc);
                self.pc = (self.pc as i32 + k as i32) as u32 & self.pc_mask;
                self.cycles += 2 + self.pc_extra();
            }
            _ if op & 0xF000 == 0xE000 => self.data[d4] = k8, // LDI (SER)
            _ if op & 0xF800 == 0xF000 => {
                // BRBS / BRBC
                let bit = (op & 7) as u8;
                let set = op & 0x0400 == 0;
                if self.sreg(bit) == set {
                    let k = ((op >> 3) & 0x7F) as i8;
                    let k = (k << 1) >> 1;
                    self.pc = (self.pc as i32 + k as i32) as u32 & self.pc_mask;
                    self.cycles += 1;
                }
            }
            _ if op & 0xFE08 == 0xF800 => {
                // BLD
                let bit = op & 7;
                if self.sreg(T) {
                    self.data[d5] |= 1 << bit;
                } else {
                    self.data[d5] &= !(1 << bit);
                }
            }
            _ if op & 0xFE08 == 0xFA00 => {
                // BST
                let bit = op & 7;
                let v = self.r(d5) & (1 << bit) != 0;
                self.set_flag(T, v);
            }
            _ if op & 0xFC08 == 0xFC00 => {
                // SBRC / SBRS
                let bit = op & 7;
                let set = self.r(d5) & (1 << bit) != 0;
                if set == (op & 0x0200 != 0) {
                    self.skip();
                }
            }
            _ => {
                self.fault = Some(format!(
                    "The program used an instruction this simulator does not know (0x{op:04X} at 0x{:04X}).",
                    (self.pc - 1) * 2
                ));
            }
        }
    }

    /// SBI/CBI on PINx toggles only the named bit; on flag registers only
    /// the named flag is cleared.
    fn io_bit_write(&mut self, io: u16, v: u8, bit: u8, set: bool) {
        let mut a = io as usize;
        if self.mcu.legacy.is_some() {
            match self.lmap[a] {
                Lm::To(x) => a = x as usize,
                Lm::Tifr | Lm::Etifr | Lm::Gifr => {
                    if set {
                        self.write(io, 1 << bit);
                    }
                    return;
                }
                _ => return self.write(io, v),
            }
        }
        match self.regs[a] {
            Reg::Pin(_) => {
                if set {
                    self.data[a + 2] ^= 1 << bit;
                    self.report_outputs();
                }
            }
            Reg::Flags => {
                if set {
                    self.data[a] &= !(1 << bit);
                }
            }
            _ => self.write(io, v),
        }
    }

    fn shift_flags(&mut self, a: u8, res: u8) {
        let c = a & 1 != 0;
        let n = res & 0x80 != 0;
        self.set_flag(C, c);
        self.set_flag(N, n);
        self.set_flag(Z, res == 0);
        self.set_flag(V, n ^ c);
        self.set_flag(S, (n ^ c) ^ n);
    }

    fn mul_result(&mut self, p: u16) {
        self.set_rw(0, p);
        self.set_flag(C, p & 0x8000 != 0);
        self.set_flag(Z, p == 0);
        self.cycles += 1;
    }

    /// Byte address of the next instruction (for debugging).
    pub fn pc_address(&self) -> u32 {
        self.pc * 2
    }

    /// Milliseconds of program time so far.
    pub fn millis(&self) -> f64 {
        self.cycles as f64 * 1000.0 / self.clock_hz as f64
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn uno(hex: &str) -> Avr {
        Avr::new(parse_hex(hex, &ATMEGA328P).expect("hex"), &ATMEGA328P)
    }

    fn mega(hex: &str) -> Avr {
        Avr::new(parse_hex(hex, &ATMEGA2560).expect("hex"), &ATMEGA2560)
    }

    fn run_hex(hex: &str, ms: u64) -> Avr {
        let mut a = uno(hex);
        a.run(F_CPU / 1000 * ms);
        assert!(a.fault.is_none(), "{:?}", a.fault);
        a
    }

    #[test]
    fn blink_toggles_pin13_every_half_second_and_prints() {
        let mut a = uno(include_str!("../tests/fixtures/blink.hex"));
        // After setup and 0.25 s the LED is on.
        a.run(F_CPU / 4);
        assert!(a.fault.is_none(), "{:?}", a.fault);
        assert_eq!(a.pin_out(0, 5), PinOut::Digital(true));
        // 0.5 s later it is off.
        a.run(F_CPU / 2);
        assert_eq!(a.pin_out(0, 5), PinOut::Digital(false));
        let text = String::from_utf8_lossy(&a.serial_out).to_string();
        assert!(text.starts_with("Hello from VRA"), "{text}");
        // Second loop prints millis() close to 1000.
        a.run(F_CPU);
        let text = String::from_utf8_lossy(&a.serial_out).to_string();
        let first: f64 = text
            .lines()
            .find_map(|l| l.trim().strip_prefix("t="))
            .and_then(|v| v.parse().ok())
            .expect("t= line");
        assert!((first - 1000.0).abs() < 5.0, "{text}");
    }

    #[test]
    fn button_input_and_analog_read() {
        // Reads D2 (pull-up) and A0; echoes them on Serial; LED 13 follows the button.
        let mut a = uno(include_str!("../tests/fixtures/inputs.hex"));
        a.adc[0] = 512;
        a.set_input(2, 2, true);
        a.run(F_CPU / 10);
        assert!(a.fault.is_none(), "{:?}", a.fault);
        assert_eq!(a.pin_out(0, 5), PinOut::Digital(false));
        a.set_input(2, 2, false); // pressed: pulled to GND
        a.run(F_CPU / 10);
        assert_eq!(a.pin_out(0, 5), PinOut::Digital(true));
        let text = String::from_utf8_lossy(&a.serial_out).to_string();
        assert!(text.contains("A0=512"), "{text}");
    }

    #[test]
    fn analog_write_gives_pwm() {
        let a = run_hex(include_str!("../tests/fixtures/fade.hex"), 50);
        match a.pin_out(2, 3) {
            PinOut::Pwm(d) => assert!((d - 64.0 / 255.0).abs() < 0.02, "{d}"),
            other => panic!("{other:?}"),
        }
        match a.pin_out(0, 1) {
            PinOut::Pwm(d) => assert!((d - 200.0 / 255.0).abs() < 0.02, "{d}"),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn bad_hex_is_reported() {
        assert!(parse_hex("hello", &ATMEGA328P).is_err());
        assert!(parse_hex(":00000001FF\n", &ATMEGA328P).is_err());
    }

    #[test]
    fn program_for_the_wrong_board_is_named() {
        let e = parse_hex(include_str!("../tests/fixtures/mega_all.hex"), &ATMEGA328P)
            .expect_err("Mega program on an Uno");
        assert!(e.contains("Arduino Mega 2560"), "{e}");
        let e = parse_hex(include_str!("../tests/fixtures/blink.hex"), &ATMEGA2560)
            .expect_err("Uno program on a Mega");
        assert!(
            e.contains("Tools > Board > Arduino Mega or Mega 2560"),
            "{e}"
        );
    }

    /// Mega port numbers: A=0 B=1 C=2 D=3 E=4 F=5 G=6 H=7 J=8 K=9 L=10.
    #[test]
    fn mega_runs_timers_serial_ports_adc_eeprom_and_interrupts() {
        let mut a = mega(include_str!("../tests/fixtures/mega_all.hex"));
        a.adc[0] = 100;
        a.adc[15] = 900;
        a.set_input(2, 0, true); // D37 high (pull-up, nothing connected)
        a.set_input(3, 3, true); // D18 high
        a.run(F_CPU / 5);
        assert!(a.fault.is_none(), "{:?}", a.fault);
        let text = String::from_utf8_lossy(&a.serial_out).to_string();
        assert!(text.contains("Mega ready"), "{text}");
        assert!(text.contains("EEPROM=42,7"), "{text}");
        let aux: Vec<String> = a
            .aux_out
            .iter()
            .map(|b| String::from_utf8_lossy(b).to_string())
            .collect();
        assert_eq!(aux[0], "Hello on Serial1\r\n");
        assert_eq!(aux[1], "Hello on Serial2\r\n");
        assert_eq!(aux[2], "Hello on Serial3\r\n");
        // TX pins idle high while their serial port is on.
        assert_eq!(a.pin_out(4, 1), PinOut::Digital(true)); // TX0 = D1
        assert_eq!(a.pin_out(8, 1), PinOut::Digital(true)); // TX3 = D14
                                                            // PWM on all six timers.
        let pwm = |a: &Avr, port: usize, bit: u8, want: f64| match a.pin_out(port, bit) {
            PinOut::Pwm(d) => assert!((d - want / 255.0).abs() < 0.02, "{port}.{bit}: {d}"),
            other => panic!("{port}.{bit}: {other:?}"),
        };
        pwm(&a, 4, 4, 64.0); // D2, timer 3
        pwm(&a, 6, 5, 128.0); // D4, timer 0
        pwm(&a, 7, 3, 32.0); // D6, timer 4
        pwm(&a, 7, 6, 200.0); // D9, timer 2
        pwm(&a, 1, 4, 100.0); // D10, timer 2
        pwm(&a, 1, 5, 150.0); // D11, timer 1
        pwm(&a, 10, 5, 30.0); // D44, timer 5
        pwm(&a, 10, 3, 220.0); // D46, timer 5
                               // D37 high: D22 (PA0) high, D49 (PL0) low.
        assert_eq!(a.pin_out(0, 0), PinOut::Digital(true));
        assert_eq!(a.pin_out(10, 0), PinOut::Digital(false));
        a.set_input(2, 0, false);
        a.run(F_CPU / 100);
        assert_eq!(a.pin_out(0, 0), PinOut::Digital(false));
        assert_eq!(a.pin_out(10, 0), PinOut::Digital(true));
        // Falling edges on D18 (INT3) and changes on A8 (PCINT16).
        for _ in 0..3 {
            a.set_input(3, 3, false);
            a.set_input(9, 0, true);
            a.run(F_CPU / 1000);
            a.set_input(3, 3, true);
            a.set_input(9, 0, false);
            a.run(F_CPU / 1000);
        }
        // Serial1 input.
        a.serial_send_to(1, b"x");
        a.run(F_CPU / 2);
        let text = String::from_utf8_lossy(&a.serial_out).to_string();
        assert!(text.contains("A0=100 A15=900 ext=3 pc=6"), "{text}");
        assert!(text.contains("S1 got x"), "{text}");
        // millis() keeps time and LED 13 (PB7) blinks.
        a.run(F_CPU / 2);
        let text = String::from_utf8_lossy(&a.serial_out).to_string();
        let t: Vec<f64> = text
            .lines()
            .filter_map(|l| l.strip_prefix("t=")?.split(' ').next()?.parse().ok())
            .collect();
        assert!(t.len() >= 2 && (t[1] - t[0] - 500.0).abs() < 2.0, "{text}");
        assert!(matches!(a.pin_out(1, 7), PinOut::Digital(_)));
    }

    #[test]
    fn mega_runs_a_program_bigger_than_64k() {
        let mut a = mega(include_str!("../tests/fixtures/mega_big.hex"));
        a.run(F_CPU / 2);
        assert!(a.fault.is_none(), "{:?}", a.fault);
        let text = String::from_utf8_lossy(&a.serial_out).to_string();
        let get = |k: &str| {
            text.lines()
                .find_map(|l| l.trim().strip_prefix(k))
                .unwrap_or("?")
                .to_string()
        };
        let expect = get("expect=");
        assert_ne!(expect, "?", "{text}");
        assert_eq!(get("A="), expect, "{text}");
        assert_eq!(get("B="), expect, "{text}");
        assert_eq!(get("C="), expect, "{text}");
        assert_eq!(get("fn="), "47", "{text}");
    }

    #[test]
    fn older_chips_run_timers_interrupts_serial_and_eeprom() {
        for (kind, hex) in [
            (
                "atmega8",
                include_str!("../tests/fixtures/atmega/periph_m8.hex"),
            ),
            (
                "atmega16",
                include_str!("../tests/fixtures/atmega/periph_m16.hex"),
            ),
            (
                "atmega32",
                include_str!("../tests/fixtures/atmega/periph_m32.hex"),
            ),
            (
                "atmega128",
                include_str!("../tests/fixtures/atmega/periph_m128.hex"),
            ),
        ] {
            let mcu = chip_mcu(kind).unwrap();
            let mut a = Avr::new(parse_hex(hex, mcu).expect("hex"), mcu);
            a.run(F_CPU / 1000 * 300);
            a.serial_send(b"X");
            a.run(F_CPU / 1000 * 20);
            assert!(a.fault.is_none(), "{kind}: {:?}", a.fault);
            let out = String::from_utf8_lossy(&a.serial_out).replace('\r', "");
            assert_eq!(
                out, "start ok\nt0=98 t1=101 t2=202 ee=5A\npinb=A5\nmath=100085\ndone\ngot X\n",
                "{kind}"
            );
        }
    }

    #[test]
    fn program_for_another_older_chip_is_named() {
        let m16 = include_str!("../tests/fixtures/atmega/periph_m16.hex");
        let e = parse_hex(m16, &ATMEGA8).unwrap_err();
        assert!(e.contains("ATmega16 or ATmega32 chip"), "{e}");
        assert!(parse_hex(m16, &ATMEGA32).is_ok());
        let m8 = include_str!("../tests/fixtures/atmega/periph_m8.hex");
        let e = parse_hex(m8, &ATMEGA128).unwrap_err();
        assert!(e.contains("ATmega8 chip") && e.contains("MegaCore"), "{e}");
        let uno = include_str!("../tests/fixtures/blink.hex");
        let e = parse_hex(uno, &ATMEGA16).unwrap_err();
        assert!(e.contains("Arduino Uno"), "{e}");
    }
}
