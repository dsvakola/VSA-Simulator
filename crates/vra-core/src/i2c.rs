//! I2C displays: the 16x2 LCD with its PCF8574 backpack (an HD44780
//! controller in 4-bit mode behind it) and the 128x64 SSD1306 OLED.
//!
//! Both are driven one transaction at a time: `start` after the address
//! matched, then `write` or `read` per byte, then `stop`.

/// Characters per line kept by the HD44780 (it shows 16 of them).
const LINE: usize = 40;

#[derive(Debug, Clone, PartialEq)]
pub struct Lcd {
    pub addr: u8,
    /// PCF8574 outputs: P0 RS, P1 RW, P2 E, P3 backlight, P4..P7 D4..D7.
    pub port: u8,
    ddram: [u8; 2 * LINE],
    pub cgram: [u8; 64],
    /// Address counter, and whether it points into CGRAM.
    ac: u8,
    cg: bool,
    increment: bool,
    shift_on_write: bool,
    four_bit: bool,
    two_lines: bool,
    /// High nibble waiting for its low nibble in 4-bit mode.
    half: Option<u8>,
    pub display_on: bool,
    pub cursor: bool,
    pub blink: bool,
    /// Display shift, in characters.
    shift: u8,
    /// Changes whenever what the LCD shows changes.
    pub rev: u32,
}

impl Lcd {
    pub fn new(addr: u8) -> Self {
        Lcd {
            addr,
            port: 0,
            ddram: [b' '; 2 * LINE],
            cgram: [0; 64],
            ac: 0,
            cg: false,
            increment: true,
            shift_on_write: false,
            four_bit: false,
            two_lines: false,
            half: None,
            display_on: false,
            cursor: false,
            blink: false,
            shift: 0,
            rev: 0,
        }
    }

    pub fn backlight(&self) -> bool {
        self.port & 0x08 != 0
    }

    /// The 32 character codes shown (line 1, then line 2).
    pub fn cells(&self) -> Vec<u8> {
        let mut v = Vec::with_capacity(32);
        for line in 0..2 {
            for i in 0..16 {
                let c = if line == 1 && !self.two_lines {
                    b' '
                } else {
                    self.ddram[line * LINE + (usize::from(self.shift) + i) % LINE]
                };
                v.push(c);
            }
        }
        v
    }

    /// Where the cursor shows (0..31), if it is on and visible.
    pub fn cursor_cell(&self) -> Option<u8> {
        if !(self.cursor || self.blink) || self.cg {
            return None;
        }
        let (line, col) = self.ac_pos();
        let col = (col + LINE - usize::from(self.shift)) % LINE;
        (col < 16).then_some((line * 16 + col) as u8)
    }

    /// Line and column of the DDRAM address counter.
    fn ac_pos(&self) -> (usize, usize) {
        let a = usize::from(self.ac);
        if a >= 0x40 {
            (1, (a - 0x40) % LINE)
        } else {
            (0, a % LINE)
        }
    }

    pub fn write(&mut self, b: u8) {
        let old = self.port;
        self.port = b;
        if b & 0x08 != old & 0x08 {
            self.rev += 1;
        }
        // The HD44780 takes the data lines when E falls (writes only).
        if old & 0x04 != 0 && b & 0x04 == 0 && old & 0x02 == 0 {
            self.nibble(old >> 4, old & 0x01 != 0);
        }
    }

    /// A parallel HD44780 (16x2 LCD wired straight to the chip): E fell with
    /// `data` on D7..D0. In 4-bit mode only D7..D4 count.
    pub fn bus_write(&mut self, rs: bool, data: u8) {
        if self.four_bit {
            self.nibble(data >> 4, rs);
        } else {
            self.half = None;
            self.byte(data, rs);
        }
    }

    pub fn read(&self) -> u8 {
        // Pins written high are inputs with weak pull-ups.
        self.port
    }

    fn nibble(&mut self, n: u8, rs: bool) {
        if !self.four_bit {
            // 8-bit mode: D0..D3 are not wired and read as 0.
            self.half = None;
            self.byte(n << 4, rs);
            return;
        }
        match self.half.take() {
            None => self.half = Some(n),
            Some(h) => self.byte(h << 4 | n, rs),
        }
    }

    fn byte(&mut self, b: u8, rs: bool) {
        self.rev += 1;
        if rs {
            if self.cg {
                self.cgram[usize::from(self.ac & 0x3F)] = b & 0x1F;
                self.ac = if self.increment {
                    (self.ac + 1) & 0x3F
                } else {
                    self.ac.wrapping_sub(1) & 0x3F
                };
            } else {
                let (line, col) = self.ac_pos();
                self.ddram[line * LINE + col] = b;
                self.step_ac();
                if self.shift_on_write {
                    self.shift_display(!self.increment);
                }
            }
            return;
        }
        if b & 0x80 != 0 {
            self.cg = false;
            self.ac = b & 0x7F;
        } else if b & 0x40 != 0 {
            self.cg = true;
            self.ac = b & 0x3F;
        } else if b & 0x20 != 0 {
            self.four_bit = b & 0x10 == 0;
            self.two_lines = b & 0x08 != 0;
            if !self.four_bit {
                self.half = None;
            }
        } else if b & 0x10 != 0 {
            let right = b & 0x04 != 0;
            if b & 0x08 != 0 {
                self.shift_display(right);
            } else {
                self.cg = false;
                self.step(right);
            }
        } else if b & 0x08 != 0 {
            self.display_on = b & 0x04 != 0;
            self.cursor = b & 0x02 != 0;
            self.blink = b & 0x01 != 0;
        } else if b & 0x04 != 0 {
            self.increment = b & 0x02 != 0;
            self.shift_on_write = b & 0x01 != 0;
        } else if b & 0x02 != 0 {
            self.ac = 0;
            self.cg = false;
            self.shift = 0;
        } else if b & 0x01 != 0 {
            self.ddram = [b' '; 2 * LINE];
            self.ac = 0;
            self.cg = false;
            self.shift = 0;
            self.increment = true;
        }
    }

    fn step_ac(&mut self) {
        self.step(self.increment);
    }

    /// Moves the DDRAM address one place, wrapping between the lines.
    fn step(&mut self, forward: bool) {
        let (mut line, mut col) = self.ac_pos();
        if forward {
            col += 1;
            if col == LINE {
                col = 0;
                line = if self.two_lines { 1 - line } else { 0 };
            }
        } else if col == 0 {
            col = LINE - 1;
            line = if self.two_lines { 1 - line } else { 0 };
        } else {
            col -= 1;
        }
        self.ac = (line * 0x40 + col) as u8;
    }

    fn shift_display(&mut self, right: bool) {
        let s = usize::from(self.shift);
        self.shift = if right {
            ((s + LINE - 1) % LINE) as u8
        } else {
            ((s + 1) % LINE) as u8
        };
    }
}

/// Bytes a command takes after its first byte.
fn oled_args(cmd: u8) -> usize {
    match cmd {
        0x81 | 0x20 | 0xA8 | 0xD3 | 0xDA | 0xD5 | 0xD9 | 0xDB | 0x8D | 0xD6 => 1,
        0x21 | 0x22 | 0xA3 => 2,
        0x29 | 0x2A => 5,
        0x26 | 0x27 => 6,
        _ => 0,
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Oled {
    pub addr: u8,
    /// Display RAM: 8 pages of 128 columns, bit 0 at the top of each page.
    pub ram: Vec<u8>,
    /// Control byte state: None waits for a control byte.
    data: Option<bool>,
    /// One byte follows the control byte (Co = 1), then another control byte.
    single: bool,
    cmd: Vec<u8>,
    mode: u8,
    col: u8,
    page: u8,
    cols: (u8, u8),
    pages: (u8, u8),
    pub on: bool,
    pub invert: bool,
    pub all_on: bool,
    pub contrast: u8,
    /// Column 127 is at the left (A1), and rows are scanned upwards (C8).
    pub seg_remap: bool,
    pub com_remap: bool,
    pub start_line: u8,
    pub offset: u8,
    pub rows: u8,
    pub rev: u32,
}

impl Oled {
    pub fn new(addr: u8) -> Self {
        Oled {
            addr,
            ram: vec![0; 1024],
            data: None,
            single: false,
            cmd: Vec::new(),
            mode: 2,
            col: 0,
            page: 0,
            cols: (0, 127),
            pages: (0, 7),
            on: false,
            invert: false,
            all_on: false,
            contrast: 0x7F,
            seg_remap: false,
            com_remap: false,
            start_line: 0,
            offset: 0,
            rows: 64,
            rev: 0,
        }
    }

    pub fn start(&mut self) {
        self.data = None;
        self.single = false;
    }

    pub fn write(&mut self, b: u8) {
        match self.data {
            None => {
                self.single = b & 0x80 != 0;
                self.data = Some(b & 0x40 != 0);
            }
            Some(data) => {
                if data {
                    self.pixel_byte(b);
                } else {
                    self.command(b);
                }
                if self.single {
                    self.data = None;
                }
            }
        }
    }

    fn pixel_byte(&mut self, b: u8) {
        let i = usize::from(self.page & 7) * 128 + usize::from(self.col & 127);
        if self.ram[i] != b {
            self.ram[i] = b;
            self.rev += 1;
        }
        match self.mode {
            0 => {
                if self.col >= self.cols.1 {
                    self.col = self.cols.0;
                    self.page = if self.page >= self.pages.1 {
                        self.pages.0
                    } else {
                        self.page + 1
                    };
                } else {
                    self.col += 1;
                }
            }
            1 => {
                if self.page >= self.pages.1 {
                    self.page = self.pages.0;
                    self.col = if self.col >= self.cols.1 {
                        self.cols.0
                    } else {
                        self.col + 1
                    };
                } else {
                    self.page += 1;
                }
            }
            _ => {
                if self.col < 127 {
                    self.col += 1;
                }
            }
        }
    }

    fn command(&mut self, b: u8) {
        self.cmd.push(b);
        if self.cmd.len() <= oled_args(self.cmd[0]) {
            return;
        }
        let c = std::mem::take(&mut self.cmd);
        let old = (self.on, self.invert, self.all_on, self.contrast);
        let view = (self.seg_remap, self.com_remap, self.start_line, self.offset);
        match c[0] {
            0x81 => self.contrast = c[1],
            0x20 => self.mode = c[1] & 3,
            0x21 => {
                self.cols = (c[1] & 127, c[2] & 127);
                self.col = self.cols.0;
            }
            0x22 => {
                self.pages = (c[1] & 7, c[2] & 7);
                self.page = self.pages.0;
            }
            0xA8 => self.rows = (c[1] & 63) + 1,
            0xD3 => self.offset = c[1] & 63,
            0x00..=0x0F => self.col = (self.col & 0xF0) | c[0],
            0x10..=0x1F => self.col = ((c[0] & 7) << 4) | (self.col & 0x0F),
            0x40..=0x7F => self.start_line = c[0] & 63,
            0xA0 | 0xA1 => self.seg_remap = c[0] == 0xA1,
            0xC0 | 0xC8 => self.com_remap = c[0] == 0xC8,
            0xA4 | 0xA5 => self.all_on = c[0] == 0xA5,
            0xA6 | 0xA7 => self.invert = c[0] == 0xA7,
            0xAE | 0xAF => self.on = c[0] == 0xAF,
            0xB0..=0xB7 => self.page = c[0] & 7,
            _ => {}
        }
        if old != (self.on, self.invert, self.all_on, self.contrast)
            || view != (self.seg_remap, self.com_remap, self.start_line, self.offset)
        {
            self.rev += 1;
        }
    }

    /// The picture as seen on the glass: 64 rows of 128 pixels, 16 bytes per
    /// row, most significant bit at the left.
    pub fn picture(&self) -> Vec<u8> {
        let mut out = vec![0u8; 1024];
        if !self.on {
            return out;
        }
        for y in 0..64usize {
            if y >= usize::from(self.rows) {
                break;
            }
            // Row y on the glass is driven by COM y (or 63 - y when the scan
            // is not remapped, as the panel is mounted upside down).
            let com = if self.com_remap {
                y
            } else {
                usize::from(self.rows) - 1 - y
            };
            let line = (com + usize::from(self.start_line) + usize::from(self.offset)) % 64;
            let (page, bit) = (line / 8, line % 8);
            for x in 0..128usize {
                let seg = if self.seg_remap { x } else { 127 - x };
                let mut on = self.ram[page * 128 + seg] >> bit & 1 != 0;
                if self.all_on {
                    on = true;
                }
                if self.invert {
                    on = !on;
                }
                if on {
                    out[y * 16 + x / 8] |= 0x80 >> (x % 8);
                }
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Sends one byte to the LCD the way LiquidCrystal_I2C does.
    fn lcd_send(l: &mut Lcd, b: u8, rs: bool) {
        for n in [b >> 4, b & 15] {
            let v = n << 4 | 0x08 | u8::from(rs);
            l.write(v);
            l.write(v | 0x04);
            l.write(v);
        }
    }

    fn lcd_init(l: &mut Lcd) {
        for n in [3u8, 3, 3, 2] {
            let v = n << 4 | 0x08;
            l.write(v);
            l.write(v | 0x04);
            l.write(v);
        }
        for c in [0x28, 0x0C, 0x01, 0x06] {
            lcd_send(l, c, false);
        }
    }

    #[test]
    fn lcd_shows_text_on_both_lines() {
        let mut l = Lcd::new(0x27);
        lcd_init(&mut l);
        for &c in b"Hello" {
            lcd_send(&mut l, c, true);
        }
        lcd_send(&mut l, 0xC0 | 3, false);
        for &c in b"VSA" {
            lcd_send(&mut l, c, true);
        }
        let cells = l.cells();
        assert_eq!(&cells[..5], b"Hello");
        assert_eq!(&cells[16..22], b"   VSA");
        assert!(l.display_on && l.backlight());
    }

    #[test]
    fn lcd_init_works_again_after_a_reset_in_4_bit_mode() {
        let mut l = Lcd::new(0x27);
        lcd_init(&mut l);
        lcd_init(&mut l);
        lcd_send(&mut l, b'A', true);
        assert_eq!(l.cells()[0], b'A');
    }

    #[test]
    fn oled_draws_in_horizontal_mode() {
        let mut o = Oled::new(0x3C);
        for c in [0xAE, 0x20, 0x00, 0xA1, 0xC8, 0xAF, 0x21, 0, 127, 0x22, 0, 7] {
            o.start();
            o.write(0x80);
            o.write(c);
        }
        o.start();
        o.write(0x40);
        o.write(0x01);
        o.write(0x80);
        let p = o.picture();
        // Pixel (0, 0) and pixel (1, 7).
        assert_eq!(p[0] & 0x80, 0x80);
        assert_eq!(p[7 * 16] & 0x40, 0x40);
    }
}
