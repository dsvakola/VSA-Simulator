/*
  Ultrasonic Distance Meter
  Measures distance with an HC-SR04 sensor and prints it.

  To run it on a real board, install the "esp32" board package by
  Espressif in the Arduino IDE (Tools > Board > Boards Manager, search
  "esp32"), choose the board "ESP32 Dev Module" and its COM port, and
  press Upload. In VSA Simulator nothing needs to be installed: paste the
  code in the Code tab and press Simulate.

  The circuit:
  - HC-SR04 VCC -> VIN, GND -> GND
  - HC-SR04 TRIG -> D5 (GPIO5)
  - HC-SR04 ECHO -> D18 (GPIO18)

  The program also prints messages in the Serial Monitor, to show how a program can print text.

  You can modify this code and save it with another file name to simulate in
  VSA Simulator.

  Written on 12 December 2026 by Prof. Dattaraj S. Vidyasagar
  Modified on 20 December 2026 by Prof. Yash D. Vidyasagar

  This example code is in the public domain.
  For a great collection of example codes to simulate on VSA Simulator,
  visit: https://github.com/dsvakola/VSA-Simulator
  Or visit our official website: https://vsa.edu.in/
  To check our collection of useful software, visit: https://github.com/dsvakola/software
*/

const int TRIG_PIN = 5;
const int ECHO_PIN = 18;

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
