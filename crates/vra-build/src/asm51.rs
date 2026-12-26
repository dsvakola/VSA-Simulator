//! A built-in 8051 assembler for programs written in the Keil A51 style:
//! labels, ORG, EQU, SET, DATA, BIT, DB, DW, DS, END, the register names of
//! the 8051 and 8052 (P1, TMOD, ACC ...) and bits such as P1.0 or TI.

use crate::diag::{Diagnostic, Severity};
use std::collections::{BTreeMap, HashMap};

/// An assembled program.
pub struct Asm {
    bytes: BTreeMap<u32, u8>,
    pub warnings: Vec<Diagnostic>,
}

impl Asm {
    /// Bytes of program.
    pub fn size(&self) -> u32 {
        self.bytes.len() as u32
    }

    /// The program in Intel HEX.
    pub fn hex(&self) -> String {
        let mut out = String::new();
        let mut run: Vec<(u32, u8)> = Vec::new();
        let flush = |run: &mut Vec<(u32, u8)>, out: &mut String| {
            if run.is_empty() {
                return;
            }
            let addr = run[0].0;
            let mut sum: u32 = run.len() as u32 + (addr >> 8) + (addr & 0xFF);
            out.push_str(&format!(":{:02X}{:04X}00", run.len(), addr));
            for (_, b) in run.iter() {
                out.push_str(&format!("{b:02X}"));
                sum += u32::from(*b);
            }
            out.push_str(&format!("{:02X}\n", (0x100 - (sum & 0xFF)) & 0xFF));
            run.clear();
        };
        for (&a, &b) in &self.bytes {
            let contiguous = run.last().is_some_and(|&(l, _)| l + 1 == a);
            if !run.is_empty() && (!contiguous || run.len() == 16) {
                flush(&mut run, &mut out);
            }
            run.push((a, b));
        }
        flush(&mut run, &mut out);
        out.push_str(":00000001FF\n");
        out
    }
}

const SFRS: &[(&str, u32)] = &[
    ("P0", 0x80),
    ("SP", 0x81),
    ("DPL", 0x82),
    ("DPH", 0x83),
    ("PCON", 0x87),
    ("TCON", 0x88),
    ("TMOD", 0x89),
    ("TL0", 0x8A),
    ("TL1", 0x8B),
    ("TH0", 0x8C),
    ("TH1", 0x8D),
    ("AUXR", 0x8E),
    ("P1", 0x90),
    ("SCON", 0x98),
    ("SBUF", 0x99),
    ("P2", 0xA0),
    ("IE", 0xA8),
    ("P3", 0xB0),
    ("IP", 0xB8),
    ("T2CON", 0xC8),
    ("T2MOD", 0xC9),
    ("RCAP2L", 0xCA),
    ("RCAP2H", 0xCB),
    ("TL2", 0xCC),
    ("TH2", 0xCD),
    ("PSW", 0xD0),
    ("ACC", 0xE0),
    ("B", 0xF0),
];

const BITS: &[(&str, u32)] = &[
    ("IT0", 0x88),
    ("IE0", 0x89),
    ("IT1", 0x8A),
    ("IE1", 0x8B),
    ("TR0", 0x8C),
    ("TF0", 0x8D),
    ("TR1", 0x8E),
    ("TF1", 0x8F),
    ("RI", 0x98),
    ("TI", 0x99),
    ("RB8", 0x9A),
    ("TB8", 0x9B),
    ("REN", 0x9C),
    ("SM2", 0x9D),
    ("SM1", 0x9E),
    ("SM0", 0x9F),
    ("EX0", 0xA8),
    ("ET0", 0xA9),
    ("EX1", 0xAA),
    ("ET1", 0xAB),
    ("ES", 0xAC),
    ("ET2", 0xAD),
    ("EA", 0xAF),
    ("RXD", 0xB0),
    ("TXD", 0xB1),
    ("INT0", 0xB2),
    ("INT1", 0xB3),
    ("T0", 0xB4),
    ("T1", 0xB5),
    ("WR", 0xB6),
    ("RD", 0xB7),
    ("PX0", 0xB8),
    ("PT0", 0xB9),
    ("PX1", 0xBA),
    ("PT1", 0xBB),
    ("PS", 0xBC),
    ("PT2", 0xBD),
    ("CP_RL2", 0xC8),
    ("C_T2", 0xC9),
    ("TR2", 0xCA),
    ("EXEN2", 0xCB),
    ("TCLK", 0xCC),
    ("RCLK", 0xCD),
    ("EXF2", 0xCE),
    ("TF2", 0xCF),
    ("P", 0xD0),
    ("OV", 0xD2),
    ("RS0", 0xD3),
    ("RS1", 0xD4),
    ("F0", 0xD5),
    ("AC", 0xD6),
    ("CY", 0xD7),
];

/// One operand as written.
#[derive(Debug, Clone, PartialEq)]
enum Opd {
    A,
    AB,
    C,
    Dptr,
    AtDptr,
    AtADptr,
    AtAPc,
    R(u8),
    AtR(u8),
    Imm(String),
    NotBit(String),
    /// An address, a bit or a label: what it is depends on the instruction.
    Expr(String),
}

struct Ctx<'a> {
    syms: &'a HashMap<String, i64>,
    pc: u32,
    /// Last pass: unknown names are mistakes.
    last: bool,
}

type Res<T> = Result<T, String>;

fn bad_operands(m: &str) -> String {
    format!("{m} cannot take these operands. Check the instruction in the 8051 instruction list.")
}

/// Splits on commas outside quotes.
fn split_operands(s: &str) -> Vec<String> {
    let mut v = Vec::new();
    let mut cur = String::new();
    let mut q: Option<char> = None;
    for ch in s.chars() {
        match q {
            Some(c) if ch == c => {
                q = None;
                cur.push(ch);
            }
            Some(_) => cur.push(ch),
            None if ch == '\'' || ch == '"' => {
                q = Some(ch);
                cur.push(ch);
            }
            None if ch == ',' => v.push(std::mem::take(&mut cur).trim().to_string()),
            None => cur.push(ch),
        }
    }
    if !cur.trim().is_empty() || !v.is_empty() {
        v.push(cur.trim().to_string());
    }
    v
}

/// Removes a ; comment (outside quotes).
fn strip_comment(l: &str) -> &str {
    let mut q: Option<char> = None;
    for (i, ch) in l.char_indices() {
        match q {
            Some(c) if ch == c => q = None,
            Some(_) => {}
            None if ch == '\'' || ch == '"' => q = Some(ch),
            None if ch == ';' => return &l[..i],
            None => {}
        }
    }
    l
}

fn operand(s: &str) -> Opd {
    let u = s.trim().to_ascii_uppercase().replace(' ', "");
    match u.as_str() {
        "A" => return Opd::A,
        "AB" => return Opd::AB,
        "C" => return Opd::C,
        "DPTR" => return Opd::Dptr,
        "@DPTR" => return Opd::AtDptr,
        "@A+DPTR" => return Opd::AtADptr,
        "@A+PC" => return Opd::AtAPc,
        "@R0" => return Opd::AtR(0),
        "@R1" => return Opd::AtR(1),
        _ => {}
    }
    if u.len() == 2 && u.starts_with('R') {
        if let Some(n) = u[1..].parse::<u8>().ok().filter(|n| *n < 8) {
            return Opd::R(n);
        }
    }
    let t = s.trim();
    if let Some(e) = t.strip_prefix('#') {
        return Opd::Imm(e.trim().to_string());
    }
    if let Some(e) = t.strip_prefix('/') {
        return Opd::NotBit(e.trim().to_string());
    }
    Opd::Expr(t.to_string())
}

/// Reads a number: 30H, 0x30, 1010B, 17Q, 17O, 48 or 'A'.
fn number(s: &str) -> Option<i64> {
    let u = s.to_ascii_uppercase();
    if let Some(h) = u.strip_prefix("0X") {
        return i64::from_str_radix(h, 16).ok();
    }
    let (digits, radix) = if let Some(h) = u.strip_suffix('H') {
        (h, 16)
    } else if let Some(b) = u
        .strip_suffix('B')
        .filter(|b| b.chars().all(|c| c == '0' || c == '1'))
    {
        (b, 2)
    } else if let Some(o) = u.strip_suffix('Q').or_else(|| u.strip_suffix('O')) {
        (o, 8)
    } else if let Some(d) = u.strip_suffix('D') {
        (d, 10)
    } else {
        (u.as_str(), 10)
    };
    if !digits.starts_with(|c: char| c.is_ascii_digit()) {
        return None;
    }
    i64::from_str_radix(digits, radix).ok()
}

#[derive(Debug, Clone, PartialEq)]
enum ETok {
    Num(i64),
    Name(String),
    Op(String),
    Open,
    Close,
}

fn lex(s: &str) -> Res<Vec<ETok>> {
    let c: Vec<char> = s.chars().collect();
    let mut v = Vec::new();
    let mut i = 0;
    while i < c.len() {
        let ch = c[i];
        if ch.is_whitespace() {
            i += 1;
        } else if ch == '\'' || ch == '"' {
            let end = c[i + 1..]
                .iter()
                .position(|&x| x == ch)
                .ok_or("A quote is not closed.")?;
            let txt: Vec<char> = c[i + 1..i + 1 + end].to_vec();
            let mut val: i64 = 0;
            for t in &txt {
                val = (val << 8) | (*t as i64 & 0xFF);
            }
            v.push(ETok::Num(val));
            i += end + 2;
        } else if ch.is_ascii_alphanumeric() || ch == '_' || ch == '?' || ch == '$' {
            let start = i;
            while i < c.len()
                && (c[i].is_ascii_alphanumeric() || c[i] == '_' || c[i] == '?' || c[i] == '$')
            {
                i += 1;
            }
            let w: String = c[start..i].iter().collect();
            if w.starts_with(|c: char| c.is_ascii_digit()) {
                v.push(ETok::Num(
                    number(&w).ok_or(format!("'{w}' is not a number."))?,
                ));
            } else {
                let up = w.to_ascii_uppercase();
                match up.as_str() {
                    "MOD" | "AND" | "OR" | "XOR" | "NOT" | "SHL" | "SHR" | "HIGH" | "LOW"
                    | "EQ" | "NE" | "LT" | "LE" | "GT" | "GE" => v.push(ETok::Op(up)),
                    _ => v.push(ETok::Name(up)),
                }
            }
        } else if ch == '(' {
            v.push(ETok::Open);
            i += 1;
        } else if ch == ')' {
            v.push(ETok::Close);
            i += 1;
        } else if "+-*/.&|^~<>=!".contains(ch) {
            let two: String = c[i..(i + 2).min(c.len())].iter().collect();
            if ["<<", ">>", "<=", ">=", "<>", "==", "!="].contains(&two.as_str()) {
                v.push(ETok::Op(two));
                i += 2;
            } else {
                v.push(ETok::Op(ch.to_string()));
                i += 1;
            }
        } else {
            return Err(format!("'{ch}' is not allowed here."));
        }
    }
    Ok(v)
}

struct Parser<'a, 'b> {
    t: Vec<ETok>,
    i: usize,
    ctx: &'a Ctx<'b>,
}

impl Parser<'_, '_> {
    fn peek_op(&self) -> Option<&str> {
        match self.t.get(self.i) {
            Some(ETok::Op(o)) => Some(o.as_str()),
            _ => None,
        }
    }

    fn binary(&mut self, level: usize) -> Res<i64> {
        const LEVELS: &[&[&str]] = &[
            &["OR", "|", "XOR", "^"],
            &["AND", "&"],
            &[
                "EQ", "NE", "LT", "LE", "GT", "GE", "==", "!=", "<>", "<", ">", "<=", ">=",
            ],
            &["+", "-"],
            &["*", "/", "MOD", "SHL", "SHR", "<<", ">>"],
        ];
        if level == LEVELS.len() {
            return self.unary();
        }
        let mut a = self.binary(level + 1)?;
        while let Some(op) = self.peek_op().map(str::to_string) {
            if !LEVELS[level].contains(&op.as_str()) {
                break;
            }
            self.i += 1;
            let b = self.binary(level + 1)?;
            a = match op.as_str() {
                "OR" | "|" => a | b,
                "XOR" | "^" => a ^ b,
                "AND" | "&" => a & b,
                "EQ" | "==" => -((a == b) as i64),
                "NE" | "!=" | "<>" => -((a != b) as i64),
                "LT" | "<" => -((a < b) as i64),
                "LE" | "<=" => -((a <= b) as i64),
                "GT" | ">" => -((a > b) as i64),
                "GE" | ">=" => -((a >= b) as i64),
                "+" => a.wrapping_add(b),
                "-" => a.wrapping_sub(b),
                "*" => a.wrapping_mul(b),
                "/" | "MOD" if b == 0 => return Err("Division by zero.".into()),
                "/" => a / b,
                "MOD" => a % b,
                "SHL" | "<<" => a << (b & 31),
                _ => a >> (b & 31),
            };
        }
        Ok(a)
    }

    fn unary(&mut self) -> Res<i64> {
        if let Some(op) = self.peek_op().map(str::to_string) {
            match op.as_str() {
                "-" => {
                    self.i += 1;
                    return Ok(-self.unary()?);
                }
                "+" => {
                    self.i += 1;
                    return self.unary();
                }
                "NOT" | "~" => {
                    self.i += 1;
                    return Ok(!self.unary()? & 0xFFFF);
                }
                "HIGH" => {
                    self.i += 1;
                    return Ok((self.unary()? >> 8) & 0xFF);
                }
                "LOW" => {
                    self.i += 1;
                    return Ok(self.unary()? & 0xFF);
                }
                _ => {}
            }
        }
        let v = self.atom()?;
        // Bit of a byte: P1.0, ACC.7, 20H.3
        if self.peek_op() == Some(".") {
            self.i += 1;
            let bit = self.atom()?;
            if !(0..8).contains(&bit) {
                return Err("A bit number must be 0 to 7.".into());
            }
            return if (0x20..0x30).contains(&v) {
                Ok((v - 0x20) * 8 + bit)
            } else if v >= 0x80 && v % 8 == 0 && v < 0x100 {
                Ok(v + bit)
            } else {
                Err(format!("Address {v:02X}H has no separate bits."))
            };
        }
        Ok(v)
    }

    fn atom(&mut self) -> Res<i64> {
        match self.t.get(self.i).cloned() {
            Some(ETok::Num(n)) => {
                self.i += 1;
                Ok(n)
            }
            Some(ETok::Name(n)) => {
                self.i += 1;
                if n == "$" {
                    return Ok(self.ctx.pc as i64);
                }
                match self.ctx.syms.get(&n) {
                    Some(v) => Ok(*v),
                    None if self.ctx.last => Err(format!("Unknown name '{n}'. Check its spelling, or define it as a label or with EQU.")),
                    None => Ok(0),
                }
            }
            Some(ETok::Open) => {
                self.i += 1;
                let v = self.binary(0)?;
                if self.t.get(self.i) != Some(&ETok::Close) {
                    return Err("A ')' is missing.".into());
                }
                self.i += 1;
                Ok(v)
            }
            _ => Err("A value is missing.".into()),
        }
    }
}

fn eval(s: &str, ctx: &Ctx) -> Res<i64> {
    let t = lex(s)?;
    if t.is_empty() {
        return Err("A value is missing.".into());
    }
    let mut p = Parser { t, i: 0, ctx };
    let v = p.binary(0)?;
    if p.i != p.t.len() {
        return Err(format!("'{s}' is not a valid value."));
    }
    Ok(v)
}

fn byte(s: &str, ctx: &Ctx, what: &str) -> Res<u8> {
    let v = eval(s, ctx)?;
    if !(-128..=255).contains(&v) {
        return Err(format!("{what} {v} does not fit in a byte (0 to 255)."));
    }
    Ok(v as u8)
}

fn direct(s: &str, ctx: &Ctx) -> Res<u8> {
    let v = eval(s, ctx)?;
    if !(0..=255).contains(&v) {
        return Err(format!(
            "Address {v} is outside the internal RAM and registers (0 to FFH). For a number, write # before it."
        ));
    }
    Ok(v as u8)
}

fn rel(s: &str, ctx: &Ctx, end: u32) -> Res<u8> {
    let target = eval(s, ctx)?;
    let d = target - end as i64;
    if ctx.last && !(-128..=127).contains(&d) {
        return Err(format!("The jump to {s} is too far ({d} bytes; at most 127 back or forward). Use LJMP, or JMP."));
    }
    Ok(d as i8 as u8)
}

fn addr16(s: &str, ctx: &Ctx) -> Res<[u8; 2]> {
    let v = eval(s, ctx)?;
    if !(0..=0xFFFF).contains(&v) && ctx.last {
        return Err(format!("Address {v} is outside 0 to FFFFH."));
    }
    Ok([(v >> 8) as u8, v as u8])
}

/// Encodes one instruction at ctx.pc.
fn encode(m: &str, ops: &[Opd], ctx: &Ctx) -> Res<Vec<u8>> {
    use Opd::*;
    let pc = ctx.pc;
    let e = |s: &String| direct(s, ctx);
    let bad = || Err(bad_operands(m));
    let r = |o: u8, n: u8| o + n;
    Ok(match (m, ops) {
        ("NOP", []) => vec![0x00],
        ("RET", []) => vec![0x22],
        ("RETI", []) => vec![0x32],
        ("AJMP" | "ACALL", [Expr(t)]) => {
            let a = eval(t, ctx)?;
            if ctx.last && (a as u32 & 0xF800) != ((pc + 2) & 0xF800) {
                return Err(format!(
                    "{m} cannot reach {t}: it is in another 2 KB block. Use LJMP or LCALL."
                ));
            }
            let op = if m == "AJMP" { 0x01 } else { 0x11 };
            vec![(((a >> 8) & 7) as u8) << 5 | op, a as u8]
        }
        ("LJMP" | "JMP", [Expr(t)]) => [vec![0x02], addr16(t, ctx)?.to_vec()].concat(),
        ("LCALL" | "CALL", [Expr(t)]) => [vec![0x12], addr16(t, ctx)?.to_vec()].concat(),
        ("JMP", [AtADptr]) => vec![0x73],
        ("SJMP", [Expr(t)]) => vec![0x80, rel(t, ctx, pc + 2)?],
        ("JC", [Expr(t)]) => vec![0x40, rel(t, ctx, pc + 2)?],
        ("JNC", [Expr(t)]) => vec![0x50, rel(t, ctx, pc + 2)?],
        ("JZ", [Expr(t)]) => vec![0x60, rel(t, ctx, pc + 2)?],
        ("JNZ", [Expr(t)]) => vec![0x70, rel(t, ctx, pc + 2)?],
        ("JB", [Expr(b), Expr(t)]) => vec![0x20, e(b)?, rel(t, ctx, pc + 3)?],
        ("JNB", [Expr(b), Expr(t)]) => vec![0x30, e(b)?, rel(t, ctx, pc + 3)?],
        ("JBC", [Expr(b), Expr(t)]) => vec![0x10, e(b)?, rel(t, ctx, pc + 3)?],
        ("DJNZ", [R(n), Expr(t)]) => vec![r(0xD8, *n), rel(t, ctx, pc + 2)?],
        ("DJNZ", [Expr(d), Expr(t)]) => vec![0xD5, e(d)?, rel(t, ctx, pc + 3)?],
        ("CJNE", [A, Imm(i), Expr(t)]) => {
            vec![0xB4, byte(i, ctx, "The value")?, rel(t, ctx, pc + 3)?]
        }
        ("CJNE", [A, Expr(d), Expr(t)]) => vec![0xB5, e(d)?, rel(t, ctx, pc + 3)?],
        ("CJNE", [AtR(n), Imm(i), Expr(t)]) => vec![
            r(0xB6, *n),
            byte(i, ctx, "The value")?,
            rel(t, ctx, pc + 3)?,
        ],
        ("CJNE", [R(n), Imm(i), Expr(t)]) => vec![
            r(0xB8, *n),
            byte(i, ctx, "The value")?,
            rel(t, ctx, pc + 3)?,
        ],
        ("RR", [A]) => vec![0x03],
        ("RRC", [A]) => vec![0x13],
        ("RL", [A]) => vec![0x23],
        ("RLC", [A]) => vec![0x33],
        ("SWAP", [A]) => vec![0xC4],
        ("DA", [A]) => vec![0xD4],
        ("CLR", [A]) => vec![0xE4],
        ("CPL", [A]) => vec![0xF4],
        ("CLR", [C]) => vec![0xC3],
        ("SETB", [C]) => vec![0xD3],
        ("CPL", [C]) => vec![0xB3],
        ("CLR", [Expr(b)]) => vec![0xC2, e(b)?],
        ("SETB", [Expr(b)]) => vec![0xD2, e(b)?],
        ("CPL", [Expr(b)]) => vec![0xB2, e(b)?],
        ("MUL", [AB]) => vec![0xA4],
        ("DIV", [AB]) => vec![0x84],
        ("INC", [A]) => vec![0x04],
        ("INC", [AtR(n)]) => vec![r(0x06, *n)],
        ("INC", [R(n)]) => vec![r(0x08, *n)],
        ("INC", [Dptr]) => vec![0xA3],
        ("INC", [Expr(d)]) => vec![0x05, e(d)?],
        ("DEC", [A]) => vec![0x14],
        ("DEC", [AtR(n)]) => vec![r(0x16, *n)],
        ("DEC", [R(n)]) => vec![r(0x18, *n)],
        ("DEC", [Expr(d)]) => vec![0x15, e(d)?],
        ("PUSH", [Expr(d)]) => vec![0xC0, e(d)?],
        ("POP", [Expr(d)]) => vec![0xD0, e(d)?],
        ("PUSH" | "POP", [A]) => vec![if m == "PUSH" { 0xC0 } else { 0xD0 }, 0xE0],
        ("ADD" | "ADDC" | "SUBB" | "ORL" | "ANL" | "XRL", [A, src]) => {
            let base: u8 = match m {
                "ADD" => 0x20,
                "ADDC" => 0x30,
                "SUBB" => 0x90,
                "ORL" => 0x40,
                "ANL" => 0x50,
                _ => 0x60,
            };
            match src {
                Imm(i) => vec![base + 4, byte(i, ctx, "The value")?],
                AtR(n) => vec![base + 6 + n],
                R(n) => vec![base + 8 + n],
                Expr(d) => vec![base + 5, e(d)?],
                _ => return bad(),
            }
        }
        ("ORL" | "ANL" | "XRL", [Expr(d), A]) => {
            let base: u8 = match m {
                "ORL" => 0x42,
                "ANL" => 0x52,
                _ => 0x62,
            };
            vec![base, e(d)?]
        }
        ("ORL" | "ANL" | "XRL", [Expr(d), Imm(i)]) => {
            let base: u8 = match m {
                "ORL" => 0x43,
                "ANL" => 0x53,
                _ => 0x63,
            };
            vec![base, e(d)?, byte(i, ctx, "The value")?]
        }
        ("ORL", [C, Expr(b)]) => vec![0x72, e(b)?],
        ("ANL", [C, Expr(b)]) => vec![0x82, e(b)?],
        ("ORL", [C, NotBit(b)]) => vec![0xA0, e(b)?],
        ("ANL", [C, NotBit(b)]) => vec![0xB0, e(b)?],
        ("XCH", [A, AtR(n)]) => vec![r(0xC6, *n)],
        ("XCH", [A, R(n)]) => vec![r(0xC8, *n)],
        ("XCH", [A, Expr(d)]) => vec![0xC5, e(d)?],
        ("XCHD", [A, AtR(n)]) => vec![r(0xD6, *n)],
        ("MOVC", [A, AtADptr]) => vec![0x93],
        ("MOVC", [A, AtAPc]) => vec![0x83],
        ("MOVX", [A, AtDptr]) => vec![0xE0],
        ("MOVX", [A, AtR(n)]) => vec![r(0xE2, *n)],
        ("MOVX", [AtDptr, A]) => vec![0xF0],
        ("MOVX", [AtR(n), A]) => vec![r(0xF2, *n)],
        ("MOV", [Dptr, Imm(i)]) => [vec![0x90], addr16(i, ctx)?.to_vec()].concat(),
        ("MOV", [A, Imm(i)]) => vec![0x74, byte(i, ctx, "The value")?],
        ("MOV", [A, AtR(n)]) => vec![r(0xE6, *n)],
        ("MOV", [A, R(n)]) => vec![r(0xE8, *n)],
        ("MOV", [A, Expr(d)]) => vec![0xE5, e(d)?],
        ("MOV", [R(n), A]) => vec![r(0xF8, *n)],
        ("MOV", [R(n), Imm(i)]) => vec![r(0x78, *n), byte(i, ctx, "The value")?],
        ("MOV", [R(n), Expr(d)]) => vec![r(0xA8, *n), e(d)?],
        ("MOV", [AtR(n), A]) => vec![r(0xF6, *n)],
        ("MOV", [AtR(n), Imm(i)]) => vec![r(0x76, *n), byte(i, ctx, "The value")?],
        ("MOV", [AtR(n), Expr(d)]) => vec![r(0xA6, *n), e(d)?],
        ("MOV", [C, Expr(b)]) => vec![0xA2, e(b)?],
        ("MOV", [Expr(b), C]) => vec![0x92, e(b)?],
        ("MOV", [Expr(d), A]) => vec![0xF5, e(d)?],
        ("MOV", [Expr(d), Imm(i)]) => vec![0x75, e(d)?, byte(i, ctx, "The value")?],
        ("MOV", [Expr(d), AtR(n)]) => vec![r(0x86, *n), e(d)?],
        ("MOV", [Expr(d), R(n)]) => vec![r(0x88, *n), e(d)?],
        ("MOV", [Expr(d), Expr(s)]) => vec![0x85, e(s)?, e(d)?],
        _ => return bad(),
    })
}

const MNEMONICS: &[&str] = &[
    "NOP", "RET", "RETI", "AJMP", "ACALL", "LJMP", "LCALL", "JMP", "CALL", "SJMP", "JC", "JNC",
    "JZ", "JNZ", "JB", "JNB", "JBC", "DJNZ", "CJNE", "RR", "RRC", "RL", "RLC", "SWAP", "DA", "CLR",
    "CPL", "SETB", "MUL", "DIV", "INC", "DEC", "PUSH", "POP", "ADD", "ADDC", "SUBB", "ORL", "ANL",
    "XRL", "XCH", "XCHD", "MOVC", "MOVX", "MOV",
];

/// One source line, split up.
struct Line {
    no: u32,
    label: Option<String>,
    word: String,
    rest: String,
}

fn split_line(no: u32, raw: &str) -> Option<Line> {
    let l = strip_comment(raw).trim_end();
    let t = l.trim_start();
    if t.is_empty() || t.starts_with('$') || t.starts_with('#') {
        return None; // $MOD51, $INCLUDE(...), #include: the registers are built in.
    }
    let mut label = None;
    let mut body = t;
    // "LABEL:" (not inside quotes)
    if let Some(p) = t.find(':') {
        let head = &t[..p];
        if !head.is_empty()
            && head
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '?')
        {
            label = Some(head.to_ascii_uppercase());
            body = t[p + 1..].trim_start();
        }
    }
    let (word, rest) = match body.find(char::is_whitespace) {
        Some(p) => (&body[..p], body[p..].trim()),
        None => (body, ""),
    };
    Some(Line {
        no,
        label,
        word: word.to_ascii_uppercase(),
        rest: rest.to_string(),
    })
}

const DEFINERS: &[&str] = &["EQU", "SET", "DATA", "IDATA", "XDATA", "BIT", "CODE", "REG"];

/// Assembles a program.
pub fn assemble(src: &str) -> Result<Asm, Vec<Diagnostic>> {
    let lines: Vec<Line> = src
        .lines()
        .enumerate()
        .filter_map(|(i, l)| split_line(i as u32 + 1, l))
        .collect();
    let mut syms: HashMap<String, i64> = HashMap::new();
    for (n, a) in SFRS.iter().chain(BITS.iter()) {
        syms.insert(n.to_string(), i64::from(*a));
    }
    let builtin = syms.clone();
    let mut result = None;
    // Instruction sizes do not depend on values, so the names settle within a
    // few passes; the last pass reports mistakes.
    for pass in 0..4 {
        let last = pass == 3;
        let mut bytes: BTreeMap<u32, u8> = BTreeMap::new();
        let mut errors = Vec::new();
        let mut warnings = Vec::new();
        let mut pc: u32 = 0;
        let mut new_syms = builtin.clone();
        let mut ended = false;
        for l in &lines {
            if ended {
                break;
            }
            let err = |m: String| Diagnostic::new(Severity::Error, l.no, 1, m);
            // "NAME EQU value" and similar: the name comes first.
            let mut parts = l.rest.splitn(2, char::is_whitespace);
            let second = parts.next().unwrap_or("").to_ascii_uppercase();
            if l.label.is_none() && DEFINERS.contains(&second.as_str()) {
                let value = parts.next().unwrap_or("").trim();
                let ctx = Ctx {
                    syms: &syms,
                    pc,
                    last,
                };
                match eval(value, &ctx) {
                    Ok(v) => {
                        new_syms.insert(l.word.clone(), v);
                    }
                    Err(e) if last => errors.push(err(e)),
                    Err(_) => {}
                }
                continue;
            }
            if let Some(lab) = &l.label {
                if last && builtin.contains_key(lab) {
                    errors.push(err(format!(
                        "'{lab}' is the name of a register or bit; choose another label name."
                    )));
                }
                if last && new_syms.contains_key(lab) && !builtin.contains_key(lab) {
                    errors.push(err(format!("The label '{lab}' is defined twice.")));
                }
                new_syms.insert(lab.clone(), pc as i64);
            }
            if l.word.is_empty() {
                continue;
            }
            let ctx = Ctx {
                syms: &syms,
                pc,
                last,
            };
            let mut emit = |b: &[u8], pc: &mut u32, errors: &mut Vec<Diagnostic>| {
                for x in b {
                    if bytes.insert(*pc, *x).is_some() && last {
                        errors.push(err(format!("Two parts of the program are placed at address {:04X}H. Check the ORG lines.", *pc)));
                    }
                    *pc += 1;
                }
            };
            match l.word.as_str() {
                "END" => ended = true,
                "ORG" => match eval(&l.rest, &ctx) {
                    Ok(v) if (0..=0xFFFF).contains(&v) => pc = v as u32,
                    Ok(v) => errors.push(err(format!("ORG {v} is outside 0 to FFFFH."))),
                    Err(e) => errors.push(err(e)),
                },
                "CSEG" | "DSEG" | "BSEG" | "XSEG" | "ISEG" => {
                    let up = l.rest.to_ascii_uppercase();
                    if let Some(a) = up.trim().strip_prefix("AT") {
                        match eval(a, &ctx) {
                            Ok(v) => pc = v as u32,
                            Err(e) => errors.push(err(e)),
                        }
                    }
                }
                "USING" | "NAME" | "PUBLIC" | "EXTRN" | "RSEG" | "SEGMENT" => {}
                "DB" => {
                    for item in split_operands(&l.rest) {
                        let q = item.chars().next();
                        if (q == Some('\'') || q == Some('"'))
                            && item.len() >= 2
                            && item.ends_with(q.unwrap_or(' '))
                            && item.len() != 3
                        {
                            let s: Vec<u8> = item[1..item.len() - 1].bytes().collect();
                            emit(&s, &mut pc, &mut errors);
                        } else {
                            match byte(&item, &ctx, "The value") {
                                Ok(b) => emit(&[b], &mut pc, &mut errors),
                                Err(e) => {
                                    errors.push(err(e));
                                    pc += 1;
                                }
                            }
                        }
                    }
                }
                "DW" => {
                    for item in split_operands(&l.rest) {
                        match addr16(&item, &ctx) {
                            Ok(w) => emit(&w, &mut pc, &mut errors),
                            Err(e) => {
                                errors.push(err(e));
                                pc += 2;
                            }
                        }
                    }
                }
                "DS" | "DBIT" => match eval(&l.rest, &ctx) {
                    Ok(v) => pc += v.max(0) as u32,
                    Err(e) => errors.push(err(e)),
                },
                w if MNEMONICS.contains(&w) => {
                    let ops: Vec<Opd> =
                        split_operands(&l.rest).iter().map(|s| operand(s)).collect();
                    match encode(w, &ops, &ctx) {
                        Ok(b) => emit(&b, &mut pc, &mut errors),
                        Err(e) => {
                            // Keep the size the instruction would have, so later labels stay right.
                            errors.push(err(e));
                            pc += size_guess(w, &ops);
                        }
                    }
                }
                "VOID" | "INT" | "UNSIGNED" | "CHAR" | "WHILE" | "FOR" | "IF" | "RETURN" => {
                    errors.push(err(
                        "This looks like C code. Choose C in the list of languages above the code."
                            .to_string(),
                    ));
                }
                w => errors.push(err(format!(
                    "Unknown instruction '{w}'. Check its spelling (for example MOV, SETB, SJMP)."
                ))),
            }
        }
        if !ended && last && !lines.is_empty() {
            warnings.push(Diagnostic::new(
                Severity::Warning,
                0,
                0,
                "The program has no END line.",
            ));
        }
        syms = new_syms;
        if last {
            result = Some((bytes, errors, warnings));
        }
    }
    let (bytes, errors, warnings) = result.unwrap_or_default();
    if !errors.is_empty() {
        let mut errors = errors;
        errors.dedup_by(|a, b| a.line == b.line && a.message == b.message);
        return Err(errors);
    }
    Ok(Asm { bytes, warnings })
}

fn size_guess(m: &str, ops: &[Opd]) -> u32 {
    match m {
        "LJMP" | "LCALL" | "JMP" | "CALL" | "CJNE" | "JB" | "JNB" | "JBC" => 3,
        _ if ops
            .iter()
            .any(|o| matches!(o, Opd::Imm(_) | Opd::Expr(_) | Opd::NotBit(_))) =>
        {
            2
        }
        _ => 1,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bytes(src: &str) -> Vec<u8> {
        let a = assemble(src).unwrap_or_else(|e| panic!("{e:?}"));
        a.bytes.values().copied().collect()
    }

    #[test]
    fn encodes_a_blink_program() {
        let b = bytes(
            "        ORG 0000H\n\
             LED     BIT P1.0\n\
             START:  CPL LED          ; toggle\n\
                     MOV R7, #250\n\
             WAIT:   DJNZ R7, WAIT\n\
                     SJMP START\n\
                     END\n",
        );
        assert_eq!(b, vec![0xB2, 0x90, 0x7F, 250, 0xDF, 0xFE, 0x80, 0xF8]);
    }

    #[test]
    fn encodes_many_forms() {
        let b = bytes(
            "ORG 0\nLJMP MAIN\nORG 0BH\nRETI\nORG 30H\nMAIN: MOV TMOD,#01H\nMOV 30H,31H\nMOV A,@R1\nMOV DPTR,#TABLE\nMOVC A,@A+DPTR\nSETB TR0\nJNB TF0,$\nCJNE A,#'A',MAIN\nMOV C,ACC.7\nORL C,/P3.2\nLCALL SUB\nSUB: RET\nTABLE: DB 'Hi',0,0FFH\nDW 1234H\nEND\n",
        );
        assert_eq!(
            b,
            vec![
                0x02, 0x00, 0x30, 0x32, 0x75, 0x89, 0x01, 0x85, 0x31, 0x30, 0xE7, 0x90, 0x00, 0x4B,
                0x93, 0xD2, 0x8C, 0x30, 0x8D, 0xFD, 0xB4, 0x41, 0xED, 0xA2, 0xE7, 0xA0, 0xB2, 0x12,
                0x00, 0x4A, 0x22, b'H', b'i', 0, 0xFF, 0x12, 0x34
            ]
        );
    }

    #[test]
    fn reports_mistakes_with_lines() {
        let e = assemble("MOV A,#5\nMOVE A,#6\nSJMP NOWHERE\nEND\n")
            .err()
            .unwrap();
        assert_eq!(e[0].line, 2);
        assert!(e[0].message.contains("MOVE"));
        assert_eq!(e[1].line, 3);
        assert!(e[1].message.contains("NOWHERE"));
    }

    #[test]
    fn makes_intel_hex() {
        let a = assemble("ORG 0\nNOP\nEND\n").unwrap();
        assert_eq!(a.hex(), ":0100000000FF\n:00000001FF\n");
    }
}
