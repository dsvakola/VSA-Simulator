/*
  IR Obstacle Sensor
  Lights an LED when the infrared sensor sees an obstacle.

  To run it on a real board, install the "esp32" board package by
  Espressif in the Arduino IDE (Tools > Board > Boards Manager, search
  "esp32"), choose the board "ESP32 Dev Module" and its COM port, and
  press Upload. In VSA Simulator nothing needs to be installed: paste the
  code in the Code tab and press Simulate.

  The circuit:
  - IR sensor VCC -> 3V3, GND -> GND
  - IR sensor OUT -> D14 (GPIO14)
  - LED: D13 (GPIO13) -> 220 ohm resistor -> LED anode, LED cathode -> GND

  The program also prints messages in the Serial Monitor, to show how a program can print text.

  You can modify this code and save it with another file name to simulate in
  VSA Simulator.

  Written on 07 December 2026 by Prof. Dattaraj S. Vidyasagar
  Modified on 14 December 2026 by Prof. Yash D. Vidyasagar

  This example code is in the public domain.
  For a great collection of example codes to simulate on VSA Simulator,
  visit: https://github.com/dsvakola/VSA-Simulator
  Or visit our official website: https://vsa.edu.in/
  To check our collection of useful software, visit: https://github.com/dsvakola/software
*/

const int SENSOR_PIN = 14;
const int LED_PIN = 13;
int lastState = -1;   // -1: nothing printed yet, so the first reading is printed

void setup() {
  Serial.begin(115200);
  pinMode(SENSOR_PIN, INPUT);
  pinMode(LED_PIN, OUTPUT);
}

void loop() {
  int clear = digitalRead(SENSOR_PIN);   // LOW = object found
  digitalWrite(LED_PIN, clear == LOW ? HIGH : LOW);
  if (clear != lastState) {
    Serial.println(clear == LOW ? "Obstacle ahead!" : "The way is clear.");
    lastState = clear;
  }
}
