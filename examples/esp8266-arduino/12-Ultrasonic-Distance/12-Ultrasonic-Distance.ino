/*
  Ultrasonic Distance Meter
  Measures distance with an HC-SR04 sensor and prints it.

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
  - HC-SR04 VCC -> VIN, GND -> GND
  - HC-SR04 TRIG -> D5 (GPIO14)
  - HC-SR04 ECHO -> D6 (GPIO12)

  The program also prints messages in the Serial Monitor, to show how a program can print text.

  You can modify this code and save it with another file name to simulate in
  VSA Simulator.

  Written on 03 December 2026 by Prof. Dattaraj S. Vidyasagar
  Modified on 07 December 2026 by Prof. Yash D. Vidyasagar

  This example code is in the public domain.
  For a great collection of example codes to simulate on VSA Simulator,
  visit: https://github.com/dsvakola/VSA-Simulator
  Or visit our official website: https://vsa.edu.in/
  To check our collection of useful software, visit: https://github.com/dsvakola/software
*/

const int TRIG_PIN = 14;
const int ECHO_PIN = 12;

void setup() {
  Serial.begin(115200);
  pinMode(TRIG_PIN, OUTPUT);
  pinMode(ECHO_PIN, INPUT);
  digitalWrite(TRIG_PIN, LOW);
}

void loop() {
  digitalWrite(TRIG_PIN, HIGH);   // a 10 microsecond pulse starts a measurement
  delayMicroseconds(10);
  digitalWrite(TRIG_PIN, LOW);
  long duration = pulseIn(ECHO_PIN, HIGH, 30000);   // how long ECHO stays high
  if (duration == 0) {
    Serial.println("No echo. Is the sensor connected?");
  } else {
    float distance = duration * 0.034 / 2;
    Serial.print("Distance: ");
    Serial.print(distance, 1);
    Serial.println(" cm");
  }
  delay(500);
}
