/*
  I2C LCD Display
  Shows a title and a running seconds counter on a 16x2 I2C LCD.

  To run it on a real board, add this link in the Arduino IDE under
  File > Preferences > Additional boards manager URLs:
  http://arduino.esp8266.com/stable/package_esp8266com_index.json
  Then install "esp8266" by ESP8266 Community in Tools > Board > Boards
  Manager, choose the board "NodeMCU 1.0 (ESP-12E Module)" and its COM
  port, and press Upload. In VSA Simulator nothing needs to be installed:
  paste the code in the Code tab and press Simulate.

  This example needs the "LiquidCrystal I2C" library by Frank de
  Brabander. In the Arduino IDE open Sketch > Include Library > Manage
  Libraries, search for "LiquidCrystal I2C" and install it.

  The NodeMCU's pins are named D0 to D8 on the board, but the code uses the
  GPIO numbers: D1 = 5, D2 = 4, D5 = 14, D6 = 12, D7 = 13.

  The circuit:
  - LCD GND -> GND, VCC -> VIN
  - SDA -> D2 (GPIO4)
  - SCL -> D1 (GPIO5)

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

#include <Wire.h>
#include <LiquidCrystal_I2C.h>

LiquidCrystal_I2C lcd(0x27, 16, 2);   // address, 16 columns, 2 lines
long lastSeconds = -1;                 // the last value that was printed

void setup() {
  Serial.begin(115200);
  Wire.begin(4, 5);   // SDA, SCL
  lcd.init();
  lcd.backlight();
  lcd.setCursor(0, 0);    // column 0, line 0 (the top line)
  lcd.print("VSA Simulator");
  lcd.setCursor(0, 1);    // column 0, line 1 (the bottom line)
  lcd.print("Seconds: ");
}

void loop() {
  long seconds = millis() / 1000;
  if (seconds != lastSeconds) {   // print the seconds once, when they change
    Serial.print("Seconds: ");
    Serial.println(seconds);
    lastSeconds = seconds;
  }
  lcd.setCursor(9, 1);    // just after "Seconds: "
  lcd.print(seconds);
  delay(200);
}
