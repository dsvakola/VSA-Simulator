//! Makes the program file an ESP32 or ESP8266 starts from, out of the linked ELF
//! file, as `esptool elf2image` (ESP32) and the ESP8266 core's `elf2bin.py` do.

use sha2::{Digest, Sha256};

const MAGIC: u8 = 0xE9;
const CHECKSUM_SEED: u8 = 0xEF;
const SEG_HEADER: usize = 8;
const IROM_ALIGN: usize = 0x1_0000;

/// A loadable section of the ELF file.
#[derive(Debug, Clone)]
struct Section {
    name: String,
    addr: u32,
    data: Vec<u8>,
}

struct Elf<'a> {
    bytes: &'a [u8],
    entry: u32,
    sections: Vec<Section>,
}

fn u16_at(b: &[u8], o: usize) -> Result<u16, String> {
    b.get(o..o + 2)
        .map(|s| u16::from_le_bytes([s[0], s[1]]))
        .ok_or_else(|| "The program file is damaged (ELF).".to_string())
}

fn u32_at(b: &[u8], o: usize) -> Result<u32, String> {
    b.get(o..o + 4)
        .map(|s| u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
        .ok_or_else(|| "The program file is damaged (ELF).".to_string())
}

impl<'a> Elf<'a> {
    fn parse(bytes: &'a [u8]) -> Result<Elf<'a>, String> {
        if bytes.get(..4) != Some(b"\x7fELF") || bytes.get(4) != Some(&1) {
            return Err("The linker did not make a 32-bit ELF file.".into());
        }
        let entry = u32_at(bytes, 0x18)?;
        let shoff = u32_at(bytes, 0x20)? as usize;
        let shentsize = u16_at(bytes, 0x2e)? as usize;
        let shnum = u16_at(bytes, 0x30)? as usize;
        let shstrndx = u16_at(bytes, 0x32)? as usize;
        let header = |i: usize| shoff + i * shentsize;
        let str_off = u32_at(bytes, header(shstrndx) + 0x10)? as usize;
        let str_size = u32_at(bytes, header(shstrndx) + 0x14)? as usize;
        let strings = bytes
            .get(str_off..str_off + str_size)
            .ok_or("The program file is damaged (ELF names).")?;
        let name_at = |o: usize| -> String {
            let s = strings.get(o..).unwrap_or(&[]);
            let end = s.iter().position(|&c| c == 0).unwrap_or(s.len());
            String::from_utf8_lossy(&s[..end]).into_owned()
        };
        let mut sections = Vec::new();
        for i in 0..shnum {
            let h = header(i);
            let name = u32_at(bytes, h)? as usize;
            let kind = u32_at(bytes, h + 4)?;
            let addr = u32_at(bytes, h + 0x0c)?;
            let off = u32_at(bytes, h + 0x10)? as usize;
            let size = u32_at(bytes, h + 0x14)? as usize;
            if addr == 0 || size == 0 {
                continue;
            }
            // PROGBITS, INIT_ARRAY, FINI_ARRAY, PREINIT_ARRAY
            if matches!(kind, 0x01 | 0x0e | 0x0f | 0x10) {
                let mut data = bytes
                    .get(off..off + size)
                    .ok_or("The program file is damaged (ELF section).")?
                    .to_vec();
                // Every real segment is padded to a 4-byte length.
                while data.len() % 4 != 0 {
                    data.push(0);
                }
                sections.push(Section {
                    name: name_at(name),
                    addr,
                    data,
                });
            }
        }
        Ok(Elf {
            bytes,
            entry,
            sections,
        })
    }

    /// The data of one section, as `objcopy -O binary --only-section` gives it.
    fn section(&self, name: &str) -> Option<&Section> {
        self.sections.iter().find(|s| s.name == name)
    }
}

/// The ESP32's memory regions, as esptool names them (for merging sections).
const ESP32_MEMORY: &[(u32, u32, &str)] = &[
    (0x0000_0000, 0x0001_0000, "PADDING"),
    (0x3F40_0000, 0x3F80_0000, "DROM"),
    (0x3F80_0000, 0x3FC0_0000, "EXTRAM_DATA"),
    (0x3FF8_0000, 0x3FF8_2000, "RTC_DRAM"),
    (0x3FF9_0000, 0x4000_0000, "BYTE_ACCESSIBLE"),
    (0x3FFA_E000, 0x4000_0000, "DRAM"),
    (0x3FFE_0000, 0x3FFF_FFFC, "DIRAM_DRAM"),
    (0x4000_0000, 0x4007_0000, "IROM"),
    (0x4007_0000, 0x4007_8000, "CACHE_PRO"),
    (0x4007_8000, 0x4008_0000, "CACHE_APP"),
    (0x4008_0000, 0x400A_0000, "IRAM"),
    (0x400A_0000, 0x400B_FFFC, "DIRAM_IRAM"),
    (0x400C_0000, 0x400C_2000, "RTC_IRAM"),
    (0x400D_0000, 0x4040_0000, "IROM"),
    (0x5000_0000, 0x5000_2000, "RTC_DATA"),
];

fn memory_types(addr: u32) -> Vec<&'static str> {
    ESP32_MEMORY
        .iter()
        .filter(|(a, b, _)| *a <= addr && addr < *b)
        .map(|(_, _, n)| *n)
        .collect()
}

fn esp32_flash_addr(addr: u32) -> bool {
    (0x400D_0000..0x4040_0000).contains(&addr) || (0x3F40_0000..0x3F80_0000).contains(&addr)
}

/// Merges sections that follow each other in the same kind of memory.
fn merge_adjacent(sections: Vec<Section>) -> Vec<Section> {
    let mut sections = sections;
    if sections.len() < 2 {
        return sections;
    }
    let mut out: Vec<Section> = Vec::new();
    for i in (1..sections.len()).rev() {
        let next = sections[i].clone();
        let elem = &mut sections[i - 1];
        if memory_types(elem.addr) == memory_types(next.addr)
            && next.addr as usize == elem.addr as usize + elem.data.len()
        {
            elem.data.extend_from_slice(&next.data);
        } else {
            out.insert(0, next);
        }
    }
    out.insert(0, sections[0].clone());
    out
}

fn checksum(data: &[u8], mut state: u8) -> u8 {
    for b in data {
        state ^= b;
    }
    state
}

/// Flash settings of the image header.
pub struct Flash {
    /// 0 qio, 1 qout, 2 dio, 3 dout.
    pub mode: u8,
    /// Size and frequency, in the header's encoding.
    pub size_freq: u8,
}

/// The ESP32 settings of the Arduino "ESP32 Dev Module": DIO, 40 MHz, 4 MB.
pub const ESP32_DEV: Flash = Flash {
    mode: 2,
    size_freq: 0x20,
};

/// The ESP8266 settings of the Arduino "NodeMCU 1.0 (ESP-12E Module)": DIO, 40 MHz, 4 MB.
pub const ESP8266_NODEMCU: Flash = Flash {
    mode: 2,
    size_freq: 0x40,
};

/// An ESP32 application image (what `esptool --chip esp32 elf2image
/// --elf-sha256-offset 0xb0` makes).
pub fn esp32_image(elf_bytes: &[u8], flash: &Flash) -> Result<Vec<u8>, String> {
    let elf = Elf::parse(elf_bytes)?;
    let sha = Sha256::digest(elf.bytes);
    let sha_offset = 0xB0usize;
    let segments = merge_adjacent(elf.sections.clone());

    let mut f: Vec<u8> = Vec::new();
    f.extend_from_slice(&[MAGIC, 0, flash.mode, flash.size_freq]);
    f.extend_from_slice(&elf.entry.to_le_bytes());
    // Extended header: WP pin disabled, drive strengths 0, chip 0 (ESP32),
    // min_rev 0, min_rev_full 0, max_rev_full 65535, 4 reserved, append digest.
    f.extend_from_slice(&[0xEE, 0, 0, 0]);
    f.extend_from_slice(&0u16.to_le_bytes());
    f.push(0);
    f.extend_from_slice(&0u16.to_le_bytes());
    f.extend_from_slice(&0xFFFFu16.to_le_bytes());
    f.extend_from_slice(&[0, 0, 0, 0, 1]);

    let mut sorted = segments.clone();
    sorted.sort_by_key(|s| s.addr);
    let mut flash_segs: Vec<Section> = sorted
        .iter()
        .filter(|s| esp32_flash_addr(s.addr))
        .cloned()
        .collect();
    let mut ram_segs: Vec<Section> = sorted
        .iter()
        .filter(|s| !esp32_flash_addr(s.addr))
        .cloned()
        .collect();
    if let Some(i) = flash_segs.iter().position(|s| s.name == ".flash.appdesc") {
        let s = flash_segs.remove(i);
        flash_segs.insert(0, s);
    }
    for w in flash_segs.windows(2) {
        if w[0].addr as usize / IROM_ALIGN == w[1].addr as usize / IROM_ALIGN {
            return Err(format!(
                "Two flash sections share one 64 KB page ({:#x} and {:#x}).",
                w[0].addr, w[1].addr
            ));
        }
    }

    let mut sum = CHECKSUM_SEED;
    let mut count = 0u8;
    let save = |f: &mut Vec<u8>, addr: u32, data: &[u8], sum: &mut u8| -> Result<(), String> {
        let mut data = data.to_vec();
        let pos = f.len();
        if sha_offset >= pos && sha_offset < pos + data.len() {
            let at = sha_offset - pos;
            if at < SEG_HEADER || at + 32 > data.len() {
                return Err("The program's description block is misplaced.".into());
            }
            let at = at - SEG_HEADER;
            if data[at..at + 32].iter().any(|&b| b != 0) {
                return Err("The program's description block is not empty.".into());
            }
            data[at..at + 32].copy_from_slice(&sha);
        }
        if !data.len().is_multiple_of(4) {
            return Err("A program section has a length that is not a multiple of 4.".into());
        }
        f.extend_from_slice(&addr.to_le_bytes());
        f.extend_from_slice(&(data.len() as u32).to_le_bytes());
        f.extend_from_slice(&data);
        *sum = checksum(&data, *sum);
        Ok(())
    };

    let pad_needed = |pos: usize, addr: u32| -> usize {
        let align_past = (addr as usize % IROM_ALIGN) as isize - SEG_HEADER as isize;
        let pad = (IROM_ALIGN - pos % IROM_ALIGN) as isize + align_past;
        if pad == 0 || pad == IROM_ALIGN as isize {
            return 0;
        }
        let mut pad = pad - SEG_HEADER as isize;
        if pad < 0 {
            pad += IROM_ALIGN as isize;
        }
        pad as usize
    };

    while !flash_segs.is_empty() {
        let pad = pad_needed(f.len(), flash_segs[0].addr);
        if pad > 0 {
            if !ram_segs.is_empty() && pad > SEG_HEADER {
                let r = &mut ram_segs[0];
                let n = pad.min(r.data.len());
                let part: Vec<u8> = r.data.drain(..n).collect();
                let addr = r.addr;
                r.addr += n as u32;
                if r.data.is_empty() {
                    ram_segs.remove(0);
                }
                save(&mut f, addr, &part, &mut sum)?;
            } else {
                save(&mut f, 0, &vec![0u8; pad], &mut sum)?;
            }
            count += 1;
        } else {
            let mut s = flash_segs.remove(0);
            // The bootloader does not map the last page if a segment ends less
            // than 0x24 bytes into it.
            let end = f.len() + s.data.len() + SEG_HEADER;
            let rem = end % IROM_ALIGN;
            if rem < 0x24 {
                s.data.extend(std::iter::repeat_n(0u8, 0x24 - rem));
            }
            save(&mut f, s.addr, &s.data, &mut sum)?;
            count += 1;
        }
    }
    for r in ram_segs {
        save(&mut f, r.addr, &r.data, &mut sum)?;
        count += 1;
    }
    // Checksum in the last byte of a 16-byte block.
    while f.len() % 16 != 15 {
        f.push(0);
    }
    f.push(sum);
    f[1] = count;
    let digest = Sha256::digest(&f);
    f.extend_from_slice(&digest);
    Ok(f)
}

/// An ESP8266 program as the Arduino core's `elf2bin.py` makes it: the eboot
/// boot loader padded to 4 KB, then the sketch's RAM sections, then its flash
/// (irom0) section, with the CRC the boot loader checks.
pub fn esp8266_image(eboot: &[u8], app: &[u8], flash: &Flash) -> Result<Vec<u8>, String> {
    let boot = Elf::parse(eboot)?;
    let sketch = Elf::parse(app)?;
    let mut out = Vec::new();
    write_v1(&mut out, &boot, &[".text"], flash, 0x1000)?;
    write_v1(
        &mut out,
        &sketch,
        &[".irom0.text", ".text", ".text1", ".data", ".rodata"],
        flash,
        0,
    )?;
    // CRC over the whole file, stored after the boot loader's header block.
    let size_at = 4096 + 16;
    let crc_at = 4096 + 20;
    if out.len() < crc_at + 4 {
        return Err("The ESP8266 program is too small.".into());
    }
    out[size_at..size_at + 4].copy_from_slice(&[0; 4]);
    out[crc_at..crc_at + 4].copy_from_slice(&[0; 4]);
    let crc = crc8266(&out);
    let len = out.len() as u32;
    out[size_at..size_at + 4].copy_from_slice(&len.to_le_bytes());
    out[crc_at..crc_at + 4].copy_from_slice(&crc.to_le_bytes());
    Ok(out)
}

/// One version-1 image block, padded with 0xAA up to `to_addr` (0: no padding).
fn write_v1(
    out: &mut Vec<u8>,
    elf: &Elf,
    names: &[&str],
    flash: &Flash,
    to_addr: usize,
) -> Result<(), String> {
    let start = out.len();
    out.extend_from_slice(&[MAGIC, names.len() as u8, flash.mode, flash.size_freq]);
    out.extend_from_slice(&elf.entry.to_le_bytes());
    let mut sum = CHECKSUM_SEED;
    for name in names {
        let s = elf
            .section(name)
            .ok_or_else(|| format!("The section {name} is missing from the program."))?;
        // elf2bin.py takes the raw size from objdump, without the 4-byte padding.
        let data = raw_section(elf, name).unwrap_or_else(|| s.data.clone());
        out.extend_from_slice(&s.addr.to_le_bytes());
        out.extend_from_slice(&(data.len() as u32).to_le_bytes());
        out.extend_from_slice(&data);
        sum = checksum(&data, sum);
    }
    let mut total = out.len() - start + 1;
    while !total.is_multiple_of(16) {
        total += 1;
        out.push(0);
    }
    out.push(sum);
    if to_addr != 0 {
        if total + 8 > to_addr {
            return Err("The ESP8266 boot loader is too big.".into());
        }
        out.resize(start + to_addr, 0xAA);
    }
    Ok(())
}

/// A section's bytes without padding.
fn raw_section(elf: &Elf, name: &str) -> Option<Vec<u8>> {
    let b = elf.bytes;
    let shoff = u32_at(b, 0x20).ok()? as usize;
    let shentsize = u16_at(b, 0x2e).ok()? as usize;
    let shnum = u16_at(b, 0x30).ok()? as usize;
    let shstrndx = u16_at(b, 0x32).ok()? as usize;
    let str_off = u32_at(b, shoff + shstrndx * shentsize + 0x10).ok()? as usize;
    for i in 0..shnum {
        let h = shoff + i * shentsize;
        let n = str_off + u32_at(b, h).ok()? as usize;
        let end = b[n..].iter().position(|&c| c == 0)? + n;
        if &b[n..end] == name.as_bytes() {
            let off = u32_at(b, h + 0x10).ok()? as usize;
            let size = u32_at(b, h + 0x14).ok()? as usize;
            return b.get(off..off + size).map(|s| s.to_vec());
        }
    }
    None
}

/// The CRC eboot checks (CRC-32, polynomial 0x04C11DB7, MSB first, no final xor).
fn crc8266(data: &[u8]) -> u32 {
    let mut crc: u32 = 0xFFFF_FFFF;
    for &byte in data {
        for i in (0..8).rev() {
            let mut bit = crc & 0x8000_0000 != 0;
            if byte & (1 << i) != 0 {
                bit = !bit;
            }
            crc <<= 1;
            if bit {
                crc ^= 0x04C1_1DB7;
            }
        }
    }
    crc
}

/// RAM used by an ESP32 program: its .dram0 data and bss sections.
pub fn esp32_ram(elf_bytes: &[u8]) -> u32 {
    section_sizes(elf_bytes, |n| n.starts_with(".dram0.") || n == ".noinit")
}

/// RAM used by an ESP8266 program: .data, .rodata and .bss.
pub fn esp8266_ram(elf_bytes: &[u8]) -> u32 {
    section_sizes(elf_bytes, |n| matches!(n, ".data" | ".rodata" | ".bss"))
}

fn section_sizes(b: &[u8], want: impl Fn(&str) -> bool) -> u32 {
    let f = || -> Option<u32> {
        let shoff = u32_at(b, 0x20).ok()? as usize;
        let shentsize = u16_at(b, 0x2e).ok()? as usize;
        let shnum = u16_at(b, 0x30).ok()? as usize;
        let shstrndx = u16_at(b, 0x32).ok()? as usize;
        let str_off = u32_at(b, shoff + shstrndx * shentsize + 0x10).ok()? as usize;
        let mut total = 0;
        for i in 0..shnum {
            let h = shoff + i * shentsize;
            let n = str_off + u32_at(b, h).ok()? as usize;
            let end = b.get(n..)?.iter().position(|&c| c == 0)? + n;
            let name = std::str::from_utf8(&b[n..end]).ok()?;
            if want(name) {
                total += u32_at(b, h + 0x14).ok()?;
            }
        }
        Some(total)
    };
    f().unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crc_matches_eboot() {
        // crc8266(b"123456789") as computed by elf2bin.py's crc8266().
        assert_eq!(crc8266(b"123456789"), 0x0376_E6E7);
    }

    /// Compares with esptool's output when VSA_ESP32_ELF and VSA_ESP32_BIN are set.
    #[test]
    fn esp32_image_matches_esptool() {
        let (Ok(elf), Ok(bin)) = (
            std::env::var("VSA_ESP32_ELF"),
            std::env::var("VSA_ESP32_BIN"),
        ) else {
            return;
        };
        let elf = std::fs::read(elf).expect("elf");
        let want = std::fs::read(bin).expect("bin");
        let got = esp32_image(&elf, &ESP32_DEV).expect("image");
        assert_eq!(got.len(), want.len());
        assert!(got == want, "images differ");
    }
}
