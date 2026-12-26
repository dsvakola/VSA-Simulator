/*
  Servo Sweep
  Turns a servo motor arm from 0 to 180 degrees and back again.

  To run it on a real board, add this link in the Arduino IDE under
  File > Preferences > Additional boards manager URLs:
  http://arduino.esp8266.com/stable/package_esp8266com_index.json
  Then install "esp8266" by ESP8266 Community in Tools > Board > Boards
  Manager, choose the board "NodeMCU 1.0 (ESP-12E Module)" and its COM
  port, and press Upload. In VSA Simulator nothing needs to be installed:
  paste the code in the Code tab and press Simulate.

  Servo.h comes with the esp8266 board package, so no library is needed.

  The NodeMCU's pins are named D0 to D8 on the board, but the code uses the
  GPIO numbers: D1 = 5, D2 = 4, D5 = 14, D6 = 12, D7 = 13.

  The circuit:
  - Servo signal (orange) -> D1 (GPIO5)
  - Servo V+ (red) -> VIN
  - Servo GND (brown) -> GND

  The program also prints messages in the Serial Monitor, to show how a program can print text.

  You can modify this code and save it with another file name to simulate in
  VSA Simulator.

  Written on 06 December 2026 by Prof. Dattaraj S. Vidyasagar
  Modified on 11 December 2026 by Prof. Yash D. Vidyasagar

  This example code is in the public domain.
  For a great collection of example codes to simulate on VSA Simulator,
  visit: https://github.com/dsvakola/VSA-Simulator
  Or visit our official website: https://vsa.edu.in/
  To check our collection of useful software, visit: https://github.com/dsvakola/software
*/

#include <Servo.h>

Servo myServo;   // the servo object that controls one servo
const int SERVO_PIN = 5;

void setup() {
  Serial.begin(115200);
  myServo.attach(SERVO_PIN, 544, 2400);   // pulses from 544 to 2400 microseconds
}

void loop() {
  // Turn from 0 to 180 degrees, one degree at a time.
  for (int angle = 0; angle <= 180; angle++) {
    myServo.write(angle);
    if (angle % 10 == 0) {   // print every 10 degrees
      Serial.print("Servo angle: ");
      Serial.print(angle);
      Serial.println(" degrees");
    }
    delay(15);   // give the arm time to get there
  }
  // And back again from 180 to 0.
  for (int angle = 180; angle >= 0; angle--) {
    myServo.write(angle);
    if (angle % 10 == 0) {
      Serial.print("Servo angle: ");
      Serial.print(angle);
      Serial.println(" degrees");
    }
    delay(15);
  }
}
