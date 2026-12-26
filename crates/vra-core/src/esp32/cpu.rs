//! Xtensa LX6 processor core, as used (twice) in the ESP32.
//!
//! Covers the instructions that compiled ESP32 programs use: the core set,
//! 16-bit "narrow" forms, register windows (CALL4/8/12, ENTRY, RETW and the
//! window exceptions), zero-overhead loops, multiply and divide, booleans,
//! the single-precision floating-point unit, interrupts on levels 1 to 7
//! and the cycle-count timers.

/// Memory as seen by one processor.
pub trait Bus {
    fn read8(&mut self, addr: u32) -> u8;
    fn read16(&mut self, addr: u32) -> u16;
    fn read32(&mut self, addr: u32) -> u32;
    fn write8(&mut self, addr: u32, v: u8);
    fn write16(&mut self, addr: u32, v: u16);
    fn write32(&mut self, addr: u32, v: u32);
    /// Called when the processor jumps into the mask ROM, so the ROM routine
    /// can be carried out directly. Returns false if it is not known.
    fn rom_call(&mut self, cpu: &mut Cpu, addr: u32) -> bool;
}

// Exception causes.
const ILLEGAL: u32 = 0;
const SYSCALL: u32 = 1;
const LEVEL1_INT: u32 = 4;
const ALLOCA: u32 = 5;
const DIV_ZERO: u32 = 6;
const CP0_DISABLED: u32 = 32;

// PS fields.
const PS_INTLEVEL: u32 = 0xF;
const PS_EXCM: u32 = 1 << 4;
const PS_UM: u32 = 1 << 5;
const PS_OWB_SHIFT: u32 = 8;
const PS_OWB: u32 = 0xF << PS_OWB_SHIFT;
const PS_CALLINC_SHIFT: u32 = 16;
const PS_CALLINC: u32 = 3 << PS_CALLINC_SHIFT;
const PS_WOE: u32 = 1 << 18;

/// Interrupts of this level and below are masked while PS.EXCM is set.
const EXCM_LEVEL: u32 = 3;

/// Priority level of each of the 32 processor interrupts (ESP32).
pub const INT_LEVEL: [u8; 32] = [
    1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 3, 1, 1, 7, 3, 5, 1, 1, 2, 2, 2, 3, 3, 4, 4, 5, 3, 4, 3, 4, 5,
];
/// Edge-triggered, timer and software interrupts (cleared by INTCLEAR or
/// by writing CCOMPARE, never by the interrupt source).
const INT_LATCHED: u32 = (1 << 6)
    | (1 << 7)
    | (1 << 10)
    | (1 << 15)
    | (1 << 16)
    | (1 << 22)
    | (1 << 28)
    | (1 << 29)
    | (1 << 30);
/// Timer interrupts raised by CCOMPARE0..2.
const TIMER_INT: [u32; 3] = [6, 15, 16];

/// The parts of the processor configuration that differ between the ESP32
/// (Xtensa LX6) and the ESP8266 (Xtensa LX106).
pub struct Config {
    int_level: [u8; 32],
    int_latched: u32,
    timer_int: [u32; 3],
    /// Number of CCOMPARE timers.
    timers: usize,
    excm_level: u32,
    kernel_vec: u32,
    user_vec: u32,
    double_vec: u32,
    level_vec: [u32; 8],
    /// Interrupts that cannot be masked (the ESP8266's NMI).
    nmi: u32,
}

pub static ESP32: Config = Config {
    int_level: INT_LEVEL,
    int_latched: INT_LATCHED,
    timer_int: TIMER_INT,
    timers: 3,
    excm_level: EXCM_LEVEL,
    kernel_vec: 0x300,
    user_vec: 0x340,
    double_vec: 0x3C0,
    level_vec: [0, 0, 0x180, 0x1C0, 0x200, 0x240, 0x280, 0x2C0],
    nmi: 0,
};

/// ESP8266: every interrupt is level 1 except the NMI (14, level 3).
pub static ESP8266: Config = Config {
    int_level: [
        1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 3, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1,
        1, 1,
    ],
    int_latched: (1 << 6) | (1 << 7) | (1 << 8) | (1 << 9) | (1 << 10) | (1 << 11) | (1 << 14),
    timer_int: [6, 6, 6],
    timers: 1,
    excm_level: 1,
    kernel_vec: 0x30,
    user_vec: 0x50,
    double_vec: 0x70,
    level_vec: [0, 0, 0x10, 0x20, 0x20, 0x20, 0x20, 0x20],
    nmi: 1 << 14,
};

const B4CONST: [u32; 16] = [
    0xFFFF_FFFF,
    1,
    2,
    3,
    4,
    5,
    6,
    7,
    8,
    10,
    12,
    16,
    32,
    64,
    128,
    256,
];
const B4CONSTU: [u32; 16] = [
    32768, 65536, 2, 3, 4, 5, 6, 7, 8, 10, 12, 16, 32, 64, 128, 256,
];

fn sext(v: u32, bits: u32) -> u32 {
    let sh = 32 - bits;
    (((v << sh) as i32) >> sh) as u32
}

#[derive(Clone)]
pub struct Cpu {
    /// Physical address registers (64, seen through a 16-register window).
    pub ar: [u32; 64],
    pub windowbase: u32,
    pub windowstart: u32,
    pub pc: u32,
    pub ps: u32,
    sar: u32,
    lbeg: u32,
    lend: u32,
    lcount: u32,
    br: u32,
    litbase: u32,
    scompare1: u32,
    acclo: u32,
    acchi: u32,
    m: [u32; 4],
    pub epc: [u32; 8],
    pub eps: [u32; 8],
    excsave: [u32; 8],
    pub exccause: u32,
    pub excvaddr: u32,
    depc: u32,
    pub vecbase: u32,
    pub intenable: u32,
    /// Pending interrupt bits latched inside the core.
    latched: u32,
    /// Level-triggered interrupt lines coming from the interrupt matrix.
    pub lines: u32,
    pub ccount: u32,
    ccompare: [u32; 3],
    cpenable: u32,
    misc: [u32; 4],
    atomctl: u32,
    memctl: u32,
    cacheattr: u32,
    threadptr: u32,
    fr: [f32; 16],
    fcr: u32,
    fsr: u32,
    prid: u32,
    /// Window used by the last CALLn (0 for CALL0), for ROM routines.
    pub last_callinc: u32,
    /// In WAITI, until an interrupt arrives.
    pub waiting: bool,
    /// An NMI handler is running.
    nmi_active: bool,
    /// Extra cycles spent by a ROM routine (such as a delay).
    pub extra: u32,
    /// The current instruction was a taken branch (which never loops back).
    branched: bool,
    pub fault: Option<String>,
    pub cfg: &'static Config,
}

impl Cpu {
    pub fn new(prid: u32) -> Self {
        Cpu {
            cfg: &ESP32,
            ar: [0; 64],
            windowbase: 0,
            windowstart: 1,
            pc: 0x4000_0400,
            ps: 0x1F,
            sar: 0,
            lbeg: 0,
            lend: 0,
            lcount: 0,
            br: 0,
            litbase: 0,
            scompare1: 0,
            acclo: 0,
            acchi: 0,
            m: [0; 4],
            epc: [0; 8],
            eps: [0; 8],
            excsave: [0; 8],
            exccause: 0,
            excvaddr: 0,
            depc: 0,
            vecbase: 0x4000_0000,
            intenable: 0,
            latched: 0,
            lines: 0,
            ccount: 0,
            ccompare: [0; 3],
            cpenable: 0,
            misc: [0; 4],
            atomctl: 0x28,
            memctl: 0,
            cacheattr: 0,
            threadptr: 0,
            fr: [0.0; 16],
            fcr: 0,
            fsr: 0,
            prid,
            last_callinc: 0,
            waiting: false,
            nmi_active: false,
            extra: 0,
            branched: false,
            fault: None,
        }
    }

    /// Register a`i` of the current window.
    #[inline]
    pub fn a(&self, i: u32) -> u32 {
        self.ar[((self.windowbase * 4 + i) & 63) as usize]
    }

    #[inline]
    pub fn set_a(&mut self, i: u32, v: u32) {
        self.ar[((self.windowbase * 4 + i) & 63) as usize] = v;
    }

    /// Interrupts pending and enabled.
    /// Copies the program-visible registers (not the timers or interrupt
    /// state) from `s`; used to resume code after an emulated ROM handler.
    pub fn restore_regs(&mut self, s: &Cpu) {
        self.ar = s.ar;
        self.windowbase = s.windowbase;
        self.windowstart = s.windowstart;
        self.sar = s.sar;
        self.lbeg = s.lbeg;
        self.lend = s.lend;
        self.lcount = s.lcount;
        self.br = s.br;
        self.acclo = s.acclo;
        self.acchi = s.acchi;
        self.m = s.m;
        self.ps = s.ps;
        self.epc = s.epc;
        self.eps = s.eps;
        self.excsave = s.excsave;
        self.exccause = s.exccause;
        self.scompare1 = s.scompare1;
        self.threadptr = s.threadptr;
    }

    /// Interrupt bits raised (before INTENABLE).
    pub fn raised(&self) -> u32 {
        self.latched | self.lines
    }

    /// Clears latched interrupt bits (like writing INTCLEAR).
    pub fn clear_latched(&mut self, mask: u32) {
        self.latched &= !mask;
    }

    pub fn pending(&self) -> u32 {
        (self.latched | self.lines) & (self.intenable | self.cfg.nmi)
    }

    /// Raises a software or edge interrupt.
    pub fn raise(&mut self, n: u32) {
        self.latched |= 1 << n;
    }

    // ---- ROM routine helpers -------------------------------------------

    /// Argument `i` (0-based) of a ROM routine being called.
    pub fn arg(&self, i: u32) -> u32 {
        self.a(self.last_callinc * 4 + 2 + i)
    }

    /// Returns from a ROM routine with a result in a2 (and a3).
    pub fn ret(&mut self, v: u32, hi: Option<u32>) {
        let n = self.last_callinc * 4;
        self.set_a(n + 2, v);
        if let Some(h) = hi {
            self.set_a(n + 3, h);
        }
        let ra = self.a(n);
        self.pc = if n == 0 {
            ra
        } else {
            (ra & 0x3FFF_FFFF) | 0x4000_0000
        };
    }

    // ---- exceptions and interrupts ---------------------------------------

    fn exception_at(&mut self, cause: u32, pc: u32) {
        if self.ps & PS_EXCM != 0 {
            self.depc = pc;
            self.exccause = cause;
            self.pc = self.vecbase + self.cfg.double_vec;
            return;
        }
        self.epc[1] = pc;
        self.exccause = cause;
        self.pc = self.vecbase
            + if self.ps & PS_UM != 0 {
                self.cfg.user_vec
            } else {
                self.cfg.kernel_vec
            };
        self.ps |= PS_EXCM;
    }

    /// Takes the highest pending interrupt if its level is above the mask.
    fn check_interrupts(&mut self) -> bool {
        let p = self.pending();
        if p == 0 {
            return false;
        }
        let nmi = p & self.cfg.nmi;
        if nmi != 0 && !self.nmi_active {
            // Edge-triggered and not maskable.
            self.latched &= !nmi;
            self.nmi_active = true;
            self.waiting = false;
            let l = self.cfg.int_level[nmi.trailing_zeros() as usize] as usize;
            self.epc[l] = self.pc;
            self.eps[l] = self.ps;
            self.ps = (self.ps & !PS_INTLEVEL) | l as u32 | PS_EXCM;
            self.pc = self.vecbase + self.cfg.level_vec[l];
            return true;
        }
        let p = p & !self.cfg.nmi;
        if p == 0 {
            return false;
        }
        let mut level = 0;
        for (i, &l) in self.cfg.int_level.iter().enumerate() {
            if p & (1 << i) != 0 && u32::from(l) > level {
                level = u32::from(l);
            }
        }
        let mut mask = self.ps & PS_INTLEVEL;
        if self.ps & PS_EXCM != 0 {
            mask = mask.max(self.cfg.excm_level);
        }
        if level <= mask {
            return false;
        }
        self.waiting = false;
        if level == 1 {
            self.epc[1] = self.pc;
            self.exccause = LEVEL1_INT;
            self.pc = self.vecbase
                + if self.ps & PS_UM != 0 {
                    self.cfg.user_vec
                } else {
                    self.cfg.kernel_vec
                };
            self.ps |= PS_EXCM;
        } else {
            let l = level as usize;
            self.epc[l] = self.pc;
            self.eps[l] = self.ps;
            self.ps = (self.ps & !PS_INTLEVEL) | level | PS_EXCM;
            self.pc = self.vecbase + self.cfg.level_vec[l];
        }
        true
    }

    /// Advances CCOUNT and raises timer interrupts that were passed.
    pub fn tick(&mut self, n: u32) {
        let old = self.ccount;
        self.ccount = old.wrapping_add(n);
        for (cmp, int) in self.ccompare[..self.cfg.timers]
            .iter()
            .zip(self.cfg.timer_int)
        {
            let d = cmp.wrapping_sub(old);
            if d != 0 && d <= n {
                self.latched |= 1 << int;
            }
        }
    }

    /// Cycles until the next CCOMPARE match whose interrupt is enabled.
    pub fn cycles_to_timer(&self) -> u32 {
        let mut best = u32::MAX;
        for (cmp, int) in self.ccompare[..self.cfg.timers]
            .iter()
            .zip(self.cfg.timer_int)
        {
            if self.intenable & (1 << int) != 0 {
                let d = cmp.wrapping_sub(self.ccount);
                if d != 0 {
                    best = best.min(d);
                }
            }
        }
        best
    }

    // ---- register windows ------------------------------------------------

    fn rotate(&mut self, n: i32) {
        self.windowbase = ((self.windowbase as i32 + n) & 15) as u32;
    }

    /// WindowStart rotated so that bit 0 is the frame after the current one.
    fn ws_after(&self) -> u32 {
        let ws = self.windowstart | (self.windowstart << 16);
        (ws >> (self.windowbase + 1)) & 0x7FFF
    }

    /// Raises a window overflow if register a`reg` of the current window
    /// still belongs to an older, live frame (as the hardware does when such
    /// a register is used). Returns true if an exception was raised.
    fn window_check(&mut self, reg: u32, pc: u32) -> bool {
        let ws = self.ws_after();
        let free = (ws | 8).trailing_zeros();
        if reg / 4 <= free {
            return false;
        }
        // Spill the frame that owns the register (the oldest live one).
        let n = ws.trailing_zeros() + 1;
        let owb = self.windowbase;
        self.rotate(n as i32);
        self.ps = (self.ps & !PS_OWB) | (owb << PS_OWB_SHIFT) | PS_EXCM;
        self.epc[1] = pc;
        let off = match (ws >> n).trailing_zeros() {
            0 => 0x00,
            1 => 0x80,
            _ => 0x100,
        };
        self.pc = self.vecbase + off;
        true
    }

    /// The highest address register an instruction may use (an upper bound).
    fn reg_bound(&self, i: u32) -> u32 {
        let op0 = i & 0xF;
        let t = (i >> 4) & 0xF;
        let s = (i >> 8) & 0xF;
        let r = (i >> 12) & 0xF;
        let op1 = (i >> 16) & 0xF;
        let op2 = (i >> 20) & 0xF;
        match op0 {
            0 => match (op1, op2) {
                (0, 0) => match r {
                    0 => {
                        if t >> 2 == 3 {
                            s.max((t & 3) * 4)
                        } else if t >> 2 == 2 && t & 3 == 2 {
                            s
                        } else {
                            0
                        }
                    }
                    1 => s.max(t),
                    6 => t,
                    _ => 0,
                },
                (0, 4) => match r {
                    4 | 8 => 0,
                    _ => s.max(t),
                },
                (1, 6) | (3, 0) | (3, 1) => t,
                (2, 0..=4) => 0,
                (3, 14) => r,
                (3, 15) => t,
                _ => r.max(s).max(t),
            },
            1 => t,
            2 => {
                if r == 10 {
                    t
                } else {
                    s.max(t)
                }
            }
            3 => s,
            5 => ((i >> 4) & 3) * 4,
            6 => match (t & 3, t >> 2) {
                (0, _) => 0,
                (3, 0) => ((self.ps & PS_CALLINC) >> PS_CALLINC_SHIFT) * 4,
                (3, 1) if r < 2 => 0,
                _ => s,
            },
            7 => {
                if matches!(r, 6 | 7 | 14 | 15) {
                    s
                } else {
                    s.max(t)
                }
            }
            8 | 9 => s.max(t),
            10 => r.max(s).max(t),
            11 => r.max(s),
            12 => s,
            13 if r == 0 => s.max(t),
            _ => 0,
        }
    }

    fn special(&self, sr: u32) -> u32 {
        match sr {
            0 => self.lbeg,
            1 => self.lend,
            2 => self.lcount,
            3 => self.sar,
            4 => self.br,
            5 => self.litbase,
            12 => self.scompare1,
            16 => self.acclo,
            17 => self.acchi as u8 as i8 as i32 as u32,
            32..=35 => self.m[(sr - 32) as usize],
            72 => self.windowbase,
            73 => self.windowstart,
            97 => self.memctl,
            98 => self.cacheattr,
            99 => self.atomctl,
            176 => 0xC2BC_FFFE,
            177..=183 => self.epc[(sr - 176) as usize],
            192 => self.depc,
            194..=199 => self.eps[(sr - 192) as usize],
            208 => 0x22CA_0003,
            209..=215 => self.excsave[(sr - 208) as usize],
            224 => self.cpenable,
            226 => self.latched | self.lines,
            228 => self.intenable,
            230 => self.ps,
            231 => self.vecbase,
            232 => self.exccause,
            234 => self.ccount,
            235 => self.prid,
            238 => self.excvaddr,
            240..=242 => self.ccompare[(sr - 240) as usize],
            244..=247 => self.misc[(sr - 244) as usize],
            _ => 0,
        }
    }

    fn set_special(&mut self, sr: u32, v: u32) {
        match sr {
            0 => self.lbeg = v,
            1 => self.lend = v,
            2 => self.lcount = v,
            3 => self.sar = v & 63,
            4 => self.br = v & 0xFFFF,
            5 => self.litbase = v,
            12 => self.scompare1 = v,
            16 => self.acclo = v,
            17 => self.acchi = v & 0xFF,
            32..=35 => self.m[(sr - 32) as usize] = v,
            72 => self.windowbase = v & 15,
            73 => self.windowstart = v & 0xFFFF,
            97 => self.memctl = v,
            98 => self.cacheattr = v,
            99 => self.atomctl = v,
            177..=183 => self.epc[(sr - 176) as usize] = v,
            192 => self.depc = v,
            194..=199 => self.eps[(sr - 192) as usize] = v,
            209..=215 => self.excsave[(sr - 208) as usize] = v,
            224 => self.cpenable = v & 0xFF,
            226 => self.latched |= v & self.cfg.int_latched,
            227 => self.latched &= !(v & self.cfg.int_latched),
            228 => self.intenable = v,
            230 => self.ps = v,
            231 => self.vecbase = v,
            232 => self.exccause = v,
            234 => self.ccount = v,
            238 => self.excvaddr = v,
            240..=242 => {
                let i = (sr - 240) as usize;
                self.ccompare[i] = v;
                self.latched &= !(1 << self.cfg.timer_int[i]);
            }
            244..=247 => self.misc[(sr - 244) as usize] = v,
            _ => {}
        }
    }

    fn user_reg(&self, ur: u32) -> u32 {
        match ur {
            231 => self.threadptr,
            232 => self.fcr,
            233 => self.fsr,
            _ => 0,
        }
    }

    fn set_user_reg(&mut self, ur: u32, v: u32) {
        match ur {
            231 => self.threadptr = v,
            232 => self.fcr = v,
            233 => self.fsr = v,
            _ => {}
        }
    }

    fn b(&self, i: u32) -> bool {
        self.br & (1 << i) != 0
    }

    fn set_b(&mut self, i: u32, v: bool) {
        if v {
            self.br |= 1 << i;
        } else {
            self.br &= !(1 << i);
        }
    }

    fn fpu_ok(&mut self, pc: u32) -> bool {
        if self.cpenable & 1 == 0 {
            // EPC points at the FP instruction, so it runs again once the
            // handler has switched the coprocessor on.
            self.exception_at(CP0_DISABLED, pc);
            return false;
        }
        true
    }

    fn halt(&mut self, msg: String) {
        if self.fault.is_none() {
            self.fault = Some(msg);
        }
    }

    // ---- execution -------------------------------------------------------

    /// Runs one instruction (or takes an interrupt). Returns the cycles used.
    pub fn step(&mut self, bus: &mut impl Bus) -> u32 {
        if self.fault.is_some() {
            return 1;
        }
        if self.check_interrupts() {
            self.tick(1);
            return 1;
        }
        if self.waiting {
            self.tick(1);
            return 1;
        }
        let pc = self.pc;
        if (0x4000_0000..0x4007_0000).contains(&pc) && bus.rom_call(self, pc) {
            let n = 4 + std::mem::take(&mut self.extra);
            self.tick(n);
            return n;
        }
        let b0 = u32::from(bus.read8(pc));
        let (insn, len) = if b0 & 0x8 != 0 && (b0 & 0xF) < 0xE {
            (b0 | (u32::from(bus.read8(pc + 1)) << 8), 2)
        } else {
            (
                b0 | (u32::from(bus.read8(pc + 1)) << 8) | (u32::from(bus.read8(pc + 2)) << 16),
                3,
            )
        };
        if self.ps & (PS_WOE | PS_EXCM) == PS_WOE
            && self.ws_after() != 0
            && self.window_check(self.reg_bound(insn), pc)
        {
            self.tick(1);
            return 1;
        }
        let next = pc.wrapping_add(len);
        self.pc = next;
        self.branched = false;
        self.exec(bus, insn, pc);
        // Zero-overhead loop: falling through to LEND goes back to LBEG.
        if self.pc == next
            && !self.branched
            && next == self.lend
            && self.lcount != 0
            && self.ps & PS_EXCM == 0
        {
            self.lcount -= 1;
            self.pc = self.lbeg;
        }
        self.tick(1);
        1
    }

    fn illegal(&mut self, pc: u32, insn: u32) {
        if (0x4000_0000..0x4007_0000).contains(&pc) {
            self.halt(format!("unsupported ESP32 ROM routine at {pc:#010x}"));
        } else if insn == 0 {
            // ILL: the program's own abort() / panic.
            self.halt(
                "The ESP32 program stopped with an error (abort). The Serial Monitor shows why."
                    .into(),
            );
        } else {
            self.halt(format!("unknown instruction {insn:06x} at {pc:#010x}"));
        }
        self.pc = pc;
    }

    /// The MAC16 option (ESP32): 16 x 16 bit multiply into the 40-bit
    /// accumulator, with optional loads into the MAC registers m0 to m3.
    #[allow(clippy::too_many_arguments)]
    fn mac16(
        &mut self,
        bus: &mut impl Bus,
        i: u32,
        pc: u32,
        op1: u32,
        op2: u32,
        r: u32,
        s: u32,
        t: u32,
    ) {
        let x = (i >> 14) & 1;
        let y = 2 | ((i >> 6) & 1);
        let w = r & 3;
        // Load with address update; the multiply uses the registers' old values.
        let load = |cpu: &mut Self, bus: &mut dyn FnMut(u32) -> u32, step: i32| {
            let addr = cpu.a(s).wrapping_add(step as u32);
            let v = bus(addr & !3);
            cpu.set_a(s, addr);
            cpu.m[w as usize] = v;
        };
        let (m1, m2) = match op2 {
            0 | 1 => (self.m[x as usize], self.m[y as usize]), // DD with load
            2 | 3 => (self.m[x as usize], self.a(t)),          // DA with load
            4 => (self.m[x as usize], self.m[y as usize]),     // DD
            5 => (self.a(s), self.m[y as usize]),              // AD
            6 => (self.m[x as usize], self.a(t)),              // DA
            7 => (self.a(s), self.a(t)),                       // AA
            8 | 9 if op1 == 0 => {
                // LDINC, LDDEC
                load(self, &mut |a| bus.read32(a), if op2 == 8 { 4 } else { -4 });
                return;
            }
            _ => {
                self.halt(format!("unknown instruction {i:06x} at {pc:#010x}"));
                return;
            }
        };
        let half = |v: u32, high: bool| if high { v >> 16 } else { v & 0xFFFF };
        let (h1, h2) = (op1 & 1 != 0, op1 & 2 != 0);
        let (a, b) = (half(m1, h1), half(m2, h2));
        let kind = op1 >> 2; // 0 UMUL, 1 MUL, 2 MULA, 3 MULS
        let product = if kind == 0 {
            if op2 != 7 {
                self.halt(format!("unknown instruction {i:06x} at {pc:#010x}"));
                return;
            }
            i64::from(a) * i64::from(b)
        } else {
            i64::from(a as u16 as i16) * i64::from(b as u16 as i16)
        };
        if op2 <= 3 && kind != 2 {
            self.halt(format!("unknown instruction {i:06x} at {pc:#010x}"));
            return;
        }
        let acc = (i64::from(self.acchi as u8 as i8) << 32) | i64::from(self.acclo);
        let acc = match kind {
            2 => acc.wrapping_add(product),
            3 => acc.wrapping_sub(product),
            _ => product,
        };
        self.acclo = acc as u32;
        self.acchi = ((acc >> 32) as u32) & 0xFF;
        match op2 {
            0 | 2 => load(self, &mut |a| bus.read32(a), 4),
            1 | 3 => load(self, &mut |a| bus.read32(a), -4),
            _ => {}
        }
    }

    fn exec(&mut self, bus: &mut impl Bus, i: u32, pc: u32) {
        let op0 = i & 0xF;
        let t = (i >> 4) & 0xF;
        let s = (i >> 8) & 0xF;
        let r = (i >> 12) & 0xF;
        let op1 = (i >> 16) & 0xF;
        let op2 = (i >> 20) & 0xF;
        let imm8 = (i >> 16) & 0xFF;
        match op0 {
            0 => self.qrst(bus, i, pc, op1, op2, r, s, t),
            1 => {
                // L32R
                let off = (0xFFFF_0000 | (i >> 8)) << 2;
                let addr = if self.litbase & 1 != 0 {
                    (self.litbase & !0xFFF).wrapping_add(off)
                } else {
                    ((pc + 3) & !3).wrapping_add(off)
                };
                let v = bus.read32(addr);
                self.set_a(t, v);
            }
            2 => {
                let base = self.a(s);
                match r {
                    0 => {
                        let v = bus.read8(base.wrapping_add(imm8));
                        self.set_a(t, u32::from(v));
                    }
                    1 => {
                        let v = bus.read16(base.wrapping_add(imm8 << 1) & !1);
                        self.set_a(t, u32::from(v));
                    }
                    2 | 11 => {
                        let v = bus.read32(base.wrapping_add(imm8 << 2) & !3);
                        self.set_a(t, v);
                    }
                    3 | 7 => {} // cache operations
                    4 => bus.write8(base.wrapping_add(imm8), self.a(t) as u8),
                    5 => bus.write16(base.wrapping_add(imm8 << 1) & !1, self.a(t) as u16),
                    6 | 15 => bus.write32(base.wrapping_add(imm8 << 2) & !3, self.a(t)),
                    9 => {
                        let v = bus.read16(base.wrapping_add(imm8 << 1) & !1);
                        self.set_a(t, v as i16 as i32 as u32);
                    }
                    10 => self.set_a(t, sext((s << 8) | imm8, 12)),
                    12 => self.set_a(t, base.wrapping_add(sext(imm8, 8))),
                    13 => self.set_a(t, base.wrapping_add(sext(imm8, 8) << 8)),
                    14 => {
                        let addr = base.wrapping_add(imm8 << 2) & !3;
                        let old = bus.read32(addr);
                        if old == self.scompare1 {
                            bus.write32(addr, self.a(t));
                        }
                        self.set_a(t, old);
                    }
                    _ => self.illegal(pc, i),
                }
            }
            3 => {
                if !self.fpu_ok(pc) {
                    return;
                }
                let base = self.a(s);
                let addr = base.wrapping_add(imm8 << 2) & !3;
                match r {
                    0 => self.fr[t as usize] = f32::from_bits(bus.read32(addr)),
                    4 => bus.write32(addr, self.fr[t as usize].to_bits()),
                    8 => {
                        self.fr[t as usize] = f32::from_bits(bus.read32(addr));
                        self.set_a(s, base.wrapping_add(imm8 << 2));
                    }
                    12 => {
                        bus.write32(addr, self.fr[t as usize].to_bits());
                        self.set_a(s, base.wrapping_add(imm8 << 2));
                    }
                    _ => self.illegal(pc, i),
                }
            }
            4 => self.mac16(bus, i, pc, op1, op2, r, s, t),
            5 => {
                let n = (i >> 4) & 3;
                let off = sext(i >> 6, 18) << 2;
                let target = (pc & !3).wrapping_add(off).wrapping_add(4);
                self.call(n, target, pc + 3);
            }
            6 => self.si(i, pc, r, s, t, imm8),
            7 => {
                let a = self.a(s);
                let b = self.a(t);
                let take = match r {
                    0 => a & b == 0,
                    1 => a == b,
                    2 => (a as i32) < (b as i32),
                    3 => a < b,
                    4 => !a & b == 0,
                    5 => a & (1 << (b & 31)) == 0,
                    6 | 7 => a & (1 << (t | ((r & 1) << 4))) == 0,
                    8 => a & b != 0,
                    9 => a != b,
                    10 => (a as i32) >= (b as i32),
                    11 => a >= b,
                    12 => !a & b != 0,
                    13 => a & (1 << (b & 31)) != 0,
                    _ => a & (1 << (t | ((r & 1) << 4))) != 0,
                };
                if take {
                    self.branch(pc.wrapping_add(4).wrapping_add(sext(imm8, 8)));
                }
            }
            8 => {
                let v = bus.read32(self.a(s).wrapping_add(r << 2) & !3);
                self.set_a(t, v);
            }
            9 => bus.write32(self.a(s).wrapping_add(r << 2) & !3, self.a(t)),
            10 => self.set_a(r, self.a(s).wrapping_add(self.a(t))),
            11 => {
                let k = if t == 0 { 0xFFFF_FFFF } else { t };
                self.set_a(r, self.a(s).wrapping_add(k));
            }
            12 => {
                if t & 8 == 0 {
                    let mut v = r | ((t & 7) << 4);
                    if v >= 96 {
                        v = v.wrapping_sub(128);
                    }
                    self.set_a(s, v);
                } else {
                    let z = self.a(s) == 0;
                    if z == (t & 4 == 0) {
                        self.branch(pc + 4 + (r | ((t & 3) << 4)));
                    }
                }
            }
            13 => match (r, t) {
                (0, _) => self.set_a(t, self.a(s)),
                (15, 0) => self.pc = self.a(0),
                (15, 1) => self.retw(pc),
                (15, 3) => {}
                (15, 2) => self.halt(format!("BREAK.N at {pc:#010x}")),
                _ => self.illegal(pc, i),
            },
            _ => self.illegal(pc, i),
        }
    }

    fn branch(&mut self, target: u32) {
        self.pc = target;
        self.branched = true;
    }

    fn call(&mut self, n: u32, target: u32, ret: u32) {
        self.last_callinc = n;
        if n == 0 {
            self.set_a(0, ret);
        } else {
            self.set_a(n * 4, (ret & 0x3FFF_FFFF) | (n << 30));
            self.ps = (self.ps & !PS_CALLINC) | (n << PS_CALLINC_SHIFT);
        }
        self.pc = target;
    }

    fn retw(&mut self, pc: u32) {
        let a0 = self.a(0);
        let n = a0 >> 30;
        if n == 0 {
            self.exception_at(ILLEGAL, pc);
            return;
        }
        let ret = (pc & 0xC000_0000) | (a0 & 0x3FFF_FFFF);
        let owb = self.windowbase;
        self.rotate(-(n as i32));
        if self.windowstart & (1 << self.windowbase) != 0 {
            self.windowstart &= !(1 << owb);
            self.pc = ret;
        } else {
            // Window underflow: the caller's registers are on the stack.
            self.ps = (self.ps & !PS_OWB) | (owb << PS_OWB_SHIFT) | PS_EXCM;
            self.epc[1] = pc;
            self.pc = self.vecbase + [0, 0x40, 0xC0, 0x140][n as usize];
        }
    }

    fn si(&mut self, i: u32, pc: u32, r: u32, s: u32, t: u32, imm8: u32) {
        let n = t & 3;
        let m = t >> 2;
        match n {
            0 => self.pc = pc.wrapping_add(4).wrapping_add(sext(i >> 6, 18)),
            1 => {
                let a = self.a(s) as i32;
                let take = match m {
                    0 => a == 0,
                    1 => a != 0,
                    2 => a < 0,
                    _ => a >= 0,
                };
                if take {
                    self.branch(pc.wrapping_add(4).wrapping_add(sext(i >> 12, 12)));
                }
            }
            2 => {
                let a = self.a(s);
                let c = B4CONST[r as usize];
                let take = match m {
                    0 => a == c,
                    1 => a != c,
                    2 => (a as i32) < (c as i32),
                    _ => (a as i32) >= (c as i32),
                };
                if take {
                    self.branch(pc.wrapping_add(4).wrapping_add(sext(imm8, 8)));
                }
            }
            _ => match m {
                0 => {
                    // ENTRY
                    let callinc = (self.ps & PS_CALLINC) >> PS_CALLINC_SHIFT;
                    if self.ps & (PS_WOE | PS_EXCM) != PS_WOE || s > 3 {
                        self.exception_at(ILLEGAL, pc);
                        return;
                    }
                    let sp = self.a(s).wrapping_sub((i >> 12) << 3);
                    self.rotate(callinc as i32);
                    self.set_a(s, sp);
                    self.windowstart |= 1 << self.windowbase;
                }
                1 => {
                    let a = self.a(s);
                    match r {
                        0 | 1 => {
                            if self.b(s) == (r == 1) {
                                self.branch(pc.wrapping_add(4).wrapping_add(sext(imm8, 8)));
                            }
                        }
                        8..=10 => {
                            let end = pc + 4 + imm8;
                            let skip = match r {
                                9 => a == 0,
                                10 => (a as i32) <= 0,
                                _ => false,
                            };
                            self.lbeg = pc + 3;
                            self.lend = end;
                            self.lcount = a.wrapping_sub(1);
                            if skip {
                                self.pc = end;
                            }
                        }
                        _ => self.illegal(pc, i),
                    }
                }
                _ => {
                    let a = self.a(s);
                    let c = B4CONSTU[r as usize];
                    let take = if m == 2 { a < c } else { a >= c };
                    if take {
                        self.branch(pc.wrapping_add(4).wrapping_add(sext(imm8, 8)));
                    }
                }
            },
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn qrst(
        &mut self,
        bus: &mut impl Bus,
        i: u32,
        pc: u32,
        op1: u32,
        op2: u32,
        r: u32,
        s: u32,
        t: u32,
    ) {
        let a_s = self.a(s);
        let a_t = self.a(t);
        match op1 {
            0 => match op2 {
                0 => self.st0(i, pc, r, s, t),
                1 => self.set_a(r, a_s & a_t),
                2 => self.set_a(r, a_s | a_t),
                3 => self.set_a(r, a_s ^ a_t),
                4 => match r {
                    0 => self.sar = a_s & 31,
                    1 => self.sar = 32 - (a_s & 31),
                    2 => self.sar = (a_s & 3) * 8,
                    3 => self.sar = 32 - (a_s & 3) * 8,
                    4 => self.sar = s | ((t & 1) << 4),
                    6 | 7 => {}
                    8 => self.rotate(sext(t, 4) as i32),
                    14 => {
                        let x = a_s as i32;
                        let v = if x < 0 { !x } else { x } as u32;
                        self.set_a(t, if v == 0 { 31 } else { v.leading_zeros() - 1 });
                    }
                    15 => self.set_a(t, a_s.leading_zeros()),
                    _ => self.illegal(pc, i),
                },
                5 => {} // TLB operations: no MMU
                6 => match s {
                    0 => self.set_a(r, a_t.wrapping_neg()),
                    1 => self.set_a(r, (a_t as i32).unsigned_abs()),
                    _ => self.illegal(pc, i),
                },
                8 => self.set_a(r, a_s.wrapping_add(a_t)),
                9 => self.set_a(r, (a_s << 1).wrapping_add(a_t)),
                10 => self.set_a(r, (a_s << 2).wrapping_add(a_t)),
                11 => self.set_a(r, (a_s << 3).wrapping_add(a_t)),
                12 => self.set_a(r, a_s.wrapping_sub(a_t)),
                13 => self.set_a(r, (a_s << 1).wrapping_sub(a_t)),
                14 => self.set_a(r, (a_s << 2).wrapping_sub(a_t)),
                15 => self.set_a(r, (a_s << 3).wrapping_sub(a_t)),
                _ => self.illegal(pc, i),
            },
            1 => match op2 {
                0 | 1 => {
                    let sh = 32 - (t | ((op2 & 1) << 4));
                    self.set_a(r, if sh >= 32 { 0 } else { a_s << sh });
                }
                2 | 3 => self.set_a(r, ((a_t as i32) >> (s | ((op2 & 1) << 4))) as u32),
                4 => self.set_a(r, a_t >> s),
                6 => {
                    let sr = (i >> 8) & 0xFF;
                    let old = self.special(sr);
                    self.set_special(sr, a_t);
                    self.set_a(t, old);
                }
                8 => {
                    let v = ((u64::from(a_s) << 32) | u64::from(a_t)) >> self.sar.min(63);
                    self.set_a(r, v as u32);
                }
                9 => self.set_a(r, (u64::from(a_t) >> self.sar.min(63)) as u32),
                10 => {
                    let sh = 32u32.saturating_sub(self.sar);
                    self.set_a(r, ((u64::from(a_s) << sh) & 0xFFFF_FFFF) as u32);
                }
                11 => self.set_a(r, ((a_t as i32) >> self.sar.min(31)) as u32),
                12 => self.set_a(r, (a_s & 0xFFFF) * (a_t & 0xFFFF)),
                13 => self.set_a(
                    r,
                    (i32::from(a_s as i16)).wrapping_mul(i32::from(a_t as i16)) as u32,
                ),
                15 => {} // instruction-memory and cache tests
                _ => self.illegal(pc, i),
            },
            2 => match op2 {
                0 => self.set_b(r, self.b(s) && self.b(t)),
                1 => self.set_b(r, self.b(s) && !self.b(t)),
                2 => self.set_b(r, self.b(s) || self.b(t)),
                3 => self.set_b(r, self.b(s) || !self.b(t)),
                4 => self.set_b(r, self.b(s) != self.b(t)),
                8 => self.set_a(r, a_s.wrapping_mul(a_t)),
                10 => self.set_a(r, ((u64::from(a_s) * u64::from(a_t)) >> 32) as u32),
                11 => self.set_a(
                    r,
                    ((i64::from(a_s as i32) * i64::from(a_t as i32)) >> 32) as u32,
                ),
                12..=15 => {
                    if a_t == 0 {
                        self.exception_at(DIV_ZERO, pc);
                        return;
                    }
                    let v = match op2 {
                        12 => a_s / a_t,
                        13 => (a_s as i32).wrapping_div(a_t as i32) as u32,
                        14 => a_s % a_t,
                        _ => (a_s as i32).wrapping_rem(a_t as i32) as u32,
                    };
                    self.set_a(r, v);
                }
                _ => self.illegal(pc, i),
            },
            3 => match op2 {
                0 => {
                    let v = self.special((i >> 8) & 0xFF);
                    self.set_a(t, v);
                }
                1 => self.set_special((i >> 8) & 0xFF, a_t),
                2 => self.set_a(r, sext(a_s, t + 8)),
                3 => {
                    let lim = 1i64 << (t + 7);
                    let v = i64::from(a_s as i32).clamp(-lim, lim - 1);
                    self.set_a(r, v as i32 as u32);
                }
                4 => self.set_a(r, (a_s as i32).min(a_t as i32) as u32),
                5 => self.set_a(r, (a_s as i32).max(a_t as i32) as u32),
                6 => self.set_a(r, a_s.min(a_t)),
                7 => self.set_a(r, a_s.max(a_t)),
                8..=13 => {
                    let mv = match op2 {
                        8 => a_t == 0,
                        9 => a_t != 0,
                        10 => (a_t as i32) < 0,
                        11 => (a_t as i32) >= 0,
                        12 => !self.b(t),
                        _ => self.b(t),
                    };
                    if mv {
                        self.set_a(r, a_s);
                    }
                }
                14 => {
                    let v = self.user_reg((s << 4) | t);
                    self.set_a(r, v);
                }
                15 => self.set_user_reg((r << 4) | s, a_t),
                _ => self.illegal(pc, i),
            },
            4 | 5 => {
                let sh = s | ((op1 & 1) << 4);
                let mask = (1u32 << (op2 + 1)) - 1;
                self.set_a(r, (a_t >> sh) & mask);
            }
            8 => {
                if !self.fpu_ok(pc) {
                    return;
                }
                let addr = a_s.wrapping_add(a_t) & !3;
                match op2 {
                    0 | 1 => {
                        self.fr[r as usize] = f32::from_bits(bus.read32(addr));
                        if op2 == 1 {
                            self.set_a(s, a_s.wrapping_add(a_t));
                        }
                    }
                    4 | 5 => {
                        bus.write32(addr, self.fr[r as usize].to_bits());
                        if op2 == 5 {
                            self.set_a(s, a_s.wrapping_add(a_t));
                        }
                    }
                    _ => self.illegal(pc, i),
                }
            }
            9 => {
                let addr = a_s.wrapping_add((r << 2).wrapping_sub(64));
                match op2 {
                    0 => {
                        let v = bus.read32(addr & !3);
                        self.set_a(t, v);
                    }
                    4 => bus.write32(addr & !3, a_t),
                    _ => self.illegal(pc, i),
                }
            }
            10 => {
                if self.fpu_ok(pc) {
                    self.fp0(pc, i, op2, r, s, t);
                }
            }
            11 => {
                if self.fpu_ok(pc) {
                    self.fp1(pc, i, op2, r, s, t);
                }
            }
            _ => self.illegal(pc, i),
        }
    }

    fn st0(&mut self, i: u32, pc: u32, r: u32, s: u32, t: u32) {
        match r {
            0 => {
                let m = t >> 2;
                let n = t & 3;
                match (m, n) {
                    (2, 0) => self.pc = self.a(0),
                    (2, 1) => self.retw(pc),
                    (2, 2) => self.pc = self.a(s),
                    (3, _) => {
                        let target = self.a(s);
                        self.call(n, target, pc + 3);
                    }
                    _ => self.illegal(pc, i),
                }
            }
            1 => {
                // MOVSP
                let wb = self.windowbase;
                let below = ((self.windowstart | (self.windowstart << 16)) >> (wb + 16 - 3)) & 7;
                if below == 0 {
                    self.exception_at(ALLOCA, pc);
                    return;
                }
                let v = self.a(s);
                self.set_a(t, v);
            }
            2 => {} // ISYNC, MEMW, NOP and friends
            3 => match (t, s) {
                (0, 0) => {
                    self.ps &= !PS_EXCM;
                    self.pc = self.epc[1];
                }
                (0, 2) => {
                    self.ps &= !PS_EXCM;
                    self.pc = self.depc;
                }
                (0, 4) | (0, 5) => {
                    if s == 4 {
                        self.windowstart &= !(1 << self.windowbase);
                    } else {
                        self.windowstart |= 1 << self.windowbase;
                    }
                    self.windowbase = (self.ps & PS_OWB) >> PS_OWB_SHIFT;
                    self.ps &= !PS_EXCM;
                    self.pc = self.epc[1];
                }
                (1, l) if (2..=7).contains(&l) => {
                    if self.cfg.nmi != 0
                        && l == u32::from(
                            self.cfg.int_level[self.cfg.nmi.trailing_zeros() as usize],
                        )
                    {
                        self.nmi_active = false;
                    }
                    self.ps = self.eps[l as usize];
                    self.pc = self.epc[l as usize];
                }
                _ => self.illegal(pc, i),
            },
            4 => {
                // BREAK: only debuggers use it; carry on.
            }
            5 => {
                if s == 0 {
                    self.exception_at(SYSCALL, pc);
                }
            }
            6 => {
                let old = self.ps;
                self.ps = (self.ps & !PS_INTLEVEL) | s;
                self.set_a(t, old);
            }
            7 => {
                self.ps = (self.ps & !PS_INTLEVEL) | s;
                self.waiting = true;
            }
            8..=11 => {
                let width = if r < 10 { 4 } else { 8 };
                let bits = (self.br >> s) & ((1 << width) - 1);
                let full = (1 << width) - 1;
                let v = if r & 1 == 0 { bits != 0 } else { bits == full };
                self.set_b(t, v);
            }
            _ => self.illegal(pc, i),
        }
    }

    fn fp0(&mut self, pc: u32, i: u32, op2: u32, r: u32, s: u32, t: u32) {
        let (rr, ss, tt) = (r as usize, s as usize, t as usize);
        let fs = self.fr[ss];
        let ft = self.fr[tt];
        let scale = |x: f32, e: u32| f64::from(x) * f64::from(1u32 << e.min(31));
        let to_i = |v: f64| -> u32 {
            if v.is_nan() {
                0x7FFF_FFFF
            } else {
                v.clamp(f64::from(i32::MIN), f64::from(i32::MAX)) as i32 as u32
            }
        };
        match op2 {
            0 => self.fr[rr] = fs + ft,
            1 => self.fr[rr] = fs - ft,
            2 => self.fr[rr] = fs * ft,
            4 | 6 => self.fr[rr] = fs.mul_add(ft, self.fr[rr]),
            5 => self.fr[rr] = (-fs).mul_add(ft, self.fr[rr]),
            // DIVN.S: the last step of the division and square root sequences.
            7 => self.fr[rr] = fs.mul_add(ft, self.fr[rr]),
            8 => {
                let v = scale(fs, t);
                self.set_a(r, to_i(v.round_ties_even()));
            }
            9 => self.set_a(r, to_i(scale(fs, t).trunc())),
            10 => self.set_a(r, to_i(scale(fs, t).floor())),
            11 => self.set_a(r, to_i(scale(fs, t).ceil())),
            12 => self.fr[rr] = (f64::from(self.a(s) as i32) / f64::from(1u32 << t)) as f32,
            13 => self.fr[rr] = (f64::from(self.a(s)) / f64::from(1u32 << t)) as f32,
            14 => {
                let v = scale(fs, t).trunc();
                self.set_a(
                    r,
                    if v.is_nan() || v < 0.0 {
                        0
                    } else {
                        v.min(f64::from(u32::MAX)) as u32
                    },
                );
            }
            15 => match t {
                0 => self.fr[rr] = fs,
                1 => self.fr[rr] = fs.abs(),
                3 => self.fr[rr] = [0.0, 1.0, 2.0, 0.5, 0.0, 0.0, 0.0, 0.0][ss & 7],
                4 => self.set_a(r, fs.to_bits()),
                5 => self.fr[rr] = f32::from_bits(self.a(s)),
                6 => self.fr[rr] = -fs,
                // The helpers for the division and square root sequences that
                // the compiler emits. They work on the number's mantissa
                // (see `split`); MKDADJ/MKSADJ give the scale that ADDEXP and
                // ADDEXPM put back at the end. Each step is exact here, so
                // the sequence gives the correctly rounded result.
                7 => {
                    let m = split(fs).0;
                    self.fr[rr] = if m == 0.0 {
                        f32::INFINITY
                    } else {
                        (1.0 / m) as f32
                    };
                }
                8 => self.fr[rr] = 1.0 / fs,
                9 => {
                    let m = split(fs).0;
                    self.fr[rr] = if m == 0.0 {
                        f32::INFINITY
                    } else {
                        (1.0 / m.sqrt()) as f32
                    };
                }
                10 => self.fr[rr] = 1.0 / fs.sqrt(),
                11 => self.fr[rr] = -(split(fs).0 as f32),
                12 => self.fr[rr] = (f64::from(split(fs).1 / 2)).exp2() as f32,
                13 => {
                    let fr = self.fr[rr];
                    let sign = if fr.is_sign_negative() != fs.is_sign_negative() {
                        -1.0
                    } else {
                        1.0
                    };
                    self.fr[rr] = (sign * f64::from(split(fs).1 - split(fr).1).exp2()) as f32;
                }
                14 | 15 => self.fr[rr] *= fs,
                _ => self.illegal(pc, i),
            },
            _ => self.illegal(pc, i),
        }
    }

    fn fp1(&mut self, pc: u32, i: u32, op2: u32, r: u32, s: u32, t: u32) {
        let fs = self.fr[s as usize];
        let ft = self.fr[t as usize];
        let un = fs.is_nan() || ft.is_nan();
        match op2 {
            1 => self.set_b(r, un),
            2 => self.set_b(r, fs == ft),
            3 => self.set_b(r, un || fs == ft),
            4 => self.set_b(r, fs < ft),
            5 => self.set_b(r, un || fs < ft),
            6 => self.set_b(r, fs <= ft),
            7 => self.set_b(r, un || fs <= ft),
            8..=13 => {
                let a = self.a(t);
                let mv = match op2 {
                    8 => a == 0,
                    9 => a != 0,
                    10 => (a as i32) < 0,
                    11 => (a as i32) >= 0,
                    12 => !self.b(t),
                    _ => self.b(t),
                };
                if mv {
                    self.fr[r as usize] = fs;
                }
            }
            _ => self.illegal(pc, i),
        }
    }
}

/// Splits |v| into m * 2^e with m in [1, 4) and e even (the form the
/// division and square root helpers use). Zero, infinity and NaN give e = 0.
fn split(v: f32) -> (f64, i32) {
    let a = f64::from(v.abs());
    if a == 0.0 || !a.is_finite() {
        return (a, 0);
    }
    let mut e = a.log2().floor() as i32;
    let mut m = a / f64::from(e).exp2();
    // log2 can be off by one at the edges.
    if m >= 2.0 {
        m /= 2.0;
        e += 1;
    } else if m < 1.0 {
        m *= 2.0;
        e -= 1;
    }
    if e % 2 != 0 {
        m *= 2.0;
        e -= 1;
    }
    (m, e)
}
