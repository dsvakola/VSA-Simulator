/*
  74HC595 LED Chaser
  Drives 8 LEDs from 3 pins with a 74HC595 shift register.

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
  - 74HC595 DS (pin 14) -> D7 (GPIO13)
  - 74HC595 SHCP (pin 11) -> D5 (GPIO14)
  - 74HC595 STCP (pin 12) -> D6 (GPIO12)
  - VCC and MR -> 3V3; GND and OE -> GND
  - Q0 to Q7 -> 220 ohm resistor -> LED -> GND (8 times)

  The program also prints messages in the Serial Monitor, to show how a program can print text.

  You can modify this code and save it with another file name to simulate in
  VSA Simulator.

  Written on 12 December 2026 by Prof. Dattaraj S. Vidyasagar
  Modified on 16 December 2026 by Prof. Yash D. Vidyasagar

  This example code is in the public domain.
  For a great collection of example codes to simulate on VSA Simulator,
  visit: https://github.com/dsvakola/VSA-Simulator
  Or visit our official website: https://vsa.edu.in/
  To check our collection of useful software, visit: https://github.com/dsvakola/software
*/

const int DATA_PIN = 13;    // DS
const int CLOCK_PIN = 14;   // SHCP
const int LATCH_PIN = 12;   // STCP

// Sends 8 bits (Q7 first) and then shows them on the outputs.
void writeLeds(byte pattern) {
  shiftOut(DATA_PIN, CLOCK_PIN, MSBFIRST, pattern);
  digitalWrite(LATCH_PIN, HIGH);   // show all 8 bits at once
  digitalWrite(LATCH_PIN, LOW);
}

void showLed(int i) {
  writeLeds(1 << i);
  Serial.print("LED Q");   // print which LED is on in the Serial Monitor
  Serial.print(i);
  Serial.println(" is on");
  delay(200);
}

void setup() {
  Serial.begin(115200);
  pinMode(DATA_PIN, OUTPUT);
  pinMode(CLOCK_PIN, OUTPUT);
  pinMode(LATCH_PIN, OUTPUT);
}

void loop() {
  for (int i = 0; i < 8; i++) showLed(i);    // from Q0 to Q7...
  for (int i = 6; i > 0; i--) showLed(i);    // ...and back again
}
