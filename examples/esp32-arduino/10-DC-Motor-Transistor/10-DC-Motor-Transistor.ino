/*
  DC Motor with a Transistor
  Speeds a DC motor up and slows it down again with PWM.

  To run it on a real board, install the "esp32" board package by
  Espressif in the Arduino IDE (Tools > Board > Boards Manager, search
  "esp32"), choose the board "ESP32 Dev Module" and its COM port, and
  press Upload. In VSA Simulator nothing needs to be installed: paste the
  code in the Code tab and press Simulate.

  The circuit:
  - D13 (GPIO13) -> 1 k resistor -> transistor base
  - Transistor emitter -> GND
  - Transistor collector -> motor -> 9 V battery +
  - Diode across the motor (stripe towards battery +)
  - 9 V battery - -> GND

  The program also prints messages in the Serial Monitor, to show how a program can print text.

  You can modify this code and save it with another file name to simulate in
  VSA Simulator.

  Written on 11 December 2026 by Prof. Dattaraj S. Vidyasagar
  Modified on 14 December 2026 by Prof. Yash D. Vidyasagar

  This example code is in the public domain.
  For a great collection of example codes to simulate on VSA Simulator,
  visit: https://github.com/dsvakola/VSA-Simulator
  Or visit our official website: https://vsa.edu.in/
  To check our collection of useful software, visit: https://github.com/dsvakola/software
*/

const int MOTOR_PIN = 13;   // drives the transistor's base

void setup() {
  Serial.begin(115200);
  pinMode(MOTOR_PIN, OUTPUT);
}

void loop() {
  for (int speed = 0; speed <= 255; speed += 5) {   // speed up from stop to full speed
    analogWrite(MOTOR_PIN, speed);
    delay(40);
  }
  Serial.println("Full speed");
  delay(2000);
  for (int speed = 255; speed >= 0; speed -= 5) {   // slow down to a stop
    analogWrite(MOTOR_PIN, speed);
    delay(40);
  }
  Serial.println("Stopped");
  delay(2000);
}
