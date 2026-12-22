/*
  RGB LED Colours
  Mixes red, green and blue light to make different colours.

  To run it on a real board, install the "esp32" board package by
  Espressif in the Arduino IDE (Tools > Board > Boards Manager, search
  "esp32"), choose the board "ESP32 Dev Module" and its COM port, and
  press Upload. In VSA Simulator nothing needs to be installed: paste the
  code in the Code tab and press Simulate.

  The circuit:
  - Red: D25 (GPIO25) -> 220 ohm resistor -> R leg
  - Green: D26 (GPIO26) -> 220 ohm resistor -> G leg
  - Blue: D27 (GPIO27) -> 220 ohm resistor -> B leg
  - Common cathode (longest leg) -> GND

  The program also prints messages in the Serial Monitor, to show how a program can print text.

  You can modify this code and save it with another file name to simulate in
  VSA Simulator.

  Written on 04 December 2026 by Prof. Dattaraj S. Vidyasagar
  Modified on 07 December 2026 by Prof. Yash D. Vidyasagar

  This example code is in the public domain.
  For a great collection of example codes to simulate on VSA Simulator,
  visit: https://github.com/dsvakola/VSA-Simulator
  Or visit our official website: https://vsa.edu.in/
  To check our collection of useful software, visit: https://github.com/dsvakola/software
*/

const int RED_PIN = 25;
const int GREEN_PIN = 26;
const int BLUE_PIN = 27;

// Each value goes from 0 (off) to 255 (full).
void setColour(const char *name, int r, int g, int b) {
  Serial.print("Colour: ");
  Serial.println(name);
  analogWrite(RED_PIN, r);
  analogWrite(GREEN_PIN, g);
  analogWrite(BLUE_PIN, b);
  delay(1000);
}

void setup() {
  Serial.begin(115200);
  pinMode(RED_PIN, OUTPUT);
  pinMode(GREEN_PIN, OUTPUT);
  pinMode(BLUE_PIN, OUTPUT);
}

void loop() {
  setColour("red", 255, 0, 0);
  setColour("green", 0, 255, 0);
  setColour("blue", 0, 0, 255);
  setColour("yellow", 255, 255, 0);
  setColour("cyan", 0, 255, 255);
  setColour("magenta", 255, 0, 255);
  setColour("white", 255, 255, 255);
}
