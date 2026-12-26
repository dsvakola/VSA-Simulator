// Friendly names for parts and their pins, shown in tooltips and the status bar.
import type { PartDef } from "../api";
import { ohmsText } from "./parts";

const cap = (s: string): string => (s ? `${s[0]?.toUpperCase()}${s.slice(1)}` : s);

/** A short description of a part, such as "Red LED" or "220 Ω resistor". */
export function partTitle(def: PartDef, props: Record<string, string>): string {
  switch (def.kind) {
    case "led":
      return `${cap(props.color ?? "red")} LED`;
    case "resistor":
      return `${ohmsText(props.ohms ?? "220")} resistor`;
    case "potentiometer":
      return `${ohmsText(props.ohms ?? "10000")} potentiometer`;
    case "npn":
      return "NPN transistor";
    case "pnp":
      return "PNP transistor";
    case "thermistor":
      return "NTC thermistor (10 kΩ)";
    case "ldr":
      return "LDR (light-dependent resistor)";
    case "rgb-led":
      return "RGB LED (common cathode)";
    case "push-button-2pin":
      return "Push button, 2 legs";
    case "switch-spst":
      return "SPST toggle switch (on/off)";
    case "switch-spdt":
      return "SPDT toggle switch (changeover)";
    case "switch-dpdt":
      return "DPDT toggle switch (two-pole changeover)";
    case "buzzer":
      return "Active buzzer";
    case "ir-obstacle":
      return "IR obstacle sensor (OUT goes LOW when an object is near)";
    case "seven-segment":
      return "7-segment display FND500 (common cathode: COM to GND)";
    case "seven-segment-ca":
      return "7-segment display FND507 (common anode: COM to + supply)";
    case "rgb-led-2pin":
      return "RGB LED, 2 legs (changes colour by itself)";
    case "74hc595":
      return "74HC595 shift register";
    case "at89c51":
      return "AT89C51 (8051, 4 KB flash)";
    case "at89c52":
      return "AT89C52 (8052, 8 KB flash, Timer 2)";
    case "at89s51":
      return "AT89S51 (8051, 4 KB flash, watchdog)";
    case "at89s52":
      return "AT89S52 (8052, 8 KB flash, Timer 2, watchdog)";
    case "atmega8":
      return "ATmega8 (AVR, 8 KB flash, 28-pin DIP)";
    case "atmega16":
      return "ATmega16 (AVR, 16 KB flash, 40-pin DIP)";
    case "atmega32":
      return "ATmega32 (AVR, 32 KB flash, 40-pin DIP)";
    case "atmega128":
      return "ATmega128 (AVR, 128 KB flash, 64-pin chip on an adapter)";
    case "crystal-caps":
      return `Crystal ${props.mhz ?? "16"} MHz with two 22 pF capacitors (3 legs)`;
    case "dev-8051":
      return `8051 development board (${(props.chip ?? "at89s52").toUpperCase()}, ${props.mhz ?? "16"} MHz)`;
    case "dev-atmega8":
      return `ATmega8 development board (${props.mhz ?? "16"} MHz)`;
    case "dev-atmega16":
      return `${props.chip === "atmega32" ? "ATmega32" : "ATmega16"} development board (${props.mhz ?? "16"} MHz)`;
    case "dev-atmega128":
      return `ATmega128 development board (${props.mhz ?? "16"} MHz)`;
    case "crystal":
      return `Crystal ${props.mhz ?? "11.0592"} MHz`;
    case "capacitor-ceramic":
      return `Ceramic capacitor ${props.pf ?? "22"} pF`;
    case "lcd-16x2":
      return "LCD 16x2 (HD44780, parallel)";
    default:
      return def.name;
  }
}

/** The + and − pins of parts say where they are to be connected. */
const plus = (name: string, to = "5V"): string => `+ (${name}): connect to ${to}`;
const minus = (name = "GND"): string => `− (${name}): connect to GND`;
/** Parts that work from 3.3 V as well as from 5 V. */
const EITHER = "5V or 3V3";

const POLES: Record<string, string> = { "+": "+ (positive)", "-": "− (negative)" };
const TWO_ENDS: Record<string, string> = { "1": "Terminal 1", "2": "Terminal 2" };
const THROWS: Record<string, string> = { common: "Common", "1": "Throw 1", "2": "Throw 2" };

const BY_KIND: Record<string, Record<string, string>> = {
  led: { A: "+ (A, anode): the longer, folded leg", K: "− (K, cathode): the shorter, straight leg" },
  diode: { A: "+ (A, anode)", K: "− (K, cathode): the striped end" },
  "rgb-led": { R: "+ of red", G: "+ of green", B: "+ of blue", K: "− (K, common cathode): connect to GND" },
  npn: { E: "Emitter", B: "Base", C: "Collector" },
  pnp: { E: "Emitter", B: "Base", C: "Collector" },
  "battery-9v": POLES,
  "rgb-led-2pin": { A: "+ (A, anode): the longer, folded leg", K: "− (K, cathode): the shorter, straight leg" },
  "cell-aa": POLES,
  "cell-18650": POLES,
  "power-bank-5v": { "+": "+ (5 V)", "-": "− (GND)" },
  "dc-supply": POLES,
  capacitor: POLES,
  buzzer: POLES,
  resistor: TWO_ENDS,
  thermistor: TWO_ENDS,
  ldr: TWO_ENDS,
  "dc-motor": TWO_ENDS,
  "push-button-2pin": TWO_ENDS,
  "switch-spst": TWO_ENDS,
  potentiometer: { "1": "End 1", wiper: "Wiper (middle)", "2": "End 2" },
  "push-button": { "1a": "Side 1", "1b": "Side 1", "2a": "Side 2", "2b": "Side 2" },
  "slide-switch": THROWS,
  "switch-spdt": THROWS,
  "switch-dpdt": { ca: "Common, pole A", "1a": "Throw 1, pole A", "2a": "Throw 2, pole A", cb: "Common, pole B", "1b": "Throw 1, pole B", "2b": "Throw 2, pole B" },
  servo: { GND: minus("GND, brown wire"), "V+": plus("V+, red wire"), SIG: "Signal (orange wire)" },
  relay: { VCC: plus("VCC"), GND: minus(), IN: "Control input" },
  "hc-sr04": { VCC: plus("VCC"), TRIG: "Trigger input", ECHO: "Echo output", GND: minus() },
  dht11: { VCC: plus("VCC", EITHER), DATA: "Data", NC: "Not connected", GND: minus() },
  pir: { VCC: plus("VCC"), OUT: "Output (high on motion)", GND: minus() },
  "ir-obstacle": { VCC: plus("VCC", EITHER), GND: minus(), OUT: "Output: LOW when an object is detected" },
  "lcd-i2c": { VCC: plus("VCC"), GND: minus() },
  "oled-ssd1306": { VCC: plus("VCC", EITHER), GND: minus() },
  "capacitor-ceramic": TWO_ENDS,
  crystal: TWO_ENDS,
  "crystal-caps": { X1: "Crystal leg: to XTAL1", X2: "Crystal leg: to XTAL2", GND: `${minus()} (both 22 pF capacitors)` },
  "lcd-16x2": {
    VSS: `Pin 1 · ${minus("VSS")}`,
    VDD: `Pin 2 · ${plus("VDD")}`,
    V0: "Pin 3 · Contrast (potentiometer wiper; near 0 V = dark text)",
    RS: "Pin 4 · Register select (0 = command, 1 = character)",
    RW: "Pin 5 · Read/Write (connect to GND to write)",
    E: "Pin 6 · Enable (data is taken when E goes low)",
    D0: "Pin 7 · Data 0 (not used in 4-bit mode)",
    D1: "Pin 8 · Data 1 (not used in 4-bit mode)",
    D2: "Pin 9 · Data 2 (not used in 4-bit mode)",
    D3: "Pin 10 · Data 3 (not used in 4-bit mode)",
    D4: "Pin 11 · Data 4",
    D5: "Pin 12 · Data 5",
    D6: "Pin 13 · Data 6",
    D7: "Pin 14 · Data 7",
    A: "Pin 15 · + of the backlight: connect to 5V",
    K: "Pin 16 · − of the backlight: connect to GND",
  },
  "74hc595": {
    VCC: plus("VCC", EITHER),
    GND: minus(),
    DS: "Serial data in",
    OE: "Output enable (active low)",
    STCP: "Latch clock",
    SHCP: "Shift clock",
    MR: "Reset (active low)",
    Q7S: "Serial out, to the next chip",
  },
};

const COMMON: Record<string, string> = {
  GND: "− (GND): for the − pins of parts",
  "5V": "+ (5V): for the + pins of parts",
  "3V3": "+ (3V3): 3.3 V for the + pins of 3.3 V parts",
  VIN: "+ (VIN): power input for the board, 7–12 V",
  VBUS: "+ (VBUS): 5 V from USB for the + pins of 5 V parts",
  VSYS: "+ (VSYS): power input for the board, 1.8–5.5 V",
  RESET: "Reset (active low)",
  RST: "Reset (active low)",
  EN: "Enable (reset)",
  AREF: "Analog reference",
  IOREF: "I/O voltage reference",
  ADC_VREF: "ADC reference",
  "3V3_EN": "3.3 V regulator enable",
  RUN: "Run (pull low to reset)",
  SDA: "I2C data (SDA)",
  SCL: "I2C clock (SCL)",
  COM: "Common",
  DP: "Decimal point",
};

const ARDUINO_PWM = new Set([3, 5, 6, 9, 10, 11]);

/** Pin numbers and special jobs of the 8051's 40-pin DIP. */
const MCS51_PINS: Record<string, string> = {
  VCC: `Pin 40 · ${plus("VCC")}`,
  GND: `Pin 20 · ${minus()}`,
  RST: "Pin 9 · Reset (high = reset; 10 µF to VCC and 8.2 kΩ to GND)",
  XTAL1: "Pin 19 · Crystal (22 pF to GND)",
  XTAL2: "Pin 18 · Crystal (22 pF to GND)",
  EA: "Pin 31 · EA/VPP: connect to +5 V to run the program in the chip's flash",
  ALE: "Pin 30 · ALE (address latch, for external memory)",
  PSEN: "Pin 29 · PSEN (external program memory)",
  "P3.0": "Pin 10 · P3.0 / RXD (serial in)",
  "P3.1": "Pin 11 · P3.1 / TXD (serial out)",
  "P3.2": "Pin 12 · P3.2 / INT0 (external interrupt 0)",
  "P3.3": "Pin 13 · P3.3 / INT1 (external interrupt 1)",
  "P3.4": "Pin 14 · P3.4 / T0 (counter 0 input)",
  "P3.5": "Pin 15 · P3.5 / T1 (counter 1 input)",
  "P3.6": "Pin 16 · P3.6 / WR",
  "P3.7": "Pin 17 · P3.7 / RD",
};

function mcs51Pin(def: PartDef, pin: string): string {
  const own = MCS51_PINS[pin];
  if (own) return own;
  const m = /^P(\d)\.(\d)$/.exec(pin);
  if (!m) return pin;
  const port = Number(m[1]);
  const bit = Number(m[2]);
  const number = port === 1 ? 1 + bit : port === 0 ? 39 - bit : port === 2 ? 21 + bit : 10 + bit;
  const extra =
    port === 0
      ? " (open drain: needs a 10 kΩ pull-up resistor to give a 1)"
      : def.kind.endsWith("52") && port === 1 && bit < 2
        ? bit === 0
          ? " / T2 (counter 2 input)"
          : " / T2EX (Timer 2 capture)"
        : "";
  return `Pin ${number} · Port ${port} bit ${bit}${extra}`;
}

/** Pin number of a chip pin from its place: pin 1 is bottom left, the
 *  numbers run along the bottom row and back along the top row. */
function dipNumber(def: PartDef, pin: string): number {
  const at = def.pins.find((p) => p.name === pin);
  if (!at) return 0;
  const bottomY = Math.max(...def.pins.map((p) => p.y));
  const bottom = def.pins.filter((p) => p.y === bottomY).sort((a, b) => a.x - b.x);
  const top = def.pins.filter((p) => p.y !== bottomY).sort((a, b) => a.x - b.x);
  const i = bottom.indexOf(at);
  return i >= 0 ? i + 1 : def.pins.length - top.indexOf(at);
}

/** What the special pins of the ATmega chips do. */
const AVR_CHIP_POWER: Record<string, string> = {
  VCC: plus("VCC"),
  GND: minus(),
  AVCC: `${plus("AVCC")} (feeds the ADC, and port A on the ATmega16/32)`,
  AREF: "ADC reference: leave open, or 100 nF to ground",
  RESET: "RESET: LOW resets the chip (pull-up inside; a button to ground resets it)",
  XTAL1: "Crystal (22 pF to ground)",
  XTAL2: "Crystal (22 pF to ground)",
  PEN: "Programming enable: leave open",
};

/** Second functions of the port pins, by chip. */
const AVR_CHIP_ALT: Record<string, Record<string, string>> = {
  atmega8: {
    PB1: "OC1A (PWM)", PB2: "OC1B (PWM) / SS", PB3: "MOSI / OC2 (PWM)", PB4: "MISO", PB5: "SCK",
    PB6: "XTAL1 (crystal, 22 pF to ground)", PB7: "XTAL2 (crystal, 22 pF to ground)",
    PC4: "ADC4 / SDA (I2C)", PC5: "ADC5 / SCL (I2C)", PD0: "RXD (serial in)", PD1: "TXD (serial out)",
    PD2: "INT0", PD3: "INT1", PD4: "T0", PD5: "T1",
  },
  atmega16: {
    PB0: "T0", PB1: "T1", PB2: "INT2", PB3: "OC0 (PWM)", PB4: "SS", PB5: "MOSI", PB6: "MISO", PB7: "SCK",
    PC0: "SCL (I2C)", PC1: "SDA (I2C)", PD0: "RXD (serial in)", PD1: "TXD (serial out)", PD2: "INT0", PD3: "INT1",
    PD4: "OC1B (PWM)", PD5: "OC1A (PWM)", PD6: "ICP1", PD7: "OC2 (PWM)",
  },
  atmega128: {
    PE0: "RXD0 (Serial in)", PE1: "TXD0 (Serial out)", PE3: "OC3A (PWM)", PE4: "OC3B (PWM) / INT4", PE5: "OC3C (PWM) / INT5",
    PE6: "INT6", PE7: "INT7", PB0: "SS", PB1: "SCK", PB2: "MOSI", PB3: "MISO", PB4: "OC0 (PWM)", PB5: "OC1A (PWM)",
    PB6: "OC1B (PWM)", PB7: "OC1C / OC2 (PWM)", PD0: "SCL (I2C) / INT0", PD1: "SDA (I2C) / INT1",
    PD2: "RXD1 (Serial1 in) / INT2", PD3: "TXD1 (Serial1 out) / INT3",
  },
};
AVR_CHIP_ALT.atmega32 = AVR_CHIP_ALT.atmega16 ?? {};

/** Arduino pin number of a port pin with MiniCore, MightyCore or MegaCore. */
function avrChipArduino(kind: string, port: string, bit: number): string {
  if (kind === "atmega8") {
    if (port === "D") return `D${bit}`;
    if (port === "B") return bit < 6 ? `D${8 + bit}` : `D${14 + bit}`;
    return `A${bit}`;
  }
  if (kind === "atmega128") {
    const start: Record<string, number> = { E: 0, B: 8, D: 18, C: 28, F: 45 };
    if (port === "A") return `D${44 - bit}`;
    if (port === "F") return `A${bit} (D${45 + bit})`;
    if (port === "G") return `D${[26, 27, 36, 16, 17][bit] ?? 0}`;
    return `D${(start[port] ?? 0) + bit}`;
  }
  const start: Record<string, number> = { B: 0, D: 8, C: 16, A: 24 };
  const d = (start[port] ?? 0) + bit;
  return port === "A" ? `A${bit} (D${d})` : `D${d}`;
}

function avrChipPin(def: PartDef, pin: string): string {
  const n = dipNumber(def, pin);
  const base = pin.replace(/\.\d+$/, "");
  const power = AVR_CHIP_POWER[base];
  if (power) return `Pin ${n} · ${power}`;
  const m = /^P([A-G])(\d)$/.exec(pin);
  if (!m) return `Pin ${n} · ${pin}`;
  const port = m[1] ?? "B";
  const bit = Number(m[2]);
  const adcPort = def.kind === "atmega8" ? "C" : def.kind === "atmega128" ? "F" : "A";
  let alt = AVR_CHIP_ALT[def.kind]?.[pin] ?? "";
  if (port === adcPort && !alt.startsWith("ADC")) alt = alt ? `ADC${bit} / ${alt}` : `ADC${bit} (analog input)`;
  return `Pin ${n} · ${pin}${alt ? ` / ${alt}` : ""} · Arduino ${avrChipArduino(def.kind, port, bit)}`;
}

const DEV_AVR: Record<string, string> = { "dev-atmega8": "atmega8", "dev-atmega16": "atmega16", "dev-atmega128": "atmega128" };

/** Pin names on a development board's headers. */
function devBoardPin(def: PartDef, pin: string): string {
  const base = pin.replace(/\.\d+$/, "");
  if (base === "5V") return `${COMMON["5V"]} (from USB while simulating)`;
  if (base === "GND") return COMMON.GND ?? base;
  if (def.kind === "dev-8051") {
    if (base === "RST") return "Reset (pin 9): the reset button pulls it to +5 V";
    return mcs51Pin({ ...def, kind: "at89s52" }, pin);
  }
  const chip = DEV_AVR[def.kind] ?? "atmega16";
  if (base === "RESET") return "Reset: LOW resets the chip (10 kΩ pull-up and button on board)";
  const m = /^P([A-G])(\d)$/.exec(pin);
  if (!m) return pin;
  const port = m[1] ?? "B";
  const bit = Number(m[2]);
  const adcPort = chip === "atmega8" ? "C" : chip === "atmega128" ? "F" : "A";
  let alt = AVR_CHIP_ALT[chip]?.[pin] ?? "";
  if (port === adcPort && !alt.startsWith("ADC")) alt = alt ? `ADC${bit} / ${alt}` : `ADC${bit} (analog input)`;
  return `${pin}${alt ? ` / ${alt}` : ""} · Arduino ${avrChipArduino(chip, port, bit)}`;
}

/** The name printed at a pin: "GND" for "GND.2". */
export const shortPin = (pin: string): string => pin.replace(/\.\d+$/, "").replace(/^-$/, "−");

/** The full name of a pin for a line of text, always with its printed name:
 *  "+ (VCC): connect to 5V", "TRIG: Trigger input". */
export function pinText(def: PartDef, pin: string): string {
  const [name, title] = [shortPin(pin), pinTitle(def, pin)];
  return title.startsWith(name) || title.includes(`(${name})`) || title.includes(`(${name},`) ? title : `${name}: ${title}`;
}

/** The full name of a pin where its printed name already stands beside it. */
export function pinNote(def: PartDef, pin: string): string {
  const name = shortPin(pin);
  return pinTitle(def, pin).replace(` (${name})`, "").replace(`(${name}, `, "(");
}

/** The full name of a pin, such as "+ (VCC): connect to 5V" or "Digital pin 13 · built-in LED". */
export function pinTitle(def: PartDef, pin: string): string {
  if (def.category === "chips" && def.kind.startsWith("at89")) return mcs51Pin(def, pin);
  if (def.category === "chips" && def.kind.startsWith("atmega")) return avrChipPin(def, pin);
  if (def.kind.startsWith("dev-")) return devBoardPin(def, pin);
  const name = pin.replace(/\.\d+$/, "");
  const own = BY_KIND[def.kind]?.[pin] ?? BY_KIND[def.kind]?.[name];
  if (own) return own;
  if (def.kind === "arduino-mega") {
    const d = /^D(\d+)$/.exec(name);
    if (d) {
      const n = Number(d[1]);
      const serial: Record<number, string> = {
        0: "Serial RX0", 1: "Serial TX0", 14: "Serial3 TX3", 15: "Serial3 RX3",
        16: "Serial2 TX2", 17: "Serial2 RX2", 18: "Serial1 TX1", 19: "Serial1 RX1",
      };
      const irq: Record<number, number> = { 2: 0, 3: 1, 21: 2, 20: 3, 19: 4, 18: 5 };
      const other: Record<number, string> = { 20: "I2C SDA", 21: "I2C SCL", 50: "SPI MISO", 51: "SPI MOSI", 52: "SPI SCK", 53: "SPI SS" };
      const extra = [
        (n >= 2 && n <= 13) || (n >= 44 && n <= 46) ? "PWM" : "",
        n === 13 ? "built-in LED L" : "",
        serial[n] ?? "",
        irq[n] !== undefined ? `interrupt ${irq[n]}` : "",
        other[n] ?? "",
      ]
        .filter(Boolean)
        .join(", ");
      return `Digital pin ${n}${extra ? ` (${extra})` : ""}`;
    }
    const a = /^A(\d+)$/.exec(name);
    if (a) return `Analog input A${a[1]} (also digital pin ${54 + Number(a[1])})`;
  }
  if (def.kind.startsWith("arduino")) {
    const d = /^D(\d+)$/.exec(name);
    if (d) {
      const n = Number(d[1]);
      const extra = [ARDUINO_PWM.has(n) ? "PWM" : "", n === 13 ? "built-in LED L" : "", n === 0 ? "Serial RX" : "", n === 1 ? "Serial TX" : "", n === 2 || n === 3 ? `interrupt ${n - 2}` : ""]
        .filter(Boolean)
        .join(", ");
      return `Digital pin ${n}${extra ? ` (${extra})` : ""}`;
    }
    const a = /^A(\d+)$/.exec(name);
    if (a) {
      const n = Number(a[1]);
      return `Analog input A${n}${n === 4 ? " (I2C SDA)" : n === 5 ? " (I2C SCL)" : n > 5 ? ", analog only" : ""}`;
    }
  }
  if (def.kind === "pico-w") {
    const g = /^GP(\d+)$/.exec(name);
    if (g) return `GPIO ${g[1]}${Number(g[1]) >= 26 ? ` (ADC ${Number(g[1]) - 26})` : ""}`;
  }
  if ((def.kind === "seven-segment" || def.kind === "seven-segment-ca") && /^([A-G]|DP)$/.test(name)) return name === "DP" ? "Decimal point" : `Segment ${name}`;
  if (def.kind === "seven-segment" && name.startsWith("COM")) return "− (COM, common cathode): connect to GND";
  if (def.kind === "seven-segment-ca" && name.startsWith("COM")) return plus("COM, common anode", EITHER);
  if (def.kind === "74hc595" && /^Q\d$/.test(name)) return `Output ${name}`;
  if (def.kind === "esp32-devkit" && /^D\d+$/.test(name)) return `GPIO ${name.slice(1)}`;
  // These boards get their power from USB, and give its 5 V on this pin.
  if (def.kind.startsWith("esp") && name === "VIN") return "+ (VIN): 5 V from USB for the + pins of 5 V parts";
  if (def.category === "boards" && /^D\d+$/.test(name)) return `Pin ${name}`;
  return COMMON[name] ?? name;
}
