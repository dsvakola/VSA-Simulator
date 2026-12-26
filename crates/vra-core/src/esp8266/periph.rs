//! ESP8266 peripherals: GPIO (with GPIO16 in the RTC block), the pin
//! multiplexer, UART0/1, the FRC1 and FRC2 timers, the SAR ADC (A0) and a
//! store for every other register.

use std::collections::{HashMap, VecDeque};

use crate::pins::PinBus;

pub use crate::esp32::PinOut;

pub const GPIO: u32 = 0x6000_0300;
pub const UART0: u32 = 0x6000_0000;
pub const UART1: u32 = 0x6000_0F00;
pub const FRC: u32 = 0x6000_0600;
pub const RTC: u32 = 0x6000_0700;
pub const IO_MUX: u32 = 0x6000_0800;

/// Interrupt numbers.
pub const INT_GPIO: u32 = 4;
pub const INT_UART: u32 = 5;
pub const INT_FRC1: u32 = 9;
pub const INT_FRC2: u32 = 10;

/// IO_MUX register offset of GPIO 0..15.
const MUX: [u32; 16] = [
    0x34, 0x18, 0x38, 0x14, 0x3C, 0x40, 0x1C, 0x20, 0x24, 0x28, 0x2C, 0x30, 0x04, 0x08, 0x0C, 0x10,
];

#[derive(Default)]
struct Uart {
    rx: VecDeque<u8>,
    int_raw: u32,
    int_ena: u32,
    conf1: u32,
}

pub struct Periph {
    regs: HashMap<u32, u32>,
    pub serial_out: Vec<u8>,
    uart: [Uart; 2],
    pub gpio_out: u32,
    pub gpio_enable: u32,
    /// Level of each pin driven from outside (bit 16 is GPIO16).
    pub ext_in: u32,
    /// Pins driven by the outside circuit (others read their pull).
    pub ext_drive: u32,
    /// Pins whose pull-up was on when the circuit gave those levels.
    pub pulled: u32,
    /// Voltage on A0 as a 10-bit reading (0..1023 for 0..1 V on the chip).
    pub adc: u16,
    gpio_status: u32,
    last_in: u32,
    frc1_count: f64,
    frc1_armed: bool,
    frc2_count: f64,
    /// Edge interrupts raised since the CPU last looked.
    pub edges: u32,
    /// Time since start, in 80 MHz ticks (the Wi-Fi block's microsecond clock).
    pub ticks: f64,
    /// analogWrite switches pins from a timer, so the time each output pin
    /// spends high is measured over a short window to find its duty.
    pwm: Pwm,
    /// Parts with exact pin timing (servo, ultrasonic, shift register).
    pub bus: PinBus,
}

#[derive(Default)]
struct Pwm {
    high: [f64; 16],
    edges: [u32; 16],
    total: f64,
    last: u32,
    duty: [Option<f64>; 16],
}

/// The window for measuring PWM duty: 2 ms in 80 MHz ticks.
const PWM_WINDOW: f64 = 160_000.0;

impl Periph {
    pub fn new() -> Self {
        Periph {
            regs: HashMap::new(),
            serial_out: Vec::new(),
            uart: Default::default(),
            gpio_out: 0,
            gpio_enable: 0,
            ext_in: 0,
            ext_drive: 0,
            pulled: 0,
            adc: 0,
            gpio_status: 0,
            last_in: 0,
            frc1_count: 0.0,
            frc1_armed: false,
            frc2_count: 0.0,
            edges: 0,
            ticks: 0.0,
            pwm: Pwm::default(),
            bus: PinBus::default(),
        }
    }

    pub fn reg(&self, addr: u32) -> u32 {
        self.regs.get(&addr).copied().unwrap_or(0)
    }

    /// True if typed characters are waiting to be read.
    pub fn uart_has_input(&self) -> bool {
        !self.uart[0].rx.is_empty()
    }

    pub fn uart_send(&mut self, bytes: &[u8]) {
        self.uart[0].rx.extend(bytes);
    }

    pub fn uart_out(&mut self, n: usize, b: u8) {
        if n == 0 {
            self.serial_out.push(b);
        }
    }

    /// What pin `g` (0..16) drives.
    fn measure_pwm(&mut self, ticks: f64) {
        let p = &mut self.pwm;
        let out = self.gpio_out & self.gpio_enable;
        if out != 0 || p.last != 0 {
            let changed = out ^ p.last;
            for g in 0..16 {
                if out & (1 << g) != 0 {
                    p.high[g] += ticks;
                }
                if changed & (1 << g) != 0 {
                    p.edges[g] += 1;
                }
            }
            p.last = out;
        }
        p.total += ticks;
        if p.total >= PWM_WINDOW {
            for g in 0..16 {
                // A pin that switched at least twice in 2 ms is PWM.
                p.duty[g] = (p.edges[g] >= 2).then(|| (p.high[g] / p.total).clamp(0.0, 1.0));
            }
            p.high = [0.0; 16];
            p.edges = [0; 16];
            p.total = 0.0;
        }
    }

    pub fn pin_out(&self, g: usize) -> PinOut {
        if g == 16 {
            if self.reg(RTC + 0x74) & 1 != 0 {
                return PinOut::Digital(self.reg(RTC + 0x68) & 1 != 0);
            }
            // GPIO16 has a pull-down only (bit 3 of its pad register).
            let pull = if self.reg(RTC + 0x90) & (1 << 3) != 0 {
                -1
            } else {
                0
            };
            return PinOut::Input { pull };
        }
        if g > 15 {
            return PinOut::Input { pull: 0 };
        }
        let mux = self.reg(IO_MUX + MUX[g]);
        // Function select: bits 4-5 and 8. GPIO is function 3 for most pins,
        // 0 for GPIO 0, 2, 4 and 5.
        let func = ((mux >> 4) & 3) | ((mux >> 6) & 4);
        let gpio_func = if matches!(g, 0 | 2 | 4 | 5) { 0 } else { 3 };
        if self.gpio_enable & (1 << g) != 0 && (func == gpio_func || matches!(g, 1 | 3)) {
            if let Some(d) = self.pwm.duty[g] {
                return PinOut::Pwm(d);
            }
            return PinOut::Digital(self.gpio_out & (1 << g) != 0);
        }
        let pull = if mux & (1 << 7) != 0 { 1 } else { 0 };
        PinOut::Input { pull }
    }

    /// The levels of all pins have been set from the circuit as it is now.
    pub fn levels_set(&mut self) {
        self.pulled = self.pull_ups(!0);
    }

    /// Those of the pins that are inputs with the pull-up on.
    fn pull_ups(&self, of: u32) -> u32 {
        (0..17)
            .filter(|g| of >> g & 1 != 0)
            .filter(|&g| matches!(self.pin_out(g), PinOut::Input { pull: 1 }))
            .fold(0, |v, g| v | 1 << g)
    }

    /// Levels the program reads from GPIO_IN (and GPIO16).
    pub fn gpio_in(&self) -> u32 {
        // A pull-up that was just switched on lifts its pin at once, before
        // the circuit is looked at again: a button that nobody presses must
        // not look pressed when the program starts.
        let low = self.ext_drive & !self.ext_in & !self.pulled;
        let lifted = if low != 0 { self.pull_ups(low) } else { 0 };
        let ext = self.bus.apply(
            self.ticks / 80.0,
            u128::from((self.ext_in | lifted) & self.ext_drive),
        ) as u32;
        let mut v = (ext & !self.gpio_enable) | (self.gpio_out & self.gpio_enable & 0xFFFF);
        // Open-drain outputs (I2C) read the line: a part may pull it low.
        let shared = self.gpio_enable & self.bus.driven() as u32 & 0xFFFF;
        if shared != 0 {
            let lines = self.bus.apply(self.ticks / 80.0, 0) as u32;
            for g in 0..16 {
                let bit = 1u32 << g;
                if shared & bit != 0 && self.reg(GPIO + 0x28 + 4 * g) & 4 != 0 {
                    v = (v & !bit) | (self.gpio_out & lines & bit);
                }
            }
        }
        let parts = self.bus.driven() as u32;
        for g in 0..17 {
            let driven = if g == 16 {
                self.reg(RTC + 0x74) & 1 != 0
            } else {
                self.gpio_enable & (1 << g) != 0
            };
            if !driven && (self.ext_drive | parts) & (1 << g) == 0 {
                if let PinOut::Input { pull: 1 } = self.pin_out(g) {
                    v |= 1 << g;
                }
            }
        }
        if self.reg(RTC + 0x74) & 1 != 0 && self.reg(RTC + 0x68) & 1 != 0 {
            v |= 1 << 16;
        }
        v
    }

    pub fn read(&mut self, addr: u32) -> u32 {
        match addr {
            a if (UART0..UART0 + 0x80).contains(&a) => self.uart_read(0, a - UART0),
            a if (UART1..UART1 + 0x80).contains(&a) => self.uart_read(1, a - UART1),
            a if a == GPIO => self.gpio_out,
            a if a == GPIO + 0x0C => self.gpio_enable,
            a if a == GPIO + 0x18 => self.gpio_in() & 0xFFFF,
            a if a == GPIO + 0x1C => self.gpio_status,
            // RTC clock calibration: done; crystal cycles over N slow-clock
            // cycles (26 MHz crystal, 150 kHz RTC clock).
            a if a == GPIO + 0x70 => (1 << 31) | ((self.reg(GPIO + 0x6C) & 0x3FF) * 173),
            a if a == RTC + 0x8C => (self.gpio_in() >> 16) & 1,
            // RTC state: the chip is awake.
            a if a == RTC + 0x28 => self.reg(addr) | 3,
            a if a == FRC + 0x04 => self.frc1_count as u32,
            a if a == FRC + 0x24 => self.frc2_count as u32,
            // SPI flash controller: commands finish at once.
            0x6000_0200 | 0x6000_0100 => 0,
            // SAR ADC: conversion finished, result in the read buffer.
            0x6000_0D50 => self.reg(addr) & !(7 << 24),
            a if (0x6000_0D80..0x6000_0DA0).contains(&a) => {
                // Eight samples of the inverted 11-bit reading; the SDK adds
                // them and scales the sum so that 1893 reads as 1023.
                let raw = (u32::from(self.adc.min(1023)) * 18_935 + 5_115) / 10_230;
                (!raw) & 0x7FF
            }
            _ => self.reg(addr),
        }
    }

    pub fn write(&mut self, addr: u32, v: u32) {
        self.write_inner(addr, v);
        if (GPIO..GPIO + 0x18).contains(&addr) || addr == RTC + 0x68 || addr == RTC + 0x74 {
            self.report_outputs();
        }
    }

    /// Tells the pin bus which pins are driven high now.
    fn report_outputs(&mut self) {
        if !self.bus.active() {
            return;
        }
        let mut high = u64::from(self.gpio_out & self.gpio_enable & 0xFFFF);
        let mut low = u64::from(!self.gpio_out & self.gpio_enable & 0xFFFF);
        if self.reg(RTC + 0x74) & 1 != 0 {
            if self.reg(RTC + 0x68) & 1 != 0 {
                high |= 1 << 16;
            } else {
                low |= 1 << 16;
            }
        }
        self.bus.drive(self.ticks / 80.0, high.into(), low.into());
    }

    fn write_inner(&mut self, addr: u32, v: u32) {
        match addr {
            a if (UART0..UART0 + 0x80).contains(&a) => self.uart_write(0, a - UART0, v),
            a if (UART1..UART1 + 0x80).contains(&a) => self.uart_write(1, a - UART1, v),
            a if a == GPIO => self.gpio_out = v & 0xFFFF,
            a if a == GPIO + 0x04 => self.gpio_out |= v & 0xFFFF,
            a if a == GPIO + 0x08 => self.gpio_out &= !v,
            a if a == GPIO + 0x0C => self.gpio_enable = v & 0xFFFF,
            a if a == GPIO + 0x10 => self.gpio_enable |= v & 0xFFFF,
            a if a == GPIO + 0x14 => self.gpio_enable &= !v,
            a if a == GPIO + 0x1C => self.gpio_status = v & 0xFFFF,
            a if a == GPIO + 0x20 => self.gpio_status |= v & 0xFFFF,
            a if a == GPIO + 0x24 => self.gpio_status &= !v,
            a if a == FRC => {
                self.regs.insert(a, v & 0x7F_FFFF);
                self.frc1_count = f64::from(v & 0x7F_FFFF);
                self.frc1_armed = true;
            }
            a if a == FRC + 0x24 => self.frc2_count = f64::from(v),
            a if a == FRC + 0x0C || a == FRC + 0x2C => {}
            0x6000_0200 => {
                // Flash commands: read ID (bit 28) and read status (bit 27).
                if v & (1 << 28) != 0 {
                    self.regs.insert(0x6000_0240, 0x0016_40EF);
                }
                if v & (1 << 27) != 0 {
                    self.regs.insert(0x6000_0210, 0);
                }
            }
            _ => {
                self.regs.insert(addr, v);
            }
        }
    }

    // ---- UART ----

    fn uart_raw(&self, n: usize) -> u32 {
        let u = &self.uart[n];
        let mut raw = u.int_raw | (1 << 1); // TX FIFO empty
        if !u.rx.is_empty() {
            raw |= 1 << 8; // RX timeout: data waiting
            if u.rx.len() as u32 >= (u.conf1 & 0x7F).max(1) {
                raw |= 1;
            }
        }
        raw
    }

    fn uart_read(&mut self, n: usize, off: u32) -> u32 {
        match off {
            0x00 => u32::from(self.uart[n].rx.pop_front().unwrap_or(0)),
            0x04 => self.uart_raw(n),
            0x08 => self.uart_raw(n) & self.uart[n].int_ena,
            0x0C => self.uart[n].int_ena,
            // STATUS: bytes waiting in RX; TX FIFO always empty.
            0x1C => self.uart[n].rx.len().min(127) as u32,
            0x24 => self.uart[n].conf1,
            _ => self.reg(if n == 0 { UART0 } else { UART1 } + off),
        }
    }

    fn uart_write(&mut self, n: usize, off: u32, v: u32) {
        match off {
            0x00 => self.uart_out(n, v as u8),
            0x0C => self.uart[n].int_ena = v,
            0x10 => self.uart[n].int_raw &= !v,
            0x24 => self.uart[n].conf1 = v,
            _ => {
                self.regs
                    .insert(if n == 0 { UART0 } else { UART1 } + off, v);
            }
        }
    }

    // ---- time and interrupts ----

    fn frc_div(ctrl: u32) -> f64 {
        match (ctrl >> 2) & 3 {
            1 => 16.0,
            2 | 3 => 256.0,
            _ => 1.0,
        }
    }

    /// Advances the timers by `dt` CPU cycles at `cpu_hz`.
    pub fn advance(&mut self, dt: u32, cpu_hz: u64) {
        let ticks80 = f64::from(dt) * 80_000_000.0 / cpu_hz as f64;
        self.ticks += ticks80;
        self.measure_pwm(ticks80);
        // FRC1: 23-bit down counter.
        let c1 = self.reg(FRC + 0x08);
        if c1 & (1 << 7) != 0 {
            let step = ticks80 / Self::frc_div(c1);
            self.frc1_count -= step;
            if self.frc1_count <= 0.0 && self.frc1_armed {
                // DPORT bit 0 sends the timer to the NMI instead.
                let nmi = self.reg(0x3FF0_0000) & 1 != 0;
                self.edges |= 1 << if nmi { 14 } else { INT_FRC1 };
                let load = f64::from(self.reg(FRC).max(1));
                if c1 & (1 << 6) != 0 {
                    while self.frc1_count <= 0.0 {
                        self.frc1_count += load;
                    }
                } else {
                    // One shot: the counter wraps and runs on quietly.
                    self.frc1_count += 0x80_0000 as f64;
                    self.frc1_armed = false;
                }
            }
        }
        // FRC2: 32-bit up counter with an alarm.
        let c2 = self.reg(FRC + 0x28);
        if c2 & (1 << 7) != 0 {
            let old = self.frc2_count as u32;
            self.frc2_count += ticks80 / Self::frc_div(c2);
            if self.frc2_count >= 4_294_967_296.0 {
                self.frc2_count -= 4_294_967_296.0;
            }
            let new = self.frc2_count as u32;
            let alarm = self.reg(FRC + 0x30);
            if alarm.wrapping_sub(old) <= new.wrapping_sub(old) && new != old {
                self.edges |= 1 << INT_FRC2;
            }
        }
        // GPIO interrupts on pin changes.
        let now = self.gpio_in() & 0xFFFF;
        let changed = now ^ self.last_in;
        if changed != 0 {
            for g in 0..16 {
                if changed & (1 << g) == 0 {
                    continue;
                }
                let kind = (self.reg(GPIO + 0x28 + 4 * g) >> 7) & 7;
                let rise = now & (1 << g) != 0;
                let fire = match kind {
                    1 => rise,
                    2 => !rise,
                    3 => true,
                    _ => false,
                };
                if fire {
                    self.gpio_status |= 1 << g;
                }
            }
            self.last_in = now;
        }
    }

    /// Cycles until the next timer event (so waiting cores can skip ahead).
    pub fn cycles_to_event(&self, cpu_hz: u64) -> u32 {
        let per80 = cpu_hz as f64 / 80_000_000.0;
        let mut best = f64::from(u32::MAX);
        let c1 = self.reg(FRC + 0x08);
        if c1 & (1 << 7) != 0 {
            best = best.min(self.frc1_count.max(0.0) * Self::frc_div(c1) * per80 + 1.0);
        }
        let c2 = self.reg(FRC + 0x28);
        if c2 & (1 << 7) != 0 {
            let d = self.reg(FRC + 0x30).wrapping_sub(self.frc2_count as u32);
            best = best.min(f64::from(d) * Self::frc_div(c2) * per80 + 1.0);
        }
        best.min(f64::from(u32::MAX)) as u32
    }

    /// Level interrupt lines.
    pub fn lines(&self) -> u32 {
        let mut l = 0;
        for n in 0..2 {
            if self.uart_raw(n) & self.uart[n].int_ena != 0 {
                l |= 1 << INT_UART;
            }
        }
        if self.gpio_status != 0 {
            l |= 1 << INT_GPIO;
        }
        l
    }
}

impl Default for Periph {
    fn default() -> Self {
        Self::new()
    }
}
