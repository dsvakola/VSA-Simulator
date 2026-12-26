// The words the code editor knows: what it suggests while the student types,
// and what it says when the mouse rests on one. For each language: the word,
// how it is used, and what it does.
import type { CodeLang } from "../code";

export interface Word {
  label: string;
  type: "function" | "constant" | "type" | "keyword" | "variable" | "method" | "class";
  /** How it is written, such as "digitalWrite(pin, value)". */
  use?: string;
  /** What it does, in a sentence. */
  info: string;
  /** What is put in the code; ${name} are the places to fill in. */
  snippet?: string;
}

type Row = [label: string, use: string, info: string, snippet?: string];
const list = (type: Word["type"], rows: Row[]): Word[] =>
  rows.map(([label, use, info, snippet]) => ({ label, type, info, ...(use ? { use } : {}), ...(snippet ? { snippet } : {}) }));

const C_KEYWORDS = list("keyword", [
  ["if", "if (condition) { … }", "Runs the lines in the braces only if the condition is true.", "if (${condition}) {\n  ${}\n}"],
  ["else", "else { … }", "Runs when the condition of the if before it is false.", "else {\n  ${}\n}"],
  ["for", "for (int i = 0; i < 10; i++) { … }", "Repeats the lines in the braces, counting with a variable.", "for (int ${i} = 0; ${i} < ${10}; ${i}++) {\n  ${}\n}"],
  ["while", "while (condition) { … }", "Repeats the lines in the braces as long as the condition is true.", "while (${condition}) {\n  ${}\n}"],
  ["switch", "switch (value) { case 1: … }", "Chooses between several values.", "switch (${value}) {\n  case ${1}:\n    ${}\n    break;\n  default:\n    break;\n}"],
  ["break", "break;", "Leaves a loop or a switch."],
  ["return", "return value;", "Ends a function and gives back a value."],
  ["const", "const int led = 13;", "Marks a value that never changes."],
]);
const C_TYPES = list("type", [
  ["int", "int x = 0;", "A whole number."],
  ["long", "long x = 0;", "A big whole number (up to about 2 thousand million)."],
  ["float", "float x = 0.5;", "A number with a decimal point."],
  ["char", "char c = 'A';", "One character."],
  ["void", "void name() { … }", "Used for a function that gives back no value."],
  ["unsigned", "unsigned int x = 0;", "A whole number that is never below zero."],
]);

const ARDUINO: Word[] = [
  ...list("function", [
    ["setup", "void setup() { … }", "Runs once when the board starts.", "void setup() {\n  ${}\n}"],
    ["loop", "void loop() { … }", "Runs again and again after setup.", "void loop() {\n  ${}\n}"],
    ["pinMode", "pinMode(pin, mode)", "Makes a pin an OUTPUT (LED, buzzer) or an INPUT (button, sensor). INPUT_PULLUP is an input that reads HIGH until a button joins it to GND.", "pinMode(${pin}, ${OUTPUT});"],
    ["digitalWrite", "digitalWrite(pin, value)", "Switches a pin on (HIGH) or off (LOW).", "digitalWrite(${pin}, ${HIGH});"],
    ["digitalRead", "digitalRead(pin)", "Reads a pin: HIGH or LOW.", "digitalRead(${pin})"],
    ["analogRead", "analogRead(pin)", "Reads the voltage on an analog pin (A0 …) as a number: 0 to 1023 on the Arduino boards, 0 to 4095 on the ESP32.", "analogRead(${A0})"],
    ["analogWrite", "analogWrite(pin, value)", "Gives a PWM pin (marked ~) a strength from 0 (off) to 255 (fully on).", "analogWrite(${pin}, ${128});"],
    ["delay", "delay(milliseconds)", "Waits. 1000 is one second.", "delay(${1000});"],
    ["delayMicroseconds", "delayMicroseconds(microseconds)", "Waits a very short time. 1000 is one millisecond.", "delayMicroseconds(${10});"],
    ["millis", "millis()", "The milliseconds since the program started.", "millis()"],
    ["micros", "micros()", "The microseconds since the program started.", "micros()"],
    ["tone", "tone(pin, frequency)", "Plays a tone on a pin, for example 440 Hz.", "tone(${pin}, ${440});"],
    ["noTone", "noTone(pin)", "Stops the tone on a pin.", "noTone(${pin});"],
    ["pulseIn", "pulseIn(pin, value)", "Measures how long a pin stays HIGH or LOW, in microseconds.", "pulseIn(${pin}, ${HIGH})"],
    ["map", "map(value, fromLow, fromHigh, toLow, toHigh)", "Changes a number from one range to another, for example 0-1023 to 0-255.", "map(${value}, 0, 1023, 0, 255)"],
    ["constrain", "constrain(value, low, high)", "Keeps a number between two limits.", "constrain(${value}, ${0}, ${255})"],
    ["random", "random(from, to)", "A random whole number, from the first number up to one less than the second.", "random(${1}, ${7})"],
    ["randomSeed", "randomSeed(number)", "Starts the random numbers at a different place each time.", "randomSeed(analogRead(${A0}));"],
    ["attachInterrupt", "attachInterrupt(digitalPinToInterrupt(pin), function, mode)", "Calls a function at once when a pin changes.", "attachInterrupt(digitalPinToInterrupt(${2}), ${name}, ${FALLING});"],
    ["shiftOut", "shiftOut(dataPin, clockPin, order, value)", "Sends 8 bits to a shift register such as the 74HC595.", "shiftOut(${dataPin}, ${clockPin}, MSBFIRST, ${value});"],
    ["min", "min(a, b)", "The smaller of two numbers."],
    ["max", "max(a, b)", "The larger of two numbers."],
    ["abs", "abs(x)", "A number without its minus sign."],
    ["pow", "pow(base, exponent)", "A number raised to a power."],
    ["sqrt", "sqrt(x)", "The square root of a number."],
  ]),
  ...list("variable", [["Serial", "Serial.begin(9600);", "The Serial Monitor: Serial.begin(9600) in setup, then Serial.println(…)."]]),
  ...list("constant", [
    ["HIGH", "", "On: 5 V (3.3 V on the ESP boards)."],
    ["LOW", "", "Off: 0 V."],
    ["OUTPUT", "", "For pinMode: the pin gives a voltage."],
    ["INPUT", "", "For pinMode: the pin reads a voltage."],
    ["INPUT_PULLUP", "", "For pinMode: an input that reads HIGH until it is joined to GND. Use it for a button between the pin and GND."],
    ["LED_BUILTIN", "", "The pin of the LED on the board (13 on the Uno)."],
    ["true", "", "Yes."],
    ["false", "", "No."],
    ["FALLING", "", "For attachInterrupt: when the pin goes from HIGH to LOW."],
    ["RISING", "", "For attachInterrupt: when the pin goes from LOW to HIGH."],
    ["CHANGE", "", "For attachInterrupt: whenever the pin changes."],
  ]),
  ...list("type", [
    ["bool", "bool on = false;", "True or false."],
    ["byte", "byte x = 0;", "A whole number from 0 to 255."],
    ["String", "String text = \"Hello\";", "A piece of text."],
  ]),
  ...list("class", [
    ["Servo", "Servo motor;", "A servo motor. Needs #include <Servo.h> at the top.", "Servo ${motor};"],
    ["LiquidCrystal_I2C", "LiquidCrystal_I2C lcd(0x27, 16, 2);", "An LCD with 4 wires. Needs #include <LiquidCrystal_I2C.h> at the top.", "LiquidCrystal_I2C ${lcd}(0x27, 16, 2);"],
    ["LiquidCrystal", "LiquidCrystal lcd(rs, e, d4, d5, d6, d7);", "An LCD with parallel wires. Needs #include <LiquidCrystal.h> at the top.", "LiquidCrystal ${lcd}(12, 11, 5, 4, 3, 2);"],
    ["DHT", "DHT dht(pin, DHT11);", "A temperature and humidity sensor. Needs #include <DHT.h> at the top.", "DHT ${dht}(${2}, DHT11);"],
  ]),
];
const LIBRARIES = ["Servo.h", "Wire.h", "LiquidCrystal.h", "LiquidCrystal_I2C.h", "DHT.h", "Adafruit_GFX.h", "Adafruit_SSD1306.h", "SPI.h", "EEPROM.h"];

const AVR_C: Word[] = [
  ...list("function", [
    ["main", "int main(void) { … }", "The program starts here.", "int main(void) {\n  ${}\n  while (1) {\n  }\n}"],
    ["_delay_ms", "_delay_ms(milliseconds)", "Waits. Needs F_CPU and <util/delay.h>.", "_delay_ms(${500});"],
    ["_delay_us", "_delay_us(microseconds)", "Waits a very short time.", "_delay_us(${10});"],
    ["ISR", "ISR(TIMER0_OVF_vect) { … }", "Runs when an interrupt happens. Needs <avr/interrupt.h> and sei().", "ISR(${TIMER0_OVF_vect}) {\n  ${}\n}"],
    ["sei", "sei();", "Allows interrupts.", "sei();"],
    ["cli", "cli();", "Stops interrupts.", "cli();"],
    ["_BV", "_BV(bit)", "A number with only this bit set, the same as (1 << bit)."],
  ]),
  ...["A", "B", "C", "D"].flatMap((p) =>
    list("constant", [
      [`DDR${p}`, `DDR${p} |= (1 << P${p}0);`, `Sets which pins of port ${p} are outputs (1) and inputs (0).`],
      [`PORT${p}`, `PORT${p} |= (1 << P${p}0);`, `Switches the pins of port ${p} on and off; for an input, switches its pull-up on.`],
      [`PIN${p}`, `if (PIN${p} & (1 << P${p}0))`, `Reads the pins of port ${p}.`],
    ]),
  ),
  ...list("type", [
    ["uint8_t", "uint8_t x = 0;", "A whole number from 0 to 255."],
    ["uint16_t", "uint16_t x = 0;", "A whole number from 0 to 65535."],
  ]),
];

const C51: Word[] = [
  ...list("function", [
    ["main", "void main(void) { … }", "The program starts here.", "void main(void) {\n  while (1) {\n    ${}\n  }\n}"],
    ["delay_ms", "void delay_ms(unsigned int ms) { … }", "A function that waits about this many milliseconds (at 11.0592 MHz).", "void delay_ms(unsigned int ms) {\n  unsigned int i, j;\n  for (i = 0; i < ms; i++)\n    for (j = 0; j < 120; j++);\n}\n"],
    ["interrupt", "void timer0(void) interrupt 1 { … }", "Marks a function that runs when an interrupt happens: 0 = INT0, 1 = Timer 0, 2 = INT1, 3 = Timer 1, 4 = serial.", "interrupt ${1}"],
  ]),
  ...list("keyword", [
    ["sbit", "sbit LED = P1^0;", "Gives a name to one pin of a port.", "sbit ${LED} = P1^${0};"],
    ["bit", "bit flag = 0;", "A value of 0 or 1."],
    ["code", "unsigned char code table[] = { … };", "Keeps a table in the program memory."],
  ]),
  ...["0", "1", "2", "3"].flatMap((n) => list("constant", [[`P${n}`, `P${n} = 0xFF;`, `The 8 pins of port ${n}.`]])),
  ...list("constant", [
    ["TMOD", "TMOD = 0x01;", "How the timers work. 0x01: Timer 0 with 16 bits. 0x20: Timer 1 for the serial speed."],
    ["TH0", "TH0 = 0x4C;", "The high byte of Timer 0."],
    ["TL0", "TL0 = 0x00;", "The low byte of Timer 0."],
    ["TR0", "TR0 = 1;", "Starts (1) or stops (0) Timer 0."],
    ["TF0", "while (!TF0);", "Becomes 1 when Timer 0 has counted to the end."],
    ["ET0", "ET0 = 1;", "Allows the Timer 0 interrupt."],
    ["EA", "EA = 1;", "Allows all chosen interrupts."],
    ["SCON", "SCON = 0x50;", "How the serial port works. 0x50: 8 bits, receiving on."],
    ["SBUF", "SBUF = 'A';", "Sends or holds one serial character."],
    ["TI", "while (!TI); TI = 0;", "Becomes 1 when a serial character has been sent."],
    ["RI", "while (!RI); RI = 0;", "Becomes 1 when a serial character has arrived."],
  ]),
];

const PYTHON: Word[] = [
  ...list("keyword", [
    ["from", "from machine import Pin", "Takes something from a module.", "from machine import ${Pin}\n"],
    ["import", "import time", "Makes a module ready to use.", "import ${time}\n"],
    ["while", "while True:", "Repeats the indented lines as long as the condition is true.", "while ${True}:\n    ${}"],
    ["for", "for i in range(10):", "Repeats the indented lines, counting from 0.", "for ${i} in range(${10}):\n    ${}"],
    ["if", "if condition:", "Runs the indented lines only if the condition is true.", "if ${condition}:\n    ${}"],
    ["elif", "elif condition:", "Another condition, tried when the ones before were false.", "elif ${condition}:\n    ${}"],
    ["else", "else:", "Runs when the conditions before it are false.", "else:\n    ${}"],
    ["def", "def name():", "Makes a function.", "def ${name}():\n    ${}"],
    ["return", "return value", "Ends a function and gives back a value."],
    ["try", "try:", "Runs lines that may fail; except says what to do then.", "try:\n    ${}\nexcept Exception as e:\n    print(e)"],
    ["break", "break", "Leaves a loop."],
  ]),
  ...list("class", [
    ["Pin", "led = Pin(15, Pin.OUT)", "A pin of the board: Pin.OUT for an LED, Pin.IN with Pin.PULL_UP for a button.", "Pin(${15}, ${Pin.OUT})"],
    ["ADC", "pot = ADC(Pin(26))", "Reads a voltage: read_u16() gives 0 to 65535.", "ADC(Pin(${26}))"],
    ["PWM", "led = PWM(Pin(15))", "Gives a pin a strength: freq(1000), then duty_u16(0 to 65535).", "PWM(Pin(${15}))"],
    ["I2C", "i2c = I2C(0, sda=Pin(4), scl=Pin(5))", "The two-wire bus for displays and sensors.", "I2C(0, sda=Pin(${4}), scl=Pin(${5}))"],
    ["Timer", "Timer(period=500, callback=function)", "Calls a function again and again.", "Timer(period=${500}, callback=${function})"],
  ]),
  ...list("function", [
    ["print", "print(\"text\", value)", "Shows text and values in the Shell.", "print(${})"],
    ["range", "range(10)", "The numbers from 0 up to one less than this number."],
    ["int", "int(x)", "A whole number."],
    ["str", "str(x)", "Text made from a value."],
    ["len", "len(x)", "How many things are in a list or text."],
    ["input", "input(\"Name? \")", "Waits for a line typed in the Shell."],
  ]),
  ...list("variable", [
    ["time", "time.sleep(0.5)", "Waiting and timing. Needs import time at the top."],
    ["machine", "machine.Pin(…)", "The hardware of the board. Needs import machine at the top."],
  ]),
  ...list("constant", [
    ["True", "", "Yes."],
    ["False", "", "No."],
    ["None", "", "Nothing."],
  ]),
];

const ASM: Word[] = [
  ...list("keyword", [
    ["MOV", "MOV A, #10", "Copies the second value into the first. # means a number."],
    ["SETB", "SETB P1.0", "Makes a bit 1."],
    ["CLR", "CLR P1.0", "Makes a bit (or A) 0."],
    ["CPL", "CPL P1.0", "Changes a bit to its opposite."],
    ["SJMP", "SJMP LABEL", "Goes to a label near by."],
    ["LJMP", "LJMP LABEL", "Goes to a label anywhere."],
    ["ACALL", "ACALL DELAY", "Calls a subroutine near by; RET comes back."],
    ["LCALL", "LCALL DELAY", "Calls a subroutine anywhere; RET comes back."],
    ["RET", "RET", "Goes back to after the call."],
    ["RETI", "RETI", "Goes back from an interrupt."],
    ["DJNZ", "DJNZ R7, LABEL", "Takes 1 away and jumps if it is not zero yet."],
    ["CJNE", "CJNE A, #5, LABEL", "Jumps if the two values are different."],
    ["JB", "JB P3.2, LABEL", "Jumps if a bit is 1."],
    ["JNB", "JNB P3.2, LABEL", "Jumps if a bit is 0."],
    ["JZ", "JZ LABEL", "Jumps if A is 0."],
    ["JNZ", "JNZ LABEL", "Jumps if A is not 0."],
    ["INC", "INC R0", "Adds 1."],
    ["DEC", "DEC R0", "Takes 1 away."],
    ["ADD", "ADD A, #1", "Adds to A."],
    ["SUBB", "SUBB A, #1", "Subtracts from A, with the carry."],
    ["RL", "RL A", "Moves the bits of A one place to the left."],
    ["RR", "RR A", "Moves the bits of A one place to the right."],
    ["NOP", "NOP", "Does nothing for one machine cycle."],
    ["ORG", "ORG 0000H", "The address of what follows."],
    ["END", "END", "The end of the program."],
    ["EQU", "LED EQU P1.0", "Gives a name to a value."],
    ["DB", "DB 0C0H, 0F9H", "Puts bytes in the program memory."],
  ]),
];

/** What can follow the dot, by the kind of thing before it. */
const MEMBERS: Record<string, Row[]> = {
  Serial: [
    ["begin", "Serial.begin(9600)", "Starts the Serial Monitor. Put it in setup.", "begin(${9600});"],
    ["println", "Serial.println(value)", "Prints a value or \"text\" and goes to a new line.", "println(${});"],
    ["print", "Serial.print(value)", "Prints a value or \"text\" and stays on the line.", "print(${});"],
    ["available", "Serial.available()", "How many typed characters are waiting.", "available()"],
    ["read", "Serial.read()", "Takes one typed character.", "read()"],
    ["readStringUntil", "Serial.readStringUntil('\\n')", "Takes a whole typed line.", "readStringUntil('\\n')"],
    ["parseInt", "Serial.parseInt()", "Takes a typed whole number.", "parseInt()"],
  ],
  Servo: [
    ["attach", "motor.attach(pin)", "Says which pin the servo is on.", "attach(${9});"],
    ["write", "motor.write(angle)", "Turns the servo to an angle from 0 to 180.", "write(${90});"],
    ["read", "motor.read()", "The angle set last.", "read()"],
  ],
  Lcd: [
    ["init", "lcd.init()", "Starts the display (LCD with 4 wires).", "init();"],
    ["begin", "lcd.begin(16, 2)", "Starts the display (LCD with parallel wires).", "begin(16, 2);"],
    ["backlight", "lcd.backlight()", "Switches the light of the display on.", "backlight();"],
    ["setCursor", "lcd.setCursor(column, row)", "Where the next text goes. Both count from 0.", "setCursor(${0}, ${1});"],
    ["print", "lcd.print(value)", "Shows a value or \"text\".", "print(${});"],
    ["clear", "lcd.clear()", "Empties the display.", "clear();"],
  ],
  Dht: [
    ["begin", "dht.begin()", "Starts the sensor. Put it in setup.", "begin();"],
    ["readTemperature", "dht.readTemperature()", "The temperature in °C.", "readTemperature()"],
    ["readHumidity", "dht.readHumidity()", "The humidity in %.", "readHumidity()"],
  ],
  time: [
    ["sleep", "time.sleep(seconds)", "Waits. 0.5 is half a second.", "sleep(${1})"],
    ["sleep_ms", "time.sleep_ms(milliseconds)", "Waits. 1000 is one second.", "sleep_ms(${500})"],
    ["sleep_us", "time.sleep_us(microseconds)", "Waits a very short time.", "sleep_us(${10})"],
    ["ticks_ms", "time.ticks_ms()", "A counter that goes up every millisecond.", "ticks_ms()"],
    ["ticks_us", "time.ticks_us()", "A counter that goes up every microsecond.", "ticks_us()"],
    ["ticks_diff", "time.ticks_diff(end, start)", "The time between two counters.", "ticks_diff(${end}, ${start})"],
  ],
  Pin: [
    ["OUT", "Pin(15, Pin.OUT)", "The pin gives a voltage (LED, buzzer)."],
    ["IN", "Pin(14, Pin.IN)", "The pin reads a voltage (button, sensor)."],
    ["PULL_UP", "Pin(14, Pin.IN, Pin.PULL_UP)", "The input reads 1 until it is joined to GND. Use it for a button between the pin and GND."],
    ["PULL_DOWN", "Pin(14, Pin.IN, Pin.PULL_DOWN)", "The input reads 0 until it is joined to 3.3 V."],
  ],
  pin: [
    ["value", "led.value(1)", "Switches the pin on (1) or off (0). Without a number it reads the pin.", "value(${})"],
    ["on", "led.on()", "Switches the pin on.", "on()"],
    ["off", "led.off()", "Switches the pin off.", "off()"],
    ["toggle", "led.toggle()", "Changes the pin to its opposite (Pico W).", "toggle()"],
  ],
  adc: [["read_u16", "pot.read_u16()", "The voltage as a number from 0 to 65535.", "read_u16()"]],
  pwm: [
    ["freq", "led.freq(1000)", "How many times a second the pin switches.", "freq(${1000})"],
    ["duty_u16", "led.duty_u16(32768)", "The strength, from 0 (off) to 65535 (fully on).", "duty_u16(${32768})"],
  ],
  i2c: [["scan", "i2c.scan()", "The addresses of the connected modules.", "scan()"]],
};

const WORDS: Record<CodeLang, Word[]> = {
  cpp: [...ARDUINO, ...C_KEYWORDS, ...C_TYPES],
  avrc: [...AVR_C, ...C_KEYWORDS, ...C_TYPES],
  c51: [...C51, ...C_KEYWORDS, ...C_TYPES],
  asm51: ASM,
  python: PYTHON,
};

export const wordsOf = (lang: CodeLang): Word[] => WORDS[lang];

/** The libraries that come with the program, for #include. */
export const librariesOf = (lang: CodeLang): string[] =>
  lang === "cpp" ? LIBRARIES : lang === "avrc" ? ["avr/io.h", "util/delay.h", "avr/interrupt.h", "stdint.h", "stdio.h"] : lang === "c51" ? ["reg51.h", "reg52.h", "stdio.h", "intrins.h"] : [];

/** What can follow "name." in this code: found from how the name was made. */
export function membersOf(lang: CodeLang, name: string, code: string): Word[] {
  const pick = (key: string): Word[] => list(key === "Pin" ? "constant" : "method", MEMBERS[key] ?? []);
  const word = name.replace(/[^\w]/g, "");
  if (!word) return [];
  if (lang === "cpp") {
    if (/^Serial\d?$/.test(word)) return pick("Serial");
    if (new RegExp(`\\bServo\\s+[^;]*\\b${word}\\b`).test(code)) return pick("Servo");
    if (new RegExp(`\\bLiquidCrystal(_I2C)?\\s+${word}\\b`).test(code)) return pick("Lcd");
    if (new RegExp(`\\bDHT\\s+${word}\\b`).test(code)) return pick("Dht");
  }
  if (lang === "python") {
    if (word === "time" || word === "utime") return pick("time");
    if (word === "Pin") return pick("Pin");
    const made = new RegExp(`\\b${word}\\s*=\\s*(?:machine\\.)?(Pin|ADC|PWM|I2C|SoftI2C)\\s*\\(`).exec(code)?.[1];
    if (made) return pick(made === "SoftI2C" ? "i2c" : made.toLowerCase());
  }
  return [];
}

/** Ready pieces of code for the Insert menu: a name and the code. */
export const PIECES: Record<CodeLang, Array<[string, string]>> = {
  cpp: [
    ["Blink an LED", "digitalWrite(${LED_BUILTIN}, HIGH);\ndelay(500);\ndigitalWrite(${LED_BUILTIN}, LOW);\ndelay(500);\n"],
    ["Print in the Serial Monitor", "Serial.println(${\"Hello\"});\n"],
    ["Read a button (to GND, INPUT_PULLUP)", "if (digitalRead(${2}) == LOW) {\n  ${}\n}\n"],
    ["Read a potentiometer or sensor", "int ${value} = analogRead(${A0});\nSerial.println(${value});\n"],
    ["Fade an LED", "for (int ${level} = 0; ${level} <= 255; ${level}++) {\n  analogWrite(${9}, ${level});\n  delay(10);\n}\n"],
    ["If … else", "if (${condition}) {\n  ${}\n} else {\n  \n}\n"],
    ["Repeat 10 times", "for (int ${i} = 0; ${i} < 10; ${i}++) {\n  ${}\n}\n"],
    ["Beep a buzzer", "digitalWrite(${8}, HIGH);\ndelay(200);\ndigitalWrite(${8}, LOW);\n"],
  ],
  avrc: [
    ["Pin as output", "DDRB |= (1 << ${PB0});\n"],
    ["Switch a pin on", "PORTB |= (1 << ${PB0});\n"],
    ["Switch a pin off", "PORTB &= ~(1 << ${PB0});\n"],
    ["Toggle a pin", "PORTB ^= (1 << ${PB0});\n_delay_ms(500);\n"],
    ["Read a button (to GND)", "if (!(PIND & (1 << ${PD2}))) {\n  ${}\n}\n"],
    ["Repeat 10 times", "for (int ${i} = 0; ${i} < 10; ${i}++) {\n  ${}\n}\n"],
  ],
  c51: [
    ["Name for a pin", "sbit ${LED} = P1^${0};\n"],
    ["Switch a pin (LOW lights the LED)", "${LED} = 0;\ndelay_ms(500);\n${LED} = 1;\ndelay_ms(500);\n"],
    ["Read a button (to GND)", "if (${BUTTON} == 0) {\n  ${}\n}\n"],
    ["Wait (delay function)", "void delay_ms(unsigned int ms) {\n  unsigned int i, j;\n  for (i = 0; i < ms; i++)\n    for (j = 0; j < 120; j++);\n}\n"],
    ["Repeat 10 times", "for (${i} = 0; ${i} < 10; ${i}++) {\n  ${}\n}\n"],
  ],
  asm51: [
    ["Toggle a pin", "        CPL P1.${0}\n        ACALL DELAY\n"],
    ["Wait (delay routine)", "DELAY:  MOV R6, #250\nD1:     MOV R7, #250\nD2:     DJNZ R7, D2\n        DJNZ R6, D1\n        RET\n"],
    ["Wait for a button (to GND)", "WAIT:   JB P3.${2}, WAIT\n"],
  ],
  python: [
    ["Blink an LED", "led = Pin(${15}, Pin.OUT)\nwhile True:\n    led.value(1)\n    time.sleep(0.5)\n    led.value(0)\n    time.sleep(0.5)\n"],
    ["Print in the Shell", "print(${\"Hello\"})\n"],
    ["Read a button (to GND)", "button = Pin(${14}, Pin.IN, Pin.PULL_UP)\nif button.value() == 0:\n    print(\"Pressed\")\n"],
    ["Read a potentiometer or sensor", "pot = ADC(Pin(${26}))\nprint(pot.read_u16())\n"],
    ["Fade an LED", "led = PWM(Pin(${15}))\nled.freq(1000)\nfor level in range(0, 65535, 500):\n    led.duty_u16(level)\n    time.sleep(0.01)\n"],
    ["If … else", "if ${condition}:\n    ${}\nelse:\n    pass\n"],
    ["Repeat 10 times", "for ${i} in range(10):\n    ${}\n"],
  ],
};
