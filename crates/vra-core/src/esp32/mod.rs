//! ESP32 emulation: two Xtensa LX6 cores, memory, flash cache, the parts of
//! the mask ROM that programs call, and the peripherals used by Arduino
//! sketches (GPIO, UART, timers, LEDC PWM, ADC).

pub mod cpu;
mod periph;
mod rom;

use cpu::{Bus, Cpu};
use periph::Periph;
pub use periph::PinOut;

/// CPU clock used by Arduino sketches.
pub const CPU_HZ: u64 = 240_000_000;
/// Peripheral (APB) clock.
pub const APB_HZ: u64 = 80_000_000;

const FLASH_SIZE: usize = 4 * 1024 * 1024;
const DRAM_BASE: u32 = 0x3FFA_E000;
const DRAM_SIZE: usize = 0x5_2000;
const IRAM_BASE: u32 = 0x4007_0000;
const IRAM_SIZE: usize = 0x3_0000;
const ROMDATA_BASE: u32 = 0x3FF9_0000;
const ROMDATA_SIZE: usize = 0x1_0000;

/// Everything except the two processors.
pub struct System {
    pub flash: Vec<u8>,
    dram: Vec<u8>,
    iram: Vec<u8>,
    rtc_fast: Vec<u8>,
    rtc_slow: Vec<u8>,
    romdata: Vec<u8>,
    /// Instruction ROM: only the small routines that run as code.
    rom: Vec<u8>,
    /// Flash cache MMU: 64 KB page of flash for each 64 KB of address space
    /// (0..63 data at 0x3F40_0000, 64..255 instructions at 0x4000_0000).
    mmu: [u16; 256],
    pub io: Periph,
    /// Flash chip status registers 1..3, as bytes 0..2.
    flash_status: u32,
    /// Start address of the second core, once started.
    pub app_boot: Option<u32>,
    pub fault: Option<String>,
    /// For debugging: stop when this byte changes from non-zero to zero.
    pub watch: Option<u32>,
    /// A peripheral register was accessed: interrupt lines may have changed.
    pub irq_dirty: bool,
    /// State of the ROM rand().
    pub rand_state: u32,
}

impl System {
    fn check_watch(&mut self, addr: u32, len: u32, v: u32) {
        if let Some(w) = self.watch {
            if w >= addr && w < addr + len && (v >> ((w - addr) * 8)) & 0xFF == 0 {
                self.fault = Some(format!("watch write at {addr:#x}"));
            }
        }
    }

    fn flash_addr(&self, addr: u32) -> Option<usize> {
        let idx = if (0x3F40_0000..0x3F80_0000).contains(&addr) {
            (addr - 0x3F40_0000) >> 16
        } else if (0x400C_2000..0x40C0_0000).contains(&addr) {
            64 + ((addr - 0x4000_0000) >> 16)
        } else {
            return None;
        };
        let page = self.mmu.get(idx as usize).copied().unwrap_or(0x100);
        if page & 0x100 != 0 {
            return None;
        }
        Some(((page as usize & 0xFF) << 16) | (addr as usize & 0xFFFF))
    }

    /// The memory array and offset an address falls in.
    fn ram(&mut self, addr: u32) -> Option<(&mut Vec<u8>, usize)> {
        let a = addr as usize;
        match addr {
            0x3FFA_E000..=0x3FFF_FFFF => Some((&mut self.dram, a - DRAM_BASE as usize)),
            0x4007_0000..=0x4009_FFFF => Some((&mut self.iram, a - IRAM_BASE as usize)),
            0x3FF8_0000..=0x3FF8_1FFF => Some((&mut self.rtc_fast, a - 0x3FF8_0000)),
            0x400C_0000..=0x400C_1FFF => Some((&mut self.rtc_fast, a - 0x400C_0000)),
            0x5000_0000..=0x5000_1FFF => Some((&mut self.rtc_slow, a - 0x5000_0000)),
            0x3FF9_0000..=0x3FF9_FFFF => Some((&mut self.romdata, a - ROMDATA_BASE as usize)),
            0x4000_0000..=0x4006_FFFF => Some((&mut self.rom, a - 0x4000_0000)),
            0x400A_0000..=0x400B_FFFF => {
                // SRAM1 on the instruction bus, in reverse word order.
                let w = (a - 0x400A_0000) & !3;
                Some((
                    &mut self.dram,
                    0x3FFF_FFFC - DRAM_BASE as usize - w + (a & 3),
                ))
            }
            _ => None,
        }
    }

    pub fn read32(&mut self, core: usize, addr: u32) -> u32 {
        let addr = addr & !3;
        if let Some((m, o)) = self.ram(addr) {
            return u32::from_le_bytes([m[o], m[o + 1], m[o + 2], m[o + 3]]);
        }
        if let Some(o) = self.flash_addr(addr) {
            let f = &self.flash;
            return u32::from_le_bytes([f[o], f[o + 1], f[o + 2], f[o + 3]]);
        }
        match addr {
            0x3FF1_0000..=0x3FF1_03FF | 0x3FF1_2000..=0x3FF1_23FF => {
                u32::from(self.mmu[((addr & 0x3FF) >> 2) as usize])
            }
            0x3FF0_0000..=0x3FF7_FFFF => {
                self.irq_dirty = true;
                self.io.read(core, addr)
            }
            0x6000_0000..=0x6003_FFFF => self.io.read(core, addr - 0x6000_0000 + 0x3FF4_0000),
            _ => {
                self.bad(addr);
                0
            }
        }
    }

    pub fn write32(&mut self, core: usize, addr: u32, v: u32) {
        let addr = addr & !3;
        if self.watch.is_some() {
            self.check_watch(addr, 4, v);
        }
        if let Some((m, o)) = self.ram(addr) {
            m[o..o + 4].copy_from_slice(&v.to_le_bytes());
            return;
        }
        match addr {
            0x3FF1_0000..=0x3FF1_03FF | 0x3FF1_2000..=0x3FF1_23FF => {
                self.mmu[((addr & 0x3FF) >> 2) as usize] = (v & 0x1FF) as u16;
            }
            0x3FF4_2000 => {
                self.io.write(core, addr, v);
                self.flash_command(v);
            }
            0x3FF0_0000..=0x3FF7_FFFF => {
                self.irq_dirty = true;
                self.io.write(core, addr, v)
            }
            0x6000_0000..=0x6003_FFFF => self.io.write(core, addr - 0x6000_0000 + 0x3FF4_0000, v),
            0x3F40_0000..=0x40BF_FFFF if self.flash_addr(addr).is_some() => {}
            _ => self.bad(addr),
        }
    }

    pub fn read8(&mut self, core: usize, addr: u32) -> u8 {
        if let Some((m, o)) = self.ram(addr) {
            return m[o];
        }
        if let Some(o) = self.flash_addr(addr) {
            return self.flash[o];
        }
        (self.read32(core, addr) >> ((addr & 3) * 8)) as u8
    }

    pub fn write8(&mut self, core: usize, addr: u32, v: u8) {
        if self.watch.is_some() {
            self.check_watch(addr, 1, u32::from(v));
        }
        if let Some((m, o)) = self.ram(addr) {
            m[o] = v;
            return;
        }
        let sh = (addr & 3) * 8;
        let old = self.read32(core, addr);
        self.write32(core, addr, (old & !(0xFF << sh)) | (u32::from(v) << sh));
    }

    pub fn read16(&mut self, core: usize, addr: u32) -> u16 {
        u16::from(self.read8(core, addr)) | (u16::from(self.read8(core, addr + 1)) << 8)
    }

    pub fn write16(&mut self, core: usize, addr: u32, v: u16) {
        self.write8(core, addr, v as u8);
        self.write8(core, addr + 1, (v >> 8) as u8);
    }

    fn bad(&mut self, addr: u32) {
        if self.fault.is_none() {
            self.fault = Some(format!("memory access to unknown address {addr:#010x}"));
        }
    }
}

struct CoreBus<'a> {
    sys: &'a mut System,
    core: usize,
}

impl Bus for CoreBus<'_> {
    fn read8(&mut self, addr: u32) -> u8 {
        self.sys.read8(self.core, addr)
    }
    fn read16(&mut self, addr: u32) -> u16 {
        self.sys.read16(self.core, addr)
    }
    fn read32(&mut self, addr: u32) -> u32 {
        self.sys.read32(self.core, addr)
    }
    fn write8(&mut self, addr: u32, v: u8) {
        self.sys.write8(self.core, addr, v)
    }
    fn write16(&mut self, addr: u32, v: u16) {
        self.sys.write16(self.core, addr, v)
    }
    fn write32(&mut self, addr: u32, v: u32) {
        self.sys.write32(self.core, addr, v)
    }
    fn rom_call(&mut self, cpu: &mut Cpu, addr: u32) -> bool {
        rom::call(self.sys, cpu, self.core, addr)
    }
}

/// A complete ESP32 running a program.
pub struct Esp32 {
    pub cpus: [Cpu; 2],
    pub sys: System,
    /// Whether the second core runs.
    app_running: bool,
    /// Cycles run so far.
    pub cycles: u64,
    /// For debugging: recent program counters of each core.
    pub trace: Option<[std::collections::VecDeque<u32>; 2]>,
    /// For debugging: stop when a core reaches this address.
    pub break_at: Option<u32>,
    pub break_after: u64,
    /// For debugging: every function entered (core, address).
    pub calls: Option<Vec<(usize, u32, u64)>>,
}

/// Instructions each core runs before the other gets a turn.
const SLICE: u32 = 200;

impl Esp32 {
    /// Builds an ESP32 from a full 4 MB flash image, or from the program
    /// image alone (then a default partition table is added).
    pub fn new(image: &[u8]) -> Result<Self, String> {
        let mut flash = vec![0xFFu8; FLASH_SIZE];
        let app_off = if image.len() > 0x10000 && image[0x10000] == 0xE9 {
            flash[..image.len().min(FLASH_SIZE)]
                .copy_from_slice(&image[..image.len().min(FLASH_SIZE)]);
            0x10000
        } else if image.first() == Some(&0xE9) {
            if image.len() > FLASH_SIZE - 0x10000 {
                return Err("The ESP32 program is too big.".into());
            }
            flash[0x10000..0x10000 + image.len()].copy_from_slice(image);
            let parts = default_partitions();
            flash[0x8000..0x8000 + parts.len()].copy_from_slice(&parts);
            0x10000
        } else {
            return Err("This is not an ESP32 program (.bin) file.".into());
        };
        let mut sys = System {
            flash,
            dram: vec![0; DRAM_SIZE],
            iram: vec![0; IRAM_SIZE],
            rtc_fast: vec![0; 0x2000],
            rtc_slow: vec![0; 0x2000],
            romdata: vec![0; ROMDATA_SIZE],
            rom: vec![0; 0x7_0000],
            mmu: [0x100; 256],
            io: Periph::new(),
            flash_status: 0,
            app_boot: None,
            fault: None,
            watch: None,
            irq_dirty: false,
            rand_state: 1,
        };
        load_rom(&mut sys);
        rom::init_data(&mut sys.romdata);
        // g_rom_flashchip (0x3FFAE270): normally filled by the 2nd-stage bootloader.
        let chip: [u32; 6] = [0x0016_40C8, 4 << 20, 0x1_0000, 0x1000, 0x100, 0xFFFF];
        for (i, v) in chip.iter().enumerate() {
            let o = 0x270 + i * 4;
            sys.dram[o..o + 4].copy_from_slice(&v.to_le_bytes());
        }
        rom::init_code(&mut sys.rom);
        let entry = load_app(&mut sys, app_off)?;
        let mut pro = Cpu::new(0xCDCD);
        start_core(&mut pro, entry, 0x3FFE_3F20);
        Ok(Esp32 {
            cpus: [pro, Cpu::new(0xABAB)],
            sys,
            app_running: false,
            cycles: 0,
            trace: None,
            break_at: None,
            break_after: 0,
            calls: None,
        })
    }

    /// Runs both cores for about `cycles` processor cycles.
    pub fn run(&mut self, cycles: u64) {
        let end = self.cycles + cycles;
        while self.cycles < end {
            if self.fault().is_some() {
                return;
            }
            if !self.app_running {
                if let Some(addr) = self.sys.app_boot {
                    start_core(&mut self.cpus[1], addr, 0x3FFE_7F20);
                    self.cpus[1].ccount = self.cpus[0].ccount;
                    self.app_running = true;
                }
            }
            let cores = if self.app_running { 2 } else { 1 };
            let mut used = [0u32; 2];
            for (c, slot) in used.iter_mut().enumerate().take(cores) {
                self.cpus[c].lines = self.sys.io.int_lines(c);
                let cpu = &mut self.cpus[c];
                let mut bus = CoreBus {
                    sys: &mut self.sys,
                    core: c,
                };
                let mut n = 0;
                while n < SLICE {
                    if cpu.waiting && cpu.pending() == 0 {
                        break;
                    }
                    if let Some(t) = &mut self.trace {
                        let t = &mut t[c];
                        if t.len() >= 4096 {
                            t.pop_front();
                        }
                        t.push_back(cpu.pc);
                    }
                    if let Some(calls) = &mut self.calls {
                        if bus.read8(cpu.pc) == 0x36 {
                            calls.push((c, cpu.pc, self.cycles));
                        }
                    }
                    if self.break_at == Some(cpu.pc) && self.cycles >= self.break_after {
                        cpu.fault = Some("breakpoint".into());
                        break;
                    }
                    n += cpu.step(&mut bus);
                    if bus.sys.irq_dirty {
                        bus.sys.irq_dirty = false;
                        cpu.lines = bus.sys.io.int_lines(c);
                    }
                    if cpu.fault.is_some() || bus.sys.fault.is_some() {
                        break;
                    }
                }
                *slot = n;
            }
            // Time moves on by the longer of the two turns; a core that was
            // waiting for an interrupt simply catches up.
            let mut dt = used[0].max(used[1]);
            if dt == 0 {
                // Both cores wait: skip ahead to the next timer event.
                let mut skip = self.sys.io.cycles_to_event(CPU_HZ);
                for cpu in self.cpus.iter().take(cores) {
                    skip = skip.min(cpu.cycles_to_timer());
                }
                dt = skip
                    .clamp(1, 240_000)
                    .min((end - self.cycles).max(1) as u32);
            }
            for (c, &u) in used.iter().enumerate().take(cores) {
                if u < dt {
                    self.cpus[c].tick(dt - u);
                }
            }
            self.sys.io.advance(dt, CPU_HZ);
            self.cycles += u64::from(dt);
        }
    }

    pub fn fault(&self) -> Option<String> {
        self.cpus[0]
            .fault
            .clone()
            .or_else(|| self.cpus[1].fault.clone())
            .or_else(|| self.sys.fault.clone())
    }

    pub fn millis(&self) -> f64 {
        self.cycles as f64 * 1000.0 / CPU_HZ as f64
    }
}

/// The ESP32's mask ROM code and data (from Espressif's ROM ELF files,
/// Apache License 2.0): records of address, length and bytes.
static ROM_IMAGE: &[u8] = include_bytes!("../../firmware/esp32-rom.bin");

fn load_rom(sys: &mut System) {
    let mut p = ROM_IMAGE;
    while p.len() >= 8 {
        let addr = u32::from_le_bytes([p[0], p[1], p[2], p[3]]);
        let len = u32::from_le_bytes([p[4], p[5], p[6], p[7]]) as usize;
        let data = &p[8..8 + len];
        let (mem, base): (&mut Vec<u8>, u32) = match addr {
            0x4000_0000..=0x4006_FFFF => (&mut sys.rom, 0x4000_0000),
            0x3FF9_0000..=0x3FF9_FFFF => (&mut sys.romdata, 0x3FF9_0000),
            _ => (&mut sys.dram, 0x3FFA_E000),
        };
        let o = (addr - base) as usize;
        mem[o..o + len].copy_from_slice(data);
        p = &p[8 + len..];
    }
}

fn start_core(cpu: &mut Cpu, entry: u32, sp: u32) {
    cpu.pc = entry;
    cpu.windowbase = 0;
    cpu.windowstart = 1;
    // As if called with CALL4 from the ROM, interrupts masked.
    cpu.ps = (1 << 18) | (1 << 16) | 3;
    cpu.set_a(1, sp);
    cpu.set_a(5, sp);
    cpu.set_a(4, 0x4000_0000);
}

/// Copies the RAM parts of the program image into memory and maps its flash
/// parts, as the second-stage bootloader does. Returns the entry address.
fn load_app(sys: &mut System, off: usize) -> Result<u32, String> {
    let img = &sys.flash[off..];
    if img[0] != 0xE9 {
        return Err("The ESP32 program image is damaged.".into());
    }
    let count = img[1] as usize;
    let entry = u32::from_le_bytes([img[4], img[5], img[6], img[7]]);
    let mut p = 24usize;
    let mut loads = Vec::new();
    for _ in 0..count {
        let addr = u32::from_le_bytes(img[p..p + 4].try_into().unwrap_or([0; 4]));
        let len = u32::from_le_bytes(img[p + 4..p + 8].try_into().unwrap_or([0; 4])) as usize;
        p += 8;
        if p + len > img.len() {
            return Err("The ESP32 program image is cut short.".into());
        }
        loads.push((addr, off + p, len));
        p += len;
    }
    for (addr, src, len) in loads {
        let flash_based = (0x3F40_0000..0x3F80_0000).contains(&addr)
            || (0x400C_2000..0x40C0_0000).contains(&addr);
        if flash_based {
            // Map whole 64 KB pages; the address and flash offset agree in
            // their low 16 bits.
            let first = (addr & !0xFFFF, src & !0xFFFF);
            let pages = ((addr & 0xFFFF) as usize + len).div_ceil(0x10000);
            for k in 0..pages {
                let a = first.0 + (k as u32) * 0x10000;
                let idx = if a >= 0x4000_0000 {
                    64 + ((a - 0x4000_0000) >> 16)
                } else {
                    (a - 0x3F40_0000) >> 16
                };
                sys.mmu[idx as usize] = ((first.1 >> 16) + k) as u16;
            }
        } else {
            for k in 0..len {
                let v = sys.flash[src + k];
                sys.write8(0, addr + k as u32, v);
            }
        }
    }
    Ok(entry)
}

const DEFAULT_PARTITIONS: [(&str, u8, u8, u32, u32); 6] = [
    ("nvs", 1, 2, 0x9000, 0x5000),
    ("otadata", 1, 0, 0xE000, 0x2000),
    ("app0", 0, 0x10, 0x10000, 0x14_0000),
    ("app1", 0, 0x11, 0x15_0000, 0x14_0000),
    ("spiffs", 1, 0x82, 0x29_0000, 0x16_0000),
    ("coredump", 1, 3, 0x3F_0000, 0x1_0000),
];

/// The Arduino "default" partition table in binary form.
fn default_partitions() -> Vec<u8> {
    let mut out = Vec::new();
    for (name, ty, sub, off, size) in DEFAULT_PARTITIONS {
        out.extend_from_slice(&[0xAA, 0x50, ty, sub]);
        out.extend_from_slice(&off.to_le_bytes());
        out.extend_from_slice(&size.to_le_bytes());
        let mut n = [0u8; 16];
        n[..name.len()].copy_from_slice(name.as_bytes());
        out.extend_from_slice(&n);
        out.extend_from_slice(&0u32.to_le_bytes());
    }
    // MD5 entry over the table, as the IDF build adds.
    let sum = rom::md5(&out);
    out.extend_from_slice(&[0xEB, 0xEB]);
    out.extend_from_slice(&[0xFF; 14]);
    out.extend_from_slice(&sum);
    out
}

impl System {
    fn set_mmu(&mut self, idx: usize, page: u16) {
        self.mmu[idx] = page;
    }
}

// SPI1 registers used to talk to the flash chip.
const SPI1: u32 = 0x3FF4_2000;

impl System {
    fn spi_reg(&mut self, off: u32) -> u32 {
        self.io.read(0, SPI1 + off)
    }

    fn spi_data(&mut self) -> Vec<u8> {
        (0..16)
            .flat_map(|k| self.spi_reg(0x80 + 4 * k).to_le_bytes())
            .collect()
    }

    fn set_spi_data(&mut self, data: &[u8]) {
        let mut buf = [0u8; 64];
        buf[..data.len().min(64)].copy_from_slice(&data[..data.len().min(64)]);
        for k in 0..16 {
            let w = u32::from_le_bytes(buf[k * 4..k * 4 + 4].try_into().unwrap_or([0; 4]));
            self.io.write(0, SPI1 + 0x80 + 4 * k as u32, w);
        }
    }

    fn flash_program(&mut self, addr: usize, data: &[u8]) {
        self.flash_status &= !2;
        for (k, b) in data.iter().enumerate() {
            if let Some(f) = self.flash.get_mut((addr + k) % FLASH_SIZE) {
                *f &= *b;
            }
        }
    }

    fn flash_erase(&mut self, addr: usize, size: usize) {
        self.flash_status &= !2;
        let start = addr & !(size - 1);
        if start < FLASH_SIZE {
            let end = (start + size).min(FLASH_SIZE);
            self.flash[start..end].fill(0xFF);
        }
    }

    /// Carries out a command written to the SPI1 command register.
    fn flash_command(&mut self, cmd: u32) {
        let addr_reg = self.spi_reg(0x04);
        let addr = (addr_reg & 0xFF_FFFF) as usize;
        let len = (addr_reg >> 24) as usize;
        if cmd & (1 << 30) != 0 {
            self.flash_status |= 2; // WREN: write enable latch
        } else if cmd & (1 << 29) != 0 {
            self.flash_status &= !2;
        } else if cmd & (1 << 31) != 0 {
            let data = self.flash[addr..(addr + len.min(64)).min(FLASH_SIZE)].to_vec();
            self.set_spi_data(&data);
        } else if cmd & (1 << 28) != 0 {
            self.set_spi_data(&[0xC8, 0x40, 0x16]);
        } else if cmd & (1 << 27) != 0 {
            self.io.write(0, SPI1 + 0x10, self.flash_status & 0xFFFF);
        } else if cmd & (1 << 26) != 0 {
            self.flash_status = self.spi_reg(0x10) & 0xFFFC;
        } else if cmd & (1 << 25) != 0 {
            let data = self.spi_data();
            self.flash_program(addr, &data[..len.min(64)]);
        } else if cmd & (1 << 24) != 0 {
            self.flash_erase(addr, 0x1000);
        } else if cmd & (1 << 23) != 0 {
            self.flash_erase(addr, 0x10000);
        } else if cmd & (1 << 22) != 0 {
            self.flash.fill(0xFF);
        } else if cmd & (1 << 18) != 0 {
            self.flash_user_command();
        }
    }

    /// A "user" command: command byte, optional address, data in or out.
    fn flash_user_command(&mut self) {
        let user = self.spi_reg(0x1C);
        let user1 = self.spi_reg(0x20);
        let user2 = self.spi_reg(0x24);
        let op = user2 & 0xFF;
        let addr = if user & (1 << 30) != 0 {
            // Address bits come first in the register; dual and quad I/O reads
            // add mode bits after the 24-bit address.
            let bits = ((user1 >> 26) + 1).min(32);
            (self.spi_reg(0x04) >> (32 - bits.min(24))) as usize
        } else {
            0
        };
        let miso = if user & (1 << 28) != 0 {
            (self.spi_reg(0x2C) as usize + 1) / 8
        } else {
            0
        };
        let mosi = if user & (1 << 27) != 0 {
            (self.spi_reg(0x28) as usize + 1) / 8
        } else {
            0
        };
        match op {
            0x03 | 0x0B | 0x3B | 0xBB | 0x6B | 0xEB => {
                let a = addr % FLASH_SIZE;
                let data = self.flash[a..(a + miso.min(64)).min(FLASH_SIZE)].to_vec();
                self.set_spi_data(&data);
            }
            0x9F => self.set_spi_data(&[0xC8, 0x40, 0x16]),
            0x05 => self.set_spi_data(&[self.flash_status as u8]),
            0x35 => self.set_spi_data(&[(self.flash_status >> 8) as u8]),
            0x15 => self.set_spi_data(&[(self.flash_status >> 16) as u8]),
            0x01 | 0x31 | 0x11 => {
                let d = self.spi_data();
                let mut st = self.flash_status.to_le_bytes();
                match op {
                    0x01 => {
                        st[0] = d[0];
                        if mosi >= 2 {
                            st[1] = d[1];
                        }
                    }
                    0x31 => st[1] = d[0],
                    _ => st[2] = d[0],
                }
                self.flash_status = u32::from_le_bytes(st) & 0x00FF_FFFC;
            }
            0x02 => {
                let data = self.spi_data();
                self.flash_program(addr, &data[..mosi.min(64)]);
            }
            0x20 => self.flash_erase(addr, 0x1000),
            0x52 => self.flash_erase(addr, 0x8000),
            0xD8 => self.flash_erase(addr, 0x10000),
            0x60 | 0xC7 => self.flash.fill(0xFF),
            0x5A => self.set_spi_data(&[0xFF; 8]),
            0x06 => self.flash_status |= 2,
            0x04 => self.flash_status &= !2,
            _ => {}
        }
    }
}

/// Checks an Arduino IDE export for the ESP32 and returns the program image
/// alone: the `.ino.bin` as it is, or the program part of a `.merged.bin`
/// (trailing empty flash removed).
pub fn program_image(raw: &[u8]) -> Result<Vec<u8>, String> {
    let app = if raw.len() > 0x10000 && raw[0x10000] == 0xE9 && raw.first() != Some(&0xE9) {
        &raw[0x10000..]
    } else {
        raw
    };
    if app.len() < 24 || app[0] != 0xE9 {
        return Err("This is not an ESP32 program. In the Arduino IDE choose the board \
                    \"ESP32 Dev Module\", then Sketch > Export Compiled Binary, and load the .bin file."
            .into());
    }
    // Byte 12 of the extended header is the chip: 0 means the original ESP32.
    if app[12] != 0 {
        return Err(
            "This program is for a different ESP32 model. Choose the board \
                    \"ESP32 Dev Module\" in the Arduino IDE and export again."
                .into(),
        );
    }
    let end = app.iter().rposition(|b| *b != 0xFF).map_or(0, |i| i + 1);
    if end > FLASH_SIZE - 0x10000 {
        return Err("The ESP32 program is too big.".into());
    }
    Ok(app[..end].to_vec())
}

const B64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

/// Base64 text of `data`, used to keep a binary program in the project file.
pub fn to_base64(data: &[u8]) -> String {
    let mut s = String::with_capacity(data.len().div_ceil(3) * 4);
    for c in data.chunks(3) {
        let n = (u32::from(c[0]) << 16)
            | (u32::from(*c.get(1).unwrap_or(&0)) << 8)
            | u32::from(*c.get(2).unwrap_or(&0));
        for i in 0..4 {
            if i <= c.len() {
                s.push(B64[(n >> (18 - 6 * i)) as usize & 63] as char);
            } else {
                s.push('=');
            }
        }
    }
    s
}

/// Bytes of base64 text; None if it is not valid base64.
pub fn from_base64(text: &str) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(text.len() / 4 * 3);
    let (mut acc, mut bits) = (0u32, 0u32);
    for ch in text.bytes() {
        let v = match ch {
            b'A'..=b'Z' => ch - b'A',
            b'a'..=b'z' => ch - b'a' + 26,
            b'0'..=b'9' => ch - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            b'=' | b'\r' | b'\n' => continue,
            _ => return None,
        };
        acc = (acc << 6) | u32::from(v);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
        }
    }
    Some(out)
}
