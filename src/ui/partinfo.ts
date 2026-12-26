// What each part is and how it is connected, in a sentence or two for
// beginners, and other words students search for.

interface Info {
  about: string;
  /** Other names for the search box. */
  words?: string;
}

const AVR_DEV = "with its crystal, capacitors, reset button and power LED. It plugs into a double breadboard.";
const MCS51 = "Needs +5 V on VCC and EA, GND, and a crystal with two 22 pF capacitors on XTAL1 and XTAL2. Programmed in 8051 C or assembly.";
const AVR = "Needs +5 V on VCC and AVCC, and GND. Its clock is inside, or a crystal on XTAL1 and XTAL2. Programmed in Arduino C++ or AVR C.";

export const PART_INFO: Record<string, Info> = {
  "arduino-uno": { about: "The usual board for beginners: 14 digital pins (~ marks the PWM pins) and 6 analog inputs, 5 V. Its own LED is on pin 13. Double-click it to write its code.", words: "board atmega328 microcontroller r3" },
  "arduino-uno-smd": { about: "An Arduino Uno with a small surface-mounted chip. It works exactly like the Uno.", words: "board atmega328 microcontroller" },
  "arduino-nano": { about: "A small Arduino that plugs into the breadboard. It has the chip of the Uno and two more analog inputs, A6 and A7.", words: "board atmega328 microcontroller" },
  "arduino-mega": { about: "A big Arduino: 54 digital pins, 16 analog inputs and 4 serial ports, 5 V.", words: "board atmega2560 microcontroller" },
  "esp32-devkit": { about: "A fast 3.3 V board, programmed in Arduino C++ or MicroPython. Its pins take 3.3 V, not 5 V. Wi-Fi and Bluetooth are not simulated.", words: "board espressif wroom wifi bluetooth microcontroller" },
  "esp8266-nodemcu": { about: "A 3.3 V board, programmed in Arduino C++ or MicroPython. Its pins take 3.3 V, not 5 V. Wi-Fi is not simulated.", words: "board espressif esp12 wifi microcontroller node mcu" },
  "pico-w": { about: "A 3.3 V board programmed in MicroPython. Its pins take 3.3 V, not 5 V.", words: "board rp2040 microcontroller python" },
  "dev-8051": { about: `An 8051 chip ${AVR_DEV}`, words: "board at89s52 microcontroller kit" },
  "dev-atmega8": { about: `An ATmega8 chip ${AVR_DEV}`, words: "board avr microcontroller kit" },
  "dev-atmega16": { about: `An ATmega16 or ATmega32 chip ${AVR_DEV}`, words: "board avr microcontroller kit" },
  "dev-atmega128": { about: `An ATmega128 chip ${AVR_DEV}`, words: "board avr microcontroller kit" },
  "battery-9v": { about: "Gives 9 V (it can be changed) between + and −. Join its − with the GND of the board when both are used.", words: "power supply source" },
  "cell-aa": { about: "One 1.5 V cell. Join cells + to − in a row to add their voltages.", words: "battery power supply source" },
  "cell-18650": { about: "One 3.7 V lithium cell. Join cells + to − in a row to add their voltages.", words: "battery lithium power supply source" },
  "power-bank-5v": { about: "Gives 5 V, for logic chips and 5 V modules.", words: "battery usb power supply source" },
  "dc-supply": { about: "A laboratory supply: 0 to 30 V with a current limit. Drag its knobs, or double-click it, to set it.", words: "battery bench power source variable voltage" },
  resistor: { about: "Limits the current. Put 220 Ω to 1 kΩ in series with every LED. It works either way round.", words: "ohm resistance" },
  "capacitor-ceramic": { about: "Stores a little charge. It works either way round.", words: "condenser 22pf" },
  capacitor: { about: "Stores charge. The + leg goes to the higher voltage; the stripe marks the − leg.", words: "electrolytic condenser" },
  crystal: { about: "Gives a chip its clock. Its two legs go to XTAL1 and XTAL2, each with a 22 pF capacitor to GND.", words: "oscillator clock quartz" },
  "crystal-caps": { about: "A crystal with its two 22 pF capacitors built in: X and X go to XTAL1 and XTAL2, the third leg to GND.", words: "oscillator clock quartz" },
  diode: { about: "Lets current pass one way only: from the anode (A) to the cathode (K), the end with the band.", words: "rectifier 1n4007" },
  potentiometer: { about: "A knob that gives any voltage between its ends. Outer legs to 5V and GND, the middle leg to an analog pin such as A0. While simulating, click it to turn it.", words: "knob pot variable resistor dial volume" },
  "push-button": { about: "The two left legs are always joined, and so are the two right legs. Pressing it joins left and right. It fits across the middle channel. While simulating, hold it down with the mouse.", words: "switch key tactile" },
  "push-button-2pin": { about: "Joins its two legs while it is pressed. While simulating, hold it down with the mouse.", words: "switch key tactile" },
  "slide-switch": { about: "Joins the middle leg to the left or to the right leg. While simulating, click it to slide it.", words: "toggle" },
  "switch-spst": { about: "Joins its two legs when it is on. While simulating, click it to flip it.", words: "on off" },
  "switch-spdt": { about: "Joins the middle leg to one of the outer legs. While simulating, click it to flip it.", words: "changeover" },
  "switch-dpdt": { about: "Two changeover switches worked together. While simulating, click it to flip it.", words: "changeover" },
  thermistor: { about: "Its resistance falls when it gets warm: 10 kΩ at 25 °C. Put it in series with a 10 kΩ resistor and read the point between them with an analog pin.", words: "temperature heat ntc sensor" },
  ldr: { about: "Its resistance falls when light shines on it. Put it in series with a 10 kΩ resistor and read the point between them with an analog pin. While simulating, click it to change the light.", words: "photoresistor light sensor photocell" },
  led: { about: "Lights when current flows from its long, folded leg (+, anode) to its short, straight leg (−, cathode, the flat side). Always put a resistor of 220 Ω to 1 kΩ in series, or it burns out.", words: "light lamp diode" },
  "rgb-led": { about: "Three LEDs in one: red, green and blue. The longest leg is − and goes to GND. Each colour leg needs its own resistor.", words: "light lamp colour color" },
  "rgb-led-2pin": { about: "Changes its colour by itself while it has voltage. The long, folded leg is +. It needs a resistor in series.", words: "light lamp colour color flashing" },
  "seven-segment": { about: "Shows digits with seven LEDs, a to g. Common cathode: COM goes to GND. Each segment needs its own resistor.", words: "digit number led display fnd" },
  "seven-segment-ca": { about: "Shows digits with seven LEDs, a to g. Common anode: COM goes to +. A segment lights when its pin is LOW.", words: "digit number led display fnd" },
  "lcd-i2c": { about: "Shows 2 lines of 16 characters with only 4 wires: + (VCC) to 5V, − (GND) to GND, and SDA and SCL to A4 and A5 of the Uno.", words: "screen text display 1602" },
  "lcd-16x2": { about: "Shows 2 lines of 16 characters. Uses RS, E and D4 to D7, and a potentiometer on V0 for the contrast.", words: "screen text display 1602 hd44780" },
  "oled-ssd1306": { about: "A small screen of 128 x 64 dots with 4 wires: + (VCC) to 5V or 3V3, − (GND) to GND, and SDA and SCL. Its address is 0x3C.", words: "screen graphics display" },
  "hc-sr04": { about: "Measures the distance to an object with sound: + (VCC) to 5V, − (GND) to GND, and TRIG and ECHO to two digital pins. While simulating, click it to move the object.", words: "sonar distance ultrasonic sensor" },
  dht11: { about: "Measures temperature and humidity: + (VCC) to 5V or 3V3, − (GND) to GND, and DATA to a digital pin. While simulating, click it to change the weather.", words: "temperature humidity sensor weather" },
  "ir-obstacle": { about: "Its OUT pin goes LOW when an object is near: + (VCC) to 5V or 3V3, − (GND) to GND, and OUT to a digital pin. While simulating, click it to move the object.", words: "infrared obstacle line proximity sensor" },
  pir: { about: "Its OUT pin goes HIGH when someone moves in front of it: + (VCC) to 5V, − (GND) to GND, and OUT to a digital pin. While simulating, click it to make a movement.", words: "motion movement alarm sensor" },
  buzzer: { about: "Beeps by itself while it has voltage. + goes to a digital pin and − to GND.", words: "speaker sound beep piezo alarm" },
  servo: { about: "Turns to an angle from 0° to 180°: + (red wire) to 5V, − (brown wire) to GND, and S (orange wire) to a PWM pin such as 9.", words: "motor sg90 angle" },
  "dc-motor": { about: "Turns while it has voltage. It takes more current than a pin can give: drive it through a transistor.", words: "fan" },
  relay: { about: "A switch worked by a signal: + (VCC) to 5V, − (GND) to GND, and IN to a digital pin. It switches on when IN is LOW. Only the relay itself is simulated: nothing can be wired to its green screw terminal.", words: "switch module" },
  npn: { about: "A small current into the base (B) lets a much larger one flow from the collector (C) to the emitter (E). Put a resistor of about 1 kΩ before the base.", words: "transistor 2n2222 bc547 amplifier switch" },
  pnp: { about: "Switches the + side: a small current out of the base (B) lets a larger one flow from the emitter (E) to the collector (C).", words: "transistor bc557 amplifier switch" },
  "74hc595": { about: "Gives 8 outputs from 3 pins of the board: DS (data), SHCP (clock) and STCP (latch).", words: "shift register logic ic chip" },
  at89c51: { about: `An 8051 chip with 4 KB of flash. ${MCS51}`, words: "microcontroller ic" },
  at89c52: { about: `An 8052 chip with 8 KB of flash. ${MCS51}`, words: "8051 microcontroller ic" },
  at89s51: { about: `An 8051 chip with 4 KB of flash. ${MCS51}`, words: "microcontroller ic" },
  at89s52: { about: `An 8052 chip with 8 KB of flash. ${MCS51}`, words: "8051 microcontroller ic" },
  atmega8: { about: `An AVR chip with 8 KB of flash. ${AVR}`, words: "microcontroller ic" },
  atmega16: { about: `An AVR chip with 16 KB of flash. ${AVR}`, words: "microcontroller ic" },
  atmega32: { about: `An AVR chip with 32 KB of flash. ${AVR}`, words: "microcontroller ic" },
  atmega128: { about: `An AVR chip with 128 KB of flash, on an adapter with 64 legs. ${AVR}`, words: "microcontroller ic" },
};

export const BREADBOARD_ABOUT =
  "The five holes of a column (a to e, or f to j) are joined inside. The long rows marked + and − are the power rails, joined along the board. Legs in joined holes are connected without a wire.";
