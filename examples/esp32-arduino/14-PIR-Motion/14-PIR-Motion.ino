/*
  PIR Motion Alarm
  Lights an LED and prints a message when the PIR sensor sees motion.

  To run it on a real board, install the "esp32" board package by
  Espressif in the Arduino IDE (Tools > Board > Boards Manager, search
  "esp32"), choose the board "ESP32 Dev Module" and its COM port, and
  press Upload. In VSA Simulator nothing needs to be installed: paste the
  code in the Code tab and press Simulate.

  The circuit:
  - PIR VCC -> VIN, GND -> GND
  - PIR OUT -> D14 (GPIO14)
  - LED: D13 (GPIO13) -> 220 ohm resistor -> LED anode, LED cathode -> GND

  The program also prints messages in the Serial Monitor, to show how a program can print text.

  You can modify this code and save it with another file name to simulate in
  VSA Simulator.

  Written on 03 December 2026 by Prof. Dattaraj S. Vidyasagar
  Modified on 10 December 2026 by Prof. Yash D. Vidyasagar

  This example code is in the public domain.
  For a great collection of example codes to simulate on VSA Simulator,
  visit: https://github.com/dsvakola/VSA-Simulator
  Or visit our official website: https://vsa.edu.in/
  To check our collection of useful software, visit: https://github.com/dsvakola/software
*/

const int PIR_PIN = 14;
const int LED_PIN = 13;
int lastState = -1;   // -1: nothing printed yet, so the first reading is printed

void setup() {
  Serial.begin(115200);
  pinMode(PIR_PIN, INPUT);
  pinMode(LED_PIN, OUTPUT);
}

void loop() {
  int motion = digitalRead(PIR_PIN);
  digitalWrite(LED_PIN, motion);   // the LED follows the sensor
  if (motion != lastState) {
    Serial.println(motion == HIGH ? "Motion detected!" : "All quiet.");
    lastState = motion;
  }
}
