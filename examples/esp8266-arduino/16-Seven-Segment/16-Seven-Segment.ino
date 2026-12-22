/*
  Seven-Segment Counter
  Counts from 0 to 9 on a common-cathode seven-segment display (FND500).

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
  - Segment a: D1 (GPIO5)
  - Segment b: D2 (GPIO4)
  - Segment c: D3 (GPIO0)
  - Segment d: D4 (GPIO2)
  - Segment e: D5 (GPIO14)
  - Segment f: D6 (GPIO12)
  - Segment g: D7 (GPIO13)
  - Decimal point: D0 (GPIO16)
  - Common cathode -> 330 ohm resistor -> GND

  The program also prints messages in the Serial Monitor, to show how a program can print text.

  You can modify this code and save it with another file name to simulate in
  VSA Simulator.

  Written on 04 December 2026 by Prof. Dattaraj S. Vidyasagar
  Modified on 21 December 2026 by Prof. Yash D. Vidyasagar

  This example code is in the public domain.
  For a great collection of example codes to simulate on VSA Simulator,
  visit: https://github.com/dsvakola/VSA-Simulator
  Or visit our official website: https://vsa.edu.in/
  To check our collection of useful software, visit: https://github.com/dsvakola/software
*/

// The pins for segments a, b, c, d, e, f and g.
const int SEGMENTS[7] = {5, 4, 0, 2, 14, 12, 13};
const int DP_PIN = 16;   // the decimal point

// Which segments (a to g) are lit for each digit: 1 = on.
const byte DIGITS[10][7] = {
  {1, 1, 1, 1, 1, 1, 0},   // 0
  {0, 1, 1, 0, 0, 0, 0},   // 1
  {1, 1, 0, 1, 1, 0, 1},   // 2
  {1, 1, 1, 1, 0, 0, 1},   // 3
  {0, 1, 1, 0, 0, 1, 1},   // 4
  {1, 0, 1, 1, 0, 1, 1},   // 5
  {1, 0, 1, 1, 1, 1, 1},   // 6
  {1, 1, 1, 0, 0, 0, 0},   // 7
  {1, 1, 1, 1, 1, 1, 1},   // 8
  {1, 1, 1, 1, 0, 1, 1},   // 9
};

void showDigit(int n) {
  for (int s = 0; s < 7; s++) {
    digitalWrite(SEGMENTS[s], DIGITS[n][s] ? HIGH : LOW);
  }
}

void setup() {
  Serial.begin(115200);
  for (int s = 0; s < 7; s++) pinMode(SEGMENTS[s], OUTPUT);
  pinMode(DP_PIN, OUTPUT);
}

void loop() {
  for (int n = 0; n < 10; n++) {
    showDigit(n);
    Serial.print("Digit: ");   // print the digit in the Serial Monitor
    Serial.println(n);
    digitalWrite(DP_PIN, n % 2);   // the dot blinks with every count
    delay(1000);
  }
}
