/*
  Push Button and LED
  Lights the LED while the push button is pressed.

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
  - Push button: one side -> D5 (GPIO14), other side -> GND
  - LED: D6 (GPIO12) -> 220 ohm resistor -> LED anode, LED cathode -> GND

  The program also prints messages in the Serial Monitor, to show how a program can print text.

  You can modify this code and save it with another file name to simulate in
  VSA Simulator.

  Written on 12 December 2026 by Prof. Dattaraj S. Vidyasagar
  Modified on 15 December 2026 by Prof. Yash D. Vidyasagar

  This example code is in the public domain.
  For a great collection of example codes to simulate on VSA Simulator,
  visit: https://github.com/dsvakola/VSA-Simulator
  Or visit our official website: https://vsa.edu.in/
  To check our collection of useful software, visit: https://github.com/dsvakola/software
*/

const int BUTTON_PIN = 14;
const int LED_PIN = 12;

int wasPressed = -1;   // remembers the last state, so a message is printed only when it changes

void setup() {
  Serial.begin(115200);
  pinMode(BUTTON_PIN, INPUT_PULLUP);   // HIGH when released, LOW when pressed
  pinMode(LED_PIN, OUTPUT);
  delay(50);   // give the pull-up a moment to settle
}

void loop() {
  // LOW means the button is pressed (it connects the pin to GND).
  int pressed = (digitalRead(BUTTON_PIN) == LOW);   // 1 = pressed, 0 = released
  digitalWrite(LED_PIN, pressed ? HIGH : LOW);

  if (pressed != wasPressed) {   // the state changed: print it once
    Serial.println(pressed ? "Button pressed: LED on" : "Button released: LED off");
    wasPressed = pressed;
  }
}
