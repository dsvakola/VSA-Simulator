//! The 8051 instruction set. Opcodes are decoded by their row (high nibble)
//! and column (low nibble), the way the official opcode map is laid out.

use super::*;

/// Runs instruction `op` (already fetched) and returns its machine cycles.
pub(super) fn execute(m: &mut Mcs51, op: u8) -> u64 {
    let row = op >> 4;
    let col = op & 0x0F;
    match col {
        0x0 => col0(m, row),
        0x1 => {
            // AJMP / ACALL: 11-bit address inside the current 2 KB page.
            let lo = m.fetch() as u16;
            let target = (m.pc & 0xF800) | ((op as u16 & 0xE0) << 3) | lo;
            if row & 1 == 1 {
                let pc = m.pc;
                m.push(pc as u8);
                m.push((pc >> 8) as u8);
            }
            m.pc = target;
            2
        }
        0x2 => col2(m, row),
        0x3 => col3(m, row),
        0x4 => col4(m, row),
        0x5 => col5(m, row, op),
        _ => reg_ops(m, row, col),
    }
}

fn rel(m: &mut Mcs51) -> u16 {
    let r = m.fetch() as i8;
    m.pc.wrapping_add(r as i16 as u16)
}

fn jump_if(m: &mut Mcs51, cond: bool) -> u64 {
    let t = rel(m);
    if cond {
        m.pc = t;
    }
    2
}

fn col0(m: &mut Mcs51, row: u8) -> u64 {
    match row {
        0x0 => 1, // NOP
        0x1 => {
            // JBC bit, rel
            let bit = m.fetch();
            let set = m.read_bit_rmw(bit);
            if set {
                m.write_bit(bit, false);
            }
            jump_if(m, set)
        }
        0x2 => {
            let bit = m.fetch();
            let v = m.read_bit(bit);
            jump_if(m, v)
        }
        0x3 => {
            let bit = m.fetch();
            let v = m.read_bit(bit);
            jump_if(m, !v)
        }
        0x4 => {
            let c = m.carry();
            jump_if(m, c)
        }
        0x5 => {
            let c = m.carry();
            jump_if(m, !c)
        }
        0x6 => {
            let z = m.acc() == 0;
            jump_if(m, z)
        }
        0x7 => {
            let z = m.acc() == 0;
            jump_if(m, !z)
        }
        0x8 => jump_if(m, true), // SJMP
        0x9 => {
            let v = m.fetch16();
            m.set_dptr(v);
            2
        }
        0xA => {
            // ORL C, /bit
            let bit = m.fetch();
            let v = m.carry() || !m.read_bit(bit);
            m.set_carry(v);
            2
        }
        0xB => {
            // ANL C, /bit
            let bit = m.fetch();
            let v = m.carry() && !m.read_bit(bit);
            m.set_carry(v);
            2
        }
        0xC => {
            let a = m.fetch();
            let v = m.read_direct(a);
            m.push(v);
            2
        }
        0xD => {
            let a = m.fetch();
            let v = m.pop();
            m.write_direct(a, v);
            2
        }
        0xE => {
            let v = m.xram[m.dptr() as usize];
            m.set_acc(v);
            2
        }
        _ => {
            let a = m.acc();
            let d = m.dptr() as usize;
            m.xram[d] = a;
            2
        }
    }
}

fn col2(m: &mut Mcs51, row: u8) -> u64 {
    match row {
        0x0 => {
            m.pc = m.fetch16();
            2
        }
        0x1 => {
            let t = m.fetch16();
            let pc = m.pc;
            m.push(pc as u8);
            m.push((pc >> 8) as u8);
            m.pc = t;
            2
        }
        0x2 | 0x3 => {
            let hi = m.pop() as u16;
            let lo = m.pop() as u16;
            m.pc = hi << 8 | lo;
            if row == 3 {
                m.end_interrupt();
            }
            2
        }
        0x4..=0x6 => {
            let a = m.fetch();
            let v = m.read_direct_rmw(a);
            let acc = m.acc();
            m.write_direct(a, logic(row, v, acc));
            1
        }
        0x7 => {
            let bit = m.fetch();
            let v = m.carry() || m.read_bit(bit);
            m.set_carry(v);
            2
        }
        0x8 => {
            let bit = m.fetch();
            let v = m.carry() && m.read_bit(bit);
            m.set_carry(v);
            2
        }
        0x9 => {
            let bit = m.fetch();
            let c = m.carry();
            m.write_bit(bit, c);
            2
        }
        0xA => {
            let bit = m.fetch();
            let v = m.read_bit(bit);
            m.set_carry(v);
            1
        }
        0xB => {
            let bit = m.fetch();
            let v = m.read_bit_rmw(bit);
            m.write_bit(bit, !v);
            1
        }
        0xC => {
            let bit = m.fetch();
            m.write_bit(bit, false);
            1
        }
        0xD => {
            let bit = m.fetch();
            m.write_bit(bit, true);
            1
        }
        0xE => {
            // MOVX A, @R0 (P2 gives the high address byte)
            let addr = xaddr(m, 0);
            let v = m.xram[addr];
            m.set_acc(v);
            2
        }
        _ => {
            let addr = xaddr(m, 0);
            m.xram[addr] = m.acc();
            2
        }
    }
}

/// MOVX @Ri address: Ri is the low byte, the P2 latch the high byte.
fn xaddr(m: &Mcs51, r: u8) -> usize {
    ((m.sfr_get(P2) as usize) << 8) | m.reg(r) as usize
}

fn logic(row: u8, a: u8, b: u8) -> u8 {
    match row & 0xF {
        0x4 => a | b,
        0x5 => a & b,
        _ => a ^ b,
    }
}

fn col3(m: &mut Mcs51, row: u8) -> u64 {
    match row {
        0x0 => {
            let a = m.acc();
            m.set_acc(a.rotate_right(1));
            1
        }
        0x1 => {
            let a = m.acc();
            let c = m.carry();
            m.set_carry(a & 1 != 0);
            m.set_acc((a >> 1) | if c { 0x80 } else { 0 });
            1
        }
        0x2 => {
            let a = m.acc();
            m.set_acc(a.rotate_left(1));
            1
        }
        0x3 => {
            let a = m.acc();
            let c = m.carry();
            m.set_carry(a & 0x80 != 0);
            m.set_acc((a << 1) | c as u8);
            1
        }
        0x4..=0x6 => {
            let a = m.fetch();
            let d = m.fetch();
            let v = m.read_direct_rmw(a);
            m.write_direct(a, logic(row, v, d));
            2
        }
        0x7 => {
            m.pc = m.dptr().wrapping_add(m.acc() as u16);
            2
        }
        0x8 => {
            let v = m.code_byte(m.pc.wrapping_add(m.acc() as u16));
            m.set_acc(v);
            2
        }
        0x9 => {
            let v = m.code_byte(m.dptr().wrapping_add(m.acc() as u16));
            m.set_acc(v);
            2
        }
        0xA => {
            let d = m.dptr().wrapping_add(1);
            m.set_dptr(d);
            2
        }
        0xB => {
            let c = m.carry();
            m.set_carry(!c);
            1
        }
        0xC => {
            m.set_carry(false);
            1
        }
        0xD => {
            m.set_carry(true);
            1
        }
        0xE => {
            let addr = xaddr(m, 1);
            let v = m.xram[addr];
            m.set_acc(v);
            2
        }
        _ => {
            let addr = xaddr(m, 1);
            m.xram[addr] = m.acc();
            2
        }
    }
}

fn add(m: &mut Mcs51, b: u8, with_carry: bool) {
    let a = m.acc();
    let c = (with_carry && m.carry()) as u8;
    let sum = a as u16 + b as u16 + c as u16;
    let r = sum as u8;
    m.set_carry(sum > 0xFF);
    m.set_flag(AC, (a & 0xF) + (b & 0xF) + c > 0xF);
    m.set_flag(OV, (a ^ r) & (b ^ r) & 0x80 != 0);
    m.set_acc(r);
}

fn subb(m: &mut Mcs51, b: u8) {
    let a = m.acc();
    let c = m.carry() as u8;
    let r = a.wrapping_sub(b).wrapping_sub(c);
    m.set_carry((a as u16) < b as u16 + c as u16);
    m.set_flag(AC, (a & 0xF) < (b & 0xF) + c);
    m.set_flag(OV, (a ^ b) & (a ^ r) & 0x80 != 0);
    m.set_acc(r);
}

fn cjne(m: &mut Mcs51, a: u8, b: u8) -> u64 {
    let t = rel(m);
    m.set_carry(a < b);
    if a != b {
        m.pc = t;
    }
    2
}

fn col4(m: &mut Mcs51, row: u8) -> u64 {
    match row {
        0x0 => {
            let a = m.acc().wrapping_add(1);
            m.set_acc(a);
            1
        }
        0x1 => {
            let a = m.acc().wrapping_sub(1);
            m.set_acc(a);
            1
        }
        0x2 => {
            let d = m.fetch();
            add(m, d, false);
            1
        }
        0x3 => {
            let d = m.fetch();
            add(m, d, true);
            1
        }
        0x4..=0x6 => {
            let d = m.fetch();
            let a = m.acc();
            m.set_acc(logic(row, a, d));
            1
        }
        0x7 => {
            let d = m.fetch();
            m.set_acc(d);
            1
        }
        0x8 => {
            // DIV AB
            let (a, b) = (m.acc(), m.sfr_get(B));
            m.set_carry(false);
            match (a.checked_div(b), a.checked_rem(b)) {
                (Some(q), Some(r)) => {
                    m.set_acc(q);
                    m.sfr_put(B, r);
                    m.set_flag(OV, false);
                }
                _ => m.set_flag(OV, true),
            }
            4
        }
        0x9 => {
            let d = m.fetch();
            subb(m, d);
            1
        }
        0xA => {
            // MUL AB
            let r = m.acc() as u16 * m.sfr_get(B) as u16;
            m.set_acc(r as u8);
            m.sfr_put(B, (r >> 8) as u8);
            m.set_carry(false);
            m.set_flag(OV, r > 0xFF);
            4
        }
        0xB => {
            let d = m.fetch();
            let a = m.acc();
            cjne(m, a, d)
        }
        0xC => {
            let a = m.acc();
            m.set_acc(a.rotate_left(4));
            1
        }
        0xD => {
            // DA A
            let mut a = m.acc() as u16;
            let mut cy = m.carry();
            if a & 0x0F > 9 || m.psw() & AC != 0 {
                a += 0x06;
                if a > 0xFF {
                    cy = true;
                }
            }
            if (a >> 4) & 0x1F > 9 || cy {
                a += 0x60;
                if a > 0xFF {
                    cy = true;
                }
            }
            m.set_carry(cy);
            m.set_acc(a as u8);
            1
        }
        0xE => {
            m.set_acc(0);
            1
        }
        _ => {
            let a = m.acc();
            m.set_acc(!a);
            1
        }
    }
}

fn col5(m: &mut Mcs51, row: u8, op: u8) -> u64 {
    match row {
        0x0 => {
            let a = m.fetch();
            let v = m.read_direct_rmw(a).wrapping_add(1);
            m.write_direct(a, v);
            1
        }
        0x1 => {
            let a = m.fetch();
            let v = m.read_direct_rmw(a).wrapping_sub(1);
            m.write_direct(a, v);
            1
        }
        0x2 => {
            let a = m.fetch();
            let v = m.read_direct(a);
            add(m, v, false);
            1
        }
        0x3 => {
            let a = m.fetch();
            let v = m.read_direct(a);
            add(m, v, true);
            1
        }
        0x4..=0x6 => {
            let a = m.fetch();
            let v = m.read_direct(a);
            let acc = m.acc();
            m.set_acc(logic(row, acc, v));
            1
        }
        0x7 => {
            let a = m.fetch();
            let d = m.fetch();
            m.write_direct(a, d);
            2
        }
        0x8 => {
            // MOV dest, src: the source address comes first.
            let src = m.fetch();
            let dst = m.fetch();
            let v = m.read_direct(src);
            m.write_direct(dst, v);
            2
        }
        0x9 => {
            let a = m.fetch();
            let v = m.read_direct(a);
            subb(m, v);
            1
        }
        0xA => {
            m.fault = Some(format!(
                "The program reached an invalid instruction (0x{op:02X}) at address 0x{:04X}.",
                m.pc.wrapping_sub(1)
            ));
            1
        }
        0xB => {
            let a = m.fetch();
            let v = m.read_direct(a);
            let acc = m.acc();
            cjne(m, acc, v)
        }
        0xC => {
            let a = m.fetch();
            let v = m.read_direct_rmw(a);
            let acc = m.acc();
            m.write_direct(a, acc);
            m.set_acc(v);
            1
        }
        0xD => {
            let a = m.fetch();
            let v = m.read_direct_rmw(a).wrapping_sub(1);
            m.write_direct(a, v);
            jump_if(m, v != 0)
        }
        0xE => {
            let a = m.fetch();
            let v = m.read_direct(a);
            m.set_acc(v);
            1
        }
        _ => {
            let a = m.fetch();
            let acc = m.acc();
            m.write_direct(a, acc);
            1
        }
    }
}

/// Reads the operand of columns 6..F: @R0, @R1 or R0..R7.
fn get(m: &Mcs51, col: u8) -> u8 {
    if col < 8 {
        m.read_indirect(m.reg(col - 6))
    } else {
        m.reg(col - 8)
    }
}

fn put(m: &mut Mcs51, col: u8, v: u8) {
    if col < 8 {
        let a = m.reg(col - 6);
        m.write_indirect(a, v);
    } else {
        m.set_reg(col - 8, v);
    }
}

fn reg_ops(m: &mut Mcs51, row: u8, col: u8) -> u64 {
    match row {
        0x0 => {
            let v = get(m, col).wrapping_add(1);
            put(m, col, v);
            1
        }
        0x1 => {
            let v = get(m, col).wrapping_sub(1);
            put(m, col, v);
            1
        }
        0x2 => {
            let v = get(m, col);
            add(m, v, false);
            1
        }
        0x3 => {
            let v = get(m, col);
            add(m, v, true);
            1
        }
        0x4..=0x6 => {
            let v = get(m, col);
            let a = m.acc();
            m.set_acc(logic(row, a, v));
            1
        }
        0x7 => {
            let d = m.fetch();
            put(m, col, d);
            1
        }
        0x8 => {
            let a = m.fetch();
            let v = get(m, col);
            m.write_direct(a, v);
            2
        }
        0x9 => {
            let v = get(m, col);
            subb(m, v);
            1
        }
        0xA => {
            let a = m.fetch();
            let v = m.read_direct(a);
            put(m, col, v);
            2
        }
        0xB => {
            let d = m.fetch();
            let v = get(m, col);
            cjne(m, v, d)
        }
        0xC => {
            let v = get(m, col);
            let a = m.acc();
            put(m, col, a);
            m.set_acc(v);
            1
        }
        0xD => {
            if col < 8 {
                // XCHD A, @Ri: swap the low nibbles.
                let v = get(m, col);
                let a = m.acc();
                put(m, col, (v & 0xF0) | (a & 0x0F));
                m.set_acc((a & 0xF0) | (v & 0x0F));
                1
            } else {
                let v = get(m, col).wrapping_sub(1);
                put(m, col, v);
                jump_if(m, v != 0)
            }
        }
        0xE => {
            let v = get(m, col);
            m.set_acc(v);
            1
        }
        _ => {
            let a = m.acc();
            put(m, col, a);
            1
        }
    }
}
