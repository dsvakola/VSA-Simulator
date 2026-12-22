/*
  Thermistor Thermometer
  Measures the temperature with an NTC thermistor and prints it.

  To run it on a real board, add this link in the Arduino IDE under
  File > Preferences > Additional boards manager URLs:
  http://arduino.esp8266.com/stable/package_esp8266com_index.json
  Then install "esp8266" by ESP8266 Community in Tools > Board > Boards
  Manager, choose the board "NodeMCU 1.0 (ESP-12E Module)" and its COM
  port, and press Upload. In VSA Simulator nothing needs to be installed:
  paste the code in the Code tab and press Simulate.

  The circuit:
  - Thermistor (10 k, Beta 3950): 3V3 -> thermistor -> A0
  - 10 k resistor: A0 -> GND

  The program also prints messages in the Serial Monitor, to show how a program can print text.

  You can modify this code and save it with another file name to simulate in
  VSA Simulator.

  Written on 01 December 2026 by Prof. Dattaraj S. Vidyasagar
  Modified on 14 December 2026 by Prof. Yash D. Vidyasagar

  This example code is in the public domain.
  For a great collection of example codes to simulate on VSA Simulator,
  visit: https://github.com/dsvakola/VSA-Simulator
  Or visit our official website: https://vsa.edu.in/
  To check our collection of useful software, visit: https://github.com/dsvakola/software
*/

const int SENSOR_PIN = A0;   // the thermistor divider
const float SUPPLY = 3.3;              // the divider is powered from 3V3
const float SERIES_RESISTOR = 10000;   // the fixed 10 k resistor
const float NOMINAL_R = 10000;         // thermistor resistance at 25 C
const float NOMINAL_TEMP = 25.0;       // that temperature, in C
const float BETA = 3950;               // the thermistor's Beta value

void setup() {
  Serial.begin(115200);
}

void loop() {
  float voltage = analogRead(SENSOR_PIN) * 3.2 / 1023.0;
  if (voltage < 0.01) voltage = 0.01;   // avoid dividing by zero
  // The thermistor is at the top of the divider.
  float resistance = SERIES_RESISTOR * (SUPPLY / voltage - 1);
  // Beta formula: 1/T = 1/T0 + (1/B) * ln(R/R0), with T in kelvin.
  float kelvin = 1.0 / (1.0 / (NOMINAL_TEMP + 273.15) + log(resistance / NOMINAL_R) / BETA);
  float celsius = kelvin - 273.15;
  Serial.print("Temperature: ");
  Serial.print(celsius, 1);
  Serial.println(" C");
  delay(1000);
}
