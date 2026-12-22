/*
  Blinking LED Code
  Turns the built-in LED on the ESP32 DevKit on and off.

  To run it on a real board, install the "esp32" board package by
  Espressif in the Arduino IDE (Tools > Board > Boards Manager, search
  "esp32"), choose the board "ESP32 Dev Module" and its COM port, and
  press Upload. In VSA Simulator nothing needs to be installed: paste the
  code in the Code tab and press Simulate.

  The circuit:
  - External LED: D13 (GPIO13) -> 220 ohm resistor -> LED anode (long leg)
  - LED cathode (short leg) -> GND

  The program also prints messages in the Serial Monitor, to show how a program can print text.

  You can modify this code and save it with another file name to simulate in
  VSA Simulator.

  Written on 09 December 2026 by Prof. Dattaraj S. Vidyasagar
  Modified on 19 December 2026 by Prof. Yash D. Vidyasagar

  This example code is in the public domain.
  For a great collection of example codes to simulate on VSA Simulator,
  visit: https://github.com/dsvakola/VSA-Simulator
  Or visit our official website: https://vsa.edu.in/
  To check our collection of useful software, visit: https://github.com/dsvakola/software
*/

const int LED_BUILTIN_PIN = 2;   // the on-board LED (GPIO2)
const int LED_EXT_PIN = 13;   // the external LED

void setup() {
  Serial.begin(115200);              // open the serial port so the program can print messages
  pinMode(LED_BUILTIN_PIN, OUTPUT);
  pinMode(LED_EXT_PIN, OUTPUT);
}

void loop() {
  digitalWrite(LED_BUILTIN_PIN, HIGH);    // on-board LED on
  digitalWrite(LED_EXT_PIN, HIGH);      // external LED on
  Serial.println("LED on");            // print a line in the Serial Monitor
  delay(1000);                          // wait for one second
  digitalWrite(LED_BUILTIN_PIN, LOW);     // both off
  digitalWrite(LED_EXT_PIN, LOW);
  Serial.println("LED off");
  delay(1000);                          // wait for one second again
}
