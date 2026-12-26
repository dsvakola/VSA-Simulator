/*
  LDR Night Light
  Switches an LED on when it gets dark.

  To run it on a real board, add this link in the Arduino IDE under
  File > Preferences > Additional boards manager URLs:
  http://arduino.esp8266.com/stable/package_esp8266com_index.json
  Then install "esp8266" by ESP8266 Community in Tools > Board > Boards
  Manager, choose the board "NodeMCU 1.0 (ESP-12E Module)" and its COM
  port, and press Upload. In VSA Simulator nothing needs to be installed:
  paste the code in the Code tab and press Simulate.

  The circuit:
  - LDR: 3V3 -> LDR -> A0
  - 10 k resistor: A0 -> GND
  - LED: D6 (GPIO12) -> 220 ohm resistor -> LED anode, LED cathode -> GND

  You can modify this code and save it with another file name to simulate in
  VSA Simulator.

  Written on 05 December 2026 by Prof. Dattaraj S. Vidyasagar
  Modified on 07 December 2026 by Prof. Yash D. Vidyasagar

  This example code is in the public domain.
  For a great collection of example codes to simulate on VSA Simulator,
  visit: https://github.com/dsvakola/VSA-Simulator
  Or visit our official website: https://vsa.edu.in/
  To check our collection of useful software, visit: https://github.com/dsvakola/software
*/

const int SENSOR_PIN = A0;   // the LDR divider
const int LED_PIN = 12;
const int DARK_LEVEL = 312;   // below this reading we call it "dark"

void setup() {
  Serial.begin(115200);
  pinMode(LED_PIN, OUTPUT);
}

void loop() {
  int light = analogRead(SENSOR_PIN);   // high = bright, low = dark
  Serial.print("Light level: ");
  Serial.println(light);
  if (light < DARK_LEVEL) {
    digitalWrite(LED_PIN, HIGH);   // dark: switch the light on
  } else {
    digitalWrite(LED_PIN, LOW);    // bright: switch it off
  }
  delay(300);
}
