/*
  OLED Bouncing Ball
  Shows a title and a bouncing ball on a 128x64 SSD1306 OLED.

  To run it on a real board, add this link in the Arduino IDE under
  File > Preferences > Additional boards manager URLs:
  http://arduino.esp8266.com/stable/package_esp8266com_index.json
  Then install "esp8266" by ESP8266 Community in Tools > Board > Boards
  Manager, choose the board "NodeMCU 1.0 (ESP-12E Module)" and its COM
  port, and press Upload. In VSA Simulator nothing needs to be installed:
  paste the code in the Code tab and press Simulate.

  This example needs the "Adafruit SSD1306" library (and "Adafruit GFX
  Library", which the IDE offers with it). In the Arduino IDE open
  Sketch > Include Library > Manage Libraries, search for
  "Adafruit SSD1306" and install it.

  The NodeMCU's pins are named D0 to D8 on the board, but the code uses the
  GPIO numbers: D1 = 5, D2 = 4, D5 = 14, D6 = 12, D7 = 13.

  The circuit:
  - OLED GND -> GND, VCC -> 3V3
  - SDA -> D2 (GPIO4)
  - SCL -> D1 (GPIO5)

  The program also prints messages in the Serial Monitor, to show how a program can print text.

  You can modify this code and save it with another file name to simulate in
  VSA Simulator.

  Written on 12 December 2026 by Prof. Dattaraj S. Vidyasagar
  Modified on 21 December 2026 by Prof. Yash D. Vidyasagar

  This example code is in the public domain.
  For a great collection of example codes to simulate on VSA Simulator,
  visit: https://github.com/dsvakola/VSA-Simulator
  Or visit our official website: https://vsa.edu.in/
  To check our collection of useful software, visit: https://github.com/dsvakola/software
*/

#include <Wire.h>
#include <Adafruit_GFX.h>
#include <Adafruit_SSD1306.h>

// 128 x 64 pixels, on the I2C bus (Wire), no reset pin (-1).
Adafruit_SSD1306 display(128, 64, &Wire, -1);

int ballX = 10;   // where the ball is
int stepX = 3;    // how far it moves each time

void setup() {
  Serial.begin(115200);
  Wire.begin(4, 5);   // SDA, SCL
  // SSD1306_SWITCHCAPVCC: the display makes its own high voltage inside.
  if (!display.begin(SSD1306_SWITCHCAPVCC, 0x3C)) {
    Serial.println("OLED not found. Check the wiring and the address.");
    while (true) { delay(100); }   // stop here
  }
}

void loop() {
  display.clearDisplay();
  display.setTextSize(1);
  display.setTextColor(SSD1306_WHITE);
  display.setCursor(12, 8);
  display.print("VSA Simulator");
  display.drawRect(0, 28, 128, 36, SSD1306_WHITE);   // a frame
  display.fillCircle(ballX, 46, 6, SSD1306_WHITE);   // the ball
  display.display();   // nothing shows until this is called

  // Move the ball and bounce it off the sides of the frame.
  ballX = ballX + stepX;
  if (ballX < 8 || ballX > 119) {
    stepX = -stepX;
    Serial.print("The ball bounced at x = ");   // print a line in the Serial Monitor
    Serial.println(ballX);
  }
  delay(20);
}
