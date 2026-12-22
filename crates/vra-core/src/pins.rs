//! Parts that talk to a board through its pins with exact timing: servos
//! (pulse width), the HC-SR04 ultrasonic sensor (trigger and echo pulses) and
//! the 74HC595 shift register, and I2C displays (decoded from the SDA and SCL
//! levels, or fed by the chip's I2C hardware). Each emulated chip owns a `PinBus`: it reports
//! every change of its output pins with the time, and asks the bus for the
//! levels these parts put on its input pins.
//!
//! Pins are numbered as the chip numbers them (GPIO number, or port * 8 + bit
//! on the AVR).

use crate::i2c::{Lcd, Oled};

/// One part connected to the chip's pins.
#[derive(Debug, Clone, PartialEq)]
pub enum Device {
    Servo(Servo),
    Sonar(Sonar),
    Shift595(Shift595),
    I2c(I2cDev),
    Dht(Dht),
    LcdPar(LcdPar),
}

/// A 16x2 character LCD (HD44780) wired straight to the chip's pins:
/// RS, E, and D0..D7 (D0..D3 left out in 4-bit wiring). RW, if wired, must be
/// low for writes.
#[derive(Debug, Clone, PartialEq)]
pub struct LcdPar {
    pub rs: Option<u8>,
    pub rw: Option<u8>,
    pub e: u8,
    pub d: [Option<u8>; 8],
    pub lcd: Lcd,
    pub powered: bool,
}

/// DHT11 temperature and humidity sensor on one data pin. The program pulls
/// the pin low for a while (18 ms), lets go, and the sensor answers with 40
/// bits: humidity, 0, temperature, 0, checksum.
#[derive(Debug, Clone, PartialEq)]
pub struct Dht {
    pub pin: u8,
    /// Degrees C and percent relative humidity.
    pub temp: f64,
    pub hum: f64,
    pub powered: bool,
    low_since: Option<f64>,
    /// The answer: when it starts, and the length of each level (it starts low).
    reply_at: f64,
    reply: Vec<f64>,
}

impl Dht {
    /// The 40 bits as alternating low and high times, in microseconds.
    fn frame(&self) -> Vec<f64> {
        let h = self.hum.round().clamp(0.0, 99.0) as u8;
        let t = self.temp.round().clamp(0.0, 60.0) as u8;
        let bytes = [h, 0, t, 0, h.wrapping_add(t)];
        let mut v = vec![80.0, 80.0];
        for b in bytes {
            for i in (0..8).rev() {
                v.push(50.0);
                v.push(if b >> i & 1 != 0 { 70.0 } else { 26.0 });
            }
        }
        v.push(50.0);
        v
    }

    /// The level the sensor puts on the line at `now` (true = let go).
    fn level(&self, now: f64) -> bool {
        if now < self.reply_at {
            return true;
        }
        let mut t = self.reply_at;
        for (i, d) in self.reply.iter().enumerate() {
            t += d;
            if now < t {
                return i % 2 == 1;
            }
        }
        true
    }
}

/// An I2C part and the chip pins its SDA and SCL lines reach.
#[derive(Debug, Clone, PartialEq)]
pub struct I2cDev {
    pub sda: u8,
    pub scl: u8,
    /// False while the part has no power: it does not answer.
    pub powered: bool,
    pub target: Target,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Target {
    Lcd(Lcd),
    Oled(Oled),
}

impl Target {
    fn addr(&self) -> u8 {
        match self {
            Target::Lcd(l) => l.addr,
            Target::Oled(o) => o.addr,
        }
    }

    fn start(&mut self) {
        if let Target::Oled(o) = self {
            o.start();
        }
    }

    fn write(&mut self, b: u8) {
        match self {
            Target::Lcd(l) => l.write(b),
            Target::Oled(o) => o.write(b),
        }
    }

    fn read(&mut self) -> u8 {
        match self {
            Target::Lcd(l) => l.read(),
            // The SSD1306 status byte: display on/off in bit 6.
            Target::Oled(o) => u8::from(!o.on) << 6,
        }
    }

    pub fn rev(&self) -> u32 {
        match self {
            Target::Lcd(l) => l.rev,
            Target::Oled(o) => o.rev,
        }
    }

    fn fresh(&self) -> Target {
        match self {
            Target::Lcd(l) => Target::Lcd(Lcd::new(l.addr)),
            Target::Oled(o) => Target::Oled(Oled::new(o.addr)),
        }
    }
}

/// Where the bit-level decoder is in a transfer.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
enum Phase {
    #[default]
    Idle,
    Addr,
    Write,
    /// The part drives (or not) the ACK bit; then reads or writes follow.
    AckOut {
        read: bool,
        ok: bool,
    },
    Read,
    MasterAck,
}

/// One pair of SDA and SCL lines, with the transfer in progress.
#[derive(Debug, Clone, Default)]
struct Wire {
    sda: u8,
    scl: u8,
    /// Index of the addressed part in `devices`.
    sel: Option<usize>,
    phase: Phase,
    byte: u8,
    bits: u8,
    /// The addressed part pulls SDA low.
    pull: bool,
    acked: bool,
    sda_line: bool,
    scl_line: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Servo {
    pub pin: u8,
    rise: Option<f64>,
    /// Width of the last control pulse, in microseconds, and when it ended.
    pub pulse_us: f64,
    pub pulse_at: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Sonar {
    pub trig: u8,
    pub echo: u8,
    /// Distance to the object, in centimetres.
    pub cm: f64,
    rise: Option<f64>,
    echo_start: f64,
    echo_end: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Shift595 {
    pub ds: Option<u8>,
    pub shcp: Option<u8>,
    pub stcp: Option<u8>,
    /// Master reset (active low); None when tied to VCC.
    pub mr: Option<u8>,
    shift: u8,
    /// The outputs Q0..Q7.
    pub latch: u8,
}

impl Device {
    pub fn servo(pin: u8) -> Self {
        Device::Servo(Servo {
            pin,
            rise: None,
            pulse_us: 0.0,
            pulse_at: f64::NEG_INFINITY,
        })
    }

    pub fn sonar(trig: u8, echo: u8, cm: f64) -> Self {
        Device::Sonar(Sonar {
            trig,
            echo,
            cm,
            rise: None,
            echo_start: f64::NEG_INFINITY,
            echo_end: f64::NEG_INFINITY,
        })
    }

    pub fn lcd(sda: u8, scl: u8, addr: u8) -> Self {
        Device::I2c(I2cDev {
            sda,
            scl,
            powered: true,
            target: Target::Lcd(Lcd::new(addr)),
        })
    }

    pub fn oled(sda: u8, scl: u8, addr: u8) -> Self {
        Device::I2c(I2cDev {
            sda,
            scl,
            powered: true,
            target: Target::Oled(Oled::new(addr)),
        })
    }

    pub fn dht(pin: u8, temp: f64, hum: f64) -> Self {
        Device::Dht(Dht {
            pin,
            temp,
            hum,
            powered: true,
            low_since: None,
            reply_at: f64::NEG_INFINITY,
            reply: Vec::new(),
        })
    }

    pub fn lcd_parallel(rs: Option<u8>, rw: Option<u8>, e: u8, d: [Option<u8>; 8]) -> Self {
        Device::LcdPar(LcdPar {
            rs,
            rw,
            e,
            d,
            lcd: Lcd::new(0),
            powered: true,
        })
    }

    pub fn shift595(ds: Option<u8>, shcp: Option<u8>, stcp: Option<u8>, mr: Option<u8>) -> Self {
        Device::Shift595(Shift595 {
            ds,
            shcp,
            stcp,
            mr,
            shift: 0,
            latch: 0,
        })
    }

    /// Same part, same pins (its state may differ).
    pub fn same_wiring(&self, other: &Device) -> bool {
        match (self, other) {
            (Device::Servo(a), Device::Servo(b)) => a.pin == b.pin,
            (Device::Sonar(a), Device::Sonar(b)) => a.trig == b.trig && a.echo == b.echo,
            (Device::Shift595(a), Device::Shift595(b)) => {
                (a.ds, a.shcp, a.stcp, a.mr) == (b.ds, b.shcp, b.stcp, b.mr)
            }
            (Device::Dht(a), Device::Dht(b)) => a.pin == b.pin,
            (Device::LcdPar(a), Device::LcdPar(b)) => {
                (a.rs, a.rw, a.e, a.d) == (b.rs, b.rw, b.e, b.d)
            }
            (Device::I2c(a), Device::I2c(b)) => {
                (a.sda, a.scl, a.target.addr()) == (b.sda, b.scl, b.target.addr())
                    && std::mem::discriminant(&a.target) == std::mem::discriminant(&b.target)
            }
            _ => false,
        }
    }
}

/// Speed of sound: an echo pulse lasts 58.3 microseconds per centimetre.
const US_PER_CM: f64 = 58.3;

#[derive(Debug, Clone, Default)]
pub struct PinBus {
    /// Parts by their part id.
    pub devices: Vec<(String, Device)>,
    /// Output pins driven high at the last report.
    last: u128,
    /// Output pins driven low at the last report.
    low: u128,
    wires: Vec<Wire>,
    /// Pins the parts drive (inputs of the chip).
    driven: u128,
}

impl PinBus {
    pub fn active(&self) -> bool {
        !self.devices.is_empty()
    }

    /// Replaces the parts, keeping the state of those wired as before.
    pub fn set_devices(&mut self, devices: Vec<(String, Device)>) {
        let old = std::mem::take(&mut self.devices);
        self.devices = devices
            .into_iter()
            .map(|(id, mut d)| {
                if let Some((_, o)) = old.iter().find(|(oid, o)| *oid == id && o.same_wiring(&d)) {
                    d = match (o, d) {
                        (Device::Sonar(o), Device::Sonar(n)) => Device::Sonar(Sonar {
                            cm: n.cm,
                            ..o.clone()
                        }),
                        (Device::Dht(o), Device::Dht(n)) => Device::Dht(Dht {
                            temp: n.temp,
                            hum: n.hum,
                            powered: n.powered,
                            ..o.clone()
                        }),
                        (Device::I2c(o), Device::I2c(n)) => Device::I2c(I2cDev {
                            powered: n.powered,
                            ..o.clone()
                        }),
                        (Device::LcdPar(o), Device::LcdPar(n)) => Device::LcdPar(LcdPar {
                            powered: n.powered,
                            ..o.clone()
                        }),
                        (o, _) => o.clone(),
                    };
                }
                (id, d)
            })
            .collect();
        self.driven = 0;
        let old_wires = std::mem::take(&mut self.wires);
        for (_, d) in &self.devices {
            match d {
                Device::Sonar(s) => self.driven |= 1 << s.echo,
                Device::Dht(d) => self.driven |= 1 << d.pin,
                Device::I2c(i) => {
                    self.driven |= 1 << i.sda | 1 << i.scl;
                    if !self.wires.iter().any(|w| (w.sda, w.scl) == (i.sda, i.scl)) {
                        let keep = old_wires
                            .iter()
                            .find(|w| (w.sda, w.scl) == (i.sda, i.scl) && w.sel.is_none());
                        let lines = self.line(i.sda, i.scl, false);
                        self.wires.push(keep.cloned().unwrap_or(Wire {
                            sda: i.sda,
                            scl: i.scl,
                            sda_line: lines.0,
                            scl_line: lines.1,
                            ..Wire::default()
                        }));
                    }
                }
                _ => {}
            }
        }
    }

    /// Powers an I2C part on or off; it forgets everything when it loses power.
    pub fn set_powered(&mut self, id: &str, on: bool) {
        for (did, d) in &mut self.devices {
            if let Device::LcdPar(x) = d {
                if did == id && x.powered != on {
                    x.powered = on;
                    if !on {
                        x.lcd = Lcd::new(0);
                    }
                }
            }
            if let Device::Dht(x) = d {
                if did == id {
                    x.powered = on;
                }
            }
            if let Device::I2c(i) = d {
                if did == id && i.powered != on {
                    i.powered = on;
                    if !on {
                        i.target = i.target.fresh();
                    }
                }
            }
        }
        if !on {
            for w in &mut self.wires {
                w.sel = None;
                w.phase = Phase::Idle;
                w.pull = false;
            }
        }
    }

    /// The SDA and SCL pairs that I2C parts are wired to.
    pub fn i2c_lines(&self) -> Vec<(u8, u8)> {
        self.wires.iter().map(|w| (w.sda, w.scl)).collect()
    }

    /// SDA and SCL levels: high unless the chip or a part pulls them low.
    fn line(&self, sda: u8, scl: u8, pull: bool) -> (bool, bool) {
        (
            self.low & (1 << sda) == 0 && !pull,
            self.low & (1 << scl) == 0,
        )
    }

    fn wire_index(&self, sda: u8, scl: u8) -> Option<usize> {
        self.wires.iter().position(|w| (w.sda, w.scl) == (sda, scl))
    }

    /// The chip's I2C hardware sends a START and the address: true if a
    /// part answers with ACK.
    pub fn i2c_start(&mut self, sda: u8, scl: u8, addr: u8, read: bool) -> bool {
        let Some(w) = self.wire_index(sda, scl) else {
            return false;
        };
        self.start_on(w, addr, read)
    }

    pub fn i2c_write(&mut self, sda: u8, scl: u8, b: u8) -> bool {
        match self.wire_index(sda, scl) {
            Some(w) => self.write_on(w, b),
            None => false,
        }
    }

    pub fn i2c_read(&mut self, sda: u8, scl: u8) -> u8 {
        match self.wire_index(sda, scl) {
            Some(w) => self.read_on(w),
            None => 0xFF,
        }
    }

    pub fn i2c_stop(&mut self, sda: u8, scl: u8) {
        if let Some(w) = self.wire_index(sda, scl) {
            self.wires[w].sel = None;
        }
    }

    fn start_on(&mut self, w: usize, addr: u8, read: bool) -> bool {
        let (sda, scl) = (self.wires[w].sda, self.wires[w].scl);
        let found = self.devices.iter().position(|(_, d)| {
            matches!(d, Device::I2c(i) if i.powered && (i.sda, i.scl) == (sda, scl)
                && i.target.addr() == addr)
        });
        if let Some(k) = found {
            if let Device::I2c(i) = &mut self.devices[k].1 {
                i.target.start();
            }
        }
        let _ = read;
        self.wires[w].sel = found;
        found.is_some()
    }

    fn target(&mut self, w: usize) -> Option<&mut Target> {
        let k = self.wires[w].sel?;
        match &mut self.devices.get_mut(k)?.1 {
            Device::I2c(i) => Some(&mut i.target),
            _ => None,
        }
    }

    fn write_on(&mut self, w: usize, b: u8) -> bool {
        match self.target(w) {
            Some(t) => {
                t.write(b);
                true
            }
            None => false,
        }
    }

    fn read_on(&mut self, w: usize) -> u8 {
        self.target(w).map_or(0xFF, |t| t.read())
    }

    /// Follows the SDA and SCL levels of one wire after the chip changed
    /// its outputs.
    fn decode(&mut self, w: usize) {
        let (sda_pin, scl_pin) = (self.wires[w].sda, self.wires[w].scl);
        let (old_sda, old_scl) = (self.wires[w].sda_line, self.wires[w].scl_line);
        let (sda, scl) = self.line(sda_pin, scl_pin, self.wires[w].pull);
        self.wires[w].sda_line = sda;
        self.wires[w].scl_line = scl;
        if scl == old_scl {
            if scl && sda != old_sda {
                if sda {
                    // STOP
                    let x = &mut self.wires[w];
                    x.sel = None;
                    x.phase = Phase::Idle;
                    x.pull = false;
                } else {
                    // START (or repeated START)
                    let x = &mut self.wires[w];
                    x.phase = Phase::Addr;
                    x.byte = 0;
                    x.bits = 0;
                    x.pull = false;
                }
            }
            return;
        }
        if scl {
            // Rising SCL: the receiver samples SDA.
            let x = &mut self.wires[w];
            match x.phase {
                Phase::Addr | Phase::Write if x.bits < 8 => {
                    x.byte = x.byte << 1 | u8::from(sda);
                    x.bits += 1;
                }
                Phase::MasterAck => x.acked = !sda,
                _ => {}
            }
            return;
        }
        // Falling SCL: the transmitter sets up the next bit.
        let phase = self.wires[w].phase;
        let byte = self.wires[w].byte;
        let bits = self.wires[w].bits;
        match phase {
            Phase::Addr if bits == 8 => {
                let read = byte & 1 != 0;
                let ok = self.start_on(w, byte >> 1, read);
                let x = &mut self.wires[w];
                x.pull = ok;
                x.phase = Phase::AckOut { read, ok };
            }
            Phase::Write if bits == 8 => {
                let ok = self.write_on(w, byte);
                let x = &mut self.wires[w];
                x.pull = ok;
                x.phase = Phase::AckOut { read: false, ok };
            }
            Phase::AckOut { read, ok } => {
                self.wires[w].pull = false;
                if !ok {
                    self.wires[w].phase = Phase::Idle;
                } else if read {
                    self.load_read(w);
                } else {
                    let x = &mut self.wires[w];
                    x.phase = Phase::Write;
                    x.byte = 0;
                    x.bits = 0;
                }
            }
            Phase::Read => {
                let x = &mut self.wires[w];
                x.bits += 1;
                if x.bits < 8 {
                    x.pull = (x.byte << x.bits) & 0x80 == 0;
                } else {
                    x.pull = false;
                    x.phase = Phase::MasterAck;
                    x.acked = false;
                }
            }
            Phase::MasterAck => {
                if self.wires[w].acked {
                    self.load_read(w);
                } else {
                    self.wires[w].phase = Phase::Idle;
                }
            }
            _ => {}
        }
        // The part may have let go of SDA or pulled it down.
        let (sda, _) = self.line(sda_pin, scl_pin, self.wires[w].pull);
        self.wires[w].sda_line = sda;
    }

    fn load_read(&mut self, w: usize) {
        let b = self.read_on(w);
        let x = &mut self.wires[w];
        x.byte = b;
        x.bits = 0;
        x.pull = b & 0x80 == 0;
        x.phase = Phase::Read;
    }

    /// Pins driven by the parts: they win over the circuit.
    pub fn driven(&self) -> u128 {
        self.driven
    }

    /// The chip's output pins changed: `high` has a bit set for each pin it
    /// drives high, at `now` microseconds.
    pub fn outputs(&mut self, now: f64, high: u128) {
        self.drive(now, high, 0);
    }

    /// Like `outputs`, with the pins driven low too (I2C lines are high
    /// unless something pulls them low).
    pub fn drive(&mut self, now: f64, high: u128, low: u128) {
        let old = self.last;
        if high == old && low == self.low {
            return;
        }
        self.last = high;
        self.low = low;
        for w in 0..self.wires.len() {
            self.decode(w);
        }
        let rose = |p: u8| high & (1 << p) != 0 && old & (1 << p) == 0;
        let fell = |p: u8| high & (1 << p) == 0 && old & (1 << p) != 0;
        let level = |p: Option<u8>| p.is_some_and(|p| high & (1 << p) != 0);
        for (_, d) in &mut self.devices {
            match d {
                Device::Servo(s) => {
                    if rose(s.pin) {
                        s.rise = Some(now);
                    } else if fell(s.pin) {
                        if let Some(r) = s.rise.take() {
                            let w = now - r;
                            if (300.0..3500.0).contains(&w) {
                                s.pulse_us = w;
                                s.pulse_at = now;
                            }
                        }
                    }
                }
                Device::Sonar(s) => {
                    if rose(s.trig) {
                        s.rise = Some(now);
                    } else if fell(s.trig) && s.rise.take().is_some() && now >= s.echo_end {
                        // The module sends its burst, then holds ECHO high for
                        // the time the sound takes there and back (38 ms if
                        // nothing answers).
                        s.echo_start = now + 450.0;
                        let width = if (2.0..=400.0).contains(&s.cm) {
                            s.cm * US_PER_CM
                        } else {
                            38_000.0
                        };
                        s.echo_end = s.echo_start + width;
                    }
                }
                Device::I2c(_) => {}
                Device::LcdPar(l) => {
                    let writing = l.rw.is_none_or(|p| !level(Some(p)));
                    if l.powered && fell(l.e) && writing {
                        let mut data = 0u8;
                        for (i, p) in l.d.iter().enumerate() {
                            if level(*p) {
                                data |= 1 << i;
                            }
                        }
                        l.lcd.bus_write(level(l.rs), data);
                    }
                }
                Device::Dht(d) => {
                    let pulled = low & (1 << d.pin) != 0;
                    match (pulled, d.low_since) {
                        (true, None) => d.low_since = Some(now),
                        (false, Some(t)) => {
                            d.low_since = None;
                            // A start signal of at least 1 ms (DHT11 wants 18 ms).
                            if d.powered && now - t >= 800.0 {
                                d.reply_at = now + 30.0;
                                d.reply = d.frame();
                            }
                        }
                        _ => {}
                    }
                }
                Device::Shift595(r) => {
                    if r.mr.is_some() && !level(r.mr) {
                        r.shift = 0;
                    } else if r.shcp.is_some_and(rose) {
                        r.shift = (r.shift << 1) | u8::from(level(r.ds));
                    }
                    if r.stcp.is_some_and(rose) {
                        r.latch = r.shift;
                    }
                }
            }
        }
    }

    /// Levels the parts put on the chip's pins at `now` (only the bits in
    /// `driven()` count).
    pub fn levels(&self, now: f64) -> u128 {
        let mut v = 0;
        for (_, d) in &self.devices {
            if let Device::Sonar(s) = d {
                if now >= s.echo_start && now < s.echo_end {
                    v |= 1 << s.echo;
                }
            }
        }
        for (_, d) in &self.devices {
            if let Device::Dht(x) = d {
                let mine = self.low & (1 << x.pin) == 0;
                if mine && x.level(now) {
                    v |= 1 << x.pin;
                }
            }
        }
        for w in &self.wires {
            let (sda, scl) = self.line(w.sda, w.scl, w.pull);
            v |= u128::from(sda) << w.sda | u128::from(scl) << w.scl;
        }
        v
    }

    /// Merges the parts' levels into the levels the chip reads.
    pub fn apply(&self, now: f64, chip_in: u128) -> u128 {
        if self.driven == 0 {
            return chip_in;
        }
        (chip_in & !self.driven) | (self.levels(now) & self.driven)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn servo_measures_the_pulse_width() {
        let mut b = PinBus::default();
        b.set_devices(vec![("s".into(), Device::servo(3))]);
        b.outputs(1000.0, 1 << 3);
        b.outputs(2500.0, 0);
        let Device::Servo(s) = &b.devices[0].1 else {
            panic!()
        };
        assert_eq!(s.pulse_us, 1500.0);
    }

    #[test]
    fn sonar_answers_a_trigger_with_an_echo() {
        let mut b = PinBus::default();
        b.set_devices(vec![("u".into(), Device::sonar(1, 2, 10.0))]);
        b.outputs(100.0, 1 << 1);
        b.outputs(110.0, 0);
        assert_eq!(b.apply(500.0, 0) & 4, 0);
        assert_eq!(b.apply(600.0, 0) & 4, 4);
        assert_eq!(b.apply(560.0 + 583.0 + 1.0, 0) & 4, 0);
    }

    #[test]
    fn shift_register_latches_the_bits() {
        let mut b = PinBus::default();
        b.set_devices(vec![(
            "r".into(),
            Device::shift595(Some(0), Some(1), Some(2), None),
        )]);
        let mut t = 0.0;
        let mut out = |b: &mut PinBus, v: u128| {
            t += 1.0;
            b.outputs(t, v);
        };
        // Shift in 1, 0, 1 (MSB first), then latch.
        for bit in [1u128, 0, 1] {
            out(&mut b, bit);
            out(&mut b, bit | 2);
            out(&mut b, bit);
        }
        out(&mut b, 4);
        out(&mut b, 0);
        let Device::Shift595(r) = &b.devices[0].1 else {
            panic!()
        };
        assert_eq!(r.latch, 0b101);
    }

    /// A bit-banged I2C master on SDA = pin 4, SCL = pin 5 (open drain).
    struct Master {
        t: f64,
        sda: bool,
        scl: bool,
    }

    impl Master {
        fn set(&mut self, b: &mut PinBus, sda: bool, scl: bool) {
            self.sda = sda;
            self.scl = scl;
            self.t += 5.0;
            let low = u128::from(!sda) << 4 | u128::from(!scl) << 5;
            b.drive(self.t, 0, low);
        }
        fn sda_in(&self, b: &PinBus) -> bool {
            b.apply(self.t, 0) & (1 << 4) != 0
        }
        fn start(&mut self, b: &mut PinBus) {
            self.set(b, true, true);
            self.set(b, false, true);
            self.set(b, false, false);
        }
        fn stop(&mut self, b: &mut PinBus) {
            self.set(b, false, false);
            self.set(b, false, true);
            self.set(b, true, true);
        }
        /// Sends a byte; true if the part answered with ACK.
        fn send(&mut self, b: &mut PinBus, v: u8) -> bool {
            for i in (0..8).rev() {
                let bit = v >> i & 1 != 0;
                self.set(b, bit, false);
                self.set(b, bit, true);
                self.set(b, bit, false);
            }
            self.set(b, true, false);
            self.set(b, true, true);
            let ack = !self.sda_in(b);
            self.set(b, true, false);
            ack
        }
        fn recv(&mut self, b: &mut PinBus, ack: bool) -> u8 {
            let mut v = 0;
            for _ in 0..8 {
                self.set(b, true, false);
                self.set(b, true, true);
                v = v << 1 | u8::from(self.sda_in(b));
            }
            self.set(b, true, false);
            self.set(b, !ack, false);
            self.set(b, !ack, true);
            self.set(b, !ack, false);
            v
        }
    }

    #[test]
    fn bit_banged_i2c_reaches_the_lcd() {
        let mut b = PinBus::default();
        b.set_devices(vec![("lcd".into(), Device::lcd(4, 5, 0x27))]);
        let mut m = Master {
            t: 0.0,
            sda: true,
            scl: true,
        };
        // Wrong address: no ACK.
        m.start(&mut b);
        assert!(!m.send(&mut b, 0x3F << 1));
        m.stop(&mut b);
        m.start(&mut b);
        assert!(m.send(&mut b, 0x27 << 1));
        assert!(m.send(&mut b, 0xA8));
        m.stop(&mut b);
        m.start(&mut b);
        assert!(m.send(&mut b, 0x27 << 1 | 1));
        assert_eq!(m.recv(&mut b, false), 0xA8);
        m.stop(&mut b);
        let Device::I2c(I2cDev {
            target: Target::Lcd(l),
            ..
        }) = &b.devices[0].1
        else {
            panic!()
        };
        assert_eq!(l.port, 0xA8);
    }
}
