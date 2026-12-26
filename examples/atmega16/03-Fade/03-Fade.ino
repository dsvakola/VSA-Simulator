/*
  Fade
  Fades an LED smoothly up and down with PWM (analogWrite).

  Only some pins can do PWM (pulse width modulation). PB3 is one of them.
  The LED gets brighter as the pulses get longer.

  The circuit:
  - PB3 -> 220 ohm resistor -> LED anode, LED cathode -> GND

  The program also prints messages in the Serial Monitor, to show how a program can print text.

  You can modify this code and save it with another file name to simulate in
  VSA Simulator.

  Written on 10 October 2026 by Prof. Dattaraj S. Vidyasagar
  Modified on 07 November 2026 by Prof. Yash D. Vidyasagar

  This example code is in the public domain.
  For a great collection of example codes to simulate on VSA Simulator,
  visit: https://github.com/dsvakola/VSA-Simulator
  Or visit our official website: https://vsa.edu.in/
  To check our collection of useful software, visit: https://github.com/dsvakola/software
*/

int brightness;         // how bright the LED is: 0 is off, 255 is full brightness
int ledPin = PIN_PB3;   // the LED is on a PWM pin (PB3)

void setup() {
  Serial.begin(9600);
  pinMode(ledPin, OUTPUT);
}

void loop() {
  Serial.println("Getting brighter");   // print a line in the Serial Monitor
  for (brightness = 0; brightness <= 255; brightness++) {
    analogWrite(ledPin, brightness);
    delay(10);
  }
  delay(1000);

  Serial.println("Getting dimmer");
  for (brightness = 255; brightness >= 0; brightness--) {
    analogWrite(ledPin, brightness);
    delay(10);
  }
  delay(1000);
}
