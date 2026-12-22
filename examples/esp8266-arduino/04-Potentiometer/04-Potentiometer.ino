/*
  Reading a Potentiometer
  Reads the voltage from a potentiometer and prints it in the Serial Monitor.

  To run it on a real board, add this link in the Arduino IDE under
  File > Preferences > Additional boards manager URLs:
  http://arduino.esp8266.com/stable/package_esp8266com_index.json
  Then install "esp8266" by ESP8266 Community in Tools > Board > Boards
  Manager, choose the board "NodeMCU 1.0 (ESP-12E Module)" and its COM
  port, and press Upload. In VSA Simulator nothing needs to be installed:
  paste the code in the Code tab and press Simulate.

  The circuit:
  - Potentiometer outer legs -> 3V3 and GND
  - Potentiometer middle leg (wiper) -> A0

  You can modify this code and save it with another file name to simulate in
  VSA Simulator.

  Written on 11 December 2026 by Prof. Dattaraj S. Vidyasagar
  Modified on 20 December 2026 by Prof. Yash D. Vidyasagar

  This example code is in the public domain.
  For a great collection of example codes to simulate on VSA Simulator,
  visit: https://github.com/dsvakola/VSA-Simulator
  Or visit our official website: https://vsa.edu.in/
  To check our collection of useful software, visit: https://github.com/dsvakola/software
*/

const int SENSOR_PIN = A0;   // the potentiometer's middle leg

void setup() {
  Serial.begin(115200);
}

void loop() {
  int value = analogRead(SENSOR_PIN);                 // 0 to 1023
  float voltage = value * 3.2 / 1023.0;            // turn it back into volts
  Serial.print("Value: ");
  Serial.print(value);
  Serial.print("   Voltage: ");
  Serial.print(voltage, 2);
  Serial.println(" V");
  delay(500);   // print twice a second
}
