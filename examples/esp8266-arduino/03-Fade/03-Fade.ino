/*
  Fading LED
  Makes an LED slowly brighten and dim using PWM.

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
  - D6 (GPIO12) -> 220 ohm resistor -> LED anode (long leg)
  - LED cathode (short leg) -> GND

  The program also prints messages in the Serial Monitor, to show how a program can print text.

  You can modify this code and save it with another file name to simulate in
  VSA Simulator.

  Written on 11 December 2026 by Prof. Dattaraj S. Vidyasagar
  Modified on 18 December 2026 by Prof. Yash D. Vidyasagar

  This example code is in the public domain.
  For a great collection of example codes to simulate on VSA Simulator,
  visit: https://github.com/dsvakola/VSA-Simulator
  Or visit our official website: https://vsa.edu.in/
  To check our collection of useful software, visit: https://github.com/dsvakola/software
*/

int brightness;   // how bright the LED is: 0 is off, 255 is full brightness
int LED = 12;     // the LED is on GPIO12, marked D6 on the board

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
