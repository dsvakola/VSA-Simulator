<p align="center">
  <img src="assets/logo.png" alt="Vidyasagar Academy" width="140"/>
</p>

<h1 align="center">VSA Simulator</h1>

<p align="center"><a href="https://apps.microsoft.com/detail/9nqbwwfwwhn1"><img src="https://get.microsoft.com/images/en-us%20dark.svg" width="200" alt="Get VSA Simulator from Microsoft"/></a></p>

<p align="center">
  <b>Build circuits on a breadboard and run your own Arduino and MicroPython programs on them, completely offline.</b><br/>
  A free circuit and microcontroller simulator for Windows, made for school and college students, researchers and hobbyists.
</p>

<p align="center">
  <a href="https://vsa.edu.in/software/">Website</a> ·
  <a href="#example-programs">Examples</a> ·
  <a href="#writing-your-program">Writing your program</a> ·
  <a href="LICENSE">Licence: GPL-3.0</a>
</p>

---

## What it does

VSA Simulator lets students build a circuit on a virtual breadboard, write or paste the program in the built-in code
editor, and watch it run: LEDs glow, motors turn, displays show text, sensors respond, and parts that get too much
current get hot or burn out, just as they would on the bench.

- Works **fully offline**. No account, no internet, nothing is sent anywhere.
- **Everything is inside**: the code editor, the compilers and the usual libraries. No other software is needed.
- Runs your **real compiled program**, not a simplified version of it.
- **Mistakes in plain words**: *"A semicolon ; is missing at the end of this line"*, with the compiler's own words below.
- Live circuit simulation with hints that teach: *"Add a resistor (220 Ω is a good start)"*, *"Short circuit!"*.

## Supported development boards

| Board | Language |
| --- | --- |
| Arduino Uno R3 / Uno SMD, Arduino Nano, Arduino Mega 2560 | Arduino C++ (as in the Arduino IDE) |
| Raspberry Pi Pico W | MicroPython (as in Thonny) |
| ESP32 DevKit (30 pins) | Arduino C++ or MicroPython |
| ESP8266 NodeMCU | Arduino C++ or MicroPython (its firmware file is added once by the user) |

Wi-Fi and Bluetooth are not simulated.

## Supported microcontroller chips and development boards

Bare chips (you wire power, crystal and reset yourself) and ready-made development boards with the chip, crystal,
reset button and power LED already on the board.

| Chip | Language |
| --- | --- |
| AT89C51, AT89S51, AT89C52, AT89S52 (8051 / 8052) | C (as in Keil µVision) or assembly |
| ATmega8, ATmega16, ATmega32, ATmega128 | Arduino C++ or AVR C (as in Microchip Studio) |

## Parts you can use

| Group | Parts |
| --- | --- |
| Power | 9 V battery, 1.5 V AA cell, 3.7 V 18650 cell, 5 V USB power bank, variable DC supply (0–30 V, current limit 0.01–5 A, CV/CC) |
| Passive | Resistor, potentiometer, capacitor, ceramic capacitor, crystals, diode |
| Inputs | Push buttons (4-leg and 2-leg), slide switch, SPST / SPDT / DPDT toggle switches |
| Lights | LED (red, green, blue, yellow, amber, white), RGB LED (common cathode), 2-leg colour-changing RGB LED |
| Displays | 7-segment FND500 (common cathode) and FND507 (common anode), LCD 16x2 (parallel and with I2C backpack), OLED 0.96" SSD1306 |
| Sensors | LDR, NTC thermistor, ultrasonic HC-SR04, DHT11, IR obstacle sensor, PIR motion sensor |
| Sound and motion | Active buzzer, servo SG90, DC motor (speed follows the voltage), relay module |
| Logic | NPN and PNP transistors, 74HC595 shift register |

Full, half, mini and double breadboards are available, or you can wire parts directly with no breadboard.

## Working on the breadboard

- Drag parts from the Parts bin onto the breadboard. They snap into the holes, and the holes they use light up.
- Drag from a hole, a pin of a board or the leg of a part to another one: a wire is drawn. Each hole and each pin takes
  one wire.
- Ctrl+A selects everything, so the whole setup can be moved. Cut, copy, paste, undo and right-click menus work as usual.
- Press F2 on a part to write a label beside it, in a colour of your choice.
- Select a part and drag the blue handles to make its legs longer or shorter.
- Point at a hole to see everything that is connected to it.

## Writing your program

1. Open the **Code** tab, or **Side by side** to see the circuit and the code together. Each board has its own code.
2. Type the program or paste it from the Arduino IDE, Keil, Microchip Studio or Thonny. The line above the code tells
   which part is on which pin.
3. Press **Check** to look for mistakes, or **Simulate** (F5) to run the program on the circuit.
4. If there is a mistake, its line is marked and explained. Correct it and press Simulate again.

The code is saved with the circuit in one `.vsasim` file.

## User Guide

A complete User Guide is built into the software (*Help → User Guide*, or press F1) and works offline.

## Example programs

Ready-made example programs, each with its circuit, are in the [`examples`](examples) folder, arranged by board.
Every example is tested in VSA Simulator and explained line by line for students. They are also available inside the
software from *File → Examples*.

## Download

VSA Simulator for Windows 10 and 11 is available from the
[Microsoft Store](https://apps.microsoft.com/detail/9nqbwwfwwhn1) and from
[vsa.edu.in/software](https://vsa.edu.in/software/).

## Developers

Developed by **Prof. Dattaraj S. Vidyasagar** and **Prof. Yash D. Vidyasagar** for
**Vidyasagar Academy**.

- Website: [vsa.edu.in](https://vsa.edu.in/)
- More of our software: [github.com/dsvakola/software](https://github.com/dsvakola/software)
- E-mail: softinquiry@vsa.edu.in

## Licence

VSA Simulator is free software under the [GNU General Public License v3.0](LICENSE). Third-party components keep
their own licences; see [NOTICE](NOTICE).

## Privacy

VSA Simulator collects and sends nothing. Read the [Privacy Policy](PRIVACY.md).

The example programs in this repository are in the public domain.

Arduino, Raspberry Pi and Espressif are trademarks of their respective owners. VSA Simulator is compatible with
their boards but is not made by or affiliated with them.
