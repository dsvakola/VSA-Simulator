#include <ESP32Servo.h>
Servo s;
void setup() { Serial.begin(115200); s.attach(SERVOPIN); }
void loop() { for (int a = 0; a <= 180; a += 45) { s.write(a); Serial.print("angle "); Serial.println(a); delay(300); } }
