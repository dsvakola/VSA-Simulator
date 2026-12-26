//! ESP32 peripherals: interrupt matrix, GPIO and IO_MUX, UARTs, timer
//! groups, LEDC PWM, SAR ADC, RTC controller, eFuse and the random-number
//! generator. Registers without special behaviour simply keep their value.

use std::collections::{HashMap, VecDeque};

use crate::pins::PinBus;

/// What a pin does, seen from the circuit.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum PinOut {
    /// Not driven: -1 pull-down, 0 none, +1 pull-up.
    Input {
        pull: i8,
    },
    Digital(bool),
    /// PWM, as the fraction of time high.
    Pwm(f64),
}

/// IO_MUX register offset of each GPIO (0 where there is no pad).
pub const IOMUX: [u32; 40] = [
    0x44, 0x88, 0x40, 0x84, 0x48, 0x6C, 0x60, 0x64, 0x68, 0x54, 0x58, 0x5C, 0x34, 0x38, 0x30, 0x3C,
    0x4C, 0x50, 0x70, 0x74, 0x78, 0x7C, 0x80, 0x8C, 0x90, 0x24, 0x28, 0x2C, 0, 0, 0, 0, 0x1C, 0x20,
    0x14, 0x18, 0x04, 0x08, 0x0C, 0x10,
];

/// RTC IO pad register (in RTCIO) and its pull-up / pull-down bits, for
/// the GPIOs that are also RTC pins.
fn rtc_pad(gpio: usize) -> Option<(u32, u32, u32)> {
    // (register offset, pull-up bit, pull-down bit)
    Some(match gpio {
        4 => (0x94, 27, 28),  // TOUCH_PAD0
        0 => (0x98, 27, 28),  // TOUCH_PAD1
        2 => (0x9C, 27, 28),  // TOUCH_PAD2
        15 => (0xA0, 27, 28), // TOUCH_PAD3
        13 => (0xA4, 27, 28), // TOUCH_PAD4
        12 => (0xA8, 27, 28), // TOUCH_PAD5
        14 => (0xAC, 27, 28), // TOUCH_PAD6
        27 => (0xB0, 27, 28), // TOUCH_PAD7
        32 => (0x8C, 22, 21), // XTAL_32K_PAD x32p
        33 => (0x8C, 27, 26), // XTAL_32K_PAD x32n
        25 => (0x84, 27, 28), // PAD_DAC1
        26 => (0x88, 27, 28), // PAD_DAC2
        _ => return None,
    })
}

#[derive(Default, Clone, Copy)]
struct Timer {
    config: u32,
    value: u64,
    frac: f64,
    alarm: u64,
    load: u64,
    latched: u64,
}

impl Timer {
    fn enabled(&self) -> bool {
        self.config & (1 << 31) != 0
    }

    fn divider(&self) -> f64 {
        let d = (self.config >> 13) & 0xFFFF;
        f64::from(if d == 0 { 65536 } else { d.max(2) })
    }

    fn rate(&self) -> f64 {
        super::APB_HZ as f64 / self.divider()
    }

    /// Advances by `dt` CPU cycles; returns true when the alarm fires.
    fn advance(&mut self, dt: u32, cpu_hz: u64) -> bool {
        if !self.enabled() {
            return false;
        }
        self.frac += f64::from(dt) * self.rate() / cpu_hz as f64;
        let n = self.frac as u64;
        self.frac -= n as f64;
        let up = self.config & (1 << 30) != 0;
        let before = self.value;
        self.value = if up {
            self.value.wrapping_add(n)
        } else {
            self.value.wrapping_sub(n)
        };
        let alarm_en = self.config & (1 << 10) != 0;
        let hit = if up {
            before < self.alarm && self.value >= self.alarm || self.value >= self.alarm && n > 0
        } else {
            self.value <= self.alarm
        };
        if alarm_en && hit {
            self.config &= !(1 << 10);
            if self.config & (1 << 29) != 0 {
                self.value = self.load;
            }
            return true;
        }
        false
    }

    fn cycles_to_alarm(&self, cpu_hz: u64) -> u32 {
        if !self.enabled() || self.config & (1 << 10) == 0 || self.config & (1 << 30) == 0 {
            return u32::MAX;
        }
        let ticks = self.alarm.saturating_sub(self.value).max(1) as f64;
        (ticks * cpu_hz as f64 / self.rate()).min(f64::from(u32::MAX)) as u32
    }
}

#[derive(Default)]
struct TimerGroup {
    t: [Timer; 3],
    int_ena: u32,
    int_raw: u32,
    calicfg: u32,
    calicfg1: u32,
}

/// Offset of timer `i` (0, 1, or 2 for the LAC timer) in its group.
const T_BASE: [u32; 3] = [0x00, 0x24, 0x70];

/// Register of a timer as laid out for timers 0 and 1. The LAC timer has an
/// extra register (LACTRTC) after its configuration, so the rest move by 4.
/// Offsets that are not a timer register give u32::MAX.
fn t_reg(i: usize, rel: u32) -> u32 {
    let rel = if i == 2 && rel >= 8 {
        rel - 4
    } else if i == 2 && rel == 4 {
        u32::MAX
    } else {
        rel
    };
    if rel <= 0x20 {
        rel
    } else {
        u32::MAX
    }
}

#[derive(Default)]
struct Uart {
    rx: VecDeque<u8>,
    /// Read pointer in the 128-byte receive FIFO, which drivers use to count
    /// waiting bytes (ESP32 errata).
    rd_ptr: u32,
    int_raw: u32,
    int_ena: u32,
    conf1: u32,
}

/// One I2C controller in master mode: it runs its command list at once.
#[derive(Default)]
struct I2cHw {
    int_raw: u32,
    int_ena: u32,
    tx: VecDeque<u8>,
    rx: VecDeque<u8>,
    /// The next byte written is an address (after RSTART).
    addr_next: bool,
}

const I2C_BASES: [u32; 2] = [0x3FF5_3000, 0x3FF6_7000];
const I2C_END_DETECT: u32 = 1 << 3;
const I2C_TRANS_COMPLETE: u32 = 1 << 7;
const I2C_ACK_ERR: u32 = 1 << 10;

pub struct Periph {
    regs: HashMap<u32, u32>,
    pub cpu_mhz: u32,
    pub regi2c: HashMap<(u32, u32), u32>,
    /// Bytes sent by UART0 (the Serial Monitor).
    pub serial_out: Vec<u8>,
    uart: [Uart; 3],
    tg: [TimerGroup; 2],
    pub gpio_out: u64,
    pub gpio_enable: u64,
    /// Levels the circuit applies to the pins.
    pub ext_in: u64,
    /// Pins driven by the outside circuit (others read their pull).
    pub ext_drive: u64,
    /// Pins whose pull-up was on when the circuit gave those levels.
    pulled: u64,
    /// ADC1 readings (0..4095) for channels 0..7.
    pub adc1: [u16; 8],
    rtc_time: u64,
    rtc_frac: f64,
    rng: u32,
    /// Parts with exact pin timing (servo, ultrasonic, shift register).
    pub bus: PinBus,
    i2c: [I2cHw; 2],
    /// Time since start in microseconds (brought up to date every slice).
    pub now_us: f64,
}

impl Default for Periph {
    fn default() -> Self {
        Self::new()
    }
}

const DPORT: u32 = 0x3FF0_0000;
const UART_BASES: [u32; 3] = [0x3FF4_0000, 0x3FF5_0000, 0x3FF6_E000];
const GPIO: u32 = 0x3FF4_4000;
const RTC_CNTL: u32 = 0x3FF4_8000;
const RTCIO: u32 = 0x3FF4_8400;
const SENS: u32 = 0x3FF4_8800;
const IO_MUX: u32 = 0x3FF4_9000;
const LEDC: u32 = 0x3FF5_9000;
const EFUSE: u32 = 0x3FF5_A000;
const TIMG: [u32; 2] = [0x3FF5_F000, 0x3FF6_0000];

impl Periph {
    pub fn new() -> Self {
        let mut p = Periph {
            regs: HashMap::new(),
            cpu_mhz: 240,
            regi2c: HashMap::new(),
            serial_out: Vec::new(),
            uart: Default::default(),
            tg: Default::default(),
            gpio_out: 0,
            gpio_enable: 0,
            ext_in: 0,
            ext_drive: 0,
            pulled: 0,
            adc1: [0; 8],
            rtc_time: 0,
            rtc_frac: 0.0,
            rng: 0x1234_5678,
            bus: PinBus::default(),
            i2c: Default::default(),
            now_us: 0.0,
        };
        // As left by the second-stage bootloader.
        p.regs.insert(RTC_CNTL + 0xB0, 0x0028_0028); // XTAL 40 MHz
        p.regs.insert(RTC_CNTL + 0xB4, 0x4C4B_4C4B); // APB 80 MHz
        p.regs.insert(RTC_CNTL + 0x50, 3_495_253); // slow clock period
                                                   // Factory MAC address with its checksum.
        let mac = [0x24u8, 0x0A, 0xC4, 0x12, 0x34, 0x56];
        let crc = super::rom::crc8(&mac);
        p.regs.insert(
            EFUSE + 0x04,
            u32::from_be_bytes([mac[2], mac[3], mac[4], mac[5]]),
        );
        p.regs.insert(
            EFUSE + 0x08,
            u32::from(mac[1]) | (u32::from(mac[0]) << 8) | (u32::from(crc) << 16),
        );
        // Interrupt matrix: nothing routed.
        for s in 0..69 {
            p.regs.insert(DPORT + 0x104 + 4 * s, 16);
            p.regs.insert(DPORT + 0x218 + 4 * s, 16);
        }
        // Pads: input enabled.
        for off in IOMUX {
            if off != 0 {
                p.regs.insert(IO_MUX + off, 0x0A00);
            }
        }
        p
    }

    pub fn uart_out(&mut self, n: usize, b: u8) {
        if n == 0 {
            self.serial_out.push(b);
        }
    }

    pub fn uart_send(&mut self, n: usize, bytes: &[u8]) {
        self.uart[n].rx.extend(bytes);
    }

    pub fn pad_select_gpio(&mut self, gpio: u32) {
        if let Some(&off) = IOMUX.get(gpio as usize) {
            if off != 0 {
                let r = self.regs.entry(IO_MUX + off).or_insert(0);
                *r = (*r & !(7 << 12)) | (2 << 12);
            }
        }
        self.regs.insert(GPIO + 0x530 + 4 * gpio, 256);
    }

    pub fn pad_pullup(&mut self, gpio: u32) {
        if let Some(&off) = IOMUX.get(gpio as usize) {
            if off != 0 {
                let r = self.regs.entry(IO_MUX + off).or_insert(0);
                *r = (*r | (1 << 8)) & !(1 << 7);
            }
        }
    }

    pub fn pad_pulldown(&mut self, gpio: u32) {
        if let Some(&off) = IOMUX.get(gpio as usize) {
            if off != 0 {
                let r = self.regs.entry(IO_MUX + off).or_insert(0);
                *r = (*r | (1 << 7)) & !(1 << 8);
            }
        }
    }

    pub fn reg(&self, addr: u32) -> u32 {
        self.regs.get(&addr).copied().unwrap_or(0)
    }

    /// The levels of all pins have been set from the circuit as it is now.
    pub fn levels_set(&mut self) {
        self.pulled = self.pull_ups(!0);
    }

    /// Those of the pins that are inputs with the pull-up on.
    fn pull_ups(&self, of: u64) -> u64 {
        (0..40)
            .filter(|g| of >> g & 1 != 0)
            .filter(|&g| matches!(self.pin_out(g), PinOut::Input { pull: 1 }))
            .fold(0, |v, g| v | 1 << g)
    }

    fn gpio_in(&self) -> u64 {
        // A pull-up that was just switched on lifts its pin at once, before
        // the circuit is looked at again: a button that nobody presses must
        // not look pressed when the program starts.
        let low = self.ext_drive & !self.ext_in & !self.pulled & !self.gpio_enable;
        let lifted = if low != 0 { self.pull_ups(low) } else { 0 };
        let ext = (self.ext_in | lifted) & self.ext_drive & !self.gpio_enable;
        let ext = self.bus.apply(self.now_us, u128::from(ext)) as u64 & !self.gpio_enable;
        let mut v = ext | (self.gpio_out & self.gpio_enable);
        // Open-drain outputs (I2C) read the line: a part may pull it low.
        let shared = self.gpio_enable & self.bus.driven() as u64;
        if shared != 0 {
            let lines = self.bus.apply(self.now_us, 0) as u64;
            for g in 0..40 {
                let bit = 1u64 << g;
                if shared & bit != 0 && self.reg(GPIO + 0x88 + 4 * g as u32) & 4 != 0 {
                    v = (v & !bit) | (self.gpio_out & lines & bit);
                }
            }
        }
        for g in 0..40 {
            if (self.gpio_enable | self.ext_drive | self.bus.driven() as u64) & (1 << g) == 0 {
                // Unconnected pins read their pull.
                if let PinOut::Input { pull: 1 } = self.pin_out(g) {
                    v |= 1 << g;
                }
            }
        }
        v
    }

    /// SDA and SCL pins of I2C controller `n` that reach an I2C part (the
    /// GPIO matrix routes the controller's signals to them).
    fn i2c_pins(&self, n: usize) -> Option<(u8, u8)> {
        let (scl_sig, sda_sig) = if n == 0 { (29, 30) } else { (95, 96) };
        let sel = |g: u8| self.reg(GPIO + 0x530 + 4 * u32::from(g)) & 0x1FF;
        self.bus
            .i2c_lines()
            .into_iter()
            .find(|&(sda, scl)| sel(sda) == sda_sig && sel(scl) == scl_sig)
    }

    fn i2c_read(&mut self, n: usize, off: u32) -> u32 {
        let h = &mut self.i2c[n];
        match off {
            0x08 => (h.rx.len() as u32) << 8 | (h.tx.len() as u32) << 18,
            0x1C => u32::from(h.rx.pop_front().unwrap_or(0)),
            0x20 => h.int_raw,
            0x28 => h.int_ena,
            0x2C => h.int_raw & h.int_ena,
            _ => self.reg(I2C_BASES[n] + off),
        }
    }

    fn i2c_write(&mut self, n: usize, off: u32, v: u32) {
        let h = &mut self.i2c[n];
        match off {
            0x18 => {
                if v & (1 << 12) != 0 {
                    h.rx.clear();
                }
                if v & (1 << 13) != 0 {
                    h.tx.clear();
                }
                self.regs.insert(I2C_BASES[n] + off, v);
            }
            0x1C => {
                if h.tx.len() < 32 {
                    h.tx.push_back(v as u8);
                }
            }
            0x24 => h.int_raw &= !v,
            0x28 => h.int_ena = v,
            0x04 => {
                self.regs.insert(I2C_BASES[n] + off, v & !(1 << 5));
                if v & (1 << 5) != 0 {
                    self.i2c_run(n);
                }
            }
            _ => {
                self.regs.insert(I2C_BASES[n] + off, v);
            }
        }
    }

    /// Runs the command list (COMD0..COMD15) until STOP or END.
    fn i2c_run(&mut self, n: usize) {
        let pins = self.i2c_pins(n);
        let base = I2C_BASES[n];
        for k in 0..16 {
            let a = base + 0x58 + 4 * k;
            let c = self.reg(a);
            self.regs.insert(a, c | 1 << 31);
            let count = c & 0xFF;
            let (check, expect_nack) = (c & (1 << 8) != 0, c & (1 << 9) != 0);
            match (c >> 11) & 7 {
                0 => self.i2c[n].addr_next = true,
                1 => {
                    for _ in 0..count {
                        let b = self.i2c[n].tx.pop_front().unwrap_or(0xFF);
                        let ack = match pins {
                            Some((sda, scl)) if self.i2c[n].addr_next => {
                                self.bus.i2c_start(sda, scl, b >> 1, b & 1 != 0)
                            }
                            Some((sda, scl)) => self.bus.i2c_write(sda, scl, b),
                            None => false,
                        };
                        self.i2c[n].addr_next = false;
                        if check && ack == expect_nack {
                            if let Some((sda, scl)) = pins {
                                self.bus.i2c_stop(sda, scl);
                            }
                            self.i2c[n].int_raw |= I2C_ACK_ERR | I2C_TRANS_COMPLETE;
                            return;
                        }
                    }
                }
                2 => {
                    for _ in 0..count.max(1) {
                        let b = pins.map_or(0xFF, |(sda, scl)| self.bus.i2c_read(sda, scl));
                        self.i2c[n].rx.push_back(b);
                    }
                }
                3 => {
                    if let Some((sda, scl)) = pins {
                        self.bus.i2c_stop(sda, scl);
                    }
                    self.i2c[n].int_raw |= I2C_TRANS_COMPLETE;
                    return;
                }
                4 => {
                    self.i2c[n].int_raw |= I2C_END_DETECT;
                    return;
                }
                _ => {}
            }
        }
    }

    pub fn read(&mut self, _core: usize, addr: u32) -> u32 {
        match addr {
            a if I2C_BASES.iter().any(|&b| (b..b + 0x100).contains(&a)) => {
                let n = usize::from(a >= I2C_BASES[1]);
                self.i2c_read(n, a - I2C_BASES[n])
            }
            // Cache control: flushes finish at once.
            0x3FF0_0040 | 0x3FF0_0058 => self.reg(addr) | (1 << 5),
            // Cache state: idle.
            0x3FF0_03F0 | 0x3FF0_0418 => 1 << 7,
            a if (0x3FF4_0000..0x3FF4_0100).contains(&a)
                || (0x3FF5_0000..0x3FF5_0100).contains(&a)
                || (0x3FF6_E000..0x3FF6_E100).contains(&a) =>
            {
                let n = UART_BASES
                    .iter()
                    .position(|&b| a >= b && a < b + 0x100)
                    .unwrap_or(0);
                self.uart_read(n, a - UART_BASES[n])
            }
            a if (GPIO..GPIO + 0x600).contains(&a) => match a - GPIO {
                0x04 => self.gpio_out as u32,
                0x10 => (self.gpio_out >> 32) as u32,
                0x20 => self.gpio_enable as u32,
                0x2C => (self.gpio_enable >> 32) as u32,
                0x38 => 0x13, // strapping: SPI boot
                0x3C => self.gpio_in() as u32,
                0x40 => (self.gpio_in() >> 32) as u32,
                _ => self.reg(a),
            },
            a if a == RTC_CNTL + 0x0C => self.reg(a) | (1 << 30),
            a if a == RTC_CNTL + 0x10 => self.reg(a),
            a if a == RTC_CNTL + 0x14 => self.reg(a),
            a if a == RTC_CNTL + 0x34 => 1 | (1 << 6),
            a if (TIMG[0]..TIMG[0] + 0x100).contains(&a) => self.timg_read(0, a - TIMG[0]),
            a if (TIMG[1]..TIMG[1] + 0x100).contains(&a) => self.timg_read(1, a - TIMG[1]),
            a if (SENS..SENS + 0x100).contains(&a) => self.sens_read(a - SENS),
            0x3FF4_2000 | 0x3FF4_3000 => 0, // flash commands finish at once
            0x3FF4_2010 => 0,               // flash status: ready
            0x3FF7_5144 => {
                let mut x = self.rng;
                x ^= x << 13;
                x ^= x >> 17;
                x ^= x << 5;
                self.rng = x;
                x
            }
            _ => self.reg(addr),
        }
    }

    /// Tells the pin bus which pins are driven high now.
    fn report_outputs(&mut self) {
        if !self.bus.active() {
            return;
        }
        let (mut high, mut low) = (0u64, 0u64);
        for g in 0..40 {
            match self.pin_out(g) {
                PinOut::Digital(true) => high |= 1 << g,
                PinOut::Digital(false) => low |= 1 << g,
                _ => {}
            }
        }
        self.bus.drive(self.now_us, high.into(), low.into());
    }

    pub fn write(&mut self, core: usize, addr: u32, v: u32) {
        self.write_inner(core, addr, v);
        if (GPIO..GPIO + 0x40).contains(&addr) {
            self.report_outputs();
        }
    }

    fn write_inner(&mut self, _core: usize, addr: u32, v: u32) {
        match addr {
            a if I2C_BASES.iter().any(|&b| (b..b + 0x100).contains(&a)) => {
                let n = usize::from(a >= I2C_BASES[1]);
                self.i2c_write(n, a - I2C_BASES[n], v);
            }
            a if (0x3FF4_0000..0x3FF4_0100).contains(&a)
                || (0x3FF5_0000..0x3FF5_0100).contains(&a)
                || (0x3FF6_E000..0x3FF6_E100).contains(&a) =>
            {
                let n = UART_BASES
                    .iter()
                    .position(|&b| a >= b && a < b + 0x100)
                    .unwrap_or(0);
                self.uart_write(n, a - UART_BASES[n], v);
            }
            a if (GPIO..GPIO + 0x600).contains(&a) => match a - GPIO {
                0x04 => self.gpio_out = (self.gpio_out & !0xFFFF_FFFF) | u64::from(v),
                0x08 => self.gpio_out |= u64::from(v),
                0x0C => self.gpio_out &= !u64::from(v),
                0x10 => self.gpio_out = (self.gpio_out & 0xFFFF_FFFF) | (u64::from(v & 0xFF) << 32),
                0x14 => self.gpio_out |= u64::from(v & 0xFF) << 32,
                0x18 => self.gpio_out &= !(u64::from(v & 0xFF) << 32),
                0x20 => self.gpio_enable = (self.gpio_enable & !0xFFFF_FFFF) | u64::from(v),
                0x24 => self.gpio_enable |= u64::from(v),
                0x28 => self.gpio_enable &= !u64::from(v),
                0x2C => {
                    self.gpio_enable =
                        (self.gpio_enable & 0xFFFF_FFFF) | (u64::from(v & 0xFF) << 32)
                }
                0x30 => self.gpio_enable |= u64::from(v & 0xFF) << 32,
                0x34 => self.gpio_enable &= !(u64::from(v & 0xFF) << 32),
                _ => {
                    self.regs.insert(a, v);
                }
            },
            a if a == RTC_CNTL + 0x0C && v & (1 << 31) != 0 => {
                self.regs.insert(RTC_CNTL + 0x10, self.rtc_time as u32);
                self.regs
                    .insert(RTC_CNTL + 0x14, (self.rtc_time >> 32) as u32 & 0xFFFF);
            }
            a if (TIMG[0]..TIMG[0] + 0x100).contains(&a) => self.timg_write(0, a - TIMG[0], v),
            a if (TIMG[1]..TIMG[1] + 0x100).contains(&a) => self.timg_write(1, a - TIMG[1], v),
            // LEDC channel CONF1: DUTY_START takes effect at once and self-clears.
            a if (LEDC..LEDC + 0x140).contains(&a) && (a - LEDC) % 0x14 == 0x0C => {
                self.regs.insert(a, v & !(1 << 31));
                let duty = self.reg(a - 4);
                self.regs.insert(a + 4, duty);
            }
            // LEDC low-speed channel CONF0 and timer CONF: PARA_UP bits self-clear.
            a if (LEDC + 0xA0..LEDC + 0x140).contains(&a)
                && (a - LEDC - 0xA0).is_multiple_of(0x14) =>
            {
                self.regs.insert(a, v & !(1 << 4));
            }
            a if (LEDC + 0x160..LEDC + 0x180).contains(&a)
                && (a - LEDC - 0x160).is_multiple_of(8) =>
            {
                self.regs.insert(a, v & !(1 << 26));
            }
            _ => {
                self.regs.insert(addr, v);
            }
        }
    }

    // ---- UART ----

    fn uart_raw(&self, n: usize) -> u32 {
        let u = &self.uart[n];
        let mut raw = u.int_raw | (1 << 1); // TX FIFO always empty
        let thr = u.conf1 & 0x7F;
        if !u.rx.is_empty() {
            raw |= 1 << 8; // RX timeout: data waiting
            if u.rx.len() as u32 >= thr.max(1) {
                raw |= 1;
            }
        }
        raw
    }

    fn uart_read(&mut self, n: usize, off: u32) -> u32 {
        match off {
            0x00 => {
                let u = &mut self.uart[n];
                match u.rx.pop_front() {
                    Some(b) => {
                        u.rd_ptr = (u.rd_ptr + 1) % 128;
                        u32::from(b)
                    }
                    None => 0,
                }
            }
            0x60 => {
                let u = &self.uart[n];
                let wr = (u.rd_ptr + u.rx.len().min(127) as u32) % 128;
                (u.rd_ptr << 2) | (wr << 13)
            }
            0x04 => self.uart_raw(n),
            0x08 => self.uart_raw(n) & self.uart[n].int_ena,
            0x0C => self.uart[n].int_ena,
            0x1C => (self.uart[n].rx.len().min(127)) as u32,
            0x24 => self.uart[n].conf1,
            _ => self.reg(UART_BASES[n] + off),
        }
    }

    fn uart_write(&mut self, n: usize, off: u32, v: u32) {
        match off {
            0x00 => {
                self.uart_out(n, v as u8);
                self.uart[n].int_raw |= 1 << 14; // TX done
            }
            0x0C => self.uart[n].int_ena = v,
            0x10 => self.uart[n].int_raw &= !v,
            0x24 => self.uart[n].conf1 = v,
            _ => {
                self.regs.insert(UART_BASES[n] + off, v);
            }
        }
    }

    // ---- timer groups ----

    fn timg_read(&mut self, g: usize, off: u32) -> u32 {
        let tg = &self.tg[g];
        for (i, &b) in T_BASE.iter().enumerate() {
            let t = &tg.t[i];
            match t_reg(i, off.wrapping_sub(b)) {
                0x00 => return t.config,
                0x04 => return t.latched as u32,
                0x08 => return (t.latched >> 32) as u32,
                0x10 => return t.alarm as u32,
                0x14 => return (t.alarm >> 32) as u32,
                0x18 => return t.load as u32,
                0x1C => return (t.load >> 32) as u32,
                _ => {}
            }
        }
        match off {
            0x68 => tg.calicfg | (1 << 15),
            0x6C => tg.calicfg1,
            0x98 => tg.int_ena,
            0x9C => tg.int_raw,
            0xA0 => tg.int_raw & tg.int_ena,
            _ => self.reg(TIMG[g] + off),
        }
    }

    fn timg_write(&mut self, g: usize, off: u32, v: u32) {
        let tg = &mut self.tg[g];
        for (i, &b) in T_BASE.iter().enumerate() {
            let t = &mut tg.t[i];
            let lo = |x: u64| (x & !0xFFFF_FFFF) | u64::from(v);
            let hi = |x: u64| (x & 0xFFFF_FFFF) | (u64::from(v) << 32);
            match t_reg(i, off.wrapping_sub(b)) {
                0x00 => {
                    t.config = v;
                    return;
                }
                0x0C => {
                    t.latched = t.value;
                    return;
                }
                0x10 => {
                    t.alarm = lo(t.alarm);
                    return;
                }
                0x14 => {
                    t.alarm = hi(t.alarm);
                    return;
                }
                0x18 => {
                    t.load = lo(t.load);
                    return;
                }
                0x1C => {
                    t.load = hi(t.load);
                    return;
                }
                0x20 => {
                    t.value = t.load;
                    return;
                }
                _ => {}
            }
        }
        match off {
            0x68 => {
                tg.calicfg = v;
                if v & (1 << 31) != 0 {
                    // Slow clock (150 kHz) measured against the 40 MHz crystal.
                    let max = (v >> 16) & 0x7FFF;
                    tg.calicfg1 = ((max * 266 + max * 2 / 3) & 0x1FF_FFFF) << 7;
                }
            }
            0x98 => tg.int_ena = v,
            0xA4 => tg.int_raw &= !v,
            _ => {
                self.regs.insert(TIMG[g] + off, v);
            }
        }
    }

    // ---- SAR ADC ----

    fn sens_read(&mut self, off: u32) -> u32 {
        match off {
            // SENS_SAR_MEAS_START1: done flag and result of the requested channel.
            0x54 => {
                let r = self.reg(SENS + off);
                let chans = (r >> 19) & 0xFF;
                let ch = chans.trailing_zeros().min(7) as usize;
                (r & !0xFFFF) | (1 << 16) | u32::from(self.adc1[ch])
            }
            _ => self.reg(SENS + off),
        }
    }

    // ---- time and interrupts ----

    pub fn advance(&mut self, dt: u32, cpu_hz: u64) {
        for g in &mut self.tg {
            for (t, bit) in g.t.iter_mut().zip([0, 1, 3]) {
                if t.advance(dt, cpu_hz) {
                    g.int_raw |= 1 << bit;
                }
            }
        }
        self.now_us += f64::from(dt) * 1e6 / cpu_hz as f64;
        self.rtc_frac += f64::from(dt) * 150_000.0 / cpu_hz as f64;
        let n = self.rtc_frac as u64;
        self.rtc_frac -= n as f64;
        self.rtc_time += n;
    }

    pub fn cycles_to_event(&self, cpu_hz: u64) -> u32 {
        let mut best = u32::MAX;
        for g in &self.tg {
            for t in &g.t {
                best = best.min(t.cycles_to_alarm(cpu_hz));
            }
        }
        best
    }

    /// Interrupt sources that are active.
    pub fn sources(&self) -> u128 {
        let mut s = 0u128;
        for (g, base) in self.tg.iter().zip([14, 18]) {
            let st = g.int_raw & g.int_ena;
            for (bit, src) in [(0, 0), (1, 1), (2, 2), (3, 3)] {
                if st & (1 << bit) != 0 {
                    s |= 1 << (base + src);
                }
            }
        }
        for n in 0..4 {
            if self.reg(DPORT + 0xDC + 4 * n) & 1 != 0 {
                s |= 1 << (24 + n);
            }
        }
        for n in 0..3 {
            if self.uart_raw(n) & self.uart[n].int_ena != 0 {
                s |= 1 << (34 + n);
            }
        }
        for (n, i2c) in self.i2c.iter().enumerate() {
            if i2c.int_raw & i2c.int_ena != 0 {
                s |= 1 << (49 + n);
            }
        }
        s
    }

    /// Interrupt lines into processor `core`, through the interrupt matrix.
    pub fn int_lines(&self, core: usize) -> u32 {
        let s = self.sources();
        if s == 0 {
            return 0;
        }
        let base = if core == 0 {
            DPORT + 0x104
        } else {
            DPORT + 0x218
        };
        let mut lines = 0;
        for src in 0..69 {
            if s & (1 << src) != 0 {
                let n = self.reg(base + 4 * src) & 0x1F;
                if !matches!(n, 6 | 7 | 11 | 15 | 16 | 29) {
                    lines |= 1 << n;
                }
            }
        }
        lines
    }

    // ---- pins ----

    pub fn pin_out(&self, g: usize) -> PinOut {
        if g >= 40 {
            return PinOut::Input { pull: 0 };
        }
        if self.gpio_enable & (1 << g) != 0 {
            let sel = self.reg(GPIO + 0x530 + 4 * g as u32) & 0x1FF;
            if (71..=86).contains(&sel) {
                return PinOut::Pwm(self.ledc_duty(sel - 71));
            }
            return PinOut::Digital(self.gpio_out & (1 << g) != 0);
        }
        let mut pull = 0;
        let mux = IOMUX[g];
        if mux != 0 {
            let r = self.reg(IO_MUX + mux);
            if r & (1 << 8) != 0 {
                pull = 1;
            } else if r & (1 << 7) != 0 {
                pull = -1;
            }
        }
        if let Some((off, up, down)) = rtc_pad(g) {
            let r = self.reg(RTCIO + off);
            if r & (1 << up) != 0 {
                pull = 1;
            } else if r & (1 << down) != 0 {
                pull = -1;
            }
        }
        PinOut::Input { pull }
    }

    /// Duty of LEDC channel `ch` (0..7 high speed, 8..15 low speed).
    fn ledc_duty(&self, ch: u32) -> f64 {
        let (base, timer_base) = if ch < 8 {
            (LEDC, LEDC + 0x140)
        } else {
            (LEDC + 0xA0, LEDC + 0x160)
        };
        let c = ch % 8;
        let conf0 = self.reg(base + c * 0x14);
        let duty = self.reg(base + c * 0x14 + 0x08) >> 4;
        let timer = conf0 & 3;
        let tconf = self.reg(timer_base + timer * 8);
        let bits = tconf & 0x1F;
        if bits == 0 {
            return 0.0;
        }
        (f64::from(duty) / f64::from(1u32 << bits)).clamp(0.0, 1.0)
    }
}
