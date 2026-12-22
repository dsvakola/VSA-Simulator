//! 8051 / 8052 microcontroller (AT89C51, AT89C52, AT89S51, AT89S52).
//!
//! The whole chip is emulated: all 255 instructions with their machine-cycle
//! timing, the four quasi-bidirectional ports (P0 is open drain), Timer 0 and
//! Timer 1 (modes 0 to 3, timer or counter, GATE), Timer 2 on the 8052
//! (auto-reload, capture, baud-rate generator), the serial port (modes 0 to 3),
//! external interrupts INT0/INT1 (level or falling edge), two interrupt
//! priority levels, idle and power-down modes, and on the AT89S5x the watchdog
//! and the second data pointer.
//!
//! One machine cycle is 12 clock periods of the crystal.

use std::collections::VecDeque;

use crate::pins::PinBus;

mod ops;

/// Which chip of the family is emulated.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Variant {
    /// AT89C51: 4 KB flash, 128 bytes RAM, two timers.
    At89c51,
    /// AT89C52: 8 KB flash, 256 bytes RAM, three timers.
    At89c52,
    /// AT89S51: like the C51 plus watchdog and dual data pointer.
    At89s51,
    /// AT89S52: like the C52 plus watchdog and dual data pointer.
    At89s52,
}

impl Variant {
    pub fn from_kind(kind: &str) -> Option<Self> {
        Some(match kind {
            "at89c51" => Variant::At89c51,
            "at89c52" => Variant::At89c52,
            "at89s51" => Variant::At89s51,
            "at89s52" => Variant::At89s52,
            _ => return None,
        })
    }

    pub fn name(self) -> &'static str {
        match self {
            Variant::At89c51 => "AT89C51",
            Variant::At89c52 => "AT89C52",
            Variant::At89s51 => "AT89S51",
            Variant::At89s52 => "AT89S52",
        }
    }

    /// Size of the on-chip program memory in bytes.
    pub fn flash_bytes(self) -> usize {
        match self {
            Variant::At89c51 | Variant::At89s51 => 4 * 1024,
            Variant::At89c52 | Variant::At89s52 => 8 * 1024,
        }
    }

    /// True for the 8052 chips (256 bytes RAM and Timer 2).
    pub fn is_8052(self) -> bool {
        matches!(self, Variant::At89c52 | Variant::At89s52)
    }

    /// True for the AT89S5x chips (watchdog, dual data pointer, AUXR).
    pub fn is_s(self) -> bool {
        matches!(self, Variant::At89s51 | Variant::At89s52)
    }
}

// Special function register addresses.
pub const P0: u8 = 0x80;
pub const SP: u8 = 0x81;
pub const DPL: u8 = 0x82;
pub const DPH: u8 = 0x83;
pub const DP1L: u8 = 0x84;
pub const DP1H: u8 = 0x85;
pub const PCON: u8 = 0x87;
pub const TCON: u8 = 0x88;
pub const TMOD: u8 = 0x89;
pub const TL0: u8 = 0x8A;
pub const TL1: u8 = 0x8B;
pub const TH0: u8 = 0x8C;
pub const TH1: u8 = 0x8D;
pub const AUXR: u8 = 0x8E;
pub const P1: u8 = 0x90;
pub const SCON: u8 = 0x98;
pub const SBUF: u8 = 0x99;
pub const P2: u8 = 0xA0;
pub const AUXR1: u8 = 0xA2;
pub const WDTRST: u8 = 0xA6;
pub const IE: u8 = 0xA8;
pub const P3: u8 = 0xB0;
pub const IP: u8 = 0xB8;
pub const T2CON: u8 = 0xC8;
pub const T2MOD: u8 = 0xC9;
pub const RCAP2L: u8 = 0xCA;
pub const RCAP2H: u8 = 0xCB;
pub const TL2: u8 = 0xCC;
pub const TH2: u8 = 0xCD;
pub const PSW: u8 = 0xD0;
pub const ACC: u8 = 0xE0;
pub const B: u8 = 0xF0;

// TCON bits.
const TF1: u8 = 0x80;
const TR1: u8 = 0x40;
const TF0: u8 = 0x20;
const TR0: u8 = 0x10;
const IE1: u8 = 0x08;
const IT1: u8 = 0x04;
const IE0: u8 = 0x02;
const IT0: u8 = 0x01;
// SCON bits.
const RI: u8 = 0x01;
const TI: u8 = 0x02;
const REN: u8 = 0x10;
// T2CON bits.
const TF2: u8 = 0x80;
const EXF2: u8 = 0x40;
const RCLK: u8 = 0x20;
const TCLK: u8 = 0x10;
const EXEN2: u8 = 0x08;
const TR2: u8 = 0x04;
const CT2: u8 = 0x02;
const CPRL2: u8 = 0x01;
// PSW bits.
const CY: u8 = 0x80;
const AC: u8 = 0x40;
const OV: u8 = 0x04;

/// Reads an Intel HEX file (from Keil, SDCC and others) into a code image.
pub fn parse_hex(text: &str, variant: Variant) -> Result<Vec<u8>, String> {
    let mut code = vec![0xFFu8; 0x10000];
    let mut base: usize = 0;
    let mut top = 0usize;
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
        if bytes.iter().fold(0u8, |a, b| a.wrapping_add(*b)) != 0 {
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
                if start + len > code.len() {
                    return Err("This .hex file is not a program for the 8051.".to_string());
                }
                code[start..start + len].copy_from_slice(data);
                top = top.max(start + len);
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
    if top > variant.flash_bytes() {
        return Err(format!(
            "This program needs {} bytes, but the {} holds only {} KB.",
            top,
            variant.name(),
            variant.flash_bytes() / 1024
        ));
    }
    // Arduino (AVR) programs start with a table of JMP instructions (0C 94 ..).
    if code[0] == 0x0C && code[1] == 0x94 && code[4] == 0x0C && code[5] == 0x94 {
        return Err(
            "This .hex file is an Arduino (AVR) program, not an 8051 program. Build the program for the 8051 with Keil or SDCC."
                .to_string(),
        );
    }
    code.truncate(variant.flash_bytes());
    Ok(code)
}

/// Bytes a .hex program takes in the chip's flash (checked against the chip).
pub fn program_size(text: &str, variant: Variant) -> Result<usize, String> {
    let code = parse_hex(text, variant)?;
    Ok(code.iter().rposition(|b| *b != 0xFF).map_or(0, |i| i + 1))
}

/// What the chip does with one port pin.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PinOut {
    /// Pulled low by the strong output transistor.
    Low,
    /// Latch is 1: weak internal pull-up (ports 1, 2, 3), the circuit may pull it low.
    PullUp,
    /// Latch is 1 on port 0: open drain, nothing drives the pin.
    Float,
}

/// Serial port transfer in progress.
#[derive(Default, Clone)]
struct Uart {
    /// Machine cycles until the byte being sent is finished.
    tx_left: f64,
    tx_byte: Option<u8>,
    /// Machine cycles until the next received byte is complete.
    rx_left: f64,
    rx_busy: bool,
    /// Received byte waiting to be read from SBUF.
    rx_buf: u8,
}

pub struct Mcs51 {
    pub variant: Variant,
    code: Vec<u8>,
    /// Internal RAM (256 bytes; the 8051 uses only the first 128).
    iram: [u8; 256],
    /// Special function registers, indexed by address - 0x80.
    sfr: [u8; 128],
    /// External data memory for MOVX (64 KB static RAM on the bus).
    xram: Vec<u8>,
    pub pc: u16,
    /// Machine cycles since reset.
    pub cycles: u64,
    /// Crystal frequency in Hz.
    pub clock_hz: f64,
    /// Levels the circuit puts on the port pins (bit set = high).
    ext: [u8; 4],
    /// Port levels at the last sample, for edge detection (T0, T1, T2, T2EX, INT0, INT1).
    last_pins: [u8; 4],
    /// Interrupt in service at priority low (bit 0) and high (bit 1).
    in_service: u8,
    /// One instruction must run after RETI or a write to IE/IP before the next interrupt.
    irq_hold: bool,
    uart: Uart,
    serial_in: VecDeque<u8>,
    /// Bytes the program sent through the serial port.
    pub serial_out: Vec<u8>,
    /// Watchdog: running after the 1E/E1 sequence, and its machine-cycle counter.
    wdt_on: bool,
    wdt_seq: bool,
    wdt_count: u32,
    /// Idle (bit 0 of PCON) or power-down (bit 1) mode.
    idle: bool,
    power_down: bool,
    /// Stopped because the program did something the chip cannot do.
    pub fault: Option<String>,
    /// Number of watchdog resets so far (shown to the student).
    pub wdt_resets: u32,
    /// Parts with exact pin timing (LCD, servo, shift register ...).
    /// Pins are numbered port * 8 + bit (P0.0 = 0 ... P3.7 = 31).
    pub bus: PinBus,
}

impl Mcs51 {
    pub fn new(variant: Variant, mut code: Vec<u8>, clock_hz: f64) -> Self {
        code.resize(variant.flash_bytes(), 0xFF);
        let mut m = Mcs51 {
            variant,
            code,
            iram: [0; 256],
            sfr: [0; 128],
            xram: vec![0; 0x10000],
            pc: 0,
            cycles: 0,
            clock_hz,
            ext: [0xFF; 4],
            last_pins: [0xFF; 4],
            in_service: 0,
            irq_hold: false,
            uart: Uart::default(),
            serial_in: VecDeque::new(),
            serial_out: Vec::new(),
            wdt_on: false,
            wdt_seq: false,
            wdt_count: 0,
            idle: false,
            power_down: false,
            fault: None,
            wdt_resets: 0,
            bus: PinBus::default(),
        };
        m.reset();
        m
    }

    /// Hardware reset (the RST pin held high): RAM keeps its contents.
    pub fn reset(&mut self) {
        self.sfr = [0; 128];
        for p in [P0, P1, P2, P3] {
            self.sfr[(p - 0x80) as usize] = 0xFF;
        }
        self.sfr[(SP - 0x80) as usize] = 0x07;
        self.pc = 0;
        self.in_service = 0;
        self.irq_hold = false;
        self.uart = Uart::default();
        self.wdt_on = false;
        self.wdt_seq = false;
        self.wdt_count = 0;
        self.idle = false;
        self.power_down = false;
        self.fault = None;
    }

    /// Power was removed: RAM is lost, and the chip starts again from reset.
    pub fn power_off(&mut self) {
        self.iram = [0; 256];
        self.xram.iter_mut().for_each(|b| *b = 0);
        self.serial_in.clear();
        self.reset();
        self.cycles = 0;
    }

    /// Machine cycles per second.
    pub fn cycle_hz(&self) -> f64 {
        self.clock_hz / 12.0
    }

    /// Milliseconds since reset.
    pub fn millis(&self) -> f64 {
        self.cycles as f64 * 1000.0 / self.cycle_hz()
    }

    // ---------- Pins seen from outside ----------

    /// Port latch (what the program last wrote).
    pub fn latch(&self, port: usize) -> u8 {
        self.sfr[(0x80 + 0x10 * port as u8 - 0x80) as usize]
    }

    /// Sets the level the circuit puts on a pin (port 0..3, bit 0..7).
    pub fn set_input(&mut self, port: usize, bit: u8, high: bool) {
        if let Some(p) = self.ext.get_mut(port) {
            if high {
                *p |= 1 << bit;
            } else {
                *p &= !(1 << bit);
            }
        }
    }

    /// What the chip drives on a pin.
    pub fn pin_out(&self, port: usize, bit: u8) -> PinOut {
        let latch = self.latch(port);
        if latch & (1 << bit) == 0 {
            PinOut::Low
        } else if port == 0 {
            PinOut::Float
        } else {
            PinOut::PullUp
        }
    }

    /// Levels the program reads from the port pins: the latch and the circuit together.
    fn pins(&self, port: usize) -> u8 {
        let mut ext = self.ext[port];
        if self.bus.driven() != 0 {
            let all = self
                .ext
                .iter()
                .enumerate()
                .fold(0u128, |a, (p, e)| a | u128::from(*e) << (8 * p));
            ext = (self.bus.apply(self.now_us(), all) >> (8 * port)) as u8;
        }
        self.latch(port) & ext
    }

    /// Microseconds since reset.
    pub fn now_us(&self) -> f64 {
        self.cycles as f64 * 12e6 / self.clock_hz
    }

    /// Tells the pin bus which pins are high and low now. A latch of 1 counts
    /// as high (pull-up, or the resistors students fit to port 0).
    fn report_outputs(&mut self) {
        if !self.bus.active() {
            return;
        }
        let (mut high, mut low) = (0u128, 0u128);
        for p in 0..4 {
            let l = self.latch(p);
            high |= u128::from(l) << (8 * p);
            low |= u128::from(!l) << (8 * p);
        }
        let now = self.now_us();
        self.bus.drive(now, high, low);
    }

    /// Queues bytes typed in the Serial Monitor (they arrive on RXD).
    pub fn serial_send(&mut self, bytes: &[u8]) {
        self.serial_in.extend(bytes);
    }

    // ---------- Memory ----------

    pub(crate) fn code_byte(&self, addr: u16) -> u8 {
        // Beyond the flash (EA high) there is no external program memory: read 0xFF.
        self.code.get(addr as usize).copied().unwrap_or(0xFF)
    }

    fn fetch(&mut self) -> u8 {
        let b = self.code_byte(self.pc);
        self.pc = self.pc.wrapping_add(1);
        b
    }

    fn fetch16(&mut self) -> u16 {
        let hi = self.fetch() as u16;
        let lo = self.fetch() as u16;
        hi << 8 | lo
    }

    fn sfr_get(&self, addr: u8) -> u8 {
        self.sfr[(addr - 0x80) as usize]
    }

    fn sfr_put(&mut self, addr: u8, v: u8) {
        self.sfr[(addr - 0x80) as usize] = v;
    }

    pub fn acc(&self) -> u8 {
        self.sfr_get(ACC)
    }

    fn set_acc(&mut self, v: u8) {
        self.sfr_put(ACC, v);
        self.update_parity();
    }

    fn update_parity(&mut self) {
        let p = (self.sfr_get(ACC).count_ones() & 1) as u8;
        let psw = self.sfr_get(PSW);
        self.sfr_put(PSW, (psw & !1) | p);
    }

    fn psw(&self) -> u8 {
        self.sfr_get(PSW)
    }

    fn carry(&self) -> bool {
        self.psw() & CY != 0
    }

    fn set_carry(&mut self, c: bool) {
        let p = self.psw();
        self.sfr_put(PSW, if c { p | CY } else { p & !CY });
    }

    fn set_flag(&mut self, flag: u8, on: bool) {
        let p = self.psw();
        self.sfr_put(PSW, if on { p | flag } else { p & !flag });
    }

    /// True if the SFR at this address exists on this chip.
    fn sfr_exists(&self, addr: u8) -> bool {
        match addr {
            P0 | SP | DPL | DPH | PCON | TCON | TMOD | TL0 | TL1 | TH0 | TH1 | P1 | SCON | SBUF
            | P2 | IE | P3 | IP | PSW | ACC | B => true,
            T2CON | T2MOD | RCAP2L | RCAP2H | TL2 | TH2 => self.variant.is_8052(),
            DP1L | DP1H | AUXR | AUXR1 | WDTRST => self.variant.is_s(),
            _ => false,
        }
    }

    /// Reads a direct address (RAM below 0x80, SFR above).
    fn read_direct(&mut self, addr: u8) -> u8 {
        if addr < 0x80 {
            return self.iram[addr as usize];
        }
        match addr {
            P0 => self.pins(0),
            P1 => self.pins(1),
            P2 => self.pins(2),
            P3 => self.pins(3),
            SBUF => self.uart.rx_buf,
            _ if self.sfr_exists(addr) => self.sfr_get(addr),
            _ => 0xFF,
        }
    }

    /// Reads a direct address for a read-modify-write instruction: ports give their latch.
    fn read_direct_rmw(&mut self, addr: u8) -> u8 {
        match addr {
            P0 | P1 | P2 | P3 => self.sfr_get(addr),
            _ => self.read_direct(addr),
        }
    }

    fn write_direct(&mut self, addr: u8, v: u8) {
        if addr < 0x80 {
            self.iram[addr as usize] = v;
            return;
        }
        if !self.sfr_exists(addr) {
            return;
        }
        match addr {
            ACC => self.set_acc(v),
            PSW => {
                // The parity bit always follows the accumulator.
                self.sfr_put(PSW, v);
                self.update_parity();
            }
            SBUF => {
                self.uart.tx_byte = Some(v);
                self.uart.tx_left = self.uart_frame_cycles(true);
            }
            WDTRST => {
                if v == 0x1E {
                    self.wdt_seq = true;
                } else if v == 0xE1 && self.wdt_seq {
                    self.wdt_on = true;
                    self.wdt_count = 0;
                    self.wdt_seq = false;
                } else {
                    self.wdt_seq = false;
                }
            }
            IE | IP => {
                self.sfr_put(addr, v);
                self.irq_hold = true;
            }
            PCON => {
                self.sfr_put(addr, v);
                if v & 2 != 0 {
                    self.power_down = true;
                } else if v & 1 != 0 {
                    self.idle = true;
                }
            }
            P0 | P1 | P2 | P3 => {
                self.sfr_put(addr, v);
                self.report_outputs();
            }
            _ => self.sfr_put(addr, v),
        }
    }

    /// Indirect access (@R0, @R1, stack): the upper 128 bytes exist only on the 8052.
    fn read_indirect(&self, addr: u8) -> u8 {
        if addr >= 0x80 && !self.variant.is_8052() {
            return 0xFF;
        }
        self.iram[addr as usize]
    }

    fn write_indirect(&mut self, addr: u8, v: u8) {
        if addr >= 0x80 && !self.variant.is_8052() {
            return;
        }
        self.iram[addr as usize] = v;
    }

    /// Address of register Rn in the selected bank.
    fn reg_addr(&self, n: u8) -> u8 {
        (self.psw() & 0x18) | (n & 7)
    }

    fn reg(&self, n: u8) -> u8 {
        self.iram[self.reg_addr(n) as usize]
    }

    fn set_reg(&mut self, n: u8, v: u8) {
        let a = self.reg_addr(n);
        self.iram[a as usize] = v;
    }

    /// Byte address and mask of a bit address.
    fn bit_loc(bit: u8) -> (u8, u8) {
        if bit < 0x80 {
            (0x20 + (bit >> 3), 1 << (bit & 7))
        } else {
            (bit & 0xF8, 1 << (bit & 7))
        }
    }

    fn read_bit(&mut self, bit: u8) -> bool {
        let (a, m) = Self::bit_loc(bit);
        self.read_direct(a) & m != 0
    }

    /// Bit read for read-modify-write instructions (JBC, CPL, MOV bit,C ...).
    fn read_bit_rmw(&mut self, bit: u8) -> bool {
        let (a, m) = Self::bit_loc(bit);
        self.read_direct_rmw(a) & m != 0
    }

    fn write_bit(&mut self, bit: u8, on: bool) {
        let (a, m) = Self::bit_loc(bit);
        let v = self.read_direct_rmw(a);
        let nv = if on { v | m } else { v & !m };
        self.write_direct(a, nv);
    }

    fn dptr(&self) -> u16 {
        if self.variant.is_s() && self.sfr_get(AUXR1) & 1 != 0 {
            (self.sfr_get(DP1H) as u16) << 8 | self.sfr_get(DP1L) as u16
        } else {
            (self.sfr_get(DPH) as u16) << 8 | self.sfr_get(DPL) as u16
        }
    }

    fn set_dptr(&mut self, v: u16) {
        if self.variant.is_s() && self.sfr_get(AUXR1) & 1 != 0 {
            self.sfr_put(DP1H, (v >> 8) as u8);
            self.sfr_put(DP1L, v as u8);
        } else {
            self.sfr_put(DPH, (v >> 8) as u8);
            self.sfr_put(DPL, v as u8);
        }
    }

    fn push(&mut self, v: u8) {
        let sp = self.sfr_get(SP).wrapping_add(1);
        self.sfr_put(SP, sp);
        self.write_indirect(sp, v);
    }

    fn pop(&mut self) -> u8 {
        let sp = self.sfr_get(SP);
        let v = self.read_indirect(sp);
        self.sfr_put(SP, sp.wrapping_sub(1));
        v
    }

    // ---------- Running ----------

    /// Runs for `ms` milliseconds of chip time.
    pub fn run_ms(&mut self, ms: f64) {
        let n = (self.cycle_hz() * ms / 1000.0).max(1.0) as u64;
        self.run(n);
    }

    /// Runs until at least `cycles` more machine cycles have passed.
    pub fn run(&mut self, cycles: u64) {
        let end = self.cycles + cycles;
        while self.cycles < end && self.fault.is_none() {
            if self.power_down {
                // Only a reset wakes the chip from power-down.
                self.cycles = end;
                break;
            }
            let n = if self.idle {
                1
            } else {
                // After RETI or a write to IE/IP one more instruction always
                // runs before the next interrupt (the instruction sets the hold).
                self.irq_hold = false;
                self.step()
            };
            self.tick(n);
            if !self.irq_hold {
                if let Some(c) = self.check_interrupts() {
                    self.tick(c);
                }
            }
        }
    }

    /// Runs one instruction (with its timer ticks), for tests and single-stepping.
    pub fn step_instruction(&mut self) {
        let n = self.step();
        self.tick(n);
    }

    /// Runs one instruction and returns its machine cycles.
    fn step(&mut self) -> u64 {
        let op = self.fetch();
        ops::execute(self, op)
    }

    /// Advances timers, serial port and watchdog by `n` machine cycles.
    fn tick(&mut self, n: u64) {
        for _ in 0..n {
            self.cycles += 1;
            self.sample_pins();
            self.tick_timers();
        }
        self.tick_uart(n as f64);
        self.tick_wdt(n);
    }

    /// Edge detection on the counter and interrupt pins.
    fn sample_pins(&mut self) {
        let p1 = self.pins(1);
        let p3 = self.pins(3);
        let fell = |old: u8, new: u8, m: u8| old & m != 0 && new & m == 0;
        let (o1, o3) = (self.last_pins[1], self.last_pins[3]);
        let mut tcon = self.sfr_get(TCON);
        // INT0 = P3.2, INT1 = P3.3.
        if tcon & IT0 != 0 {
            if fell(o3, p3, 0x04) {
                tcon |= IE0;
            }
        } else if p3 & 0x04 == 0 {
            tcon |= IE0;
        } else {
            tcon &= !IE0;
        }
        if tcon & IT1 != 0 {
            if fell(o3, p3, 0x08) {
                tcon |= IE1;
            }
        } else if p3 & 0x08 == 0 {
            tcon |= IE1;
        } else {
            tcon &= !IE1;
        }
        self.sfr_put(TCON, tcon);
        let tmod = self.sfr_get(TMOD);
        // Counter inputs: T0 = P3.4, T1 = P3.5 (a falling edge counts one).
        if tmod & 0x04 != 0 && fell(o3, p3, 0x10) && self.timer_gate(0) {
            self.count_timer(0);
        }
        if tmod & 0x40 != 0 && fell(o3, p3, 0x20) && self.timer_gate(1) {
            self.count_timer(1);
        }
        if self.variant.is_8052() {
            let t2con = self.sfr_get(T2CON);
            // T2 = P1.0 counter input, T2EX = P1.1 capture/reload trigger.
            if t2con & CT2 != 0 && t2con & TR2 != 0 && fell(o1, p1, 0x01) {
                self.count_timer2();
            }
            if t2con & EXEN2 != 0 && fell(o1, p1, 0x02) {
                self.timer2_ex();
            }
        }
        self.last_pins[1] = p1;
        self.last_pins[3] = p3;
    }

    /// True if timer n may count (TRn set, and INTn high when GATE is set).
    fn timer_gate(&self, n: usize) -> bool {
        let tcon = self.sfr_get(TCON);
        let tmod = self.sfr_get(TMOD) >> (4 * n);
        let tr = tcon & if n == 0 { TR0 } else { TR1 } != 0;
        let gate = tmod & 0x08 != 0;
        let int_high = self.pins(3) & if n == 0 { 0x04 } else { 0x08 } != 0;
        tr && (!gate || int_high)
    }

    fn tick_timers(&mut self) {
        let tmod = self.sfr_get(TMOD);
        if tmod & 0x04 == 0 && self.timer_gate(0) {
            self.count_timer(0);
        }
        // In mode 3 timer 0's TH0 runs as an 8-bit timer controlled by TR1.
        if tmod & 0x03 == 3 && self.sfr_get(TCON) & TR1 != 0 {
            let th = self.sfr_get(TH0).wrapping_add(1);
            self.sfr_put(TH0, th);
            if th == 0 {
                let t = self.sfr_get(TCON) | TF1;
                self.sfr_put(TCON, t);
            }
        }
        if tmod & 0x40 == 0 && self.timer_gate(1) {
            self.count_timer(1);
        }
        if self.variant.is_8052() {
            let t2con = self.sfr_get(T2CON);
            if t2con & TR2 != 0 && t2con & CT2 == 0 {
                // As a baud-rate generator Timer 2 counts at clock/2, which is
                // six counts per machine cycle.
                let steps = if t2con & (RCLK | TCLK) != 0 { 6 } else { 1 };
                for _ in 0..steps {
                    self.count_timer2();
                }
            }
        }
    }

    /// One count of timer 0 or 1 in its current mode.
    fn count_timer(&mut self, n: usize) {
        let mode = (self.sfr_get(TMOD) >> (4 * n)) & 3;
        let (tl, th, tf) = if n == 0 {
            (TL0, TH0, TF0)
        } else {
            (TL1, TH1, TF1)
        };
        let overflow = match mode {
            0 => {
                // 13 bits: TL counts to 32, then TH.
                let l = (self.sfr_get(tl).wrapping_add(1)) & 0x1F;
                let hi_bits = self.sfr_get(tl) & 0xE0;
                self.sfr_put(tl, hi_bits | l);
                if l == 0 {
                    let h = self.sfr_get(th).wrapping_add(1);
                    self.sfr_put(th, h);
                    h == 0
                } else {
                    false
                }
            }
            1 => {
                let v = ((self.sfr_get(th) as u16) << 8 | self.sfr_get(tl) as u16).wrapping_add(1);
                self.sfr_put(th, (v >> 8) as u8);
                self.sfr_put(tl, v as u8);
                v == 0
            }
            2 => {
                let l = self.sfr_get(tl).wrapping_add(1);
                if l == 0 {
                    let reload = self.sfr_get(th);
                    self.sfr_put(tl, reload);
                    true
                } else {
                    self.sfr_put(tl, l);
                    false
                }
            }
            _ => {
                if n == 1 {
                    // Timer 1 in mode 3 stops.
                    return;
                }
                let l = self.sfr_get(tl).wrapping_add(1);
                self.sfr_put(tl, l);
                l == 0
            }
        };
        if overflow {
            // Timer 1 used by timer 0 in mode 3 still clocks the serial port
            // but does not set TF1.
            let t0_mode3 = self.sfr_get(TMOD) & 3 == 3;
            if !(n == 1 && t0_mode3) {
                let t = self.sfr_get(TCON) | tf;
                self.sfr_put(TCON, t);
            }
        }
    }

    fn count_timer2(&mut self) {
        let v = ((self.sfr_get(TH2) as u16) << 8 | self.sfr_get(TL2) as u16).wrapping_add(1);
        let t2con = self.sfr_get(T2CON);
        if v == 0 {
            let reload = (self.sfr_get(RCAP2H) as u16) << 8 | self.sfr_get(RCAP2L) as u16;
            let baud = t2con & (RCLK | TCLK) != 0;
            if baud || t2con & CPRL2 == 0 {
                self.sfr_put(TH2, (reload >> 8) as u8);
                self.sfr_put(TL2, reload as u8);
            } else {
                self.sfr_put(TH2, 0);
                self.sfr_put(TL2, 0);
            }
            // As a baud-rate generator Timer 2 does not set TF2. The serial
            // port's timing is worked out from RCAP2 directly.
            if !baud {
                self.sfr_put(T2CON, t2con | TF2);
            }
        } else {
            self.sfr_put(TH2, (v >> 8) as u8);
            self.sfr_put(TL2, v as u8);
        }
    }

    /// Falling edge on T2EX: capture or reload.
    fn timer2_ex(&mut self) {
        let t2con = self.sfr_get(T2CON);
        if t2con & (RCLK | TCLK) == 0 {
            if t2con & CPRL2 != 0 {
                let (h, l) = (self.sfr_get(TH2), self.sfr_get(TL2));
                self.sfr_put(RCAP2H, h);
                self.sfr_put(RCAP2L, l);
            } else {
                let (h, l) = (self.sfr_get(RCAP2H), self.sfr_get(RCAP2L));
                self.sfr_put(TH2, h);
                self.sfr_put(TL2, l);
            }
        }
        let t = self.sfr_get(T2CON) | EXF2;
        self.sfr_put(T2CON, t);
    }

    /// Machine cycles for one serial frame (send or receive).
    fn uart_frame_cycles(&self, tx: bool) -> f64 {
        let scon = self.sfr_get(SCON);
        let mode = scon >> 6;
        let smod = self.sfr_get(PCON) & 0x80 != 0;
        let bits = match mode {
            0 => 8.0,
            1 => 10.0,
            _ => 11.0,
        };
        let bit_cycles = match mode {
            0 => 1.0,
            2 => {
                if smod {
                    32.0 / 12.0
                } else {
                    64.0 / 12.0
                }
            }
            _ => {
                let t2con = if self.variant.is_8052() {
                    self.sfr_get(T2CON)
                } else {
                    0
                };
                let use_t2 = if tx {
                    t2con & TCLK != 0
                } else {
                    t2con & RCLK != 0
                };
                if use_t2 {
                    // Baud = osc / (32 * (65536 - RCAP2)).
                    let rcap = (self.sfr_get(RCAP2H) as u16) << 8 | self.sfr_get(RCAP2L) as u16;
                    32.0 * (65536.0 - rcap as f64) / 12.0
                } else {
                    // Timer 1 overflow rate, divided by 32 (or 16 with SMOD).
                    let per = self.t1_overflow_cycles();
                    per * if smod { 16.0 } else { 32.0 }
                }
            }
        };
        bits * bit_cycles
    }

    /// Machine cycles between timer 1 overflows (for the baud rate).
    fn t1_overflow_cycles(&self) -> f64 {
        let mode = (self.sfr_get(TMOD) >> 4) & 3;
        match mode {
            2 => (256 - self.sfr_get(TH1) as u32).max(1) as f64,
            1 => (65536 - ((self.sfr_get(TH1) as u32) << 8 | self.sfr_get(TL1) as u32)) as f64,
            0 => 8192.0,
            _ => 256.0,
        }
    }

    fn tick_uart(&mut self, n: f64) {
        if self.uart.tx_byte.is_some() {
            self.uart.tx_left -= n;
            if self.uart.tx_left <= 0.0 {
                if let Some(b) = self.uart.tx_byte.take() {
                    self.serial_out.push(b);
                }
                let s = self.sfr_get(SCON) | TI;
                self.sfr_put(SCON, s);
            }
        }
        let scon = self.sfr_get(SCON);
        if scon & REN == 0 {
            return;
        }
        if !self.uart.rx_busy {
            if !self.serial_in.is_empty() {
                self.uart.rx_busy = true;
                self.uart.rx_left = self.uart_frame_cycles(false);
            }
            return;
        }
        self.uart.rx_left -= n;
        if self.uart.rx_left <= 0.0 && scon & RI == 0 {
            if let Some(b) = self.serial_in.pop_front() {
                self.uart.rx_buf = b;
                // Modes 2 and 3: the 9th bit (RB8) is the stop bit; SM2 is honoured.
                let mut s = self.sfr_get(SCON);
                s |= 0x04;
                self.sfr_put(SCON, s | RI);
            }
            self.uart.rx_busy = false;
        }
    }

    fn tick_wdt(&mut self, n: u64) {
        if !self.wdt_on {
            return;
        }
        // In idle mode the watchdog stops when AUXR.WDIDLE is set.
        if self.idle && self.sfr_get(AUXR) & 0x10 != 0 {
            return;
        }
        self.wdt_count += n as u32;
        if self.wdt_count >= 16384 {
            self.wdt_resets += 1;
            self.reset();
        }
    }

    /// Starts the highest-priority pending interrupt, if any; returns the cycles used.
    fn check_interrupts(&mut self) -> Option<u64> {
        let ie = self.sfr_get(IE);
        if ie & 0x80 == 0 {
            return None;
        }
        let tcon = self.sfr_get(TCON);
        let scon = self.sfr_get(SCON);
        let t2con = if self.variant.is_8052() {
            self.sfr_get(T2CON)
        } else {
            0
        };
        // (pending, enable bit, vector) in polling order.
        let sources = [
            (tcon & IE0 != 0, 0x01, 0x0003u16),
            (tcon & TF0 != 0, 0x02, 0x000B),
            (tcon & IE1 != 0, 0x04, 0x0013),
            (tcon & TF1 != 0, 0x08, 0x001B),
            (scon & (RI | TI) != 0, 0x10, 0x0023),
            (t2con & (TF2 | EXF2) != 0, 0x20, 0x002B),
        ];
        let ip = self.sfr_get(IP);
        for level in [1u8, 0] {
            // A high-priority interrupt in service blocks everything; a low one blocks low.
            if self.in_service & 2 != 0 || (level == 0 && self.in_service & 1 != 0) {
                continue;
            }
            for (i, (pending, en, vector)) in sources.iter().enumerate() {
                if !*pending || ie & en == 0 {
                    continue;
                }
                let prio = (ip & en != 0) as u8;
                if prio != level {
                    continue;
                }
                // Clear the flags the hardware clears on entry.
                let mut tcon = self.sfr_get(TCON);
                match i {
                    0 if tcon & IT0 != 0 => tcon &= !IE0,
                    1 => tcon &= !TF0,
                    2 if tcon & IT1 != 0 => tcon &= !IE1,
                    3 => tcon &= !TF1,
                    _ => {}
                }
                self.sfr_put(TCON, tcon);
                self.idle = false;
                let pcon = self.sfr_get(PCON) & !1;
                self.sfr_put(PCON, pcon);
                let pc = self.pc;
                self.push(pc as u8);
                self.push((pc >> 8) as u8);
                self.pc = *vector;
                self.in_service |= 1 << level;
                return Some(2);
            }
        }
        None
    }

    /// RETI: ends the interrupt in service at the highest level.
    fn end_interrupt(&mut self) {
        if self.in_service & 2 != 0 {
            self.in_service &= !2;
        } else {
            self.in_service &= !1;
        }
        self.irq_hold = true;
    }

    /// Internal RAM byte (for tests and the debugger view).
    pub fn ram(&self, addr: u8) -> u8 {
        self.iram[addr as usize]
    }

    /// SFR byte (for tests and the debugger view).
    pub fn sfr(&self, addr: u8) -> u8 {
        self.sfr_get(addr)
    }

    pub fn fault(&self) -> Option<&str> {
        self.fault.as_deref()
    }
}
