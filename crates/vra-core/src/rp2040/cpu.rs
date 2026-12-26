//! ARM Cortex-M0+ processor core (ARMv6-M, Thumb instruction set), as used
//! in the RP2040. Includes the parts of the core that live inside the
//! processor: exceptions and interrupts (NVIC), SysTick and the system
//! control block.

/// Memory as seen by the processor.
pub trait Bus {
    fn read32(&mut self, addr: u32) -> u32;
    fn read16(&mut self, addr: u32) -> u16;
    fn read8(&mut self, addr: u32) -> u8;
    fn write32(&mut self, addr: u32, v: u32);
    fn write16(&mut self, addr: u32, v: u16);
    fn write8(&mut self, addr: u32, v: u8);
    /// Called when the processor jumps into the boot ROM's function area,
    /// so the ROM routines can be carried out directly. Returns true if
    /// handled (the core then returns to LR).
    fn rom_call(&mut self, cpu: &mut Cpu, addr: u32) -> bool;
}

const SP: usize = 13;
const LR: usize = 14;
const PC: usize = 15;

/// Exception numbers.
const NMI: u32 = 2;
const HARDFAULT: u32 = 3;
const SVCALL: u32 = 11;
const PENDSV: u32 = 14;
const SYSTICK: u32 = 15;
#[derive(Default)]
pub struct Cpu {
    pub r: [u32; 16],
    /// Condition flags.
    n: bool,
    z: bool,
    c: bool,
    v: bool,
    /// Current exception number (0 in thread mode).
    ipsr: u32,
    pub primask: bool,
    /// CONTROL.SPSEL: thread mode uses the process stack.
    spsel: bool,
    msp: u32,
    psp: u32,
    /// Exceptions currently being handled, innermost last.
    active: Vec<u32>,
    // NVIC
    pub nvic_enabled: u32,
    pub nvic_pending: u32,
    nvic_prio: [u8; 32],
    // System handlers
    pendsv: bool,
    systick_pending: bool,
    shpr2: u32,
    shpr3: u32,
    pub vtor: u32,
    scr: u32,
    // SysTick
    st_csr: u32,
    st_rvr: u32,
    st_cvr: u32,
    /// Asleep in WFI/WFE until an interrupt or event.
    pub sleeping: bool,
    /// Event register for WFE/SEV.
    pub event: bool,
    /// Something went badly wrong (lockup).
    pub fault: Option<String>,
    pub cycles: u64,
}

#[inline]
fn add_with_carry(a: u32, b: u32, carry: bool) -> (u32, bool, bool) {
    let sum = a as u64 + b as u64 + carry as u64;
    let res = sum as u32;
    let c = sum > 0xFFFF_FFFF;
    let v = ((a ^ res) & (b ^ res)) >> 31 != 0;
    (res, c, v)
}

impl Cpu {
    /// Starts from a vector table: stack pointer and reset address.
    // Memory access, with the core's own registers (0xE000_0000 and up) handled here.
    fn rd32(&mut self, bus: &mut impl Bus, addr: u32) -> u32 {
        if addr >> 28 == 0xE {
            self.ppb_read(addr & !3)
        } else {
            bus.read32(addr)
        }
    }
    fn rd16(&mut self, bus: &mut impl Bus, addr: u32) -> u16 {
        if addr >> 28 == 0xE {
            (self.ppb_read(addr & !3) >> ((addr & 2) * 8)) as u16
        } else {
            bus.read16(addr)
        }
    }
    fn rd8(&mut self, bus: &mut impl Bus, addr: u32) -> u8 {
        if addr >> 28 == 0xE {
            (self.ppb_read(addr & !3) >> ((addr & 3) * 8)) as u8
        } else {
            bus.read8(addr)
        }
    }
    fn wr32(&mut self, bus: &mut impl Bus, addr: u32, v: u32) {
        if addr >> 28 == 0xE {
            self.ppb_write(addr & !3, v)
        } else {
            bus.write32(addr, v)
        }
    }
    fn wr16(&mut self, bus: &mut impl Bus, addr: u32, v: u16) {
        if addr >> 28 == 0xE {
            self.ppb_write(addr & !3, v as u32)
        } else {
            bus.write16(addr, v)
        }
    }
    fn wr8(&mut self, bus: &mut impl Bus, addr: u32, v: u8) {
        if addr >> 28 == 0xE {
            self.ppb_write(addr & !3, v as u32)
        } else {
            bus.write8(addr, v)
        }
    }

    pub fn reset(&mut self, bus: &mut impl Bus, vtor: u32) {
        *self = Cpu::default();
        self.vtor = vtor;
        self.msp = self.rd32(bus, vtor) & !3;
        self.r[SP] = self.msp;
        self.r[PC] = self.rd32(bus, vtor + 4) & !1;
        self.r[LR] = 0xFFFF_FFFF;
    }

    pub fn xpsr(&self) -> u32 {
        (self.n as u32) << 31
            | (self.z as u32) << 30
            | (self.c as u32) << 29
            | (self.v as u32) << 28
            | 1 << 24
            | self.ipsr
    }

    fn set_nz(&mut self, v: u32) {
        self.n = v >> 31 != 0;
        self.z = v == 0;
    }

    /// Sets the flags as CMP a, b would.
    pub fn set_cmp_flags(&mut self, a: u32, b: u32) {
        let (res, c, v) = add_with_carry(a, !b, true);
        self.set_nz(res);
        self.c = c;
        self.v = v;
    }

    pub fn set_flags(&mut self, n: bool, z: bool, c: bool, v: bool) {
        self.n = n;
        self.z = z;
        self.c = c;
        self.v = v;
    }

    fn handler_mode(&self) -> bool {
        self.ipsr != 0
    }

    // ---------- Stack pointers ----------

    /// Writes SP into the banked register it belongs to.
    fn sync_sp_out(&mut self) {
        if !self.handler_mode() && self.spsel {
            self.psp = self.r[SP];
        } else {
            self.msp = self.r[SP];
        }
    }

    fn sync_sp_in(&mut self) {
        self.r[SP] = if !self.handler_mode() && self.spsel {
            self.psp
        } else {
            self.msp
        };
    }

    // ---------- Exceptions ----------

    fn exception_priority(&self, exc: u32) -> i32 {
        match exc {
            NMI => -2,
            HARDFAULT => -1,
            SVCALL => (self.shpr2 >> 30) as i32,
            PENDSV => ((self.shpr3 >> 22) & 3) as i32,
            SYSTICK => (self.shpr3 >> 30) as i32,
            n if n >= 16 => (self.nvic_prio[(n - 16) as usize] >> 6) as i32,
            _ => 4,
        }
    }

    fn execution_priority(&self) -> i32 {
        let mut p = 4;
        for &e in &self.active {
            p = p.min(self.exception_priority(e));
        }
        if self.primask {
            p = p.min(0);
        }
        p
    }

    /// The pending exception that should be taken now, if any.
    fn pending_exception(&self) -> Option<u32> {
        if !self.pendsv && !self.systick_pending && self.nvic_pending & self.nvic_enabled == 0 {
            return None;
        }
        let mut best: Option<(i32, u32)> = None;
        let mut consider = |exc: u32, prio: i32| {
            if best.is_none_or_lower(prio, exc) {
                best = Some((prio, exc));
            }
        };
        if self.pendsv {
            consider(PENDSV, self.exception_priority(PENDSV));
        }
        if self.systick_pending {
            consider(SYSTICK, self.exception_priority(SYSTICK));
        }
        let mut irqs = self.nvic_pending & self.nvic_enabled;
        while irqs != 0 {
            let i = irqs.trailing_zeros();
            irqs &= irqs - 1;
            consider(16 + i, self.exception_priority(16 + i));
        }
        let (prio, exc) = best?;
        (prio < self.execution_priority()).then_some(exc)
    }

    /// True if some interrupt would wake the core (WFI), even if masked.
    fn wake_pending(&self) -> bool {
        self.pendsv || self.systick_pending || self.nvic_pending & self.nvic_enabled != 0
    }

    fn take_exception(&mut self, bus: &mut impl Bus, exc: u32) {
        // Push the frame on the current stack.
        let mut sp = self.r[SP];
        let align = sp & 4 != 0;
        if align {
            sp -= 4;
        }
        sp -= 32;
        let ret_addr = self.r[PC];
        let frame = [
            self.r[0],
            self.r[1],
            self.r[2],
            self.r[3],
            self.r[12],
            self.r[LR],
            ret_addr,
            self.xpsr() | (align as u32) << 9,
        ];
        for (i, w) in frame.iter().enumerate() {
            self.wr32(bus, sp + 4 * i as u32, *w);
        }
        self.r[SP] = sp;
        self.sync_sp_out();
        let exc_return = if self.handler_mode() {
            0xFFFF_FFF1
        } else if self.spsel {
            0xFFFF_FFFD
        } else {
            0xFFFF_FFF9
        };
        match exc {
            PENDSV => self.pendsv = false,
            SYSTICK => self.systick_pending = false,
            n if n >= 16 => self.nvic_pending &= !(1 << (n - 16)),
            _ => {}
        }
        self.ipsr = exc;
        self.active.push(exc);
        self.sync_sp_in();
        self.r[LR] = exc_return;
        self.r[PC] = self.rd32(bus, self.vtor + 4 * exc) & !1;
        self.cycles += 15;
        self.sleeping = false;
    }

    fn exception_return(&mut self, bus: &mut impl Bus, exc_return: u32) {
        let done = self.active.pop();
        if done.is_none() {
            self.lockup("return from an exception that was not active");
            return;
        }
        let to_thread = exc_return & 0xF != 1;
        self.sync_sp_out();
        if to_thread {
            self.ipsr = 0;
            self.spsel = exc_return & 0xF == 0xD;
        } else {
            self.ipsr = self.active.last().copied().unwrap_or(0);
        }
        self.sync_sp_in();
        let sp = self.r[SP];
        let mut f = [0u32; 8];
        for (i, w) in f.iter_mut().enumerate() {
            *w = self.rd32(bus, sp + 4 * i as u32);
        }
        self.r[0] = f[0];
        self.r[1] = f[1];
        self.r[2] = f[2];
        self.r[3] = f[3];
        self.r[12] = f[4];
        self.r[LR] = f[5];
        self.r[PC] = f[6] & !1;
        let psr = f[7];
        self.n = psr >> 31 != 0;
        self.z = psr >> 30 & 1 != 0;
        self.c = psr >> 29 & 1 != 0;
        self.v = psr >> 28 & 1 != 0;
        let mut new_sp = sp + 32;
        if psr & (1 << 9) != 0 {
            new_sp += 4;
        }
        self.r[SP] = new_sp;
        self.sync_sp_out();
        if !to_thread {
            // Back in a handler: IPSR comes from the frame.
            self.ipsr = psr & 0x3F;
        }
        self.cycles += 10;
    }

    fn lockup(&mut self, why: &str) {
        if self.fault.is_none() {
            self.fault = Some(format!(
                "The Pico's processor stopped: {why} (at address {:#010x}).",
                self.r[PC]
            ));
        }
    }

    /// Branch to an address, handling interworking and exception return.
    fn bx(&mut self, bus: &mut impl Bus, target: u32) {
        if self.handler_mode() && target >> 28 == 0xF {
            self.exception_return(bus, target);
        } else {
            if target & 1 == 0 {
                self.lockup("tried to switch to ARM mode");
            }
            self.r[PC] = target & !1;
        }
    }

    // ---------- System registers (PPB) ----------

    /// Reads the core's own registers at 0xE000_0000.
    pub fn ppb_read(&mut self, addr: u32) -> u32 {
        match addr {
            0xE000_E010 => {
                let v = self.st_csr;
                self.st_csr &= !(1 << 16);
                v
            }
            0xE000_E014 => self.st_rvr,
            0xE000_E018 => self.st_cvr,
            0xE000_E01C => 0x4000_0000 | 12_499, // 10 ms at 1.25 MHz reference: no ref clock
            0xE000_E100 | 0xE000_E180 => self.nvic_enabled,
            0xE000_E200 | 0xE000_E280 => self.nvic_pending,
            0xE000_E400..=0xE000_E41F => {
                let i = (addr - 0xE000_E400) as usize;
                u32::from_le_bytes([
                    self.nvic_prio[i],
                    self.nvic_prio[i + 1],
                    self.nvic_prio[i + 2],
                    self.nvic_prio[i + 3],
                ])
            }
            0xE000_ED00 => 0x410C_C601, // CPUID: Cortex-M0+
            0xE000_ED04 => {
                let pending = self.pending_exception().unwrap_or(0);
                (self.pendsv as u32) << 28
                    | (self.systick_pending as u32) << 26
                    | (pending & 0x3F) << 12
                    | self.ipsr
            }
            0xE000_ED08 => self.vtor,
            0xE000_ED0C => 0xFA05_0000,
            0xE000_ED10 => self.scr,
            0xE000_ED14 => 0x208,
            0xE000_ED1C => self.shpr2,
            0xE000_ED20 => self.shpr3,
            _ => 0,
        }
    }

    pub fn ppb_write(&mut self, addr: u32, v: u32) {
        match addr {
            0xE000_E010 => self.st_csr = (self.st_csr & (1 << 16)) | (v & 7),
            0xE000_E014 => self.st_rvr = v & 0x00FF_FFFF,
            0xE000_E018 => {
                self.st_cvr = 0;
                self.st_csr &= !(1 << 16);
            }
            0xE000_E100 => self.nvic_enabled |= v,
            0xE000_E180 => self.nvic_enabled &= !v,
            0xE000_E200 => self.nvic_pending |= v,
            0xE000_E280 => self.nvic_pending &= !v,
            0xE000_E400..=0xE000_E41F => {
                let i = (addr - 0xE000_E400) as usize;
                for (k, b) in v.to_le_bytes().iter().enumerate() {
                    self.nvic_prio[i + k] = b & 0xC0;
                }
            }
            0xE000_ED04 => {
                if v & (1 << 28) != 0 {
                    self.pendsv = true;
                }
                if v & (1 << 27) != 0 {
                    self.pendsv = false;
                }
                if v & (1 << 26) != 0 {
                    self.systick_pending = true;
                }
                if v & (1 << 25) != 0 {
                    self.systick_pending = false;
                }
            }
            0xE000_ED08 => self.vtor = v & 0xFFFF_FF00,
            0xE000_ED10 => self.scr = v & 0x16,
            0xE000_ED1C => self.shpr2 = v & 0xC000_0000,
            0xE000_ED20 => self.shpr3 = v & 0xC0C0_0000,
            _ => {}
        }
    }

    /// Advances SysTick by `cycles` processor clocks.
    pub fn tick_systick(&mut self, cycles: u64) {
        if self.st_csr & 1 == 0 || self.st_csr & 4 == 0 {
            return;
        }
        let mut left = cycles;
        while left > 0 {
            if self.st_cvr as u64 >= left {
                self.st_cvr -= left as u32;
                if self.st_cvr == 0 {
                    self.systick_wrap();
                }
                break;
            }
            left -= self.st_cvr as u64 + 1;
            self.systick_wrap();
        }
    }

    fn systick_wrap(&mut self) {
        self.st_cvr = self.st_rvr;
        self.st_csr |= 1 << 16;
        if self.st_csr & 2 != 0 {
            self.systick_pending = true;
        }
        if self.st_rvr == 0 {
            // A reload of 0 stops the counter.
            self.st_csr &= !1;
        }
    }

    /// Cycles until SysTick next fires, if it is running with interrupts.
    pub fn systick_due(&self) -> Option<u64> {
        (self.st_csr & 7 == 7).then_some(self.st_cvr as u64 + 1)
    }

    // ---------- Running ----------

    /// Runs one instruction (or takes one exception). Returns the cycles used.
    pub fn step(&mut self, bus: &mut impl Bus) -> u64 {
        let start = self.cycles;
        if let Some(exc) = self.pending_exception() {
            self.take_exception(bus, exc);
            return self.cycles - start;
        }
        if self.sleeping {
            if self.wake_pending() || self.event {
                self.sleeping = false;
                self.event = false;
            } else {
                self.cycles += 1;
                return 1;
            }
        }
        let pc = self.r[PC];
        if pc < 0x4000 && bus.rom_call(self, pc) {
            let lr = self.r[LR];
            self.bx(bus, lr);
            self.cycles += 4;
            return self.cycles - start;
        }
        let op = self.rd16(bus, pc);
        self.r[PC] = pc.wrapping_add(2);
        self.cycles += 1;
        self.exec(bus, op, pc);
        self.cycles - start
    }

    /// Reads a register as an operand (PC reads as instruction address + 4).
    #[inline]
    fn rd(&self, n: usize, pc: u32) -> u32 {
        if n == PC {
            pc.wrapping_add(4)
        } else {
            self.r[n]
        }
    }

    fn cond(&self, c: u16) -> bool {
        match c {
            0 => self.z,
            1 => !self.z,
            2 => self.c,
            3 => !self.c,
            4 => self.n,
            5 => !self.n,
            6 => self.v,
            7 => !self.v,
            8 => self.c && !self.z,
            9 => !self.c || self.z,
            10 => self.n == self.v,
            11 => self.n != self.v,
            12 => !self.z && self.n == self.v,
            13 => self.z || self.n != self.v,
            _ => true,
        }
    }

    fn write_reg(&mut self, bus: &mut impl Bus, d: usize, v: u32) {
        if d == PC {
            self.r[PC] = v & !1;
            self.cycles += 1;
        } else {
            self.r[d] = v;
        }
        let _ = bus;
    }

    fn exec(&mut self, bus: &mut impl Bus, op: u16, pc: u32) {
        let lo3 = |s: u16| (s & 7) as usize;
        match op >> 11 {
            0b00000..=0b00010 => {
                // LSL, LSR, ASR (immediate)
                let imm = ((op >> 6) & 0x1F) as u32;
                let m = self.r[lo3(op >> 3)];
                let d = lo3(op);
                let res = match op >> 11 {
                    0 => {
                        if imm == 0 {
                            m
                        } else {
                            self.c = (m >> (32 - imm)) & 1 != 0;
                            m << imm
                        }
                    }
                    1 => {
                        let s = if imm == 0 { 32 } else { imm };
                        self.c = (m >> (s - 1)) & 1 != 0;
                        if s == 32 {
                            0
                        } else {
                            m >> s
                        }
                    }
                    _ => {
                        let s = if imm == 0 { 32 } else { imm };
                        self.c = ((m as i32) >> (s - 1).min(31)) & 1 != 0;
                        ((m as i32) >> s.min(31)) as u32
                    }
                };
                self.r[d] = res;
                self.set_nz(res);
            }
            0b00011 => {
                // ADD/SUB register or 3-bit immediate
                let n = self.r[lo3(op >> 3)];
                let d = lo3(op);
                let x = if op & 0x0400 != 0 {
                    ((op >> 6) & 7) as u32
                } else {
                    self.r[lo3(op >> 6)]
                };
                let (res, c, v) = if op & 0x0200 != 0 {
                    add_with_carry(n, !x, true)
                } else {
                    add_with_carry(n, x, false)
                };
                self.r[d] = res;
                self.set_nz(res);
                self.c = c;
                self.v = v;
            }
            0b00100..=0b00111 => {
                // MOV, CMP, ADD, SUB with 8-bit immediate
                let d = lo3(op >> 8);
                let imm = (op & 0xFF) as u32;
                match (op >> 11) & 3 {
                    0 => {
                        self.r[d] = imm;
                        self.set_nz(imm);
                    }
                    1 => self.set_cmp_flags(self.r[d], imm),
                    2 => {
                        let (res, c, v) = add_with_carry(self.r[d], imm, false);
                        self.r[d] = res;
                        self.set_nz(res);
                        self.c = c;
                        self.v = v;
                    }
                    _ => {
                        let (res, c, v) = add_with_carry(self.r[d], !imm, true);
                        self.r[d] = res;
                        self.set_nz(res);
                        self.c = c;
                        self.v = v;
                    }
                }
            }
            0b01000 => {
                if op & 0x0400 == 0 {
                    self.data_processing(op);
                } else {
                    self.special_data(bus, op, pc);
                }
            }
            0b01001 => {
                // LDR (literal)
                let d = lo3(op >> 8);
                let addr = (pc.wrapping_add(4) & !3).wrapping_add(((op & 0xFF) as u32) << 2);
                self.r[d] = self.rd32(bus, addr);
                self.cycles += 1;
            }
            0b01010 | 0b01011 => {
                // Load/store with register offset
                let addr = self.r[lo3(op >> 3)].wrapping_add(self.r[lo3(op >> 6)]);
                let t = lo3(op);
                self.cycles += 1;
                match (op >> 9) & 7 {
                    0 => self.wr32(bus, addr, self.r[t]),
                    1 => self.wr16(bus, addr, self.r[t] as u16),
                    2 => self.wr8(bus, addr, self.r[t] as u8),
                    3 => self.r[t] = self.rd8(bus, addr) as i8 as i32 as u32,
                    4 => self.r[t] = self.rd32(bus, addr),
                    5 => self.r[t] = self.rd16(bus, addr) as u32,
                    6 => self.r[t] = self.rd8(bus, addr) as u32,
                    _ => self.r[t] = self.rd16(bus, addr) as i16 as i32 as u32,
                }
            }
            0b01100..=0b01111 => {
                // STR/LDR/STRB/LDRB with 5-bit immediate
                let imm = ((op >> 6) & 0x1F) as u32;
                let n = self.r[lo3(op >> 3)];
                let t = lo3(op);
                self.cycles += 1;
                match (op >> 11) & 3 {
                    0 => self.wr32(bus, n.wrapping_add(imm << 2), self.r[t]),
                    1 => self.r[t] = self.rd32(bus, n.wrapping_add(imm << 2)),
                    2 => self.wr8(bus, n.wrapping_add(imm), self.r[t] as u8),
                    _ => self.r[t] = self.rd8(bus, n.wrapping_add(imm)) as u32,
                }
            }
            0b10000 | 0b10001 => {
                // STRH/LDRH immediate
                let imm = ((op >> 6) & 0x1F) as u32;
                let addr = self.r[lo3(op >> 3)].wrapping_add(imm << 1);
                let t = lo3(op);
                self.cycles += 1;
                if op & 0x0800 == 0 {
                    self.wr16(bus, addr, self.r[t] as u16);
                } else {
                    self.r[t] = self.rd16(bus, addr) as u32;
                }
            }
            0b10010 | 0b10011 => {
                // STR/LDR SP-relative
                let t = lo3(op >> 8);
                let addr = self.r[SP].wrapping_add(((op & 0xFF) as u32) << 2);
                self.cycles += 1;
                if op & 0x0800 == 0 {
                    self.wr32(bus, addr, self.r[t]);
                } else {
                    self.r[t] = self.rd32(bus, addr);
                }
            }
            0b10100 => {
                // ADR
                let d = lo3(op >> 8);
                self.r[d] = (pc.wrapping_add(4) & !3).wrapping_add(((op & 0xFF) as u32) << 2);
            }
            0b10101 => {
                // ADD Rd, SP, #imm
                let d = lo3(op >> 8);
                self.r[d] = self.r[SP].wrapping_add(((op & 0xFF) as u32) << 2);
            }
            0b10110 | 0b10111 => self.misc(bus, op),
            0b11000 => {
                // STM (increment after, writeback)
                let n = lo3(op >> 8);
                let mut addr = self.r[n];
                for i in 0..8 {
                    if op & (1 << i) != 0 {
                        self.wr32(bus, addr, self.r[i]);
                        addr = addr.wrapping_add(4);
                        self.cycles += 1;
                    }
                }
                self.r[n] = addr;
            }
            0b11001 => {
                // LDM (writeback unless the base is in the list)
                let n = lo3(op >> 8);
                let mut addr = self.r[n];
                for i in 0..8 {
                    if op & (1 << i) != 0 {
                        self.r[i] = self.rd32(bus, addr);
                        addr = addr.wrapping_add(4);
                        self.cycles += 1;
                    }
                }
                if op & (1 << n) == 0 {
                    self.r[n] = addr;
                }
            }
            0b11010 | 0b11011 => {
                let c = (op >> 8) & 0xF;
                match c {
                    0xE => self.lockup("undefined instruction"),
                    0xF => {
                        // SVC
                        self.take_exception_now(bus, SVCALL);
                    }
                    _ => {
                        if self.cond(c) {
                            let off = ((op & 0xFF) as i8 as i32) << 1;
                            self.r[PC] = pc.wrapping_add(4).wrapping_add(off as u32);
                            self.cycles += 1;
                        }
                    }
                }
            }
            0b11100 => {
                // B (unconditional)
                let off = (((op & 0x7FF) as i32) << 21) >> 20;
                self.r[PC] = pc.wrapping_add(4).wrapping_add(off as u32);
                self.cycles += 1;
            }
            _ => {
                // 32-bit instructions
                let op2 = self.rd16(bus, pc.wrapping_add(2));
                self.r[PC] = pc.wrapping_add(4);
                self.exec32(bus, op, op2, pc);
            }
        }
    }

    /// SVC and faults are taken at once, ahead of other pending exceptions.
    fn take_exception_now(&mut self, bus: &mut impl Bus, exc: u32) {
        if self.exception_priority(exc) >= self.execution_priority() {
            self.lockup("a fault or SVC happened where it could not be handled");
            return;
        }
        self.take_exception(bus, exc);
    }

    fn data_processing(&mut self, op: u16) {
        let d = (op & 7) as usize;
        let m = self.r[((op >> 3) & 7) as usize];
        let a = self.r[d];
        match (op >> 6) & 0xF {
            0x0 => {
                let r = a & m;
                self.r[d] = r;
                self.set_nz(r);
            }
            0x1 => {
                let r = a ^ m;
                self.r[d] = r;
                self.set_nz(r);
            }
            0x2 => {
                // LSL register
                let s = m & 0xFF;
                let r = if s == 0 {
                    a
                } else if s < 32 {
                    self.c = (a >> (32 - s)) & 1 != 0;
                    a << s
                } else {
                    self.c = s == 32 && a & 1 != 0;
                    0
                };
                self.r[d] = r;
                self.set_nz(r);
            }
            0x3 => {
                // LSR register
                let s = m & 0xFF;
                let r = if s == 0 {
                    a
                } else if s < 32 {
                    self.c = (a >> (s - 1)) & 1 != 0;
                    a >> s
                } else {
                    self.c = s == 32 && a >> 31 != 0;
                    0
                };
                self.r[d] = r;
                self.set_nz(r);
            }
            0x4 => {
                // ASR register
                let s = m & 0xFF;
                let r = if s == 0 {
                    a
                } else if s < 32 {
                    self.c = ((a as i32) >> (s - 1)) & 1 != 0;
                    ((a as i32) >> s) as u32
                } else {
                    self.c = a >> 31 != 0;
                    ((a as i32) >> 31) as u32
                };
                self.r[d] = r;
                self.set_nz(r);
            }
            0x5 => {
                let (r, c, v) = add_with_carry(a, m, self.c);
                self.r[d] = r;
                self.set_nz(r);
                self.c = c;
                self.v = v;
            }
            0x6 => {
                let (r, c, v) = add_with_carry(a, !m, self.c);
                self.r[d] = r;
                self.set_nz(r);
                self.c = c;
                self.v = v;
            }
            0x7 => {
                // ROR register
                let s = m & 0xFF;
                let r = if s == 0 {
                    a
                } else {
                    let k = s & 31;
                    let r = a.rotate_right(k);
                    self.c = r >> 31 != 0;
                    r
                };
                self.r[d] = r;
                self.set_nz(r);
            }
            0x8 => self.set_nz(a & m),
            0x9 => {
                // RSB (NEG)
                let (r, c, v) = add_with_carry(!m, 0, true);
                self.r[d] = r;
                self.set_nz(r);
                self.c = c;
                self.v = v;
            }
            0xA => self.set_cmp_flags(a, m),
            0xB => {
                let (r, c, v) = add_with_carry(a, m, false);
                self.set_nz(r);
                self.c = c;
                self.v = v;
            }
            0xC => {
                let r = a | m;
                self.r[d] = r;
                self.set_nz(r);
            }
            0xD => {
                let r = a.wrapping_mul(m);
                self.r[d] = r;
                self.set_nz(r);
            }
            0xE => {
                let r = a & !m;
                self.r[d] = r;
                self.set_nz(r);
            }
            _ => {
                let r = !m;
                self.r[d] = r;
                self.set_nz(r);
            }
        }
    }

    fn special_data(&mut self, bus: &mut impl Bus, op: u16, pc: u32) {
        let m = ((op >> 3) & 0xF) as usize;
        let d = ((op & 7) | ((op >> 4) & 8)) as usize;
        match (op >> 8) & 3 {
            0 => {
                // ADD (high registers)
                let r = self.rd(d, pc).wrapping_add(self.rd(m, pc));
                if d == SP {
                    self.r[SP] = r & !3;
                } else {
                    self.write_reg(bus, d, r);
                }
            }
            1 => self.set_cmp_flags(self.rd(d, pc), self.rd(m, pc)),
            2 => {
                // MOV (high registers)
                let v = self.rd(m, pc);
                if d == SP {
                    self.r[SP] = v & !3;
                } else {
                    self.write_reg(bus, d, v);
                }
            }
            _ => {
                // BX / BLX
                let target = self.rd(m, pc);
                if op & 0x80 != 0 {
                    self.r[LR] = pc.wrapping_add(2) | 1;
                }
                self.bx(bus, target);
                self.cycles += 2;
            }
        }
    }

    fn misc(&mut self, bus: &mut impl Bus, op: u16) {
        match (op >> 8) & 0xF {
            0x0 => {
                // ADD/SUB SP, SP, #imm7
                let imm = ((op & 0x7F) as u32) << 2;
                self.r[SP] = if op & 0x80 == 0 {
                    self.r[SP].wrapping_add(imm)
                } else {
                    self.r[SP].wrapping_sub(imm)
                };
            }
            0x2 => {
                let m = self.r[((op >> 3) & 7) as usize];
                let d = (op & 7) as usize;
                self.r[d] = match (op >> 6) & 3 {
                    0 => m as i16 as i32 as u32,
                    1 => m as i8 as i32 as u32,
                    2 => m & 0xFFFF,
                    _ => m & 0xFF,
                };
            }
            0x4 | 0x5 => {
                // PUSH
                let count = (op & 0xFF).count_ones() + ((op >> 8) & 1) as u32;
                let mut addr = self.r[SP].wrapping_sub(4 * count);
                self.r[SP] = addr;
                for i in 0..8 {
                    if op & (1 << i) != 0 {
                        self.wr32(bus, addr, self.r[i]);
                        addr += 4;
                    }
                }
                if op & 0x100 != 0 {
                    self.wr32(bus, addr, self.r[LR]);
                }
                self.cycles += count as u64;
            }
            0x6 => {
                // CPS
                if op & 0xFFEF == 0xB662 {
                    self.primask = op & 0x10 != 0;
                }
            }
            0xA => {
                let m = self.r[((op >> 3) & 7) as usize];
                let d = (op & 7) as usize;
                self.r[d] = match (op >> 6) & 3 {
                    0 => m.swap_bytes(),
                    1 => ((m & 0x00FF_00FF) << 8) | ((m & 0xFF00_FF00) >> 8),
                    3 => (m as u16).swap_bytes() as i16 as i32 as u32,
                    _ => {
                        self.lockup("undefined instruction");
                        m
                    }
                };
            }
            0xC | 0xD => {
                // POP
                let mut addr = self.r[SP];
                for i in 0..8 {
                    if op & (1 << i) != 0 {
                        self.r[i] = self.rd32(bus, addr);
                        addr += 4;
                        self.cycles += 1;
                    }
                }
                if op & 0x100 != 0 {
                    let target = self.rd32(bus, addr);
                    addr += 4;
                    self.r[SP] = addr;
                    self.bx(bus, target);
                    self.cycles += 3;
                } else {
                    self.r[SP] = addr;
                }
            }
            0xE => {
                // BKPT: ignore (no debugger attached)
            }
            0xF => match op & 0xFF {
                0x20 | 0x30 => {
                    // WFE / WFI
                    if op & 0x10 == 0 && self.event {
                        self.event = false;
                    } else {
                        self.sleeping = true;
                    }
                }
                0x40 => self.event = true, // SEV
                _ => {}                    // NOP, YIELD
            },
            _ => self.lockup("undefined instruction"),
        }
    }

    fn exec32(&mut self, _bus: &mut impl Bus, op1: u16, op2: u16, pc: u32) {
        if op1 & 0xF800 == 0xF000 && op2 & 0xD000 == 0xD000 {
            // BL
            let s = ((op1 >> 10) & 1) as u32;
            let j1 = ((op2 >> 13) & 1) as u32;
            let j2 = ((op2 >> 11) & 1) as u32;
            let i1 = !(j1 ^ s) & 1;
            let i2 = !(j2 ^ s) & 1;
            let imm = (s << 24)
                | (i1 << 23)
                | (i2 << 22)
                | (((op1 & 0x3FF) as u32) << 12)
                | (((op2 & 0x7FF) as u32) << 1);
            let off = ((imm << 7) as i32) >> 7;
            self.r[LR] = pc.wrapping_add(4) | 1;
            self.r[PC] = pc.wrapping_add(4).wrapping_add(off as u32);
            self.cycles += 3;
            return;
        }
        if op1 & 0xFFF0 == 0xF380 && op2 & 0xFF00 == 0x8800 {
            // MSR
            let v = self.r[(op1 & 0xF) as usize];
            match op2 & 0xFF {
                0..=3 => {
                    self.n = v >> 31 != 0;
                    self.z = v >> 30 & 1 != 0;
                    self.c = v >> 29 & 1 != 0;
                    self.v = v >> 28 & 1 != 0;
                }
                8 => {
                    self.msp = v & !3;
                    if self.handler_mode() || !self.spsel {
                        self.r[SP] = self.msp;
                    }
                }
                9 => {
                    self.psp = v & !3;
                    if !self.handler_mode() && self.spsel {
                        self.r[SP] = self.psp;
                    }
                }
                16 => self.primask = v & 1 != 0,
                20 if !self.handler_mode() => {
                    self.sync_sp_out();
                    self.spsel = v & 2 != 0;
                    self.sync_sp_in();
                }
                _ => {}
            }
            self.cycles += 3;
            return;
        }
        if op1 == 0xF3EF && op2 & 0xF000 == 0x8000 {
            // MRS
            let d = ((op2 >> 8) & 0xF) as usize;
            self.sync_sp_out();
            self.r[d] = match op2 & 0xFF {
                0..=7 => {
                    let mut x = 0;
                    if op2 & 0xFF & 1 != 0 {
                        x |= self.ipsr;
                    }
                    if op2 & 0xFF & 4 == 0 {
                        x |= self.xpsr() & 0xF000_0000;
                    }
                    x
                }
                8 => self.msp,
                9 => self.psp,
                16 => self.primask as u32,
                20 => (self.spsel as u32) << 1,
                _ => 0,
            };
            self.cycles += 3;
            return;
        }
        if op1 == 0xF3BF && op2 & 0xFF00 == 0x8F00 {
            // DSB, DMB, ISB
            self.cycles += 3;
            return;
        }
        self.lockup("undefined 32-bit instruction");
    }
}

trait BestExt {
    fn is_none_or_lower(&self, prio: i32, exc: u32) -> bool;
}

impl BestExt for Option<(i32, u32)> {
    /// True when (prio, exc) beats the current best: lower priority value
    /// first, then lower exception number.
    fn is_none_or_lower(&self, prio: i32, exc: u32) -> bool {
        match self {
            None => true,
            Some((p, e)) => prio < *p || (prio == *p && exc < *e),
        }
    }
}
