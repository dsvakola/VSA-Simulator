#include <Wire.h>
#include <LiquidCrystal_I2C.h>
LiquidCrystal_I2C lcd(0x27, 16, 2);
void setup() { Serial.begin(115200); Wire.begin(SDA_P, SCL_P); lcd.init(); lcd.backlight(); lcd.print("Hello VSA"); Serial.println("lcd ok"); }
void loop() { lcd.setCursor(0, 1); lcd.print(millis() / 1000); delay(500); }
