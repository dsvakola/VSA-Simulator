/*
  RGB LED Colours
  Mixes red, green and blue light to make different colours.

  To run it on a real board, add this link in the Arduino IDE under
  File > Preferences > Additional boards manager URLs:
  http://arduino.esp8266.com/stable/package_esp8266com_index.json
  Then install "esp8266" by ESP8266 Community in Tools > Board > Boards
  Manager, choose the board "NodeMCU 1.0 (ESP-12E Module)" and its COM
  port, and press Upload. In VSA Simulator nothing needs to be installed:
  paste the code in the Code tab and press Simulate.

  The NodeMCU's pins are named D0 to D8 on the board, but the code uses the
  GPIO numbers: D1 = 5, D2 = 4, D5 = 14, D6 = 12, D7 = 13.

  The circuit:
  - Red: D5 (GPIO14) -> 220 ohm resistor -> R leg
  - Green: D6 (GPIO12) -> 220 ohm resistor -> G leg
  - Blue: D7 (GPIO13) -> 220 ohm resistor -> B leg
  - Common cathode (longest leg) -> GND

  The program also prints messages in the Serial Monitor, to show how a program can print text.

  You can modify this code and save it with another file name to simulate in
  VSA Simulator.

  Written on 12 December 2026 by Prof. Dattaraj S. Vidyasagar
  Modified on 19 December 2026 by Prof. Yash D. Vidyasagar

  This example code is in the public domain.
  For a great collection of example codes to simulate on VSA Simulator,
  visit: https://github.com/dsvakola/VSA-Simulator
  Or visit our official website: https://vsa.edu.in/
  To check our collection of useful software, visit: https://github.com/dsvakola/software
*/

const int RED_PIN = 14;
const int GREEN_PIN = 12;
const int BLUE_PIN = 13;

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
