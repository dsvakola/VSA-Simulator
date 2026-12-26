#include <Wire.h>
#include <Adafruit_GFX.h>
#include <Adafruit_SSD1306.h>
Adafruit_SSD1306 d(128, 64, &Wire, -1);
void setup() { Serial.begin(115200); Wire.begin(SDA_P, SCL_P); if (!d.begin(SSD1306_SWITCHCAPVCC, 0x3C)) Serial.println("oled fail"); else Serial.println("oled ok");
  d.clearDisplay(); d.setTextColor(SSD1306_WHITE); d.setCursor(0, 0); d.print("Hello"); d.fillCircle(64, 40, 10, SSD1306_WHITE); d.display(); }
void loop() { delay(100); }
