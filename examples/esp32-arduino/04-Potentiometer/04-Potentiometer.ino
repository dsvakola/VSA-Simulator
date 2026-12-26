/*
  Reading a Potentiometer
  Reads the voltage from a potentiometer and prints it in the Serial Monitor.

  To run it on a real board, install the "esp32" board package by
  Espressif in the Arduino IDE (Tools > Board > Boards Manager, search
  "esp32"), choose the board "ESP32 Dev Module" and its COM port, and
  press Upload. In VSA Simulator nothing needs to be installed: paste the
  code in the Code tab and press Simulate.

  The circuit:
  - Potentiometer outer legs -> 3V3 and GND
  - Potentiometer middle leg (wiper) -> D34 (GPIO34)

  You can modify this code and save it with another file name to simulate in
  VSA Simulator.

  Written on 03 December 2026 by Prof. Dattaraj S. Vidyasagar
  Modified on 05 December 2026 by Prof. Yash D. Vidyasagar

  This example code is in the public domain.
  For a great collection of example codes to simulate on VSA Simulator,
  visit: https://github.com/dsvakola/VSA-Simulator
  Or visit our official website: https://vsa.edu.in/
  To check our collection of useful software, visit: https://github.com/dsvakola/software
*/

const int SENSOR_PIN = 34;   // the potentiometer's middle leg

void setup() {
  Serial.begin(115200);
}

void loop() {
  int value = analogRead(SENSOR_PIN);                 // 0 to 4095
  float voltage = value * 3.3 / 4095.0;            // turn it back into volts
  Serial.print("Value: ");
  Serial.print(value);
  Serial.print("   Voltage: ");
  Serial.print(voltage, 2);
  Serial.println(" V");
  delay(500);   // print twice a second
}
