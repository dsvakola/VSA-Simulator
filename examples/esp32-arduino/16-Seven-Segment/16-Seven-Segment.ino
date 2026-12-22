/*
  Seven-Segment Counter
  Counts from 0 to 9 on a common-cathode seven-segment display (FND500).

  To run it on a real board, install the "esp32" board package by
  Espressif in the Arduino IDE (Tools > Board > Boards Manager, search
  "esp32"), choose the board "ESP32 Dev Module" and its COM port, and
  press Upload. In VSA Simulator nothing needs to be installed: paste the
  code in the Code tab and press Simulate.

  The circuit:
  - Segment a: D13 (GPIO13)
  - Segment b: D12 (GPIO12)
  - Segment c: D14 (GPIO14)
  - Segment d: D27 (GPIO27)
  - Segment e: D26 (GPIO26)
  - Segment f: D25 (GPIO25)
  - Segment g: D33 (GPIO33)
  - Decimal point: D32 (GPIO32)
  - Common cathode -> 330 ohm resistor -> GND

  The program also prints messages in the Serial Monitor, to show how a program can print text.

  You can modify this code and save it with another file name to simulate in
  VSA Simulator.

  Written on 10 December 2026 by Prof. Dattaraj S. Vidyasagar
  Modified on 14 December 2026 by Prof. Yash D. Vidyasagar

  This example code is in the public domain.
  For a great collection of example codes to simulate on VSA Simulator,
  visit: https://github.com/dsvakola/VSA-Simulator
  Or visit our official website: https://vsa.edu.in/
  To check our collection of useful software, visit: https://github.com/dsvakola/software
*/

// The pins for segments a, b, c, d, e, f and g.
const int SEGMENTS[7] = {13, 12, 14, 27, 26, 25, 33};
const int DP_PIN = 32;   // the decimal point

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
