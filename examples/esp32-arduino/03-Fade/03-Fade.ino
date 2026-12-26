/*
  Fading LED
  Makes an LED slowly brighten and dim using PWM.

  To run it on a real board, install the "esp32" board package by
  Espressif in the Arduino IDE (Tools > Board > Boards Manager, search
  "esp32"), choose the board "ESP32 Dev Module" and its COM port, and
  press Upload. In VSA Simulator nothing needs to be installed: paste the
  code in the Code tab and press Simulate.

  The circuit:
  - D13 (GPIO13) -> 220 ohm resistor -> LED anode (long leg)
  - LED cathode (short leg) -> GND

  The program also prints messages in the Serial Monitor, to show how a program can print text.

  You can modify this code and save it with another file name to simulate in
  VSA Simulator.

  Written on 08 December 2026 by Prof. Dattaraj S. Vidyasagar
  Modified on 10 December 2026 by Prof. Yash D. Vidyasagar

  This example code is in the public domain.
  For a great collection of example codes to simulate on VSA Simulator,
  visit: https://github.com/dsvakola/VSA-Simulator
  Or visit our official website: https://vsa.edu.in/
  To check our collection of useful software, visit: https://github.com/dsvakola/software
*/

int brightness;   // how bright the LED is: 0 is off, 255 is full brightness
int LED = 13;     // the LED is on GPIO13, marked D13 on the board

void setup() {
  Serial.begin(115200);
  pinMode(LED, OUTPUT);
}

void loop() {
  Serial.println("Getting brighter");   // print a line in the Serial Monitor
  for (brightness = 0; brightness <= 255; brightness++) {
    analogWrite(LED, brightness);
    delay(10);
  }
  delay(1000);

  Serial.println("Getting dimmer");
  for (brightness = 255; brightness >= 0; brightness--) {
    analogWrite(LED, brightness);
    delay(10);
  }
  delay(1000);
}
