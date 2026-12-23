//! Builds 8051 programs: C written in the Keil C51 style (or for SDCC) with the
//! bundled SDCC compiler, and assembly (A51 style) with the built-in assembler.
//!
//! Keil C51 and SDCC differ in a few words (`sbit`, `sfr`, `bit`, `code`,
//! `interrupt` ...). Keil-style code is turned into SDCC code first, line for
//! line, so that the line numbers of mistakes stay the same.

use crate::asm51;
use crate::avr::{io_err, run_env, Build, BuildError};
use crate::diag::{Diagnostic, Severity};
use std::collections::HashMap;
use std::ffi::OsString;
use std::fs;
use std::path::Path;
use std::sync::atomic::AtomicBool;

/// The language of an 8051 program.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lang51 {
    /// C, Keil C51 style or SDCC style.
    C,
    /// Assembly, Keil A51 style.
    Asm,
}

/// An 8051 chip: flash and internal RAM in bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Chip51 {
    pub name: &'static str,
    pub flash: u32,
    pub ram: u32,
}

impl Chip51 {
    pub fn for_kind(kind: &str) -> Option<Chip51> {
        Some(match kind {
            "at89c51" => Chip51 {
                name: "AT89C51",
                flash: 4096,
                ram: 128,
            },
            "at89s51" => Chip51 {
                name: "AT89S51",
                flash: 4096,
                ram: 128,
            },
            "at89c52" => Chip51 {
                name: "AT89C52",
                flash: 8192,
                ram: 256,
            },
            "at89s52" => Chip51 {
                name: "AT89S52",
                flash: 8192,
                ram: 256,
            },
            _ => return None,
        })
    }
}

pub struct Options51<'a> {
    /// The unpacked SDCC bundle (not needed for assembly).
    pub bundle: &'a Path,
    /// A folder for the build files.
    pub work: &'a Path,
    pub chip: Chip51,
    pub lang: Lang51,
    pub code: &'a str,
    pub cancel: &'a AtomicBool,
}

/// Builds an 8051 program into Intel HEX.
pub fn build(o: &Options51) -> Result<Build, BuildError> {
    match o.lang {
        Lang51::Asm => {
            let a = asm51::assemble(o.code).map_err(BuildError::Code)?;
            let flash = a.size();
            if flash > o.chip.flash {
                return Err(BuildError::Code(vec![Diagnostic {
                    severity: Severity::Error,
                    line: 0,
                    column: 0,
                    message: format!(
                        "The program needs {flash} bytes of flash, but the {} has {}.",
                        o.chip.name, o.chip.flash
                    ),
                }]));
            }
            Ok(Build {
                hex: a.hex(),
                image: None,
                flash,
                ram: 0,
                warnings: a.warnings,
            })
        }
        Lang51::C => build_c(o),
    }
}

fn build_c(o: &Options51) -> Result<Build, BuildError> {
    let exe = o
        .bundle
        .join("bin")
        .join(if cfg!(windows) { "sdcc.exe" } else { "sdcc" });
    if !exe.is_file() {
        return Err(BuildError::Tool(format!(
            "The compiler is missing: {}",
            exe.display()
        )));
    }
    let _ = fs::remove_dir_all(o.work);
    fs::create_dir_all(o.work).map_err(io_err)?;
    // keil.lib sends printf to the serial port as Keil's library does; a program
    // with its own putchar uses that one instead.
    let mut src = keil_to_sdcc(o.code);
    if !src.ends_with('\n') {
        src.push('\n');
    }
    fs::write(o.work.join("main.c"), &src).map_err(io_err)?;
    let b = o.bundle;
    let p = |s: &str, d: &Path| -> OsString {
        let mut x = OsString::from(s);
        x.push(d.as_os_str());
        x
    };
    // Delay loops must take about as long as with Keil C51: keep calls to
    // functions without side effects (--nopurity), count loops up as written
    // (--noloopreverse) and keep int loop counters 16-bit (--nogenconstprop).
    let mut args: Vec<OsString> = [
        "-mmcs51",
        "--std-sdcc11",
        "--nostdinc",
        "--nostdlib",
        "--nopurity",
        "--noloopreverse",
        "--nogenconstprop",
    ]
    .map(OsString::from)
    .to_vec();
    args.push(p("-I", &b.join("keil")));
    args.push(p("-I", &b.join("include").join("mcs51")));
    args.push(p("-I", &b.join("include")));
    args.push(p("-L", &b.join("lib").join("small")));
    for l in [
        "-lmcs51",
        "-llibsdcc",
        "-llibint",
        "-lliblong",
        "-lliblonglong",
        "-llibfloat",
        "-lkeil",
    ] {
        args.push(l.into());
    }
    for (k, v) in [("--code-size", o.chip.flash), ("--iram-size", o.chip.ram)] {
        args.push(k.into());
        args.push(v.to_string().into());
    }
    args.push("main.c".into());
    // The preprocessor looks for its helper (cc1) where SDCC's installer puts
    // it; COMPILER_PATH and PATH make it look in the bundle's bin folder too.
    let bin = b.join("bin");
    let mut compiler_path = bin.clone().into_os_string();
    compiler_path.push(std::path::MAIN_SEPARATOR_STR);
    let mut path = bin.into_os_string();
    if let Some(old) = std::env::var_os("PATH") {
        path.push(if cfg!(windows) { ";" } else { ":" });
        path.push(old);
    }
    let env = [("COMPILER_PATH", compiler_path), ("PATH", path)];
    let (ok, out) = run_env(&exe, &args, o.work, &env, o.cancel)?;
    let mut d = parse(&out);
    if !ok || d.iter().any(|d| d.severity == Severity::Error) {
        if !d.iter().any(|d| d.severity == Severity::Error) {
            d.push(Diagnostic {
                severity: Severity::Error,
                line: 0,
                column: 0,
                message: first_line(&out),
            });
        }
        return Err(BuildError::Code(d));
    }
    let hex = fs::read_to_string(o.work.join("main.ihx"))
        .map_err(|e| BuildError::Tool(format!("The compiler made no program: {e}")))?;
    let flash = hex_size(&hex);
    if flash > o.chip.flash {
        return Err(BuildError::Code(vec![Diagnostic {
            severity: Severity::Error,
            line: 0,
            column: 0,
            message: format!(
                "The program needs {flash} bytes of flash, but the {} has {}.",
                o.chip.name, o.chip.flash
            ),
        }]));
    }
    let ram = fs::read_to_string(o.work.join("main.mem"))
        .ok()
        .and_then(|m| stack_start(&m))
        .unwrap_or(0);
    Ok(Build {
        hex,
        image: None,
        flash,
        ram,
        warnings: d,
    })
}

fn first_line(out: &str) -> String {
    out.lines()
        .map(str::trim)
        .find(|l| !l.is_empty())
        .unwrap_or("The compiler stopped.")
        .to_string()
}

/// Bytes of program in Intel HEX.
pub fn hex_size(hex: &str) -> u32 {
    let mut n = 0;
    for l in hex.lines() {
        let l = l.trim();
        if l.len() >= 9 && l.starts_with(':') && &l[7..9] == "00" {
            n += u32::from_str_radix(&l[1..3], 16).unwrap_or(0);
        }
    }
    n
}

/// Internal RAM below the stack, from SDCC's .mem file.
fn stack_start(mem: &str) -> Option<u32> {
    let l = mem.lines().find(|l| l.starts_with("Stack starts at:"))?;
    let h = l.split("0x").nth(1)?;
    u32::from_str_radix(&h[..2.min(h.len())], 16).ok()
}

/// Reads SDCC's and the linker's messages.
pub fn parse(out: &str) -> Vec<Diagnostic> {
    let mut v = Vec::new();
    for l in out.lines() {
        let l = l.trim();
        if let Some(rest) = l.strip_prefix("main.c:") {
            let (num, msg) = rest.split_once(':').unwrap_or((rest, ""));
            let line: u32 = num.trim().parse().unwrap_or(0);
            let mut msg = msg.trim();
            // The preprocessor writes "line:column: error: text".
            let mut column = 1;
            if let Some((c, m)) = msg.split_once(':') {
                if let Ok(c) = c.trim().parse::<u32>() {
                    column = c;
                    msg = m.trim();
                }
            }
            let msg = msg.strip_prefix("fatal ").unwrap_or(msg);
            if let Some(s) = msg.strip_prefix("syntax error:") {
                // "token -> 'P1' ; column 4"
                let tok = s.split('\'').nth(1).unwrap_or("");
                let col = s
                    .rsplit("column")
                    .next()
                    .and_then(|c| c.trim().parse().ok())
                    .unwrap_or(1);
                v.push(Diagnostic {
                    severity: Severity::Error,
                    line,
                    column: col,
                    message: format!(
                        "Syntax error at '{tok}'. Check this line and the line before it (a ; or a bracket may be missing)."
                    ),
                });
            } else if let Some(m) = msg.strip_prefix("error") {
                v.push(Diagnostic {
                    severity: Severity::Error,
                    line,
                    column,
                    message: strip_number(m),
                });
            } else if let Some(m) = msg.strip_prefix("warning") {
                let m = strip_number(m);
                // Warnings about SDCC's own choices are not the student's concern.
                if m.contains("unreachable code")
                    || m.contains("conditional flow changed")
                    || m.contains("should be const")
                {
                    continue;
                }
                v.push(Diagnostic {
                    severity: Severity::Warning,
                    line,
                    column,
                    message: m,
                });
            }
        } else if let Some(rest) = l.strip_prefix("?ASlink-Warning-Undefined Global ") {
            let name = rest.split_whitespace().next().unwrap_or("");
            let name = name.strip_prefix('_').unwrap_or(name);
            v.push(Diagnostic {
                severity: Severity::Error,
                line: 0,
                column: 0,
                message: format!(
                    "'{name}' is used, but there is no function or variable with that name."
                ),
            });
        } else if l.starts_with("?ASlink-Error") || l.starts_with("?ASlink-Warning-") {
            v.push(Diagnostic {
                severity: Severity::Error,
                line: 0,
                column: 0,
                message: l.trim_start_matches('?').to_string(),
            });
        } else if l.contains("Insufficient space in data memory") || l.contains("Insufficient") {
            v.push(Diagnostic {
                severity: Severity::Error,
                line: 0,
                column: 0,
                message: "The variables do not fit in the chip's RAM. Use fewer or smaller variables, or put tables in flash with 'code'.".into(),
            });
        }
    }
    v
}

/// "112: function 'x' implicit declaration" -> "function 'x' implicit declaration"
fn strip_number(m: &str) -> String {
    let m = m.trim_start();
    let m = m.trim_start_matches(|c: char| c.is_ascii_digit());
    m.trim_start_matches(':').trim().to_string()
}

/// The 8051 special function registers, for `sbit X = P1^0;`.
fn sfr_address(name: &str) -> Option<u32> {
    Some(match name {
        "P0" => 0x80,
        "SP" => 0x81,
        "DPL" => 0x82,
        "DPH" => 0x83,
        "PCON" => 0x87,
        "TCON" => 0x88,
        "TMOD" => 0x89,
        "TL0" => 0x8A,
        "TL1" => 0x8B,
        "TH0" => 0x8C,
        "TH1" => 0x8D,
        "AUXR" => 0x8E,
        "P1" => 0x90,
        "SCON" => 0x98,
        "SBUF" => 0x99,
        "P2" => 0xA0,
        "IE" => 0xA8,
        "P3" => 0xB0,
        "IP" => 0xB8,
        "T2CON" => 0xC8,
        "T2MOD" => 0xC9,
        "RCAP2L" => 0xCA,
        "RCAP2H" => 0xCB,
        "TL2" => 0xCC,
        "TH2" => 0xCD,
        "PSW" => 0xD0,
        "ACC" => 0xE0,
        "B" => 0xF0,
        _ => return None,
    })
}

#[derive(Debug, Clone, PartialEq)]
enum Tok {
    Ident(String),
    Num(String),
    Punct(char),
    /// Spaces, comments, strings and anything else kept as it is.
    Other(String),
}

fn tokens(src: &str) -> Vec<Tok> {
    let c: Vec<char> = src.chars().collect();
    let mut v = Vec::new();
    let mut i = 0;
    let mut line_start = true;
    while i < c.len() {
        let ch = c[i];
        let start = i;
        if ch == '#' && line_start {
            // A preprocessor line (with continuations): Keil pragmas are removed.
            while i < c.len() && c[i] != '\n' {
                if c[i] == '\\' && i + 1 < c.len() && c[i + 1] == '\n' {
                    i += 1;
                }
                i += 1;
            }
            let s: String = c[start..i].iter().collect();
            let t = s.trim_start_matches('#').trim_start();
            if let Some(p) = t.strip_prefix("pragma") {
                let word = p.trim_start();
                if word.chars().next().is_some_and(|c| c.is_ascii_uppercase()) {
                    v.push(Tok::Other(String::new()));
                    continue;
                }
            }
            v.push(Tok::Other(s));
            continue;
        }
        if ch == '/' && c.get(i + 1) == Some(&'/') {
            while i < c.len() && c[i] != '\n' {
                i += 1;
            }
        } else if ch == '/' && c.get(i + 1) == Some(&'*') {
            i += 2;
            while i + 1 < c.len() && !(c[i] == '*' && c[i + 1] == '/') {
                i += 1;
            }
            i = (i + 2).min(c.len());
        } else if ch == '"' || ch == '\'' {
            i += 1;
            while i < c.len() && c[i] != ch && c[i] != '\n' {
                if c[i] == '\\' {
                    i += 1;
                }
                i += 1;
            }
            i = (i + 1).min(c.len());
        } else if ch.is_ascii_alphabetic() || ch == '_' {
            while i < c.len() && (c[i].is_ascii_alphanumeric() || c[i] == '_') {
                i += 1;
            }
            v.push(Tok::Ident(c[start..i].iter().collect()));
            line_start = false;
            continue;
        } else if ch.is_ascii_digit() {
            while i < c.len() && (c[i].is_ascii_alphanumeric() || c[i] == '.') {
                i += 1;
            }
            v.push(Tok::Num(c[start..i].iter().collect()));
            line_start = false;
            continue;
        } else if ch.is_whitespace() {
            while i < c.len() && c[i].is_whitespace() {
                if c[i] == '\n' {
                    line_start = true;
                }
                i += 1;
            }
            v.push(Tok::Other(c[start..i].iter().collect()));
            continue;
        } else {
            v.push(Tok::Punct(ch));
            line_start = false;
            i += 1;
            continue;
        }
        v.push(Tok::Other(c[start..i].iter().collect()));
        line_start = false;
    }
    v
}

fn text(t: &Tok) -> String {
    match t {
        Tok::Ident(s) | Tok::Num(s) | Tok::Other(s) => s.clone(),
        Tok::Punct(c) => c.to_string(),
    }
}

fn parse_num(s: &str) -> Option<u32> {
    let s = s.trim();
    if let Some(h) = s.strip_prefix("0x").or_else(|| s.strip_prefix("0X")) {
        return u32::from_str_radix(h.trim_end_matches(['u', 'U']), 16).ok();
    }
    if let Some(h) = s.strip_suffix(['h', 'H']) {
        return u32::from_str_radix(h, 16).ok();
    }
    s.trim_end_matches(['u', 'U']).parse().ok()
}

/// Turns Keil C51 code into SDCC code with the same lines. SDCC-style code
/// passes through unchanged.
pub fn keil_to_sdcc(src: &str) -> String {
    let t = tokens(src);
    let mut sfrs: HashMap<String, u32> = HashMap::new();
    let mut out = String::with_capacity(src.len() + 256);
    // Index of the next token that is not space or comment.
    let next = |from: usize| -> Option<usize> {
        (from..t.len()).find(|&j| match &t[j] {
            Tok::Other(s) => !s.trim().is_empty() && !s.starts_with("/") && !s.starts_with('#'),
            _ => true,
        })
    };
    let mut prev_sig: Option<Tok> = None;
    let mut i = 0;
    while i < t.len() {
        let tok = &t[i];
        if let Tok::Ident(w) = tok {
            let at_statement = matches!(
                prev_sig,
                None | Some(Tok::Punct(';')) | Some(Tok::Punct('}')) | Some(Tok::Punct('{'))
            );
            // sfr NAME = ADDR;   sfr16 NAME = ADDR;   sbit NAME = BASE ^ BIT;
            if at_statement && matches!(w.as_str(), "sfr" | "sfr16" | "sbit") {
                if let Some(end) = (i..t.len()).find(|&j| t[j] == Tok::Punct(';')) {
                    let body: Vec<&Tok> = t[i + 1..end]
                        .iter()
                        .filter(|x| !matches!(x, Tok::Other(_)))
                        .collect();
                    let newlines: usize = t[i..end]
                        .iter()
                        .map(|x| text(x).matches('\n').count())
                        .sum();
                    if let (Some(Tok::Ident(name)), Some(Tok::Punct('='))) =
                        (body.first(), body.get(1))
                    {
                        let rest: Vec<&Tok> = body[2..].to_vec();
                        let addr = match rest.as_slice() {
                            [Tok::Num(n)] => parse_num(n),
                            [Tok::Ident(b)] if w == "sbit" => {
                                sfrs.get(b).copied().or_else(|| sfr_address(b))
                            }
                            [base, Tok::Punct('^'), Tok::Num(bit)] if w == "sbit" => {
                                let base = match base {
                                    Tok::Num(n) => parse_num(n),
                                    Tok::Ident(b) => {
                                        sfrs.get(b).copied().or_else(|| sfr_address(b))
                                    }
                                    _ => None,
                                };
                                match (base, parse_num(bit)) {
                                    (Some(b), Some(n)) if n < 8 => Some(b + n),
                                    _ => None,
                                }
                            }
                            _ => None,
                        };
                        if let Some(a) = addr {
                            if w != "sbit" {
                                sfrs.insert(name.clone(), a);
                            }
                            let kw = match w.as_str() {
                                "sfr" => "__sfr",
                                "sfr16" => "__sfr16",
                                _ => "__sbit",
                            };
                            out.push_str(&format!("{kw} __at(0x{a:02X}) {name};"));
                            out.push_str(&"\n".repeat(newlines));
                            prev_sig = Some(Tok::Punct(';'));
                            i = end + 1;
                            continue;
                        }
                    }
                }
            }
            let nxt = next(i + 1).map(|j| &t[j]);
            let replaced: Option<String> = match w.as_str() {
                "interrupt" | "using" => match nxt {
                    Some(Tok::Num(n)) => {
                        let j = next(i + 1).unwrap_or(i);
                        let kw = if w == "interrupt" {
                            "__interrupt"
                        } else {
                            "__using"
                        };
                        out.push_str(&format!("{kw}({n})"));
                        prev_sig = Some(Tok::Punct(')'));
                        i = j + 1;
                        continue;
                    }
                    _ => None,
                },
                "bit" | "code" | "data" | "idata" | "xdata" | "pdata" | "bdata" => {
                    // A memory word is followed by a type, a name or '*'.
                    let qualifier = matches!(nxt, Some(Tok::Ident(_)) | Some(Tok::Punct('*')));
                    if qualifier {
                        Some(match w.as_str() {
                            "bdata" => "__data".to_string(),
                            other => format!("__{other}"),
                        })
                    } else {
                        None
                    }
                }
                "reentrant" => Some("__reentrant".into()),
                _ => None,
            };
            out.push_str(replaced.as_deref().unwrap_or(w));
            prev_sig = Some(tok.clone());
            i += 1;
            continue;
        }
        out.push_str(&text(tok));
        match tok {
            Tok::Other(s) if s.trim().is_empty() || s.starts_with('/') || s.starts_with('#') => {}
            _ => prev_sig = Some(tok.clone()),
        }
        i += 1;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keil_words_become_sdcc_words() {
        let k = "#include <reg51.h>\n#pragma SMALL\nsbit LED = P1^0;\nsbit SW = 0xB2;\nsfr MYP = 0x90;\nsbit B7 = MYP ^ 7;\nbit flag;\nunsigned char code table[] = {1, 2};\nunsigned char data;\nvoid t0(void) interrupt 1 using 2 { data = 1; }\n// sbit X = P1^1; in a comment\nchar *s = \"code bit\";\n";
        let s = keil_to_sdcc(k);
        assert_eq!(s.lines().count(), k.lines().count());
        assert!(s.contains("__sbit __at(0x90) LED;"));
        assert!(s.contains("__sbit __at(0xB2) SW;"));
        assert!(s.contains("__sfr __at(0x90) MYP;"));
        assert!(s.contains("__sbit __at(0x97) B7;"));
        assert!(s.contains("__bit flag;"));
        assert!(s.contains("unsigned char __code table[]"));
        assert!(s.contains("unsigned char data;"));
        assert!(s.contains("__interrupt(1) __using(2) { data = 1; }"));
        assert!(s.contains("// sbit X = P1^1; in a comment"));
        assert!(s.contains("\"code bit\""));
        assert!(!s.contains("SMALL"));
    }

    #[test]
    fn reads_messages() {
        let d = parse("main.c:4: syntax error: token -> 'P1' ; column 4\nmain.c:5: warning 112: function 'f' implicit declaration\n?ASlink-Warning-Undefined Global _f referenced by module main\nmain.c:1:10: fatal error: reg5.h: No such file or directory\n");
        assert_eq!(d.len(), 4);
        assert_eq!((d[3].line, d[3].column), (1, 10));
        assert!(d[3].message.starts_with("reg5.h"));
        assert_eq!((d[0].line, d[0].column), (4, 4));
        assert_eq!(d[1].severity, Severity::Warning);
        assert!(d[2].message.contains("'f'"));
    }
}
