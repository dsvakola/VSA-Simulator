/*
  Blinking LED Code
  Turns the built-in LED on the ESP8266 NodeMCU on and off.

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
  - External LED: D6 (GPIO12) -> 220 ohm resistor -> LED anode (long leg)
  - LED cathode (short leg) -> GND

  The program also prints messages in the Serial Monitor, to show how a program can print text.

  You can modify this code and save it with another file name to simulate in
  VSA Simulator.

  Written on 03 December 2026 by Prof. Dattaraj S. Vidyasagar
  Modified on 08 December 2026 by Prof. Yash D. Vidyasagar

  This example code is in the public domain.
  For a great collection of example codes to simulate on VSA Simulator,
  visit: https://github.com/dsvakola/VSA-Simulator
  Or visit our official website: https://vsa.edu.in/
  To check our collection of useful software, visit: https://github.com/dsvakola/software
*/

const int LED_BUILTIN_PIN = 2;   // the on-board LED (GPIO2, D4)
const int LED_EXT_PIN = 12;   // the external LED

void setup() {
  Serial.begin(115200);              // open the serial port so the program can print messages
  pinMode(LED_BUILTIN_PIN, OUTPUT);
  pinMode(LED_EXT_PIN, OUTPUT);
}

void loop() {
  digitalWrite(LED_BUILTIN_PIN, LOW);   // LOW: the on-board LED turns on
  digitalWrite(LED_EXT_PIN, HIGH);      // external LED on
  Serial.println("LED on");            // print a line in the Serial Monitor
  delay(1000);                          // wait for one second
  digitalWrite(LED_BUILTIN_PIN, HIGH);  // HIGH: the on-board LED turns off
  digitalWrite(LED_EXT_PIN, LOW);
  Serial.println("LED off");
  delay(1000);                          // wait for one second again
}
