void setup() { Serial.begin(115200); }
void loop() { Serial.print("pot "); Serial.println(analogRead(POTPIN)); delay(400); }
