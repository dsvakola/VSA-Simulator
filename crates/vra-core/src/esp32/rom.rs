//! The ESP32 mask-ROM routines that programs call, carried out directly.
//! The ROM itself is not included; each routine is written here from its
//! documented behaviour.

use super::cpu::Cpu;
use super::System;

/// Fills the ROM data area: the C library character table and the
/// leading-zero table used by the floating-point routines.
pub fn init_data(romdata: &mut [u8]) {
    const CTYPE_PTR: usize = 0x6350;
    const CTYPE: usize = 0x6354;
    const NSAU: usize = 0x6544;
    romdata[CTYPE_PTR..CTYPE_PTR + 4]
        .copy_from_slice(&(0x3FF9_0000u32 + CTYPE as u32).to_le_bytes());
    for c in 0..256usize {
        let ch = c as u8;
        let mut f = 0u8;
        if ch.is_ascii_uppercase() {
            f |= 0x01;
        }
        if ch.is_ascii_lowercase() {
            f |= 0x02;
        }
        if ch.is_ascii_digit() {
            f |= 0x04;
        }
        if matches!(ch, b' ' | b'\t' | b'\n' | 0x0B | 0x0C | b'\r') {
            f |= 0x08;
        }
        if ch.is_ascii_punctuation() {
            f |= 0x10;
        }
        if ch < 0x20 || ch == 0x7F {
            f |= 0x20;
        }
        if ch.is_ascii_hexdigit() && !ch.is_ascii_digit() {
            f |= 0x40;
        }
        if ch == b' ' {
            f |= 0x80;
        }
        romdata[CTYPE + 1 + c] = f;
    }
    for c in 0..256usize {
        romdata[NSAU + c] = if c == 0 {
            8
        } else {
            (c as u8).leading_zeros() as u8
        };
    }
}

/// Where the system-call routines are placed in ROM, and their spacing.
const STUBS: u32 = 0x4000_1000;
const STUB_SIZE: u32 = 0x30;
/// ROM C-library routines that call through the program's system-call
/// table: (address, table entry).
const SYSCALLS: [(u32, u32); 6] = [
    (0x4000_1778, 19), // close
    (0x4000_178C, 20), // open
    (0x4000_17DC, 23), // read
    (0x4000_17F4, 15), // sbrk
    (0x4000_1808, 8),  // times
    (0x4000_181C, 21), // write
];

/// Writes the system-call routines as Xtensa code:
///   entry a1,32; [a8 = table]; l32i a8,a8,0; callx8 a8 (a10 = reent);
///   mov a11..a14, a2..a5; [a8 = table]; l32i a8,a8,4*n; callx8 a8;
///   mov a2,a10; retw
/// The two [a8 = table] slots are carried out by `call`.
pub fn init_code(rom: &mut [u8]) {
    fn put(rom: &mut [u8], addr: u32, w: u32) {
        let o = (addr - 0x4000_0000) as usize;
        rom[o..o + 3].copy_from_slice(&w.to_le_bytes()[..3]);
    }
    let l32i = |t: u32, s: u32, off: u32| 2 | (t << 4) | (s << 8) | (2 << 12) | ((off / 4) << 16);
    let mov = |r: u32, s: u32| (2 << 20) | (r << 12) | (s << 8) | (s << 4);
    let callx8 = |s: u32| (0xE << 4) | (s << 8);
    for (k, &(at, n)) in SYSCALLS.iter().enumerate() {
        let b = STUBS + STUB_SIZE * k as u32;
        // Jump from the routine's address to its body.
        let off = b.wrapping_sub(at + 4) & 0x3_FFFF;
        put(rom, at, 6 | (off << 6));
        let code = [
            0x36 | (1 << 8) | (4 << 12), // entry a1, 32
            0,                           // a8 = table
            l32i(8, 8, 0),
            callx8(8),
            mov(11, 2),
            mov(12, 3),
            mov(13, 4),
            mov(14, 5),
            0, // a8 = table
            l32i(8, 8, 4 * n),
            callx8(8),
            mov(2, 10),
            0x90, // retw
        ];
        for (i, w) in code.iter().enumerate() {
            put(rom, b + 3 * i as u32, *w);
        }
    }
}

fn f64_of(lo: u32, hi: u32) -> f64 {
    f64::from_bits(u64::from(lo) | (u64::from(hi) << 32))
}

fn ret64(cpu: &mut Cpu, v: u64) {
    cpu.ret(v as u32, Some((v >> 32) as u32));
}

fn ret_f64(cpu: &mut Cpu, v: f64) {
    ret64(cpu, v.to_bits());
}

fn arg64(cpu: &Cpu, i: u32) -> u64 {
    u64::from(cpu.arg(i)) | (u64::from(cpu.arg(i + 1)) << 32)
}

/// CRC-8 used for the MAC address in eFuse (polynomial 0x31, reflected).
pub fn crc8(data: &[u8]) -> u8 {
    let mut crc = 0u8;
    for &b in data {
        let mut x = crc ^ b;
        for _ in 0..8 {
            x = if x & 1 != 0 { (x >> 1) ^ 0x8C } else { x >> 1 };
        }
        crc = x;
    }
    crc
}

fn crc32_le(mut crc: u32, data: &[u8]) -> u32 {
    crc = !crc;
    for &b in data {
        crc ^= u32::from(b);
        for _ in 0..8 {
            crc = if crc & 1 != 0 {
                (crc >> 1) ^ 0xEDB8_8320
            } else {
                crc >> 1
            };
        }
    }
    !crc
}

fn read_bytes(sys: &mut System, core: usize, addr: u32, len: u32) -> Vec<u8> {
    (0..len).map(|k| sys.read8(core, addr + k)).collect()
}

/// Carries out the ROM routine at `addr`. Returns false if it is unknown.
pub fn call(sys: &mut System, cpu: &mut Cpu, core: usize, addr: u32) -> bool {
    let a = |i: u32| cpu.arg(i);
    if (STUBS..STUBS + STUB_SIZE * SYSCALLS.len() as u32).contains(&addr) {
        let off = (addr - STUBS) % STUB_SIZE;
        if off == 3 || off == 24 {
            let ptr = if core == 0 { 0x3FFA_E024 } else { 0x3FFA_E020 };
            let table = sys.read32(core, ptr);
            cpu.set_a(8, table);
            cpu.pc = addr + 3;
            return true;
        }
        return false;
    }
    match addr {
        // ---- integer helpers ----
        0x4000_C7B0 => cpu.ret(a(0).wrapping_mul(a(1)), None),
        0x4000_C7B8 => cpu.ret(
            if a(1) == 0 {
                0
            } else {
                (a(0) as i32).wrapping_div(a(1) as i32) as u32
            },
            None,
        ),
        0x4000_C7C0 => cpu.ret(
            if a(1) == 0 {
                0
            } else {
                (a(0) as i32).wrapping_rem(a(1) as i32) as u32
            },
            None,
        ),
        0x4000_C7C8 => cpu.ret(a(0).checked_div(a(1)).unwrap_or(0), None),
        0x4000_C7D0 => cpu.ret(a(0).checked_rem(a(1)).unwrap_or(0), None),
        0x4000_C7D8 => ret64(cpu, u64::from(a(0)) * u64::from(a(1))),
        0x4000_C7E8 => cpu.ret(a(0).leading_zeros(), None),
        0x4000_C7F0 => cpu.ret(a(0).trailing_zeros(), None),
        0x4000_C804 => cpu.ret(
            if a(0) == 0 {
                0
            } else {
                a(0).trailing_zeros() + 1
            },
            None,
        ),
        0x4000_C818 => ret64(cpu, arg64(cpu, 0).wrapping_shl(a(2))),
        0x4000_C830 => ret64(cpu, (arg64(cpu, 0) as i64).wrapping_shr(a(2)) as u64),
        0x4000_C84C => ret64(cpu, arg64(cpu, 0).wrapping_shr(a(2))),
        0x4000_C9FC => ret64(cpu, arg64(cpu, 0).wrapping_mul(arg64(cpu, 2))),
        0x4000_CA14 => ret64(cpu, arg64(cpu, 0).wrapping_neg()),
        0x4000_CA2C => {
            let v = arg64(cpu, 0);
            cpu.ret(if v == 0 { 0 } else { v.trailing_zeros() + 1 }, None)
        }
        0x4000_CA50 => cpu.ret(arg64(cpu, 0).leading_zeros(), None),
        0x4000_CA64 => cpu.ret(arg64(cpu, 0).trailing_zeros(), None),
        0x4000_CA84 | 0x4000_CD4C => {
            let (x, y) = (arg64(cpu, 0) as i64, arg64(cpu, 2) as i64);
            let v = if y == 0 {
                0
            } else if addr == 0x4000_CA84 {
                x.wrapping_div(y)
            } else {
                x.wrapping_rem(y)
            };
            ret64(cpu, v as u64)
        }
        0x4000_CFF8 => ret64(cpu, arg64(cpu, 0).checked_div(arg64(cpu, 2)).unwrap_or(0)),
        0x4000_D280 => ret64(cpu, arg64(cpu, 0).checked_rem(arg64(cpu, 2)).unwrap_or(0)),
        0x4000_2C98 | 0x4000_2CF8 | 0x4000_2D60 => {
            let (x, y) = (a(0) as i32, a(1) as i32);
            let v = match addr {
                0x4000_2C98 => x.wrapping_add(y),
                0x4000_2CF8 => x.wrapping_sub(y),
                _ => x.wrapping_mul(y),
            };
            cpu.ret(v as u32, None)
        }
        0x4006_4AE0 => cpu.ret(a(0).swap_bytes(), None),
        0x4006_4B08 => ret64(cpu, arg64(cpu, 0).swap_bytes()),
        0x4006_32C8 => cpu.ret(
            (f32::from_bits(a(0)) * f32::from_bits(a(1))).to_bits(),
            None,
        ),
        0x4006_3374..=0x4006_3478 => {
            let (x, y) = (f32::from_bits(a(0)), f32::from_bits(a(1)));
            cpu.ret(fcmp(addr, x.partial_cmp(&y)), None)
        }
        0x4006_34A0 => ret64(cpu, arg64(cpu, 0) ^ (1 << 63)),
        0x4006_358C => ret_f64(cpu, f64_of(a(0), a(1)) * f64_of(a(2), a(3))),
        0x4006_36A8..=0x4006_37F4 => {
            let (x, y) = (f64_of(a(0), a(1)), f64_of(a(2), a(3)));
            cpu.ret(fcmp(addr, x.partial_cmp(&y)), None)
        }
        0x4006_3820 | 0x4006_3840 => {
            let ord = if addr == 0x4006_3820 {
                (arg64(cpu, 0) as i64).cmp(&(arg64(cpu, 2) as i64))
            } else {
                arg64(cpu, 0).cmp(&arg64(cpu, 2))
            };
            cpu.ret(ord as i32 as u32 + 1, None)
        }
        0x4006_3868 => cpu.ret((a(0) as i32).unsigned_abs(), None),
        0x4006_387C => ret64(cpu, (arg64(cpu, 0) as i64).unsigned_abs()),
        0x4006_38E4 => ret_f64(cpu, f64_of(a(0), a(1)).powi(a(2) as i32)),
        0x4006_4A70 => {
            let x = read_bytes(sys, core, a(0), a(2));
            let y = read_bytes(sys, core, a(1), a(2));
            cpu.ret(u32::from(x != y), None)
        }
        0x4006_4B64 => {
            let x = a(0) as i32;
            cpu.ret(
                (if x < 0 { !x } else { x }).leading_zeros().wrapping_sub(1),
                None,
            )
        }
        0x4006_4BF4 => {
            let (n, d, rp) = (arg64(cpu, 0), arg64(cpu, 2), a(4));
            let (q, r) = (n.checked_div(d).unwrap_or(0), n.checked_rem(d).unwrap_or(0));
            if rp != 0 {
                sys.write32(core, rp, r as u32);
                sys.write32(core, rp + 4, (r >> 32) as u32);
            }
            ret64(cpu, q)
        }
        0x4000_2E78 => cpu.ret(a(0).wrapping_neg(), None),
        0x4000_2ED0 => cpu.ret(a(0).count_ones(), None),
        0x4000_2EF8 => cpu.ret(arg64(cpu, 0).count_ones(), None),
        0x4000_2F3C => cpu.ret(a(0).count_ones() & 1, None),
        0x4000_AB7C => {
            let s = a(1);
            cpu.ret(
                a(0).wrapping_add(s.wrapping_sub(1)) & !s.wrapping_sub(1),
                None,
            )
        }
        // ---- floating point ----
        0x4000_20C0 => cpu.ret(a(0) ^ 0x8000_0000, None),
        0x4000_20E8 | 0x4000_21D0 => {
            let (x, y) = (f32::from_bits(a(0)), f32::from_bits(a(1)));
            let v = if addr == 0x4000_20E8 { x + y } else { x - y };
            cpu.ret(v.to_bits(), None)
        }
        0x4000_240C => cpu.ret(f32::from_bits(a(0)) as i32 as u32, None),
        0x4000_244C => ret64(cpu, f32::from_bits(a(0)) as i64 as u64),
        0x4000_24AC => cpu.ret(f32::from_bits(a(0)) as u32, None),
        0x4000_2504 => ret64(cpu, f32::from_bits(a(0)) as u64),
        0x4000_2590 | 0x4000_26E4 | 0x4000_2954 => {
            let (x, y) = (f64_of(a(0), a(1)), f64_of(a(2), a(3)));
            let v = match addr {
                0x4000_2590 => x + y,
                0x4000_26E4 => x - y,
                _ => x / y,
            };
            ret_f64(cpu, v)
        }
        0x4000_2A78 => cpu.ret(f64_of(a(0), a(1)) as i32 as u32, None),
        0x4000_2AC4 => ret64(cpu, f64_of(a(0), a(1)) as i64 as u64),
        0x4000_2B30 => cpu.ret(f64_of(a(0), a(1)) as u32, None),
        0x4000_2B90 => cpu.ret((f64_of(a(0), a(1)) as f32).to_bits(), None),
        0x4000_2C34 => ret_f64(cpu, f64::from(f32::from_bits(a(0)))),
        0x4000_C864 => cpu.ret((a(0) as f32).to_bits(), None),
        0x4000_C870 => cpu.ret((a(0) as i32 as f32).to_bits(), None),
        0x4000_C8B0 => cpu.ret((arg64(cpu, 0) as f32).to_bits(), None),
        0x4000_C8C0 => cpu.ret((arg64(cpu, 0) as i64 as f32).to_bits(), None),
        0x4000_C938 => ret_f64(cpu, f64::from(a(0))),
        0x4000_C944 => ret_f64(cpu, f64::from(a(0) as i32)),
        0x4000_C978 => ret_f64(cpu, arg64(cpu, 0) as f64),
        0x4000_C988 => ret_f64(cpu, arg64(cpu, 0) as i64 as f64),
        // ---- checksums ----
        0x4005_CFEC => {
            let data = read_bytes(sys, core, a(1), a(2));
            cpu.ret(crc32_le(a(0), &data), None)
        }
        0x4005_D144 => {
            let data = read_bytes(sys, core, a(0), a(1));
            cpu.ret(u32::from(crc8(&data)), None)
        }
        0x4005_DA7C => {
            md5_init(sys, core, a(0));
            cpu.ret(0, None)
        }
        0x4005_DA9C => {
            let data = read_bytes(sys, core, a(1), a(2));
            md5_update(sys, core, a(0), &data);
            cpu.ret(0, None)
        }
        0x4005_DB1C => {
            md5_final(sys, core, a(1), a(0));
            cpu.ret(0, None)
        }
        // ---- system ----
        0x4000_689C => {
            if a(0) != 0 {
                sys.app_boot = Some(a(0));
            }
            cpu.ret(0, None)
        }
        0x4000_681C => {
            // intr_matrix_set(cpu, source, interrupt)
            let base = if a(0) == 0 { 0x3FF0_0104 } else { 0x3FF0_0218 };
            sys.io.write(core, base + a(1) * 4, a(2));
            cpu.ret(0, None)
        }
        0x4000_8534 => {
            // ets_delay_us
            cpu.extra = a(0).saturating_mul(sys.io.cpu_mhz);
            cpu.ret(0, None)
        }
        0x4000_8550 => {
            sys.io.cpu_mhz = a(0).max(1);
            cpu.ret(0, None)
        }
        0x4000_855C => cpu.ret(sys.io.cpu_mhz, None),
        0x4000_8588 => cpu.ret(40_000_000, None),
        0x4000_81D4 => cpu.ret(1, None),
        0x4000_824C | 0x4000_8264 => {
            if sys.fault.is_none() {
                sys.fault = Some(
                    "The ESP32 restarted itself (see the Serial Monitor for the reason).".into(),
                );
            }
            cpu.ret(0, None)
        }
        0x4000_8208 | 0x4000_7D18 | 0x4000_7D28 | 0x4000_7D38 | 0x4000_9028 | 0x4000_9258
        | 0x4000_95A4 | 0x4000_9A14 | 0x4000_9A84 | 0x4000_9AB8 | 0x4000_4100 => cpu.ret(0, None),
        0x4000_8658 => cpu.ret(0, None),
        // Flash set-up routines: nothing to do for emulated flash.
        0x4006_1DDC | 0x4006_2BC8 | 0x4006_2DF4 | 0x4006_2E1C | 0x4006_2E60 | 0x4006_3238 => {
            cpu.ret(0, None)
        }
        0x4006_21B0 => {
            if a(0) != 0 {
                sys.write32(core, a(0), 0);
            }
            cpu.ret(0, None)
        }
        0x4000_BFDC => {
            let old = cpu.ps;
            cpu.ps = (cpu.ps & !0xF) | (a(0) & 0xF);
            cpu.ret(old, None)
        }
        0x4000_7CF8 | 0x4000_9200 => {
            sys.io.uart_out(0, a(0) as u8);
            cpu.ret(0, None)
        }
        0x4000_92D0 => cpu.ret(1, None),
        0x4000_7D54 => {
            let text = printf(sys, core, cpu);
            for b in text.bytes() {
                sys.io.uart_out(0, b);
            }
            cpu.ret(text.len() as u32, None)
        }
        0x4000_95E0 => {
            // cache_flash_mmu_set(cpu, pid, vaddr, paddr, psize_kb, num)
            let (vaddr, paddr, num) = (a(2), a(3), a(5));
            let first = if vaddr >= 0x4000_0000 {
                64 + ((vaddr - 0x4000_0000) >> 16)
            } else {
                (vaddr.wrapping_sub(0x3F40_0000)) >> 16
            } as usize;
            for (k, idx) in (0..num).zip(first..) {
                if idx < 256 {
                    sys.set_mmu(idx, ((paddr >> 16) + k) as u16);
                }
            }
            cpu.ret(0, None)
        }
        0x4000_97F4 => cpu.ret(0, None),
        // ---- GPIO matrix ----
        0x4000_9EDC => {
            let (gpio, signal, inv) = (a(0), a(1), a(2));
            let v = (gpio & 0x3F) | ((inv & 1) << 6) | (1 << 7);
            sys.io.write(core, 0x3FF4_4130 + signal * 4, v);
            cpu.ret(0, None)
        }
        0x4000_9FDC => {
            sys.io.pad_select_gpio(a(0));
            cpu.ret(0, None)
        }
        0x4000_A22C => {
            sys.io.pad_pullup(a(0));
            cpu.ret(0, None)
        }
        0x4000_A348 => {
            sys.io.pad_pulldown(a(0));
            cpu.ret(0, None)
        }
        // gpio_matrix_out(gpio, signal, out_inv, oen_inv)
        0x4000_9F0C => {
            let v = (a(1) & 0x1FF) | ((a(2) & 1) << 9) | ((a(3) & 1) << 11);
            sys.io.write(core, 0x3FF4_4530 + (a(0) & 0x3F) * 4, v);
            cpu.ret(0, None)
        }
        // gpio_output_set(set, clear, enable, disable) and the _high version
        0x4000_9B24 | 0x4000_9B5C => {
            let base = if addr == 0x4000_9B24 {
                0x3FF4_4008
            } else {
                0x3FF4_4014
            };
            sys.io.write(core, base, a(0));
            sys.io.write(core, base + 4, a(1));
            sys.io.write(core, base + 0x1C, a(2));
            sys.io.write(core, base + 0x20, a(3));
            cpu.ret(0, None)
        }
        0x4000_9B88 => cpu.ret(sys.io.read(core, 0x3FF4_403C), None),
        0x4000_9B9C => cpu.ret(sys.io.read(core, 0x3FF4_4040), None),
        0x4000_A11C | 0x4000_A484 | 0x4000_A734 => cpu.ret(0, None),
        // ---- internal I2C (radio and PLL settings) ----
        0x4000_4148 => {
            let v = sys.io.regi2c.get(&(a(0), a(2))).copied().unwrap_or(0);
            cpu.ret(v, None)
        }
        0x4000_41A4 => {
            sys.io.regi2c.insert((a(0), a(2)), a(3) & 0xFF);
            cpu.ret(0, None)
        }
        0x4000_41C0 => {
            let v = sys.io.regi2c.get(&(a(0), a(2))).copied().unwrap_or(0);
            let (msb, lsb) = (a(3), a(4));
            let mask = ((1u32 << (msb - lsb.min(msb) + 1)) - 1) << lsb;
            cpu.ret((v & mask) >> lsb, None)
        }
        0x4000_41FC => {
            let key = (a(0), a(2));
            let (msb, lsb, data) = (a(3), a(4), a(5));
            let mask = ((1u32 << (msb - lsb.min(msb) + 1)) - 1) << lsb;
            let old = sys.io.regi2c.get(&key).copied().unwrap_or(0);
            sys.io
                .regi2c
                .insert(key, (old & !mask) | ((data << lsb) & mask));
            cpu.ret(0, None)
        }
        _ => return newlib(sys, cpu, core, addr),
    }
    true
}

/// Result of a soft-float comparison routine (float or double group).
fn fcmp(addr: u32, ord: Option<std::cmp::Ordering>) -> u32 {
    use std::cmp::Ordering::*;
    let v: i32 = match (addr, ord) {
        // __unordsf2 / __unorddf2
        (0x4006_3478 | 0x4006_37F4, o) => i32::from(o.is_none()),
        // __gtsf2, __gesf2 (and double): unordered counts as "not greater"
        (0x4006_33A0 | 0x4006_340C | 0x4006_36DC | 0x4006_3768, None) => -1,
        (_, None) => 1,
        (_, Some(Less)) => -1,
        (_, Some(Equal)) => 0,
        (_, Some(Greater)) => 1,
    };
    v as u32
}

/// A small printf for ROM log messages.
fn printf(sys: &mut System, core: usize, cpu: &Cpu) -> String {
    let fmt = read_cstr(sys, core, cpu.arg(0));
    let mut out = String::new();
    let mut argi = 1;
    let mut chars = fmt.chars().peekable();
    while let Some(c) = chars.next() {
        if c != '%' {
            out.push(c);
            continue;
        }
        let mut spec = String::new();
        while let Some(&n) = chars.peek() {
            if n.is_ascii_digit() || n == '-' || n == '.' || n == 'l' {
                spec.push(n);
                chars.next();
            } else {
                break;
            }
        }
        let Some(conv) = chars.next() else { break };
        let v = if argi < 6 { cpu.arg(argi) } else { 0 };
        let width: usize = spec
            .trim_start_matches(['-', '0'])
            .split('.')
            .next()
            .unwrap_or("")
            .parse()
            .unwrap_or(0);
        let zero = spec.starts_with('0');
        let s = match conv {
            'd' | 'i' => format!("{}", v as i32),
            'u' => format!("{v}"),
            'x' => format!("{v:x}"),
            'X' => format!("{v:X}"),
            'p' => format!("0x{v:08x}"),
            'c' => ((v as u8) as char).to_string(),
            's' => read_cstr(sys, core, v),
            '%' => {
                out.push('%');
                continue;
            }
            _ => String::new(),
        };
        if conv != '%' {
            argi += 1;
        }
        let pad = width.saturating_sub(s.len());
        for _ in 0..pad {
            out.push(if zero { '0' } else { ' ' });
        }
        out.push_str(&s);
    }
    out
}

fn read_cstr(sys: &mut System, core: usize, mut addr: u32) -> String {
    let mut v = Vec::new();
    while v.len() < 512 {
        let b = sys.read8(core, addr);
        if b == 0 {
            break;
        }
        v.push(b);
        addr += 1;
    }
    String::from_utf8_lossy(&v).into_owned()
}

// ---- MD5 (context: buf[4], bits[2], in[64]) ----

fn md5_init(sys: &mut System, core: usize, ctx: u32) {
    let init = [0x6745_2301u32, 0xEFCD_AB89, 0x98BA_DCFE, 0x1032_5476, 0, 0];
    for (k, v) in init.iter().enumerate() {
        sys.write32(core, ctx + 4 * k as u32, *v);
    }
}

/// MD5 digest of `data`.
pub fn md5(data: &[u8]) -> [u8; 16] {
    let mut st = [0x6745_2301u32, 0xEFCD_AB89, 0x98BA_DCFE, 0x1032_5476];
    let mut msg = data.to_vec();
    msg.push(0x80);
    while msg.len() % 64 != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&((data.len() as u64) * 8).to_le_bytes());
    for b in msg.chunks(64) {
        md5_block(&mut st, b);
    }
    let mut out = [0u8; 16];
    for (i, w) in st.iter().enumerate() {
        out[i * 4..i * 4 + 4].copy_from_slice(&w.to_le_bytes());
    }
    out
}

#[allow(clippy::needless_range_loop)]
fn md5_block(st: &mut [u32; 4], block: &[u8]) {
    const S: [u32; 64] = [
        7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22, 5, 9, 14, 20, 5, 9, 14, 20, 5,
        9, 14, 20, 5, 9, 14, 20, 4, 11, 16, 23, 4, 11, 16, 23, 4, 11, 16, 23, 4, 11, 16, 23, 6, 10,
        15, 21, 6, 10, 15, 21, 6, 10, 15, 21, 6, 10, 15, 21,
    ];
    let m: Vec<u32> = block
        .chunks(4)
        .map(|c| u32::from_le_bytes([c[0], c[1], c[2], c[3]]))
        .collect();
    let [mut a, mut b, mut c, mut d] = *st;
    for i in 0..64 {
        let k = ((i as f64 + 1.0).sin().abs() * 4_294_967_296.0) as u32;
        let (f, g) = match i / 16 {
            0 => ((b & c) | (!b & d), i),
            1 => ((d & b) | (!d & c), (5 * i + 1) % 16),
            2 => (b ^ c ^ d, (3 * i + 5) % 16),
            _ => (c ^ (b | !d), (7 * i) % 16),
        };
        let t = d;
        d = c;
        c = b;
        b = b.wrapping_add(
            a.wrapping_add(f)
                .wrapping_add(k)
                .wrapping_add(m[g])
                .rotate_left(S[i]),
        );
        a = t;
    }
    st[0] = st[0].wrapping_add(a);
    st[1] = st[1].wrapping_add(b);
    st[2] = st[2].wrapping_add(c);
    st[3] = st[3].wrapping_add(d);
}

fn md5_load(sys: &mut System, core: usize, ctx: u32) -> ([u32; 4], u64, Vec<u8>) {
    let st = [0, 1, 2, 3].map(|k| sys.read32(core, ctx + 4 * k));
    let bits =
        u64::from(sys.read32(core, ctx + 16)) | (u64::from(sys.read32(core, ctx + 20)) << 32);
    let used = ((bits / 8) % 64) as u32;
    let buf = read_bytes(sys, core, ctx + 24, used);
    (st, bits, buf)
}

fn md5_store(sys: &mut System, core: usize, ctx: u32, st: [u32; 4], bits: u64, buf: &[u8]) {
    for (k, v) in st.iter().enumerate() {
        sys.write32(core, ctx + 4 * k as u32, *v);
    }
    sys.write32(core, ctx + 16, bits as u32);
    sys.write32(core, ctx + 20, (bits >> 32) as u32);
    for (k, b) in buf.iter().enumerate() {
        sys.write8(core, ctx + 24 + k as u32, *b);
    }
}

fn md5_update(sys: &mut System, core: usize, ctx: u32, data: &[u8]) {
    let (mut st, bits, mut buf) = md5_load(sys, core, ctx);
    for &b in data {
        buf.push(b);
        if buf.len() == 64 {
            md5_block(&mut st, &buf);
            buf.clear();
        }
    }
    md5_store(sys, core, ctx, st, bits + 8 * data.len() as u64, &buf);
}

fn md5_final(sys: &mut System, core: usize, ctx: u32, out: u32) {
    let (mut st, bits, mut buf) = md5_load(sys, core, ctx);
    buf.push(0x80);
    while buf.len() % 64 != 56 {
        buf.push(0);
    }
    buf.extend_from_slice(&bits.to_le_bytes());
    for block in buf.chunks(64) {
        md5_block(&mut st, block);
    }
    for (k, v) in st.iter().enumerate() {
        for (j, b) in v.to_le_bytes().iter().enumerate() {
            sys.write8(core, out + (4 * k + j) as u32, *b);
        }
    }
}

// ---- newlib string and character routines in ROM ----

fn strlen_at(sys: &mut System, core: usize, s: u32, max: u32) -> u32 {
    let mut n = 0;
    while n < max && sys.read8(core, s.wrapping_add(n)) != 0 {
        n += 1;
    }
    n
}

fn copy_mem(sys: &mut System, core: usize, dst: u32, src: u32, n: u32) {
    let data = read_bytes(sys, core, src, n);
    for (k, b) in data.into_iter().enumerate() {
        sys.write8(core, dst.wrapping_add(k as u32), b);
    }
}

fn cmp_mem(
    sys: &mut System,
    core: usize,
    a: u32,
    b: u32,
    n: u32,
    stop_at_nul: bool,
    fold: bool,
) -> u32 {
    for k in 0..n {
        let (mut x, mut y) = (
            sys.read8(core, a.wrapping_add(k)),
            sys.read8(core, b.wrapping_add(k)),
        );
        if fold {
            x = x.to_ascii_lowercase();
            y = y.to_ascii_lowercase();
        }
        if x != y {
            return (i32::from(x) - i32::from(y)) as u32;
        }
        if stop_at_nul && x == 0 {
            return 0;
        }
    }
    0
}

/// Index of the first byte of `s` (NUL-terminated) that is (or, with `inside`
/// false, is not) in the set `set`.
fn span(sys: &mut System, core: usize, s: u32, set: u32, inside: bool) -> u32 {
    let n = strlen_at(sys, core, set, 256);
    let set = read_bytes(sys, core, set, n);
    let mut k = 0;
    loop {
        let c = sys.read8(core, s.wrapping_add(k));
        if c == 0 || set.contains(&c) != inside {
            return k;
        }
        k += 1;
    }
}

/// strtol / strtoul. Returns (value, characters used).
fn parse_int(sys: &mut System, core: usize, s: u32, base: u32, signed: bool) -> (u32, u32) {
    let mut k = 0;
    let at = |sys: &mut System, k: u32| sys.read8(core, s.wrapping_add(k));
    while matches!(at(sys, k), b' ' | b'\t' | b'\n' | b'\r' | 0x0B | 0x0C) {
        k += 1;
    }
    let mut neg = false;
    if matches!(at(sys, k), b'+' | b'-') {
        neg = at(sys, k) == b'-';
        k += 1;
    }
    let mut base = base;
    let hex_prefix = at(sys, k) == b'0'
        && matches!(at(sys, k + 1), b'x' | b'X')
        && at(sys, k + 2).is_ascii_hexdigit();
    if (base == 0 || base == 16) && hex_prefix {
        k += 2;
        base = 16;
    } else if base == 0 {
        base = if at(sys, k) == b'0' { 8 } else { 10 };
    }
    let start = k;
    let mut v: u64 = 0;
    let mut over = false;
    while let Some(d) = (at(sys, k) as char).to_digit(36).filter(|d| *d < base) {
        v = v * u64::from(base) + u64::from(d);
        if v > u64::from(u32::MAX) + 1 {
            over = true;
        }
        k += 1;
    }
    if k == start {
        return (0, 0);
    }
    let r = if signed {
        let lim = if neg { 1u64 << 31 } else { (1u64 << 31) - 1 };
        let v = if over || v > lim { lim } else { v };
        if neg {
            (v as i64).wrapping_neg() as u32
        } else {
            v as u32
        }
    } else {
        let v = if over || v > u64::from(u32::MAX) {
            u64::from(u32::MAX)
        } else {
            v
        };
        if neg {
            (v as u32).wrapping_neg()
        } else {
            v as u32
        }
    };
    (r, k)
}

fn int_text(mut v: u32, neg: bool, base: u32) -> Vec<u8> {
    let base = base.clamp(2, 36);
    let mut out = Vec::new();
    loop {
        out.push(b"0123456789abcdefghijklmnopqrstuvwxyz"[(v % base) as usize]);
        v /= base;
        if v == 0 {
            break;
        }
    }
    if neg {
        out.push(b'-');
    }
    out.reverse();
    out.push(0);
    out
}

fn write_bytes(sys: &mut System, core: usize, addr: u32, data: &[u8]) {
    for (k, b) in data.iter().enumerate() {
        sys.write8(core, addr.wrapping_add(k as u32), *b);
    }
}

/// The newlib routines programs built with older ESP-IDF versions call in
/// ROM. Returns false if `addr` is not one of them.
pub fn newlib(sys: &mut System, cpu: &mut Cpu, core: usize, addr: u32) -> bool {
    let a = |i: u32| cpu.arg(i);
    let r: u32 = match addr {
        // memset / bzero
        0x4000_C44C => {
            let (d, c, n) = (a(0), a(1) as u8, a(2));
            for k in 0..n {
                sys.write8(core, d.wrapping_add(k), c);
            }
            d
        }
        0x4000_C1F4 => {
            for k in 0..a(1) {
                sys.write8(core, a(0).wrapping_add(k), 0);
            }
            0
        }
        // memcpy / memmove
        0x4000_C2C8 | 0x4000_C3C0 => {
            copy_mem(sys, core, a(0), a(1), a(2));
            a(0)
        }
        0x4000_C220 => {
            // memccpy
            let (d, s, c, n) = (a(0), a(1), a(2) as u8, a(3));
            let mut res = 0;
            for k in 0..n {
                let b = sys.read8(core, s.wrapping_add(k));
                sys.write8(core, d.wrapping_add(k), b);
                if b == c {
                    res = d.wrapping_add(k + 1);
                    break;
                }
            }
            res
        }
        0x4000_C260 => cmp_mem(sys, core, a(0), a(1), a(2), false, false),
        0x4000_C244 => {
            let (s, c, n) = (a(0), a(1) as u8, a(2));
            (0..n)
                .find(|k| sys.read8(core, s.wrapping_add(*k)) == c)
                .map_or(0, |k| s.wrapping_add(k))
        }
        0x4000_C400 => {
            let (s, c, n) = (a(0), a(1) as u8, a(2));
            (0..n)
                .rev()
                .find(|k| sys.read8(core, s.wrapping_add(*k)) == c)
                .map_or(0, |k| s.wrapping_add(k))
        }
        0x4000_14C0 => strlen_at(sys, core, a(0), u32::MAX),
        0x4000_C628 => strlen_at(sys, core, a(0), a(1)),
        0x4000_1274 | 0x4000_1398 => cmp_mem(sys, core, a(0), a(1), u32::MAX, true, false),
        0x4000_C5F4 => cmp_mem(sys, core, a(0), a(1), a(2), true, false),
        0x4000_11CC => cmp_mem(sys, core, a(0), a(1), u32::MAX, true, true),
        0x4000_1550 => cmp_mem(sys, core, a(0), a(1), a(2), true, true),
        0x4000_13AC => {
            let n = strlen_at(sys, core, a(1), u32::MAX);
            copy_mem(sys, core, a(0), a(1), n + 1);
            a(0)
        }
        0x4000_15D4 => {
            // strncpy: pad with NULs
            let (d, s, n) = (a(0), a(1), a(2));
            let len = strlen_at(sys, core, s, n);
            copy_mem(sys, core, d, s, len);
            for k in len..n {
                sys.write8(core, d.wrapping_add(k), 0);
            }
            d
        }
        0x4000_C518 | 0x4000_C5C4 => {
            // strcat / strncat
            let d = a(0);
            let end = d.wrapping_add(strlen_at(sys, core, d, u32::MAX));
            let max = if addr == 0x4000_C518 { u32::MAX } else { a(2) };
            let n = strlen_at(sys, core, a(1), max);
            copy_mem(sys, core, end, a(1), n);
            sys.write8(core, end.wrapping_add(n), 0);
            d
        }
        0x4000_C584 | 0x4000_1470 => {
            // strlcpy / strlcat
            let (d, s, size) = (a(0), a(1), a(2));
            let dlen = if addr == 0x4000_1470 {
                strlen_at(sys, core, d, size)
            } else {
                0
            };
            let slen = strlen_at(sys, core, s, u32::MAX);
            if dlen < size {
                let n = slen.min(size - dlen - 1);
                copy_mem(sys, core, d.wrapping_add(dlen), s, n);
                sys.write8(core, d.wrapping_add(dlen + n), 0);
            }
            dlen + slen
        }
        0x4000_C53C | 0x4000_1708 => {
            // strchr / strrchr
            let (s, c) = (a(0), a(1) as u8);
            let n = strlen_at(sys, core, s, u32::MAX);
            let hits = (0..=n).filter(|k| sys.read8(core, s.wrapping_add(*k)) == c);
            let k = if addr == 0x4000_C53C {
                hits.min()
            } else {
                hits.max()
            };
            k.map_or(0, |k| s.wrapping_add(k))
        }
        0x4000_C674 | 0x4000_1210 => {
            // strstr / strcasestr
            let (h, nd) = (a(0), a(1));
            let hl = strlen_at(sys, core, h, u32::MAX);
            let nl = strlen_at(sys, core, nd, u32::MAX);
            let fold = addr == 0x4000_1210;
            let hay = read_bytes(sys, core, h, hl);
            let needle = read_bytes(sys, core, nd, nl);
            let eq = |x: &[u8]| {
                if fold {
                    x.eq_ignore_ascii_case(&needle)
                } else {
                    x == needle.as_slice()
                }
            };
            if nl == 0 {
                h
            } else {
                hay.windows(nl as usize)
                    .position(eq)
                    .map_or(0, |k| h + k as u32)
            }
        }
        0x4000_C648 => span(sys, core, a(0), a(1), true),
        0x4000_C558 => span(sys, core, a(0), a(1), false),
        0x4000_1524 | 0x4000_174C => {
            // strlwr / strupr
            let s = a(0);
            let n = strlen_at(sys, core, s, u32::MAX);
            for k in 0..n {
                let c = sys.read8(core, s + k);
                let c = if addr == 0x4000_1524 {
                    c.to_ascii_lowercase()
                } else {
                    c.to_ascii_uppercase()
                };
                sys.write8(core, s + k, c);
            }
            s
        }
        // character classes (C locale)
        0x4000_0F04 => u32::from((a(0) as u8).is_ascii_alphanumeric() && a(0) < 128),
        0x4000_0F18 => u32::from((a(0) as u8).is_ascii_alphabetic() && a(0) < 128),
        0x4000_C20C => u32::from(a(0) < 128),
        0x4000_0F2C => u32::from(a(0) == 9 || a(0) == 32),
        0x4000_0F50 => u32::from(a(0) < 32 || a(0) == 127),
        0x4000_0F64 => u32::from((a(0) as u8).is_ascii_digit() && a(0) < 128),
        0x4000_0F94 => u32::from((33..127).contains(&a(0))),
        0x4000_0F78 => u32::from((a(0) as u8).is_ascii_lowercase() && a(0) < 128),
        0x4000_0FA8 => u32::from((32..127).contains(&a(0))),
        0x4000_0FC0 => u32::from((a(0) as u8).is_ascii_punctuation() && a(0) < 128),
        0x4000_0FD4 => u32::from(matches!(a(0), 9..=13 | 32)),
        0x4000_0FE8 => u32::from((a(0) as u8).is_ascii_uppercase() && a(0) < 128),
        0x4000_1868 => {
            if (65..=90).contains(&a(0)) {
                a(0) + 32
            } else {
                a(0)
            }
        }
        0x4000_1884 => {
            if (97..=122).contains(&a(0)) {
                a(0) - 32
            } else {
                a(0)
            }
        }
        0x4000_C720 => a(0) & 0x7F,
        // numbers
        0x4005_6340 | 0x4005_6370 => (a(0) as i32).unsigned_abs(),
        0x4005_66C4 | 0x4005_66EC => parse_int(sys, core, a(0), 10, true).0,
        0x4005_66D4 | 0x4005_66FC => parse_int(sys, core, a(1), 10, true).0,
        0x4005_681C | 0x4005_692C | 0x4005_6714 | 0x4005_6834 => {
            let reent = matches!(addr, 0x4005_6714 | 0x4005_6834);
            let o = u32::from(reent);
            let (s, end, base) = (a(o), a(o + 1), a(o + 2));
            let (v, used) = parse_int(
                sys,
                core,
                s,
                base,
                matches!(addr, 0x4005_681C | 0x4005_6714),
            );
            if end != 0 {
                sys.write32(core, end, s.wrapping_add(used));
            }
            v
        }
        0x4005_66B4 | 0x4005_6678 => {
            // itoa(value, buf, base)
            let (v, buf, base) = (a(0) as i32, a(1), a(2));
            let neg = v < 0 && base == 10;
            let mag = if neg { v.unsigned_abs() } else { v as u32 };
            write_bytes(sys, core, buf, &int_text(mag, neg, base));
            buf
        }
        0x4005_6258 | 0x4005_61F0 => {
            write_bytes(sys, core, a(1), &int_text(a(0), false, a(2)));
            a(1)
        }
        0x4000_1004 => {
            sys.rand_state = a(0);
            0
        }
        0x4000_1058 => {
            sys.rand_state = sys
                .rand_state
                .wrapping_mul(1_103_515_245)
                .wrapping_add(12345);
            (sys.rand_state >> 16) & 0x7FFF
        }
        0x4000_C728 | 0x4000_C730 => 0, // __dummy_lock
        _ => return false,
    };
    cpu.ret(r, None);
    true
}
