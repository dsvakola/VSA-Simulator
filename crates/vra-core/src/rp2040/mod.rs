//! Raspberry Pi Pico (RP2040) emulator, enough to run MicroPython.
//!
//! The processor core is in `cpu.rs`. This file is the rest of the chip:
//! memory, a small boot ROM whose routines are carried out directly, and the
//! peripherals MicroPython uses (timer, GPIO, UART, ADC, PWM, flash).

pub mod cpu;

use crate::pins::PinBus;
use std::collections::{HashMap, VecDeque};

use cpu::{Bus, Cpu};

/// System clock of the emulated chip.
pub const SYS_HZ: u64 = 125_000_000;
const CYCLES_PER_US: u64 = SYS_HZ / 1_000_000;

const ROM_SIZE: usize = 16 * 1024;
const FLASH_SIZE: usize = 2 * 1024 * 1024;
const SRAM_SIZE: usize = 264 * 1024;
const XIP_SRAM_BASE: u32 = 0x1500_0000;

/// Number of GPIO pins.
pub const PINS: usize = 30;

// Interrupt numbers.
const IRQ_TIMER0: u32 = 0;
const IRQ_IO_BANK0: u32 = 13;
const IRQ_UART0: u32 = 20;

/// What a GPIO pin drives into the circuit.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum PinOut {
    /// Not driven. `pull` is +1 for pull-up, -1 for pull-down, 0 for none.
    Input {
        pull: i8,
    },
    Digital(bool),
    /// PWM, with the fraction of time it is high.
    Pwm(f64),
}

// ---------- Boot ROM ----------

/// Address of the ROM table lookup routine.
const ROM_LOOKUP: u32 = 0x100;
/// ROM routines live here, 4 bytes apart.
const ROM_FUNCS: u32 = 0x200;

const fn code(a: u8, b: u8) -> u16 {
    a as u16 | (b as u16) << 8
}

/// Routines the boot ROM offers, by their two-letter code.
const ROM_TABLE: [u16; 18] = [
    code(b'P', b'3'),
    code(b'R', b'3'),
    code(b'L', b'3'),
    code(b'T', b'3'),
    code(b'M', b'S'),
    code(b'S', b'4'),
    code(b'M', b'C'),
    code(b'C', b'4'),
    code(b'I', b'F'),
    code(b'E', b'X'),
    code(b'R', b'E'),
    code(b'R', b'P'),
    code(b'F', b'C'),
    code(b'C', b'X'),
    code(b'U', b'B'),
    code(b'W', b'V'),
    code(b'D', b'T'),
    code(b'D', b'E'),
];

fn make_rom() -> Vec<u8> {
    let mut rom = vec![0u8; ROM_SIZE];
    rom[0..4].copy_from_slice(&0x2004_2000u32.to_le_bytes());
    rom[4..8].copy_from_slice(&(ROM_FUNCS + 1).to_le_bytes());
    // Magic, version 3 (B2 silicon).
    rom[0x10..0x14].copy_from_slice(&[b'M', b'u', 1, 3]);
    // Function table, data table, lookup routine (16-bit pointers).
    let ftab = 0x40u16;
    let dtab = 0xC0u16;
    rom[0x14..0x16].copy_from_slice(&ftab.to_le_bytes());
    rom[0x16..0x18].copy_from_slice(&dtab.to_le_bytes());
    rom[0x18..0x1A].copy_from_slice(&((ROM_LOOKUP + 1) as u16).to_le_bytes());
    for (i, c) in ROM_TABLE.iter().enumerate() {
        let at = ftab as usize + 4 * i;
        rom[at..at + 2].copy_from_slice(&c.to_le_bytes());
        let addr = (ROM_FUNCS + 4 * i as u32 + 1) as u16;
        rom[at + 2..at + 4].copy_from_slice(&addr.to_le_bytes());
    }
    // Copyright string for data code 'CR'.
    let cr = b"(C) 2026 VSA Simulator\0";
    rom[0x300..0x300 + cr.len()].copy_from_slice(cr);
    let dat = dtab as usize;
    rom[dat..dat + 2].copy_from_slice(&code(b'C', b'R').to_le_bytes());
    rom[dat + 2..dat + 4].copy_from_slice(&0x300u16.to_le_bytes());
    // Every routine address holds "BX LR" in case it is read as code.
    for i in 0..ROM_TABLE.len() {
        let at = ROM_FUNCS as usize + 4 * i;
        rom[at..at + 2].copy_from_slice(&0x4770u16.to_le_bytes());
    }
    rom[ROM_LOOKUP as usize..ROM_LOOKUP as usize + 2].copy_from_slice(&0x4770u16.to_le_bytes());
    rom
}

// ---------- Peripherals ----------

#[derive(Default)]
struct Timer {
    alarm: [u32; 4],
    armed: u32,
    intr: u32,
    inte: u32,
    intf: u32,
    latched_hi: u32,
}

#[derive(Default)]
struct Uart {
    rx: VecDeque<u8>,
    imsc: u32,
    cr: u32,
    lcr_h: u32,
    ibrd: u32,
    fbrd: u32,
}

/// One DW_apb_i2c controller in master mode. Transfers finish at once.
#[derive(Default)]
struct I2cHw {
    enable: bool,
    tar: u32,
    rx: VecDeque<u8>,
    raw: u32,
    abrt: u32,
    /// A transfer is open (START sent), and in which direction.
    open: bool,
    reading: bool,
    /// After an abort, writes are thrown away until CLR_TX_ABRT is read.
    flushing: bool,
}

const I2C_TX_ABRT: u32 = 1 << 6;
const I2C_STOP_DET: u32 = 1 << 9;
const I2C_START_DET: u32 = 1 << 10;

#[derive(Default, Clone, Copy)]
struct PwmSlice {
    csr: u32,
    div: u32,
    ctr: u32,
    cc: u32,
    top: u32,
}

pub struct Rp2040 {
    rom: Vec<u8>,
    pub flash: Vec<u8>,
    sram: Vec<u8>,
    xip_sram: Vec<u8>,
    /// Plain registers that only need to remember what was written.
    regs: HashMap<u32, u32>,
    /// Time in processor cycles (shared with the core).
    pub cycles: u64,
    resets: u32,
    timer: Timer,
    uart0: Uart,
    /// Bytes waiting to be received by UART0, and when the next may arrive.
    uart_in: VecDeque<u8>,
    uart_next_rx: u64,
    /// Bytes sent by the program on UART0.
    pub uart_out: Vec<u8>,
    gpio_ctrl: [u32; PINS],
    pads: [u32; PINS],
    sio_out: u32,
    sio_oe: u32,
    /// Levels driven into the pins by the circuit.
    pub ext_in: u32,
    /// Pins whose pull-up was on when the circuit gave those levels.
    pulled: u32,
    last_in: u32,
    /// Pin settings changed since the last edge check.
    gpio_dirty: bool,
    last_ext: u32,
    io_intr: [u32; 4],
    io_inte: [u32; 4],
    io_intf: [u32; 4],
    spinlocks: u32,
    /// Hardware divider: dividend, divisor, quotient, remainder, dirty flag.
    div: [u32; 4],
    div_dirty: bool,
    adc_cs: u32,
    adc_result: u32,
    /// ADC readings 0..4095 for GP26..GP29.
    pub adc: [u16; 4],
    /// An ADC pin's pad changed (for example its pull-down was switched
    /// off) since the circuit was last solved: conversions wait (READY stays
    /// low) until the circuit sets `adc` again, so the first reading is right.
    pub adc_stale: bool,
    pwm: [PwmSlice; 8],
    pwm_en: u32,
    rtc_ctrl: u32,
    ssi_rx: VecDeque<u32>,
    rand: u32,
    /// The program asked the chip to reset into its USB loader, or similar.
    pub stopped: Option<String>,
    /// Parts with exact pin timing (servo, ultrasonic, shift register).
    pub bus: PinBus,
    i2c: [I2cHw; 2],
}

impl Rp2040 {
    pub fn new(flash_image: &[u8]) -> Self {
        let mut flash = vec![0xFFu8; FLASH_SIZE];
        let n = flash_image.len().min(FLASH_SIZE);
        flash[..n].copy_from_slice(&flash_image[..n]);
        Rp2040 {
            rom: make_rom(),
            flash,
            sram: vec![0; SRAM_SIZE],
            xip_sram: vec![0; 16 * 1024],
            regs: HashMap::new(),
            cycles: 0,
            resets: 0x01FF_FFFF,
            timer: Timer::default(),
            uart0: Uart::default(),
            uart_in: VecDeque::new(),
            uart_next_rx: 0,
            uart_out: Vec::new(),
            gpio_ctrl: [31; PINS],
            pads: [0x56; PINS],
            sio_out: 0,
            sio_oe: 0,
            ext_in: 0,
            pulled: 0,
            last_in: 0,
            gpio_dirty: true,
            last_ext: 0,
            io_intr: [0; 4],
            io_inte: [0; 4],
            io_intf: [0; 4],
            spinlocks: 0,
            div: [0, 0, 0, 0],
            div_dirty: false,
            adc_cs: 0,
            adc_result: 0,
            adc: [0; 4],
            adc_stale: false,
            pwm: [PwmSlice::default(); 8],
            pwm_en: 0,
            rtc_ctrl: 0,
            ssi_rx: VecDeque::new(),
            rand: 0x1234_5678,
            stopped: None,
            bus: PinBus::default(),
            i2c: Default::default(),
        }
    }

    /// The SDA and SCL pins of I2C controller `n` that reach an I2C part:
    /// GPIOs set to the I2C function, SDA at 4k + 2n and SCL at 4k + 2n + 1.
    fn i2c_pins(&self, n: usize) -> Option<(u8, u8)> {
        let func = |g: u8| {
            self.gpio_ctrl
                .get(usize::from(g))
                .is_some_and(|c| c & 0x1F == 3)
        };
        self.bus.i2c_lines().into_iter().find(|&(sda, scl)| {
            usize::from(sda % 4) == 2 * n
                && usize::from(scl % 4) == 2 * n + 1
                && func(sda)
                && func(scl)
        })
    }

    fn i2c_read(&mut self, n: usize, off: u32, peek: bool) -> u32 {
        let h = &mut self.i2c[n];
        let rx_tl = self
            .regs
            .get(&(0x4004_4038 + 0x4000 * n as u32))
            .copied()
            .unwrap_or(0);
        let raw = h.raw | 1 << 4 | u32::from(h.rx.len() as u32 > rx_tl) << 2;
        let clear = |h: &mut I2cHw, bits: u32| {
            if !peek {
                h.raw &= !bits;
            }
            0
        };
        match off {
            0x10 => {
                if peek {
                    0
                } else {
                    u32::from(h.rx.pop_front().unwrap_or(0))
                }
            }
            0x04 => h.tar,
            0x2C => {
                raw & self
                    .regs
                    .get(&(0x4004_4030 + 0x4000 * n as u32))
                    .copied()
                    .unwrap_or(0)
            }
            0x34 => raw,
            0x40 => {
                if !peek {
                    h.abrt = 0;
                    h.flushing = false;
                }
                clear(h, 0xFFF & !(1 << 4))
            }
            0x54 => {
                if !peek {
                    h.abrt = 0;
                    h.flushing = false;
                }
                clear(h, I2C_TX_ABRT)
            }
            0x44 => clear(h, 1),
            0x48 => clear(h, 2),
            0x4C => clear(h, 8),
            0x50 => clear(h, 0x20),
            0x58 => clear(h, 0x80),
            0x5C => clear(h, 0x100),
            0x60 => clear(h, I2C_STOP_DET),
            0x64 => clear(h, I2C_START_DET),
            0x68 => clear(h, 0x800),
            0x6C | 0x9C => u32::from(h.enable),
            // Transmit FIFO empty and not full; receive FIFO not empty.
            0x70 => 0x6 | u32::from(!h.rx.is_empty()) << 3,
            0x74 => 0,
            0x78 => h.rx.len() as u32,
            0x80 => h.abrt,
            0xF4 => 0x00FF_FF6E,
            0xF8 => 0x3230_312A,
            0xFC => 0x4457_0140,
            _ => self
                .regs
                .get(&(0x4004_4000 + 0x4000 * n as u32 + off))
                .copied()
                .unwrap_or(0),
        }
    }

    fn i2c_write(&mut self, n: usize, off: u32, v: u32) {
        match off {
            0x6C => {
                self.i2c[n].enable = v & 1 != 0;
                if !self.i2c[n].enable || v & 2 != 0 {
                    if self.i2c[n].open {
                        if let Some((sda, scl)) = self.i2c_pins(n) {
                            self.bus.i2c_stop(sda, scl);
                        }
                    }
                    let h = &mut self.i2c[n];
                    h.open = false;
                    h.rx.clear();
                }
            }
            0x04 => self.i2c[n].tar = v & 0xFFF,
            0x10 => self.i2c_command(n, v),
            _ => {
                self.regs.insert(0x4004_4000 + 0x4000 * n as u32 + off, v);
            }
        }
    }

    /// One entry written to IC_DATA_CMD: a byte to send, or a read.
    fn i2c_command(&mut self, n: usize, v: u32) {
        if !self.i2c[n].enable || self.i2c[n].flushing {
            return;
        }
        let pins = self.i2c_pins(n);
        let (read, stop, restart) = (v & 0x100 != 0, v & 0x200 != 0, v & 0x400 != 0);
        let addr = (self.i2c[n].tar & 0x7F) as u8;
        let mut abort = 0;
        if !self.i2c[n].open || restart || read != self.i2c[n].reading {
            let ack = pins.is_some_and(|(sda, scl)| self.bus.i2c_start(sda, scl, addr, read));
            let h = &mut self.i2c[n];
            h.open = true;
            h.reading = read;
            h.raw |= I2C_START_DET;
            if !ack {
                abort = 1; // 7-bit address not acknowledged
            }
        }
        if abort == 0 {
            if let Some((sda, scl)) = pins {
                if read {
                    let b = self.bus.i2c_read(sda, scl);
                    self.i2c[n].rx.push_back(b);
                } else if !self.bus.i2c_write(sda, scl, v as u8) {
                    abort = 1 << 3; // data not acknowledged
                }
            }
        }
        if abort != 0 || stop {
            if let Some((sda, scl)) = pins {
                self.bus.i2c_stop(sda, scl);
            }
            let h = &mut self.i2c[n];
            h.open = false;
            h.raw |= I2C_STOP_DET;
            if abort != 0 {
                h.abrt = abort;
                h.raw |= I2C_TX_ABRT;
                h.flushing = true;
            }
        }
    }

    fn time_us(&self) -> u64 {
        self.cycles / CYCLES_PER_US
    }

    /// Queues bytes for the program to read on its serial port.
    pub fn uart_send(&mut self, bytes: &[u8]) {
        self.uart_in.extend(bytes);
    }

    /// True while bytes are still waiting to be received.
    pub fn uart_busy(&self) -> bool {
        !self.uart_in.is_empty() || !self.uart0.rx.is_empty()
    }

    // ----- GPIO -----

    /// The levels of all pins have been set from the circuit as it is now.
    pub fn levels_set(&mut self) {
        self.pulled = (0..PINS)
            .filter(|&i| matches!(self.pin_out(i), PinOut::Input { pull: 1 }))
            .fold(0, |v, i| v | 1 << i);
    }

    fn gpio_in(&self) -> u32 {
        // A pull-up that was just switched on lifts its pin at once, before
        // the circuit is looked at again (parts that talk on a pin win).
        let settled = self.pulled | self.bus.driven() as u32;
        let ext = self.bus.apply(
            self.cycles as f64 / CYCLES_PER_US as f64,
            u128::from(self.ext_in),
        ) as u32;
        let mut v = 0;
        for i in 0..PINS {
            let bit = 1u32 << i;
            let level = match self.pin_out(i) {
                PinOut::Digital(h) => h,
                PinOut::Pwm(d) => d >= 0.5,
                PinOut::Input { pull } => ext & bit != 0 || (pull == 1 && settled & bit == 0),
            };
            // Input enable in the pad.
            if level && self.pads[i] & 0x40 != 0 {
                v |= bit;
            }
        }
        v
    }

    /// What pin `i` drives into the circuit.
    pub fn pin_out(&self, i: usize) -> PinOut {
        let ctrl = self.gpio_ctrl[i];
        let funcsel = ctrl & 0x1F;
        let pad = self.pads[i];
        let pull = if pad & 0x08 != 0 {
            1
        } else if pad & 0x04 != 0 {
            -1
        } else {
            0
        };
        let input = PinOut::Input { pull };
        // Output override (bits 9:8) and output-enable override (13:12).
        let oe_over = (ctrl >> 12) & 3;
        let out_over = (ctrl >> 8) & 3;
        let (mut level, mut oe) = match funcsel {
            5 => (self.sio_out >> i & 1 != 0, self.sio_oe >> i & 1 != 0),
            4 => {
                let s = &self.pwm[(i >> 1) & 7];
                if self.pwm_en >> ((i >> 1) & 7) & 1 == 0 && s.csr & 1 == 0 {
                    (false, true)
                } else {
                    let top = (s.top & 0xFFFF) as f64 + 1.0;
                    let cc = if i & 1 == 0 {
                        s.cc & 0xFFFF
                    } else {
                        s.cc >> 16
                    } as f64;
                    let mut duty = (cc / top).clamp(0.0, 1.0);
                    let inv = if i & 1 == 0 { s.csr & 4 } else { s.csr & 8 };
                    if inv != 0 {
                        duty = 1.0 - duty;
                    }
                    if oe_over == 0 && out_over == 0 {
                        return if duty <= 0.0 {
                            PinOut::Digital(false)
                        } else if duty >= 1.0 {
                            PinOut::Digital(true)
                        } else {
                            PinOut::Pwm(duty)
                        };
                    }
                    (duty >= 0.5, true)
                }
            }
            // UART TX pins idle high.
            2 if i.is_multiple_of(4) => (true, true),
            _ => (false, false),
        };
        match out_over {
            2 => level = false,
            3 => level = true,
            1 => level = !level,
            _ => {}
        }
        match oe_over {
            2 => oe = false,
            3 => oe = true,
            1 => oe = !oe,
            _ => {}
        }
        // Output disable in the pad.
        if pad & 0x80 != 0 {
            oe = false;
        }
        if oe {
            PinOut::Digital(level)
        } else {
            input
        }
    }

    /// Latches GPIO edges for pin interrupts.
    fn detect_edges(&mut self) {
        if !self.gpio_dirty && self.ext_in == self.last_ext {
            return;
        }
        self.gpio_dirty = false;
        self.last_ext = self.ext_in;
        let now = self.gpio_in();
        let old = self.last_in;
        if now == old {
            return;
        }
        self.last_in = now;
        for i in 0..PINS {
            let (was, is) = (old >> i & 1, now >> i & 1);
            if was == is {
                continue;
            }
            // Per pin 4 bits: level low, level high, edge low, edge high.
            let edge = if is == 1 { 8 } else { 4 };
            self.io_intr[i / 8] |= edge << (4 * (i % 8));
        }
    }

    fn io_ints(&self, k: usize) -> u32 {
        let now = self.last_in;
        let mut level = 0;
        for j in 0..8 {
            let i = k * 8 + j;
            if i >= PINS {
                break;
            }
            let b = now >> i & 1;
            level |= (if b == 1 { 2 } else { 1 }) << (4 * j);
        }
        ((self.io_intr[k] & 0xCCCC_CCCC) | level) & self.io_inte[k] | self.io_intf[k]
    }

    // ----- Interrupt lines -----

    /// Raised interrupt lines, by number.
    fn irq_lines(&self) -> u32 {
        let mut lines = 0;
        let t = (self.timer.intr & self.timer.inte) | self.timer.intf;
        lines |= (t & 0xF) << IRQ_TIMER0;
        let pins_on = self.io_inte.iter().chain(&self.io_intf).any(|&e| e != 0);
        if pins_on && (0..4).any(|k| self.io_ints(k) != 0) {
            lines |= 1 << IRQ_IO_BANK0;
        }
        if self.uart_mis() != 0 {
            lines |= 1 << IRQ_UART0;
        }
        lines
    }

    fn uart_ris(&self) -> u32 {
        if self.uart0.rx.is_empty() {
            0
        } else {
            0x50 // RX and receive timeout
        }
    }

    fn uart_mis(&self) -> u32 {
        self.uart_ris() & self.uart0.imsc
    }

    // ----- Time -----

    /// Moves the timer on and raises alarms that came due.
    fn tick(&mut self, cpu: &mut Cpu, spent: u64) {
        let before = self.cycles;
        self.cycles += spent;
        let now_lo = self.time_us() as u32;
        let then_lo = (before / CYCLES_PER_US) as u32;
        if now_lo != then_lo {
            for k in 0..4 {
                if self.timer.armed >> k & 1 == 0 {
                    continue;
                }
                let a = self.timer.alarm[k];
                // Fires when the low 32 bits pass the alarm value.
                if now_lo.wrapping_sub(a) < 0x8000_0000 && then_lo.wrapping_sub(a) >= 0x8000_0000
                    || now_lo == a
                {
                    self.timer.armed &= !(1 << k);
                    self.timer.intr |= 1 << k;
                }
            }
        }
        // Serial input about 25 us a byte (a real Pico W's REPL is on USB,
        // which is faster than its 115200 baud UART).
        if !self.uart_in.is_empty() && self.cycles >= self.uart_next_rx && self.uart0.rx.len() < 32
        {
            if let Some(b) = self.uart_in.pop_front() {
                self.uart0.rx.push_back(b);
            }
            self.uart_next_rx = self.cycles + 3_125;
        }
        cpu.tick_systick(spent);
        let lines = self.irq_lines();
        // Level-sensitive lines stay pending while raised.
        cpu.nvic_pending |= lines;
    }

    /// Cycles until the next timer alarm, for skipping ahead while asleep.
    fn next_event(&self, cpu: &Cpu) -> Option<u64> {
        let mut best: Option<u64> = None;
        let now_lo = self.time_us() as u32;
        for k in 0..4 {
            if self.timer.armed >> k & 1 == 0 || self.timer.inte >> k & 1 == 0 {
                continue;
            }
            let d = self.timer.alarm[k].wrapping_sub(now_lo) as u64;
            let cyc = (d + 1) * CYCLES_PER_US - self.cycles % CYCLES_PER_US;
            best = Some(best.map_or(cyc, |b| b.min(cyc)));
        }
        if let Some(s) = cpu.systick_due() {
            best = Some(best.map_or(s, |b| b.min(s)));
        }
        if !self.uart_in.is_empty() {
            let d = self.uart_next_rx.saturating_sub(self.cycles).max(1);
            best = Some(best.map_or(d, |b| b.min(d)));
        }
        best
    }

    // ----- Register access -----

    fn reg_read(&mut self, addr: u32, peek: bool) -> u32 {
        let base = addr & !0x3000;
        match base {
            0x4004_4000..=0x4004_40FF | 0x4004_8000..=0x4004_80FF => {
                let n = ((base - 0x4004_4000) / 0x4000) as usize;
                self.i2c_read(n, base & 0xFF, peek)
            }
            // SYSINFO
            0x4000_0000 => 0x2000_2927,
            0x4000_0004 => 0x2,
            // RESETS
            0x4000_C000 => self.resets,
            0x4000_C008 => !self.resets & 0x01FF_FFFF,
            // PSM done
            0x4001_000C => 0x0001_FFFF,
            // CLOCKS: SELECTED registers
            0x4000_8000..=0x4000_8077 if (base - 0x4000_8000) % 12 == 8 => {
                let idx = (base - 0x4000_8000) / 12;
                let ctrl = self.regs.get(&(base - 8)).copied().unwrap_or(0);
                match idx {
                    4 => 1 << (ctrl & 3),
                    5 => 1 << (ctrl & 1),
                    _ => 1,
                }
            }
            0x4000_8098 => 0x10, // FC0 status: done
            0x4000_809C => 125_000 << 5,
            // XOSC status: stable, enabled
            0x4002_4004 => 0x8000_1000,
            // ROSC status and random bit
            0x4006_0018 => 0x8000_1000,
            0x4006_001C => {
                self.rand ^= self.rand << 13;
                self.rand ^= self.rand >> 17;
                self.rand ^= self.rand << 5;
                self.rand & 1
            }
            // PLLs: locked
            0x4002_8000 | 0x4002_C000 => {
                0x8000_0000 | self.regs.get(&base).copied().unwrap_or(1) & 0x3F
            }
            // Voltage regulator: OK
            0x4006_4000 => 0x1000 | self.regs.get(&base).copied().unwrap_or(0xB1),
            // TBMAN: running on a real chip
            0x4006_C000 => 1,
            // WATCHDOG tick: running
            0x4005_802C => 0x400 | self.regs.get(&base).copied().unwrap_or(0) & 0x1FF,
            // RTC
            0x4005_C00C => self.rtc_ctrl | ((self.rtc_ctrl & 1) << 1),
            // TIMER
            0x4005_4008 => self.timer.latched_hi,
            0x4005_400C => {
                let t = self.time_us();
                if !peek {
                    self.timer.latched_hi = (t >> 32) as u32;
                }
                t as u32
            }
            0x4005_4010..=0x4005_401C => self.timer.alarm[((base - 0x4005_4010) / 4) as usize],
            0x4005_4020 => self.timer.armed,
            0x4005_4024 => (self.time_us() >> 32) as u32,
            0x4005_4028 => self.time_us() as u32,
            0x4005_4034 => self.timer.intr,
            0x4005_4038 => self.timer.inte,
            0x4005_403C => self.timer.intf,
            0x4005_4040 => (self.timer.intr & self.timer.inte) | self.timer.intf,
            // UART0
            0x4003_4000 => {
                if peek {
                    0
                } else {
                    self.uart0.rx.pop_front().map_or(0, |b| b as u32)
                }
            }
            0x4003_4018 => {
                // Flags: TX empty; RX empty unless data waits.
                let mut f = 0x80;
                if self.uart0.rx.is_empty() {
                    f |= 0x10;
                }
                if self.uart0.rx.len() >= 32 {
                    f |= 0x40;
                }
                f
            }
            0x4003_4024 => self.uart0.ibrd,
            0x4003_4028 => self.uart0.fbrd,
            0x4003_402C => self.uart0.lcr_h,
            0x4003_4030 => self.uart0.cr,
            0x4003_4038 => self.uart0.imsc,
            0x4003_403C => self.uart_ris(),
            0x4003_4040 => self.uart_mis(),
            0x4003_4FE0 => 0x11,
            0x4003_4FE4 => 0x10,
            0x4003_4FE8 => 0x34,
            0x4003_4FEC => 0x00,
            // IO_BANK0
            0x4001_4000..=0x4001_40EF => {
                let i = ((base - 0x4001_4000) / 8) as usize;
                if i >= PINS {
                    return 0;
                }
                if base & 4 != 0 {
                    self.gpio_ctrl[i]
                } else {
                    // STATUS: input level (bit 17) and output level (bit 9)
                    let inp = self.gpio_in() >> i & 1;
                    let out = matches!(self.pin_out(i), PinOut::Digital(true)) as u32;
                    inp << 17 | out << 9
                }
            }
            0x4001_40F0..=0x4001_40FC => self.io_intr[((base - 0x4001_40F0) / 4) as usize],
            0x4001_4100..=0x4001_410C => self.io_inte[((base - 0x4001_4100) / 4) as usize],
            0x4001_4110..=0x4001_411C => self.io_intf[((base - 0x4001_4110) / 4) as usize],
            0x4001_4120..=0x4001_412C => self.io_ints(((base - 0x4001_4120) / 4) as usize),
            // PADS_BANK0
            0x4001_C004..=0x4001_C07B => self.pads[((base - 0x4001_C004) / 4) as usize],
            // ADC
            0x4004_C000 => self.adc_cs | if self.adc_stale { 0 } else { 0x100 },
            0x4004_C004 => {
                let ch = ((self.adc_cs >> 12) & 7) as usize;
                match ch {
                    0..=3 => u32::from(self.adc[ch]),
                    _ => self.adc_result,
                }
            }
            0x4004_C008 => 0, // FIFO empty
            // PWM
            0x4005_0000..=0x4005_009F => {
                let s = &self.pwm[((base - 0x4005_0000) / 0x14) as usize];
                match (base - 0x4005_0000) % 0x14 {
                    0 => s.csr,
                    4 => s.div,
                    8 => s.ctr,
                    12 => s.cc,
                    _ => s.top,
                }
            }
            0x4005_00A0 => self.pwm_en,
            // XIP control status: flush done, FIFO empty
            0x1400_0008 => 0x3,
            // SSI: transmit FIFO empty and not full; receive FIFO has data
            0x1800_0028 => 0x6 | if self.ssi_rx.is_empty() { 0 } else { 0x8 },
            0x1800_0024 => self.ssi_rx.len() as u32,
            0x1800_0060 => {
                if peek {
                    0
                } else {
                    self.ssi_rx.pop_front().unwrap_or(0)
                }
            }
            // DMA: channels never busy
            0x5000_0000..=0x5000_0FFF => {
                if (base & 0x3F) == 0x0C || (base & 0x3F) == 0x1C {
                    self.regs.get(&base).copied().unwrap_or(0) & !(1 << 24)
                } else {
                    self.regs.get(&base).copied().unwrap_or(0)
                }
            }
            // PIO FIFO status: all empty
            0x5020_0004 | 0x5030_0004 => 0x0F00_0F00,
            _ => self.regs.get(&base).copied().unwrap_or(0),
        }
    }

    fn reg_write(&mut self, base: u32, v: u32) {
        self.reg_write_inner(base, v);
        if self.gpio_dirty {
            self.report_outputs();
        }
    }

    fn reg_write_inner(&mut self, base: u32, v: u32) {
        if (0x4001_4000..0x4001_40F0).contains(&base)
            || (0x4001_C000..0x4001_C080).contains(&base)
            || (0x4005_0000..0x4005_00A4).contains(&base)
        {
            self.gpio_dirty = true;
        }
        match base {
            0x4004_4000..=0x4004_40FF | 0x4004_8000..=0x4004_80FF => {
                let n = ((base - 0x4004_4000) / 0x4000) as usize;
                self.i2c_write(n, base & 0xFF, v);
            }
            0x4000_C000 => self.resets = v & 0x01FF_FFFF,
            0x4005_8000 => {
                // Watchdog: a forced reset stops the program.
                if v & (1 << 31) != 0 {
                    self.stopped = Some("The program reset the Pico.".into());
                }
                self.regs.insert(base, v);
            }
            0x4005_C00C => self.rtc_ctrl = v & 0x11,
            0x4005_4010..=0x4005_401C => {
                let k = ((base - 0x4005_4010) / 4) as usize;
                self.timer.alarm[k] = v;
                self.timer.armed |= 1 << k;
            }
            0x4005_4020 => self.timer.armed &= !v,
            0x4005_4034 => self.timer.intr &= !v,
            0x4005_4038 => self.timer.inte = v & 0xF,
            0x4005_403C => self.timer.intf = v & 0xF,
            0x4005_4000 | 0x4005_4004 => {
                // Writing the time is not supported; ignore.
            }
            0x4003_4000 => self.uart_out.push(v as u8),
            0x4003_4024 => self.uart0.ibrd = v,
            0x4003_4028 => self.uart0.fbrd = v,
            0x4003_402C => self.uart0.lcr_h = v,
            0x4003_4030 => self.uart0.cr = v,
            0x4003_4038 => self.uart0.imsc = v & 0x7FF,
            0x4003_4044 => {}
            0x4001_4000..=0x4001_40EF => {
                let i = ((base - 0x4001_4000) / 8) as usize;
                if i < PINS && base & 4 != 0 {
                    self.gpio_ctrl[i] = v;
                }
            }
            0x4001_40F0..=0x4001_40FC => self.io_intr[((base - 0x4001_40F0) / 4) as usize] &= !v,
            0x4001_4100..=0x4001_410C => self.io_inte[((base - 0x4001_4100) / 4) as usize] = v,
            0x4001_4110..=0x4001_411C => self.io_intf[((base - 0x4001_4110) / 4) as usize] = v,
            0x4001_C004..=0x4001_C07B => {
                let i = ((base - 0x4001_C004) / 4) as usize;
                // A pull switched on or off moves the pin's voltage.
                if i >= 26 && (self.pads[i] ^ v) & 0x0C != 0 {
                    self.adc_stale = true;
                }
                self.pads[i] = v & 0xFF;
            }
            0x4004_C000 => {
                self.adc_cs = v & !0x4;
                if v & 0x4 != 0 {
                    // START_ONCE: the conversion is ready at once.
                    let ch = ((v >> 12) & 7) as usize;
                    self.adc_result = match ch {
                        0..=3 => self.adc[ch] as u32,
                        // Temperature sensor at about 27 degrees C.
                        _ => 876,
                    };
                }
            }
            0x4005_0000..=0x4005_009F => {
                let s = &mut self.pwm[((base - 0x4005_0000) / 0x14) as usize];
                match (base - 0x4005_0000) % 0x14 {
                    0 => s.csr = v & 0xFF,
                    4 => s.div = v,
                    8 => s.ctr = v,
                    12 => s.cc = v,
                    _ => s.top = v & 0xFFFF,
                }
            }
            0x4005_00A0 => self.pwm_en = v & 0xFF,
            0x1800_0060 => {
                // SSI data: answer every byte sent to the flash with 0.
                self.ssi_rx.push_back(0);
            }
            _ => {
                self.regs.insert(base, v);
            }
        }
    }

    fn sio_read(&mut self, addr: u32) -> u32 {
        match addr & 0xFFF {
            0x000 => 0, // CPUID: core 0
            0x004 => self.gpio_in(),
            0x008 => 0x02, // QSPI pins: CS high
            0x010 => self.sio_out,
            0x020 => self.sio_oe,
            0x050 => 0x2, // FIFO: ready to write, nothing to read
            0x058 => 0,
            0x05C => self.spinlocks,
            0x060 | 0x068 => self.div[0],
            0x064 | 0x06C => self.div[1],
            0x070 => {
                self.div_dirty = false;
                self.div[2]
            }
            0x074 => self.div[3],
            0x078 => 1 | (self.div_dirty as u32) << 1, // always ready
            a @ 0x100..=0x17C => {
                let bit = 1 << ((a - 0x100) / 4);
                if self.spinlocks & bit != 0 {
                    0
                } else {
                    self.spinlocks |= bit;
                    bit
                }
            }
            a => self.regs.get(&(0xD000_0000 | a)).copied().unwrap_or(0),
        }
    }

    fn sio_write(&mut self, addr: u32, v: u32) {
        self.sio_write_inner(addr, v);
        if addr & 0xFFF < 0x030 {
            self.report_outputs();
        }
    }

    /// Tells the pin bus which pins are driven high now.
    fn report_outputs(&mut self) {
        if !self.bus.active() {
            return;
        }
        let (mut high, mut low) = (0u64, 0u64);
        for i in 0..PINS {
            match self.pin_out(i) {
                PinOut::Digital(true) => high |= 1 << i,
                PinOut::Digital(false) => low |= 1 << i,
                _ => {}
            }
        }
        let now = self.cycles as f64 / CYCLES_PER_US as f64;
        self.bus.drive(now, high.into(), low.into());
    }

    fn sio_write_inner(&mut self, addr: u32, v: u32) {
        let mask = (1u32 << PINS) - 1;
        if addr & 0xFFF < 0x030 {
            self.gpio_dirty = true;
        }
        match addr & 0xFFF {
            0x010 => self.sio_out = v & mask,
            0x014 => self.sio_out |= v & mask,
            0x018 => self.sio_out &= !v,
            0x01C => self.sio_out ^= v & mask,
            0x020 => self.sio_oe = v & mask,
            0x024 => self.sio_oe |= v & mask,
            0x028 => self.sio_oe &= !v,
            0x02C => self.sio_oe ^= v & mask,
            0x054 => {
                // Core 1 is not emulated: it never answers.
            }
            a @ (0x060 | 0x064 | 0x068 | 0x06C) => {
                if a & 4 == 0 {
                    self.div[0] = v;
                } else {
                    self.div[1] = v;
                }
                self.divide(a >= 0x068);
            }
            0x070 => {
                self.div[2] = v;
                self.div_dirty = true;
            }
            0x074 => {
                self.div[3] = v;
                self.div_dirty = true;
            }
            a @ 0x100..=0x17C => self.spinlocks &= !(1 << ((a - 0x100) / 4)),
            a => {
                self.regs.insert(0xD000_0000 | a, v);
            }
        }
    }

    /// Works out the hardware divider's result the way the chip does,
    /// including division by zero.
    fn divide(&mut self, signed: bool) {
        let (n, d) = (self.div[0], self.div[1]);
        let (q, r) = if signed {
            let (n, d) = (n as i32, d as i32);
            if d == 0 {
                (if n < 0 { 1 } else { -1i32 as u32 }, n as u32)
            } else {
                (n.wrapping_div(d) as u32, n.wrapping_rem(d) as u32)
            }
        } else {
            n.checked_div(d).map_or((u32::MAX, n), |q| (q, n % d))
        };
        self.div[2] = q;
        self.div[3] = r;
        self.div_dirty = true;
    }

    fn io_read32(&mut self, addr: u32) -> u32 {
        match addr >> 28 {
            0xD => self.sio_read(addr),
            _ => self.reg_read(addr, false),
        }
    }

    fn io_write32(&mut self, addr: u32, v: u32) {
        match addr >> 28 {
            0xD => self.sio_write(addr, v),
            _ => {
                let base = addr & !0x3000;
                let new = match (addr >> 12) & 3 {
                    0 => v,
                    alias => {
                        let old = self.reg_read(base, true);
                        match alias {
                            1 => old ^ v,
                            2 => old | v,
                            _ => old & !v,
                        }
                    }
                };
                // Write-1-to-clear registers take the bits written, not the result.
                if (addr >> 12) & 3 != 0 && is_w1c(base) {
                    let bits = if (addr >> 12) & 3 == 3 { 0 } else { v };
                    self.reg_write(base, bits);
                } else {
                    self.reg_write(base, new);
                }
            }
        }
    }
}

fn is_w1c(base: u32) -> bool {
    matches!(base, 0x4005_4034 | 0x4001_40F0..=0x4001_40FC)
}

/// The chip and its core together, for the bus to reach the core's registers.
pub struct Pico {
    pub cpu: Cpu,
    pub chip: Rp2040,
}

struct BusRef<'a> {
    chip: &'a mut Rp2040,
}

impl BusRef<'_> {
    fn mem(chip: &mut Rp2040, addr: u32) -> Option<(&mut [u8], usize)> {
        match addr >> 24 {
            0x00 => {
                let a = addr as usize;
                (a < ROM_SIZE).then_some((&mut chip.rom[..], a))
            }
            0x10..=0x13 => {
                let a = (addr & 0x00FF_FFFF) as usize;
                (a < FLASH_SIZE).then_some((&mut chip.flash[..], a))
            }
            0x15 => {
                let a = (addr - XIP_SRAM_BASE) as usize;
                (a < chip.xip_sram.len()).then_some((&mut chip.xip_sram[..], a))
            }
            0x20 | 0x21 => {
                let a = (addr & 0x00FF_FFFF) as usize;
                (a < SRAM_SIZE).then_some((&mut chip.sram[..], a))
            }
            _ => None,
        }
    }
}

impl Bus for BusRef<'_> {
    fn read32(&mut self, addr: u32) -> u32 {
        let addr = addr & !3;
        if let Some((m, a)) = Self::mem(self.chip, addr) {
            if a + 4 <= m.len() {
                return u32::from_le_bytes([m[a], m[a + 1], m[a + 2], m[a + 3]]);
            }
            return 0;
        }
        self.chip.io_read32(addr)
    }

    fn read16(&mut self, addr: u32) -> u16 {
        if let Some((m, a)) = Self::mem(self.chip, addr & !1) {
            if a + 2 <= m.len() {
                return u16::from_le_bytes([m[a], m[a + 1]]);
            }
            return 0;
        }
        let w = self.read32(addr & !3);
        (w >> ((addr & 2) * 8)) as u16
    }

    fn read8(&mut self, addr: u32) -> u8 {
        if let Some((m, a)) = Self::mem(self.chip, addr) {
            return m.get(a).copied().unwrap_or(0);
        }
        let w = self.read32(addr & !3);
        (w >> ((addr & 3) * 8)) as u8
    }

    fn write32(&mut self, addr: u32, v: u32) {
        let addr = addr & !3;
        match addr >> 24 {
            0x20 | 0x21 | 0x15 => {
                if let Some((m, a)) = Self::mem(self.chip, addr) {
                    if a + 4 <= m.len() {
                        m[a..a + 4].copy_from_slice(&v.to_le_bytes());
                    }
                }
            }
            0x00 | 0x10..=0x13 => {} // ROM and flash are read-only
            _ => {
                self.chip.io_write32(addr, v);
            }
        }
    }

    fn write16(&mut self, addr: u32, v: u16) {
        match addr >> 24 {
            0x20 | 0x21 | 0x15 => {
                if let Some((m, a)) = Self::mem(self.chip, addr & !1) {
                    if a + 2 <= m.len() {
                        m[a..a + 2].copy_from_slice(&v.to_le_bytes());
                    }
                }
            }
            0x00 | 0x10..=0x13 => {}
            // Narrow writes to registers repeat the value across the word.
            _ => self.write32(addr & !3, (v as u32) * 0x0001_0001),
        }
    }

    fn write8(&mut self, addr: u32, v: u8) {
        match addr >> 24 {
            0x20 | 0x21 | 0x15 => {
                if let Some((m, a)) = Self::mem(self.chip, addr) {
                    if let Some(b) = m.get_mut(a) {
                        *b = v;
                    }
                }
            }
            0x00 | 0x10..=0x13 => {}
            _ => self.write32(addr & !3, (v as u32) * 0x0101_0101),
        }
    }

    fn rom_call(&mut self, cpu: &mut Cpu, addr: u32) -> bool {
        if addr == ROM_LOOKUP {
            // r0 = table, r1 = code. Answer from our own tables.
            let code = cpu.r[1] as u16;
            let table = cpu.r[0];
            cpu.r[0] = if table == 0x40 {
                ROM_TABLE
                    .iter()
                    .position(|c| *c == code)
                    .map_or(0, |i| ROM_FUNCS + 4 * i as u32 + 1)
            } else if code == self::code(b'C', b'R') {
                0x300
            } else {
                0
            };
            return true;
        }
        if !(ROM_FUNCS..ROM_FUNCS + 4 * ROM_TABLE.len() as u32).contains(&addr) {
            return false;
        }
        let which = ROM_TABLE[((addr - ROM_FUNCS) / 4) as usize].to_le_bytes();
        let (r0, r1, r2) = (cpu.r[0], cpu.r[1], cpu.r[2]);
        match &which {
            b"P3" => cpu.r[0] = r0.count_ones(),
            b"R3" => cpu.r[0] = r0.reverse_bits(),
            b"L3" => cpu.r[0] = r0.leading_zeros(),
            b"T3" => cpu.r[0] = r0.trailing_zeros(),
            b"MS" | b"S4" => {
                for i in 0..r2 {
                    self.write8(r0.wrapping_add(i), r1 as u8);
                }
                cpu.r[0] = r0;
            }
            b"MC" | b"C4" => {
                for i in 0..r2 {
                    let b = self.read8(r1.wrapping_add(i));
                    self.write8(r0.wrapping_add(i), b);
                }
                cpu.r[0] = r0;
            }
            b"RE" => {
                // flash_range_erase(offset, count, block size, block command)
                let start = (r0 as usize).min(FLASH_SIZE);
                let end = (r0 as usize + r1 as usize).min(FLASH_SIZE);
                self.chip.flash[start..end].fill(0xFF);
            }
            b"RP" => {
                // flash_range_program(offset, data, count): bits can only be cleared.
                for i in 0..r2 {
                    let b = self.read8(r1.wrapping_add(i));
                    if let Some(f) = self.chip.flash.get_mut(r0 as usize + i as usize) {
                        *f &= b;
                    }
                }
            }
            b"UB" => {
                self.chip.stopped =
                    Some("The program restarted the Pico in its USB loader mode.".into());
            }
            _ => {} // flash connect, XIP on/off, cache flush, debug: nothing to do
        }
        true
    }
}

impl Pico {
    /// Starts the chip with a flash image (MicroPython firmware).
    pub fn new(flash_image: &[u8]) -> Self {
        let mut chip = Rp2040::new(flash_image);
        let mut cpu = Cpu::default();
        // Start as the boot ROM would after its second stage: from the
        // vector table that follows the 256-byte boot2 block.
        cpu.reset(&mut BusRef { chip: &mut chip }, 0x1000_0100);
        Pico { cpu, chip }
    }

    /// Runs for `cycles` processor cycles of chip time.
    pub fn run(&mut self, cycles: u64) {
        let end = self.chip.cycles + cycles;
        while self.chip.cycles < end {
            if self.cpu.fault.is_some() || self.chip.stopped.is_some() {
                self.chip.cycles = end;
                break;
            }
            // The circuit may have changed a pin since the last check.
            self.chip.detect_edges();
            self.cpu.nvic_pending |= self.chip.irq_lines();
            // Asleep with nothing to wake it: skip ahead to the next event.
            if self.cpu.sleeping
                && !self.cpu.event
                && self.cpu.nvic_pending & self.cpu.nvic_enabled == 0
            {
                let left = end - self.chip.cycles;
                let skip = self
                    .chip
                    .next_event(&self.cpu)
                    .unwrap_or(left)
                    .clamp(1, left);
                self.chip.tick(&mut self.cpu, skip);
                self.cpu.cycles = self.chip.cycles;
                self.chip.detect_edges();
                continue;
            }
            let mut batch = 0u64;
            {
                let mut bus = BusRef {
                    chip: &mut self.chip,
                };
                let cpu = &mut self.cpu;
                // A few instructions at a time, then bring the timer up to date.
                for _ in 0..64 {
                    batch += cpu.step(&mut bus);
                    if cpu.sleeping || cpu.fault.is_some() {
                        break;
                    }
                }
            }
            self.chip.tick(&mut self.cpu, batch);
            self.chip.detect_edges();
        }
    }

    /// Runs one instruction (for tests and debugging).
    pub fn step_one(&mut self) {
        let spent = self.cpu.step(&mut BusRef {
            chip: &mut self.chip,
        });
        self.chip.tick(&mut self.cpu, spent.max(1));
        self.chip.detect_edges();
    }

    /// Reads a word of memory as the program sees it.
    pub fn peek32(&mut self, addr: u32) -> u32 {
        BusRef {
            chip: &mut self.chip,
        }
        .read32(addr)
    }

    /// Milliseconds of chip time since start.
    pub fn millis(&self) -> f64 {
        self.chip.cycles as f64 / (SYS_HZ as f64 / 1000.0)
    }

    pub fn fault(&self) -> Option<String> {
        self.cpu.fault.clone().or_else(|| self.chip.stopped.clone())
    }
}

/// Reads a UF2 file (the format Thonny and the Pico use) into a flash image.
pub fn parse_uf2(data: &[u8]) -> Result<Vec<u8>, String> {
    let mut image = vec![0xFFu8; FLASH_SIZE];
    let mut used = 0usize;
    let mut blocks = 0;
    for b in data.chunks(512) {
        if b.len() < 512 {
            break;
        }
        let w = |i: usize| u32::from_le_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]]);
        if w(0) != 0x0A32_4655 || w(4) != 0x9E5D_5157 || w(508) != 0x0AB1_6F30 {
            return Err("This is not a UF2 file for the Pico.".into());
        }
        let addr = w(12);
        let size = w(16) as usize;
        if !(0x1000_0000..0x1000_0000 + FLASH_SIZE as u32).contains(&addr) || size > 476 {
            continue;
        }
        let off = (addr - 0x1000_0000) as usize;
        if off + size > FLASH_SIZE {
            continue;
        }
        image[off..off + size].copy_from_slice(&b[32..32 + size]);
        used = used.max(off + size);
        blocks += 1;
    }
    if blocks == 0 {
        return Err("This UF2 file has nothing for the Pico's flash.".into());
    }
    image.truncate(used);
    Ok(image)
}
