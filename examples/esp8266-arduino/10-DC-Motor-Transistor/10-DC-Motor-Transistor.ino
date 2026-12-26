/*
  DC Motor with a Transistor
  Speeds a DC motor up and slows it down again with PWM.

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
  - D6 (GPIO12) -> 1 k resistor -> transistor base
  - Transistor emitter -> GND
  - Transistor collector -> motor -> 9 V battery +
  - Diode across the motor (stripe towards battery +)
  - 9 V battery - -> GND

  The program also prints messages in the Serial Monitor, to show how a program can print text.

  You can modify this code and save it with another file name to simulate in
  VSA Simulator.

  Written on 07 December 2026 by Prof. Dattaraj S. Vidyasagar
  Modified on 18 December 2026 by Prof. Yash D. Vidyasagar

  This example code is in the public domain.
  For a great collection of example codes to simulate on VSA Simulator,
  visit: https://github.com/dsvakola/VSA-Simulator
  Or visit our official website: https://vsa.edu.in/
  To check our collection of useful software, visit: https://github.com/dsvakola/software
*/

const int MOTOR_PIN = 12;   // drives the transistor's base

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
