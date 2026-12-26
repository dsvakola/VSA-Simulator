//! An emulated ESP8266 (as on a NodeMCU board): an Xtensa LX106 processor,
//! its memories, flash and peripherals. The mask ROM is not included: its
//! routines are carried out in Rust (see `rom`), including the small task
//! scheduler and interrupt dispatcher that the ESP8266 SDK relies on.

mod periph;
mod rom;

use crate::esp32::cpu::{self, Bus, Cpu};
use periph::Periph;
pub use periph::PinOut;

pub const CPU_HZ: u64 = 80_000_000;
const FLASH_SIZE: usize = 4 * 1024 * 1024;
const DRAM_BASE: u32 = 0x3FFE_8000;
const DRAM_SIZE: usize = 0x1_8000;
const IRAM_BASE: u32 = 0x4010_0000;
const IRAM_SIZE: usize = 0x1_0000;
const FLASH_MAP: u32 = 0x4020_0000;

pub struct System {
    pub flash: Vec<u8>,
    dram: Vec<u8>,
    iram: Vec<u8>,
    rtc_mem: Vec<u8>,
    pub io: Periph,
    /// Flash offset shown at 0x40200000.
    cache_offset: usize,
    pub fault: Option<String>,
    pub rom: rom::RomState,
    /// The program asked for a restart (software reset).
    pub reset: bool,
    /// When the microsecond clock was last read (80 MHz ticks).
    clock_read: f64,
    /// Cycles to skip: the program is only polling the clock.
    skip: u32,
}

impl System {
    fn flash_at(&self, addr: u32) -> u8 {
        let o = (addr - FLASH_MAP) as usize + self.cache_offset;
        self.flash.get(o).copied().unwrap_or(0xFF)
    }

    pub fn read8(&mut self, addr: u32) -> u8 {
        match addr {
            a if (DRAM_BASE..DRAM_BASE + DRAM_SIZE as u32).contains(&a) => {
                self.dram[(a - DRAM_BASE) as usize]
            }
            a if (IRAM_BASE..IRAM_BASE + IRAM_SIZE as u32).contains(&a) => {
                self.iram[(a - IRAM_BASE) as usize]
            }
            a if (FLASH_MAP..FLASH_MAP + 0x10_0000).contains(&a) => self.flash_at(a),
            a if (0x6000_1000..0x6000_1400).contains(&a) => {
                self.rtc_mem[(a - 0x6000_1000) as usize]
            }
            a if (0x3FF0_0000..0x3FF0_1000).contains(&a)
                || (0x6000_0000..0x6000_2000).contains(&a) =>
            {
                (self.read32(a & !3) >> ((a & 3) * 8)) as u8
            }
            _ => 0,
        }
    }

    pub fn read16(&mut self, addr: u32) -> u16 {
        u16::from(self.read8(addr)) | (u16::from(self.read8(addr + 1)) << 8)
    }

    pub fn read32(&mut self, addr: u32) -> u32 {
        match addr {
            a if (0x6000_0000..0x6000_1000).contains(&a)
                || (0x6000_1400..0x6000_2000).contains(&a) =>
            {
                self.io.read(a)
            }
            a if (0x3FF0_0000..0x3FF0_1000).contains(&a) => self.dport_read(a),
            // Wi-Fi block: only its microsecond clock is used without a network.
            0x3FF2_0C00 => {
                // A program that reads the clock again within 5 us is waiting
                // in a busy loop (MicroPython does this when idle): let time
                // pass faster there so the emulator keeps up with real time.
                let t = self.io.ticks;
                if t - self.clock_read < 400.0 && !self.io.uart_has_input() && !self.io.bus.active()
                {
                    self.skip += 1600;
                }
                self.clock_read = t;
                (t / 80.0) as u64 as u32
            }
            a if (0x3FF1_0000..0x3FF4_0000).contains(&a) => 0,
            _ => u32::from_le_bytes([
                self.read8(addr),
                self.read8(addr + 1),
                self.read8(addr + 2),
                self.read8(addr + 3),
            ]),
        }
    }

    pub fn write8(&mut self, addr: u32, v: u8) {
        match addr {
            a if (DRAM_BASE..DRAM_BASE + DRAM_SIZE as u32).contains(&a) => {
                self.dram[(a - DRAM_BASE) as usize] = v;
            }
            a if (IRAM_BASE..IRAM_BASE + IRAM_SIZE as u32).contains(&a) => {
                self.iram[(a - IRAM_BASE) as usize] = v;
            }
            a if (0x6000_1000..0x6000_1400).contains(&a) => {
                self.rtc_mem[(a - 0x6000_1000) as usize] = v
            }
            a if (0x3FF0_0000..0x3FF0_1000).contains(&a)
                || (0x6000_0000..0x6000_2000).contains(&a) =>
            {
                let sh = (addr & 3) * 8;
                let old = self.read32(a & !3);
                self.write32(a & !3, (old & !(0xFF << sh)) | (u32::from(v) << sh));
            }
            _ => {}
        }
    }

    pub fn write16(&mut self, addr: u32, v: u16) {
        self.write8(addr, v as u8);
        self.write8(addr + 1, (v >> 8) as u8);
    }

    pub fn write32(&mut self, addr: u32, v: u32) {
        match addr {
            a if (0x6000_0000..0x6000_1000).contains(&a)
                || (0x6000_1400..0x6000_2000).contains(&a) =>
            {
                self.io.write(a, v)
            }
            a if (0x3FF0_0000..0x3FF0_1000).contains(&a) => {
                self.io.write(a, v);
            }
            _ => {
                for (k, b) in v.to_le_bytes().iter().enumerate() {
                    self.write8(addr + k as u32, *b);
                }
            }
        }
    }

    fn dport_read(&mut self, a: u32) -> u32 {
        match a {
            // eFuse words: chip ID / MAC address, "ESP8266EX" marker bit 15.
            0x3FF0_0050 => 0x5600_0000,
            0x3FF0_0054 => 0x0056_5341,
            0x3FF0_0058 => 0x0000_8000,
            0x3FF0_005C => 0,
            _ => self.io.reg(a),
        }
    }

    pub fn read_bytes(&mut self, addr: u32, len: u32) -> Vec<u8> {
        (0..len).map(|k| self.read8(addr.wrapping_add(k))).collect()
    }

    pub fn write_bytes(&mut self, addr: u32, data: &[u8]) {
        for (k, b) in data.iter().enumerate() {
            self.write8(addr.wrapping_add(k as u32), *b);
        }
    }
}

struct Bus8266<'a> {
    sys: &'a mut System,
}

impl Bus for Bus8266<'_> {
    fn read8(&mut self, addr: u32) -> u8 {
        self.sys.read8(addr)
    }
    fn read16(&mut self, addr: u32) -> u16 {
        self.sys.read16(addr)
    }
    fn read32(&mut self, addr: u32) -> u32 {
        self.sys.read32(addr)
    }
    fn write8(&mut self, addr: u32, v: u8) {
        self.sys.write8(addr, v)
    }
    fn write16(&mut self, addr: u32, v: u16) {
        self.sys.write16(addr, v)
    }
    fn write32(&mut self, addr: u32, v: u32) {
        self.sys.write32(addr, v)
    }
    fn rom_call(&mut self, cpu: &mut Cpu, addr: u32) -> bool {
        rom::call(self.sys, cpu, addr)
    }
}

pub struct Esp8266 {
    pub cpu: Cpu,
    pub sys: System,
    pub cycles: u64,
    /// For debugging: recent program counters.
    pub trace: Option<std::collections::VecDeque<u32>>,
    pub break_at: Option<u32>,
    /// Software resets so far.
    pub restarts: u32,
}

/// Where the program image starts in a flash file: Arduino exports put a
/// small boot loader (eboot) first and the program at 0x1000.
fn app_offset(image: &[u8]) -> usize {
    let entry0 = image
        .get(4..8)
        .map_or(0, |b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]));
    if image.get(0x1000) == Some(&0xE9) && entry0 >= 0x4010_E000 {
        0x1000
    } else {
        0
    }
}

/// Checks a file exported by the Arduino IDE (or a MicroPython firmware)
/// for the ESP8266.
pub fn check_image(image: &[u8]) -> Result<(), String> {
    let off = app_offset(image);
    let hdr = image
        .get(off..off + 8)
        .ok_or("This is not an ESP8266 program.")?;
    if hdr[0] != 0xE9 {
        return Err(
            "This is not an ESP8266 program. In the Arduino IDE choose the board \
                    \"NodeMCU 1.0 (ESP-12E Module)\", then Sketch > Export Compiled Binary, \
                    and load the .bin file."
                .into(),
        );
    }
    let entry = u32::from_le_bytes([hdr[4], hdr[5], hdr[6], hdr[7]]);
    if !(IRAM_BASE..IRAM_BASE + IRAM_SIZE as u32).contains(&entry) {
        return Err("This program is not for the ESP8266. Choose the board \
                    \"NodeMCU 1.0 (ESP-12E Module)\" in the Arduino IDE and export again."
            .into());
    }
    if image.len() > FLASH_SIZE {
        return Err("The ESP8266 program is too big.".into());
    }
    Ok(())
}

/// Checks a MicroPython firmware file for the ESP8266 (ESP8266_GENERIC from
/// micropython.org), before it is added to the simulator.
pub fn check_micropython(raw: &[u8]) -> Result<(), String> {
    const WRONG: &str = "This file is not the MicroPython firmware for the ESP8266. \
        Download ESP8266_GENERIC (.bin) from micropython.org and choose that file.";
    if !(256 * 1024..=1024 * 1024).contains(&raw.len())
        || check_image(raw).is_err()
        || app_offset(raw) != 0
        || !raw.windows(11).any(|w| w == b"MicroPython")
    {
        return Err(WRONG.into());
    }
    Esp8266::new(raw).map(|_| ()).map_err(|_| WRONG.into())
}

/// True if `raw` is an ESP8266 program (Arduino export or firmware).
pub fn is_image(raw: &[u8]) -> bool {
    check_image(raw).is_ok()
}

/// Checks an exported ESP8266 program and drops the empty flash at its end.
pub fn program_image(raw: &[u8]) -> Result<Vec<u8>, String> {
    check_image(raw)?;
    let end = raw.iter().rposition(|b| *b != 0xFF).map_or(0, |i| i + 1);
    Ok(raw[..end].to_vec())
}

impl Esp8266 {
    pub fn new(image: &[u8]) -> Result<Self, String> {
        check_image(image)?;
        let mut flash = vec![0xFF; FLASH_SIZE];
        flash[..image.len()].copy_from_slice(image);
        // Like flashing with "flash size: detect": the header says 4 MB.
        flash[3] = (flash[3] & 0x0F) | 0x40;
        let mut sys = System {
            flash,
            dram: vec![0; DRAM_SIZE],
            iram: vec![0; IRAM_SIZE],
            rtc_mem: vec![0; 0x400],
            io: Periph::new(),
            cache_offset: 0,
            fault: None,
            rom: rom::RomState::default(),
            reset: false,
            clock_read: 0.0,
            skip: 0,
        };
        let off = app_offset(image);
        let n = image[off + 1] as usize;
        let entry = u32::from_le_bytes([
            image[off + 4],
            image[off + 5],
            image[off + 6],
            image[off + 7],
        ]);
        let mut p = off + 8;
        for _ in 0..n {
            let rd = |p: usize| {
                image
                    .get(p..p + 4)
                    .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
                    .ok_or("The ESP8266 program is cut short.")
            };
            let (addr, len) = (rd(p)?, rd(p + 4)? as usize);
            let data = image
                .get(p + 8..p + 8 + len)
                .ok_or("The ESP8266 program is cut short.")?;
            if !(FLASH_MAP..FLASH_MAP + 0x10_0000).contains(&addr) {
                sys.write_bytes(addr, data);
            }
            p += 8 + len;
        }
        rom::init(&mut sys);
        let mut c = Cpu::new(0);
        c.cfg = &cpu::ESP8266;
        c.pc = entry;
        c.ps = 0x20;
        c.set_a(1, 0x3FFF_FFF0);
        c.vecbase = 0x4000_0000;
        Ok(Esp8266 {
            cpu: c,
            sys,
            cycles: 0,
            trace: None,
            break_at: None,
            restarts: 0,
        })
    }

    /// Starts the program again, as after a software reset. The flash, the
    /// RTC memory, the outside inputs and the time carry on.
    fn restart(&mut self) {
        let flash = std::mem::take(&mut self.sys.flash);
        let Ok(mut fresh) = Esp8266::new(&flash) else {
            self.sys.fault = Some("The ESP8266 program could not restart.".into());
            return;
        };
        let old = &mut self.sys;
        fresh.sys.rtc_mem = std::mem::take(&mut old.rtc_mem);
        fresh.sys.io.serial_out = std::mem::take(&mut old.io.serial_out);
        fresh.sys.io.ext_in = old.io.ext_in;
        fresh.sys.io.ext_drive = old.io.ext_drive;
        fresh.sys.io.pulled = old.io.pulled;
        fresh.sys.io.adc = old.io.adc;
        fresh.sys.io.ticks = old.io.ticks;
        fresh.sys.rom.log = std::mem::take(&mut old.rom.log);
        self.cpu = fresh.cpu;
        self.sys = fresh.sys;
        self.restarts += 1;
    }

    /// Runs for about `cycles` processor cycles.
    pub fn run(&mut self, cycles: u64) {
        let end = self.cycles + cycles;
        while self.cycles < end {
            if self.sys.reset {
                if self.restarts >= 20 {
                    self.sys.fault = Some("The ESP8266 program keeps restarting.".into());
                } else {
                    self.restart();
                }
            }
            if self.fault().is_some() {
                return;
            }
            let mut n = 0u32;
            {
                let cpu = &mut self.cpu;
                cpu.lines = self.sys.io.lines();
                let edges = std::mem::take(&mut self.sys.io.edges);
                for i in 0..32 {
                    if edges & (1 << i) != 0 {
                        cpu.raise(i);
                    }
                }
                let mut bus = Bus8266 { sys: &mut self.sys };
                while n < 400 {
                    if cpu.waiting && cpu.pending() == 0 {
                        break;
                    }
                    if let Some(t) = &mut self.trace {
                        if t.len() >= 4096 {
                            t.pop_front();
                        }
                        t.push_back(cpu.pc);
                    }
                    if self.break_at == Some(cpu.pc) {
                        cpu.fault = Some("breakpoint".into());
                        break;
                    }
                    n += cpu.step(&mut bus);
                    if cpu.fault.is_some() || bus.sys.fault.is_some() {
                        break;
                    }
                }
            }
            let mut dt = n;
            let skip = std::mem::take(&mut self.sys.skip);
            if skip > 0 && dt > 0 {
                self.cpu.tick(skip);
                dt += skip;
            }
            if dt == 0 {
                dt = self
                    .sys
                    .io
                    .cycles_to_event(CPU_HZ)
                    .min(self.cpu.cycles_to_timer())
                    .clamp(1, 80_000)
                    .min((end - self.cycles).max(1) as u32);
                self.cpu.tick(dt);
            }
            self.sys.io.advance(dt, CPU_HZ);
            self.cycles += u64::from(dt);
        }
    }

    pub fn fault(&self) -> Option<String> {
        self.cpu.fault.clone().or_else(|| self.sys.fault.clone())
    }

    pub fn millis(&self) -> f64 {
        self.cycles as f64 * 1000.0 / CPU_HZ as f64
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_micropython_firmware_is_accepted() {
        // An Arduino program is a valid ESP8266 image but not the firmware.
        let blink = include_bytes!("../../tests/fixtures/esp8266-blink.bin");
        assert!(is_image(blink));
        assert!(check_micropython(blink).is_err());
        assert!(check_micropython(b"MicroPython").is_err());
        // The developer's own downloaded copy, when it is there.
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/firmware/esp8266-micropython.bin"
        );
        if let Ok(fw) = std::fs::read(path) {
            assert_eq!(check_micropython(&fw), Ok(()));
        }
    }
}
