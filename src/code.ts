// The program of each board, written in the Code tab. The code is kept in the
// board's settings ("code" and "codeLang"); the program the simulator runs is
// made from it when the simulation starts.
import {
  AVR_BOARDS,
  AVR_KINDS,
  ESP_BOARDS,
  MCS51_KINDS,
  PROGRAM_BOARDS,
  PY_BOARDS,
  chipKind,
  type PlacedPart,
} from "./api";

/** The languages a board can be programmed in. */
export type CodeLang = "cpp" | "avrc" | "c51" | "asm51" | "python";

export const LANG_NAMES: Record<CodeLang, string> = {
  cpp: "Arduino C++",
  avrc: "AVR C (avr-gcc)",
  c51: "8051 C (Keil style)",
  asm51: "8051 Assembly",
  python: "MicroPython",
};

/** Languages a board kind accepts; the first one is the normal choice. */
export function langsFor(kind: string): CodeLang[] {
  if (PY_BOARDS.has(kind)) return ["python"];
  if (ESP_BOARDS.has(kind)) return ["cpp", "python"];
  if (MCS51_KINDS.has(kind)) return ["c51", "asm51"];
  if (AVR_KINDS.has(kind)) return ["cpp", "avrc"];
  if (AVR_BOARDS.has(kind)) return ["cpp"];
  return [];
}

export const runsCode = (kind: string): boolean => PROGRAM_BOARDS.has(kind);

/** The language a board's code is written in. */
export function langOf(p: PlacedPart): CodeLang {
  const langs = langsFor(p.kind);
  const l = p.props.codeLang as CodeLang | undefined;
  return l && langs.includes(l) ? l : (langs[0] ?? "cpp");
}

/** True if the simulator can build this board's code: Arduino C++ and AVR C on AVR chips, Arduino C++ on the ESP boards, C and assembly on the 8051. */
export function canBuild(p: PlacedPart): boolean {
  const l = langOf(p);
  if (ESP_BOARDS.has(p.kind)) return l === "cpp";
  if (MCS51_KINDS.has(p.kind)) return l === "c51" || l === "asm51";
  return (AVR_BOARDS.has(p.kind) || AVR_KINDS.has(p.kind)) && (l === "cpp" || l === "avrc");
}

/** Languages that need a compiler before they run. */
export const isCompiled = (l: CodeLang): boolean => l !== "python";

/** The code shown for a board that has no code yet. */
export function template(p: PlacedPart, lang: CodeLang): string {
  switch (lang) {
    case "python":
      return p.kind === "pico-w"
        ? `from machine import Pin\nimport time\n\nled = Pin("LED", Pin.OUT)\n\nwhile True:\n    led.toggle()\n    print("LED is", "on" if led.value() else "off")\n    time.sleep(0.5)\n`
        : `from machine import Pin\nimport time\n\nled = Pin(2, Pin.OUT)\n\nwhile True:\n    led.value(not led.value())\n    print("LED is", "on" if led.value() else "off")\n    time.sleep(0.5)\n`;
    case "cpp": {
      const led = ESP_BOARDS.has(p.kind) ? "2" : "LED_BUILTIN";
      return `void setup() {\n  Serial.begin(9600);\n  pinMode(${led}, OUTPUT);\n}\n\nvoid loop() {\n  digitalWrite(${led}, HIGH);\n  Serial.println("LED on");\n  delay(500);\n  digitalWrite(${led}, LOW);\n  Serial.println("LED off");\n  delay(500);\n}\n`;
    }
    case "avrc":
      return `#define F_CPU 16000000UL\n#include <avr/io.h>\n#include <util/delay.h>\n\nint main(void) {\n  DDRB |= (1 << PB0);      // PB0 as output\n  while (1) {\n    PORTB ^= (1 << PB0);   // toggle the LED\n    _delay_ms(500);\n  }\n}\n`;
    case "c51":
      return `#include <reg51.h>\n\nsbit LED = P1^0;\n\nvoid delay_ms(unsigned int ms) {\n  unsigned int i, j;\n  for (i = 0; i < ms; i++)\n    for (j = 0; j < 120; j++);\n}\n\nvoid main(void) {\n  while (1) {\n    LED = 0;\n    delay_ms(500);\n    LED = 1;\n    delay_ms(500);\n  }\n}\n`;
    case "asm51":
      return `        ORG 0000H\nMAIN:   CPL P1.0            ; toggle the LED on P1.0\n        ACALL DELAY\n        SJMP MAIN\n\nDELAY:  MOV R6, #250\nD1:     MOV R7, #250\nD2:     DJNZ R7, D2\n        DJNZ R6, D1\n        RET\n        END\n`;
  }
}

/** A short hash of a program's code, to tell whether the built program is up to date.
 *  FNV-1a over the UTF-8 bytes of "lang\ncode"; the same as code_hash in vra-core. */
export function codeHash(lang: CodeLang, code: string): string {
  let h = 0x811c9dc5;
  for (const b of new TextEncoder().encode(`${lang}\n${code}`)) {
    h ^= b;
    h = Math.imul(h, 0x01000193) >>> 0;
  }
  return h.toString(16).padStart(8, "0");
}

/** One line of help shown above the editor. */
export function hint(p: PlacedPart, lang: CodeLang): string {
  const chip = chipKind(p);
  if (lang === "python") {
    if (p.kind === "pico-w") return 'MicroPython, as in Thonny. The on-board LED is Pin("LED"). print() text appears in the Shell below.';
    if (p.kind === "esp8266-nodemcu")
      return "MicroPython. Use GPIO numbers: D1 = 5, D2 = 4, D5 = 14, D6 = 12, D7 = 13. The blue LED is GPIO 2 and lights when LOW. I2C(sda=Pin(4), scl=Pin(5)).";
    return "MicroPython. The blue on-board LED is GPIO 2 (Pin(2)). ADC works on GPIO 32 to 39.";
  }
  if (lang === "cpp") {
    if (p.kind === "esp8266-nodemcu") return "Arduino C++. Use GPIO numbers: D1 = 5, D2 = 4, D5 = 14, D6 = 12, D7 = 13. The blue LED is GPIO 2 and lights when LOW.";
    if (p.kind === "esp32-devkit") return "Arduino C++. The blue on-board LED is GPIO 2. analogRead works on GPIO 32 to 39.";
    if (p.kind === "arduino-mega") return "Arduino C++. Serial1, Serial2 and Serial3 lines appear in the Serial Monitor marked [Serial1], [Serial2] and [Serial3].";
    if (AVR_BOARDS.has(p.kind)) return "Arduino C++, as in the Arduino IDE. Serial.print text appears in the Serial Monitor below.";
    return `Arduino C++ for the ${chip.toUpperCase().replace("ATMEGA", "ATmega")}. Use the same clock as set in the Inspector.`;
  }
  if (lang === "avrc") return `Plain C for the ${chip.toUpperCase().replace("ATMEGA", "ATmega")}, as in Microchip Studio. Set F_CPU to the clock chosen in the Inspector.`;
  if (lang === "c51") return "8051 C, as in Keil µVision (reg51.h, sbit, interrupt). SBUF and printf text appear in the Serial Monitor (set TI = 1 before the first printf).";
  return "8051 assembly, as in Keil A51 (ORG, EQU, BIT, DB, END, labels, P1.0 bits and ; comments).";
}

/** File name shown for the code, as the IDE would save it. */
export function fileName(lang: CodeLang): string {
  return lang === "python" ? "main.py" : lang === "cpp" ? "sketch.ino" : lang === "asm51" ? "main.a51" : "main.c";
}

/** The code a board runs: what the student wrote, else the starting program.
 *  Null for a board that only has a program from an older version (no code). */
export function effectiveCode(p: PlacedPart): string | null {
  if (p.props.code !== undefined) return p.props.code;
  const start = template(p, langOf(p));
  // A program built from the starting code still has that code.
  if (p.props.program && p.props.programOf !== codeHash(langOf(p), start)) return null;
  return start;
}

/** Makes each board's program from its code before the simulation starts.
 *  MicroPython runs as written. Returns the boards whose compiled program is
 *  missing or older than their code. Changes only derived settings, so the
 *  project is not marked as changed. */
export function prepareCode(parts: PlacedPart[]): PlacedPart[] {
  const stale: PlacedPart[] = [];
  for (const b of parts) {
    if (!runsCode(b.kind)) continue;
    const code = effectiveCode(b);
    if (code === null) continue;
    // Keep the starting code with the board, so it stays in the Code tab
    // after the program is built from it.
    if (b.props.code === undefined) b.props.code = code;
    const lang = langOf(b);
    if (lang === "python") {
      if (code.trim()) {
        b.props.program = code;
        b.props.programName = "main.py";
        b.props.programBytes = String(new TextEncoder().encode(code).length);
        b.props.programOf = codeHash(lang, code);
      } else {
        for (const k of ["program", "programName", "programBytes", "programOf"]) delete b.props[k];
      }
      continue;
    }
    if (b.props.program && b.props.programOf === codeHash(lang, code)) continue;
    // A MicroPython program left from before the language was changed cannot run as C.
    if (b.props.programName === "main.py") {
      for (const k of ["program", "programName", "programBytes", "programOf"]) delete b.props[k];
    }
    if (code.trim()) stale.push(b);
  }
  return stale;
}
