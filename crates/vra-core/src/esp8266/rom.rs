//! The ESP8266 mask ROM routines the Arduino core, the ESP8266 SDK and
//! MicroPython call, carried out in Rust. This includes the ROM's task
//! scheduler (ets_task / ets_post / ets_run) and its level-1 interrupt
//! dispatcher; both call back into the program, which returns to "magic"
//! ROM addresses so the scheduler or dispatcher can carry on.

use std::collections::{HashMap, VecDeque};

use super::periph::GPIO;
use super::{System, FLASH_SIZE};
use crate::esp32::cpu::Cpu;

/// The program returns here from an interrupt handler.
const ISR_RET: u32 = 0x4000_FF00;
/// ... from a task handler started by ets_run.
const RUN_RET: u32 = 0x4000_FF04;
/// ... from the idle callback.
const IDLE_RET: u32 = 0x4000_FF08;
/// Entries of the PHY routine table point here, 4 bytes apart (0..128).
const PHY_STUB: u32 = 0x4000_FC00;
/// The exception table entry for causes that are not handled.
const BAD_EXC: u32 = 0x4000_FF14;
/// The ROM's level-1 interrupt handler (_xtos_l1int_handler).
const L1INT: u32 = 0x4000_048C;
/// Table of PHY routines given out by phy_get_romfuncs (in ROM data RAM).
const PHY_TABLE: u32 = 0x3FFF_D000;

const PS_EXCM: u32 = 1 << 4;

struct Task {
    func: u32,
    queue: u32,
    events: VecDeque<(u32, u32)>,
}

/// Interrupt handlers still to be called, and the interrupted program.
struct IsrRun {
    saved: Box<Cpu>,
    todo: Vec<u32>,
    sp: u32,
}

#[derive(Default)]
pub struct RomState {
    tasks: HashMap<u32, Task>,
    idle: Option<(u32, u32)>,
    isr: HashMap<u32, (u32, u32)>,
    isr_run: Option<IsrRun>,
    run_sp: u32,
    putc1: u32,
    rand: u32,
    cpu_mhz: u32,
    i2c: HashMap<(u32, u32), u32>,
    /// Text printed by the ROM's printf (debug messages of the SDK).
    pub log: Vec<u8>,
}

impl RomState {
    /// For debugging: the interrupt handlers and tasks set up so far.
    pub fn describe(&self) -> String {
        let mut isr: Vec<_> = self.isr.iter().collect();
        isr.sort();
        let mut tasks: Vec<_> = self
            .tasks
            .iter()
            .map(|(p, t)| (p, t.func, t.events.len()))
            .collect();
        tasks.sort();
        format!("isr {isr:x?}\ntasks {tasks:x?}\nidle {:x?}", self.idle)
    }
}

pub fn init(sys: &mut System) {
    // Exception table: level-1 interrupts go to the ROM dispatcher.
    for cause in 0..64u32 {
        let h = if cause == 4 { L1INT } else { BAD_EXC };
        sys.write32(0x3FFF_C000 + cause * 4, h);
    }
    for k in 0..128 {
        sys.write32(PHY_TABLE + k * 4, PHY_STUB + k * 4);
    }
    // flashchip points to: ID, size 4 MB, block, sector, page, status mask.
    sys.write32(0x3FFF_C714, 0x3FFF_C718);
    for (k, v) in [
        0x0016_40EF,
        FLASH_SIZE as u32,
        0x1_0000,
        0x1000,
        0x100,
        0xFFFF,
    ]
    .into_iter()
    .enumerate()
    {
        sys.write32(0x3FFF_C718 + 4 * k as u32, v);
    }
    sys.rom.cpu_mhz = 80;
    sys.rom.rand = 1;
}

fn cstr(sys: &mut System, mut addr: u32) -> Vec<u8> {
    let mut v = Vec::new();
    while v.len() < 1024 {
        let b = sys.read8(addr);
        if b == 0 {
            break;
        }
        v.push(b);
        addr += 1;
    }
    v
}

fn strlen(sys: &mut System, s: u32, max: u32) -> u32 {
    let mut n = 0;
    while n < max && sys.read8(s.wrapping_add(n)) != 0 {
        n += 1;
    }
    n
}

fn cmp(sys: &mut System, a: u32, b: u32, n: u32, nul: bool) -> u32 {
    for k in 0..n {
        let (x, y) = (sys.read8(a.wrapping_add(k)), sys.read8(b.wrapping_add(k)));
        if x != y {
            return (i32::from(x) - i32::from(y)) as u32;
        }
        if nul && x == 0 {
            return 0;
        }
    }
    0
}

fn copy(sys: &mut System, d: u32, s: u32, n: u32) {
    let data = sys.read_bytes(s, n);
    sys.write_bytes(d, &data);
}

/// printf; `arg(k)` gives the k-th value after the format.
fn printf(sys: &mut System, fmt: u32, arg: &dyn Fn(&mut System, u32) -> u32) -> Vec<u8> {
    let fmt = cstr(sys, fmt);
    let mut out = Vec::new();
    let mut argi = 0;
    let mut i = 0;
    while i < fmt.len() {
        let c = fmt[i];
        i += 1;
        if c != b'%' {
            out.push(c);
            continue;
        }
        let mut spec = String::new();
        while i < fmt.len() && (fmt[i].is_ascii_digit() || b"-.l".contains(&fmt[i])) {
            spec.push(fmt[i] as char);
            i += 1;
        }
        let Some(&conv) = fmt.get(i) else { break };
        i += 1;
        let v = arg(sys, argi);
        let s = match conv {
            b'd' | b'i' => format!("{}", v as i32),
            b'u' => format!("{v}"),
            b'x' => format!("{v:x}"),
            b'X' => format!("{v:X}"),
            b'p' => format!("0x{v:08x}"),
            b'c' => ((v as u8) as char).to_string(),
            b's' => String::from_utf8_lossy(&cstr(sys, v)).into_owned(),
            b'%' => {
                out.push(b'%');
                continue;
            }
            _ => String::new(),
        };
        argi += 1;
        let width: usize = spec
            .trim_start_matches(['-', '0'])
            .split('.')
            .next()
            .unwrap_or("")
            .parse()
            .unwrap_or(0);
        let pad = if spec.starts_with('0') { b'0' } else { b' ' };
        for _ in s.len()..width {
            out.push(pad);
        }
        out.extend_from_slice(s.as_bytes());
    }
    out
}

fn i2c_read(sys: &System, block: u32, reg: u32) -> u32 {
    // Block 98 register 7 bit 7: the radio PLL has locked.
    let dflt = if (block, reg) == (98, 7) { 0xFF } else { 0 };
    sys.rom.i2c.get(&(block, reg)).copied().unwrap_or(dflt)
}

fn i2c_read_mask(sys: &System, block: u32, reg: u32, msb: u32, lsb: u32) -> u32 {
    let (msb, lsb) = (msb & 31, lsb.min(msb & 31));
    (i2c_read(sys, block, reg) >> lsb) & (u32::MAX >> (31 - (msb - lsb)))
}

fn f64_of(lo: u32, hi: u32) -> f64 {
    f64::from_bits(u64::from(lo) | (u64::from(hi) << 32))
}

fn ret64(cpu: &mut Cpu, v: u64) {
    cpu.ret(v as u32, Some((v >> 32) as u32));
}

fn arg64(cpu: &Cpu, i: u32) -> u64 {
    u64::from(cpu.arg(i)) | (u64::from(cpu.arg(i + 1)) << 32)
}

/// Starts a program routine that will return to `ret`.
fn call_guest(cpu: &mut Cpu, func: u32, args: &[u32], ret: u32, sp: u32) {
    for (k, &a) in args.iter().enumerate() {
        cpu.set_a(2 + k as u32, a);
    }
    cpu.set_a(0, ret);
    cpu.set_a(1, sp);
    cpu.pc = func;
}

/// Runs the next task event, the idle callback, or waits for an interrupt.
fn schedule(sys: &mut System, cpu: &mut Cpu, after_idle: bool) {
    let sp = sys.rom.run_sp;
    cpu.ps &= !0xF; // tasks run with interrupts enabled
    let best = sys
        .rom
        .tasks
        .iter()
        .filter(|(_, t)| !t.events.is_empty())
        .map(|(&p, _)| p)
        .max();
    if let Some(prio) = best {
        let t = sys.rom.tasks.get_mut(&prio).expect("task");
        let (sig, par) = t.events.pop_front().expect("event");
        let (func, queue) = (t.func, t.queue);
        sys.write32(queue, sig);
        sys.write32(queue + 4, par);
        call_guest(cpu, func, &[queue], RUN_RET, sp);
        return;
    }
    if !after_idle {
        if let Some((func, arg)) = sys.rom.idle {
            call_guest(cpu, func, &[arg], IDLE_RET, sp);
            return;
        }
    }
    // Nothing to do: sleep until an interrupt, then look again.
    cpu.pc = RUN_RET;
    cpu.waiting = true;
}

/// Calls the next pending interrupt handler, or returns to the program.
fn isr_next(sys: &mut System, cpu: &mut Cpu) {
    let Some(run) = &mut sys.rom.isr_run else {
        sys.fault = Some("ESP8266 interrupt handler returned twice".into());
        return;
    };
    while let Some(n) = run.todo.pop() {
        if let Some(&(func, arg)) = sys.rom.isr.get(&n) {
            let sp = run.sp;
            cpu.ps = (cpu.ps & !(0xF | PS_EXCM)) | 1 | (1 << 5);
            call_guest(cpu, func, &[arg, 0], ISR_RET, sp);
            return;
        }
    }
    let run = sys.rom.isr_run.take().expect("isr");
    cpu.restore_regs(&run.saved);
    // RFE
    cpu.pc = run.saved.epc[1];
    cpu.ps &= !PS_EXCM;
}

/// Carries out the ROM routine at `addr`. Unknown routines stop the program
/// with a message naming the address.
pub fn call(sys: &mut System, cpu: &mut Cpu, addr: u32) -> bool {
    let a = |i: u32| cpu.arg(i);
    let r: u32 = match addr {
        // ---- interrupts ----
        L1INT => {
            // The vector code moved a1 down by 256 and saved a2..a4 there.
            let sp = cpu.a(1);
            let mut saved = Box::new(cpu.clone());
            saved.set_a(1, sp + 256);
            for k in 0..3 {
                let v = sys.read32(sp + 20 + 4 * k);
                saved.set_a(2 + k, v);
            }
            let pending = cpu.pending();
            // Edge-type interrupts are cleared as they are taken.
            cpu.clear_latched(pending & !(1 << 6) & !(1 << 7));
            let mut todo: Vec<u32> = (0..32).filter(|n| pending & (1 << n) != 0).collect();
            todo.reverse();
            sys.rom.isr_run = Some(IsrRun {
                saved,
                todo,
                sp: sp - 16,
            });
            isr_next(sys, cpu);
            return true;
        }
        ISR_RET => {
            isr_next(sys, cpu);
            return true;
        }
        BAD_EXC => {
            sys.fault = Some(format!(
                "The ESP8266 program crashed (exception {} at {:#010x}).",
                cpu.exccause, cpu.epc[1]
            ));
            return true;
        }
        // ets_isr_attach(n, func, arg) / mask / unmask
        0x4000_0F88 => {
            sys.rom.isr.insert(a(0), (a(1), a(2)));
            0
        }
        0x4000_0F98 => {
            cpu.intenable &= !a(0);
            0
        }
        0x4000_0FA8 => {
            cpu.intenable |= a(0);
            0
        }
        0x4000_0F74 => {
            cpu.ps = (cpu.ps & !0xF) | 3;
            0
        }
        0x4000_0F80 => {
            cpu.ps &= !0xF;
            0
        }
        0x4000_DD60 => {
            cpu.clear_latched(a(0));
            0
        }
        0x4000_0454 => 0, // _xtos_set_exception_handler
        0x4000_0080 => {
            // _ResetVector: software reset.
            sys.reset = true;
            return true;
        }
        // ---- tasks ----
        0x4000_0DD0 => {
            // ets_task(func, prio, queue, qlen)
            sys.rom.tasks.insert(
                a(1),
                Task {
                    func: a(0),
                    queue: a(2),
                    events: VecDeque::new(),
                },
            );
            0
        }
        0x4000_0E24 | 0x4000_0E30 => {
            // ets_post(prio, sig, par)
            match sys.rom.tasks.get_mut(&a(0)) {
                Some(t) if t.events.len() < 64 => {
                    t.events.push_back((a(1), a(2)));
                    0
                }
                _ => 1,
            }
        }
        0x4000_0DC0 => {
            sys.rom.idle = if a(0) == 0 { None } else { Some((a(0), a(1))) };
            0
        }
        0x4000_0E04 => {
            // ets_run: never returns.
            sys.rom.run_sp = cpu.a(1);
            schedule(sys, cpu, false);
            return true;
        }
        RUN_RET => {
            schedule(sys, cpu, false);
            return true;
        }
        IDLE_RET => {
            schedule(sys, cpu, true);
            return true;
        }
        // ---- time and system ----
        0x4000_2ECC => {
            cpu.extra += a(0).saturating_mul(sys.rom.cpu_mhz).min(80_000_000);
            0
        }
        0x4000_2F0C => sys.rom.cpu_mhz,
        0x4000_2F04 => {
            sys.rom.cpu_mhz = a(0).max(1);
            0
        }
        0x4000_25E0 => 1,               // rtc_get_reset_reason: power on
        0x4000_2FA0 | 0x4000_30F0 => 0, // watchdog
        0x4000_0600 => {
            sys.rom.rand = sys.rom.rand.wrapping_mul(1_103_515_245).wrapping_add(12345);
            sys.rom.rand >> 1
        }
        0x4000_31B4 => (a(0) + a(1) - 1) & !(a(1).wrapping_sub(1)),
        // ---- text output ----
        0x4000_242C => {
            sys.rom.putc1 = a(0);
            0
        }
        0x4000_24CC => {
            // ets_printf(fmt, ...): values in a3..a7, then on the stack.
            let regs: Vec<u32> = (1..6).map(a).collect();
            let sp = cpu.a(1);
            let t = printf(sys, a(0), &|s, k| {
                if k < 5 {
                    regs[k as usize]
                } else {
                    s.read32(sp + 4 * (k - 5))
                }
            });
            sys.rom.log.extend(t);
            0
        }
        0x4000_1F00 => {
            // ets_vprintf(putc, fmt, va_list{stk, reg, ndx})
            let (stk, reg, ndx) = (a(2), a(3), a(4));
            let t = printf(sys, a(1), &|s, k| {
                let off = ndx + 4 * k;
                s.read32(if off < 24 { reg } else { stk } + off)
            });
            sys.rom.log.extend(t);
            0
        }
        0x4000_2BE8 | 0x4000_1DCC | 0x4000_1DA0 => {
            sys.rom.log.push(a(0) as u8);
            0
        }
        0x4000_3A14 | 0x4000_38A4 | 0x4000_39D8 => 0, // UART set-up
        // ---- flash ----
        0x4000_4678 => {
            sys.cache_offset = ((a(1) & 1) as usize + 2 * (a(0) & 1) as usize) << 20;
            0
        }
        0x4000_47F0 => 0,
        0x4000_4B1C => {
            // SPIRead(addr, dst, size)
            let (fa, dst, n) = (a(0) as usize, a(1), a(2) as usize);
            let data: Vec<u8> = (0..n)
                .map(|k| sys.flash.get(fa + k).copied().unwrap_or(0xFF))
                .collect();
            sys.write_bytes(dst, &data);
            0
        }
        0x4000_4A4C => {
            // SPIWrite(addr, src, size)
            let (fa, src, n) = (a(0) as usize, a(1), a(2));
            let data = sys.read_bytes(src, n);
            for (k, b) in data.into_iter().enumerate() {
                if let Some(f) = sys.flash.get_mut(fa + k) {
                    *f &= b;
                }
            }
            0
        }
        0x4000_4A00 => {
            let start = (a(0) as usize) << 12;
            if start + 0x1000 <= FLASH_SIZE {
                sys.flash[start..start + 0x1000].fill(0xFF);
            }
            0
        }
        0x4000_43C8 => {
            // SPI_read_status(chip, &status)
            sys.write32(a(1), 0);
            0
        }
        0x4000_4400 | 0x4000_443C | 0x4000_448C | 0x4000_44C0 | 0x4000_48EC => 0,
        // ---- GPIO ----
        0x4000_4CD0 => {
            // gpio_output_set(set, clear, enable, disable)
            sys.io.write(GPIO + 0x04, a(0));
            sys.io.write(GPIO + 0x08, a(1));
            sys.io.write(GPIO + 0x10, a(2));
            sys.io.write(GPIO + 0x14, a(3));
            0
        }
        0x4000_4CF0 => sys.io.gpio_in() & 0xFFFF,
        0x4000_4E90 | 0x4000_4ED4 => 0,
        // ---- radio: nothing to do ----
        0x4000_6B08 => PHY_TABLE,
        // Entry 37 reads analog (I2C) radio registers, e.g. the PLL lock bit.
        p if p == PHY_STUB + 37 * 4 => i2c_read_mask(sys, a(0), a(2), a(3), a(4)),
        p if (PHY_STUB..PHY_STUB + 0x200).contains(&p) => 0,
        0x4000_60D0 | 0x4000_60EC | 0x4000_4F40 | 0x4000_5050 => 0,
        0x4000_7268 => i2c_read(sys, a(0), a(2)),
        0x4000_729C => i2c_read_mask(sys, a(0), a(2), a(3), a(4)),
        0x4000_72D8 => {
            sys.rom.i2c.insert((a(0), a(2)), a(3));
            0
        }
        0x4000_730C => {
            let (msb, lsb, data) = (a(3), a(4), a(5));
            let mask = ((1u32 << (msb - lsb.min(msb) + 1)) - 1) << lsb;
            let old = sys.rom.i2c.get(&(a(0), a(2))).copied().unwrap_or(0);
            sys.rom
                .i2c
                .insert((a(0), a(2)), (old & !mask) | ((data << lsb) & mask));
            0
        }
        // ---- memory and strings ----
        0x4000_E190 | 0x4000_18A4 => {
            for k in 0..a(2) {
                sys.write8(a(0).wrapping_add(k), a(1) as u8);
            }
            a(0)
        }
        0x4000_2AE8 => {
            for k in 0..a(1) {
                sys.write8(a(0).wrapping_add(k), 0);
            }
            0
        }
        0x4000_DF48 | 0x4000_E04C | 0x4000_18B4 | 0x4000_18C4 => {
            copy(sys, a(0), a(1), a(2));
            a(0)
        }
        0x4000_DEA8 | 0x4000_18D4 => cmp(sys, a(0), a(1), a(2), false),
        0x4000_BF4C | 0x4000_2AC8 => strlen(sys, a(0), u32::MAX),
        0x4000_BFA8 | 0x4000_2AB8 => cmp(sys, a(0), a(1), a(2), true),
        0x4000_2A88 => {
            let n = strlen(sys, a(1), u32::MAX);
            copy(sys, a(0), a(1), n + 1);
            a(0)
        }
        0x4000_2A98 => {
            let len = strlen(sys, a(1), a(2));
            copy(sys, a(0), a(1), len);
            for k in len..a(2) {
                sys.write8(a(0) + k, 0);
            }
            a(0)
        }
        0x4000_E1E0 => {
            let (h, nd) = (a(0), a(1));
            let hay = cstr(sys, h);
            let needle = cstr(sys, nd);
            if needle.is_empty() {
                h
            } else {
                hay.windows(needle.len())
                    .position(|w| w == needle.as_slice())
                    .map_or(0, |k| h + k as u32)
            }
        }
        // ---- integer helpers ----
        0x4000_DC88 => {
            if a(1) == 0 {
                0
            } else {
                (a(0) as i32).wrapping_div(a(1) as i32) as u32
            }
        }
        0x4000_E21C => a(0).checked_div(a(1)).unwrap_or(0),
        0x4000_E268 => a(0).checked_rem(a(1)).unwrap_or(0),
        0x4000_0650 => {
            ret64(cpu, arg64(cpu, 0).wrapping_mul(arg64(cpu, 2)));
            return true;
        }
        0x4000_DCF0 => {
            ret64(cpu, u64::from(a(0)) * u64::from(a(1)));
            return true;
        }
        0x4000_CE60 => {
            let (n, d) = (arg64(cpu, 0) as i64, arg64(cpu, 2) as i64);
            ret64(cpu, if d == 0 { 0 } else { n.wrapping_div(d) as u64 });
            return true;
        }
        0x4000_D310 => {
            ret64(cpu, arg64(cpu, 0).checked_div(arg64(cpu, 2)).unwrap_or(0));
            return true;
        }
        0x4000_D770 => {
            ret64(cpu, arg64(cpu, 0).checked_rem(arg64(cpu, 2)).unwrap_or(0));
            return true;
        }
        // ---- float helpers ----
        0x4000_C180 => (f32::from_bits(a(0)) + f32::from_bits(a(1))).to_bits(),
        0x4000_C268 => (f32::from_bits(a(0)) - f32::from_bits(a(1))).to_bits(),
        0x4000_C3DC => (f32::from_bits(a(0)) * f32::from_bits(a(1))).to_bits(),
        0x4000_E2AC => (a(0) as i32 as f32).to_bits(),
        0x4000_E2A4 => (a(0) as f32).to_bits(),
        0x4000_C4C4 => f32::from_bits(a(0)) as u32,
        0x4000_CDFC => {
            ret64(cpu, f64::from(f32::from_bits(a(0))).to_bits());
            return true;
        }
        0x4000_C538 | 0x4000_C688 | 0x4000_C8F0 | 0x4000_CB94 => {
            let (x, y) = (f64_of(a(0), a(1)), f64_of(a(2), a(3)));
            let v = match addr {
                0x4000_C538 => x + y,
                0x4000_C688 => x - y,
                0x4000_C8F0 => x * y,
                _ => x / y,
            };
            ret64(cpu, v.to_bits());
            return true;
        }
        0x4000_E2F0 => {
            ret64(cpu, f64::from(a(0) as i32).to_bits());
            return true;
        }
        0x4000_E2E8 => {
            ret64(cpu, f64::from(a(0)).to_bits());
            return true;
        }
        0x4000_CCB8 => f64_of(a(0), a(1)) as i32 as u32,
        0x4000_CD00 => f64_of(a(0), a(1)) as u32,
        0x4000_CD5C => (f64_of(a(0), a(1)) as f32).to_bits(),
        // ---- crypto for Wi-Fi (not used without a network) ----
        0x4000_9818 | 0x4000_9834 | 0x4000_9900 => 0,
        0x4000_B840 => {
            // pbkdf2_sha1(pass, ssid, ssid_len, iterations, buf, buflen)
            for k in 0..a(5) {
                sys.write8(a(4) + k, 0);
            }
            0
        }
        0x4000_B8B4 | 0x4000_BA28 | 0x4000_BA48 => 0,
        _ => {
            sys.fault = Some(format!("unsupported ESP8266 ROM routine at {addr:#010x}"));
            return true;
        }
    };
    cpu.ret(r, None);
    true
}
